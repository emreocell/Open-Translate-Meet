//! An AI sees one picture of somebody's camera or screen.
//!
//! The server only passes video on and cannot decode it, so the picture comes from the browser of
//! the person who is looked at. That browser asks them first. The picture goes to the AI that asked
//! and to nobody else, and it is neither kept nor logged.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use tokio::sync::oneshot;

use super::protocol::{PeerId, Role, ServerMessage};
use super::{Control, Handle, Link, Member, Room, now_ms};

/// The largest picture in bytes, and as base64 in a message.
const MAX_PICTURE: usize = 600 * 1024;
pub const MAX_MESSAGE: usize = MAX_PICTURE.div_ceil(3) * 4 + 200;
/// Time to read the question and to answer it.
const PATIENCE: Duration = Duration::from_secs(25);
const PAUSE: Duration = Duration::from_secs(2);
const WINDOW: Duration = Duration::from_secs(600);
const PER_WINDOW: usize = 30;

pub struct Picture {
    pub id: PeerId,
    pub name: String,
    pub screen: bool,
    /// Milliseconds since the Unix epoch
    pub at: u64,
    /// A JPEG in base64
    pub image: String,
}

/// The picture, or in plain words why there is none.
pub type Look = Result<Picture, String>;

struct Open {
    token: u64,
    agent: PeerId,
    person: PeerId,
    /// The connection that was asked. Another one of the same person never saw the question
    seat: u32,
    screen: bool,
    since: Instant,
    reply: oneshot::Sender<Look>,
}

#[derive(Default)]
pub(super) struct Looks {
    open: Vec<Open>,
    /// When each AI looked lately
    recent: HashMap<PeerId, VecDeque<Instant>>,
}

impl Handle {
    /// Asks a person for one picture and waits for it. Without `who` the room picks somebody.
    pub async fn look(&self, agent: PeerId, who: Option<PeerId>, screen: bool) -> Look {
        let (reply, answer) = oneshot::channel();
        let _ = self.control.send(Control::AgentLook {
            agent,
            who,
            screen,
            reply,
        });
        answer
            .await
            .unwrap_or_else(|_| Err("the meeting is over".into()))
    }
}

/// Whether this message to a browser is a question that a picture may answer.
pub fn asks(message: &str) -> bool {
    message.starts_with(r#"{"type":"look","#)
}

impl Room {
    pub(super) fn ask_look(
        &mut self,
        agent: PeerId,
        who: Option<PeerId>,
        screen: bool,
        reply: oneshot::Sender<Look>,
    ) {
        let now = Instant::now();
        let target = self
            .may_look(agent)
            .and_then(|by| Ok((by, self.pick(who, screen)?)))
            .and_then(|(by, (person, seat))| {
                self.looks.admit(agent, person, now)?;
                Ok((by, person, seat))
            });
        let (by, person, seat) = match target {
            Ok(target) => target,
            Err(why) => return drop(reply.send(Err(why))),
        };
        // JavaScript numbers hold 53 bits.
        let token = rand::random::<u64>() >> 11;
        self.looks.open.push(Open {
            token,
            agent,
            person,
            seat,
            screen,
            since: now,
            reply,
        });
        self.send(
            person,
            &ServerMessage::Look {
                token,
                agent,
                by,
                screen,
            },
        );
    }

    /// The answer of a browser. Only the person who was asked can give it, and only once.
    pub(super) fn looked(&mut self, id: PeerId, token: u64, image: Option<String>) {
        let Some(open) = self.looks.take(id, token) else {
            return;
        };
        if open.reply.is_closed() {
            return;
        }
        let allowed = self
            .may_look(open.agent)
            .and_then(|by| Ok((by, self.showing(id, open.screen)?)));
        let (by, name) = match allowed {
            Ok(allowed) => allowed,
            Err(why) => return drop(open.reply.send(Err(why))),
        };
        let result = match image {
            None => Err(format!(
                "{name} said no. Do not ask again unless they invite you to look"
            )),
            Some(image) if !is_jpeg(&image) => {
                Err(format!("the browser of {name} could not take the picture"))
            }
            Some(image) => Ok(Picture {
                id,
                name,
                screen: open.screen,
                at: now_ms(),
                image,
            }),
        };
        if result.is_ok() {
            self.broadcast(&ServerMessage::Looked {
                agent: open.agent,
                by,
                id,
                screen: open.screen,
            });
        }
        let _ = open.reply.send(result);
    }

    /// Ends questions that nobody can or will answer any more.
    pub(super) fn check_looks(&mut self, now: Instant) {
        let members = &self.members;
        self.looks
            .recent
            .retain(|id, _| members.iter().any(|m| m.id == *id));
        for look in std::mem::take(&mut self.looks.open) {
            let Some(why) = self.over(&look, now) else {
                self.looks.open.push(look);
                continue;
            };
            self.send(look.person, &ServerMessage::LookOver { token: look.token });
            let _ = look.reply.send(Err(why));
        }
    }

    fn over(&self, look: &Open, now: Instant) -> Option<String> {
        if look.reply.is_closed() {
            return Some(String::new());
        }
        let still = self
            .may_look(look.agent)
            .and_then(|_| self.showing(look.person, look.screen));
        let name = match still {
            Ok(name) => name,
            Err(why) => return Some(why),
        };
        let same = self.find(look.person).and_then(seat_of) == Some(look.seat);
        if !same {
            return Some(format!("{name} lost the connection for a moment"));
        }
        (now - look.since > PATIENCE)
            .then(|| format!("{name} did not answer, so there is no picture"))
    }

    fn find(&self, id: PeerId) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id && m.seated())
    }

    /// The name of the AI, when it may look at all.
    fn may_look(&self, agent: PeerId) -> Result<String, String> {
        let member = self.find(agent).ok_or("you are not in this meeting")?;
        if member.silenced {
            return Err("a host silenced you, so you cannot look either".into());
        }
        Ok(member.name.clone())
    }

    /// The name of a person whose picture is there to be seen.
    fn showing(&self, id: PeerId, screen: bool) -> Result<String, String> {
        let member = self.find(id).ok_or("no one here has that id")?;
        let name = &member.name;
        if member.role == Role::Agent {
            return Err(format!("{name} is an AI and has no picture"));
        }
        if seat_of(member).is_none() {
            return Err(format!("{name} lost the connection"));
        }
        match (screen, member.screen, member.camera) {
            (true, false, _) => Err(format!("{name} is not sharing a screen")),
            (false, _, false) => Err(format!("{name}'s camera is off")),
            _ => Ok(name.clone()),
        }
    }

    fn pick(&self, who: Option<PeerId>, screen: bool) -> Result<(PeerId, u32), String> {
        let id = match who {
            Some(id) => {
                self.showing(id, screen)?;
                id
            }
            None => {
                let mut shown = self
                    .members
                    .iter()
                    .filter(|m| self.showing(m.id, screen).is_ok());
                match (shown.next(), shown.next()) {
                    (None, _) if screen => return Err("nobody is sharing a screen".into()),
                    (None, _) => return Err("nobody has the camera on".into()),
                    (Some(only), None) => only.id,
                    (Some(first), Some(second)) => {
                        let last = [first, second].into_iter().chain(shown);
                        let last = last.filter(|m| m.talking.is_some());
                        last.max_by_key(|m| m.talking)
                            .ok_or("several people could be meant. Pass the id of one as `who`")?
                            .id
                    }
                }
            }
        };
        let seat = self.find(id).and_then(seat_of);
        Ok((id, seat.ok_or("they lost the connection")?))
    }
}

impl Looks {
    fn take(&mut self, person: PeerId, token: u64) -> Option<Open> {
        let is = |o: &Open| o.token == token && o.person == person;
        let index = self.open.iter().position(is)?;
        Some(self.open.swap_remove(index))
    }

    /// Counts a question, unless this AI has asked enough already.
    fn admit(&mut self, agent: PeerId, person: PeerId, now: Instant) -> Result<(), String> {
        let asked = |o: &Open| o.agent == agent && o.person == person;
        if self.open.iter().any(asked) {
            return Err("you asked them already, and they have not answered yet".into());
        }
        let recent = self.recent.entry(agent).or_default();
        recent.retain(|at| now - *at < WINDOW);
        let hurry = recent.back().is_some_and(|at| now - *at < PAUSE);
        if hurry || recent.len() >= PER_WINDOW {
            return Err(
                "you look too often. This gives single pictures, not a video. Wait a while".into(),
            );
        }
        recent.push_back(now);
        Ok(())
    }
}

/// The connection somebody is there with right now.
fn seat_of(member: &Member) -> Option<u32> {
    match &member.link {
        Link::Browser(seat) if seat.away.is_none() => Some(seat.number),
        _ => None,
    }
}

/// A look at the size and the first bytes. What the picture shows is up to whoever sends it.
fn is_jpeg(image: &str) -> bool {
    image.len() <= MAX_MESSAGE
        && STANDARD
            .decode(image)
            .is_ok_and(|data| data.len() <= MAX_PICTURE && data.starts_with(&[0xFF, 0xD8, 0xFF]))
}

impl Picture {
    /// Such as "Camera of Ada, 14:03:22 UTC"
    pub fn title(&self) -> String {
        let what = if self.screen { "Screen" } else { "Camera" };
        let seconds = self.at / 1000 % 86_400;
        let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        format!("{what} of {}, {h:02}:{m:02}:{s:02} UTC", self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ai_gets_single_pictures_and_no_video() {
        let mut looks = Looks::default();
        let (ai, other, ada) = (PeerId(1), PeerId(2), PeerId(3));
        let start = Instant::now();
        assert!(looks.admit(ai, ada, start).is_ok());
        assert!(looks.admit(ai, ada, start + PAUSE / 2).is_err());
        assert!(looks.admit(other, ada, start + PAUSE / 2).is_ok());
        for i in 1..PER_WINDOW as u32 {
            assert!(looks.admit(ai, ada, start + PAUSE * i).is_ok());
        }
        let full = start + PAUSE * PER_WINDOW as u32;
        assert!(looks.admit(ai, ada, full).is_err());
        assert!(looks.admit(ai, ada, start + WINDOW).is_ok());
    }

    #[test]
    fn a_title_says_whose_picture_it_is_and_when() {
        let picture = Picture {
            id: PeerId(1),
            name: "Ada".into(),
            screen: false,
            at: 1_766_671_402_500,
            image: String::new(),
        };
        assert_eq!(picture.title(), "Camera of Ada, 14:03:22 UTC");
    }

    #[test]
    fn only_a_question_opens_the_door_for_a_picture() {
        let look = ServerMessage::Look {
            token: 1,
            agent: PeerId(1),
            by: "Claude".into(),
            screen: false,
        };
        assert!(asks(&crate::room::encode(&look)));
        assert!(!asks(&crate::room::encode(&ServerMessage::LookOver {
            token: 1
        })));
    }
}
