use crate::{
    app::SharedState,
    service::enrollment::{enroll, EnrollError},
};
use tonic::{Request, Response, Status};
use tracing::{error, warn};
use xray_common::proto::xrayctl::v1::{
    node_enrollment_service_server::NodeEnrollmentService, EnrollNodeRequest, EnrollNodeResponse,
};

pub struct EnrollmentSvc {
    pub state: SharedState,
}

#[tonic::async_trait]
impl NodeEnrollmentService for EnrollmentSvc {
    async fn enroll_node(
        &self,
        request: Request<EnrollNodeRequest>,
    ) -> Result<Response<EnrollNodeResponse>, Status> {
        match enroll(&self.state, request.into_inner()).await {
            Ok(resp) => Ok(Response::new(resp)),
            Err(EnrollError::InvalidToken) => {
                warn!("enrollment attempt with an invalid or expired token");
                Err(Status::unauthenticated(
                    "invalid or expired enrollment token",
                ))
            }
            Err(EnrollError::InvalidCsr(msg)) => {
                Err(Status::invalid_argument(format!("invalid CSR: {msg}")))
            }
            Err(EnrollError::Internal(e)) => {
                error!("enrollment failed: {e:#}");
                Err(Status::internal("enrollment failed"))
            }
        }
    }
}
