//! Public subscription endpoint `/<path>/{sub_token}`; `<path>` is a panel setting (default `s`) and
//! previous paths stay valid, see `service::panel_settings`.

use crate::{
    app::SharedState,
    auth,
    http::static_files,
    repo,
    service::panel_settings::{self, PanelSettings},
    subscription::{
        detect,
        response::{self, RenderInput},
    },
};
use axum::{
    extract::{ConnectInfo, State},
    http::{
        header::{
            ACCEPT, CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY,
            RETRY_AFTER, USER_AGENT, X_CONTENT_TYPE_OPTIONS,
        },
        HeaderMap, HeaderValue, Method, StatusCode, Uri,
    },
    response::{IntoResponse, Response},
};
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};
use tracing::error;
use uuid::Uuid;
use xray_common::types::ClientFormat;

fn token_shape_ok(token: &str) -> bool {
    (16..=64).contains(&token.len())
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn limited(retry: Duration) -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(RETRY_AFTER, retry.as_secs().max(1).to_string())],
        "too many requests",
    )
        .into_response()
}

fn plain(status: StatusCode, text: &'static str) -> Response {
    (status, [(CACHE_CONTROL, "no-store")], text).into_response()
}

fn header_str(headers: &HeaderMap, name: axum::http::HeaderName) -> &str {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
}

fn log_later(
    st: &SharedState,
    user_id: Option<Uuid>,
    token: &str,
    ip: &str,
    ua: &str,
    format: Option<ClientFormat>,
    status: StatusCode,
) {
    let pool = st.pool.clone();
    // Never log (part of) a token that is not syntactically one: it could be arbitrary input.
    let prefix: String = if token_shape_ok(token) {
        token.chars().take(6).collect()
    } else {
        String::new()
    };
    let (ip, ua) = (ip.to_owned(), ua.to_owned());
    tokio::spawn(async move {
        let fmt = format.map(|f| f.as_str());
        repo::subscription::log_access(
            &pool,
            user_id,
            &prefix,
            &ip,
            &ua,
            fmt,
            i32::from(status.as_u16()),
        )
        .await;
    });
}

/// Router fallback. Subscription links live under an admin-configurable path, so they cannot be a
/// fixed route: requests for `/<path>/<token>` (current or previous path) are answered here, the
/// rest goes to the admin SPA.
pub async fn fallback(
    State(st): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if method == Method::GET || method == Method::HEAD {
        let settings = st.panel_settings.get(&st.pool).await.unwrap_or_else(|e| {
            error!("cannot load panel settings, using the defaults: {e:#}");
            PanelSettings::default()
        });
        if let Some(token) = panel_settings::match_sub_request(uri.path(), &settings) {
            return serve_token(&st, peer, &headers, token, &settings).await;
        }
    }
    if st.cfg.admin_path.is_some() {
        // Hidden mode: this is neither the admin UI nor a subscription link.
        return decoy();
    }
    static_files::serve(State(st), method, headers, uri).await
}

/// Status the panel answers for every URL it does not serve in hidden mode. nginx turns it into the
/// decoy site (`proxy_intercept_errors on; error_page 599 = @decoy;`); it is deliberately not a real
/// HTTP status so it cannot be confused with a genuine error of the panel.
pub const DECOY_STATUS: u16 = 599;

fn decoy() -> Response {
    let status = StatusCode::from_u16(DECOY_STATUS).unwrap_or(StatusCode::NOT_FOUND);
    (status, [("x-morok-decoy", "1")]).into_response()
}

async fn serve_token(
    st: &SharedState,
    peer: SocketAddr,
    headers: &HeaderMap,
    token: &str,
    panel: &PanelSettings,
) -> Response {
    let now = Instant::now();
    let ip = auth::client_ip(headers, peer.ip(), st.cfg.trust_proxy_headers).to_string();
    // Brute-force guard: an address that keeps asking for unknown tokens is shut out entirely.
    if let Some(retry) = st.sub_fail_limiter.is_limited(&ip, now) {
        return limited(retry);
    }
    if let Err(retry) = st.sub_limiter.check(&ip, now) {
        return limited(retry);
    }
    let ua: String = header_str(headers, USER_AGENT).chars().take(300).collect();
    let accept = header_str(headers, ACCEPT);

    let miss = |st: &SharedState| {
        let _ = st.sub_fail_limiter.check(&ip, Instant::now());
        log_later(st, None, token, &ip, &ua, None, StatusCode::NOT_FOUND);
        plain(StatusCode::NOT_FOUND, "not found")
    };
    if !token_shape_ok(token) {
        return miss(st);
    }
    let user = match repo::subscription::find_user_by_token(&st.pool, token).await {
        Ok(Some(u)) => u,
        Ok(None) => return miss(st),
        Err(e) => {
            error!("subscription lookup failed: {e:#}");
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
        }
    };

    let loaded = async {
        let settings = repo::subscription::load_settings(&st.pool).await?;
        let rules = repo::subscription::load_ua_rules(&st.pool).await?;
        let proxies = repo::subscription::load_proxies(&st.pool, &st.secrets, &user).await?;
        anyhow::Ok((settings, rules, proxies))
    }
    .await;
    let (settings, rules, proxies) = match loaded {
        Ok(v) => v,
        Err(e) => {
            error!(user = %user.id, "cannot load subscription data: {e:#}");
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
        }
    };

    let rule = detect::first_matching(&rules, &ua);
    let format = rule.map_or_else(|| detect::detect_format(&ua, accept), |r| r.format);
    // The page and the headers advertise the current path, even when the request used an old one.
    let sub_url = format!(
        "{}/{}/{}",
        st.cfg.sub_base_url.trim_end_matches('/'),
        panel.sub_path,
        user.token
    );
    let rendered = response::render(&RenderInput {
        user: &user,
        proxies: &proxies,
        settings: &settings,
        rule,
        format,
        sub_url: &sub_url,
        now: chrono::Utc::now(),
    });

    let mut out = HeaderMap::new();
    out.insert(
        CONTENT_TYPE,
        HeaderValue::from_static(rendered.content_type),
    );
    out.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    out.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    out.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    if format == ClientFormat::Html {
        out.insert(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'",
            ),
        );
    }
    for (name, value) in rendered.headers {
        out.insert(name, value);
    }
    log_later(
        st,
        Some(user.id),
        token,
        &ip,
        &ua,
        Some(format),
        StatusCode::OK,
    );
    (StatusCode::OK, out, rendered.body).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_shape() {
        assert!(token_shape_ok(&"a".repeat(32)));
        assert!(token_shape_ok("abcdefghijklmnop"));
        assert!(!token_shape_ok("short"));
        assert!(!token_shape_ok(&"a".repeat(65)));
        assert!(!token_shape_ok("abcdefghijklmno/../"));
        assert!(!token_shape_ok("пароль-пароль-пароль-пароль"));
    }
}
