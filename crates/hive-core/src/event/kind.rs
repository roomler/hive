//! What a kind of event declares: its stored name, its version, where it sits in the tree, who
//! may cause it, and how its older versions are read.

use core::cmp::Ordering;
use core::fmt;
use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::{EventError, EventFields, EventId};
use crate::id::{ExternalId, SessionId};

/// The stored name of a kind of event: its family and its kind, as the docs name them, joined by a
/// dot, such as `run.started` or `model_request.fell_back`.
///
/// Each part is 1 or more of `a` to `z`, `0` to `9` and `_`, with a letter first, and the whole is
/// at most 64 characters. A name that this build does not know is kept as it came, so the rule is
/// the rule of every name a later build may write. Serialised as the text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "kind_name_schema")]
pub struct KindName(String);

impl KindName {
    /// The longest name, in characters.
    pub const MAX_LEN: usize = 64;

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of a kind of this build, which a test holds against the rule.
    pub(crate) fn known(name: &'static str) -> Self {
        Self(name.to_owned())
    }

    /// The name of a kind of this build, by the type of its data, such as
    /// `KindName::of::<run::Started>()`.
    ///
    /// It is how another crate names a kind that this build knows. A kind is a type of this crate
    /// and of no other ([`Kind`]), so a name that no kind of this build has does not compile, and
    /// every name made here keeps the rule of a stored name, which a test holds for every kind of
    /// the list. A name that came as text, and that this build may not know, is read with
    /// `KindName::try_from`.
    pub fn of<K: Kind>() -> Self {
        Self::known(K::NAME)
    }

    /// Whether a text is one word of a stored name, a family or a kind within it: 1 or more of `a`
    /// to `z`, `0` to `9` and `_`, with a letter first. A stored name is two such words joined by a
    /// dot, at most [`KindName::MAX_LEN`] characters in all, so the family of a kind is a word of
    /// at most 62 characters, which a dot and a kind of one character or more follow. It is the
    /// one rule of a word: reading a stored name holds it, and so does reading the name of a source
    /// that this build does not know.
    pub fn is_word(text: &str) -> bool {
        text.starts_with(|c: char| c.is_ascii_lowercase())
            && text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    }
}

impl TryFrom<String> for KindName {
    type Error = EventError;

    fn try_from(text: String) -> Result<Self, EventError> {
        let fits = text.len() <= Self::MAX_LEN
            && text
                .split_once('.')
                .is_some_and(|(family, kind)| Self::is_word(family) && Self::is_word(kind));
        if fits {
            Ok(Self(text))
        } else {
            Err(EventError::KindName)
        }
    }
}

impl From<KindName> for String {
    fn from(name: KindName) -> Self {
        name.0
    }
}

/// The pattern of one word of a stored name.
pub(crate) const WORD_PATTERN: &str = "[a-z][a-z0-9_]*";

/// The schema of a stored name of a kind, or of a name in its grammar: two words joined by a dot,
/// at most 64 characters.
pub(crate) fn kind_name_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::text(
        &format!("^{WORD_PATTERN}\\.{WORD_PATTERN}$"),
        3,
        KindName::MAX_LEN,
    )
}

impl fmt::Display for KindName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The version of a kind: a whole number from 1. A kind's data never changes in place. A change
/// is a new version, read beside the old ones, and the old versions are brought up to the new one
/// when they are read (an upcast).
///
/// Serialised as the number.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "u32", into = "u32")]
#[schemars(schema_with = "version_schema")]
pub struct Version(NonZeroU32);

impl Version {
    /// The first version of every kind.
    pub const FIRST: Self = Self(NonZeroU32::MIN);

    /// The version with this number, or `None` for zero.
    pub const fn new(number: u32) -> Option<Self> {
        match NonZeroU32::new(number) {
            Some(number) => Some(Self(number)),
            None => None,
        }
    }

    /// The number: 1 for the first version.
    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

impl TryFrom<u32> for Version {
    type Error = EventError;

    fn try_from(number: u32) -> Result<Self, EventError> {
        Self::new(number).ok_or(EventError::VersionZero)
    }
}

impl From<Version> for u32 {
    fn from(version: Version) -> Self {
        version.get()
    }
}

/// The schema of a version: a whole number from 1.
fn version_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::whole(1, u32::MAX.into())
}

/// How deep in the tree an event sits: which of the ids `run`, `agent`, `session` and `turn` its
/// envelope carries. An id implies the ids above it, so a depth is one of five.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Depth {
    /// In no run: a fact of the installation, such as the limit of an account.
    Installation,
    /// In a run.
    Run,
    /// At an agent of a run.
    Agent,
    /// In a session of an agent.
    Session,
    /// In a turn of a session.
    Turn,
}

/// Whether the envelope of a kind names who caused it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Who {
    /// The envelope names who: who gave a command or an answer, such as an approval of a plan, or
    /// who a source saw prompt a turn, which `turn.reported` says.
    Needed,
    /// The envelope names no actor: an observation that nobody caused, such as a crash, a model
    /// request or a limit that was read, and an occurrence that someone caused but that not every
    /// source of it knows who, such as the start of a turn, a tool call, and a permission's
    /// request and its decision. Who caused such an occurrence is said where it is known: by the
    /// tree, by a source's report, or by a kind that Hive writes.
    Absent,
    /// Either: the data says which, as a session that a person stopped or that crashed. The kind's
    /// own check holds the case.
    Either,
}

/// How the id of an event of a kind is given: made, derived from the key of its occurrence, or
/// derived from the event that a source's report is about (`docs/concepts/event.md`).
///
/// It is a declared property of the kind, which the table of kinds holds, and decides what more
/// than one source may write. Two events with one id say the same, in their data, the ids of the
/// tree, the node and the actor; only the source and its time may differ. So a kind that more than
/// one source can write for one occurrence has a key, and carries only what every source that can
/// write it reports alike.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Keying {
    /// No key: every event of the kind has a made id. One source writes it for an occurrence: Hive
    /// for what Hive did, and for what a harness reported, the source that the adapter of the
    /// harness names for the kind. How an importer keeps from writing it a second time is the
    /// importer's to hold.
    Unkeyed,
    /// Keyed by its occurrence: where the harness gives its own id of the occurrence, the event's
    /// id is derived from the session, the kind and that id ([`EventId::derived`](super::EventId)),
    /// so that every source that writes it gives one id. The session is the envelope's, or for a
    /// kind that sits above a session, the one that its data names ([`Kind::key_session`]), as
    /// the start of a worker names the session that the harness reported it in. A source that
    /// cannot form the key does not write the kind. Where the harness gives no id of the
    /// occurrence, the event has a made id, and one source writes the kind for that harness, or
    /// Hive for what it did itself, as the start of an agent that it launched.
    Occurrence,
    /// A source's report: what only some sources know about one event, said by each of them once.
    /// It names the event it adds to by that event's id, and the kind of that event, under which
    /// its facts sit. Its own id is derived from that id, its own kind and its source, so that a
    /// second import by the same source gives the same id and two sources never meet on one id.
    /// Every fact of a report is optional, and an absent fact means that this source does not say.
    Report,
}

/// What keeps [`Kind`] to this crate.
pub(crate) mod sealed {
    /// A type that the list of kinds names (`kinds!` in the module of the events). The list
    /// implements it for each of its kinds, so a kind that the list does not name does not compile.
    /// A type that stands for an older version of a listed kind, which the upcast of that kind
    /// reads, implements it by hand, beside its `Kind`.
    pub trait Listed {}
}

/// A kind of event: the type of its data, and what it declares.
///
/// The data of a kind holds the facts of that kind and none of the fields that the envelope owns:
/// the time, the node, the run, the agent, the session, the turn and the actor.
///
/// A kind is a type of this crate. Every kind stands in the one list that [`Data`](super::Data) is
/// made from, and the trait cannot be implemented for a type of another crate, so the kinds of a
/// build are the kinds of its list and no other. Another crate names a kind by its type:
///
/// ```
/// use hive_core::event::{KindName, run};
///
/// assert_eq!(KindName::of::<run::Started>().as_str(), "run.started");
/// ```
///
/// A type of another crate may hold everything that a kind is made of. This compiles, the same
/// lines as the next example without the implementation of the trait:
///
/// ```
/// use hive_core::event::{Depth, Keying, Kind, Version, Who};
/// use schemars::JsonSchema;
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize, JsonSchema)]
/// struct Mine {}
/// ```
///
/// A type of another crate is no kind. With the implementation of the trait this does not compile,
/// because the list does not name the type (E0277, a trait bound that does not hold):
///
/// ```compile_fail,E0277
/// use hive_core::event::{Depth, Keying, Kind, Version, Who};
/// use schemars::JsonSchema;
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize, JsonSchema)]
/// struct Mine {}
///
/// impl Kind for Mine {
///     const NAME: &'static str = "mine.made";
///     const VERSION: Version = Version::FIRST;
///     const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
///     const WHO: Who = Who::Absent;
///     const KEYING: Keying = Keying::Unkeyed;
/// }
/// ```
pub trait Kind: sealed::Listed + Serialize + DeserializeOwned + JsonSchema {
    /// The stored name.
    const NAME: &'static str;
    /// The latest version, which this build writes for every value that no older version holds.
    const VERSION: Version;
    /// The oldest version that this build still writes. A value is written in the lowest version
    /// from this one to [`Kind::VERSION`] that holds it ([`Kind::version`]), so that a value
    /// which an older version holds is written as it always was, byte for byte. For a kind whose
    /// new version only adds what an older one cannot hold, as an optional member, the older
    /// version stays the one most of its events are written in. For every other kind it is the
    /// latest.
    const OLDEST: Version = Self::VERSION;
    /// The least and the most depth at which the kind sits.
    const DEPTH: (Depth, Depth);
    /// Whether the kind is caused by someone.
    const WHO: Who;
    /// How the id of its event is given.
    const KEYING: Keying;

    /// The rules among the facts of one event that the data alone cannot hold, such as an actor
    /// that fits a trigger. A rule between two events is never checked here, because late events
    /// are normal. Reading holds an event to these.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        Ok(())
    }

    /// The rules that only a writer holds, beside the id: a node holds an event to them when it
    /// makes it, and a reader never does, as it never derives an id again.
    fn check_making(&self, _event: &EventFields) -> Result<(), EventError> {
        Ok(())
    }

    /// The harness's own id of the occurrence, where a kind keyed by its occurrence carries one.
    /// An event that names it has the id derived from it, so that the occurrence seen through two
    /// sources is one event.
    fn key(&self) -> Option<&ExternalId> {
        None
    }

    /// The session that the key of the occurrence belongs to, where the data names it: for a kind
    /// keyed by its occurrence that sits above a session, such as the start of a worker, which
    /// names the session that the harness reported the worker in. `None` for a kind whose key
    /// belongs to the envelope's session.
    fn key_session(&self) -> Option<SessionId> {
        None
    }

    /// The id of the event that a report is about, for a kind that is a source's report.
    fn about(&self) -> Option<EventId> {
        None
    }

    /// The version in which this build writes this value: the lowest version from
    /// [`Kind::OLDEST`] to [`Kind::VERSION`] that holds it. The latest for a kind that writes no
    /// older version.
    fn version(&self) -> Version {
        Self::VERSION
    }

    /// The schema of the data of the latest version: the one of the type. A kind says more here where
    /// a view of the API holds the type too: a member that only the latest version has may be missing
    /// there, as from a value that an older version holds, and an event of the latest version has it.
    fn schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        Self::json_schema(generator)
    }

    /// The schema of the data of every version from [`Kind::OLDEST`] up to before
    /// [`Kind::VERSION`], each with its version, the oldest first: the versions that this build
    /// writes beside the latest. None for a kind that writes no older version.
    fn older_schemas(
        _generator: &mut schemars::SchemaGenerator,
    ) -> Vec<(Version, schemars::Schema)> {
        Vec::new()
    }

    /// Reads the data of an older version and brings it up to this one. The first version of a
    /// kind has nothing older. A new version comes with an upcast from the version before it, which
    /// reads that version through its own upcast in turn.
    fn upcast(_version: Version, _data: &RawValue) -> Result<Self, EventError> {
        Err(EventError::NoUpcast(Self::NAME))
    }
}

/// Reads the data of a kind in a version that this build knows, from its text: the version it
/// writes, or an older one through the upcast. The text is read once and as it came, so a key
/// written twice is refused here, and it is read only where everything it says is in what this
/// build writes for the data again (`read_as_written`), so that a list in the place of an object
/// or a number in the place of a tag is refused. An upcast reads the older version by the same
/// rule, as the type of that version writes it. A later version is not read here: the envelope
/// keeps it unread.
///
/// A version that this build still writes, from [`Kind::OLDEST`] on, is read only where it is
/// the version that this build writes the value in, the lowest that holds it ([`Kind::version`]),
/// as everything else that it reads is as it writes it. So the latest version of a value that an
/// older one holds is refused, and a value has one stored form.
pub(crate) fn read_kind<K: Kind>(version: Version, data: &RawValue) -> Result<K, EventError> {
    let read: K = match version.cmp(&K::VERSION) {
        Ordering::Equal => {
            super::read::read_as_written(data.get()).map_err(|reason| EventError::Data {
                kind: K::NAME,
                reason,
            })?
        }
        Ordering::Less => K::upcast(version, data)?,
        Ordering::Greater => return Err(EventError::LaterVersion),
    };
    let written = read.version();
    if version >= K::OLDEST && written != version {
        return Err(EventError::Data {
            kind: K::NAME,
            reason: format!(
                "version {} holds the data, so this build writes it in that version and not in version {}",
                written.get(),
                version.get()
            ),
        });
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_named_family_dot_kind() {
        for name in ["run.started", "model_request.fell_back", "a.b", "x9.y_2"] {
            let read: KindName = serde_json::from_str(&format!(r#""{name}""#)).unwrap();
            assert_eq!(read.as_str(), name);
            assert_eq!(
                serde_json::to_string(&read).unwrap(),
                format!(r#""{name}""#)
            );
        }
        let long = format!("{}.{}", "a".repeat(32), "b".repeat(31));
        assert!(KindName::try_from(long.clone()).is_ok());
        for name in [
            "",
            "run",
            "run.",
            ".started",
            "Run.started",
            "run.started.x",
            "1run.x",
            "run._x",
            "run.st-arted",
            "run started",
            &format!("{long}b"),
        ] {
            assert_eq!(
                KindName::try_from(name.to_owned()),
                Err(EventError::KindName),
                "{name}"
            );
        }
    }

    /// The words of a stored name are the rule of `KindName::is_word`, and a name is read exactly
    /// where its family and its kind are words and it is not too long. Every kind of this build is
    /// named so.
    #[test]
    fn a_kind_name_is_two_words_of_the_one_rule() {
        for name in super::super::Data::KINDS {
            let (family, kind) = name.split_once('.').unwrap();
            assert!(
                KindName::is_word(family) && KindName::is_word(kind),
                "{name}"
            );
        }
        for word in ["a", "run", "model_request", "x9", "a_"] {
            assert!(KindName::is_word(word), "{word}");
        }
        for text in [
            "", "_a", "9a", "Run", "run-x", "run.x", "run x", "é", "a\u{0}",
        ] {
            assert!(!KindName::is_word(text), "{text:?}");
        }
        let mut runner = proptest::test_runner::TestRunner::new(crate::strategy::config());
        let text = "[a-zA-Z0-9_ .-]{0,6}";
        runner
            .run(&(text, text), |(family, kind)| {
                let name = format!("{family}.{kind}");
                let words = KindName::is_word(&family) && KindName::is_word(&kind);
                proptest::prop_assert_eq!(KindName::try_from(name).is_ok(), words);
                Ok(())
            })
            .unwrap();
        let long = |family: usize| format!("{}.b", "a".repeat(family));
        assert!(KindName::try_from(long(62)).is_ok());
        assert!(KindName::try_from(long(63)).is_err());
    }

    /// The name of a kind by its type is the name that reading its stored name gives, for every
    /// kind of the list, so `KindName::of` never makes a name that breaks the rule of a stored
    /// name. The list is the one that `Data::KINDS` is made from, in its order.
    #[test]
    fn the_name_of_a_kind_by_its_type_is_its_stored_name() {
        let by_type = super::super::Data::names_by_type();
        let stored: Vec<&str> = by_type.iter().map(|(_, name)| *name).collect();
        assert_eq!(stored, super::super::Data::KINDS);
        for (made, name) in by_type {
            assert_eq!(
                Ok(made),
                KindName::try_from(name.to_owned()),
                "KindName::of gives a name for the kind {name} that reading that text does not \
                 give, so the stored name breaks the rule of KindName (two words of a to z, 0 to \
                 9 and _, a letter first, joined by a dot, at most 64 characters). Next: correct \
                 NAME in the impl of Kind for that kind"
            );
        }
        assert_eq!(
            KindName::of::<super::super::run::Started>().as_str(),
            "run.started"
        );
    }

    #[test]
    fn a_version_is_a_whole_number_from_one() {
        assert_eq!(serde_json::to_string(&Version::FIRST).unwrap(), "1");
        assert_eq!(serde_json::from_str::<Version>("3").unwrap().get(), 3);
        assert_eq!(Version::new(0), None);
        for text in ["0", "-1", "1.0", "\"1\""] {
            assert!(serde_json::from_str::<Version>(text).is_err(), "{text}");
        }
    }
}
