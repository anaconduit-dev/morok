//! `GET/PATCH /api/v1/settings` - panel-wide settings stored in the database.

use crate::{
    app::SharedState,
    auth::Admin,
    http::error::ApiResult,
    service::panel_settings::{self, SettingsPatch, SettingsView},
};
use axum::{extract::State, routing::get, Extension, Json, Router};

pub fn routes() -> Router<SharedState> {
    Router::new().route("/settings", get(show).patch(change))
}

async fn show(State(st): State<SharedState>) -> ApiResult<SettingsView> {
    Ok(Json(panel_settings::get(&st).await?))
}

async fn change(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Json(patch): Json<SettingsPatch>,
) -> ApiResult<SettingsView> {
    Ok(Json(panel_settings::update(&st, &admin.name, patch).await?))
}
