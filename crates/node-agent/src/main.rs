//! xray-node-agent: runs on proxy nodes, owns the xray-core process and keeps it in sync
//! with the control plane over an outbound mTLS gRPC stream.

mod apply;
mod cli;
mod config;
mod context;
mod control;
mod enroll;
mod health;
mod identity;
mod logging;
mod net;
mod pki;
mod run;
mod storage;
mod traffic;
mod xray;

use clap::Parser;
use std::{path::PathBuf, process::ExitCode};

/// Loads the env file before clap parses `env = "..."` arguments.
/// Priority (high to low): CLI flags > process env > env file. `dotenvy` never overrides
/// variables that are already set.
fn load_env_file() {
    let args: Vec<String> = std::env::args().collect();
    let mut explicit = std::env::var_os("ENV_FILE").map(PathBuf::from);
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--env-file" {
            explicit = args.get(i + 1).map(PathBuf::from);
        } else if let Some(v) = args[i].strip_prefix("--env-file=") {
            explicit = Some(PathBuf::from(v));
        }
        i += 1;
    }
    match explicit {
        Some(path) => {
            if let Err(e) = dotenvy::from_path(&path) {
                eprintln!("cannot read env file {}: {e}", path.display());
                std::process::exit(2);
            }
        }
        None => {
            let _ = dotenvy::dotenv();
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    // tonic uses rustls+ring, reqwest 0.13 pulls rustls+aws-lc-rs: with two providers compiled in,
    // rustls cannot pick a process-wide default on its own. Pin ring explicitly.
    let _ = rustls::crypto::ring::default_provider().install_default();
    load_env_file();
    let cli = cli::Cli::parse();
    logging::init(cli.common.log_format);

    let cfg = match config::AgentConfig::from_args(&cli.common) {
        Ok(cfg) => cfg,
        Err(e) => {
            tracing::error!("invalid configuration: {e:#}");
            return ExitCode::from(2);
        }
    };

    let result = match cli.command {
        cli::Command::Run => run::run(cfg).await,
        cli::Command::Enroll(args) => enroll::run(&cfg, args).await,
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e:#}");
            ExitCode::FAILURE
        }
    }
}
