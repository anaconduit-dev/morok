use crate::{
    app::SharedState,
    auth::Admin,
    http::error::{ApiError, ApiResult},
    repo::views::OutboundView,
    service::outbound_admin::{self, OutboundPatch, OutboundSpec},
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
        .route("/nodes/{id}/outbounds", get(list).post(create))
        .route("/outbounds/{id}", get(get_one).patch(patch).delete(remove))
}

async fn list(
    State(st): State<SharedState>,
    Path(node_id): Path<Uuid>,
) -> ApiResult<Vec<OutboundView>> {
    Ok(Json(outbound_admin::list(&st, node_id).await?))
}

async fn create(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(node_id): Path<Uuid>,
    Json(spec): Json<OutboundSpec>,
) -> Result<(StatusCode, Json<OutboundView>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(outbound_admin::create(&st, &admin.name, node_id, spec).await?),
    ))
}

async fn get_one(State(st): State<SharedState>, Path(id): Path<Uuid>) -> ApiResult<OutboundView> {
    Ok(Json(outbound_admin::get(&st, id).await?))
}

async fn patch(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
    Json(body): Json<OutboundPatch>,
) -> ApiResult<OutboundView> {
    Ok(Json(
        outbound_admin::update(&st, &admin.name, id, body).await?,
    ))
}

async fn remove(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    outbound_admin::delete(&st, &admin.name, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
