//! Who may use an interpreter when there are not enough for everybody.
//!
//! One meeting may take them all while it is alone. As soon as another one needs an interpreter,
//! the meeting that holds the most gives one back, first of all one that has nothing to do.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{Notify, Semaphore, watch};
use tokio::time::Instant;

use crate::glossary::{Glossary, Hints, Words};

/// What interpreters, writers and voices need to know about the meeting they work for.
pub struct Meeting {
    paid_only: AtomicBool,
    /// Texts that are written for it at the same time. The others wait, so that one meeting does not
    /// keep the text models from all others
    pub writing: Semaphore,
    words: watch::Sender<Words>,
}

impl Default for Meeting {
    fn default() -> Self {
        Self {
            paid_only: AtomicBool::default(),
            writing: Semaphore::new(8),
            words: watch::Sender::default(),
        }
    }
}

impl Meeting {
    /// Whether somebody is here for whom free keys may not be used
    pub fn paid_only(&self) -> bool {
        self.paid_only.load(Ordering::Relaxed)
    }

    /// Returns whether this is news.
    pub fn set_paid_only(&self, on: bool) -> bool {
        self.paid_only.swap(on, Ordering::Relaxed) != on
    }

    /// What is known about words now. It tells when somebody changes the glossary
    pub fn words(&self) -> watch::Receiver<Words> {
        self.words.subscribe()
    }

    pub fn hints(&self, lang: &str) -> Hints {
        self.words.borrow().hints(Some(lang))
    }

    /// Interpreters take it over with the next sentence.
    pub fn set_glossary(&self, own: Glossary) {
        self.words.send_modify(|words| words.own = own);
    }

    /// The list of the server and the names of people only matter to interpreters that start later.
    /// Whoever comes or goes must not interrupt one.
    pub fn set_quietly(&self, change: impl FnOnce(&mut Words)) {
        self.words.send_if_modified(|words| {
            change(words);
            false
        });
    }
}

pub struct Slots {
    most: usize,
    held: Mutex<(u64, Vec<Held>)>,
}

struct Held {
    id: u64,
    meeting: Arc<Meeting>,
    /// When its speaker was last heard
    heard: Instant,
    give_back: Arc<Notify>,
}

impl Slots {
    pub fn new(most: usize) -> Arc<Self> {
        Arc::new(Self {
            most,
            held: Mutex::default(),
        })
    }

    pub fn take(self: &Arc<Self>, meeting: &Arc<Meeting>) -> Option<Slot> {
        let mut held = self.held.lock().unwrap();
        let (next, held) = &mut *held;
        if held.len() >= self.most {
            let at = loser(held, meeting)?;
            // It closes a moment later. The place counts as ours from now on.
            held.swap_remove(at).give_back.notify_one();
        }
        *next += 1;
        let give_back = Arc::new(Notify::new());
        held.push(Held {
            id: *next,
            meeting: meeting.clone(),
            heard: Instant::now(),
            give_back: give_back.clone(),
        });
        Some(Slot {
            slots: self.clone(),
            id: *next,
            give_back,
        })
    }
}

/// The interpreter that has to go so that this meeting gets one. The other meeting still has at
/// least as many afterwards, so two of them never take the same one back and forth.
fn loser(held: &[Held], meeting: &Arc<Meeting>) -> Option<usize> {
    let count = |m: &Arc<Meeting>| held.iter().filter(|h| Arc::ptr_eq(&h.meeting, m)).count();
    let mine = count(meeting);
    let share = |h: &Held| count(&h.meeting);
    let most = held.iter().map(share).max()?;
    let candidates = held.iter().enumerate();
    candidates
        .filter(|(_, h)| most > mine + 1 && share(h) == most)
        .min_by_key(|(_, h)| h.heard)
        .map(|(at, _)| at)
}

/// The right to run one interpreter, until this is dropped.
pub struct Slot {
    slots: Arc<Slots>,
    id: u64,
    give_back: Arc<Notify>,
}

impl Slot {
    /// Its speaker says something.
    pub fn heard(&self) {
        let mut held = self.slots.held.lock().unwrap();
        if let Some(held) = held.1.iter_mut().find(|h| h.id == self.id) {
            held.heard = Instant::now();
        }
    }

    /// Ends when another meeting needs this place.
    pub async fn wanted_back(&self) {
        self.give_back.notified().await;
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.slots
            .held
            .lock()
            .unwrap()
            .1
            .retain(|h| h.id != self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;

    #[tokio::test(start_paused = true)]
    async fn a_new_meeting_gets_a_place_from_the_one_with_the_most() {
        let slots = Slots::new(4);
        let [big, small, third] = [(); 3].map(|_| Arc::new(Meeting::default()));
        let mut bigs = Vec::new();
        for _ in 0..4 {
            bigs.push(slots.take(&big).expect("alone, it may have them all"));
            tokio::time::advance(std::time::Duration::from_secs(1)).await;
        }
        assert!(slots.take(&big).is_none(), "never more than the limit");
        bigs[0].heard();

        let first = slots.take(&small).unwrap();
        let gone = |bigs: &[Slot]| -> Vec<usize> {
            let asked = bigs.iter().enumerate();
            let asked = asked.filter(|(_, s)| s.wanted_back().now_or_never().is_some());
            asked.map(|(at, _)| at).collect()
        };
        assert_eq!(gone(&bigs), [1], "the one that was silent the longest");
        drop(bigs.remove(1));
        assert_eq!(slots.held.lock().unwrap().1.len(), 4, "freed only once");

        let second = slots.take(&small).unwrap();
        assert_eq!(gone(&bigs), [1]);
        drop(bigs.remove(1));
        assert!(slots.take(&small).is_none(), "two and two is fair");
        assert!(slots.take(&big).is_none());
        assert!(slots.take(&third).is_some(), "a third one gets its place");
        drop((first, second));
        assert!(slots.take(&big).is_some(), "what is free is for anybody");
    }
}
