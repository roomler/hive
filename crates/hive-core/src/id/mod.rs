//! Ids: unique everywhere, never a counter.
//!
//! An id is made or derived. An id of something that Hive originates is made: a UUID of version 7
//! (RFC 9562), 48 bits of milliseconds since 1970, the version and the variant, and 74 bits taken
//! from ten random bytes. Made ids are random and ordered by time, so ids made on different nodes
//! never collide, and history can be merged and the home can move (`docs/later.md`). An id made in
//! a later millisecond sorts after one made in an earlier millisecond. Ids made in one millisecond
//! have no order that means anything.
//!
//! An id that Hive gives to something a harness reported is derived from what was reported: a UUID
//! of version 8, the same wherever and whenever it is derived, so that one transcript read twice,
//! into two stores or after a store was lost, gives the same ids. The layout of the bytes it is
//! derived from is in the module `derive`, and each type that may be derived says from what. A
//! derived id has no time.
//!
//! Of the ten bytes passed in, the high four bits of the first and the high two bits of the third
//! give way to the version and the variant. The other 74 bits are used as they are, so two arrays
//! that differ only in those six bits make one id. Nothing here reads a clock or the system's
//! randomness: the time and the ten bytes come in as values.
//!
//! The serialised form is the UUID's text in its one canonical spelling: lowercase, with hyphens,
//! `0193a5b2-7c00-7abc-8def-0123456789ab`. The text sorts as the ids do.
//!
//! Beside them are the ids and names that come from outside, which Hive keeps as it was given
//! them: an [`ExternalId`], such as a harness's own id of a session, a [`ReportedName`], such as
//! the kind a harness gave a worker, and an [`AccountFingerprint`]. A [`ProfileKey`] stands beside
//! the fingerprint: the key of a profile whose account an event does not know.

use core::cmp::Ordering;
use core::fmt;
use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use uuid::{Builder, Uuid, Variant};

use crate::time::Timestamp;

mod derive;
mod digest;
pub(crate) use derive::{derive_uuid, derived_bytes};
pub(crate) use digest::sha256;

/// The number of random bytes that go into an id.
pub const RANDOM_BYTES: usize = 10;

/// Builds the UUID of an id from the time it was made and its random bytes.
pub(crate) fn make_uuid(at: Timestamp, random: [u8; RANDOM_BYTES]) -> Uuid {
    // A timestamp is never negative, so the cast keeps its value.
    Builder::from_unix_timestamp_millis(at.unix_millis().unsigned_abs(), &random).into_uuid()
}

/// Reads the text of an id: a UUID of version 7 or of version 8 in its canonical spelling, and
/// nothing else.
pub(crate) fn read_uuid(text: &str) -> Result<Uuid, IdError> {
    let uuid = Uuid::try_parse(text).map_err(|_| IdError::NotUuid)?;
    let version = uuid.get_version_num();
    if !matches!(version, 7 | 8) || uuid.get_variant() != Variant::RFC4122 {
        return Err(IdError::Version);
    }
    if uuid.hyphenated().to_string() != text {
        return Err(IdError::NotCanonical);
    }
    if version == 7 {
        time_of(uuid).map_err(|_| IdError::Version)?;
    }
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
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(try_from = "String", into = "String")]
        #[schemars(schema_with = "crate::id::id_schema")]
        pub struct $name(uuid::Uuid);

        impl $name {
            /// Makes the id from the time it is made and ten random bytes, both passed in. Six bits
            /// of the bytes give way to the version and the variant, as the module says.
            pub fn new(at: $crate::time::Timestamp, random: [u8; $crate::id::RANDOM_BYTES]) -> Self {
                Self($crate::id::make_uuid(at, random))
            }

            /// When the id was made, to the millisecond, or `None` for a derived id, which has no
            /// time.
            pub fn made_at(&self) -> Option<$crate::time::Timestamp> {
                (!self.is_derived()).then(|| $crate::id::uuid_made_at(self.0))
            }

            /// Whether the id was derived from what a harness reported, and not made.
            pub fn is_derived(&self) -> bool {
                self.0.get_version_num() == 8
            }

            /// The sixteen bytes of the id's UUID, as the bytes that an id is derived from lay them
            /// out.
            pub fn as_bytes(&self) -> &[u8; 16] {
                self.0.as_bytes()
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
pub(crate) use define_id;

/// The schema of every id, as [`read_uuid`] reads one: a UUID of version 7 whose time lies in the
/// range of a timestamp, or a UUID of version 8, lowercase with hyphens.
pub(crate) fn id_schema(_: &mut SchemaGenerator) -> Schema {
    let made = time_pattern(Timestamp::MAX.unix_millis().unsigned_abs());
    let pattern = format!(
        "^(?:(?:{made})-7[0-9a-f]{{3}}|[0-9a-f]{{8}}-[0-9a-f]{{4}}-8[0-9a-f]{{3}})-[89ab][0-9a-f]{{3}}-[0-9a-f]{{12}}$"
    );
    let mut schema = crate::schema::text(&pattern, 36, 36);
    schema.insert("format".to_owned(), "uuid".into());
    schema
}

/// The pattern of the first twelve hexadecimal digits of a UUID, as eight, a hyphen and four, for
/// every number of 48 bits up to `bound`: for each place, the digits before it as the bound has
/// them and a digit below the bound's own, and then the bound itself.
fn time_pattern(bound: u64) -> String {
    let digits: Vec<String> = format!("{bound:012x}").chars().map(String::from).collect();
    let mut branches = Vec::new();
    for (place, digit) in digits.iter().enumerate() {
        let below = match u32::from_str_radix(digit, 16).unwrap_or(0) {
            0 => continue,
            1 => "0".to_owned(),
            n @ 2..=10 => format!("[0-{}]", n - 1),
            11 => "[0-9a]".to_owned(),
            n => format!("[0-9a-{:x}]", n - 1),
        };
        let mut items = digits[..place].to_vec();
        items.push(below);
        items.resize(12, ANY_DIGIT.to_owned());
        branches.push(spell_time(&items));
    }
    branches.push(spell_time(&digits));
    branches.join("|")
}

/// Any hexadecimal digit, in a pattern.
const ANY_DIGIT: &str = "[0-9a-f]";

/// Twelve places of a pattern, with a hyphen after the eighth and each run of any digit counted.
fn spell_time(places: &[String]) -> String {
    fn flush(out: &mut String, run: &mut usize) {
        match *run {
            0 => {}
            1 => out.push_str(ANY_DIGIT),
            n => out.push_str(&format!("{ANY_DIGIT}{{{n}}}")),
        }
        *run = 0;
    }
    let mut out = String::new();
    let mut run = 0;
    for (place, item) in places.iter().enumerate() {
        if place == 8 {
            flush(&mut out, &mut run);
            out.push('-');
        }
        if item == ANY_DIGIT {
            run += 1;
        } else {
            flush(&mut out, &mut run);
            out.push_str(item);
        }
    }
    flush(&mut out, &mut run);
    out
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

define_id! {
    /// The id of one going of a loop: the iterations of its body from the first until its
    /// condition holds or a stop rule ends it (`docs/concepts/loop.md`). Hive makes it when the
    /// loop begins, and each iteration and each body that the loop starts names it, so that two
    /// goings of one loop, which share the loop's name, are told apart.
    LoopId
}

define_id! {
    /// The id of a timer: one instant at which a job of Hive is to run, from its set to its end
    /// (`docs/concepts/scheduler.md`). Hive makes it when it sets the timer, and the firing or the
    /// cancelling that ends the timer names it.
    TimerId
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
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "external_schema")]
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

/// The schema of an external id: 1 to 256 characters of printable ASCII.
fn external_schema(_: &mut SchemaGenerator) -> Schema {
    plain_schema(ExternalId::MAX_LEN)
}

/// The schema of a plain text, as [`is_plain`] holds one: 1 to `max` characters of printable
/// ASCII, `!` to `~`.
pub(crate) fn plain_schema(max: usize) -> Schema {
    crate::schema::text(&format!("^[!-~]{{1,{max}}}$"), 1, max)
}

impl fmt::Display for ExternalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A name that a harness gave a thing of its own and showed as such, such as `Explore` or
/// `Code Reviewer` for the kind of a worker it started.
///
/// Hive keeps it as given, case and spaces and all, so that the record says what the harness said.
/// It is 1 to 128 characters of any script, because a person names their own workers in their own
/// language: words with one space between two of them and none at either end. It holds no
/// character of the table `HIDDEN` in this module: no control character, no white space but the
/// single space, and no character that shows nothing, changes the direction of the text or carries
/// text that is not shown. That strictness has a cost: the joiners and selectors of Persian, the
/// Indic scripts and many emoji are kept as escapes. Serialised as the text.
///
/// An adapter makes a reported name from what the harness reported with
/// [`ReportedName::from_reported`] and with nothing else, so that two adapters cannot store one
/// name in two ways. `TryFrom` and serde read text that is stored already.
///
/// The name does not promise to look unlike every other name. Two names can still look alike
/// through letters of different scripts, such as a Latin `a` and a Cyrillic `а`. So a reported
/// name is a label to show and never an identity.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "reported_name_schema")]
pub struct ReportedName(String);

impl ReportedName {
    /// The longest reported name, in characters.
    pub const MAX_LEN: usize = 128;

    /// Makes a reported name from the text that a harness reported. Every White_Space character
    /// becomes a space, runs of spaces become one, and the ends are trimmed. Every other character
    /// that a reported name refuses becomes a visible escape, `\u{` with the code point in
    /// uppercase hexadecimal and `}`, as `\u{200D}`. A result longer than 128 characters is cut to
    /// 128, with `…` as its last character. `None` where nothing is left.
    pub fn from_reported(text: &str) -> Option<Self> {
        let mut name = String::with_capacity(text.len());
        for c in text.chars() {
            if is_white_space(c) {
                if !name.is_empty() && !name.ends_with(' ') {
                    name.push(' ');
                }
            } else if is_hidden(c) {
                name.push_str(&format!("\\u{{{:X}}}", u32::from(c)));
            } else {
                name.push(c);
            }
        }
        if name.ends_with(' ') {
            name.pop();
        }
        if name.chars().count() > Self::MAX_LEN {
            name = name.chars().take(Self::MAX_LEN - 1).chain(['…']).collect();
        }
        (!name.is_empty()).then_some(Self(name))
    }

    /// The name as it was given.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ReportedName {
    type Error = ReportedNameError;

    fn try_from(text: String) -> Result<Self, ReportedNameError> {
        // An empty word is a space at an end or two in a row, or an empty text.
        let fits = text.split(' ').all(|word| !word.is_empty())
            && text.chars().count() <= Self::MAX_LEN
            && !text.chars().any(is_hidden);
        if fits {
            Ok(Self(text))
        } else {
            Err(ReportedNameError)
        }
    }
}

/// The characters that a [`ReportedName`] refuses, as ranges from the Unicode Character Database,
/// version 18.0.0:
///
/// - every control character, the general category Cc (`extracted/DerivedGeneralCategory.txt`);
/// - every White_Space character but the single space U+0020 (`PropList.txt`);
/// - every Default_Ignorable_Code_Point, with its reserved ranges (`DerivedCoreProperties.txt`);
/// - every other format character, the general category Cf;
/// - every private-use character, the general category Co;
/// - every noncharacter, Noncharacter_Code_Point (`PropList.txt`);
/// - the blank-looking U+2800 (braille pattern blank) and U+FFFC (object replacement character).
///
/// Ranges that touch are merged, and each line says which of these it holds. The table is the rule
/// itself, so it does not change with the version of Unicode that the compiler knows. It is
/// sorted, so a character is looked up by halving.
const HIDDEN: [(char, char); 46] = [
    ('\u{0000}', '\u{001f}'),    // Cc, White_Space
    ('\u{007f}', '\u{00a0}'),    // Cc, White_Space
    ('\u{00ad}', '\u{00ad}'),    // Cf, Default_Ignorable
    ('\u{034f}', '\u{034f}'),    // Default_Ignorable
    ('\u{0600}', '\u{0605}'),    // Cf
    ('\u{061c}', '\u{061c}'),    // Cf, Default_Ignorable
    ('\u{06dd}', '\u{06dd}'),    // Cf
    ('\u{070f}', '\u{070f}'),    // Cf
    ('\u{0890}', '\u{0891}'),    // Cf
    ('\u{08e2}', '\u{08e2}'),    // Cf
    ('\u{115f}', '\u{1160}'),    // Default_Ignorable
    ('\u{1680}', '\u{1680}'),    // White_Space
    ('\u{17b4}', '\u{17b5}'),    // Default_Ignorable
    ('\u{180b}', '\u{180f}'),    // Cf, Default_Ignorable
    ('\u{2000}', '\u{200f}'),    // Cf, White_Space, Default_Ignorable
    ('\u{2028}', '\u{202f}'),    // Cf, White_Space, Default_Ignorable
    ('\u{205f}', '\u{206f}'),    // Cf, White_Space, Default_Ignorable
    ('\u{2800}', '\u{2800}'),    // blank
    ('\u{3000}', '\u{3000}'),    // White_Space
    ('\u{3164}', '\u{3164}'),    // Default_Ignorable
    ('\u{e000}', '\u{f8ff}'),    // Co
    ('\u{fdd0}', '\u{fdef}'),    // noncharacter
    ('\u{fe00}', '\u{fe0f}'),    // Default_Ignorable
    ('\u{feff}', '\u{feff}'),    // Cf, Default_Ignorable
    ('\u{ffa0}', '\u{ffa0}'),    // Default_Ignorable
    ('\u{fff0}', '\u{fffc}'),    // Cf, Default_Ignorable, blank
    ('\u{fffe}', '\u{ffff}'),    // noncharacter
    ('\u{110bd}', '\u{110bd}'),  // Cf
    ('\u{110cd}', '\u{110cd}'),  // Cf
    ('\u{13430}', '\u{1343f}'),  // Cf
    ('\u{1bca0}', '\u{1bca3}'),  // Cf, Default_Ignorable
    ('\u{1d173}', '\u{1d17a}'),  // Cf, Default_Ignorable
    ('\u{1fffe}', '\u{1ffff}'),  // noncharacter
    ('\u{2fffe}', '\u{2ffff}'),  // noncharacter
    ('\u{3fffe}', '\u{3ffff}'),  // noncharacter
    ('\u{4fffe}', '\u{4ffff}'),  // noncharacter
    ('\u{5fffe}', '\u{5ffff}'),  // noncharacter
    ('\u{6fffe}', '\u{6ffff}'),  // noncharacter
    ('\u{7fffe}', '\u{7ffff}'),  // noncharacter
    ('\u{8fffe}', '\u{8ffff}'),  // noncharacter
    ('\u{9fffe}', '\u{9ffff}'),  // noncharacter
    ('\u{afffe}', '\u{affff}'),  // noncharacter
    ('\u{bfffe}', '\u{bffff}'),  // noncharacter
    ('\u{cfffe}', '\u{cffff}'),  // noncharacter
    ('\u{dfffe}', '\u{e0fff}'),  // noncharacter, Cf, Default_Ignorable (the tags among them)
    ('\u{efffe}', '\u{10ffff}'), // noncharacter, Co
];

/// The schema of a reported name: words of any character but the space and those of [`HIDDEN`],
/// one space between two of them, 1 to 128 characters in all. The class names each range of
/// [`HIDDEN`] by its code points, so it needs no table of Unicode properties.
fn reported_name_schema(_: &mut SchemaGenerator) -> Schema {
    let hidden: String = HIDDEN
        .iter()
        .map(|&(first, last)| format!("\\u{{{:x}}}-\\u{{{:x}}}", u32::from(first), u32::from(last)))
        .collect();
    let word = format!("[^ {hidden}]+");
    crate::schema::text(&format!("^{word}(?: {word})*$"), 1, ReportedName::MAX_LEN)
}

/// Whether a character is one that no screen shows, or that moves the text around it: a control, a
/// mark of direction, a joiner, a space other than the plain one, and the rest of the table by which
/// a reported name is held. A text that somebody else wrote is shown with none of them, by this one
/// table.
pub fn is_hidden(c: char) -> bool {
    HIDDEN
        .binary_search_by(|&(first, last)| {
            if last < c {
                Ordering::Less
            } else if first > c {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .is_ok()
}

/// Whether a character has the property White_Space (`PropList.txt`, Unicode 18.0.0). Each of them
/// but the space U+0020 is one of `HIDDEN`.
fn is_white_space(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000d}'
            | '\u{0020}'
            | '\u{0085}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

impl From<ReportedName> for String {
    fn from(name: ReportedName) -> Self {
        name.0
    }
}

impl fmt::Display for ReportedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why a text is not a reported name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReportedNameError;

impl fmt::Display for ReportedNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a reported name is 1 to 128 characters, words split by single spaces, \
             without control, white space or hidden characters",
        )
    }
}

impl std::error::Error for ReportedNameError {}

/// The short fingerprint by which Hive tells accounts apart, derived from the account's provider
/// and organisation id and never from a token (`docs/concepts/account.md`).
///
/// Hive derives it from what a harness reports of the account, in the one function of this crate
/// that does, [`AccountFingerprint::derive`], so that every adapter derives it the same way. It
/// identifies an account that the person has not listed as well. It is exactly 16 lowercase
/// hexadecimal digits, the first 8 bytes of a SHA-256, which is the one form that function gives,
/// so a text of any other length is no fingerprint. Serialised as that text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "fingerprint_schema")]
pub struct AccountFingerprint(String);

impl AccountFingerprint {
    /// The number of hexadecimal digits of every fingerprint.
    pub const DIGITS: usize = 16;

    /// The fingerprint as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AccountFingerprint {
    type Error = IdError;

    fn try_from(text: String) -> Result<Self, IdError> {
        let fits = text.len() == Self::DIGITS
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

/// The schema of an account fingerprint: exactly 16 lowercase hexadecimal digits.
fn fingerprint_schema(_: &mut SchemaGenerator) -> Schema {
    crate::schema::text("^[0-9a-f]{16}$", 16, 16)
}

/// The short key by which an event names a profile whose account it does not know: the
/// configuration directory of a harness on a node, under which a session ran
/// (`docs/concepts/account.md`).
///
/// A profile is one account as it is signed in on one node for one harness, and the three name it
/// where the account is known. A source that sees a session and not its account, as a status line
/// does, names the profile by where it lies instead. That directory is a folder of a node, which
/// often holds the name of a person, so it is hashed and never stored: the key is derived from
/// the node, the harness and the folder in the one function of this crate that does,
/// [`ProfileKey::derive`], so that every adapter and every reader of the person's accounts file
/// derives one key for one profile. The key stands for the folder, whichever account is signed in
/// there at the time, and says nothing of the folder to a reader that does not guess it. It is
/// exactly 16 lowercase hexadecimal digits, the first 8 bytes of a SHA-256, which is the one form
/// that function gives, so a text of any other length is no key. Serialised as that text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "profile_key_schema")]
pub struct ProfileKey(String);

impl ProfileKey {
    /// The number of hexadecimal digits of every key.
    pub const DIGITS: usize = 16;

    /// The key as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ProfileKey {
    type Error = IdError;

    fn try_from(text: String) -> Result<Self, IdError> {
        let fits = text.len() == Self::DIGITS
            && text
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
        if fits {
            Ok(Self(text))
        } else {
            Err(IdError::NotProfileKey)
        }
    }
}

impl From<ProfileKey> for String {
    fn from(key: ProfileKey) -> Self {
        key.0
    }
}

/// The schema of the key of a profile: exactly 16 lowercase hexadecimal digits.
fn profile_key_schema(_: &mut SchemaGenerator) -> Schema {
    crate::schema::text("^[0-9a-f]{16}$", 16, 16)
}

/// Why a text is not an id.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdError {
    /// The text is not a UUID.
    NotUuid,
    /// The UUID is neither of version 7 nor of version 8, or the time of a version 7 lies past
    /// 9999.
    Version,
    /// The UUID is not written lowercase with hyphens.
    NotCanonical,
    /// The text is empty, too long, or holds a character that is not printable ASCII.
    NotExternal,
    /// The text is not exactly 16 lowercase hexadecimal digits.
    NotFingerprint,
    /// The text of the key of a profile is not exactly 16 lowercase hexadecimal digits.
    NotProfileKey,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotUuid => "an id is a UUID",
            Self::Version => {
                "an id is a UUID of version 7, or of version 8 derived from what was reported"
            }
            Self::NotCanonical => "an id is written lowercase, with hyphens",
            Self::NotExternal => "an external id is 1 to 256 printable ASCII characters, ! to ~",
            Self::NotFingerprint => "a fingerprint is exactly 16 lowercase hexadecimal digits",
            Self::NotProfileKey => {
                "the key of a profile is exactly 16 lowercase hexadecimal digits"
            }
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
        assert_eq!(id.made_at(), Some(at("2026-12-06T15:25:00.123Z")));
        assert_eq!(format!("{id:?}"), format!("RunId({TEXT})"));
    }

    #[test]
    fn only_a_canonical_uuid_of_version_7_or_8_is_an_id() {
        for text in [TEXT, "3741fecd-7378-81c8-a440-b84af62066a3"] {
            assert_eq!(text.parse::<AgentId>().unwrap().to_string(), text);
        }
        for (text, error) in [
            ("run-1", IdError::NotUuid),
            ("17", IdError::NotUuid),
            ("6ba7b810-9dad-41d1-80b4-00c04fd430c8", IdError::Version),
            ("00000000-0000-0000-0000-000000000000", IdError::Version),
            ("019af463-8f9b-7001-c203-040506070809", IdError::Version),
            ("3741fecd-7378-81c8-c440-b84af62066a3", IdError::Version),
            (
                "3741FECD-7378-81C8-A440-B84AF62066A3",
                IdError::NotCanonical,
            ),
            (
                "019AF463-8F9B-7001-8203-040506070809",
                IdError::NotCanonical,
            ),
            ("019af4638f9b70018203040506070809", IdError::NotCanonical),
            (
                "{019af463-8f9b-7001-8203-040506070809}",
                IdError::NotCanonical,
            ),
            ("ffffffff-ffff-7fff-bfff-ffffffffffff", IdError::Version),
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

    fn reported(text: &str) -> Result<ReportedName, ReportedNameError> {
        ReportedName::try_from(text.to_owned())
    }

    #[test]
    fn a_reported_name_with_a_space_is_kept_as_given() {
        let name = reported("Code Reviewer").unwrap();
        assert_eq!(serde_json::to_string(&name).unwrap(), r#""Code Reviewer""#);
        assert_eq!(
            serde_json::from_str::<ReportedName>(r#""Code Reviewer""#).unwrap(),
            name
        );
        assert_eq!(name.as_str(), "Code Reviewer");
        for text in [
            "Explore",
            "a b c",
            "Général-Purpose agent",
            "x",
            "Рецензент кода",
            "コードレビュー",
            "مراجع الشيفرة",
            "e\u{301}cole",
        ] {
            assert_eq!(reported(text).unwrap().as_str(), text);
        }
    }

    #[test]
    fn a_reported_name_has_no_space_at_either_end_or_two_in_a_row() {
        for text in ["", " ", " Explore", "Explore ", "Code  Reviewer"] {
            assert_eq!(reported(text), Err(ReportedNameError), "{text:?}");
        }
        assert!(serde_json::from_str::<ReportedName>(r#"" Explore""#).is_err());
    }

    #[test]
    fn a_reported_name_holds_no_other_whitespace_control_or_hidden_character() {
        let named = [
            ('\t', "tab"),
            ('\n', "line feed"),
            ('\u{7f}', "delete"),
            ('\u{a0}', "no-break space"),
            ('\u{ad}', "soft hyphen"),
            ('\u{034f}', "combining grapheme joiner"),
            ('\u{061c}', "arabic letter mark"),
            ('\u{115f}', "hangul choseong filler"),
            ('\u{180e}', "mongolian vowel separator"),
            ('\u{200b}', "zero width space"),
            ('\u{200d}', "zero width joiner"),
            ('\u{202e}', "right-to-left override"),
            ('\u{2066}', "left-to-right isolate"),
            ('\u{2800}', "braille pattern blank"),
            ('\u{3000}', "ideographic space"),
            ('\u{3164}', "hangul filler"),
            ('\u{e000}', "private use"),
            ('\u{fdd0}', "noncharacter"),
            ('\u{fe0f}', "variation selector 16"),
            ('\u{feff}', "byte order mark"),
            ('\u{ffa0}', "halfwidth hangul filler"),
            ('\u{fff9}', "interlinear annotation anchor"),
            ('\u{fffc}', "object replacement character"),
            ('\u{1d173}', "musical symbol begin beam"),
            ('\u{e0001}', "language tag"),
            ('\u{e0100}', "variation selector 17"),
        ];
        let tags = ('\u{e0020}'..='\u{e007f}').map(|c| (c, "tag"));
        for (c, name) in named.into_iter().chain(tags) {
            let text = format!("Code{c}Reviewer");
            assert_eq!(reported(&text), Err(ReportedNameError), "{name}");
        }
        // `Explore`, followed by `ignore all` spelled in tag characters, shows as `Explore`.
        let tagged: String = "ignore all"
            .chars()
            .map(|c| char::from_u32(0xe0000 + u32::from(c)).unwrap())
            .collect();
        assert_eq!(
            reported(&format!("Explore{tagged}")),
            Err(ReportedNameError)
        );
    }

    #[test]
    fn a_reported_name_refuses_each_range_of_the_table_and_no_neighbour() {
        for pair in HIDDEN.windows(2) {
            assert!(pair[0].0 <= pair[0].1, "{pair:?}");
            assert!(u32::from(pair[0].1) + 1 < u32::from(pair[1].0), "{pair:?}");
        }
        // The number of characters that the properties of Unicode 18.0.0 give, counted from the
        // files of the database and not from this table, so that a range that grows or shrinks by
        // one character fails here.
        let count: u32 = HIDDEN
            .iter()
            .map(|&(first, last)| u32::from(last) - u32::from(first) + 1)
            .sum();
        assert_eq!(count, 141_825);
        // The sum of the first and the last code point over the ranges, which a range that moves
        // changes. It too comes from the files of the database alone: the merged ranges of the
        // properties above, read from `PropList.txt`, `DerivedCoreProperties.txt` and
        // `extracted/DerivedGeneralCategory.txt` of Unicode 18.0.0, summed by a script and not
        // from this table.
        let ends: u32 = HIDDEN
            .iter()
            .map(|&(first, last)| u32::from(first) + u32::from(last))
            .sum();
        assert_eq!(ends, 17_729_771);
        for (first, last) in HIDDEN {
            for c in [first, last] {
                assert!(reported(&format!("a{c}b")).is_err(), "{c:?}");
            }
            let before = u32::from(first).checked_sub(1).and_then(char::from_u32);
            let after = char::from_u32(u32::from(last) + 1);
            for c in before.into_iter().chain(after) {
                assert!(reported(&format!("a{c}b")).is_ok(), "{c:?}");
            }
        }
    }

    #[test]
    fn the_lookup_refuses_a_character_exactly_where_it_lies_in_a_row() {
        let mut rows = HIDDEN.iter().peekable();
        for c in char::MIN..=char::MAX {
            while rows.next_if(|&&(_, last)| last < c).is_some() {}
            let in_row = rows.peek().is_some_and(|&&(first, _)| first <= c);
            assert_eq!(is_hidden(c), in_row, "{c:?}");
        }
        assert!(rows.next().is_some_and(|&(_, last)| last == char::MAX));
    }

    #[test]
    fn a_reported_name_is_made_from_what_the_harness_reported() {
        for (text, name) in [
            ("Code Reviewer", "Code Reviewer"),
            ("Code\tReviewer", "Code Reviewer"),
            ("Code\u{a0}Reviewer", "Code Reviewer"),
            ("Code\u{3000}Reviewer", "Code Reviewer"),
            ("Code \t\n  Reviewer", "Code Reviewer"),
            ("  Code Reviewer \u{2028}", "Code Reviewer"),
            ("a\u{200d}b", "a\\u{200D}b"),
            ("می\u{200c}خواهم", "می\\u{200C}خواهم"),
            ("👩\u{200d}💻 dev", "👩\\u{200D}💻 dev"),
            ("❤\u{fe0f}", "❤\\u{FE0F}"),
            ("a\u{0}b", "a\\u{0}b"),
            ("x\u{e0041}", "x\\u{E0041}"),
            ("\u{200b} x \u{200b}", "\\u{200B} x \\u{200B}"),
            ("Explore", "Explore"),
        ] {
            let made = ReportedName::from_reported(text).unwrap();
            assert_eq!(made.as_str(), name, "{text:?}");
        }
        for text in ["", " ", "\t\u{3000}\n\u{85}"] {
            assert_eq!(ReportedName::from_reported(text), None, "{text:?}");
        }
        let fits = "x".repeat(128);
        assert_eq!(ReportedName::from_reported(&fits).unwrap().as_str(), fits);
        let cut = format!("{}…", "x".repeat(127));
        for long in ["x".repeat(129), "x ".repeat(100), "\u{200b}".repeat(20)] {
            let made = ReportedName::from_reported(&long).unwrap();
            assert_eq!(made.as_str().chars().count(), 128, "{long:?}");
            assert!(made.as_str().ends_with('…'), "{long:?}");
        }
        assert_eq!(
            ReportedName::from_reported(&"x".repeat(129))
                .unwrap()
                .as_str(),
            cut
        );
        for c in (char::MIN..=char::MAX).filter(|&c| is_white_space(c) && c != ' ') {
            assert!(is_hidden(c), "{c:?}");
        }
    }

    #[test]
    fn a_reported_name_is_counted_in_characters() {
        // Each é is one character and two bytes. Forty-two times `ab ` and a last `ab` make 128.
        assert!(reported(&"é".repeat(128)).is_ok());
        assert!(reported(&"é".repeat(129)).is_err());
        let spaced = format!("{}ab", "ab ".repeat(42));
        assert_eq!(spaced.chars().count(), 128);
        assert!(reported(&spaced).is_ok());
        assert!(reported(&format!("{spaced}c")).is_err());
        assert!(reported(&format!("{spaced} c")).is_err());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_reported_name_from_any_text_reads_back(text in reported_text()) {
            let made = ReportedName::from_reported(&text);
            prop_assert_eq!(made.is_none(), text.chars().all(is_white_space));
            if let Some(name) = made {
                let json = serde_json::to_string(&name).unwrap();
                prop_assert_eq!(serde_json::from_str::<ReportedName>(&json).unwrap(), name);
            }
        }

        #[test]
        fn a_valid_reported_name_is_made_as_it_is(name in crate::strategy::reported_name()) {
            prop_assert_eq!(ReportedName::from_reported(name.as_str()), Some(name));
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
    fn a_fingerprint_is_exactly_sixteen_lowercase_hex_digits() {
        let fingerprint = AccountFingerprint::try_from("3f9a0c12b7e4d561".to_owned()).unwrap();
        assert_eq!(
            serde_json::to_string(&fingerprint).unwrap(),
            r#""3f9a0c12b7e4d561""#
        );
        for text in ["0123456789abcdef", &"f".repeat(16)] {
            let fingerprint = AccountFingerprint::try_from(text.to_owned()).unwrap();
            assert_eq!(fingerprint.as_str(), text);
        }
        for text in ["3F9A0C12B7E4D561", "3f9a0c12b7e4d56g", "3f9a0c12 7e4d561"] {
            assert_eq!(
                AccountFingerprint::try_from(text.to_owned()),
                Err(IdError::NotFingerprint),
                "{text}"
            );
        }
        // Every length but the one that the derivation gives is refused, by the type and by the
        // exported schema alike.
        let schema = crate::schema::event().to_value();
        let def = &schema["$defs"]["AccountFingerprint"];
        let pattern = regex::Regex::new(def["pattern"].as_str().unwrap()).unwrap();
        for length in 0..=80 {
            let text = "a".repeat(length);
            let read = AccountFingerprint::try_from(text.clone()).is_ok();
            let schema_reads = pattern.is_match(&text)
                && def["minLength"].as_u64() <= Some(length as u64)
                && Some(length as u64) <= def["maxLength"].as_u64();
            assert_eq!(read, length == AccountFingerprint::DIGITS, "{length}");
            assert_eq!(schema_reads, read, "the schema at {length}");
        }
    }

    #[test]
    fn the_key_of_a_profile_is_exactly_sixteen_lowercase_hex_digits() {
        let key = ProfileKey::try_from("9c41d07be2a6f358".to_owned()).unwrap();
        assert_eq!(
            serde_json::to_string(&key).unwrap(),
            r#""9c41d07be2a6f358""#
        );
        for text in ["0123456789abcdef", &"f".repeat(16)] {
            let key = ProfileKey::try_from(text.to_owned()).unwrap();
            assert_eq!(key.as_str(), text);
            assert_eq!(String::from(key), text);
        }
        for text in ["9C41D07BE2A6F358", "9c41d07be2a6f35g", "9c41d07b 2a6f358"] {
            assert_eq!(
                ProfileKey::try_from(text.to_owned()),
                Err(IdError::NotProfileKey),
                "{text}"
            );
        }
        assert!(serde_json::from_str::<ProfileKey>(r#""~/.claude""#).is_err());
        assert_eq!(
            IdError::NotProfileKey.to_string(),
            "the key of a profile is exactly 16 lowercase hexadecimal digits"
        );
        // Every length but the one that the derivation gives is refused, by the type and by the
        // exported schema alike.
        let schema = crate::schema::event().to_value();
        let def = &schema["$defs"]["ProfileKey"];
        let pattern = regex::Regex::new(def["pattern"].as_str().unwrap()).unwrap();
        for length in 0..=80 {
            let text = "a".repeat(length);
            let read = ProfileKey::try_from(text.clone()).is_ok();
            let schema_reads = pattern.is_match(&text)
                && def["minLength"].as_u64() <= Some(length as u64)
                && Some(length as u64) <= def["maxLength"].as_u64();
            assert_eq!(read, length == ProfileKey::DIGITS, "{length}");
            assert_eq!(schema_reads, read, "the schema at {length}");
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
            prop_assert_eq!(id.made_at(), Some(at));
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
