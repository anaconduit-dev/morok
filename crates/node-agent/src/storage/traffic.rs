use super::Store;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sqlx::Row;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredEntry {
    pub email: String,
    pub up: u64,
    pub down: u64,
}

#[derive(Debug, Clone)]
pub struct PendingBatch {
    pub id: u64,
    pub window_start: i64,
    pub window_end: i64,
    pub entries: Vec<StoredEntry>,
}

impl Store {
    /// Persists a traffic delta; returns its batch id.
    pub async fn insert_batch(
        &self,
        window_start: i64,
        window_end: i64,
        entries: &[StoredEntry],
    ) -> Result<u64> {
        let json = serde_json::to_string(entries)?;
        let res = sqlx::query(
            "INSERT INTO traffic_batches (window_start, window_end, entries) VALUES (?, ?, ?)",
        )
        .bind(window_start)
        .bind(window_end)
        .bind(json)
        .execute(&self.pool)
        .await?;
        Ok(res.last_insert_rowid() as u64)
    }

    /// Oldest unacknowledged batches first.
    pub async fn pending_batches(&self, limit: i64) -> Result<Vec<PendingBatch>> {
        let rows = sqlx::query(
            "SELECT id, window_start, window_end, entries FROM traffic_batches \
             ORDER BY id LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let entries: String = row.try_get("entries")?;
            out.push(PendingBatch {
                id: row.try_get::<i64, _>("id")? as u64,
                window_start: row.try_get("window_start")?,
                window_end: row.try_get("window_end")?,
                entries: serde_json::from_str(&entries)?,
            });
        }
        Ok(out)
    }

    /// Called after the panel acknowledged the batch.
    pub async fn delete_batch(&self, id: u64) -> Result<()> {
        sqlx::query("DELETE FROM traffic_batches WHERE id = ?")
            .bind(id as i64)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn batches_are_ordered_and_deleted_on_ack() {
        let store = Store::open_memory().await.unwrap();
        let e = |n: &str| StoredEntry {
            email: n.into(),
            up: 1,
            down: 2,
        };
        let a = store.insert_batch(10, 20, &[e("a")]).await.unwrap();
        let b = store.insert_batch(20, 30, &[e("b")]).await.unwrap();
        assert!(b > a);

        let pending = store.pending_batches(10).await.unwrap();
        assert_eq!(pending.iter().map(|p| p.id).collect::<Vec<_>>(), vec![a, b]);
        assert_eq!(pending[0].entries, vec![e("a")]);

        store.delete_batch(a).await.unwrap();
        assert_eq!(store.pending_batches(10).await.unwrap().len(), 1);

        // ids are not reused after deletion
        store.delete_batch(b).await.unwrap();
        let c = store.insert_batch(30, 40, &[e("c")]).await.unwrap();
        assert!(c > b);
    }
}
