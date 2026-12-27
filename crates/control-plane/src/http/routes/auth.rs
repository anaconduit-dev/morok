use crate::{
    app::SharedState,
    auth::{self, hmac::ct_eq, jwt, password, Admin},
    http::error::{ApiError, ApiResult},
    repo,
};
use axum::{
    extract::{ConnectInfo, State},
    http::{header, HeaderMap},
    response::IntoResponse,
    Extension, Json,
};
use serde::Deserialize;
use serde_json::json;
use std::{net::SocketAddr, time::Instant};
use tracing::warn;

#[derive(Deserialize)]
pub struct LoginBody {
    username: String,
    password: String,
}

pub async fn login(
    State(st): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> Result<impl IntoResponse, ApiError> {
    let ip = auth::client_ip(&headers, peer.ip(), st.cfg.trust_proxy_headers).to_string();
    st.login_limiter
        .check(&ip, Instant::now())
        .map_err(ApiError::too_many)?;

    // Always run the (slow) password check so timing does not reveal whether the user exists.
    let hash = st.cfg.admin_password_hash.clone();
    let candidate = body.password.clone();
    let password_ok =
        tokio::task::spawn_blocking(move || password::verify_password(&candidate, &hash))
            .await
            .map_err(ApiError::internal)?;
    let user_ok = ct_eq(body.username.as_bytes(), st.cfg.admin_user.as_bytes());
    if !(password_ok && user_ok) {
        warn!(%ip, "failed admin login");
        return Err(ApiError::unauthorized("invalid credentials"));
    }

    st.login_limiter.reset(&ip);
    let token = jwt::issue(
        st.cfg.jwt_secret.as_bytes(),
        &st.cfg.admin_user,
        auth::SESSION_TTL_SECS,
        chrono::Utc::now().timestamp(),
    );
    repo::audit::record(
        &st.pool,
        &st.cfg.admin_user,
        "admin.login",
        "admin",
        &st.cfg.admin_user,
        json!({ "ip": ip }),
    )
    .await;
    Ok((
        [(
            header::SET_COOKIE,
            auth::session_cookie(&token, st.cfg.cookie_secure()),
        )],
        Json(json!({ "username": st.cfg.admin_user })),
    ))
}

pub async fn logout(State(st): State<SharedState>) -> impl IntoResponse {
    (
        [(
            header::SET_COOKIE,
            auth::clear_cookie(st.cfg.cookie_secure()),
        )],
        Json(json!({ "ok": true })),
    )
}

pub async fn me(Extension(admin): Extension<Admin>) -> ApiResult<serde_json::Value> {
    Ok(Json(json!({ "username": admin.name })))
}
