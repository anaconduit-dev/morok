//! Domain types shared by control-plane and node-agent.

#[macro_use]
mod macros;

pub mod inbound_settings;
pub mod protocol;
pub mod status;
pub mod subscription;
pub mod traffic;

pub use protocol::{ProxyProtocol, SecurityKind, Transport};
pub use status::{NodeStatus, UserStatus};
pub use subscription::ClientFormat;
