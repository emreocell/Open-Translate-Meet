//! Files in the chat of a meeting: who may send and get them, and when they go.

use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

use super::*;
use crate::files::{Claim, Refusal};

/// How many files one person can send at once and then in a minute, and how many side by side
const UPLOADS: Rate = Rate {
    most: 10.0,
    per_second: 10.0 / 60.0,
};
const SIDE_BY_SIDE: usize = 3;
/// Downloads of one person side by side. More of them wait
const DOWNLOADS: usize = 6;
/// A file whose message does not come goes after this.
const UNSENT: Duration = Duration::from_secs(60);

/// Opens the files of this meeting, for as long as somebody has their seat
pub(super) struct Pass {
    pub secret: String,
    /// Uploads and downloads watch this, and end when it is dropped.
    here: watch::Sender<()>,
    side_by_side: Arc<Semaphore>,
    uploads: Budget,
    downloads: Arc<Semaphore>,
}

impl Pass {
    pub fn new() -> Self {
        Self {
            secret: crate::secret(24),
            here: watch::Sender::new(()),
            side_by_side: Arc::new(Semaphore::new(SIDE_BY_SIDE)),
            uploads: Budget::new(UPLOADS),
            downloads: Arc::new(Semaphore::new(DOWNLOADS)),
        }
    }
}

/// Somebody may send one file now
pub struct Ticket {
    pub by: PeerId,
    pub claim: Claim,
    pub here: watch::Receiver<()>,
    _turn: OwnedSemaphorePermit,
}

pub struct Opened {
    pub file: Arc<File>,
    pub here: watch::Receiver<()>,
    pub turns: Arc<Semaphore>,
}

pub(super) struct Kept {
    pub about: SentFile,
    file: Arc<File>,
    /// Who uploaded it and until when it waits, while it is in no message yet
    unsent: Option<(PeerId, Instant)>,
}

impl Room {
    fn holder(&mut self, pass: &str) -> Result<&mut Member, Refusal> {
        let holds = |m: &&mut Member| {
            m.seated()
                && matches!(&m.link, Link::Browser(s) if crate::same_secret(&s.pass.secret, pass))
        };
        self.members.iter_mut().find(holds).ok_or(Refusal::NotHere)
    }

    pub(super) fn upload(
        &mut self,
        pass: &str,
        ip: IpAddr,
        size: usize,
    ) -> Result<Ticket, Refusal> {
        let allowed = self.rules.allowed;
        let member = self.holder(pass)?;
        if !member.may_send(&allowed) {
            return Err(Refusal::NotAllowed);
        }
        let by = member.id;
        let pass = &mut member.seat().ok_or(Refusal::NotHere)?.pass;
        let turn = pass.side_by_side.clone().try_acquire_owned();
        let turn = turn.map_err(|_| Refusal::TooMany)?;
        if !pass.uploads.take(1.0) {
            return Err(Refusal::TooMany);
        }
        let here = pass.here.subscribe();
        Ok(Ticket {
            by,
            claim: self.ctx.files.claim(&self.rules.id, ip, size)?,
            here,
            _turn: turn,
        })
    }

    pub(super) fn uploaded(&mut self, by: PeerId, file: File) -> Result<SentFile, Refusal> {
        let allowed = self.rules.allowed;
        let member = self.member(by).ok_or(Refusal::NotHere)?;
        if !member.may_send(&allowed) {
            return Err(Refusal::NotAllowed);
        }
        let about = SentFile {
            id: crate::secret(16),
            name: file.name.clone(),
            mime: file.mime,
            size: file.data.len(),
            width: file.size.map(|s| s.0),
            height: file.size.map(|s| s.1),
        };
        self.files.push(Kept {
            about: about.clone(),
            file: Arc::new(file),
            unsent: Some((by, Instant::now() + UNSENT)),
        });
        Ok(about)
    }

    pub(super) fn file(&mut self, pass: &str, id: &str) -> Result<Opened, Refusal> {
        let seat = self.holder(pass)?.seat().ok_or(Refusal::NotHere)?;
        let (here, turns) = (seat.pass.here.subscribe(), seat.pass.downloads.clone());
        let mut sent = self.files.iter().filter(|f| f.unsent.is_none());
        let kept = sent.find(|f| f.about.id == id).ok_or(Refusal::NotFound)?;
        Ok(Opened {
            file: kept.file.clone(),
            here,
            turns,
        })
    }

    /// Makes an uploaded file part of a message, once, and only for whoever uploaded it.
    pub(super) fn attach(&mut self, by: PeerId, id: &str) -> Option<SentFile> {
        let mut files = self.files.iter_mut();
        let kept = files.find(|f| f.about.id == id && f.unsent.is_some_and(|(p, _)| p == by))?;
        kept.unsent = None;
        Some(kept.about.clone())
    }

    /// The message of this file is gone.
    pub(super) fn forget_file(&mut self, chat: &Chat) {
        if let Some(gone) = &chat.file {
            self.files.retain(|f| f.about.id != gone.id);
        }
    }

    /// Lets go of files that nobody will send any more.
    pub(super) fn clear_unsent(&mut self, now: Instant) {
        let members = &self.members;
        self.files.retain(|f| {
            f.unsent
                .is_none_or(|(by, until)| now < until && members.iter().any(|m| m.id == by))
        });
    }
}
