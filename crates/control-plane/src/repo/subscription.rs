//! Data access for the subscription endpoint and its admin settings.

use crate::{
    crypto::secretbox::{SecretBox, AAD_USER_SECRET},
    subscription::model::{Proxy, ProxyAuth, SubSettings, SubUser, UaRule},
};
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use sqlx::PgPool;
use std::{collections::HashSet, str::FromStr};
use uuid::Uuid;
use xray_common::types::{
    inbound_settings::{StreamSecurity, TransportSettings},
    ClientFormat, ProxyProtocol,
};

#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    username: String,
    status: String,
    used_bytes: i64,
    traffic_limit_bytes: i64,
    expire_at: Option<DateTime<Utc>>,
    sub_token: String,
    vless_uuid: Uuid,
    flow: String,
    credential_secret: String,
}

impl From<UserRow> for SubUser {
    fn from(r: UserRow) -> Self {
        SubUser {
            id: r.id,
            username: r.username,
            status: r.status,
            used_bytes: r.used_bytes,
            traffic_limit_bytes: r.traffic_limit_bytes,
            expire_at: r.expire_at,
            token: r.sub_token,
            vless_uuid: r.vless_uuid,
            flow: r.flow,
            secret_sealed: r.credential_secret,
        }
    }
}

const USER_SQL: &str =
    "SELECT id, username, status, used_bytes, traffic_limit_bytes, expire_at, sub_token, \
                        vless_uuid, flow, credential_secret FROM users";

pub async fn find_user_by_token(pool: &PgPool, token: &str) -> Result<Option<SubUser>> {
    let row: Option<UserRow> = sqlx::query_as(&format!("{USER_SQL} WHERE sub_token = $1"))
        .bind(token)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(Into::into))
}

pub async fn find_user_by_id(pool: &PgPool, id: Uuid) -> Result<Option<SubUser>> {
    let row: Option<UserRow> = sqlx::query_as(&format!("{USER_SQL} WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(Into::into))
}

#[derive(sqlx::FromRow)]
struct InboundRow {
    node_name: String,
    tag: String,
    remark: Option<String>,
    protocol: String,
    listen_port: i32,
    transport: Value,
    security: Value,
    protocol_settings: Value,
    public_host: Option<String>,
    public_port: Option<i32>,
}

/// Client-side view of one inbound for one user; `None` if it cannot be expressed
/// (no public host, unparsable settings).
fn build_proxy(row: InboundRow, user: &SubUser, secret: &str) -> Option<Proxy> {
    let protocol = ProxyProtocol::from_str(&row.protocol).ok()?;
    let transport: TransportSettings = serde_json::from_value(row.transport).ok()?;
    let mut security: StreamSecurity = serde_json::from_value(row.security).ok()?;
    if let StreamSecurity::Reality(r) = &mut security {
        r.private_key.clear(); // server-side secret, never part of a client config
    }
    let host = row.public_host.filter(|h| !h.is_empty())?;
    let port = match row.public_port {
        Some(p) => u16::try_from(p).ok()?,
        None => u16::try_from(row.listen_port).ok()?,
    };
    let auth = match protocol {
        ProxyProtocol::Vless => ProxyAuth {
            id: user.vless_uuid.to_string(),
            // XTLS flows only work on raw TCP.
            flow: if matches!(transport, TransportSettings::Tcp) {
                user.flow.clone()
            } else {
                String::new()
            },
            ..Default::default()
        },
        ProxyProtocol::Vmess => ProxyAuth {
            id: user.vless_uuid.to_string(),
            ..Default::default()
        },
        ProxyProtocol::Trojan => ProxyAuth {
            password: secret.to_owned(),
            ..Default::default()
        },
        ProxyProtocol::Shadowsocks => ProxyAuth {
            password: secret.to_owned(),
            method: row
                .protocol_settings
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("aes-256-gcm")
                .to_owned(),
            ..Default::default()
        },
    };
    let label = row
        .remark
        .filter(|r| !r.trim().is_empty())
        .unwrap_or(row.tag);
    Some(Proxy {
        name: format!("{} - {label}", row.node_name),
        protocol,
        host,
        port,
        auth,
        transport,
        security,
    })
}

/// Mihomo requires unique proxy names.
fn dedupe_names(proxies: &mut [Proxy]) {
    let mut seen: HashSet<String> = HashSet::new();
    for p in proxies.iter_mut() {
        let base = p.name.clone();
        let mut n = 2;
        while !seen.insert(p.name.clone()) {
            p.name = format!("{base} #{n}");
            n += 1;
        }
    }
}

/// Servers the user can use through its groups (enabled inbounds on non-revoked nodes).
pub async fn load_proxies(
    pool: &PgPool,
    secrets: &SecretBox,
    user: &SubUser,
) -> Result<Vec<Proxy>> {
    let rows: Vec<InboundRow> = sqlx::query_as(
        "SELECT DISTINCT n.name AS node_name, ni.tag, ni.remark, ni.protocol, ni.listen_port, ni.transport, \
                ni.security, ni.protocol_settings, ni.public_host, ni.public_port \
         FROM user_access_groups uag \
         JOIN access_group_inbounds agi ON agi.group_id = uag.group_id \
         JOIN node_inbounds ni ON ni.id = agi.inbound_id \
         JOIN nodes n ON n.id = ni.node_id \
         WHERE uag.user_id = $1 AND ni.enabled AND n.status <> 'revoked' \
         ORDER BY n.name, ni.tag",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let secret = secrets.open_str(&user.secret_sealed, AAD_USER_SECRET)?;
    let mut proxies: Vec<Proxy> = rows
        .into_iter()
        .filter_map(|r| build_proxy(r, user, &secret))
        .collect();
    dedupe_names(&mut proxies);
    Ok(proxies)
}

pub async fn load_settings(pool: &PgPool) -> Result<SubSettings> {
    let row: (
        String,
        Option<String>,
        Value,
        Option<String>,
        Option<String>,
        i32,
        Value,
    ) = sqlx::query_as(
        "SELECT brand_name, support_url, app_links, singbox_template, mihomo_template, \
                profile_update_interval_h, custom_headers FROM subscription_settings WHERE id = 1",
    )
    .fetch_one(pool)
    .await?;
    Ok(SubSettings {
        brand_name: row.0,
        support_url: row.1,
        app_links: row.2,
        singbox_template: row.3,
        mihomo_template: row.4,
        profile_update_interval_h: row.5,
        custom_headers: row.6.as_object().cloned().unwrap_or_default(),
    })
}

type UaRuleRow = (Uuid, i32, String, String, String, Option<String>, Value);

pub async fn load_ua_rules(pool: &PgPool) -> Result<Vec<UaRule>> {
    let rows: Vec<UaRuleRow> = sqlx::query_as(
        "SELECT id, priority, match_kind, pattern, format, template, headers FROM subscription_ua_rules \
         WHERE enabled ORDER BY priority, created_at, id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(
            |(id, priority, match_kind, pattern, format, template, headers)| {
                Some(UaRule {
                    id,
                    priority,
                    match_kind,
                    pattern,
                    format: ClientFormat::from_str(&format).ok()?,
                    template,
                    headers: headers.as_object().cloned().unwrap_or_else(Map::new),
                })
            },
        )
        .collect())
}

pub async fn log_access(
    pool: &PgPool,
    user_id: Option<Uuid>,
    token_prefix: &str,
    ip: &str,
    user_agent: &str,
    format: Option<&str>,
    status: i32,
) {
    let res = sqlx::query(
        "INSERT INTO subscription_access_logs (user_id, token_prefix, ip, user_agent, format, status_code) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user_id)
    .bind(token_prefix)
    .bind(ip)
    .bind(user_agent)
    .bind(format)
    .bind(status)
    .execute(pool)
    .await;
    if let Err(e) = res {
        tracing::warn!("cannot write subscription access log: {e}");
    }
}

pub async fn prune_logs(pool: &PgPool, older_than_days: i64) -> Result<u64> {
    let res = sqlx::query(
        "DELETE FROM subscription_access_logs WHERE created_at < now() - make_interval(days => $1::int)",
    )
    .bind(older_than_days as i32)
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn user() -> SubUser {
        SubUser {
            id: Uuid::new_v4(),
            username: "u".into(),
            status: "active".into(),
            used_bytes: 0,
            traffic_limit_bytes: 0,
            expire_at: None,
            token: "t".repeat(32),
            vless_uuid: Uuid::new_v4(),
            flow: "xtls-rprx-vision".into(),
            secret_sealed: String::new(),
        }
    }

    fn row(protocol: &str, transport: Value, security: Value) -> InboundRow {
        InboundRow {
            node_name: "de-1".into(),
            tag: "in-1".into(),
            remark: None,
            protocol: protocol.into(),
            listen_port: 8443,
            transport,
            security,
            protocol_settings: json!({}),
            public_host: Some("de1.example.com".into()),
            public_port: Some(443),
        }
    }

    #[test]
    fn proxy_is_built_from_public_data_only() {
        let u = user();
        let reality = json!({ "kind": "reality", "dest": "d:443", "server_names": ["d"], "private_key": "enc:v1:SECRET",
                              "public_key": "PUB", "short_ids": ["ab"], "fingerprint": "chrome" });
        let p = build_proxy(row("vless", json!({ "kind": "tcp" }), reality), &u, "pw").unwrap();
        assert_eq!(p.name, "de-1 - in-1");
        assert_eq!((p.host.as_str(), p.port), ("de1.example.com", 443));
        assert_eq!(p.auth.id, u.vless_uuid.to_string());
        assert_eq!(p.auth.flow, "xtls-rprx-vision");
        match p.security {
            StreamSecurity::Reality(r) => {
                assert!(
                    r.private_key.is_empty(),
                    "the Reality private key must never reach a client"
                );
                assert_eq!(r.public_key.as_deref(), Some("PUB"));
            }
            _ => panic!("expected reality"),
        }
    }

    #[test]
    fn flow_is_dropped_off_tcp_and_unusable_rows_are_skipped() {
        let u = user();
        let ws = row(
            "vless",
            json!({ "kind": "ws", "path": "/" }),
            json!({ "kind": "none" }),
        );
        assert_eq!(build_proxy(ws, &u, "").unwrap().auth.flow, "");

        let mut no_host = row("vless", json!({ "kind": "tcp" }), json!({ "kind": "none" }));
        no_host.public_host = None;
        assert!(build_proxy(no_host, &u, "").is_none());
        assert!(build_proxy(
            row("nope", json!({ "kind": "tcp" }), json!({ "kind": "none" })),
            &u,
            ""
        )
        .is_none());

        let mut by_port = row(
            "trojan",
            json!({ "kind": "tcp" }),
            json!({ "kind": "none" }),
        );
        by_port.public_port = None;
        let p = build_proxy(by_port, &u, "secret").unwrap();
        assert_eq!((p.port, p.auth.password.as_str()), (8443, "secret"));
    }

    #[test]
    fn duplicate_names_get_suffixes() {
        let u = user();
        let mk = || {
            build_proxy(
                row("vless", json!({ "kind": "tcp" }), json!({ "kind": "none" })),
                &u,
                "",
            )
            .unwrap()
        };
        let mut v = vec![mk(), mk(), mk()];
        dedupe_names(&mut v);
        let names: Vec<&str> = v.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["de-1 - in-1", "de-1 - in-1 #2", "de-1 - in-1 #3"]
        );
    }
}
