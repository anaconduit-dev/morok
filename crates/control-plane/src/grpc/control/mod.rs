mod handlers;
mod session;

use crate::{app::SharedState, grpc::auth};
use std::pin::Pin;
use tokio_stream::{wrappers::ReceiverStream, Stream, StreamExt};
use tonic::{Request, Response, Status, Streaming};
use xray_common::proto::xrayctl::v1::{
    node_control_service_server::NodeControlService, ControlMessage, NodeMessage,
};

pub struct ControlSvc {
    pub state: SharedState,
}

type ControlStream = Pin<Box<dyn Stream<Item = Result<ControlMessage, Status>> + Send + 'static>>;

#[tonic::async_trait]
impl NodeControlService for ControlSvc {
    type ControlStreamStream = ControlStream;

    async fn control_stream(
        &self,
        request: Request<Streaming<NodeMessage>>,
    ) -> Result<Response<Self::ControlStreamStream>, Status> {
        let identity = auth::authenticate(&self.state.pool, &request).await?;
        let inbound = request.into_inner();

        let (conn, rx) = self.state.hub.register(identity.node_id);
        tokio::spawn(session::run(self.state.clone(), identity, conn, inbound));

        let outbound: ControlStream = Box::pin(ReceiverStream::new(rx).map(Ok));
        Ok(Response::new(outbound))
    }
}
