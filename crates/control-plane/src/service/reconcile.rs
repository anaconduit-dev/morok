//! Brings a (re)connected agent to the panel's desired state.

use crate::{
    hub::NodeHub,
    repo,
    service::{config_publish::ConfigPublisher, user_sync::UserSync},
};
use anyhow::Result;
use sqlx::PgPool;
use std::sync::Arc;
use tracing::warn;
use uuid::Uuid;
use xray_common::{
    consts::HEARTBEAT_INTERVAL_SECS,
    proto::xrayctl::v1::{
        control_message::Payload, ControlMessage, Hello, HelloAck, ResyncRequest,
    },
};

#[derive(Clone)]
pub struct Reconciler {
    pool: PgPool,
    hub: Arc<NodeHub>,
    publisher: ConfigPublisher,
    user_sync: UserSync,
}

impl Reconciler {
    pub fn new(
        pool: PgPool,
        hub: Arc<NodeHub>,
        publisher: ConfigPublisher,
        user_sync: UserSync,
    ) -> Self {
        Self {
            pool,
            hub,
            publisher,
            user_sync,
        }
    }

    pub async fn on_hello(&self, node_id: Uuid, hello: &Hello) -> Result<()> {
        // First connection of a node: make sure a config revision exists.
        if repo::nodes::latest_config(&self.pool, node_id)
            .await?
            .is_none()
        {
            if let Err(e) = self.publisher.compile_and_store(node_id).await {
                warn!(node = %node_id, "cannot compile initial config: {e:#}");
            }
        }
        let latest = repo::nodes::latest_config(&self.pool, node_id).await?;
        let state = repo::nodes::state(&self.pool, node_id).await?;
        let ack = ControlMessage {
            payload: Some(Payload::HelloAck(HelloAck {
                server_time_unix: chrono::Utc::now().timestamp(),
                heartbeat_interval_secs: HEARTBEAT_INTERVAL_SECS,
                expected_config_revision: latest.as_ref().map_or(0, |c| c.revision),
                expected_sequence_id: state.user_sequence,
            })),
        };
        self.hub.send(node_id, ack).await;
        self.sync(
            node_id,
            hello.applied_config_revision,
            Some(&hello.applied_config_sha256),
            hello.last_sequence_id,
        )
        .await
    }

    /// Periodic / gap-triggered probe: act only if the agent's view differs from ours.
    pub async fn on_resync_request(&self, node_id: Uuid, req: &ResyncRequest) -> Result<()> {
        self.sync(node_id, req.config_revision, None, req.last_sequence_id)
            .await
    }

    async fn sync(
        &self,
        node_id: Uuid,
        applied_rev: u64,
        applied_sha: Option<&str>,
        last_seq: u64,
    ) -> Result<()> {
        if let Some(latest) = repo::nodes::latest_config(&self.pool, node_id).await? {
            let sha_differs = applied_sha.is_some_and(|s| !s.eq_ignore_ascii_case(&latest.sha256));
            if applied_rev != latest.revision || sha_differs {
                self.publisher.push_latest(node_id).await?;
            }
        }
        let state = repo::nodes::state(&self.pool, node_id).await?;
        if last_seq != state.user_sequence {
            self.user_sync.full_sync_node(node_id).await?;
        }
        Ok(())
    }
}
