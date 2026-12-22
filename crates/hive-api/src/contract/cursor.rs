//! The cursor of the log and the token of a page: two texts that a server makes and a client hands
//! back unread.
//!
//! A cursor names a position in the log of one store. The server makes it from the store's position
//! (block B04): each event that the store holds has one. Before its first event a store has no
//! position, and the cursor of an answer over an empty log is the server's own: it tells the store
//! apart as every cursor does, and a read after it starts at the beginning of the log. A read after
//! a position gives each id at most once, at its last change, in the order of positions. A store
//! holds one event per id, and a later text under the same id can take its place, at a new
//! position: such an event comes again after a cursor that lies after its old place, and the reader
//! is told so. Where the later text is not admitted by a narrowed read that admitted the earlier
//! one, that read after the cursor names the id as `left`, at the position of its last change, and
//! the reader drops it (the module doc of `live.rs`, "A narrowed read").
//!
//! The server adds what tells its store apart from another, so that a cursor of another home, of a
//! store that was replaced, of a copy of the store that went its own way, or of a position beyond
//! the end of the log is known for what it is: unknown. A position of the store names one history
//! of it (B04), so a copy that took other changes after it was made refuses the position that the
//! other copy gave, and a client sees `cursor_unknown` or a `reset`, as for every position that
//! the store does not know. A client never parses a cursor, never compares two, and never makes
//! one.
//!
//! A page token names a place in the order of its list, the key of the order and the id that
//! breaks a tie, and never a row: the next page starts after that place, whether the row that was
//! there is still there or not, so a token never goes stale. Each page is read at once and says the
//! cursor of the log that it reflects. What a walk from the first page to the last promises:
//!
//! - A row that kept its place in the order for the whole walk comes exactly once.
//! - A row that moved, was added or went during the walk may come twice or not at all.
//!
//! A client that wants the list whole and current reads it by pages and then opens the live stream
//! after the cursor of the first page: every change after that cursor comes on the stream, the
//! moves of the walk among them.

use core::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// The longest cursor or page token, in characters.
pub const MAX_LEN: usize = 128;

/// A text of 1 to 128 characters of `A` to `Z`, `a` to `z`, `0` to `9`, `-`, `_` and `.`. It goes
/// into a query unescaped, into the `id` of a frame of the stream, and into the header
/// `Last-Event-ID`.
fn opaque(text: &str) -> bool {
    (1..=MAX_LEN).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn opaque_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "string",
        "pattern": "^[A-Za-z0-9._-]{1,128}$",
        "minLength": 1,
        "maxLength": MAX_LEN,
    })
}

/// A text that is no cursor or no page token: empty, too long, or with a character outside the set.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Malformed;

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("1 to 128 of A-Z, a-z, 0-9, -, _ and .")
    }
}

impl std::error::Error for Malformed {}

macro_rules! opaque_text {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
        #[serde(try_from = "String", into = "String")]
        #[schemars(schema_with = "opaque_schema")]
        pub struct $name(String);

        impl $name {
            /// The text, as it goes on the wire.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = Malformed;

            fn try_from(text: String) -> Result<Self, Malformed> {
                if opaque(&text) { Ok(Self(text)) } else { Err(Malformed) }
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl core::str::FromStr for $name {
            type Err = Malformed;

            fn from_str(text: &str) -> Result<Self, Malformed> {
                Self::try_from(text.to_owned())
            }
        }
    };
}

opaque_text! {
    /// A position in the log of one store, as a server writes it. Serialised as the text.
    Cursor
}

opaque_text! {
    /// A place in one transcript, as a server writes it. Serialised as the text.
    /// It is no position of the log: a cursor of the one is unknown to the other.
    TranscriptCursor
}

opaque_text! {
    /// The id of an item of a conversation within its transcript. Serialised as the text.
    TranscriptItemId
}

/// The longest name of a store in a cursor, in characters.
pub const STORE_MOST: usize = 63;

/// The longest text of a position of a store in a cursor, in characters, as the store's contract
/// (B04) bounds it. The store writes a position as `<store>.<change>.<check>`: its id in 32
/// hexadecimal digits, the number of the change in decimal, and a check over the history up to
/// that change in 8 hexadecimal digits, at most 62 characters of digits, lowercase letters and
/// `.`, which fits.
pub const POSITION_MOST: usize = 64;

impl Cursor {
    /// The cursor of a position of a store, as both servers make it: `<store>.<position>`. The
    /// store is a name that tells this store apart from every other, 1 to [`STORE_MOST`] of `A` to
    /// `Z`, `a` to `z`, `0` to `9`, `-` and `_`. The position is its text in the store, 1 to
    /// [`POSITION_MOST`] of the same and `.`. Anything else is [`Malformed`].
    pub fn of(store: &str, position: &str) -> Result<Self, Malformed> {
        let name = |text: &str, most: usize, dot: bool| {
            (1..=most).contains(&text.len())
                && text.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_') || (dot && b == b'.')
                })
        };
        if name(store, STORE_MOST, false) && name(position, POSITION_MOST, true) {
            Self::try_from(format!("{store}.{position}"))
        } else {
            Err(Malformed)
        }
    }

    /// The store and the position of a cursor that [`Cursor::of`] makes, for the server that
    /// reads it, or `None` for a cursor that it does not make. A client never calls it.
    pub fn parts(&self) -> Option<(&str, &str)> {
        let (store, position) = self.0.split_once('.')?;
        Self::of(store, position).ok().map(|_| (store, position))
    }
}

opaque_text! {
    /// Where the next page of a list starts. Serialised as the text.
    PageToken
}

/// A UUID of any version, as an event of another writer or a command of a client has it, in its
/// lower-case hyphenated form. Serialised as that text.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct AnyUuid(#[schemars(schema_with = "any_uuid_schema")] pub uuid::Uuid);

impl core::str::FromStr for AnyUuid {
    type Err = NotUuid;

    /// Reads a UUID of any version from its lower-case hyphenated text and from no other form.
    fn from_str(text: &str) -> Result<Self, NotUuid> {
        let id = uuid::Uuid::try_parse(text).map_err(|_| NotUuid)?;
        if id.hyphenated().to_string() == text {
            Ok(Self(id))
        } else {
            Err(NotUuid)
        }
    }
}

/// A text that is no UUID in its lower-case hyphenated form.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotUuid;

impl fmt::Display for NotUuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a UUID in its lower-case hyphenated form")
    }
}

impl std::error::Error for NotUuid {}

fn any_uuid_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "string",
        "format": "uuid",
        "pattern": "^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$",
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use proptest::prelude::*;

    use super::*;

    /// Any cursor that a server makes: a store and a position of their grammars, of every length.
    pub(crate) fn cursor() -> impl Strategy<Value = Cursor> {
        ("[A-Za-z0-9_-]{1,63}", "[A-Za-z0-9._-]{1,64}").prop_map(|(store, position)| {
            Cursor::of(&store, &position).expect("a store and a position of their grammars")
        })
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn a_cursor_that_the_contract_makes_reads_back_with_its_parts(
            store in "[A-Za-z0-9_-]{1,63}",
            position in "[A-Za-z0-9._-]{1,64}",
        ) {
            let cursor = Cursor::of(&store, &position).expect("a store and a position of their grammars");
            let text = serde_json::to_string(&cursor).expect("a cursor is written");
            let read: Cursor = serde_json::from_str(&text).expect("a cursor reads back");
            prop_assert_eq!(&read, &cursor, "a cursor of Cursor::of in cursor.rs does not read back as itself: it keeps to the set of opaque()");
            prop_assert_eq!(read.parts(), Some((store.as_str(), position.as_str())), "Cursor::parts in cursor.rs does not give back the store and the position that Cursor::of took");
            prop_assert_eq!(cursor.as_str().parse::<Cursor>().ok(), Some(cursor.clone()));
        }

        #[test]
        fn a_text_outside_the_grammar_is_no_cursor(text in "\\PC{0,140}") {
            let made = text.split_once('.').map(|(store, position)| Cursor::of(store, position));
            if !opaque(&text) {
                prop_assert_eq!(
                    serde_json::from_value::<Cursor>(text.clone().into()).ok(),
                    None,
                    "{:?} reads as a cursor: opaque() in cursor.rs admits it", text
                );
                prop_assert!(text.parse::<Cursor>().is_err(), "{:?} parses as a cursor: FromStr of Cursor in cursor.rs admits a text outside the grammar", text);
                prop_assert!(!matches!(made, Some(Ok(_))), "Cursor::of in cursor.rs makes a cursor of {:?}", text);
            }
        }
    }

    #[test]
    fn a_store_and_a_position_outside_their_grammars_make_no_cursor() {
        let store = "s".repeat(STORE_MOST);
        let position = "p".repeat(POSITION_MOST);
        assert_eq!(
            Cursor::of(&store, &position)
                .expect("a cursor of the test reads")
                .as_str()
                .len(),
            MAX_LEN
        );
        let too_long = "s".repeat(STORE_MOST + 1);
        let position_too_long = "p".repeat(POSITION_MOST + 1);
        for (store, position) in [
            ("", "1"),
            ("m1", ""),
            ("m.1", "2"),
            (too_long.as_str(), "1"),
            ("m1", position_too_long.as_str()),
            ("m 1", "2"),
            ("m1", "2/3"),
        ] {
            assert_eq!(
                Cursor::of(store, position),
                Err(Malformed),
                "Cursor::of in cursor.rs makes a cursor of {store:?} and {position:?}"
            );
        }
        let not_made = Cursor::try_from("nodot".to_owned()).expect("a cursor of the test reads");
        assert_eq!(not_made.parts(), None);
        assert_eq!(
            Cursor::of("m1", "a.b")
                .expect("a cursor of the test reads")
                .parts(),
            Some(("m1", "a.b"))
        );
    }

    #[test]
    fn a_position_of_the_store_makes_a_cursor_up_to_its_longest() {
        let form = format!(
            "{}.{}.{}",
            "0123456789abcdef".repeat(2),
            u64::MAX,
            "9f3c01ab"
        );
        assert_eq!(
            form.len(),
            62,
            "the longest position of the store of B04, <store>.<change>.<check>, has 62 characters"
        );
        let shortest = format!("{}.1.00000000", "0".repeat(32));
        let of_64 = format!("{form}.7");
        let longest = "s".repeat(STORE_MOST);
        for position in [form.as_str(), shortest.as_str(), of_64.as_str()] {
            for store in ["m1", longest.as_str()] {
                let cursor = Cursor::of(store, position).unwrap_or_else(|_| {
                    panic!("Cursor::of in cursor.rs makes no cursor of {store:?} and the position {position:?}, which POSITION_MOST admits")
                });
                assert_eq!(
                    cursor.parts(),
                    Some((store, position)),
                    "Cursor::parts in cursor.rs does not give back the store and the position of a cursor that Cursor::of made"
                );
            }
        }
        let of_65 = format!("{of_64}7");
        assert_eq!(
            (of_64.len(), of_65.len()),
            (POSITION_MOST, POSITION_MOST + 1),
            "the positions of the test have 64 and 65 characters"
        );
        assert_eq!(
            Cursor::of("m1", &of_65),
            Err(Malformed),
            "Cursor::of in cursor.rs makes a cursor of a position of 65 characters"
        );
    }

    #[test]
    fn any_uuid_reads_its_one_text_and_no_other() {
        let v4 = "1b4e28ba-2fa1-41d2-883f-0016d3cca427";
        assert_eq!(
            v4.parse::<AnyUuid>()
                .expect("a text of the test reads as its type")
                .0
                .to_string(),
            v4
        );
        for bad in [
            "1B4E28BA-2FA1-41D2-883F-0016D3CCA427",
            "1b4e28ba2fa141d2883f0016d3cca427",
            "{1b4e28ba-2fa1-41d2-883f-0016d3cca427}",
            "",
        ] {
            assert_eq!(bad.parse::<AnyUuid>(), Err(NotUuid), "{bad:?}");
        }
        assert_eq!(
            NotUuid.to_string(),
            "a UUID in its lower-case hyphenated form"
        );
    }

    #[test]
    fn a_cursor_is_one_to_128_characters_of_its_set() {
        let longest = "a".repeat(MAX_LEN);
        for good in ["0", "m1.0123456789abcdef.42", "A-z_9.", longest.as_str()] {
            let cursor = Cursor::try_from(good.to_owned()).expect("a cursor of the test reads");
            assert_eq!(cursor.as_str(), good);
            let text = serde_json::to_string(&cursor).expect("a value of the test writes as JSON");
            assert_eq!(
                serde_json::from_str::<Cursor>(&text)
                    .expect("the JSON of the test reads as its type"),
                cursor
            );
            assert!(
                PageToken::try_from(good.to_owned()).is_ok(),
                "{good:?} is a page token"
            );
        }
        let too_long = "a".repeat(MAX_LEN + 1);
        for bad in ["", "a b", "a/b", "a%2C", "a,b", "\u{e9}", too_long.as_str()] {
            assert_eq!(
                Cursor::try_from(bad.to_owned()),
                Err(Malformed),
                "{bad:?} reads as a cursor: opaque() in cursor.rs admits a character or a length outside 1 to 128 of A-Z, a-z, 0-9, -, _ and ."
            );
            assert!(
                PageToken::try_from(bad.to_owned()).is_err(),
                "{bad:?} is refused as a page token"
            );
            assert!(
                serde_json::from_str::<Cursor>(&format!("{bad:?}")).is_err(),
                "{bad:?} is refused as a cursor"
            );
        }
        assert_eq!(
            Malformed.to_string(),
            "1 to 128 of A-Z, a-z, 0-9, -, _ and ."
        );
    }

    #[test]
    fn the_schema_of_a_cursor_says_its_rule() {
        let schema = schemars::schema_for!(Cursor);
        assert_eq!(
            schema.get("pattern"),
            Some(&"^[A-Za-z0-9._-]{1,128}$".into())
        );
        assert_eq!(schema.get("maxLength"), Some(&MAX_LEN.into()));
    }

    #[test]
    fn any_uuid_reads_every_version_and_writes_the_lower_case_text() {
        let v4 = "1b4e28ba-2fa1-41d2-883f-0016d3cca427";
        let read: AnyUuid = serde_json::from_str(&format!("\"{v4}\""))
            .expect("the JSON of the test reads as its type");
        assert_eq!(
            serde_json::to_string(&read).expect("a value of the test writes as JSON"),
            format!("\"{v4}\"")
        );
        let schema = schemars::schema_for!(AnyUuid);
        assert_eq!(schema.get("format"), Some(&"uuid".into()));
    }
}
