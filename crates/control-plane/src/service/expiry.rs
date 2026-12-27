//! Marks users whose `expire_at` has passed as `expired` and removes them from the nodes.

use crate::{app::SharedState, repo};
use anyhow::Result;
use serde_json::json;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

pub async fn sweep_once(state: &SharedState) -> Result<usize> {
    let expired: Vec<(Uuid, String)> = sqlx::query_as(
        "UPDATE users SET status = 'expired', updated_at = now() \
         WHERE status = 'active' AND expire_at IS NOT NULL AND expire_at <= now() \
         RETURNING id, xray_email",
    )
    .fetch_all(&state.pool)
    .await?;

    for (id, email) in &expired {
        // `before` is empty: `apply_change` also removes every target the user's groups reach.
        if let Err(e) = state.user_sync.apply_change(*id, email, Vec::new()).await {
            warn!(user = %id, "cannot remove expired user from nodes: {e:#}");
        }
        repo::audit::record(
            &state.pool,
            "system",
            "user.expired",
            "user",
            &id.to_string(),
            json!({}),
        )
        .await;
    }
    Ok(expired.len())
}

pub async fn run(state: SharedState, shutdown: CancellationToken) {
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        tokio::select! {
            _ = shutdown.cancelled() => return,
            _ = tick.tick() => match sweep_once(&state).await {
                Ok(0) => {}
                Ok(n) => info!(users = n, "expired users removed"),
                Err(e) => warn!("expiry sweep failed: {e:#}"),
            }
        }
    }
}
