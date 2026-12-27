use anyhow::{anyhow, Result};
use std::time::Duration;
use tonic::transport::{Certificate, ClientTlsConfig, Endpoint, Identity};

/// Host part of `host:port` (IPv6 brackets stripped).
pub fn split_host(endpoint: &str) -> Result<&str> {
    let (host, _port) = endpoint
        .rsplit_once(':')
        .ok_or_else(|| anyhow!("endpoint {endpoint:?} must look like host:port"))?;
    Ok(host.trim_start_matches('[').trim_end_matches(']'))
}

/// TLS endpoint trusting only `ca_pem`; pass `client_identity = (cert, key)` for mTLS.
pub fn tls_endpoint(
    endpoint: &str,
    ca_pem: &str,
    client_identity: Option<(&str, &str)>,
) -> Result<Endpoint> {
    let host = split_host(endpoint)?;
    let mut tls = ClientTlsConfig::new()
        .ca_certificate(Certificate::from_pem(ca_pem))
        .domain_name(host.to_owned());
    if let Some((cert, key)) = client_identity {
        tls = tls.identity(Identity::from_pem(cert, key));
    }
    Ok(Endpoint::from_shared(format!("https://{endpoint}"))?
        .tls_config(tls)?
        .connect_timeout(Duration::from_secs(10))
        .tcp_nodelay(true)
        .tcp_keepalive(Some(Duration::from_secs(30)))
        .http2_keep_alive_interval(Duration::from_secs(20))
        .keep_alive_timeout(Duration::from_secs(10))
        .keep_alive_while_idle(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(
            split_host("panel.example.com:443").unwrap(),
            "panel.example.com"
        );
        assert_eq!(split_host("203.0.113.5:443").unwrap(), "203.0.113.5");
        assert_eq!(split_host("[2001:db8::1]:443").unwrap(), "2001:db8::1");
        assert!(split_host("nohost").is_err());
    }
}
