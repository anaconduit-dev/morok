use super::{
    models::{CascadeAuth, CompileError, InboundInput, OutboundInput, OutboundKind},
    stream,
};
use serde_json::{json, Map, Value};
use xray_common::types::ProxyProtocol;

fn missing(what: &str, tag: &str) -> CompileError {
    CompileError::Invalid(format!("cascade outbound {tag:?}: {what}"))
}

/// Address and port clients (and cascades) use to reach an inbound.
pub fn public_endpoint(target: &InboundInput, tag: &str) -> Result<(String, u16), CompileError> {
    let host = target
        .public_host
        .clone()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| missing("target inbound has no public_host", tag))?;
    Ok((host, target.public_port.unwrap_or(target.listen_port)))
}

fn cascade_json(
    tag: &str,
    target: &InboundInput,
    auth: &CascadeAuth,
) -> Result<Value, CompileError> {
    let (address, port) = public_endpoint(target, tag)?;
    let id = || {
        auth.id
            .clone()
            .ok_or_else(|| missing("credentials need `id`", tag))
    };
    let password = || {
        auth.password
            .clone()
            .ok_or_else(|| missing("credentials need `password`", tag))
    };

    let (protocol, settings) = match target.protocol {
        ProxyProtocol::Vless => {
            let mut user = json!({ "id": id()?, "encryption": "none" });
            if let Some(flow) = auth.flow.as_ref().filter(|f| !f.is_empty()) {
                user["flow"] = json!(flow);
            }
            (
                "vless",
                json!({ "vnext": [{ "address": address, "port": port, "users": [user] }] }),
            )
        }
        ProxyProtocol::Vmess => (
            "vmess",
            json!({ "vnext": [{ "address": address, "port": port, "users": [{ "id": id()?, "security": "auto" }] }] }),
        ),
        ProxyProtocol::Trojan => (
            "trojan",
            json!({ "servers": [{ "address": address, "port": port, "password": password()? }] }),
        ),
        ProxyProtocol::Shadowsocks => {
            let method = auth.method.clone().unwrap_or_else(|| "aes-256-gcm".into());
            (
                "shadowsocks",
                json!({ "servers": [{ "address": address, "port": port, "method": method, "password": password()? }] }),
            )
        }
    };
    Ok(json!({
        "tag": tag,
        "protocol": protocol,
        "settings": settings,
        "streamSettings": stream::client_stream(&target.transport, &target.security)?,
    }))
}

pub fn to_json(o: &OutboundInput) -> Result<Value, CompileError> {
    match &o.kind {
        OutboundKind::Freedom => Ok(json!({ "tag": o.tag, "protocol": "freedom", "settings": {} })),
        OutboundKind::Blackhole => {
            Ok(json!({ "tag": o.tag, "protocol": "blackhole", "settings": {} }))
        }
        OutboundKind::Proxy { raw } => {
            let mut obj: Map<String, Value> = raw.as_object().cloned().ok_or_else(|| {
                CompileError::Invalid(format!("outbound {:?}: settings must be an object", o.tag))
            })?;
            if !obj.get("protocol").is_some_and(Value::is_string) {
                return Err(CompileError::Invalid(format!(
                    "outbound {:?}: missing `protocol`",
                    o.tag
                )));
            }
            obj.insert("tag".into(), json!(o.tag));
            Ok(Value::Object(obj))
        }
        OutboundKind::Cascade { target, auth } => cascade_json(&o.tag, target, auth),
    }
}
