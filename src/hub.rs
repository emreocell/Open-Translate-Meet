//! Every room this server knows, running or not. Only room settings touch the disk: names, rules
//! and hashed keys. What people say in a meeting never does.

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::{Notify, mpsc, oneshot};

use crate::admin::Keys;
use crate::audio::VoiceIn;
use crate::config::{Config, write_private};
use crate::glossary::Glossary;
use crate::room::protocol::{Allowed, Person, Refusal, language};
use crate::room::{
    BlockedDevice, Context, Control, Handle, Heard, Keeper, PeerId, Room, Rules, clean, now_ms,
};
use crate::say::{Owner, SILENCED, Speaker};
use crate::{same_secret, secret};

const MAX_ROOMS: usize = 20_000;
/// A room that nobody ever entered goes after this, in milliseconds. Otherwise strangers could fill
/// the server with empty ones.
const UNUSED: u64 = 3_600_000;
const AGENT_IDLE: Duration = Duration::from_secs(15 * 60);

pub const GONE: &str = "you are no longer in this meeting, because you left or a host removed you. \
    Join again only if your user asks you to";

#[derive(Clone, Serialize, Deserialize)]
struct Record {
    id: String,
    name: String,
    host: String,
    password: Option<String>,
    #[serde(default)]
    agent_keys: Vec<String>,
    locked: bool,
    lobby: bool,
    #[serde(default)]
    allowed: Allowed,
    #[serde(default)]
    blocked: Vec<BlockedDevice>,
    #[serde(default)]
    glossary: Glossary,
    created_at: u64,
    last_used: u64,
    /// Somebody was in it, or whoever made it had a key. Rooms of earlier versions count as well
    #[serde(default = "yes")]
    lasts: bool,
}

fn yes() -> bool {
    true
}

impl Record {
    /// Whether an empty room is over. All times are in milliseconds
    fn expired(&self, now: u64, ttl: u64) -> bool {
        let ttl = if self.lasts { ttl } else { ttl.min(UNUSED) };
        now.saturating_sub(self.last_used) >= ttl
    }
}

struct Entry {
    record: Record,
    handle: Option<Handle>,
}

pub struct Agent {
    pub room: String,
    pub peer: PeerId,
    pub handle: Handle,
    /// For agents that send their own audio
    pub voice: mpsc::UnboundedSender<VoiceIn>,
    /// For agents that write what they want to say
    pub speaker: Speaker,
    last_used: Mutex<Instant>,
}

impl Agent {
    /// Why it is no longer in the meeting, unless it is
    pub fn gone(&self) -> Option<Refusal> {
        self.handle.log.gone(self.peer)
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self
            .handle
            .control
            .send(Control::LeaveAgent { id: self.peer });
    }
}

pub struct Hub {
    pub ctx: Arc<Context>,
    pub config: Config,
    pub keys: Keys,
    /// Where guests reach this server while it is shared
    pub address: Arc<OnceLock<String>>,
    file: PathBuf,
    rooms: Mutex<HashMap<String, Entry>>,
    agents: Mutex<HashMap<String, Arc<Agent>>>,
    dirty: Notify,
}

/// What a key opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Everything,
    /// One meeting, and the hash of the key made in it
    Room {
        id: String,
        key: String,
    },
}

impl Scope {
    pub fn covers(&self, room: &str) -> bool {
        match self {
            Scope::Everything => true,
            Scope::Room { id, .. } => id == room,
        }
    }
}

/// Who brings an agent
#[derive(Clone)]
pub struct Caller {
    pub scope: Scope,
    pub ip: IpAddr,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub id: String,
    pub name: String,
    pub locked: bool,
    pub lobby: bool,
    pub needs_password: bool,
    pub running: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub id: String,
    pub host_key: String,
}

pub fn hash(room: &str, value: &str) -> String {
    use base64::Engine as _;
    let digest = Sha256::digest(format!("{room}:{value}"));
    base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest)
}

/// Like `kfp-wxyz-mna`: easy to read out loud, without letters that look alike.
fn room_id() -> String {
    const LETTERS: &[u8] = b"abcdefghijkmnpqrstuvwxyz";
    let mut out = String::new();
    for i in 0..10 {
        if i == 3 || i == 7 {
            out.push('-');
        }
        out.push(LETTERS[rand::random::<u32>() as usize % LETTERS.len()] as char);
    }
    out
}

impl Hub {
    pub fn new(
        ctx: Context,
        config: Config,
        address: Arc<OnceLock<String>>,
    ) -> anyhow::Result<Arc<Self>> {
        std::fs::create_dir_all(&config.data_dir)?;
        let file = config.data_dir.join("rooms.json");
        let records: Vec<Record> = match std::fs::read(&file) {
            Ok(data) => serde_json::from_slice(&data)
                .map_err(|e| anyhow::anyhow!("{} is damaged: {e}", file.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e.into()),
        };
        let rooms = records
            .into_iter()
            .map(|record| {
                (
                    record.id.clone(),
                    Entry {
                        record,
                        handle: None,
                    },
                )
            })
            .collect();
        let hub = Arc::new(Self {
            ctx: Arc::new(ctx),
            keys: Keys::new(&config),
            config,
            address,
            file,
            rooms: Mutex::new(rooms),
            agents: Mutex::default(),
            dirty: Notify::new(),
        });
        tokio::spawn(hub.clone().housekeeping());
        Ok(hub)
    }

    async fn housekeeping(self: Arc<Self>) {
        let mut minute = tokio::time::interval(Duration::from_secs(60));
        loop {
            tokio::select! {
                _ = self.dirty.notified() => {
                    // Several changes in a row become one write.
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    let hub = self.clone();
                    let _ = tokio::task::spawn_blocking(move || hub.save()).await;
                }
                _ = minute.tick() => {
                    self.agents.lock().unwrap().retain(|_, a| {
                        a.last_used.lock().unwrap().elapsed() < AGENT_IDLE
                            && !a.handle.control.is_closed()
                            && a.gone().is_none()
                    });
                    let ttl = self.config.room_ttl_hours.saturating_mul(3_600_000);
                    let mut rooms = self.rooms.lock().unwrap();
                    let before = rooms.len();
                    let now = now_ms();
                    rooms.retain(|_, e| {
                        e.handle.is_some() || !e.record.expired(now, ttl)
                    });
                    if rooms.len() != before {
                        self.dirty.notify_one();
                    }
                }
            }
        }
    }

    pub fn save(&self) {
        let records: Vec<Record> = self
            .rooms
            .lock()
            .unwrap()
            .values()
            .map(|e| e.record.clone())
            .collect();
        let data = serde_json::to_vec(&records).expect("records always serialize");
        if let Err(e) = write_private(&self.file, &data) {
            tracing::error!("could not save {}: {e}", self.file.display());
        }
    }

    pub fn create(
        &self,
        name: Option<&str>,
        password: Option<&str>,
        lobby: bool,
        glossary: Glossary,
        lasts: bool,
    ) -> Option<Created> {
        let mut rooms = self.rooms.lock().unwrap();
        if rooms.len() >= MAX_ROOMS {
            return None;
        }
        let id = std::iter::repeat_with(room_id).find(|id| !rooms.contains_key(id))?;
        let host_key = secret(24);
        let record = Record {
            name: clean(name.unwrap_or_default(), 80),
            host: hash(&id, &host_key),
            password: password.filter(|p| !p.is_empty()).map(|p| hash(&id, p)),
            agent_keys: vec![],
            allowed: Allowed::default(),
            blocked: vec![],
            glossary,
            locked: false,
            lobby,
            created_at: now_ms(),
            last_used: now_ms(),
            lasts,
            id: id.clone(),
        };
        rooms.insert(
            id.clone(),
            Entry {
                record,
                handle: None,
            },
        );
        self.dirty.notify_one();
        Some(Created { id, host_key })
    }

    pub fn preview(&self, id: &str) -> Option<Preview> {
        let rooms = self.rooms.lock().unwrap();
        let entry = rooms.get(id)?;
        Some(Preview {
            id: entry.record.id.clone(),
            name: entry.record.name.clone(),
            locked: entry.record.locked,
            lobby: entry.record.lobby,
            needs_password: entry.record.password.is_some(),
            running: entry.handle.is_some(),
        })
    }

    pub fn running(&self, scope: &Scope) -> Vec<Preview> {
        let ids: Vec<_> = {
            let rooms = self.rooms.lock().unwrap();
            let running = rooms
                .iter()
                .filter(|(id, e)| e.handle.is_some() && scope.covers(id));
            running.map(|(id, _)| id.clone()).collect()
        };
        ids.iter().filter_map(|id| self.preview(id)).collect()
    }

    /// Says something to every meeting that runs.
    pub fn tell_all(&self, what: impl Fn() -> Control) {
        let rooms = self.rooms.lock().unwrap();
        for handle in rooms.values().filter_map(|e| e.handle.as_ref()) {
            let _ = handle.control.send(what());
        }
    }

    /// Lets every meeting hand over what has to leave before the server does.
    pub async fn stop(&self, patience: Duration) {
        let (done, mut all) = mpsc::channel(1);
        self.tell_all(|| Control::Stop { done: done.clone() });
        drop(done);
        let _ = tokio::time::timeout(patience, all.recv()).await;
    }

    /// Returns the running room, starting it when needed.
    fn open(self: &Arc<Self>, id: &str) -> Option<Handle> {
        let mut rooms = self.rooms.lock().unwrap();
        let entry = rooms.get_mut(id)?;
        if let Some(handle) = &entry.handle {
            return Some(handle.clone());
        }
        entry.record.last_used = now_ms();
        let rules = Rules {
            id: id.to_string(),
            name: entry.record.name.clone(),
            created_at: entry.record.created_at,
            locked: entry.record.locked,
            lobby: entry.record.lobby,
            allowed: entry.record.allowed,
            blocked: entry.record.blocked.clone(),
            glossary: entry.record.glossary.clone(),
        };
        let keeper = RoomKeeper {
            hub: Arc::downgrade(self),
            id: id.to_string(),
        };
        let handle = Room::spawn(self.ctx.clone(), Arc::new(keeper), rules);
        entry.handle = Some(handle.clone());
        self.dirty.notify_one();
        Some(handle)
    }

    /// The room, if it runs.
    pub fn handle(&self, id: &str) -> Option<Handle> {
        self.rooms.lock().unwrap().get(id)?.handle.clone()
    }

    /// Sends a request that expects an answer. A room that was just closing is started again.
    pub async fn ask<T>(
        self: &Arc<Self>,
        id: &str,
        make: impl Fn(oneshot::Sender<T>) -> Control,
    ) -> Option<(Handle, T)> {
        for _ in 0..3 {
            let handle = self.open(id)?;
            let (reply, answer) = oneshot::channel();
            if handle.control.send(make(reply)).is_ok()
                && let Ok(answer) = answer.await
            {
                return Some((handle, answer));
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        None
    }

    pub async fn people(self: &Arc<Self>, id: &str) -> Option<Vec<Person>> {
        if !self.preview(id)?.running {
            return Some(vec![]);
        }
        self.ask(id, |reply| Control::People { reply })
            .await
            .map(|(_, people)| people)
    }

    // ---- Agents ----------------------------------------------------------------------------

    pub fn authorize(&self, key: &str) -> Option<Scope> {
        if self
            .config
            .api_key
            .as_deref()
            .is_some_and(|k| same_secret(k, key))
        {
            return Some(Scope::Everything);
        }
        let mut parts = key.splitn(3, '_');
        let (Some("otm"), Some(room), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
            return None;
        };
        let hashed = hash(room, key);
        let rooms = self.rooms.lock().unwrap();
        let known = &rooms.get(room)?.record.agent_keys;
        known
            .iter()
            .any(|k| same_secret(k, &hashed))
            .then(|| Scope::Room {
                id: room.to_string(),
                key: hashed.clone(),
            })
    }

    pub async fn join_agent(
        self: &Arc<Self>,
        room: &str,
        caller: &Caller,
        name: &str,
        lang: &str,
        hears: Option<mpsc::Sender<Heard>>,
    ) -> Result<(String, Arc<Agent>), Refusal> {
        let key = match &caller.scope {
            Scope::Everything => None,
            Scope::Room { key, .. } => Some(key),
        };
        let (stop, stops) = mpsc::unbounded_channel();
        let (handle, joined) = self
            .ask(room, |reply| Control::JoinAgent {
                name: name.to_string(),
                lang: lang.to_string(),
                key: key.cloned(),
                ip: caller.ip,
                hears: hears.clone(),
                stop: stop.clone(),
                reply,
            })
            .await
            .ok_or(Refusal::NotFound)?;
        let peer = joined?;
        let control = handle.control.clone();
        let played = Arc::new(AtomicU64::new(0));
        let count = played.clone();
        let voice = crate::audio::spawn_voice(move |frame| {
            count.fetch_add(1, Ordering::Relaxed);
            control
                .send(Control::AgentVoice {
                    id: peer,
                    frame: frame.as_ref().into(),
                })
                .is_ok()
        });
        let owner = Owner {
            ctx: self.ctx.clone(),
            handle: handle.clone(),
            peer,
            lang: language(lang).ok_or(Refusal::Invalid)?,
            voice: voice.clone(),
            played,
        };
        let agent = Arc::new(Agent {
            room: room.to_string(),
            peer,
            handle,
            voice,
            speaker: Speaker::spawn(owner, stop, stops),
            last_used: Mutex::new(Instant::now()),
        });
        let id = format!("agent_{}", secret(12));
        self.agents
            .lock()
            .unwrap()
            .insert(id.clone(), agent.clone());
        Ok((id, agent))
    }

    pub fn agent(&self, id: &str, scope: &Scope) -> Result<Arc<Agent>, String> {
        let agent = self.agents.lock().unwrap().get(id).cloned();
        let agent = agent
            .filter(|a| scope.covers(&a.room))
            .ok_or("unknown agent_id. Call join_meeting again")?;
        if agent.gone().is_some() {
            return Err(GONE.into());
        }
        *agent.last_used.lock().unwrap() = Instant::now();
        Ok(agent)
    }

    /// Lets an agent speak. Returns the number of the text, which its log uses later.
    pub async fn say(self: &Arc<Self>, agent: &Agent, text: &str) -> Result<u64, String> {
        let people = self.people(&agent.room).await.unwrap_or_default();
        let me = people.iter().find(|p| p.id == agent.peer);
        match me.ok_or("you are no longer in this meeting. Join it again")? {
            me if me.silenced => Err(SILENCED.into()),
            _ => agent.speaker.say(text),
        }
    }

    pub fn leave_agent(&self, id: &str) {
        self.agents.lock().unwrap().remove(id);
    }
}

struct RoomKeeper {
    hub: Weak<Hub>,
    id: String,
}

impl RoomKeeper {
    fn with<T>(&self, f: impl FnOnce(&Hub, &mut Entry) -> T) -> Option<T> {
        let hub = self.hub.upgrade()?;
        let mut rooms = hub.rooms.lock().unwrap();
        rooms.get_mut(&self.id).map(|entry| f(&hub, entry))
    }
}

impl Keeper for RoomKeeper {
    fn is_host(&self, key: &str) -> bool {
        self.with(|_, e| same_secret(&e.record.host, &hash(&self.id, key)))
            .unwrap_or(false)
    }

    fn password_ok(&self, password: Option<&str>) -> bool {
        self.with(|_, e| match &e.record.password {
            None => true,
            Some(want) => password.is_some_and(|p| same_secret(want, &hash(&self.id, p))),
        })
        .unwrap_or(false)
    }

    fn has_password(&self) -> bool {
        self.with(|_, e| e.record.password.is_some())
            .unwrap_or(false)
    }

    fn save(&self, rules: &Rules) {
        self.with(|hub, e| {
            e.record.allowed = rules.allowed;
            e.record.blocked = rules.blocked.clone();
            e.record.glossary = rules.glossary.clone();
            e.record.name = rules.name.clone();
            e.record.locked = rules.locked;
            e.record.lobby = rules.lobby;
            hub.dirty.notify_one();
        });
    }

    fn set_password(&self, password: Option<&str>) {
        self.with(|hub, e| {
            e.record.password = password.map(|p| hash(&self.id, p));
            hub.dirty.notify_one();
        });
    }

    fn knows_agent_key(&self, key: &str) -> bool {
        self.with(|_, e| e.record.agent_keys.iter().any(|k| same_secret(k, key)))
            .unwrap_or(false)
    }

    fn forget_agent_keys(&self) {
        self.with(|hub, e| {
            e.record.agent_keys.clear();
            hub.dirty.notify_one();
        });
    }

    fn new_agent_key(&self) -> String {
        let key = format!("otm_{}_{}", self.id, secret(24));
        self.with(|hub, e| {
            e.record.agent_keys.push(hash(&self.id, &key));
            // Old keys stop working once five newer ones exist.
            let extra = e.record.agent_keys.len().saturating_sub(5);
            e.record.agent_keys.drain(..extra);
            hub.dirty.notify_one();
        });
        key
    }

    fn entered(&self) {
        self.with(|hub, e| {
            if !std::mem::replace(&mut e.record.lasts, true) {
                hub.dirty.notify_one();
            }
        });
    }

    fn ended(&self) {
        self.with(|hub, e| {
            e.handle = None;
            e.record.last_used = now_ms();
            hub.dirty.notify_one();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_ids_have_the_expected_shape() {
        let id = room_id();
        let parts: Vec<_> = id.split('-').map(str::len).collect();
        assert_eq!(parts, [3, 4, 3]);
        assert_ne!(room_id(), room_id());
    }

    #[test]
    fn empty_rooms_go_sooner_when_nobody_was_ever_in_them() {
        let old = r#"{"id":"a","name":"","host":"h","password":null,"locked":false,"lobby":false,
            "created_at":0,"last_used":1000}"#;
        let mut room: Record = serde_json::from_str(old).unwrap();
        let hour = 3_600_000;
        assert!(room.lasts, "rooms from before keep their time");
        assert!(!room.expired(1000 + 71 * hour, 72 * hour));
        assert!(room.expired(1000 + 72 * hour, 72 * hour));
        room.lasts = false;
        assert!(!room.expired(1000 + hour - 1, 72 * hour));
        assert!(room.expired(1000 + hour, 72 * hour));
        assert!(room.expired(1000, 0), "never longer than the others");
    }

    #[test]
    fn a_room_key_covers_only_its_room() {
        let scope = Scope::Room {
            id: "a".into(),
            key: "k".into(),
        };
        assert!(scope.covers("a") && !scope.covers("b"));
        assert_ne!(hash("a", "k"), hash("b", "k"));
    }
}
