//! Compile -> store revision -> push to the node.

use crate::{
    compiler::{
        self, cycles, CompileError, CompiledConfig, InboundInput, NodeInput, OutboundInput,
    },
    crypto::secretbox::SecretBox,
    hub::NodeHub,
    repo,
};
use anyhow::Result;
use sqlx::PgPool;
use std::{collections::HashMap, sync::Arc};
use uuid::Uuid;
use xray_common::proto::xrayctl::v1::{control_message::Payload, ApplyBaseConfig, ControlMessage};

#[derive(Debug, Clone, Copy)]
pub struct PublishOutcome {
    pub revision: u64,
    pub changed: bool,
}

/// `"node-a -> node-b -> node-a"` for error messages.
pub async fn describe_cycle(pool: &PgPool, cycle: &[Uuid]) -> Result<String> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, name FROM nodes WHERE id = ANY($1)")
        .bind(cycle)
        .fetch_all(pool)
        .await?;
    let names: HashMap<Uuid, String> = rows.into_iter().collect();
    Ok(cycle
        .iter()
        .map(|id| names.get(id).cloned().unwrap_or_else(|| id.to_string()))
        .collect::<Vec<_>>()
        .join(" -> "))
}

#[derive(Clone)]
pub struct ConfigPublisher {
    pool: PgPool,
    secrets: Arc<SecretBox>,
    hub: Arc<NodeHub>,
}

impl ConfigPublisher {
    pub fn new(pool: PgPool, secrets: Arc<SecretBox>, hub: Arc<NodeHub>) -> Self {
        Self { pool, secrets, hub }
    }

    /// Rejects cascade graphs that contain a cycle (`A -> B -> A` or longer).
    pub async fn check_no_cycles(&self) -> Result<()> {
        let edges = repo::topology::all_cascade_edges(&self.pool).await?;
        let Some(cycle) = cycles::find_cycle(&edges) else {
            return Ok(());
        };
        Err(CompileError::Cycle(describe_cycle(&self.pool, &cycle).await?).into())
    }

    /// Dry-run: compiles the node's configuration as it would be after `mutate` is applied to the
    /// currently stored inbounds/outbounds. Nothing is written. Used to validate admin changes
    /// *before* they reach the database.
    pub async fn compile_with(
        &self,
        node_id: Uuid,
        mutate: impl FnOnce(
            &mut NodeInput,
            &mut Vec<InboundInput>,
            &mut Vec<OutboundInput>,
        ) -> Result<()>,
    ) -> Result<CompiledConfig> {
        let mut node = repo::topology::load_node_input(&self.pool, node_id).await?;
        let mut inbounds =
            repo::topology::load_node_inbounds(&self.pool, &self.secrets, node_id).await?;
        let mut outbounds =
            repo::topology::load_node_outbounds(&self.pool, &self.secrets, node_id).await?;
        mutate(&mut node, &mut inbounds, &mut outbounds)?;
        Ok(compiler::compile_node(&node, &inbounds, &outbounds)?)
    }

    /// Re-publishes every node that owns a cascade outbound targeting `inbound_id`
    /// (its public address / transport / keys are baked into those outbounds).
    pub async fn publish_inbound_dependents(&self, inbound_id: Uuid) -> Result<()> {
        let owners: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT node_id FROM node_outbounds WHERE target_inbound_id = $1 AND enabled",
        )
        .bind(inbound_id)
        .fetch_all(&self.pool)
        .await?;
        for (node_id,) in owners {
            if let Err(e) = self.publish_node(node_id).await {
                tracing::warn!(node = %node_id, "cannot publish dependent node: {e:#}");
            }
        }
        Ok(())
    }

    /// Compiles and stores a new revision if the content changed. Does not push.
    pub async fn compile_and_store(&self, node_id: Uuid) -> Result<PublishOutcome> {
        self.check_no_cycles().await?;
        let node = repo::topology::load_node_input(&self.pool, node_id).await?;
        let inbounds =
            repo::topology::load_node_inbounds(&self.pool, &self.secrets, node_id).await?;
        let outbounds =
            repo::topology::load_node_outbounds(&self.pool, &self.secrets, node_id).await?;
        let compiled = compiler::compile_node(&node, &inbounds, &outbounds)?;
        let (revision, changed) =
            repo::nodes::store_revision_if_changed(&self.pool, node_id, &compiled).await?;
        Ok(PublishOutcome { revision, changed })
    }

    /// Compile, store and (if the content changed) push to the node when it is online.
    pub async fn publish_node(&self, node_id: Uuid) -> Result<PublishOutcome> {
        let outcome = self.compile_and_store(node_id).await?;
        if outcome.changed {
            self.push_latest(node_id).await?;
        }
        Ok(outcome)
    }

    pub async fn publish_all(&self) -> Result<Vec<(Uuid, Result<PublishOutcome>)>> {
        let mut out = Vec::new();
        for id in repo::nodes::all_node_ids(&self.pool).await? {
            out.push((id, self.publish_node(id).await));
        }
        Ok(out)
    }

    /// Sends the latest stored revision. `Ok(false)` if there is none or the node is offline.
    pub async fn push_latest(&self, node_id: Uuid) -> Result<bool> {
        let Some(cfg) = repo::nodes::latest_config(&self.pool, node_id).await? else {
            return Ok(false);
        };
        let msg = ControlMessage {
            payload: Some(Payload::ApplyBaseConfig(ApplyBaseConfig {
                revision: cfg.revision,
                config_json: cfg.config_json,
                sha256: cfg.sha256,
            })),
        };
        Ok(self.hub.send(node_id, msg).await)
    }
}
