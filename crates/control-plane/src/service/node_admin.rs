//! Admin operations on nodes: views, create (+ enrollment), update, delete, Xray core update.

use crate::{
    app::AppState,
    compiler::RoutingRule,
    http::error::ApiError,
    repo::{
        self,
        views::{self, NodeRow},
    },
    service::{
        node_lifecycle,
        xray_releases::{self, Resolved},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;
use xray_common::proto::xrayctl::v1::{
    control_message::Payload, ControlMessage, RestartXray, UpdateXrayCore,
};

#[derive(Debug, Serialize)]
pub struct RuntimeView {
    pub agent_version: String,
    pub xray_version: String,
    pub xray_running: bool,
    pub uptime_secs: i64,
    pub last_error: String,
    pub heartbeat_age_secs: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct NodeView {
    #[serde(flatten)]
    pub row: NodeRow,
    pub online: bool,
    pub runtime: Option<RuntimeView>,
}

pub fn to_view(st: &AppState, row: NodeRow) -> NodeView {
    let runtime = st.hub.runtime(row.id).map(|r| RuntimeView {
        agent_version: r.agent_version,
        xray_version: r.xray_version,
        xray_running: r.xray_running,
        uptime_secs: r.uptime_secs,
        last_error: r.last_error,
        heartbeat_age_secs: r.last_heartbeat.map(|t| t.elapsed().as_secs()),
    });
    NodeView {
        online: runtime.is_some(),
        runtime,
        row,
    }
}

pub async fn list(st: &AppState) -> Result<Vec<NodeView>, ApiError> {
    Ok(views::list_nodes(&st.pool)
        .await?
        .into_iter()
        .map(|r| to_view(st, r))
        .collect())
}

pub async fn get(st: &AppState, id: Uuid) -> Result<NodeView, ApiError> {
    let row = views::get_node(&st.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("node"))?;
    Ok(to_view(st, row))
}

// ---------- create / enrollment ----------

fn one() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
pub struct CreateNode {
    pub name: String,
    #[serde(default = "one")]
    pub traffic_multiplier: f64,
}

#[derive(Debug, Serialize)]
pub struct Enrollment {
    /// Shown once; only its hash is stored.
    pub token: String,
    pub expires_in_minutes: i64,
    /// `curl ... | sudo bash`; `None` until `AGENT_DOWNLOAD_URL` is configured.
    pub install_command: Option<String>,
    /// Manual alternative (needs the Root CA from `GET /nodes/{id}/ca` or the panel host).
    pub enroll_command: String,
}

fn enrollment(st: &AppState, token: String) -> Enrollment {
    let base = st.cfg.public_panel_url.trim_end_matches('/');
    Enrollment {
        install_command: st.cfg.agent_download_url.as_ref().map(|_| {
            format!(
                "curl -fsSL {base}{}/install/{token} | sudo bash",
                st.cfg.admin_base()
            )
        }),
        enroll_command: format!(
            "xray-node-agent enroll --token {token} --endpoint {} --ca-cert-file <panel-ca.crt>",
            st.cfg.control_endpoints().join(",")
        ),
        expires_in_minutes: st.cfg.enrollment_ttl_minutes,
        token,
    }
}

pub async fn create(
    st: &AppState,
    actor: &str,
    body: CreateNode,
) -> Result<(NodeView, Enrollment), ApiError> {
    let id = node_lifecycle::create_node(&st.pool, actor, &body.name, body.traffic_multiplier)
        .await
        .map_err(|e| match e.downcast_ref::<sqlx::Error>() {
            Some(_) => ApiError::from(e),
            None => ApiError::bad_request(format!("{e:#}")),
        })?;
    let token =
        node_lifecycle::new_enrollment_token(&st.pool, actor, id, st.cfg.enrollment_ttl_minutes)
            .await?;
    Ok((get(st, id).await?, enrollment(st, token)))
}

pub async fn new_token(st: &AppState, actor: &str, id: Uuid) -> Result<Enrollment, ApiError> {
    get(st, id).await?;
    let token =
        node_lifecycle::new_enrollment_token(&st.pool, actor, id, st.cfg.enrollment_ttl_minutes)
            .await?;
    Ok(enrollment(st, token))
}

pub async fn revoke(st: &AppState, actor: &str, id: Uuid) -> Result<(), ApiError> {
    node_lifecycle::revoke_node_cert(&st.pool, &st.hub, actor, id)
        .await
        .map_err(|_| ApiError::not_found("node"))
}

// ---------- update / delete ----------

#[derive(Debug, Default, Deserialize)]
pub struct NodePatch {
    pub name: Option<String>,
    pub traffic_multiplier: Option<f64>,
    pub api_port: Option<u16>,
    /// `[{"inbound_tag":[..],"domain":[..],"ip":[..],"outbound_tag":".."}]`
    pub routing_config: Option<Value>,
}

pub async fn update(
    st: &AppState,
    actor: &str,
    id: Uuid,
    patch: NodePatch,
) -> Result<NodeView, ApiError> {
    get(st, id).await?;
    if let Some(name) = &patch.name {
        if name.trim().is_empty() || name.len() > 64 {
            return Err(ApiError::bad_request("name must be 1-64 characters"));
        }
    }
    if let Some(m) = patch.traffic_multiplier {
        if !(m > 0.0 && m <= 100.0) {
            return Err(ApiError::bad_request(
                "traffic_multiplier must be in (0, 100]",
            ));
        }
    }
    let routing: Option<Vec<RoutingRule>> = match &patch.routing_config {
        Some(v) => Some(
            serde_json::from_value(v.clone())
                .map_err(|e| ApiError::bad_request(format!("routing_config: {e}")))?,
        ),
        None => None,
    };

    // Dry-run the new routing / API port against the node's real inbounds and outbounds.
    let api_port = patch.api_port;
    if routing.is_some() || api_port.is_some() {
        let routing = routing.clone();
        st.publisher
            .compile_with(id, move |node, _, _| {
                if let Some(r) = routing {
                    node.routing = r;
                }
                if let Some(p) = api_port {
                    node.api_port = p;
                }
                Ok(())
            })
            .await?;
    }

    sqlx::query(
        "UPDATE nodes SET name = COALESCE($2, name), traffic_multiplier = COALESCE($3, traffic_multiplier), \
         api_port = COALESCE($4, api_port), routing_config = COALESCE($5, routing_config), updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(patch.name.as_deref().map(str::trim))
    .bind(patch.traffic_multiplier)
    .bind(patch.api_port.map(i32::from))
    .bind(&patch.routing_config)
    .execute(&st.pool)
    .await?;

    if routing.is_some() || api_port.is_some() {
        if let Err(e) = st.publisher.publish_node(id).await {
            tracing::warn!(node = %id, "publish after node update failed: {e:#}");
        }
    }
    repo::audit::record(
        &st.pool,
        actor,
        "node.update",
        "node",
        &id.to_string(),
        json!({ "fields": patch_fields(&patch) }),
    )
    .await;
    get(st, id).await
}

fn patch_fields(p: &NodePatch) -> Vec<&'static str> {
    let mut f = Vec::new();
    if p.name.is_some() {
        f.push("name");
    }
    if p.traffic_multiplier.is_some() {
        f.push("traffic_multiplier");
    }
    if p.api_port.is_some() {
        f.push("api_port");
    }
    if p.routing_config.is_some() {
        f.push("routing_config");
    }
    f
}

pub async fn delete(st: &AppState, actor: &str, id: Uuid) -> Result<(), ApiError> {
    let node = get(st, id).await?;
    let refs = views::cascades_into_node(&st.pool, id).await?;
    if !refs.is_empty() {
        return Err(ApiError::conflict(format!(
            "inbounds of this node are cascade targets of: {}",
            refs.join(", ")
        )));
    }
    sqlx::query("DELETE FROM nodes WHERE id = $1")
        .bind(id)
        .execute(&st.pool)
        .await?;
    st.hub.disconnect(id);
    repo::audit::record(
        &st.pool,
        actor,
        "node.delete",
        "node",
        &id.to_string(),
        json!({ "name": node.row.name }),
    )
    .await;
    Ok(())
}

// ---------- compiled config ----------

#[derive(Debug, Serialize)]
pub struct ConfigView {
    pub revision: u64,
    pub sha256: String,
    pub applied_revision: i64,
    /// Parsed compiled `base_config.json` (read-only).
    pub config: Value,
}

pub async fn config_view(st: &AppState, id: Uuid) -> Result<ConfigView, ApiError> {
    let node = get(st, id).await?;
    let stored = repo::nodes::latest_config(&st.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("compiled config (publish the node first)"))?;
    Ok(ConfigView {
        revision: stored.revision,
        sha256: stored.sha256,
        applied_revision: node.row.applied_config_version,
        config: serde_json::from_str(&stored.config_json).map_err(ApiError::internal)?,
    })
}

// ---------- Xray core update ----------

#[derive(Debug, Deserialize)]
pub struct XrayUpdateRequest {
    /// Empty / missing: every online node (bulk endpoint only).
    #[serde(default)]
    pub node_ids: Vec<Uuid>,
    pub version: String,
    /// Both `download_url` and `sha256` or neither. Without them the panel takes the official
    /// release asset matching each node's platform from GitHub (URL and SHA-256 included).
    #[serde(default)]
    pub download_url: Option<String>,
    /// SHA-256 of the downloaded file (release zip or raw binary).
    #[serde(default)]
    pub sha256: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UpdateDelivery {
    pub node_id: Uuid,
    /// Empty when nothing was sent (see `error`).
    pub request_id: String,
    /// `false`: the node is offline or the update could not be prepared; nothing was sent.
    pub delivered: bool,
    /// Release file chosen for this node (GitHub mode).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Why nothing was sent, e.g. an architecture without an official build.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

pub fn validate_xray_update(req: &XrayUpdateRequest) -> Result<(), ApiError> {
    if !xray_releases::valid_version(&req.version) {
        return Err(ApiError::bad_request(
            "version must be 1-32 characters of [A-Za-z0-9._-]",
        ));
    }
    match (non_empty(&req.download_url), non_empty(&req.sha256)) {
        (None, None) => {}
        (Some(url), Some(sha)) => {
            if !url.starts_with("https://") {
                return Err(ApiError::bad_request("download_url must be an https URL"));
            }
            if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(ApiError::bad_request("sha256 must be 64 hex characters"));
            }
        }
        _ => return Err(ApiError::bad_request(
            "give download_url and sha256 together, or neither to use the official GitHub release",
        )),
    }
    Ok(())
}

/// Release file for the node's platform, or the reason there is none.
fn platform_asset(row: &NodeRow) -> Result<&'static str, String> {
    let (Some(os), Some(arch)) = (row.os.as_deref(), row.arch.as_deref()) else {
        return Err("the node's platform is unknown (it has not reported it yet)".into());
    };
    xray_releases::asset_name_for(os, arch)
        .ok_or_else(|| format!("no official Xray build for {os}/{arch}; use a manual URL"))
}

#[derive(Debug, Serialize)]
pub struct RestartDelivery {
    pub request_id: String,
    /// `false`: the node is offline; nothing was sent.
    pub delivered: bool,
}

/// Asks the agent to restart its Xray process (the outcome arrives asynchronously and is audited).
pub async fn xray_restart(
    st: &AppState,
    actor: &str,
    id: Uuid,
) -> Result<RestartDelivery, ApiError> {
    get(st, id).await?;
    let request_id = Uuid::new_v4().to_string();
    let msg = ControlMessage {
        payload: Some(Payload::RestartXray(RestartXray {
            request_id: request_id.clone(),
        })),
    };
    let delivered = st.hub.send(id, msg).await;
    repo::audit::record(
        &st.pool,
        actor,
        "node.xray.restart_requested",
        "node",
        &id.to_string(),
        json!({ "request_id": request_id, "delivered": delivered }),
    )
    .await;
    Ok(RestartDelivery {
        request_id,
        delivered,
    })
}

pub async fn xray_update(
    st: &AppState,
    actor: &str,
    req: XrayUpdateRequest,
) -> Result<Vec<UpdateDelivery>, ApiError> {
    validate_xray_update(&req)?;
    let targets = if req.node_ids.is_empty() {
        st.hub.online_ids()
    } else {
        req.node_ids.clone()
    };
    let manual = match (non_empty(&req.download_url), non_empty(&req.sha256)) {
        (Some(url), Some(sha)) => Some((url.to_owned(), sha.to_ascii_lowercase())),
        _ => None,
    };

    // Resolve everything before sending anything, so a missing release fails the whole request
    // instead of updating half of the nodes.
    type Plan = Result<(Option<String>, String, String), String>;
    let mut resolved: HashMap<&'static str, Resolved> = HashMap::new();
    let mut plans: Vec<(Uuid, Plan)> = Vec::with_capacity(targets.len());
    for node_id in targets {
        let plan: Plan = match &manual {
            Some((url, sha)) => Ok((None, url.clone(), sha.clone())),
            None => {
                let node = get(st, node_id).await?;
                match platform_asset(&node.row) {
                    Err(reason) => Err(reason),
                    Ok(asset_name) => {
                        if !resolved.contains_key(asset_name) {
                            let r = st.xray_releases.resolve(&req.version, asset_name).await?;
                            resolved.insert(asset_name, r);
                        }
                        let r = &resolved[asset_name];
                        Ok((Some(r.asset.clone()), r.url.clone(), r.sha256.clone()))
                    }
                }
            }
        };
        plans.push((node_id, plan));
    }

    let mut out = Vec::with_capacity(plans.len());
    for (node_id, plan) in plans {
        let (asset, url, sha) = match plan {
            Ok(p) => p,
            Err(reason) => {
                out.push(UpdateDelivery {
                    node_id,
                    request_id: String::new(),
                    delivered: false,
                    asset: None,
                    error: Some(reason),
                });
                continue;
            }
        };
        let request_id = Uuid::new_v4().to_string();
        let msg = ControlMessage {
            payload: Some(Payload::UpdateXrayCore(UpdateXrayCore {
                request_id: request_id.clone(),
                version: req.version.clone(),
                download_url: url,
                sha256_sum: sha,
            })),
        };
        let delivered = st.hub.send(node_id, msg).await;
        repo::audit::record(&st.pool, actor, "node.xray.update_requested", "node", &node_id.to_string(),
            json!({ "version": req.version, "request_id": request_id, "delivered": delivered, "asset": asset })).await;
        out.push(UpdateDelivery {
            node_id,
            request_id,
            delivered,
            asset,
            error: None,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(version: &str, url: Option<&str>, sha: Option<&str>) -> XrayUpdateRequest {
        XrayUpdateRequest {
            node_ids: vec![],
            version: version.into(),
            download_url: url.map(Into::into),
            sha256: sha.map(Into::into),
        }
    }

    #[test]
    fn xray_update_validation() {
        let sha = "a".repeat(64);
        let u = Some("https://x/y.zip");
        // manual mode
        assert!(validate_xray_update(&req("25.1.1", u, Some(&sha))).is_ok());
        assert!(validate_xray_update(&req("../x", u, Some(&sha))).is_err());
        assert!(validate_xray_update(&req("1.0", Some("http://x/y.zip"), Some(&sha))).is_err());
        assert!(validate_xray_update(&req("1.0", u, Some("abc"))).is_err());
        assert!(validate_xray_update(&req("", u, Some(&sha))).is_err());
        // GitHub mode: neither (blank strings count as missing)
        assert!(validate_xray_update(&req("25.1.1", None, None)).is_ok());
        assert!(validate_xray_update(&req("25.1.1", Some(" "), Some(""))).is_ok());
        // half of a pair is refused
        assert!(validate_xray_update(&req("25.1.1", u, None)).is_err());
        assert!(validate_xray_update(&req("25.1.1", None, Some(&sha))).is_err());
    }

    #[test]
    fn patch_field_names() {
        let p = NodePatch {
            name: Some("a".into()),
            api_port: Some(1),
            ..Default::default()
        };
        assert_eq!(patch_fields(&p), vec!["name", "api_port"]);
    }
}
