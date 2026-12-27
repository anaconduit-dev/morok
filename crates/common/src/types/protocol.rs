string_enum! {
    /// Inbound/outbound application protocol.
    pub enum ProxyProtocol {
        Vless => "vless",
        Vmess => "vmess",
        Trojan => "trojan",
        Shadowsocks => "shadowsocks",
    }
}

string_enum! {
    /// Xray `streamSettings.network`.
    pub enum Transport {
        Tcp => "tcp",
        Ws => "ws",
        Grpc => "grpc",
        HttpUpgrade => "httpupgrade",
        Xhttp => "xhttp",
    }
}

string_enum! {
    /// Xray `streamSettings.security`.
    pub enum SecurityKind {
        None => "none",
        Tls => "tls",
        Reality => "reality",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for p in ProxyProtocol::all() {
            assert_eq!(p.as_str().parse::<ProxyProtocol>().unwrap(), *p);
        }
        assert!("quic".parse::<Transport>().is_err());
        assert_eq!(
            serde_json::to_string(&SecurityKind::Reality).unwrap(),
            "\"reality\""
        );
    }
}
