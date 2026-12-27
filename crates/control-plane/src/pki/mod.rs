//! Internal PKI: Root CA (stored encrypted in PostgreSQL), panel server certificate, node certs.
//!
//! Rotation: `rotate_server_cert` issues a new server certificate. The gRPC listener loads it on
//! (re)start; agents trust the Root CA, not a leaf, so they reconnect transparently.

mod node_cert;
mod root_ca;
mod serial;
pub mod server_cert;

pub use node_cert::SignedNodeCert;

use crate::{
    crypto::secretbox::{SecretBox, AAD_CA_KEY, AAD_SERVER_KEY},
    repo::pki as repo,
};
use anyhow::{Context, Result};
use rcgen::{Issuer, KeyPair};
use sqlx::PgPool;
use std::{net::IpAddr, sync::Arc};
use tracing::info;
use uuid::Uuid;

/// Renew the server certificate when fewer days than this remain.
const RENEW_BEFORE_DAYS: i64 = 30;

pub struct ServerIdentity {
    pub cert_pem: String,
    pub key_pem: String,
}

pub struct PkiManager {
    pool: PgPool,
    secrets: Arc<SecretBox>,
    ca_cert_pem: String,
    issuer: Issuer<'static, KeyPair>,
}

impl PkiManager {
    /// Loads the Root CA, creating it on first start.
    pub async fn load_or_create(pool: &PgPool, secrets: Arc<SecretBox>) -> Result<Self> {
        let mut row = repo::load_root_ca(pool).await?;
        if row.is_none() {
            let ca = root_ca::create()?;
            let key_enc = secrets.seal_str(&ca.key_pem, AAD_CA_KEY)?;
            repo::insert_root_ca(pool, &ca.cert_pem, &key_enc, ca.not_after_unix).await?;
            info!("created new Root CA");
            // Two instances may race; whoever won is the CA.
            row = repo::load_root_ca(pool).await?;
        }
        let (cert_pem, key_enc) = row.context("root CA missing after creation")?;
        let key_pem = secrets.open_str(&key_enc, AAD_CA_KEY)?;
        let issuer = Issuer::from_ca_cert_pem(&cert_pem, KeyPair::from_pem(&key_pem)?)
            .context("load Root CA as issuer")?;
        Ok(Self {
            pool: pool.clone(),
            secrets,
            ca_cert_pem: cert_pem,
            issuer,
        })
    }

    pub fn ca_cert_pem(&self) -> &str {
        &self.ca_cert_pem
    }

    /// Active server certificate; re-issued if SANs changed or it is about to expire.
    pub async fn ensure_server_cert(&self, host: &str, ips: &[IpAddr]) -> Result<ServerIdentity> {
        let wanted = server_cert::san_list(host, ips);
        if let Some(active) = repo::active_server_cert(&self.pool).await? {
            let renew_at = chrono::Utc::now() + chrono::Duration::days(RENEW_BEFORE_DAYS);
            if active.sans == wanted && active.not_after > renew_at {
                return Ok(ServerIdentity {
                    cert_pem: active.cert_pem,
                    key_pem: self.secrets.open_str(&active.key_enc, AAD_SERVER_KEY)?,
                });
            }
            info!("server certificate needs re-issue (SAN change or expiry)");
        }
        self.rotate_server_cert(host, ips).await
    }

    /// Issues a new server certificate and makes it the active one.
    pub async fn rotate_server_cert(&self, host: &str, ips: &[IpAddr]) -> Result<ServerIdentity> {
        let new = server_cert::issue(&self.issuer, host, ips)?;
        let key_enc = self.secrets.seal_str(&new.key_pem, AAD_SERVER_KEY)?;
        repo::replace_server_cert(&self.pool, &new, &key_enc).await?;
        info!(serial = %new.serial_hex, sans = ?new.sans, "server certificate issued");
        Ok(ServerIdentity {
            cert_pem: new.cert_pem,
            key_pem: new.key_pem,
        })
    }

    pub fn sign_node_csr(
        &self,
        node_id: Uuid,
        csr_pem: &str,
        valid_days: i64,
    ) -> Result<SignedNodeCert> {
        node_cert::sign(&self.issuer, node_id, csr_pem, valid_days)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grpc::auth::parse_cert_identity;
    use rcgen::{CertificateParams, DistinguishedName, DnType};

    fn test_issuer() -> (String, Issuer<'static, KeyPair>) {
        let ca = root_ca::create().unwrap();
        let issuer =
            Issuer::from_ca_cert_pem(&ca.cert_pem, KeyPair::from_pem(&ca.key_pem).unwrap())
                .unwrap();
        (ca.cert_pem, issuer)
    }

    fn pem_to_der(pem: &str) -> Vec<u8> {
        let (_, p) = x509_parser::pem::parse_x509_pem(pem.as_bytes()).unwrap();
        p.contents
    }

    fn agent_csr() -> String {
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params.distinguished_name = DistinguishedName::new();
        params
            .distinguished_name
            .push(DnType::CommonName, "xray-node-pending");
        params.serialize_request(&key).unwrap().pem().unwrap()
    }

    #[test]
    fn node_cert_carries_node_id_and_serial() {
        let (_, issuer) = test_issuer();
        let node_id = Uuid::new_v4();
        let signed = node_cert::sign(&issuer, node_id, &agent_csr(), 30).unwrap();
        let (cn, serial) = parse_cert_identity(&pem_to_der(&signed.cert_pem)).unwrap();
        assert_eq!(cn, node_id.to_string());
        assert_eq!(serial, signed.serial_hex);
    }

    #[test]
    fn garbage_csr_is_rejected() {
        let (_, issuer) = test_issuer();
        assert!(node_cert::sign(&issuer, Uuid::new_v4(), "not a csr", 30).is_err());
    }

    #[test]
    fn server_cert_issues_with_ip_and_dns_sans() {
        let (_, issuer) = test_issuer();
        let ips: Vec<IpAddr> = vec!["203.0.113.5".parse().unwrap()];
        let cert = server_cert::issue(&issuer, "panel.example.com", &ips).unwrap();
        assert_eq!(cert.sans, vec!["dns:panel.example.com", "ip:203.0.113.5"]);
        let der = pem_to_der(&cert.cert_pem);
        let (_, parsed) = x509_parser::parse_x509_certificate(&der).unwrap();
        let san = parsed.subject_alternative_name().unwrap().unwrap();
        assert_eq!(san.value.general_names.len(), 2);
    }
}
