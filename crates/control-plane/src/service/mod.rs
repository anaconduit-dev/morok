//! Business logic shared by gRPC handlers (and, in stage 4, REST handlers).

pub mod config_publish;
pub mod devices;
pub mod enrollment;
pub mod expiry;
pub mod group_admin;
pub mod inbound_admin;
pub mod install_script;
pub mod maintenance;
pub mod node_admin;
pub mod node_lifecycle;
pub mod outbound_admin;
pub mod panel_settings;
pub mod reconcile;
pub mod stats;
pub mod subscription_admin;
pub mod traffic_ingest;
pub mod user_admin;
pub mod user_sync;
pub mod xray_releases;

#[cfg(test)]
mod db_tests;
