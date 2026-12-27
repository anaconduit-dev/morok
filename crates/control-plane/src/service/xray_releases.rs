//! Xray-core release catalogue (GitHub Releases API) with an in-memory cache, and resolution of
//! "version + node platform" into a download URL and SHA-256, so the admin does not have to look
//! them up by hand.
//!
//! Trust model: the URL and the checksum come from the same GitHub release the file is downloaded
//! from. That protects against corruption and against a wrong file, not against a compromised
//! release; pin the checksum yourself (manual mode) if that matters to you.

use crate::http::error::ApiError;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, time::Duration, time::Instant};
use tokio::sync::Mutex;
use tracing::warn;

/// How long a fetched list is served without asking GitHub again.
const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
/// Explicit "refresh" requests younger than this are answered from the cache (rate-limit guard).
const MIN_REFRESH: Duration = Duration::from_secs(30);
const MAX_BODY: usize = 8 * 1024 * 1024;
const PER_PAGE: u32 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    /// From the API's `digest` field (`sha256:<hex>`), when GitHub provides it.
    pub sha256: Option<String>,
    /// URL of the `<name>.dgst` file published next to the asset (fallback checksum source).
    pub dgst_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub notes_url: Option<String>,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseSummary {
    pub version: String,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub notes_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Catalogue {
    pub releases: Vec<ReleaseSummary>,
    pub fetched_at: DateTime<Utc>,
    /// GitHub could not be reached; this is the last successful answer.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub asset: String,
    pub url: String,
    pub sha256: String,
}

// ---------- parsing (pure, unit-tested) ----------

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// Same rule the agent applies: the version becomes a file name on the node.
pub fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 32
        && !v.starts_with('.')
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// `sha256:<hex>` from the GitHub API.
pub fn parse_digest(digest: &str) -> Option<String> {
    let hex = digest.strip_prefix("sha256:")?;
    is_sha256(hex).then(|| hex.to_ascii_lowercase())
}

/// Xray's `.dgst` files list `MD5=`, `SHA1=`, `SHA2-256=`, `SHA2-512=` lines (a `SHA256 (file) = ..`
/// layout is accepted too). Returns the SHA-256 line's hash.
pub fn parse_dgst(text: &str) -> Option<String> {
    for line in text.lines() {
        let lower = line.trim().to_ascii_lowercase();
        let key: String = lower
            .chars()
            .filter(|c| !matches!(c, '-' | '_' | ' '))
            .collect();
        let is_sha256_line = key.starts_with("sha2256") || key.starts_with("sha256");
        let hash = is_sha256_line
            .then(|| {
                lower
                    .split(|c: char| !c.is_ascii_hexdigit())
                    .find(|t| t.len() == 64)
            })
            .flatten();
        if let Some(tok) = hash {
            return Some(tok.to_owned());
        }
    }
    None
}

pub fn parse_releases(body: &[u8]) -> Result<Vec<Release>, String> {
    let raw: Vec<RawRelease> =
        serde_json::from_slice(body).map_err(|e| format!("unexpected GitHub response: {e}"))?;
    let mut out = Vec::new();
    for r in raw {
        if r.draft {
            continue;
        }
        let version = r.tag_name.trim_start_matches('v').to_owned();
        if !valid_version(&version) {
            continue;
        }
        let urls: HashMap<&str, &str> = r
            .assets
            .iter()
            .map(|a| (a.name.as_str(), a.browser_download_url.as_str()))
            .collect();
        let assets: Vec<Asset> = r
            .assets
            .iter()
            .filter(|a| a.name.ends_with(".zip") && a.browser_download_url.starts_with("https://"))
            .map(|a| Asset {
                name: a.name.clone(),
                url: a.browser_download_url.clone(),
                sha256: a.digest.as_deref().and_then(parse_digest),
                dgst_url: urls
                    .get(format!("{}.dgst", a.name).as_str())
                    .filter(|u| u.starts_with("https://"))
                    .map(|u| (*u).to_owned()),
            })
            .collect();
        out.push(Release {
            version,
            published_at: r.published_at,
            prerelease: r.prerelease,
            notes_url: r.html_url,
            assets,
        });
    }
    Ok(out)
}

/// Official release asset for a node platform (`std::env::consts::{OS, ARCH}` as reported by the agent).
pub fn asset_name_for(os: &str, arch: &str) -> Option<&'static str> {
    if !os.eq_ignore_ascii_case("linux") {
        return None;
    }
    Some(match arch {
        "x86_64" | "amd64" => "Xray-linux-64.zip",
        "aarch64" | "arm64" => "Xray-linux-arm64-v8a.zip",
        "arm" | "armv7" | "armv7l" => "Xray-linux-arm32-v7a.zip",
        "x86" | "i686" | "i386" => "Xray-linux-32.zip",
        "riscv64" => "Xray-linux-riscv64.zip",
        "s390x" => "Xray-linux-s390x.zip",
        "loongarch64" => "Xray-linux-loong64.zip",
        _ => return None,
    })
}

// ---------- client + cache ----------

struct Cached {
    at: Instant,
    fetched_at: DateTime<Utc>,
    releases: Vec<Release>,
}

pub struct XrayReleases {
    http: reqwest::Client,
    api_url: String,
    token: Option<String>,
    cache: Mutex<Option<Cached>>,
}

fn upstream(msg: impl std::fmt::Display) -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "upstream_unavailable",
        format!("cannot load the Xray release list: {msg}"),
    )
}

impl XrayReleases {
    pub fn new(api_url: String, token: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("xray-panel/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            api_url,
            token,
            cache: Mutex::new(None),
        }
    }

    fn request(&self, url: &str) -> reqwest::RequestBuilder {
        let mut req = self.http.get(url);
        if let Some(t) = &self.token {
            // Only the API host gets the token; asset downloads redirect elsewhere and never carry it.
            if url == self.list_url() {
                req = req.bearer_auth(t);
            }
        }
        req
    }

    fn list_url(&self) -> String {
        let sep = if self.api_url.contains('?') { '&' } else { '?' };
        format!("{}{sep}per_page={PER_PAGE}", self.api_url)
    }

    async fn fetch_list(&self) -> Result<Vec<Release>, ApiError> {
        let resp = self
            .request(&self.list_url())
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(upstream)?;
        let status = resp.status();
        if status == reqwest::StatusCode::FORBIDDEN
            || status == reqwest::StatusCode::TOO_MANY_REQUESTS
        {
            return Err(upstream(format!(
                "GitHub answered {status} (anonymous API limit is 60 requests/hour; set GITHUB_TOKEN to raise it)"
            )));
        }
        if !status.is_success() {
            return Err(upstream(format!("GitHub answered {status}")));
        }
        let body = resp.bytes().await.map_err(upstream)?;
        if body.len() > MAX_BODY {
            return Err(upstream("response is too large"));
        }
        parse_releases(&body).map_err(upstream)
    }

    /// Cached list (refetched after 30 minutes or on `refresh`). When GitHub is unreachable the
    /// last good answer is served with `stale = true`.
    async fn releases(
        &self,
        refresh: bool,
    ) -> Result<(Vec<Release>, DateTime<Utc>, bool), ApiError> {
        let mut guard = self.cache.lock().await;
        if let Some(c) = guard.as_ref() {
            let age = c.at.elapsed();
            if age < CACHE_TTL && (!refresh || age < MIN_REFRESH) {
                return Ok((c.releases.clone(), c.fetched_at, false));
            }
        }
        match self.fetch_list().await {
            Ok(releases) => {
                let fetched_at = Utc::now();
                *guard = Some(Cached {
                    at: Instant::now(),
                    fetched_at,
                    releases: releases.clone(),
                });
                Ok((releases, fetched_at, false))
            }
            Err(e) => match guard.as_ref() {
                Some(c) => {
                    warn!(error = %e.message, "xray release list refresh failed; serving the cached list");
                    Ok((c.releases.clone(), c.fetched_at, true))
                }
                None => Err(e),
            },
        }
    }

    /// Versions offered in the UI (only releases that ship at least one zip).
    pub async fn catalogue(&self, refresh: bool) -> Result<Catalogue, ApiError> {
        let (releases, fetched_at, stale) = self.releases(refresh).await?;
        let releases = releases
            .into_iter()
            .filter(|r| !r.assets.is_empty())
            .map(|r| ReleaseSummary {
                version: r.version,
                published_at: r.published_at,
                prerelease: r.prerelease,
                notes_url: r.notes_url,
            })
            .collect();
        Ok(Catalogue {
            releases,
            fetched_at,
            stale,
        })
    }

    async fn fetch_dgst(&self, url: &str) -> Result<String, ApiError> {
        let resp = self.request(url).send().await.map_err(upstream)?;
        if !resp.status().is_success() {
            return Err(upstream(format!(
                "checksum file answered {}",
                resp.status()
            )));
        }
        let body = resp.bytes().await.map_err(upstream)?;
        if body.len() > 64 * 1024 {
            return Err(upstream("checksum file is too large"));
        }
        parse_dgst(&String::from_utf8_lossy(&body))
            .ok_or_else(|| upstream("no SHA-256 line in the checksum file"))
    }

    /// URL + SHA-256 of `asset_name` in release `version`.
    pub async fn resolve(&self, version: &str, asset_name: &str) -> Result<Resolved, ApiError> {
        let mut releases = self.releases(false).await?.0;
        if !releases.iter().any(|r| r.version == version) {
            // A release newer than the cached list: ask GitHub once more (rate-limited by MIN_REFRESH).
            releases = self.releases(true).await?.0;
        }
        let release = releases
            .iter()
            .find(|r| r.version == version)
            .ok_or_else(|| {
                ApiError::bad_request(format!("Xray version {version} is not in the release list"))
            })?;
        let asset = release
            .assets
            .iter()
            .find(|a| a.name == asset_name)
            .ok_or_else(|| {
                ApiError::bad_request(format!("release {version} has no file {asset_name}"))
            })?;
        let sha256 = match (&asset.sha256, &asset.dgst_url) {
            (Some(s), _) => s.clone(),
            (None, Some(url)) => self.fetch_dgst(url).await?,
            (None, None) => {
                return Err(ApiError::unprocessable(
                    "the release publishes no checksum for this file; pass download_url and sha256 explicitly",
                ))
            }
        };
        Ok(Resolved {
            asset: asset.name.clone(),
            url: asset.url.clone(),
            sha256,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
      {"tag_name":"v26.10.31","draft":false,"prerelease":false,"published_at":"2026-10-31T10:00:00Z",
       "html_url":"https://github.com/XTLS/Xray-core/releases/tag/v26.10.31",
       "assets":[
         {"name":"Xray-linux-64.zip","browser_download_url":"https://github.com/x/Xray-linux-64.zip",
          "digest":"sha256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"},
         {"name":"Xray-linux-64.zip.dgst","browser_download_url":"https://github.com/x/Xray-linux-64.zip.dgst","digest":null},
         {"name":"Xray-linux-arm64-v8a.zip","browser_download_url":"https://github.com/x/Xray-linux-arm64-v8a.zip","digest":null},
         {"name":"Xray-linux-arm64-v8a.zip.dgst","browser_download_url":"https://github.com/x/Xray-linux-arm64-v8a.zip.dgst"},
         {"name":"Xray-macos-64.zip","browser_download_url":"http://insecure/Xray-macos-64.zip"}
       ]},
      {"tag_name":"v26.11.0-rc1","draft":false,"prerelease":true,"published_at":null,"assets":[]},
      {"tag_name":"v99.0.0","draft":true,"prerelease":false,"assets":[]},
      {"tag_name":"../evil","draft":false,"prerelease":false,"assets":[]}
    ]"#;

    #[test]
    fn parses_releases_and_assets() {
        let r = parse_releases(SAMPLE.as_bytes()).unwrap();
        let versions: Vec<_> = r.iter().map(|x| x.version.as_str()).collect();
        assert_eq!(versions, vec!["26.10.31", "26.11.0-rc1"]); // draft and unsafe tag dropped
        assert!(r[1].prerelease);

        let first = &r[0];
        assert_eq!(
            first.notes_url.as_deref(),
            Some("https://github.com/XTLS/Xray-core/releases/tag/v26.10.31")
        );
        // only https zip files are kept
        assert_eq!(first.assets.len(), 2);
        let a64 = &first.assets[0];
        assert_eq!(a64.sha256.as_deref(), Some(&*"a".repeat(64)));
        assert_eq!(
            a64.dgst_url.as_deref(),
            Some("https://github.com/x/Xray-linux-64.zip.dgst")
        );
        let arm = &first.assets[1];
        assert_eq!(arm.sha256, None);
        assert!(arm.dgst_url.is_some());
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_releases(b"{\"message\":\"API rate limit exceeded\"}").is_err());
        assert!(parse_releases(b"not json").is_err());
        assert_eq!(parse_releases(b"[]").unwrap(), vec![]);
    }

    #[test]
    fn digest_and_dgst_formats() {
        let h = "0123456789abcdef".repeat(4);
        assert_eq!(
            parse_digest(&format!("sha256:{h}")).as_deref(),
            Some(h.as_str())
        );
        assert_eq!(parse_digest("sha512:abc"), None);
        assert_eq!(parse_digest("sha256:short"), None);

        let dgst = format!(
            "MD5= d41d8cd98f00b204e9800998ecf8427e\nSHA1= da39a3ee5e6b4b0d3255bfef95601890afd80709\n\
             SHA2-256= {h}\nSHA2-512= {}\n",
            "b".repeat(128)
        );
        assert_eq!(parse_dgst(&dgst).as_deref(), Some(h.as_str()));
        assert_eq!(
            parse_dgst(&format!(
                "SHA256 (Xray-linux-64.zip) = {}",
                h.to_uppercase()
            ))
            .as_deref(),
            Some(h.as_str())
        );
        assert_eq!(parse_dgst("SHA2-512= 00\nMD5= 11"), None);
        assert_eq!(parse_dgst(""), None);
    }

    #[test]
    fn platform_to_asset() {
        assert_eq!(asset_name_for("linux", "x86_64"), Some("Xray-linux-64.zip"));
        assert_eq!(
            asset_name_for("Linux", "aarch64"),
            Some("Xray-linux-arm64-v8a.zip")
        );
        assert_eq!(
            asset_name_for("linux", "arm"),
            Some("Xray-linux-arm32-v7a.zip")
        );
        assert_eq!(
            asset_name_for("linux", "riscv64"),
            Some("Xray-linux-riscv64.zip")
        );
        assert_eq!(asset_name_for("macos", "aarch64"), None);
        assert_eq!(asset_name_for("linux", "sparc64"), None);
    }

    #[test]
    fn version_rule_matches_the_agents() {
        assert!(valid_version("26.10.31"));
        assert!(valid_version("26.11.0-rc1"));
        assert!(!valid_version(""));
        assert!(!valid_version(".hidden"));
        assert!(!valid_version("a/b"));
        assert!(!valid_version(&"1".repeat(33)));
    }
}
