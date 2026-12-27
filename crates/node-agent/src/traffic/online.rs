//! Online IPs per user, the input for `max_devices` enforcement on the panel.

use crate::{context::now_unix, xray::XrayApi};
use anyhow::Result;
use xray_common::proto::xrayctl::v1::OnlineReport;

/// `Err` usually means the running Xray does not support the online-stats API.
pub async fn collect(api: &XrayApi) -> Result<OnlineReport> {
    Ok(OnlineReport {
        observed_at_unix: now_unix(),
        users: api.online_users().await?,
    })
}
