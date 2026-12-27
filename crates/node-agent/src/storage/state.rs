use super::Store;
use anyhow::Result;
use sqlx::{Row, SqliteConnection};

pub(super) const KEY_SEQ: &str = "last_sequence_id";
const KEY_REV: &str = "config_revision";
const KEY_SHA: &str = "config_sha256";

pub(super) async fn set_state(conn: &mut SqliteConnection, key: &str, value: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO state (key, value) VALUES (?, ?) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(conn)
    .await?;
    Ok(())
}

impl Store {
    async fn get_state(&self, key: &str) -> Result<Option<String>> {
        let row = sqlx::query("SELECT value FROM state WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(match row {
            Some(r) => Some(r.try_get::<String, _>("value")?),
            None => None,
        })
    }

    /// Highest user-delta sequence id applied (0 = nothing yet).
    pub async fn last_sequence_id(&self) -> Result<u64> {
        Ok(self
            .get_state(KEY_SEQ)
            .await?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0))
    }

    /// `(revision, sha256)` of the last successfully applied base config.
    pub async fn config_state(&self) -> Result<(u64, String)> {
        let rev = self
            .get_state(KEY_REV)
            .await?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let sha = self.get_state(KEY_SHA).await?.unwrap_or_default();
        Ok((rev, sha))
    }

    pub async fn set_config_state(&self, revision: u64, sha256: &str) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        set_state(&mut tx, KEY_REV, &revision.to_string()).await?;
        set_state(&mut tx, KEY_SHA, sha256).await?;
        tx.commit().await?;
        Ok(())
    }
}
