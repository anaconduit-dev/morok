//! Create / update / delete inbounds. Every change is validated by a dry-run compile of the
//! node's full configuration *before* anything is written, then published to the node.

use crate::{
    app::AppState,
    compiler::InboundInput,
    crypto::keygen,
    http::{error::ApiError, routes::double_option},
    repo::{
        self, topology,
        views::{self, InboundView, REDACTED},
    },
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::net::IpAddr;
use tracing::warn;
use uuid::Uuid;
use xray_common::types::{
    inbound_settings::{StreamSecurity, TransportSettings},
    ProxyProtocol,
};

fn default_listen_addr() -> String {
    "0.0.0.0".to_owned()
}
fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct InboundSpec {
    pub tag: String,
    pub protocol: ProxyProtocol,
    #[serde(default = "default_listen_addr")]
    pub listen_addr: String,
    pub listen_port: u16,
    pub transport: TransportSettings,
    /// Reality: leave `private_key` empty to generate a key pair, `short_ids` empty to generate one.
    pub security: StreamSecurity,
    #[serde(default)]
    pub protocol_settings: Value,
    #[serde(default = "yes")]
    pub sniffing: bool,
    pub public_host: Option<String>,
    pub public_port: Option<u16>,
    pub remark: Option<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct InboundPatch {
    pub tag: Option<String>,
    pub listen_addr: Option<String>,
    pub listen_port: Option<u16>,
    pub transport: Option<TransportSettings>,
    /// Reality with empty or `***` private key keeps the stored key.
    pub security: Option<StreamSecurity>,
    pub protocol_settings: Option<Value>,
    pub sniffing: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    pub public_host: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub public_port: Option<Option<u16>>,
    #[serde(default, deserialize_with = "double_option")]
    pub remark: Option<Option<String>>,
    pub enabled: Option<bool>,
    /// Generate a fresh Reality key pair.
    #[serde(default)]
    pub regenerate_keys: bool,
}

pub fn validate_tag(tag: &str) -> Result<(), ApiError> {
    let ok = (1..=64).contains(&tag.len())
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "tag must be 1-64 characters of [A-Za-z0-9._-]",
        ))
    }
}

fn validate_listen_addr(addr: &str) -> Result<(), ApiError> {
    addr.parse::<IpAddr>()
        .map(|_| ())
        .map_err(|_| ApiError::bad_request("listen_addr must be an IP address"))
}

fn normalize_settings(v: Value) -> Result<Value, ApiError> {
    match v {
        Value::Null => Ok(json!({})),
        Value::Object(_) => Ok(v),
        _ => Err(ApiError::bad_request("protocol_settings must be an object")),
    }
}

/// Fills in / validates Reality material in place. `existing` is the stored (decrypted) security,
/// reused when the request leaves the private key empty (or sends the redaction placeholder).
pub fn prepare_security(
    security: &mut StreamSecurity,
    existing: Option<&StreamSecurity>,
    regenerate: bool,
) -> Result<(), ApiError> {
    let StreamSecurity::Reality(r) = security else {
        return Ok(());
    };
    let keep = r.private_key.is_empty() || r.private_key == REDACTED;
    if regenerate || keep {
        let reused = match existing {
            Some(StreamSecurity::Reality(old)) if !regenerate && !old.private_key.is_empty() => {
                Some(old.private_key.clone())
            }
            _ => None,
        };
        r.private_key = match reused {
            Some(k) => k,
            None => keygen::x25519_keypair()?.private_key,
        };
    }
    r.public_key = Some(
        keygen::public_from_private(&r.private_key)
            .map_err(|e| ApiError::bad_request(format!("invalid Reality private key: {e}")))?,
    );
    if r.short_ids.is_empty() {
        r.short_ids.push(keygen::short_id(8)?);
    }
    for id in &r.short_ids {
        if id.len() > 16 || id.len() % 2 != 0 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(ApiError::bad_request(format!(
                "shortId {id:?} must be 2-16 hex characters (even length)"
            )));
        }
    }
    Ok(())
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<Value, ApiError> {
    serde_json::to_value(v).map_err(ApiError::internal)
}

async fn publish_after_change(st: &AppState, node_id: Uuid, inbound_id: Uuid) {
    if let Err(e) = st.publisher.publish_node(node_id).await {
        warn!(node = %node_id, "publish after inbound change failed: {e:#}");
    }
    if let Err(e) = st.publisher.publish_inbound_dependents(inbound_id).await {
        warn!(inbound = %inbound_id, "publishing dependents failed: {e:#}");
    }
}

pub async fn list(st: &AppState, node_id: Uuid) -> Result<Vec<InboundView>, ApiError> {
    if views::get_node(&st.pool, node_id).await?.is_none() {
        return Err(ApiError::not_found("node"));
    }
    Ok(views::list_inbounds(&st.pool, node_id).await?)
}

pub async fn get(st: &AppState, id: Uuid) -> Result<InboundView, ApiError> {
    views::get_inbound(&st.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("inbound"))
}

pub async fn create(
    st: &AppState,
    actor: &str,
    node_id: Uuid,
    mut spec: InboundSpec,
) -> Result<InboundView, ApiError> {
    validate_tag(&spec.tag)?;
    validate_listen_addr(&spec.listen_addr)?;
    spec.protocol_settings = normalize_settings(spec.protocol_settings)?;
    if views::get_node(&st.pool, node_id).await?.is_none() {
        return Err(ApiError::not_found("node"));
    }
    prepare_security(&mut spec.security, None, false)?;

    let id = Uuid::new_v4();
    let candidate = InboundInput {
        id,
        node_id,
        tag: spec.tag.clone(),
        protocol: spec.protocol,
        listen_addr: spec.listen_addr.clone(),
        listen_port: spec.listen_port,
        transport: spec.transport.clone(),
        security: spec.security.clone(),
        protocol_settings: spec.protocol_settings.clone(),
        sniffing: spec.sniffing,
        public_host: spec.public_host.clone(),
        public_port: spec.public_port,
        enabled: spec.enabled,
    };
    st.publisher
        .compile_with(node_id, |_, ins, _| {
            ins.push(candidate);
            Ok(())
        })
        .await?;

    let mut sealed = spec.security.clone();
    topology::seal_security(&st.secrets, &mut sealed)?;
    sqlx::query(
        "INSERT INTO node_inbounds (id, node_id, tag, protocol, listen_addr, listen_port, transport, security, \
         protocol_settings, sniffing, public_host, public_port, remark, enabled) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(id)
    .bind(node_id)
    .bind(&spec.tag)
    .bind(spec.protocol.as_str())
    .bind(&spec.listen_addr)
    .bind(i32::from(spec.listen_port))
    .bind(to_json(&spec.transport)?)
    .bind(to_json(&sealed)?)
    .bind(&spec.protocol_settings)
    .bind(spec.sniffing)
    .bind(&spec.public_host)
    .bind(spec.public_port.map(i32::from))
    .bind(&spec.remark)
    .bind(spec.enabled)
    .execute(&st.pool)
    .await?;

    publish_after_change(st, node_id, id).await;
    repo::audit::record(&st.pool, actor, "inbound.create", "inbound", &id.to_string(),
        json!({ "node_id": node_id, "tag": spec.tag, "protocol": spec.protocol.as_str(), "port": spec.listen_port })).await;
    get(st, id).await
}

pub async fn update(
    st: &AppState,
    actor: &str,
    id: Uuid,
    patch: InboundPatch,
) -> Result<InboundView, ApiError> {
    let existing = topology::load_inbound(&st.pool, &st.secrets, id)
        .await?
        .ok_or_else(|| ApiError::not_found("inbound"))?;
    let node_id = existing.node_id;
    let mut next = existing.clone();

    if let Some(tag) = patch.tag {
        validate_tag(&tag)?;
        next.tag = tag;
    }
    if let Some(addr) = patch.listen_addr {
        validate_listen_addr(&addr)?;
        next.listen_addr = addr;
    }
    if let Some(port) = patch.listen_port {
        next.listen_port = port;
    }
    if let Some(t) = patch.transport {
        next.transport = t;
    }
    if let Some(mut sec) = patch.security {
        prepare_security(&mut sec, Some(&existing.security), patch.regenerate_keys)?;
        next.security = sec;
    } else if patch.regenerate_keys {
        prepare_security(&mut next.security, None, true)?;
    }
    if let Some(s) = patch.protocol_settings {
        next.protocol_settings = normalize_settings(s)?;
    }
    if let Some(v) = patch.sniffing {
        next.sniffing = v;
    }
    if let Some(v) = patch.public_host {
        next.public_host = v;
    }
    if let Some(v) = patch.public_port {
        next.public_port = v;
    }
    if let Some(v) = patch.enabled {
        next.enabled = v;
    }
    let remark_patch = patch.remark;

    let candidate = next.clone();
    st.publisher
        .compile_with(node_id, |_, ins, _| {
            if let Some(slot) = ins.iter_mut().find(|i| i.id == id) {
                *slot = candidate;
            }
            Ok(())
        })
        .await?;

    let mut sealed = next.security.clone();
    topology::seal_security(&st.secrets, &mut sealed)?;
    sqlx::query(
        "UPDATE node_inbounds SET tag = $2, listen_addr = $3, listen_port = $4, transport = $5, security = $6, \
         protocol_settings = $7, sniffing = $8, public_host = $9, public_port = $10, enabled = $11, \
         remark = CASE WHEN $12 THEN $13 ELSE remark END, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&next.tag)
    .bind(&next.listen_addr)
    .bind(i32::from(next.listen_port))
    .bind(to_json(&next.transport)?)
    .bind(to_json(&sealed)?)
    .bind(&next.protocol_settings)
    .bind(next.sniffing)
    .bind(&next.public_host)
    .bind(next.public_port.map(i32::from))
    .bind(next.enabled)
    .bind(remark_patch.is_some())
    .bind(remark_patch.flatten())
    .execute(&st.pool)
    .await?;

    publish_after_change(st, node_id, id).await;
    // Tag, transport (flow) or enabled may change which users exist where.
    if let Err(e) = st.user_sync.resync_node(node_id).await {
        warn!(node = %node_id, "resync after inbound update failed: {e:#}");
    }
    repo::audit::record(
        &st.pool,
        actor,
        "inbound.update",
        "inbound",
        &id.to_string(),
        json!({ "node_id": node_id, "tag": next.tag }),
    )
    .await;
    get(st, id).await
}

pub async fn delete(st: &AppState, actor: &str, id: Uuid) -> Result<(), ApiError> {
    let existing = topology::load_inbound(&st.pool, &st.secrets, id)
        .await?
        .ok_or_else(|| ApiError::not_found("inbound"))?;
    let node_id = existing.node_id;

    let refs = views::cascades_into_inbound(&st.pool, id).await?;
    if !refs.is_empty() {
        return Err(ApiError::conflict(format!(
            "inbound is the target of cascade outbounds: {}",
            refs.join(", ")
        )));
    }
    // Routing rules that mention the tag make the remaining config invalid: refuse with the reason.
    st.publisher
        .compile_with(node_id, |_, ins, _| {
            ins.retain(|i| i.id != id);
            Ok(())
        })
        .await?;

    sqlx::query("DELETE FROM node_inbounds WHERE id = $1")
        .bind(id)
        .execute(&st.pool)
        .await?;
    if let Err(e) = st.publisher.publish_node(node_id).await {
        warn!(node = %node_id, "publish after inbound delete failed: {e:#}");
    }
    if let Err(e) = st.user_sync.resync_node(node_id).await {
        warn!(node = %node_id, "resync after inbound delete failed: {e:#}");
    }
    repo::audit::record(
        &st.pool,
        actor,
        "inbound.delete",
        "inbound",
        &id.to_string(),
        json!({ "node_id": node_id, "tag": existing.tag }),
    )
    .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use xray_common::types::inbound_settings::RealitySettings;

    fn reality(key: &str, short_ids: Vec<String>) -> StreamSecurity {
        StreamSecurity::Reality(RealitySettings {
            dest: "d:443".into(),
            server_names: vec!["d".into()],
            private_key: key.into(),
            public_key: None,
            short_ids,
            fingerprint: "chrome".into(),
            spider_x: None,
        })
    }

    fn as_reality(s: &StreamSecurity) -> &RealitySettings {
        match s {
            StreamSecurity::Reality(r) => r,
            _ => panic!("not reality"),
        }
    }

    #[test]
    fn generates_missing_material() {
        let mut s = reality("", vec![]);
        prepare_security(&mut s, None, false).unwrap();
        let r = as_reality(&s);
        assert_eq!(r.private_key.len(), 43);
        assert_eq!(
            r.public_key.as_deref(),
            Some(
                keygen::public_from_private(&r.private_key)
                    .unwrap()
                    .as_str()
            )
        );
        assert_eq!(r.short_ids.len(), 1);
        assert_eq!(r.short_ids[0].len(), 16);
    }

    #[test]
    fn keeps_existing_key_unless_regenerating() {
        let mut old = reality("", vec![]);
        prepare_security(&mut old, None, false).unwrap();
        let old_key = as_reality(&old).private_key.clone();

        let mut same = reality(REDACTED, vec!["ab".into()]);
        prepare_security(&mut same, Some(&old), false).unwrap();
        assert_eq!(as_reality(&same).private_key, old_key);

        let mut fresh = reality(REDACTED, vec!["ab".into()]);
        prepare_security(&mut fresh, Some(&old), true).unwrap();
        assert_ne!(as_reality(&fresh).private_key, old_key);
    }

    #[test]
    fn rejects_bad_input() {
        let mut bad_key = reality("AAAA", vec!["ab".into()]);
        assert!(prepare_security(&mut bad_key, None, false).is_err());
        let mut bad_sid = reality("", vec!["xyz".into()]);
        assert!(prepare_security(&mut bad_sid, None, false).is_err());
        assert!(validate_tag("vless-reality.1").is_ok());
        assert!(validate_tag("bad tag").is_err());
        assert!(validate_tag("").is_err());
        assert!(validate_listen_addr("0.0.0.0").is_ok());
        assert!(validate_listen_addr("example.com").is_err());
        assert!(normalize_settings(json!([1])).is_err());
        assert_eq!(normalize_settings(Value::Null).unwrap(), json!({}));
    }
}
