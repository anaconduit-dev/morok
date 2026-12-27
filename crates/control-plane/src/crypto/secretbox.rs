//! Authenticated encryption of secrets stored in the database (AES-256-GCM, key = APP_MASTER_KEY).
//!
//! Format: `enc:v1:` + base64(nonce[12] || ciphertext+tag). `aad` binds a value to its purpose so a
//! sealed CA key cannot be replayed as, say, a user secret.

use super::{b64, random};
use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use anyhow::{anyhow, bail, Result};

const PREFIX: &str = "enc:v1:";

pub const AAD_CA_KEY: &str = "pki:ca_key";
pub const AAD_SERVER_KEY: &str = "pki:server_key";
pub const AAD_REALITY_KEY: &str = "inbound:reality_private_key";
pub const AAD_USER_SECRET: &str = "user:credential_secret";
pub const AAD_OUTBOUND_SECRET: &str = "outbound:secret";

pub struct SecretBox {
    cipher: Aes256Gcm,
}

impl SecretBox {
    pub fn new(key: &[u8; 32]) -> Result<Self> {
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| anyhow!("invalid key: {e}"))?;
        Ok(Self { cipher })
    }

    pub fn is_sealed(value: &str) -> bool {
        value.starts_with(PREFIX)
    }

    pub fn seal(&self, plaintext: &[u8], aad: &str) -> Result<String> {
        let nonce_bytes: [u8; 12] = random::bytes()?;
        let ct = self
            .cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: plaintext,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("encryption failed"))?;
        let mut blob = nonce_bytes.to_vec();
        blob.extend_from_slice(&ct);
        Ok(format!("{PREFIX}{}", b64::encode_std(&blob)))
    }

    pub fn open(&self, sealed: &str, aad: &str) -> Result<Vec<u8>> {
        let body = sealed
            .strip_prefix(PREFIX)
            .ok_or_else(|| anyhow!("value is not sealed"))?;
        let blob = b64::decode(body)?;
        if blob.len() < 12 + 16 {
            bail!("sealed value is too short");
        }
        let (nonce, ct) = blob.split_at(12);
        self.cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ct,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("decryption failed (wrong APP_MASTER_KEY or corrupted data)"))
    }

    pub fn seal_str(&self, plaintext: &str, aad: &str) -> Result<String> {
        self.seal(plaintext.as_bytes(), aad)
    }

    pub fn open_str(&self, sealed: &str, aad: &str) -> Result<String> {
        Ok(String::from_utf8(self.open(sealed, aad)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sb(byte: u8) -> SecretBox {
        SecretBox::new(&[byte; 32]).unwrap()
    }

    #[test]
    fn round_trip_and_randomized() {
        let s = sb(1);
        let a = s.seal_str("hunter2", AAD_USER_SECRET).unwrap();
        let b = s.seal_str("hunter2", AAD_USER_SECRET).unwrap();
        assert_ne!(a, b, "nonce must differ");
        assert!(SecretBox::is_sealed(&a));
        assert_eq!(s.open_str(&a, AAD_USER_SECRET).unwrap(), "hunter2");
    }

    #[test]
    fn wrong_key_aad_or_tamper_fails() {
        let a = sb(1).seal_str("x", AAD_CA_KEY).unwrap();
        assert!(sb(2).open_str(&a, AAD_CA_KEY).is_err());
        assert!(sb(1).open_str(&a, AAD_USER_SECRET).is_err());
        let mut tampered = a.clone();
        tampered.push('A');
        assert!(sb(1).open_str(&tampered, AAD_CA_KEY).is_err());
        assert!(sb(1).open_str("plain", AAD_CA_KEY).is_err());
    }
}
