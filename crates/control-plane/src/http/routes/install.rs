//! Public installer endpoint: `curl -fsSL https://panel/install/<token> | sudo bash`.
//! The token must be valid (unused, unexpired); anything else is a 404.

use crate::{
    app::SharedState,
    auth,
    http::error::ApiError,
    repo,
    service::install_script::{self, ScriptParams},
};
use axum::{
    extract::{ConnectInfo, Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use std::{net::SocketAddr, time::Instant};
use xray_common::hashing::sha256_hex;

pub async fn script(
    State(st): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Result<Response, ApiError> {
    let ip = auth::client_ip(&headers, peer.ip(), st.cfg.trust_proxy_headers).to_string();
    st.install_limiter
        .check(&ip, Instant::now())
        .map_err(ApiError::too_many)?;

    let Some(agent_url) = st.cfg.agent_download_url.as_deref() else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "not_configured",
            "AGENT_DOWNLOAD_URL is not configured on the panel",
        ));
    };
    if !install_script::is_valid_token_shape(&token) {
        return Err(ApiError::not_found("installer"));
    }
    let expires_at = repo::nodes::peek_valid_token(&st.pool, &sha256_hex(token.as_bytes()))
        .await?
        .ok_or_else(|| ApiError::not_found("installer"))?;

    let body = install_script::render(&ScriptParams {
        token: &token,
        endpoints: &st.cfg.control_endpoints(),
        ca_pem: st.pki.ca_cert_pem(),
        agent_url,
        agent_sha256: st.cfg.agent_sha256.as_deref(),
        expires_at,
    });
    Ok((
        [
            (header::CONTENT_TYPE, "text/x-shellscript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response())
}
