//! What an agent says, one thing after the other. Each ends with a note in the log about how it
//! went, and what cannot be spoken goes to the chat, so nobody waits for an answer in silence.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;

use crate::audio::{VOICE_RATE, VoiceIn};
use crate::room::log::{Entry, Outcome};
use crate::room::{Context, Control, Handle, PeerId};
use crate::voice::{Reading, Stage};

/// Longer texts bore people. Two thousand characters take more than two minutes.
const LONGEST: usize = 2000;
/// More than this many unspoken texts means that nobody can follow any more.
const MOST: usize = 20;

pub const SILENCED: &str = "A host silenced you, so nobody hears you. Do not try again until a \
    host allows it. You can keep listening, and write with send_chat if somebody asks you to.";

/// Why an agent has to be quiet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Somebody talked over this one
    Interrupted {
        say_id: u64,
    },
    Silenced,
    /// It asked for that itself, after this many texts
    Cleared {
        last: u64,
    },
}

struct Text {
    say_id: u64,
    text: String,
    asked: Instant,
}

/// The mouth of one agent. Its work ends when this is dropped and the agent has left.
pub struct Speaker {
    texts: mpsc::UnboundedSender<Text>,
    stop: mpsc::UnboundedSender<Stop>,
    last: Arc<AtomicU64>,
    waiting: Arc<watch::Sender<usize>>,
}

/// Everything the mouth needs to know about its agent
pub struct Owner {
    pub ctx: Arc<Context>,
    pub handle: Handle,
    pub peer: PeerId,
    pub lang: &'static str,
    pub voice: mpsc::UnboundedSender<VoiceIn>,
    /// Frames of 20 ms that this agent has played
    pub played: Arc<AtomicU64>,
}

impl Speaker {
    pub fn spawn(
        owner: Owner,
        stop: mpsc::UnboundedSender<Stop>,
        stops: mpsc::UnboundedReceiver<Stop>,
    ) -> Self {
        let (texts, rx) = mpsc::unbounded_channel();
        let waiting = Arc::new(watch::Sender::new(0));
        let last = Arc::new(AtomicU64::new(0));
        tokio::spawn(owner.run(rx, stops, last.clone(), waiting.clone()));
        Self {
            texts,
            stop,
            last,
            waiting,
        }
    }

    /// Queues a text and returns its number.
    pub fn say(&self, text: &str) -> Result<u64, String> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > LONGEST {
            return Err(format!(
                "text must have between 1 and {LONGEST} characters. Shorter is better"
            ));
        }
        if *self.waiting.borrow() >= MOST {
            return Err("you have a lot to say already. Listen first".into());
        }
        let say_id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        self.waiting.send_modify(|n| *n += 1);
        let _ = self.texts.send(Text {
            say_id,
            text: text.into(),
            asked: Instant::now(),
        });
        Ok(say_id)
    }

    /// Stops talking and drops everything that waits.
    pub fn clear(&self) {
        let last = self.last.load(Ordering::Relaxed);
        let _ = self.stop.send(Stop::Cleared { last });
    }

    /// Waits until everything is said.
    pub async fn finished(&self, at_most: Duration) {
        let mut waiting = self.waiting.subscribe();
        let _ = tokio::time::timeout(at_most, waiting.wait_for(|n| *n == 0)).await;
    }
}

struct Aloud<'a> {
    owner: &'a Owner,
    text: &'a Text,
    /// Frames that were played before this text
    before: u64,
    sounded: bool,
}

impl Stage for Aloud<'_> {
    fn play(&mut self, pcm: Vec<i16>) {
        if !self.sounded {
            self.sounded = true;
            let Text {
                say_id,
                text,
                asked,
            } = self.text;
            let after_ms = asked.elapsed().as_millis() as u64;
            tracing::debug!(agent = self.owner.peer.0, say_id, after_ms, "first sound");
            self.owner.control(Control::AgentSpeaks {
                id: self.owner.peer,
                what: Some((*say_id, text.clone())),
            });
        }
        let _ = self.owner.voice.send(VoiceIn::Pcm(pcm));
    }

    fn clear(&mut self) {
        let _ = self.owner.voice.send(VoiceIn::Clear);
    }

    fn played(&self) -> u64 {
        let frames = self.owner.played.load(Ordering::Relaxed) - self.before;
        frames * u64::from(VOICE_RATE / 50)
    }
}

impl Owner {
    async fn run(
        self,
        mut texts: mpsc::UnboundedReceiver<Text>,
        mut stops: mpsc::UnboundedReceiver<Stop>,
        last: Arc<AtomicU64>,
        waiting: Arc<watch::Sender<usize>>,
    ) {
        // Texts up to this number are not spoken any more, and why
        let mut quiet: Option<(u64, Stop)> = None;
        let until = |stop: Stop| match stop {
            Stop::Cleared { last } => Some((last, stop)),
            _ => Some((last.load(Ordering::Relaxed), stop)),
        };
        loop {
            let text = tokio::select! {
                biased;
                stop = stops.recv() => {
                    match stop {
                        // Its text ended just before.
                        Some(Stop::Interrupted { .. }) => {}
                        Some(stop) => quiet = until(stop),
                        None => return,
                    }
                    continue;
                }
                text = texts.recv() => match text {
                    Some(text) => text,
                    None => return,
                },
            };
            if let Some((_, stop)) = quiet.filter(|(last, _)| text.say_id <= *last) {
                self.stopped(text.say_id, stop, String::new());
                waiting.send_modify(|n| *n -= 1);
                continue;
            }
            let stage = Aloud {
                owner: &self,
                text: &text,
                before: self.played.load(Ordering::Relaxed),
                sounded: false,
            };
            let mut reading = Reading::new(&text.text, stage);
            // Dropping the voice cancels it at the provider, too.
            let end = tokio::select! {
                biased;
                stop = stopped(&mut stops, text.say_id) => match stop {
                    Some(stop) => Err(stop),
                    None => return,
                },
                result = self.aloud(&mut reading) => Ok(result),
            };
            match end {
                Ok(result) => self.report(&text, &reading, &result).await,
                Err(stop) => {
                    let heard = reading.heard().to_string();
                    reading.stage.clear();
                    self.stopped(text.say_id, stop, heard);
                    quiet = until(stop);
                }
            }
            if reading.stage.sounded {
                let id = self.peer;
                self.control(Control::AgentSpeaks { id, what: None });
            }
            waiting.send_modify(|n| *n -= 1);
        }
    }

    /// Returns when the last word has been played.
    async fn aloud(&self, reading: &mut Reading<Aloud<'_>>) -> anyhow::Result<Option<String>> {
        let ai = self.ctx.ai();
        let route = ai
            .voices
            .speak(reading, self.lang, &self.handle.meeting, &ai.speech)
            .await?;
        let (done, finished) = oneshot::channel();
        let _ = self.voice.send(VoiceIn::Done(done));
        finished
            .await
            .map_err(|_| anyhow::anyhow!("not all of it was played"))?;
        Ok(route)
    }

    fn control(&self, message: Control) {
        let _ = self.handle.control.send(message);
    }

    async fn report(
        &self,
        text: &Text,
        reading: &Reading<Aloud<'_>>,
        result: &anyhow::Result<Option<String>>,
    ) {
        match result {
            Ok(route) => self.log(text.say_id, Outcome::Finished, None, route.clone(), None),
            Err(e) => {
                tracing::warn!("speech for an agent: {e:#}");
                let heard = reading.sounded().then(|| reading.heard().to_string());
                let (reply, written) = oneshot::channel();
                self.control(Control::AgentWrites {
                    id: self.peer,
                    text: text.text.clone(),
                    reply,
                });
                let note = Some(self.excuse(written.await.unwrap_or(false)));
                self.log(text.say_id, Outcome::Failed, heard, None, note);
            }
        }
    }

    /// Tells an agent why it was not heard, and what to do now.
    fn excuse(&self, written: bool) -> String {
        let why = unavailable(&self.ctx).unwrap_or_else(|| "Your voice failed this time.".into());
        if !written {
            return format!(
                "{why} The chat takes no more from you right now either, so nobody got this text. \
                 Say less, and wait half a minute."
            );
        }
        format!(
            "{why} People read this text in the chat instead, so do not say or send it again. \
             Just go on: listen, and answer with say as usual."
        )
    }

    fn stopped(&self, say_id: u64, stop: Stop, heard: String) {
        let note = match stop {
            Stop::Interrupted { .. } => {
                "Somebody spoke while you talked, so you stopped. Listen to what they say."
            }
            Stop::Silenced => SILENCED,
            Stop::Cleared { .. } => "You stopped it yourself.",
        };
        let note = Some(note.to_string());
        self.log(say_id, Outcome::Interrupted, Some(heard), None, note);
    }

    fn log(
        &self,
        say_id: u64,
        result: Outcome,
        heard: Option<String>,
        route: Option<String>,
        note: Option<String>,
    ) {
        tracing::debug!(agent = self.peer.0, say_id, ?result, "said");
        self.handle.log.push(Entry::Speech {
            id: self.peer,
            say_id,
            result,
            heard,
            route,
            note,
        });
    }
}

/// Why agents have no voice right now, if so.
pub fn unavailable(ctx: &Context) -> Option<String> {
    let voices = &ctx.ai().voices;
    if !voices.enabled() {
        return Some("This server has no voice for agents.".into());
    }
    let minutes = voices.spent()?.as_secs().div_ceil(60);
    let wait = match minutes {
        ..=1 => "a minute".into(),
        2..=90 => format!("{minutes} minutes"),
        _ => format!("{} hours", minutes.div_ceil(60)),
    };
    Some(format!(
        "Your voice is unavailable for about {wait}, because its limit is used up."
    ))
}

/// Waits for a reason to stop. An interruption counts only for the text that was being spoken.
async fn stopped(stops: &mut mpsc::UnboundedReceiver<Stop>, current: u64) -> Option<Stop> {
    loop {
        match stops.recv().await? {
            Stop::Interrupted { say_id } if say_id != current => {}
            stop => return Some(stop),
        }
    }
}
