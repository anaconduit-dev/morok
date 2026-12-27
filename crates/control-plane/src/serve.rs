use crate::{
    app::AppState,
    cli::CreateNodeArgs,
    config::Config,
    crypto::secretbox::SecretBox,
    db, grpc, http,
    pki::PkiManager,
    service::{expiry, maintenance, node_lifecycle},
};
use anyhow::Result;
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

const SHUTDOWN_GRACE: Duration = Duration::from_secs(25);

pub async fn serve(cfg: Config) -> Result<()> {
    let pool = db::connect(&cfg.database_url).await?;
    db::migrate(&pool).await?;
    let secrets = Arc::new(SecretBox::new(&cfg.master_key)?);
    let pki = Arc::new(PkiManager::load_or_create(&pool, secrets.clone()).await?);
    let identity = pki
        .ensure_server_cert(&cfg.public_grpc_host, &cfg.public_grpc_ips)
        .await?;
    let state = AppState::new(cfg, pool, secrets, pki);

    let shutdown = CancellationToken::new();
    let maintenance_task = tokio::spawn(maintenance::run(state.clone(), shutdown.clone()));
    let expiry_task = tokio::spawn(expiry::run(state.clone(), shutdown.clone()));
    let mut grpc_task = tokio::spawn(grpc::serve(
        state.clone(),
        identity,
        shutdown.clone().cancelled_owned(),
    ));
    let mut http_task = tokio::spawn(http::serve(
        state.clone(),
        shutdown.clone().cancelled_owned(),
    ));

    tokio::select! {
        // A server ended on its own (bind error, TLS error): surface it.
        res = &mut grpc_task => {
            shutdown.cancel();
            res??;
            return Ok(());
        }
        res = &mut http_task => {
            shutdown.cancel();
            res??;
            return Ok(());
        }
        _ = wait_for_signal() => {}
    }

    info!("shutdown requested: closing agent streams");
    shutdown.cancel();
    // Long-lived streams would block tonic's graceful shutdown forever, so close them first.
    state.hub.disconnect_all();
    let (grpc_res, http_res) = tokio::join!(
        tokio::time::timeout(SHUTDOWN_GRACE, grpc_task),
        tokio::time::timeout(SHUTDOWN_GRACE, http_task)
    );
    match grpc_res {
        Ok(res) => res??,
        Err(_) => warn!("gRPC server did not stop within {SHUTDOWN_GRACE:?}"),
    }
    match http_res {
        Ok(res) => res??,
        Err(_) => warn!("HTTP server did not stop within {SHUTDOWN_GRACE:?}"),
    }
    let _ = maintenance_task.await;
    let _ = expiry_task.await;
    state.pool.close().await;
    info!("control plane stopped");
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

/// `create-node`: bootstrap helper until the REST API exists (stage 4).
pub async fn create_node(cfg: Config, args: CreateNodeArgs) -> Result<()> {
    let pool = db::connect(&cfg.database_url).await?;
    db::migrate(&pool).await?;
    let secrets = Arc::new(SecretBox::new(&cfg.master_key)?);
    let pki = PkiManager::load_or_create(&pool, secrets).await?;

    let node_id =
        node_lifecycle::create_node(&pool, "cli", &args.name, args.traffic_multiplier).await?;
    let token =
        node_lifecycle::new_enrollment_token(&pool, "cli", node_id, cfg.enrollment_ttl_minutes)
            .await?;
    if let Some(path) = &args.ca_out {
        std::fs::write(path, pki.ca_cert_pem())?;
        println!("Root CA written to {}", path.display());
    }
    println!("node_id: {node_id}");
    println!(
        "enrollment token (valid {} min, single use): {token}",
        cfg.enrollment_ttl_minutes
    );
    println!(
        "\nOn the node:\n  xray-node-agent enroll --token {token} --endpoint {} --ca-cert-file <panel-ca.crt>",
        cfg.control_endpoints().join(",")
    );
    Ok(())
}
