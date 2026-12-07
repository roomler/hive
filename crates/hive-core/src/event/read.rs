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

use core::fmt;
use core::str::FromStr;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::RawValue;
use uuid::Uuid;

use super::{Data, Event, EventError, EventFields, Extra, KindName, Source, Version};
use crate::id::{AgentId, RunId, SessionId, TurnId};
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
            Self::Unread(unread) => unread.id,
        }
    }
}

/// An event that this build cannot read in full, kept whole: the text of the event as it came,
/// which is written back unchanged, and what of it could be read.
///
/// Reading makes one where the envelope holds a field this build cannot read (an unknown source
/// name of another grammar, an actor of a kind this build does not know, a version past what a
/// version holds, a name that is no text), where the kind or its version is one this build does not know, where the data
/// does not fit its kind (an unknown field, a key written twice, a wrong type, a rule of a leaf),
/// and where the envelope breaks a rule of its kind (its depth, its actor). Each says why, in
/// memory only.
#[derive(Clone, Debug)]
pub struct Unread {
    text: Box<RawValue>,
    id: Uuid,
    at: Option<Timestamp>,
    node: Option<crate::id::NodeId>,
    kind: Option<KindName>,
    version: Option<Version>,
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
        self.id
    }

    /// When it happened, where that could be read.
    pub fn at(&self) -> Option<Timestamp> {
        self.at
    }

    /// The node where it happened, where that could be read.
    pub fn node(&self) -> Option<crate::id::NodeId> {
        self.node
    }

    /// The stored name of its kind, where that could be read.
    pub fn kind(&self) -> Option<&KindName> {
        self.kind.as_ref()
    }

    /// The version of its kind, where that could be read.
    pub fn version(&self) -> Option<Version> {
        self.version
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

impl ReadEvent {
    /// Reads the text of an event: in full where this build can, and otherwise kept whole.
    pub fn from_text(text: Box<RawValue>) -> Result<Self, NotAnEvent> {
        // A name that is no text keeps the event unread, so the id is looked for among the names
        // that are.
        let fields: Fields = serde_json::from_str(text.get()).map_err(|_| NotAnEvent)?;
        let id = fields
            .read::<String>("id")
            .and_then(|id| Uuid::try_parse(&id).ok())
            .ok_or(NotAnEvent)?;
        match read(&fields) {
            Ok(event) => Ok(Self::Read(Box::new(event))),
            Err(error) => Ok(Self::Unread(Unread {
                id,
                at: fields.read("at"),
                node: fields.read("node"),
                kind: fields.read("kind"),
                version: fields.read("version"),
                text,
                error,
            })),
        }
    }
}

/// The field of this name read as `T`, or the reader's word on it.
fn field<T: serde::de::DeserializeOwned>(fields: &Fields, name: &str) -> Result<T, EventError> {
    let text = fields.get(name).map_or("null", RawValue::get);
    serde_json::from_str(text).map_err(|error| EventError::Envelope(format!("{name}: {error}")))
}

/// Reads an event in full, or says what this build cannot read of it.
fn read(fields: &Fields) -> Result<Event, EventError> {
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
    let actor = field(fields, "actor")?;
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
    let version: Version = fields
        .get("version")
        .and_then(|version| serde_json::from_str(version.get()).ok())
        .ok_or(EventError::NotVersion)?;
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
