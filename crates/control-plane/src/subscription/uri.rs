//! Share links (`vless://`, `vmess://`, `trojan://`, `ss://`) and the Base64 list body.

use super::{
    encode::{percent_encode, url_host},
    model::Proxy,
};
use crate::crypto::b64;
use serde_json::json;
use xray_common::types::{
    inbound_settings::{StreamSecurity, TransportSettings},
    ProxyProtocol,
};

type Params = Vec<(&'static str, String)>;

fn query(params: &Params) -> String {
    params
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{k}={}", percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn transport_params(t: &TransportSettings, out: &mut Params) {
    out.push(("type", t.transport().as_str().to_owned()));
    match t {
        TransportSettings::Tcp => {}
        TransportSettings::Ws { path, host } | TransportSettings::HttpUpgrade { path, host } => {
            out.push(("path", path.clone()));
            out.push(("host", host.clone().unwrap_or_default()));
        }
        TransportSettings::Grpc {
            service_name,
            multi_mode,
        } => {
            out.push(("serviceName", service_name.clone()));
            out.push(("mode", if *multi_mode { "multi" } else { "gun" }.to_owned()));
        }
        TransportSettings::Xhttp { path, host, mode } => {
            out.push(("path", path.clone()));
            out.push(("host", host.clone().unwrap_or_default()));
            out.push(("mode", mode.clone().unwrap_or_default()));
        }
    }
}

fn security_params(s: &StreamSecurity, out: &mut Params) {
    match s {
        StreamSecurity::None => out.push(("security", "none".into())),
        StreamSecurity::Tls(t) => {
            out.push(("security", "tls".into()));
            out.push(("sni", t.server_name.clone()));
            out.push(("fp", t.fingerprint.clone()));
            out.push(("alpn", t.alpn.join(",")));
        }
        StreamSecurity::Reality(r) => {
            out.push(("security", "reality".into()));
            out.push(("sni", r.server_names.first().cloned().unwrap_or_default()));
            out.push(("fp", r.fingerprint.clone()));
            out.push(("pbk", r.public_key.clone().unwrap_or_default()));
            out.push(("sid", r.short_ids.first().cloned().unwrap_or_default()));
            out.push(("spx", r.spider_x.clone().unwrap_or_default()));
        }
    }
}

fn vless(p: &Proxy) -> String {
    let mut params: Params = vec![("encryption", "none".into()), ("flow", p.auth.flow.clone())];
    transport_params(&p.transport, &mut params);
    security_params(&p.security, &mut params);
    format!(
        "vless://{}@{}:{}?{}#{}",
        p.auth.id,
        url_host(&p.host),
        p.port,
        query(&params),
        percent_encode(&p.name)
    )
}

fn trojan(p: &Proxy) -> String {
    let mut params: Params = Vec::new();
    transport_params(&p.transport, &mut params);
    security_params(&p.security, &mut params);
    format!(
        "trojan://{}@{}:{}?{}#{}",
        percent_encode(&p.auth.password),
        url_host(&p.host),
        p.port,
        query(&params),
        percent_encode(&p.name)
    )
}

/// v2rayN-style `vmess://base64(json)`. Reality does not exist for VMess.
fn vmess(p: &Proxy) -> Option<String> {
    let (tls, sni, alpn, fp) = match &p.security {
        StreamSecurity::None => ("", String::new(), String::new(), String::new()),
        StreamSecurity::Tls(t) => (
            "tls",
            t.server_name.clone(),
            t.alpn.join(","),
            t.fingerprint.clone(),
        ),
        StreamSecurity::Reality(_) => return None,
    };
    let (path, host, kind) = match &p.transport {
        TransportSettings::Tcp => (String::new(), String::new(), "none".to_owned()),
        TransportSettings::Ws { path, host } | TransportSettings::HttpUpgrade { path, host } => (
            path.clone(),
            host.clone().unwrap_or_default(),
            "none".to_owned(),
        ),
        TransportSettings::Grpc {
            service_name,
            multi_mode,
        } => (
            service_name.clone(),
            String::new(),
            if *multi_mode { "multi" } else { "gun" }.to_owned(),
        ),
        TransportSettings::Xhttp { path, host, mode } => (
            path.clone(),
            host.clone().unwrap_or_default(),
            mode.clone().unwrap_or_else(|| "none".into()),
        ),
    };
    let doc = json!({
        "v": "2", "ps": p.name, "add": p.host, "port": p.port.to_string(), "id": p.auth.id,
        "aid": "0", "scy": "auto", "net": p.transport.transport().as_str(), "type": kind,
        "host": host, "path": path, "tls": tls, "sni": sni, "alpn": alpn, "fp": fp,
    });
    Some(format!(
        "vmess://{}",
        b64::encode_std(doc.to_string().as_bytes())
    ))
}

/// SIP002 `ss://base64url(method:password)@host:port#name`; plain TCP only.
fn shadowsocks(p: &Proxy) -> Option<String> {
    if !matches!(p.transport, TransportSettings::Tcp) || !matches!(p.security, StreamSecurity::None)
    {
        return None;
    }
    let userinfo =
        b64::encode_url_nopad(format!("{}:{}", p.auth.method, p.auth.password).as_bytes());
    Some(format!(
        "ss://{userinfo}@{}:{}#{}",
        url_host(&p.host),
        p.port,
        percent_encode(&p.name)
    ))
}

/// `None` when the protocol/transport/security combination cannot be expressed as a share link.
pub fn proxy_uri(p: &Proxy) -> Option<String> {
    match p.protocol {
        ProxyProtocol::Vless => Some(vless(p)),
        ProxyProtocol::Trojan => Some(trojan(p)),
        ProxyProtocol::Vmess => vmess(p),
        ProxyProtocol::Shadowsocks => shadowsocks(p),
    }
}

/// Subscription body for Happ, v2rayNG, Streisand, Shadowrocket: Base64 of newline-separated URIs.
pub fn encode_list(proxies: &[Proxy]) -> String {
    let lines: Vec<String> = proxies.iter().filter_map(proxy_uri).collect();
    if lines.is_empty() {
        return String::new();
    }
    b64::encode_std(lines.join("\n").as_bytes())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::subscription::model::ProxyAuth;
    use xray_common::types::inbound_settings::{RealitySettings, TlsSettings};

    pub fn proxy(
        protocol: ProxyProtocol,
        transport: TransportSettings,
        security: StreamSecurity,
    ) -> Proxy {
        Proxy {
            name: "DE 1 - reality".into(),
            protocol,
            host: "de1.example.com".into(),
            port: 443,
            auth: ProxyAuth {
                id: "11111111-1111-1111-1111-111111111111".into(),
                password: "p@ss/word".into(),
                flow: "xtls-rprx-vision".into(),
                method: "aes-256-gcm".into(),
            },
            transport,
            security,
        }
    }

    pub fn reality() -> StreamSecurity {
        StreamSecurity::Reality(RealitySettings {
            dest: "www.example.com:443".into(),
            server_names: vec!["www.example.com".into()],
            private_key: String::new(),
            public_key: Some("PUBKEY".into()),
            short_ids: vec!["ab12".into()],
            fingerprint: "chrome".into(),
            spider_x: None,
        })
    }

    pub fn tls() -> StreamSecurity {
        StreamSecurity::Tls(TlsSettings {
            server_name: "cdn.example.com".into(),
            certificate_file: String::new(),
            key_file: String::new(),
            alpn: vec!["h2".into(), "http/1.1".into()],
            fingerprint: "chrome".into(),
        })
    }

    #[test]
    fn vless_reality_link() {
        let u = proxy_uri(&proxy(
            ProxyProtocol::Vless,
            TransportSettings::Tcp,
            reality(),
        ))
        .unwrap();
        assert!(u.starts_with("vless://11111111-1111-1111-1111-111111111111@de1.example.com:443?"));
        for part in [
            "encryption=none",
            "flow=xtls-rprx-vision",
            "type=tcp",
            "security=reality",
            "sni=www.example.com",
            "fp=chrome",
            "pbk=PUBKEY",
            "sid=ab12",
        ] {
            assert!(u.contains(part), "{part} missing in {u}");
        }
        assert!(u.ends_with("#DE%201%20-%20reality"));
        assert!(!u.contains("spx="), "empty params are omitted");
    }

    #[test]
    fn vless_ws_tls_and_grpc_params() {
        let ws = TransportSettings::Ws {
            path: "/ws path".into(),
            host: Some("cdn.example.com".into()),
        };
        let u = proxy_uri(&proxy(ProxyProtocol::Vless, ws, tls())).unwrap();
        assert!(
            u.contains("type=ws")
                && u.contains("path=%2Fws%20path")
                && u.contains("host=cdn.example.com")
        );
        assert!(u.contains("security=tls") && u.contains("alpn=h2%2Chttp%2F1.1"));

        let grpc = TransportSettings::Grpc {
            service_name: "svc".into(),
            multi_mode: true,
        };
        let u = proxy_uri(&proxy(ProxyProtocol::Trojan, grpc, tls())).unwrap();
        assert!(u.starts_with("trojan://p%40ss%2Fword@de1.example.com:443?"));
        assert!(u.contains("serviceName=svc") && u.contains("mode=multi"));
    }

    #[test]
    fn vmess_link_is_base64_json_and_rejects_reality() {
        let u = proxy_uri(&proxy(ProxyProtocol::Vmess, TransportSettings::Tcp, tls())).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&b64::decode(u.strip_prefix("vmess://").unwrap()).unwrap())
                .unwrap();
        assert_eq!(json["add"], "de1.example.com");
        assert_eq!(json["port"], "443");
        assert_eq!(json["tls"], "tls");
        assert_eq!(json["net"], "tcp");
        assert!(proxy_uri(&proxy(
            ProxyProtocol::Vmess,
            TransportSettings::Tcp,
            reality()
        ))
        .is_none());
    }

    #[test]
    fn shadowsocks_link_and_limits() {
        let u = proxy_uri(&proxy(
            ProxyProtocol::Shadowsocks,
            TransportSettings::Tcp,
            StreamSecurity::None,
        ))
        .unwrap();
        let (userinfo, rest) = u.strip_prefix("ss://").unwrap().split_once('@').unwrap();
        assert_eq!(b64::decode(userinfo).unwrap(), b"aes-256-gcm:p@ss/word");
        assert!(rest.starts_with("de1.example.com:443#"));
        let ws = TransportSettings::Ws {
            path: "/".into(),
            host: None,
        };
        assert!(proxy_uri(&proxy(ProxyProtocol::Shadowsocks, ws, StreamSecurity::None)).is_none());
    }

    #[test]
    fn ipv6_host_and_list_encoding() {
        let mut p = proxy(
            ProxyProtocol::Vless,
            TransportSettings::Tcp,
            StreamSecurity::None,
        );
        p.host = "2001:db8::1".into();
        assert!(proxy_uri(&p).unwrap().contains("@[2001:db8::1]:443?"));

        assert_eq!(encode_list(&[]), "");
        let body = encode_list(&[p.clone(), p]);
        let text = String::from_utf8(b64::decode(&body).unwrap()).unwrap();
        assert_eq!(text.lines().count(), 2);
    }
}
