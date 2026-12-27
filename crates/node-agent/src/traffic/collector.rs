//! Polls Xray's StatsService every 10 s with `reset = true` and buffers the deltas in SQLite.
//! On shutdown it does one last collection so nothing counted by Xray is lost.

use crate::{
    context::{now_unix, AgentContext},
    storage::StoredEntry,
};
use std::{sync::Arc, time::Duration};
use tokio::time::{interval, MissedTickBehavior};
use tracing::{debug, warn};
use xray_common::consts::TRAFFIC_POLL_INTERVAL_SECS;

pub async fn run(ctx: Arc<AgentContext>) {
    let mut tick = interval(Duration::from_secs(TRAFFIC_POLL_INTERVAL_SECS));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut window_start = now_unix();
    loop {
        tokio::select! {
            _ = ctx.shutdown.cancelled() => {
                collect_once(&ctx, &mut window_start).await;
                return;
            }
            _ = tick.tick() => collect_once(&ctx, &mut window_start).await,
        }
    }
}

async fn collect_once(ctx: &Arc<AgentContext>, window_start: &mut i64) {
    let window_end = now_unix();
    if !ctx.xray.is_running() {
        *window_start = window_end;
        return;
    }
    let stats = match ctx.api.query_user_traffic(true).await {
        Ok(s) => s,
        Err(e) => {
            // The window start is kept: counters were not reset, nothing is lost.
            debug!("traffic poll failed: {e:#}");
            return;
        }
    };
    let entries: Vec<StoredEntry> = stats
        .into_iter()
        .filter(|s| s.uplink > 0 || s.downlink > 0)
        .map(|s| StoredEntry {
            email: s.email,
            up: s.uplink,
            down: s.downlink,
        })
        .collect();
    let start = *window_start;
    *window_start = window_end;
    if entries.is_empty() {
        return;
    }
    match ctx.store.insert_batch(start, window_end, &entries).await {
        Ok(id) => {
            debug!(batch_id = id, users = entries.len(), "traffic batch stored");
            ctx.traffic_notify.notify_one();
        }
        // Counters were already reset in Xray, so this delta is lost; make it visible.
        Err(e) => warn!(
            "cannot store traffic batch ({} users): {e:#}",
            entries.len()
        ),
    }
}
