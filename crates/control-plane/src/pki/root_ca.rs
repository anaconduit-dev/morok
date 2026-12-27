use super::serial::random_serial;
use anyhow::Result;
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, IsCa, KeyPair, KeyUsagePurpose,
};
use time::{Duration, OffsetDateTime};

pub const CA_COMMON_NAME: &str = "Xray Panel Root CA";
const CA_VALID_DAYS: i64 = 3650;

pub struct NewRootCa {
    pub cert_pem: String,
    pub key_pem: String,
    pub not_after_unix: i64,
}

pub(super) fn dn(common_name: &str) -> DistinguishedName {
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, common_name);
    dn
}

pub fn create() -> Result<NewRootCa> {
    let key = KeyPair::generate()?;
    let mut params = CertificateParams::default();
    params.distinguished_name = dn(CA_COMMON_NAME);
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(CA_VALID_DAYS);
    params.serial_number = Some(random_serial()?.0);
    let cert = params.self_signed(&key)?;
    Ok(NewRootCa {
        cert_pem: cert.pem(),
        key_pem: key.serialize_pem(),
        not_after_unix: params.not_after.unix_timestamp(),
    })
}
