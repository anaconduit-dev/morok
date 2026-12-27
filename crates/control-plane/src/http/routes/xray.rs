//! `GET /api/v1/xray/releases` - Xray-core versions available on GitHub (cached server side).

use crate::{app::SharedState, http::error::ApiResult, service::xray_releases::Catalogue};
use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;

pub fn routes() -> Router<SharedState> {
    Router::new().route("/xray/releases", get(list))
}

#[derive(Deserialize)]
struct ListQuery {
    /// Ask GitHub again instead of serving the cache (ignored if the cache is younger than 30 s).
    #[serde(default)]
    refresh: bool,
}

async fn list(State(st): State<SharedState>, Query(q): Query<ListQuery>) -> ApiResult<Catalogue> {
    Ok(Json(st.xray_releases.catalogue(q.refresh).await?))
}
