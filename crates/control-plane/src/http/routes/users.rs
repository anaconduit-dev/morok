use super::Page;
use crate::{
    app::SharedState,
    auth::Admin,
    http::error::{ApiError, ApiResult},
    repo::views_admin::{UserFilter, UserView},
    service::user_admin::{self, BulkRequest, BulkResult, UserPatch, UserSpec},
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/bulk", post(bulk))
        .route("/users/{id}", get(get_one).patch(patch).delete(remove))
        .route("/users/{id}/reset-traffic", post(reset_traffic))
        .route("/users/{id}/enable", post(enable))
        .route("/users/{id}/disable", post(disable))
        .route("/users/{id}/extend", post(extend))
        .route("/users/{id}/rotate-credentials", post(rotate_credentials))
        .route("/users/{id}/rotate-sub-token", post(rotate_sub_token))
}

#[derive(Deserialize)]
struct ListQuery {
    /// Matches username (substring), vless UUID, Telegram ID or Xray email.
    search: Option<String>,
    status: Option<String>,
    group_id: Option<Uuid>,
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Serialize)]
struct UserList {
    items: Vec<UserView>,
    total: i64,
}

async fn list(State(st): State<SharedState>, Query(q): Query<ListQuery>) -> ApiResult<UserList> {
    if let Some(s) = &q.status {
        if !matches!(
            s.as_str(),
            "active" | "disabled" | "expired" | "traffic_exceeded"
        ) {
            return Err(ApiError::bad_request(
                "status must be active, disabled, expired or traffic_exceeded",
            ));
        }
    }
    let (limit, offset) = Page {
        limit: q.limit,
        offset: q.offset,
    }
    .resolve(50);
    let filter = UserFilter {
        search: q.search.filter(|s| !s.trim().is_empty()),
        status: q.status,
        group_id: q.group_id,
    };
    let (items, total) = user_admin::list(&st, &filter, limit, offset).await?;
    Ok(Json(UserList { items, total }))
}

async fn create(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Json(spec): Json<UserSpec>,
) -> Result<(StatusCode, Json<UserView>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(user_admin::create(&st, &admin.name, spec).await?),
    ))
}

async fn get_one(State(st): State<SharedState>, Path(id): Path<Uuid>) -> ApiResult<UserView> {
    Ok(Json(user_admin::get(&st, id).await?))
}

async fn patch(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
    Json(body): Json<UserPatch>,
) -> ApiResult<UserView> {
    Ok(Json(user_admin::update(&st, &admin.name, id, body).await?))
}

async fn remove(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    user_admin::delete(&st, &admin.name, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reset_traffic(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> ApiResult<UserView> {
    Ok(Json(user_admin::reset_traffic(&st, &admin.name, id).await?))
}

async fn enable(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> ApiResult<UserView> {
    Ok(Json(
        user_admin::set_enabled(&st, &admin.name, id, true).await?,
    ))
}

async fn disable(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> ApiResult<UserView> {
    Ok(Json(
        user_admin::set_enabled(&st, &admin.name, id, false).await?,
    ))
}

#[derive(Deserialize)]
struct ExtendBody {
    days: i64,
}

async fn extend(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
    Json(body): Json<ExtendBody>,
) -> ApiResult<UserView> {
    Ok(Json(
        user_admin::extend(&st, &admin.name, id, body.days).await?,
    ))
}

async fn rotate_credentials(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> ApiResult<UserView> {
    Ok(Json(
        user_admin::rotate_credentials(&st, &admin.name, id).await?,
    ))
}

async fn rotate_sub_token(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> ApiResult<UserView> {
    Ok(Json(
        user_admin::rotate_sub_token(&st, &admin.name, id).await?,
    ))
}

async fn bulk(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Json(body): Json<BulkRequest>,
) -> ApiResult<BulkResult> {
    Ok(Json(user_admin::bulk(&st, &admin.name, body).await?))
}
