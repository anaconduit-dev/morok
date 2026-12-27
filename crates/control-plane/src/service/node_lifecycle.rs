//! Creating nodes, enrollment tokens and revoking node certificates.

use crate::{crypto::random, hub::NodeHub, repo};
use anyhow::{bail, Result};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;
use xray_common::hashing::sha256_hex;

const TOKEN_PREFIX: &str = "enr_";

pub async fn create_node(
    pool: &PgPool,
    actor: &str,
    name: &str,
    traffic_multiplier: f64,
) -> Result<Uuid> {
    let name = name.trim();
    if name.is_empty() || name.len() > 64 {
        bail!("node name must be 1-64 characters");
    }
    if !(traffic_multiplier > 0.0 && traffic_multiplier <= 100.0) {
        bail!("traffic_multiplier must be in (0, 100]");
    }
    let id = repo::nodes::create_node(pool, name, traffic_multiplier).await?;
    repo::audit::record(
        pool,
        actor,
        "node.create",
        "node",
        &id.to_string(),
        json!({ "name": name }),
    )
    .await;
    Ok(id)
}

/// Returns the raw token (shown once); only its SHA-256 is stored. Older unused tokens of the
/// node stop working.
pub async fn new_enrollment_token(
    pool: &PgPool,
    actor: &str,
    node_id: Uuid,
    ttl_minutes: i64,
) -> Result<String> {
    let raw = format!("{TOKEN_PREFIX}{}", random::hex_string(24)?);
    let expires_at = chrono::Utc::now() + chrono::Duration::minutes(ttl_minutes);
    repo::nodes::insert_enrollment_token(pool, node_id, &sha256_hex(raw.as_bytes()), expires_at)
        .await?;
    repo::audit::record(
        pool,
        actor,
        "node.enrollment_token.create",
        "node",
        &node_id.to_string(),
        json!({ "ttl_minutes": ttl_minutes }),
    )
    .await;
    Ok(raw)
}

/// Marks the node's certificate revoked and drops its live stream. To bring the node back,
/// issue a new enrollment token and run `enroll --force` on it.
pub async fn revoke_node_cert(
    pool: &PgPool,
    hub: &NodeHub,
    actor: &str,
    node_id: Uuid,
) -> Result<()> {
    if !repo::nodes::revoke_cert(pool, node_id).await? {
        bail!("node {node_id} not found");
    }
    hub.disconnect(node_id);
    repo::audit::record(
        pool,
        actor,
        "node.cert.revoke",
        "node",
        &node_id.to_string(),
        json!({}),
    )
    .await;
    Ok(())
}
