//! Delivers user changes to agents. Every change gets a per-node sequence id; offline nodes are
//! caught up by `FullUserSync` when they reconnect and report a different sequence.

use crate::{crypto::secretbox::SecretBox, hub::NodeHub, repo};
use anyhow::Result;
use sqlx::PgPool;
use std::{collections::HashSet, sync::Arc};
use tracing::warn;
use uuid::Uuid;
use xray_common::proto::xrayctl::v1::{
    control_message::Payload, ControlMessage, DeltaOp, FullUserSync, UserDelta, XrayUser,
};

#[derive(Clone)]
pub struct UserSync {
    pool: PgPool,
    secrets: Arc<SecretBox>,
    hub: Arc<NodeHub>,
}

impl UserSync {
    pub fn new(pool: PgPool, secrets: Arc<SecretBox>, hub: Arc<NodeHub>) -> Self {
        Self { pool, secrets, hub }
    }

    /// Sends the node's complete desired user set at the current sequence id.
    pub async fn full_sync_node(&self, node_id: Uuid) -> Result<()> {
        let lock = self.hub.node_lock(node_id);
        let _guard = lock.lock().await;
        let state = repo::nodes::state(&self.pool, node_id).await?;
        let users = repo::users::load_node_users(&self.pool, &self.secrets, node_id).await?;
        let msg = ControlMessage {
            payload: Some(Payload::FullUserSync(FullUserSync {
                sequence_id: state.user_sequence,
                config_version: state.config_version,
                users,
            })),
        };
        self.hub.send(node_id, msg).await;
        Ok(())
    }

    /// Use after membership changes (groups/inbounds) where the affected set is easiest to
    /// express per node.
    pub async fn full_sync_nodes(&self, node_ids: &[Uuid]) {
        for id in node_ids {
            if let Err(e) = self.full_sync_node(*id).await {
                warn!(node = %id, "full sync failed: {e:#}");
            }
        }
    }

    /// Bumps the node's sequence and sends the full desired set. Use after structural changes
    /// (inbound removed or retagged, group membership edits): offline nodes notice the new
    /// sequence at reconnect and get a `FullUserSync` then.
    pub async fn resync_node(&self, node_id: Uuid) -> Result<()> {
        let lock = self.hub.node_lock(node_id);
        let _guard = lock.lock().await;
        let (sequence_id, config_version) =
            repo::nodes::next_user_sequence(&self.pool, node_id).await?;
        let users = repo::users::load_node_users(&self.pool, &self.secrets, node_id).await?;
        let msg = ControlMessage {
            payload: Some(Payload::FullUserSync(FullUserSync {
                sequence_id,
                config_version,
                users,
            })),
        };
        self.hub.send(node_id, msg).await;
        Ok(())
    }

    pub async fn resync_nodes(&self, node_ids: &[Uuid]) {
        let unique: HashSet<Uuid> = node_ids.iter().copied().collect();
        for id in unique {
            if let Err(e) = self.resync_node(id).await {
                warn!(node = %id, "resync failed: {e:#}");
            }
        }
    }

    /// Reconciles one user after a change (status, expiry, groups, credentials, deletion).
    ///
    /// `before` = `load_user_targets_any` captured *before* the change, so inbounds the user lost
    /// are removed. `email` is passed in because a deleted user is no longer in the database.
    pub async fn apply_change(
        &self,
        user_id: Uuid,
        email: &str,
        before: Vec<(Uuid, String)>,
    ) -> Result<()> {
        let desired =
            repo::users::load_user_assignments(&self.pool, &self.secrets, user_id).await?;
        let after_any = repo::users::load_user_targets_any(&self.pool, user_id).await?;

        let desired_keys: HashSet<(Uuid, String)> = desired
            .iter()
            .map(|(node, u)| (*node, u.inbound_tag.clone()))
            .collect();
        let removals: HashSet<(Uuid, String)> = before
            .into_iter()
            .chain(after_any)
            .filter(|key| !desired_keys.contains(key))
            .collect();

        for (node_id, tag) in removals {
            let user = XrayUser {
                email: email.to_owned(),
                inbound_tag: tag,
                ..Default::default()
            };
            self.push_delta(node_id, DeltaOp::Remove, user).await?;
        }
        for (node_id, user) in desired {
            self.push_delta(node_id, DeltaOp::Upsert, user).await?;
        }
        Ok(())
    }

    /// (Re)creates the user on every inbound it should currently have access to.
    pub async fn push_user_upsert(&self, user_id: Uuid) -> Result<()> {
        for (node_id, user) in
            repo::users::load_user_assignments(&self.pool, &self.secrets, user_id).await?
        {
            self.push_delta(node_id, DeltaOp::Upsert, user).await?;
        }
        Ok(())
    }

    /// Removes the user from every inbound of every node (disable, delete, quota exceeded).
    /// REMOVE is idempotent on the agent, so inbounds the user never had are harmless.
    pub async fn push_user_remove(&self, user_id: Uuid) -> Result<()> {
        let Some(email) = repo::users::xray_email(&self.pool, user_id).await? else {
            return Ok(());
        };
        for (node_id, tag) in repo::users::all_inbound_targets(&self.pool).await? {
            let user = XrayUser {
                email: email.clone(),
                inbound_tag: tag,
                ..Default::default()
            };
            self.push_delta(node_id, DeltaOp::Remove, user).await?;
        }
        Ok(())
    }

    async fn push_delta(&self, node_id: Uuid, op: DeltaOp, user: XrayUser) -> Result<()> {
        let lock = self.hub.node_lock(node_id);
        let _guard = lock.lock().await;
        let (sequence_id, config_version) =
            repo::nodes::next_user_sequence(&self.pool, node_id).await?;
        let msg = ControlMessage {
            payload: Some(Payload::UserDelta(UserDelta {
                sequence_id,
                config_version,
                op: op as i32,
                user: Some(user),
            })),
        };
        // Offline: the sequence still advanced, so the node resyncs when it comes back.
        self.hub.send(node_id, msg).await;
        Ok(())
    }
}
