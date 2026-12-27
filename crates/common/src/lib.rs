//! Shared contracts for the Xray control plane and node agent.
//!
//! * [`proto`]    – generated protobuf / gRPC code (Xray API subset + panel<->node protocol)
//! * [`xray_api`] – helpers that build Xray `AlterInbound` requests from panel users
//! * [`types`]    – domain enums and JSONB settings shared by both sides
//! * [`sequencing`] – idempotency rules for config revisions and user deltas

pub mod consts;
pub mod error;
pub mod hashing;
pub mod proto;
pub mod sequencing;
pub mod time;
pub mod types;
pub mod xray_api;

pub use error::CommonError;
