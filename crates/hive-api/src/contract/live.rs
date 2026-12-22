//! Events as the API gives them: one item for a list and for the stream, and the frames of the live
//! stream.
//!
//! `GET /v1/events` gives a page of the log in its order, from the beginning or after a cursor.
//! `GET /v1/events/live` is the one live stream: the frames of `text/event-stream`, each event of
//! the log after the cursor that the client named, in the order of the log, and then every event
//! as it comes. `GET /v1/events/{event}` gives one event by its id.
//!
//! # The promise
//!
//! A store holds one event per id, and a later text under the same id can take its place, at a new
//! position of the log, as when two sources report one occurrence (block B04). Within one read from
//! a cursor, a page or the backlog of a stream, each id comes at most once, at its last change, in
//! the order of the log. Across a reconnect after the cursor of the last item taken, nothing is
//! missed, and nothing is given again but an event that was replaced since: such an item says
//! `again`, since its id held an earlier place at or before the cursor that the read started
//! after. A client keeps events by id, and an item takes the place of the one of the same id that
//! it took before. A narrowed read gives the events of the log that its narrowing admits, with the
//! same promise, and after a cursor it also names each id whose event has left the narrowing, so
//! that a client drops it (a `left`, under "A narrowed read"). A cursor that the server does not
//! know gets a `reset` frame, or `410 cursor_unknown` on the list, and never a silent gap.
//!
//! # The shapes of an item
//!
//! An event that the server's build reads in full travels as that build writes it, with the
//! version that its text stated beside it: the version that it was stored in. The build writes an
//! event in the lowest version of its kind that holds it, which is the current version for a kind
//! that writes no older one, and brings an event that was stored in an older version than that up
//! by the kind's upcast. The event fits the branch of `oneOf` of
//! `crates/hive-core/schema/event.schema.json` for its kind and its version, and that branch names
//! the schema of its data under `$defs`: by the stored name of the kind for its latest version, and
//! by the stored name with `.v` and the number for an older version that the build still writes,
//! as `docs/concepts/event.md` says under the stored form. A client needs the schema of one build
//! only. An event that the build keeps unread, of a later version, of a kind that it does not know,
//! or one that it cannot read in full, travels as the text that came, byte for byte, with what the
//! text states of its envelope. Both are made by [`EventItem::of`] from the cursor, the text and the
//! flag `again`, through the one reading of `hive-core` ([`ReadEvent::from_text_stated`]), so that
//! both servers make an item alike. An item of the state `left` carries no event: it names the id
//! of an event that has left a narrowed read, and is made by [`EventItem::left`].
//!
//! # The stream
//!
//! A client reads the stream with `fetch`: it sets `Authorization: Bearer <token>` and, on a
//! reconnect, [`LAST_EVENT_ID`] with the `id` of the last frame that it took, and it waits
//! [`RETRY_MS`] before it connects again. No frame and no header leans on a cookie or on what a
//! browser's `EventSource` does by itself. The frames on one connection, in this order:
//!
//! ```text
//! retry: 2000
//!
//! id: <cursor>
//! event: event
//! data: {"state":"read","cursor":"<cursor>","again":false,"event":{...},"stored_version":1}
//!
//! id: <cursor>
//! event: event
//! data: {"state":"left","cursor":"<cursor>","again":true,"id":"<uuid>"}
//!
//! id: <cursor>
//! event: caught_up
//! data: {"cursor":"<cursor>","narrowed":null}
//!
//! : alive
//! ```
//!
//! First one `retry`, then the backlog after the cursor, or a `reset` in its place where the cursor
//! is unknown, then one `caught_up`, and then each event as it comes. A comment follows every
//! silence of [`ALIVE_AFTER_MS`]. Every frame that moves the position of the stream carries the
//! cursor of that position as its `id`: an `event`, a `reset` and a `caught_up`. A client
//! reconnects with the `id` of the last frame that it took, whatever its kind, so that a stream
//! whose backlog after a `reset` or a `caught_up` was empty does not start again from an older
//! cursor. Each `data` is one line of JSON. The answer is `200` with the
//! content type [`CONTENT_TYPE`] and the headers of every answer of the API. The server reads the
//! log at the pace of the client and keeps no queue for it: a client that takes no frame for
//! [`CUT_OFF_MS`] is cut off, and its cursor still holds. A server serves at most [`STREAMS_MOST`]
//! streams at once, and one more is `503 busy`.
//!
//! The times are constants of the contract. No code of the contract reads a clock or waits: a
//! server measures them on its own clock.
//!
//! # A narrowed read
//!
//! A list or a stream narrowed to projects admits an event by the project of its run and by the
//! project tree as they stand at that event, and by nothing that came later
//! ([`Narrowing::admits`]). So an event is admitted or left out alike whenever it is read: by a
//! page now, by the backlog of a stream tomorrow, or live as it comes. A project can move under
//! another parent, since the tree is kept in files and not in the log: an event before the move is
//! admitted by the parent of then, and one after it by the new parent. A `caught_up` names in
//! `narrowed` the set of the request expanded by the tree as it stands at its cursor, as a page
//! names its own.
//!
//! An event can leave a narrowed read. A later text under its id can take its place and not be
//! admitted itself: it states another run, agent, session or kind, which breaks the rule that two
//! events with one id say the same and which a store still decides by its one order, or it stands
//! at a position where the project tree has moved. So a narrowed read after a cursor gives an item
//! of the state `left` ([`EventItem::Left`]) for each id whose last change lies after the cursor,
//! whose event the narrowing does not admit now, and that held, at a position at or before that
//! cursor, an event that the narrowing admitted, judged as [`Narrowing::admits`] judges: by what
//! that earlier text stated, and by the project of its run and the tree as they stood at that
//! earlier position.
//!
//! - The `left` stands at the position of the id's last change: that is its cursor, and the `id`
//!   of its frame on the stream, where it travels in an `event` frame like every item. It names
//!   the id of the event and nothing else of it, since the narrowing does not admit that event.
//!   It counts against `limit` as an event does, and its `again` is always true.
//! - A client drops what it keeps of that id. A `left` for an id that the client does not keep
//!   says nothing and is passed over.
//! - A read from the beginning gives no `left`, and a read that is not narrowed never gives one.
//!   Within one read each id comes at most once, as an event or as a `left`, at its last change.
//! - A server gives a `left` wherever this rule asks for one. It may give one more only for an id
//!   that comes again in that read and whose event the narrowing does not admit now: the safe
//!   side, for a server whose store cannot say what the earlier event stated. It never gives a
//!   `left` for an id whose event the narrowing admits now.
//!
//! So a follower of a narrowed read, which takes every item in place of what it keeps of its id
//! and drops the id of every `left`, ends with what a new reader of the same narrowing gets,
//! wherever the pages were cut and at whichever cursor it connected again.

use std::collections::BTreeSet;

use core::fmt;
use core::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::json;
use serde_json::value::RawValue;

use hive_core::actor::Actor;
use hive_core::event::{
    EventId, KindName, NotAnEvent, ReadEvent, Source, Stated, Unread, Version, Why,
};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId, TurnId};
use hive_core::spine::Project;
use hive_core::time::Timestamp;

use super::cursor::{AnyUuid, Cursor, Malformed};
use super::error::ErrorCode;
use super::query::{BadParameter, EventsQuery, KindFilter, LiveQuery, ProjectSet};
use super::routes::SchemaFn;

/// The content type of the stream. A client compares a `Content-Type` with it by type and
/// subtype, in any case, and passes its parameters over, such as `; charset=utf-8`.
pub const CONTENT_TYPE: &str = "text/event-stream";

/// What one byte of the stream is to its lines, as [`LineEnds`] says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineStep {
    /// A byte of a line.
    Byte,
    /// The end of a line: a line feed, or a carriage return, which ends its line at once.
    End,
    /// The line feed of a carriage return that ended its line already: no line ends here.
    Passed,
}

/// The one splitter of the lines of the stream, as `text/event-stream` splits them: a line ends
/// at a line feed, at a carriage return with a line feed, and at a carriage return alone. Fed the
/// bytes one by one, it says of each what it is to the lines ([`LineStep`]), and needs no byte
/// after a carriage return to end its line. [`Frame::read`] splits by it, and so does every reader
/// of frames of the test kit, so that a stream whose lines end in any of the three ways reads
/// alike.
#[derive(Clone, Copy, Default, Debug)]
pub struct LineEnds {
    after_return: bool,
}

impl LineEnds {
    /// What `byte`, the next byte of the stream, is to its lines.
    pub fn step(&mut self, byte: u8) -> LineStep {
        let after_return = core::mem::replace(&mut self.after_return, byte == b'\r');
        match byte {
            b'\r' => LineStep::End,
            b'\n' if after_return => LineStep::Passed,
            b'\n' => LineStep::End,
            _ => LineStep::Byte,
        }
    }
}

/// The lines of `text`, split by [`LineEnds`]. A text that ends with a line end has no empty line
/// after it.
pub fn lines(text: &str) -> Vec<&str> {
    let mut ends = LineEnds::default();
    let mut lines = Vec::new();
    let mut start = 0;
    for (at, byte) in text.bytes().enumerate() {
        match ends.step(byte) {
            LineStep::End => {
                lines.push(&text[start..at]);
                start = at + 1;
            }
            LineStep::Passed => start = at + 1,
            LineStep::Byte => {}
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// The header in which a client names the cursor of the last item that it took, on a reconnect.
pub const LAST_EVENT_ID: &str = "Last-Event-ID";

/// How long a client waits before it connects again, in milliseconds: the `retry` of the first
/// frame.
pub const RETRY_MS: u64 = 2_000;

/// The longest silence of a stream, in milliseconds. A comment follows it, so that the connection
/// is seen to live.
pub const ALIVE_AFTER_MS: u64 = 15_000;

/// How long the server waits for a client to take a frame, in milliseconds. A client that takes
/// none for that long is cut off, and its cursor still holds.
pub const CUT_OFF_MS: u64 = 30_000;

// A client waits less than a silence lasts before it connects again, and a silence ends before a
// client is cut off.
const _: () = assert!(
    RETRY_MS < ALIVE_AFTER_MS && ALIVE_AFTER_MS < CUT_OFF_MS,
    "a retry comes before a comment, and a comment before the cut off"
);

/// The most streams that a server serves at once. One more is `503 busy`.
pub const STREAMS_MOST: usize = 16;

/// The longest reason of an unread event, in characters.
pub const REASON_MOST: usize = 1024;

/// The text of an event that the server read in full, as its build writes it: the envelope and
/// the data in the lowest version of its kind that holds it. Its schema in the document is the
/// envelope of an event, `#/components/schemas/Event`, and the data of each kind in each version
/// is described by `crates/hive-core/schema/event.schema.json`, through the branch of `oneOf` for
/// the kind and the version.
///
/// Serialised as the event itself. A client in Rust reads it with [`EventText::read`], through the
/// one reading of `hive-core`, and never through serde.
#[derive(Clone, Debug)]
pub struct EventText(Box<RawValue>);

impl EventText {
    /// The text, as it travels.
    pub fn as_str(&self) -> &str {
        self.0.get()
    }

    /// The event, read by this build from its text. A client of an older build may keep unread
    /// what the server read.
    pub fn read(&self) -> Result<ReadEvent, NotAnEvent> {
        ReadEvent::from_text(self.0.clone())
    }
}

impl PartialEq for EventText {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for EventText {}

impl Serialize for EventText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for EventText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Box::<RawValue>::deserialize(deserializer).map(Self)
    }
}

impl JsonSchema for EventText {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Event".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        envelope(generator)
    }
}

/// The envelope of an event, as the schema of [`EventText`]: the fields of every event, as the
/// exported schema of `hive-core` writes them, with the data as an object. It admits a field that
/// a later build adds, as a reader of `hive-core` keeps one. A test holds it to the envelope of the
/// exported schema, name by name and rule by rule.
pub fn envelope(generator: &mut SchemaGenerator) -> Schema {
    let or_null = |schema: Schema| json!({ "anyOf": [schema, { "type": "null" }] });
    json_schema!({
        "type": "object",
        "description": "An event as the server's build writes it, in the lowest version of its kind that holds it, which is the current version for a kind that writes no older one. The event fits the branch of oneOf in crates/hive-core/schema/event.schema.json for its kind and its version, which names the schema of its data under $defs: by the stored name of the kind for its latest version, and by the stored name with .v and the number for an older version that the build still writes.",
        "properties": {
            "id": generator.subschema_for::<EventId>(),
            "at": generator.subschema_for::<Timestamp>(),
            "node": generator.subschema_for::<NodeId>(),
            "source": generator.subschema_for::<Source>(),
            "run": or_null(generator.subschema_for::<RunId>()),
            "agent": or_null(generator.subschema_for::<AgentId>()),
            "session": or_null(generator.subschema_for::<SessionId>()),
            "turn": or_null(generator.subschema_for::<TurnId>()),
            "actor": or_null(generator.subschema_for::<Actor>()),
            "kind": generator.subschema_for::<KindName>(),
            "version": generator.subschema_for::<Version>(),
            "data": { "type": "object" },
        },
        "required": ["id", "at", "node", "source", "kind", "version", "data"],
    })
}

/// Which part of an event the server's build cannot read. Serialised as its name. A part that a
/// later revision names is read as `other`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnreadPart {
    /// A field of the envelope: missing, written twice, of a form the build does not read, or ids
    /// of the tree with a gap.
    Envelope,
    /// The kind: a name outside the grammar, or a kind that the build does not know.
    Kind,
    /// The version: no whole number from 1, later than the build writes, or older with no way up.
    Version,
    /// The data, which does not read as its kind and version.
    Data,
    /// A rule of the kind, such as its depth or its actor.
    Rule,
    /// A part that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

impl From<Why> for UnreadPart {
    fn from(why: Why) -> Self {
        match why {
            Why::Envelope => Self::Envelope,
            Why::Kind => Self::Kind,
            Why::Version => Self::Version,
            Why::Data => Self::Data,
            Why::Rule => Self::Rule,
        }
    }
}

/// An event that the server's build keeps as the text that came: what the text states of its
/// envelope, as the one reading of `hive-core` reads it, why it is unread, and the whole text as a
/// string of JSON, so that it travels byte for byte.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct UnreadEvent {
    /// Its id, as its writer gave it: a UUID of any version, which every event states.
    pub id: AnyUuid,
    /// When it happened, where the text states it.
    pub at: Option<Timestamp>,
    /// The node where it happened, where the text states it.
    pub node: Option<NodeId>,
    /// How Hive learned of it, where the text states a source of the grammar of a source.
    pub source: Option<Source>,
    /// The run it belongs to, where the text states it.
    pub run: Option<RunId>,
    /// The agent it belongs to, where the text states it.
    pub agent: Option<AgentId>,
    /// The session it belongs to, where the text states it.
    pub session: Option<SessionId>,
    /// The turn it belongs to, where the text states it.
    pub turn: Option<TurnId>,
    /// The stored name of its kind, where the text states one of the grammar.
    pub kind: Option<KindName>,
    /// The version of its kind that the text was written in, where the text states it.
    pub version: Option<Version>,
    /// Which part the build cannot read.
    pub why: UnreadPart,
    /// The reader's word on it, for a person, at most [`REASON_MOST`] characters.
    pub reason: String,
    /// The whole event as it came, byte for byte.
    pub text: String,
}

/// The unread event of an event that the build keeps unread, from what its text states.
fn unread_event(unread: &Unread) -> UnreadEvent {
    let stated = unread.stated();
    UnreadEvent {
        id: AnyUuid(stated.id),
        at: stated.at,
        node: stated.node,
        source: stated.source.clone(),
        run: stated.run,
        agent: stated.agent,
        session: stated.session,
        turn: stated.turn,
        kind: stated.kind.clone(),
        version: stated.version,
        why: unread.why().into(),
        reason: unread
            .error()
            .to_string()
            .chars()
            .take(REASON_MOST)
            .collect(),
        text: unread.text().to_owned(),
    }
}

/// The text of the doc comment of [`EventItem`], which its schema in the document carries too.
macro_rules! item_doc {
    () => {
        "One event of the log, as a list gives it and as the stream frames it, with its cursor and the flag again. The state says its shape: read, an event that the server's build read, in the lowest version of its kind that holds it, with the version it was stored in; unread, an event kept as the text that came, byte for byte, with what the text states; left, the id of an event that a narrowed read admitted at or before the cursor that the read started after and does not admit now, which a client drops; or other, a state of a later revision, of which a client reads the cursor and the flag. Within one read from a cursor each id comes at most once, at its last change. again is true where the id held an earlier place at or before the cursor that the read started after, since a later text under the same id took its place, and always on a left. A client keeps events by id, an item takes the place of the one of the same id that it took before, and a left drops it."
    };
}

#[doc = item_doc!()]
///
/// Serialised with its state: `{"state":"read","cursor":"...","again":false,"event":{...},
/// "stored_version":1}`, `{"state":"unread","cursor":"...","again":false,"unread":{...}}` or
/// `{"state":"left","cursor":"...","again":true,"id":"<uuid>"}`. A state that a later revision adds
/// is read as [`EventItem::Other`], with its cursor and its flag.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EventItem {
    /// An event that the server's build read in full.
    Read {
        /// Its position in the log.
        cursor: Cursor,
        /// Whether its id held an earlier place at or before the cursor that the read started
        /// after.
        again: bool,
        /// The event, as the server's build writes it: in the lowest version of its kind that holds
        /// it, brought up by the kind's upcast where it was stored in an older one.
        event: EventText,
        /// The version of its kind that its text stated: the version it was stored in, older than
        /// the event's `version` where the upcast brought it up, and equal to it otherwise.
        stored_version: Version,
    },
    /// An event that the server's build keeps as the text that came.
    Unread {
        /// Its position in the log.
        cursor: Cursor,
        /// Whether its id held an earlier place at or before the cursor that the read started
        /// after.
        again: bool,
        /// What its text states, why it is unread, and the text.
        unread: Box<UnreadEvent>,
    },
    /// The id of an event that a narrowed read admitted at or before the cursor that the read
    /// started after, and does not admit now: a later text under the id took its place. A client
    /// drops what it keeps of the id, and passes over one for an id that it does not keep. Its
    /// `again` is always true. A server makes it by [`EventItem::left`] only.
    Left {
        /// The position of the id's last change.
        cursor: Cursor,
        /// The id of the event, as its writer gave it.
        id: AnyUuid,
    },
    /// An item of a state that this build does not know, from a later revision. A server never
    /// writes one.
    Other {
        /// Its position in the log.
        cursor: Cursor,
        /// Whether its id held an earlier place at or before the cursor that the read started
        /// after.
        again: bool,
    },
}

impl EventItem {
    /// The item of the text of an event that a server reads from its store at `cursor`, with the
    /// flag `again` that the store gives beside it, and what the text states of its envelope, by
    /// which a server narrows ([`Narrowing::admits`]). The text is read once, by
    /// [`ReadEvent::from_text_stated`]: an event that the build reads becomes
    /// [`EventItem::Read`], written again as the build writes it, in the lowest version of its kind
    /// that holds it, with the version that its text stated, and every other event
    /// [`EventItem::Unread`], with its text as it came. A text that is no event, which a store
    /// never holds, is [`NotAnEvent`].
    pub fn of(
        cursor: Cursor,
        text: Box<RawValue>,
        again: bool,
    ) -> Result<(Self, Stated), NotAnEvent> {
        let (read, stated) = ReadEvent::from_text_stated(text)?;
        let item = match read {
            ReadEvent::Read(event) => {
                let written = serde_json::value::to_raw_value(&event)
                    .expect("an event of this build is written as JSON");
                Self::Read {
                    cursor,
                    again,
                    event: EventText(written),
                    stored_version: stated.version.unwrap_or(event.data.version()),
                }
            }
            ReadEvent::Unread(unread) => Self::Unread {
                cursor,
                again,
                unread: Box::new(unread_event(&unread)),
            },
        };
        Ok((item, stated))
    }

    /// The item that tells a follower of a narrowed read that the id `id` left it, at `cursor`,
    /// the position of the id's last change (the module doc, "A narrowed read"). Both servers make
    /// it here, so that it is alike.
    pub fn left(cursor: Cursor, id: AnyUuid) -> Self {
        Self::Left { cursor, id }
    }

    /// Its position in the log.
    pub fn cursor(&self) -> &Cursor {
        match self {
            Self::Read { cursor, .. }
            | Self::Unread { cursor, .. }
            | Self::Left { cursor, .. }
            | Self::Other { cursor, .. } => cursor,
        }
    }

    /// Whether its id held an earlier place at or before the cursor that the read started after:
    /// always so for a `left`.
    pub fn again(&self) -> bool {
        match self {
            Self::Read { again, .. } | Self::Unread { again, .. } | Self::Other { again, .. } => {
                *again
            }
            Self::Left { .. } => true,
        }
    }

    /// The id that a client keeps the item by: the id of its event, or the id that left. `None`
    /// for an item of a later state, and for an event whose text a client of this build does not
    /// read as having an id, which a server never sends.
    pub fn id(&self) -> Option<AnyUuid> {
        #[derive(Deserialize)]
        struct Id {
            id: AnyUuid,
        }
        match self {
            Self::Read { event, .. } => serde_json::from_str::<Id>(event.as_str())
                .ok()
                .map(|read| read.id),
            Self::Unread { unread, .. } => Some(unread.id),
            Self::Left { id, .. } => Some(*id),
            Self::Other { .. } => None,
        }
    }
}

impl Serialize for EventItem {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut item = serializer.serialize_map(None)?;
        let state = match self {
            Self::Read { .. } => "read",
            Self::Unread { .. } => "unread",
            Self::Left { .. } => "left",
            Self::Other { .. } => "other",
        };
        item.serialize_entry("state", state)?;
        item.serialize_entry("cursor", self.cursor())?;
        item.serialize_entry("again", &self.again())?;
        match self {
            Self::Read {
                event,
                stored_version,
                ..
            } => {
                item.serialize_entry("event", event)?;
                item.serialize_entry("stored_version", stored_version)?;
            }
            Self::Unread { unread, .. } => item.serialize_entry("unread", unread)?,
            Self::Left { id, .. } => item.serialize_entry("id", id)?,
            Self::Other { .. } => {}
        }
        item.end()
    }
}

/// The state of an item, as it is read.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Read,
    Unread,
    Left,
    #[serde(other)]
    Other,
}

/// An item as it is read, every part that a state may have, before its state decides its shape.
/// It is read from the text of the answer, which keeps the text of the event as it came.
#[derive(Deserialize)]
struct WireItem {
    state: State,
    cursor: Cursor,
    again: bool,
    event: Option<EventText>,
    stored_version: Option<Version>,
    unread: Option<Box<UnreadEvent>>,
    id: Option<AnyUuid>,
}

impl<'de> Deserialize<'de> for EventItem {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = WireItem::deserialize(deserializer)?;
        let (cursor, again) = (wire.cursor, wire.again);
        match (wire.state, wire.event, wire.stored_version, wire.unread) {
            (State::Read, Some(event), Some(stored_version), _) => Ok(Self::Read {
                cursor,
                again,
                event,
                stored_version,
            }),
            (State::Unread, _, _, Some(unread)) => Ok(Self::Unread {
                cursor,
                again,
                unread,
            }),
            (State::Left, ..) => match (again, wire.id) {
                (true, Some(id)) => Ok(Self::left(cursor, id)),
                _ => Err(D::Error::custom(
                    "an item of the state left has again true and the id that left",
                )),
            },
            (State::Other, ..) => Ok(Self::Other { cursor, again }),
            (State::Read, ..) => Err(D::Error::custom(
                "an item of the state read has an event and a stored_version",
            )),
            (State::Unread, ..) => Err(D::Error::custom(
                "an item of the state unread has its unread event",
            )),
        }
    }
}

impl JsonSchema for EventItem {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "EventItem".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let cursor = generator.subschema_for::<Cursor>();
        let flag = generator.subschema_for::<bool>();
        let state = |name: &str| json!({ "type": "string", "const": name });
        let shape = |state: serde_json::Value, more: serde_json::Value, description: &str| {
            let mut properties = json!({ "state": state, "cursor": cursor, "again": flag });
            // A left says again always: its own schema of again, in more, takes the place of
            // the flag.
            let mut required = vec![json!("state"), json!("cursor"), json!("again")];
            if let (Some(properties), Some(more)) = (properties.as_object_mut(), more.as_object()) {
                for (name, schema) in more {
                    if properties.insert(name.clone(), schema.clone()).is_none() {
                        required.push(json!(name));
                    }
                }
            }
            json!({
                "type": "object",
                "description": description,
                "properties": properties,
                "required": required,
            })
        };
        let read = shape(
            state("read"),
            json!({
                "event": generator.subschema_for::<EventText>(),
                "stored_version": generator.subschema_for::<Version>(),
            }),
            "An event that the server's build read in full, in the lowest version of its kind that holds it, with the version that its text stated, in which it was stored.",
        );
        let unread = shape(
            state("unread"),
            json!({ "unread": generator.subschema_for::<UnreadEvent>() }),
            "An event that the server's build keeps as the text that came, byte for byte.",
        );
        let left = shape(
            state("left"),
            json!({
                "again": { "type": "boolean", "const": true },
                "id": generator.subschema_for::<AnyUuid>(),
            }),
            "The id of an event that a narrowed read admitted at or before the cursor that the read started after, and does not admit now, at the position of the id's last change. A client drops what it keeps of the id, and passes over one for an id that it does not keep.",
        );
        let other = shape(
            state("other"),
            json!({}),
            "An item of a state of a later revision, of which a client reads the cursor and the flag.",
        );
        json_schema!({
            "description": item_doc!(),
            "oneOf": [read, unread, left, other],
        })
    }
}

/// `GET /v1/events`: a page of the log.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EventPage {
    /// The newest cursor of the log when the page was made. The live stream after it misses
    /// nothing that came after the page.
    pub cursor: Cursor,
    /// When the server made the page.
    pub at: Timestamp,
    /// The projects that the page covers, every subtree expanded, or `null` for all.
    pub narrowed: Option<Vec<ProjectId>>,
    /// The events, and in a narrowed read after a cursor each id that left the narrowing, in the
    /// order of the log, each id at most once, at its last change.
    pub items: Vec<EventItem>,
    /// The cursor to ask after for the next page, the cursor of the last event that the page
    /// read, or `null` where the page read to the newest event.
    pub next: Option<Cursor>,
}

/// The data of a `caught_up` frame: the stream has given every event that the log held after the
/// cursor when the client connected, and goes on with each one that comes.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CaughtUp {
    /// The newest cursor of the log at that moment, which is the `id` of the frame.
    pub cursor: Cursor,
    /// The projects that the stream covers at that cursor, every subtree expanded by the tree as
    /// it stands there, or `null` where the request named none.
    pub narrowed: Option<Vec<ProjectId>>,
}

/// Why a stream starts again from the newest event. Serialised as its name. A reason that a later
/// revision adds is read as `other`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResetReason {
    /// The cursor is of another store, or of a position that this store does not have.
    CursorUnknown,
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The data of a `reset` frame: the server does not know the client's cursor, so it cannot promise
/// that nothing is missing. The stream goes on after the newest event, whose cursor the frame
/// carries, and the client loads its views again before it trusts them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Reset {
    /// Why.
    pub reason: ResetReason,
    /// The newest cursor of the log, after which the stream goes on.
    pub cursor: Cursor,
}

/// A kind of frame of the stream that carries data, as the document lists it.
#[derive(Clone, Copy)]
pub struct FrameKind {
    /// Its `event`.
    pub event: &'static str,
    /// What its `id` is, or `None` for a frame without one.
    pub id: Option<&'static str>,
    /// The schema of its `data`.
    pub data: SchemaFn,
    /// What it says, for the document.
    pub what: &'static str,
}

const EVENT: &str = "event";
const CAUGHT_UP: &str = "caught_up";
const RESET: &str = "reset";

fn schema<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<T>()
}

/// The frames of the stream that carry data, in the order in which they first come.
pub const FRAMES: &[FrameKind] = &[
    FrameKind {
        event: EVENT,
        id: Some("the cursor of the item"),
        data: schema::<EventItem>,
        what: "One event of the log after the cursor, or the id of one that left a narrowed stream.",
    },
    FrameKind {
        event: RESET,
        id: Some("the newest cursor of the log"),
        data: schema::<Reset>,
        what: "The cursor is unknown: the stream goes on after the newest event, and the client loads its views again.",
    },
    FrameKind {
        event: CAUGHT_UP,
        id: Some("the newest cursor of the log"),
        data: schema::<CaughtUp>,
        what: "Every event that the log held when the client connected has been given.",
    },
];

/// A frame of the live stream, in the order of the module: one `retry`, the items of the backlog
/// or a `reset`, one `caught_up`, and then items as they come, with a comment after each silence.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Frame {
    /// The delay before a reconnect, [`RETRY_MS`].
    Retry,
    /// One event, with its cursor as the `id` of the frame.
    Event(EventItem),
    /// The backlog has been given, with the newest cursor as the `id` of the frame.
    CaughtUp(CaughtUp),
    /// The cursor is unknown, and the stream goes on after the newest event, whose cursor is the
    /// `id` of the frame.
    Reset(Reset),
    /// A comment that shows the connection to live.
    Alive,
}

/// A text that is no frame of the stream, with what is wrong with it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BadFrame(pub String);

impl fmt::Display for BadFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no frame of the stream: {}", self.0)
    }
}

impl std::error::Error for BadFrame {}

impl Frame {
    /// The frame as it goes on the wire, with the empty line that ends it. Each `data` is one line
    /// of JSON, since JSON as serde writes it holds no line break outside a string.
    pub fn text(&self) -> String {
        match self {
            Self::Retry => format!("retry: {RETRY_MS}\n\n"),
            Self::Event(item) => format!(
                "id: {}\nevent: {EVENT}\ndata: {}\n\n",
                item.cursor().as_str(),
                json(item)
            ),
            Self::CaughtUp(caught_up) => format!(
                "id: {}\nevent: {CAUGHT_UP}\ndata: {}\n\n",
                caught_up.cursor.as_str(),
                json(caught_up)
            ),
            Self::Reset(reset) => format!(
                "id: {}\nevent: {RESET}\ndata: {}\n\n",
                reset.cursor.as_str(),
                json(reset)
            ),
            Self::Alive => ": alive\n\n".to_owned(),
        }
    }

    /// Reads one frame, the text up to the empty line that ends it, as the rules of
    /// `text/event-stream` read it: lines end with LF, CRLF or CR ([`lines`]), a line that starts
    /// with `:` is a comment, a field is `name: value` with one space after the colon left out, and
    /// the lines of `data` join with LF. A frame of a name that this build does not know, from a
    /// later revision, is `Ok(None)`, which a client passes over. A frame whose `data` does not
    /// read as its kind, or whose `id` is not the cursor that its data names, is a [`BadFrame`].
    pub fn read(text: &str) -> Result<Option<Self>, BadFrame> {
        let bad = |why: &str| BadFrame(why.to_owned());
        let fields = Fields::of(text);
        let data = fields.data.join("\n");
        let id_is = |cursor: &Cursor| match &fields.id {
            Some(id) if id == cursor.as_str() => Ok(()),
            _ => Err(bad("its id is not the cursor of its data")),
        };
        match fields.event.as_deref() {
            None if fields.data.is_empty() => match (&fields.retry, fields.comment) {
                (Some(retry), _) if whole(retry) => Ok(Some(Self::Retry)),
                (Some(_), _) => Err(bad("its retry is no whole number")),
                (None, true) => Ok(Some(Self::Alive)),
                (None, false) => Err(bad("it is empty")),
            },
            Some(EVENT) => {
                let item: EventItem = data_of(&data)?;
                id_is(item.cursor())?;
                Ok(Some(Self::Event(item)))
            }
            Some(CAUGHT_UP) => {
                let caught_up: CaughtUp = data_of(&data)?;
                id_is(&caught_up.cursor)?;
                Ok(Some(Self::CaughtUp(caught_up)))
            }
            Some(RESET) => {
                let reset: Reset = data_of(&data)?;
                id_is(&reset.cursor)?;
                Ok(Some(Self::Reset(reset)))
            }
            _ => Ok(None),
        }
    }
}

/// Whether a text is a whole number of digits.
pub(super) fn whole(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// A value written as one line of JSON.
pub(super) fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("the data of a frame is written as JSON")
}

/// The data of a frame, read as its kind.
fn data_of<T: serde::de::DeserializeOwned>(data: &str) -> Result<T, BadFrame> {
    serde_json::from_str(data).map_err(|why| BadFrame(format!("its data does not read: {why}")))
}

/// The fields of a frame as they are read.
#[derive(Default)]
pub(super) struct Fields<'a> {
    pub(super) id: Option<String>,
    pub(super) event: Option<String>,
    pub(super) retry: Option<String>,
    pub(super) data: Vec<&'a str>,
    pub(super) comment: bool,
}

impl<'a> Fields<'a> {
    /// The fields of the text of one frame, by the rules that [`Frame::read`] names.
    pub(super) fn of(text: &'a str) -> Self {
        let mut fields = Self::default();
        for line in lines(text) {
            if line.is_empty() {
                continue;
            }
            if line.starts_with(':') {
                fields.comment = true;
                continue;
            }
            let (name, value) = line.split_once(':').unwrap_or((line, ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            match name {
                "id" => fields.id = Some(value.to_owned()),
                "event" => fields.event = Some(value.to_owned()),
                "retry" => fields.retry = Some(value.to_owned()),
                "data" => fields.data.push(value),
                _ => {}
            }
        }
        fields
    }
}

/// Where a stream starts: after the cursor of the header [`LAST_EVENT_ID`] where the request has
/// one, or else after the cursor `after` of its query, or else, with `None`, after the newest
/// event. A client that connects again sends the query it first sent, with its old `after`, and the
/// header with the cursor of the last item that it took, so the header comes first. A header that
/// is no cursor, or that is given twice, is `400 cursor_malformed`, with the name of the header as
/// the parameter.
pub fn start_after<C: Clone + FromStr<Err = Malformed>>(
    headers: &[(&str, &str)],
    after: Option<&C>,
) -> Result<Option<C>, BadParameter> {
    let mut given = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(LAST_EVENT_ID))
        .map(|(_, value)| *value);
    let refused = |message: String| BadParameter {
        error: ErrorCode::CursorMalformed,
        parameter: LAST_EVENT_ID.to_owned(),
        message,
    };
    match (given.next(), given.next()) {
        (None, _) => Ok(after.cloned()),
        (Some(_), Some(_)) => Err(refused("the header is given twice".to_owned())),
        (Some(value), None) => value
            .parse()
            .map(Some)
            .map_err(|why| refused(format!("{value:?} is no cursor: a cursor is {why}"))),
    }
}

/// What a list or a stream of events admits, as its query asks. Both servers decide by
/// [`Narrowing::admits`], event by event, with the tree as it stands at each, and judge by it the
/// earlier texts of an id as well, for the `left` of a read after a cursor ([`EventItem::left`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Narrowing {
    /// The projects as the request names them, each standing for its subtree, or `None` where the
    /// request named none.
    pub projects: Option<ProjectSet>,
    /// Whether a narrowed request gives what is listed under the installation: an event of no run,
    /// and an event whose run the server does not know yet.
    pub installation: bool,
    /// The events of one run.
    pub run: Option<RunId>,
    /// The events of one agent.
    pub agent: Option<AgentId>,
    /// The events of one session.
    pub session: Option<SessionId>,
    /// The events of these kinds or families.
    pub kind: Option<BTreeSet<KindFilter>>,
}

impl Narrowing {
    /// The narrowing of `GET /v1/events`.
    pub fn of_list(query: &EventsQuery) -> Self {
        Self {
            projects: query.project.clone(),
            installation: query.installation,
            run: query.run,
            agent: query.agent,
            session: query.session,
            kind: query.kind.clone(),
        }
    }

    /// The narrowing of `GET /v1/events/live`.
    pub fn of_live(query: &LiveQuery) -> Self {
        Self {
            projects: query.project.clone(),
            installation: query.installation,
            run: query.run,
            agent: query.agent,
            session: query.session,
            kind: query.kind.clone(),
        }
    }

    /// Whether an event, by what its text states ([`EventItem::of`]), is admitted. A run, an agent,
    /// a session or kinds that the narrowing names are stated by the event, or it is left out, so
    /// that an unread event that does not state them is left out of such a read. Where projects are
    /// named, an event is admitted where the project of its run lies in their subtrees: both as
    /// they stand at that event, `project_of` its run and the project tree `tree` at its position
    /// ([`ProjectSet::covers`]). An event of no run, and one whose run the server does not know yet
    /// (`project_of` gives `None`), counts under the installation and is admitted unless the
    /// request says `installation=false`, so that it is never dropped in silence.
    pub fn admits(
        &self,
        stated: &Stated,
        tree: &[Project],
        project_of: impl Fn(RunId) -> Option<ProjectId>,
    ) -> bool {
        fn named<T: PartialEq>(want: Option<T>, has: Option<T>) -> bool {
            want.is_none_or(|want| has == Some(want))
        }
        let kind = self.kind.as_ref().is_none_or(|kinds| {
            stated
                .kind
                .as_ref()
                .is_some_and(|kind| kinds.iter().any(|filter| filter.admits(kind.as_str())))
        });
        let project =
            self.projects
                .as_ref()
                .is_none_or(|projects| match stated.run.and_then(&project_of) {
                    Some(project) => projects.covers(project, tree),
                    None => self.installation,
                });
        named(self.run, stated.run)
            && named(self.agent, stated.agent)
            && named(self.session, stated.session)
            && kind
            && project
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use proptest::prelude::*;

    use hive_core::event::Event;
    use hive_core::strategy::{config, data, event_of, examples, unread_text};

    use super::*;
    use crate::contract::cursor::tests::cursor;

    fn raw(text: &str) -> Box<RawValue> {
        RawValue::from_string(text.to_owned()).expect("the text of an event is JSON")
    }

    fn at(text: &str) -> Cursor {
        Cursor::try_from(text.to_owned()).expect("a cursor")
    }

    /// The text of an event as a store may hold it, in another form than the build writes: every
    /// name in the order of its letters, and a line for each.
    fn stored(event: &Event) -> String {
        let value = serde_json::to_value(event).expect("an event is written as JSON");
        serde_json::to_string_pretty(&value).expect("a value is written")
    }

    /// Holds an item, the item as a list gives it, and its frame, to reading back as itself.
    fn reads_back(item: &EventItem) -> Result<(), TestCaseError> {
        let text = serde_json::to_string(item).expect("an item is written");
        let read: EventItem = serde_json::from_str(&text).map_err(|why| {
            TestCaseError::fail(format!("the item {text} does not read back: {why}. The Deserialize of EventItem in live.rs reads what its Serialize writes"))
        })?;
        prop_assert_eq!(
            &read,
            item,
            "the item {} reads back as another: the Serialize and the Deserialize of EventItem in live.rs differ",
            text
        );
        let frame = Frame::Event(item.clone());
        let framed = frame.text();
        prop_assert_eq!(
            Frame::read(&framed),
            Ok(Some(frame)),
            "the frame {:?} does not read back as itself: Frame::text and Frame::read in live.rs differ",
            framed
        );
        Ok(())
    }

    /// The branches of `oneOf` of the exported schema of `hive-core`: the kind, the version and the
    /// reference of the data of each.
    fn branches(root: &serde_json::Value) -> Vec<(String, u64, String)> {
        root["oneOf"]
            .as_array()
            .expect("the exported schema has a branch of every kind")
            .iter()
            .map(|branch| {
                let fits = &branch["properties"];
                (
                    fits["kind"]["const"]
                        .as_str()
                        .expect("a branch names its kind")
                        .to_owned(),
                    fits["version"]["const"]
                        .as_u64()
                        .expect("a branch names its version"),
                    fits["data"]["$ref"]
                        .as_str()
                        .expect("a branch refers to its data")
                        .to_owned(),
                )
            })
            .collect()
    }

    /// How many events of each kind the test of the versions draws.
    const VERSION_DRAWS: usize = 64;

    /// An event of every kind travels in the version that its build writes it in, the lowest of its
    /// kind that holds it, and the exported schema of `hive-core` has a branch of `oneOf` for its
    /// kind and that version, which names the schema of its data as the module doc says: under
    /// `$defs` by the stored name of the kind for its latest version, and by the stored name with
    /// `.v` and the number for an older one. Every branch is the branch of a drawn item, so every
    /// version that the build writes of every kind travels.
    #[test]
    fn an_event_travels_in_the_version_that_its_build_writes_it_in_under_the_branch_of_its_data() {
        use hive_core::strategy::{generators, runner_of};
        use proptest::strategy::ValueTree;

        let root = hive_core::schema::event().to_value();
        let branches = branches(&root);
        let mut travelled = std::collections::BTreeSet::new();
        for generator in generators() {
            let mut runner = runner_of(generator.name);
            let events = event_of(generator.data);
            for _ in 0..VERSION_DRAWS {
                let event = events
                    .new_tree(&mut runner)
                    .expect("a draw of the generator of the kind")
                    .current();
                let (item, _) = EventItem::of(at("m1.7"), raw(&stored(&event)), false)
                    .expect("a generated event is the text of an event");
                let EventItem::Read { event: written, .. } = &item else {
                    panic!(
                        "an event of this build travels as {item:?}: EventItem::of in live.rs makes a read item of every event that hive-core reads in full"
                    );
                };
                let value: serde_json::Value =
                    serde_json::from_str(written.as_str()).expect("the event of an item is JSON");
                let kind = value["kind"].as_str().expect("an event names its kind");
                let version = value["version"]
                    .as_u64()
                    .expect("an event names its version");
                assert_eq!(
                    version,
                    u64::from(event.data.version().get()),
                    "an event travels in another version than the one that its build writes it in: EventItem::of in live.rs writes the read event as hive-core writes it"
                );
                let latest = branches
                    .iter()
                    .filter(|(name, ..)| name == kind)
                    .map(|(_, version, _)| *version)
                    .max()
                    .unwrap_or_else(|| panic!("the exported schema has no branch of {kind}"));
                let definition = if version == latest {
                    kind.to_owned()
                } else {
                    format!("{kind}.v{version}")
                };
                let (_, _, data) = branches
                    .iter()
                    .find(|(name, of, _)| name == kind && *of == version)
                    .unwrap_or_else(|| {
                        panic!("{kind} travels in version {version}, which no branch of oneOf of the exported schema names")
                    });
                assert_eq!(
                    data,
                    &format!("#/$defs/{definition}"),
                    "the branch of {kind} v{version} names another schema of its data than the module doc of live.rs says"
                );
                assert!(
                    root["$defs"].get(&definition).is_some(),
                    "the exported schema has no entry {definition} under $defs"
                );
                travelled.insert((kind.to_owned(), version));
            }
        }
        let untravelled: Vec<String> = branches
            .iter()
            .filter(|(kind, version, _)| !travelled.contains(&(kind.clone(), *version)))
            .map(|(kind, version, _)| format!("{kind} v{version}"))
            .collect();
        assert!(
            untravelled.is_empty(),
            "versions of the exported schema in which no drawn event travels: {untravelled:?}. The generator of the kind in hive-core draws each version that the build writes"
        );
    }

    /// An event stored in an older version of its kind than the one that its build writes it in
    /// travels in the build's version, brought up by the kind's upcast, under the branch of that
    /// version, with the version that it was stored in as its `stored_version`. The stored texts
    /// are the golden file of `hive-core` for version 1 of `analysis.finding_recorded`, which
    /// this build writes in version 2.
    #[test]
    fn an_event_stored_in_an_older_version_travels_in_the_version_of_its_build() {
        let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("hive-core")
            .join("golden")
            .join("analysis.finding_recorded")
            .join("v1.jsonl");
        let texts = std::fs::read_to_string(&golden).expect("the golden file of hive-core");
        let root = hive_core::schema::event().to_value();
        let branches = branches(&root);
        let (_, _, data) = branches
            .iter()
            .find(|(kind, version, _)| kind == "analysis.finding_recorded" && *version == 2)
            .expect("the exported schema has a branch of analysis.finding_recorded v2");
        assert_eq!(data, "#/$defs/analysis.finding_recorded");
        let mut travelled = 0;
        for text in texts.lines() {
            let (item, stated) = EventItem::of(at("m1.7"), raw(text), false)
                .expect("a stored text of hive-core is the text of an event");
            assert_eq!(stated.version.map(Version::get), Some(1));
            let EventItem::Read {
                event: written,
                stored_version,
                ..
            } = &item
            else {
                panic!(
                    "an event stored in version 1 travels as {item:?}: EventItem::of in live.rs makes a read item of every event that hive-core reads, in whichever version it was stored"
                );
            };
            assert_eq!(
                stored_version.get(),
                1,
                "the stored_version of an item is not the version that its text was stored in: EventItem::of in live.rs takes it from Stated"
            );
            let value: serde_json::Value =
                serde_json::from_str(written.as_str()).expect("the event of an item is JSON");
            assert_eq!(value["kind"], "analysis.finding_recorded");
            assert_eq!(
                value["version"], 2,
                "an event stored in version 1 travels in another version than the one that its build writes it in: EventItem::of in live.rs writes the read event as hive-core writes it, brought up by the upcast of its kind"
            );
            let ReadEvent::Read(event) = written.read().expect("the event of an item reads") else {
                panic!("the event of a read item is one that this build reads in full");
            };
            assert_eq!(event.data.version().get(), 2);
            reads_back(&item).expect("the item reads back as itself");
            travelled += 1;
        }
        assert!(
            travelled > 0,
            "the golden file {} holds no event",
            golden.display()
        );
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn every_event_travels_as_a_read_item_in_the_version_of_this_build_with_its_stated_version(
            event in event_of(data()),
            cursor in cursor(),
            again in any::<bool>(),
        ) {
            let text = stored(&event);
            let (item, stated) = EventItem::of(cursor.clone(), raw(&text), again)
                .map_err(|why| TestCaseError::fail(format!("{why}")))?;
            let EventItem::Read { cursor: at, again: flag, event: written, stored_version } = &item else {
                return Err(TestCaseError::fail(format!("an event of this build travels as {item:?}: EventItem::of in live.rs makes a read item of every event that hive-core reads in full")));
            };
            let current = serde_json::to_string(&event).expect("an event is written");
            prop_assert_eq!(written.as_str(), current.as_str(), "an event travels as its stored text and not as this build writes it: EventItem::of in live.rs writes the read event again, as this build writes it, and never sends the text that the store holds");
            prop_assert_eq!(written.read(), Ok(ReadEvent::Read(Box::new(event.clone()))));
            prop_assert_eq!(Some(*stored_version), stated.version, "the stored_version of an item is not the version that its text stated: EventItem::of in live.rs takes it from Stated");
            prop_assert_eq!(*stored_version, event.data.version());
            prop_assert_eq!((at, *flag), (&cursor, again), "the item does not carry the cursor and the flag again that the store gave: EventItem::of in live.rs carries both as they came");
            prop_assert_eq!(item.again(), again);
            reads_back(&item)?;
        }

        #[test]
        fn an_unread_text_travels_byte_for_byte_with_what_it_states(
            (text, why) in unread_text(),
            cursor in cursor(),
            again in any::<bool>(),
        ) {
            let (item, stated) = EventItem::of(cursor.clone(), raw(&text), again)
                .map_err(|why| TestCaseError::fail(format!("{why}")))?;
            let EventItem::Unread { unread, again: flag, .. } = &item else {
                return Err(TestCaseError::fail(format!("an unread text travels as {item:?}: EventItem::of in live.rs keeps every event that hive-core keeps unread as an unread item")));
            };
            prop_assert_eq!(&unread.text, &text, "an unread text does not travel byte for byte: EventItem::of in live.rs carries the text of the Unread of hive-core as it came");
            prop_assert_eq!(unread.why, UnreadPart::from(why));
            prop_assert_eq!(*flag, again, "an unread item does not carry the flag again that the store gave: EventItem::of in live.rs carries it as it came");
            prop_assert_eq!(unread.id, AnyUuid(stated.id));
            prop_assert_eq!(&unread.kind, &stated.kind);
            prop_assert_eq!(unread.version, stated.version);
            prop_assert_eq!(unread.run, stated.run);
            prop_assert!(!unread.reason.is_empty() && unread.reason.chars().count() <= REASON_MOST, "the reason of an unread item is {:?}, where it is not empty and at most REASON_MOST characters: EventItem::of in live.rs bounds it", unread.reason);
            reads_back(&item)?;
            let list = serde_json::to_string(&item).expect("an item is written");
            let EventItem::Unread { unread: read, .. } = serde_json::from_str(&list).expect("an item reads back") else {
                return Err(TestCaseError::fail("an unread item reads back as another state".to_owned()));
            };
            prop_assert_eq!(read.text, text);
        }

        #[test]
        fn a_left_travels_with_its_cursor_its_id_and_again(
            cursor in cursor(),
            id in any::<u128>(),
        ) {
            let id = AnyUuid(uuid::Uuid::from_u128(id));
            let item = EventItem::left(cursor.clone(), id);
            prop_assert_eq!(
                (item.cursor(), item.again(), item.id()),
                (&cursor, true, Some(id)),
                "a left does not carry its cursor, again and its id: EventItem::left in live.rs"
            );
            let text = serde_json::to_string(&item).expect("an item is written");
            prop_assert_eq!(
                text,
                format!(r#"{{"state":"left","cursor":"{}","again":true,"id":"{}"}}"#, cursor.as_str(), id.0),
                "a left is not written in the form of the module doc: the Serialize of EventItem in live.rs"
            );
            reads_back(&item)?;
        }

        #[test]
        fn every_frame_reads_back_as_itself(
            cursor in cursor(),
            newest in cursor(),
            pick in 0..5_u8,
            id in any::<u128>(),
        ) {
            let frame = match pick {
                0 => Frame::Retry,
                1 => Frame::Alive,
                2 => Frame::CaughtUp(CaughtUp { cursor, narrowed: None }),
                3 => Frame::Event(EventItem::left(cursor, AnyUuid(uuid::Uuid::from_u128(id)))),
                _ => Frame::Reset(Reset { reason: ResetReason::CursorUnknown, cursor: newest }),
            };
            let text = frame.text();
            prop_assert!(text.ends_with("\n\n") && !text[..text.len() - 2].contains("\n\n"), "the frame is written {:?}, where it ends in one empty line and holds no other: Frame::text in live.rs", text);
            prop_assert_eq!(Frame::read(&text), Ok(Some(frame)), "the frame {:?} does not read back as itself: Frame::text and Frame::read in live.rs differ", text);
            let crlf = text.replace('\n', "\r\n");
            prop_assert_eq!(Frame::read(&crlf), Frame::read(&text));
        }
    }

    #[test]
    fn every_example_of_hive_core_travels_and_its_frame_holds_one_line_of_data() {
        for (place, event) in examples().iter().enumerate() {
            let cursor = Cursor::of("m1", &place.to_string()).expect("a cursor");
            let (item, _) = EventItem::of(cursor.clone(), raw(&stored(event)), false)
                .expect("the event of the test makes an item");
            let text = Frame::Event(item).text();
            let body = text
                .strip_suffix("\n\n")
                .expect("a frame ends with an empty line");
            let lines: Vec<&str> = body.split('\n').collect();
            assert_eq!(lines.len(), 3, "{text}");
            assert_eq!(lines[0], format!("id: {}", cursor.as_str()));
            assert_eq!(lines[1], "event: event");
            assert!(lines[2].starts_with("data: {\"state\":\"read\""), "{text}");
        }
    }

    #[test]
    fn the_frames_are_written_as_the_module_shows_them() {
        assert_eq!(Frame::Retry.text(), format!("retry: {RETRY_MS}\n\n"));
        assert_eq!(Frame::Alive.text(), ": alive\n\n");
        let caught_up = Frame::CaughtUp(CaughtUp {
            cursor: at("m1.7"),
            narrowed: None,
        });
        assert_eq!(
            caught_up.text(),
            "id: m1.7\nevent: caught_up\ndata: {\"cursor\":\"m1.7\",\"narrowed\":null}\n\n"
        );
        let reset = Frame::Reset(Reset {
            reason: ResetReason::CursorUnknown,
            cursor: at("m1.9"),
        });
        assert_eq!(
            reset.text(),
            "id: m1.9\nevent: reset\ndata: {\"reason\":\"cursor_unknown\",\"cursor\":\"m1.9\"}\n\n"
        );
        let id: AnyUuid = "1b4e28ba-2fa1-41d2-883f-0016d3cca427"
            .parse()
            .expect("a text of the test reads as its type");
        let left = Frame::Event(EventItem::left(at("m1.8"), id));
        assert_eq!(
            left.text(),
            "id: m1.8\nevent: event\ndata: {\"state\":\"left\",\"cursor\":\"m1.8\",\"again\":true,\"id\":\"1b4e28ba-2fa1-41d2-883f-0016d3cca427\"}\n\n",
            "a left is not framed as the module doc of live.rs shows it: an event frame with its cursor as its id"
        );
        let kinds: Vec<&str> = FRAMES.iter().map(|kind| kind.event).collect();
        assert_eq!(kinds, [EVENT, RESET, CAUGHT_UP]);
    }

    #[test]
    fn the_lines_of_the_stream_end_at_a_line_feed_a_return_and_a_line_feed_and_a_return_alone() {
        for (text, want) in [
            ("a\nb\n", &["a", "b"][..]),
            ("a\r\nb\r\n", &["a", "b"]),
            ("a\rb\r", &["a", "b"]),
            ("a\r\n\nb", &["a", "", "b"]),
            ("a\r\rb", &["a", "", "b"]),
            ("a\n\rb", &["a", "", "b"]),
            ("a\n\r\nb", &["a", "", "b"]),
            ("", &[]),
        ] {
            assert_eq!(
                lines(text),
                want,
                "the lines of {text:?}: a line ends at LF, at CR with LF, and at CR alone (LineEnds in live.rs)"
            );
        }
        let mut ends = LineEnds::default();
        let steps: Vec<LineStep> = b"a\r\nb\rc\n".iter().map(|byte| ends.step(*byte)).collect();
        assert_eq!(
            steps,
            [
                LineStep::Byte,
                LineStep::End,
                LineStep::Passed,
                LineStep::Byte,
                LineStep::End,
                LineStep::Byte,
                LineStep::End
            ],
            "a return ends its line at once, and the line feed after it is passed over"
        );
    }

    #[test]
    fn a_frame_is_read_by_the_rules_of_the_event_stream() {
        let split = "id: m1.7\r\nevent: caught_up\r\ndata: {\"cursor\":\r\ndata: \"m1.7\",\"narrowed\":null}\r\n\r\n";
        assert_eq!(
            Frame::read(split),
            Ok(Some(Frame::CaughtUp(CaughtUp {
                cursor: at("m1.7"),
                narrowed: None,
            })))
        );
        let no_space = "id:m1.7\nevent:caught_up\ndata:{\"cursor\":\"m1.7\"}\n\n";
        assert!(
            matches!(Frame::read(no_space), Ok(Some(Frame::CaughtUp(_)))),
            "a frame with no space after its colons reads"
        );
        let later = "event: later_frame\ndata: {}\n\n";
        assert_eq!(
            Frame::read(later),
            Ok(None),
            "a frame of a later revision is passed over"
        );
        let wrong_id =
            "id: m1.8\nevent: reset\ndata: {\"reason\":\"cursor_unknown\",\"cursor\":\"m1.9\"}\n\n";
        assert_eq!(
            Frame::read(wrong_id),
            Err(BadFrame("its id is not the cursor of its data".to_owned())),
            "a frame whose id is not its cursor reads: Frame::read in live.rs holds the id of a frame to the cursor of its data, which a client sends back as Last-Event-ID"
        );
        let later_reason =
            "id: m1.9\nevent: reset\ndata: {\"reason\":\"later\",\"cursor\":\"m1.9\"}\n\n";
        assert!(
            matches!(
                Frame::read(later_reason),
                Ok(Some(Frame::Reset(Reset {
                    reason: ResetReason::Other,
                    ..
                })))
            ),
            "a reset of a reason that this version does not know reads as other"
        );
        for bad in [
            "",
            "\n\n",
            "retry: soon\n\n",
            "event: caught_up\ndata: {}\n\n",
            "event: caught_up\ndata: {\"cursor\":\"m1.7\",\"narrowed\":null}\n\n",
            "event: event\ndata: {\"state\":\"read\"}\n\n",
        ] {
            let read = Frame::read(bad);
            assert!(read.is_err(), "{bad:?} reads as {read:?}");
        }
        assert_eq!(
            BadFrame("it is empty".to_owned()).to_string(),
            "no frame of the stream: it is empty"
        );
    }

    #[test]
    fn an_item_of_a_later_state_reads_with_its_cursor_and_its_flag() {
        let later = r#"{"state":"merged","cursor":"m1.3","again":true,"into":"m1.2"}"#;
        let item: EventItem =
            serde_json::from_str(later).expect("the JSON of the test reads as its type");
        assert_eq!(
            item,
            EventItem::Other {
                cursor: at("m1.3"),
                again: true
            }
        );
        assert_eq!(
            serde_json::to_string(&item).expect("a value of the test writes as JSON"),
            r#"{"state":"other","cursor":"m1.3","again":true}"#
        );
        for bad in [
            r#"{"state":"read","cursor":"m1.3","again":false}"#,
            r#"{"state":"unread","cursor":"m1.3","again":false}"#,
            r#"{"state":"read","cursor":"m1.3","event":{}}"#,
            r#"{"state":"left","cursor":"m1.3","again":true}"#,
            r#"{"state":"left","cursor":"m1.3","again":false,"id":"1b4e28ba-2fa1-41d2-883f-0016d3cca427"}"#,
        ] {
            assert!(
                serde_json::from_str::<EventItem>(bad).is_err(),
                "{bad} reads as an item: the Deserialize of EventItem in live.rs refuses a state without the parts that it has, and a left with again false"
            );
        }
        let part: UnreadPart =
            serde_json::from_str("\"later\"").expect("the JSON of the test reads as its type");
        assert_eq!(part, UnreadPart::Other);
    }

    #[test]
    fn the_schema_of_an_item_names_what_serde_writes_for_each_state() {
        let mut generator = hive_core::schema::settings().into_generator();
        let schema = EventItem::json_schema(&mut generator).to_value();
        let shapes = schema["oneOf"].as_array().expect("one shape per state");
        let event = &examples()[0];
        let (read, _) = EventItem::of(at("m1.1"), raw(&stored(event)), false)
            .expect("the event of the test makes an item");
        let mut text = serde_json::to_value(event).expect("a value of the test writes as JSON");
        text["version"] = 999.into();
        let (unread, _) = EventItem::of(at("m1.2"), raw(&text.to_string()), true)
            .expect("the event of the test makes an item");
        let other = EventItem::Other {
            cursor: at("m1.3"),
            again: false,
        };
        let id = unread
            .id()
            .expect("an unread item of the test names its id");
        assert_eq!(
            read.id().map(|id| id.0.to_string()),
            Some(event.id.to_string()),
            "a read item does not give the id of its event: EventItem::id in live.rs reads it from the event"
        );
        let left = EventItem::left(at("m1.4"), id);
        assert_eq!(shapes.len(), 4);
        let left_shape = shapes
            .iter()
            .find(|shape| shape["properties"]["state"]["const"] == "left")
            .expect("the schema has the shape of a left");
        assert_eq!(
            left_shape["properties"]["again"]["const"],
            json!(true),
            "the schema of a left in live.rs does not say that its again is always true"
        );
        for item in [read, unread, left, other] {
            let value = serde_json::to_value(&item).expect("a value of the test writes as JSON");
            let names: BTreeSet<&str> = value
                .as_object()
                .expect("the document holds an object here")
                .keys()
                .map(String::as_str)
                .collect();
            let shape = shapes
                .iter()
                .find(|shape| shape["properties"]["state"]["const"] == value["state"])
                .unwrap_or_else(|| {
                    panic!(
                        "the schema of EventItem in live.rs has no shape of the state {}",
                        value["state"]
                    )
                });
            let named: BTreeSet<&str> = shape["properties"]
                .as_object()
                .expect("the document holds an object here")
                .keys()
                .map(String::as_str)
                .collect();
            let required: BTreeSet<&str> = shape["required"]
                .as_array()
                .expect("the document holds a list here")
                .iter()
                .filter_map(|name| name.as_str())
                .collect();
            assert_eq!(
                (&named, &required),
                (&names, &names),
                "the schema of EventItem in live.rs names {named:?} for the state {}, where serde writes {names:?}: JsonSchema for EventItem follows its Serialize",
                value["state"]
            );
        }
    }

    #[test]
    fn the_stream_starts_after_the_header_of_a_reconnect_before_the_query() {
        let query = at("m1.1");
        assert_eq!(start_after(&[], Some(&query)), Ok(Some(query.clone())));
        assert_eq!(start_after::<Cursor>(&[], None), Ok(None));
        let header = [("last-event-id", "m1.5"), ("host", "x")];
        assert_eq!(start_after(&header, Some(&query)), Ok(Some(at("m1.5"))));
        for bad in [
            vec![("Last-Event-ID", "m1 5")],
            vec![("Last-Event-ID", "")],
            vec![("Last-Event-ID", "m1.5"), ("last-event-id", "m1.6")],
        ] {
            let refused =
                start_after(&bad, Some(&query)).expect_err("a header that is no cursor is refused");
            assert_eq!(
                (refused.error, refused.parameter.as_str()),
                (ErrorCode::CursorMalformed, LAST_EVENT_ID),
                "{bad:?}"
            );
        }
    }

    /// What a text states, from the fields of an event that this test names.
    fn stated(fields: &serde_json::Value) -> Stated {
        Stated::of(&raw(&fields.to_string())).expect("a text with an id")
    }

    #[test]
    fn a_narrowing_admits_by_what_an_event_states_and_drops_nothing_in_silence() {
        let with_run = examples()
            .into_iter()
            .map(|event| serde_json::to_value(&event).expect("a value of the test writes as JSON"))
            .find(|event| !event["run"].is_null() && !event["agent"].is_null())
            .expect("an example of an agent");
        let run: RunId = serde_json::from_value(with_run["run"].clone())
            .expect("the JSON of the test reads as its type");
        let agent: AgentId = serde_json::from_value(with_run["agent"].clone())
            .expect("the JSON of the test reads as its type");
        let id = with_run["id"].clone();
        let of_run =
            stated(&json!({ "id": id, "run": run, "agent": agent, "kind": "agent.started" }));
        let of_none = stated(&json!({ "id": id, "kind": "account.limit" }));
        let unread = stated(&json!({ "id": id, "run": run }));
        let mine: ProjectId = "019af463-8f9b-7002-8203-040506070801"
            .parse()
            .expect("a text of the test reads as its type");
        let other: ProjectId = "019af463-8f9b-7002-8203-040506070802"
            .parse()
            .expect("a text of the test reads as its type");
        let known = |_: RunId| Some(mine);
        let unknown = |_: RunId| None;

        let all = Narrowing::default();
        assert!(
            all.admits(&of_run, &[], known)
                && all.admits(&of_none, &[], known)
                && all.admits(&unread, &[], unknown),
            "the narrowing of nothing admits every event"
        );

        let projects = |ids: &[ProjectId], installation: bool| Narrowing {
            projects: Some(ProjectSet(ids.iter().copied().collect())),
            installation,
            ..Narrowing::default()
        };
        assert!(
            projects(&[mine], true).admits(&of_run, &[], known),
            "a narrowing by a project admits the events of its runs"
        );
        assert!(
            !projects(&[other], true).admits(&of_run, &[], known),
            "a narrowing by another project drops the events of a run that it knows"
        );
        assert!(
            projects(&[other], true).admits(&of_run, &[], unknown),
            "an event whose run the server does not know yet is dropped from a narrowed read: Narrowing::admits in live.rs counts it under the installation"
        );
        assert!(
            projects(&[other], true).admits(&of_none, &[], known),
            "a narrowing by a project admits the events of the installation unless it says otherwise"
        );
        assert!(
            !projects(&[other], false).admits(&of_none, &[], known),
            "a narrowing that says installation=false drops the events of the installation"
        );
        assert!(
            !projects(&[other], false).admits(&of_run, &[], unknown),
            "a narrowing that says installation=false drops an event of a run that it does not know"
        );

        let kinds = |filters: &[&str]| Narrowing {
            kind: Some(
                filters
                    .iter()
                    .map(|filter| {
                        filter
                            .parse()
                            .expect("a text of the test reads as its type")
                    })
                    .collect(),
            ),
            ..Narrowing::default()
        };
        assert!(
            kinds(&["agent"]).admits(&of_run, &[], known),
            "a narrowing by a kind admits the events of that kind"
        );
        assert!(
            kinds(&["account.limit"]).admits(&of_none, &[], known),
            "a narrowing by a kind with a dot admits the events of that kind"
        );
        assert!(
            !kinds(&["agent"]).admits(&of_none, &[], known),
            "a narrowing by a kind drops the events of another kind"
        );
        assert!(
            !kinds(&["agent"]).admits(&unread, &[], known),
            "an event that states no kind is admitted by a kind"
        );

        let by_run = Narrowing {
            run: Some(run),
            ..Narrowing::default()
        };
        assert!(
            by_run.admits(&of_run, &[], known) && !by_run.admits(&of_none, &[], known),
            "a narrowing by a run admits its events and drops the others"
        );
        let by_agent = Narrowing {
            agent: Some(agent),
            ..Narrowing::default()
        };
        assert!(
            by_agent.admits(&of_run, &[], known) && !by_agent.admits(&unread, &[], known),
            "a narrowing by an agent admits its events and drops an event that states no agent"
        );
    }

    #[test]
    fn the_contract_reads_no_clock_and_never_waits() {
        let banned = [
            ["SystemTime", "::now"].concat(),
            ["Instant", "::now"].concat(),
            ["thread", "::sleep"].concat(),
        ];
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("contract");
        let mut read = 0;
        for entry in std::fs::read_dir(&dir).expect("the folder of the contract") {
            let path = entry.expect("an entry").path();
            let source = std::fs::read_to_string(&path).expect("a file of the contract");
            read += 1;
            for name in &banned {
                assert!(
                    !source.contains(name.as_str()),
                    "{} calls {name}: the times of the stream are constants of the contract (RETRY_MS, ALIVE_AFTER_MS and CUT_OFF_MS in live.rs), which a server measures on its own clock, and no code of the contract reads a clock or waits",
                    path.display()
                );
            }
        }
        assert!(read > 5, "{read} files under {}", dir.display());
    }
}
