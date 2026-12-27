//! Lifetime of one agent connection.

use super::handlers;
use crate::{app::SharedState, grpc::auth::NodeIdentity, hub::NodeConn, repo};
use std::sync::Arc;
use tonic::Streaming;
use tracing::{info, warn};
use xray_common::{proto::xrayctl::v1::NodeMessage, types::NodeStatus};

pub async fn run(
    state: SharedState,
    identity: NodeIdentity,
    conn: Arc<NodeConn>,
    mut inbound: Streaming<NodeMessage>,
) {
    let node_id = identity.node_id;
    info!(node = %node_id, conn = conn.conn_id, "agent connected");

    loop {
        tokio::select! {
            _ = conn.cancelled() => {
                info!(node = %node_id, "closing agent stream (replaced, revoked or shutting down)");
                break;
            }
            msg = inbound.message() => match msg {
                Ok(Some(m)) => {
                    if let Err(e) = handlers::handle(&state, node_id, &conn, m).await {
                        warn!(node = %node_id, "message handling failed: {e:#}");
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    warn!(node = %node_id, "agent stream error: {e}");
                    break;
                }
            }
        }
    }

    // Only mark the node offline if no newer connection took over.
    let still_connected = state.hub.unregister(node_id, conn.conn_id);
    if !still_connected {
        if let Err(e) = repo::nodes::set_status(&state.pool, node_id, NodeStatus::Offline).await {
            warn!(node = %node_id, "cannot mark node offline: {e:#}");
        }
    }
    info!(node = %node_id, "agent disconnected");
}
