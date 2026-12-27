//! `panel_settings` (single row).

use anyhow::Result;
use sqlx::PgPool;

/// `(sub_path, sub_legacy_paths)`.
pub async fn load(pool: &PgPool) -> Result<(String, Vec<String>)> {
    Ok(
        sqlx::query_as("SELECT sub_path, sub_legacy_paths FROM panel_settings WHERE id = 1")
            .fetch_one(pool)
            .await?,
    )
}

pub async fn save(pool: &PgPool, sub_path: &str, legacy: &[String]) -> Result<()> {
    sqlx::query("UPDATE panel_settings SET sub_path = $1, sub_legacy_paths = $2, updated_at = now() WHERE id = 1")
        .bind(sub_path)
        .bind(legacy)
        .execute(pool)
        .await?;
    Ok(())
}
