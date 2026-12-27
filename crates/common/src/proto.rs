//! Generated protobuf / gRPC code.
//!
//! Module nesting **must mirror the proto package names**: prost emits relative
//! `super::super::...` paths for cross-package references.

#![allow(clippy::all, clippy::pedantic, missing_docs)]

/// Panel <-> node protocol (`package xrayctl.v1`).
pub mod xrayctl {
    pub mod v1 {
        tonic::include_proto!("xrayctl.v1");
    }
}

/// Subset of Xray-core's own gRPC API (`package xray.*`).
pub mod xray {
    pub mod common {
        pub mod serial {
            tonic::include_proto!("xray.common.serial");
        }
        pub mod protocol {
            tonic::include_proto!("xray.common.protocol");
        }
    }
    pub mod app {
        pub mod proxyman {
            pub mod command {
                tonic::include_proto!("xray.app.proxyman.command");
            }
        }
        pub mod stats {
            pub mod command {
                tonic::include_proto!("xray.app.stats.command");
            }
        }
    }
    pub mod proxy {
        pub mod vless {
            tonic::include_proto!("xray.proxy.vless");
        }
        pub mod vmess {
            tonic::include_proto!("xray.proxy.vmess");
        }
        pub mod trojan {
            tonic::include_proto!("xray.proxy.trojan");
        }
        pub mod shadowsocks {
            tonic::include_proto!("xray.proxy.shadowsocks");
        }
    }
}
