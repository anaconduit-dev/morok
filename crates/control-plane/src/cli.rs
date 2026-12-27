use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "xray-control-plane", version, about)]
pub struct Cli {
    /// Extra env file (also `ENV_FILE`); process env wins over it. Loaded in `main`.
    #[arg(long, env = "ENV_FILE", global = true)]
    #[allow(dead_code)]
    pub env_file: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run migrations, then serve gRPC for nodes.
    Serve,
    /// Apply database migrations and exit.
    Migrate,
    /// Validate the environment and exit.
    CheckConfig,
    /// Read a password from stdin and print its Argon2id hash (for ADMIN_PASSWORD_HASH).
    HashPassword,
    /// Print 32 random bytes as hex (for JWT_SECRET / APP_MASTER_KEY).
    GenerateSecret,
    /// Create a node and print a one-time enrollment token (REST API arrives in stage 4).
    CreateNode(CreateNodeArgs),
}

#[derive(Debug, Args)]
pub struct CreateNodeArgs {
    #[arg(long)]
    pub name: String,
    #[arg(long, default_value_t = 1.0)]
    pub traffic_multiplier: f64,
    /// Write the Root CA certificate (needed by `enroll --ca-cert-file`) to this path.
    #[arg(long)]
    pub ca_out: Option<PathBuf>,
}
