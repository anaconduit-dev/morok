//! Admin authentication primitives: password hashing, session tokens, cookies, rate limiting.

pub mod hmac;
pub mod jwt;
pub mod password;
pub mod ratelimit;

use axum::http::HeaderMap;
use std::net::IpAddr;

pub const COOKIE_NAME: &str = "xp_session";
pub const SESSION_TTL_SECS: i64 = 12 * 3600;
/// Required on every mutating API request (a cross-site form cannot set it without CORS).
pub const CSRF_HEADER: &str = "x-requested-with";

/// The authenticated administrator, injected by the auth middleware.
#[derive(Debug, Clone)]
pub struct Admin {
    pub name: String,
}

pub fn session_cookie(token: &str, secure: bool) -> String {
    format!(
        "{COOKIE_NAME}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_TTL_SECS}{}",
        if secure { "; Secure" } else { "" }
    )
}

pub fn clear_cookie(secure: bool) -> String {
    format!(
        "{COOKIE_NAME}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0{}",
        if secure { "; Secure" } else { "" }
    )
}

/// Value of cookie `name` in a `Cookie` header.
pub fn cookie_value<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').find_map(|pair| {
        let (k, v) = pair.trim().split_once('=')?;
        (k == name).then_some(v)
    })
}

/// Client address for rate limiting. Proxy headers are honoured only when explicitly trusted.
pub fn client_ip(headers: &HeaderMap, peer: IpAddr, trust_proxy: bool) -> IpAddr {
    if trust_proxy {
        let forwarded = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.trim().parse::<IpAddr>().ok());
        let real = headers
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<IpAddr>().ok());
        if let Some(ip) = forwarded.or(real) {
            return ip;
        }
    }
    peer
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn cookies() {
        assert_eq!(
            cookie_value("a=1; xp_session=tok; b=2", "xp_session"),
            Some("tok")
        );
        assert_eq!(cookie_value("a=1", "xp_session"), None);
        assert_eq!(cookie_value("xp_session_x=1", "xp_session"), None);
        assert!(session_cookie("t", true).contains("; Secure"));
        assert!(!session_cookie("t", false).contains("Secure"));
        assert!(session_cookie("t", false).contains("HttpOnly"));
        assert!(clear_cookie(false).contains("Max-Age=0"));
    }

    #[test]
    fn proxy_headers_only_when_trusted() {
        let mut h = HeaderMap::new();
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_static("203.0.113.9, 10.0.0.1"),
        );
        let peer: IpAddr = "10.0.0.1".parse().unwrap();
        assert_eq!(client_ip(&h, peer, false), peer);
        assert_eq!(
            client_ip(&h, peer, true),
            "203.0.113.9".parse::<IpAddr>().unwrap()
        );
        h.insert("x-forwarded-for", HeaderValue::from_static("garbage"));
        assert_eq!(client_ip(&h, peer, true), peer);
    }
}
