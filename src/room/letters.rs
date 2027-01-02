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
    /// The browser of this person, who may come back with it
    device: Option<String>,
    /// What a guest may read who lost the connection, or who is gone for good
    lost: Option<Part>,
    left: Option<Part>,
}

/// What was said until somebody left
#[derive(Clone)]
pub(super) struct Part {
    /// Id of the last line or message
    last: u64,
    /// Lines that could still get more words, as they were then
    open: Vec<Line>,
}

impl Part {
    fn has(&self, id: u64) -> bool {
        id <= self.last
    }

    fn line<'a>(&'a self, line: &'a Line) -> &'a Line {
        self.open.iter().find(|l| l.id == line.id).unwrap_or(line)
    }
}

/// People who get the same notes
struct Group {
    lang: &'static str,
    about: String,
    readers: Vec<(Letter, Minutes)>,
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
    /// What was said and written, or only the part of somebody who left
    pub(super) fn said<'a>(
        &'a self,
        part: Option<&'a Part>,
    ) -> (
        impl DoubleEndedIterator<Item = &'a Line>,
        impl DoubleEndedIterator<Item = &'a Chat>,
    ) {
        let has = move |id| part.is_none_or(|p| p.has(id));
        let lines = self.lines.iter().filter(move |l| has(l.id));
        let chat = self.chat.iter().filter(move |c| has(c.id));
        (lines.map(move |l| part.map_or(l, |p| p.line(l))), chat)
    }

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
        let (ip, lang, device) = (member.from.ip, member.lang, member.device.clone());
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
            device,
            lost: None,
            left: None,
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
        letters.retain(|l| l.code.is_none());
        let Some(mailer) = self.ctx.mail.clone().filter(|_| !letters.is_empty()) else {
            return;
        };
        // One mail each, also for somebody who was here twice
        let mut once: Vec<Letter> = Vec::new();
        for letter in letters.into_iter().rev() {
            match once.iter_mut().find(|l| same(&l.to, &letter.to)) {
                Some(known) if letter.left.is_none() => known.left = None,
                Some(_) => {}
                None => once.push(letter),
            }
        }
        // The notes are written once for all who read the same language and heard the same.
        let mut groups: Vec<Group> = Vec::new();
        for letter in once {
            let part = letter.left.as_ref();
            let minutes = self.minutes(part);
            if minutes.said.is_empty() {
                continue;
            }
            let about = self.for_notes(part);
            let mut groups_of_lang = groups.iter_mut().filter(|g| g.lang == letter.lang);
            match groups_of_lang.find(|g| g.about == about) {
                Some(group) => group.readers.push((letter, minutes)),
                None => groups.push(Group {
                    lang: letter.lang,
                    about,
                    readers: vec![(letter, minutes)],
                }),
            }
        }
        for group in groups {
            self.write_letters(&mailer, group);
        }
    }

    fn write_letters(&mut self, mailer: &Arc<Mailer>, group: Group) {
        let Group {
            lang,
            about,
            readers,
        } = group;
        let readers: Vec<(Letter, Minutes, Job)> = readers
            .into_iter()
            .filter_map(|(l, m)| Some((l, m, mailer.job()?)))
            .collect();
        let Some(ip) = readers.first().map(|(l, ..)| l.ip) else {
            return;
        };
        let ai = self.ctx.ai();
        let may = self.may_write(ip, notes_cost(&about));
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
                    notes = ai.text.notes(&meeting, &about, lang) => match notes {
                        Ok(text) => Notes::Ready(text),
                        Err(e) => {
                            tracing::warn!("notes for a mail: {e:#}");
                            Notes::Failed
                        }
                    },
                }
            };
            for (reader, minutes, job) in readers {
                let style = Style::new(&reader.ui, lang, reader.zone);
                mailer.send_minutes(job, reader.to, &minutes, &notes, style);
            }
        });
    }

    /// Where a guest's part ends who goes now. Hosts get everything.
    fn part_until_now(&self, id: PeerId) -> Option<Part> {
        let member = self.members.iter().find(|m| m.id == id)?;
        let settled = (LINE_LONGEST_PAUSE + LAG).as_millis() as u64;
        let now = now_ms();
        let open = |l: &&Line| !l.done || l.until + settled > now;
        (!member.role.manages() && self.letters.of.iter().any(|l| l.who == id)).then(|| Part {
            last: self.next_id,
            open: self.lines.iter().filter(open).cloned().collect(),
        })
    }

    /// The connection is gone, and perhaps the person too.
    pub(super) fn lost(&mut self, id: PeerId) {
        let part = self.part_until_now(id);
        for letter in self.letters.of.iter_mut().filter(|l| l.who == id) {
            letter.lost = letter.lost.take().or(part.clone());
        }
    }

    pub(super) fn left_for_good(&mut self, id: PeerId) {
        let part = self.part_until_now(id);
        for letter in self.letters.of.iter_mut().filter(|l| l.who == id) {
            letter.left = part.clone().map(|now| letter.lost.take().unwrap_or(now));
        }
    }

    /// Somebody who is here again hears everything, and so gets everything.
    pub(super) fn here_again(&mut self, id: PeerId) {
        let Some(member) = self.members.iter().find(|m| m.id == id) else {
            return;
        };
        let (device, lang) = (member.device.clone(), member.lang);
        let here: Vec<_> = self.members.iter().map(|m| m.id).collect();
        let letter = self.letters.of.iter_mut().rev().find(|l| {
            l.who == id || (device.is_some() && l.device == device && !here.contains(&l.who))
        });
        if let Some(letter) = letter {
            (letter.who, letter.lang) = (id, lang);
            (letter.lost, letter.left) = (None, None);
        }
    }

    fn minutes(&self, part: Option<&Part>) -> Minutes {
        let (lines, chat) = self.said(part);
        let lines = lines.map(|l| Said {
            name: l.name.clone(),
            at: l.at,
            chat: false,
            text: l.text.clone(),
            lang: l.lang.clone(),
            translations: l.translations.clone(),
        });
        let chat = chat.map(|c| Said {
            name: c.name.clone(),
            at: c.at,
            chat: true,
            // A file itself does not fit into a mail.
            text: match &c.file {
                Some(file) => format!("{} [{}]", c.text, file.name).trim().to_string(),
                None => c.text.clone(),
            },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_ends_for_those_who_leave_in_the_middle_of_it() {
        let line = |id, text: &str| Line {
            id,
            speaker: PeerId(1),
            name: "Ada".into(),
            at: 0,
            until: 0,
            text: text.into(),
            lang: None,
            translations: BTreeMap::new(),
            done: false,
        };
        let part = Part {
            last: 7,
            open: vec![line(7, "Goodbye Bora.")],
        };
        let later = line(7, "Goodbye Bora. Now between us");
        assert!(part.has(7) && !part.has(8));
        assert_eq!(part.line(&later).text, "Goodbye Bora.");
        assert_eq!(part.line(&line(6, "Hello")).text, "Hello");
    }
}
