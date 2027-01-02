//! What hosts may do about others: silence, stop, remove, block, promote and put in front.
//!
//! Rules that always hold: a host can turn things off for others but never on, a co-host cannot
//! act on a host, and what a guest may not send is dropped here, whatever their browser does.

use super::*;
use crate::say::Stop;

/// More than this many blocked people means a meeting needs a password instead.
const MAX_BLOCKED: usize = 200;

/// Somebody who may not come back to this meeting.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct BlockedDevice {
    pub id: u64,
    pub name: String,
    /// A hash. The browser's own name for itself is not kept
    device: String,
}

/// Browsers send a random name for themselves. Keeping only its hash is enough to know it again.
pub(super) fn device_hash(room: &str, device: Option<&str>) -> Option<String> {
    device
        .filter(|d| (16..=100).contains(&d.len()))
        .map(|d| crate::hub::hash(room, d))
}

impl Member {
    /// Whether this person may use something right now.
    pub(super) fn may(&self, power: Power, allowed: &Allowed) -> bool {
        self.role.manages()
            || self.role == Role::Agent
            || allowed.has(power)
            || self.granted.contains(&power)
    }

    /// Whether a picture, or the sound of a shared screen, goes to the others. Both are switched off
    /// when a host stops them, whatever the browser keeps sending.
    pub(super) fn shows(&self, track: Track) -> bool {
        match track {
            Track::Camera => self.camera,
            Track::Screen | Track::ScreenAudio => self.screen,
            Track::Mic | Track::Interpreter => true,
        }
    }

    pub(super) fn may_all(&self, allowed: &Allowed) -> Allowed {
        Allowed {
            mic: self.may(Power::Mic, allowed),
            camera: self.may(Power::Camera, allowed),
            screen: self.may(Power::Screen, allowed),
            chat: self.may(Power::Chat, allowed),
            files: self.may(Power::Files, allowed),
        }
    }

    /// Files come with a message, so whoever may not write may not send any either.
    pub(super) fn may_send(&self, allowed: &Allowed) -> bool {
        self.may(Power::Chat, allowed) && self.may(Power::Files, allowed)
    }
}

impl Room {
    /// People at the door are not part of the meeting yet. Hosts can only let them in or not.
    fn seated(&mut self, id: PeerId) -> Option<&mut Member> {
        self.member(id).filter(|m| m.seated())
    }

    /// Co-hosts help the host, so they cannot act against one.
    fn may_act(&self, actor: PeerId, target: PeerId) -> bool {
        let role = |id| self.members.iter().find(|m| m.id == id).map(|m| m.role);
        match (role(actor), role(target)) {
            (Some(Role::Host), Some(_)) => true,
            (Some(Role::Cohost), Some(target)) => target != Role::Host,
            _ => false,
        }
    }

    /// Handles what only hosts and co-hosts may ask for.
    pub(super) fn moderate(&mut self, id: PeerId, message: ClientMessage) {
        match message {
            ClientMessage::Stop { id: target, what } => {
                let targets: Vec<_> = match target {
                    Some(target) => vec![target],
                    None => self
                        .members
                        .iter()
                        .filter(|m| m.seated() && m.role == Role::Guest)
                        .map(|m| m.id)
                        .collect(),
                };
                let by = self.name_of(id);
                for target in targets {
                    if self.may_act(id, target) && self.seated(target).is_some() {
                        self.stop(target, what, &by);
                    }
                }
            }
            ClientMessage::Ask { id: target, what } => {
                let by = self.name_of(id);
                let allowed = self.rules.allowed;
                let Some(member) = self.seated(target).filter(|m| m.role != Role::Agent) else {
                    return;
                };
                // In a meeting where guests are quiet, asking somebody gives them the floor.
                if !member.may(what, &allowed) {
                    member.granted.push(what);
                }
                self.announce(target);
                self.send(target, &ServerMessage::Asked { what, by });
            }
            ClientMessage::Unsilence { id: target } => {
                if let Some(member) = self.seated(target) {
                    member.silenced = false;
                    self.announce(target);
                }
            }
            ClientMessage::Remove { id: target, block } => {
                if target != id && self.may_act(id, target) {
                    self.expel(target, block);
                }
            }
            ClientMessage::Unblock { id: blocked } => {
                self.rules.blocked.retain(|b| b.id != blocked);
                self.keeper.save(&self.rules);
                self.tell_blocked();
            }
            ClientMessage::Spotlight { at } => {
                self.spotlight = at.filter(|at| self.can_be_seen(at));
                self.broadcast(&ServerMessage::Room(self.info()));
            }
            ClientMessage::Promote { id: target, on } => self.promote(id, target, on),
            ClientMessage::LowerHand { id: target } => {
                let raised: Vec<_> = self
                    .members
                    .iter()
                    .filter(|m| m.hand.is_some() && target.is_none_or(|t| t == m.id))
                    .map(|m| m.id)
                    .collect();
                for target in raised {
                    if let Some(member) = self.member(target) {
                        member.raise(false);
                    }
                    self.announce(target);
                }
            }
            ClientMessage::Settings {
                locked,
                lobby,
                allowed,
            } => {
                let before = std::mem::replace(&mut self.rules.allowed, allowed);
                (self.rules.locked, self.rules.lobby) = (locked, lobby);
                // A new lock is for everybody, also for those who had the floor in an earlier one.
                for member in &mut self.members {
                    member
                        .granted
                        .retain(|p| !(before.has(*p) && !allowed.has(*p)));
                }
                self.rules_changed();
                if before != allowed {
                    self.enforce();
                }
            }
            ClientMessage::RenameRoom { name } => {
                self.rules.name = clean(&name, 80);
                self.rules_changed();
            }
            ClientMessage::Password { password } => {
                // Refused, because without one the door would be open.
                if password.as_ref().is_some_and(|p| p.chars().count() > 200) {
                    return;
                }
                let password = password.filter(|p| !p.is_empty());
                self.keeper.set_password(password.as_deref());
                self.broadcast(&ServerMessage::Room(self.info()));
            }
            ClientMessage::Glossary { text } => {
                // The app says what is too much before it sends anything.
                let glossary = Glossary::from(text);
                if glossary != self.rules.glossary {
                    self.meeting.set_glossary(glossary.clone());
                    self.rules.glossary = glossary;
                    self.keeper.save(&self.rules);
                }
                let text = self.rules.glossary.to_string();
                for id in self.managers() {
                    self.send(id, &ServerMessage::Glossary { text: text.clone() });
                }
            }
            _ => {}
        }
    }

    fn name_of(&self, id: PeerId) -> String {
        let member = self.members.iter().find(|m| m.id == id);
        member.map(|m| m.name.clone()).unwrap_or_default()
    }

    fn rules_changed(&mut self) {
        self.keeper.save(&self.rules);
        self.broadcast(&ServerMessage::Room(self.info()));
    }

    /// Turns off what guests may no longer use. Without a name, since it is meant for all of them.
    fn enforce(&mut self) {
        let allowed = self.rules.allowed;
        let guests: Vec<_> = self
            .members
            .iter()
            .filter(|m| m.seated() && m.role == Role::Guest)
            .map(|m| m.id)
            .collect();
        for id in guests {
            for what in [Power::Mic, Power::Camera, Power::Screen] {
                if self.member(id).is_some_and(|m| !m.may(what, &allowed)) {
                    self.stop(id, what, "");
                }
            }
            self.announce(id);
        }
    }

    pub(super) fn stop(&mut self, id: PeerId, what: Power, by: &str) {
        let Some(member) = self.member(id) else {
            return;
        };
        member.granted.retain(|p| *p != what);
        if member.role == Role::Agent {
            if what == Power::Mic {
                member.silenced = true;
                self.quiet(id, Stop::Silenced);
            }
            self.announce(id);
            return;
        }
        match what {
            Power::Mic => {
                // Until the browser says that its microphone is on again, nobody hears it.
                member.held = true;
                if std::mem::take(&mut member.mic) {
                    member.muted = Some(Instant::now());
                }
            }
            Power::Camera => {
                member.camera = false;
                member.layers = [None; 3];
            }
            Power::Screen => member.screen = false,
            Power::Chat | Power::Files => {}
        }
        self.send(
            id,
            &ServerMessage::Stopped {
                what,
                by: by.to_string(),
            },
        );
        self.changed(id);
        self.check_spotlight();
    }

    fn expel(&mut self, id: PeerId, block: bool) {
        let Some(member) = self.member(id) else {
            return;
        };
        let (name, role, device) = (member.name.clone(), member.role, member.device.clone());
        // Whoever has the host key comes in anyway.
        let block = block && role != Role::Host;
        if device.is_some() {
            self.cohosts.retain(|d| Some(d) != device.as_ref());
        }
        if block && role == Role::Agent {
            // An AI has no browser to know again, so all keys for AIs stop working.
            self.keeper.forget_agent_keys();
            for id in self.managers() {
                self.send(id, &ServerMessage::AgentKey { key: None });
            }
        } else if block {
            // Without a name for the browser nobody can be recognized. The entry then makes everyone
            // who hides it wait for a host.
            let device = device.unwrap_or_default();
            self.rules
                .blocked
                .retain(|b| device.is_empty() || b.device != device);
            self.rules.blocked.push(BlockedDevice {
                id: now_ms(),
                name,
                device,
            });
            let extra = self.rules.blocked.len().saturating_sub(MAX_BLOCKED);
            self.rules.blocked.drain(..extra);
            self.keeper.save(&self.rules);
            self.tell_blocked();
        }
        let reason = if block {
            Refusal::Blocked
        } else {
            Refusal::Removed
        };
        self.letters.drop(id);
        self.send(id, &ServerMessage::Removed { reason });
        self.dismiss(id, reason);
        if block && role == Role::Agent {
            self.check_agent_keys();
        }
    }

    /// Ends somebody's stay. An AI also stops talking, and its connection learns why.
    fn dismiss(&mut self, id: PeerId, reason: Refusal) {
        if self.member(id).is_some_and(|m| m.role == Role::Agent) {
            self.quiet(id, Stop::Silenced);
            self.log.dismiss(id, reason);
        }
        self.remove(id);
    }

    /// AIs whose key became useless leave.
    pub(super) fn check_agent_keys(&mut self) {
        let useless = |m: &&Member| matches!(&m.link, Link::Agent { key: Some(key), .. } if !self.keeper.knows_agent_key(key));
        let gone: Vec<_> = self.members.iter().filter(useless).map(|m| m.id).collect();
        gone.into_iter()
            .for_each(|id| self.dismiss(id, Refusal::Blocked));
    }

    pub(super) fn is_blocked(&self, device: Option<&str>) -> bool {
        device.is_some_and(|d| {
            let mut known = self.rules.blocked.iter();
            known.any(|b| crate::same_secret(&b.device, d))
        })
    }

    pub(super) fn blocked_list(&self) -> Vec<Blocked> {
        let blocked = self.rules.blocked.iter();
        blocked
            .map(|b| Blocked {
                id: b.id,
                name: b.name.clone(),
            })
            .collect()
    }

    fn tell_blocked(&mut self) {
        let message = ServerMessage::BlockedList {
            people: self.blocked_list(),
        };
        for id in self.managers() {
            self.send(id, &message);
        }
    }

    pub(super) fn managers(&self) -> Vec<PeerId> {
        let hosts = self.members.iter().filter(|m| m.role.manages());
        hosts.map(|m| m.id).collect()
    }

    pub(super) fn send_waiting(&mut self, id: PeerId) {
        let attended = self.attended;
        self.send(id, &ServerMessage::Waiting { attended });
    }

    /// Tells people at the door when the last one who could open it goes, or the first one comes.
    pub(super) fn watch_door(&mut self) {
        let here = |m: &Member| {
            m.role.manages()
                && matches!(&m.link, Link::Browser(s) if !s.waiting && s.away.is_none())
        };
        let attended = self.members.iter().any(here);
        if std::mem::replace(&mut self.attended, attended) == attended {
            return;
        }
        for guest in self.knocks() {
            self.send_waiting(guest.id);
        }
    }

    fn promote(&mut self, id: PeerId, target: PeerId, on: bool) {
        if self.member(id).is_none_or(|m| m.role != Role::Host) {
            return;
        }
        let Some(member) = self.seated(target) else {
            return;
        };
        match (member.role, on) {
            (Role::Guest, true) => member.role = Role::Cohost,
            (Role::Cohost, false) => {
                member.role = Role::Guest;
                member.recording = false;
            }
            _ => return,
        }
        // So that a reload of the page does not take it away.
        let device = member.device.clone();
        self.cohosts.retain(|d| Some(d) != device.as_ref());
        if on {
            self.cohosts.extend(device);
            let (people, blocked) = (self.knocks(), self.blocked_list());
            self.send(target, &ServerMessage::Knocking { people });
            self.send(target, &ServerMessage::BlockedList { people: blocked });
            let text = self.rules.glossary.to_string();
            self.send(target, &ServerMessage::Glossary { text });
        }
        self.changed(target);
        if !on {
            self.enforce();
        }
    }

    fn can_be_seen(&self, spot: &Spot) -> bool {
        let mut members = self.members.iter();
        members.any(|m| m.id == spot.id && m.seated() && (!spot.screen || m.screen))
    }

    /// Takes the spotlight away from somebody who left or stopped sharing.
    pub(super) fn check_spotlight(&mut self) {
        if self.spotlight.is_some_and(|at| !self.can_be_seen(&at)) {
            self.spotlight = None;
            self.broadcast(&ServerMessage::Room(self.info()));
        }
    }

    pub(super) fn delete_chat(&mut self, id: PeerId, chat: u64) {
        let host = self.member(id).is_some_and(|m| m.role.manages());
        let mut messages = self.chat.iter();
        let Some(index) = messages.position(|c| c.id == chat && (host || c.from == id)) else {
            return;
        };
        if let Some(gone) = self.chat.remove(index) {
            self.forget_file(&gone);
            self.log.forget_chat(gone.id);
            self.broadcast(&ServerMessage::ChatDeleted { id: chat });
        }
    }
}
