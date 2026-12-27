use crate::config::AgentConfig;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Result of enrollment, persisted next to the certificates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Identity {
    pub node_id: String,
    /// `host:port`, domain first, fallback IPs after.
    pub endpoints: Vec<String>,
    pub cert_serial: String,
}

impl Identity {
    pub fn load(cfg: &AgentConfig) -> Result<Self> {
        let path = cfg.identity_path();
        let raw = std::fs::read_to_string(&path).with_context(|| {
            format!(
                "cannot read {} - run `xray-node-agent enroll` first",
                path.display()
            )
        })?;
        serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))
    }

    pub fn save(&self, cfg: &AgentConfig) -> Result<()> {
        let json = serde_json::to_vec_pretty(self)?;
        crate::pki::write_private(&cfg.identity_path(), &json)
    }
}

/// PEM material for mTLS.
#[derive(Clone)]
pub struct Credentials {
    pub ca_pem: String,
    pub cert_pem: String,
    pub key_pem: String,
}

impl Credentials {
    pub fn load(cfg: &AgentConfig) -> Result<Self> {
        let read = |p: std::path::PathBuf| {
            std::fs::read_to_string(&p).with_context(|| format!("read {}", p.display()))
        };
        Ok(Self {
            ca_pem: read(cfg.ca_cert_path())?,
            cert_pem: read(cfg.node_cert_path())?,
            key_pem: read(cfg.node_key_path())?,
        })
    }
}
