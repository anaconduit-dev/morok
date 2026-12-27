use super::{
    models::{CompileError, InboundInput},
    stream,
};
use serde_json::{json, Map, Value};
use xray_common::types::ProxyProtocol;

/// Tags used by the generated API plumbing and default outbounds.
pub const RESERVED_TAGS: &[&str] = &["api", "api-in", "direct", "block"];

fn protocol_settings(i: &InboundInput) -> Value {
    let mut settings = match i.protocol {
        ProxyProtocol::Vless => json!({ "decryption": "none" }),
        ProxyProtocol::Vmess | ProxyProtocol::Trojan => json!({}),
        ProxyProtocol::Shadowsocks => json!({ "network": "tcp,udp" }),
    }
    .as_object()
    .cloned()
    .unwrap_or_default();

    // Admin-provided extras, but `clients` is always empty: users are added at runtime.
    if let Some(extra) = i.protocol_settings.as_object() {
        for (k, v) in extra {
            if k != "clients" {
                settings.insert(k.clone(), v.clone());
            }
        }
    }
    settings.insert("clients".into(), json!([]));
    Value::Object(settings)
}

pub fn to_json(i: &InboundInput) -> Result<Value, CompileError> {
    let mut obj = Map::new();
    obj.insert("tag".into(), json!(i.tag));
    obj.insert("listen".into(), json!(i.listen_addr));
    obj.insert("port".into(), json!(i.listen_port));
    obj.insert("protocol".into(), json!(i.protocol.as_str()));
    obj.insert("settings".into(), protocol_settings(i));
    obj.insert(
        "streamSettings".into(),
        stream::server_stream(&i.transport, &i.security)?,
    );
    obj.insert(
        "sniffing".into(),
        if i.sniffing {
            json!({ "enabled": true, "destOverride": ["http", "tls", "quic"] })
        } else {
            json!({ "enabled": false })
        },
    );
    Ok(Value::Object(obj))
}
