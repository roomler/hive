//! The secret family: a secret was used, a secret's value was caught at a door, exposed, or passed a
//! door that did not check it, what had passed so was searched, the person allowed what a pattern
//! finds or a file that a rule keeps from a session, and that ended
//! (`docs/concepts/vault.md`, `docs/concepts/sanitizer.md`).
//!
//! An event names a secret by its handle, or by the name of the pattern that found a value no
//! handle covers, and never holds the value. A handle is no free text, so a value that does not
//! read as a handle is refused. Only Hive writes these kinds, the broker and the sanitizer, and
//! none of them has a key.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::kind::{read_kind, sealed};
use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::cost::Count;
use crate::handle::{Backend, Handle, PatternName, Scope, SecretRef};
use crate::id::{ExternalId, ProjectId};
use crate::needs::NeedsYouId;

/// `secret.used`: the vault delivered a secret for a use (`docs/concepts/vault.md`, scope).
///
/// Who used it is the envelope's agent, so an agent is never the actor. The actor is none, a
/// person, a schedule or a rule: who asked for it, and none where Hive delivered it at a session's
/// start. A use outside any run has no agent, so it names who asked. The node it was delivered on
/// is the envelope's node. Where the use required a person's yes, the item that asked for it is
/// named: the item's answer is the decision, and the delivery names the item. Serialised as
/// `{"handle":"vault:client/reports-db","delivery":"brokered","answered":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Used {
    /// The secret.
    pub handle: Handle,
    /// How the value was delivered.
    pub delivery: Delivery,
    /// The needs-you item of the kind `handle` whose yes let the vault deliver, or `None` where
    /// the use required none. The item's answer is the decision and stands; this names it, and a
    /// reader of both events reports a use whose item was not answered yes.
    pub answered: Option<NeedsYouId>,
}

impl Kind for Used {
    const NAME: &'static str = "secret.used";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// The agent that used a secret is the envelope's, and never the actor, and a use outside any
    /// run names who asked.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        asked_by(event)
    }
}

/// Who asked the vault for a secret: never an agent, which is the envelope's, and someone where
/// the envelope names no run and so no agent.
fn asked_by(event: &EventFields) -> Result<(), EventError> {
    match (&event.actor, event.run) {
        (Some(Actor::Agent { .. }), _) => Err(EventError::Actor),
        (None, None) => Err(EventError::NoActor),
        _ => Ok(()),
    }
}

/// `secret.denied`: the vault refused a handle for a use (`docs/concepts/vault.md`, scope and
/// audit).
///
/// The handle is outside its scope for the project, the role or the node of the use, no handle of
/// that name exists, the person said no to the item that asked for a yes, or the use named a grant
/// that was revoked or that does not name the handle. The actor is none, a person, a schedule or a
/// rule: who asked, as for `secret.used`, never the agent of the use, which is the envelope's, and
/// none where Hive asked at a session's start.
///
/// The second version adds the reasons of a grant. A denial is written in the lowest version that
/// holds it: one for any other reason in the first, byte for byte as before the second version,
/// and one of a grant in the second. The reader reads both, and refuses a text of the second
/// version that the first holds. Serialised as
/// `{"handle":"vault:client/reports-db","reason":{"kind":"node"}}`, and in the second version as
/// `{"handle":"vault:client/reports-db","reason":{"kind":"grant_revoked"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Denied {
    /// The handle that was asked for.
    pub handle: Handle,
    /// Why the vault refused it. The schema of the second version names the reasons of a grant
    /// alone, as this build writes that version for those reasons alone.
    #[schemars(with = "GrantReason")]
    pub reason: DenyReason,
}

/// The second version of `secret.denied`, whose reason may name a grant.
const SECOND: Version = match Version::new(2) {
    Some(version) => version,
    None => Version::FIRST,
};

impl Kind for Denied {
    const NAME: &'static str = "secret.denied";
    const VERSION: Version = SECOND;
    const OLDEST: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        asked_by(event)
    }

    /// The first version for every reason but a grant's, and the second for a reason of a grant,
    /// which the first cannot hold.
    fn version(&self) -> Version {
        match self.reason {
            DenyReason::GrantRevoked {} | DenyReason::GrantUnnamed {} => SECOND,
            DenyReason::Project {}
            | DenyReason::Role {}
            | DenyReason::Node {}
            | DenyReason::Unknown {}
            | DenyReason::Person { .. } => Version::FIRST,
        }
    }

    /// The first version, which this build writes for every reason but a grant's.
    fn older_schemas(
        generator: &mut schemars::SchemaGenerator,
    ) -> Vec<(Version, schemars::Schema)> {
        vec![(Version::FIRST, DeniedV1::json_schema(generator))]
    }

    /// The first version: a denial for a reason of the scope, of the name or of the person.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: DeniedV1 = read_kind(version, data)?;
        let reason = match old.reason {
            DenyReasonV1::Project {} => DenyReason::Project {},
            DenyReasonV1::Role {} => DenyReason::Role {},
            DenyReasonV1::Node {} => DenyReason::Node {},
            DenyReasonV1::Unknown {} => DenyReason::Unknown {},
            DenyReasonV1::Person { item } => DenyReason::Person { item },
        };
        Ok(Self {
            handle: old.handle,
            reason,
        })
    }
}

/// The first version of `secret.denied`, which this build writes for every reason but a grant's
/// and reads through the upcast of the second. Serialised as
/// `{"handle":"vault:client/reports-db","reason":{"kind":"node"}}`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DeniedV1 {
    /// The handle that was asked for.
    handle: Handle,
    /// Why the vault refused it: every reason but a grant's.
    reason: DenyReasonV1,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for DeniedV1 {}

impl Kind for DeniedV1 {
    const NAME: &'static str = "secret.denied";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

/// Why the vault refused a handle, in the first version of `secret.denied`: every reason but a
/// grant's. The schema names it `DenyReason`, as it did before the second version came, and the
/// type of the crate, [`DenyReason`], adds the reasons of a grant.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "DenyReason")]
enum DenyReasonV1 {
    /// The handle's scope does not cover the project of the use.
    Project {},
    /// The handle's scope does not cover the role of the agent.
    Role {},
    /// The handle's scope does not cover the node.
    Node {},
    /// The vault holds no handle of that name.
    Unknown {},
    /// The use required a person's yes, and the answer to the item that asked was no, or the item
    /// expired. The item's answer or its expiry is the decision, and the denial names the item.
    Person {
        /// The needs-you item of the kind `handle` that asked. Its answer or its expiry is the
        /// decision and stands; this names it, and a reader of both events reports a denial whose
        /// item was answered yes.
        item: NeedsYouId,
    },
}

/// The schema of the reason of the second version of `secret.denied`, which this build writes for
/// a reason of a grant alone: a grant that was revoked, or one that does not name the handle.
#[derive(JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "GrantDenyReason")]
#[expect(dead_code, reason = "the type gives a schema alone")]
enum GrantReason {
    /// The use named a grant of the vault that was revoked.
    GrantRevoked {},
    /// The use named a grant of the vault that does not name the handle asked for.
    GrantUnnamed {},
}

/// Why the vault refused a handle.
///
/// Serialised with its kind: `{"kind":"project"}`, `{"kind":"role"}`, `{"kind":"node"}`,
/// `{"kind":"unknown"}`, `{"kind":"person","item":"<id>"}`, `{"kind":"grant_revoked"}` or
/// `{"kind":"grant_unnamed"}`. The two of a grant stand in the second version of `secret.denied`
/// alone, whose schema names them `GrantDenyReason`, and the schema of the first names the
/// others `DenyReason`. A kind without fields is an empty struct variant, so that it refuses an
/// unknown field as the others do.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DenyReason {
    /// The handle's scope does not cover the project of the use.
    Project {},
    /// The handle's scope does not cover the role of the agent.
    Role {},
    /// The handle's scope does not cover the node.
    Node {},
    /// The vault holds no handle of that name.
    Unknown {},
    /// The use required a person's yes, and the answer to the item that asked was no, or the item
    /// expired. The item's answer or its expiry is the decision, and the denial names the item.
    Person {
        /// The needs-you item of the kind `handle` that asked. Its answer or its expiry is the
        /// decision and stands; this names it, and a reader of both events reports a denial whose
        /// item was answered yes.
        item: NeedsYouId,
    },
    /// The use named a grant of the vault that was revoked.
    GrantRevoked {},
    /// The use named a grant of the vault that does not name the handle asked for.
    GrantUnnamed {},
}

/// How the vault delivers a secret (`docs/concepts/vault.md`, how a secret is delivered).
///
/// Serialised as `"environment"`, `"helper"` or `"brokered"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// Put into the environment of the session at its start.
    Environment,
    /// Handed to a helper command that the harness or the tool calls.
    Helper,
    /// Held by Hive, which opens the connection and hands over only the endpoint.
    Brokered,
}

/// `secret.caught`: the sanitizer found a secret's value at a door, and acted.
///
/// It is for a value that a handle or a pattern found. A call that a rule on paths or commands
/// refused is an event of the kind `rule.decided`, which names the call by
/// the harness's id and the tool. What the sanitizer may do differs from door to door
/// (`docs/concepts/sanitizer.md`, the doors): a typed prompt is held, a tool call is refused, and
/// the other doors rewrite the text. A rewrite replaces a known value by its handle and masks a
/// value that a pattern found. A door of a call names the call, so that a refused call joins its
/// `tool.finished`, whose outcome `refused` is the fact while this event says why. The sanitizer
/// is code and names no actor. The agent and the run are the envelope's. Serialised as
/// `{"secret":{"kind":"pattern","pattern":"aws-access-key","project":null},
/// "door":{"kind":"tool_call","harness_id":"toolu_01","tool":"Bash"},"action":"refused"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Caught {
    /// The secret, by its handle or by the pattern that found it.
    pub secret: SecretRef,
    /// The door it was found at.
    pub door: Door,
    /// What the sanitizer did.
    pub action: Action,
}

impl Kind for Caught {
    const NAME: &'static str = "secret.caught";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        self.allowed()
    }
}

impl Caught {
    /// Whether the action is one the door allows, and a rewrite fits what matched.
    pub fn allowed(&self) -> Result<(), EventError> {
        let allowed = match self.door {
            Door::TypedPrompt {} => self.action == Action::Held,
            Door::ToolCall { .. } => self.action == Action::Refused,
            Door::Composed {}
            | Door::ConnectorResult { .. }
            | Door::HarnessResult { .. }
            | Door::Stored {} => matches!(self.action, Action::Replaced | Action::Masked),
        };
        if !allowed {
            return Err(EventError::Door);
        }
        let misfit = matches!(
            (&self.secret, self.action),
            (SecretRef::Handle { .. }, Action::Masked)
                | (SecretRef::Pattern { .. }, Action::Replaced)
        );
        if misfit {
            return Err(EventError::Match);
        }
        Ok(())
    }
}

/// `secret.exposed`: a secret's value reached a model before any door could act, as the result of
/// a harness's own tool that no hook may change (`docs/concepts/sanitizer.md`, the fifth door).
///
/// That door is the only one where it happens, so the event names no door. It is a door of a call,
/// so the event names the call whose result held the value, as the door of a harness's result
/// names it in `secret.caught`: by the harness's id of the call where it has one, and by the tool
/// as the harness names it, so that the exposure joins that call's `tool.called` and
/// `tool.finished`. The sanitizer records it, keeps the value out of what Hive stores, and raises
/// a needs-you item that names the handle to rotate. Serialised as
/// `{"secret":{"kind":"handle","handle":"vault:client/reports-db"},
/// "harness_id":"toolu_01","tool":"Read"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Exposed {
    /// The secret, by its handle or by the pattern that found it.
    pub secret: SecretRef,
    /// The harness's own id of the call whose result held the value, where it has one.
    pub harness_id: Option<ExternalId>,
    /// The tool of that call, as the harness names it.
    pub tool: ExternalId,
}

impl Kind for Exposed {
    const NAME: &'static str = "secret.exposed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `secret.passed`: a text passed a door that did not check it for the values of the vault, or a
/// value was found afterwards in what had passed (`docs/concepts/sanitizer.md`, the rules).
///
/// An event without a secret says that nothing was looked for: from it on, texts passed that door
/// unchecked, at the depth of the envelope. An event with a secret says what a later look found, and
/// names the event of the log that holds the value where one does. The value that it found has to be
/// rotated, as an exposed one. The sanitizer is code and names no actor. Serialised as `{"door":{"kind":"stored"},"secret":null,"event":null}` or
/// `{"door":{"kind":"stored"},"secret":{"kind":"handle","handle":"vault:client/reports-db"},
/// "event":"01890a5d-ac96-774b-bcce-b302099a8057"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unchecked {
    /// The door.
    pub door: OpenDoor,
    /// What was found in what passed, by its handle or by the pattern that found it, or `None` where
    /// nothing was looked for yet.
    pub secret: Option<SecretRef>,
    /// The event of the log that holds what was found, where one does.
    pub event: Option<EventId>,
}

impl Kind for Unchecked {
    const NAME: &'static str = "secret.passed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// An event of the log is named only with what was found in it.
    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        if self.secret.is_none() && self.event.is_some() {
            return Err(EventError::Match);
        }
        Ok(())
    }
}

/// `secret.searched`: the sanitizer opened again, and what Hive had stored unchecked was searched
/// (`docs/concepts/sanitizer.md`, the rules).
///
/// It ends what an event `secret.passed` without a secret began, and names that event. What the log
/// took from there on up to this event was held against the values of the vault, and so was the text
/// that brought that event with it, so a daemon that starts again searches none of it a second time
/// and leaves none out. Each secret whose value was found has an event `secret.passed` of its own
/// before this one, which names it and the first event that holds the value. The sanitizer is code
/// and names no actor. Serialised as `{"passed":"01890a5d-ac96-774b-bcce-b302099a8057","found":0}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Searched {
    /// The event `secret.passed` from which on texts passed unchecked.
    pub passed: EventId,
    /// How many secrets had their value in what passed, each counted once.
    pub found: Count,
}

impl Kind for Searched {
    const NAME: &'static str = "secret.searched";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// The two doors of the sanitizer that let a text pass unchecked. Every other of the six ([`Door`])
/// holds, refuses or withholds what it cannot check. Serialised as [`Door`] is:
/// `{"kind":"typed_prompt"}` or `{"kind":"stored"}`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OpenDoor {
    /// A prompt the person types into a harness, where its hook could not ask.
    TypedPrompt {},
    /// What Hive stores, whose events stay though the matcher cannot be asked.
    Stored {},
}

/// `secret.allowed`: the person said that what a pattern finds in one place is no secret
/// (`docs/concepts/sanitizer.md`, the rules).
///
/// It is for a hash or the data of a test, which a pattern takes for a secret. A handle is never
/// allowed, so the event names a pattern alone, with the project whose files add it, as
/// [`SecretRef`] does. The allowance itself is a line in a file, of the installation or of a project,
/// and the file is what counts. The event says who decided it and when, and holds neither the text
/// nor a hash of it. The actor is a person. Serialised as
/// `{"pattern":"aws-access-key","project":null,"within":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Allowed {
    /// The pattern.
    pub pattern: PatternName,
    /// The project whose files add the pattern, or `None` for a pattern of the installation's own.
    /// It scopes the pattern's name.
    pub project: Option<ProjectId>,
    /// The project whose file holds the allowance, or `None` for that of the installation.
    pub within: Option<ProjectId>,
}

impl Kind for Allowed {
    const NAME: &'static str = "secret.allowed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The actor is a person.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match event.actor {
            Some(Actor::Person { .. }) => Ok(()),
            _ => Err(EventError::Actor),
        }
    }
}

/// `secret.file_allowed`: the person said that the sessions of one project may read one file that a
/// rule of the sanitizer keeps from every session (`docs/concepts/sanitizer.md`, the rules).
///
/// It is for a file that has the name of one with secrets and holds none, such as the settings of the
/// tests of a project. The allowance itself is an entry in the file of the installation, and that entry
/// is what counts. The event says who decided it and when, for which project, and which question was
/// answered. It does not hold the path: the question of that item names it, and so does the entry. The
/// actor is a person. Serialised as
/// `{"project":"01890a5d-ac96-774b-bcce-b302099a8057","answered":"01890a5d-ac96-774b-bcce-b302099a8058"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileAllowed {
    /// The project whose sessions may read the file.
    pub project: ProjectId,
    /// The needs-you item whose yes it was. The item's answer is the decision and stands; this names
    /// it.
    pub answered: NeedsYouId,
}

impl Kind for FileAllowed {
    const NAME: &'static str = "secret.file_allowed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The actor is a person.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match event.actor {
            Some(Actor::Person { .. }) => Ok(()),
            _ => Err(EventError::Actor),
        }
    }
}

/// `secret.allowance_ended`: the entry of a file to which the person said yes stands in that file no
/// more, so their yes is spent (`docs/concepts/sanitizer.md`, the rules).
///
/// It ends what an event `secret.allowed` or `secret.file_allowed` began, and names that event. It is
/// written once for each yes, and nothing takes it back: an entry that comes back is asked about anew,
/// and the yes to that question is an event of its own. It says neither why the entry went nor who took
/// it out, since a file that changed does not say it, so it names no actor. It holds neither the text
/// nor a print of it, and nothing else of the entry.
///
/// A reader that cannot read one in full, as one of a later version, takes the yes for spent all the
/// same: to pass over it would let a text or a file by that nobody allows any more. Serialised as
/// `{"allowed":"01890a5d-ac96-774b-bcce-b302099a8057"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllowanceEnded {
    /// The event that recorded the yes, `secret.allowed` or `secret.file_allowed`.
    pub allowed: EventId,
}

impl Kind for AllowanceEnded {
    const NAME: &'static str = "secret.allowance_ended";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// The six doors of the sanitizer (`docs/concepts/sanitizer.md`).
///
/// The three doors of a call name the call, by the harness's id of it where it has one and by the
/// tool as the harness names it, as `tool.called` and `tool.finished` do. The other three name
/// nothing more. Serialised with its kind: `{"kind":"composed"}`, `{"kind":"typed_prompt"}`,
/// `{"kind":"tool_call","harness_id":"toolu_01","tool":"Bash"}`,
/// `{"kind":"connector_result","harness_id":"toolu_01","tool":"..."}`,
/// `{"kind":"harness_result","harness_id":"toolu_01","tool":"Read"}` or `{"kind":"stored"}`. A
/// kind without fields is an empty struct variant, so that it refuses an unknown field as the
/// others do.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Door {
    /// Text Hive puts together: a brief, a handoff, a pack, a message between agents, an answer,
    /// memory, a hit of the knowledge base, or the text of a ticket.
    Composed {},
    /// A prompt the person types into a harness.
    TypedPrompt {},
    /// A tool call about to run.
    ToolCall {
        /// The harness's own id of the call.
        harness_id: Option<ExternalId>,
        /// The tool as the harness names it.
        tool: ExternalId,
    },
    /// A result from a connector's tool, which the tool gateway fronts, where the sanitizer acts
    /// in the gateway.
    ConnectorResult {
        /// The harness's own id of the call.
        harness_id: Option<ExternalId>,
        /// The tool as the harness names it.
        tool: ExternalId,
    },
    /// A result from a tool that the harness runs itself, its own or one of an MCP server that the
    /// gateway does not front, where the sanitizer acts in a hook that may rewrite it.
    HarnessResult {
        /// The harness's own id of the call.
        harness_id: Option<ExternalId>,
        /// The tool as the harness names it.
        tool: ExternalId,
    },
    /// What Hive stores and publishes.
    Stored {},
}

/// What the sanitizer did with a value it found.
///
/// Serialised as `"replaced"`, `"masked"`, `"held"` or `"refused"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// A known value was replaced by its handle.
    Replaced,
    /// A value found by a pattern was masked.
    Masked,
    /// A typed prompt was held, and the person told which part matched.
    Held,
    /// A tool call was refused.
    Refused,
}

/// Whether the sanitizer guards the value of a handle (`docs/concepts/sanitizer.md`, known values).
///
/// Serialised as `"guarded"` or `"too_short"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Guard {
    /// The matcher keeps fingerprints of the value and finds it at every door.
    Guarded,
    /// The value is shorter than the least that the matcher finds, so no door finds it, and the
    /// vault delivers it brokered alone.
    TooShort,
}

/// `secret.stored`: a value was stored under a handle in the vault of a node
/// (`docs/concepts/vault.md`, the vault).
///
/// `hive secrets add` wrote the value into its backend, and the daemon records the handle. No
/// field holds the value or any form of it. The actor is a person, another agent, a schedule or a
/// rule: who asked. The node is the envelope's, and the value never leaves it. Serialised as
/// `{"handle":"vault:client/reports-db","backend":"system","delivery":"helper",
/// "scope":{"projects":{"kind":"every"},"roles":{"kind":"every"},"nodes":{"kind":"every"}},
/// "guard":"guarded"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stored {
    /// The secret.
    pub handle: Handle,
    /// Where the value is kept.
    pub backend: Backend,
    /// How the value is delivered.
    pub delivery: Delivery,
    /// Who may use it.
    pub scope: Scope,
    /// Whether the sanitizer guards it.
    pub guard: Guard,
}

impl Kind for Stored {
    const NAME: &'static str = "secret.stored";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// Each list of the scope names at most its most, and none twice.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        scope_fits(&self.scope)
    }
}

/// `secret.rotated`: the value of a handle was replaced in its backend (`docs/concepts/vault.md`,
/// the vault).
///
/// The person rotated the value where it was issued, and `hive secrets rotated` stored the new
/// one. The handle, its backend, its delivery and its scope stay. The actor is a person, another
/// agent, a schedule or a rule: who asked. Serialised as
/// `{"handle":"vault:client/reports-db","guard":"guarded"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rotated {
    /// The secret.
    pub handle: Handle,
    /// Whether the sanitizer guards the new value.
    pub guard: Guard,
}

impl Kind for Rotated {
    const NAME: &'static str = "secret.rotated";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `secret.scoped`: who may use a handle changed (`docs/concepts/vault.md`, scope and audit).
///
/// The scope replaces the one before it whole. The actor is a person, another agent, a schedule or
/// a rule: who asked. Serialised as
/// `{"handle":"vault:client/reports-db",
/// "scope":{"projects":{"kind":"every"},"roles":{"kind":"every"},"nodes":{"kind":"every"}}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scoped {
    /// The secret.
    pub handle: Handle,
    /// Who may use it from now on.
    pub scope: Scope,
}

impl Kind for Scoped {
    const NAME: &'static str = "secret.scoped";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// Each list of the scope names at most its most, and none twice.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        scope_fits(&self.scope)
    }
}

/// `secret.removed`: a handle and its value were removed from the vault of a node
/// (`docs/concepts/vault.md`, the vault).
///
/// The actor is a person, another agent, a schedule or a rule: who asked. Serialised as
/// `{"handle":"vault:client/reports-db"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Removed {
    /// The secret.
    pub handle: Handle,
}

impl Kind for Removed {
    const NAME: &'static str = "secret.removed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;
}

/// A scope whose lists keep their rules, or [`EventError::Scope`].
fn scope_fits(scope: &Scope) -> Result<(), EventError> {
    if scope.fits() {
        Ok(())
    } else {
        Err(EventError::Scope)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::event::{Data, Event};
    use crate::strategy::{assert_covers, deny_reason, door, kinds_without_fields};

    const HANDLE: &str = r#"{"kind":"handle","handle":"vault:client/reports-db"}"#;
    const PATTERN: &str = r#"{"kind":"pattern","pattern":"aws-access-key","project":null}"#;
    const ITEM: &str = "019af463-8f9b-7007-8203-040506070809";

    #[test]
    fn a_change_to_the_vault_keeps_the_limits_of_its_scope() {
        let every = r#"{"kind":"every"}"#;
        // A list of the one named of each kind, as its place in the list makes it.
        type One = fn(usize) -> String;
        let role: One = |at| format!(r#""role-{at}""#);
        let id: One = |at| format!(r#""019af463-8f9b-7006-8203-0405060708{at:02x}""#);
        let list = |one: One, ats: &[usize]| {
            let named: Vec<String> = ats.iter().map(|at| one(*at)).collect();
            format!(r#"{{"kind":"only","only":[{}]}}"#, named.join(","))
        };
        let lists = ["projects", "roles", "nodes"];
        let scope = |at: &str, reach: &str| {
            let three: Vec<String> = lists
                .iter()
                .map(|name| {
                    let value = if *name == at { reach } else { every };
                    format!(r#""{name}":{value}"#)
                })
                .collect();
            format!("{{{}}}", three.join(","))
        };
        let stored = |scope: &str| {
            format!(
                r#"{{"handle":"vault:client/reports-db","backend":"file","delivery":"helper","scope":{scope},"guard":"guarded"}}"#
            )
        };
        let scoped =
            |scope: &str| format!(r#"{{"handle":"vault:client/reports-db","scope":{scope}}}"#);
        // The data of a kind around a scope.
        type Data<'a> = &'a dyn Fn(&str) -> String;
        let kinds: [(&str, Data<'_>); 2] = [("secret.stored", &stored), ("secret.scoped", &scoped)];
        let all: Vec<usize> = (0..64).collect();
        let over: Vec<usize> = (0..65).collect();
        for (kind, data) in kinds {
            for at in lists {
                let one = if at == "roles" { role } else { id };
                let fits = data(&scope(at, &list(one, &all)));
                round_trip(&text(EVENT, kind, &fits, PERSON, Depth::Installation));
                for (broken, why) in [
                    (list(one, &over), "65 named"),
                    (list(one, &[0, 1, 0]), "one named twice"),
                ] {
                    assert_eq!(
                        read(&text(
                            EVENT,
                            kind,
                            &data(&scope(at, &broken)),
                            PERSON,
                            Depth::Installation
                        ))
                        .err(),
                        Some(EventError::Scope),
                        "{kind} with {why} in the {at} of its scope is read. Keep the check of the scope in src/event/secret.rs and Scope::fits in src/handle/mod.rs"
                    );
                }
            }
        }
    }

    #[test]
    fn a_secret_is_named_by_its_handle_or_its_pattern_and_never_held() {
        let used = r#"{"handle":"vault:client/reports-db","delivery":"brokered","answered":null}"#;
        round_trip(&text(EVENT, "secret.used", used, "null", Depth::Turn));
        round_trip(&text(
            EVENT,
            "secret.used",
            used,
            PERSON,
            Depth::Installation,
        ));
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let by_agent = read(&text(EVENT, "secret.used", used, &agent, Depth::Turn));
        assert_eq!(by_agent.unwrap_err(), EventError::Actor);
        let by_nobody = read(&text(
            EVENT,
            "secret.used",
            used,
            "null",
            Depth::Installation,
        ));
        assert_eq!(by_nobody.unwrap_err(), EventError::NoActor);
        let person = format!(r#"{{"kind":"person","item":"{OTHER}"}}"#);
        for reason in [
            r#"{"kind":"project"}"#,
            r#"{"kind":"role"}"#,
            r#"{"kind":"node"}"#,
            r#"{"kind":"unknown"}"#,
            &person,
        ] {
            let denied = format!(r#"{{"handle":"vault:client/reports-db","reason":{reason}}}"#);
            round_trip(&text(EVENT, "secret.denied", &denied, "null", Depth::Turn));
            let outside = read(&text(
                EVENT,
                "secret.denied",
                &denied,
                "null",
                Depth::Installation,
            ));
            assert_eq!(outside.unwrap_err(), EventError::NoActor);
            let by_agent = read(&text(EVENT, "secret.denied", &denied, &agent, Depth::Turn));
            assert_eq!(by_agent.unwrap_err(), EventError::Actor);
        }
        let value = r#"{"handle":"AKIAIOSFODNN7EXAMPLE","delivery":"brokered","answered":null}"#;
        assert!(read(&text(EVENT, "secret.used", value, "null", Depth::Turn)).is_err());
        let exposed = format!(r#"{{"secret":{HANDLE},"harness_id":"toolu_01","tool":"Read"}}"#);
        // An exposure names the call whose result held the value, at least by its tool.
        let callless = format!(r#"{{"secret":{HANDLE},"harness_id":null}}"#);
        assert!(
            read(&text(
                EVENT,
                "secret.exposed",
                &callless,
                "null",
                Depth::Turn
            ))
            .is_err(),
            "secret.exposed without the tool of its call is read. An exposure names the call whose result held the value: keep `tool` a required field of Exposed in src/event/secret.rs"
        );
        round_trip(&text(
            EVENT,
            "secret.exposed",
            &exposed,
            "null",
            Depth::Turn,
        ));
        let by_person = read(&text(
            EVENT,
            "secret.exposed",
            &exposed,
            PERSON,
            Depth::Turn,
        ));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
    }

    #[test]
    fn a_use_and_a_denial_name_the_item_whose_answer_decided() {
        let used = format!(
            r#"{{"handle":"vault:client/reports-db","delivery":"helper","answered":"{OTHER}"}}"#
        );
        round_trip(&text(EVENT, "secret.used", &used, PERSON, Depth::Turn));
        let untagged = r#"{"handle":"vault:client/reports-db","reason":"node"}"#;
        assert!(read(&text(EVENT, "secret.denied", untagged, "null", Depth::Turn)).is_err());
        let nameless = r#"{"handle":"vault:client/reports-db","reason":{"kind":"person"}}"#;
        assert!(read(&text(EVENT, "secret.denied", nameless, "null", Depth::Turn)).is_err());
        assert_eq!(
            kinds_without_fields::<DenyReason>(),
            [
                "grant_revoked",
                "grant_unnamed",
                "node",
                "project",
                "role",
                "unknown"
            ]
            .into()
        );
        assert_covers(deny_reason());
    }

    /// A denial for a reason of the first version is written in it, byte for byte as before the
    /// second version came, and a denial of a grant in the second. Both read back. A text of the
    /// second version that the first holds, and a reason of a grant in the first, are refused, so
    /// that a denial has one stored form.
    #[test]
    fn a_denial_is_written_in_the_lowest_version_that_holds_it() {
        let denied =
            |reason: &str| format!(r#"{{"handle":"vault:client/reports-db","reason":{reason}}}"#);
        let first = |data: &str| text(EVENT, Denied::NAME, data, "null", Depth::Turn);
        let second = |data: &str| first(data).replace(r#""version":1,"#, r#""version":2,"#);
        let person = format!(r#"{{"kind":"person","item":"{OTHER}"}}"#);
        let old = [
            r#"{"kind":"project"}"#,
            r#"{"kind":"role"}"#,
            r#"{"kind":"node"}"#,
            r#"{"kind":"unknown"}"#,
            person.as_str(),
        ];
        for reason in old {
            let event = round_trip(&first(&denied(reason)));
            assert_eq!(
                event.data.version(),
                Version::FIRST,
                "a denial for {reason} is not written in the first version: Denied::version in src/event/secret.rs"
            );
            assert!(
                matches!(read(&second(&denied(reason))), Err(EventError::Data { .. })),
                "a denial for {reason} is read in the second version. A denial is written in the lowest version that holds it, and read only there: Denied::version"
            );
        }
        for (reason, made) in [
            (r#"{"kind":"grant_revoked"}"#, DenyReason::GrantRevoked {}),
            (r#"{"kind":"grant_unnamed"}"#, DenyReason::GrantUnnamed {}),
        ] {
            let event = round_trip(&second(&denied(reason)));
            assert_eq!(
                event.data.version(),
                SECOND,
                "a denial of a grant is not written in the second version: Denied::version in src/event/secret.rs"
            );
            let Data::SecretDenied(read_back) = &event.data else {
                panic!("a denial: {event:?}");
            };
            assert_eq!(read_back.reason, made);
            // Made by a node, a denial for a reason of the first version is the first version again.
            let mut again = event.clone().into_fields();
            again.data = Data::from(Denied {
                handle: read_back.handle.clone(),
                reason: DenyReason::Node {},
            });
            let again = Event::new(again).unwrap();
            assert_eq!(
                serde_json::to_string(&again).unwrap(),
                first(&denied(r#"{"kind":"node"}"#))
            );
            assert!(
                matches!(read(&first(&denied(reason))), Err(EventError::Data { .. })),
                "a denial of a grant is read in the first version, which has no reason of a grant: DenyReasonV1 in src/event/secret.rs"
            );
            let third = second(&denied(reason)).replace(r#""version":2,"#, r#""version":3,"#);
            assert!(matches!(read(&third), Err(EventError::LaterVersion)));
        }
    }

    /// The text of a door: one of a call names it, the other three name nothing more.
    fn door_text(door: &str) -> String {
        if ["tool_call", "connector_result", "harness_result"].contains(&door) {
            format!(r#"{{"kind":"{door}","harness_id":"toolu_01","tool":"Bash"}}"#)
        } else {
            format!(r#"{{"kind":"{door}"}}"#)
        }
    }

    #[test]
    fn the_sanitizer_does_at_each_door_what_the_door_allows() {
        let caught = |secret: &str, door: &str, action: &str| {
            let data = format!(
                r#"{{"secret":{secret},"door":{},"action":"{action}"}}"#,
                door_text(door)
            );
            read(&text(EVENT, "secret.caught", &data, "null", Depth::Turn))
        };
        for secret in [HANDLE, PATTERN] {
            round_trip(
                &serde_json::to_string(&caught(secret, "typed_prompt", "held").unwrap()).unwrap(),
            );
            round_trip(
                &serde_json::to_string(&caught(secret, "tool_call", "refused").unwrap()).unwrap(),
            );
            assert_eq!(
                caught(secret, "typed_prompt", "refused").unwrap_err(),
                EventError::Door
            );
            assert_eq!(
                caught(secret, "tool_call", "held").unwrap_err(),
                EventError::Door
            );
        }
        for door in ["composed", "connector_result", "harness_result", "stored"] {
            assert!(caught(HANDLE, door, "replaced").is_ok());
            assert!(caught(PATTERN, door, "masked").is_ok());
            assert_eq!(
                caught(HANDLE, door, "masked").unwrap_err(),
                EventError::Match
            );
            assert_eq!(
                caught(PATTERN, door, "replaced").unwrap_err(),
                EventError::Match
            );
            assert_eq!(caught(HANDLE, door, "held").unwrap_err(), EventError::Door);
        }
        assert_eq!(
            caught(HANDLE, "tool_call", "replaced").unwrap_err(),
            EventError::Door
        );
    }

    #[test]
    fn what_passed_unchecked_names_a_door_that_lets_it_pass() {
        let passed = |door: &str, secret: &str, event: &str| {
            let door = door_text(door);
            let data = format!(r#"{{"door":{door},"secret":{secret},"event":{event}}}"#);
            text(EVENT, "secret.passed", &data, "null", Depth::Turn)
        };
        let event = format!(r#""{OTHER}""#);
        for door in ["typed_prompt", "stored"] {
            round_trip(&passed(door, "null", "null"));
            round_trip(&passed(door, HANDLE, "null"));
            round_trip(&passed(door, PATTERN, &event));
        }
        for door in [
            "composed",
            "tool_call",
            "connector_result",
            "harness_result",
        ] {
            assert!(read(&passed(door, HANDLE, "null")).is_err(), "{door}");
        }
        let nothing_found = read(&passed("stored", "null", &event));
        assert_eq!(nothing_found.unwrap_err(), EventError::Match);
    }

    #[test]
    fn a_search_names_the_event_that_it_ends_and_counts_what_it_found() {
        let searched = |data: &str, actor: &str, depth: Depth| {
            text(EVENT, "secret.searched", data, actor, depth)
        };
        let data = format!(r#"{{"passed":"{OTHER}","found":0}}"#);
        for found in ["0", "3"] {
            let data = data.replace(":0}", &format!(":{found}}}"));
            round_trip(&searched(&data, "null", Depth::Installation));
        }
        // It is of the whole log, so it names no session, and nobody asked for it.
        assert!(read(&searched(&data, "null", Depth::Session)).is_err());
        assert!(read(&searched(&data, PERSON, Depth::Installation)).is_err());
        for wrong in [
            data.replace(&format!(r#""{OTHER}""#), "null"),
            data.replace(r#""found":0"#, r#""found":-1"#),
            data.replace(r#","found":0"#, ""),
            data.replace('}', r#","text":"an invented one"}"#),
        ] {
            assert!(
                read(&searched(&wrong, "null", Depth::Installation)).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_person_alone_allows_what_a_pattern_finds() {
        let allowed = |data: &str, actor: &str| {
            text(EVENT, "secret.allowed", data, actor, Depth::Installation)
        };
        let data = r#"{"pattern":"aws-access-key","project":null,"within":null}"#;
        round_trip(&allowed(data, PERSON));
        let named = data.replace("null", &format!(r#""{OTHER}""#));
        round_trip(&allowed(&named, PERSON));
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        assert_eq!(read(&allowed(data, &agent)).unwrap_err(), EventError::Actor);
        assert_eq!(
            read(&allowed(data, "null")).unwrap_err(),
            EventError::NoActor
        );
        // A handle is never allowed, and nor is a text.
        let handle = data.replace("aws-access-key", "vault:client/reports-db");
        assert!(read(&allowed(&handle, PERSON)).is_err());
        let told = data.replace("}", r#","text":"an invented one"}"#);
        assert!(read(&allowed(&told, PERSON)).is_err());
    }

    #[test]
    fn a_person_alone_allows_a_file_and_the_event_holds_no_path() {
        let allowed = |data: &str, actor: &str, depth: Depth| {
            text(EVENT, "secret.file_allowed", data, actor, depth)
        };
        let data = format!(r#"{{"project":"{OTHER}","answered":"{ITEM}"}}"#);
        round_trip(&allowed(&data, PERSON, Depth::Installation));
        // An agent, and so a session, says no such thing, and neither does nobody.
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        assert_eq!(
            read(&allowed(&data, &agent, Depth::Installation)).unwrap_err(),
            EventError::Actor
        );
        assert_eq!(
            read(&allowed(&data, "null", Depth::Installation)).unwrap_err(),
            EventError::NoActor
        );
        assert!(read(&allowed(&data, PERSON, Depth::Session)).is_err());
        // It is of one project and of one question, and names no path.
        for wrong in [
            data.replace(&format!(r#""{OTHER}""#), "null"),
            data.replace(&format!(r#""{ITEM}""#), "null"),
            format!(r#"{{"project":"{OTHER}"}}"#),
            format!(r#"{{"answered":"{ITEM}"}}"#),
            data.replace('}', r#","path":"/srv/shop/.env.test"}"#),
        ] {
            let said = read(&allowed(&wrong, PERSON, Depth::Installation));
            assert!(said.is_err(), "{wrong}");
        }
    }

    #[test]
    fn an_allowance_that_ended_names_the_event_of_the_yes_and_nobody() {
        let ended = |data: &str, actor: &str, depth: Depth| {
            text(EVENT, "secret.allowance_ended", data, actor, depth)
        };
        let data = format!(r#"{{"allowed":"{OTHER}"}}"#);
        round_trip(&ended(&data, "null", Depth::Installation));
        // It is of a file and of no session, and a file does not say who changed it.
        assert!(read(&ended(&data, "null", Depth::Session)).is_err());
        assert!(read(&ended(&data, PERSON, Depth::Installation)).is_err());
        for wrong in [
            data.replace(&format!(r#""{OTHER}""#), "null"),
            "{}".to_owned(),
            data.replace('}', r#","text":"an invented one"}"#),
        ] {
            assert!(
                read(&ended(&wrong, "null", Depth::Installation)).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_door_of_a_call_names_the_call_and_the_others_nothing() {
        for door in [
            "composed",
            "typed_prompt",
            "tool_call",
            "connector_result",
            "harness_result",
            "stored",
        ] {
            let text = door_text(door);
            let read: Door = serde_json::from_str(&text).unwrap();
            assert_eq!(serde_json::to_string(&read).unwrap(), text);
        }
        let unnamed = r#"{"kind":"tool_call","harness_id":null,"tool":"Bash"}"#;
        assert!(serde_json::from_str::<Door>(unnamed).is_ok());
        for refused in [
            r#""tool_call""#,
            r#"{"kind":"tool_call","harness_id":"toolu_01"}"#,
            r#"{"kind":"composed","tool":"Bash"}"#,
            r#"{"kind":"stored","harness_id":"toolu_01","tool":"Bash"}"#,
        ] {
            assert!(serde_json::from_str::<Door>(refused).is_err(), "{refused}");
        }
        assert_eq!(
            kinds_without_fields::<Door>(),
            ["composed", "stored", "typed_prompt"].into()
        );
        assert_covers(door());
    }
}
