//! Fixed-window in-memory rate limiter keyed by string (client IP, token prefix, ...).

use dashmap::DashMap;
use std::time::{Duration, Instant};

pub struct RateLimiter {
    limit: u32,
    window: Duration,
    hits: DashMap<String, (Instant, u32)>,
}

impl RateLimiter {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            hits: DashMap::new(),
        }
    }

    /// Counts one attempt. `Err(retry_after)` when the key is over the limit.
    pub fn check(&self, key: &str, now: Instant) -> Result<(), Duration> {
        let mut slot = self.hits.entry(key.to_owned()).or_insert((now, 0));
        if now.duration_since(slot.0) >= self.window {
            *slot = (now, 0);
        }
        if slot.1 >= self.limit {
            return Err(self.window.saturating_sub(now.duration_since(slot.0)));
        }
        slot.1 += 1;
        Ok(())
    }

    /// Remaining block time if `key` is currently over the limit; does not count an attempt.
    pub fn is_limited(&self, key: &str, now: Instant) -> Option<Duration> {
        let slot = self.hits.get(key)?;
        if now.duration_since(slot.0) >= self.window || slot.1 < self.limit {
            return None;
        }
        Some(self.window.saturating_sub(now.duration_since(slot.0)))
    }

    /// Forgets a key (e.g. after a successful login).
    pub fn reset(&self, key: &str) {
        self.hits.remove(key);
    }

    pub fn gc(&self, now: Instant) {
        self.hits
            .retain(|_, (start, _)| now.duration_since(*start) < self.window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_limit_and_recovers() {
        let rl = RateLimiter::new(3, Duration::from_secs(60));
        let t0 = Instant::now();
        for _ in 0..3 {
            assert!(rl.check("ip", t0).is_ok());
        }
        let retry = rl.check("ip", t0 + Duration::from_secs(10)).unwrap_err();
        assert_eq!(retry, Duration::from_secs(50));
        assert!(rl.check("other", t0).is_ok(), "keys are independent");
        assert!(
            rl.check("ip", t0 + Duration::from_secs(61)).is_ok(),
            "window expired"
        );
    }

    #[test]
    fn is_limited_peeks_without_counting() {
        let rl = RateLimiter::new(2, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(rl.is_limited("k", t0).is_none());
        rl.check("k", t0).unwrap();
        assert!(
            rl.is_limited("k", t0).is_none(),
            "peeking must not consume attempts"
        );
        rl.check("k", t0).unwrap();
        assert_eq!(
            rl.is_limited("k", t0 + Duration::from_secs(10)),
            Some(Duration::from_secs(50))
        );
        assert!(rl.is_limited("k", t0 + Duration::from_secs(61)).is_none());
    }

    #[test]
    fn reset_and_gc() {
        let rl = RateLimiter::new(1, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(rl.check("a", t0).is_ok());
        assert!(rl.check("a", t0).is_err());
        rl.reset("a");
        assert!(rl.check("a", t0).is_ok());
        rl.gc(t0 + Duration::from_secs(120));
        assert!(rl.hits.is_empty());
    }
}
