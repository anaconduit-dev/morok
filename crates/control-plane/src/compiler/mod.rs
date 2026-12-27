//! Compiles one node's `base_config.json` from plain models. Pure: no database, no I/O, so the
//! output (and its SHA-256) is deterministic and unit-testable.
//!
//! The result always has `"clients": []` on every inbound; users are pushed at runtime.

pub mod cycles;
pub mod inbound;
pub mod models;
pub mod outbound;
pub mod routing;
pub mod stream;

pub use models::{
    CascadeAuth, CompileError, CompiledConfig, InboundInput, NodeInput, OutboundInput,
    OutboundKind, RoutingRule,
};

use serde_json::{json, Value};
use std::collections::HashSet;
use uuid::Uuid;
use xray_common::hashing::sha256_hex;

fn check_tags<'a>(
    tags: impl Iterator<Item = &'a str>,
    seen: &mut HashSet<String>,
) -> Result<(), CompileError> {
    for tag in tags {
        if inbound::RESERVED_TAGS.contains(&tag) {
            return Err(CompileError::ReservedTag(tag.to_owned()));
        }
        if !seen.insert(tag.to_owned()) {
            return Err(CompileError::DuplicateTag(tag.to_owned()));
        }
    }
    Ok(())
}

/// Edges `owner node -> target node` of the enabled cascade outbounds.
pub fn cascade_edges(outbounds: &[OutboundInput]) -> Vec<(Uuid, Uuid)> {
    outbounds
        .iter()
        .filter(|o| o.enabled)
        .filter_map(|o| match &o.kind {
            OutboundKind::Cascade { target, .. } => Some((o.node_id, target.node_id)),
            _ => None,
        })
        .collect()
}

pub fn compile_node(
    node: &NodeInput,
    inbounds: &[InboundInput],
    outbounds: &[OutboundInput],
) -> Result<CompiledConfig, CompileError> {
    let mut inbounds: Vec<&InboundInput> = inbounds.iter().filter(|i| i.enabled).collect();
    let mut outbounds: Vec<&OutboundInput> = outbounds.iter().filter(|o| o.enabled).collect();
    inbounds.sort_by(|a, b| a.tag.cmp(&b.tag));
    outbounds.sort_by(|a, b| a.tag.cmp(&b.tag));

    // Inbound and outbound tags live in separate namespaces in Xray, but sharing one keeps
    // routing rules unambiguous, so we require global uniqueness per node.
    let mut seen = HashSet::new();
    check_tags(inbounds.iter().map(|i| i.tag.as_str()), &mut seen)?;
    check_tags(outbounds.iter().map(|o| o.tag.as_str()), &mut seen)?;

    let mut ports = HashSet::new();
    for i in &inbounds {
        if i.listen_port == node.api_port || !ports.insert(i.listen_port) {
            return Err(CompileError::DuplicatePort(i.listen_port));
        }
    }

    let mut inbounds_json = vec![json!({
        "tag": "api-in",
        "listen": "127.0.0.1",
        "port": node.api_port,
        "protocol": "dokodemo-door",
        "settings": { "address": "127.0.0.1" },
    })];
    for i in &inbounds {
        inbounds_json.push(inbound::to_json(i)?);
    }

    let mut outbounds_json = vec![
        json!({ "tag": "direct", "protocol": "freedom", "settings": {} }),
        json!({ "tag": "block", "protocol": "blackhole", "settings": {} }),
    ];
    for o in &outbounds {
        outbounds_json.push(outbound::to_json(o)?);
    }

    let inbound_tags: HashSet<&str> = inbounds.iter().map(|i| i.tag.as_str()).collect();
    let mut outbound_tags: HashSet<&str> = outbounds.iter().map(|o| o.tag.as_str()).collect();
    outbound_tags.extend(["direct", "block"]);
    let rules = routing::build(&node.routing, &inbound_tags, &outbound_tags)?;

    let doc: Value = json!({
        "log": { "loglevel": "warning" },
        "api": { "tag": "api", "services": ["HandlerService", "StatsService"] },
        "stats": {},
        "policy": {
            "levels": { "0": { "statsUserUplink": true, "statsUserDownlink": true, "statsUserOnline": true } },
            "system": { "statsInboundUplink": false, "statsInboundDownlink": false },
        },
        "inbounds": inbounds_json,
        "outbounds": outbounds_json,
        "routing": { "domainStrategy": "AsIs", "rules": rules },
    });
    let json =
        serde_json::to_string_pretty(&doc).map_err(|e| CompileError::Invalid(e.to_string()))?;
    let sha256 = sha256_hex(json.as_bytes());
    Ok(CompiledConfig { json, sha256 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use xray_common::types::{
        inbound_settings::{RealitySettings, StreamSecurity, TransportSettings},
        ProxyProtocol,
    };

    fn reality() -> StreamSecurity {
        StreamSecurity::Reality(RealitySettings {
            dest: "www.example.com:443".into(),
            server_names: vec!["www.example.com".into()],
            private_key: "cHJpdmF0ZS1rZXktcHJpdmF0ZS1rZXktcHJpdmF0ZQ".into(),
            public_key: Some("PUBKEY".into()),
            short_ids: vec!["ab12".into()],
            fingerprint: "chrome".into(),
            spider_x: None,
        })
    }

    fn inbound(node: Uuid, tag: &str, port: u16) -> InboundInput {
        InboundInput {
            id: Uuid::new_v4(),
            node_id: node,
            tag: tag.into(),
            protocol: ProxyProtocol::Vless,
            listen_addr: "0.0.0.0".into(),
            listen_port: port,
            transport: TransportSettings::Tcp,
            security: reality(),
            protocol_settings: json!({ "clients": [{ "id": "must-be-dropped" }] }),
            sniffing: true,
            public_host: Some("node-a.example.com".into()),
            public_port: Some(443),
            enabled: true,
        }
    }

    fn node(id: Uuid, rules: Vec<RoutingRule>) -> NodeInput {
        NodeInput {
            id,
            name: "a".into(),
            api_port: 10085,
            routing: rules,
        }
    }

    fn parse(c: &CompiledConfig) -> Value {
        serde_json::from_str(&c.json).unwrap()
    }

    #[test]
    fn vless_reality_inbound_has_empty_clients_and_api_plumbing() {
        let n = Uuid::new_v4();
        let c = compile_node(&node(n, vec![]), &[inbound(n, "vless-reality", 443)], &[]).unwrap();
        let v = parse(&c);
        assert_eq!(v["inbounds"][0]["tag"], "api-in");
        let i = &v["inbounds"][1];
        assert_eq!(i["protocol"], "vless");
        assert_eq!(i["settings"]["clients"], json!([]));
        assert_eq!(i["settings"]["decryption"], "none");
        assert_eq!(i["streamSettings"]["security"], "reality");
        assert_eq!(
            i["streamSettings"]["realitySettings"]["shortIds"],
            json!(["ab12"])
        );
        assert_eq!(v["routing"]["rules"][0]["outboundTag"], "api");
        assert_eq!(v["outbounds"][0]["tag"], "direct");
        assert_eq!(c.sha256.len(), 64);
    }

    #[test]
    fn output_is_deterministic_and_order_independent() {
        let n = Uuid::new_v4();
        let a = inbound(n, "a-in", 443);
        let b = inbound(n, "b-in", 8443);
        let c1 = compile_node(&node(n, vec![]), &[a.clone(), b.clone()], &[]).unwrap();
        let c2 = compile_node(&node(n, vec![]), &[b, a], &[]).unwrap();
        assert_eq!(c1.sha256, c2.sha256);
    }

    #[test]
    fn rejects_duplicates_reserved_tags_and_bad_reality_transport() {
        let n = Uuid::new_v4();
        let dup = compile_node(
            &node(n, vec![]),
            &[inbound(n, "x", 443), inbound(n, "x", 444)],
            &[],
        );
        assert!(matches!(dup, Err(CompileError::DuplicateTag(_))));
        let port = compile_node(
            &node(n, vec![]),
            &[inbound(n, "x", 443), inbound(n, "y", 443)],
            &[],
        );
        assert!(matches!(port, Err(CompileError::DuplicatePort(443))));
        let reserved = compile_node(&node(n, vec![]), &[inbound(n, "direct", 443)], &[]);
        assert!(matches!(reserved, Err(CompileError::ReservedTag(_))));
        let api_port = compile_node(&node(n, vec![]), &[inbound(n, "x", 10085)], &[]);
        assert!(matches!(api_port, Err(CompileError::DuplicatePort(10085))));

        let mut ws = inbound(n, "ws", 443);
        ws.transport = TransportSettings::Ws {
            path: "/".into(),
            host: None,
        };
        assert!(matches!(
            compile_node(&node(n, vec![]), &[ws], &[]),
            Err(CompileError::Invalid(_))
        ));
    }

    #[test]
    fn cascade_outbound_and_routing() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let target = inbound(b, "relay-in", 443);
        let out = OutboundInput {
            id: Uuid::new_v4(),
            node_id: a,
            tag: "to-b".into(),
            kind: OutboundKind::Cascade {
                target: Box::new(target),
                auth: CascadeAuth {
                    id: Some("11111111-1111-1111-1111-111111111111".into()),
                    flow: Some("xtls-rprx-vision".into()),
                    ..Default::default()
                },
            },
            enabled: true,
        };
        let rule = RoutingRule {
            inbound_tag: vec!["vless-reality".into()],
            outbound_tag: "to-b".into(),
            ..Default::default()
        };
        let c = compile_node(
            &node(a, vec![rule]),
            &[inbound(a, "vless-reality", 443)],
            std::slice::from_ref(&out),
        )
        .unwrap();
        let v = parse(&c);
        let ob = v["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "to-b")
            .unwrap();
        assert_eq!(ob["protocol"], "vless");
        assert_eq!(ob["settings"]["vnext"][0]["address"], "node-a.example.com");
        assert_eq!(
            ob["settings"]["vnext"][0]["users"][0]["flow"],
            "xtls-rprx-vision"
        );
        assert_eq!(
            ob["streamSettings"]["realitySettings"]["publicKey"],
            "PUBKEY"
        );
        assert_eq!(v["routing"]["rules"][1]["outboundTag"], "to-b");
        assert_eq!(cascade_edges(&[out]), vec![(a, b)]);
    }

    #[test]
    fn routing_to_unknown_outbound_or_inbound_fails() {
        let n = Uuid::new_v4();
        let bad_out = RoutingRule {
            outbound_tag: "nope".into(),
            ..Default::default()
        };
        assert!(matches!(
            compile_node(&node(n, vec![bad_out]), &[], &[]),
            Err(CompileError::UnknownOutbound(_))
        ));
        let bad_in = RoutingRule {
            inbound_tag: vec!["ghost".into()],
            outbound_tag: "direct".into(),
            ..Default::default()
        };
        assert!(matches!(
            compile_node(&node(n, vec![bad_in]), &[], &[]),
            Err(CompileError::UnknownInbound(_))
        ));
    }

    #[test]
    fn disabled_items_are_skipped_and_cascade_needs_public_host() {
        let n = Uuid::new_v4();
        let mut off = inbound(n, "off", 443);
        off.enabled = false;
        let c = compile_node(&node(n, vec![]), &[off], &[]).unwrap();
        assert_eq!(parse(&c)["inbounds"].as_array().unwrap().len(), 1);

        let mut target = inbound(Uuid::new_v4(), "t", 443);
        target.public_host = None;
        let out = OutboundInput {
            id: Uuid::new_v4(),
            node_id: n,
            tag: "c".into(),
            kind: OutboundKind::Cascade {
                target: Box::new(target),
                auth: CascadeAuth {
                    id: Some("x".into()),
                    ..Default::default()
                },
            },
            enabled: true,
        };
        assert!(matches!(
            compile_node(&node(n, vec![]), &[], &[out]),
            Err(CompileError::Invalid(_))
        ));
    }
}
