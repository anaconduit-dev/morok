//! Dispatch of panel -> agent messages.

use super::session::Session;
use crate::apply;
use anyhow::Result;
use tracing::{info, warn};
use xray_common::proto::xrayctl::v1::{
    control_message::Payload as P, node_message::Payload as N, ControlMessage,
};

pub enum Flow {
    Continue,
    Close,
}

impl Session {
    pub(super) async fn on_message(&mut self, msg: ControlMessage) -> Result<Flow> {
        let Some(payload) = msg.payload else {
            return Ok(Flow::Continue);
        };
        match payload {
            P::HelloAck(ack) => {
                if ack.heartbeat_interval_secs > 0 {
                    self.heartbeat_secs = ack.heartbeat_interval_secs;
                }
                info!(
                    expected_config = ack.expected_config_revision,
                    expected_seq = ack.expected_sequence_id,
                    "panel acknowledged hello"
                );
                self.send_heartbeat().await?;
                self.flush_traffic().await?;
            }
            P::ApplyBaseConfig(cfg) => {
                let ack = apply::config::apply_base_config(&self.ctx, cfg).await;
                self.send(N::ConfigAck(ack)).await?;
                self.send_heartbeat().await?;
            }
            P::UserDelta(delta) => {
                let (ack, resync) = apply::users::handle_delta(&self.ctx, delta).await;
                self.send(N::DeltaAck(ack)).await?;
                if resync {
                    self.send_state_check("delta_gap_or_failure").await?;
                }
            }
            P::FullUserSync(sync) => {
                let ack = apply::users::handle_full_sync(&self.ctx, sync).await;
                self.send(N::DeltaAck(ack)).await?;
            }
            P::AckTrafficBatch(ack) => {
                self.ctx.store.delete_batch(ack.batch_id).await?;
                self.in_flight.remove(&ack.batch_id);
            }
            P::UpdateXrayCore(update) => {
                let result = apply::core_update::update_xray_core(&self.ctx, update).await;
                self.send(N::CoreUpdateResult(result)).await?;
                self.send_heartbeat().await?;
            }
            P::RestartXray(req) => {
                let result = apply::restart::restart_xray(&self.ctx, req).await;
                self.send(N::RestartResult(result)).await?;
                self.send_heartbeat().await?;
            }
            P::Ping(_) => self.send_heartbeat().await?,
            P::Shutdown(s) => {
                warn!(reason = %s.reason, "panel asked the agent to close the stream");
                return Ok(Flow::Close);
            }
        }
        Ok(Flow::Continue)
    }
}
