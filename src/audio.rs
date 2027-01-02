//! Opus, voice detection and paced playout.

use std::collections::VecDeque;
use std::time::Duration;

use bytes::Bytes;
use opus::{Application, Bitrate, Channels, Decoder, Encoder};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior, interval};

/// Speech models return 24 kHz audio, and Opus takes that rate as is.
pub const VOICE_RATE: u32 = 24_000;
const VOICE_FRAME: usize = VOICE_RATE as usize / 50;
/// Every Opus frame made here lasts 20 ms, which is 960 ticks of the 48 kHz RTP clock.
pub const FRAME_TICKS: u64 = 960;

pub struct SpeechDecoder {
    pub rate: u32,
    inner: Decoder,
    buf: Vec<i16>,
}

impl SpeechDecoder {
    pub fn new(rate: u32) -> opus::Result<Self> {
        // 120 ms is the longest packet Opus allows.
        let buf = vec![0; rate as usize * 120 / 1000];
        Ok(Self {
            rate,
            inner: Decoder::new(rate, Channels::Mono)?,
            buf,
        })
    }

    pub fn decode(&mut self, packet: &[u8]) -> Option<&[i16]> {
        let len = self.inner.decode(packet, &mut self.buf, false).ok()?;
        Some(&self.buf[..len])
    }
}

/// Decides when someone is talking, so silence is never sent to a paid API.
pub struct SpeechGate {
    noise: f32,
    loud_frames: u8,
    open_until: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Gate {
    Closed,
    Opened,
    Open,
    JustClosed,
}

impl SpeechGate {
    /// People pause for a second or two in the middle of a sentence. Closing the gate makes the
    /// model finish, so it waits until they are likely done.
    const HANG: Duration = Duration::from_millis(2500);

    pub fn new() -> Self {
        Self {
            noise: 60.0,
            loud_frames: 0,
            open_until: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open_until.is_some()
    }

    /// Whether somebody is speaking right now. An open gate can also be a pause.
    pub fn is_loud(&self) -> bool {
        self.is_open() && self.loud_frames > 0
    }

    pub fn push(&mut self, pcm: &[i16], now: Instant) -> Gate {
        let rms = rms(pcm);
        // Sentences end more quietly than they start, so staying open takes less than opening.
        let open = self.is_open();
        let threshold = if open {
            (self.noise * 2.0).max(110.0)
        } else {
            (self.noise * 3.0).max(180.0)
        };
        if rms > threshold {
            self.loud_frames = self.loud_frames.saturating_add(1);
        } else {
            self.loud_frames = 0;
            // The noise floor falls quickly and rises slowly, so speech does not raise it.
            let speed = if rms < self.noise { 0.1 } else { 0.01 };
            self.noise += (rms - self.noise) * speed;
        }
        // Two frames in a row keep a single click from opening the gate.
        if self.loud_frames >= 2 || (open && self.loud_frames > 0) {
            let was_open = self.open_until.replace(now + Self::HANG).is_some();
            return if was_open { Gate::Open } else { Gate::Opened };
        }
        self.expire(now)
    }

    /// Closes right away, for example when the speaker mutes. True when it was open.
    pub fn close(&mut self) -> bool {
        self.loud_frames = 0;
        self.open_until.take().is_some()
    }

    /// Browsers stop sending packets when muted, so time has to close the gate as well.
    pub fn expire(&mut self, now: Instant) -> Gate {
        match self.open_until {
            None => Gate::Closed,
            Some(until) if until > now => Gate::Open,
            Some(_) => {
                self.open_until = None;
                Gate::JustClosed
            }
        }
    }
}

pub fn rms(pcm: &[i16]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let sum: f32 = pcm.iter().map(|s| (*s as f32).powi(2)).sum();
    (sum / pcm.len() as f32).sqrt()
}

pub fn pcm_from_bytes(data: &[u8]) -> Vec<i16> {
    let (pairs, _) = data.as_chunks::<2>();
    pairs.iter().map(|b| i16::from_le_bytes(*b)).collect()
}

pub fn pcm_to_bytes(pcm: &[i16]) -> Vec<u8> {
    pcm.iter().flat_map(|s| s.to_le_bytes()).collect()
}

/// Models answer in bursts. This plays their audio out as steady 20 ms Opus frames.
///
/// `send` gets each frame and returns false when nobody listens any more. Ends when the returned
/// sender is dropped and the queue has run dry.
pub fn spawn_voice(
    mut send: impl FnMut(Bytes) -> bool + Send + 'static,
) -> mpsc::UnboundedSender<VoiceIn> {
    /// A small lead, so an answer that arrives unevenly does not tear words apart
    const LEAD: Duration = Duration::from_millis(120);
    let (tx, mut rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let Ok(mut encoder) = Encoder::new(VOICE_RATE, Channels::Mono, Application::Voip) else {
            return;
        };
        let _ = encoder.set_bitrate(Bitrate::Bits(40_000));
        let _ = encoder.set_inband_fec(true);
        let _ = encoder.set_packet_loss_perc(5);
        let mut queue = Queue::default();
        let mut tick = interval(Duration::from_millis(20));
        tick.set_missed_tick_behavior(MissedTickBehavior::Burst);
        let mut out = [0u8; 1275];
        let mut open = true;
        while open || !queue.samples.is_empty() {
            if queue.samples.is_empty() {
                match rx.recv().await {
                    Some(input) => queue.accept(input),
                    None => break,
                }
                tick.reset_after(LEAD);
                continue;
            }
            tokio::select! {
                input = rx.recv(), if open => match input {
                    Some(input) => queue.accept(input),
                    None => open = false,
                },
                _ = tick.tick() => {
                    let frame = queue.frame();
                    if let Ok(len) = encoder.encode(&frame, &mut out)
                        && !send(Bytes::copy_from_slice(&out[..len]))
                    {
                        return;
                    }
                    queue.tell();
                }
            }
        }
    });
    tx
}

pub enum VoiceIn {
    Pcm(Vec<i16>),
    /// Drop what has not been played yet
    Clear,
    /// Tell me when everything queued so far has been played. The sender is dropped instead when
    /// some of it was not, because the queue was cleared or full
    Done(oneshot::Sender<()>),
}

#[derive(Default)]
struct Queue {
    samples: VecDeque<i16>,
    /// Samples taken in and played since the start
    taken: u64,
    played: u64,
    /// Who waits for which sample
    done: VecDeque<(u64, oneshot::Sender<()>)>,
    /// Something did not fit since the last `Done`
    lost: bool,
}

impl Queue {
    /// Five minutes. A sender that gets this far ahead is broken.
    const MAX: usize = VOICE_RATE as usize * 300;

    fn accept(&mut self, input: VoiceIn) {
        match input {
            VoiceIn::Pcm(mut pcm) => {
                let room = Self::MAX - self.samples.len();
                if pcm.len() > room {
                    if !std::mem::replace(&mut self.lost, true) {
                        tracing::warn!("a voice is too far ahead, so some of it is dropped");
                    }
                    pcm.truncate(room);
                }
                self.taken += pcm.len() as u64;
                self.samples.extend(pcm);
            }
            VoiceIn::Clear => {
                self.samples.clear();
                self.done.clear();
                (self.played, self.lost) = (self.taken, false);
            }
            VoiceIn::Done(_) if std::mem::take(&mut self.lost) => {}
            VoiceIn::Done(tx) => {
                self.done.push_back((self.taken, tx));
                self.tell();
            }
        }
    }

    fn frame(&mut self) -> [i16; VOICE_FRAME] {
        let mut frame = [0; VOICE_FRAME];
        let len = self.samples.len().min(VOICE_FRAME);
        for (slot, sample) in frame.iter_mut().zip(self.samples.drain(..len)) {
            *slot = sample;
        }
        self.played += len as u64;
        frame
    }

    fn tell(&mut self) {
        while self.done.front().is_some_and(|(at, _)| *at <= self.played) {
            if let Some((_, tx)) = self.done.pop_front() {
                let _ = tx.send(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn tone(rate: u32, ms: u32, amplitude: f32) -> Vec<i16> {
        (0..rate * ms / 1000)
            .map(|i| {
                ((i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * amplitude) as i16
            })
            .collect()
    }

    #[tokio::test]
    async fn gate_ignores_clicks_and_noise_but_opens_for_speech() {
        let mut gate = SpeechGate::new();
        let mut now = Instant::now();
        let quiet = tone(16_000, 20, 40.0);
        let speech = tone(16_000, 20, 6000.0);
        let step = Duration::from_millis(20);
        for _ in 0..50 {
            now += step;
            assert_eq!(gate.push(&quiet, now), Gate::Closed);
        }
        assert_eq!(
            gate.push(&speech, now),
            Gate::Closed,
            "one loud frame is a click"
        );
        assert_eq!(gate.push(&quiet, now), Gate::Closed);
        gate.push(&speech, now);
        assert_eq!(gate.push(&speech, now), Gate::Opened);
        assert_eq!(
            gate.push(&quiet, now + step),
            Gate::Open,
            "short pauses stay open"
        );
        assert!(!gate.is_loud(), "but nobody speaks in them");
        now += Duration::from_secs(2);
        assert_eq!(
            gate.push(&quiet, now),
            Gate::Open,
            "a breath in the middle of a sentence is not its end"
        );
        let soft = tone(16_000, 20, 220.0);
        gate.push(&soft, now);
        now += Duration::from_secs(2);
        assert_eq!(gate.push(&quiet, now), Gate::Open, "quiet last words count");
        now += Duration::from_secs(1);
        assert_eq!(gate.push(&quiet, now), Gate::JustClosed);
        assert_eq!(gate.push(&quiet, now), Gate::Closed);
        gate.push(&soft, now);
        assert_eq!(gate.push(&soft, now), Gate::Closed, "but open nothing");
        gate.push(&speech, now);
        gate.push(&speech, now);
        assert!(gate.close(), "muting ends it at once");
        assert!(!gate.is_open() && !gate.close());
    }

    #[tokio::test(start_paused = true)]
    async fn bursts_come_out_as_steady_decodable_frames() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let start = Instant::now();
        let voice = spawn_voice(move |frame| tx.send((Instant::now(), frame)).is_ok());
        voice
            .send(VoiceIn::Pcm(tone(VOICE_RATE, 1000, 8000.0)))
            .unwrap();
        drop(voice);
        let mut frames = Vec::new();
        while let Some(frame) = rx.recv().await {
            frames.push(frame);
        }
        assert_eq!(frames.len(), 50);
        let took = frames.last().unwrap().0 - start;
        assert!(
            took >= Duration::from_millis(1090) && took <= Duration::from_millis(1130),
            "{took:?}"
        );
        let mut decoder = SpeechDecoder::new(16_000).unwrap();
        let loudness: Vec<f32> = frames
            .iter()
            .map(|(_, frame)| rms(decoder.decode(frame).unwrap()))
            .collect();
        // A sine of amplitude 8000 has an RMS of 5657.
        assert!(
            loudness[10..].iter().all(|l| (4500.0..7000.0).contains(l)),
            "{loudness:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn only_what_was_played_counts_as_played() {
        let voice = spawn_voice(|_| true);
        let mark = || {
            let (tx, rx) = oneshot::channel();
            voice.send(VoiceIn::Done(tx)).unwrap();
            rx
        };
        let second = || {
            voice
                .send(VoiceIn::Pcm(tone(VOICE_RATE, 1000, 8000.0)))
                .unwrap()
        };
        second();
        let first = mark();
        second();
        let start = Instant::now();
        assert!(first.await.is_ok());
        assert!(
            start.elapsed() < Duration::from_millis(1500),
            "it does not wait for what came later"
        );

        second();
        let cleared = mark();
        voice.send(VoiceIn::Clear).unwrap();
        assert!(cleared.await.is_err(), "a stopped voice did not finish");

        // Ten minutes at once are more than the queue takes.
        (0..600).for_each(|_| second());
        assert!(mark().await.is_err(), "words were lost, so it is not done");
        voice.send(VoiceIn::Clear).unwrap();
        second();
        assert!(mark().await.is_ok(), "and later ones are fine again");
    }
}
