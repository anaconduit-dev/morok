use serde_json::Value;
use sqlx::PgPool;
use tracing::warn;

/// Appends an audit record. Failures are logged and never abort the audited operation.
pub async fn record(
    pool: &PgPool,
    actor: &str,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    details: Value,
) {
    let res = sqlx::query(
        "INSERT INTO audit_logs (actor, action, entity_type, entity_id, details) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(actor)
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(details)
    .execute(pool)
    .await;
    if let Err(e) = res {
        warn!(
            action,
            entity_type, entity_id, "cannot write audit log: {e}"
        );
    }
}
