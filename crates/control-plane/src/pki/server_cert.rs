//! The panel's gRPC server certificate: domain and IPs in the SAN.

use super::{root_ca::dn, serial::random_serial};
use anyhow::Result;
use rcgen::{
    CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair, KeyUsagePurpose, SanType,
};
use std::net::IpAddr;
use time::{Duration, OffsetDateTime};

pub const SERVER_VALID_DAYS: i64 = 365;

pub struct NewServerCert {
    pub cert_pem: String,
    pub key_pem: String,
    pub serial_hex: String,
    pub not_after_unix: i64,
    pub sans: Vec<String>,
}

/// Canonical, sorted SAN list (`dns:` / `ip:` prefixes) used to detect configuration changes.
pub fn san_list(host: &str, ips: &[IpAddr]) -> Vec<String> {
    let mut sans: Vec<String> = ips.iter().map(|ip| format!("ip:{ip}")).collect();
    sans.push(match host.parse::<IpAddr>() {
        Ok(ip) => format!("ip:{ip}"),
        Err(_) => format!("dns:{}", host.to_ascii_lowercase()),
    });
    sans.sort();
    sans.dedup();
    sans
}

fn san_types(sans: &[String]) -> Result<Vec<SanType>> {
    sans.iter()
        .map(|s| {
            Ok(if let Some(ip) = s.strip_prefix("ip:") {
                SanType::IpAddress(ip.parse()?)
            } else {
                // Ia5String is not re-exported by rcgen; its type is inferred from the variant.
                SanType::DnsName(s.trim_start_matches("dns:").to_owned().try_into()?)
            })
        })
        .collect()
}

pub fn issue(
    issuer: &Issuer<'static, KeyPair>,
    host: &str,
    ips: &[IpAddr],
) -> Result<NewServerCert> {
    let sans = san_list(host, ips);
    let key = KeyPair::generate()?;
    let mut params = CertificateParams::default();
    params.distinguished_name = dn(host);
    params.subject_alt_names = san_types(&sans)?;
    params.is_ca = IsCa::NoCa;
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(SERVER_VALID_DAYS);
    let (serial, serial_hex) = random_serial()?;
    params.serial_number = Some(serial);
    let cert = params.signed_by(&key, issuer)?;
    Ok(NewServerCert {
        cert_pem: cert.pem(),
        key_pem: key.serialize_pem(),
        serial_hex,
        not_after_unix: params.not_after.unix_timestamp(),
        sans,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn san_canonicalisation() {
        let ips: Vec<IpAddr> = vec![
            "203.0.113.5".parse().unwrap(),
            "203.0.113.5".parse().unwrap(),
        ];
        assert_eq!(
            san_list("Panel.Example.com", &ips),
            vec!["dns:panel.example.com", "ip:203.0.113.5"]
        );
        assert_eq!(san_list("192.0.2.1", &[]), vec!["ip:192.0.2.1"]);
    }
}
