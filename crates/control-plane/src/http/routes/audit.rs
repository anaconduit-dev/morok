use super::Page;
use crate::{
    app::SharedState,
    http::error::ApiResult,
    repo::views_admin::{self, AuditRow},
};
use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;

pub fn routes() -> Router<SharedState> {
    Router::new().route("/audit", get(list))
}

#[derive(Deserialize)]
struct AuditQuery {
    entity_type: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list(
    State(st): State<SharedState>,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Vec<AuditRow>> {
    let (limit, offset) = Page {
        limit: q.limit,
        offset: q.offset,
    }
    .resolve(100);
    Ok(Json(
        views_admin::list_audit(&st.pool, q.entity_type.as_deref(), limit, offset).await?,
    ))
}
