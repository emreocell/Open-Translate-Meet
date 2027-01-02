//! Who gets the notes and the transcript by mail when the meeting is over.

use super::*;
use crate::mail::{self, Job, Mailer, Minutes, Notes, Said, Style};
use lettre::Address;

/// Addresses of one meeting, and the codes it may send while people find the right one
const MAX_LETTERS: usize = 10;
const MAX_CODES: u32 = 30;
const CODE_LASTS: Duration = Duration::from_secs(10 * 60);
const TRIES_PER_CODE: u32 = 5;
/// Codes for one person
pub(super) const CODES_PER_PERSON: Rate = Rate {
    most: 3.0,
    per_second: 1.0 / 120.0,
};

struct Letter {
    who: PeerId,
    ip: IpAddr,
    to: Address,
    ui: String,
    lang: &'static str,
    zone: i32,
    /// Until it was typed, nobody knows whose address this is.
    code: Option<Code>,
}

struct Code {
    digits: String,
    until: Instant,
    tries: u32,
}

#[derive(Default)]
pub(super) struct Letters {
    of: Vec<Letter>,
    codes: u32,
    /// Since when only AIs are here, or nobody
    alone: Option<Instant>,
    /// A host made a recording of this meeting
    pub(super) recorded: bool,
}

impl Letters {
    fn state(&self, who: PeerId, error: Option<&'static str>) -> MailState {
        let letter = self.of.iter().find(|l| l.who == who);
        MailState {
            state: match letter {
                None => "off",
                Some(letter) if letter.code.is_some() => "code",
                Some(_) => "on",
            },
            address: letter.map(|l| l.to.to_string()),
            error,
        }
    }

    /// People read their mail in the language they used last.
    pub(super) fn speaks(&mut self, who: PeerId, lang: &'static str) {
        self.of
            .iter_mut()
            .filter(|l| l.who == who)
            .for_each(|l| l.lang = lang);
    }

    /// Also for somebody a host sent away.
    pub(super) fn drop(&mut self, who: PeerId) {
        self.of.retain(|l| l.who != who);
    }

    fn is_full(&self, who: PeerId, to: &Address) -> bool {
        let mut others: Vec<_> = self
            .of
            .iter()
            .filter(|l| l.who != who && l.code.is_none() && !same(&l.to, to))
            .map(|l| l.to.to_string().to_ascii_lowercase())
            .collect();
        others.sort();
        others.dedup();
        others.len() >= MAX_LETTERS
    }
}

fn same(a: &Address, b: &Address) -> bool {
    a.user().eq_ignore_ascii_case(b.user()) && a.domain().eq_ignore_ascii_case(b.domain())
}

impl Room {
    pub(super) fn mail_state(&self, id: PeerId) -> MailState {
        self.letters.state(id, None)
    }

    /// Everything about the mail of one person. Only they hear about it.
    pub(super) fn mail(&mut self, id: PeerId, message: ClientMessage) {
        let Some(mailer) = self.ctx.mail.clone() else {
            return;
        };
        let result = match message {
            ClientMessage::MailCode { address, ui, zone } => {
                self.ask_code(&mailer, id, &address, ui, zone)
            }
            ClientMessage::MailProve { code } => self.prove(&mailer, id, &code),
            _ => {
                self.letters.drop(id);
                Ok(())
            }
        };
        let state = self.letters.state(id, result.err());
        self.send(id, &ServerMessage::Mail(state));
    }

    fn ask_code(
        &mut self,
        mailer: &Arc<Mailer>,
        id: PeerId,
        address: &str,
        ui: String,
        zone: i32,
    ) -> Result<(), &'static str> {
        let to = mail::address(address).ok_or("address")?;
        if self.letters.codes >= MAX_CODES || self.letters.is_full(id, &to) {
            return Err("full");
        }
        let member = self.member(id).ok_or("busy")?;
        let (ip, lang) = (member.from.ip, member.lang);
        if !member.mailed.take(1.0) || !mailer.may_ask(ip, &to) {
            return Err("busy");
        }
        let digits = mail::new_code();
        mailer.send_code(to.clone(), &digits, Style::new(&ui, lang, zone));
        self.letters.codes += 1;
        self.letters.drop(id);
        self.letters.of.push(Letter {
            who: id,
            ip,
            to,
            ui,
            lang,
            zone,
            code: Some(Code {
                digits,
                until: Instant::now() + CODE_LASTS,
                tries: 0,
            }),
        });
        Ok(())
    }

    fn prove(&mut self, mailer: &Mailer, id: PeerId, typed: &str) -> Result<(), &'static str> {
        let letter = self.letters.of.iter_mut().find(|l| l.who == id);
        let letter = letter.ok_or("expired")?;
        let Some(code) = &mut letter.code else {
            return Ok(());
        };
        let typed: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
        let right = Instant::now() < code.until && crate::same_secret(&code.digits, &typed);
        if right {
            let to = letter.to.clone();
            // Others may have been faster since the code was sent.
            if self.letters.is_full(id, &to) {
                return Err("full");
            }
            if !mailer.reserve() {
                return Err("busy");
            }
            self.letters
                .of
                .iter_mut()
                .filter(|l| l.who == id)
                .for_each(|l| l.code = None);
            return Ok(());
        }
        code.tries += 1;
        if code.tries >= TRIES_PER_CODE || Instant::now() >= code.until {
            self.letters.drop(id);
            return Err("expired");
        }
        Err("wrong")
    }

    /// A meeting with nobody left but an AI is over for the people who were in it.
    pub(super) fn check_letters(&mut self, now: Instant) {
        let person = |m: &Member| matches!(m.link, Link::Browser(_));
        if self.members.iter().any(person) {
            self.letters.alone = None;
        } else if now - *self.letters.alone.get_or_insert(now) > EMPTY {
            self.send_letters();
        }
    }

    /// Hands everything to the mailer, so that the meeting does not wait for it.
    pub(super) fn send_letters(&mut self) {
        let mut letters = std::mem::take(&mut self.letters.of);
        let Some(mailer) = self.ctx.mail.clone() else {
            return;
        };
        letters.retain(|l| l.code.is_none());
        if letters.is_empty() {
            return;
        }
        // One mail each, also for somebody who was here twice
        letters.reverse();
        let mut once: Vec<Letter> = Vec::new();
        for letter in letters {
            if !once.iter().any(|l| same(&l.to, &letter.to)) {
                once.push(letter);
            }
        }
        let minutes = Arc::new(self.minutes());
        if minutes.said.is_empty() {
            return;
        }
        while let Some(lang) = once.first().map(|l| l.lang) {
            let (readers, others) = once.into_iter().partition(|l| l.lang == lang);
            once = others;
            self.write_letters(&mailer, minutes.clone(), lang, readers);
        }
    }

    /// Writes the notes once for everybody who reads this language.
    fn write_letters(
        &mut self,
        mailer: &Arc<Mailer>,
        minutes: Arc<Minutes>,
        lang: &'static str,
        readers: Vec<Letter>,
    ) {
        let readers: Vec<(Letter, Job)> = readers
            .into_iter()
            .filter_map(|l| Some((l, mailer.job()?)))
            .collect();
        let Some(ip) = readers.first().map(|(l, _)| l.ip) else {
            return;
        };
        let (text, cost) = self.for_notes();
        let ai = self.ctx.ai();
        let may = self.may_write(ip, cost);
        let (mailer, meeting) = (mailer.clone(), self.meeting.clone());
        tokio::spawn(async move {
            let notes = if !ai.text.enabled() {
                Notes::Off
            } else if !may {
                Notes::Failed
            } else {
                tokio::select! {
                    biased;
                    _ = mailer.stopping() => Notes::Failed,
                    notes = ai.text.notes(&meeting, &text, lang) => match notes {
                        Ok(text) => Notes::Ready(text),
                        Err(e) => {
                            tracing::warn!("notes for a mail: {e:#}");
                            Notes::Failed
                        }
                    },
                }
            };
            for (reader, job) in readers {
                let style = Style::new(&reader.ui, lang, reader.zone);
                mailer.send_minutes(job, reader.to, &minutes, &notes, style);
            }
        });
    }

    fn minutes(&self) -> Minutes {
        let lines = self.lines.iter().map(|l| Said {
            name: l.name.clone(),
            at: l.at,
            chat: false,
            text: l.text.clone(),
            lang: l.lang.clone(),
            translations: l.translations.clone(),
        });
        let chat = self.chat.iter().map(|c| Said {
            name: c.name.clone(),
            at: c.at,
            chat: true,
            text: c.text.clone(),
            lang: Some(c.lang.clone()),
            translations: c.translations.clone(),
        });
        let empty = |s: &Said| s.text.trim().is_empty() && s.translations.is_empty();
        let mut said: Vec<_> = lines.chain(chat).filter(|s| !empty(s)).collect();
        said.sort_by_key(|s| s.at);
        Minutes {
            meeting: self.rules.name.clone(),
            said,
            cut: self.lines.len() >= MAX_LINES || self.chat.len() >= MAX_CHAT,
            recorded: self.letters.recorded,
        }
    }
}
