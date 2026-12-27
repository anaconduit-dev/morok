//! Outbounds and cascades. Cascade edges are checked for cycles across all nodes before saving,
//! and the node's full config is dry-run compiled.

use super::{config_publish::describe_cycle, inbound_admin::validate_tag};
use crate::{
    app::AppState,
    compiler::{cycles, CascadeAuth, InboundInput, OutboundInput, OutboundKind},
    http::error::ApiError,
    repo::{
        self, topology,
        views::{self, OutboundView, REDACTED},
    },
};
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::warn;
use uuid::Uuid;

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct OutboundSpec {
    pub tag: String,
    /// `freedom`, `blackhole`, `proxy` (raw Xray outbound in `settings`) or `cascade`.
    pub kind: String,
    #[serde(default)]
    pub settings: Value,
    pub target_inbound_id: Option<Uuid>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct OutboundPatch {
    pub tag: Option<String>,
    /// For cascades `id` / `password` equal to `***` keep the stored credential.
    pub settings: Option<Value>,
    pub target_inbound_id: Option<Uuid>,
    pub enabled: Option<bool>,
}

fn settings_object(v: Value) -> Result<Value, ApiError> {
    match v {
        Value::Null => Ok(json!({})),
        Value::Object(_) => Ok(v),
        _ => Err(ApiError::bad_request("settings must be an object")),
    }
}

/// Replaces `***` placeholders in `new` with the stored values from `old`.
fn merge_redacted(new: &mut Value, old: &Value) {
    let (Some(n), Some(o)) = (new.as_object_mut(), old.as_object()) else {
        return;
    };
    for key in ["id", "password"] {
        if n.get(key).and_then(Value::as_str) == Some(REDACTED) {
            match o.get(key) {
                Some(v) => {
                    n.insert(key.into(), v.clone());
                }
                None => {
                    n.remove(key);
                }
            }
        }
    }
}

fn candidate(
    id: Uuid,
    node_id: Uuid,
    tag: &str,
    kind: &str,
    settings: &Value,
    target: Option<InboundInput>,
    enabled: bool,
) -> Result<OutboundInput, ApiError> {
    let kind = match kind {
        "freedom" => OutboundKind::Freedom,
        "blackhole" => OutboundKind::Blackhole,
        "proxy" => OutboundKind::Proxy {
            raw: settings.clone(),
        },
        "cascade" => {
            let target =
                target.ok_or_else(|| ApiError::bad_request("cascade needs target_inbound_id"))?;
            let auth: CascadeAuth = serde_json::from_value(settings.clone())
                .map_err(|e| ApiError::bad_request(format!("cascade credentials: {e}")))?;
            OutboundKind::Cascade {
                target: Box::new(target),
                auth,
            }
        }
        other => {
            return Err(ApiError::bad_request(format!(
                "unknown outbound kind {other:?}"
            )))
        }
    };
    Ok(OutboundInput {
        id,
        node_id,
        tag: tag.to_owned(),
        kind,
        enabled,
    })
}

/// Rejects a new/changed cascade edge `owner -> target` that would close a loop.
async fn check_cycle(
    st: &AppState,
    owner: Uuid,
    target_node: Uuid,
    exclude: Option<Uuid>,
) -> Result<(), ApiError> {
    let mut edges: Vec<(Uuid, Uuid)> = topology::cascade_edges_with_ids(&st.pool)
        .await?
        .into_iter()
        .filter(|(oid, _, _)| Some(*oid) != exclude)
        .map(|(_, from, to)| (from, to))
        .collect();
    edges.push((owner, target_node));
    if let Some(cycle) = cycles::find_cycle(&edges) {
        let path = describe_cycle(&st.pool, &cycle).await?;
        return Err(ApiError::conflict(format!(
            "cascade cycle between nodes: {path}"
        )));
    }
    Ok(())
}

async fn load_target(st: &AppState, id: Uuid) -> Result<InboundInput, ApiError> {
    topology::load_inbound(&st.pool, &st.secrets, id)
        .await?
        .ok_or_else(|| ApiError::not_found("target inbound"))
}

pub async fn list(st: &AppState, node_id: Uuid) -> Result<Vec<OutboundView>, ApiError> {
    if views::get_node(&st.pool, node_id).await?.is_none() {
        return Err(ApiError::not_found("node"));
    }
    Ok(views::list_outbounds(&st.pool, node_id).await?)
}

pub async fn get(st: &AppState, id: Uuid) -> Result<OutboundView, ApiError> {
    views::get_outbound(&st.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("outbound"))
}

pub async fn create(
    st: &AppState,
    actor: &str,
    node_id: Uuid,
    spec: OutboundSpec,
) -> Result<OutboundView, ApiError> {
    validate_tag(&spec.tag)?;
    if views::get_node(&st.pool, node_id).await?.is_none() {
        return Err(ApiError::not_found("node"));
    }
    let settings = settings_object(spec.settings)?;
    let is_cascade = spec.kind == "cascade";
    if is_cascade != spec.target_inbound_id.is_some() {
        return Err(ApiError::bad_request(
            "target_inbound_id is required for, and only for, cascade outbounds",
        ));
    }
    let target = match spec.target_inbound_id {
        Some(tid) => Some(load_target(st, tid).await?),
        None => None,
    };
    if let (true, Some(t)) = (is_cascade && spec.enabled, &target) {
        check_cycle(st, node_id, t.node_id, None).await?;
    }

    let id = Uuid::new_v4();
    let cand = candidate(
        id,
        node_id,
        &spec.tag,
        &spec.kind,
        &settings,
        target,
        spec.enabled,
    )?;
    st.publisher
        .compile_with(node_id, |_, _, outs| {
            outs.push(cand);
            Ok(())
        })
        .await?;

    let mut sealed = settings.clone();
    topology::seal_outbound_settings(&st.secrets, &mut sealed)?;
    sqlx::query(
        "INSERT INTO node_outbounds (id, node_id, tag, kind, settings, target_inbound_id, enabled) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(node_id)
    .bind(&spec.tag)
    .bind(&spec.kind)
    .bind(&sealed)
    .bind(spec.target_inbound_id)
    .bind(spec.enabled)
    .execute(&st.pool)
    .await?;

    publish(st, node_id).await;
    repo::audit::record(&st.pool, actor, "outbound.create", "outbound", &id.to_string(),
        json!({ "node_id": node_id, "tag": spec.tag, "kind": spec.kind, "target_inbound_id": spec.target_inbound_id })).await;
    get(st, id).await
}

pub async fn update(
    st: &AppState,
    actor: &str,
    id: Uuid,
    patch: OutboundPatch,
) -> Result<OutboundView, ApiError> {
    let row: Option<(Uuid, String, String, Value, Option<Uuid>, bool)> = sqlx::query_as(
        "SELECT node_id, tag, kind, settings, target_inbound_id, enabled FROM node_outbounds WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&st.pool)
    .await?;
    let (node_id, mut tag, kind, mut settings, mut target_id, mut enabled) =
        row.ok_or_else(|| ApiError::not_found("outbound"))?;
    topology::open_outbound_settings(&st.secrets, &mut settings)?;

    if let Some(t) = patch.tag {
        validate_tag(&t)?;
        tag = t;
    }
    if let Some(s) = patch.settings {
        let mut s = settings_object(s)?;
        merge_redacted(&mut s, &settings);
        settings = s;
    }
    if let Some(t) = patch.target_inbound_id {
        if kind != "cascade" {
            return Err(ApiError::bad_request(
                "only cascade outbounds have a target inbound",
            ));
        }
        target_id = Some(t);
    }
    if let Some(e) = patch.enabled {
        enabled = e;
    }

    let target = match target_id {
        Some(tid) => Some(load_target(st, tid).await?),
        None => None,
    };
    if let (true, Some(t)) = (kind == "cascade" && enabled, &target) {
        check_cycle(st, node_id, t.node_id, Some(id)).await?;
    }
    let cand = candidate(id, node_id, &tag, &kind, &settings, target, enabled)?;
    st.publisher
        .compile_with(node_id, |_, _, outs| {
            if let Some(slot) = outs.iter_mut().find(|o| o.id == id) {
                *slot = cand;
            }
            Ok(())
        })
        .await?;

    let mut sealed = settings.clone();
    topology::seal_outbound_settings(&st.secrets, &mut sealed)?;
    sqlx::query(
        "UPDATE node_outbounds SET tag = $2, settings = $3, target_inbound_id = $4, enabled = $5, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(&tag)
    .bind(&sealed)
    .bind(target_id)
    .bind(enabled)
    .execute(&st.pool)
    .await?;

    publish(st, node_id).await;
    repo::audit::record(
        &st.pool,
        actor,
        "outbound.update",
        "outbound",
        &id.to_string(),
        json!({ "node_id": node_id, "tag": tag }),
    )
    .await;
    get(st, id).await
}

pub async fn delete(st: &AppState, actor: &str, id: Uuid) -> Result<(), ApiError> {
    let row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT node_id, tag FROM node_outbounds WHERE id = $1")
            .bind(id)
            .fetch_optional(&st.pool)
            .await?;
    let (node_id, tag) = row.ok_or_else(|| ApiError::not_found("outbound"))?;

    // Routing rules that still point at this outbound make the remaining config invalid.
    st.publisher
        .compile_with(node_id, |_, _, outs| {
            outs.retain(|o| o.id != id);
            Ok(())
        })
        .await?;
    sqlx::query("DELETE FROM node_outbounds WHERE id = $1")
        .bind(id)
        .execute(&st.pool)
        .await?;
    publish(st, node_id).await;
    repo::audit::record(
        &st.pool,
        actor,
        "outbound.delete",
        "outbound",
        &id.to_string(),
        json!({ "node_id": node_id, "tag": tag }),
    )
    .await;
    Ok(())
}

async fn publish(st: &AppState, node_id: Uuid) {
    if let Err(e) = st.publisher.publish_node(node_id).await {
        warn!(node = %node_id, "publish after outbound change failed: {e:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_replaced_by_stored_values() {
        let old = json!({ "id": "real-id", "flow": "x" });
        let mut new = json!({ "id": REDACTED, "flow": "y", "password": REDACTED });
        merge_redacted(&mut new, &old);
        assert_eq!(new, json!({ "id": "real-id", "flow": "y" }));

        let mut explicit = json!({ "id": "new-id" });
        merge_redacted(&mut explicit, &old);
        assert_eq!(explicit["id"], "new-id");
    }

    #[test]
    fn settings_must_be_objects() {
        assert!(settings_object(json!("x")).is_err());
        assert_eq!(settings_object(Value::Null).unwrap(), json!({}));
    }

    #[test]
    fn cascade_candidate_needs_target_and_credentials() {
        let id = Uuid::new_v4();
        assert!(candidate(id, id, "t", "cascade", &json!({}), None, true).is_err());
        assert!(candidate(id, id, "t", "nope", &json!({}), None, true).is_err());
        assert!(candidate(id, id, "t", "freedom", &json!({}), None, true).is_ok());
    }
}
