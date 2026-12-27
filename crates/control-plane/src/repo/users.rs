//! Which users exist on which inbound, and the credentials Xray needs for them.

use crate::crypto::secretbox::{SecretBox, AAD_USER_SECRET};
use anyhow::Result;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;
use xray_common::{
    proto::xrayctl::v1::{
        xray_user::Credential, ShadowsocksCredential, TrojanCredential, VlessCredential,
        VmessCredential, XrayUser,
    },
    types::ProxyProtocol,
};

/// A user bound to an inbound through an access group (row of the shared SELECT).
#[derive(sqlx::FromRow)]
struct Assignment {
    user_id: Uuid,
    xray_email: String,
    vless_uuid: Uuid,
    credential_secret: String,
    flow: String,
    max_devices: i32,
    node_id: Uuid,
    tag: String,
    protocol: String,
    transport: Value,
    protocol_settings: Value,
}

/// Active, unexpired users with access to enabled inbounds.
const ASSIGNMENTS: &str = "\
SELECT DISTINCT u.id AS user_id, u.xray_email, u.vless_uuid, u.credential_secret, u.flow, u.max_devices, \
       ni.node_id, ni.tag, ni.protocol, ni.transport, ni.protocol_settings \
FROM users u \
JOIN user_access_groups uag ON uag.user_id = u.id \
JOIN access_group_inbounds agi ON agi.group_id = uag.group_id \
JOIN node_inbounds ni ON ni.id = agi.inbound_id \
WHERE ni.enabled AND u.status = 'active' AND (u.expire_at IS NULL OR u.expire_at > now())";

fn is_tcp(transport: &Value) -> bool {
    transport.get("kind").and_then(Value::as_str) == Some("tcp")
}

/// Pure credential mapping; `secret` is the decrypted `credential_secret`.
fn build(a: &Assignment, secret: &str) -> Result<XrayUser> {
    let protocol = a.protocol.parse::<ProxyProtocol>()?;
    let credential = match protocol {
        ProxyProtocol::Vless => Credential::Vless(VlessCredential {
            id: a.vless_uuid.to_string(),
            // XTLS flows only work on raw TCP; other transports must send an empty flow.
            flow: if is_tcp(&a.transport) {
                a.flow.clone()
            } else {
                String::new()
            },
            encryption: "none".into(),
        }),
        ProxyProtocol::Vmess => Credential::Vmess(VmessCredential {
            id: a.vless_uuid.to_string(),
        }),
        ProxyProtocol::Trojan => Credential::Trojan(TrojanCredential {
            password: secret.to_owned(),
        }),
        ProxyProtocol::Shadowsocks => Credential::Shadowsocks(ShadowsocksCredential {
            password: secret.to_owned(),
            cipher: a
                .protocol_settings
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("aes-256-gcm")
                .to_owned(),
        }),
    };
    Ok(XrayUser {
        user_id: a.user_id.to_string(),
        email: a.xray_email.clone(),
        inbound_tag: a.tag.clone(),
        level: 0,
        max_devices: u32::try_from(a.max_devices).unwrap_or(0),
        credential: Some(credential),
    })
}

fn convert(secrets: &SecretBox, rows: Vec<Assignment>) -> Result<Vec<(Uuid, XrayUser)>> {
    rows.iter()
        .map(|a| {
            let secret = secrets.open_str(&a.credential_secret, AAD_USER_SECRET)?;
            Ok((a.node_id, build(a, &secret)?))
        })
        .collect()
}

/// Desired user set of one node (what a `FullUserSync` carries).
pub async fn load_node_users(
    pool: &PgPool,
    secrets: &SecretBox,
    node_id: Uuid,
) -> Result<Vec<XrayUser>> {
    let rows = sqlx::query_as::<_, Assignment>(&format!(
        "{ASSIGNMENTS} AND ni.node_id = $1 ORDER BY u.xray_email, ni.tag"
    ))
    .bind(node_id)
    .fetch_all(pool)
    .await?;
    Ok(convert(secrets, rows)?
        .into_iter()
        .map(|(_, u)| u)
        .collect())
}

/// Where one user should currently exist: `(node_id, user-on-inbound)` pairs.
pub async fn load_user_assignments(
    pool: &PgPool,
    secrets: &SecretBox,
    user_id: Uuid,
) -> Result<Vec<(Uuid, XrayUser)>> {
    let rows =
        sqlx::query_as::<_, Assignment>(&format!("{ASSIGNMENTS} AND u.id = $1 ORDER BY ni.tag"))
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    convert(secrets, rows)
}

/// Every inbound `(node_id, tag)` in the system, used to remove a user everywhere
/// (REMOVE is idempotent on the agent).
pub async fn all_inbound_targets(pool: &PgPool) -> Result<Vec<(Uuid, String)>> {
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT node_id, tag FROM node_inbounds ORDER BY node_id, tag")
            .fetch_all(pool)
            .await?;
    Ok(rows)
}

/// Every `(node_id, inbound tag)` the user is entitled to through its groups, regardless of the
/// user's status or expiry (used to remove inactive users).
pub async fn load_user_targets_any(pool: &PgPool, user_id: Uuid) -> Result<Vec<(Uuid, String)>> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT ni.node_id, ni.tag FROM user_access_groups uag \
         JOIN access_group_inbounds agi ON agi.group_id = uag.group_id \
         JOIN node_inbounds ni ON ni.id = agi.inbound_id WHERE uag.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn xray_email(pool: &PgPool, user_id: Uuid) -> Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT xray_email FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn assignment(protocol: &str, transport: Value, settings: Value) -> Assignment {
        Assignment {
            user_id: Uuid::new_v4(),
            xray_email: "u-abc".into(),
            vless_uuid: Uuid::new_v4(),
            credential_secret: String::new(),
            flow: "xtls-rprx-vision".into(),
            max_devices: 3,
            node_id: Uuid::new_v4(),
            tag: "in".into(),
            protocol: protocol.into(),
            transport,
            protocol_settings: settings,
        }
    }

    #[test]
    fn vless_flow_only_on_tcp() {
        let tcp = build(&assignment("vless", json!({"kind":"tcp"}), json!({})), "").unwrap();
        let Some(Credential::Vless(c)) = tcp.credential else {
            panic!()
        };
        assert_eq!(c.flow, "xtls-rprx-vision");
        assert_eq!(tcp.max_devices, 3);

        let ws = build(
            &assignment("vless", json!({"kind":"ws","path":"/"}), json!({})),
            "",
        )
        .unwrap();
        let Some(Credential::Vless(c)) = ws.credential else {
            panic!()
        };
        assert_eq!(c.flow, "");
    }

    #[test]
    fn password_protocols() {
        let t = build(
            &assignment("trojan", json!({"kind":"tcp"}), json!({})),
            "pw",
        )
        .unwrap();
        assert!(matches!(t.credential, Some(Credential::Trojan(ref c)) if c.password == "pw"));
        let s = build(
            &assignment(
                "shadowsocks",
                json!({"kind":"tcp"}),
                json!({"method":"chacha20-poly1305"}),
            ),
            "pw",
        )
        .unwrap();
        assert!(
            matches!(s.credential, Some(Credential::Shadowsocks(ref c)) if c.cipher == "chacha20-poly1305")
        );
        assert!(build(&assignment("nope", json!({}), json!({})), "").is_err());
    }
}
