//! The agent family: an agent started, an agent finished.
//!
//! The envelope's agent is the agent the event is about, and the envelope's run is the run it
//! works on. The time it started or finished is the envelope's time.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::body::BodyRef;
use crate::id::AgentId;
use crate::name::{AgentName, WorkflowStepName};
use crate::spine::{Agent, AgentFields, AgentOutcome, AgentRole, Hosting};

/// `agent.started`: an agent began, started by its parent, by a step of the run's workflow, or by
/// the run itself.
///
/// The agent is not its own parent, names at most one of a parent and a step, and an in-session
/// worker has a parent. The actor is who started it where someone did. An agent as the actor is
/// the parent, which asked for a worker: an agent names its parent and nobody else.
///
/// The kind has no key. Hive writes the start of an agent that it launched. The start of an agent
/// that Hive made up around a session started by hand, or of a worker that a harness reported, is
/// written by one source for its occurrence: the one that the adapter of the harness names. Its id
/// is derived from the session (`AgentId::derived`, `AgentId::worker`). Serialised as
/// `{"parent":"<id>","step":null,"name":"developer-2","role":{"kind":"role","role":"developer"},"hosting":"own_session","brief":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Started {
    /// The agent that started this one, or `None` where a step or the run itself started it.
    pub parent: Option<AgentId>,
    /// The step of the run's workflow that started the agent.
    pub step: Option<WorkflowStepName>,
    /// The agent's name within its run, such as `developer-2`. It stays across rotations.
    pub name: AgentName,
    /// The role the agent was started in, or `None` where nothing gave it one.
    pub role: Option<AgentRole>,
    /// Whether the agent's sessions are hosted inside its parent's harness session or are its own.
    pub hosting: Hosting,
    /// What the agent starts from, as a body: goal, scope, constraints, definition of done and
    /// references. `None` where Hive did not write it, as for an agent of a session started by hand.
    pub brief: Option<BodyRef>,
}

impl Kind for Started {
    const NAME: &'static str = "agent.started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Agent, Depth::Agent);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// The rules of an agent that one event carries, held by making the agent it starts, and an
    /// agent as the actor that is its parent.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let (Some(run), Some(id)) = (event.run, event.agent) else {
            return Err(EventError::TooShallow);
        };
        if let Some(Actor::Agent { agent }) = &event.actor
            && self.parent != Some(*agent)
        {
            return Err(EventError::Actor);
        }
        Agent::new(AgentFields {
            id,
            run,
            parent: self.parent,
            step: self.step.clone(),
            name: self.name.clone(),
            role: self.role.clone(),
            hosting: self.hosting,
            end: None,
        })?;
        Ok(())
    }
}

/// `agent.finished`: an agent ended, done, stopped or closed (`docs/concepts/agent.md`, the outer
/// loop).
///
/// An agent that is done said so and the check behind it held. An agent that was stopped names
/// who stopped it, such as a person, or a rule for a budget that ran out; any of the four kinds of
/// actor may stop an agent. An agent that was closed, its run closed while it was idle, ended by
/// nobody's act and names no actor.
///
/// The kind has no key: Hive writes it, or for an agent that Hive made up around what a harness
/// reported, one source for its occurrence, the one that the adapter of the harness names.
///
/// No event takes an end back on its own. A session of the agent that goes on, by
/// `session.resumed` or by a later generation, takes back the agent's end and its run's: the
/// projection takes them back, and this event stays in the log as it was. Serialised as
/// `{"outcome":"done"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finished {
    /// How the agent ended.
    pub outcome: AgentOutcome,
}

impl Kind for Finished {
    const NAME: &'static str = "agent.finished";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Agent, Depth::Agent);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// An agent closed with its run ended by nobody's act, and names no actor. One that was
    /// stopped names who stopped it.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match (self.outcome, &event.actor) {
            (AgentOutcome::Closed, Some(_)) => Err(EventError::Actor),
            (AgentOutcome::Stopped, None) => Err(EventError::NoActor),
            _ => Ok(()),
        }
    }
}

/// `agent.message_sent`: the envelope's agent sent a typed message to another agent
/// (`docs/concepts/agent.md`, messages).
///
/// Agents talk through typed messages, not free text, so the type is a fact and what the message
/// says is a body. The sender is the envelope's agent and names no actor. Whether the type fits the
/// direction, up from a worker or down from its coordinator, needs the tree, which this event does
/// not hold, and is a finding of the projection. Hive carries the message and writes the kind,
/// which has no key, and the message is where Hive says who prompted the turn of the agent it
/// reaches. Serialised as `{"to":"<id>","message":"blocked","body":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MessageSent {
    /// The agent the message is for.
    pub to: AgentId,
    /// The type of the message.
    pub message: MessageType,
    /// What it says, as a body, or `None` where the type says it all.
    pub body: Option<BodyRef>,
}

impl Kind for MessageSent {
    const NAME: &'static str = "agent.message_sent";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Agent, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// An agent sends its messages to another agent.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if event.agent == Some(self.to) {
            return Err(EventError::Message);
        }
        Ok(())
    }
}

/// The types of a message between agents. A worker sends `started`, `milestone`, `question`,
/// `blocked` and `done` to its coordinator, and a coordinator sends `answer`, `nudge`, `pause`,
/// `resume`, `stop` and `rotate` to a worker. Serialised as those words.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MessageType {
    /// The worker started.
    Started,
    /// The worker reached a milestone.
    Milestone,
    /// The worker asks.
    Question,
    /// The worker cannot go on.
    Blocked,
    /// The worker says it is done.
    Done,
    /// The coordinator answers.
    Answer,
    /// The coordinator nudges.
    Nudge,
    /// The coordinator pauses the worker.
    Pause,
    /// The coordinator lets the worker go on.
    Resume,
    /// The coordinator stops the worker.
    Stop,
    /// The coordinator rotates the worker.
    Rotate,
}

impl MessageType {
    /// Whether a worker sends it to its coordinator, and not the other way.
    pub const fn is_up(self) -> bool {
        matches!(
            self,
            Self::Started | Self::Milestone | Self::Question | Self::Blocked | Self::Done
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::spine::SpineError;

    #[test]
    fn a_message_is_typed_and_goes_to_another_agent() {
        let sent = |to: &str, message: &str, actor: &str| {
            let data = format!(r#"{{"to":"{to}","message":"{message}","body":null}}"#);
            read(&text(
                EVENT,
                "agent.message_sent",
                &data,
                actor,
                Depth::Turn,
            ))
        };
        for message in [
            "started",
            "milestone",
            "question",
            "blocked",
            "done",
            "answer",
        ] {
            round_trip(&serde_json::to_string(&sent(OTHER, message, "null").unwrap()).unwrap());
        }
        for message in ["nudge", "pause", "resume", "stop", "rotate"] {
            assert!(sent(OTHER, message, "null").is_ok());
        }
        assert_eq!(
            sent(AGENT, "done", "null").unwrap_err(),
            EventError::Message
        );
        assert_eq!(sent(OTHER, "done", PERSON).unwrap_err(), EventError::Actor);
        assert!(sent(OTHER, "hello", "null").is_err());
    }

    const BRIEF: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn started(parent: &str, step: &str, hosting: &str) -> Result<(), EventError> {
        let data = format!(
            r#"{{"parent":{parent},"step":{step},"name":"developer-2","role":null,"hosting":"{hosting}","brief":null}}"#
        );
        read(&text(EVENT, "agent.started", &data, "null", Depth::Agent)).map(|_| ())
    }

    #[test]
    fn an_agent_started_is_written_with_its_place_in_the_tree() {
        let by_parent = format!(
            r#"{{"parent":"{OTHER}","step":null,"name":"developer-2","role":{{"kind":"role","role":"developer"}},"hosting":"in_session","brief":"{BRIEF}"}}"#
        );
        let actor = format!(r#"{{"kind":"agent","agent":"{OTHER}"}}"#);
        round_trip(&text(
            EVENT,
            "agent.started",
            &by_parent,
            &actor,
            Depth::Agent,
        ));
        let reported = r#"{"parent":null,"step":"review","name":"reviewer","role":{"kind":"reported","name":"Code Reviewer"},"hosting":"own_session","brief":null}"#;
        round_trip(&text(
            EVENT,
            "agent.started",
            reported,
            "null",
            Depth::Agent,
        ));
        for outcome in ["done", "stopped"] {
            let data = format!(r#"{{"outcome":"{outcome}"}}"#);
            round_trip(&text(EVENT, "agent.finished", &data, PERSON, Depth::Agent));
        }
        let closed = r#"{"outcome":"closed"}"#;
        round_trip(&text(EVENT, "agent.finished", closed, "null", Depth::Agent));
        let by_person = read(&text(EVENT, "agent.finished", closed, PERSON, Depth::Agent));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
        let stopped = r#"{"outcome":"stopped"}"#;
        let by_nobody = read(&text(
            EVENT,
            "agent.finished",
            stopped,
            "null",
            Depth::Agent,
        ));
        assert_eq!(by_nobody.unwrap_err(), EventError::NoActor);
    }

    #[test]
    fn an_agent_as_the_actor_of_an_agent_started_is_its_parent() {
        let data = |parent: &str| {
            format!(
                r#"{{"parent":{parent},"step":null,"name":"developer-2","role":null,"hosting":"own_session","brief":null}}"#
            )
        };
        let by = |agent: &str| format!(r#"{{"kind":"agent","agent":"{agent}"}}"#);
        let started = |data: &str, actor: &str| {
            read(&text(EVENT, "agent.started", data, actor, Depth::Agent)).map(|_| ())
        };
        let parent = format!(r#""{OTHER}""#);
        assert_eq!(started(&data(&parent), &by(OTHER)), Ok(()));
        assert_eq!(started(&data(&parent), PERSON), Ok(()));
        assert_eq!(started(&data(&parent), &by(AGENT)), Err(EventError::Actor));
        assert_eq!(started(&data("null"), &by(OTHER)), Err(EventError::Actor));
    }

    #[test]
    fn an_agent_started_keeps_the_rules_of_the_agent_it_starts() {
        let parent = format!(r#""{OTHER}""#);
        assert_eq!(started(&parent, "null", "own_session"), Ok(()));
        assert_eq!(started("null", "null", "own_session"), Ok(()));
        let spine = |error| Err(EventError::Spine(error));
        assert_eq!(
            started(&parent, r#""review""#, "own_session"),
            spine(SpineError::ParentAndStep)
        );
        assert_eq!(
            started("null", "null", "in_session"),
            spine(SpineError::InSessionRoot)
        );
        let own = format!(r#""{AGENT}""#);
        assert_eq!(
            started(&own, "null", "own_session"),
            spine(SpineError::OwnParent)
        );
    }
}
