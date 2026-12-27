use crate::cli::{CommonArgs, LogFormat};
use anyhow::{bail, Context, Result};
use std::{net::SocketAddr, path::PathBuf};

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub data_dir: PathBuf,
    pub xray_api_addr: String,
    pub xray_bin_dir: PathBuf,
    pub sync_interval_secs: u64,
    #[allow(dead_code)]
    pub log_format: LogFormat,
}

impl AgentConfig {
    pub fn from_args(a: &CommonArgs) -> Result<Self> {
        a.xray_api_addr.parse::<SocketAddr>().with_context(|| {
            format!(
                "XRAY_API_ADDR {:?} is not a socket address",
                a.xray_api_addr
            )
        })?;
        if a.sync_interval_secs < 30 {
            bail!(
                "SYNC_INTERVAL_SECS must be >= 30 (got {})",
                a.sync_interval_secs
            );
        }
        Ok(Self {
            xray_bin_dir: a
                .xray_bin_dir
                .clone()
                .unwrap_or_else(|| a.data_dir.join("bin")),
            data_dir: a.data_dir.clone(),
            xray_api_addr: a.xray_api_addr.clone(),
            sync_interval_secs: a.sync_interval_secs,
            log_format: a.log_format,
        })
    }

    pub fn pki_dir(&self) -> PathBuf {
        self.data_dir.join("pki")
    }
    pub fn node_key_path(&self) -> PathBuf {
        self.pki_dir().join("node.key")
    }
    pub fn node_cert_path(&self) -> PathBuf {
        self.pki_dir().join("node.crt")
    }
    pub fn ca_cert_path(&self) -> PathBuf {
        self.pki_dir().join("ca.crt")
    }
    pub fn identity_path(&self) -> PathBuf {
        self.pki_dir().join("identity.json")
    }
    pub fn sqlite_path(&self) -> PathBuf {
        self.data_dir.join("agent.sqlite")
    }
    pub fn xray_config_dir(&self) -> PathBuf {
        self.data_dir.join("xray")
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            self.pki_dir(),
            self.xray_config_dir(),
            self.xray_bin_dir.clone(),
        ] {
            std::fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
        }
        Ok(())
    }
}
