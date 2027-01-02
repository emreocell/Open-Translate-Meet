//! Live speech translation.
//!
//! One session carries one speaker into one language. Everybody who listens in that language
//! shares it, so cost grows with languages, not with people.

mod bridge;
pub(crate) mod gemini;
mod openai;
mod slots;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use futures_util::{SinkExt, StreamExt};
use http::Request;
use serde::Serialize;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

use crate::config::{Config, SpeechProvider};
use crate::glossary::Hints;
use crate::pool::{LaneState, Pool, Trouble, Turn};
pub use slots::Meeting;
use slots::{Slot, Slots};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Target {
    /// Translate into this language
    Lang(String),
    /// Everybody shares a language, so only write down what is said
    Transcript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Connecting,
    Live,
    /// The provider refused or is unreachable. The session keeps retrying
    Failed,
    /// The server is at its session limit
    Busy,
    /// Somebody is here for whom only paid keys may work, and there is none
    Unavailable,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    State(State),
    /// 24 kHz mono PCM
    Audio(Vec<i16>),
    /// Words the speaker said, in order
    Source {
        text: String,
        lang: Option<String>,
    },
    /// The same words, translated
    Translation {
        text: String,
    },
}

pub enum Input {
    Audio(Arc<[i16]>),
    /// The speaker paused
    Pause,
}

/// What a provider sends us, once decoded.
#[derive(Debug, PartialEq)]
enum Reply {
    Ready,
    Event(Event),
    /// The provider is about to close. Open a new connection
    Renew,
    Error(String),
}

/// How one provider talks, with one key. The socket itself is handled by `run`.
trait Dialect: Send + Sync {
    /// Sample rate it wants
    fn rate(&self) -> u32 {
        16_000
    }
    /// How much audio goes into one message
    fn chunk(&self) -> Duration {
        Duration::from_millis(100)
    }
    /// Whether its limits count minutes only, so that a key is fine again soon
    fn limits_by_the_minute(&self) -> bool {
        false
    }
    /// Whether it can write down what is said without translating it
    fn transcribes(&self) -> bool {
        true
    }
    /// Whether it works with a free key, which some countries exclude
    fn free(&self) -> bool {
        false
    }
    fn request(&self, target: &Target) -> anyhow::Result<Request<()>>;
    /// First messages on a new connection. Where a provider takes no glossary, the hints stay out
    fn hello(&self, target: &Target, hints: &Hints) -> Vec<Message>;
    /// Some providers accept audio only after they confirmed the setup
    fn waits_for_ready(&self) -> bool;
    fn audio(&self, pcm: &[i16]) -> Message;
    /// Marks a pause, so the model finishes its sentence
    fn pause(&self) -> Vec<Message>;
    fn decode(&self, message: &Message) -> Vec<Reply>;
}

type Talker = Box<dyn Dialect>;

pub struct Engine {
    /// Sample rate that sessions take, which is the one the first provider wants
    pub rate: u32,
    /// One line for people, such as `gemini with 3 keys, then openai`
    pub summary: String,
    pool: Arc<Pool<Talker>>,
    slots: Arc<Slots>,
}

impl Engine {
    pub fn new(config: &Config) -> anyhow::Result<Self> {
        let mut lanes: Vec<(Talker, String, usize)> = Vec::new();
        let mut summary = Vec::new();
        for (rank, provider) in config.speech_providers().into_iter().enumerate() {
            // Model, address and voice belong to the first provider. The others use their defaults.
            let first = rank == 0;
            let own_key = config.speech_key.clone().filter(|_| first);
            let url = config.speech_url.clone().filter(|_| first);
            let model = config.speech_model.clone().filter(|_| first);
            let (name, dialects): (&str, Vec<Talker>) = match provider {
                SpeechProvider::Gemini => {
                    let keys = match own_key {
                        Some(key) => vec![(key, true)],
                        None => config.gemini_keys(),
                    };
                    let voice = &config.speech_voice;
                    let make = |(key, free)| -> Talker {
                        Box::new(gemini::Gemini::new(
                            url.clone(),
                            model.clone(),
                            voice.clone(),
                            key,
                            free,
                        ))
                    };
                    anyhow::ensure!(
                        !keys.is_empty(),
                        "speech provider gemini needs GEMINI_API_KEY"
                    );
                    ("gemini", keys.into_iter().map(make).collect())
                }
                SpeechProvider::Openai => {
                    let keys = match own_key {
                        Some(key) => vec![key],
                        None => config.openai_api_key.clone(),
                    };
                    let make = |key| -> Talker {
                        Box::new(openai::OpenAi::new(url.clone(), model.clone(), key))
                    };
                    anyhow::ensure!(
                        !keys.is_empty(),
                        "speech provider openai needs OPENAI_API_KEY"
                    );
                    ("openai", keys.into_iter().map(make).collect())
                }
                SpeechProvider::Bridge => {
                    let url = config.speech_url.clone();
                    let url = url.context("speech provider bridge needs OTM_SPEECH_URL")?;
                    let key = config.speech_key.clone();
                    ("bridge", vec![Box::new(bridge::Bridge { url, key })])
                }
                SpeechProvider::None => continue,
            };
            summary.push(match dialects.len() {
                1 => name.to_string(),
                n => format!("{name} with {n} keys"),
            });
            for (n, dialect) in dialects.into_iter().enumerate() {
                // Paid keys of a provider step in before the next provider does.
                let rank = 2 * rank + usize::from(!dialect.free());
                lanes.push((dialect, format!("{name} key {}", n + 1), rank));
            }
        }
        Ok(Self {
            rate: lanes.first().map_or(16_000, |(d, ..)| d.rate()),
            summary: summary.join(", then "),
            pool: Pool::new(lanes),
            slots: Slots::new(config.max_sessions),
        })
    }

    pub fn enabled(&self) -> bool {
        !self.pool.is_empty()
    }

    /// Whether people can be interpreted for whom free keys may not be used
    pub fn has_paid(&self) -> bool {
        self.pool.iter().any(|d| !d.free())
    }

    pub fn lane(&self, key: &str) -> Option<LaneState> {
        self.pool.state(key)
    }

    /// Sessions that run on a key now
    pub fn sessions(&self, key: &str) -> usize {
        self.pool.busy(key)
    }

    pub fn transcribes(&self) -> bool {
        self.pool.iter().any(|d| d.transcribes())
    }

    /// Starts a session. It ends when the returned sender is dropped.
    pub fn open(
        &self,
        meeting: &Arc<Meeting>,
        target: Target,
        emit: impl Fn(Event) + Send + Sync + 'static,
    ) -> mpsc::Sender<Input> {
        // Ten seconds of 20 ms frames. Older speech would be useless by the time it arrives.
        let (tx, rx) = mpsc::channel(500);
        let session = Session {
            pool: self.pool.clone(),
            rate: self.rate,
            meeting: meeting.clone(),
            target,
            emit,
        };
        tokio::spawn(session.run(rx, self.slots.clone()));
        tx
    }
}

struct Session<E> {
    pool: Arc<Pool<Talker>>,
    /// Sample rate of the audio we are given
    rate: u32,
    meeting: Arc<Meeting>,
    target: Target,
    emit: E,
}

/// Speech that waits for a connection.
#[derive(Default)]
struct Waiting {
    pcm: Vec<i16>,
    /// The speaker paused after it, and the provider does not know yet
    paused: bool,
}

enum End {
    /// The room no longer needs this session
    Finished,
    /// Nobody spoke for a while. Reconnect when they do
    Idle,
    Renew,
    Failed(String),
}

impl<E: Fn(Event) + Send + Sync + 'static> Session<E> {
    const IDLE: Duration = Duration::from_secs(45);
    const CONNECT: Duration = Duration::from_secs(12);
    /// How long a connection that is about to close may still finish a sentence
    const FAREWELL: Duration = Duration::from_secs(30);
    /// Time for the last words of a translation after its speaker paused
    const LAST_WORDS: Duration = Duration::from_secs(4);
    /// Time to answer when somebody else could take over
    const CONNECT_OR_MOVE_ON: Duration = Duration::from_secs(5);

    async fn run(self, mut rx: mpsc::Receiver<Input>, slots: Arc<Slots>) {
        let mut backoff = Duration::from_millis(500);
        let mut pending = Waiting::default();
        // Keys that failed since the last one that worked
        let mut tried: Vec<usize> = Vec::new();
        let fits = |d: &Talker| {
            (self.target != Target::Transcript || d.transcribes())
                && !(self.meeting.paid_only() && d.free())
        };
        loop {
            if pending.pcm.is_empty() {
                pending.paused = false;
                match rx.recv().await {
                    Some(Input::Audio(pcm)) => pending.pcm.extend_from_slice(&pcm),
                    Some(Input::Pause) => continue,
                    None => return,
                }
            }
            // Without a key for this meeting, a place would be taken from another one for nothing.
            if !self.pool.iter().any(fits) {
                (self.emit)(Event::State(State::Unavailable));
                return;
            }
            // Keys can begin to rest while nobody speaks. They come back, so this does too.
            if !self.pool.has_next(fits, &tried) {
                tried.clear();
                pending = Waiting::default();
                if !self.back_off(&mut rx, &mut backoff).await {
                    return;
                }
                continue;
            }
            let Some(slot) = slots.take(&self.meeting) else {
                (self.emit)(Event::State(State::Busy));
                pending = Waiting::default();
                if !self.discard(&mut rx, Duration::from_secs(5)).await {
                    return;
                }
                continue;
            };
            let Some(turn) = self.pool.next(fits, &tried) else {
                continue;
            };
            (self.emit)(Event::State(State::Connecting));
            let started = Instant::now();
            tried.push(turn.at);
            let others = self.pool.has_next(fits, &tried);
            let end = self.connected(&mut rx, &mut pending, slot, &turn, others);
            match end.await {
                End::Finished => return,
                End::Idle | End::Renew => {
                    tried.clear();
                    backoff = Duration::from_millis(500);
                }
                End::Failed(reason) => {
                    let key = turn.name();
                    tracing::warn!(target = ?self.target, key, "speech session: {reason}");
                    let trouble = Trouble::of(&reason);
                    turn.failed_with(match turn.with().limits_by_the_minute() {
                        true => trouble.by_the_minute(),
                        false => trouble,
                    });
                    if started.elapsed() > Duration::from_secs(30) {
                        backoff = Duration::from_millis(500);
                        tried = vec![turn.at];
                    }
                    drop(turn);
                    // Somebody else takes over with what the speaker said in the meantime.
                    if self.pool.has_next(fits, &tried) {
                        continue;
                    }
                    tried.clear();
                    pending = Waiting::default();
                    if !self.back_off(&mut rx, &mut backoff).await {
                        return;
                    }
                }
            }
        }
    }

    /// No key works right now. Waits a little longer each time. False when the session is over.
    async fn back_off(&self, rx: &mut mpsc::Receiver<Input>, backoff: &mut Duration) -> bool {
        (self.emit)(Event::State(State::Failed));
        let wait = *backoff;
        *backoff = (wait * 2).min(Duration::from_secs(20));
        self.discard(rx, wait).await
    }

    /// Waits without letting old audio pile up. False when the session is over.
    async fn discard(&self, rx: &mut mpsc::Receiver<Input>, wait: Duration) -> bool {
        let deadline = sleep(wait);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                _ = &mut deadline => return true,
                input = rx.recv() => if input.is_none() { return false },
            }
        }
    }

    async fn connected(
        &self,
        rx: &mut mpsc::Receiver<Input>,
        pending: &mut Waiting,
        slot: Slot,
        turn: &Turn<Talker>,
        others: bool,
    ) -> End {
        let dialect = turn.with();
        let patience = if others {
            Self::CONNECT_OR_MOVE_ON
        } else {
            Self::CONNECT
        };
        // Samples per message
        let size = self.rate as usize * dialect.chunk().as_millis() as usize / 1000;
        let audio = |pcm: &[i16]| dialect.audio(&resample(pcm, self.rate, dialect.rate()));
        let request = match dialect.request(&self.target) {
            Ok(request) => request,
            Err(e) => return End::Failed(e.to_string()),
        };
        let connect = timeout(patience, tokio_tungstenite::connect_async(request));
        let mut socket = match connect.await {
            Ok(Ok((socket, _))) => socket,
            // The URL can hold a key, and some errors print it. Name the kind of error only.
            Ok(Err(e)) => return End::Failed(describe(&e)),
            Err(_) => return End::Failed("timed out while connecting".into()),
        };
        let mut words = self.meeting.words();
        let lang = match &self.target {
            Target::Lang(lang) => Some(lang.as_str()),
            Target::Transcript => None,
        };
        let told = dialect.hello(&self.target, &words.borrow_and_update().hints(lang));
        for message in &told {
            if let Err(e) = socket.send(message.clone()).await {
                return End::Failed(describe(&e));
            }
        }
        let mut ready = !dialect.waits_for_ready();
        if ready {
            turn.worked();
            (self.emit)(Event::State(State::Live));
        }
        let mut last_audio = Instant::now();
        let ready_by = Instant::now() + patience;
        // Set once the provider announced that it will close, or has to hear of another glossary
        let mut renew_by: Option<Instant> = None;
        // Set while the speaker is silent
        let mut paused: Option<Instant> = None;
        loop {
            while ready && pending.pcm.len() >= size {
                let rest = pending.pcm.split_off(size);
                let chunk = std::mem::replace(&mut pending.pcm, rest);
                if let Err(e) = socket.send(audio(&chunk)).await {
                    return End::Failed(describe(&e));
                }
            }
            if ready && std::mem::take(&mut pending.paused) {
                paused = Some(Instant::now());
                if !pending.pcm.is_empty() {
                    let mut chunk = std::mem::take(&mut pending.pcm);
                    chunk.resize(size, 0);
                    let _ = socket.send(audio(&chunk)).await;
                }
                for message in dialect.pause() {
                    let _ = socket.send(message).await;
                }
            }
            let idle_at = last_audio + Self::IDLE;
            let renew_at = renew_by.map(|by| paused.map_or(by, |p| by.min(p + Self::LAST_WORDS)));
            tokio::select! {
                input = rx.recv() => match input {
                    Some(Input::Audio(pcm)) => {
                        last_audio = Instant::now();
                        slot.heard();
                        paused = None;
                        pending.paused = false;
                        pending.pcm.extend_from_slice(&pcm);
                    }
                    Some(Input::Pause) => pending.paused = true,
                    None => {
                        let _ = socket.close(None).await;
                        return End::Finished;
                    }
                },
                message = socket.next() => match message {
                    // It said goodbye before, so this is no failure.
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None if renew_by.is_some() => {
                        return End::Renew;
                    }
                    Some(Ok(Message::Close(frame))) => {
                        let why = frame
                            .map(|f| format!("closed by provider: {} {}", f.code, f.reason))
                            .unwrap_or_else(|| "closed by provider".into());
                        return End::Failed(why);
                    }
                    Some(Ok(message)) => {
                        for reply in dialect.decode(&message) {
                            match reply {
                                Reply::Ready if !ready => {
                                    ready = true;
                                    turn.worked();
                                    (self.emit)(Event::State(State::Live));
                                }
                                Reply::Ready => {}
                                Reply::Event(event) => (self.emit)(event),
                                Reply::Renew => {
                                    renew_by.get_or_insert(Instant::now() + Self::FAREWELL);
                                }
                                Reply::Error(e) => return End::Failed(e),
                            }
                        }
                    }
                    Some(Err(e)) => return End::Failed(describe(&e)),
                    None => return End::Failed("connection lost".into()),
                },
                _ = tokio::time::sleep_until(renew_at.unwrap_or(idle_at)), if renew_at.is_some() => {
                    // What the speaker said since the last message goes to the next connection.
                    let _ = socket.close(None).await;
                    return End::Renew;
                }
                // Providers hear of the glossary only at the start. This sentence still ends here.
                Ok(()) = words.changed() => {
                    let hints = words.borrow_and_update().hints(lang);
                    if dialect.hello(&self.target, &hints) != told {
                        renew_by.get_or_insert(Instant::now() + Self::FAREWELL);
                    }
                }
                // Another meeting has none. What was just said waits for the next free place.
                () = slot.wanted_back() => {
                    let _ = socket.close(None).await;
                    return End::Renew;
                }
                _ = tokio::time::sleep_until(idle_at) => {
                    pending.pcm.clear();
                    let _ = socket.close(None).await;
                    return End::Idle;
                }
                _ = tokio::time::sleep_until(ready_by), if !ready => {
                    return End::Failed("provider did not confirm the setup".into());
                }
            }
        }
    }
}

pub(crate) fn describe(e: &tokio_tungstenite::tungstenite::Error) -> String {
    use tokio_tungstenite::tungstenite::Error;
    match e {
        Error::Http(response) => format!("provider answered HTTP {}", response.status()),
        Error::Io(e) => format!("network: {}", e.kind()),
        Error::Tls(_) => "TLS handshake failed".into(),
        Error::ConnectionClosed | Error::AlreadyClosed => "connection closed".into(),
        Error::Url(_) => "invalid provider URL".into(),
        _ => "WebSocket protocol error".into(),
    }
}

pub(crate) fn request_with_auth(url: &str, bearer: Option<&str>) -> anyhow::Result<Request<()>> {
    let mut request = url
        .into_client_request()
        .map_err(|_| anyhow::anyhow!("invalid provider URL"))?;
    if let Some(key) = bearer {
        let value = format!("Bearer {key}").parse()?;
        request
            .headers_mut()
            .insert(http::header::AUTHORIZATION, value);
    }
    Ok(request)
}

pub(crate) fn json(value: serde_json::Value) -> Message {
    Message::text(value.to_string())
}

pub(crate) fn parse(message: &Message) -> Option<serde_json::Value> {
    match message {
        Message::Text(text) => serde_json::from_str(text).ok(),
        // Gemini sends its JSON in binary frames.
        Message::Binary(data) => serde_json::from_slice(data).ok(),
        _ => None,
    }
}

fn decode_pcm(data: &str) -> Option<Event> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    Some(Event::Audio(crate::audio::pcm_from_bytes(&bytes)))
}

fn encode_pcm(pcm: &[i16]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(crate::audio::pcm_to_bytes(pcm))
}

/// Enough for speech that goes to a provider with another rate than the first one.
pub(crate) fn resample(pcm: &[i16], from: u32, to: u32) -> std::borrow::Cow<'_, [i16]> {
    if from == to || pcm.is_empty() {
        return pcm.into();
    }
    let at = |i: usize| i32::from(pcm[i.min(pcm.len() - 1)]);
    // Going down, a little smoothing keeps high tones from coming back as noise.
    let soft = |i: usize| match to < from {
        true => (at(i.saturating_sub(1)) + 2 * at(i) + at(i + 1)) / 4,
        false => at(i),
    };
    let (from, to) = (from as usize, to as usize);
    let sample = |n: usize| {
        let (i, part) = (n * from / to, (n * from % to) as i32);
        let to = to as i32;
        ((soft(i) * (to - part) + soft(i + 1) * part) / to) as i16
    };
    (0..pcm.len() * to / from).map(sample).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_meeting_that_no_key_may_serve_takes_no_place() {
        // No place is free, and it must not even ask for one.
        let file = "GEMINI_API_KEY=free\nOTM_MAX_SESSIONS=0";
        let engine = Engine::new(&crate::config::tests::load(file, &[], &[])).unwrap();
        let meeting = Arc::new(Meeting::default());
        for (paid_only, state) in [(false, State::Busy), (true, State::Unavailable)] {
            meeting.set_paid_only(paid_only);
            let (emit, mut events) = mpsc::unbounded_channel();
            let input = engine.open(&meeting, Target::Lang("tr".into()), move |event| {
                let _ = emit.send(event);
            });
            input.send(Input::Audio(vec![0; 320].into())).await.unwrap();
            assert_eq!(events.recv().await, Some(Event::State(state)));
        }
    }

    #[test]
    fn resampling_keeps_length_pitch_and_loudness() {
        let tone = |rate: u32| -> Vec<i16> {
            let step = 440.0 * std::f32::consts::TAU / rate as f32;
            let samples = (0..rate / 10).map(|i| (i as f32 * step).sin() * 9000.0);
            samples.map(|s| s as i16).collect()
        };
        for (from, to) in [(16_000, 24_000), (24_000, 16_000)] {
            let (got, want) = (resample(&tone(from), from, to).into_owned(), tone(to));
            assert_eq!(got.len(), want.len());
            // The very last sample has no neighbor to lean on.
            let pairs = got.iter().zip(&want).rev().skip(1);
            let off = pairs.map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off.unwrap() < 400, "{from} to {to}: {off:?}");
        }
        assert_eq!(*resample(&[1, 2], 16_000, 16_000), [1, 2]);
    }
}
