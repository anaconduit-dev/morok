use crate::{
    auth::ratelimit::RateLimiter,
    config::Config,
    crypto::secretbox::SecretBox,
    hub::NodeHub,
    pki::PkiManager,
    service::{
        config_publish::ConfigPublisher, devices::DeviceTracker, panel_settings::SettingsCache,
        reconcile::Reconciler, user_sync::UserSync, xray_releases::XrayReleases,
    },
};
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};

/// Everything gRPC handlers (and, from stage 4, REST handlers) need.
pub struct AppState {
    pub cfg: Config,
    /// Xray-core release list from GitHub (cached).
    pub xray_releases: XrayReleases,
    /// Settings edited in the admin UI (subscription link path), cached from the database.
    pub panel_settings: SettingsCache,
    pub pool: PgPool,
    pub secrets: Arc<SecretBox>,
    pub pki: Arc<PkiManager>,
    pub hub: Arc<NodeHub>,
    pub publisher: ConfigPublisher,
    pub user_sync: UserSync,
    pub reconciler: Reconciler,
    pub devices: DeviceTracker,
    /// 10 login attempts per 5 minutes per client IP.
    pub login_limiter: RateLimiter,
    /// 30 install-script fetches per minute per client IP.
    pub install_limiter: RateLimiter,
    /// 120 subscription requests per minute per client IP.
    pub sub_limiter: RateLimiter,
    /// After 20 unknown-token requests in 10 minutes an IP is blocked from subscriptions.
    pub sub_fail_limiter: RateLimiter,
}

pub type SharedState = Arc<AppState>;

impl AppState {
    pub fn new(
        cfg: Config,
        pool: PgPool,
        secrets: Arc<SecretBox>,
        pki: Arc<PkiManager>,
    ) -> SharedState {
        let xray_releases =
            XrayReleases::new(cfg.xray_releases_url.clone(), cfg.github_token.clone());
        let hub = Arc::new(NodeHub::new());
        let publisher = ConfigPublisher::new(pool.clone(), secrets.clone(), hub.clone());
        let user_sync = UserSync::new(pool.clone(), secrets.clone(), hub.clone());
        let reconciler = Reconciler::new(
            pool.clone(),
            hub.clone(),
            publisher.clone(),
            user_sync.clone(),
        );
        Arc::new(Self {
            cfg,
            xray_releases,
            panel_settings: SettingsCache::default(),
            pool,
            secrets,
            pki,
            hub,
            publisher,
            user_sync,
            reconciler,
            devices: DeviceTracker::new(),
            login_limiter: RateLimiter::new(10, Duration::from_secs(300)),
            install_limiter: RateLimiter::new(30, Duration::from_secs(60)),
            sub_limiter: RateLimiter::new(120, Duration::from_secs(60)),
            sub_fail_limiter: RateLimiter::new(20, Duration::from_secs(600)),
        })
    }
}
