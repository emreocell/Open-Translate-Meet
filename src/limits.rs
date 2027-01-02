//! How much one visitor may do, so that nobody can take a server away from the others.

use std::collections::HashMap;
use std::hash::Hash;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// More addresses than this at once, and those that did nothing lately are forgotten.
const ADDRESSES: usize = 10_000;

/// The address that counts for limits. One connection to the internet has a whole IPv6 network of
/// this size for itself. Inside a private network everybody may share one, so there each counts.
pub fn visitor(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) if !v6.is_unique_local() && !v6.is_unicast_link_local() => {
            Ipv6Addr::from_bits(v6.to_bits() & !u128::from(u64::MAX)).into()
        }
        ip => ip,
    }
}

/// Counts attempts in fixed windows, for each of some keys.
pub struct Windows<K>(Mutex<HashMap<K, Window>>);

/// When it ends, and the attempts until now
type Window = (Instant, u32);

impl<K> Default for Windows<K> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<K: Eq + Hash> Windows<K> {
    pub fn allow(&self, key: K, max: u32, window: Duration) -> bool {
        let mut hits = self.0.lock().unwrap();
        let now = Instant::now();
        if hits.len() > ADDRESSES {
            hits.retain(|_, (until, _)| now < *until);
        }
        let entry = hits.entry(key).or_insert((now + window, 0));
        if now >= entry.0 {
            *entry = (now + window, 0);
        }
        entry.1 += 1;
        entry.1 <= max
    }
}

/// Counts attempts per address. Enough to slow down guessing.
#[derive(Default)]
pub struct RateLimit {
    hits: Windows<(IpAddr, &'static str)>,
}

impl RateLimit {
    pub fn allow(&self, ip: IpAddr, what: &'static str, max: u32, window: Duration) -> bool {
        self.hits.allow((visitor(ip), what), max, window)
    }
}

/// So much at once, and then so much per second
#[derive(Clone, Copy)]
pub struct Rate {
    pub most: f64,
    pub per_second: f64,
}

/// Something that is used up and fills again.
pub struct Budget {
    rate: Rate,
    left: f64,
    at: Instant,
}

impl Budget {
    pub fn new(rate: Rate) -> Self {
        Self {
            rate,
            left: rate.most,
            at: Instant::now(),
        }
    }

    pub fn left(&mut self) -> f64 {
        let now = Instant::now();
        let more = (now - self.at).as_secs_f64() * self.rate.per_second;
        (self.left, self.at) = ((self.left + more).min(self.rate.most), now);
        self.left
    }

    /// Takes this much, or nothing when there is less.
    pub fn take(&mut self, much: f64) -> bool {
        let enough = self.left() >= much;
        if enough {
            self.left -= much;
        }
        enough
    }
}

/// The same budget for every visitor
pub struct Budgets {
    rate: Rate,
    of: Mutex<HashMap<IpAddr, Budget>>,
}

impl Budgets {
    pub fn new(rate: Rate) -> Self {
        Self {
            rate,
            of: Mutex::default(),
        }
    }

    pub fn left(&self, ip: IpAddr) -> f64 {
        let mut of = self.of.lock().unwrap();
        of.get_mut(&visitor(ip))
            .map_or(self.rate.most, Budget::left)
    }

    pub fn take(&self, ip: IpAddr, much: f64) -> bool {
        let mut of = self.of.lock().unwrap();
        if of.len() > ADDRESSES {
            // Whoever has everything left is the same as a stranger.
            of.retain(|_, budget| budget.left() < budget.rate.most);
        }
        of.entry(visitor(ip))
            .or_insert_with(|| Budget::new(self.rate))
            .take(much)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn rate_limit_blocks_then_recovers() {
        let limit = RateLimit::default();
        let ip = IpAddr::from([10, 0, 0, 1]);
        let window = Duration::from_millis(40);
        assert!(limit.allow(ip, "join", 2, window));
        assert!(limit.allow(ip, "join", 2, window));
        assert!(!limit.allow(ip, "join", 2, window));
        assert!(limit.allow(ip, "create", 2, window));
        std::thread::sleep(window * 2);
        assert!(limit.allow(ip, "join", 2, window));
    }

    #[test]
    fn a_crowd_does_not_end_the_longer_windows_of_others() {
        let limit = RateLimit::default();
        let hour = Duration::from_secs(3600);
        assert!(limit.allow(ip("192.0.2.1"), "create", 1, hour));
        for n in 0..=ADDRESSES as u32 {
            limit.allow(IpAddr::from(n.to_be_bytes()), "join", 1, Duration::ZERO);
        }
        assert!(!limit.allow(ip("192.0.2.1"), "create", 1, hour));
        assert!(limit.hits.0.lock().unwrap().len() < 10);
    }

    #[test]
    fn one_network_is_one_visitor() {
        let same = |a, b| visitor(ip(a)) == visitor(ip(b));
        assert!(same("2001:db8:1:1::1", "2001:db8:1:1:ffff::2"));
        assert!(!same("2001:db8:1:1::1", "2001:db8:1:2::1"));
        assert!(same("::ffff:192.0.2.1", "192.0.2.1"));
        assert!(!same("::ffff:192.0.2.1", "::ffff:192.0.2.2"));
        // Tailscale and local networks
        assert!(!same("fd7a:115c:a1e0::1", "fd7a:115c:a1e0::2"));
        assert!(!same("fe80::1", "fe80::2"));
    }

    #[test]
    fn a_budget_fills_up_again_but_not_beyond_its_size() {
        let rate = Rate {
            most: 2.0,
            per_second: 50.0,
        };
        let all = Budgets::new(rate);
        let [one, other] = ["192.0.2.1", "192.0.2.2"].map(ip);
        assert!(!all.take(one, 3.0) && all.take(one, 2.0) && !all.take(one, 1.0));
        assert!(all.take(other, 2.0));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(all.left(one), 2.0);
    }
}
