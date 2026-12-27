//! Idempotency rules shared by agent and panel.
//!
//! * Base config: monotonic `revision` + SHA-256; Xray restarts only on a hash change.
//! * User deltas: strictly `+1` `sequence_id` per node; stale deltas are dropped,
//!   gaps force a full resync.

/// What the agent should do with an incoming `UserDelta`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeltaDecision {
    /// `sequence_id == last_applied + 1`.
    Apply,
    /// Already applied or older: ack as stale, change nothing.
    Stale,
    /// Missed deltas: request `FullUserSync`.
    Gap { expected: u64 },
}

pub fn classify_delta(last_applied: u64, incoming: u64) -> DeltaDecision {
    let expected = last_applied.saturating_add(1);
    if incoming <= last_applied {
        DeltaDecision::Stale
    } else if incoming == expected {
        DeltaDecision::Apply
    } else {
        DeltaDecision::Gap { expected }
    }
}

/// What the agent should do with an incoming `ApplyBaseConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigDecision {
    /// Older revision than the one applied.
    Stale,
    /// Same content hash: adopt the revision number, no validation, no restart.
    Unchanged,
    /// New content: `xray run -test`, then restart.
    Apply,
}

pub fn classify_config(
    current_revision: u64,
    current_sha256: &str,
    incoming_revision: u64,
    incoming_sha256: &str,
) -> ConfigDecision {
    if incoming_revision < current_revision {
        ConfigDecision::Stale
    } else if current_sha256.eq_ignore_ascii_case(incoming_sha256) {
        ConfigDecision::Unchanged
    } else {
        ConfigDecision::Apply
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas() {
        assert_eq!(classify_delta(5, 6), DeltaDecision::Apply);
        assert_eq!(classify_delta(5, 5), DeltaDecision::Stale);
        assert_eq!(classify_delta(5, 1), DeltaDecision::Stale);
        assert_eq!(classify_delta(5, 8), DeltaDecision::Gap { expected: 6 });
        assert_eq!(classify_delta(0, 1), DeltaDecision::Apply);
        assert_eq!(classify_delta(u64::MAX, u64::MAX), DeltaDecision::Stale);
    }

    #[test]
    fn configs() {
        assert_eq!(classify_config(3, "aa", 2, "bb"), ConfigDecision::Stale);
        assert_eq!(classify_config(3, "aa", 4, "AA"), ConfigDecision::Unchanged);
        assert_eq!(classify_config(3, "aa", 4, "bb"), ConfigDecision::Apply);
        assert_eq!(classify_config(0, "", 1, "bb"), ConfigDecision::Apply);
    }
}
