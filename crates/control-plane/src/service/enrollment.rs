//! `EnrollNode`: redeem a one-time token and sign the node's CSR.

use crate::app::AppState;
use anyhow::anyhow;
use chrono::{TimeZone, Utc};
use serde_json::json;
use xray_common::{
    hashing::sha256_hex,
    proto::xrayctl::v1::{EnrollNodeRequest, EnrollNodeResponse},
};

pub const NODE_CERT_VALID_DAYS: i64 = 365;

#[derive(Debug, thiserror::Error)]
pub enum EnrollError {
    #[error("invalid or expired enrollment token")]
    InvalidToken,
    #[error("invalid CSR: {0}")]
    InvalidCsr(String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<sqlx::Error> for EnrollError {
    fn from(e: sqlx::Error) -> Self {
        EnrollError::Internal(e.into())
    }
}

pub async fn enroll(
    state: &AppState,
    req: EnrollNodeRequest,
) -> Result<EnrollNodeResponse, EnrollError> {
    let token = req.enrollment_token.trim();
    if token.is_empty() || token.len() > 128 {
        return Err(EnrollError::InvalidToken);
    }
    let token_hash = sha256_hex(token.as_bytes());

    // The token row stays locked until commit; an invalid CSR rolls back and leaves it usable.
    let mut tx = state.pool.begin().await?;
    let Some((token_id, node_id)) =
        crate::repo::nodes::lock_valid_token(&mut tx, &token_hash).await?
    else {
        return Err(EnrollError::InvalidToken);
    };
    let signed = state
        .pki
        .sign_node_csr(node_id, &req.csr_pem, NODE_CERT_VALID_DAYS)
        .map_err(|e| EnrollError::InvalidCsr(format!("{e:#}")))?;

    let not_after = Utc
        .timestamp_opt(signed.not_after_unix, 0)
        .single()
        .ok_or_else(|| anyhow!("certificate expiry out of range"))?;
    let clip = |s: &str| s.chars().take(128).collect::<String>();
    let (hostname, agent_version, os, arch) = (
        clip(&req.hostname),
        clip(&req.agent_version),
        clip(&req.os),
        clip(&req.arch),
    );
    crate::repo::nodes::finish_enrollment(
        &mut tx,
        &crate::repo::nodes::EnrolledNode {
            token_id,
            node_id,
            cert_serial: &signed.serial_hex,
            cert_not_after: not_after,
            hostname: &hostname,
            agent_version: &agent_version,
            os: &os,
            arch: &arch,
        },
    )
    .await?;
    tx.commit().await?;

    crate::repo::audit::record(
        &state.pool,
        &format!("node:{node_id}"),
        "node.enroll",
        "node",
        &node_id.to_string(),
        json!({ "serial": signed.serial_hex, "hostname": hostname, "agent_version": agent_version }),
    )
    .await;

    Ok(EnrollNodeResponse {
        node_id: node_id.to_string(),
        node_cert_pem: signed.cert_pem,
        ca_cert_pem: state.pki.ca_cert_pem().to_owned(),
        cert_serial: signed.serial_hex,
        cert_not_after_unix: signed.not_after_unix,
        control_endpoints: state.cfg.control_endpoints(),
    })
}
