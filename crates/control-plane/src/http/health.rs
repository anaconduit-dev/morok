use super::error::ApiError;
use crate::app::SharedState;
use axum::{extract::State, Json};
use serde_json::{json, Value};

/// Liveness: the process is up and serving HTTP.
pub async fn healthz() -> &'static str {
    "ok"
}

/// Readiness: the database answers and the PKI is loaded.
pub async fn readyz(State(st): State<SharedState>) -> Result<Json<Value>, ApiError> {
    sqlx::query("SELECT 1")
        .execute(&st.pool)
        .await
        .map_err(|e| {
            tracing::warn!("readiness check failed: {e}");
            ApiError::new(
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "not_ready",
                "database unavailable",
            )
        })?;
    if st.pki.ca_cert_pem().is_empty() {
        return Err(ApiError::new(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "not_ready",
            "PKI not loaded",
        ));
    }
    Ok(Json(
        json!({ "status": "ready", "nodes_online": st.hub.online_ids().len() }),
    ))
}
