//! xray-control-plane: PKI, base-config compiler and the gRPC side of the panel.
//! The REST API, subscriptions and the SPA are added in stages 4-5.

// Stage 3 exposes services that the REST layer consumes in stage 4.
#![allow(dead_code)]

mod app;
mod auth;
mod cli;
mod compiler;
mod config;
mod crypto;
mod db;
mod grpc;
mod http;
mod hub;
mod logging;
mod pki;
mod repo;
mod serve;
mod service;
mod subscription;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Command};
use std::{path::PathBuf, process::ExitCode};

/// Priority: process env > env file. `dotenvy` never overrides variables that are already set.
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
    let _ = rustls::crypto::ring::default_provider().install_default();
    load_env_file();
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    if let Command::GenerateSecret = cli.command {
        println!("{}", crypto::random::hex_string(32)?);
        return Ok(());
    }
    if let Command::HashPassword = cli.command {
        return hash_password_from_stdin();
    }
    let cfg = config::Config::from_env()?;
    logging::init(cfg.log_format);
    match cli.command {
        Command::GenerateSecret | Command::HashPassword => Ok(()),
        Command::CheckConfig => {
            println!("configuration OK");
            Ok(())
        }
        Command::Migrate => {
            let pool = db::connect(&cfg.database_url).await?;
            db::migrate(&pool).await?;
            println!("migrations applied");
            Ok(())
        }
        Command::Serve => serve::serve(cfg).await,
        Command::CreateNode(args) => serve::create_node(cfg, args).await,
    }
}

/// Reads one line from stdin (so the password never appears in the process list) and prints
/// the Argon2id PHC string. Quote the value in env files: it contains `$`.
fn hash_password_from_stdin() -> Result<()> {
    use std::io::BufRead;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    let password = line.trim_end_matches(['\r', '\n']);
    if password.len() < 12 {
        anyhow::bail!("password must be at least 12 characters");
    }
    println!("{}", auth::password::hash_password(password)?);
    Ok(())
}
