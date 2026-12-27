//! Mihomo / Clash.Meta / FlClash YAML.
//!
//! The template is plain YAML with two placeholder lines (indentation is taken from the line):
//! `{{PROXIES}}` expands to the proxy entries, `{{PROXY_NAMES}}` to `- "name"` items.

use super::{encode::yaml_quote, model::Proxy};
use xray_common::types::{
    inbound_settings::{StreamSecurity, TransportSettings},
    ProxyProtocol,
};

pub const DEFAULT_TEMPLATE: &str = r#"mixed-port: 7890
allow-lan: false
mode: rule
log-level: info
ipv6: false
dns:
  enable: true
  nameserver:
    - https://1.1.1.1/dns-query
    - https://8.8.8.8/dns-query
proxies:
  {{PROXIES}}
proxy-groups:
  - name: "PROXY"
    type: select
    proxies:
      - "AUTO"
      {{PROXY_NAMES}}
      - DIRECT
  - name: "AUTO"
    type: url-test
    url: https://www.gstatic.com/generate_204
    interval: 300
    proxies:
      {{PROXY_NAMES}}
rules:
  - GEOIP,PRIVATE,DIRECT,no-resolve
  - MATCH,PROXY
"#;

/// Served to users without access (expired, disabled, over quota) and to users without servers:
/// a valid profile that connects nowhere, so the client still refreshes the subscription info.
pub const EMPTY_CONFIG: &str =
    "mixed-port: 7890\nmode: direct\nproxies: []\nproxy-groups: []\nrules:\n  - MATCH,DIRECT\n";

fn network_lines(t: &TransportSettings) -> Vec<String> {
    let mut l = Vec::new();
    match t {
        TransportSettings::Tcp => l.push("  network: tcp".into()),
        TransportSettings::Ws { path, host } => {
            l.push("  network: ws".into());
            l.push("  ws-opts:".into());
            l.push(format!("    path: {}", yaml_quote(path)));
            if let Some(h) = host.as_ref().filter(|h| !h.is_empty()) {
                l.push("    headers:".into());
                l.push(format!("      Host: {}", yaml_quote(h)));
            }
        }
        TransportSettings::HttpUpgrade { path, host } => {
            l.push("  network: ws".into());
            l.push("  ws-opts:".into());
            l.push(format!("    path: {}", yaml_quote(path)));
            if let Some(h) = host.as_ref().filter(|h| !h.is_empty()) {
                l.push("    headers:".into());
                l.push(format!("      Host: {}", yaml_quote(h)));
            }
            l.push("    v2ray-http-upgrade: true".into());
        }
        TransportSettings::Grpc { service_name, .. } => {
            l.push("  network: grpc".into());
            l.push("  grpc-opts:".into());
            l.push(format!(
                "    grpc-service-name: {}",
                yaml_quote(service_name)
            ));
        }
        TransportSettings::Xhttp { path, host, mode } => {
            l.push("  network: xhttp".into());
            l.push("  xhttp-opts:".into());
            l.push(format!("    path: {}", yaml_quote(path)));
            if let Some(h) = host.as_ref().filter(|h| !h.is_empty()) {
                l.push(format!("    host: {}", yaml_quote(h)));
            }
            if let Some(m) = mode.as_ref().filter(|m| !m.is_empty()) {
                l.push(format!("    mode: {}", yaml_quote(m)));
            }
        }
    }
    l
}

/// `servername_key` is `servername` for vless/vmess and `sni` for trojan.
fn tls_lines(s: &StreamSecurity, servername_key: &str, always_tls: bool) -> Vec<String> {
    let mut l = Vec::new();
    match s {
        StreamSecurity::None => {
            if !always_tls {
                l.push("  tls: false".into());
            }
        }
        StreamSecurity::Tls(t) => {
            if !always_tls {
                l.push("  tls: true".into());
            }
            l.push(format!(
                "  {servername_key}: {}",
                yaml_quote(&t.server_name)
            ));
            l.push(format!(
                "  client-fingerprint: {}",
                yaml_quote(&t.fingerprint)
            ));
            if !t.alpn.is_empty() {
                let items: Vec<String> = t.alpn.iter().map(|a| yaml_quote(a)).collect();
                l.push(format!("  alpn: [{}]", items.join(", ")));
            }
        }
        StreamSecurity::Reality(r) => {
            l.push("  tls: true".into());
            l.push(format!(
                "  {servername_key}: {}",
                yaml_quote(r.server_names.first().map_or("", String::as_str))
            ));
            l.push(format!(
                "  client-fingerprint: {}",
                yaml_quote(&r.fingerprint)
            ));
            l.push("  reality-opts:".into());
            l.push(format!(
                "    public-key: {}",
                yaml_quote(r.public_key.as_deref().unwrap_or(""))
            ));
            l.push(format!(
                "    short-id: {}",
                yaml_quote(r.short_ids.first().map_or("", String::as_str))
            ));
        }
    }
    l
}

/// One list item (`- name: ...` plus continuation lines), or `None` when Mihomo cannot express
/// the combination.
pub fn proxy_yaml(p: &Proxy) -> Option<String> {
    let mut l = vec![
        format!("- name: {}", yaml_quote(&p.name)),
        format!("  server: {}", yaml_quote(&p.host)),
        format!("  port: {}", p.port),
        "  udp: true".to_owned(),
    ];
    match p.protocol {
        ProxyProtocol::Vless => {
            l.push("  type: vless".into());
            l.push(format!("  uuid: {}", yaml_quote(&p.auth.id)));
            if !p.auth.flow.is_empty() {
                l.push(format!("  flow: {}", yaml_quote(&p.auth.flow)));
            }
            l.extend(network_lines(&p.transport));
            l.extend(tls_lines(&p.security, "servername", false));
        }
        ProxyProtocol::Vmess => {
            if matches!(p.security, StreamSecurity::Reality(_)) {
                return None;
            }
            l.push("  type: vmess".into());
            l.push(format!("  uuid: {}", yaml_quote(&p.auth.id)));
            l.push("  alterId: 0".into());
            l.push("  cipher: auto".into());
            l.extend(network_lines(&p.transport));
            l.extend(tls_lines(&p.security, "servername", false));
        }
        ProxyProtocol::Trojan => {
            if matches!(p.security, StreamSecurity::Reality(_)) {
                return None;
            }
            l.push("  type: trojan".into());
            l.push(format!("  password: {}", yaml_quote(&p.auth.password)));
            l.extend(network_lines(&p.transport));
            l.extend(tls_lines(&p.security, "sni", true));
        }
        ProxyProtocol::Shadowsocks => {
            if !matches!(p.transport, TransportSettings::Tcp)
                || !matches!(p.security, StreamSecurity::None)
            {
                return None;
            }
            l.push("  type: ss".into());
            l.push(format!("  cipher: {}", yaml_quote(&p.auth.method)));
            l.push(format!("  password: {}", yaml_quote(&p.auth.password)));
        }
    }
    Some(l.join("\n"))
}

pub fn render(template: &str, proxies: &[Proxy]) -> String {
    let entries: Vec<(&Proxy, String)> = proxies
        .iter()
        .filter_map(|p| proxy_yaml(p).map(|y| (p, y)))
        .collect();
    if entries.is_empty() {
        return EMPTY_CONFIG.to_owned();
    }
    let mut out = String::new();
    for line in template.lines() {
        let indent = &line[..line.len() - line.trim_start().len()];
        match line.trim() {
            "{{PROXIES}}" => {
                for (_, yaml) in &entries {
                    for l in yaml.lines() {
                        out.push_str(indent);
                        out.push_str(l);
                        out.push('\n');
                    }
                }
            }
            "{{PROXY_NAMES}}" => {
                for (p, _) in &entries {
                    out.push_str(indent);
                    out.push_str("- ");
                    out.push_str(&yaml_quote(&p.name));
                    out.push('\n');
                }
            }
            _ => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

/// Syntax check used when an admin saves a template: render with sample servers, parse as YAML.
pub fn validate_template(template: &str) -> Result<(), String> {
    use yaml_rust2::YamlLoader;
    let rendered = render(template, &super::response::sample_proxies());
    let docs = YamlLoader::load_from_str(&rendered).map_err(|e| format!("invalid YAML: {e}"))?;
    let doc = docs.first().ok_or("template is empty")?;
    if doc.as_hash().is_none() {
        return Err("the top level of the template must be a mapping".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subscription::uri::tests::{proxy, reality, tls};

    fn sample() -> Vec<Proxy> {
        vec![
            proxy(ProxyProtocol::Vless, TransportSettings::Tcp, reality()),
            {
                let mut p = proxy(
                    ProxyProtocol::Trojan,
                    TransportSettings::Ws {
                        path: "/t".into(),
                        host: Some("cdn.example.com".into()),
                    },
                    tls(),
                );
                p.name = "NL 1 - trojan".into();
                p
            },
        ]
    }

    #[test]
    fn default_template_renders_valid_yaml_with_all_proxies() {
        let out = render(DEFAULT_TEMPLATE, &sample());
        assert!(out.contains("  - name: \"DE 1 - reality\""));
        assert!(out.contains("    type: vless"));
        assert!(out.contains("      public-key: \"PUBKEY\""));
        assert!(out.contains("      - \"NL 1 - trojan\""));
        assert!(!out.contains("{{"));
        validate_template(DEFAULT_TEMPLATE).unwrap();

        let docs = yaml_rust2::YamlLoader::load_from_str(&out).unwrap();
        let proxies = docs[0]["proxies"].as_vec().unwrap();
        assert_eq!(proxies.len(), 2);
        assert_eq!(proxies[0]["type"].as_str(), Some("vless"));
        assert_eq!(
            proxies[0]["reality-opts"]["short-id"].as_str(),
            Some("ab12")
        );
        assert_eq!(
            proxies[1]["ws-opts"]["headers"]["Host"].as_str(),
            Some("cdn.example.com")
        );
        assert_eq!(proxies[1]["sni"].as_str(), Some("cdn.example.com"));
        assert_eq!(
            docs[0]["proxy-groups"][0]["proxies"]
                .as_vec()
                .unwrap()
                .len(),
            4,
            "AUTO + 2 names + DIRECT"
        );
    }

    #[test]
    fn no_proxies_gives_the_empty_profile() {
        assert_eq!(render(DEFAULT_TEMPLATE, &[]), EMPTY_CONFIG);
        let unsupported = proxy(ProxyProtocol::Vmess, TransportSettings::Tcp, reality());
        assert_eq!(render(DEFAULT_TEMPLATE, &[unsupported]), EMPTY_CONFIG);
        assert!(validate_template("a: [").is_err());
        assert!(validate_template("- just\n- a list").is_err());
    }

    #[test]
    fn special_characters_are_quoted() {
        let mut p = proxy(
            ProxyProtocol::Shadowsocks,
            TransportSettings::Tcp,
            StreamSecurity::None,
        );
        p.name = "x: \"y\" #z".into();
        p.auth.password = "pa\"ss\\".into();
        let out = render(DEFAULT_TEMPLATE, &[p]);
        let docs = yaml_rust2::YamlLoader::load_from_str(&out).unwrap();
        let first = &docs[0]["proxies"][0];
        assert_eq!(first["name"].as_str(), Some("x: \"y\" #z"));
        assert_eq!(first["password"].as_str(), Some("pa\"ss\\"));
    }
}
