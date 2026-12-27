//! Access groups: which inbounds a tariff group can reach. Membership edits change who exists on
//! which node, so affected nodes get a full user resync.

use crate::{
    app::AppState,
    http::{error::ApiError, routes::double_option},
    repo::{
        self,
        views_admin::{self, GroupView},
    },
};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct GroupSpec {
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub inbound_ids: Vec<Uuid>,
}

#[derive(Debug, Default, Deserialize)]
pub struct GroupPatch {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub description: Option<Option<String>>,
    /// Replaces the whole set.
    pub inbound_ids: Option<Vec<Uuid>>,
}

fn validate_name(name: &str) -> Result<(), ApiError> {
    if name.trim().is_empty() || name.len() > 64 {
        Err(ApiError::bad_request("name must be 1-64 characters"))
    } else {
        Ok(())
    }
}

async fn ensure_inbounds_exist(st: &AppState, ids: &[Uuid]) -> Result<(), ApiError> {
    let unique: HashSet<Uuid> = ids.iter().copied().collect();
    let found: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM node_inbounds WHERE id = ANY($1)")
        .bind(ids)
        .fetch_one(&st.pool)
        .await?;
    if found as usize != unique.len() {
        return Err(ApiError::bad_request("some inbound_ids do not exist"));
    }
    Ok(())
}

async fn nodes_of_inbounds(st: &AppState, ids: &[Uuid]) -> Result<Vec<Uuid>, ApiError> {
    let rows: Vec<(Uuid,)> =
        sqlx::query_as("SELECT DISTINCT node_id FROM node_inbounds WHERE id = ANY($1)")
            .bind(ids)
            .fetch_all(&st.pool)
            .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

async fn member_count(st: &AppState, id: Uuid) -> Result<i64, ApiError> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM user_access_groups WHERE group_id = $1")
            .bind(id)
            .fetch_one(&st.pool)
            .await?,
    )
}

pub async fn list(st: &AppState) -> Result<Vec<GroupView>, ApiError> {
    Ok(views_admin::list_groups(&st.pool).await?)
}

pub async fn get(st: &AppState, id: Uuid) -> Result<GroupView, ApiError> {
    views_admin::get_group(&st.pool, id)
        .await?
        .ok_or_else(|| ApiError::not_found("group"))
}

pub async fn create(st: &AppState, actor: &str, spec: GroupSpec) -> Result<GroupView, ApiError> {
    validate_name(&spec.name)?;
    ensure_inbounds_exist(st, &spec.inbound_ids).await?;

    let mut tx = st.pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO access_groups (name, description) VALUES ($1, $2) RETURNING id",
    )
    .bind(spec.name.trim())
    .bind(&spec.description)
    .fetch_one(&mut *tx)
    .await?;
    for inbound in &spec.inbound_ids {
        sqlx::query("INSERT INTO access_group_inbounds (group_id, inbound_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(inbound)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    repo::audit::record(
        &st.pool,
        actor,
        "group.create",
        "group",
        &id.to_string(),
        json!({ "name": spec.name }),
    )
    .await;
    get(st, id).await
}

pub async fn update(
    st: &AppState,
    actor: &str,
    id: Uuid,
    patch: GroupPatch,
) -> Result<GroupView, ApiError> {
    let current = get(st, id).await?;
    if let Some(name) = &patch.name {
        validate_name(name)?;
    }
    let mut affected_inbounds: Vec<Uuid> = Vec::new();
    if let Some(new_ids) = &patch.inbound_ids {
        ensure_inbounds_exist(st, new_ids).await?;
        let old: HashSet<Uuid> = current.inbound_ids.iter().copied().collect();
        let new: HashSet<Uuid> = new_ids.iter().copied().collect();
        affected_inbounds = old.symmetric_difference(&new).copied().collect();
    }

    let mut tx = st.pool.begin().await?;
    sqlx::query(
        "UPDATE access_groups SET name = COALESCE($2, name), \
         description = CASE WHEN $3 THEN $4 ELSE description END WHERE id = $1",
    )
    .bind(id)
    .bind(patch.name.as_deref().map(str::trim))
    .bind(patch.description.is_some())
    .bind(patch.description.clone().flatten())
    .execute(&mut *tx)
    .await?;
    if let Some(new_ids) = &patch.inbound_ids {
        sqlx::query("DELETE FROM access_group_inbounds WHERE group_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for inbound in new_ids {
            sqlx::query("INSERT INTO access_group_inbounds (group_id, inbound_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
                .bind(id)
                .bind(inbound)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;

    if !affected_inbounds.is_empty() && member_count(st, id).await? > 0 {
        let nodes = nodes_of_inbounds(st, &affected_inbounds).await?;
        st.user_sync.resync_nodes(&nodes).await;
    }
    repo::audit::record(
        &st.pool,
        actor,
        "group.update",
        "group",
        &id.to_string(),
        json!({ "inbounds_changed": affected_inbounds.len() }),
    )
    .await;
    get(st, id).await
}

pub async fn delete(st: &AppState, actor: &str, id: Uuid) -> Result<(), ApiError> {
    let group = get(st, id).await?;
    let members = member_count(st, id).await?;
    let nodes = if members > 0 && !group.inbound_ids.is_empty() {
        nodes_of_inbounds(st, &group.inbound_ids).await?
    } else {
        Vec::new()
    };
    sqlx::query("DELETE FROM access_groups WHERE id = $1")
        .bind(id)
        .execute(&st.pool)
        .await?;
    st.user_sync.resync_nodes(&nodes).await;
    repo::audit::record(
        &st.pool,
        actor,
        "group.delete",
        "group",
        &id.to_string(),
        json!({ "name": group.name, "members": members }),
    )
    .await;
    Ok(())
}
