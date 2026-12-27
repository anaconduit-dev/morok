use std::time::Instant;
use xray_common::types::NodeStatus;

/// What the panel currently knows about a connected agent (volatile, per connection).
#[derive(Debug, Clone, Default)]
pub struct NodeRuntime {
    pub agent_version: String,
    pub xray_version: String,
    pub xray_running: bool,
    pub uptime_secs: i64,
    pub last_error: String,
    pub last_heartbeat: Option<Instant>,
    /// Last status written to the database (avoids a write per heartbeat).
    pub db_status: Option<NodeStatus>,
    pub last_db_touch: Option<Instant>,
}
