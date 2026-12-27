//! `streamSettings` for server inbounds and for client-side (cascade) outbounds.

use super::models::CompileError;
use crate::crypto::keygen;
use serde_json::{json, Map, Value};
use xray_common::types::inbound_settings::{StreamSecurity, TransportSettings};

fn put_opt(map: &mut Map<String, Value>, key: &str, value: &Option<String>) {
    if let Some(v) = value.as_ref().filter(|v| !v.is_empty()) {
        map.insert(key.to_owned(), json!(v));
    }
}

/// Transport-specific part (`network` + `<network>Settings`), identical for server and client.
fn transport_part(transport: &TransportSettings, stream: &mut Map<String, Value>) {
    match transport {
        TransportSettings::Tcp => {
            stream.insert("network".into(), json!("tcp"));
        }
        TransportSettings::Ws { path, host } => {
            stream.insert("network".into(), json!("ws"));
            let mut ws = Map::new();
            ws.insert("path".into(), json!(path));
            if let Some(h) = host.as_ref().filter(|h| !h.is_empty()) {
                ws.insert("headers".into(), json!({ "Host": h }));
            }
            stream.insert("wsSettings".into(), Value::Object(ws));
        }
        TransportSettings::Grpc {
            service_name,
            multi_mode,
        } => {
            stream.insert("network".into(), json!("grpc"));
            stream.insert(
                "grpcSettings".into(),
                json!({ "serviceName": service_name, "multiMode": multi_mode }),
            );
        }
        TransportSettings::HttpUpgrade { path, host } => {
            stream.insert("network".into(), json!("httpupgrade"));
            let mut s = Map::new();
            s.insert("path".into(), json!(path));
            put_opt(&mut s, "host", host);
            stream.insert("httpupgradeSettings".into(), Value::Object(s));
        }
        TransportSettings::Xhttp { path, host, mode } => {
            stream.insert("network".into(), json!("xhttp"));
            let mut s = Map::new();
            s.insert("path".into(), json!(path));
            put_opt(&mut s, "host", host);
            put_opt(&mut s, "mode", mode);
            stream.insert("xhttpSettings".into(), Value::Object(s));
        }
    }
}

/// Reality is only valid on transports Xray supports it for.
pub fn check_security_compat(
    transport: &TransportSettings,
    security: &StreamSecurity,
) -> Result<(), CompileError> {
    if matches!(security, StreamSecurity::Reality(_))
        && !matches!(
            transport,
            TransportSettings::Tcp
                | TransportSettings::Grpc { .. }
                | TransportSettings::Xhttp { .. }
        )
    {
        return Err(CompileError::Invalid(
            "Reality is supported only with tcp, grpc or xhttp transports".into(),
        ));
    }
    Ok(())
}

pub fn server_stream(
    transport: &TransportSettings,
    security: &StreamSecurity,
) -> Result<Value, CompileError> {
    check_security_compat(transport, security)?;
    let mut stream = Map::new();
    transport_part(transport, &mut stream);
    match security {
        StreamSecurity::None => {
            stream.insert("security".into(), json!("none"));
        }
        StreamSecurity::Tls(t) => {
            stream.insert("security".into(), json!("tls"));
            stream.insert(
                "tlsSettings".into(),
                json!({
                    "serverName": t.server_name,
                    "alpn": t.alpn,
                    "certificates": [{ "certificateFile": t.certificate_file, "keyFile": t.key_file }],
                }),
            );
        }
        StreamSecurity::Reality(r) => {
            if r.server_names.is_empty() || r.short_ids.is_empty() || r.dest.is_empty() {
                return Err(CompileError::Invalid(
                    "Reality needs dest, at least one server name and one shortId".into(),
                ));
            }
            stream.insert("security".into(), json!("reality"));
            stream.insert(
                "realitySettings".into(),
                json!({
                    "show": false,
                    "dest": r.dest,
                    "xver": 0,
                    "serverNames": r.server_names,
                    "privateKey": r.private_key,
                    "shortIds": r.short_ids,
                }),
            );
        }
    }
    Ok(Value::Object(stream))
}

/// Client side of the same inbound (used by cascade outbounds; subscriptions reuse it in stage 4).
pub fn client_stream(
    transport: &TransportSettings,
    security: &StreamSecurity,
) -> Result<Value, CompileError> {
    check_security_compat(transport, security)?;
    let mut stream = Map::new();
    transport_part(transport, &mut stream);
    match security {
        StreamSecurity::None => {
            stream.insert("security".into(), json!("none"));
        }
        StreamSecurity::Tls(t) => {
            stream.insert("security".into(), json!("tls"));
            stream.insert(
                "tlsSettings".into(),
                json!({ "serverName": t.server_name, "alpn": t.alpn, "fingerprint": t.fingerprint }),
            );
        }
        StreamSecurity::Reality(r) => {
            let public_key = match &r.public_key {
                Some(k) => k.clone(),
                None => keygen::public_from_private(&r.private_key)
                    .map_err(|e| CompileError::Invalid(format!("bad Reality private key: {e}")))?,
            };
            let server_name = r.server_names.first().cloned().unwrap_or_default();
            let short_id = r.short_ids.first().cloned().unwrap_or_default();
            let mut s = Map::new();
            s.insert("serverName".into(), json!(server_name));
            s.insert("fingerprint".into(), json!(r.fingerprint));
            s.insert("publicKey".into(), json!(public_key));
            s.insert("shortId".into(), json!(short_id));
            put_opt(&mut s, "spiderX", &r.spider_x);
            stream.insert("security".into(), json!("reality"));
            stream.insert("realitySettings".into(), Value::Object(s));
        }
    }
    Ok(Value::Object(stream))
}
