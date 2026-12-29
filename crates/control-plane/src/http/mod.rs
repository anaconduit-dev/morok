//! HTTP server: health probes, admin REST API (`/api/v1`), node installer, public subscriptions
//! (`/<path>/{token}`, path set in the panel settings) and the embedded admin SPA. With `ADMIN_PATH` set,
//! the admin side is only reachable under `/<ADMIN_PATH>/`.

pub mod error;
mod health;
mod middleware;
pub mod routes;
mod static_files;

use crate::app::SharedState;
use anyhow::Result;
use axum::{
    middleware::from_fn_with_state,
    routing::{get, post},
    Router,
};
use std::{future::Future, net::SocketAddr};
use tracing::info;

pub fn router(state: SharedState) -> Router {
    let public_api = Router::new().route("/auth/login", post(routes::auth::login));

    let private_api = Router::new()
        .route("/auth/logout", post(routes::auth::logout))
        .route("/auth/me", get(routes::auth::me))
        .merge(routes::nodes::routes())
        .merge(routes::xray::routes())
        .merge(routes::inbounds::routes())
        .merge(routes::outbounds::routes())
        .merge(routes::groups::routes())
        .merge(routes::users::routes())
        .merge(routes::stats::routes())
        .merge(routes::settings::routes())
        .merge(routes::subscription_admin::routes())
        .merge(routes::tools::routes())
        .merge(routes::audit::routes())
        .route_layer(from_fn_with_state(state.clone(), middleware::require_admin));

    // Everything that belongs to the administrator: probes, node installer, REST API, the SPA.
    let admin = Router::new()
        .route("/healthz", get(health::healthz))
        .route("/readyz", get(health::readyz))
        .route("/install/{token}", get(routes::install::script))
        .nest("/api/v1", public_api.merge(private_api));

    // Subscription links live under an admin-configurable path (panel settings), so they are matched
    // in the root fallback.
    let app = match &state.cfg.admin_path {
        // Hidden mode: the admin part lives under the secret prefix (its own fallback serves the SPA);
        // every other request is a subscription link or gets the decoy signal.
        Some(path) => Router::new()
            .nest(&format!("/{path}"), admin.fallback(static_files::serve))
            .fallback(routes::sub::fallback),
        // Plain mode (development): the admin part is at the root, the fallback serves the SPA.
        None => admin.fallback(routes::sub::fallback),
    };
    app.with_state(state)
}

pub async fn serve(
    state: SharedState,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let addr = state.cfg.http_bind;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    info!(%addr, "HTTP server listening");
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await?;
    Ok(())
}
