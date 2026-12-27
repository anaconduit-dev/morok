use crate::compiler::CompiledConfig;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;
use xray_common::types::NodeStatus;

// ---------- creation / enrollment ----------

pub async fn create_node(pool: &PgPool, name: &str, traffic_multiplier: f64) -> Result<Uuid> {
    let row =
        sqlx::query("INSERT INTO nodes (name, traffic_multiplier) VALUES ($1, $2) RETURNING id")
            .bind(name)
            .bind(traffic_multiplier)
            .fetch_one(pool)
            .await?;
    Ok(row.try_get("id")?)
}

/// Invalidates older unused tokens of the node and stores the new token hash.
pub async fn insert_enrollment_token(
    pool: &PgPool,
    node_id: Uuid,
    token_hash: &str,
    expires_at: DateTime<Utc>,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE node_enrollment_tokens SET expires_at = now() WHERE node_id = $1 AND used_at IS NULL",
    )
    .bind(node_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO node_enrollment_tokens (node_id, token_hash, expires_at) VALUES ($1, $2, $3)",
    )
    .bind(node_id)
    .bind(token_hash)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Locks a valid (unused, unexpired) token row for the duration of the transaction.
pub async fn lock_valid_token(
    tx: &mut Transaction<'_, Postgres>,
    token_hash: &str,
) -> Result<Option<(Uuid, Uuid)>> {
    let row = sqlx::query(
        "SELECT id, node_id FROM node_enrollment_tokens \
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now() FOR UPDATE",
    )
    .bind(token_hash)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(match row {
        Some(r) => Some((r.try_get("id")?, r.try_get("node_id")?)),
        None => None,
    })
}

/// Expiry of a valid (unused, unexpired) token, without locking or consuming it.
pub async fn peek_valid_token(pool: &PgPool, token_hash: &str) -> Result<Option<DateTime<Utc>>> {
    let row: Option<(DateTime<Utc>,)> = sqlx::query_as(
        "SELECT expires_at FROM node_enrollment_tokens WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.0))
}

pub struct EnrolledNode<'a> {
    pub token_id: Uuid,
    pub node_id: Uuid,
    pub cert_serial: &'a str,
    pub cert_not_after: DateTime<Utc>,
    pub hostname: &'a str,
    pub agent_version: &'a str,
    pub os: &'a str,
    pub arch: &'a str,
}

pub async fn finish_enrollment(
    tx: &mut Transaction<'_, Postgres>,
    e: &EnrolledNode<'_>,
) -> Result<()> {
    sqlx::query("UPDATE node_enrollment_tokens SET used_at = now() WHERE id = $1")
        .bind(e.token_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "UPDATE nodes SET cert_serial = $2, cert_not_after = $3, is_cert_revoked = FALSE, \
         status = 'offline', hostname = $4, agent_version = $5, os = $6, arch = $7, updated_at = now() \
         WHERE id = $1",
    )
    .bind(e.node_id)
    .bind(e.cert_serial)
    .bind(e.cert_not_after)
    .bind(e.hostname)
    .bind(e.agent_version)
    .bind(e.os)
    .bind(e.arch)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

// ---------- authentication ----------

pub struct AuthInfo {
    pub cert_serial: Option<String>,
    pub is_cert_revoked: bool,
}

pub async fn auth_info(pool: &PgPool, node_id: Uuid) -> Result<Option<AuthInfo>> {
    let row = sqlx::query("SELECT cert_serial, is_cert_revoked FROM nodes WHERE id = $1")
        .bind(node_id)
        .fetch_optional(pool)
        .await?;
    Ok(match row {
        Some(r) => Some(AuthInfo {
            cert_serial: r.try_get("cert_serial")?,
            is_cert_revoked: r.try_get("is_cert_revoked")?,
        }),
        None => None,
    })
}

pub async fn revoke_cert(pool: &PgPool, node_id: Uuid) -> Result<bool> {
    let res = sqlx::query(
        "UPDATE nodes SET is_cert_revoked = TRUE, status = 'revoked', updated_at = now() WHERE id = $1",
    )
    .bind(node_id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

// ---------- runtime state ----------

pub async fn set_status(pool: &PgPool, node_id: Uuid, status: NodeStatus) -> Result<()> {
    // A revoked node never flips back by itself.
    sqlx::query(
        "UPDATE nodes SET status = $2, last_seen_at = now(), updated_at = now() \
         WHERE id = $1 AND status <> 'revoked'",
    )
    .bind(node_id)
    .bind(status.as_str())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn touch_seen(pool: &PgPool, node_id: Uuid) -> Result<()> {
    sqlx::query("UPDATE nodes SET last_seen_at = now() WHERE id = $1")
        .bind(node_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn update_hello(
    pool: &PgPool,
    node_id: Uuid,
    agent_version: &str,
    xray_version: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE nodes SET agent_version = $2, xray_version = NULLIF($3, ''), last_seen_at = now() WHERE id = $1",
    )
    .bind(node_id)
    .bind(agent_version)
    .bind(xray_version)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_xray_version(pool: &PgPool, node_id: Uuid, version: &str) -> Result<()> {
    sqlx::query("UPDATE nodes SET xray_version = $2 WHERE id = $1")
        .bind(node_id)
        .bind(version)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn traffic_multiplier(pool: &PgPool, node_id: Uuid) -> Result<f64> {
    let row = sqlx::query("SELECT traffic_multiplier FROM nodes WHERE id = $1")
        .bind(node_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("node {node_id} not found"))?;
    Ok(row.try_get("traffic_multiplier")?)
}

pub struct NodeState {
    pub user_sequence: u64,
    pub config_version: u64,
    pub applied_config_version: u64,
}

pub async fn state(pool: &PgPool, node_id: Uuid) -> Result<NodeState> {
    let row = sqlx::query(
        "SELECT user_sequence, config_version, applied_config_version FROM nodes WHERE id = $1",
    )
    .bind(node_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("node {node_id} not found"))?;
    Ok(NodeState {
        user_sequence: row.try_get::<i64, _>("user_sequence")? as u64,
        config_version: row.try_get::<i64, _>("config_version")? as u64,
        applied_config_version: row.try_get::<i64, _>("applied_config_version")? as u64,
    })
}

/// Atomically increments the per-node delta counter; returns `(sequence_id, config_version)`.
pub async fn next_user_sequence(pool: &PgPool, node_id: Uuid) -> Result<(u64, u64)> {
    let row = sqlx::query(
        "UPDATE nodes SET user_sequence = user_sequence + 1 WHERE id = $1 \
         RETURNING user_sequence, config_version",
    )
    .bind(node_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("node {node_id} not found"))?;
    Ok((
        row.try_get::<i64, _>("user_sequence")? as u64,
        row.try_get::<i64, _>("config_version")? as u64,
    ))
}

pub async fn all_node_ids(pool: &PgPool) -> Result<Vec<Uuid>> {
    let rows = sqlx::query("SELECT id FROM nodes WHERE status <> 'revoked' ORDER BY name")
        .fetch_all(pool)
        .await?;
    rows.iter().map(|r| Ok(r.try_get("id")?)).collect()
}

// ---------- config revisions ----------

pub struct StoredConfig {
    pub revision: u64,
    pub sha256: String,
    pub config_json: String,
}

pub async fn latest_config(pool: &PgPool, node_id: Uuid) -> Result<Option<StoredConfig>> {
    let row = sqlx::query(
        "SELECT r.revision, r.sha256, r.config_json FROM node_config_revisions r \
         JOIN nodes n ON n.id = r.node_id AND n.config_version = r.revision WHERE r.node_id = $1",
    )
    .bind(node_id)
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some(r) => Some(StoredConfig {
            revision: r.try_get::<i64, _>("revision")? as u64,
            sha256: r.try_get("sha256")?,
            config_json: r.try_get("config_json")?,
        }),
        None => None,
    })
}

/// Stores a new revision only if the compiled hash differs from the latest one.
/// Returns `(revision, changed)`.
pub async fn store_revision_if_changed(
    pool: &PgPool,
    node_id: Uuid,
    cfg: &CompiledConfig,
) -> Result<(u64, bool)> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query("SELECT config_version FROM nodes WHERE id = $1 FOR UPDATE")
        .bind(node_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| anyhow!("node {node_id} not found"))?;
    let current: i64 = row.try_get("config_version")?;

    if current > 0 {
        let same = sqlx::query("SELECT 1 FROM node_config_revisions WHERE node_id = $1 AND revision = $2 AND sha256 = $3")
            .bind(node_id)
            .bind(current)
            .bind(&cfg.sha256)
            .fetch_optional(&mut *tx)
            .await?
            .is_some();
        if same {
            tx.commit().await?;
            return Ok((current as u64, false));
        }
    }
    let next = current + 1;
    sqlx::query("INSERT INTO node_config_revisions (node_id, revision, sha256, config_json) VALUES ($1, $2, $3, $4)")
        .bind(node_id)
        .bind(next)
        .bind(&cfg.sha256)
        .bind(&cfg.json)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE nodes SET config_version = $2, updated_at = now() WHERE id = $1")
        .bind(node_id)
        .bind(next)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM node_config_revisions WHERE node_id = $1 AND revision <= $2")
        .bind(node_id)
        .bind(next - 20)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((next as u64, true))
}

pub async fn record_config_ack(
    pool: &PgPool,
    node_id: Uuid,
    revision: u64,
    error: Option<&str>,
) -> Result<()> {
    match error {
        None => {
            sqlx::query(
                "UPDATE nodes SET applied_config_version = GREATEST(applied_config_version, $2), \
                 last_config_error = NULL WHERE id = $1",
            )
            .bind(node_id)
            .bind(revision as i64)
            .execute(pool)
            .await?;
        }
        Some(msg) => {
            sqlx::query("UPDATE nodes SET last_config_error = $2 WHERE id = $1")
                .bind(node_id)
                .bind(msg)
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

// ---------- maintenance ----------

pub async fn prune_traffic_batches(pool: &PgPool, older_than_days: i64) -> Result<u64> {
    let res = sqlx::query("DELETE FROM node_traffic_batches_seen WHERE received_at < now() - make_interval(days => $1::int)")
        .bind(older_than_days as i32)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}
