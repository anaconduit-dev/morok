//! Read models for the admin API: nodes, inbounds, outbounds. Secrets are redacted.

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

pub const REDACTED: &str = "***";

// ---------- nodes ----------

#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct NodeRow {
    pub id: Uuid,
    pub name: String,
    pub status: String,
    pub traffic_multiplier: f64,
    pub cert_serial: Option<String>,
    pub cert_not_after: Option<DateTime<Utc>>,
    pub is_cert_revoked: bool,
    pub routing_config: Value,
    pub api_port: i32,
    pub config_version: i64,
    pub applied_config_version: i64,
    pub last_config_error: Option<String>,
    pub user_sequence: i64,
    pub hostname: Option<String>,
    pub os: Option<String>,
    pub arch: Option<String>,
    pub agent_version: Option<String>,
    pub xray_version: Option<String>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const NODE_COLS: &str = "id, name, status, traffic_multiplier, cert_serial, cert_not_after, is_cert_revoked, \
    routing_config, api_port, config_version, applied_config_version, last_config_error, user_sequence, \
    hostname, os, arch, agent_version, xray_version, last_seen_at, created_at, updated_at";

pub async fn list_nodes(pool: &PgPool) -> Result<Vec<NodeRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {NODE_COLS} FROM nodes ORDER BY name"))
            .fetch_all(pool)
            .await?,
    )
}

pub async fn get_node(pool: &PgPool, id: Uuid) -> Result<Option<NodeRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {NODE_COLS} FROM nodes WHERE id = $1"))
            .bind(id)
            .fetch_optional(pool)
            .await?,
    )
}

// ---------- inbounds ----------

#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct InboundView {
    pub id: Uuid,
    pub node_id: Uuid,
    pub tag: String,
    pub protocol: String,
    pub listen_addr: String,
    pub listen_port: i32,
    pub transport: Value,
    pub security: Value,
    pub protocol_settings: Value,
    pub sniffing: bool,
    pub public_host: Option<String>,
    pub public_port: Option<i32>,
    pub remark: Option<String>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const INBOUND_COLS: &str =
    "id, node_id, tag, protocol, listen_addr, listen_port, transport, security, \
    protocol_settings, sniffing, public_host, public_port, remark, enabled, created_at, updated_at";

/// Hides the Reality private key; the public key stays visible for client configuration.
pub fn redact_security(mut security: Value) -> Value {
    if let Some(obj) = security.as_object_mut() {
        if obj.contains_key("private_key") {
            obj.insert("private_key".into(), json!(REDACTED));
        }
    }
    security
}

fn redact_inbound(mut v: InboundView) -> InboundView {
    v.security = redact_security(v.security);
    v
}

pub async fn list_inbounds(pool: &PgPool, node_id: Uuid) -> Result<Vec<InboundView>> {
    let rows: Vec<InboundView> = sqlx::query_as(&format!(
        "SELECT {INBOUND_COLS} FROM node_inbounds WHERE node_id = $1 ORDER BY tag"
    ))
    .bind(node_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(redact_inbound).collect())
}

pub async fn get_inbound(pool: &PgPool, id: Uuid) -> Result<Option<InboundView>> {
    let row: Option<InboundView> = sqlx::query_as(&format!(
        "SELECT {INBOUND_COLS} FROM node_inbounds WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(redact_inbound))
}

// ---------- outbounds ----------

#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct OutboundView {
    pub id: Uuid,
    pub node_id: Uuid,
    pub tag: String,
    pub kind: String,
    pub settings: Value,
    pub target_inbound_id: Option<Uuid>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// `id` and `password` are credentials.
pub fn redact_outbound_settings(mut settings: Value) -> Value {
    if let Some(obj) = settings.as_object_mut() {
        for key in ["id", "password"] {
            if obj.contains_key(key) {
                obj.insert(key.into(), json!(REDACTED));
            }
        }
    }
    settings
}

fn redact_outbound(mut v: OutboundView) -> OutboundView {
    v.settings = redact_outbound_settings(v.settings);
    v
}

const OUTBOUND_COLS: &str =
    "id, node_id, tag, kind, settings, target_inbound_id, enabled, created_at, updated_at";

pub async fn list_outbounds(pool: &PgPool, node_id: Uuid) -> Result<Vec<OutboundView>> {
    let rows: Vec<OutboundView> = sqlx::query_as(&format!(
        "SELECT {OUTBOUND_COLS} FROM node_outbounds WHERE node_id = $1 ORDER BY tag"
    ))
    .bind(node_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(redact_outbound).collect())
}

pub async fn get_outbound(pool: &PgPool, id: Uuid) -> Result<Option<OutboundView>> {
    let row: Option<OutboundView> = sqlx::query_as(&format!(
        "SELECT {OUTBOUND_COLS} FROM node_outbounds WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(redact_outbound))
}

/// Cascade outbounds on *other* nodes that target an inbound of `node_id`
/// (`"<node> / <outbound tag>"`), used to explain why a delete is refused.
pub async fn cascades_into_node(pool: &PgPool, node_id: Uuid) -> Result<Vec<String>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT n.name, o.tag FROM node_outbounds o \
         JOIN node_inbounds i ON i.id = o.target_inbound_id \
         JOIN nodes n ON n.id = o.node_id \
         WHERE i.node_id = $1 AND o.node_id <> $1 ORDER BY n.name, o.tag",
    )
    .bind(node_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(n, t)| format!("{n} / {t}"))
        .collect())
}

pub async fn cascades_into_inbound(pool: &PgPool, inbound_id: Uuid) -> Result<Vec<String>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT n.name, o.tag FROM node_outbounds o JOIN nodes n ON n.id = o.node_id \
         WHERE o.target_inbound_id = $1 ORDER BY n.name, o.tag",
    )
    .bind(inbound_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(n, t)| format!("{n} / {t}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction() {
        let s = redact_security(
            json!({ "kind": "reality", "private_key": "secret", "public_key": "pub" }),
        );
        assert_eq!(s["private_key"], REDACTED);
        assert_eq!(s["public_key"], "pub");
        assert_eq!(
            redact_security(json!({ "kind": "none" })),
            json!({ "kind": "none" })
        );

        let o = redact_outbound_settings(json!({ "id": "u", "flow": "x", "password": "p" }));
        assert_eq!(
            o,
            json!({ "id": REDACTED, "flow": "x", "password": REDACTED })
        );
    }
}
