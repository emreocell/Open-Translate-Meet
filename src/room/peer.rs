//! One browser's WebRTC connection.
//!
//! The server always makes the offer, so two sides can never offer at the same time. Media lines
//! work as slots: when somebody leaves, their slot is given to the next person, and a typical
//! meeting never has to negotiate again.

use std::sync::Arc;
use std::time::{Duration, Instant};

use str0m::bwe::Bitrate;
use str0m::change::{SdpAnswer, SdpApi, SdpOffer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{
    Direction, Frequency, KeyframeRequestKind, MediaKind, MediaTime, Mid, Rid, Simulcast,
    SimulcastLayer,
};
use str0m::net::{Protocol, Receive};
use str0m::rtp::{Extension, ExtensionMap};
use str0m::{Candidate, CandidateKind, Event, IceConnectionState, Input, Output, Rtc};
use tokio::sync::mpsc;

use super::protocol::{PeerId, Quality, ServerMessage, Slot as SlotInfo, Track, Uplink};
use crate::net::{MediaNet, Packet};

/// Simulcast layers from small to large. The app sends all three.
pub const LAYERS: [&str; 3] = ["q", "h", "f"];
/// Bits per second each layer needs, matching what the app asks its encoder for.
const LAYER_COST: [u64; 3] = [150_000, 500_000, 1_700_000];
const SCREEN_COST: u64 = 2_500_000;
const AUDIO_RESERVE: u64 = 150_000;

pub type Source = (PeerId, Track);

pub struct Slot {
    mid: Mid,
    video: bool,
    /// False until the browser answered the offer that added it
    ready: bool,
    pub source: Option<Source>,
    clock: Clock,
    /// Simulcast layer being forwarded. `None` until a keyframe arrives
    layer: Option<usize>,
    pub target: usize,
    asked_keyframe: Option<Instant>,
}

/// Makes timestamps continuous when a slot changes its source.
#[derive(Default)]
struct Clock {
    source: Option<(Source, usize)>,
    offset: i64,
    last: Option<(u64, Instant)>,
}

impl Clock {
    fn map(&mut self, source: (Source, usize), ticks: u64, at: Instant, rate: u64) -> u64 {
        if self.source != Some(source) {
            self.source = Some(source);
            let next = match self.last {
                // Real time passed between the two sources, so the timestamps say so too.
                Some((last, when)) => {
                    let gap = at.saturating_duration_since(when).as_millis() as u64 * rate / 1000;
                    last + gap.max(rate / 100)
                }
                None => ticks,
            };
            self.offset = next as i64 - ticks as i64;
        }
        let out = (ticks as i64 + self.offset).max(0) as u64;
        if self.last.is_none_or(|(last, _)| out >= last) {
            self.last = Some((out, at));
        }
        out
    }
}

/// An encoded frame on its way from one person to the others.
pub struct Frame<'a> {
    pub source: Source,
    pub layer: usize,
    pub ticks: u64,
    pub at: Instant,
    pub data: &'a Arc<[u8]>,
    pub keyframe: bool,
    pub contiguous: bool,
    /// First frame after silence
    pub talkspurt: bool,
}

pub struct UplinkMids {
    pub mic: Mid,
    pub camera: Mid,
    pub screen: Mid,
    pub screen_audio: Mid,
}

impl UplinkMids {
    pub fn track(&self, mid: Mid) -> Option<Track> {
        [
            (self.mic, Track::Mic),
            (self.camera, Track::Camera),
            (self.screen, Track::Screen),
            (self.screen_audio, Track::ScreenAudio),
        ]
        .into_iter()
        .find(|(m, _)| *m == mid)
        .map(|(_, t)| t)
    }

    fn mid(&self, track: Track) -> Option<Mid> {
        match track {
            Track::Mic => Some(self.mic),
            Track::Camera => Some(self.camera),
            Track::Screen => Some(self.screen),
            Track::ScreenAudio => Some(self.screen_audio),
            Track::Interpreter => None,
        }
    }
}

/// What packets may say about themselves. A phone that is allowed to send its orientation leaves
/// the picture lying on its side and expects viewers to turn it. Without that it sends pictures
/// the right way up, which works for everybody, whatever they watch with.
fn extensions() -> ExtensionMap {
    let mut map = ExtensionMap::empty();
    map.set(1, Extension::AudioLevel);
    map.set(2, Extension::AbsoluteSendTime);
    map.set(3, Extension::TransportSequenceNumber);
    map.set(4, Extension::RtpMid);
    map.set(10, Extension::RtpStreamId);
    map.set(11, Extension::RepairedRtpStreamId);
    map
}

pub struct Peer {
    rtc: Rtc,
    net: Arc<MediaNet>,
    ufrag: String,
    pub uplink: UplinkMids,
    pub slots: Vec<Slot>,
    pending: Option<SdpPendingOffer>,
    timeout: Instant,
    dirty: bool,
    estimate: u64,
    last_keyframe: [Option<Instant>; 4],
    punched: u8,
}

impl Peer {
    /// Slots in the first offer. Enough for a small meeting without another round trip.
    const START_AUDIO: usize = 4;
    const START_VIDEO: usize = 3;
    /// A browser has one public address per network it is on, and a few with a relay
    const MAX_PUNCHES: u8 = 6;

    /// Returns the connection and the offer for the browser.
    pub fn new(
        id: PeerId,
        net: Arc<MediaNet>,
        room: mpsc::Sender<Packet>,
    ) -> (Self, ServerMessage) {
        let now = Instant::now();
        let mut rtc = Rtc::builder()
            .set_ice_lite(true)
            .clear_codecs()
            .enable_opus(true, false)
            .enable_vp8(true)
            .set_extension_map(extensions())
            .enable_bwe(Some(Bitrate::kbps(2_000)))
            .build(now);
        for candidate in net.candidates() {
            rtc.add_local_candidate(candidate);
        }
        let creds = rtc.direct_api().local_ice_credentials();
        net.register(&creds, id, room);

        let mut simulcast = Simulcast::new();
        for rid in LAYERS {
            simulcast.add_recv_layer(SimulcastLayer::new(rid));
        }
        let mut api = rtc.sdp_api();
        let mut receive =
            |kind, layers| api.add_media(kind, Direction::RecvOnly, None, None, layers);
        let uplink = UplinkMids {
            mic: receive(MediaKind::Audio, None),
            camera: receive(MediaKind::Video, Some(simulcast)),
            screen: receive(MediaKind::Video, None),
            screen_audio: receive(MediaKind::Audio, None),
        };
        let mut slots = Vec::new();
        add_slots(&mut api, &mut slots, Self::START_AUDIO, Self::START_VIDEO);
        let (offer, pending) = api.apply().expect("a new connection has changes");
        let peer = Self {
            rtc,
            net,
            ufrag: creds.ufrag,
            uplink,
            slots,
            pending: Some(pending),
            timeout: now,
            dirty: true,
            estimate: 2_000_000,
            last_keyframe: [None; 4],
            punched: 0,
        };
        let offer = peer.offer_message(&offer);
        (peer, offer)
    }

    fn offer_message(&self, offer: &SdpOffer) -> ServerMessage {
        let mid = |m: Mid| m.to_string();
        ServerMessage::Offer {
            sdp: offer.to_sdp_string(),
            uplink: Uplink {
                mic: mid(self.uplink.mic),
                camera: mid(self.uplink.camera),
                screen: mid(self.uplink.screen),
                screen_audio: mid(self.uplink.screen_audio),
            },
        }
    }

    /// Gives every wanted source a slot. Returns the messages the browser needs.
    pub fn sync(&mut self, wanted: &[Source]) -> Vec<ServerMessage> {
        let mut changed = false;
        for slot in &mut self.slots {
            if slot.source.is_some_and(|s| !wanted.contains(&s)) {
                slot.source = None;
                slot.layer = None;
                changed = true;
            }
        }
        let mut missing = [0usize; 2];
        for source in wanted {
            if self.slots.iter().any(|s| s.source == Some(*source)) {
                continue;
            }
            let video = source.1.is_video();
            let free = self
                .slots
                .iter_mut()
                .find(|s| s.ready && s.video == video && s.source.is_none());
            match free {
                Some(slot) => {
                    slot.source = Some(*source);
                    slot.layer = None;
                    slot.asked_keyframe = None;
                    slot.target = 0;
                    changed = true;
                }
                None => missing[video as usize] += 1,
            }
        }
        let mut out = Vec::new();
        if self.pending.is_none() && missing != [0, 0] {
            out.extend(self.offer(missing[0], missing[1]));
        }
        if changed {
            out.push(self.slot_map());
        }
        out
    }

    /// This person came back with a new connection, so their timestamps start somewhere else, and
    /// their first picture has to be a complete one.
    pub fn restarted(&mut self, id: PeerId) {
        let slots = self.slots.iter_mut();
        for slot in slots.filter(|s| s.source.is_some_and(|s| s.0 == id)) {
            slot.clock.source = None;
            slot.layer = None;
            slot.asked_keyframe = None;
        }
    }

    fn offer(&mut self, audio: usize, video: usize) -> Option<ServerMessage> {
        let mut api = self.rtc.sdp_api();
        add_slots(&mut api, &mut self.slots, audio, video);
        let (offer, pending) = api.apply()?;
        self.pending = Some(pending);
        self.dirty = true;
        Some(self.offer_message(&offer))
    }

    pub fn answer(&mut self, sdp: &str) -> Result<(), String> {
        let pending = self
            .pending
            .take()
            .ok_or("no offer is waiting for an answer")?;
        let answer = SdpAnswer::from_sdp_string(&unnamed(sdp)).map_err(|e| e.to_string())?;
        self.rtc
            .sdp_api()
            .accept_answer(pending, answer)
            .map_err(|e| e.to_string())?;
        self.slots.iter_mut().for_each(|s| s.ready = true);
        self.dirty = true;
        Ok(())
    }

    /// The browser makes the connection. All we do with its address is open our router and firewall
    /// for it.
    pub fn candidate(&mut self, sdp: &str) {
        let Ok(candidate) = Candidate::from_sdp_string(sdp) else {
            return;
        };
        let reachable =
            candidate.kind() != CandidateKind::Host || crate::net::in_tailnet(candidate.addr());
        if candidate.proto() == Protocol::Udp && reachable && self.punched < Self::MAX_PUNCHES {
            self.punched += 1;
            self.net.punch(candidate.addr());
        }
    }

    fn slot_map(&self) -> ServerMessage {
        let slots = self
            .slots
            .iter()
            .filter(|s| s.ready)
            .map(|s| SlotInfo {
                mid: s.mid.to_string(),
                id: s.source.map(|s| s.0),
                track: s.source.map(|s| s.1),
            })
            .collect();
        ServerMessage::Slots { slots }
    }

    pub fn receive(&mut self, packet: &Packet) {
        let Ok(contents) = packet.data.as_ref().try_into() else {
            return;
        };
        let input = Input::Receive(
            Instant::now(),
            Receive {
                proto: packet.proto,
                source: packet.source,
                destination: self.net.local,
                contents,
            },
        );
        if self.rtc.is_alive() && self.rtc.accepts(&input) {
            if let Err(e) = self.rtc.handle_input(input) {
                tracing::debug!("connection failed: {e}");
                self.rtc.disconnect();
            }
            self.dirty = true;
        }
    }

    pub fn deadline(&self) -> Instant {
        if self.dirty {
            Instant::now()
        } else {
            self.timeout
        }
    }

    /// Runs the connection until it has nothing left to do.
    pub fn drive(&mut self, now: Instant, events: &mut Vec<Event>) {
        if !self.rtc.is_alive() || (!self.dirty && self.timeout > now) {
            return;
        }
        if self.timeout <= now && self.rtc.handle_input(Input::Timeout(now)).is_err() {
            self.rtc.disconnect();
            return;
        }
        self.dirty = false;
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Transmit(t)) => self.net.send(&t),
                Ok(Output::Timeout(at)) => {
                    self.timeout = at;
                    return;
                }
                Ok(Output::Event(Event::IceConnectionStateChange(
                    IceConnectionState::Disconnected,
                ))) => {}
                Ok(Output::Event(Event::EgressBitrateEstimate(kind))) => {
                    if let str0m::bwe::BweKind::Twcc { estimate, .. } = kind {
                        self.estimate = estimate.as_u64();
                    }
                }
                Ok(Output::Event(event)) => events.push(event),
                Err(e) => {
                    tracing::debug!("connection failed: {e}");
                    self.rtc.disconnect();
                    return;
                }
            }
        }
    }

    /// Forwards a frame if a slot shows its source.
    pub fn forward(&mut self, frame: &Frame) {
        let Some(slot) = self
            .slots
            .iter_mut()
            .find(|s| s.ready && s.source == Some(frame.source))
        else {
            return;
        };
        if slot.video {
            if slot.layer != Some(frame.layer) {
                // Layers can only be switched on a keyframe.
                if frame.layer != slot.target || !frame.keyframe {
                    return;
                }
                slot.layer = Some(frame.layer);
                slot.asked_keyframe = None;
            } else if !frame.contiguous && !frame.keyframe {
                // A decoder would show garbage from here on. A still picture is better.
                slot.layer = None;
                return;
            }
        }
        let rate = if slot.video { 90_000 } else { 48_000 };
        let ticks = slot
            .clock
            .map((frame.source, frame.layer), frame.ticks, frame.at, rate);
        let (codec, frequency) = if slot.video {
            (Codec::Vp8, Frequency::NINETY_KHZ)
        } else {
            (Codec::Opus, Frequency::FORTY_EIGHT_KHZ)
        };
        let Some(writer) = self.rtc.writer(slot.mid) else {
            return;
        };
        let Some(pt) = writer
            .payload_params()
            .find(|p| p.spec().codec == codec)
            .map(|p| p.pt())
        else {
            return;
        };
        let time = MediaTime::new(ticks, frequency);
        let result = writer.start_of_talkspurt(frame.talkspurt).write(
            pt,
            frame.at,
            time,
            frame.data.clone(),
        );
        if let Err(e) = result {
            tracing::debug!("could not forward a frame: {e}");
        }
        self.dirty = true;
    }

    /// Picks a layer for every video so the total fits the measured bandwidth. Everyone gets the
    /// small layer first, and what is left goes to the largest tiles.
    pub fn allocate(
        &mut self,
        quality: impl Fn(PeerId) -> Quality,
        alive: impl Fn(PeerId) -> [bool; 3],
    ) {
        let mut left = self.estimate.saturating_sub(AUDIO_RESERVE);
        let mut desired = AUDIO_RESERVE;
        let mut cameras: Vec<(Quality, usize)> = Vec::new();
        for (i, slot) in self.slots.iter_mut().enumerate() {
            match slot.source {
                Some((_, Track::Screen)) => {
                    left = left.saturating_sub(SCREEN_COST);
                    desired += SCREEN_COST;
                }
                Some((id, Track::Camera)) => cameras.push((quality(id), i)),
                _ => {}
            }
        }
        cameras.sort_by_key(|(q, i)| (std::cmp::Reverse(*q), *i));
        left = left.saturating_sub(LAYER_COST[0] * cameras.len() as u64);
        for (quality, i) in cameras {
            let top = match quality {
                Quality::High => 2,
                Quality::Medium => 1,
                _ => 0,
            };
            desired += LAYER_COST[top];
            let slot = &mut self.slots[i];
            let alive = alive(slot.source.expect("only assigned slots are listed").0);
            let mut choice = alive.iter().position(|a| *a).unwrap_or(0);
            for layer in choice + 1..=top {
                let extra = LAYER_COST[layer] - LAYER_COST[0];
                if alive[layer] && extra <= left {
                    choice = layer;
                }
            }
            left = left.saturating_sub(LAYER_COST[choice].saturating_sub(LAYER_COST[0]));
            slot.target = choice;
        }
        self.rtc
            .bwe()
            .set_bitrate(Bitrate::kbps(100), Bitrate::bps(desired));
        self.dirty = true;
    }

    /// Sources that must send a keyframe before this peer can show them.
    pub fn wanted_keyframes(&mut self, now: Instant) -> Vec<(Source, usize)> {
        let mut out = Vec::new();
        for slot in self.slots.iter_mut().filter(|s| s.ready && s.video) {
            let Some(source) = slot.source else { continue };
            let waiting = slot.layer != Some(slot.target);
            let recent = slot
                .asked_keyframe
                .is_some_and(|t| now - t < Duration::from_millis(700));
            if waiting && !recent {
                slot.asked_keyframe = Some(now);
                out.push((source, slot.target));
            }
        }
        out
    }

    /// The browser on the other end lost a frame in one of its slots.
    pub fn source_of(&self, mid: Mid) -> Option<(Source, usize)> {
        let slot = self.slots.iter().find(|s| s.mid == mid)?;
        Some((slot.source?, slot.layer.unwrap_or(slot.target)))
    }

    /// Asks this peer's browser for a keyframe, at most every 300 ms per stream.
    pub fn request_keyframe(&mut self, track: Track, layer: usize, simulcast: bool) {
        let index = if track == Track::Screen { 3 } else { layer };
        let now = Instant::now();
        if self.last_keyframe[index].is_some_and(|t| now - t < Duration::from_millis(300)) {
            return;
        }
        let Some(mid) = self.uplink.mid(track) else {
            return;
        };
        let Some(mut writer) = self.rtc.writer(mid) else {
            return;
        };
        let rid = simulcast.then(|| Rid::from(LAYERS[layer]));
        if writer
            .request_keyframe(rid, KeyframeRequestKind::Pli)
            .is_ok()
        {
            self.last_keyframe[index] = Some(now);
            self.dirty = true;
        }
    }
}

fn add_slots(api: &mut SdpApi, slots: &mut Vec<Slot>, audio: usize, video: usize) {
    for (count, kind) in [(audio, MediaKind::Audio), (video, MediaKind::Video)] {
        for _ in 0..count {
            slots.push(Slot {
                mid: api.add_media(kind, Direction::SendOnly, None, None, None),
                video: kind == MediaKind::Video,
                ready: false,
                source: None,
                clock: Clock::default(),
                layer: None,
                target: 0,
                asked_keyframe: None,
            });
        }
    }
}

/// The answer without the numbers (SSRC) of its streams, so that we learn each one from its first
/// packet instead. str0m names one of the streams it knows in its reports on how fast packets
/// arrive. Firefox throws a report away that names a stream it does not send yet, such as a screen
/// nobody shares, and then takes the connection for a bad one and only sends the smallest picture.
fn unnamed(answer: &str) -> String {
    answer
        .split_inclusive('\n')
        .filter(|line| !line.starts_with("a=ssrc"))
        .collect()
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.net.unregister(&self.ufrag);
        // Tells the browser right away instead of leaving it to time out.
        if self.rtc.is_alive() && self.rtc.close().is_ok() {
            while let Ok(Output::Transmit(t)) = self.rtc.poll_output() {
                self.net.send(&t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_names_no_streams() {
        let answer = "m=video 9 UDP/TLS/RTP/SAVPF 96\r\na=mid:Pe2\r\na=ssrc:7 cname:x\r\n\
                      a=ssrc-group:FID 7 8\r\na=sendonly\r\n";
        let kept = "m=video 9 UDP/TLS/RTP/SAVPF 96\r\na=mid:Pe2\r\na=sendonly\r\n";
        assert_eq!(unnamed(answer), kept);
    }

    #[test]
    fn timestamps_stay_continuous_across_sources() {
        let mut clock = Clock::default();
        let start = Instant::now();
        let a = ((PeerId(1), Track::Mic), 0);
        let b = ((PeerId(2), Track::Mic), 0);
        assert_eq!(clock.map(a, 1_000, start, 48_000), 1_000);
        assert_eq!(clock.map(a, 1_960, start, 48_000), 1_960);
        let later = start + Duration::from_secs(1);
        assert_eq!(clock.map(b, 9_000_000, later, 48_000), 49_960);
        assert_eq!(clock.map(b, 9_000_960, later, 48_000), 50_920);
        // A source with a smaller timestamp must not send the clock backwards.
        assert_eq!(clock.map(a, 5, later, 48_000), 51_400);
        // The same person after a new connection, one second later.
        clock.source = None;
        let back = later + Duration::from_secs(1);
        assert_eq!(clock.map(a, 3_000_000_000, back, 48_000), 99_400);
    }
}
