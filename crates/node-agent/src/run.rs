//! `xray-node-agent run`: wires everything together and handles graceful shutdown.

use crate::{
    apply,
    config::AgentConfig,
    context::{now_unix, AgentContext},
    control,
    health::Health,
    identity::{Credentials, Identity},
    storage::Store,
    traffic,
    xray::{binary, supervisor, XrayApi, XrayPaths},
};
use anyhow::Result;
use std::{
    sync::{Arc, RwLock},
    time::Duration,
};
use tokio::sync::{Mutex, Notify};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

const SHUTDOWN_GRACE: Duration = Duration::from_secs(20);

pub async fn run(cfg: AgentConfig) -> Result<()> {
    cfg.ensure_dirs()?;
    let identity = Identity::load(&cfg)?;
    let creds = Credentials::load(&cfg)?;
    let store = Store::open(&cfg.sqlite_path()).await?;
    info!(node_id = %identity.node_id, endpoints = ?identity.endpoints, "agent starting");

    let xray_paths = XrayPaths::new(cfg.xray_bin_dir.clone(), cfg.xray_config_dir());
    // Xray gets its own token: it must outlive the collector's final flush.
    let xray_token = CancellationToken::new();
    let (xray, supervisor_task) = supervisor::spawn(
        xray_paths.clone(),
        cfg.xray_api_addr.clone(),
        xray_token.clone(),
    );
    let api = XrayApi::new(&cfg.xray_api_addr)?;

    let version = match binary::binary_version(&xray_paths.current_binary()).await {
        Ok(v) => v,
        Err(e) => {
            warn!("xray version unknown: {e:#}");
            String::new()
        }
    };

    let ctx = Arc::new(AgentContext {
        cfg,
        identity,
        creds,
        store,
        xray,
        xray_paths,
        api,
        health: Health::default(),
        apply_lock: Mutex::new(()),
        traffic_notify: Notify::new(),
        shutdown: CancellationToken::new(),
        xray_version: RwLock::new(version),
        started_at_unix: now_unix(),
    });

    if ctx.xray_paths.config_path().exists() && ctx.xray_paths.current_binary().exists() {
        if let Err(e) = ctx.xray.start().await {
            error!("cannot start xray: {e:#}");
            ctx.health.set_error(format!("xray start: {e:#}"));
        }
    } else {
        warn!("xray not started yet: waiting for UpdateXrayCore / ApplyBaseConfig from the panel");
        ctx.health.set_error("xray not installed or not configured");
    }

    let restorer = tokio::spawn(apply::users::run_restorer(ctx.clone()));
    let collector = tokio::spawn(traffic::collector::run(ctx.clone()));
    let control = tokio::spawn(control::run_control_loop(ctx.clone()));

    wait_for_signal().await;
    info!("shutdown requested");
    ctx.shutdown.cancel();

    // Close the stream, do the final traffic collection (needs Xray alive), then stop Xray.
    let drained = tokio::time::timeout(SHUTDOWN_GRACE, async {
        let _ = control.await;
        let _ = collector.await;
        let _ = restorer.await;
    })
    .await;
    if drained.is_err() {
        warn!("background tasks did not stop within {:?}", SHUTDOWN_GRACE);
    }

    xray_token.cancel();
    let _ = supervisor_task.await;
    ctx.store.close().await;
    info!("agent stopped");
    Ok(())
}

async fn wait_for_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate()).expect("install SIGTERM handler");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}
