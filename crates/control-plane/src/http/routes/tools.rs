//! Generators behind the "generate" buttons of the admin UI.

use crate::{
    app::SharedState,
    crypto::keygen,
    http::error::{ApiError, ApiResult},
};
use axum::{extract::Query, routing::get, Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub fn routes() -> Router<SharedState> {
    Router::new()
        .route("/tools/reality-keys", get(reality_keys))
        .route("/tools/uuid", get(uuid))
        .route("/tools/short-id", get(short_id))
        .route("/tools/password", get(password))
}

/// x25519 key pair (base64url, as `xray x25519` prints it) and one shortId.
async fn reality_keys() -> ApiResult<Value> {
    let pair = keygen::x25519_keypair()?;
    Ok(Json(json!({
        "private_key": pair.private_key,
        "public_key": pair.public_key,
        "short_id": keygen::short_id(8)?,
    })))
}

async fn uuid() -> ApiResult<Value> {
    Ok(Json(json!({ "uuid": Uuid::new_v4() })))
}

#[derive(Deserialize)]
struct Bytes {
    bytes: Option<usize>,
}

async fn short_id(Query(q): Query<Bytes>) -> ApiResult<Value> {
    let n = q.bytes.unwrap_or(8);
    let id = keygen::short_id(n).map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(json!({ "short_id": id })))
}

async fn password(Query(q): Query<Bytes>) -> ApiResult<Value> {
    let n = q.bytes.unwrap_or(18).clamp(16, 64);
    Ok(Json(json!({ "password": keygen::password(n)? })))
}
