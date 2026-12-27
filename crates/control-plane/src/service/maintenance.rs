//! Periodic housekeeping.

use crate::app::SharedState;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

const BATCH_RETENTION_DAYS: i64 = 30;

pub async fn run(state: SharedState, shutdown: CancellationToken) {
    let mut tick = tokio::time::interval(Duration::from_secs(3600));
    loop {
        tokio::select! {
            _ = shutdown.cancelled() => return,
            _ = tick.tick() => {
                let now = Instant::now();
                state.devices.gc(now);
                state.login_limiter.gc(now);
                state.install_limiter.gc(now);
                state.sub_limiter.gc(now);
                state.sub_fail_limiter.gc(now);
                if let Err(e) = crate::repo::subscription::prune_logs(&state.pool, 30).await {
                    warn!("prune subscription logs failed: {e:#}");
                }
                match crate::repo::nodes::prune_traffic_batches(&state.pool, BATCH_RETENTION_DAYS).await {
                    Ok(0) => {}
                    Ok(n) => info!(rows = n, "pruned old traffic batch markers"),
                    Err(e) => warn!("prune traffic batches failed: {e:#}"),
                }
            }
        }
    }
}
