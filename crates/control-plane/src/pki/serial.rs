use crate::crypto::random;
use anyhow::Result;
use rcgen::SerialNumber;

/// 16 random bytes with the top bit cleared and a non-zero first byte, so the DER INTEGER content
/// equals exactly these bytes (the hex string is what we store and match against).
pub fn random_serial() -> Result<(SerialNumber, String)> {
    let mut bytes: [u8; 16] = random::bytes()?;
    bytes[0] = (bytes[0] & 0x7f) | 0x40;
    Ok((SerialNumber::from_slice(&bytes), hex::encode(bytes)))
}
