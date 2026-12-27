//! Applies an agent's `TrafficBatch`: de-duplicate, apply the node multiplier, update the daily
//! table and users' used traffic, and flip users over the limit to `traffic_exceeded`.

use anyhow::Result;
use sqlx::PgPool;
use std::collections::BTreeMap;
use uuid::Uuid;
use xray_common::{
    proto::xrayctl::v1::{TrafficBatch, TrafficEntry},
    time::utc_day,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregated {
    pub email: String,
    pub up: i64,
    pub down: i64,
    /// `(up + down) * multiplier`, rounded.
    pub billed: i64,
}

fn to_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

/// Merges duplicate emails and applies the multiplier. Pure.
pub fn aggregate(entries: &[TrafficEntry], multiplier: f64) -> Vec<Aggregated> {
    let mut per_user: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    for e in entries {
        let slot = per_user.entry(e.email.as_str()).or_default();
        slot.0 = slot.0.saturating_add(to_i64(e.uplink_bytes));
        slot.1 = slot.1.saturating_add(to_i64(e.downlink_bytes));
    }
    per_user
        .into_iter()
        .map(|(email, (up, down))| {
            let raw = up.saturating_add(down);
            let billed = (raw as f64 * multiplier).round();
            Aggregated {
                email: email.to_owned(),
                up,
                down,
                billed: if billed >= i64::MAX as f64 {
                    i64::MAX
                } else {
                    billed as i64
                },
            }
        })
        .collect()
}

const APPLY_SQL: &str = "\
WITH input AS (
    SELECT * FROM UNNEST($1::text[], $2::bigint[], $3::bigint[], $4::bigint[]) AS t(email, up, down, billed)
), matched AS (
    SELECT u.id AS user_id, i.up, i.down, i.billed FROM input i JOIN users u ON u.xray_email = i.email
), daily AS (
    INSERT INTO node_user_traffic_daily (node_id, user_id, day, uplink_bytes, downlink_bytes, billed_bytes)
    SELECT $5::uuid, m.user_id, $6::date, m.up, m.down, m.billed FROM matched m
    ON CONFLICT (node_id, user_id, day) DO UPDATE SET
        uplink_bytes   = node_user_traffic_daily.uplink_bytes   + EXCLUDED.uplink_bytes,
        downlink_bytes = node_user_traffic_daily.downlink_bytes + EXCLUDED.downlink_bytes,
        billed_bytes   = node_user_traffic_daily.billed_bytes   + EXCLUDED.billed_bytes
)
UPDATE users SET used_bytes = users.used_bytes + m.billed, updated_at = now()
FROM matched m WHERE users.id = m.user_id";

/// Returns the ids of users that just crossed their limit (the caller removes them from nodes).
/// A duplicate batch (same node, id and window) changes nothing and returns an empty list.
pub async fn ingest(pool: &PgPool, node_id: Uuid, batch: &TrafficBatch) -> Result<Vec<Uuid>> {
    let (window_start, window_end) = batch
        .entries
        .first()
        .map_or((0, 0), |e| (e.window_start_unix, e.window_end_unix));

    let mut tx = pool.begin().await?;
    let inserted = sqlx::query(
        "INSERT INTO node_traffic_batches_seen (node_id, batch_id, window_start, window_end) \
         VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
    )
    .bind(node_id)
    .bind(to_i64(batch.batch_id))
    .bind(window_start)
    .bind(window_end)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if inserted == 0 || batch.entries.is_empty() {
        tx.commit().await?;
        return Ok(Vec::new());
    }

    let multiplier: f64 = sqlx::query_scalar("SELECT traffic_multiplier FROM nodes WHERE id = $1")
        .bind(node_id)
        .fetch_one(&mut *tx)
        .await?;
    let rows = aggregate(&batch.entries, multiplier);
    let emails: Vec<String> = rows.iter().map(|r| r.email.clone()).collect();
    let ups: Vec<i64> = rows.iter().map(|r| r.up).collect();
    let downs: Vec<i64> = rows.iter().map(|r| r.down).collect();
    let billed: Vec<i64> = rows.iter().map(|r| r.billed).collect();
    let day = chrono::DateTime::from_timestamp(window_end, 0)
        .map(utc_day)
        .unwrap_or_else(|| utc_day(chrono::Utc::now()));

    sqlx::query(APPLY_SQL)
        .bind(&emails)
        .bind(&ups)
        .bind(&downs)
        .bind(&billed)
        .bind(node_id)
        .bind(day)
        .execute(&mut *tx)
        .await?;

    let exceeded: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE users SET status = 'traffic_exceeded', updated_at = now() \
         WHERE xray_email = ANY($1) AND status = 'active' AND traffic_limit_bytes > 0 \
           AND used_bytes >= traffic_limit_bytes RETURNING id",
    )
    .bind(&emails)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(exceeded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(email: &str, up: u64, down: u64) -> TrafficEntry {
        TrafficEntry {
            email: email.into(),
            uplink_bytes: up,
            downlink_bytes: down,
            window_start_unix: 0,
            window_end_unix: 10,
        }
    }

    #[test]
    fn merges_duplicates_and_applies_multiplier() {
        let rows = aggregate(
            &[entry("a", 100, 50), entry("b", 1, 1), entry("a", 10, 0)],
            2.0,
        );
        assert_eq!(
            rows,
            vec![
                Aggregated {
                    email: "a".into(),
                    up: 110,
                    down: 50,
                    billed: 320
                },
                Aggregated {
                    email: "b".into(),
                    up: 1,
                    down: 1,
                    billed: 4
                },
            ]
        );
    }

    #[test]
    fn fractional_multiplier_rounds_and_huge_values_saturate() {
        assert_eq!(aggregate(&[entry("a", 3, 0)], 0.5)[0].billed, 2); // 1.5 -> 2
        let huge = aggregate(&[entry("a", u64::MAX, u64::MAX)], 10.0);
        assert_eq!(huge[0].billed, i64::MAX);
    }
}
