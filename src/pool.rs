//! Spreads work over several API keys and providers, and steps around one that has run out.
//!
//! Free tiers allow few requests, and few sessions at once. With more than one key, new work goes
//! to the least busy one. A key that gets refused rests for a while, and the next one takes over.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::time::Instant;

/// After this long, a lane that was too full gets one more piece of work.
const GROWS: Duration = Duration::from_secs(600);

pub struct Pool<T> {
    lanes: Vec<Lane<T>>,
    /// Work that starts at the same moment chooses one after the other. Otherwise all of it would
    /// find the same lane idle
    choosing: Mutex<()>,
}

struct Lane<T> {
    with: T,
    /// Provider and number of the key, for the log. Never the key itself
    name: String,
    /// Lanes with a higher rank only help out when all lower ones rest
    rank: usize,
    load: Mutex<Load>,
}

#[derive(Default)]
struct Load {
    busy: usize,
    last: Option<Instant>,
    rests_until: Option<Instant>,
    failures: u32,
    /// How much work at once was still fine when more was refused, and when that was
    most: Option<(usize, Instant)>,
    /// Rests because its limit is used up or its key was refused, so asking again is pointless
    spent: bool,
}

/// For whoever runs the server
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct LaneState {
    busy: usize,
    /// Seconds until it is used again
    rests: Option<u64>,
    /// Rests because its limit is used up or the provider refused it
    spent: bool,
    /// How much work at once it took before one more was refused
    most: Option<usize>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Trouble {
    /// The limit of the key is used up
    Quota,
    /// Too much within a minute, so the next one is fine again
    Minute,
    /// Google counts some models by the day, separately for each key and model
    Day,
    /// The provider does not accept the key
    Refused,
    /// The network, or a provider having a bad day
    Other,
}

impl Trouble {
    /// Providers say it in a status, a close reason or a message. All of them reach us as text.
    pub fn of(reason: &str) -> Self {
        let reason = reason.to_ascii_lowercase();
        let says = |words: &[&str]| words.iter().any(|w| reason.contains(w));
        if says(&[
            "429",
            "quota",
            "rate limit",
            "rate_limit",
            "resource_exhausted",
            "resource exhausted",
            "too many requests",
            "billing",
        ]) {
            // Google names the limit (`...PerDayPerProjectPerModel`) or says `retry in 17h3m`.
            let wait = reason.split_once("retry in ").map(|(_, wait)| wait);
            let wait = wait.and_then(|wait| wait.split_whitespace().next());
            if reason.contains("perday") || wait.is_some_and(|w| w.contains('h')) {
                Self::Day
            } else if reason.contains("minute") || wait.is_some() {
                Self::Minute
            } else {
                Self::Quota
            }
        } else if says(&[
            "401",
            "403",
            "api key",
            "api_key",
            "unauthenticated",
            "permission",
        ]) {
            Self::Refused
        } else {
            Self::Other
        }
    }

    /// For models whose limits only count minutes, even when the provider does not say which
    /// limit it was
    pub fn by_the_minute(self) -> Self {
        match self {
            Self::Quota => Self::Minute,
            other => other,
        }
    }

    fn rest(self, failures: u32) -> Duration {
        let (first, most) = match self {
            Self::Day => return until_reset(SystemTime::now()),
            Self::Quota => (60, 1800),
            Self::Minute => (60, 60),
            Self::Refused => (600, 1800),
            Self::Other => (3, 60),
        };
        Duration::from_secs((first << failures.min(10)).min(most))
    }
}

/// Google counts from midnight on the Pacific coast, in winter. In summer this is an hour late.
fn until_reset(now: SystemTime) -> Duration {
    const DAY: u64 = 24 * 3600;
    let now = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    Duration::from_secs(DAY - (now + DAY - 8 * 3600) % DAY)
}

impl Load {
    /// What one more piece would probably break. A limit can grow, so it is tested again bit by bit.
    fn is_full(&self, now: Instant) -> bool {
        self.most.is_some_and(|(most, since)| {
            let more = (now - since).as_secs() / GROWS.as_secs();
            self.busy >= most + more as usize
        })
    }
}

impl<T> Pool<T> {
    /// Takes what to work with, its name for the log, and its rank.
    pub fn new(lanes: impl IntoIterator<Item = (T, String, usize)>) -> Arc<Self> {
        let lanes = lanes.into_iter().map(|(with, name, rank)| Lane {
            with,
            name,
            rank,
            load: Mutex::default(),
        });
        Arc::new(Self {
            lanes: lanes.collect(),
            choosing: Mutex::default(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.lanes.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.lanes.iter().map(|l| &l.with)
    }

    pub fn get(&self, at: usize) -> &T {
        &self.lanes[at].with
    }

    /// The best lane for the next piece of work. `tried` holds the ones that just failed at it.
    /// Resting lanes are only used when there is nothing else at all.
    pub fn next(self: &Arc<Self>, fits: impl Fn(&T) -> bool, tried: &[usize]) -> Option<Turn<T>> {
        let _alone = self.choosing.lock().unwrap();
        let at = self.best(fits, tried)?;
        let mut load = self.lanes[at].load.lock().unwrap();
        load.busy += 1;
        load.last = Some(Instant::now());
        drop(load);
        Some(Turn {
            pool: self.clone(),
            at,
        })
    }

    /// Whether `next` would find something
    pub fn has_next(&self, fits: impl Fn(&T) -> bool, tried: &[usize]) -> bool {
        self.best(fits, tried).is_some()
    }

    /// How long until the first lane is back, when every one of them is spent
    pub fn spent(&self) -> Option<Duration> {
        let now = Instant::now();
        let lanes = self.lanes.iter().map(|lane| {
            let load = lane.load.lock().unwrap();
            let until = load.rests_until.filter(|until| load.spent && *until > now);
            until.map(|until| until - now)
        });
        lanes.collect::<Option<Vec<_>>>()?.into_iter().min()
    }

    /// How the lane with this name does
    pub fn state(&self, name: &str) -> Option<LaneState> {
        let load = self
            .lanes
            .iter()
            .find(|l| l.name == name)?
            .load
            .lock()
            .unwrap();
        let now = Instant::now();
        let rests = load.rests_until.filter(|until| *until > now);
        Some(LaneState {
            busy: load.busy,
            rests: rests.map(|until| (until - now).as_secs()),
            spent: load.spent && rests.is_some(),
            most: load.most.map(|(most, _)| most),
        })
    }

    /// Pieces of work that run on the lane with this name
    pub fn busy(&self, name: &str) -> usize {
        let lane = self.lanes.iter().find(|l| l.name == name);
        lane.map_or(0, |l| l.load.lock().unwrap().busy)
    }

    fn best(&self, fits: impl Fn(&T) -> bool, tried: &[usize]) -> Option<usize> {
        let now = Instant::now();
        let candidates = self.lanes.iter().enumerate();
        // One that is full only gets more when all are, also those of the next rank.
        let ((rests_until, ..), at) = candidates
            .filter(|(at, lane)| fits(&lane.with) && !tried.contains(at))
            .map(|(at, lane)| {
                let load = lane.load.lock().unwrap();
                let rests_until = load.rests_until.filter(|until| *until > now);
                let full = load.is_full(now);
                ((rests_until, full, lane.rank, load.busy, load.last), at)
            })
            .min()?;
        (rests_until.is_none() || tried.is_empty()).then_some(at)
    }
}

/// A piece of work on one lane. The lane counts as busy until this is dropped.
pub struct Turn<T> {
    pool: Arc<Pool<T>>,
    pub at: usize,
}

impl<T> Turn<T> {
    pub fn with(&self) -> &T {
        self.pool.get(self.at)
    }

    pub fn name(&self) -> &str {
        &self.pool.lanes[self.at].name
    }

    /// Whether its limit was used up before, so asking again is pointless
    pub fn is_spent(&self) -> bool {
        let load = self.pool.lanes[self.at].load.lock().unwrap();
        load.spent && load.rests_until.is_some_and(|until| until > Instant::now())
    }

    pub fn worked(&self) {
        let mut load = self.pool.lanes[self.at].load.lock().unwrap();
        load.failures = 0;
        load.rests_until = None;
    }

    pub fn failed(&self, reason: &str) {
        self.failed_with(Trouble::of(reason));
    }

    pub fn failed_with(&self, trouble: Trouble) {
        let mut load = self.pool.lanes[self.at].load.lock().unwrap();
        let now = Instant::now();
        // When a lane breaks, all its work fails one after the other. Only the first one tells how
        // much was too much.
        let first = load.rests_until.is_none_or(|until| until <= now);
        if first && load.busy > 1 && matches!(trouble, Trouble::Quota | Trouble::Minute) {
            load.most = Some((load.busy - 1, now));
        }
        load.rests_until = Some(now + trouble.rest(load.failures));
        load.failures += 1;
        load.spent = trouble != Trouble::Other;
    }
}

impl<T> Drop for Turn<T> {
    fn drop(&mut self) {
        self.pool.lanes[self.at].load.lock().unwrap().busy -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(ranks: &[usize]) -> Arc<Pool<usize>> {
        let lane = |(at, rank): (usize, &usize)| (at, format!("key {at}"), *rank);
        Pool::new(ranks.iter().enumerate().map(lane))
    }

    fn any(_: &usize) -> bool {
        true
    }

    #[tokio::test(start_paused = true)]
    async fn work_goes_to_the_least_busy_key() {
        let pool = pool(&[0, 0, 0]);
        let mut held: Vec<_> = (0..3).map(|_| pool.next(any, &[]).unwrap()).collect();
        let mut used: Vec<_> = held.iter().map(|t| t.at).collect();
        used.sort();
        assert_eq!(used, [0, 1, 2]);
        let free = held.remove(1).at;
        assert_eq!(pool.next(any, &[]).unwrap().at, free);
    }

    #[test]
    fn work_that_starts_at_the_same_moment_is_shared_too() {
        for _ in 0..500 {
            let (pool, start) = (pool(&[0, 0]), std::sync::Barrier::new(2));
            let take = || {
                start.wait();
                pool.next(any, &[]).unwrap()
            };
            let (one, two) = std::thread::scope(|s| {
                let (one, two) = (s.spawn(take), s.spawn(take));
                (one.join().unwrap(), two.join().unwrap())
            });
            assert_ne!(one.at, two.at);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_spent_key_rests_and_comes_back() {
        let pool = pool(&[0, 1]);
        let turn = pool.next(any, &[]).unwrap();
        turn.failed("closed by provider: 1011 You exceeded your current quota");
        assert_eq!(
            pool.next(any, &[turn.at]).unwrap().at,
            1,
            "the second helps"
        );
        assert_eq!(pool.next(any, &[]).unwrap().at, 1, "also for new work");
        tokio::time::advance(Duration::from_secs(61)).await;
        let turn = pool.next(any, &[]).unwrap();
        assert_eq!(turn.at, 0);
        turn.failed("provider answered HTTP 429 Too Many Requests");
        tokio::time::advance(Duration::from_secs(61)).await;
        assert_eq!(pool.next(any, &[]).unwrap().at, 1, "rests longer now");
    }

    #[tokio::test(start_paused = true)]
    async fn a_key_is_not_filled_beyond_what_it_took_before() {
        let pool = pool(&[0, 1]);
        let mut held: Vec<_> = (0..3).map(|_| pool.next(any, &[]).unwrap()).collect();
        assert!(held.iter().all(|t| t.at == 0), "the second only helps out");
        for turn in held.drain(..) {
            turn.failed("429 limit: 20000, tokens per minute");
        }
        tokio::time::advance(Duration::from_secs(61)).await;
        let mut at = || {
            held.push(pool.next(any, &[]).unwrap());
            held.last().unwrap().at
        };
        assert_eq!([at(), at(), at(), at()], [0, 0, 1, 1], "two were fine");
        tokio::time::advance(GROWS).await;
        assert_eq!(
            [at(), at()],
            [0, 1],
            "one more, to see whether that works now"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_only_key_is_tried_again_but_not_in_the_same_round() {
        let pool = pool(&[0]);
        let turn = pool.next(any, &[]).unwrap();
        turn.failed("network: connection refused");
        assert!(pool.next(any, &[turn.at]).is_none());
        assert_eq!(pool.next(any, &[]).unwrap().at, 0);
        assert!(pool.next(|_| false, &[]).is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn says_how_long_everything_is_spent() {
        let pool = pool(&[0, 1]);
        let [first, second] = [0, 1].map(|at| pool.next(any, &[1 - at]).unwrap());
        assert_eq!(pool.busy("key 0"), 1);
        first.failed("429");
        assert_eq!(pool.spent(), None);
        second.failed("network: connection refused");
        assert_eq!(pool.spent(), None, "that may work the next time");
        second.failed("429");
        assert_eq!(pool.spent(), Some(Duration::from_secs(60)));
        tokio::time::advance(Duration::from_secs(61)).await;
        assert_eq!(pool.spent(), None);
    }

    #[test]
    fn understands_why_a_provider_said_no() {
        for quota in [
            "provider answered HTTP 429 Too Many Requests",
            "closed by provider: 1011 RESOURCE_EXHAUSTED",
            "insufficient_quota",
        ] {
            assert_eq!(Trouble::of(quota), Trouble::Quota, "{quota}");
        }
        assert_eq!(
            Trouble::of("closed by provider: 1008 API key not valid"),
            Trouble::Refused
        );
        let minute = "429 limit: 20000, tokens per minute. Check your quota";
        assert_eq!(Trouble::of(minute), Trouble::Minute);
        let day = "429 Too Many Requests: spent GenerateRequestsPerDayPerProjectPerModel-FreeTier";
        assert_eq!(Trouble::of(day), Trouble::Day);
        let wait = |wait| Trouble::of(&format!("429: quota. Please retry in {wait}"));
        assert_eq!(wait("17h2m3.5s."), Trouble::Day);
        assert_eq!(wait("43.2s."), Trouble::Minute);
        let evening = UNIX_EPOCH + Duration::from_secs(20_000 * 86_400 + 15 * 3600);
        assert_eq!(until_reset(evening), Duration::from_secs(17 * 3600));
        assert_eq!(Trouble::Minute.rest(5), Duration::from_secs(60));
        assert_eq!(Trouble::Other.by_the_minute(), Trouble::Other);
        assert_eq!(Trouble::of("timed out while connecting"), Trouble::Other);
    }
}
