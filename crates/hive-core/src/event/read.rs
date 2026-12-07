//! Reading an event: what is written is strict, and what is read is kept.
//!
//! A node checks every rule before it writes an event ([`Event::new`]). A node that reads an event
//! of another node or another version never drops it and never refuses it for a rule. It reads the
//! event in full where it can, and otherwise keeps the whole of it as it came, as text, with the
//! reason in memory. The only text that is no event is text that is no JSON object, or that has no
//! UUID as its `id`.
//!
//! An event is read from its text and from nothing else: [`ReadEvent::from_text`], or `parse`
//! on the text. A store keeps events as text and reads them from it. A reader through a
//! `serde_json::Value` would lose the text, its order of keys and a key written twice, so
//! `ReadEvent` is not read through serde at all, and the text of an unread event is always the
//! text that came.
//!
//! What a text states of its envelope ([`Stated`]) is read in one place, for every text: an
//! unread event says it, and a store or the API that needs it of a read event as well, such as
//! the version that the event was stored in, takes it from [`Stated::of`] or beside the event from
//! [`ReadEvent::from_text_stated`].

use core::fmt;
use core::str::FromStr;

use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::RawValue;
use uuid::Uuid;

use super::{Data, Event, EventError, EventFields, Extra, KindName, Source, Version};
use crate::actor::Actor;
use crate::id::{AgentId, NodeId, RunId, SessionId, TurnId};
use crate::time::Timestamp;

/// An event as a node reads it, in one of two shapes.
///
/// Serialised as it was read: a read event as this build writes it, with the fields of the
/// envelope that it does not know after the others, and an unread event as the text that came,
/// byte for byte.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ReadEvent {
    /// The envelope is understood, and the data is of a kind and a version that this build knows
    /// and that fits every rule of the kind.
    Read(Box<Event>),
    /// Everything else, kept whole.
    Unread(Unread),
}

impl ReadEvent {
    /// The event's id: what its writer gave it. A reader asks only that it is a UUID, and never
    /// derives it again.
    pub fn id(&self) -> Uuid {
        match self {
            Self::Read(event) => Uuid::from_bytes(*event.id.as_bytes()),
            Self::Unread(unread) => unread.id(),
        }
    }
}

/// An event that this build cannot read in full, kept whole: the text of the event as it came,
/// which is written back unchanged, and what the text states of its envelope ([`Stated`]).
///
/// Reading makes one where the envelope holds a field this build cannot read (an unknown source
/// name of another grammar, an actor of a kind this build does not know, a version past what a
/// version holds, a name that is no text), where the kind or its version is one this build does
/// not know, where the data does not fit its kind (an unknown field, a key written twice, a wrong
/// type, a rule of a leaf), and where the envelope breaks a rule of its kind (its depth, its
/// actor). Each says why, in memory only.
#[derive(Clone, Debug)]
pub struct Unread {
    text: Box<RawValue>,
    stated: Box<Stated>,
    error: EventError,
}

impl PartialEq for Unread {
    fn eq(&self, other: &Self) -> bool {
        self.text.get() == other.text.get() && self.error == other.error
    }
}

impl Eq for Unread {}

/// Why an event is unread: which part of it this build cannot read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Why {
    /// A field of the envelope: missing, written twice, of a form this build does not read, named
    /// by a name that is no text, or ids of the tree with a gap.
    Envelope,
    /// The kind: a name outside the grammar, or a kind this build does not know.
    Kind,
    /// The version: no whole number from 1, later than this build writes, or older with no way up.
    Version,
    /// The data, which does not read as its kind and version.
    Data,
    /// A rule of the kind, such as its depth or its actor.
    Rule,
}

impl Unread {
    /// The event's id.
    pub fn id(&self) -> Uuid {
        self.stated.id
    }

    /// When it happened, where the text gives it.
    pub fn at(&self) -> Option<Timestamp> {
        self.stated.at
    }

    /// The node where it happened, where the text gives it.
    pub fn node(&self) -> Option<NodeId> {
        self.stated.node
    }

    /// How Hive learned of it, where the text gives it: a named source, or a name of the same
    /// grammar that this build does not know. A name of another grammar is not given.
    pub fn source(&self) -> Option<&Source> {
        self.stated.source.as_ref()
    }

    /// The run it belongs to, where the text gives it.
    pub fn run(&self) -> Option<RunId> {
        self.stated.run
    }

    /// The agent it belongs to, where the text gives it.
    pub fn agent(&self) -> Option<AgentId> {
        self.stated.agent
    }

    /// The session it belongs to, where the text gives it.
    pub fn session(&self) -> Option<SessionId> {
        self.stated.session
    }

    /// The turn it belongs to, where the text gives it.
    pub fn turn(&self) -> Option<TurnId> {
        self.stated.turn
    }

    /// The stored name of its kind, where the text gives it.
    pub fn kind(&self) -> Option<&KindName> {
        self.stated.kind.as_ref()
    }

    /// The version of its kind that the text was written in, where the text gives it.
    pub fn version(&self) -> Option<Version> {
        self.stated.version
    }

    /// Everything that the text states of its envelope, as [`Stated::of`] reads it.
    pub fn stated(&self) -> &Stated {
        &self.stated
    }

    /// The text of the whole event as it came.
    pub fn text(&self) -> &str {
        self.text.get()
    }

    /// The rule or the reader's word that kept the event unread.
    pub fn error(&self) -> &EventError {
        &self.error
    }

    /// Which part of the event this build cannot read.
    pub fn why(&self) -> Why {
        match self.error {
            EventError::Envelope(_) | EventError::TreeGap => Why::Envelope,
            EventError::KindName | EventError::UnknownKind => Why::Kind,
            EventError::NotVersion | EventError::LaterVersion | EventError::NoUpcast(_) => {
                Why::Version
            }
            EventError::Data { .. } => Why::Data,
            _ => Why::Rule,
        }
    }
}

impl Serialize for ReadEvent {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Read(event) => event.serialize(serializer),
            Self::Unread(unread) => unread.text.serialize(serializer),
        }
    }
}

impl FromStr for ReadEvent {
    type Err = NotAnEvent;

    /// Reads the text of one event, white space around it left out.
    fn from_str(text: &str) -> Result<Self, NotAnEvent> {
        let text: Box<RawValue> = serde_json::from_str(text).map_err(|_| NotAnEvent)?;
        Self::from_text(text)
    }
}

/// Text that is no event: no JSON object, or no UUID as its `id`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotAnEvent;

impl fmt::Display for NotAnEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an event is a JSON object with a UUID as its id")
    }
}

impl std::error::Error for NotAnEvent {}

/// The fields of a JSON object in the order they came, each as its text, a name twice included.
/// A name is read as its raw text and then decoded, so that a name that is no text, such as one
/// with a lone surrogate escape, leaves the other names readable: `None` stands for it.
struct Fields(Vec<(Option<String>, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;

        impl<'de> Visitor<'de> for Object {
            type Value = Fields;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
                let mut fields = Vec::new();
                while let Some((name, text)) = map.next_entry::<Box<RawValue>, Box<RawValue>>()? {
                    fields.push((serde_json::from_str(name.get()).ok(), text));
                }
                Ok(Fields(fields))
            }
        }

        deserializer.deserialize_map(Object)
    }
}

impl Fields {
    /// The fields of a text, or [`NotAnEvent`] where it is no JSON object.
    fn of(text: &RawValue) -> Result<Self, NotAnEvent> {
        serde_json::from_str(text.get()).map_err(|_| NotAnEvent)
    }

    /// The text of the first field of this name.
    fn get(&self, name: &str) -> Option<&RawValue> {
        self.0
            .iter()
            .find(|(field, _)| field.as_deref() == Some(name))
            .map(|(_, text)| &**text)
    }

    /// The field of this name read as `T`, where it is there and reads.
    fn read<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_str(self.get(name)?.get()).ok()
    }
}

/// The names of the envelope that this build reads.
const KNOWN: [&str; 12] = [
    "id", "at", "node", "source", "run", "agent", "session", "turn", "actor", "kind", "version",
    "data",
];

/// What the text of an event states of its envelope: its id, and each other part of the envelope
/// where the text gives it.
///
/// A part is given where the object holds a field of its name and the value of that field reads as
/// the type of the part. A field named twice is read from its first, as the id is, under which a
/// store files the event. A part that is missing, `null`, or of another form is `None`, and the
/// other parts are read all the same: a source of another grammar, such as `"API"`, a time that is
/// no time of Hive, an id that is no id of its type, a kind outside the grammar of a stored name,
/// and a version that is no whole number from 1 that a version holds. A store that orders the texts
/// under one id by the stated version, the source and the stated time places a text that lacks one
/// of them by its own rule for a part that is absent.
///
/// It holds no rule of the event. Each id of the tree is read on its own, so a text that states a
/// session without its run, which is kept unread, still states the session. For a text that is
/// read in full, it is the envelope of the event that is read, part for part, with one difference:
/// the version is the one that the text was written in, which is older than the version of the
/// event where the kind's upcast brought it up. An unread event says what is stated of it
/// ([`Unread::stated`]), read here and nowhere else.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Stated {
    /// The event's id, as its writer gave it: a UUID, which every event states.
    pub id: Uuid,
    /// When it happened, from the source's clock.
    pub at: Option<Timestamp>,
    /// The node where it happened.
    pub node: Option<NodeId>,
    /// How Hive learned of it: a named source, or a name of the same grammar that this build does
    /// not know ([`Source::Other`]).
    pub source: Option<Source>,
    /// The run it belongs to.
    pub run: Option<RunId>,
    /// The agent it belongs to.
    pub agent: Option<AgentId>,
    /// The session it belongs to.
    pub session: Option<SessionId>,
    /// The turn it belongs to.
    pub turn: Option<TurnId>,
    /// The stored name of its kind, known to this build or not.
    pub kind: Option<KindName>,
    /// The version of its kind that the text was written in: the version that the event was stored
    /// in.
    pub version: Option<Version>,
}

impl Stated {
    /// What a text states of its envelope. It refuses a text exactly where
    /// [`ReadEvent::from_text`] does, as [`NotAnEvent`]: one that is no JSON object, or that has
    /// no UUID as its `id`.
    pub fn of(text: &RawValue) -> Result<Self, NotAnEvent> {
        Self::from_fields(&Fields::of(text)?)
    }

    /// What the fields of a text state, each part read where it is there and as its type.
    fn from_fields(fields: &Fields) -> Result<Self, NotAnEvent> {
        // A name that is no text keeps the event unread, so the id is looked for among the names
        // that are.
        let id = fields
            .read::<String>("id")
            .and_then(|id| Uuid::try_parse(&id).ok())
            .ok_or(NotAnEvent)?;
        Ok(Self {
            id,
            at: fields.read("at"),
            node: fields.read("node"),
            source: fields.read("source"),
            run: fields.read("run"),
            agent: fields.read("agent"),
            session: fields.read("session"),
            turn: fields.read("turn"),
            kind: fields.read("kind"),
            version: fields.read("version"),
        })
    }
}

impl ReadEvent {
    /// Reads the text of an event: in full where this build can, and otherwise kept whole.
    pub fn from_text(text: Box<RawValue>) -> Result<Self, NotAnEvent> {
        Self::from_text_stated(text).map(|(event, _)| event)
    }

    /// Reads the text of an event as [`ReadEvent::from_text`] does, and gives what the text states
    /// of its envelope beside it, as [`Stated::of`] does, from one pass over the text. For an event
    /// that is read in full, the stated version is the one that the text was written in, and the
    /// event is of the version that this build writes.
    pub fn from_text_stated(text: Box<RawValue>) -> Result<(Self, Stated), NotAnEvent> {
        let fields = Fields::of(&text)?;
        let stated = Stated::from_fields(&fields)?;
        let event = match read(&fields, &stated) {
            Ok(event) => Self::Read(Box::new(event)),
            Err(error) => Self::Unread(Unread {
                text,
                stated: Box::new(stated.clone()),
                error,
            }),
        };
        Ok((event, stated))
    }
}

/// Reads a value of `T` from its text where everything that the text says is in what this build
/// writes for the value again, and otherwise says where it is not.
///
/// This is how the parts of an event that serde's derive reads are read: the data and the actor.
/// A derive reads more than any writer writes: an object from a list by position, and the tag of
/// a variant from a number, as the variant at that place in the build that reads it. Such a text
/// would be read and written back as another text. So the text and the value written again are
/// held against each other. The text may order the names of an object its own way. It may leave
/// out a name only where the type's reader fills its value in, as for an optional value, and the
/// value that this build then writes for the name is empty: a null, or an empty list or object. A
/// name whose value the type's reader does not fill in is missing, and the text is not read. The
/// text may also write a null, an empty list or an empty object for a name that this build leaves
/// out. Everything else comes back as the same kind of value with the same content: an object with
/// each of its names once, a list of the same length in the same order, the same text and the same
/// number. An event that this build wrote comes back byte for byte, so the bytes are compared
/// first, and the two values are walked only where they differ.
pub(super) fn read_as_written<T: Serialize + serde::de::DeserializeOwned>(
    text: &str,
) -> Result<T, String> {
    let value: T = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let written = serde_json::to_string(&value).map_err(|error| error.to_string())?;
    if written == text {
        return Ok(value);
    }
    let said = |text: &str| serde_json::from_str::<Said>(text).map_err(|error| error.to_string());
    match said(text)?.differs_from(&said(&written)?) {
        None => Ok(value),
        Some(at) => Err(format!(
            "this build writes it back otherwise, at {}",
            if at.is_empty() { "the top" } else { &at }
        )),
    }
}

/// A value of JSON as a text says it: the names of an object in their order, a name written twice
/// included.
#[derive(Debug, PartialEq)]
enum Said {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    Text(String),
    List(Vec<Said>),
    Object(Vec<(String, Said)>),
}

impl Said {
    /// Where a value that a text says differs from the value that this build writes in its place,
    /// as a path of names and places from the top, or `None` where it says nothing that the
    /// written value does not hold.
    fn differs_from(&self, written: &Self) -> Option<String> {
        let at = |step: &dyn fmt::Display, rest: String| Some(format!("/{step}{rest}"));
        match (self, written) {
            (Self::Object(said), Self::Object(written)) => {
                for (place, (name, value)) in said.iter().enumerate() {
                    if said[..place].iter().any(|(earlier, _)| earlier == name) {
                        return at(name, String::new());
                    }
                    match written.iter().find(|(again, _)| again == name) {
                        Some((_, again)) => {
                            if let Some(rest) = value.differs_from(again) {
                                return at(name, rest);
                            }
                        }
                        None if value.is_empty() => {}
                        None => return at(name, String::new()),
                    }
                }
                written
                    .iter()
                    .filter(|(name, _)| !said.iter().any(|(again, _)| again == name))
                    .find(|(_, value)| !value.is_empty())
                    .and_then(|(name, _)| at(name, String::new()))
            }
            (Self::List(said), Self::List(written)) if said.len() == written.len() => said
                .iter()
                .zip(written)
                .enumerate()
                .find_map(|(place, (value, again))| {
                    value.differs_from(again).and_then(|rest| at(&place, rest))
                }),
            (said, written) if said == written => None,
            _ => Some(String::new()),
        }
    }

    /// Whether the value may stand for a name that the other side leaves out: a null, or an empty
    /// list or object. Where the text leaves the name out, the type's reader has already decided
    /// whether it fills the value in.
    fn is_empty(&self) -> bool {
        match self {
            Self::Null => true,
            Self::List(values) => values.is_empty(),
            Self::Object(names) => names.is_empty(),
            _ => false,
        }
    }
}

impl<'de> Deserialize<'de> for Said {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Value;

        impl<'de> Visitor<'de> for Value {
            type Value = Said;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a value of JSON")
            }

            fn visit_unit<E>(self) -> Result<Said, E> {
                Ok(Said::Null)
            }

            fn visit_bool<E>(self, value: bool) -> Result<Said, E> {
                Ok(Said::Bool(value))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Said, E> {
                Ok(Said::Number(value.into()))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Said, E> {
                Ok(Said::Number(value.into()))
            }

            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Said, E> {
                serde_json::Number::from_f64(value)
                    .map(Said::Number)
                    .ok_or_else(|| E::custom("a number that is no finite number"))
            }

            fn visit_str<E>(self, value: &str) -> Result<Said, E> {
                Ok(Said::Text(value.to_owned()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Said, A::Error> {
                let mut values = Vec::new();
                while let Some(value) = list.next_element()? {
                    values.push(value);
                }
                Ok(Said::List(values))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Said, A::Error> {
                let mut names = Vec::new();
                while let Some(entry) = map.next_entry::<String, Said>()? {
                    names.push(entry);
                }
                Ok(Said::Object(names))
            }
        }

        deserializer.deserialize_any(Value)
    }
}

/// The field of this name read as `T`, or the reader's word on it.
fn field<T: serde::de::DeserializeOwned>(fields: &Fields, name: &str) -> Result<T, EventError> {
    let text = fields.get(name).map_or("null", RawValue::get);
    serde_json::from_str(text).map_err(|error| EventError::Envelope(format!("{name}: {error}")))
}

/// Reads an event in full, or says what this build cannot read of it. The data is read in the
/// version that the text states.
fn read(fields: &Fields, stated: &Stated) -> Result<Event, EventError> {
    let mut seen = Vec::new();
    let mut extra = Vec::new();
    for (name, text) in &fields.0 {
        let name = name
            .as_ref()
            .ok_or_else(|| EventError::Envelope("a name is no text".to_owned()))?;
        if seen.contains(&name.as_str()) {
            return Err(EventError::Envelope(format!("{name}: written twice")));
        }
        seen.push(name.as_str());
        if !KNOWN.contains(&name.as_str()) {
            extra.push((name.clone(), text.clone()));
        }
    }
    let (id, at, node) = (
        field(fields, "id")?,
        field(fields, "at")?,
        field(fields, "node")?,
    );
    let source: Source = field(fields, "source")?;
    let run: Option<RunId> = field(fields, "run")?;
    let agent: Option<AgentId> = field(fields, "agent")?;
    let session: Option<SessionId> = field(fields, "session")?;
    let turn: Option<TurnId> = field(fields, "turn")?;
    let actor: Option<Actor> =
        read_as_written(fields.get("actor").map_or("null", RawValue::get))
            .map_err(|reason| EventError::Envelope(format!("actor: {reason}")))?;
    super::depth_of([
        run.is_some(),
        agent.is_some(),
        session.is_some(),
        turn.is_some(),
    ])?;
    let kind = fields
        .get("kind")
        .and_then(|kind| serde_json::from_str::<String>(kind.get()).ok())
        .ok_or_else(|| EventError::Envelope("kind: missing or not a text".to_owned()))?;
    let kind = KindName::try_from(kind)?;
    let current = Data::current(kind.as_str()).ok_or(EventError::UnknownKind)?;
    let version = stated.version.ok_or(EventError::NotVersion)?;
    if version > current {
        return Err(EventError::LaterVersion);
    }
    let data = fields
        .get("data")
        .ok_or_else(|| EventError::Envelope("data: missing".to_owned()))?;
    let event = EventFields {
        id,
        at,
        node,
        source,
        run,
        agent,
        session,
        turn,
        actor,
        data: Data::read(kind.as_str(), version, data)?,
    };
    event.rules()?;
    Ok(Event(event, Extra(extra)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value whose second and last names this build leaves out where they hold nothing, as no
    /// kind does yet.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Sparse {
        a: Vec<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        b: Option<u32>,
        c: Option<Inner>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        d: Vec<u32>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
    enum Inner {
        One { n: u32 },
        Two,
    }

    fn sparse(text: &str) -> Result<Sparse, String> {
        read_as_written(text)
    }

    #[test]
    fn a_text_is_read_where_this_build_writes_what_it_says_again() {
        let one = Sparse {
            a: vec![1, 2],
            b: None,
            c: Some(Inner::One { n: 7 }),
            d: Vec::new(),
        };
        for text in [
            r#"{"a":[1,2],"c":{"kind":"one","n":7}}"#,
            r#"{"a":[1,2],"c":{"kind":"one","n":7},"d":[]}"#,
            r#"{"c":{"n":7,"kind":"one"},"a":[1,2]}"#,
            r#"{"a":[1,2],"b":null,"c":{"kind":"one","n":7}}"#,
            r#"{ "a" : [ 1 , 2 ] , "c" : { "kind" : "one" , "n" : 7 } }"#,
            r#"{"a":[1,2],"c":{"kind":"one","n":7}}"#,
        ] {
            assert_eq!(sparse(text).unwrap(), one, "{text}");
        }
        let empty = Sparse {
            a: Vec::new(),
            b: Some(3),
            c: None,
            d: Vec::new(),
        };
        assert_eq!(sparse(r#"{"a":[],"b":3,"c":null}"#).unwrap(), empty);
        assert_eq!(sparse(r#"{"a":[],"b":3}"#).unwrap(), empty);
        assert_eq!(
            sparse(r#"{"a":[],"c":{"kind":"two"}}"#).unwrap().c,
            Some(Inner::Two)
        );
    }

    #[test]
    fn a_text_that_says_more_than_this_build_writes_again_is_not_read() {
        for (text, at) in [
            (r#"[[1,2],null,null]"#, "the top"),
            (r#"{"a":[1,2],"c":["one",7]}"#, "/c"),
        ] {
            let error = sparse(text).unwrap_err();
            let expected = format!("this build writes it back otherwise, at {at}");
            assert_eq!(error, expected, "{text}");
        }
        let derive = sparse(r#"{"a":[1,2],"a":[1,2]}"#).unwrap_err();
        assert!(derive.contains("duplicate field"), "{derive}");
    }

    #[test]
    fn values_differ_by_kind_length_order_text_and_number() {
        let said = |text: &str| serde_json::from_str::<Said>(text).unwrap();
        let differs = |text: &str, written: &str| said(text).differs_from(&said(written));
        assert_eq!(
            differs(r#"{"b":1,"a":[true]}"#, r#"{"a":[true],"b":1}"#),
            None
        );
        assert_eq!(differs(r#"{"a":null}"#, "{}"), None);
        assert_eq!(differs(r#"{"a":[],"b":{}}"#, "{}"), None);
        assert_eq!(differs("{}", r#"{"a":null,"b":[],"c":{}}"#), None);
        assert_eq!(differs("-1", "-1"), None);
        for (text, written, at) in [
            ("{}", r#"{"a":0}"#, "/a"),
            ("{}", r#"{"a":[0]}"#, "/a"),
            (r#"{"a":1}"#, "{}", "/a"),
            (r#"{"a":1,"a":1}"#, r#"{"a":1}"#, "/a"),
            ("[1,2]", "[2,1]", "/0"),
            ("[1]", "[1,2]", ""),
            ("[1]", r#"{"0":1}"#, ""),
            (r#""1""#, "1", ""),
            ("1.0", "1", ""),
            (r#""a""#, r#""b""#, ""),
            ("true", "false", ""),
            ("null", "false", ""),
            (r#"{"a":[{"b":"x"}]}"#, r#"{"a":[{"b":"y"}]}"#, "/a/0/b"),
        ] {
            let found = differs(text, written);
            assert_eq!(found.as_deref(), Some(at), "{text} {written}");
        }
    }
}
