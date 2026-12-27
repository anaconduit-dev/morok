//! Response headers for VPN clients: usage, title, refresh interval, announcement and the
//! admin-configured custom headers.

use super::model::{SubSettings, SubUser};
use crate::crypto::b64;
use axum::http::{HeaderName, HeaderValue};
use chrono::{DateTime, Duration, Utc};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Never overridable by custom headers: they would break the response or the usage accounting.
const PROTECTED: &[&str] = &[
    "content-type",
    "content-length",
    "content-encoding",
    "transfer-encoding",
    "connection",
    "host",
    "set-cookie",
    "subscription-userinfo",
];

pub fn is_protected(name: &str) -> bool {
    PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(name))
}

/// `upload=0; download=<used>; total=<limit>[; expire=<unix>]` (`total=0` means unlimited).
pub fn userinfo(u: &SubUser) -> String {
    let mut s = format!(
        "upload=0; download={}; total={}",
        u.used_bytes.max(0),
        u.traffic_limit_bytes.max(0)
    );
    if let Some(e) = u.expire_at {
        s.push_str(&format!("; expire={}", e.timestamp()));
    }
    s
}

pub fn profile_title(name: &str) -> String {
    format!("base64:{}", b64::encode_std(name.as_bytes()))
}

/// Human-readable status shown by clients that support the `Announce` header.
pub fn announce_text(u: &SubUser, settings: &SubSettings, now: DateTime<Utc>) -> Option<String> {
    let base = match u.status.as_str() {
        "expired" => "Подписка истекла".to_owned(),
        "disabled" => "Аккаунт отключён".to_owned(),
        "traffic_exceeded" => "Трафик исчерпан".to_owned(),
        _ => {
            if let Some(exp) = u.expire_at {
                let left = exp - now;
                if left < Duration::days(3) {
                    let days = (left.num_hours() + 23) / 24;
                    let text = if days <= 1 {
                        "Подписка истекает менее чем через сутки".to_owned()
                    } else {
                        format!("Подписка истекает через {days} дн.")
                    };
                    return Some(text);
                }
            }
            if u.traffic_limit_bytes > 0 && u.used_bytes * 10 >= u.traffic_limit_bytes * 9 {
                return Some("Осталось менее 10% трафика".to_owned());
            }
            return None;
        }
    };
    Some(match &settings.support_url {
        Some(url) if !url.is_empty() => format!("{base}. Поддержка: {url}"),
        _ => base,
    })
}

fn pair(name: &'static str, value: &str) -> Option<(HeaderName, HeaderValue)> {
    Some((
        HeaderName::from_static(name),
        HeaderValue::from_str(value).ok()?,
    ))
}

/// The four headers every VPN-client response carries.
pub fn standard_headers(
    u: &SubUser,
    settings: &SubSettings,
    now: DateTime<Utc>,
) -> Vec<(HeaderName, HeaderValue)> {
    let mut out = Vec::new();
    out.extend(pair("subscription-userinfo", &userinfo(u)));
    out.extend(pair("profile-title", &profile_title(&settings.brand_name)));
    out.extend(pair(
        "profile-update-interval",
        &settings.profile_update_interval_h.to_string(),
    ));
    if let Some(text) = announce_text(u, settings, now) {
        out.extend(pair(
            "announce",
            &format!("base64:{}", b64::encode_std(text.as_bytes())),
        ));
    }
    out
}

/// Merges header maps in order (later wins). Protected, malformed or non-string entries are
/// skipped.
pub fn custom_headers(maps: &[&Map<String, Value>]) -> Vec<(HeaderName, HeaderValue)> {
    let mut merged: BTreeMap<String, (HeaderName, HeaderValue)> = BTreeMap::new();
    for map in maps {
        for (k, v) in *map {
            if is_protected(k) {
                continue;
            }
            let (Ok(name), Some(text)) = (HeaderName::from_bytes(k.as_bytes()), v.as_str()) else {
                continue;
            };
            if let Ok(value) = HeaderValue::from_str(text) {
                merged.insert(name.as_str().to_owned(), (name, value));
            }
        }
    }
    merged.into_values().collect()
}

/// Used when saving settings / rules: reject what `custom_headers` would silently drop.
pub fn validate_custom_headers(map: &Map<String, Value>) -> Result<(), String> {
    for (k, v) in map {
        if HeaderName::from_bytes(k.as_bytes()).is_err() {
            return Err(format!("{k:?} is not a valid header name"));
        }
        if is_protected(k) {
            return Err(format!("header {k:?} is reserved and cannot be overridden"));
        }
        let Some(text) = v.as_str() else {
            return Err(format!("value of {k:?} must be a string"));
        };
        if text.len() > 1024 || HeaderValue::from_str(text).is_err() {
            return Err(format!("value of {k:?} is not a valid header value"));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;

    pub fn user(status: &str) -> SubUser {
        SubUser {
            id: Uuid::new_v4(),
            username: "alice".into(),
            status: status.into(),
            used_bytes: 1_000,
            traffic_limit_bytes: 10_000,
            expire_at: Some(DateTime::from_timestamp(2_000_000_000, 0).unwrap()),
            token: "t".repeat(32),
            vless_uuid: Uuid::new_v4(),
            flow: "xtls-rprx-vision".into(),
            secret_sealed: String::new(),
        }
    }

    pub fn settings() -> SubSettings {
        SubSettings {
            brand_name: "Брэнд VPN".into(),
            support_url: Some("https://t.me/support".into()),
            app_links: json!({}),
            singbox_template: None,
            mihomo_template: None,
            profile_update_interval_h: 12,
            custom_headers: Map::new(),
        }
    }

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn userinfo_and_title() {
        assert_eq!(
            userinfo(&user("active")),
            "upload=0; download=1000; total=10000; expire=2000000000"
        );
        let mut u = user("active");
        u.expire_at = None;
        u.traffic_limit_bytes = 0;
        assert_eq!(userinfo(&u), "upload=0; download=1000; total=0");
        let t = profile_title("Брэнд VPN");
        assert_eq!(
            b64::decode(t.strip_prefix("base64:").unwrap()).unwrap(),
            "Брэнд VPN".as_bytes()
        );
    }

    #[test]
    fn announcements() {
        let s = settings();
        let now = DateTime::from_timestamp(1_000_000_000, 0).unwrap();
        assert!(announce_text(&user("expired"), &s, now)
            .unwrap()
            .contains("Подписка истекла. Поддержка: https://t.me/support"));
        assert!(announce_text(&user("traffic_exceeded"), &s, now)
            .unwrap()
            .starts_with("Трафик исчерпан"));
        assert!(announce_text(&user("disabled"), &s, now)
            .unwrap()
            .starts_with("Аккаунт отключён"));
        assert!(announce_text(&user("active"), &s, now).is_none());

        let mut soon = user("active");
        soon.expire_at = Some(now + Duration::days(2));
        assert!(announce_text(&soon, &s, now)
            .unwrap()
            .contains("через 2 дн."));
        soon.expire_at = Some(now + Duration::hours(5));
        assert!(announce_text(&soon, &s, now)
            .unwrap()
            .contains("менее чем через сутки"));

        let mut low = user("active");
        low.expire_at = None;
        low.used_bytes = 9_500;
        assert!(announce_text(&low, &s, now).unwrap().contains("10%"));
    }

    #[test]
    fn standard_headers_are_complete() {
        let now = DateTime::from_timestamp(1_000_000_000, 0).unwrap();
        let h = standard_headers(&user("expired"), &settings(), now);
        let names: Vec<&str> = h.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "subscription-userinfo",
                "profile-title",
                "profile-update-interval",
                "announce"
            ]
        );
        assert_eq!(h[2].1, "12");
    }

    #[test]
    fn custom_headers_merge_filter_and_validate() {
        let global = map(
            json!({ "X-Brand": "a", "Content-Type": "evil", "Subscription-Userinfo": "x", "bad name": "v", "X-Num": 5 }),
        );
        let rule = map(json!({ "x-brand": "b", "Support-Url": "https://t.me/x" }));
        let merged = custom_headers(&[&global, &rule]);
        let names: Vec<&str> = merged.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["support-url", "x-brand"]);
        assert_eq!(merged[1].1, "b", "rule overrides the global value");

        assert!(validate_custom_headers(&global).is_err());
        assert!(validate_custom_headers(&map(json!({ "Content-Length": "1" }))).is_err());
        assert!(validate_custom_headers(&map(json!({ "X-A": 1 }))).is_err());
        assert!(
            validate_custom_headers(&map(json!({ "X-A": "ok", "Profile-Title": "t" }))).is_ok()
        );
    }
}
