//! Whose turn it is. AI agents get a person's words when that person is done, long before the
//! caption line closes, and they stop talking when a person speaks up.

use std::time::{Duration, Instant};

use super::{Entry, Link, PeerId, Room, continue_text};
use crate::say::Stop;
use crate::voice::words;

/// The words of one speaker that no agent has seen yet, and when to hand them over.
#[derive(Default)]
pub struct Turn {
    pending: String,
    /// When the first and the last of these words arrived
    begun: Option<Instant>,
    written: Option<Instant>,
    /// When this person was last heard
    loud: Option<Instant>,
    handed: Option<Instant>,
    /// How long this person spoke, and what, since an agent started to talk
    over: Duration,
    over_words: String,
}

#[derive(Debug, PartialEq)]
pub struct Said {
    pub text: String,
    /// The same person goes on with what the last piece began
    pub continues: bool,
    /// Between the last loud voice and now
    pub after: Duration,
}

impl Turn {
    /// Silence that ends a turn, when the words sound finished and when they do not
    const DONE: Duration = Duration::from_millis(800);
    const THINKING: Duration = Duration::from_millis(1500);
    /// The transcript runs behind the voice. The last words need this long without news.
    const SETTLED: Duration = Duration::from_millis(500);
    /// Noise can look like a voice that never ends, so without new words the turn is over anyway.
    const LONGEST: Duration = Duration::from_millis(2500);
    /// Words that follow this soon belong to what was said before.
    const SAME: Duration = Duration::from_secs(4);
    /// Somebody who talks without a pause is passed on sentence by sentence from here on.
    const LONG: usize = 600;
    /// Speaking this long over an agent is no cough and no "mhm"
    const OVER: Duration = Duration::from_millis(600);
    /// A pause that starts the count for `OVER` again
    const GAP: Duration = Duration::from_secs(1);

    pub fn loud(&mut self, now: Instant, length: Duration) {
        if self.loud.is_none_or(|t| now - t > Self::GAP) {
            self.over = Duration::ZERO;
        }
        self.over += length;
        self.loud = Some(now);
    }

    pub fn write(&mut self, text: &str, now: Instant) {
        if !has_words(&self.pending) {
            self.begun = Some(now);
        }
        continue_text(&mut self.pending, text);
        continue_text(&mut self.over_words, text);
        self.written = Some(now);
    }

    /// When the words can go out, if nothing else happens until then.
    pub fn due(&self) -> Option<Instant> {
        let written = self.written.filter(|_| has_words(&self.pending))?;
        let finished = finished(&self.pending);
        if finished && self.pending.chars().count() > Self::LONG {
            return Some(written);
        }
        let silence = if finished { Self::DONE } else { Self::THINKING };
        let silent = self.loud.map_or(written, |t| t + silence);
        Some(
            silent
                .max(written + Self::SETTLED)
                .min(written + Self::LONGEST),
        )
    }

    pub fn take(&mut self, now: Instant) -> Option<Said> {
        if !has_words(&self.pending) {
            return None;
        }
        let begun = self.begun.unwrap_or(now);
        let continues = self
            .handed
            .replace(now)
            .is_some_and(|t| begun.saturating_duration_since(t) < Self::SAME);
        Some(Said {
            // A point that came late belongs to the last piece.
            text: std::mem::take(&mut self.pending)
                .trim_start_matches(|c: char| c.is_whitespace() || ".,!?…。".contains(c))
                .trim_end()
                .to_string(),
            continues,
            after: self
                .loud
                .map_or(Duration::ZERO, |t| now.saturating_duration_since(t)),
        })
    }

    /// An agent starts to talk. What people say from now on answers it, or interrupts it.
    fn listens(&mut self) {
        (self.over, self.handed) = (Duration::ZERO, None);
        self.over_words.clear();
    }

    /// Whether this person speaks over an agent that is saying one of these texts. A microphone
    /// that picks up the agent from a loudspeaker hears the agent's own words.
    fn interrupts<'a>(&self, own: impl Iterator<Item = &'a str>) -> bool {
        if self.over < Self::OVER {
            return false;
        }
        let heard = words(&self.over_words);
        if heard.is_empty() {
            return false;
        }
        let own: Vec<_> = own.flat_map(words).collect();
        let echo = heard.iter().filter(|w| own.contains(w)).count();
        echo * 3 < heard.len() * 2
    }
}

fn has_words(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

fn finished(text: &str) -> bool {
    text.trim_end()
        .trim_end_matches(['"', '\'', '\u{201D}', '\u{2019}', '\u{BB}', ')', '\u{300D}'])
        .ends_with([
            '.', '?', '!', '\u{2026}', '\u{3002}', '\u{FF1F}', '\u{FF01}', '\u{61F}', '\u{964}',
        ])
}

impl Room {
    /// Hands over the turns that have ended and stops agents that somebody talks over. Returns
    /// when to look again.
    pub(super) fn turns(&mut self) -> Instant {
        let now = Instant::now();
        let mut next = now + Duration::from_millis(200);
        let mut over = Vec::new();
        for member in &self.members {
            match member.speech.turn.due() {
                Some(due) if due <= now => over.push(member.id),
                Some(due) => next = next.min(due),
                None => {}
            }
        }
        over.into_iter().for_each(|id| self.hand_over(id));
        self.interruptions();
        next
    }

    /// Everything this person said that agents have not seen yet goes into the log.
    pub(super) fn hand_over(&mut self, id: PeerId) {
        let Some(member) = self.members.iter_mut().find(|m| m.id == id) else {
            return;
        };
        let Some(said) = member.speech.turn.take(Instant::now()) else {
            return;
        };
        let after_ms = said.after.as_millis() as u64;
        tracing::debug!(speaker = id.0, after_ms, "a turn ended");
        self.log.push(Entry::Said {
            id,
            name: member.name.clone(),
            lang: member.speech.heard.clone(),
            text: said.text,
            continues: said.continues,
        });
    }

    /// An agent starts to say something, or is done with it.
    pub(super) fn agent_speaks(&mut self, id: PeerId, what: Option<(u64, String)>) {
        let starts = what.is_some();
        let Some(member) = self.members.iter_mut().find(|m| m.id == id) else {
            return;
        };
        if let Link::Agent { saying, .. } = &mut member.link {
            *saying = what;
        }
        if starts {
            self.members
                .iter_mut()
                .for_each(|m| m.speech.turn.listens());
        } else if member.speech.gate.close() {
            // Its interpreters need not wait to see whether more comes.
            member.speech.pause();
        }
    }

    fn interruptions(&mut self) {
        let mut stops = Vec::new();
        for agent in &self.members {
            let Link::Agent {
                saying: Some((say_id, text)),
                ..
            } = &agent.link
            else {
                continue;
            };
            let people = self
                .members
                .iter()
                .filter(|m| matches!(m.link, Link::Browser(_)) && m.speech.turn.over >= Turn::OVER);
            for person in people {
                let line = self.lines.iter().rev().find(|l| l.speaker == agent.id);
                let translated = line.iter().flat_map(|l| l.translations.values());
                let own = translated.map(String::as_str).chain([text.as_str()]);
                if person.speech.turn.interrupts(own) {
                    tracing::debug!(agent = agent.id.0, by = person.id.0, "interrupted");
                    stops.push((agent.id, *say_id));
                    break;
                }
            }
        }
        for (id, say_id) in stops {
            self.quiet(id, Stop::Interrupted { say_id });
        }
    }

    /// Makes an agent stop talking.
    pub(super) fn quiet(&mut self, id: PeerId, why: Stop) {
        let member = self.members.iter_mut().find(|m| m.id == id);
        if let Some(Link::Agent { saying, stop, .. }) = member.map(|m| &mut m.link) {
            *saying = None;
            let _ = stop.send(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(20);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Somebody who is loud and quiet at given times, on a clock that starts at zero
    struct Clock {
        turn: Turn,
        start: Instant,
    }

    impl Clock {
        fn new() -> Self {
            Self {
                turn: Turn::default(),
                start: Instant::now(),
            }
        }

        fn loud(&mut self, from: u64, to: u64) {
            for at in (from..to).step_by(20) {
                self.turn.loud(self.start + ms(at), FRAME);
            }
        }

        fn write(&mut self, at: u64, text: &str) {
            self.turn.write(text, self.start + ms(at));
        }

        fn due(&self) -> Option<u64> {
            self.turn.due().map(|t| (t - self.start).as_millis() as u64)
        }

        fn take(&mut self, at: u64) -> (String, bool) {
            let said = self.turn.take(self.start + ms(at)).expect("words");
            (said.text, said.continues)
        }
    }

    #[test]
    fn a_finished_sentence_goes_out_soon_and_an_open_one_waits() {
        let mut c = Clock::new();
        c.loud(0, 1020);
        c.write(900, "Hello there");
        assert_eq!(c.due(), Some(2500), "1.5 seconds after the voice");
        c.write(1100, ".");
        assert_eq!(c.due(), Some(1800), "0.8 seconds after the voice");
        c.write(1700, " And you?\"");
        assert_eq!(c.due(), Some(2200), "the transcript settles first");
        assert_eq!(c.take(2200), ("Hello there. And you?\"".into(), false));
        assert_eq!(c.due(), None, "nothing goes out twice");
        assert_eq!(c.turn.take(c.start + ms(5000)), None);
    }

    #[test]
    fn noise_does_not_keep_a_turn_open() {
        let mut c = Clock::new();
        c.loud(0, 20_000);
        c.write(1000, "Is it on?");
        assert_eq!(c.due(), Some(3500));
    }

    #[test]
    fn more_words_are_a_continuation_and_late_ones_are_kept() {
        let mut c = Clock::new();
        c.loud(0, 1000);
        c.write(1000, "I think so.");
        assert_eq!(c.take(1800), ("I think so.".into(), false));
        c.write(1900, " Or not");
        assert_eq!(c.due(), Some(2480), "the voice ended long ago");
        assert_eq!(c.take(2480), ("Or not".into(), true));
        c.write(2600, ".");
        assert_eq!(c.due(), None, "a lone point is no news");
        c.loud(9000, 10_000);
        c.write(9500, " Next question?");
        assert_eq!(c.take(11_000), ("Next question?".into(), false));
    }

    #[test]
    fn a_long_speech_is_passed_on_in_pieces() {
        let mut c = Clock::new();
        c.loud(0, 60_000);
        c.write(30_000, &"word ".repeat(130));
        assert_eq!(c.due(), Some(32_500));
        c.write(31_000, "end.");
        assert_eq!(c.due(), Some(31_000), "at the end of a sentence");
    }

    #[test]
    fn only_a_person_with_own_words_interrupts() {
        let own = ["The meeting starts at nine.", "Toplantı dokuzda başlıyor."];
        let interrupts = |c: &Clock| c.turn.interrupts(own.into_iter());
        let mut c = Clock::new();
        c.loud(0, 1000);
        c.write(900, "What time?");
        c.turn.listens();
        c.write(1500, " Please");
        assert!(!interrupts(&c), "late words of the question");
        c.loud(3000, 3400);
        assert!(!interrupts(&c), "too short");
        c.loud(3400, 3700);
        assert!(interrupts(&c));

        c.turn.listens();
        c.loud(5000, 6000);
        assert!(!interrupts(&c), "noise has no words");
        c.write(6000, "toplantı dokuzda");
        assert!(!interrupts(&c), "an echo of the interpreter");
        c.write(6100, " wait stop please");
        assert!(interrupts(&c));

        c.turn.listens();
        c.write(9000, "hm");
        for at in [9000, 11_000, 13_000] {
            c.loud(at, at + 300);
        }
        assert!(!interrupts(&c), "short sounds do not add up");
    }

    const HERE: super::super::Origin = super::super::Origin {
        ip: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        paid_only: false,
    };

    struct Nobody;

    impl super::super::Keeper for Nobody {
        fn is_host(&self, _: &str) -> bool {
            true
        }
        fn password_ok(&self, _: Option<&str>) -> bool {
            true
        }
        fn has_password(&self) -> bool {
            false
        }
        fn save(&self, _: &super::super::Rules) {}
        fn set_password(&self, _: Option<&str>) {}
        fn new_agent_key(&self) -> String {
            String::new()
        }
        fn knows_agent_key(&self, _: &str) -> bool {
            true
        }
        fn forget_agent_keys(&self) {}
        fn entered(&self) {}
        fn ended(&self) {}
    }

    async fn room() -> Room {
        use super::super::*;
        let config = crate::config::tests::load("", &[], &[]);
        let local = std::net::Ipv4Addr::LOCALHOST.into();
        let net = MediaNet::bind(0, vec![local], false).await.unwrap();
        let ctx = Context::new(net, Ai::new(&config).unwrap(), &config, Glossary::default());
        Room {
            ctx: Arc::new(ctx),
            meeting: Arc::default(),
            keeper: Arc::new(Nobody),
            rules: Rules {
                id: "a".into(),
                name: "A".into(),
                created_at: 0,
                locked: false,
                lobby: false,
                allowed: Allowed::default(),
                blocked: vec![],
                glossary: Glossary::default(),
            },
            control: mpsc::unbounded_channel().0,
            packets: mpsc::channel(1).0,
            members: vec![],
            next_peer: 1,
            next_seat: 1,
            next_id: 1,
            lines: VecDeque::new(),
            chat: VecDeque::new(),
            files: vec![],
            log: Arc::default(),
            speaking: vec![],
            empty_since: None,
            spotlight: None,
            cohosts: vec![],
            notes_at: None,
            letters: Default::default(),
            looks: look::Looks::default(),
            attended: false,
            tries: Tries::default(),
            texts: Budget::new(TEXTS),
            closing: false,
        }
    }

    #[tokio::test]
    async fn people_stop_an_agent_but_other_agents_do_not() {
        use tokio::sync::mpsc;
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let mut room = room().await;
        let hello = serde_json::json!({ "name": "Ada", "lang": "en" });
        let (out, _messages) = mpsc::channel(64);
        let (ada, _) = room.join(serde_json::from_value(hello).unwrap(), HERE, out);
        let (stop, mut stops) = mpsc::unbounded_channel();
        let mut agent = |name: &str| {
            let joined = room.join_agent(name.into(), "en", None, HERE.ip, None, stop.clone());
            joined.unwrap_or_else(|_| panic!("no seat"))
        };
        let (claude, other) = (agent("Claude"), agent("Other"));
        room.agent_speaks(claude, Some((7, "The first point is money.".into())));

        let talk = |room: &mut Room, id: PeerId| {
            let turn = &mut room.member(id).unwrap().speech.turn;
            (0..40).for_each(|_| turn.loud(Instant::now(), FRAME));
            turn.write("wait, one question", Instant::now());
            room.turns();
        };
        talk(&mut room, other);
        assert!(stops.try_recv().is_err(), "it was no person");
        talk(&mut room, ada);
        assert_eq!(stops.try_recv(), Ok(Stop::Interrupted { say_id: 7 }));
        talk(&mut room, ada);
        assert!(stops.try_recv().is_err(), "once is enough");
    }
}
