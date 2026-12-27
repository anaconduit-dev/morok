//! Users: create / update / delete, quota and expiry operations, bulk actions. Every change is
//! reconciled to the nodes through `UserSync::apply_change`.

use crate::{
    app::AppState,
    crypto::{keygen, secretbox::AAD_USER_SECRET},
    http::{error::ApiError, routes::double_option},
    repo::{
        self,
        views_admin::{self, UserFilter, UserView},
    },
    service::panel_settings,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::warn;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct UserSpec {
    pub username: String,
    /// 0 = unlimited.
    #[serde(default)]
    pub traffic_limit_bytes: i64,
    /// 0 = unlimited.
    #[serde(default)]
    pub max_devices: i32,
    pub expire_at: Option<DateTime<Utc>>,
    pub expire_in_days: Option<i64>,
    pub flow: Option<String>,
    pub telegram_id: Option<i64>,
    pub note: Option<String>,
    #[serde(default)]
    pub group_ids: Vec<Uuid>,
    /// Auto-generated when absent.
    pub vless_uuid: Option<Uuid>,
    /// Auto-generated when absent (`[A-Za-z0-9_-]{16,64}`).
    pub sub_token: Option<String>,
    /// trojan / shadowsocks password; auto-generated when absent.
    pub password: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UserPatch {
    pub username: Option<String>,
    pub traffic_limit_bytes: Option<i64>,
    pub max_devices: Option<i32>,
    #[serde(default, deserialize_with = "double_option")]
    pub expire_at: Option<Option<DateTime<Utc>>>,
    pub flow: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub telegram_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "double_option")]
    pub note: Option<Option<String>>,
    /// Replaces the whole set.
    pub group_ids: Option<Vec<Uuid>>,
    /// Only `active` or `disabled`; the other states are managed by the system.
    pub status: Option<String>,
}

// ---------- validation ----------

fn validate_username(u: &str) -> Result<(), ApiError> {
    if (1..=64).contains(&u.len()) && u.trim() == u && !u.chars().any(char::is_control) {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "username must be 1-64 printable characters without surrounding spaces",
        ))
    }
}

fn validate_flow(f: &str) -> Result<(), ApiError> {
    if matches!(f, "" | "xtls-rprx-vision") {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "flow must be empty or xtls-rprx-vision",
        ))
    }
}

fn validate_sub_token(t: &str) -> Result<(), ApiError> {
    if (16..=64).contains(&t.len())
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "sub_token must be 16-64 characters of [A-Za-z0-9_-]",
        ))
    }
}

fn validate_limits(limit: i64, devices: i32) -> Result<(), ApiError> {
    if limit < 0 {
        return Err(ApiError::bad_request("traffic_limit_bytes must be >= 0"));
    }
    if !(0..=1000).contains(&devices) {
        return Err(ApiError::bad_request("max_devices must be 0-1000"));
    }
    Ok(())
}

/// Status after an edit. Expired / over-quota users come back to `active` automatically when the
/// edit fixes the reason; `disabled` is sticky until explicitly enabled.
pub fn effective_status(
    current: &str,
    requested: Option<&str>,
    expire_at: Option<DateTime<Utc>>,
    limit: i64,
    used: i64,
    now: DateTime<Utc>,
) -> Result<String, ApiError> {
    let expired = expire_at.is_some_and(|e| e <= now);
    let over = limit > 0 && used >= limit;
    match requested {
        Some("disabled") => Ok("disabled".into()),
        Some("active") if expired => Err(ApiError::bad_request(
            "cannot activate: expire_at is in the past",
        )),
        Some("active") if over => Err(ApiError::bad_request(
            "cannot activate: traffic limit reached (reset the traffic or raise the limit)",
        )),
        Some("active") => Ok("active".into()),
        Some(_) => Err(ApiError::bad_request(
            "status can only be set to active or disabled",
        )),
        None => Ok(match current {
            "disabled" => "disabled",
            _ if expired => "expired",
            _ if over => "traffic_exceeded",
            _ => "active",
        }
        .into()),
    }
}

// ---------- helpers ----------

async fn ensure_groups_exist(st: &AppState, ids: &[Uuid]) -> Result<(), ApiError> {
    let unique: std::collections::HashSet<&Uuid> = ids.iter().collect();
    let found: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM access_groups WHERE id = ANY($1)")
        .bind(ids)
        .fetch_one(&st.pool)
        .await?;
    if found as usize != unique.len() {
        return Err(ApiError::bad_request("some group_ids do not exist"));
    }
    Ok(())
}

/// Captures what a change must reconcile: the user's Xray email and every inbound it could be on.
async fn begin_change(st: &AppState, id: Uuid) -> Result<(String, Vec<(Uuid, String)>), ApiError> {
    let email = repo::users::xray_email(&st.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("user"))?;
    let before = repo::users::load_user_targets_any(&st.pool, id).await?;
    Ok((email, before))
}

async fn finish_change(st: &AppState, id: Uuid, email: &str, before: Vec<(Uuid, String)>) {
    if let Err(e) = st.user_sync.apply_change(id, email, before).await {
        warn!(user = %id, "pushing user change to nodes failed: {e:#}");
    }
}

pub async fn get(st: &AppState, id: Uuid) -> Result<UserView, ApiError> {
    let base = panel_settings::sub_link_base(st).await?;
    views_admin::get_user(&st.pool, &base, id)
        .await?
        .ok_or_else(|| ApiError::not_found("user"))
}

pub async fn list(
    st: &AppState,
    f: &UserFilter,
    limit: i64,
    offset: i64,
) -> Result<(Vec<UserView>, i64), ApiError> {
    let base = panel_settings::sub_link_base(st).await?;
    Ok(views_admin::list_users(&st.pool, &base, f, limit, offset).await?)
}

// ---------- create / update / delete ----------

pub async fn create(st: &AppState, actor: &str, spec: UserSpec) -> Result<UserView, ApiError> {
    validate_username(&spec.username)?;
    validate_limits(spec.traffic_limit_bytes, spec.max_devices)?;
    let flow = spec
        .flow
        .clone()
        .unwrap_or_else(|| "xtls-rprx-vision".to_owned());
    validate_flow(&flow)?;
    if spec.expire_at.is_some() && spec.expire_in_days.is_some() {
        return Err(ApiError::bad_request(
            "use either expire_at or expire_in_days",
        ));
    }
    let expire_at = match (spec.expire_at, spec.expire_in_days) {
        (Some(t), _) => Some(t),
        (None, Some(d)) if (1..=36_500).contains(&d) => Some(Utc::now() + Duration::days(d)),
        (None, Some(_)) => return Err(ApiError::bad_request("expire_in_days must be 1-36500")),
        (None, None) => None,
    };
    if expire_at.is_some_and(|e| e <= Utc::now()) {
        return Err(ApiError::bad_request("expire_at must be in the future"));
    }
    let sub_token = match &spec.sub_token {
        Some(t) => {
            validate_sub_token(t)?;
            t.clone()
        }
        None => keygen::sub_token()?,
    };
    let secret = match &spec.password {
        Some(p) if p.len() >= 8 => p.clone(),
        Some(_) => {
            return Err(ApiError::bad_request(
                "password must be at least 8 characters",
            ))
        }
        None => keygen::password(18)?,
    };
    ensure_groups_exist(st, &spec.group_ids).await?;

    let mut tx = st.pool.begin().await?;
    let (id, email): (Uuid, String) = sqlx::query_as(
        "INSERT INTO users (username, vless_uuid, credential_secret, flow, sub_token, telegram_id, \
         traffic_limit_bytes, max_devices, expire_at, note) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         RETURNING id, xray_email",
    )
    .bind(&spec.username)
    .bind(spec.vless_uuid.unwrap_or_else(Uuid::new_v4))
    .bind(st.secrets.seal_str(&secret, AAD_USER_SECRET)?)
    .bind(&flow)
    .bind(&sub_token)
    .bind(spec.telegram_id)
    .bind(spec.traffic_limit_bytes)
    .bind(spec.max_devices)
    .bind(expire_at)
    .bind(&spec.note)
    .fetch_one(&mut *tx)
    .await?;
    for group in &spec.group_ids {
        sqlx::query("INSERT INTO user_access_groups (user_id, group_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(group)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    finish_change(st, id, &email, Vec::new()).await;
    repo::audit::record(
        &st.pool,
        actor,
        "user.create",
        "user",
        &id.to_string(),
        json!({ "username": spec.username }),
    )
    .await;
    get(st, id).await
}

pub async fn update(
    st: &AppState,
    actor: &str,
    id: Uuid,
    patch: UserPatch,
) -> Result<UserView, ApiError> {
    let current = get(st, id).await?;
    let row = &current.row;
    let (email, before) = begin_change(st, id).await?;

    let username = patch
        .username
        .clone()
        .unwrap_or_else(|| row.username.clone());
    validate_username(&username)?;
    let limit = patch.traffic_limit_bytes.unwrap_or(row.traffic_limit_bytes);
    let devices = patch.max_devices.unwrap_or(row.max_devices);
    validate_limits(limit, devices)?;
    let flow = patch.flow.clone().unwrap_or_else(|| row.flow.clone());
    validate_flow(&flow)?;
    let expire_at = patch.expire_at.unwrap_or(row.expire_at);
    let telegram_id = patch.telegram_id.unwrap_or(row.telegram_id);
    let note = patch.note.clone().unwrap_or_else(|| row.note.clone());
    let status = effective_status(
        &row.status,
        patch.status.as_deref(),
        expire_at,
        limit,
        row.used_bytes,
        Utc::now(),
    )?;
    if let Some(groups) = &patch.group_ids {
        ensure_groups_exist(st, groups).await?;
    }

    let mut tx = st.pool.begin().await?;
    sqlx::query(
        "UPDATE users SET username = $2, traffic_limit_bytes = $3, max_devices = $4, expire_at = $5, flow = $6, \
         telegram_id = $7, note = $8, status = $9, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&username)
    .bind(limit)
    .bind(devices)
    .bind(expire_at)
    .bind(&flow)
    .bind(telegram_id)
    .bind(&note)
    .bind(&status)
    .execute(&mut *tx)
    .await?;
    if let Some(groups) = &patch.group_ids {
        sqlx::query("DELETE FROM user_access_groups WHERE user_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for group in groups {
            sqlx::query("INSERT INTO user_access_groups (user_id, group_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
                .bind(id)
                .bind(group)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;

    finish_change(st, id, &email, before).await;
    repo::audit::record(
        &st.pool,
        actor,
        "user.update",
        "user",
        &id.to_string(),
        json!({ "status": status }),
    )
    .await;
    get(st, id).await
}

pub async fn delete(st: &AppState, actor: &str, id: Uuid) -> Result<(), ApiError> {
    let (email, before) = begin_change(st, id).await?;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(&st.pool)
        .await?;
    // The user row is gone, so `desired` is empty and everything in `before` is removed.
    finish_change(st, id, &email, before).await;
    repo::audit::record(
        &st.pool,
        actor,
        "user.delete",
        "user",
        &id.to_string(),
        json!({ "email": email }),
    )
    .await;
    Ok(())
}

// ---------- quota / expiry / status operations ----------

pub async fn reset_traffic(st: &AppState, actor: &str, id: Uuid) -> Result<UserView, ApiError> {
    let (email, before) = begin_change(st, id).await?;
    sqlx::query(
        "UPDATE users SET used_bytes = 0, traffic_reset_at = now(), updated_at = now(), \
         status = CASE WHEN status = 'traffic_exceeded' THEN 'active' ELSE status END WHERE id = $1",
    )
    .bind(id)
    .execute(&st.pool)
    .await?;
    finish_change(st, id, &email, before).await;
    repo::audit::record(
        &st.pool,
        actor,
        "user.reset_traffic",
        "user",
        &id.to_string(),
        json!({}),
    )
    .await;
    get(st, id).await
}

/// Adds `days` to the expiry (from now if already expired). Users without an expiry are unchanged.
pub async fn extend(st: &AppState, actor: &str, id: Uuid, days: i64) -> Result<UserView, ApiError> {
    if !(1..=3650).contains(&days) {
        return Err(ApiError::bad_request("days must be 1-3650"));
    }
    let (email, before) = begin_change(st, id).await?;
    sqlx::query(
        "UPDATE users SET \
           status = CASE WHEN status = 'expired' AND expire_at IS NOT NULL THEN 'active' ELSE status END, \
           expire_at = CASE WHEN expire_at IS NULL THEN NULL ELSE GREATEST(expire_at, now()) + make_interval(days => $2::int) END, \
           updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(days as i32)
    .execute(&st.pool)
    .await?;
    finish_change(st, id, &email, before).await;
    repo::audit::record(
        &st.pool,
        actor,
        "user.extend",
        "user",
        &id.to_string(),
        json!({ "days": days }),
    )
    .await;
    get(st, id).await
}

pub async fn set_enabled(
    st: &AppState,
    actor: &str,
    id: Uuid,
    enabled: bool,
) -> Result<UserView, ApiError> {
    let current = get(st, id).await?;
    let (email, before) = begin_change(st, id).await?;
    let status = effective_status(
        &current.row.status,
        Some(if enabled { "active" } else { "disabled" }),
        current.row.expire_at,
        current.row.traffic_limit_bytes,
        current.row.used_bytes,
        Utc::now(),
    )?;
    sqlx::query("UPDATE users SET status = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(&status)
        .execute(&st.pool)
        .await?;
    finish_change(st, id, &email, before).await;
    repo::audit::record(
        &st.pool,
        actor,
        if enabled {
            "user.enable"
        } else {
            "user.disable"
        },
        "user",
        &id.to_string(),
        json!({}),
    )
    .await;
    get(st, id).await
}

/// New vless/vmess id and password. Existing client configs stop working.
pub async fn rotate_credentials(
    st: &AppState,
    actor: &str,
    id: Uuid,
) -> Result<UserView, ApiError> {
    let (email, before) = begin_change(st, id).await?;
    let secret = st
        .secrets
        .seal_str(&keygen::password(18)?, AAD_USER_SECRET)?;
    sqlx::query("UPDATE users SET vless_uuid = $2, credential_secret = $3, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(Uuid::new_v4())
        .bind(secret)
        .execute(&st.pool)
        .await?;
    finish_change(st, id, &email, before).await;
    repo::audit::record(
        &st.pool,
        actor,
        "user.rotate_credentials",
        "user",
        &id.to_string(),
        json!({}),
    )
    .await;
    get(st, id).await
}

/// New subscription link; the old one stops working immediately.
pub async fn rotate_sub_token(st: &AppState, actor: &str, id: Uuid) -> Result<UserView, ApiError> {
    get(st, id).await?;
    sqlx::query("UPDATE users SET sub_token = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(keygen::sub_token()?)
        .execute(&st.pool)
        .await?;
    repo::audit::record(
        &st.pool,
        actor,
        "user.rotate_sub_token",
        "user",
        &id.to_string(),
        json!({}),
    )
    .await;
    get(st, id).await
}

// ---------- bulk ----------

#[derive(Debug, Deserialize)]
pub struct BulkRequest {
    pub user_ids: Vec<Uuid>,
    /// `reset_traffic`, `enable`, `disable`, `extend`, `delete`, `rotate_sub_token`.
    pub action: String,
    /// Required for `extend`.
    pub days: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct BulkFailure {
    pub id: Uuid,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct BulkResult {
    pub processed: usize,
    pub failed: Vec<BulkFailure>,
}

pub async fn bulk(st: &AppState, actor: &str, req: BulkRequest) -> Result<BulkResult, ApiError> {
    if req.user_ids.is_empty() || req.user_ids.len() > 1000 {
        return Err(ApiError::bad_request("user_ids must contain 1-1000 ids"));
    }
    if !matches!(
        req.action.as_str(),
        "reset_traffic" | "enable" | "disable" | "extend" | "delete" | "rotate_sub_token"
    ) {
        return Err(ApiError::bad_request(format!(
            "unknown action {:?}",
            req.action
        )));
    }
    if req.action == "extend" && req.days.is_none() {
        return Err(ApiError::bad_request("extend needs days"));
    }

    let mut result = BulkResult {
        processed: 0,
        failed: Vec::new(),
    };
    for id in req.user_ids {
        let outcome = match req.action.as_str() {
            "reset_traffic" => reset_traffic(st, actor, id).await.map(|_| ()),
            "enable" => set_enabled(st, actor, id, true).await.map(|_| ()),
            "disable" => set_enabled(st, actor, id, false).await.map(|_| ()),
            "extend" => extend(st, actor, id, req.days.unwrap_or(0))
                .await
                .map(|_| ()),
            "delete" => delete(st, actor, id).await,
            _ => rotate_sub_token(st, actor, id).await.map(|_| ()),
        };
        match outcome {
            Ok(()) => result.processed += 1,
            Err(e) => result.failed.push(BulkFailure {
                id,
                error: e.message,
            }),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    #[test]
    fn status_recovers_when_the_reason_is_fixed() {
        let n = now();
        let future = Some(n + Duration::days(5));
        let past = Some(n - Duration::days(1));
        let s = |cur, req, exp, lim, used| effective_status(cur, req, exp, lim, used, n).unwrap();

        assert_eq!(
            s("expired", None, future, 0, 0),
            "active",
            "extended expiry reactivates"
        );
        assert_eq!(
            s("traffic_exceeded", None, None, 1000, 10),
            "active",
            "raised limit reactivates"
        );
        assert_eq!(s("active", None, past, 0, 0), "expired");
        assert_eq!(s("active", None, None, 10, 10), "traffic_exceeded");
        assert_eq!(
            s("disabled", None, future, 0, 0),
            "disabled",
            "disabled is sticky"
        );
        assert_eq!(s("active", Some("disabled"), None, 0, 0), "disabled");
        assert_eq!(s("disabled", Some("active"), future, 0, 0), "active");
    }

    #[test]
    fn invalid_activation_is_refused() {
        let n = now();
        let past = Some(n - Duration::days(1));
        assert!(effective_status("disabled", Some("active"), past, 0, 0, n).is_err());
        assert!(effective_status("disabled", Some("active"), None, 10, 10, n).is_err());
        assert!(effective_status("active", Some("expired"), None, 0, 0, n).is_err());
    }

    #[test]
    fn field_validation() {
        assert!(validate_username("alice").is_ok());
        assert!(validate_username(" alice").is_err());
        assert!(validate_username("").is_err());
        assert!(validate_username("a\nb").is_err());
        assert!(validate_sub_token("abcdefghijklmnop").is_ok());
        assert!(validate_sub_token("short").is_err());
        assert!(validate_sub_token("has space has space!").is_err());
        assert!(validate_flow("xtls-rprx-vision").is_ok());
        assert!(validate_flow("other").is_err());
        assert!(validate_limits(-1, 0).is_err());
        assert!(validate_limits(0, 1001).is_err());
    }
}
