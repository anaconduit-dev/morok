//! Cross-crate constants.

/// Bumped on breaking changes to the panel<->node protocol.
pub const PROTOCOL_VERSION: u32 = 1;

/// Default panel gRPC port exposed to nodes (behind the technical domain).
pub const DEFAULT_GRPC_PORT: u16 = 443;
/// Default local Xray gRPC API address on a node.
pub const DEFAULT_XRAY_API_ADDR: &str = "127.0.0.1:10085";

/// Agent polls Xray stats this often.
pub const TRAFFIC_POLL_INTERVAL_SECS: u64 = 10;
pub const HEARTBEAT_INTERVAL_SECS: u32 = 15;

/// Prefix of Xray per-user stat counters.
pub const USER_STAT_PREFIX: &str = "user>>>";

/// Subscription response headers.
pub mod headers {
    pub const SUBSCRIPTION_USERINFO: &str = "Subscription-Userinfo";
    pub const PROFILE_TITLE: &str = "Profile-Title";
    pub const PROFILE_UPDATE_INTERVAL: &str = "Profile-Update-Interval";
    pub const ANNOUNCE: &str = "Announce";
}
