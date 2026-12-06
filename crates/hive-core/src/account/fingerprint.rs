//! The one function that derives the fingerprint of an account, beside the account and the profile.

use crate::account::ProviderName;
use crate::id::{AccountFingerprint, ExternalId, sha256};

impl AccountFingerprint {
    /// The text before the parts of what a fingerprint is derived from, so that no other hash of
    /// Hive is ever equal to one.
    const DOMAIN: &'static [u8] = b"hive-account/";

    /// The layout of what a fingerprint is derived from. A new layout is a new byte here.
    const LAYOUT: u8 = 1;

    /// Derives the fingerprint of an account from its provider and the organisation id that a
    /// harness reports for it, the one way that every adapter uses (`docs/concepts/account.md`).
    ///
    /// The bytes hashed are `hive-account/`, the byte 1, the provider's name, the byte 0 and the
    /// organisation id, all in ASCII. The fingerprint is the first 8 bytes of their SHA-256, as 16
    /// lowercase hexadecimal digits. A name holds no byte 0, so the parts cannot run into each
    /// other. The provider is part of it, so that two providers whose organisation ids look alike
    /// never share a fingerprint. A token never goes in.
    pub fn derive(provider: &ProviderName, organisation: &ExternalId) -> Self {
        let mut bytes = Vec::with_capacity(64);
        bytes.extend_from_slice(Self::DOMAIN);
        bytes.push(Self::LAYOUT);
        bytes.extend_from_slice(provider.as_str().as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(organisation.as_str().as_bytes());
        let text: String = sha256(&bytes)[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Self::try_from(text).expect("16 lowercase hexadecimal digits are a fingerprint")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_is_derived_from_the_provider_and_the_organisation() {
        let organisation =
            ExternalId::try_from("5f1c0d2e-8a47-4b19-9c3e-7d60a2b4e8f1".to_owned()).unwrap();
        let anthropic: ProviderName = "anthropic".parse().unwrap();
        let print = AccountFingerprint::derive(&anthropic, &organisation);
        assert_eq!(print.as_str(), "611ddd9b9faed243");
        let other: ProviderName = "openai".parse().unwrap();
        assert_ne!(AccountFingerprint::derive(&other, &organisation), print);
        let next = ExternalId::try_from("5f1c0d2e-8a47-4b19-9c3e-7d60a2b4e8f2".to_owned()).unwrap();
        assert_ne!(AccountFingerprint::derive(&anthropic, &next), print);
    }
}
