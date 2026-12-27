//! User deltas, full sync and restoring users into a freshly started Xray.
//!
//! SQLite is the source of truth: a delta is persisted first, then pushed to Xray. If Xray is not
//! running (or its config is older than the delta's `config_version`), the push is skipped and
//! `restore_all` replays everything once Xray's API becomes reachable.

use crate::context::AgentContext;
use anyhow::{anyhow, Result};
use std::{collections::HashMap, sync::Arc};
use tracing::{error, info, warn};
use xray_common::{
    proto::xrayctl::v1::{DeltaOp, DeltaResult, FullUserSync, UserDelta, UserDeltaAck, XrayUser},
    sequencing::{classify_delta, DeltaDecision},
};

/// Returns the ack and whether the agent should ask the panel for a full resync.
pub async fn handle_delta(ctx: &Arc<AgentContext>, delta: UserDelta) -> (UserDeltaAck, bool) {
    let _guard = ctx.apply_lock.lock().await;
    let seq = delta.sequence_id;
    let ack = |result: DeltaResult, error: String| UserDeltaAck {
        sequence_id: seq,
        result: result as i32,
        error,
    };

    let last = match ctx.store.last_sequence_id().await {
        Ok(v) => v,
        Err(e) => return (ack(DeltaResult::Failed, e.to_string()), false),
    };
    match classify_delta(last, seq) {
        DeltaDecision::Stale => (ack(DeltaResult::StaleIgnored, String::new()), false),
        DeltaDecision::Gap { expected } => {
            warn!(seq, expected, "gap in user deltas, requesting full sync");
            (
                ack(DeltaResult::GapResyncNeeded, format!("expected {expected}")),
                true,
            )
        }
        DeltaDecision::Apply => match apply_one(ctx, &delta).await {
            Ok(()) => (ack(DeltaResult::Applied, String::new()), false),
            Err(e) => {
                error!(seq, "user delta failed: {e:#}");
                (ack(DeltaResult::Failed, format!("{e:#}")), true)
            }
        },
    }
}

async fn apply_one(ctx: &Arc<AgentContext>, delta: &UserDelta) -> Result<()> {
    let op = DeltaOp::try_from(delta.op).map_err(|_| anyhow!("unknown delta op {}", delta.op))?;
    let user = delta
        .user
        .as_ref()
        .ok_or_else(|| anyhow!("delta without user"))?;

    ctx.store.apply_delta(delta.sequence_id, op, user).await?;

    if !xray_in_sync(ctx, delta.config_version).await? {
        return Ok(());
    }
    match op {
        DeltaOp::Add => ctx.api.add_user(user).await,
        DeltaOp::Upsert => ctx.api.upsert_user(user).await,
        DeltaOp::Remove => ctx.api.remove_user(&user.inbound_tag, &user.email).await,
        DeltaOp::Unspecified => Err(anyhow!("unspecified delta op")),
    }
}

/// Xray is running and its config is at least as new as `config_version` (0 = don't care).
async fn xray_in_sync(ctx: &Arc<AgentContext>, config_version: u64) -> Result<bool> {
    if !ctx.xray.is_running() {
        return Ok(false);
    }
    if config_version == 0 {
        return Ok(true);
    }
    let (applied, _) = ctx.store.config_state().await?;
    Ok(config_version <= applied)
}

pub async fn handle_full_sync(ctx: &Arc<AgentContext>, sync: FullUserSync) -> UserDeltaAck {
    let _guard = ctx.apply_lock.lock().await;
    let (result, error) = match full_sync(ctx, &sync).await {
        Ok(()) => (DeltaResult::Applied, String::new()),
        Err(e) => {
            error!("full user sync failed: {e:#}");
            (DeltaResult::Failed, format!("{e:#}"))
        }
    };
    UserDeltaAck {
        sequence_id: sync.sequence_id,
        result: result as i32,
        error,
    }
}

type Key = (String, String);

fn key(u: &XrayUser) -> Key {
    (u.inbound_tag.clone(), u.email.clone())
}

async fn full_sync(ctx: &Arc<AgentContext>, sync: &FullUserSync) -> Result<()> {
    let old: HashMap<Key, XrayUser> = ctx
        .store
        .list_users()
        .await?
        .into_iter()
        .map(|u| (key(&u), u))
        .collect();
    ctx.store
        .replace_users(&sync.users, sync.sequence_id)
        .await?;

    if !xray_in_sync(ctx, sync.config_version).await? {
        return Ok(());
    }

    let new_keys: HashMap<Key, ()> = sync.users.iter().map(|u| (key(u), ())).collect();
    let mut failures = 0usize;
    for (k, _) in old.iter().filter(|(k, _)| !new_keys.contains_key(*k)) {
        if let Err(e) = ctx.api.remove_user(&k.0, &k.1).await {
            warn!("sync: {e:#}");
            failures += 1;
        }
    }
    for user in &sync.users {
        let res = match old.get(&key(user)) {
            // Changed credentials/limits: replace. Unchanged or new: idempotent add, which also
            // heals users that never reached Xray after an earlier failure.
            Some(prev) if prev != user => ctx.api.upsert_user(user).await,
            _ => ctx.api.add_user(user).await,
        };
        if let Err(e) = res {
            warn!("sync: {e:#}");
            failures += 1;
        }
    }
    if failures > 0 {
        return Err(anyhow!("{failures} user operations failed"));
    }
    info!(
        users = sync.users.len(),
        seq = sync.sequence_id,
        "full user sync applied"
    );
    Ok(())
}

/// Pushes every stored user into Xray (after a start/restart).
pub async fn restore_all(ctx: &Arc<AgentContext>) {
    let _guard = ctx.apply_lock.lock().await;
    let users = match ctx.store.list_users().await {
        Ok(u) => u,
        Err(e) => {
            error!("restore: cannot read users: {e:#}");
            return;
        }
    };
    let mut failed = 0usize;
    for user in &users {
        if let Err(e) = ctx.api.add_user(user).await {
            warn!("restore: {e:#}");
            failed += 1;
        }
    }
    info!(total = users.len(), failed, "users restored into xray");
}

/// Restores users every time Xray's API becomes reachable.
pub async fn run_restorer(ctx: Arc<AgentContext>) {
    let mut ready = ctx.xray.subscribe_ready();
    loop {
        tokio::select! {
            _ = ctx.shutdown.cancelled() => return,
            changed = ready.changed() => {
                if changed.is_err() {
                    return;
                }
                restore_all(&ctx).await;
            }
        }
    }
}
