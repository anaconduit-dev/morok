//! Device-limit tracking from agents' `OnlineReport`s.
//!
//! In-memory sliding window of distinct client IPs per user across all nodes. Policy in this
//! stage is `warn` (log + audit, throttled); temporary blocking arrives with the REST settings.

use dashmap::DashMap;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const WINDOW: Duration = Duration::from_secs(5 * 60);
const WARN_EVERY: Duration = Duration::from_secs(10 * 60);

struct Seen {
    ip: String,
    node: Uuid,
    at: Instant,
}

#[derive(Default)]
pub struct DeviceTracker {
    seen: DashMap<String, Vec<Seen>>,
    last_warn: DashMap<String, Instant>,
}

impl DeviceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces what `node` reported for `email`.
    pub fn report(&self, node: Uuid, email: &str, ips: &[String], now: Instant) {
        let mut entry = self.seen.entry(email.to_owned()).or_default();
        entry.retain(|s| s.node != node && now.duration_since(s.at) <= WINDOW);
        entry.extend(ips.iter().map(|ip| Seen {
            ip: ip.clone(),
            node,
            at: now,
        }));
    }

    pub fn distinct_ips(&self, email: &str, now: Instant) -> usize {
        let Some(entry) = self.seen.get(email) else {
            return 0;
        };
        let mut ips: Vec<&str> = entry
            .iter()
            .filter(|s| now.duration_since(s.at) <= WINDOW)
            .map(|s| s.ip.as_str())
            .collect();
        ips.sort_unstable();
        ips.dedup();
        ips.len()
    }

    /// Users with at least one live IP in the window.
    pub fn online_users(&self, now: Instant) -> usize {
        self.seen
            .iter()
            .filter(|e| e.value().iter().any(|s| now.duration_since(s.at) <= WINDOW))
            .count()
    }

    /// `max_devices == 0` means unlimited.
    pub fn exceeds(&self, email: &str, max_devices: u32, now: Instant) -> bool {
        max_devices > 0 && self.distinct_ips(email, now) > max_devices as usize
    }

    /// True at most once per `WARN_EVERY` per user.
    pub fn should_warn(&self, email: &str, now: Instant) -> bool {
        let due = self
            .last_warn
            .get(email)
            .is_none_or(|t| now.duration_since(*t) >= WARN_EVERY);
        if due {
            self.last_warn.insert(email.to_owned(), now);
        }
        due
    }

    /// Drops users whose data is entirely outside the window.
    pub fn gc(&self, now: Instant) {
        self.seen.retain(|_, v| {
            v.retain(|s| now.duration_since(s.at) <= WINDOW);
            !v.is_empty()
        });
        self.last_warn
            .retain(|_, t| now.duration_since(*t) < WARN_EVERY * 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_distinct_ips_across_nodes() {
        let t = DeviceTracker::new();
        let (n1, n2) = (Uuid::new_v4(), Uuid::new_v4());
        let now = Instant::now();
        t.report(n1, "u", &["1.1.1.1".into(), "2.2.2.2".into()], now);
        t.report(n2, "u", &["2.2.2.2".into(), "3.3.3.3".into()], now);
        assert_eq!(t.distinct_ips("u", now), 3);
        assert!(t.exceeds("u", 2, now));
        assert!(!t.exceeds("u", 3, now));
        assert!(!t.exceeds("u", 0, now), "0 = unlimited");
        assert_eq!(t.online_users(now), 1);
        assert_eq!(t.online_users(now + WINDOW + Duration::from_secs(1)), 0);
    }

    #[test]
    fn a_new_report_replaces_the_nodes_previous_one_and_old_data_expires() {
        let t = DeviceTracker::new();
        let n = Uuid::new_v4();
        let now = Instant::now();
        t.report(n, "u", &["1.1.1.1".into(), "2.2.2.2".into()], now);
        t.report(n, "u", &["1.1.1.1".into()], now);
        assert_eq!(t.distinct_ips("u", now), 1);
        assert_eq!(
            t.distinct_ips("u", now + WINDOW + Duration::from_secs(1)),
            0
        );
        t.gc(now + WINDOW + Duration::from_secs(1));
        assert_eq!(t.distinct_ips("missing", now), 0);
    }

    #[test]
    fn warnings_are_throttled() {
        let t = DeviceTracker::new();
        let now = Instant::now();
        assert!(t.should_warn("u", now));
        assert!(!t.should_warn("u", now + Duration::from_secs(60)));
        assert!(t.should_warn("u", now + WARN_EVERY + Duration::from_secs(1)));
    }
}
