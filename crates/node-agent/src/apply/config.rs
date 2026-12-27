//! `ApplyBaseConfig`: validate, swap, restart, roll back on failure.

use crate::{context::AgentContext, xray::binary};
use anyhow::{anyhow, bail, Result};
use std::{sync::Arc, time::Duration};
use tracing::{info, warn};
use xray_common::{
    hashing::verify_sha256,
    proto::xrayctl::v1::{ApplyBaseConfig, ApplyBaseConfigAck, ConfigResult},
    sequencing::{classify_config, ConfigDecision},
};

const READY_TIMEOUT: Duration = Duration::from_secs(20);

/// Tag of the loopback API inbound the panel compiles into every base config.
const API_INBOUND_TAG: &str = "api-in";

/// The agent's own `XRAY_API_ADDR` is the single source of truth for where it talks to Xray, so the
/// API inbound of the received config is pointed there. Without this, a node whose panel-side
/// "API port" differs from the agent's setting never becomes ready (and two agents on one machine
/// would collide on the default port). Returns `None` when nothing needs to change.
pub fn align_api_inbound(config_json: &str, api_addr: &str) -> Result<Option<String>> {
    let addr: std::net::SocketAddr = api_addr
        .parse()
        .map_err(|e| anyhow!("XRAY_API_ADDR {api_addr:?}: {e}"))?;
    let mut doc: serde_json::Value =
        serde_json::from_str(config_json).map_err(|e| anyhow!("config is not JSON: {e}"))?;
    let Some(inbounds) = doc.get_mut("inbounds").and_then(|v| v.as_array_mut()) else {
        return Ok(None);
    };
    let listen = addr.ip().to_string();
    let mut changed = false;
    for inbound in inbounds.iter_mut() {
        if inbound.get("tag").and_then(|t| t.as_str()) != Some(API_INBOUND_TAG) {
            continue;
        }
        let Some(obj) = inbound.as_object_mut() else {
            continue;
        };
        if obj.get("port").and_then(|p| p.as_u64()) != Some(u64::from(addr.port())) {
            obj.insert("port".into(), addr.port().into());
            changed = true;
        }
        if obj.get("listen").and_then(|l| l.as_str()) != Some(listen.as_str()) {
            obj.insert("listen".into(), listen.clone().into());
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string_pretty(&doc)?))
}

pub async fn apply_base_config(
    ctx: &Arc<AgentContext>,
    msg: ApplyBaseConfig,
) -> ApplyBaseConfigAck {
    let _guard = ctx.apply_lock.lock().await;

    let (cur_rev, cur_sha) = match ctx.store.config_state().await {
        Ok(v) => v,
        Err(e) => {
            return ack(
                &msg,
                ConfigResult::RestartFailed,
                String::new(),
                e.to_string(),
            )
        }
    };
    if !verify_sha256(msg.config_json.as_bytes(), &msg.sha256) {
        let err = "config_json does not match the given sha256".to_owned();
        return ack(&msg, ConfigResult::ValidationFailed, cur_sha, err);
    }

    match classify_config(cur_rev, &cur_sha, msg.revision, &msg.sha256) {
        ConfigDecision::Stale => ack(&msg, ConfigResult::StaleIgnored, cur_sha, String::new()),
        ConfigDecision::Unchanged => {
            if let Err(e) = ctx.store.set_config_state(msg.revision, &msg.sha256).await {
                return ack(&msg, ConfigResult::RestartFailed, cur_sha, e.to_string());
            }
            // Same content: only make sure Xray is up, never restart a healthy process.
            if !ctx.xray.is_running() && ctx.xray_paths.config_path().exists() {
                if let Err(e) = ctx.xray.start().await {
                    warn!("xray not started after unchanged config: {e:#}");
                }
            }
            ack(
                &msg,
                ConfigResult::Unchanged,
                msg.sha256.clone(),
                String::new(),
            )
        }
        ConfigDecision::Apply => match install_and_restart(ctx, &msg).await {
            Ok(()) => {
                ctx.health.clear();
                info!(revision = msg.revision, "base config applied");
                ack(
                    &msg,
                    ConfigResult::Applied,
                    msg.sha256.clone(),
                    String::new(),
                )
            }
            Err((result, err)) => {
                warn!(revision = msg.revision, "base config rejected: {err:#}");
                ctx.health
                    .set_error(format!("config r{}: {err:#}", msg.revision));
                ack(&msg, result, cur_sha, format!("{err:#}"))
            }
        },
    }
}

fn ack(
    msg: &ApplyBaseConfig,
    result: ConfigResult,
    sha: String,
    error: String,
) -> ApplyBaseConfigAck {
    ApplyBaseConfigAck {
        revision: msg.revision,
        result: result as i32,
        applied_sha256: sha,
        error,
    }
}

type ApplyError = (ConfigResult, anyhow::Error);

async fn install_and_restart(
    ctx: &Arc<AgentContext>,
    msg: &ApplyBaseConfig,
) -> Result<(), ApplyError> {
    let paths = &ctx.xray_paths;
    let bin = paths.current_binary();
    if !bin.exists() {
        return Err((
            ConfigResult::ValidationFailed,
            anyhow!("xray binary is not installed; send UpdateXrayCore first"),
        ));
    }

    // 1. Write the candidate and validate it with the real binary.
    let candidate = paths.config_new();
    let fail_validation = |e: anyhow::Error| (ConfigResult::ValidationFailed, e);
    let config_text = match align_api_inbound(&msg.config_json, &ctx.cfg.xray_api_addr) {
        Ok(Some(aligned)) => {
            info!(api = %ctx.cfg.xray_api_addr, "API inbound of the config rewritten to the agent's XRAY_API_ADDR");
            aligned
        }
        Ok(None) => msg.config_json.clone(),
        Err(e) => return Err(fail_validation(e)),
    };
    tokio::fs::write(&candidate, config_text.as_bytes())
        .await
        .map_err(|e| fail_validation(e.into()))?;
    if let Err(e) = binary::test_config(&bin, &candidate, &paths.bin_dir).await {
        let _ = tokio::fs::remove_file(&candidate).await;
        return Err(fail_validation(e));
    }

    // 2. Swap files, keeping the previous config for rollback.
    let live = paths.config_path();
    let prev = paths.config_prev();
    let had_prev = live.exists();
    let fail_restart = |e: anyhow::Error| (ConfigResult::RestartFailed, e);
    if had_prev {
        tokio::fs::rename(&live, &prev)
            .await
            .map_err(|e| fail_restart(e.into()))?;
    }
    tokio::fs::rename(&candidate, &live)
        .await
        .map_err(|e| fail_restart(e.into()))?;

    // 3. Restart and wait for the API; roll back if it does not come up.
    let started = async {
        ctx.xray.restart().await?;
        ctx.xray.wait_ready(READY_TIMEOUT).await
    }
    .await;
    if let Err(e) = started {
        let rollback = rollback(ctx, had_prev).await;
        let err = match rollback {
            Ok(()) => e.context("new config failed to start, previous config restored"),
            Err(r) => e.context(format!(
                "new config failed to start and rollback failed: {r:#}"
            )),
        };
        return Err((ConfigResult::RestartFailed, err));
    }

    ctx.store
        .set_config_state(msg.revision, &msg.sha256)
        .await
        .map_err(fail_restart)?;
    Ok(())
}

async fn rollback(ctx: &Arc<AgentContext>, had_prev: bool) -> Result<()> {
    let paths = &ctx.xray_paths;
    if had_prev {
        tokio::fs::rename(paths.config_prev(), paths.config_path()).await?;
        ctx.xray.restart().await?;
        ctx.xray.wait_ready(READY_TIMEOUT).await
    } else {
        let _ = tokio::fs::remove_file(paths.config_path()).await;
        ctx.xray.stop().await?;
        bail!("no previous config to restore; xray stopped")
    }
}

#[cfg(test)]
mod tests {
    use super::align_api_inbound;
    use serde_json::{json, Value};

    fn config(api_port: u16) -> String {
        json!({
            "api": { "tag": "api", "services": ["HandlerService", "StatsService"] },
            "inbounds": [
                { "tag": "api-in", "listen": "127.0.0.1", "port": api_port, "protocol": "dokodemo-door",
                  "settings": { "address": "127.0.0.1" } },
                { "tag": "vless-reality", "listen": "0.0.0.0", "port": 8444, "protocol": "vless" }
            ]
        })
        .to_string()
    }

    fn api_port(text: &str) -> u64 {
        let v: Value = serde_json::from_str(text).unwrap();
        v["inbounds"][0]["port"].as_u64().unwrap()
    }

    #[test]
    fn rewrites_a_mismatching_api_port_and_leaves_the_rest_alone() {
        let out = align_api_inbound(&config(10085), "127.0.0.1:10086")
            .unwrap()
            .expect("changed");
        assert_eq!(api_port(&out), 10086);
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["inbounds"][1]["port"], 8444);
        assert_eq!(v["inbounds"][1]["tag"], "vless-reality");
        assert_eq!(v["api"]["tag"], "api");
    }

    #[test]
    fn matching_or_absent_api_inbound_is_untouched() {
        assert_eq!(
            align_api_inbound(&config(10085), "127.0.0.1:10085").unwrap(),
            None
        );
        assert_eq!(
            align_api_inbound("{\"inbounds\":[]}", "127.0.0.1:10085").unwrap(),
            None
        );
        assert_eq!(align_api_inbound("{}", "127.0.0.1:10085").unwrap(), None);
    }

    #[test]
    fn listen_address_follows_the_agent_setting() {
        let out = align_api_inbound(&config(10085), "[::1]:10085")
            .unwrap()
            .expect("changed");
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["inbounds"][0]["listen"], "::1");
        assert_eq!(v["inbounds"][0]["port"], 10085);
    }

    #[test]
    fn bad_input_is_an_error() {
        assert!(align_api_inbound("not json", "127.0.0.1:10085").is_err());
        assert!(align_api_inbound(&config(1), "no-port").is_err());
    }
}
