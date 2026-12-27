//! Subscription settings, User-Agent rules, template validation and preview.

use crate::{
    app::AppState,
    http::{error::ApiError, routes::double_option},
    repo::{self, subscription as sub_repo},
    service::panel_settings,
    subscription::{
        detect,
        headers::validate_custom_headers,
        mihomo,
        response::{self, RenderInput},
        singbox,
    },
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::str::FromStr;
use uuid::Uuid;
use xray_common::types::ClientFormat;

// ---------- settings ----------

#[derive(Debug, Serialize)]
pub struct Defaults {
    pub singbox_template: &'static str,
    pub mihomo_template: &'static str,
}

#[derive(Debug, Serialize)]
pub struct SettingsView {
    pub brand_name: String,
    pub support_url: Option<String>,
    pub app_links: Value,
    /// `null` = the built-in default (see `defaults`).
    pub singbox_template: Option<String>,
    pub mihomo_template: Option<String>,
    pub profile_update_interval_h: i32,
    pub custom_headers: Value,
    pub updated_at: DateTime<Utc>,
    pub defaults: Defaults,
}

#[derive(Debug, Default, Deserialize)]
pub struct SettingsPatch {
    pub brand_name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub support_url: Option<Option<String>>,
    /// `{"happ": "https://...", "hiddify": "...", "v2rayng": "..."}`: download pages shown on the user page.
    pub app_links: Option<Value>,
    /// `null` or `""` resets to the built-in template.
    #[serde(default, deserialize_with = "double_option")]
    pub singbox_template: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub mihomo_template: Option<Option<String>>,
    pub profile_update_interval_h: Option<i32>,
    /// `{"Header-Name": "value"}` added to every subscription response.
    pub custom_headers: Option<Value>,
}

pub async fn get_settings(st: &AppState) -> Result<SettingsView, ApiError> {
    let row: (DateTime<Utc>,) =
        sqlx::query_as("SELECT updated_at FROM subscription_settings WHERE id = 1")
            .fetch_one(&st.pool)
            .await?;
    let s = sub_repo::load_settings(&st.pool).await?;
    Ok(SettingsView {
        brand_name: s.brand_name,
        support_url: s.support_url,
        app_links: s.app_links,
        singbox_template: s.singbox_template,
        mihomo_template: s.mihomo_template,
        profile_update_interval_h: s.profile_update_interval_h,
        custom_headers: Value::Object(s.custom_headers),
        updated_at: row.0,
        defaults: Defaults {
            singbox_template: singbox::DEFAULT_TEMPLATE,
            mihomo_template: mihomo::DEFAULT_TEMPLATE,
        },
    })
}

fn http_url(v: &str) -> bool {
    v.starts_with("https://") || v.starts_with("http://")
}

/// Empty text means "use the default".
fn normalize_template(t: Option<Option<String>>) -> Option<Option<String>> {
    t.map(|inner| inner.filter(|s| !s.trim().is_empty()))
}

pub fn validate_template(format: &str, template: &str) -> Result<(), ApiError> {
    let result = match format {
        "mihomo" => mihomo::validate_template(template),
        "singbox" => singbox::validate_template(template),
        other => Err(format!(
            "templates exist only for mihomo and singbox (got {other:?})"
        )),
    };
    result.map_err(ApiError::unprocessable)
}

pub async fn update_settings(
    st: &AppState,
    actor: &str,
    patch: SettingsPatch,
) -> Result<SettingsView, ApiError> {
    if let Some(name) = &patch.brand_name {
        if name.trim().is_empty() || name.len() > 64 {
            return Err(ApiError::bad_request("brand_name must be 1-64 characters"));
        }
    }
    if let Some(Some(url)) = &patch.support_url {
        if !url.is_empty() && !http_url(url) {
            return Err(ApiError::bad_request("support_url must be an http(s) URL"));
        }
    }
    if let Some(links) = &patch.app_links {
        let obj = links
            .as_object()
            .ok_or_else(|| ApiError::bad_request("app_links must be an object"))?;
        for (k, v) in obj {
            if !v.as_str().is_some_and(http_url) {
                return Err(ApiError::bad_request(format!(
                    "app_links.{k} must be an http(s) URL"
                )));
            }
        }
    }
    if let Some(h) = patch.profile_update_interval_h {
        if !(1..=168).contains(&h) {
            return Err(ApiError::bad_request(
                "profile_update_interval_h must be 1-168",
            ));
        }
    }
    if let Some(headers) = &patch.custom_headers {
        let obj = headers
            .as_object()
            .ok_or_else(|| ApiError::bad_request("custom_headers must be an object"))?;
        validate_custom_headers(obj).map_err(ApiError::bad_request)?;
    }
    let singbox_tpl = normalize_template(patch.singbox_template);
    let mihomo_tpl = normalize_template(patch.mihomo_template);
    if let Some(Some(t)) = &singbox_tpl {
        validate_template("singbox", t)?;
    }
    if let Some(Some(t)) = &mihomo_tpl {
        validate_template("mihomo", t)?;
    }
    let support_url = patch
        .support_url
        .map(|inner| inner.filter(|u| !u.is_empty()));

    sqlx::query(
        "UPDATE subscription_settings SET \
           brand_name = COALESCE($1, brand_name), \
           support_url = CASE WHEN $2 THEN $3 ELSE support_url END, \
           app_links = COALESCE($4, app_links), \
           singbox_template = CASE WHEN $5 THEN $6 ELSE singbox_template END, \
           mihomo_template = CASE WHEN $7 THEN $8 ELSE mihomo_template END, \
           profile_update_interval_h = COALESCE($9, profile_update_interval_h), \
           custom_headers = COALESCE($10, custom_headers), \
           updated_at = now() WHERE id = 1",
    )
    .bind(patch.brand_name.as_deref().map(str::trim))
    .bind(support_url.is_some())
    .bind(support_url.flatten())
    .bind(&patch.app_links)
    .bind(singbox_tpl.is_some())
    .bind(singbox_tpl.flatten())
    .bind(mihomo_tpl.is_some())
    .bind(mihomo_tpl.flatten())
    .bind(patch.profile_update_interval_h)
    .bind(&patch.custom_headers)
    .execute(&st.pool)
    .await?;
    repo::audit::record(
        &st.pool,
        actor,
        "subscription.settings.update",
        "subscription_settings",
        "1",
        json!({}),
    )
    .await;
    get_settings(st).await
}

// ---------- User-Agent rules ----------

#[derive(Debug, sqlx::FromRow, Serialize)]
pub struct RuleView {
    pub id: Uuid,
    pub priority: i32,
    pub match_kind: String,
    pub pattern: String,
    pub format: String,
    pub template: Option<String>,
    pub headers: Value,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
}

const RULE_COLS: &str =
    "id, priority, match_kind, pattern, format, template, headers, enabled, created_at";

fn default_priority() -> i32 {
    100
}
fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct RuleSpec {
    #[serde(default = "default_priority")]
    pub priority: i32,
    /// `exact`, `contains` or `regex` (case-insensitive).
    pub match_kind: String,
    pub pattern: String,
    /// `html`, `base64_uri`, `mihomo` or `singbox`.
    pub format: String,
    /// Optional template override (mihomo / singbox only).
    pub template: Option<String>,
    /// Extra response headers for matching clients.
    pub headers: Option<Value>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct RulePatch {
    pub priority: Option<i32>,
    pub match_kind: Option<String>,
    pub pattern: Option<String>,
    pub format: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub template: Option<Option<String>>,
    pub headers: Option<Value>,
    pub enabled: Option<bool>,
}

fn validate_rule(
    kind: &str,
    pattern: &str,
    format: &str,
    template: Option<&str>,
    headers: &Value,
) -> Result<(), ApiError> {
    detect::validate_pattern(kind, pattern).map_err(ApiError::bad_request)?;
    ClientFormat::from_str(format)
        .map_err(|_| ApiError::bad_request("format must be html, base64_uri, mihomo or singbox"))?;
    if let Some(t) = template.filter(|t| !t.trim().is_empty()) {
        validate_template(format, t)?;
    }
    let obj = headers
        .as_object()
        .ok_or_else(|| ApiError::bad_request("headers must be an object"))?;
    validate_custom_headers(obj).map_err(ApiError::bad_request)
}

pub async fn list_rules(st: &AppState) -> Result<Vec<RuleView>, ApiError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RULE_COLS} FROM subscription_ua_rules ORDER BY priority, created_at, id"
    ))
    .fetch_all(&st.pool)
    .await?)
}

pub async fn get_rule(st: &AppState, id: Uuid) -> Result<RuleView, ApiError> {
    sqlx::query_as(&format!(
        "SELECT {RULE_COLS} FROM subscription_ua_rules WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(&st.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("rule"))
}

pub async fn create_rule(st: &AppState, actor: &str, spec: RuleSpec) -> Result<RuleView, ApiError> {
    let headers = spec.headers.clone().unwrap_or_else(|| json!({}));
    validate_rule(
        &spec.match_kind,
        &spec.pattern,
        &spec.format,
        spec.template.as_deref(),
        &headers,
    )?;
    let template = spec.template.filter(|t| !t.trim().is_empty());
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO subscription_ua_rules (priority, match_kind, pattern, format, template, headers, enabled) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(spec.priority)
    .bind(&spec.match_kind)
    .bind(&spec.pattern)
    .bind(&spec.format)
    .bind(&template)
    .bind(&headers)
    .bind(spec.enabled)
    .fetch_one(&st.pool)
    .await?;
    repo::audit::record(
        &st.pool,
        actor,
        "subscription.rule.create",
        "ua_rule",
        &id.to_string(),
        json!({ "pattern": spec.pattern }),
    )
    .await;
    get_rule(st, id).await
}

pub async fn update_rule(
    st: &AppState,
    actor: &str,
    id: Uuid,
    patch: RulePatch,
) -> Result<RuleView, ApiError> {
    let cur = get_rule(st, id).await?;
    let kind = patch.match_kind.unwrap_or(cur.match_kind);
    let pattern = patch.pattern.unwrap_or(cur.pattern);
    let format = patch.format.unwrap_or(cur.format);
    let template = match patch.template {
        Some(inner) => inner.filter(|t| !t.trim().is_empty()),
        None => cur.template,
    };
    let headers = patch.headers.unwrap_or(cur.headers);
    validate_rule(&kind, &pattern, &format, template.as_deref(), &headers)?;

    sqlx::query(
        "UPDATE subscription_ua_rules SET priority = $2, match_kind = $3, pattern = $4, format = $5, \
         template = $6, headers = $7, enabled = $8 WHERE id = $1",
    )
    .bind(id)
    .bind(patch.priority.unwrap_or(cur.priority))
    .bind(&kind)
    .bind(&pattern)
    .bind(&format)
    .bind(&template)
    .bind(&headers)
    .bind(patch.enabled.unwrap_or(cur.enabled))
    .execute(&st.pool)
    .await?;
    repo::audit::record(
        &st.pool,
        actor,
        "subscription.rule.update",
        "ua_rule",
        &id.to_string(),
        json!({}),
    )
    .await;
    get_rule(st, id).await
}

pub async fn delete_rule(st: &AppState, actor: &str, id: Uuid) -> Result<(), ApiError> {
    let res = sqlx::query("DELETE FROM subscription_ua_rules WHERE id = $1")
        .bind(id)
        .execute(&st.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("rule"));
    }
    repo::audit::record(
        &st.pool,
        actor,
        "subscription.rule.delete",
        "ua_rule",
        &id.to_string(),
        json!({}),
    )
    .await;
    Ok(())
}

// ---------- preview ----------

#[derive(Debug, Serialize)]
pub struct Preview {
    pub content_type: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// Renders what `user_id` would receive for `format` (or for `user_agent`, if given) without
/// logging or rate limiting. For template debugging in the admin UI.
pub async fn preview(
    st: &AppState,
    user_id: Uuid,
    format: Option<&str>,
    user_agent: Option<&str>,
) -> Result<Preview, ApiError> {
    let user = sub_repo::find_user_by_id(&st.pool, user_id)
        .await?
        .ok_or_else(|| ApiError::not_found("user"))?;
    let settings = sub_repo::load_settings(&st.pool).await?;
    let rules = sub_repo::load_ua_rules(&st.pool).await?;
    let proxies = sub_repo::load_proxies(&st.pool, &st.secrets, &user).await?;

    let ua = user_agent.unwrap_or("");
    let rule = if ua.is_empty() {
        None
    } else {
        detect::first_matching(&rules, ua)
    };
    let format = match format {
        Some(f) => {
            ClientFormat::from_str(f).map_err(|_| ApiError::bad_request("unknown format"))?
        }
        None => rule.map_or_else(|| detect::detect_format(ua, ""), |r| r.format),
    };
    let sub_url = format!(
        "{}/{}",
        panel_settings::sub_link_base(st).await?,
        user.token
    );
    let out = response::render(&RenderInput {
        user: &user,
        proxies: &proxies,
        settings: &settings,
        rule,
        format,
        sub_url: &sub_url,
        now: Utc::now(),
    });
    Ok(Preview {
        content_type: out.content_type.to_owned(),
        headers: out
            .headers
            .iter()
            .map(|(n, v)| (n.as_str().to_owned(), v.to_str().unwrap_or("").to_owned()))
            .collect(),
        body: out.body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_validation_by_format() {
        assert!(validate_template("mihomo", mihomo::DEFAULT_TEMPLATE).is_ok());
        assert!(validate_template("singbox", singbox::DEFAULT_TEMPLATE).is_ok());
        assert!(validate_template("mihomo", "a: [").is_err());
        assert!(validate_template("singbox", "{").is_err());
        assert!(validate_template("html", "x").is_err());
    }

    #[test]
    fn rule_validation() {
        let h = json!({});
        assert!(validate_rule("contains", "happ", "base64_uri", None, &h).is_ok());
        assert!(validate_rule("regex", "(", "mihomo", None, &h).is_err());
        assert!(validate_rule("contains", "x", "weird", None, &h).is_err());
        assert!(validate_rule("contains", "x", "singbox", Some("{ bad"), &h).is_err());
        assert!(
            validate_rule("contains", "x", "html", Some("whatever"), &h).is_err(),
            "templates only for mihomo/singbox"
        );
        assert!(validate_rule(
            "contains",
            "x",
            "mihomo",
            None,
            &json!({ "Content-Length": "1" })
        )
        .is_err());
        assert!(validate_rule("contains", "x", "mihomo", None, &json!([1])).is_err());
    }

    #[test]
    fn template_normalisation() {
        assert_eq!(normalize_template(None), None);
        assert_eq!(normalize_template(Some(None)), Some(None));
        assert_eq!(normalize_template(Some(Some("  ".into()))), Some(None));
        assert_eq!(
            normalize_template(Some(Some("x".into()))),
            Some(Some("x".into()))
        );
        assert!(http_url("https://a") && !http_url("ftp://a"));
    }
}
