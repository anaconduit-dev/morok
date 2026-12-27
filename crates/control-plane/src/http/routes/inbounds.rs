use crate::{
    app::SharedState,
    auth::Admin,
    http::error::{ApiError, ApiResult},
    repo::views::InboundView,
    service::inbound_admin::{self, InboundPatch, InboundSpec},
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Extension, Json, Router,
};
use uuid::Uuid;

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/nodes/{id}/inbounds", get(list).post(create))
        .route("/inbounds/{id}", get(get_one).patch(patch).delete(remove))
}

async fn list(
    State(st): State<SharedState>,
    Path(node_id): Path<Uuid>,
) -> ApiResult<Vec<InboundView>> {
    Ok(Json(inbound_admin::list(&st, node_id).await?))
}

async fn create(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(node_id): Path<Uuid>,
    Json(spec): Json<InboundSpec>,
) -> Result<(StatusCode, Json<InboundView>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(inbound_admin::create(&st, &admin.name, node_id, spec).await?),
    ))
}

async fn get_one(State(st): State<SharedState>, Path(id): Path<Uuid>) -> ApiResult<InboundView> {
    Ok(Json(inbound_admin::get(&st, id).await?))
}

async fn patch(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
    Json(body): Json<InboundPatch>,
) -> ApiResult<InboundView> {
    Ok(Json(
        inbound_admin::update(&st, &admin.name, id, body).await?,
    ))
}

async fn remove(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    inbound_admin::delete(&st, &admin.name, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
