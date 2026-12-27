//! Outbound ControlStream client: connect, reconnect with backoff, run sessions.

mod connect;
mod handlers;
mod session;

use crate::context::AgentContext;
use session::SessionEnd;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tracing::{info, warn};

const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// A session shorter than this does not reset the backoff (flapping protection).
const HEALTHY_SESSION: Duration = Duration::from_secs(30);

struct Backoff {
    current: Duration,
}

impl Backoff {
    fn new() -> Self {
        Self {
            current: MIN_BACKOFF,
        }
    }

    fn reset(&mut self) {
        self.current = MIN_BACKOFF;
    }

    /// Current delay plus up to 1 s of jitter; doubles the next delay up to the cap.
    fn next_delay(&mut self) -> Duration {
        let jitter_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| u64::from(d.subsec_millis()))
            .unwrap_or(0);
        let delay = self.current + Duration::from_millis(jitter_ms);
        self.current = (self.current * 2).min(MAX_BACKOFF);
        delay
    }
}

pub async fn run_control_loop(ctx: Arc<AgentContext>) {
    let mut backoff = Backoff::new();
    let mut preferred = 0usize;
    while !ctx.shutdown.is_cancelled() {
        match connect::connect(&ctx, preferred).await {
            Ok((channel, idx)) => {
                preferred = idx;
                info!(endpoint = %ctx.identity.endpoints[idx], "connected to panel");
                let started = Instant::now();
                match session::run_session(&ctx, channel).await {
                    Ok(SessionEnd::Shutdown) => break,
                    Ok(SessionEnd::Closed) => warn!("control stream closed by panel"),
                    Err(e) => warn!("control session ended: {e:#}"),
                }
                if started.elapsed() >= HEALTHY_SESSION {
                    backoff.reset();
                }
            }
            Err(e) => warn!("cannot reach panel: {e:#}"),
        }
        let delay = backoff.next_delay();
        tokio::select! {
            _ = ctx.shutdown.cancelled() => break,
            _ = tokio::time::sleep(delay) => {}
        }
    }
    info!("control loop stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_caps() {
        let mut b = Backoff::new();
        let mut prev = Duration::ZERO;
        for _ in 0..10 {
            let d = b.next_delay();
            assert!((MIN_BACKOFF..=MAX_BACKOFF + Duration::from_secs(1)).contains(&d));
            assert!(b.current >= prev);
            prev = b.current;
        }
        assert_eq!(b.current, MAX_BACKOFF);
        b.reset();
        assert_eq!(b.current, MIN_BACKOFF);
    }
}
