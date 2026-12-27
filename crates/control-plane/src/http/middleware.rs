use super::error::ApiError;
use crate::{
    app::SharedState,
    auth::{self, jwt, Admin},
};
use axum::{
    extract::{Request, State},
    http::{header, Method},
    middleware::Next,
    response::{IntoResponse, Response},
};

fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Requires a valid admin session cookie and, for mutating methods, the CSRF header.
pub async fn require_admin(
    State(st): State<SharedState>,
    mut req: Request,
    next: Next,
) -> Response {
    let token = req
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|c| auth::cookie_value(c, auth::COOKIE_NAME));
    let claims = token
        .and_then(|t| jwt::verify(st.cfg.jwt_secret.as_bytes(), t, now_unix()))
        .filter(|c| c.sub == st.cfg.admin_user);
    let Some(claims) = claims else {
        return ApiError::unauthorized("login required").into_response();
    };

    let safe_method = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe_method && !req.headers().contains_key(auth::CSRF_HEADER) {
        return ApiError::forbidden("missing X-Requested-With header").into_response();
    }
    req.extensions_mut().insert(Admin { name: claims.sub });
    next.run(req).await
}
