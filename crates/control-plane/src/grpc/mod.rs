//! gRPC server: enrollment (TLS, token) and control stream (mTLS).

pub mod auth;
mod control;
mod enrollment;

use crate::{app::SharedState, pki::ServerIdentity};
use anyhow::Result;
use std::{future::Future, time::Duration};
use tonic::transport::{Certificate, Identity, Server, ServerTlsConfig};
use tracing::info;
use xray_common::proto::xrayctl::v1::{
    node_control_service_server::NodeControlServiceServer,
    node_enrollment_service_server::NodeEnrollmentServiceServer,
};

/// One listener for both services. Client certificates are *optional* at the TLS layer, because
/// nodes have none while enrolling; `ControlStream` enforces them in `auth::authenticate`.
pub async fn serve(
    state: SharedState,
    server_identity: ServerIdentity,
    shutdown: impl Future<Output = ()>,
) -> Result<()> {
    let tls = ServerTlsConfig::new()
        .identity(Identity::from_pem(
            &server_identity.cert_pem,
            &server_identity.key_pem,
        ))
        .client_ca_root(Certificate::from_pem(state.pki.ca_cert_pem()))
        .client_auth_optional(true);

    let addr = state.cfg.grpc_bind;
    info!(%addr, "gRPC server listening");
    Server::builder()
        .tls_config(tls)?
        .http2_keepalive_interval(Some(Duration::from_secs(20)))
        .http2_keepalive_timeout(Some(Duration::from_secs(10)))
        .add_service(NodeEnrollmentServiceServer::new(
            enrollment::EnrollmentSvc {
                state: state.clone(),
            },
        ))
        .add_service(NodeControlServiceServer::new(control::ControlSvc { state }))
        .serve_with_shutdown(addr, shutdown)
        .await?;
    Ok(())
}
