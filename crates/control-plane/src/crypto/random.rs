//! OS randomness via `/dev/urandom` (the control plane targets Linux).

use anyhow::{Context, Result};
use std::io::Read;

pub fn fill(buf: &mut [u8]) -> Result<()> {
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(buf))
        .context("read /dev/urandom")
}

pub fn bytes<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    fill(&mut out)?;
    Ok(out)
}

pub fn hex_string(n_bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; n_bytes];
    fill(&mut buf)?;
    Ok(hex::encode(buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_values_differ() {
        assert_ne!(bytes::<32>().unwrap(), bytes::<32>().unwrap());
        assert_eq!(hex_string(16).unwrap().len(), 32);
    }
}
