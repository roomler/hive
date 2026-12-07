//! The one hash of the crate, SHA-256.
//!
//! An id that is derived from what identifies a thing, such as the id of an event that a harness
//! reported, has to be the same on every node and through every source. So it is derived by one
//! function of this crate, with a hash that every node computes alike. The bytes that go into the
//! hash are part of the contract: each function that derives an id says how its input is laid out
//! as bytes, and a test holds a fixed input against a fixed output.

use sha2::{Digest, Sha256};

/// The SHA-256 digest of the bytes.
pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_sha_256() {
        // The known answers of FIPS 180-4 for the empty text and for `abc`.
        let digits = |bytes: [u8; 32]| bytes.map(|b| format!("{b:02x}")).concat();
        assert_eq!(
            digits(sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            digits(sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
