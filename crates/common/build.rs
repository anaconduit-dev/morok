//! Compiles every `.proto` under `proto/`.
//!
//! A vendored `protoc` is used so that neither developers nor CI need a
//! system-wide protobuf compiler.

const PROTOS: &[&str] = &[
    // Xray-core API subset (wire-compatible with upstream package names).
    "proto/xray_serial.proto",
    "proto/xray_user.proto",
    "proto/xray_handler.proto",
    "proto/xray_stats.proto",
    "proto/xray_vless.proto",
    "proto/xray_vmess.proto",
    "proto/xray_trojan.proto",
    "proto/xray_shadowsocks.proto",
    // Panel <-> node protocol.
    "proto/common.proto",
    "proto/users.proto",
    "proto/config.proto",
    "proto/traffic.proto",
    "proto/control.proto",
    "proto/enrollment.proto",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protoc = protoc_bin_vendored::protoc_bin_path()?;
    std::env::set_var("PROTOC", protoc);

    println!("cargo:rerun-if-changed=proto");
    println!("cargo:rerun-if-changed=build.rs");

    tonic_prost_build::configure()
        .build_client(true)
        .build_server(true)
        .compile_protos(PROTOS, &["proto"])?;
    Ok(())
}
