//! Ids: unique everywhere, never a counter.
//!
//! The ids defined here are UUIDs of version 7 (RFC 9562): 48 bits of milliseconds since 1970, the
//! version and the variant, and 74 bits taken from ten random bytes. They are random and ordered by
//! time, so ids made on different nodes never collide, and history can be merged and the home can
//! move (`docs/later.md`). An id made in a later millisecond sorts after one made in an earlier
//! millisecond. Ids made in one millisecond have no order that means anything.
//!
//! Of the ten bytes passed in, the high four bits of the first and the high two bits of the third
//! give way to the version and the variant. The other 74 bits are used as they are, so two arrays
//! that differ only in those six bits make one id. Nothing here reads a clock or the system's
//! randomness: the time and the ten bytes come in as values.
//!
//! The serialised form is the UUID's text in its one canonical spelling: lowercase, with hyphens,
//! `0193a5b2-7c00-7abc-8def-0123456789ab`. The text sorts as the ids do.
//!
//! Beside them are the ids that come from outside, which Hive keeps as it was given them: an
//! [`ExternalId`], such as a harness's own id of a session, and an [`AccountFingerprint`].

use core::fmt;
use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use uuid::{Builder, Uuid, Variant};

use crate::time::Timestamp;

/// The number of random bytes that go into an id.
pub const RANDOM_BYTES: usize = 10;

/// Builds the UUID of an id from the time it was made and its random bytes.
pub(crate) fn make_uuid(at: Timestamp, random: [u8; RANDOM_BYTES]) -> Uuid {
    // A timestamp is never negative, so the cast keeps its value.
    Builder::from_unix_timestamp_millis(at.unix_millis().unsigned_abs(), &random).into_uuid()
}

/// Reads the text of an id: a version 7 UUID in its canonical spelling, and nothing else.
pub(crate) fn read_uuid(text: &str) -> Result<Uuid, IdError> {
    let uuid = Uuid::try_parse(text).map_err(|_| IdError::NotUuid)?;
    if uuid.get_version_num() != 7 || uuid.get_variant() != Variant::RFC4122 {
        return Err(IdError::NotVersion7);
    }
    if uuid.hyphenated().to_string() != text {
        return Err(IdError::NotCanonical);
    }
    time_of(uuid).map_err(|_| IdError::NotVersion7)?;
    Ok(uuid)
}

/// The millisecond in the first 48 bits of a version 7 UUID.
fn time_of(uuid: Uuid) -> Result<Timestamp, crate::time::TimeError> {
    let bytes = uuid.as_bytes();
    let millis = bytes[..6]
        .iter()
        .fold(0_i64, |n, b| (n << 8) | i64::from(*b));
    Timestamp::from_unix_millis(millis)
}

/// Whether a text from outside is plain: 1 to `max` characters, each of them printable ASCII, from
/// `!` (U+0021) to `~` (U+007E). No space, no control character and nothing outside ASCII, so no
/// character that shows nothing, turns the direction of the text or looks like another.
pub(crate) fn is_plain(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.len()) && text.bytes().all(|b| (b'!'..=b'~').contains(&b))
}

/// Makes plain text from a text that a harness or a tracker reported: of its UTF-8 bytes, a byte
/// from `!` to `~` other than `%` stays, and every other byte and `%` itself become `%` and two
/// uppercase hexadecimal digits. So one reported text has one stored text, and two different ones
/// never share it. `None` where the text is empty or the result is longer than `max`.
pub(crate) fn encode_reported(text: &str, max: usize) -> Option<String> {
    let mut stored = String::new();
    for byte in text.bytes() {
        if byte != b'%' && (b'!'..=b'~').contains(&byte) {
            stored.push(char::from(byte));
        } else {
            stored.push_str(&format!("%{byte:02X}"));
        }
        if stored.len() > max {
            return None;
        }
    }
    (!stored.is_empty()).then_some(stored)
}

/// The text as it was reported, from the stored text that [`encode_reported`] made of it. A stored
/// text that it did not make, such as a lone `%`, comes back as it stands.
pub(crate) fn decode_reported(stored: &str) -> Cow<'_, str> {
    if !stored.contains('%') {
        return Cow::Borrowed(stored);
    }
    let mut bytes = Vec::with_capacity(stored.len());
    let mut rest = stored.as_bytes();
    while let [first, tail @ ..] = rest {
        let hex = tail
            .get(..2)
            .and_then(|pair| core::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (first, hex) {
            (b'%', Some(byte)) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            _ => {
                bytes.push(*first);
                rest = tail;
            }
        }
    }
    // Only the text that encodes to the stored text is what was reported.
    match String::from_utf8(bytes) {
        Ok(text) if encode_reported(&text, usize::MAX).as_deref() == Some(stored) => {
            Cow::Owned(text)
        }
        _ => Cow::Borrowed(stored),
    }
}

/// Defines an id type: a newtype over a version 7 UUID with its constructor, its text and serde.
///
/// The steps that follow (tasks, findings, proposals) define their ids with it as well, once they
/// name it with `pub(crate) use define_id;`.
macro_rules! define_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(uuid::Uuid);

        impl $name {
            /// Makes the id from the time it is made and ten random bytes, both passed in. Six bits
            /// of the bytes give way to the version and the variant, as the module says.
            pub fn new(at: $crate::time::Timestamp, random: [u8; $crate::id::RANDOM_BYTES]) -> Self {
                Self($crate::id::make_uuid(at, random))
            }

            /// When the id was made, to the millisecond.
            pub fn made_at(&self) -> $crate::time::Timestamp {
                $crate::id::uuid_made_at(self.0)
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                core::fmt::Display::fmt(&self.0.hyphenated(), f)
            }
        }

        impl core::fmt::Debug for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0.hyphenated())
            }
        }

        impl core::str::FromStr for $name {
            type Err = $crate::id::IdError;

            fn from_str(text: &str) -> Result<Self, $crate::id::IdError> {
                $crate::id::read_uuid(text).map(Self)
            }
        }

        impl TryFrom<String> for $name {
            type Error = $crate::id::IdError;

            fn try_from(text: String) -> Result<Self, $crate::id::IdError> {
                text.parse()
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.to_string()
            }
        }
    };
}

/// When an id was made.
pub(crate) fn uuid_made_at(uuid: Uuid) -> Timestamp {
    // Every id was made from a timestamp or read with its time checked.
    time_of(uuid).unwrap_or(Timestamp::MAX)
}

define_id! {
    /// The id of a project: a named body of work that Hive manages. It stays when the project is
    /// renamed or moved in the project tree.
    ProjectId
}

define_id! {
    /// The id of a run: one execution toward one goal, from its trigger to its outcome.
    RunId
}

define_id! {
    /// The id of an agent: a durable worker identity that lives through one or more sessions.
    AgentId
}

define_id! {
    /// Hive's id of a session: one conversation of one agent in one harness. The harness's own id
    /// of the session is an [`ExternalId`] beside it.
    SessionId
}

define_id! {
    /// The id of a turn: one prompt to an agent and everything it does until it stops.
    TurnId
}

define_id! {
    /// The id of a step: one thing that happens inside a turn.
    StepId
}

define_id! {
    /// The id of a workspace: one checkout of a project's files on one node. The node, the path and
    /// the repository of the workspace are recorded under this id, apart from every brief.
    WorkspaceId
}

define_id! {
    /// The id of a node: a machine Hive knows about. The name the person gives the node is a label
    /// beside it, so a node keeps its id when it is renamed.
    NodeId
}

define_id! {
    /// The id of an account in the person's own list of accounts. The name the person gives the
    /// account is a label beside it, so an account keeps its id when it is renamed.
    AccountId
}

define_id! {
    /// The id of a person, the actor behind a person's commands and answers. With one person every
    /// such actor is that person. The id is there so that the record still reads true when there
    /// are several.
    PersonId
}

/// An id or a name that a harness or another outside system gave, such as a harness's own id of a
/// session or a ticket's id in a tracker.
///
/// Hive does not make these and does not order by them. It keeps them as given, case and all, to
/// match what a harness reports with what Hive already knows. It is 1 to 256 characters of
/// printable ASCII, `!` (U+0021) to `~` (U+007E): no space, no control character and nothing
/// outside ASCII, so that two ids that look alike are one id. An adapter makes an external id from
/// what it was given with [`ExternalId::from_reported`] and with nothing else, so that two adapters
/// cannot store one id in two ways. `TryFrom` and serde read text that is stored already. The
/// serialised form is the stored text.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ExternalId(String);

impl ExternalId {
    /// The longest external id, in characters.
    pub const MAX_LEN: usize = 256;

    /// Makes an external id from the text that a harness or a tracker reported. Of the text's UTF-8
    /// bytes, a byte from `!` to `~` other than `%` stays, and every other byte and `%` itself
    /// become `%` and two uppercase hexadecimal digits: `PROJ 7` is stored as `PROJ%207`. It fails
    /// only where the text is empty or the result is longer than 256 characters.
    pub fn from_reported(text: &str) -> Result<Self, IdError> {
        encode_reported(text, Self::MAX_LEN)
            .map(Self)
            .ok_or(IdError::NotExternal)
    }

    /// The id as it is stored.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The text as it was reported, to show it. A stored id that [`ExternalId::from_reported`] did
    /// not make, such as a lone `%`, comes back as it stands.
    pub fn reported(&self) -> Cow<'_, str> {
        decode_reported(&self.0)
    }
}

impl TryFrom<String> for ExternalId {
    type Error = IdError;

    fn try_from(text: String) -> Result<Self, IdError> {
        if is_plain(&text, Self::MAX_LEN) {
            Ok(Self(text))
        } else {
            Err(IdError::NotExternal)
        }
    }
}

impl From<ExternalId> for String {
    fn from(id: ExternalId) -> Self {
        id.0
    }
}

impl fmt::Display for ExternalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The short fingerprint by which Hive tells accounts apart, derived from the account's
/// organisation id and never from a token (`docs/concepts/account.md`).
///
/// Hive derives it from what a harness reports of the account, in one function of this crate that
/// comes with the account and the profile, so that every adapter derives it the same way. It
/// identifies an account that the person has not listed as well. It is 8 to 64 lowercase
/// hexadecimal digits. Serialised as that text.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AccountFingerprint(String);

impl AccountFingerprint {
    /// The fingerprint as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AccountFingerprint {
    type Error = IdError;

    fn try_from(text: String) -> Result<Self, IdError> {
        let fits = (8..=64).contains(&text.len())
            && text
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
        if fits {
            Ok(Self(text))
        } else {
            Err(IdError::NotFingerprint)
        }
    }
}

impl From<AccountFingerprint> for String {
    fn from(fingerprint: AccountFingerprint) -> Self {
        fingerprint.0
    }
}

/// Why a text is not an id.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdError {
    /// The text is not a UUID.
    NotUuid,
    /// The UUID is not of version 7, or its time lies past 9999.
    NotVersion7,
    /// The UUID is not written lowercase with hyphens.
    NotCanonical,
    /// The text is empty, too long, or holds a character that is not printable ASCII.
    NotExternal,
    /// The text is not 8 to 64 lowercase hexadecimal digits.
    NotFingerprint,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotUuid => "an id is a UUID",
            Self::NotVersion7 => "an id is a UUID of version 7",
            Self::NotCanonical => "an id is written lowercase, with hyphens",
            Self::NotExternal => "an external id is 1 to 256 printable ASCII characters, ! to ~",
            Self::NotFingerprint => "a fingerprint is 8 to 64 lowercase hexadecimal digits",
        })
    }
}

impl std::error::Error for IdError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{config, random_bytes, reported_text, timestamp};
    use proptest::prelude::*;

    const TEXT: &str = "01a24bf5-595b-7001-8203-040506070809";

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn an_id_is_written_as_its_uuid() {
        let id = RunId::new(
            at("2026-12-06T15:25:00.123Z"),
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        );
        assert_eq!(serde_json::to_string(&id).unwrap(), format!("\"{TEXT}\""));
        assert_eq!(
            serde_json::from_str::<RunId>(&format!("\"{TEXT}\"")).unwrap(),
            id
        );
        assert_eq!(id.made_at(), at("2026-12-06T15:25:00.123Z"));
        assert_eq!(format!("{id:?}"), format!("RunId({TEXT})"));
    }

    #[test]
    fn only_a_canonical_version_7_uuid_is_an_id() {
        for (text, error) in [
            ("run-1", IdError::NotUuid),
            ("17", IdError::NotUuid),
            ("6ba7b810-9dad-41d1-80b4-00c04fd430c8", IdError::NotVersion7),
            ("00000000-0000-0000-0000-000000000000", IdError::NotVersion7),
            ("019af463-8f9b-7001-c203-040506070809", IdError::NotVersion7),
            (
                "019AF463-8F9B-7001-8203-040506070809",
                IdError::NotCanonical,
            ),
            ("019af4638f9b70018203040506070809", IdError::NotCanonical),
            (
                "{019af463-8f9b-7001-8203-040506070809}",
                IdError::NotCanonical,
            ),
            ("ffffffff-ffff-7fff-bfff-ffffffffffff", IdError::NotVersion7),
        ] {
            assert_eq!(text.parse::<AgentId>(), Err(error), "{text}");
        }
        assert!(serde_json::from_str::<AgentId>("17").is_err());
    }

    #[test]
    fn six_bits_of_the_random_bytes_give_way_to_the_version_and_the_variant() {
        let at = at("2026-12-06T15:25:00.123Z");
        let mut random = [0x00; RANDOM_BYTES];
        let plain = NodeId::new(at, random);
        random[0] = 0xf0;
        random[2] = 0xc0;
        assert_eq!(NodeId::new(at, random), plain);
        random[0] = 0x08;
        assert_ne!(NodeId::new(at, random), plain);
        random = [0x00; RANDOM_BYTES];
        random[2] = 0x20;
        assert_ne!(NodeId::new(at, random), plain);
    }

    #[test]
    fn an_external_id_is_kept_as_given() {
        let id = ExternalId::try_from("6ba7b810-9dad-11d1-80b4-00c04fd430c8".to_owned()).unwrap();
        assert_eq!(
            serde_json::to_string(&id).unwrap(),
            r#""6ba7b810-9dad-11d1-80b4-00c04fd430c8""#
        );
        for text in ["PROJ-123", "C:\\x", "!~", &"x".repeat(256)] {
            let id = ExternalId::try_from(text.to_owned()).unwrap();
            assert_eq!(id.as_str(), text);
        }
        for text in ["", "a b", "a\nb", &"x".repeat(257)] {
            assert_eq!(
                ExternalId::try_from(text.to_owned()),
                Err(IdError::NotExternal),
                "{text:?}"
            );
        }
    }

    #[test]
    fn an_external_id_holds_printable_ascii_only() {
        let hidden = [
            '\u{a0}',
            '\u{ad}',
            'é',
            '\u{061c}',
            '\u{200b}',
            '\u{202e}',
            '\u{2066}',
            '\u{2800}',
            '\u{3164}',
            '\u{feff}',
            '\u{1d173}',
            '\u{e0041}',
        ];
        for c in ('\u{0}'..='\u{2ff}').chain(hidden) {
            let printable = ('!'..='~').contains(&c);
            let text = format!("a{c}b");
            assert_eq!(ExternalId::try_from(text).is_ok(), printable, "{c:?}");
            assert_eq!(is_plain(&c.to_string(), 1), printable, "{c:?}");
        }
    }

    #[test]
    fn an_external_id_is_made_from_what_was_reported() {
        for (text, stored) in [
            ("toolu_01A", "toolu_01A"),
            ("PROJ 7", "PROJ%207"),
            ("100%", "100%25"),
            ("%41", "%2541"),
            ("é", "%C3%A9"),
            ("a\u{200b}b", "a%E2%80%8Bb"),
            ("\t", "%09"),
        ] {
            let id = ExternalId::from_reported(text).unwrap();
            assert_eq!(id.as_str(), stored, "{text:?}");
            assert_eq!(id.reported(), text, "{text:?}");
        }
        assert_eq!(ExternalId::from_reported(""), Err(IdError::NotExternal));
        assert!(ExternalId::from_reported(&"x".repeat(256)).is_ok());
        assert!(ExternalId::from_reported(&"x".repeat(257)).is_err());
        assert_eq!(
            ExternalId::from_reported(&"%".repeat(85))
                .unwrap()
                .as_str()
                .len(),
            255
        );
        assert!(ExternalId::from_reported(&"%".repeat(86)).is_err());
        // Stored text that the function did not make comes back as it stands.
        for stored in ["%", "50%", "%41", "%c3%a9", "%FF", "%+F", "%2"] {
            let id = ExternalId::try_from(stored.to_owned()).unwrap();
            assert_eq!(id.reported(), stored);
        }
    }

    #[test]
    fn a_fingerprint_is_short_lowercase_hex() {
        let fingerprint = AccountFingerprint::try_from("3f9a0c12".to_owned()).unwrap();
        assert_eq!(
            serde_json::to_string(&fingerprint).unwrap(),
            r#""3f9a0c12""#
        );
        for text in ["0123abcd", &"f".repeat(64)] {
            let fingerprint = AccountFingerprint::try_from(text.to_owned()).unwrap();
            assert_eq!(fingerprint.as_str(), text);
        }
        for text in ["3f9a0c1", "3F9A0C12", "3f9a0c1g", &"a".repeat(65)] {
            assert_eq!(
                AccountFingerprint::try_from(text.to_owned()),
                Err(IdError::NotFingerprint),
                "{text}"
            );
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn an_id_of_a_later_millisecond_sorts_later(
            a in timestamp(), b in timestamp(), ra in random_bytes(), rb in random_bytes()
        ) {
            prop_assume!(a < b);
            let (first, second) = (SessionId::new(a, ra), SessionId::new(b, rb));
            prop_assert!(first < second);
            prop_assert!(first.to_string() < second.to_string());
        }

        #[test]
        fn an_id_survives_its_text(at in timestamp(), random in random_bytes()) {
            let id = AccountId::new(at, random);
            prop_assert_eq!(id.made_at(), at);
            let text = serde_json::to_string(&id).unwrap();
            prop_assert_eq!(serde_json::from_str::<AccountId>(&text).unwrap(), id);
        }

        #[test]
        fn ids_order_as_their_text(
            a in timestamp(), b in timestamp(), ra in random_bytes(), rb in random_bytes()
        ) {
            let (first, second) = (TurnId::new(a, ra), TurnId::new(b, rb));
            prop_assert_eq!(first.cmp(&second), first.to_string().cmp(&second.to_string()));
        }

        #[test]
        fn an_external_id_from_any_text_reads_back_and_shows_the_text(text in reported_text()) {
            let plain = |b: &u8| *b != b'%' && (b'!'..=b'~').contains(b);
            let len: usize = text.bytes().map(|b| if plain(&b) { 1 } else { 3 }).sum();
            match ExternalId::from_reported(&text) {
                Ok(id) => {
                    let json = serde_json::to_string(&id).unwrap();
                    prop_assert_eq!(&serde_json::from_str::<ExternalId>(&json).unwrap(), &id);
                    prop_assert_eq!(id.reported(), text.as_str());
                }
                Err(_) => prop_assert!(len == 0 || len > ExternalId::MAX_LEN, "{text:?}"),
            }
        }
    }
}
