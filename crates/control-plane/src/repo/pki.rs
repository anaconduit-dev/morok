use crate::pki::server_cert::NewServerCert;
use anyhow::Result;
use chrono::{DateTime, TimeZone, Utc};
use sqlx::{PgPool, Row};

pub async fn load_root_ca(pool: &PgPool) -> Result<Option<(String, String)>> {
    let row = sqlx::query("SELECT cert_pem, key_enc FROM pki_root_ca WHERE id = 1")
        .fetch_optional(pool)
        .await?;
    Ok(match row {
        Some(r) => Some((r.try_get("cert_pem")?, r.try_get("key_enc")?)),
        None => None,
    })
}

pub async fn insert_root_ca(
    pool: &PgPool,
    cert_pem: &str,
    key_enc: &str,
    not_after_unix: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO pki_root_ca (id, cert_pem, key_enc, not_after) VALUES (1, $1, $2, $3) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(cert_pem)
    .bind(key_enc)
    .bind(
        Utc.timestamp_opt(not_after_unix, 0)
            .single()
            .unwrap_or_else(Utc::now),
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub struct ActiveServerCert {
    pub cert_pem: String,
    pub key_enc: String,
    pub sans: Vec<String>,
    pub not_after: DateTime<Utc>,
}

pub async fn active_server_cert(pool: &PgPool) -> Result<Option<ActiveServerCert>> {
    let row =
        sqlx::query("SELECT cert_pem, key_enc, sans, not_after FROM pki_server_certs WHERE active")
            .fetch_optional(pool)
            .await?;
    Ok(match row {
        Some(r) => Some(ActiveServerCert {
            cert_pem: r.try_get("cert_pem")?,
            key_enc: r.try_get("key_enc")?,
            sans: r.try_get("sans")?,
            not_after: r.try_get("not_after")?,
        }),
        None => None,
    })
}

/// Deactivates the previous certificate and stores the new one as active (one transaction).
pub async fn replace_server_cert(pool: &PgPool, new: &NewServerCert, key_enc: &str) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE pki_server_certs SET active = FALSE WHERE active")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO pki_server_certs (cert_pem, key_enc, sans, serial_hex, not_after, active) \
         VALUES ($1, $2, $3, $4, $5, TRUE)",
    )
    .bind(&new.cert_pem)
    .bind(key_enc)
    .bind(&new.sans)
    .bind(&new.serial_hex)
    .bind(
        Utc.timestamp_opt(new.not_after_unix, 0)
            .single()
            .unwrap_or_else(Utc::now),
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
