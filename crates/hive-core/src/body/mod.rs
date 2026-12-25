//! Bodies: what was said, kept apart from the facts and referred to.
//!
//! A record carries facts about what happened: ids, names, numbers, times and closed kinds. It
//! does not carry what was said (`docs/concepts/event.md`, Content is separate). Text that an
//! agent or a person wrote in their own words is a body: a prompt, model output and tool output,
//! and in the same way the title of a task, the text of a checklist item, the question of a
//! needs-you item, a line of a brief, the statement of a finding and the diff of a proposal. A
//! body passes the sanitizer before it is written, is stored as a blob addressed by the hash of
//! its content, and is subject to retention (`docs/concepts/storage.md`). A record refers to it by
//! a [`BodyRef`].
//!
//! So a record can be shown, summed and forwarded between nodes without anyone's words in it, and
//! a body that retention removed leaves the record whole. The hash is computed by the store when
//! it writes the body, and not here.
//!
//! Two kinds of event ask more of the scheme than [`BodyRef`] says: a writer makes no
//! `needs_you.rules_confirmed` and no `template.confirmed` with another one than `sha256`, since the
//! person confirms the rules and the templates by the hash of their text
//! (`event::needs::RulesConfirmed`, `event::template::Confirmed`). It stands here and not in the doc
//! of the type, which is a part of the document of the API.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A reference to a body, as the store made it. A leaf type.
///
/// Only the store makes a reference, when it writes the body, and only the store resolves one.
/// Nothing else derives a reference from a body, or compares a body with one. The scheme before
/// the colon names how the store made the reference, so a store can begin to make references in
/// another way, such as a keyed hash, without a new version of any kind, and an older node still
/// reads and forwards them. Whether a way is keyed is the store's decision.
///
/// The text is `<scheme>:<digest>`. The scheme is 1 to 16 characters, a lowercase letter first,
/// then lowercase letters, digits and hyphens. The digest is lowercase hexadecimal, 32 to 128
/// digits, an even number of them. The one scheme of today is `sha256`, the SHA-256 hash of the
/// content, with exactly 64 digits. A reference with another scheme is read, kept and written
/// back as it came, and nothing in this crate interprets it. Serialised as the text,
/// `"sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"`.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "body_ref_schema")]
pub struct BodyRef(String);

impl BodyRef {
    /// The longest scheme, in characters.
    pub const MAX_SCHEME: usize = 16;
    /// The fewest digits of a digest.
    pub const MIN_DIGEST: usize = 32;
    /// The most digits of a digest.
    pub const MAX_DIGEST: usize = 128;

    /// The text of the reference.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for BodyRef {
    type Error = BodyRefError;

    fn try_from(text: String) -> Result<Self, BodyRefError> {
        let (scheme, digest) = text.split_once(':').ok_or(BodyRefError)?;
        let mut chars = scheme.bytes();
        let scheme_fits = scheme.len() <= Self::MAX_SCHEME
            && chars.next().is_some_and(|b| b.is_ascii_lowercase())
            && chars.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        let digits = digest.len();
        let digest_fits = (Self::MIN_DIGEST..=Self::MAX_DIGEST).contains(&digits)
            && digits % 2 == 0
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        let known_fits = scheme != "sha256" || digits == 64;
        if scheme_fits && digest_fits && known_fits {
            Ok(Self(text))
        } else {
            Err(BodyRefError)
        }
    }
}

impl From<BodyRef> for String {
    fn from(body: BodyRef) -> Self {
        body.0
    }
}

/// The schema of a reference to a body: a scheme, a colon and an even number of 32 to 128
/// lowercase hexadecimal digits, 64 of them for `sha256`.
fn body_ref_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::text_except(
        "^[a-z][a-z0-9-]{0,15}:(?:[0-9a-f]{2}){16,64}$",
        "^sha256:(?:(?:[0-9a-f]{2}){16,31}|(?:[0-9a-f]{2}){33,64})$",
        2 + BodyRef::MIN_DIGEST,
        BodyRef::MAX_SCHEME + 1 + BodyRef::MAX_DIGEST,
    )
}

/// Why a text is not a reference to a body.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BodyRefError;

impl fmt::Display for BodyRefError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a body is referred to as a scheme, a colon and 32 to 128 lowercase hexadecimal \
             digits, 64 for sha256",
        )
    }
}

impl std::error::Error for BodyRefError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{body_ref, config};
    use proptest::prelude::*;

    const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn read(text: &str) -> Result<BodyRef, BodyRefError> {
        BodyRef::try_from(text.to_owned())
    }

    #[test]
    fn a_body_is_referred_to_by_the_hash_of_its_content() {
        let json = format!(r#""sha256:{HASH}""#);
        let body: BodyRef = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&body).unwrap(), json);
        for text in [
            HASH.to_owned(),
            format!("SHA256:{HASH}"),
            format!("sha256:{}", HASH.to_uppercase()),
            format!("sha256:{}", &HASH[1..]),
            format!("sha256:{HASH}0"),
            format!("sha256:{HASH}00"),
            format!("sha256:{}", &HASH[2..]),
            format!("sha256:{}", &HASH[..32]),
            format!("sha256: {}", &HASH[1..]),
            "Run the export".to_owned(),
        ] {
            assert_eq!(read(&text), Err(BodyRefError), "{text}");
        }
    }

    #[test]
    fn a_reference_of_another_scheme_is_kept_as_it_came() {
        for text in [
            format!("keyed-blake3:{HASH}"),
            format!("md5:{}", &HASH[..32]),
            format!("x:{HASH}{HASH}"),
        ] {
            let json = format!(r#""{text}""#);
            let body: BodyRef = serde_json::from_str(&json).unwrap();
            assert_eq!(body.as_str(), text);
            assert_eq!(serde_json::to_string(&body).unwrap(), json);
        }
    }

    #[test]
    fn the_scheme_and_the_digest_are_held_at_both_edges() {
        let digest = &HASH[..32];
        // The scheme: 1 to 16 characters, a lowercase letter first.
        assert!(read(&format!("a:{digest}")).is_ok());
        assert!(read(&format!(":{digest}")).is_err());
        let longest = format!("a{}", "b-9".repeat(5));
        assert_eq!(longest.len(), BodyRef::MAX_SCHEME);
        assert!(read(&format!("{longest}:{digest}")).is_ok());
        assert!(read(&format!("{longest}c:{digest}")).is_err());
        for scheme in ["9a", "-a", "Ab", "a_b", "a.b", "a b", "é"] {
            assert!(read(&format!("{scheme}:{digest}")).is_err(), "{scheme}");
        }
        // The digest: 32 to 128 lowercase hexadecimal digits, an even number.
        let digits = |n: usize| "0a".repeat(n / 2) + &"f".repeat(n % 2);
        for (n, fits) in [
            (30, false),
            (31, false),
            (32, true),
            (33, false),
            (34, true),
            (126, true),
            (127, false),
            (128, true),
            (129, false),
            (130, false),
        ] {
            assert_eq!(read(&format!("other:{}", digits(n))).is_ok(), fits, "{n}");
        }
        assert!(read("other:").is_err());
        assert!(read(&format!("other:{}g", digits(31))).is_err());
        assert!(read(&format!("other:{}:", digits(32))).is_err());
        // A known scheme holds the length of its own digest.
        for n in [62, 63, 65, 66] {
            assert!(read(&format!("sha256:{}", digits(n))).is_err(), "{n}");
        }
        assert!(read(&format!("sha256:{}", digits(64))).is_ok());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_reference_survives_its_text(body in body_ref()) {
            let json = serde_json::to_string(&body).unwrap();
            prop_assert_eq!(serde_json::from_str::<BodyRef>(&json).unwrap(), body);
        }
    }
}
