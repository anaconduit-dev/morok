//! Watchdog for the xray-core child process.
//!
//! One task owns the `Child`. Commands (start/restart/stop) arrive over a channel; an unexpected
//! exit is restarted with exponential backoff (1s .. 30s, reset after 60s of uptime).
//! Each time the local API port starts accepting connections a "ready" counter is bumped, which
//! triggers restoring users from SQLite.

use super::paths::XrayPaths;
use anyhow::{anyhow, bail, Result};
use std::{process::Stdio, sync::Arc, time::Duration};
use tokio::{
    net::TcpStream,
    process::{Child, Command},
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
    time::{sleep, sleep_until, Instant},
};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const STABLE_AFTER: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default)]
pub struct XrayState {
    pub running: bool,
    pub pid: Option<u32>,
    pub restarts: u32,
    pub last_exit: Option<String>,
}

enum Cmd {
    Start(oneshot::Sender<Result<(), String>>),
    Restart(oneshot::Sender<Result<(), String>>),
    Stop(oneshot::Sender<()>),
}

/// Cheap, cloneable handle to the supervisor task.
#[derive(Clone)]
pub struct XrayManager {
    cmd_tx: mpsc::Sender<Cmd>,
    state: watch::Receiver<XrayState>,
    ready: watch::Receiver<u64>,
    api_addr: Arc<str>,
}

/// Starts the supervisor task. It kills Xray and exits when `token` is cancelled.
pub fn spawn(
    paths: XrayPaths,
    api_addr: String,
    token: CancellationToken,
) -> (XrayManager, JoinHandle<()>) {
    let (cmd_tx, cmd_rx) = mpsc::channel(8);
    let (state_tx, state_rx) = watch::channel(XrayState::default());
    let (ready_tx, ready_rx) = watch::channel(0u64);
    let api_addr: Arc<str> = Arc::from(api_addr);

    let sup = Supervisor {
        paths,
        api_addr: api_addr.clone(),
        state_tx,
        ready_tx: Arc::new(ready_tx),
        state: XrayState::default(),
        child: None,
        desired: false,
        backoff: MIN_BACKOFF,
        started_at: None,
        respawn_at: None,
        ready_task: None,
    };
    let handle = tokio::spawn(sup.run(cmd_rx, token));
    (
        XrayManager {
            cmd_tx,
            state: state_rx,
            ready: ready_rx,
            api_addr,
        },
        handle,
    )
}

impl XrayManager {
    pub fn state(&self) -> XrayState {
        self.state.borrow().clone()
    }

    pub fn is_running(&self) -> bool {
        self.state.borrow().running
    }

    /// Fires every time Xray's API becomes reachable after a (re)start.
    pub fn subscribe_ready(&self) -> watch::Receiver<u64> {
        self.ready.clone()
    }

    pub async fn start(&self) -> Result<()> {
        let (tx, rx) = oneshot::channel();
        self.send(Cmd::Start(tx)).await?;
        rx.await
            .map_err(|_| anyhow!("xray supervisor stopped"))?
            .map_err(|e| anyhow!(e))
    }

    pub async fn restart(&self) -> Result<()> {
        let (tx, rx) = oneshot::channel();
        self.send(Cmd::Restart(tx)).await?;
        rx.await
            .map_err(|_| anyhow!("xray supervisor stopped"))?
            .map_err(|e| anyhow!(e))
    }

    pub async fn stop(&self) -> Result<()> {
        let (tx, rx) = oneshot::channel();
        self.send(Cmd::Stop(tx)).await?;
        rx.await.map_err(|_| anyhow!("xray supervisor stopped"))
    }

    /// Waits until the process is up and its API port accepts connections.
    pub async fn wait_ready(&self, timeout: Duration) -> Result<()> {
        let deadline = Instant::now() + timeout;
        loop {
            let st = self.state();
            if !st.running {
                bail!(
                    "xray is not running (last exit: {})",
                    st.last_exit.unwrap_or_default()
                );
            }
            if TcpStream::connect(&*self.api_addr).await.is_ok() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                bail!(
                    "xray API {} not reachable within {:?}",
                    self.api_addr,
                    timeout
                );
            }
            sleep(Duration::from_millis(200)).await;
        }
    }

    async fn send(&self, cmd: Cmd) -> Result<()> {
        self.cmd_tx
            .send(cmd)
            .await
            .map_err(|_| anyhow!("xray supervisor stopped"))
    }
}

struct Supervisor {
    paths: XrayPaths,
    api_addr: Arc<str>,
    state_tx: watch::Sender<XrayState>,
    ready_tx: Arc<watch::Sender<u64>>,
    state: XrayState,
    child: Option<Child>,
    desired: bool,
    backoff: Duration,
    started_at: Option<Instant>,
    respawn_at: Option<Instant>,
    ready_task: Option<JoinHandle<()>>,
}

async fn wait_child(child: &mut Option<Child>) -> std::io::Result<std::process::ExitStatus> {
    match child {
        Some(c) => c.wait().await,
        None => std::future::pending().await,
    }
}

async fn sleep_until_opt(at: Option<Instant>) {
    match at {
        Some(t) => sleep_until(t).await,
        None => std::future::pending().await,
    }
}

async fn wait_tcp(addr: &str, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if TcpStream::connect(addr).await.is_ok() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(200)).await;
    }
}

impl Supervisor {
    async fn run(mut self, mut rx: mpsc::Receiver<Cmd>, token: CancellationToken) {
        loop {
            tokio::select! {
                _ = token.cancelled() => {
                    self.desired = false;
                    self.kill_child().await;
                    return;
                }
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd).await,
                    None => {
                        self.kill_child().await;
                        return;
                    }
                },
                status = wait_child(&mut self.child) => self.on_exit(status),
                _ = sleep_until_opt(self.respawn_at) => self.respawn(),
            }
        }
    }

    async fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Start(reply) => {
                self.desired = true;
                let res = if self.child.is_some() {
                    Ok(())
                } else {
                    self.spawn_child()
                };
                let _ = reply.send(res);
            }
            Cmd::Restart(reply) => {
                self.desired = true;
                self.kill_child().await;
                self.backoff = MIN_BACKOFF;
                self.respawn_at = None;
                let _ = reply.send(self.spawn_child());
            }
            Cmd::Stop(reply) => {
                self.desired = false;
                self.kill_child().await;
                let _ = reply.send(());
            }
        }
    }

    fn publish(&self) {
        self.state_tx.send_replace(self.state.clone());
    }

    fn spawn_child(&mut self) -> Result<(), String> {
        let bin = self.paths.current_binary();
        if !bin.exists() {
            return Err(format!("xray binary {} is not installed", bin.display()));
        }
        let config = self.paths.config_path();
        if !config.exists() {
            return Err(format!("xray config {} does not exist", config.display()));
        }
        let child = Command::new(&bin)
            .arg("run")
            .arg("-c")
            .arg(&config)
            .env("XRAY_LOCATION_ASSET", &self.paths.bin_dir)
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("spawn {}: {e}", bin.display()))?;

        self.state.pid = child.id();
        self.state.running = true;
        self.publish();
        info!(pid = ?self.state.pid, "xray started");
        self.child = Some(child);
        self.started_at = Some(Instant::now());

        if let Some(task) = self.ready_task.take() {
            task.abort();
        }
        let addr = self.api_addr.clone();
        let ready_tx = self.ready_tx.clone();
        self.ready_task = Some(tokio::spawn(async move {
            if wait_tcp(&addr, Duration::from_secs(60)).await {
                ready_tx.send_modify(|generation| *generation += 1);
            }
        }));
        Ok(())
    }

    fn on_exit(&mut self, status: std::io::Result<std::process::ExitStatus>) {
        self.child = None;
        if let Some(task) = self.ready_task.take() {
            task.abort();
        }
        let desc = match status {
            Ok(s) => s.to_string(),
            Err(e) => format!("wait error: {e}"),
        };
        warn!(exit = %desc, restarts = self.state.restarts + 1, "xray exited");
        self.state.running = false;
        self.state.pid = None;
        self.state.restarts += 1;
        self.state.last_exit = Some(desc);
        self.publish();

        if self.desired {
            if self.started_at.is_some_and(|t| t.elapsed() > STABLE_AFTER) {
                self.backoff = MIN_BACKOFF;
            }
            self.schedule_respawn();
        }
    }

    fn schedule_respawn(&mut self) {
        self.respawn_at = Some(Instant::now() + self.backoff);
        self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
    }

    fn respawn(&mut self) {
        self.respawn_at = None;
        if !self.desired {
            return;
        }
        if let Err(e) = self.spawn_child() {
            warn!("xray respawn failed: {e}");
            self.state.last_exit = Some(e);
            self.publish();
            self.schedule_respawn();
        }
    }

    async fn kill_child(&mut self) {
        self.respawn_at = None;
        if let Some(task) = self.ready_task.take() {
            task.abort();
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
            info!("xray stopped");
        }
        self.state.running = false;
        self.state.pid = None;
        self.publish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("xna-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fake_xray(script: &str) -> (XrayPaths, std::path::PathBuf) {
        let root = temp_dir("sup");
        let bin_dir = root.join("bin");
        let cfg_dir = root.join("cfg");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::create_dir_all(&cfg_dir).unwrap();
        let bin = bin_dir.join("xray-fake");
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("xray-fake", bin_dir.join("current")).unwrap();
        std::fs::write(cfg_dir.join("config.json"), "{}").unwrap();
        (XrayPaths::new(bin_dir, cfg_dir), root)
    }

    #[tokio::test]
    async fn start_and_stop() {
        let (paths, root) = fake_xray("#!/bin/sh\nexec sleep 30\n");
        let token = CancellationToken::new();
        let (mgr, handle) = spawn(paths, "127.0.0.1:1".into(), token.clone());

        mgr.start().await.unwrap();
        assert!(mgr.is_running());
        mgr.stop().await.unwrap();
        assert!(!mgr.is_running());

        token.cancel();
        handle.await.unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn crashed_process_is_restarted() {
        let (paths, root) = fake_xray("#!/bin/sh\nexit 1\n");
        let token = CancellationToken::new();
        let (mgr, handle) = spawn(paths, "127.0.0.1:1".into(), token.clone());

        mgr.start().await.unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while mgr.state().restarts < 2 && Instant::now() < deadline {
            sleep(Duration::from_millis(100)).await;
        }
        assert!(mgr.state().restarts >= 2, "watchdog did not restart xray");

        token.cancel();
        handle.await.unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn start_fails_without_binary() {
        let root = temp_dir("nobin");
        let paths = XrayPaths::new(root.join("bin"), root.join("cfg"));
        let token = CancellationToken::new();
        let (mgr, handle) = spawn(paths, "127.0.0.1:1".into(), token.clone());
        assert!(mgr.start().await.is_err());
        token.cancel();
        handle.await.unwrap();
        let _ = std::fs::remove_dir_all(root);
    }
}
