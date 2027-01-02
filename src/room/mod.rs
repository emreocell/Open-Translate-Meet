//! A meeting. One task owns everything in it, so nothing here needs a lock.

mod files;
mod letters;
pub mod log;
pub mod look;
mod moderation;
mod peer;
pub mod protocol;
mod turn;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::ws::Utf8Bytes;
use str0m::Event;
use str0m::media::MediaData;
use tokio::sync::{mpsc, oneshot};

use crate::audio::{FRAME_TICKS, Gate, SpeechDecoder, SpeechGate, VoiceIn, spawn_voice};
use crate::config::Config;
use crate::files::{self as sent, File, Space};
use crate::glossary::{self, Glossary};
use crate::limits::{Budget, Budgets, Rate, visitor};
use crate::mail::Mailer;
use crate::net::{MediaNet, Packet};
use crate::say::Stop;
use crate::text::TextEngine;
use crate::translate::{self, Engine, Input, Meeting, State, Target};
use crate::voice::Voices;
use files::{Kept, Pass, Ticket};
use log::{Attachment, Entry, Log};
pub use moderation::BlockedDevice;
use peer::{Frame, LAYERS, Peer};
pub use protocol::PeerId;
use protocol::*;
use turn::Turn;

const MAX_LINES: usize = 1000;
const MAX_CHAT: usize = 500;
const MAX_CHAT_CHARS: usize = 4000;
/// A dropped connection keeps its seat this long.
const AWAY: Duration = Duration::from_secs(20);
/// A page that closed is back sooner than that, if it only reloads.
const RELOAD: Duration = Duration::from_secs(10);
/// An empty room forgets its chat and transcript after this.
const EMPTY: Duration = Duration::from_secs(60);
/// Chat is translated on the owner's account, so nobody gets to flood it.
const CHAT_WINDOW: Duration = Duration::from_secs(20);
const CHAT_PER_WINDOW: u32 = 20;
/// What the text models may write for one meeting and for one visitor, who can have many tabs and
/// meetings. One translation of a usual message costs 1. Only a flood comes near this.
const TEXTS: Rate = Rate {
    most: 600.0,
    per_second: 5.0,
};
const TEXTS_PER_VISITOR: Rate = Rate {
    most: 300.0,
    per_second: 2.0,
};
/// A longer message costs as much as several of this length.
const TEXT_CHARS: usize = 500;
const NOTES_PAUSE: Duration = Duration::from_secs(10);
const NOTES_PER_PERSON: Rate = Rate {
    most: 3.0,
    per_second: 1.0 / 60.0,
};
/// Notes are about the last two hours or so of a conversation.
const NOTES_SPEECH: usize = 100_000;
const NOTES_CHAT: usize = 50_000;
/// Reactions, and raised hands or new names. What is too much is dropped
const REACTIONS: Rate = Rate {
    most: 10.0,
    per_second: 3.0,
};
const GESTURES: Rate = Rate {
    most: 10.0,
    per_second: 1.0,
};
/// People who wait at the door, and how many of them from one address
const DOOR: usize = 100;
const DOOR_PER_VISITOR: usize = 20;
/// Wrong passwords from one address, and from everybody together
const TRIES_PER_VISITOR: Rate = Rate {
    most: 20.0,
    per_second: 0.1,
};
const TRIES: Rate = Rate {
    most: 600.0,
    per_second: 10.0,
};
const LINE_PAUSE: Duration = Duration::from_millis(2600);
/// Speech kept from before the gate opened, so first syllables are not lost. In 20 ms frames.
const PREROLL: usize = 25;
/// A line stays open while its speaker does, but noise in the room must not keep it open forever.
const LINE_LONGEST_PAUSE: Duration = Duration::from_secs(8);
/// Packets that were on their way when someone muted hold the end of their last word.
const LAST_PACKETS: Duration = Duration::from_millis(250);
/// How long a translation may still belong to a line that is over
const LAG: Duration = Duration::from_secs(10);

pub struct Context {
    pub net: Arc<MediaNet>,
    ai: RwLock<Arc<Ai>>,
    pub max_participants: usize,
    /// Names and terms that count in every meeting
    glossary: Glossary,
    /// What each visitor may still have translated, over all meetings
    texts: Budgets,
    /// Only when the server has a mail account
    pub mail: Option<Arc<Mailer>>,
    pub files: Arc<Space>,
    /// How much of them each visitor may still fetch, in MB
    pub served: Budgets,
}

/// Where somebody comes from
#[derive(Clone, Copy)]
pub struct Origin {
    pub ip: IpAddr,
    /// Only paid keys may work for this person
    pub paid_only: bool,
}

/// Everything that works with keys. New keys mean a new one of these, and work that already runs
/// goes on with the old one.
pub struct Ai {
    pub speech: Engine,
    pub text: TextEngine,
    /// Speaks for agents that only write
    pub voices: Voices,
}

impl Ai {
    pub fn new(config: &Config) -> anyhow::Result<Self> {
        Ok(Self {
            speech: Engine::new(config)?,
            text: TextEngine::new(config)?,
            voices: Voices::new(config)?,
        })
    }
}

impl Context {
    pub fn new(net: Arc<MediaNet>, ai: Ai, config: &Config, glossary: Glossary) -> Self {
        Self {
            net,
            ai: RwLock::new(Arc::new(ai)),
            max_participants: config.max_participants,
            glossary,
            texts: Budgets::new(TEXTS_PER_VISITOR),
            mail: None,
            files: Space::new(config.files_mb.saturating_mul(sent::MB)),
            served: Budgets::new(sent::SERVED),
        }
    }

    pub fn ai(&self) -> Arc<Ai> {
        self.ai.read().unwrap().clone()
    }

    pub fn replace_ai(&self, ai: Ai) {
        *self.ai.write().unwrap() = Arc::new(ai);
    }
}

/// Settings that outlive the meeting.
#[derive(Clone)]
pub struct Rules {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub locked: bool,
    pub lobby: bool,
    pub allowed: Allowed,
    pub blocked: Vec<BlockedDevice>,
    pub glossary: Glossary,
}

/// What the room asks its owner to do.
pub trait Keeper: Send + Sync {
    fn is_host(&self, key: &str) -> bool;
    fn password_ok(&self, password: Option<&str>) -> bool;
    fn has_password(&self) -> bool;
    fn save(&self, rules: &Rules);
    fn set_password(&self, password: Option<&str>);
    fn new_agent_key(&self) -> String;
    /// Whether an AI that came with this key, given as its hash, may still be here
    fn knows_agent_key(&self, key: &str) -> bool;
    /// Makes every key for an AI useless
    fn forget_agent_keys(&self);
    /// Somebody took a seat
    fn entered(&self);
    fn ended(&self);
}

pub type Outbox = mpsc::Sender<Utf8Bytes>;

pub struct Heard {
    pub speaker: PeerId,
    pub pcm: Arc<[i16]>,
    pub rate: u32,
}

pub enum Control {
    Join {
        hello: Hello,
        from: Origin,
        out: Outbox,
        reply: oneshot::Sender<(PeerId, u32)>,
    },
    Client {
        id: PeerId,
        seat: u32,
        message: ClientMessage,
    },
    Gone {
        id: PeerId,
        seat: u32,
    },
    JoinAgent {
        name: String,
        lang: String,
        /// Hash of the key made in this meeting. Without one it came with the key of the server
        key: Option<String>,
        ip: IpAddr,
        hears: Option<mpsc::Sender<Heard>>,
        stop: mpsc::UnboundedSender<Stop>,
        reply: oneshot::Sender<Result<PeerId, Refusal>>,
    },
    /// Which text it reads aloud from now on, or that it is done
    AgentSpeaks {
        id: PeerId,
        what: Option<(u64, String)>,
    },
    AgentVoice {
        id: PeerId,
        frame: Arc<[u8]>,
    },
    AgentChat {
        id: PeerId,
        text: String,
    },
    /// It could not be spoken, so people read it. Tells whether they do
    AgentWrites {
        id: PeerId,
        text: String,
        reply: oneshot::Sender<bool>,
    },
    AgentHand {
        id: PeerId,
        up: bool,
    },
    AgentLook {
        agent: PeerId,
        who: Option<PeerId>,
        screen: bool,
        reply: oneshot::Sender<look::Look>,
    },
    LeaveAgent {
        id: PeerId,
    },
    /// The server works with other keys now
    NewKeys,
    /// The server is about to stop. The room drops `done` when it has nothing more to do
    Stop {
        done: mpsc::Sender<()>,
    },
    Speech {
        speaker: PeerId,
        target: Target,
        event: translate::Event,
    },
    SpeechVoice {
        speaker: PeerId,
        lang: String,
        frame: Arc<[u8]>,
    },
    ChatTranslated {
        id: u64,
        lang: String,
        text: String,
    },
    Notes {
        to: PeerId,
        result: Result<String, String>,
    },
    People {
        reply: oneshot::Sender<Vec<Person>>,
    },
    /// Somebody with this pass wants to send a file of this size
    Upload {
        pass: String,
        ip: IpAddr,
        size: usize,
        reply: oneshot::Sender<Result<Ticket, sent::Refusal>>,
    },
    Uploaded {
        by: PeerId,
        file: File,
        reply: oneshot::Sender<Result<SentFile, sent::Refusal>>,
    },
    File {
        pass: String,
        id: String,
        reply: oneshot::Sender<Result<files::Opened, sent::Refusal>>,
    },
}

/// A cheap reference to a running room.
#[derive(Clone)]
pub struct Handle {
    pub control: mpsc::UnboundedSender<Control>,
    pub log: Arc<Log>,
    pub meeting: Arc<Meeting>,
}

struct Seat {
    out: Outbox,
    peer: Option<Box<Peer>>,
    /// Changes with every connection, so messages from an old one can be told apart
    number: u32,
    resume: String,
    pass: Pass,
    /// Without a connection, and when the seat is given up
    away: Option<Instant>,
    waiting: bool,
    want: HashMap<PeerId, Quality>,
}

enum Link {
    Browser(Box<Seat>),
    Agent {
        key: Option<String>,
        hears: Option<mpsc::Sender<Heard>>,
        stop: mpsc::UnboundedSender<Stop>,
        /// Number and words of the text it reads aloud now
        saying: Option<(u64, String)>,
    },
}

struct Member {
    id: PeerId,
    name: String,
    role: Role,
    lang: &'static str,
    spoken: &'static str,
    interpret: bool,
    captions: bool,
    mic: bool,
    camera: bool,
    screen: bool,
    recording: bool,
    /// When this person muted, while their last packets are still arriving
    muted: Option<Instant>,
    hand: Option<u64>,
    /// A host silenced this AI
    silenced: bool,
    /// A host muted this person, and their browser has not turned the microphone on since
    held: bool,
    /// What this guest may use although guests may not
    granted: Vec<Power>,
    /// Hash of the browser's name for itself
    device: Option<String>,
    weak: bool,
    from: Origin,
    link: Link,
    speech: Speech,
    layers: [Option<Instant>; 3],
    simulcast: bool,
    talking: Option<Instant>,
    voice_clock: VoiceClock,
    /// Chat messages in the current window
    wrote: (Instant, u32),
    reacted: Budget,
    gestured: Budget,
    noted: Budget,
    mailed: Budget,
}

/// Failed passwords
struct Tries {
    each: Budgets,
    all: Budget,
}

impl Default for Tries {
    fn default() -> Self {
        Self {
            each: Budgets::new(TRIES_PER_VISITOR),
            all: Budget::new(TRIES),
        }
    }
}

/// Everything about translating one speaker.
struct Speech {
    gate: SpeechGate,
    decoder: Option<SpeechDecoder>,
    preroll: VecDeque<Arc<[i16]>>,
    targets: Vec<Target>,
    sessions: BTreeMap<Target, Session>,
    /// The session whose transcript of the original words is used
    scribe: Option<Target>,
    /// Language the model heard, which can differ from the one the speaker chose
    heard: Option<String>,
    line: Option<u64>,
    touched: Instant,
    /// The line that was closed last, and when
    closed: Option<(u64, Instant)>,
    /// What agents get to know. They do not wait for the line
    turn: Turn,
}

struct Session {
    input: mpsc::Sender<Input>,
    voice: Option<mpsc::UnboundedSender<VoiceIn>>,
    state: State,
    clock: VoiceClock,
}

/// RTP timestamps for audio made here. They follow the wall clock between phrases.
#[derive(Default)]
struct VoiceClock {
    last: Option<(u64, Instant)>,
}

impl VoiceClock {
    /// Returns the timestamp and whether this frame follows a silence.
    fn next(&mut self, now: Instant) -> (u64, bool) {
        let (ticks, start) = match self.last {
            None => (0, true),
            Some((last, at)) => {
                let gap = now.saturating_duration_since(at);
                if gap > Duration::from_millis(200) {
                    (last + (gap.as_millis() as u64 * 48).max(FRAME_TICKS), true)
                } else {
                    (last + FRAME_TICKS, false)
                }
            }
        };
        self.last = Some((ticks, now));
        (ticks, start)
    }
}

impl Member {
    fn seated(&self) -> bool {
        !matches!(&self.link, Link::Browser(seat) if seat.waiting)
    }

    fn seat(&mut self) -> Option<&mut Seat> {
        match &mut self.link {
            Link::Browser(seat) => Some(seat),
            Link::Agent { .. } => None,
        }
    }

    fn peer(&mut self) -> Option<&mut Peer> {
        self.seat()?.peer.as_deref_mut()
    }

    fn person(&self, allowed: &Allowed) -> Person {
        Person {
            id: self.id,
            name: self.name.clone(),
            role: self.role,
            lang: self.lang.into(),
            spoken: self.spoken.into(),
            mic: self.mic,
            camera: self.camera,
            screen: self.screen,
            recording: self.recording,
            hand: self.hand.is_some(),
            hand_at: self.hand,
            silenced: self.silenced,
            weak: self.weak,
            may: self.may_all(allowed),
            away: matches!(&self.link, Link::Browser(s) if s.away.is_some()),
        }
    }

    fn raise(&mut self, up: bool) {
        self.hand = up.then(|| self.hand.unwrap_or_else(now_ms));
    }

    fn needs_interpreter(&self, speaker: &Member) -> bool {
        self.id != speaker.id
            && self.interpret
            && matches!(self.link, Link::Browser(_))
            && !same_language(self.lang, speaker.spoken)
    }

    /// How the interpreter of this speaker does
    fn interpreter(&self, target: &Target) -> ServerMessage {
        let heard = self.speech.heard.as_deref();
        ServerMessage::Interpreter {
            speaker: self.id,
            state: self.speech.sessions.get(target).map(|s| s.state),
            same: matches!(target, Target::Lang(lang) if heard.is_some_and(|h| same_language(h, lang))),
        }
    }
}

pub struct Room {
    ctx: Arc<Context>,
    meeting: Arc<Meeting>,
    keeper: Arc<dyn Keeper>,
    rules: Rules,
    control: mpsc::UnboundedSender<Control>,
    packets: mpsc::Sender<Packet>,
    members: Vec<Member>,
    next_peer: u32,
    next_seat: u32,
    next_id: u64,
    lines: VecDeque<Line>,
    chat: VecDeque<Chat>,
    files: Vec<Kept>,
    log: Arc<Log>,
    speaking: Vec<PeerId>,
    empty_since: Option<Instant>,
    /// The picture a host put in front for everybody
    spotlight: Option<Spot>,
    /// Devices of co-hosts, for as long as the meeting runs
    cohosts: Vec<String>,
    /// Whether somebody is here who can open the door
    attended: bool,
    notes_at: Option<Instant>,
    letters: letters::Letters,
    looks: look::Looks,
    tries: Tries,
    /// What may still be translated and written for this meeting
    texts: Budget,
    closing: bool,
}

impl Room {
    pub fn spawn(ctx: Arc<Context>, keeper: Arc<dyn Keeper>, rules: Rules) -> Handle {
        let (control, control_rx) = mpsc::unbounded_channel();
        // About a second of video for a mid-size room.
        let (packets, packets_rx) = mpsc::channel(4096);
        let log = Arc::new(Log::default());
        let handle = Handle {
            control: control.clone(),
            log: log.clone(),
            meeting: Arc::default(),
        };
        handle.meeting.set_quietly(|words| {
            words.own = rules.glossary.clone();
            words.server = ctx.glossary.clone();
        });
        let room = Room {
            ctx,
            meeting: handle.meeting.clone(),
            keeper,
            rules,
            control,
            packets,
            members: Vec::new(),
            next_peer: 1,
            next_seat: 1,
            next_id: 1,
            lines: VecDeque::new(),
            chat: VecDeque::new(),
            files: vec![],
            log,
            speaking: Vec::new(),
            empty_since: Some(Instant::now()),
            spotlight: None,
            cohosts: vec![],
            attended: false,
            notes_at: None,
            letters: letters::Letters::default(),
            looks: look::Looks::default(),
            tries: Tries::default(),
            texts: Budget::new(TEXTS),
            closing: false,
        };
        tokio::spawn(room.run(control_rx, packets_rx));
        handle
    }

    async fn run(
        mut self,
        mut control: mpsc::UnboundedReceiver<Control>,
        mut packets: mpsc::Receiver<Packet>,
    ) {
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut ticks = 0u32;
        while !self.closing {
            let deadline = self.drive().min(self.turns());
            tokio::select! {
                biased;
                Some(message) = control.recv() => self.control(message),
                Some(packet) = packets.recv() => {
                    if let Some(peer) = self.member(packet.peer).and_then(Member::peer) {
                        peer.receive(&packet);
                    }
                }
                _ = tick.tick() => {
                    ticks = ticks.wrapping_add(1);
                    self.tick(ticks.is_multiple_of(3));
                }
                _ = tokio::time::sleep_until(deadline.into()) => {}
            }
        }
        self.send_letters();
        self.keeper.ended();
        self.log.close();
    }

    /// Lets every connection do its work, and passes on what comes out, until all are quiet.
    fn drive(&mut self) -> Instant {
        let mut events = Vec::new();
        loop {
            let now = Instant::now();
            let mut batch = Vec::new();
            for member in &mut self.members {
                let id = member.id;
                if let Some(peer) = member.peer() {
                    peer.drive(now, &mut events);
                    batch.extend(events.drain(..).map(|e| (id, e)));
                }
            }
            if batch.is_empty() {
                break;
            }
            for (id, event) in batch {
                self.media_event(id, event);
            }
        }
        let far = Instant::now() + Duration::from_millis(200);
        self.members
            .iter_mut()
            .filter_map(|m| m.peer().map(|p| p.deadline()))
            .fold(far, Instant::min)
    }

    fn member(&mut self, id: PeerId) -> Option<&mut Member> {
        self.members.iter_mut().find(|m| m.id == id)
    }

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    // ---- Sending -------------------------------------------------------------------------

    fn send(&mut self, id: PeerId, message: &ServerMessage) {
        let text = encode(message);
        if let Some(seat) = self.member(id).and_then(Member::seat) {
            push(seat, text);
        }
    }

    fn broadcast(&mut self, message: &ServerMessage) {
        let text = encode(message);
        for member in self.members.iter_mut().filter(|m| m.seated()) {
            if let Some(seat) = member.seat() {
                push(seat, text.clone());
            }
        }
    }

    fn announce(&mut self, id: PeerId) {
        if let Some(person) = self
            .members
            .iter()
            .find(|m| m.id == id && m.seated())
            .map(|m| m.person(&self.rules.allowed))
        {
            self.broadcast(&ServerMessage::Person(person));
        }
    }

    fn info(&self) -> RoomInfo {
        RoomInfo {
            id: self.rules.id.clone(),
            name: self.rules.name.clone(),
            locked: self.rules.locked,
            lobby: self.rules.lobby,
            has_password: self.keeper.has_password(),
            allowed: self.rules.allowed,
            spotlight: self.spotlight,
            created_at: self.rules.created_at,
        }
    }

    // ---- Coming and going ------------------------------------------------------------------

    fn control(&mut self, message: Control) {
        match message {
            Control::Join {
                hello,
                from,
                out,
                reply,
            } => {
                let seat = self.join(hello, from, out);
                let _ = reply.send(seat);
            }
            Control::Client { id, seat, message } => {
                let current = self
                    .member(id)
                    .and_then(Member::seat)
                    .is_some_and(|s| s.number == seat);
                if current {
                    self.client(id, message);
                }
            }
            Control::Gone { id, seat } => {
                let Some(current) = self.member(id).and_then(Member::seat) else {
                    return;
                };
                if current.number == seat {
                    self.disconnected(id, AWAY);
                }
            }
            Control::JoinAgent {
                name,
                lang,
                key,
                ip,
                hears,
                stop,
                reply,
            } => {
                let result = self.join_agent(name, &lang, key, ip, hears, stop);
                let _ = reply.send(result);
            }
            Control::AgentSpeaks { id, what } => self.agent_speaks(id, what),
            Control::AgentVoice { id, frame } => {
                let now = Instant::now();
                let Some(member) = self.member(id) else {
                    return;
                };
                let (ticks, talkspurt) = member.voice_clock.next(now);
                self.audio(id, Track::Mic, &frame, ticks, now, true, talkspurt);
            }
            Control::AgentChat { id, text } => drop(self.say(id, text, None)),
            Control::AgentWrites { id, text, reply } => drop(reply.send(self.say(id, text, None))),
            Control::AgentHand { id, up } => {
                if let Some(member) = self.member(id)
                    && member.gestured.take(1.0)
                {
                    member.raise(up);
                    self.announce(id);
                }
            }
            Control::AgentLook {
                agent,
                who,
                screen,
                reply,
            } => self.ask_look(agent, who, screen, reply),
            Control::LeaveAgent { id } => self.remove(id),
            Control::NewKeys => {
                // The next words go to interpreters with the new ones.
                let everybody = self.members.iter_mut();
                everybody.for_each(|m| m.speech.start_over());
                self.refresh();
            }
            Control::Stop { done } => {
                self.send_letters();
                drop(done);
            }
            Control::Speech {
                speaker,
                target,
                event,
            } => self.speech(speaker, target, event),
            Control::SpeechVoice {
                speaker,
                lang,
                frame,
            } => {
                self.interpreted(speaker, lang, frame);
            }
            Control::ChatTranslated { id, lang, text } => {
                let Some(chat) = self.chat.iter_mut().find(|c| c.id == id) else {
                    return;
                };
                chat.translations.insert(lang, text);
                let chat = chat.clone();
                self.broadcast(&ServerMessage::Chat(chat));
            }
            Control::Notes { to, result } => {
                let (text, error) = match result {
                    Ok(text) => (Some(text), None),
                    Err(error) => (None, Some(error)),
                };
                self.send(to, &ServerMessage::Notes { text, error });
            }
            Control::People { reply } => {
                let people = self
                    .members
                    .iter()
                    .filter(|m| m.seated())
                    .map(|m| m.person(&self.rules.allowed))
                    .collect();
                let _ = reply.send(people);
            }
            Control::Upload {
                pass,
                ip,
                size,
                reply,
            } => drop(reply.send(self.upload(&pass, ip, size))),
            Control::Uploaded { by, file, reply } => drop(reply.send(self.uploaded(by, file))),
            Control::File { pass, id, reply } => drop(reply.send(self.file(&pass, &id))),
        }
    }

    fn join(&mut self, hello: Hello, from: Origin, out: Outbox) -> (PeerId, u32) {
        self.next_seat += 1;
        let number = self.next_seat;
        if let Some(token) = hello.resume.as_deref()
            && let Some(member) = self.members.iter_mut().find(
                |m| matches!(&m.link, Link::Browser(s) if crate::same_secret(&s.resume, token)),
            )
        {
            let id = member.id;
            member.from = from;
            let seat = member.seat().expect("only browsers can resume");
            let _ = seat.out.try_send(encode(&ServerMessage::Removed {
                reason: Refusal::Elsewhere,
            }));
            seat.out = out;
            seat.number = number;
            seat.away = None;
            seat.peer = None;
            if !seat.waiting {
                self.here_again(id);
                self.welcome(id);
            } else {
                self.send_waiting(id);
            }
            return (id, number);
        }

        let id = PeerId(self.next_peer);
        self.next_peer += 1;
        let host = hello
            .host_key
            .as_deref()
            .is_some_and(|k| self.keeper.is_host(k));
        let device = moderation::device_hash(&self.rules.id, hello.device.as_deref());
        let cohost = !host && device.as_ref().is_some_and(|d| self.cohosts.contains(d));
        // Whoever hides which device they use is let in by a person once somebody is blocked.
        let hidden = device.is_none() && !self.rules.blocked.is_empty();
        let waiting = (self.rules.lobby || hidden) && !host && !cohost;
        let refusal = self
            .refusal(&hello, host, device.as_deref(), from.ip)
            .or_else(|| self.no_room(host, waiting, from.ip));
        if let Some(reason) = refusal {
            let _ = out.try_send(encode(&ServerMessage::Refused { reason }));
            return (id, number);
        }
        let lang = language(&hello.lang).expect("checked in refusal()");
        let spoken = hello.spoken.as_deref().and_then(language).unwrap_or(lang);
        let member = Member {
            id,
            name: clean(&hello.name, 60),
            role: match (host, cohost) {
                (true, _) => Role::Host,
                (_, true) => Role::Cohost,
                _ => Role::Guest,
            },
            lang,
            spoken,
            interpret: hello.interpret,
            captions: hello.captions,
            mic: false,
            camera: false,
            screen: false,
            recording: false,
            muted: None,
            hand: None,
            silenced: false,
            held: false,
            granted: vec![],
            device,
            weak: false,
            from,
            link: Link::Browser(Box::new(Seat {
                out,
                peer: None,
                number,
                resume: crate::secret(24),
                pass: Pass::new(),
                away: None,
                waiting,
                want: HashMap::new(),
            })),
            speech: Speech::new(),
            layers: [None; 3],
            simulcast: false,
            talking: None,
            voice_clock: VoiceClock::default(),
            wrote: (Instant::now(), 0),
            reacted: Budget::new(REACTIONS),
            gestured: Budget::new(GESTURES),
            noted: Budget::new(NOTES_PER_PERSON),
            mailed: Budget::new(letters::CODES_PER_PERSON),
        };
        self.members.push(member);
        self.empty_since = None;
        if waiting {
            self.send_waiting(id);
            self.knocking();
        } else {
            self.enter(id);
        }
        (id, number)
    }

    fn refusal(
        &mut self,
        hello: &Hello,
        host: bool,
        device: Option<&str>,
        ip: IpAddr,
    ) -> Option<Refusal> {
        if language(&hello.lang).is_none() || clean(&hello.name, 60).is_empty() {
            return Some(Refusal::Invalid);
        }
        if host {
            return None;
        }
        if self.is_blocked(device) {
            return Some(Refusal::Blocked);
        }
        if self.rules.locked {
            return Some(Refusal::Locked);
        }
        if !self.keeper.has_password() {
            return None;
        }
        // Also with the right one, or guessing could go on.
        if self.tries.each.left(ip) < 1.0 || self.tries.all.left() < 1.0 {
            return Some(Refusal::TooManyTries);
        }
        if !self.keeper.password_ok(hello.password.as_deref()) {
            if hello.password.is_some() {
                self.tries.each.take(ip, 1.0);
                self.tries.all.take(1.0);
            }
            return Some(Refusal::Password);
        }
        None
    }

    fn is_full(&self) -> bool {
        self.members.iter().filter(|m| m.seated()).count() >= self.ctx.max_participants
    }

    /// Nobody may keep the host out, neither guests nor a crowd at the door. Only hosts themselves
    /// count for hosts, since anybody can be one in a meeting of their own.
    fn no_room(&self, host: bool, waiting: bool, ip: IpAddr) -> Option<Refusal> {
        let full = if host {
            let hosts = self.members.iter().filter(|m| m.role == Role::Host);
            hosts.count() >= self.ctx.max_participants
        } else {
            let door = self.members.iter().filter(|m| !m.seated());
            let same = |m: &&Member| visitor(m.from.ip) == visitor(ip);
            self.is_full()
                || waiting
                    && (door.clone().count() >= DOOR
                        || door.filter(same).count() >= DOOR_PER_VISITOR)
        };
        full.then_some(Refusal::Full)
    }

    fn join_agent(
        &mut self,
        name: String,
        lang: &str,
        key: Option<String>,
        ip: IpAddr,
        hears: Option<mpsc::Sender<Heard>>,
        stop: mpsc::UnboundedSender<Stop>,
    ) -> Result<PeerId, Refusal> {
        let name = clean(&name, 60);
        let lang = language(lang).ok_or(Refusal::Invalid)?;
        if name.is_empty() {
            return Err(Refusal::Invalid);
        }
        // It may have become useless since it was checked.
        if key
            .as_ref()
            .is_some_and(|k| !self.keeper.knows_agent_key(k))
        {
            return Err(Refusal::Blocked);
        }
        if self.is_full() {
            return Err(Refusal::Full);
        }
        let id = PeerId(self.next_peer);
        self.next_peer += 1;
        self.members.push(Member {
            id,
            name,
            role: Role::Agent,
            lang,
            spoken: lang,
            interpret: false,
            captions: true,
            mic: true,
            camera: false,
            screen: false,
            recording: false,
            muted: None,
            hand: None,
            silenced: false,
            held: false,
            granted: vec![],
            device: None,
            weak: false,
            from: Origin {
                ip,
                paid_only: false,
            },
            link: Link::Agent {
                key,
                hears,
                stop,
                saying: None,
            },
            speech: Speech::new(),
            layers: [None; 3],
            simulcast: false,
            talking: None,
            voice_clock: VoiceClock::default(),
            wrote: (Instant::now(), 0),
            reacted: Budget::new(REACTIONS),
            gestured: Budget::new(GESTURES),
            noted: Budget::new(NOTES_PER_PERSON),
            mailed: Budget::new(letters::CODES_PER_PERSON),
        });
        self.empty_since = None;
        self.enter(id);
        Ok(id)
    }

    /// Someone takes their seat, right away or after the host let them in.
    fn enter(&mut self, id: PeerId) {
        self.keeper.entered();
        self.here_again(id);
        self.welcome(id);
        if let Some(person) = self
            .members
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.person(&self.rules.allowed))
        {
            self.log.push(Entry::Joined {
                id,
                name: person.name,
            });
        }
    }

    fn welcome(&mut self, id: PeerId) {
        let is_host = self.member(id).is_some_and(|m| m.role.manages());
        let (knocking, blocked, glossary) = if is_host {
            let glossary = self.rules.glossary.to_string();
            (self.knocks(), self.blocked_list(), glossary)
        } else {
            (vec![], vec![], String::new())
        };
        let keys = self
            .member(id)
            .and_then(Member::seat)
            .map(|s| (s.resume.clone(), s.pass.secret.clone()));
        if let Some((resume, pass)) = keys {
            let ai = self.ctx.ai();
            let message = ServerMessage::Welcome {
                id,
                resume,
                pass,
                room: self.info(),
                people: self
                    .members
                    .iter()
                    .filter(|m| m.seated())
                    .map(|m| m.person(&self.rules.allowed))
                    .collect(),
                lines: self.lines.iter().rev().take(200).rev().cloned().collect(),
                chat: self.chat.iter().cloned().collect(),
                features: Features {
                    speech: ai.speech.enabled(),
                    transcripts: ai.speech.transcribes(),
                    text: ai.text.enabled(),
                    mail: self.ctx.mail.is_some(),
                    files: self.ctx.files.largest(),
                },
                mail: self.mail_state(id),
                knocking,
                blocked,
                glossary,
            };
            let (peer, offer) = Peer::new(id, self.ctx.net.clone(), self.packets.clone());
            if let Some(member) = self.member(id) {
                member.layers = [None; 3];
                if let Some(seat) = member.seat() {
                    seat.peer = Some(Box::new(peer));
                }
            }
            for other in self.members.iter_mut().filter(|m| m.id != id) {
                if let Some(peer) = other.peer() {
                    peer.restarted(id);
                }
            }
            self.send(id, &message);
            self.send(id, &offer);
        }
        self.changed(id);
        self.tell_interpreters(id);
    }

    fn knocks(&self) -> Vec<Knock> {
        self.members
            .iter()
            .filter(|m| !m.seated())
            .map(|m| Knock {
                id: m.id,
                name: m.name.clone(),
            })
            .collect()
    }

    fn knocking(&mut self) {
        let message = ServerMessage::Knocking {
            people: self.knocks(),
        };
        for host in self.managers() {
            self.send(host, &message);
        }
    }

    fn remove(&mut self, id: PeerId) {
        let Some(index) = self.members.iter().position(|m| m.id == id) else {
            return;
        };
        self.left_for_good(id);
        self.close_line(id);
        self.hand_over(id);
        let member = self.members.remove(index);
        self.clear_unsent(Instant::now());
        if member.role == Role::Agent {
            self.log.dismiss(id, Refusal::Removed);
        }
        if member.seated() {
            self.broadcast(&ServerMessage::Left { id });
            self.log.push(Entry::Left {
                id,
                name: member.name.clone(),
            });
            self.check_spotlight();
            self.refresh();
        } else {
            self.knocking();
        }
        if self.members.is_empty() {
            self.empty_since = Some(Instant::now());
        }
    }

    fn end(&mut self) {
        self.broadcast(&ServerMessage::Removed {
            reason: Refusal::Ended,
        });
        self.members.clear();
        self.closing = true;
    }

    /// Something about a person changed that others can see or that affects routing.
    fn changed(&mut self, id: PeerId) {
        self.announce(id);
        self.refresh();
    }

    /// Recomputes who needs which streams and translations.
    fn refresh(&mut self) {
        self.watch_door();
        self.learn_names();
        // Their words stay in the transcript and the chat when they go, and this stays with them,
        // until the room is empty and forgets everything.
        let paid_only =
            self.meeting.paid_only() || self.members.iter().any(|m| m.seated() && m.from.paid_only);
        if self.meeting.set_paid_only(paid_only) {
            // The next words go to interpreters that may work for everybody here.
            let everybody = self.members.iter_mut();
            everybody.for_each(|m| m.speech.start_over());
        }
        let ai = self.ctx.ai();
        let engine = &ai.speech;
        let mut plans = Vec::new();
        if engine.enabled() {
            let lines_wanted = self
                .members
                .iter()
                .any(|m| m.seated() && (m.captions || matches!(m.link, Link::Agent { .. })));
            for speaker in self.members.iter().filter(|m| m.seated()) {
                let mut targets: Vec<Target> = self
                    .members
                    .iter()
                    .filter(|m| m.seated() && m.needs_interpreter(speaker))
                    .map(|m| Target::Lang(m.lang.into()))
                    .collect();
                targets.sort();
                targets.dedup();
                if targets.is_empty() && lines_wanted && engine.transcribes() {
                    targets.push(Target::Transcript);
                }
                plans.push((speaker.id, targets));
            }
        }
        for (id, targets) in plans {
            if let Some(member) = self.member(id) {
                member.speech.sessions.retain(|t, _| targets.contains(t));
                member.speech.targets = targets;
            }
        }

        let ids: Vec<_> = self
            .members
            .iter()
            .filter(|m| m.seated())
            .map(|m| m.id)
            .collect();
        for id in ids {
            self.sync(id);
        }
    }

    /// Models hear who is here, so that they get the names right.
    fn learn_names(&mut self) {
        let here = self.members.iter().filter(|m| m.seated());
        let names = glossary::names(here.map(|m| m.name.as_str()));
        self.meeting.set_quietly(|words| words.names = names);
    }

    fn sync(&mut self, id: PeerId) {
        let Some(me) = self.members.iter().find(|m| m.id == id) else {
            return;
        };
        let Link::Browser(seat) = &me.link else {
            return;
        };
        let mut wanted = Vec::new();
        for other in self.members.iter().filter(|m| m.id != id && m.seated()) {
            wanted.push((other.id, Track::Mic));
            if other.camera && seat.want.get(&other.id) != Some(&Quality::Off) {
                wanted.push((other.id, Track::Camera));
            }
            if other.screen {
                wanted.push((other.id, Track::Screen));
                wanted.push((other.id, Track::ScreenAudio));
            }
            if self.ctx.ai().speech.enabled() && me.needs_interpreter(other) {
                wanted.push((other.id, Track::Interpreter));
            }
        }
        let Some(peer) = self.member(id).and_then(Member::peer) else {
            return;
        };
        let messages = peer.sync(&wanted);
        for message in messages {
            self.send(id, &message);
        }
        self.allocate(id);
    }

    fn allocate(&mut self, id: PeerId) {
        let now = Instant::now();
        let alive: HashMap<PeerId, [bool; 3]> = self
            .members
            .iter()
            .map(|m| {
                let fresh =
                    |t: Option<Instant>| t.is_some_and(|t| now - t < Duration::from_secs(2));
                (m.id, m.layers.map(fresh))
            })
            .collect();
        let Some(seat) = self.member(id).and_then(Member::seat) else {
            return;
        };
        let Seat {
            peer: Some(peer),
            want,
            ..
        } = seat
        else {
            return;
        };
        peer.allocate(
            |id| want.get(&id).copied().unwrap_or(Quality::Low),
            |id| alive.get(&id).copied().unwrap_or_default(),
        );
        for ((source, track), layer) in peer.wanted_keyframes(now) {
            self.keyframe(source, track, layer);
        }
    }

    fn keyframe(&mut self, source: PeerId, track: Track, layer: usize) {
        let Some(member) = self.member(source) else {
            return;
        };
        let simulcast = member.simulcast && track == Track::Camera;
        if let Some(peer) = member.peer() {
            peer.request_keyframe(track, layer, simulcast);
        }
    }

    /// Keeps the seat for so long, in case the same browser comes back.
    fn disconnected(&mut self, id: PeerId, hold: Duration) {
        let Some(seat) = self.member(id).and_then(Member::seat) else {
            return;
        };
        if seat.waiting {
            return self.remove(id);
        }
        vacate(seat, hold);
        self.lost(id);
        self.changed(id);
    }

    // ---- Messages from the app ---------------------------------------------------------------

    fn client(&mut self, id: PeerId, message: ClientMessage) {
        let allowed = self.rules.allowed;
        let Some(member) = self.member(id) else {
            return;
        };
        let seated = member.seated();
        let host = member.role.manages();
        let owner = member.role == Role::Host;
        match message {
            ClientMessage::Ping => self.send(id, &ServerMessage::Pong),
            ClientMessage::Leave => self.remove(id),
            ClientMessage::Away => self.disconnected(id, RELOAD),
            _ if !seated => {}
            ClientMessage::Join(_) => {}
            ClientMessage::Answer { sdp } => {
                let Some(peer) = member.peer() else { return };
                match peer.answer(&sdp) {
                    Ok(()) => self.sync(id),
                    Err(e) => tracing::warn!("answer from {id:?} was refused: {e}"),
                }
            }
            ClientMessage::Candidate { candidate } => {
                if let Some(peer) = member.peer() {
                    peer.candidate(&candidate);
                }
            }
            ClientMessage::Media {
                mic,
                camera,
                screen,
                recording,
            } => {
                let may = member.may_all(&allowed);
                let refused: Vec<_> = [
                    (mic && !may.mic, Power::Mic),
                    (camera && !may.camera, Power::Camera),
                    (screen && !may.screen, Power::Screen),
                ]
                .into_iter()
                .filter_map(|(no, what)| no.then_some(what))
                .collect();
                let (mic, camera, screen) =
                    (mic && may.mic, camera && may.camera, screen && may.screen);
                if mic {
                    member.held = false;
                    member.muted = None;
                } else if member.mic {
                    member.muted = Some(Instant::now());
                }
                (member.mic, member.camera, member.screen) = (mic, camera, screen);
                member.recording = recording && host;
                let recorded = member.recording;
                if !camera {
                    member.layers = [None; 3];
                }
                self.letters.recorded |= recorded;
                self.changed(id);
                self.check_spotlight();
                for what in refused {
                    self.send(
                        id,
                        &ServerMessage::Stopped {
                            what,
                            by: String::new(),
                        },
                    );
                }
            }
            ClientMessage::Language {
                lang,
                spoken,
                interpret,
            } => {
                let Some(lang) = language(&lang) else { return };
                member.lang = lang;
                member.spoken = spoken.as_deref().and_then(language).unwrap_or(lang);
                member.interpret = interpret;
                member.speech.heard = None;
                self.letters.speaks(id, lang);
                self.changed(id);
                self.tell_interpreters(id);
            }
            ClientMessage::Captions { on } => {
                member.captions = on;
                self.refresh();
            }
            ClientMessage::View { want } => {
                if let Some(seat) = member.seat() {
                    seat.want = want.into_iter().take(200).collect();
                    self.sync(id);
                }
            }
            ClientMessage::Chat { text, file } => {
                let may = match file {
                    Some(_) => member.may_send(&allowed),
                    None => member.may(Power::Chat, &allowed),
                };
                if may {
                    self.say(id, text, file);
                }
            }
            ClientMessage::React { emoji } if member.reacted.take(1.0) => {
                let emoji: String = emoji.chars().take(8).collect();
                self.broadcast(&ServerMessage::Reaction { id, emoji });
            }
            ClientMessage::Hand { up } if member.gestured.take(1.0) => {
                member.raise(up);
                self.announce(id);
            }
            ClientMessage::Rename { name } if member.gestured.take(1.0) => {
                let name = clean(&name, 60);
                if !name.is_empty() {
                    member.name = name;
                    self.learn_names();
                    self.announce(id);
                }
            }
            ClientMessage::React { .. }
            | ClientMessage::Hand { .. }
            | ClientMessage::Rename { .. } => {}
            ClientMessage::Notes => self.notes(id),
            ClientMessage::MailCode { .. }
            | ClientMessage::MailProve { .. }
            | ClientMessage::MailStop => self.mail(id, message),
            // Saying the same again is not worth a message to everybody.
            ClientMessage::Weak { on } => {
                if std::mem::replace(&mut member.weak, on) != on {
                    self.announce(id);
                }
            }
            ClientMessage::Looked { token, image } => self.looked(id, token, image),
            ClientMessage::DeleteChat { id: chat } => self.delete_chat(id, chat),
            _ if !host => {}
            ClientMessage::AgentKey => {
                let key = self.keeper.new_agent_key();
                self.send(id, &ServerMessage::AgentKey { key: Some(key) });
                // Too many keys make the oldest one useless.
                self.check_agent_keys();
            }
            ClientMessage::Admit { id: guest, ok } => {
                let full = self.is_full();
                let Some(seat) = self.member(guest).and_then(Member::seat) else {
                    return;
                };
                if !seat.waiting {
                    return;
                }
                if ok && !full {
                    seat.waiting = false;
                    self.enter(guest);
                    self.knocking();
                } else {
                    self.send(
                        guest,
                        &ServerMessage::Refused {
                            reason: if ok { Refusal::Full } else { Refusal::Denied },
                        },
                    );
                    self.remove(guest);
                }
            }
            // Co-hosts help while the host is there. Ending the meeting stays with the host.
            ClientMessage::End if owner => self.end(),
            message => self.moderate(id, message),
        }
    }

    /// Returns whether people can read it.
    fn say(&mut self, id: PeerId, text: String, file: Option<String>) -> bool {
        let text: String = text.trim().chars().take(MAX_CHAT_CHARS).collect();
        let chat_id = self.id();
        let Some(member) = self
            .member(id)
            .filter(|_| !text.is_empty() || file.is_some())
        else {
            return false;
        };
        if member.wrote.0.elapsed() > CHAT_WINDOW {
            member.wrote = (Instant::now(), 0);
        }
        member.wrote.1 += 1;
        if member.wrote.1 > CHAT_PER_WINDOW {
            return false;
        }
        let (ip, name, lang) = (member.from.ip, member.name.clone(), member.spoken);
        let file = match file {
            Some(file) => match self.attach(id, &file) {
                Some(file) => Some(file),
                None => return false,
            },
            None => None,
        };
        let chat = Chat {
            id: chat_id,
            from: id,
            name,
            at: now_ms(),
            text,
            lang: lang.into(),
            translations: BTreeMap::new(),
            file,
        };
        self.broadcast(&ServerMessage::Chat(chat.clone()));
        self.log.push(Entry::Chat {
            id: chat_id,
            from: id,
            name: chat.name.clone(),
            text: chat.text.clone(),
            file: chat.file.as_ref().map(|f| Attachment {
                name: f.name.clone(),
                mime: f.mime,
                size: f.size,
            }),
        });
        if self.ctx.ai().text.enabled() && !chat.text.is_empty() {
            let mut langs: Vec<&'static str> = self
                .members
                .iter()
                .filter(|m| m.seated() && matches!(m.link, Link::Browser(_)))
                .map(|m| m.lang)
                .filter(|l| !same_language(l, &chat.lang))
                .collect();
            langs.sort();
            langs.dedup();
            for lang in langs {
                let glossary = self.meeting.hints(lang).only_in(&chat.text).prompt();
                let length = chat.text.chars().count() + glossary.chars().count();
                let cost = length.div_ceil(TEXT_CHARS) as f64;
                // Without a budget everybody reads the original.
                if !self.may_write(ip, cost) {
                    break;
                }
                let (ctx, control, text) =
                    (self.ctx.clone(), self.control.clone(), chat.text.clone());
                let meeting = self.meeting.clone();
                tokio::spawn(async move {
                    let ai = ctx.ai();
                    let translated = ai.text.translate(&meeting, &text, lang, &glossary);
                    match translated.await {
                        Ok(text) => {
                            let lang = lang.to_string();
                            let _ = control.send(Control::ChatTranslated {
                                id: chat_id,
                                lang,
                                text,
                            });
                        }
                        Err(e) => tracing::warn!("chat translation: {e:#}"),
                    }
                });
            }
        }
        self.chat.push_back(chat);
        if self.chat.len() > MAX_CHAT
            && let Some(gone) = self.chat.pop_front()
        {
            self.forget_file(&gone);
        }
        true
    }

    /// Whether the text models may do this much more for a visitor in this meeting.
    fn may_write(&mut self, ip: IpAddr, cost: f64) -> bool {
        self.texts.left() >= cost && self.ctx.texts.take(ip, cost) && self.texts.take(cost)
    }

    /// What the notes are about
    fn for_notes(&self, part: Option<&letters::Part>) -> String {
        let (lines, chats) = self.said(part);
        let lines = lines
            .rev()
            .map(|l| format!("{}: {}\n", l.name, l.text.trim()));
        let chats = chats.rev().filter(|c| !c.text.is_empty());
        let chats = chats.map(|c| format!("{} (chat): {}\n", c.name, c.text));
        newest(lines, NOTES_SPEECH) + &newest(chats, NOTES_CHAT)
    }

    fn notes(&mut self, id: PeerId) {
        let text = self.for_notes(None);
        let cost = notes_cost(&text);
        let hurry = self.notes_at.is_some_and(|t| t.elapsed() < NOTES_PAUSE);
        let Some(member) = self.member(id) else {
            return;
        };
        let (lang, ip) = (member.lang, member.from.ip);
        if hurry || !member.noted.take(1.0) || !self.may_write(ip, cost) {
            let (text, error) = (None, Some("busy".to_string()));
            return self.send(id, &ServerMessage::Notes { text, error });
        }
        self.notes_at = Some(Instant::now());
        let (ctx, control) = (self.ctx.clone(), self.control.clone());
        let meeting = self.meeting.clone();
        tokio::spawn(async move {
            let result = if text.is_empty() {
                Err("empty".to_string())
            } else {
                ctx.ai()
                    .text
                    .notes(&meeting, &text, lang)
                    .await
                    .map_err(|e| {
                        tracing::warn!("meeting notes: {e:#}");
                        "failed".to_string()
                    })
            };
            let _ = control.send(Control::Notes { to: id, result });
        });
    }

    // ---- Media ---------------------------------------------------------------------------------

    fn media_event(&mut self, id: PeerId, event: Event) {
        match event {
            Event::MediaData(data) => {
                let track = self
                    .member(id)
                    .and_then(Member::peer)
                    .and_then(|p| p.uplink.track(data.mid));
                match track {
                    Some(track) if track.is_video() => self.video(id, track, data),
                    Some(track) => {
                        let level = data.ext_vals.audio_level.unwrap_or(-127);
                        let loud = level > -45;
                        let start = data.audio_start_of_talk_spurt;
                        let ticks = data.time.numer();
                        self.audio(id, track, &data.data, ticks, data.network_time, loud, start);
                    }
                    None => {}
                }
            }
            Event::KeyframeRequest(request) => {
                let source = self
                    .member(id)
                    .and_then(Member::peer)
                    .and_then(|p| p.source_of(request.mid));
                if let Some(((source, track), layer)) = source {
                    self.keyframe(source, track, layer);
                }
            }
            _ => {}
        }
    }

    fn video(&mut self, id: PeerId, track: Track, data: MediaData) {
        let layer = data
            .rid
            .and_then(|rid| LAYERS.iter().position(|l| rid.to_string().trim_end() == *l))
            .unwrap_or(0);
        let Some(member) = self.member(id) else {
            return;
        };
        let mut new_layer = false;
        if track == Track::Camera {
            member.simulcast = data.rid.is_some();
            new_layer = member.layers[layer].is_none();
            member.layers[layer] = Some(data.network_time);
        }
        // Frames may come a moment before the message that says so. The next complete picture is
        // asked for as soon as somebody may see them.
        if !member.shows(track) {
            return;
        }
        let frame = Frame {
            source: (id, track),
            layer,
            ticks: data.time.numer(),
            at: data.network_time,
            data: &data.data,
            keyframe: data.is_keyframe(),
            contiguous: data.contiguous,
            talkspurt: false,
        };
        for other in self.members.iter_mut().filter(|m| m.id != id) {
            if let Some(peer) = other.peer() {
                peer.forward(&frame);
            }
        }
        if new_layer {
            let ids: Vec<_> = self.members.iter().map(|m| m.id).collect();
            ids.into_iter().for_each(|id| self.allocate(id));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn audio(
        &mut self,
        id: PeerId,
        track: Track,
        data: &Arc<[u8]>,
        ticks: u64,
        at: Instant,
        loud: bool,
        talkspurt: bool,
    ) {
        let allowed = self.rules.allowed;
        if track == Track::Mic
            && self
                .member(id)
                .is_none_or(|m| m.held || m.silenced || !m.may(Power::Mic, &allowed))
        {
            return;
        }
        if track == Track::ScreenAudio && self.member(id).is_none_or(|m| !m.shows(track)) {
            return;
        }
        let frame = Frame {
            source: (id, track),
            layer: 0,
            ticks,
            at,
            data,
            keyframe: true,
            contiguous: true,
            talkspurt,
        };
        for other in self.members.iter_mut().filter(|m| m.id != id) {
            if let Some(peer) = other.peer() {
                peer.forward(&frame);
            }
        }
        if track != Track::Mic {
            return;
        }
        let rate = self.ctx.ai().speech.rate;
        let listening = self
            .members
            .iter()
            .any(|m| matches!(m.link, Link::Agent { hears: Some(_), .. }));
        let Some(index) = self.members.iter().position(|m| m.id == id) else {
            return;
        };
        let member = &mut self.members[index];
        if !member.mic && member.muted.is_none_or(|t| at > t + LAST_PACKETS) {
            return;
        }
        if loud {
            member.talking = Some(at);
        }
        if member.speech.targets.is_empty() && !listening {
            return;
        }
        // Another provider can want another rate, also a moment before we hear about its keys.
        let fits = |d: &SpeechDecoder| d.rate == rate;
        if !member.speech.decoder.as_ref().is_some_and(fits) {
            member.speech.start_over();
            member.speech.decoder = SpeechDecoder::new(rate).ok();
        }
        let Some(pcm) = member.speech.decoder.as_mut().and_then(|d| d.decode(data)) else {
            return;
        };
        let pcm: Arc<[i16]> = pcm.into();
        for other in self.members.iter().filter(|m| m.id != id) {
            if let Link::Agent {
                hears: Some(tx), ..
            } = &other.link
            {
                let _ = tx.try_send(Heard {
                    speaker: id,
                    pcm: pcm.clone(),
                    rate,
                });
            }
        }
        let speech = &mut self.members[index].speech;
        let gate = speech.gate.push(&pcm, tokio::time::Instant::now());
        if speech.gate.is_loud() {
            let length = Duration::from_secs(1) * pcm.len() as u32 / rate;
            speech.turn.loud(Instant::now(), length);
        }
        self.feed(index, gate, pcm);
    }

    /// Sends speech to the sessions that need it. Silence stays here.
    fn feed(&mut self, index: usize, gate: Gate, pcm: Arc<[i16]>) {
        let ai = self.ctx.ai();
        let (engine, meeting) = (&ai.speech, &self.meeting);
        let member = &mut self.members[index];
        let id = member.id;
        let speech = &mut member.speech;
        match gate {
            Gate::Closed => {
                speech.preroll.push_back(pcm);
                if speech.preroll.len() > PREROLL {
                    speech.preroll.pop_front();
                }
            }
            Gate::JustClosed => speech.pause(),
            Gate::Opened | Gate::Open => {
                for target in &speech.targets {
                    let session = speech.sessions.entry(target.clone()).or_insert_with(|| {
                        open_session(engine, meeting, &self.control, id, target.clone())
                    });
                    for early in &speech.preroll {
                        let _ = session.input.try_send(Input::Audio(early.clone()));
                    }
                    let _ = session.input.try_send(Input::Audio(pcm.clone()));
                }
                speech.preroll.clear();
            }
        }
    }

    // ---- Interpreting ----------------------------------------------------------------------------

    fn speech(&mut self, speaker: PeerId, target: Target, event: translate::Event) {
        let Some(member) = self.member(speaker) else {
            return;
        };
        let speech = &mut member.speech;
        let Some(session) = speech.sessions.get_mut(&target) else {
            return;
        };
        match event {
            translate::Event::Audio(pcm) => {
                if let Some(voice) = &session.voice {
                    let _ = voice.send(VoiceIn::Pcm(pcm));
                }
            }
            translate::Event::State(state) => {
                session.state = state;
                self.tell_listeners(speaker, &target);
            }
            translate::Event::Source { text, lang } => {
                if !speech.writes_source(&target) {
                    return;
                }
                let known = speech.heard.is_some();
                if let Some(lang) = lang.filter(|l| speech.heard.as_ref() != Some(l)) {
                    speech.heard = Some(lang);
                    if known || member_heard_differs(member) {
                        let targets: Vec<_> = member.speech.sessions.keys().cloned().collect();
                        targets.iter().for_each(|t| self.tell_listeners(speaker, t));
                    }
                }
                self.write(speaker, None, &text);
                if let Some(member) = self.member(speaker) {
                    member.speech.turn.write(&text, Instant::now());
                }
            }
            translate::Event::Translation { text } => {
                if let Target::Lang(lang) = target {
                    self.write(speaker, Some(lang), &text);
                }
            }
        }
    }

    fn tell_listeners(&mut self, speaker: PeerId, target: &Target) {
        let Target::Lang(lang) = target else { return };
        let Some(from) = self.members.iter().find(|m| m.id == speaker) else {
            return;
        };
        let message = from.interpreter(target);
        let listeners: Vec<_> = self
            .members
            .iter()
            .filter(|m| m.lang == lang && m.needs_interpreter(from))
            .map(|m| m.id)
            .collect();
        for id in listeners {
            self.send(id, &message);
        }
    }

    /// Interpreters that already work for others in this language are no news to them, but are to
    /// somebody who just came or changed the language.
    fn tell_interpreters(&mut self, id: PeerId) {
        let Some(me) = self.members.iter().find(|m| m.id == id) else {
            return;
        };
        let target = Target::Lang(me.lang.into());
        let working = self.members.iter().filter(|from| {
            from.seated()
                && me.needs_interpreter(from)
                && from.speech.sessions.contains_key(&target)
        });
        let messages: Vec<_> = working.map(|from| from.interpreter(&target)).collect();
        for message in &messages {
            self.send(id, message);
        }
    }

    fn interpreted(&mut self, speaker: PeerId, lang: String, frame: Arc<[u8]>) {
        let now = Instant::now();
        let target = Target::Lang(lang.clone());
        let Some(from) = self.members.iter_mut().find(|m| m.id == speaker) else {
            return;
        };
        let Some(session) = from.speech.sessions.get_mut(&target) else {
            return;
        };
        let (ticks, talkspurt) = session.clock.next(now);
        let frame = Frame {
            source: (speaker, Track::Interpreter),
            layer: 0,
            ticks,
            at: now,
            data: &frame,
            keyframe: true,
            contiguous: true,
            talkspurt,
        };
        for member in self.members.iter_mut().filter(|m| m.lang == lang) {
            if let Some(peer) = member.peer() {
                peer.forward(&frame);
            }
        }
    }

    /// Adds words to the speaker's current line. `lang` is set for translated words.
    fn write(&mut self, speaker: PeerId, lang: Option<String>, text: &str) {
        let now = Instant::now();
        let Some(index) = self.members.iter().position(|m| m.id == speaker) else {
            return;
        };
        let speech = &self.members[index].speech;
        // Translations run behind. Their last sentence belongs to the line that has the original.
        let behind = speech
            .closed
            .filter(|(_, at)| lang.is_some() && now - *at < LAG)
            .and_then(|(id, _)| self.lines.iter().rev().find(|l| l.id == id))
            .filter(|line| {
                let done = lang.as_ref().and_then(|l| line.translations.get(l));
                done.map_or(0, |t| sentences(t)) < sentences(&line.text)
            })
            .map(|line| line.id);
        let late = behind.is_some()
            || lang.is_some()
                && speech.line.is_none()
                && now - speech.touched < Duration::from_secs(6);
        let line_id = match behind.or(speech.line) {
            Some(id) => id,
            // A translation often finishes after its speaker did.
            None if late && self.lines.iter().any(|l| l.speaker == speaker) => {
                self.lines
                    .iter()
                    .rev()
                    .find(|l| l.speaker == speaker)
                    .expect("just checked")
                    .id
            }
            None => {
                let id = self.id();
                let member = &mut self.members[index];
                member.speech.line = Some(id);
                self.lines.push_back(Line {
                    id,
                    speaker,
                    name: member.name.clone(),
                    at: now_ms(),
                    until: now_ms(),
                    text: String::new(),
                    lang: None,
                    translations: BTreeMap::new(),
                    done: false,
                });
                if self.lines.len() > MAX_LINES {
                    self.lines.pop_front();
                }
                id
            }
        };
        if !late {
            self.members[index].speech.touched = now;
        }
        let heard = self.members[index].speech.heard.clone();
        let Some(line) = self.lines.iter_mut().rev().find(|l| l.id == line_id) else {
            return;
        };
        match lang {
            Some(lang) => continue_text(line.translations.entry(lang).or_default(), text),
            None => {
                continue_text(&mut line.text, text);
                line.lang = heard;
            }
        }
        line.until = now_ms();
        let full = line.text.chars().count() > 220
            && line
                .text
                .trim_end()
                .ends_with(['.', '!', '?', '。', '؟', '…']);
        let line = line.clone();
        self.broadcast(&ServerMessage::Line(line));
        if full {
            self.close_line(speaker);
        }
    }

    fn close_line(&mut self, speaker: PeerId) {
        let Some(member) = self.member(speaker) else {
            return;
        };
        let Some(id) = member.speech.line.take() else {
            return;
        };
        member.speech.closed = Some((id, Instant::now()));
        let Some(line) = self.lines.iter_mut().rev().find(|l| l.id == id) else {
            return;
        };
        line.done = true;
        let line = line.clone();
        self.broadcast(&ServerMessage::Line(line));
    }

    // ---- Housekeeping --------------------------------------------------------------------------------

    fn tick(&mut self, slow: bool) {
        let now = Instant::now();
        let mut over = Vec::new();
        for member in &mut self.members {
            if member.muted.is_some_and(|t| now > t + LAST_PACKETS) {
                member.muted = None;
                if member.speech.gate.close() {
                    member.speech.pause();
                }
            }
            if member.speech.gate.is_open()
                && member.speech.gate.expire(tokio::time::Instant::now()) == Gate::JustClosed
            {
                member.speech.pause();
            }
            let patience = if member.speech.gate.is_open() {
                LINE_LONGEST_PAUSE
            } else {
                LINE_PAUSE
            };
            if member.speech.line.is_some() && now - member.speech.touched > patience {
                over.push(member.id);
            }
        }
        over.into_iter().for_each(|id| self.close_line(id));
        self.check_looks(now);

        let speaking: Vec<_> = self
            .members
            .iter()
            .filter(|m| {
                m.talking
                    .is_some_and(|t| now - t < Duration::from_millis(500))
            })
            .map(|m| m.id)
            .collect();
        if speaking != self.speaking {
            self.speaking = speaking.clone();
            self.broadcast(&ServerMessage::Speaking { ids: speaking });
        }
        if !slow {
            return;
        }
        self.check_letters(now);
        let ids: Vec<_> = self.members.iter().map(|m| m.id).collect();
        ids.into_iter().for_each(|id| self.allocate(id));

        let gone: Vec<_> = self
            .members
            .iter()
            .filter(|m| matches!(&m.link, Link::Browser(s) if s.away.is_some_and(|t| now > t)))
            .map(|m| m.id)
            .collect();
        gone.into_iter().for_each(|id| self.remove(id));
        self.clear_unsent(now);
        if self.empty_since.is_some_and(|t| now - t > EMPTY) {
            self.closing = true;
        }
    }
}

impl Speech {
    fn new() -> Self {
        Self {
            gate: SpeechGate::new(),
            decoder: None,
            preroll: VecDeque::new(),
            targets: Vec::new(),
            sessions: BTreeMap::new(),
            scribe: None,
            heard: None,
            line: None,
            touched: Instant::now(),
            closed: None,
            turn: Turn::default(),
        }
    }

    /// Other interpreters take over, and they can want another sample rate.
    fn start_over(&mut self) {
        self.sessions.clear();
        self.decoder = None;
        self.preroll.clear();
    }

    fn pause(&mut self) {
        for session in self.sessions.values() {
            let _ = session.input.try_send(Input::Pause);
        }
    }

    /// Every session hears the same words, so only one of them writes them down. It keeps the job
    /// while it is live: sessions connect at different moments, and a change of writer in the
    /// middle of a sentence would write that sentence twice.
    fn writes_source(&mut self, target: &Target) -> bool {
        let busy = self
            .scribe
            .as_ref()
            .and_then(|t| self.sessions.get(t))
            .is_some_and(|s| s.state == State::Live);
        if !busy {
            self.scribe = Some(target.clone());
        }
        self.scribe.as_ref() == Some(target)
    }
}

fn notes_cost(text: &str) -> f64 {
    10.0 + (text.chars().count() / (5 * TEXT_CHARS)) as f64
}

/// The newest of these texts, in their order, with at most this many characters.
fn newest(texts: impl Iterator<Item = String>, mut most: usize) -> String {
    let fits = |text: &String| {
        let length = text.chars().count();
        let fits = length <= most;
        most = most.saturating_sub(length);
        fits
    };
    let mut kept: Vec<_> = texts.take_while(fits).collect();
    kept.reverse();
    kept.concat()
}

/// Adds the next words. After a pause a provider starts a new sentence without the space before it.
fn continue_text(text: &mut String, more: &str) {
    let mut end = text.chars().rev();
    let ended = matches!(end.next(), Some('.' | '!' | '?' | '…'))
        // The point of an initial, as in "U.S.", ends nothing.
        && end.by_ref().take(2).filter(|c| c.is_alphanumeric()).count() == 2;
    if ended && more.starts_with(char::is_uppercase) {
        text.push(' ');
    }
    text.push_str(more);
}

/// How many sentences have ended in this text. A point inside a number or a name does not count.
fn sentences(text: &str) -> usize {
    let mut chars = text.chars().peekable();
    let mut count = 0;
    while let Some(c) = chars.next() {
        let ends = match c {
            '。' | '！' | '？' | '؟' | '।' => true,
            '.' | '!' | '?' | '…' => chars.peek().is_none_or(|n| n.is_whitespace()),
            _ => false,
        };
        count += usize::from(ends);
    }
    count
}

fn member_heard_differs(member: &Member) -> bool {
    member
        .speech
        .heard
        .as_deref()
        .is_some_and(|h| !same_language(h, member.spoken))
}

fn open_session(
    engine: &Engine,
    meeting: &Arc<Meeting>,
    control: &mpsc::UnboundedSender<Control>,
    speaker: PeerId,
    target: Target,
) -> Session {
    let voice = match &target {
        Target::Lang(lang) => {
            let (control, lang) = (control.clone(), lang.clone());
            Some(spawn_voice(move |frame| {
                let frame = frame.as_ref().into();
                let lang = lang.clone();
                control
                    .send(Control::SpeechVoice {
                        speaker,
                        lang,
                        frame,
                    })
                    .is_ok()
            }))
        }
        Target::Transcript => None,
    };
    let control = control.clone();
    let key = target.clone();
    let input = engine.open(meeting, target, move |event| {
        let _ = control.send(Control::Speech {
            speaker,
            target: key.clone(),
            event,
        });
    });
    Session {
        input,
        voice,
        state: State::Connecting,
        clock: VoiceClock::default(),
    }
}

fn encode(message: &ServerMessage) -> Utf8Bytes {
    serde_json::to_string(message)
        .expect("messages always serialize")
        .into()
}

/// A browser that cannot keep up is disconnected. It comes back and gets the current state.
fn push(seat: &mut Seat, text: Utf8Bytes) {
    if seat.away.is_none() && seat.out.try_send(text).is_err() {
        vacate(seat, AWAY);
    }
}

/// Lets go of the connection, and nothing that still comes from it counts. Real ones begin at 1.
fn vacate(seat: &mut Seat, hold: Duration) {
    (seat.out, _) = mpsc::channel(1);
    seat.number = 0;
    seat.away = Some(Instant::now() + hold);
    seat.peer = None;
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Names end up on other people's screens. Control characters and direction overrides could
/// make one name look like another.
pub fn clean(text: &str, max: usize) -> String {
    let bad = |c: char| {
        c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
    };
    let text: String = text.chars().filter(|c| !bad(*c)).collect();
    text.trim().chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_sentence_gets_its_space() {
        let joined = |parts: &[&str]| {
            let mut text = String::new();
            parts.iter().for_each(|p| continue_text(&mut text, p));
            text
        };
        assert_eq!(joined(&["All done.", "Perfect."]), "All done. Perfect.");
        assert_eq!(joined(&["Tamam mı?", "İyi."]), "Tamam mı? İyi.");
        assert_eq!(joined(&["All done.", " Perfect."]), "All done. Perfect.");
        assert_eq!(joined(&["It is 13.", "50 now"]), "It is 13.50 now");
        assert_eq!(joined(&["The U.", "S. team"]), "The U.S. team");
        assert_eq!(joined(&["はい。", "そうです。"]), "はい。そうです。");
    }

    #[test]
    fn sentences_are_counted_in_any_script() {
        assert_eq!(sentences("The price is 3.50 at example.com"), 0);
        assert_eq!(sentences("Really?! Yes. It is 3.50."), 3);
        assert_eq!(sentences("はい。そうです。"), 2);
        assert_eq!(sentences("Bitti… Peki"), 1);
    }

    #[test]
    fn one_session_writes_the_original_words_until_it_is_gone() {
        let [en, ja] = ["en", "ja"].map(|l| Target::Lang(l.into()));
        let mut speech = Speech::new();
        for target in [&en, &ja] {
            let session = Session {
                input: mpsc::channel(1).0,
                voice: None,
                state: State::Connecting,
                clock: VoiceClock::default(),
            };
            speech.sessions.insert(target.clone(), session);
        }
        // Japanese connects first and starts the sentence. English follows a moment later.
        speech.sessions.get_mut(&ja).unwrap().state = State::Live;
        assert!(speech.writes_source(&ja));
        speech.sessions.get_mut(&en).unwrap().state = State::Live;
        assert!(!speech.writes_source(&en));
        assert!(speech.writes_source(&ja));
        // Its last listener leaves, so somebody else has to take over.
        speech.sessions.remove(&ja);
        assert!(speech.writes_source(&en));
    }
}
