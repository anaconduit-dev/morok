use crate::{
    app::SharedState,
    auth::Admin,
    http::error::{ApiError, ApiResult},
    repo::views_admin::GroupView,
    service::group_admin::{self, GroupPatch, GroupSpec},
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
        .route("/groups", get(list).post(create))
        .route("/groups/{id}", get(get_one).patch(patch).delete(remove))
}

async fn list(State(st): State<SharedState>) -> ApiResult<Vec<GroupView>> {
    Ok(Json(group_admin::list(&st).await?))
}

async fn create(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Json(spec): Json<GroupSpec>,
) -> Result<(StatusCode, Json<GroupView>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(group_admin::create(&st, &admin.name, spec).await?),
    ))
}

async fn get_one(State(st): State<SharedState>, Path(id): Path<Uuid>) -> ApiResult<GroupView> {
    Ok(Json(group_admin::get(&st, id).await?))
}

async fn patch(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
    Json(body): Json<GroupPatch>,
) -> ApiResult<GroupView> {
    Ok(Json(group_admin::update(&st, &admin.name, id, body).await?))
}

async fn remove(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    group_admin::delete(&st, &admin.name, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
