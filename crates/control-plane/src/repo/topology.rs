//! Loads nodes, inbounds and outbounds and converts them to compiler input (decrypting secrets).
//! The `seal_*` functions are used by the CRUD layer (stage 4) before writing JSONB.

use crate::{
    compiler::{CascadeAuth, InboundInput, NodeInput, OutboundInput, OutboundKind, RoutingRule},
    crypto::{
        keygen,
        secretbox::{SecretBox, AAD_OUTBOUND_SECRET, AAD_REALITY_KEY},
    },
};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;
use xray_common::types::{
    inbound_settings::{StreamSecurity, TransportSettings},
    ProxyProtocol,
};

/// Keys inside outbound `settings` that hold credentials.
const OUTBOUND_SECRET_KEYS: &[&str] = &["id", "password"];

// ---------- sealing ----------

/// Seals the Reality private key (and derives the public key if it is missing). Idempotent.
pub fn seal_security(secrets: &SecretBox, security: &mut StreamSecurity) -> Result<()> {
    if let StreamSecurity::Reality(r) = security {
        if !SecretBox::is_sealed(&r.private_key) {
            if r.public_key.is_none() {
                r.public_key = Some(keygen::public_from_private(&r.private_key)?);
            }
            r.private_key = secrets.seal_str(&r.private_key, AAD_REALITY_KEY)?;
        }
    }
    Ok(())
}

pub fn open_security(secrets: &SecretBox, security: &mut StreamSecurity) -> Result<()> {
    if let StreamSecurity::Reality(r) = security {
        if SecretBox::is_sealed(&r.private_key) {
            r.private_key = secrets.open_str(&r.private_key, AAD_REALITY_KEY)?;
        }
    }
    Ok(())
}

pub fn seal_outbound_settings(secrets: &SecretBox, settings: &mut Value) -> Result<()> {
    map_secret_strings(settings, |s| {
        if SecretBox::is_sealed(s) {
            Ok(s.to_owned())
        } else {
            secrets.seal_str(s, AAD_OUTBOUND_SECRET)
        }
    })
}

pub fn open_outbound_settings(secrets: &SecretBox, settings: &mut Value) -> Result<()> {
    map_secret_strings(settings, |s| {
        if SecretBox::is_sealed(s) {
            secrets.open_str(s, AAD_OUTBOUND_SECRET)
        } else {
            Ok(s.to_owned())
        }
    })
}

fn map_secret_strings(settings: &mut Value, f: impl Fn(&str) -> Result<String>) -> Result<()> {
    if let Some(obj) = settings.as_object_mut() {
        for key in OUTBOUND_SECRET_KEYS {
            if let Some(Value::String(s)) = obj.get_mut(*key) {
                *s = f(s)?;
            }
        }
    }
    Ok(())
}

// ---------- inbounds ----------

#[derive(sqlx::FromRow)]
struct InboundRow {
    id: Uuid,
    node_id: Uuid,
    tag: String,
    protocol: String,
    listen_addr: String,
    listen_port: i32,
    transport: Value,
    security: Value,
    protocol_settings: Value,
    sniffing: bool,
    public_host: Option<String>,
    public_port: Option<i32>,
    enabled: bool,
}

const INBOUND_COLS: &str =
    "id, node_id, tag, protocol, listen_addr, listen_port, transport, security, \
                            protocol_settings, sniffing, public_host, public_port, enabled";

fn inbound_from_row(secrets: &SecretBox, r: InboundRow) -> Result<InboundInput> {
    let transport: TransportSettings = serde_json::from_value(r.transport)
        .with_context(|| format!("inbound {:?}: bad transport JSON", r.tag))?;
    let mut security: StreamSecurity = serde_json::from_value(r.security)
        .with_context(|| format!("inbound {:?}: bad security JSON", r.tag))?;
    open_security(secrets, &mut security)?;
    Ok(InboundInput {
        id: r.id,
        node_id: r.node_id,
        protocol: r.protocol.parse::<ProxyProtocol>()?,
        listen_port: u16::try_from(r.listen_port)?,
        public_port: r.public_port.map(u16::try_from).transpose()?,
        tag: r.tag,
        listen_addr: r.listen_addr,
        transport,
        security,
        protocol_settings: r.protocol_settings,
        sniffing: r.sniffing,
        public_host: r.public_host,
        enabled: r.enabled,
    })
}

pub async fn load_inbound(
    pool: &PgPool,
    secrets: &SecretBox,
    id: Uuid,
) -> Result<Option<InboundInput>> {
    let row = sqlx::query_as::<_, InboundRow>(&format!(
        "SELECT {INBOUND_COLS} FROM node_inbounds WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    row.map(|r| inbound_from_row(secrets, r)).transpose()
}

pub async fn load_node_inbounds(
    pool: &PgPool,
    secrets: &SecretBox,
    node_id: Uuid,
) -> Result<Vec<InboundInput>> {
    let rows = sqlx::query_as::<_, InboundRow>(&format!(
        "SELECT {INBOUND_COLS} FROM node_inbounds WHERE node_id = $1 ORDER BY tag"
    ))
    .bind(node_id)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|r| inbound_from_row(secrets, r))
        .collect()
}

// ---------- outbounds ----------

#[derive(sqlx::FromRow)]
struct OutboundRow {
    id: Uuid,
    node_id: Uuid,
    tag: String,
    kind: String,
    settings: Value,
    target_inbound_id: Option<Uuid>,
    enabled: bool,
}

pub async fn load_node_outbounds(
    pool: &PgPool,
    secrets: &SecretBox,
    node_id: Uuid,
) -> Result<Vec<OutboundInput>> {
    let rows = sqlx::query_as::<_, OutboundRow>(
        "SELECT id, node_id, tag, kind, settings, target_inbound_id, enabled \
         FROM node_outbounds WHERE node_id = $1 ORDER BY tag",
    )
    .bind(node_id)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let mut settings = r.settings;
        open_outbound_settings(secrets, &mut settings)?;
        let kind = match r.kind.as_str() {
            "freedom" => OutboundKind::Freedom,
            "blackhole" => OutboundKind::Blackhole,
            "proxy" => OutboundKind::Proxy { raw: settings },
            "cascade" => {
                let target_id = r
                    .target_inbound_id
                    .ok_or_else(|| anyhow!("cascade {:?} has no target", r.tag))?;
                let target = load_inbound(pool, secrets, target_id)
                    .await?
                    .ok_or_else(|| {
                        anyhow!("cascade {:?}: target inbound {target_id} missing", r.tag)
                    })?;
                let auth: CascadeAuth = serde_json::from_value(settings)
                    .with_context(|| format!("cascade {:?}: bad credentials JSON", r.tag))?;
                OutboundKind::Cascade {
                    target: Box::new(target),
                    auth,
                }
            }
            other => bail!("unknown outbound kind {other:?}"),
        };
        out.push(OutboundInput {
            id: r.id,
            node_id: r.node_id,
            tag: r.tag,
            kind,
            enabled: r.enabled,
        });
    }
    Ok(out)
}

// ---------- node ----------

pub async fn load_node_input(pool: &PgPool, node_id: Uuid) -> Result<NodeInput> {
    let row = sqlx::query("SELECT name, api_port, routing_config FROM nodes WHERE id = $1")
        .bind(node_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| anyhow!("node {node_id} not found"))?;
    let routing: Vec<RoutingRule> =
        serde_json::from_value(row.try_get::<Value, _>("routing_config")?)
            .context("nodes.routing_config is not a list of routing rules")?;
    Ok(NodeInput {
        id: node_id,
        name: row.try_get("name")?,
        api_port: u16::try_from(row.try_get::<i32, _>("api_port")?)?,
        routing,
    })
}

/// All `owner node -> target node` edges of enabled cascade outbounds (for cycle checks).
pub async fn all_cascade_edges(pool: &PgPool) -> Result<Vec<(Uuid, Uuid)>> {
    let rows = sqlx::query(
        "SELECT o.node_id AS from_node, i.node_id AS to_node FROM node_outbounds o \
         JOIN node_inbounds i ON i.id = o.target_inbound_id WHERE o.kind = 'cascade' AND o.enabled",
    )
    .fetch_all(pool)
    .await?;
    rows.iter()
        .map(|r| Ok((r.try_get("from_node")?, r.try_get("to_node")?)))
        .collect()
}

/// `(outbound id, owner node, target node)` for enabled cascades; lets callers exclude one
/// outbound when validating an update.
pub async fn cascade_edges_with_ids(pool: &PgPool) -> Result<Vec<(Uuid, Uuid, Uuid)>> {
    let rows = sqlx::query(
        "SELECT o.id AS outbound_id, o.node_id AS from_node, i.node_id AS to_node FROM node_outbounds o \
         JOIN node_inbounds i ON i.id = o.target_inbound_id WHERE o.kind = 'cascade' AND o.enabled",
    )
    .fetch_all(pool)
    .await?;
    rows.iter()
        .map(|r| {
            Ok((
                r.try_get("outbound_id")?,
                r.try_get("from_node")?,
                r.try_get("to_node")?,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use xray_common::types::inbound_settings::RealitySettings;

    fn sb() -> SecretBox {
        SecretBox::new(&[9; 32]).unwrap()
    }

    #[test]
    fn reality_key_is_sealed_with_public_key_derived() {
        let kp = keygen::x25519_keypair().unwrap();
        let mut sec = StreamSecurity::Reality(RealitySettings {
            dest: "d:443".into(),
            server_names: vec!["d".into()],
            private_key: kp.private_key.clone(),
            public_key: None,
            short_ids: vec!["ab".into()],
            fingerprint: "chrome".into(),
            spider_x: None,
        });
        seal_security(&sb(), &mut sec).unwrap();
        let StreamSecurity::Reality(r) = &sec else {
            unreachable!()
        };
        assert!(SecretBox::is_sealed(&r.private_key));
        assert_eq!(r.public_key.as_deref(), Some(kp.public_key.as_str()));

        seal_security(&sb(), &mut sec).unwrap(); // idempotent
        open_security(&sb(), &mut sec).unwrap();
        let StreamSecurity::Reality(r) = &sec else {
            unreachable!()
        };
        assert_eq!(r.private_key, kp.private_key);
    }

    #[test]
    fn outbound_secrets_round_trip() {
        let mut v = json!({ "id": "uuid-1", "flow": "xtls-rprx-vision", "password": "pw" });
        seal_outbound_settings(&sb(), &mut v).unwrap();
        assert!(SecretBox::is_sealed(v["id"].as_str().unwrap()));
        assert_eq!(v["flow"], "xtls-rprx-vision");
        open_outbound_settings(&sb(), &mut v).unwrap();
        assert_eq!(
            v,
            json!({ "id": "uuid-1", "flow": "xtls-rprx-vision", "password": "pw" })
        );
    }
}
