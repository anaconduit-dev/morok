//! Typed views of the `node_inbounds` JSONB columns. The control plane stores
//! these (secrets encrypted with `APP_MASTER_KEY`) and compiles them into Xray
//! `streamSettings`.

use super::protocol::Transport;
use serde::{Deserialize, Serialize};

fn default_fingerprint() -> String {
    "chrome".to_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RealitySettings {
    /// Camouflage target, e.g. "www.example.com:443".
    pub dest: String,
    #[serde(default)]
    pub server_names: Vec<String>,
    /// x25519 private key (base64url, raw). Secret. Empty on input = "generate / keep existing".
    #[serde(default)]
    pub private_key: String,
    /// Derived from `private_key`; published to clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_key: Option<String>,
    #[serde(default)]
    pub short_ids: Vec<String>,
    #[serde(default = "default_fingerprint")]
    pub fingerprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spider_x: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlsSettings {
    pub server_name: String,
    pub certificate_file: String,
    pub key_file: String,
    #[serde(default)]
    pub alpn: Vec<String>,
    #[serde(default = "default_fingerprint")]
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StreamSecurity {
    None,
    Tls(TlsSettings),
    Reality(RealitySettings),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TransportSettings {
    Tcp,
    Ws {
        path: String,
        host: Option<String>,
    },
    Grpc {
        service_name: String,
        #[serde(default)]
        multi_mode: bool,
    },
    #[serde(rename = "httpupgrade")]
    HttpUpgrade {
        path: String,
        host: Option<String>,
    },
    Xhttp {
        path: String,
        host: Option<String>,
        mode: Option<String>,
    },
}

impl TransportSettings {
    pub fn transport(&self) -> Transport {
        match self {
            TransportSettings::Tcp => Transport::Tcp,
            TransportSettings::Ws { .. } => Transport::Ws,
            TransportSettings::Grpc { .. } => Transport::Grpc,
            TransportSettings::HttpUpgrade { .. } => Transport::HttpUpgrade,
            TransportSettings::Xhttp { .. } => Transport::Xhttp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reality_defaults_and_tagging() {
        let json = r#"{"kind":"reality","dest":"example.com:443","server_names":["example.com"],
            "private_key":"k","short_ids":["ab"]}"#;
        match serde_json::from_str::<StreamSecurity>(json).unwrap() {
            StreamSecurity::Reality(r) => {
                assert_eq!(r.fingerprint, "chrome");
                assert!(r.public_key.is_none());
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn transport_tag() {
        let t: TransportSettings =
            serde_json::from_str(r#"{"kind":"grpc","service_name":"s"}"#).unwrap();
        assert_eq!(t.transport(), Transport::Grpc);
        let t: TransportSettings =
            serde_json::from_str(r#"{"kind":"httpupgrade","path":"/"}"#).unwrap();
        assert_eq!(t.transport(), Transport::HttpUpgrade);
    }
}
