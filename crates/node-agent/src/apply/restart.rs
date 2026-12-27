//! `RestartXray`: restart the local Xray process on request of the panel.
//!
//! Users are replayed into the fresh process by the restorer (`users::run_restorer`) as soon as the
//! API becomes reachable, exactly as after a crash.

use crate::{context::AgentContext, xray::binary};
use std::{sync::Arc, time::Duration};
use tracing::{info, warn};
use xray_common::proto::xrayctl::v1::{RestartXray, XrayRestartResult};

const READY_TIMEOUT: Duration = Duration::from_secs(20);

pub async fn restart_xray(ctx: &Arc<AgentContext>, req: RestartXray) -> XrayRestartResult {
    let _guard = ctx.apply_lock.lock().await;
    let mut result = XrayRestartResult {
        request_id: req.request_id,
        success: false,
        xray_version: ctx.xray_version(),
        error: String::new(),
    };
    let paths = &ctx.xray_paths;
    if !paths.current_binary().exists() {
        result.error = "xray binary is not installed; update the Xray core first".into();
        return result;
    }
    if !paths.config_path().exists() {
        result.error = "no config has been applied yet; publish the node config first".into();
        return result;
    }
    let started = async {
        ctx.xray.restart().await?;
        ctx.xray.wait_ready(READY_TIMEOUT).await
    }
    .await;
    match started {
        Ok(()) => {
            // `current` may point to a different binary than the one that was running before.
            if let Ok(version) = binary::binary_version(&paths.current_binary()).await {
                ctx.set_xray_version(version.clone());
                result.xray_version = version;
            }
            ctx.health.clear();
            result.success = true;
            info!(version = %result.xray_version, "xray restarted on request");
        }
        Err(e) => {
            warn!("xray restart failed: {e:#}");
            ctx.health.set_error(format!("restart: {e:#}"));
            result.error = format!("{e:#}");
        }
    }
    result
}
