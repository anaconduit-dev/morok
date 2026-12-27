//! Read models for groups, users and the audit log.

use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

// ---------- groups ----------

#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct GroupView {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub inbound_ids: Vec<Uuid>,
    pub user_count: i64,
}

const GROUP_SQL: &str = "\
SELECT g.id, g.name, g.description, g.created_at, \
       COALESCE(array_agg(DISTINCT agi.inbound_id) FILTER (WHERE agi.inbound_id IS NOT NULL), '{}'::uuid[]) AS inbound_ids, \
       (SELECT COUNT(*) FROM user_access_groups ug WHERE ug.group_id = g.id) AS user_count \
FROM access_groups g LEFT JOIN access_group_inbounds agi ON agi.group_id = g.id";

pub async fn list_groups(pool: &PgPool) -> Result<Vec<GroupView>> {
    Ok(
        sqlx::query_as(&format!("{GROUP_SQL} GROUP BY g.id ORDER BY g.name"))
            .fetch_all(pool)
            .await?,
    )
}

pub async fn get_group(pool: &PgPool, id: Uuid) -> Result<Option<GroupView>> {
    Ok(
        sqlx::query_as(&format!("{GROUP_SQL} WHERE g.id = $1 GROUP BY g.id"))
            .bind(id)
            .fetch_optional(pool)
            .await?,
    )
}

// ---------- users ----------

#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct UserRow {
    pub id: Uuid,
    pub username: String,
    pub xray_email: String,
    pub vless_uuid: Uuid,
    pub flow: String,
    pub sub_token: String,
    pub telegram_id: Option<i64>,
    pub traffic_limit_bytes: i64,
    pub used_bytes: i64,
    pub traffic_reset_at: Option<DateTime<Utc>>,
    pub max_devices: i32,
    pub expire_at: Option<DateTime<Utc>>,
    pub status: String,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct UserView {
    #[serde(flatten)]
    pub row: UserRow,
    pub group_ids: Vec<Uuid>,
    pub sub_url: String,
}

const USER_COLS: &str = "u.id, u.username, u.xray_email, u.vless_uuid, u.flow, u.sub_token, u.telegram_id, \
    u.traffic_limit_bytes, u.used_bytes, u.traffic_reset_at, u.max_devices, u.expire_at, u.status, u.note, \
    u.created_at, u.updated_at";

#[derive(Debug, Default)]
pub struct UserFilter {
    pub search: Option<String>,
    pub status: Option<String>,
    pub group_id: Option<Uuid>,
}

const USER_FILTER_SQL: &str = "\
WHERE ($1::text IS NULL OR u.username ILIKE '%' || $1 || '%' OR u.vless_uuid::text = $1 \
       OR u.telegram_id::text = $1 OR u.xray_email = $1) \
  AND ($2::text IS NULL OR u.status = $2) \
  AND ($3::uuid IS NULL OR EXISTS (SELECT 1 FROM user_access_groups g WHERE g.user_id = u.id AND g.group_id = $3))";

/// `sub_link_base` is `<SUB_BASE_URL>/<subscription path>`; the user's token is appended to it.
pub async fn attach_groups(
    pool: &PgPool,
    sub_link_base: &str,
    rows: Vec<UserRow>,
) -> Result<Vec<UserView>> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let pairs: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT user_id, group_id FROM user_access_groups WHERE user_id = ANY($1) ORDER BY group_id")
            .bind(&ids)
            .fetch_all(pool)
            .await?;
    let mut by_user: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (u, g) in pairs {
        by_user.entry(u).or_default().push(g);
    }
    let base = sub_link_base.trim_end_matches('/');
    Ok(rows
        .into_iter()
        .map(|row| UserView {
            group_ids: by_user.remove(&row.id).unwrap_or_default(),
            sub_url: format!("{base}/{}", row.sub_token),
            row,
        })
        .collect())
}

pub async fn list_users(
    pool: &PgPool,
    sub_link_base: &str,
    f: &UserFilter,
    limit: i64,
    offset: i64,
) -> Result<(Vec<UserView>, i64)> {
    let total: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM users u {USER_FILTER_SQL}"))
        .bind(&f.search)
        .bind(&f.status)
        .bind(f.group_id)
        .fetch_one(pool)
        .await?;
    let rows: Vec<UserRow> = sqlx::query_as(&format!(
        "SELECT {USER_COLS} FROM users u {USER_FILTER_SQL} ORDER BY u.created_at DESC, u.id LIMIT $4 OFFSET $5"
    ))
    .bind(&f.search)
    .bind(&f.status)
    .bind(f.group_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    Ok((attach_groups(pool, sub_link_base, rows).await?, total))
}

pub async fn get_user(pool: &PgPool, sub_link_base: &str, id: Uuid) -> Result<Option<UserView>> {
    let row: Option<UserRow> =
        sqlx::query_as(&format!("SELECT {USER_COLS} FROM users u WHERE u.id = $1"))
            .bind(id)
            .fetch_optional(pool)
            .await?;
    match row {
        Some(r) => Ok(attach_groups(pool, sub_link_base, vec![r]).await?.pop()),
        None => Ok(None),
    }
}

// ---------- audit ----------

#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct AuditRow {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub actor: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<String>,
    pub details: Value,
}

pub async fn list_audit(
    pool: &PgPool,
    entity_type: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AuditRow>> {
    Ok(sqlx::query_as(
        "SELECT id, at, actor, action, entity_type, entity_id, details FROM audit_logs \
         WHERE ($1::text IS NULL OR entity_type = $1) ORDER BY id DESC LIMIT $2 OFFSET $3",
    )
    .bind(entity_type)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?)
}
