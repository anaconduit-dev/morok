//! Plain input models for the compiler: secrets are already decrypted, no database types.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;
use xray_common::types::{
    inbound_settings::{StreamSecurity, TransportSettings},
    ProxyProtocol,
};

#[derive(Debug, Clone)]
pub struct NodeInput {
    pub id: Uuid,
    pub name: String,
    pub api_port: u16,
    pub routing: Vec<RoutingRule>,
}

#[derive(Debug, Clone)]
pub struct InboundInput {
    pub id: Uuid,
    pub node_id: Uuid,
    pub tag: String,
    pub protocol: ProxyProtocol,
    pub listen_addr: String,
    pub listen_port: u16,
    pub transport: TransportSettings,
    pub security: StreamSecurity,
    /// Extra protocol settings, e.g. `{"method":"aes-256-gcm"}` or `{"decryption":"none"}`.
    pub protocol_settings: Value,
    pub sniffing: bool,
    pub public_host: Option<String>,
    pub public_port: Option<u16>,
    pub enabled: bool,
}

/// Client credentials a cascade outbound uses on the target inbound.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CascadeAuth {
    /// vless / vmess user id
    pub id: Option<String>,
    /// trojan / shadowsocks password
    pub password: Option<String>,
    pub flow: Option<String>,
    /// shadowsocks method
    pub method: Option<String>,
}

#[derive(Debug, Clone)]
pub enum OutboundKind {
    Freedom,
    Blackhole,
    /// Raw Xray outbound (without `tag`) supplied by the admin.
    Proxy {
        raw: Value,
    },
    /// Relay through another inbound; `target.node_id` may be another node.
    Cascade {
        target: Box<InboundInput>,
        auth: CascadeAuth,
    },
}

#[derive(Debug, Clone)]
pub struct OutboundInput {
    pub id: Uuid,
    pub node_id: Uuid,
    pub tag: String,
    pub kind: OutboundKind,
    pub enabled: bool,
}

/// One routing rule from `nodes.routing_config`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoutingRule {
    #[serde(default)]
    pub inbound_tag: Vec<String>,
    #[serde(default)]
    pub domain: Vec<String>,
    #[serde(default)]
    pub ip: Vec<String>,
    pub outbound_tag: String,
}

#[derive(Debug, Clone)]
pub struct CompiledConfig {
    pub json: String,
    pub sha256: String,
}

#[derive(Debug, thiserror::Error)]
pub enum CompileError {
    #[error("duplicate tag {0:?}")]
    DuplicateTag(String),
    #[error("tag {0:?} is reserved")]
    ReservedTag(String),
    #[error("port {0} is used by more than one inbound")]
    DuplicatePort(u16),
    #[error("routing rule references unknown outbound {0:?}")]
    UnknownOutbound(String),
    #[error("routing rule references unknown inbound {0:?}")]
    UnknownInbound(String),
    #[error("cascade cycle between nodes: {0}")]
    Cycle(String),
    #[error("{0}")]
    Invalid(String),
}
