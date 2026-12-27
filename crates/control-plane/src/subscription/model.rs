use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use uuid::Uuid;
use xray_common::types::{
    inbound_settings::{StreamSecurity, TransportSettings},
    ClientFormat, ProxyProtocol,
};

#[derive(Debug, Clone, Default)]
pub struct ProxyAuth {
    /// vless / vmess user id.
    pub id: String,
    /// trojan / shadowsocks password.
    pub password: String,
    pub flow: String,
    /// shadowsocks cipher.
    pub method: String,
}

/// One server a user can connect to (an inbound seen from the client side).
#[derive(Debug, Clone)]
pub struct Proxy {
    pub name: String,
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    pub auth: ProxyAuth,
    pub transport: TransportSettings,
    /// Server-only secrets (Reality private key) are blanked before a `Proxy` is built.
    pub security: StreamSecurity,
}

#[derive(Debug, Clone)]
pub struct SubUser {
    pub id: Uuid,
    pub username: String,
    pub status: String,
    pub used_bytes: i64,
    pub traffic_limit_bytes: i64,
    pub expire_at: Option<DateTime<Utc>>,
    pub token: String,
    pub vless_uuid: Uuid,
    pub flow: String,
    /// Sealed `credential_secret`.
    pub secret_sealed: String,
}

impl SubUser {
    pub fn is_active(&self) -> bool {
        self.status == "active"
    }
}

#[derive(Debug, Clone)]
pub struct SubSettings {
    pub brand_name: String,
    pub support_url: Option<String>,
    /// `{"happ": "https://...", "hiddify": "...", "v2rayng": "..."}` download pages.
    pub app_links: Value,
    pub singbox_template: Option<String>,
    pub mihomo_template: Option<String>,
    pub profile_update_interval_h: i32,
    pub custom_headers: Map<String, Value>,
}

#[derive(Debug, Clone)]
pub struct UaRule {
    pub id: Uuid,
    pub priority: i32,
    /// `exact`, `contains` or `regex` (case-insensitive).
    pub match_kind: String,
    pub pattern: String,
    pub format: ClientFormat,
    pub template: Option<String>,
    pub headers: Map<String, Value>,
}
