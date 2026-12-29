//! Panel-wide settings kept in the database (`panel_settings`) and cached in memory.
//!
//! Today: the public path of subscription links. Links look like `<SUB_BASE_URL>/<path>/<token>`;
//! the path can be changed at any time without a restart, and previous paths stay valid until the
//! admin removes them, so links already handed out do not break.

use crate::{app::AppState, http::error::ApiError, repo};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use std::sync::RwLock;

pub const DEFAULT_SUB_PATH: &str = "s";
const MAX_SEGMENTS: usize = 5;
const MAX_SEGMENT_LEN: usize = 32;
const MAX_LEGACY: usize = 10;

/// First path segments owned by the admin SPA or by backend routes.
const RESERVED: &[&str] = &[
    "api",
    "assets",
    "install",
    "healthz",
    "readyz",
    "login",
    "nodes",
    "groups",
    "users",
    "subscription",
    "settings",
    "audit",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelSettings {
    pub sub_path: String,
    pub sub_legacy_paths: Vec<String>,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            sub_path: DEFAULT_SUB_PATH.to_owned(),
            sub_legacy_paths: Vec::new(),
        }
    }
}

impl PanelSettings {
    /// Every path subscriptions are served under, the current one first.
    pub fn sub_paths(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.sub_path.as_str())
            .chain(self.sub_legacy_paths.iter().map(String::as_str))
    }
}

/// Trims slashes and checks the path: 1-5 segments of `[A-Za-z0-9_-]` (max 32 chars each), the
/// first one not reserved for the admin UI / API.
pub fn normalize_path(input: &str) -> Result<String, String> {
    let path = input.trim().trim_matches('/');
    if path.is_empty() {
        return Err("path must not be empty".into());
    }
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() > MAX_SEGMENTS {
        return Err(format!("at most {MAX_SEGMENTS} segments"));
    }
    for s in &segments {
        let ok = !s.is_empty()
            && s.len() <= MAX_SEGMENT_LEN
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        if !ok {
            return Err(format!(
                "segment {s:?}: 1-{MAX_SEGMENT_LEN} characters of [A-Za-z0-9_-]"
            ));
        }
    }
    if RESERVED.contains(&segments[0].to_ascii_lowercase().as_str()) {
        return Err(format!("{:?} is reserved for the admin panel", segments[0]));
    }
    Ok(segments.join("/"))
}

/// `/<path>/<token>` -> `<token>`, when `<path>` is one of the configured subscription paths.
pub fn match_sub_request<'a>(request_path: &'a str, settings: &PanelSettings) -> Option<&'a str> {
    let rest = request_path.strip_prefix('/')?;
    settings.sub_paths().find_map(|p| {
        rest.strip_prefix(p)
            .and_then(|r| r.strip_prefix('/'))
            .filter(|token| !token.is_empty() && !token.contains('/'))
    })
}

#[derive(Debug, Default, Deserialize)]
pub struct SettingsPatch {
    /// New primary path. The previous one is kept as a legacy path automatically.
    #[serde(default)]
    pub sub_path: Option<String>,
    /// Replaces the whole legacy list (use it to remove paths). Wins over the automatic addition.
    #[serde(default)]
    pub sub_legacy_paths: Option<Vec<String>>,
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

pub fn apply_patch(
    current: &PanelSettings,
    patch: &SettingsPatch,
) -> Result<PanelSettings, String> {
    let mut next = current.clone();
    if let Some(path) = &patch.sub_path {
        let path = normalize_path(path)?;
        if path != current.sub_path {
            push_unique(&mut next.sub_legacy_paths, current.sub_path.clone());
            next.sub_path = path;
        }
    }
    if let Some(list) = &patch.sub_legacy_paths {
        let mut out = Vec::new();
        for item in list {
            push_unique(&mut out, normalize_path(item)?);
        }
        next.sub_legacy_paths = out;
    }
    next.sub_legacy_paths.retain(|p| *p != next.sub_path);
    if next.sub_legacy_paths.len() > MAX_LEGACY {
        return Err(format!("at most {MAX_LEGACY} previous paths can be kept"));
    }
    Ok(next)
}

/// In-memory copy of the row, loaded on first use and replaced on every change.
#[derive(Default)]
pub struct SettingsCache {
    inner: RwLock<Option<PanelSettings>>,
}

impl SettingsCache {
    pub async fn get(&self, pool: &PgPool) -> anyhow::Result<PanelSettings> {
        if let Some(s) = self.inner.read().ok().and_then(|g| g.clone()) {
            return Ok(s);
        }
        let (sub_path, sub_legacy_paths) = repo::panel_settings::load(pool).await?;
        let settings = PanelSettings {
            sub_path,
            sub_legacy_paths,
        };
        if let Ok(mut g) = self.inner.write() {
            *g = Some(settings.clone());
        }
        Ok(settings)
    }

    fn set(&self, settings: PanelSettings) {
        if let Ok(mut g) = self.inner.write() {
            *g = Some(settings);
        }
    }
}

/// `<SUB_BASE_URL>/<current path>`: what a user's token is appended to.
pub async fn sub_link_base(st: &AppState) -> anyhow::Result<String> {
    let s = st.panel_settings.get(&st.pool).await?;
    Ok(format!(
        "{}/{}",
        st.cfg.sub_base_url.trim_end_matches('/'),
        s.sub_path
    ))
}

#[derive(Debug, Serialize)]
pub struct SettingsView {
    pub sub_path: String,
    pub sub_legacy_paths: Vec<String>,
    /// From `SUB_BASE_URL` (environment); shown for reference, not editable here.
    pub sub_base_url: String,
    pub sub_url_example: String,
}

fn view(st: &AppState, s: &PanelSettings) -> SettingsView {
    let base = st.cfg.sub_base_url.trim_end_matches('/').to_owned();
    SettingsView {
        sub_url_example: format!("{base}/{}/<token>", s.sub_path),
        sub_path: s.sub_path.clone(),
        sub_legacy_paths: s.sub_legacy_paths.clone(),
        sub_base_url: base,
    }
}

pub async fn get(st: &AppState) -> Result<SettingsView, ApiError> {
    let s = st.panel_settings.get(&st.pool).await?;
    Ok(view(st, &s))
}

pub async fn update(
    st: &AppState,
    actor: &str,
    patch: SettingsPatch,
) -> Result<SettingsView, ApiError> {
    let current = st.panel_settings.get(&st.pool).await?;
    let next = apply_patch(&current, &patch).map_err(ApiError::bad_request)?;
    if let Some(admin) = &st.cfg.admin_path {
        if next
            .sub_paths()
            .any(|p| p.split('/').next() == Some(admin.as_str()))
        {
            return Err(ApiError::bad_request(
                "a subscription path must not start with the admin path",
            ));
        }
    }
    if next != current {
        repo::panel_settings::save(&st.pool, &next.sub_path, &next.sub_legacy_paths).await?;
        st.panel_settings.set(next.clone());
        repo::audit::record(
            &st.pool,
            actor,
            "panel.settings.update",
            "panel_settings",
            "1",
            json!({
                "sub_path": { "from": current.sub_path, "to": next.sub_path },
                "sub_legacy_paths": { "from": current.sub_legacy_paths, "to": next.sub_legacy_paths },
            }),
        )
        .await;
    }
    Ok(view(st, &next))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(primary: &str, legacy: &[&str]) -> PanelSettings {
        PanelSettings {
            sub_path: primary.into(),
            sub_legacy_paths: legacy.iter().map(|x| (*x).into()).collect(),
        }
    }

    #[test]
    fn path_normalisation_and_rules() {
        assert_eq!(normalize_path("s").unwrap(), "s");
        assert_eq!(normalize_path(" /my-sub/v2/ ").unwrap(), "my-sub/v2");
        assert_eq!(normalize_path("Abc_9").unwrap(), "Abc_9");
        for bad in [
            "",
            "/",
            "a//b",
            "a b",
            "a/../b",
            "путь",
            "a.b",
            "a/b/c/d/e/f",
        ] {
            assert!(normalize_path(bad).is_err(), "{bad:?}");
        }
        assert!(normalize_path(&"a".repeat(33)).is_err());
        for reserved in [
            "api", "API", "api/x", "assets", "install", "login", "nodes", "users", "settings",
            "audit",
        ] {
            assert!(normalize_path(reserved).is_err(), "{reserved}");
        }
        assert!(normalize_path("apix").is_ok());
    }

    #[test]
    fn request_matching() {
        let cfg = s("sub/v2", &["s"]);
        assert_eq!(match_sub_request("/sub/v2/abcdef", &cfg), Some("abcdef"));
        assert_eq!(match_sub_request("/s/abcdef", &cfg), Some("abcdef")); // legacy path still served
        assert_eq!(match_sub_request("/x/abcdef", &cfg), None);
        assert_eq!(match_sub_request("/sub/v2/", &cfg), None);
        assert_eq!(match_sub_request("/sub/v2", &cfg), None);
        assert_eq!(match_sub_request("/s/a/b", &cfg), None); // the token never contains a slash
        assert_eq!(match_sub_request("/sub/abcdef", &cfg), None);
        assert_eq!(match_sub_request("s/abcdef", &cfg), None);
        // a path that is a prefix of another does not shadow it
        let both = s("a", &["a/b"]);
        assert_eq!(match_sub_request("/a/b/tok", &both), Some("tok"));
        assert_eq!(match_sub_request("/a/tok", &both), Some("tok"));
    }

    #[test]
    fn changing_the_path_keeps_the_old_one_working() {
        let cur = s("s", &[]);
        let next = apply_patch(
            &cur,
            &SettingsPatch {
                sub_path: Some("/vpn/".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(next, s("vpn", &["s"]));
        // same path again: nothing changes
        assert_eq!(
            apply_patch(
                &next,
                &SettingsPatch {
                    sub_path: Some("vpn".into()),
                    ..Default::default()
                }
            )
            .unwrap(),
            next
        );
        // going back removes the path from the legacy list
        let back = apply_patch(
            &next,
            &SettingsPatch {
                sub_path: Some("s".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(back, s("s", &["vpn"]));
    }

    #[test]
    fn legacy_list_is_replaced_deduplicated_and_never_contains_the_primary() {
        let cur = s("new", &["old1", "old2"]);
        let patch = SettingsPatch {
            sub_legacy_paths: Some(vec!["old2".into(), "/old2/".into(), "new".into()]),
            ..Default::default()
        };
        assert_eq!(apply_patch(&cur, &patch).unwrap(), s("new", &["old2"]));
        let clear = SettingsPatch {
            sub_legacy_paths: Some(vec![]),
            ..Default::default()
        };
        assert_eq!(apply_patch(&cur, &clear).unwrap(), s("new", &[]));
    }

    #[test]
    fn invalid_patches_are_rejected() {
        let cur = PanelSettings::default();
        assert!(apply_patch(
            &cur,
            &SettingsPatch {
                sub_path: Some("api".into()),
                ..Default::default()
            }
        )
        .is_err());
        assert!(apply_patch(
            &cur,
            &SettingsPatch {
                sub_legacy_paths: Some(vec!["a b".into()]),
                ..Default::default()
            }
        )
        .is_err());
        let many: Vec<String> = (0..11).map(|i| format!("p{i}")).collect();
        assert!(apply_patch(
            &cur,
            &SettingsPatch {
                sub_legacy_paths: Some(many),
                ..Default::default()
            }
        )
        .is_err());
    }
}
