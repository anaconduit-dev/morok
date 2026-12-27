//! mTLS identity of a node. tonic interceptors are synchronous, so the certificate is parsed here
//! and the revocation / serial check (needs the database) runs at the start of every stream.

use crate::repo;
use sqlx::PgPool;
use tonic::{Request, Status};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct NodeIdentity {
    pub node_id: Uuid,
    pub serial: String,
}

/// `(CN, serial hex)` of a DER certificate.
pub fn parse_cert_identity(der: &[u8]) -> Result<(String, String), Status> {
    let (_, cert) = x509_parser::parse_x509_certificate(der)
        .map_err(|_| Status::unauthenticated("malformed client certificate"))?;
    let cn = cert
        .subject()
        .iter_common_name()
        .next()
        .and_then(|cn| cn.as_str().ok())
        .ok_or_else(|| Status::unauthenticated("client certificate has no common name"))?
        .to_owned();
    Ok((cn, hex::encode(cert.raw_serial())))
}

/// Authenticates the peer: certificate present (chain already verified by TLS against our CA),
/// CN is a known node id, the certificate is not revoked and is the node's *current* one.
pub async fn authenticate<T>(pool: &PgPool, request: &Request<T>) -> Result<NodeIdentity, Status> {
    let certs = request
        .peer_certs()
        .ok_or_else(|| Status::unauthenticated("client certificate required"))?;
    let der: &[u8] = certs
        .first()
        .ok_or_else(|| Status::unauthenticated("client certificate required"))?
        .as_ref();
    let (cn, serial) = parse_cert_identity(der)?;
    let node_id = Uuid::parse_str(&cn)
        .map_err(|_| Status::unauthenticated("certificate is not a node certificate"))?;

    let info = repo::nodes::auth_info(pool, node_id)
        .await
        .map_err(|e| {
            tracing::error!("auth lookup failed: {e:#}");
            Status::internal("authentication backend unavailable")
        })?
        .ok_or_else(|| Status::unauthenticated("unknown node"))?;
    if info.is_cert_revoked {
        return Err(Status::permission_denied(
            "node certificate has been revoked",
        ));
    }
    if info.cert_serial.as_deref() != Some(serial.as_str()) {
        return Err(Status::unauthenticated(
            "certificate was superseded by a newer enrollment",
        ));
    }
    Ok(NodeIdentity { node_id, serial })
}
