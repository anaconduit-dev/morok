use crate::{context::AgentContext, net};
use anyhow::{anyhow, Context, Result};
use tonic::transport::Channel;
use tracing::warn;

/// Tries every endpoint starting at `preferred` (the last one that worked). Returns the mTLS
/// channel and the index of the endpoint that answered.
pub async fn connect(ctx: &AgentContext, preferred: usize) -> Result<(Channel, usize)> {
    let endpoints = &ctx.identity.endpoints;
    if endpoints.is_empty() {
        return Err(anyhow!("identity has no control endpoints"));
    }
    let mut last_err = None;
    for i in 0..endpoints.len() {
        let idx = (preferred + i) % endpoints.len();
        let endpoint = &endpoints[idx];
        let attempt = async {
            let ep = net::tls_endpoint(
                endpoint,
                &ctx.creds.ca_pem,
                Some((&ctx.creds.cert_pem, &ctx.creds.key_pem)),
            )?;
            ep.connect()
                .await
                .with_context(|| format!("connect {endpoint}"))
        }
        .await;
        match attempt {
            Ok(channel) => return Ok((channel, idx)),
            Err(e) => {
                warn!(%endpoint, "endpoint unreachable: {e:#}");
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow!("no endpoints")))
}
