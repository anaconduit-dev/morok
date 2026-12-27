//! Client for the local Xray gRPC API (HandlerService + StatsService).

use anyhow::{anyhow, Result};
use std::{collections::BTreeMap, time::Duration};
use tonic::{
    transport::{Channel, Endpoint},
    Status,
};
use xray_common::{
    proto::{
        xray::app::{
            proxyman::command::handler_service_client::HandlerServiceClient,
            stats::command::{
                stats_service_client::StatsServiceClient, GetAllOnlineUsersRequest,
                GetStatsRequest, QueryStatsRequest,
            },
        },
        xrayctl::v1::{UserOnline, XrayUser},
    },
    types::traffic::{parse_user_traffic_stat, Direction},
    xray_api::{add_user_request, remove_user_request},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserTraffic {
    pub email: String,
    pub uplink: u64,
    pub downlink: u64,
}

#[derive(Clone)]
pub struct XrayApi {
    handler: HandlerServiceClient<Channel>,
    stats: StatsServiceClient<Channel>,
}

fn status_contains(s: &Status, needle: &str) -> bool {
    s.message().to_ascii_lowercase().contains(needle)
}

impl XrayApi {
    /// Lazy connection: the Xray process may not be up yet.
    pub fn new(addr: &str) -> Result<Self> {
        let channel = Endpoint::from_shared(format!("http://{addr}"))?
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(15))
            .connect_lazy();
        Ok(Self {
            handler: HandlerServiceClient::new(channel.clone()),
            stats: StatsServiceClient::new(channel),
        })
    }

    /// Adds a user; "already exists" counts as success (idempotent).
    pub async fn add_user(&self, user: &XrayUser) -> Result<()> {
        let req = add_user_request(user)?;
        match self.handler.clone().alter_inbound(req).await {
            Ok(_) => Ok(()),
            Err(s) if status_contains(&s, "already exists") => Ok(()),
            Err(s) => Err(anyhow!(
                "AddUser {} on {}: {}",
                user.email,
                user.inbound_tag,
                s.message()
            )),
        }
    }

    /// Removes a user; "not found" counts as success (idempotent).
    pub async fn remove_user(&self, tag: &str, email: &str) -> Result<()> {
        let req = remove_user_request(tag, email)?;
        match self.handler.clone().alter_inbound(req).await {
            Ok(_) => Ok(()),
            Err(s) if status_contains(&s, "not found") => Ok(()),
            Err(s) => Err(anyhow!("RemoveUser {email} on {tag}: {}", s.message())),
        }
    }

    /// Remove-then-add, so changed credentials replace the old ones.
    pub async fn upsert_user(&self, user: &XrayUser) -> Result<()> {
        self.remove_user(&user.inbound_tag, &user.email).await?;
        self.add_user(user).await
    }

    /// Per-user traffic since the last reset.
    pub async fn query_user_traffic(&self, reset: bool) -> Result<Vec<UserTraffic>> {
        let resp = self
            .stats
            .clone()
            .query_stats(QueryStatsRequest {
                pattern: ">>>traffic>>>".to_owned(),
                reset,
            })
            .await?
            .into_inner();
        let mut per_user: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        for stat in resp.stat {
            if let Some((email, dir)) = parse_user_traffic_stat(&stat.name) {
                let value = stat.value.max(0) as u64;
                let slot = per_user.entry(email.to_owned()).or_default();
                match dir {
                    Direction::Uplink => slot.0 += value,
                    Direction::Downlink => slot.1 += value,
                }
            }
        }
        Ok(per_user
            .into_iter()
            .map(|(email, (uplink, downlink))| UserTraffic {
                email,
                uplink,
                downlink,
            })
            .collect())
    }

    /// Online users with their IPs (needs a recent Xray and `statsUserOnline` in policy).
    pub async fn online_users(&self) -> Result<Vec<UserOnline>> {
        let all = self
            .stats
            .clone()
            .get_all_online_users(GetAllOnlineUsersRequest {})
            .await?
            .into_inner();
        let mut out = Vec::new();
        for name in all.users {
            let Some(email) = email_from_online_name(&name) else {
                continue;
            };
            let ips = self
                .stats
                .clone()
                .get_stats_online_ip_list(GetStatsRequest {
                    name: name.clone(),
                    reset: false,
                })
                .await?
                .into_inner();
            let mut ips: Vec<String> = ips.ips.into_keys().collect();
            ips.sort();
            out.push(UserOnline {
                email: email.to_owned(),
                ips,
            });
        }
        Ok(out)
    }
}

/// `user>>>{email}>>>online` -> `email`.
pub fn email_from_online_name(name: &str) -> Option<&str> {
    name.strip_prefix("user>>>")?
        .strip_suffix(">>>online")
        .filter(|e| !e.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_names() {
        assert_eq!(email_from_online_name("user>>>u-1>>>online"), Some("u-1"));
        assert_eq!(email_from_online_name("user>>>>>>online"), None);
        assert_eq!(email_from_online_name("inbound>>>x>>>online"), None);
    }
}
