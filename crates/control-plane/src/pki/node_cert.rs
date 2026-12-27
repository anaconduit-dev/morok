//! Signing node CSRs. The node's private key never reaches the panel; the CSR's own subject and
//! extensions are ignored and replaced: `CN = node_id`, client-auth only, not a CA.

use super::{root_ca::dn, serial::random_serial};
use anyhow::{Context, Result};
use rcgen::{
    CertificateSigningRequestParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

pub struct SignedNodeCert {
    pub cert_pem: String,
    pub serial_hex: String,
    pub not_after_unix: i64,
}

pub fn sign(
    issuer: &Issuer<'static, KeyPair>,
    node_id: Uuid,
    csr_pem: &str,
    valid_days: i64,
) -> Result<SignedNodeCert> {
    let mut csr = CertificateSigningRequestParams::from_pem(csr_pem).context("invalid CSR")?;
    let params = &mut csr.params;
    params.distinguished_name = dn(&node_id.to_string());
    params.subject_alt_names = Vec::new();
    params.is_ca = IsCa::NoCa;
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::minutes(5);
    params.not_after = now + Duration::days(valid_days);
    let (serial, serial_hex) = random_serial()?;
    params.serial_number = Some(serial);
    let not_after_unix = params.not_after.unix_timestamp();

    let cert = csr.signed_by(issuer).context("sign node certificate")?;
    Ok(SignedNodeCert {
        cert_pem: cert.pem(),
        serial_hex,
        not_after_unix,
    })
}
