//! Dispatch of agent -> panel messages.

use crate::{app::SharedState, hub::NodeConn, repo, service::traffic_ingest};
use anyhow::Result;
use serde_json::json;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tracing::{debug, info, warn};
use uuid::Uuid;
use xray_common::{
    proto::xrayctl::v1::{
        control_message::Payload as Out, node_message::Payload as In, AckTrafficBatch,
        ApplyBaseConfigAck, ConfigResult, ControlMessage, DeltaResult, Heartbeat, Hello,
        NodeHealth, NodeMessage, OnlineReport, TrafficBatch, UserDeltaAck, XrayCoreUpdateResult,
        XrayRestartResult,
    },
    types::NodeStatus,
};

/// `last_seen_at` is written at most this often per node.
const DB_TOUCH_EVERY: Duration = Duration::from_secs(30);

pub async fn handle(
    state: &SharedState,
    node_id: Uuid,
    conn: &Arc<NodeConn>,
    msg: NodeMessage,
) -> Result<()> {
    let Some(payload) = msg.payload else {
        return Ok(());
    };
    match payload {
        In::Hello(h) => hello(state, node_id, conn, h).await,
        In::Heartbeat(h) => heartbeat(state, node_id, conn, h).await,
        In::ConfigAck(a) => config_ack(state, node_id, a).await,
        In::DeltaAck(a) => {
            delta_ack(node_id, a);
            Ok(())
        }
        In::TrafficBatch(b) => traffic(state, node_id, b).await,
        In::OnlineReport(r) => online(state, node_id, r).await,
        In::CoreUpdateResult(r) => core_update(state, node_id, conn, r).await,
        In::RestartResult(r) => restart_result(state, node_id, conn, r).await,
        In::ResyncRequest(r) => state.reconciler.on_resync_request(node_id, &r).await,
    }
}

async fn hello(state: &SharedState, node_id: Uuid, conn: &Arc<NodeConn>, h: Hello) -> Result<()> {
    info!(node = %node_id, agent = %h.agent_version, xray = %h.xray_version,
          config_rev = h.applied_config_revision, seq = h.last_sequence_id, "hello");
    conn.update_runtime(|r| {
        r.agent_version = h.agent_version.clone();
        r.xray_version = h.xray_version.clone();
    });
    repo::nodes::update_hello(&state.pool, node_id, &h.agent_version, &h.xray_version).await?;
    state.reconciler.on_hello(node_id, &h).await
}

async fn heartbeat(
    state: &SharedState,
    node_id: Uuid,
    conn: &Arc<NodeConn>,
    h: Heartbeat,
) -> Result<()> {
    let status = match NodeHealth::try_from(h.health) {
        Ok(NodeHealth::Online) => NodeStatus::Online,
        _ => NodeStatus::Degraded,
    };
    let now = Instant::now();
    let before = conn.runtime_snapshot();
    conn.update_runtime(|r| {
        r.xray_running = h.xray_running;
        r.uptime_secs = h.uptime_secs;
        r.last_error = h.last_error.clone();
        r.last_heartbeat = Some(now);
    });

    if before.db_status != Some(status) {
        repo::nodes::set_status(&state.pool, node_id, status).await?;
        conn.update_runtime(|r| {
            r.db_status = Some(status);
            r.last_db_touch = Some(now);
        });
    } else if before
        .last_db_touch
        .is_none_or(|t| now.duration_since(t) >= DB_TOUCH_EVERY)
    {
        repo::nodes::touch_seen(&state.pool, node_id).await?;
        conn.update_runtime(|r| r.last_db_touch = Some(now));
    }
    Ok(())
}

async fn config_ack(state: &SharedState, node_id: Uuid, ack: ApplyBaseConfigAck) -> Result<()> {
    let result = ConfigResult::try_from(ack.result).unwrap_or(ConfigResult::Unspecified);
    match result {
        ConfigResult::Applied | ConfigResult::Unchanged => {
            repo::nodes::record_config_ack(&state.pool, node_id, ack.revision, None).await?;
            info!(node = %node_id, revision = ack.revision, ?result, "config acknowledged");
        }
        ConfigResult::StaleIgnored => {
            debug!(node = %node_id, revision = ack.revision, "agent ignored a stale config");
        }
        _ => {
            warn!(node = %node_id, revision = ack.revision, ?result, error = %ack.error, "agent rejected config");
            repo::nodes::record_config_ack(&state.pool, node_id, ack.revision, Some(&ack.error))
                .await?;
            repo::audit::record(
                &state.pool,
                &format!("node:{node_id}"),
                "node.config.rejected",
                "node",
                &node_id.to_string(),
                json!({ "revision": ack.revision, "result": format!("{result:?}"), "error": ack.error }),
            )
            .await;
        }
    }
    Ok(())
}

fn delta_ack(node_id: Uuid, ack: UserDeltaAck) {
    match DeltaResult::try_from(ack.result) {
        Ok(DeltaResult::Applied | DeltaResult::StaleIgnored) => {}
        // The agent follows GAP/FAILED with a ResyncRequest; the reconciler answers that.
        other => {
            warn!(node = %node_id, seq = ack.sequence_id, result = ?other, error = %ack.error, "user delta not applied")
        }
    }
}

async fn traffic(state: &SharedState, node_id: Uuid, batch: TrafficBatch) -> Result<()> {
    let exceeded = traffic_ingest::ingest(&state.pool, node_id, &batch).await?;
    // Acknowledge only after the batch is committed, so a crash makes the agent retransmit.
    state
        .hub
        .send(
            node_id,
            ControlMessage {
                payload: Some(Out::AckTrafficBatch(AckTrafficBatch {
                    batch_id: batch.batch_id,
                })),
            },
        )
        .await;
    for user_id in exceeded {
        info!(user = %user_id, "traffic limit reached, removing user from nodes");
        repo::audit::record(
            &state.pool,
            "system",
            "user.traffic_exceeded",
            "user",
            &user_id.to_string(),
            json!({ "node": node_id }),
        )
        .await;
        if let Err(e) = state.user_sync.push_user_remove(user_id).await {
            warn!(user = %user_id, "cannot push removal: {e:#}");
        }
    }
    Ok(())
}

async fn online(state: &SharedState, node_id: Uuid, report: OnlineReport) -> Result<()> {
    let now = Instant::now();
    for u in &report.users {
        state.devices.report(node_id, &u.email, &u.ips, now);
    }
    let emails: Vec<String> = report.users.iter().map(|u| u.email.clone()).collect();
    let limits: Vec<(String, i32)> = sqlx::query_as(
        "SELECT xray_email, max_devices FROM users WHERE xray_email = ANY($1) AND max_devices > 0",
    )
    .bind(&emails)
    .fetch_all(&state.pool)
    .await?;
    for (email, max) in limits {
        let max = u32::try_from(max).unwrap_or(0);
        if state.devices.exceeds(&email, max, now) && state.devices.should_warn(&email, now) {
            let seen = state.devices.distinct_ips(&email, now);
            warn!(%email, max_devices = max, seen, "device limit exceeded (policy: warn)");
            repo::audit::record(
                &state.pool,
                "system",
                "user.device_limit_exceeded",
                "user",
                &email,
                json!({ "max_devices": max, "distinct_ips": seen }),
            )
            .await;
        }
    }
    Ok(())
}

async fn core_update(
    state: &SharedState,
    node_id: Uuid,
    conn: &Arc<NodeConn>,
    r: XrayCoreUpdateResult,
) -> Result<()> {
    info!(node = %node_id, request = %r.request_id, ok = r.success, version = %r.version_now, rolled_back = r.rolled_back, "xray core update result");
    if r.success || !r.version_now.is_empty() {
        repo::nodes::set_xray_version(&state.pool, node_id, &r.version_now).await?;
        // The UI prefers the live value over the stored one; without this it kept showing the version
        // from the agent's hello until the next reconnect.
        conn.update_runtime(|rt| rt.xray_version = r.version_now.clone());
    }
    repo::audit::record(
        &state.pool,
        &format!("node:{node_id}"),
        if r.success { "node.xray.update" } else { "node.xray.update_failed" },
        "node",
        &node_id.to_string(),
        json!({ "request_id": r.request_id, "version": r.version_now, "rolled_back": r.rolled_back, "error": r.error }),
    )
    .await;
    Ok(())
}

async fn restart_result(
    state: &SharedState,
    node_id: Uuid,
    conn: &Arc<NodeConn>,
    r: XrayRestartResult,
) -> Result<()> {
    info!(node = %node_id, request = %r.request_id, ok = r.success, version = %r.xray_version, "xray restart result");
    if r.success && !r.xray_version.is_empty() {
        repo::nodes::set_xray_version(&state.pool, node_id, &r.xray_version).await?;
        conn.update_runtime(|rt| rt.xray_version = r.xray_version.clone());
    }
    repo::audit::record(
        &state.pool,
        &format!("node:{node_id}"),
        if r.success {
            "node.xray.restart"
        } else {
            "node.xray.restart_failed"
        },
        "node",
        &node_id.to_string(),
        json!({ "request_id": r.request_id, "version": r.xray_version, "error": r.error }),
    )
    .await;
    Ok(())
}
