//! One ControlStream session: send Hello, then multiplex panel commands with periodic work.

use crate::{context::AgentContext, traffic::online};
use anyhow::{anyhow, Context, Result};
use std::{collections::HashSet, sync::Arc, time::Duration};
use tokio::{
    sync::mpsc,
    time::{interval_at, Instant, Interval, MissedTickBehavior},
};
use tokio_stream::wrappers::ReceiverStream;
use tonic::{transport::Channel, Request};
use tracing::{debug, info};
use xray_common::{
    consts::HEARTBEAT_INTERVAL_SECS,
    proto::xrayctl::v1::{
        node_control_service_client::NodeControlServiceClient, node_message::Payload, Heartbeat,
        Hello, NodeHealth, NodeMessage, ResyncRequest,
    },
};

const TRAFFIC_FLUSH_BATCHES: i64 = 50;
const ONLINE_REPORT_SECS: u64 = 60;

pub enum SessionEnd {
    Shutdown,
    Closed,
}

pub struct Session {
    pub(super) ctx: Arc<AgentContext>,
    pub(super) tx: mpsc::Sender<NodeMessage>,
    /// Batches sent on this stream and not yet acknowledged.
    pub(super) in_flight: HashSet<u64>,
    pub(super) heartbeat_secs: u32,
}

fn new_interval(secs: u64) -> Interval {
    let period = Duration::from_secs(secs.max(1));
    let mut i = interval_at(Instant::now() + period, period);
    i.set_missed_tick_behavior(MissedTickBehavior::Delay);
    i
}

pub async fn run_session(ctx: &Arc<AgentContext>, channel: Channel) -> Result<SessionEnd> {
    let (tx, rx) = mpsc::channel::<NodeMessage>(256);
    let mut sess = Session {
        ctx: ctx.clone(),
        tx,
        in_flight: HashSet::new(),
        heartbeat_secs: HEARTBEAT_INTERVAL_SECS,
    };

    let hello = sess.build_hello().await?;
    sess.send(Payload::Hello(hello)).await?;

    let mut client =
        NodeControlServiceClient::new(channel).max_decoding_message_size(64 * 1024 * 1024);
    let mut inbound = client
        .control_stream(Request::new(ReceiverStream::new(rx)))
        .await
        .context("open ControlStream")?
        .into_inner();
    info!("control stream established");

    let mut hb_secs = sess.heartbeat_secs;
    let mut heartbeat = new_interval(u64::from(hb_secs));
    let mut online_tick = new_interval(ONLINE_REPORT_SECS);
    let mut sync_tick = new_interval(ctx.cfg.sync_interval_secs);

    loop {
        tokio::select! {
            _ = ctx.shutdown.cancelled() => return Ok(SessionEnd::Shutdown),
            msg = inbound.message() => match msg? {
                Some(m) => {
                    if let super::handlers::Flow::Close = sess.on_message(m).await? {
                        return Ok(SessionEnd::Closed);
                    }
                }
                None => return Ok(SessionEnd::Closed),
            },
            _ = heartbeat.tick() => sess.send_heartbeat().await?,
            _ = ctx.traffic_notify.notified() => sess.flush_traffic().await?,
            _ = online_tick.tick() => sess.send_online().await?,
            _ = sync_tick.tick() => sess.send_state_check("periodic").await?,
        }
        if sess.heartbeat_secs != hb_secs {
            hb_secs = sess.heartbeat_secs;
            heartbeat = new_interval(u64::from(hb_secs));
        }
    }
}

impl Session {
    pub(super) async fn send(&self, payload: Payload) -> Result<()> {
        self.tx
            .send(NodeMessage {
                payload: Some(payload),
            })
            .await
            .map_err(|_| anyhow!("control stream closed"))
    }

    async fn build_hello(&self) -> Result<Hello> {
        let (revision, sha) = self.ctx.store.config_state().await?;
        Ok(Hello {
            agent_version: env!("CARGO_PKG_VERSION").to_owned(),
            xray_version: self.ctx.xray_version(),
            applied_config_revision: revision,
            applied_config_sha256: sha,
            last_sequence_id: self.ctx.store.last_sequence_id().await?,
            started_at_unix: self.ctx.started_at_unix,
        })
    }

    pub(super) async fn send_heartbeat(&self) -> Result<()> {
        let running = self.ctx.xray.is_running();
        let last_error = self.ctx.health.last_error();
        let health = if running && last_error.is_empty() {
            NodeHealth::Online
        } else {
            NodeHealth::Degraded
        };
        let uptime = crate::context::now_unix() - self.ctx.started_at_unix;
        self.send(Payload::Heartbeat(Heartbeat {
            health: health as i32,
            xray_running: running,
            uptime_secs: uptime,
            last_error,
        }))
        .await
    }

    /// Unacknowledged traffic batches, oldest first. Retransmitted on every new session; the
    /// panel de-duplicates by (node_id, batch_id).
    pub(super) async fn flush_traffic(&mut self) -> Result<()> {
        let pending = self
            .ctx
            .store
            .pending_batches(TRAFFIC_FLUSH_BATCHES)
            .await?;
        for batch in pending {
            if !self.in_flight.insert(batch.id) {
                continue;
            }
            let entries = batch
                .entries
                .into_iter()
                .map(|e| xray_common::proto::xrayctl::v1::TrafficEntry {
                    email: e.email,
                    uplink_bytes: e.up,
                    downlink_bytes: e.down,
                    window_start_unix: batch.window_start,
                    window_end_unix: batch.window_end,
                })
                .collect();
            self.send(Payload::TrafficBatch(
                xray_common::proto::xrayctl::v1::TrafficBatch {
                    batch_id: batch.id,
                    entries,
                },
            ))
            .await?;
        }
        Ok(())
    }

    async fn send_online(&self) -> Result<()> {
        if !self.ctx.xray.is_running() {
            return Ok(());
        }
        match online::collect(&self.ctx.api).await {
            Ok(report) if !report.users.is_empty() => {
                self.send(Payload::OnlineReport(report)).await
            }
            Ok(_) => Ok(()),
            Err(e) => {
                debug!("online stats unavailable: {e:#}");
                Ok(())
            }
        }
    }

    /// Cheap consistency probe: the panel answers only if its view differs.
    pub(super) async fn send_state_check(&self, reason: &str) -> Result<()> {
        let (revision, _) = self.ctx.store.config_state().await?;
        self.send(Payload::ResyncRequest(ResyncRequest {
            reason: reason.to_owned(),
            last_sequence_id: self.ctx.store.last_sequence_id().await?,
            config_revision: revision,
        }))
        .await
    }
}
