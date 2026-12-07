//! The secret family: a secret was used, a secret's value was caught at a door, a secret's value
//! was exposed (`docs/concepts/vault.md`, `docs/concepts/sanitizer.md`).
//!
//! An event names a secret by its handle, or by the name of the pattern that found a value no
//! handle covers, and never holds the value. A handle is no free text, so a value that does not
//! read as a handle is refused. Only Hive writes these kinds, the broker and the sanitizer, and
//! none of them has a key.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::handle::{Handle, SecretRef};

/// `secret.used`: the vault delivered a secret for a use (`docs/concepts/vault.md`, scope).
///
/// Who used it is the envelope's agent, so an agent is never the actor. A person, a schedule or a
/// rule that asked for it is the actor, and none where Hive delivered it at a session's start. A
/// use outside any run has no agent, so it names who asked. The node it was delivered on is the
/// envelope's node. Serialised as `{"handle":"vault:client/reports-db","delivery":"brokered"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Used {
    /// The secret.
    pub handle: Handle,
    /// How the value was delivered.
    pub delivery: Delivery,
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
/// The handle is outside its scope for the project, the role or the node of the use, or no handle
/// of that name exists. Who asked is as for `secret.used`. Serialised as
/// `{"handle":"vault:client/reports-db","reason":"node"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Denied {
    /// The handle that was asked for.
    pub handle: Handle,
    /// Why the vault refused it.
    pub reason: DenyReason,
}

impl Kind for Denied {
    const NAME: &'static str = "secret.denied";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        asked_by(event)
    }
}

/// Why the vault refused a handle.
///
/// Serialised as `"project"`, `"role"`, `"node"` or `"unknown"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DenyReason {
    /// The handle's scope does not cover the project of the use.
    Project,
    /// The handle's scope does not cover the role of the agent.
    Role,
    /// The handle's scope does not cover the node.
    Node,
    /// The vault holds no handle of that name.
    Unknown,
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
/// What it may do differs from door to door (`docs/concepts/sanitizer.md`, the doors): a typed
/// prompt is held, a tool call is refused, and the other doors rewrite the text. A rewrite replaces
/// a known value by its handle and masks a value that a pattern found. The sanitizer is code and
/// names no actor. The agent and the run are the envelope's. Serialised as
/// `{"secret":{"kind":"pattern","pattern":"aws-access-key"},"door":"tool_call","action":"refused"}`.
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
            Door::TypedPrompt => self.action == Action::Held,
            Door::ToolCall => self.action == Action::Refused,
            Door::Composed | Door::ConnectorResult | Door::HarnessResult | Door::Stored => {
                matches!(self.action, Action::Replaced | Action::Masked)
            }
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
/// That door is the only one where it happens, so the event names no door. The sanitizer records
/// it, keeps the value out of what Hive stores, and raises a needs-you item that names the handle
/// to rotate. Serialised as `{"secret":{"kind":"handle","handle":"vault:client/reports-db"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Exposed {
    /// The secret, by its handle or by the pattern that found it.
    pub secret: SecretRef,
}

impl Kind for Exposed {
    const NAME: &'static str = "secret.exposed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// The six doors of the sanitizer (`docs/concepts/sanitizer.md`).
///
/// Serialised as `"composed"`, `"typed_prompt"`, `"tool_call"`, `"connector_result"`,
/// `"harness_result"` or `"stored"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Door {
    /// Text Hive puts together: a brief, a handoff, a pack, a message between agents, an answer.
    Composed,
    /// A prompt the person types into a harness.
    TypedPrompt,
    /// A tool call about to run.
    ToolCall,
    /// A result from a connector's tool, in the tool gateway.
    ConnectorResult,
    /// A result from a harness's own tool, where a hook may rewrite it.
    HarnessResult,
    /// What Hive stores and publishes.
    Stored,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, PERSON, read, round_trip, text};

    const HANDLE: &str = r#"{"kind":"handle","handle":"vault:client/reports-db"}"#;
    const PATTERN: &str = r#"{"kind":"pattern","pattern":"aws-access-key"}"#;

    #[test]
    fn a_secret_is_named_by_its_handle_or_its_pattern_and_never_held() {
        let used = r#"{"handle":"vault:client/reports-db","delivery":"brokered"}"#;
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
        for reason in ["project", "role", "node", "unknown"] {
            let denied = format!(r#"{{"handle":"vault:client/reports-db","reason":"{reason}"}}"#);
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
        let value = r#"{"handle":"AKIAIOSFODNN7EXAMPLE","delivery":"brokered"}"#;
        assert!(read(&text(EVENT, "secret.used", value, "null", Depth::Turn)).is_err());
        let exposed = format!(r#"{{"secret":{HANDLE}}}"#);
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
    fn the_sanitizer_does_at_each_door_what_the_door_allows() {
        let caught = |secret: &str, door: &str, action: &str| {
            let data = format!(r#"{{"secret":{secret},"door":"{door}","action":"{action}"}}"#);
            read(&text(EVENT, "secret.caught", &data, "null", Depth::Turn))
        };
        for secret in [HANDLE, PATTERN] {
            round_trip(
                &serde_json::to_string(&caught(secret, "typed_prompt", "held").unwrap()).unwrap(),
            );
            assert!(caught(secret, "tool_call", "refused").is_ok());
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
}
