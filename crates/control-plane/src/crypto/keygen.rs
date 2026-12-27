//! Generators for protocol credentials and Reality keys.

use super::{b64, random};
use anyhow::{bail, Result};
use x25519_dalek::{x25519, X25519_BASEPOINT_BYTES};

#[derive(Debug, Clone)]
pub struct X25519KeyPair {
    /// base64url without padding, as printed by `xray x25519`.
    pub private_key: String,
    pub public_key: String,
}

fn clamp(mut k: [u8; 32]) -> [u8; 32] {
    k[0] &= 248;
    k[31] &= 127;
    k[31] |= 64;
    k
}

pub fn x25519_keypair() -> Result<X25519KeyPair> {
    let private = clamp(random::bytes::<32>()?);
    let public = x25519(private, X25519_BASEPOINT_BYTES);
    Ok(X25519KeyPair {
        private_key: b64::encode_url_nopad(&private),
        public_key: b64::encode_url_nopad(&public),
    })
}

/// Reality public key for a base64url private key.
pub fn public_from_private(private_b64: &str) -> Result<String> {
    let raw = b64::decode(private_b64)?;
    let Ok(private) = <[u8; 32]>::try_from(raw.as_slice()) else {
        bail!("x25519 private key must be 32 bytes, got {}", raw.len());
    };
    Ok(b64::encode_url_nopad(&x25519(
        clamp(private),
        X25519_BASEPOINT_BYTES,
    )))
}

/// Reality shortId: 1..=8 random bytes as hex (2..=16 chars).
pub fn short_id(n_bytes: usize) -> Result<String> {
    if !(1..=8).contains(&n_bytes) {
        bail!("shortId length must be 1..=8 bytes");
    }
    random::hex_string(n_bytes)
}

/// URL-safe random password (`n_bytes` of entropy).
pub fn password(n_bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; n_bytes.max(16)];
    random::fill(&mut buf)?;
    Ok(b64::encode_url_nopad(&buf))
}

/// Subscription token: 24 random bytes -> 32 URL-safe characters.
pub fn sub_token() -> Result<String> {
    password(24)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc7748_alice() {
        // RFC 7748 section 6.1 (the private key is clamped internally).
        let private =
            hex::decode("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a")
                .unwrap();
        let expected =
            hex::decode("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a")
                .unwrap();
        let got = public_from_private(&b64::encode_url_nopad(&private)).unwrap();
        assert_eq!(b64::decode(&got).unwrap(), expected);
    }

    #[test]
    fn generated_pair_is_consistent() {
        let kp = x25519_keypair().unwrap();
        assert_eq!(public_from_private(&kp.private_key).unwrap(), kp.public_key);
        assert_eq!(kp.private_key.len(), 43);
    }

    #[test]
    fn misc() {
        assert_eq!(short_id(8).unwrap().len(), 16);
        assert!(short_id(0).is_err());
        assert!(short_id(9).is_err());
        assert_eq!(sub_token().unwrap().len(), 32);
        assert!(public_from_private("AAAA").is_err());
    }
}
