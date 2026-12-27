use crate::{
    app::SharedState,
    auth::Admin,
    http::error::{ApiError, ApiResult},
    service::node_admin::{
        self, CreateNode, NodePatch, NodeView, UpdateDelivery, XrayUpdateRequest,
    },
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Extension, Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/nodes", get(list).post(create))
        .route("/nodes/xray/update", post(xray_update_bulk))
        .route("/nodes/{id}", get(get_one).patch(patch).delete(remove))
        .route("/nodes/{id}/enrollment-token", post(new_token))
        .route("/nodes/{id}/revoke", post(revoke))
        .route("/nodes/{id}/config", get(config))
        .route("/nodes/{id}/publish", post(publish))
        .route("/nodes/{id}/xray/update", post(xray_update_one))
        .route("/nodes/{id}/xray/restart", post(xray_restart))
}

async fn list(State(st): State<SharedState>) -> ApiResult<Vec<NodeView>> {
    Ok(Json(node_admin::list(&st).await?))
}

async fn create(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Json(body): Json<CreateNode>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let (node, enrollment) = node_admin::create(&st, &admin.name, body).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "node": node, "enrollment": enrollment })),
    ))
}

async fn get_one(State(st): State<SharedState>, Path(id): Path<Uuid>) -> ApiResult<NodeView> {
    Ok(Json(node_admin::get(&st, id).await?))
}

async fn patch(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
    Json(body): Json<NodePatch>,
) -> ApiResult<NodeView> {
    Ok(Json(node_admin::update(&st, &admin.name, id, body).await?))
}

async fn remove(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    node_admin::delete(&st, &admin.name, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn new_token(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let enrollment = node_admin::new_token(&st, &admin.name, id).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "enrollment": enrollment })),
    ))
}

async fn revoke(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    node_admin::revoke(&st, &admin.name, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn config(
    State(st): State<SharedState>,
    Path(id): Path<Uuid>,
) -> ApiResult<node_admin::ConfigView> {
    Ok(Json(node_admin::config_view(&st, id).await?))
}

#[derive(Deserialize)]
struct PublishQuery {
    /// Re-send the latest revision even if nothing changed.
    #[serde(default)]
    force: bool,
}

async fn publish(
    State(st): State<SharedState>,
    Path(id): Path<Uuid>,
    Query(q): Query<PublishQuery>,
) -> ApiResult<Value> {
    node_admin::get(&st, id).await?;
    let outcome = st.publisher.publish_node(id).await?;
    let pushed = if !outcome.changed && q.force {
        st.publisher.push_latest(id).await?
    } else {
        outcome.changed && st.hub.is_online(id)
    };
    Ok(Json(
        json!({ "revision": outcome.revision, "changed": outcome.changed, "pushed": pushed }),
    ))
}

#[derive(Deserialize)]
struct SingleXrayUpdate {
    version: String,
    /// Both or neither (neither = official GitHub release for the node's platform).
    #[serde(default)]
    download_url: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
}

async fn xray_update_one(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
    Json(body): Json<SingleXrayUpdate>,
) -> ApiResult<Vec<UpdateDelivery>> {
    node_admin::get(&st, id).await?;
    let req = XrayUpdateRequest {
        node_ids: vec![id],
        version: body.version,
        download_url: body.download_url,
        sha256: body.sha256,
    };
    Ok(Json(node_admin::xray_update(&st, &admin.name, req).await?))
}

async fn xray_restart(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> ApiResult<node_admin::RestartDelivery> {
    Ok(Json(node_admin::xray_restart(&st, &admin.name, id).await?))
}

async fn xray_update_bulk(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Json(body): Json<XrayUpdateRequest>,
) -> ApiResult<Vec<UpdateDelivery>> {
    Ok(Json(node_admin::xray_update(&st, &admin.name, body).await?))
}
