//! Everything that touches the xray-core binary, process and local gRPC API.

pub mod api;
pub mod binary;
pub mod paths;
pub mod supervisor;

pub use api::XrayApi;
pub use paths::XrayPaths;
pub use supervisor::XrayManager;
