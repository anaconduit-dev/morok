//! Local key + CSR generation and private-file helpers. The private key never leaves the node.

use anyhow::Result;
use std::{io::Write, os::unix::fs::OpenOptionsExt, path::Path};

pub struct KeyAndCsr {
    pub key_pem: String,
    pub csr_pem: String,
}

/// ECDSA P-256 key and a CSR. The CN is a placeholder: the panel puts the real `node_id` into the
/// signed certificate.
pub fn generate_key_and_csr() -> Result<KeyAndCsr> {
    let key_pair = rcgen::KeyPair::generate()?;
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new())?;
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "xray-node-pending");
    let csr = params.serialize_request(&key_pair)?;
    Ok(KeyAndCsr {
        key_pem: key_pair.serialize_pem(),
        csr_pem: csr.pem()?,
    })
}

/// Atomically writes `data` with mode 0600.
pub fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csr_and_key_are_pem() {
        let kc = generate_key_and_csr().unwrap();
        assert!(kc
            .csr_pem
            .starts_with("-----BEGIN CERTIFICATE REQUEST-----"));
        assert!(kc.key_pem.contains("PRIVATE KEY"));
    }
}
