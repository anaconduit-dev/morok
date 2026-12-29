//! Fail-fast configuration from the environment (`.env` is loaded in `main` beforehand).
//! All problems are collected and reported together.

use crate::crypto::b64;
use anyhow::{bail, Result};
use std::net::{IpAddr, SocketAddr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Text,
    Json,
}

/// Several fields are consumed only by the REST layer (stage 4).
#[allow(dead_code)]
pub struct Config {
    pub database_url: String,
    pub http_bind: SocketAddr,
    pub grpc_bind: SocketAddr,
    pub public_grpc_host: String,
    pub public_grpc_port: u16,
    /// Extra IPs: put into the server certificate SAN and offered to agents as fallback endpoints.
    pub public_grpc_ips: Vec<IpAddr>,
    pub jwt_secret: String,
    pub master_key: [u8; 32],
    pub admin_user: String,
    pub admin_password_hash: String,
    pub sub_base_url: String,
    pub log_format: LogFormat,
    pub enrollment_ttl_minutes: i64,
    /// Public base URL of the admin/panel HTTP endpoint (install script links). Default: SUB_BASE_URL.
    pub public_panel_url: String,
    /// Secret first path segment of the admin UI and API (`/<admin_path>/...`). Everything else on
    /// the site is answered with the "decoy" signal (see `http::routes::sub`). `None`: UI at the root.
    pub admin_path: Option<String>,
    /// Trust `X-Forwarded-For` / `X-Real-IP` (only behind your own reverse proxy).
    pub trust_proxy_headers: bool,
    /// Where the install script downloads the agent from; `{arch}` = `uname -m`.
    pub agent_download_url: Option<String>,
    pub agent_sha256: Option<String>,
    /// GitHub Releases API endpoint listing Xray-core versions (override for a mirror).
    pub xray_releases_url: String,
    /// Optional token for the GitHub API (raises the anonymous 60 requests/hour limit).
    pub github_token: Option<String>,
}

/// One URL segment of 8-64 characters `[A-Za-z0-9_-]`.
pub fn valid_admin_path(p: &str) -> bool {
    (8..=64).contains(&p.len())
        && p.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

pub const DEFAULT_XRAY_RELEASES_URL: &str = "https://api.github.com/repos/XTLS/Xray-core/releases";

struct Reader {
    problems: Vec<String>,
}

fn is_placeholder(v: &str) -> bool {
    v.contains("CHANGE_ME")
}

impl Reader {
    fn opt(&self, name: &str) -> Option<String> {
        std::env::var(name)
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    }

    fn required(&mut self, name: &str) -> String {
        match self.opt(name) {
            Some(v) if is_placeholder(&v) => {
                self.problems
                    .push(format!("{name} still contains the CHANGE_ME placeholder"));
                v
            }
            Some(v) => v,
            None => {
                self.problems.push(format!("{name} is required"));
                String::new()
            }
        }
    }

    fn socket(&mut self, name: &str, default: &str) -> SocketAddr {
        let raw = self.opt(name).unwrap_or_else(|| default.to_owned());
        raw.parse().unwrap_or_else(|_| {
            self.problems.push(format!(
                "{name}={raw:?} is not a socket address (host:port)"
            ));
            default.parse().expect("default is valid")
        })
    }
}

/// Parses a 32-byte key given as 64 hex chars or as base64.
pub fn parse_master_key(raw: &str) -> Result<[u8; 32]> {
    let bytes = if raw.len() == 64 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        hex::decode(raw)?
    } else {
        b64::decode(raw)?
    };
    match <[u8; 32]>::try_from(bytes.as_slice()) {
        Ok(k) => Ok(k),
        Err(_) => bail!("must decode to exactly 32 bytes (got {})", bytes.len()),
    }
}

/// Structural check of an Argon2 PHC string (`$argon2id$v=19$m=..,t=..,p=..$salt$hash`).
/// The password itself is verified in stage 4.
pub fn looks_like_argon2_phc(s: &str) -> bool {
    let parts: Vec<&str> = s.split('$').collect();
    parts.len() >= 6
        && parts[0].is_empty()
        && matches!(parts[1], "argon2id" | "argon2i" | "argon2d")
        && parts.iter().skip(2).all(|p| !p.is_empty())
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let mut r = Reader {
            problems: Vec::new(),
        };

        let database_url = r.required("DATABASE_URL");
        if !database_url.is_empty()
            && !(database_url.starts_with("postgres://")
                || database_url.starts_with("postgresql://"))
        {
            r.problems
                .push("DATABASE_URL must start with postgres:// or postgresql://".into());
        }

        let http_bind = r.socket("HTTP_BIND_ADDR", "127.0.0.1:8080");
        let grpc_bind = r.socket("GRPC_BIND_ADDR", "0.0.0.0:8443");

        let public_grpc_host = r.required("PUBLIC_GRPC_HOST");
        if public_grpc_host.contains(['/', ':', ' ']) && public_grpc_host.parse::<IpAddr>().is_err()
        {
            r.problems
                .push("PUBLIC_GRPC_HOST must be a bare host name or IP (no scheme/port)".into());
        }
        let port_raw = r.opt("PUBLIC_GRPC_PORT").unwrap_or_else(|| "443".into());
        let public_grpc_port = match port_raw.parse::<u16>() {
            Ok(p) if p > 0 => p,
            _ => {
                r.problems
                    .push(format!("PUBLIC_GRPC_PORT={port_raw:?} must be 1-65535"));
                443
            }
        };
        let mut public_grpc_ips = Vec::new();
        for item in r
            .opt("PUBLIC_GRPC_FALLBACK_IPS")
            .unwrap_or_default()
            .split(',')
        {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            match item.parse::<IpAddr>() {
                Ok(ip) => public_grpc_ips.push(ip),
                Err(_) => r
                    .problems
                    .push(format!("PUBLIC_GRPC_FALLBACK_IPS: {item:?} is not an IP")),
            }
        }

        let jwt_secret = r.required("JWT_SECRET");
        if !jwt_secret.is_empty() && !is_placeholder(&jwt_secret) && jwt_secret.len() < 32 {
            r.problems
                .push("JWT_SECRET must be at least 32 bytes".into());
        }

        let master_raw = r.required("APP_MASTER_KEY");
        let mut master_key = [0u8; 32];
        if !master_raw.is_empty() && !is_placeholder(&master_raw) {
            match parse_master_key(&master_raw) {
                Ok(k) => master_key = k,
                Err(e) => r.problems.push(format!("APP_MASTER_KEY {e}")),
            }
        }

        let admin_user = r.required("ADMIN_USER");
        let admin_password_hash = r.required("ADMIN_PASSWORD_HASH");
        if !admin_password_hash.is_empty()
            && !is_placeholder(&admin_password_hash)
            && !looks_like_argon2_phc(&admin_password_hash)
        {
            r.problems
                .push("ADMIN_PASSWORD_HASH must be an Argon2 PHC string ($argon2id$...)".into());
        }

        let sub_base_url = r.required("SUB_BASE_URL");
        if !sub_base_url.is_empty()
            && !(sub_base_url.starts_with("https://") || sub_base_url.starts_with("http://"))
        {
            r.problems
                .push("SUB_BASE_URL must be an absolute http(s) URL".into());
        }

        let log_format = match r.opt("LOG_FORMAT").as_deref() {
            None | Some("text") => LogFormat::Text,
            Some("json") => LogFormat::Json,
            Some(other) => {
                r.problems
                    .push(format!("LOG_FORMAT={other:?} must be `text` or `json`"));
                LogFormat::Text
            }
        };

        let ttl_raw = r
            .opt("ENROLLMENT_TTL_MINUTES")
            .unwrap_or_else(|| "60".into());
        let enrollment_ttl_minutes = match ttl_raw.parse::<i64>() {
            Ok(v) if (1..=10_080).contains(&v) => v,
            _ => {
                r.problems.push(format!(
                    "ENROLLMENT_TTL_MINUTES={ttl_raw:?} must be 1-10080"
                ));
                60
            }
        };

        let public_panel_url = r
            .opt("PUBLIC_PANEL_URL")
            .unwrap_or_else(|| sub_base_url.clone());
        if !public_panel_url.is_empty()
            && !(public_panel_url.starts_with("https://")
                || public_panel_url.starts_with("http://"))
        {
            r.problems
                .push("PUBLIC_PANEL_URL must be an absolute http(s) URL".into());
        }
        let admin_path = r.opt("ADMIN_PATH");
        if let Some(p) = &admin_path {
            if !valid_admin_path(p) {
                r.problems.push("ADMIN_PATH must be one path segment of 8-64 characters [A-Za-z0-9_-] (no slashes)".into());
            }
        }
        let trust_proxy_headers = match r.opt("TRUST_PROXY_HEADERS").as_deref() {
            None | Some("false") | Some("0") => false,
            Some("true") | Some("1") => true,
            Some(other) => {
                r.problems.push(format!(
                    "TRUST_PROXY_HEADERS={other:?} must be true or false"
                ));
                false
            }
        };
        let agent_download_url = r.opt("AGENT_DOWNLOAD_URL");
        if agent_download_url
            .as_deref()
            .is_some_and(|u| !u.starts_with("https://"))
        {
            r.problems
                .push("AGENT_DOWNLOAD_URL must be an https URL".into());
        }
        let agent_sha256 = r.opt("AGENT_SHA256").map(|s| s.to_ascii_lowercase());
        if agent_sha256
            .as_deref()
            .is_some_and(|s| s.len() != 64 || !s.chars().all(|c| c.is_ascii_hexdigit()))
        {
            r.problems
                .push("AGENT_SHA256 must be 64 hex characters".into());
        }
        let xray_releases_url = r
            .opt("XRAY_RELEASES_URL")
            .unwrap_or_else(|| DEFAULT_XRAY_RELEASES_URL.to_owned());
        if !xray_releases_url.starts_with("https://") {
            r.problems
                .push("XRAY_RELEASES_URL must be an https URL".into());
        }
        let github_token = r.opt("GITHUB_TOKEN");

        if !r.problems.is_empty() {
            bail!("invalid configuration:\n  - {}", r.problems.join("\n  - "));
        }
        Ok(Self {
            database_url,
            http_bind,
            grpc_bind,
            public_grpc_host,
            public_grpc_port,
            public_grpc_ips,
            jwt_secret,
            master_key,
            admin_user,
            admin_password_hash,
            sub_base_url,
            log_format,
            enrollment_ttl_minutes,
            public_panel_url,
            admin_path,
            trust_proxy_headers,
            agent_download_url,
            agent_sha256,
            xray_releases_url,
            github_token,
        })
    }

    /// `""` or `"/<admin path>"`: what precedes every admin URL.
    pub fn admin_base(&self) -> String {
        self.admin_path
            .as_ref()
            .map(|p| format!("/{p}"))
            .unwrap_or_default()
    }

    /// Whether cookies should carry the `Secure` flag.
    pub fn cookie_secure(&self) -> bool {
        self.public_panel_url.starts_with("https://")
    }

    /// `host:port` list handed to agents: technical domain first, fallback IPs after.
    pub fn control_endpoints(&self) -> Vec<String> {
        let mut out = vec![format!(
            "{}:{}",
            self.public_grpc_host, self.public_grpc_port
        )];
        for ip in &self.public_grpc_ips {
            out.push(match ip {
                IpAddr::V4(v4) => format!("{v4}:{}", self.public_grpc_port),
                IpAddr::V6(v6) => format!("[{v6}]:{}", self.public_grpc_port),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_key_formats() {
        let hex64 = "ab".repeat(32);
        assert_eq!(parse_master_key(&hex64).unwrap(), [0xab; 32]);
        let b64 = b64::encode_std(&[7u8; 32]);
        assert_eq!(parse_master_key(&b64).unwrap(), [7u8; 32]);
        assert!(parse_master_key("abcd").is_err());
        assert!(parse_master_key(&"zz".repeat(32)).is_err());
    }

    #[test]
    fn phc_shape() {
        assert!(looks_like_argon2_phc(
            "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHQ$aGFzaGhhc2g"
        ));
        assert!(!looks_like_argon2_phc("plaintext"));
        assert!(!looks_like_argon2_phc("$2b$12$abcdef"));
        assert!(!looks_like_argon2_phc("$argon2id$v=19$m=1,t=1,p=1$$hash"));
    }

    #[test]
    fn endpoints() {
        let cfg = Config {
            database_url: String::new(),
            http_bind: "127.0.0.1:1".parse().unwrap(),
            grpc_bind: "127.0.0.1:2".parse().unwrap(),
            public_grpc_host: "panel.example.com".into(),
            public_grpc_port: 443,
            public_grpc_ips: vec![
                "203.0.113.5".parse().unwrap(),
                "2001:db8::1".parse().unwrap(),
            ],
            jwt_secret: String::new(),
            master_key: [0; 32],
            admin_user: String::new(),
            admin_password_hash: String::new(),
            sub_base_url: String::new(),
            log_format: LogFormat::Text,
            enrollment_ttl_minutes: 60,
            public_panel_url: String::new(),
            admin_path: None,
            trust_proxy_headers: false,
            agent_download_url: None,
            agent_sha256: None,
            xray_releases_url: DEFAULT_XRAY_RELEASES_URL.into(),
            github_token: None,
        };
        assert_eq!(
            cfg.control_endpoints(),
            vec![
                "panel.example.com:443",
                "203.0.113.5:443",
                "[2001:db8::1]:443"
            ]
        );
    }

    #[test]
    fn admin_path_rules() {
        assert!(valid_admin_path("k3j9x0q7w2m5t8r1ab"));
        assert!(valid_admin_path("Abc_defg-1"));
        for bad in [
            "",
            "short",
            "has/slash12",
            "with space1",
            "dots.in.it1",
            &"a".repeat(65),
        ] {
            assert!(!valid_admin_path(bad), "{bad:?}");
        }
    }
}
