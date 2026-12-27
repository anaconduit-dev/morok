use crate::{
    app::SharedState,
    auth::Admin,
    http::error::{ApiError, ApiResult},
    service::subscription_admin::{
        self, Preview, RulePatch, RuleSpec, RuleView, SettingsPatch, SettingsView,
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
        .route(
            "/subscription/settings",
            get(get_settings).patch(update_settings),
        )
        .route("/subscription/validate-template", post(validate_template))
        .route("/subscription/preview", get(preview))
        .route("/subscription/ua-rules", get(list_rules).post(create_rule))
        .route(
            "/subscription/ua-rules/{id}",
            get(get_rule).patch(update_rule).delete(delete_rule),
        )
}

async fn get_settings(State(st): State<SharedState>) -> ApiResult<SettingsView> {
    Ok(Json(subscription_admin::get_settings(&st).await?))
}

async fn update_settings(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Json(body): Json<SettingsPatch>,
) -> ApiResult<SettingsView> {
    Ok(Json(
        subscription_admin::update_settings(&st, &admin.name, body).await?,
    ))
}

#[derive(Deserialize)]
struct ValidateBody {
    /// `mihomo` or `singbox`.
    format: String,
    template: String,
}

/// 200 `{"ok":true}` or 422 with the syntax error (used by the editor before saving).
async fn validate_template(Json(body): Json<ValidateBody>) -> ApiResult<Value> {
    subscription_admin::validate_template(&body.format, &body.template)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct PreviewQuery {
    user_id: Uuid,
    format: Option<String>,
    user_agent: Option<String>,
}

async fn preview(
    State(st): State<SharedState>,
    Query(q): Query<PreviewQuery>,
) -> ApiResult<Preview> {
    Ok(Json(
        subscription_admin::preview(&st, q.user_id, q.format.as_deref(), q.user_agent.as_deref())
            .await?,
    ))
}

async fn list_rules(State(st): State<SharedState>) -> ApiResult<Vec<RuleView>> {
    Ok(Json(subscription_admin::list_rules(&st).await?))
}

async fn create_rule(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Json(spec): Json<RuleSpec>,
) -> Result<(StatusCode, Json<RuleView>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(subscription_admin::create_rule(&st, &admin.name, spec).await?),
    ))
}

async fn get_rule(State(st): State<SharedState>, Path(id): Path<Uuid>) -> ApiResult<RuleView> {
    Ok(Json(subscription_admin::get_rule(&st, id).await?))
}

async fn update_rule(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
    Json(body): Json<RulePatch>,
) -> ApiResult<RuleView> {
    Ok(Json(
        subscription_admin::update_rule(&st, &admin.name, id, body).await?,
    ))
}

async fn delete_rule(
    State(st): State<SharedState>,
    Extension(admin): Extension<Admin>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    subscription_admin::delete_rule(&st, &admin.name, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
