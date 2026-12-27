use crate::{
    app::SharedState,
    http::error::ApiResult,
    service::stats::{self, DailyPoint, Overview},
};
use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/stats/overview", get(overview))
        .route("/stats/traffic-daily", get(traffic_daily))
}

async fn overview(State(st): State<SharedState>) -> ApiResult<Overview> {
    Ok(Json(stats::overview(&st).await?))
}

#[derive(Deserialize)]
struct DailyQuery {
    days: Option<i64>,
}

async fn traffic_daily(
    State(st): State<SharedState>,
    Query(q): Query<DailyQuery>,
) -> ApiResult<Vec<DailyPoint>> {
    Ok(Json(stats::daily(&st, q.days.unwrap_or(30)).await?))
}
