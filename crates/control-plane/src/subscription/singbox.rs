//! sing-box / SFA / SFI / Hiddify JSON.
//!
//! The template is a JSON object. Inside `outbounds`, the string `"{{PROXIES}}"` is replaced by
//! the proxy outbounds and, inside the `outbounds` list of a selector/urltest, `"{{PROXY_TAGS}}"`
//! by their tags. XHTTP is not supported by sing-box, so such servers are left out.

use super::model::Proxy;
use serde_json::{json, Value};
use xray_common::types::{
    inbound_settings::{StreamSecurity, TransportSettings},
    ProxyProtocol,
};

pub const DEFAULT_TEMPLATE: &str = r#"{
  "log": { "level": "warn" },
  "dns": {
    "servers": [
      { "tag": "remote", "address": "https://1.1.1.1/dns-query", "detour": "proxy" },
      { "tag": "local", "address": "local", "detour": "direct" }
    ],
    "final": "remote"
  },
  "inbounds": [
    { "type": "tun", "tag": "tun-in", "address": ["172.19.0.1/30"], "auto_route": true, "strict_route": true }
  ],
  "outbounds": [
    "{{PROXIES}}",
    { "type": "urltest", "tag": "auto", "outbounds": ["{{PROXY_TAGS}}"], "url": "https://www.gstatic.com/generate_204", "interval": "5m" },
    { "type": "selector", "tag": "proxy", "outbounds": ["auto", "{{PROXY_TAGS}}"], "default": "auto" },
    { "type": "direct", "tag": "direct" },
    { "type": "dns", "tag": "dns-out" }
  ],
  "route": {
    "auto_detect_interface": true,
    "final": "proxy",
    "rules": [
      { "protocol": "dns", "outbound": "dns-out" },
      { "ip_is_private": true, "outbound": "direct" }
    ]
  }
}
"#;

/// See `mihomo::EMPTY_CONFIG`.
pub const EMPTY_CONFIG: &str = r#"{"log":{"level":"warn"},"outbounds":[{"type":"direct","tag":"direct"}],"route":{"final":"direct"}}"#;

fn tls_object(s: &StreamSecurity) -> Option<Value> {
    match s {
        StreamSecurity::None => None,
        StreamSecurity::Tls(t) => Some(json!({
            "enabled": true,
            "server_name": t.server_name,
            "alpn": t.alpn,
            "utls": { "enabled": true, "fingerprint": t.fingerprint },
        })),
        StreamSecurity::Reality(r) => Some(json!({
            "enabled": true,
            "server_name": r.server_names.first().cloned().unwrap_or_default(),
            "utls": { "enabled": true, "fingerprint": r.fingerprint },
            "reality": {
                "enabled": true,
                "public_key": r.public_key.clone().unwrap_or_default(),
                "short_id": r.short_ids.first().cloned().unwrap_or_default(),
            },
        })),
    }
}

/// `Err(())` = unsupported transport; `Ok(None)` = plain TCP (no `transport` object).
fn transport_object(t: &TransportSettings) -> Result<Option<Value>, ()> {
    Ok(match t {
        TransportSettings::Tcp => None,
        TransportSettings::Ws { path, host } => {
            let mut o = json!({ "type": "ws", "path": path });
            if let Some(h) = host.as_ref().filter(|h| !h.is_empty()) {
                o["headers"] = json!({ "Host": h });
            }
            Some(o)
        }
        TransportSettings::Grpc { service_name, .. } => {
            Some(json!({ "type": "grpc", "service_name": service_name }))
        }
        TransportSettings::HttpUpgrade { path, host } => {
            let mut o = json!({ "type": "httpupgrade", "path": path });
            if let Some(h) = host.as_ref().filter(|h| !h.is_empty()) {
                o["host"] = json!(h);
            }
            Some(o)
        }
        TransportSettings::Xhttp { .. } => return Err(()),
    })
}

pub fn proxy_outbound(p: &Proxy) -> Option<Value> {
    let mut o = match p.protocol {
        ProxyProtocol::Vless => {
            let mut v = json!({ "type": "vless", "uuid": p.auth.id });
            if !p.auth.flow.is_empty() {
                v["flow"] = json!(p.auth.flow);
            }
            v
        }
        ProxyProtocol::Vmess => {
            if matches!(p.security, StreamSecurity::Reality(_)) {
                return None;
            }
            json!({ "type": "vmess", "uuid": p.auth.id, "security": "auto", "alter_id": 0 })
        }
        ProxyProtocol::Trojan => {
            if matches!(p.security, StreamSecurity::Reality(_)) {
                return None;
            }
            json!({ "type": "trojan", "password": p.auth.password })
        }
        ProxyProtocol::Shadowsocks => {
            if !matches!(p.transport, TransportSettings::Tcp)
                || !matches!(p.security, StreamSecurity::None)
            {
                return None;
            }
            return Some(json!({
                "type": "shadowsocks", "tag": p.name, "server": p.host, "server_port": p.port,
                "method": p.auth.method, "password": p.auth.password,
            }));
        }
    };
    o["tag"] = json!(p.name);
    o["server"] = json!(p.host);
    o["server_port"] = json!(p.port);
    // Trojan always uses TLS in sing-box.
    match tls_object(&p.security) {
        Some(tls) => o["tls"] = tls,
        None if p.protocol == ProxyProtocol::Trojan => return None,
        None => {}
    }
    match transport_object(&p.transport) {
        Ok(Some(t)) => o["transport"] = t,
        Ok(None) => {}
        Err(()) => return None,
    }
    Some(o)
}

/// Replaces the placeholders; errors when the template is not a JSON object.
pub fn render(template: &str, proxies: &[Proxy]) -> Result<String, String> {
    let outbounds: Vec<Value> = proxies.iter().filter_map(proxy_outbound).collect();
    if outbounds.is_empty() {
        return Ok(EMPTY_CONFIG.to_owned());
    }
    let tags: Vec<Value> = outbounds.iter().map(|o| o["tag"].clone()).collect();

    let mut doc: Value =
        serde_json::from_str(template).map_err(|e| format!("invalid JSON: {e}"))?;
    let root = doc
        .as_object_mut()
        .ok_or("the template must be a JSON object")?;
    if let Some(Value::Array(list)) = root.get_mut("outbounds") {
        let mut next = Vec::with_capacity(list.len() + outbounds.len());
        for item in list.drain(..) {
            match item {
                Value::String(s) if s == "{{PROXIES}}" => next.extend(outbounds.iter().cloned()),
                Value::Object(mut obj) => {
                    if let Some(Value::Array(names)) = obj.get_mut("outbounds") {
                        let mut spliced = Vec::with_capacity(names.len() + tags.len());
                        for n in names.drain(..) {
                            match n {
                                Value::String(s) if s == "{{PROXY_TAGS}}" => {
                                    spliced.extend(tags.iter().cloned())
                                }
                                other => spliced.push(other),
                            }
                        }
                        *names = spliced;
                    }
                    next.push(Value::Object(obj));
                }
                other => next.push(other),
            }
        }
        *list = next;
    }
    serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
}

/// Syntax check used when an admin saves a template.
pub fn validate_template(template: &str) -> Result<(), String> {
    render(template, &super::response::sample_proxies()).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subscription::uri::tests::{proxy, reality, tls};

    fn sample() -> Vec<Proxy> {
        let mut trojan = proxy(
            ProxyProtocol::Trojan,
            TransportSettings::Ws {
                path: "/t".into(),
                host: Some("cdn.example.com".into()),
            },
            tls(),
        );
        trojan.name = "NL 1 - trojan".into();
        let xhttp = proxy(
            ProxyProtocol::Vless,
            TransportSettings::Xhttp {
                path: "/x".into(),
                host: None,
                mode: None,
            },
            reality(),
        );
        vec![
            proxy(ProxyProtocol::Vless, TransportSettings::Tcp, reality()),
            trojan,
            xhttp,
        ]
    }

    #[test]
    fn default_template_splices_proxies_and_tags() {
        let out = render(DEFAULT_TEMPLATE, &sample()).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        let outs = v["outbounds"].as_array().unwrap();

        let vless = &outs[0];
        assert_eq!(vless["type"], "vless");
        assert_eq!(vless["server_port"], 443);
        assert_eq!(vless["flow"], "xtls-rprx-vision");
        assert_eq!(vless["tls"]["reality"]["public_key"], "PUBKEY");
        assert_eq!(outs[1]["transport"]["type"], "ws");
        assert_eq!(outs[1]["transport"]["headers"]["Host"], "cdn.example.com");

        let auto = outs.iter().find(|o| o["tag"] == "auto").unwrap();
        assert_eq!(
            auto["outbounds"],
            json!(["DE 1 - reality", "NL 1 - trojan"]),
            "xhttp is skipped"
        );
        let selector = outs.iter().find(|o| o["tag"] == "proxy").unwrap();
        assert_eq!(
            selector["outbounds"],
            json!(["auto", "DE 1 - reality", "NL 1 - trojan"])
        );
        assert!(!out.contains("{{"));
        validate_template(DEFAULT_TEMPLATE).unwrap();
    }

    #[test]
    fn empty_and_invalid_inputs() {
        assert_eq!(render(DEFAULT_TEMPLATE, &[]).unwrap(), EMPTY_CONFIG);
        assert!(serde_json::from_str::<Value>(EMPTY_CONFIG).is_ok());
        assert!(validate_template("{ not json").is_err());
        assert!(validate_template("[1, 2]").is_err());
    }

    #[test]
    fn outbound_shapes() {
        let ss = proxy(
            ProxyProtocol::Shadowsocks,
            TransportSettings::Tcp,
            StreamSecurity::None,
        );
        let o = proxy_outbound(&ss).unwrap();
        assert_eq!(o["method"], "aes-256-gcm");
        assert!(
            proxy_outbound(&proxy(
                ProxyProtocol::Trojan,
                TransportSettings::Tcp,
                StreamSecurity::None
            ))
            .is_none(),
            "trojan needs TLS"
        );
        let grpc = proxy(
            ProxyProtocol::Vmess,
            TransportSettings::Grpc {
                service_name: "s".into(),
                multi_mode: false,
            },
            tls(),
        );
        assert_eq!(
            proxy_outbound(&grpc).unwrap()["transport"],
            json!({ "type": "grpc", "service_name": "s" })
        );
    }
}
