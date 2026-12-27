use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "xray-node-agent", version, about)]
pub struct Cli {
    /// Extra env file (also `ENV_FILE`). Process env and CLI flags take priority over it.
    /// Loaded in `main` before parsing; declared here for `--help` only.
    #[arg(long, env = "ENV_FILE", global = true)]
    #[allow(dead_code)]
    pub env_file: Option<PathBuf>,

    #[command(flatten)]
    pub common: CommonArgs,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum LogFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Args)]
pub struct CommonArgs {
    /// Agent state: PKI files, SQLite, xray config.
    #[arg(
        long,
        env = "NODE_DATA_DIR",
        default_value = "/var/lib/xray-node-agent",
        global = true
    )]
    pub data_dir: PathBuf,

    /// Local Xray gRPC API address.
    #[arg(
        long,
        env = "XRAY_API_ADDR",
        default_value = "127.0.0.1:10085",
        global = true
    )]
    pub xray_api_addr: String,

    /// Directory with `xray-<version>` binaries and the `current` symlink (default: <data_dir>/bin).
    #[arg(long, env = "XRAY_BIN_DIR", global = true)]
    pub xray_bin_dir: Option<PathBuf>,

    /// Period of the cheap state check sent to the panel (minimum 30).
    #[arg(long, env = "SYNC_INTERVAL_SECS", default_value_t = 300, global = true)]
    pub sync_interval_secs: u64,

    #[arg(
        long,
        env = "LOG_FORMAT",
        value_enum,
        default_value = "text",
        global = true
    )]
    pub log_format: LogFormat,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Connect to the panel and manage xray-core (long-running).
    Run,
    /// One-time enrollment: generate a key locally, get a certificate from the panel.
    Enroll(EnrollArgs),
}

#[derive(Debug, Args)]
pub struct EnrollArgs {
    /// One-time enrollment token from the panel.
    #[arg(long, env = "ENROLL_TOKEN", hide_env_values = true)]
    pub token: String,

    /// Panel gRPC endpoint(s) `host:port`; repeat or comma-separate (domain first, then fallback IPs).
    #[arg(
        long = "endpoint",
        env = "PANEL_ENDPOINTS",
        required = true,
        value_delimiter = ','
    )]
    pub endpoints: Vec<String>,

    /// Panel Root CA certificate (PEM). It is public; the install script embeds it.
    #[arg(long)]
    pub ca_cert_file: PathBuf,

    /// Reported hostname (default: /etc/hostname).
    #[arg(long)]
    pub hostname: Option<String>,

    /// Re-enroll even if this node already has an identity.
    #[arg(long)]
    pub force: bool,
}
