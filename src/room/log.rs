//! What happened in a meeting, for agents that read along at their own pace.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::watch;

use super::protocol::{PeerId, Refusal};

const KEEP: usize = 2000;

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Entry {
    /// Somebody finished speaking, or paused
    Said {
        id: PeerId,
        name: String,
        lang: Option<String>,
        text: String,
        /// This goes on with what the same person said just before
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        continues: bool,
    },
    /// What became of your own words. Only you get this
    Speech {
        id: PeerId,
        /// Counts what you said, from 1
        say_id: u64,
        result: Outcome,
        /// About how much people heard of it, when it was interrupted
        #[serde(skip_serializing_if = "Option::is_none")]
        heard: Option<String>,
        /// The model that spoke, when it was not the usual one
        #[serde(skip_serializing_if = "Option::is_none")]
        route: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    Chat {
        #[serde(skip)]
        id: u64,
        from: PeerId,
        name: String,
        /// Can be empty when there is a file
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        file: Option<Attachment>,
    },
    Joined {
        id: PeerId,
        name: String,
    },
    Left {
        id: PeerId,
        name: String,
    },
}

/// A file that came with a message. You cannot open it
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct Attachment {
    pub name: String,
    pub mime: &'static str,
    /// In bytes
    pub size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Everything was spoken
    Finished,
    /// Somebody spoke up, or a host silenced you
    Interrupted,
    /// Not spoken. People read it in the chat instead
    Failed,
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct Record {
    /// Pass the last one you saw as `after` to get only newer entries
    pub seq: u64,
    /// Milliseconds since the Unix epoch
    pub at: u64,
    #[serde(flatten)]
    pub entry: Entry,
}

#[derive(Default)]
struct Inner {
    records: VecDeque<Record>,
    last: u64,
    closed: bool,
    /// Agents that left, why, and the last record that is still for them
    gone: HashMap<PeerId, (Refusal, u64)>,
}

pub struct Log {
    inner: Mutex<Inner>,
    changed: watch::Sender<u64>,
}

impl Default for Log {
    fn default() -> Self {
        Self {
            inner: Mutex::default(),
            changed: watch::channel(0).0,
        }
    }
}

impl Log {
    pub fn push(&self, entry: Entry) {
        let mut inner = self.inner.lock().unwrap();
        inner.last += 1;
        let record = Record {
            seq: inner.last,
            at: super::now_ms(),
            entry,
        };
        inner.records.push_back(record);
        if inner.records.len() > KEEP {
            inner.records.pop_front();
        }
        self.changed.send_replace(inner.last);
    }

    /// A deleted message is gone for those who read along later, too.
    pub fn forget_chat(&self, chat: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner
            .records
            .retain(|r| !matches!(r.entry, Entry::Chat { id, .. } if id == chat));
    }

    /// An agent reads nothing that happens from now on. The first reason counts.
    pub fn dismiss(&self, agent: PeerId, why: Refusal) {
        let mut inner = self.inner.lock().unwrap();
        let last = inner.last;
        inner.gone.entry(agent).or_insert((why, last));
        self.changed.send_replace(last);
    }

    pub fn gone(&self, agent: PeerId) -> Option<Refusal> {
        let inner = self.inner.lock().unwrap();
        inner.gone.get(&agent).map(|(why, _)| *why)
    }

    pub fn close(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.closed = true;
        self.changed.send_replace(inner.last + 1);
    }

    pub fn closed(&self) -> bool {
        self.inner.lock().unwrap().closed
    }

    pub fn last(&self) -> u64 {
        self.inner.lock().unwrap().last
    }

    pub fn after(&self, reader: PeerId, seq: u64) -> Vec<Record> {
        let inner = self.inner.lock().unwrap();
        let end = inner.gone.get(&reader).map_or(u64::MAX, |(_, last)| *last);
        inner
            .records
            .iter()
            .filter(|r| r.seq > seq && r.seq <= end)
            .cloned()
            .collect()
    }

    /// Returns at once when there is something new for this agent, and otherwise waits for it.
    pub async fn wait(&self, reader: PeerId, seq: u64, wait: Duration) -> Vec<Record> {
        let mut changed = self.changed.subscribe();
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            changed.borrow_and_update();
            let found = self.after(reader, seq);
            if !found.is_empty() || self.closed() || self.gone(reader).is_some() {
                return found;
            }
            match tokio::time::timeout_at(deadline, changed.changed()).await {
                Ok(Ok(())) => {}
                _ => return vec![],
            }
        }
    }
}

impl Record {
    /// Whether this is news for an agent. It knows what it did itself, but not how that went.
    pub fn is_for(&self, peer: PeerId) -> bool {
        match &self.entry {
            Entry::Said { id, .. } | Entry::Joined { id, .. } | Entry::Left { id, .. } => {
                *id != peer
            }
            Entry::Chat { from, .. } => *from != peer,
            Entry::Speech { id, .. } => *id == peer,
        }
    }

    /// Whether an agent that waits should be told at once. That its own words went well can wait
    /// until somebody says something.
    pub fn is_urgent(&self) -> bool {
        let Entry::Speech { result, .. } = &self.entry else {
            return true;
        };
        *result == Outcome::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn waiting_readers_wake_up_and_miss_nothing() {
        let log = Arc::new(Log::default());
        log.push(Entry::Joined {
            id: PeerId(1),
            name: "A".into(),
        });
        let me = PeerId(2);
        assert_eq!(log.wait(me, 0, Duration::ZERO).await.len(), 1);
        assert!(log.wait(me, 1, Duration::from_millis(5)).await.is_empty());
        let reader = tokio::spawn({
            let log = log.clone();
            async move { log.wait(me, 1, Duration::from_secs(5)).await }
        });
        tokio::task::yield_now().await;
        log.push(Entry::Chat {
            id: 7,
            from: PeerId(1),
            name: "A".into(),
            text: "hi".into(),
            file: None,
        });
        let found = reader.await.unwrap();
        assert_eq!(found[0].seq, 2);

        log.forget_chat(8);
        assert_eq!(log.after(me, 1).len(), 1);
        log.forget_chat(7);
        assert!(log.after(me, 1).is_empty());
        assert_eq!(log.last(), 2);
        assert!(!found[0].is_for(PeerId(1)) && found[0].is_for(PeerId(2)));

        // Whoever is gone still gets what came before, and nothing after that.
        log.dismiss(me, Refusal::Blocked);
        log.dismiss(me, Refusal::Removed);
        log.push(Entry::Joined {
            id: PeerId(3),
            name: "B".into(),
        });
        assert_eq!(log.gone(me), Some(Refusal::Blocked));
        assert_eq!(log.wait(me, 0, Duration::from_secs(5)).await.len(), 1);
        assert!(log.wait(me, 1, Duration::from_secs(5)).await.is_empty());
        assert_eq!(log.after(PeerId(1), 1).len(), 1);

        let speech = |result| Record {
            seq: 3,
            at: 0,
            entry: Entry::Speech {
                id: PeerId(1),
                say_id: 1,
                result,
                heard: None,
                route: None,
                note: None,
            },
        };
        let finished = speech(Outcome::Finished);
        assert!(finished.is_for(PeerId(1)) && !finished.is_for(PeerId(2)));
        assert!(!finished.is_urgent() && speech(Outcome::Failed).is_urgent());
    }
}
