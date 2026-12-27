use crate::{
    config::AgentConfig,
    health::Health,
    identity::{Credentials, Identity},
    storage::Store,
    xray::{XrayApi, XrayManager, XrayPaths},
};
use std::sync::RwLock;
use tokio::sync::{Mutex, Notify};
use tokio_util::sync::CancellationToken;

/// Shared state of a running agent.
pub struct AgentContext {
    pub cfg: AgentConfig,
    pub identity: Identity,
    pub creds: Credentials,
    pub store: Store,
    pub xray: XrayManager,
    pub xray_paths: XrayPaths,
    pub api: XrayApi,
    pub health: Health,
    /// Serialises everything that mutates Xray or the desired state:
    /// config apply, user deltas, full sync, restore, core update.
    pub apply_lock: Mutex<()>,
    /// Signalled when the collector stored a new traffic batch.
    pub traffic_notify: Notify,
    /// Cancelled on SIGTERM/SIGINT.
    pub shutdown: CancellationToken,
    pub xray_version: RwLock<String>,
    pub started_at_unix: i64,
}

impl AgentContext {
    pub fn xray_version(&self) -> String {
        self.xray_version
            .read()
            .map(|v| v.clone())
            .unwrap_or_default()
    }

    pub fn set_xray_version(&self, version: String) {
        if let Ok(mut v) = self.xray_version.write() {
            *v = version;
        }
    }
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
