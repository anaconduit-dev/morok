//! `xray-node-agent enroll`: zero-touch enrollment.

use crate::{cli::EnrollArgs, config::AgentConfig, identity::Identity, net, pki};
use anyhow::{anyhow, bail, Context, Result};
use tracing::{info, warn};
use xray_common::proto::xrayctl::v1::{
    node_enrollment_service_client::NodeEnrollmentServiceClient, EnrollNodeRequest,
    EnrollNodeResponse,
};

pub async fn run(cfg: &AgentConfig, args: EnrollArgs) -> Result<()> {
    cfg.ensure_dirs()?;
    if cfg.identity_path().exists() && !args.force {
        bail!(
            "already enrolled ({}); use --force to re-enroll",
            cfg.identity_path().display()
        );
    }
    let ca_pem = std::fs::read_to_string(&args.ca_cert_file)
        .with_context(|| format!("read {}", args.ca_cert_file.display()))?;
    let kc = pki::generate_key_and_csr()?;

    let request = EnrollNodeRequest {
        enrollment_token: args.token.clone(),
        csr_pem: kc.csr_pem,
        hostname: args.hostname.clone().unwrap_or_else(default_hostname),
        agent_version: env!("CARGO_PKG_VERSION").to_owned(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
    };

    let mut last_err = None;
    let mut response = None;
    for endpoint in &args.endpoints {
        match enroll_via(endpoint, &ca_pem, request.clone()).await {
            Ok(r) => {
                response = Some(r);
                break;
            }
            Err(e) => {
                warn!(%endpoint, "enrollment attempt failed: {e:#}");
                last_err = Some(e);
            }
        }
    }
    let resp = response.ok_or_else(|| last_err.unwrap_or_else(|| anyhow!("no endpoints given")))?;

    let endpoints = if resp.control_endpoints.is_empty() {
        args.endpoints.clone()
    } else {
        resp.control_endpoints.clone()
    };

    // Private key is written only after the panel accepted the CSR.
    pki::write_private(&cfg.node_key_path(), kc.key_pem.as_bytes())?;
    pki::write_private(&cfg.node_cert_path(), resp.node_cert_pem.as_bytes())?;
    pki::write_private(&cfg.ca_cert_path(), resp.ca_cert_pem.as_bytes())?;
    Identity {
        node_id: resp.node_id.clone(),
        endpoints,
        cert_serial: resp.cert_serial.clone(),
    }
    .save(cfg)?;

    info!(node_id = %resp.node_id, serial = %resp.cert_serial, "enrolled; start the service with `xray-node-agent run`");
    Ok(())
}

async fn enroll_via(
    endpoint: &str,
    ca_pem: &str,
    request: EnrollNodeRequest,
) -> Result<EnrollNodeResponse> {
    let channel = net::tls_endpoint(endpoint, ca_pem, None)?
        .connect()
        .await
        .with_context(|| format!("connect to {endpoint}"))?;
    let mut client = NodeEnrollmentServiceClient::new(channel);
    Ok(client.enroll_node(request).await?.into_inner())
}

fn default_hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}
