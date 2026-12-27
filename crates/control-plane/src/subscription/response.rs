//! Assembles the subscription response for one user and format.

use super::{
    headers::{announce_text, custom_headers, standard_headers},
    html::{self, PageData},
    mihomo,
    model::{Proxy, ProxyAuth, SubSettings, SubUser, UaRule},
    singbox, uri,
};
use axum::http::{HeaderName, HeaderValue};
use chrono::{DateTime, Utc};
use tracing::warn;
use xray_common::types::{
    inbound_settings::{RealitySettings, StreamSecurity, TlsSettings, TransportSettings},
    ClientFormat, ProxyProtocol,
};

pub struct RenderInput<'a> {
    pub user: &'a SubUser,
    pub proxies: &'a [Proxy],
    pub settings: &'a SubSettings,
    pub rule: Option<&'a UaRule>,
    pub format: ClientFormat,
    pub sub_url: &'a str,
    pub now: DateTime<Utc>,
}

pub struct Rendered {
    pub content_type: &'static str,
    pub body: String,
    pub headers: Vec<(HeaderName, HeaderValue)>,
}

/// Users without access get a valid but empty profile: the client keeps working, refreshes the
/// quota / expiry / announcement headers, and simply has no servers.
pub fn render(i: &RenderInput<'_>) -> Rendered {
    let usable: &[Proxy] = if i.user.is_active() { i.proxies } else { &[] };
    let template = |rule_tpl: Option<&String>,
                    settings_tpl: &Option<String>,
                    default: &'static str|
     -> String {
        rule_tpl
            .filter(|t| !t.trim().is_empty())
            .or(settings_tpl.as_ref().filter(|t| !t.trim().is_empty()))
            .cloned()
            .unwrap_or_else(|| default.to_owned())
    };
    let rule_template = i.rule.and_then(|r| r.template.as_ref());

    let (content_type, body, vpn_client) = match i.format {
        ClientFormat::Html => {
            let announce = announce_text(i.user, i.settings, i.now);
            let page = PageData {
                brand: &i.settings.brand_name,
                username: &i.user.username,
                status: &i.user.status,
                used_bytes: i.user.used_bytes,
                limit_bytes: i.user.traffic_limit_bytes,
                expire_at: i.user.expire_at,
                sub_url: i.sub_url,
                servers: usable.len(),
                announce: announce.as_deref(),
                support_url: i.settings.support_url.as_deref(),
                app_links: &i.settings.app_links,
            };
            ("text/html; charset=utf-8", html::render(&page), false)
        }
        ClientFormat::Base64Uri => ("text/plain; charset=utf-8", uri::encode_list(usable), true),
        ClientFormat::Mihomo => {
            let tpl = template(
                rule_template,
                &i.settings.mihomo_template,
                mihomo::DEFAULT_TEMPLATE,
            );
            (
                "text/yaml; charset=utf-8",
                mihomo::render(&tpl, usable),
                true,
            )
        }
        ClientFormat::Singbox => {
            let tpl = template(
                rule_template,
                &i.settings.singbox_template,
                singbox::DEFAULT_TEMPLATE,
            );
            let body = singbox::render(&tpl, usable).unwrap_or_else(|e| {
                warn!("sing-box template is invalid ({e}); using the built-in one");
                singbox::render(singbox::DEFAULT_TEMPLATE, usable)
                    .unwrap_or_else(|_| singbox::EMPTY_CONFIG.to_owned())
            });
            ("application/json; charset=utf-8", body, true)
        }
    };

    let mut headers = Vec::new();
    if vpn_client {
        headers.extend(standard_headers(i.user, i.settings, i.now));
    }
    let empty = serde_json::Map::new();
    let rule_headers = i.rule.map_or(&empty, |r| &r.headers);
    headers.extend(custom_headers(&[&i.settings.custom_headers, rule_headers]));
    Rendered {
        content_type,
        body,
        headers,
    }
}

/// Representative servers for template validation (admin UI) - never shown to users.
pub fn sample_proxies() -> Vec<Proxy> {
    let auth = ProxyAuth {
        id: "00000000-0000-0000-0000-000000000001".into(),
        password: "sample-password".into(),
        flow: "xtls-rprx-vision".into(),
        method: "aes-256-gcm".into(),
    };
    vec![
        Proxy {
            name: "Sample Reality".into(),
            protocol: ProxyProtocol::Vless,
            host: "reality.example.com".into(),
            port: 443,
            auth: auth.clone(),
            transport: TransportSettings::Tcp,
            security: StreamSecurity::Reality(RealitySettings {
                dest: "www.example.com:443".into(),
                server_names: vec!["www.example.com".into()],
                private_key: String::new(),
                public_key: Some("sample-public-key".into()),
                short_ids: vec!["ab12".into()],
                fingerprint: "chrome".into(),
                spider_x: None,
            }),
        },
        Proxy {
            name: "Sample Trojan WS".into(),
            protocol: ProxyProtocol::Trojan,
            host: "cdn.example.com".into(),
            port: 443,
            auth,
            transport: TransportSettings::Ws {
                path: "/ws".into(),
                host: Some("cdn.example.com".into()),
            },
            security: StreamSecurity::Tls(TlsSettings {
                server_name: "cdn.example.com".into(),
                certificate_file: String::new(),
                key_file: String::new(),
                alpn: vec!["h2".into()],
                fingerprint: "chrome".into(),
            }),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::b64;
    use crate::subscription::headers::tests::{settings, user};
    use serde_json::{json, Map, Value};
    use uuid::Uuid;

    fn input<'a>(
        u: &'a SubUser,
        proxies: &'a [Proxy],
        s: &'a SubSettings,
        rule: Option<&'a UaRule>,
        format: ClientFormat,
    ) -> RenderInput<'a> {
        RenderInput {
            user: u,
            proxies,
            settings: s,
            rule,
            format,
            sub_url: "https://sub.example.com/s/abcdefghijklmnop",
            now: DateTime::from_timestamp(1_000_000_000, 0).unwrap(),
        }
    }

    fn header<'a>(r: &'a Rendered, name: &str) -> Option<&'a str> {
        r.headers
            .iter()
            .find(|(n, _)| n.as_str() == name)
            .and_then(|(_, v)| v.to_str().ok())
    }

    #[test]
    fn active_user_gets_servers_and_standard_headers() {
        let (u, s, proxies) = (user("active"), settings(), sample_proxies());
        let r = render(&input(&u, &proxies, &s, None, ClientFormat::Base64Uri));
        let text = String::from_utf8(b64::decode(&r.body).unwrap()).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().next().unwrap().starts_with("vless://"));
        assert_eq!(r.content_type, "text/plain; charset=utf-8");
        assert_eq!(
            header(&r, "subscription-userinfo"),
            Some("upload=0; download=1000; total=10000; expire=2000000000")
        );
        assert!(header(&r, "profile-title").unwrap().starts_with("base64:"));
        assert_eq!(header(&r, "profile-update-interval"), Some("12"));
        assert!(header(&r, "announce").is_none());
    }

    #[test]
    fn inactive_users_get_an_empty_profile_but_fresh_headers() {
        let (s, proxies) = (settings(), sample_proxies());
        for status in ["expired", "disabled", "traffic_exceeded"] {
            let u = user(status);
            let uri = render(&input(&u, &proxies, &s, None, ClientFormat::Base64Uri));
            assert_eq!(uri.body, "", "{status}: no servers");
            assert!(
                header(&uri, "announce").is_some(),
                "{status}: announcement present"
            );
            assert!(header(&uri, "subscription-userinfo").is_some());

            assert_eq!(
                render(&input(&u, &proxies, &s, None, ClientFormat::Mihomo)).body,
                mihomo::EMPTY_CONFIG
            );
            assert_eq!(
                render(&input(&u, &proxies, &s, None, ClientFormat::Singbox)).body,
                singbox::EMPTY_CONFIG
            );
            let html = render(&input(&u, &proxies, &s, None, ClientFormat::Html));
            assert!(!html.body.contains("happ://"));
            assert!(
                header(&html, "subscription-userinfo").is_none(),
                "browsers get no accounting headers"
            );
        }
    }

    #[test]
    fn rule_template_and_headers_take_precedence() {
        let (u, mut s, proxies) = (user("active"), settings(), sample_proxies());
        s.mihomo_template = Some("from-settings: true\nproxies:\n  {{PROXIES}}\n".into());
        s.custom_headers = json!({ "X-Brand": "global", "Content-Type": "evil" })
            .as_object()
            .cloned()
            .unwrap();
        let rule = UaRule {
            id: Uuid::new_v4(),
            priority: 1,
            match_kind: "contains".into(),
            pattern: "x".into(),
            format: ClientFormat::Mihomo,
            template: Some("from-rule: true\nproxies:\n  {{PROXIES}}\n".into()),
            headers: json!({ "X-Brand": "rule", "Routing-Url": "https://r" })
                .as_object()
                .cloned()
                .unwrap(),
        };
        let r = render(&input(&u, &proxies, &s, Some(&rule), ClientFormat::Mihomo));
        assert!(r.body.starts_with("from-rule: true"));
        assert_eq!(header(&r, "x-brand"), Some("rule"));
        assert_eq!(header(&r, "routing-url"), Some("https://r"));
        assert_eq!(
            r.headers
                .iter()
                .filter(|(n, _)| n.as_str() == "content-type")
                .count(),
            0
        );

        let without_rule = render(&input(&u, &proxies, &s, None, ClientFormat::Mihomo));
        assert!(without_rule.body.starts_with("from-settings: true"));
        assert_eq!(header(&without_rule, "x-brand"), Some("global"));
    }

    #[test]
    fn broken_singbox_template_falls_back_to_the_default() {
        let (u, mut s, proxies) = (user("active"), settings(), sample_proxies());
        s.singbox_template = Some("{ not json".into());
        let r = render(&input(&u, &proxies, &s, None, ClientFormat::Singbox));
        let v: Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(v["outbounds"][0]["type"], "vless");
        assert_eq!(r.content_type, "application/json; charset=utf-8");
        let _ = Map::<String, Value>::new();
    }
}
