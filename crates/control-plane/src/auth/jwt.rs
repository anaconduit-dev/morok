//! Minimal HS256 JWT for the admin session cookie. The header is fixed and compared byte for
//! byte, so `alg: none` or algorithm confusion is impossible.

use super::hmac::{ct_eq, hmac_sha256};
use crate::crypto::b64;
use serde::{Deserialize, Serialize};

const HEADER_JSON: &str = r#"{"alg":"HS256","typ":"JWT"}"#;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Claims {
    pub sub: String,
    pub iat: i64,
    pub exp: i64,
}

fn sign(secret: &[u8], signing_input: &str) -> Vec<u8> {
    hmac_sha256(secret, signing_input.as_bytes())
}

pub fn issue(secret: &[u8], sub: &str, ttl_secs: i64, now: i64) -> String {
    let claims = Claims {
        sub: sub.to_owned(),
        iat: now,
        exp: now + ttl_secs,
    };
    let payload = serde_json::to_vec(&claims).unwrap_or_default();
    let input = format!(
        "{}.{}",
        b64::encode_url_nopad(HEADER_JSON.as_bytes()),
        b64::encode_url_nopad(&payload)
    );
    let sig = b64::encode_url_nopad(&sign(secret, &input));
    format!("{input}.{sig}")
}

/// `None` for any malformed, forged or expired token.
pub fn verify(secret: &[u8], token: &str, now: i64) -> Option<Claims> {
    let mut parts = token.split('.');
    let (header, payload, sig) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    if b64::decode(header).ok()? != HEADER_JSON.as_bytes() {
        return None;
    }
    let expected = sign(secret, &format!("{header}.{payload}"));
    if !ct_eq(&b64::decode(sig).ok()?, &expected) {
        return None;
    }
    let claims: Claims = serde_json::from_slice(&b64::decode(payload).ok()?).ok()?;
    (claims.exp > now).then_some(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

    #[test]
    fn round_trip() {
        let t = issue(SECRET, "admin", 3600, 1000);
        let c = verify(SECRET, &t, 2000).unwrap();
        assert_eq!(
            c,
            Claims {
                sub: "admin".into(),
                iat: 1000,
                exp: 4600
            }
        );
    }

    #[test]
    fn expired_wrong_secret_and_tampering_are_rejected() {
        let t = issue(SECRET, "admin", 10, 1000);
        assert!(verify(SECRET, &t, 1010).is_none(), "exp is exclusive");
        assert!(verify(b"another-secret-another-secret-xx", &t, 1001).is_none());

        let mut parts: Vec<&str> = t.split('.').collect();
        let forged_payload = b64::encode_url_nopad(br#"{"sub":"root","iat":0,"exp":9999999999}"#);
        parts[1] = &forged_payload;
        assert!(verify(SECRET, &parts.join("."), 1001).is_none());
        assert!(verify(SECRET, "a.b", 1).is_none());
        assert!(verify(SECRET, "a.b.c.d", 1).is_none());
        assert!(verify(SECRET, "", 1).is_none());
    }

    #[test]
    fn alg_none_is_rejected() {
        let header = b64::encode_url_nopad(br#"{"alg":"none","typ":"JWT"}"#);
        let payload = b64::encode_url_nopad(br#"{"sub":"admin","iat":0,"exp":9999999999}"#);
        assert!(verify(SECRET, &format!("{header}.{payload}."), 1).is_none());
        assert!(verify(SECRET, &format!("{header}.{payload}"), 1).is_none());
    }
}
