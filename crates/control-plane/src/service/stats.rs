//! Numbers for the dashboard.

use crate::{app::AppState, http::error::ApiError};
use chrono::{Duration, NaiveDate, Utc};
use serde::Serialize;
use std::{collections::HashMap, time::Instant};
use xray_common::time::{utc_day, utc_month_start};

#[derive(Debug, Default, Serialize)]
pub struct NodeCounts {
    pub total: i64,
    pub pending: i64,
    pub online: i64,
    pub degraded: i64,
    pub offline: i64,
    pub revoked: i64,
    /// Agents with a live control stream right now.
    pub connected: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct UserCounts {
    pub total: i64,
    pub active: i64,
    pub disabled: i64,
    pub expired: i64,
    pub traffic_exceeded: i64,
    /// Users seen with at least one live IP in the last 5 minutes.
    pub online_now: usize,
}

/// Billed bytes (with node multipliers). Daily buckets are UTC days, so "today" and
/// "yesterday" are calendar days rather than a rolling 24 h window.
#[derive(Debug, Default, Serialize)]
pub struct TrafficTotals {
    pub today_bytes: i64,
    pub yesterday_bytes: i64,
    pub month_bytes: i64,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub nodes: NodeCounts,
    pub users: UserCounts,
    pub traffic: TrafficTotals,
}

async fn counts(st: &AppState, table: &str) -> Result<HashMap<String, i64>, ApiError> {
    // `table` is one of two constants chosen by this module, never user input.
    let rows: Vec<(String, i64)> = sqlx::query_as(&format!(
        "SELECT status, COUNT(*) FROM {table} GROUP BY status"
    ))
    .fetch_all(&st.pool)
    .await?;
    Ok(rows.into_iter().collect())
}

pub async fn overview(st: &AppState) -> Result<Overview, ApiError> {
    let n = counts(st, "nodes").await?;
    let u = counts(st, "users").await?;
    let get = |m: &HashMap<String, i64>, k: &str| m.get(k).copied().unwrap_or(0);

    let now = Utc::now();
    let today = utc_day(now);
    let (today_b, yesterday_b, month_b): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(billed_bytes) FILTER (WHERE day = $1), 0)::bigint, \
                COALESCE(SUM(billed_bytes) FILTER (WHERE day = $2), 0)::bigint, \
                COALESCE(SUM(billed_bytes) FILTER (WHERE day >= $3), 0)::bigint \
         FROM node_user_traffic_daily WHERE day >= $4",
    )
    .bind(today)
    .bind(today - Duration::days(1))
    .bind(utc_month_start(now))
    .bind(utc_month_start(now).min(today - Duration::days(1)))
    .fetch_one(&st.pool)
    .await?;

    Ok(Overview {
        nodes: NodeCounts {
            total: n.values().sum(),
            pending: get(&n, "pending"),
            online: get(&n, "online"),
            degraded: get(&n, "degraded"),
            offline: get(&n, "offline"),
            revoked: get(&n, "revoked"),
            connected: st.hub.online_ids().len(),
        },
        users: UserCounts {
            total: u.values().sum(),
            active: get(&u, "active"),
            disabled: get(&u, "disabled"),
            expired: get(&u, "expired"),
            traffic_exceeded: get(&u, "traffic_exceeded"),
            online_now: st.devices.online_users(Instant::now()),
        },
        traffic: TrafficTotals {
            today_bytes: today_b,
            yesterday_bytes: yesterday_b,
            month_bytes: month_b,
        },
    })
}

#[derive(Debug, Serialize)]
pub struct DailyPoint {
    pub day: NaiveDate,
    pub uplink_bytes: i64,
    pub downlink_bytes: i64,
    pub billed_bytes: i64,
}

/// Last `days` UTC days (1-366) of traffic, oldest first; days without traffic are absent.
pub async fn daily(st: &AppState, days: i64) -> Result<Vec<DailyPoint>, ApiError> {
    let since = utc_day(Utc::now()) - Duration::days(days.clamp(1, 366) - 1);
    let rows: Vec<(NaiveDate, i64, i64, i64)> = sqlx::query_as(
        "SELECT day, SUM(uplink_bytes)::bigint, SUM(downlink_bytes)::bigint, SUM(billed_bytes)::bigint \
         FROM node_user_traffic_daily WHERE day >= $1 GROUP BY day ORDER BY day",
    )
    .bind(since)
    .fetch_all(&st.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(day, uplink_bytes, downlink_bytes, billed_bytes)| DailyPoint {
                day,
                uplink_bytes,
                downlink_bytes,
                billed_bytes,
            },
        )
        .collect())
}
