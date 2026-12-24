//! The version of a definition: a hash of its file's content.
//!
//! A version is `sha256:` and the 64 lowercase hexadecimal digits of the SHA-256 of the file's
//! text, as `crate::file::text_of` gives it: without a byte order mark, and with LF alone. So one
//! commit checked out on Windows, with CR LF, and on Linux has one version, and a file has the
//! same version on every node. It is the content of `DefinitionVersion` of `hive-core`, which the
//! events that name a definition carry: `plan.matched` and `plan.checked` in the source of their
//! shape, and `template.ran`. A file of many definitions, as the rules of the router, gives each of
//! them the version of the file. A version is no counter, and is never compared by order.
//!
//! The text is the file's bytes with two changes and no other: each CR LF becomes LF, and a byte
//! order mark at the start is taken off. A CR that no LF follows, a lone CR, stays as it is. TOML
//! refuses a lone CR wherever it stands, in a string and in a comment, so a TOML file that loads
//! holds none. YAML reads a lone CR as the end of a line, as it reads LF, in a block of text as
//! well, so two YAML texts, or the front matter of two roles, that differ only where one ends a
//! line with a lone CR and the other with LF read alike, and are two versions. In the body of a
//! role a lone CR is part of the text. No editor or checkout of git writes a lone CR of itself,
//! and a definition whose version changes is read again, which is all that a version changing
//! asks.
//!
//! A file that Hive ships has the version of its text as well, so a run says which shipped price
//! table it was priced with.

use hive_core::id::ExternalId;
use hive_core::plan::DefinitionVersion;

/// How often the daemon scans its roots, in milliseconds.
pub const SCAN_EVERY_MS: u64 = 2_000;

/// Every how many scans every file is read again, whatever its stamp says: about a minute. It
/// finds a change that kept the stamp, as where a tool sets the time of a file back
/// (`crate::registry`, A file that a scan passes over).
pub const VERIFY_EVERY: u64 = 30;

/// The prefix of every version.
pub const PREFIX: &str = "sha256:";

/// The SHA-256 of what a file holds, by which a scan knows bytes that it has read before.
pub(crate) type Digest = [u8; 32];

/// The hash of the bytes of a file.
pub(crate) fn digest_of(bytes: &[u8]) -> Digest {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).into()
}

/// The version of a file's text.
pub fn version_of(text: &str) -> DefinitionVersion {
    let hex: String = digest_of(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let id = ExternalId::try_from(format!("{PREFIX}{hex}"))
        .unwrap_or_else(|_| unreachable!("71 printable characters are an external id"));
    DefinitionVersion::new(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_sha256_and_64_lowercase_hex_digits() {
        let version = version_of("");
        assert_eq!(
            version.as_str(),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let other = version_of("a = 1\n");
        assert_ne!(version, other);
        let hex = other.as_str().strip_prefix(PREFIX).unwrap_or_default();
        assert_eq!(hex.len(), 64);
        assert!(
            hex.chars()
                .all(|digit| matches!(digit, '0'..='9' | 'a'..='f'))
        );
    }
}
