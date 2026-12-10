pub mod heic;
pub mod paths;
pub mod receipt_storage;

/// Lowercase hex, as `{:x}` printed digests before sha2 0.11 dropped `LowerHex`.
pub fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn hex_matches_stored_sha256_format() {
        use sha2::{Digest, Sha256};
        assert_eq!(
            super::hex(Sha256::digest(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
