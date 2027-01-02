//! The agent family: an agent started, an agent finished.
//!
//! The envelope's agent is the agent the event is about, and the envelope's run is the run it
//! works on. The time it started or finished is the envelope's time.
//!
//! The start and the end of an agent are keyed by their occurrence. The start and the end of a
//! worker that a harness started and reported with an id of its own name the worker as the harness
//! does ([`Worker`]), and their ids are derived from it, so that a start or an end seen twice, as
//! an input that a hook sends again or through two sources, is one event. Those of an agent that
//! Hive started name no worker and have made ids.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::kind::{read_kind, sealed};
use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::body::BodyRef;
use crate::id::{AgentId, ExternalId, SessionId};
use crate::name::{AgentName, TemplateName};
use crate::spine::{Agent, AgentFields, AgentOutcome, AgentRole, Hosting, StepInstance};

/// A worker as the harness that started it names it: the session that the harness reported it in,
/// and the harness's own id of it, such as the `agent_id` of a sub-agent of Claude Code.
///
/// The two are the key of the start and of the end of the worker. The id of the event is derived
/// from that session, the kind and the harness's id ([`EventKey`](super::EventKey)), and the
/// agent's id from the same session and id ([`AgentId::worker`]): a writer refuses a start or an
/// end of a worker under another agent. Serialised as
/// `{"session":"<id>","harness_id":"a3f9c2e17b6d04e58"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Worker {
    /// Hive's id of the session that the harness reported the worker in.
    pub session: SessionId,
    /// The harness's own id of the worker.
    pub harness_id: ExternalId,
}

impl Worker {
    /// The rule of a writer: an event of a worker is about the agent derived from it.
    fn check_agent(worker: Option<&Self>, event: &EventFields) -> Result<(), EventError> {
        match worker {
            Some(worker)
                if event.agent != Some(AgentId::worker(worker.session, &worker.harness_id)) =>
            {
                Err(EventError::Worker)
            }
            _ => Ok(()),
        }
    }
}

/// `agent.started`: an agent began, started by its parent, by a step of the run's workflow, by a
/// template, or by the run itself.
///
/// The agent is not its own parent, names at most one of a parent, a step and a template, and an
/// in-session worker has a parent. The actor is none, a person, another agent, a schedule or a
/// rule: who started it, where someone did. An agent as the actor is the parent, which asked for a
/// worker: an agent names its parent and nobody else.
///
/// An agent that a template started, at the agent rung of its ladder (`docs/concepts/template.md`),
/// sits in the run that the template acts on. A use that acts on no single run, such as a
/// diagnosis over many runs or a pass of the optimizer, sits in a run of its own that names no
/// shape. This event's `template` is the source of that link, and `template.ran.agent` joins a use
/// of the template to the agent, so that the use is priced. A session of such an agent that goes
/// on takes back the agent's end and never its run's.
///
/// The kind is keyed by its occurrence. The start of a worker that a harness started and reported
/// names the worker as the harness does (`worker`), and its id is derived from that key, so that
/// every source that sees the start writes one event, and a hook sent again writes nothing new.
/// The agent's id is derived from the same key (`AgentId::worker`). Hive writes the start of an
/// agent that it launched, and the ingest of the home the start of the agent that Hive made up
/// around a session started by hand, once, from the source `hive`, with the start of its run and
/// right before the start of the session, whose id is derived from the session
/// (`AgentId::derived`). Neither names a worker, and each has a made id, as a kind keyed by its
/// occurrence has where the harness gives no id of it. Serialised as
/// `{"parent":"<id>","step":null,"template":null,"name":"developer-2","role":{"kind":"role","role":"developer"},"hosting":"own_session","brief":"sha256:...","worker":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Started {
    /// The agent that started this one, or `None` where a step, a template or the run itself
    /// started it.
    pub parent: Option<AgentId>,
    /// The instance of the step of the run's workflow that started the agent: the step, its visit
    /// and its item, or `None` where something else started it.
    pub step: Option<StepInstance>,
    /// The template whose agent rung started the agent, or `None` where something else started
    /// it. This start stands for which template started the agent, and the use of the template
    /// (`template.ran`) names the agent to join to it; a reader of both events reports a
    /// difference.
    pub template: Option<TemplateName>,
    /// The agent's name within its run, such as `developer-2`. It stays across rotations.
    pub name: AgentName,
    /// The role the agent was started in, or `None` where nothing gave it one.
    pub role: Option<AgentRole>,
    /// Whether the agent's sessions are hosted inside its parent's harness session or are its own.
    pub hosting: Hosting,
    /// What the agent starts from, as a body: goal, scope, constraints, definition of done and
    /// references. `None` where Hive did not write it, as for an agent of a session started by hand.
    ///
    /// For the root agent of a planned run the lines of the brief of `plan.checked` are the
    /// source, and this body is composed from them. It is never read back into them.
    pub brief: Option<BodyRef>,
    /// The worker as the harness that started it names it, the key of this start, or `None` for
    /// an agent that Hive started.
    pub worker: Option<Worker>,
}

impl Kind for Started {
    const NAME: &'static str = "agent.started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Agent, Depth::Agent);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.worker.as_ref().map(|worker| &worker.harness_id)
    }

    fn key_session(&self) -> Option<SessionId> {
        self.worker.as_ref().map(|worker| worker.session)
    }

    /// The start of a worker is about the agent derived from it.
    fn check_making(&self, event: &EventFields) -> Result<(), EventError> {
        Worker::check_agent(self.worker.as_ref(), event)
    }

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
            template: self.template.clone(),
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
/// An agent that is done said so and the check behind it held. The actor is none, a person, an
/// agent, a schedule or a rule. Where its `outcome` is `done`, the actor is none, a person, an
/// agent, a schedule or a rule. Where its `outcome` is `stopped`, the actor is none, a person, an
/// agent, a schedule or a rule: who stopped it, such as a rule for a budget that ran out, and none
/// only where its `stopped_by` says that nobody knows. Where its `outcome` is `closed`, the actor
/// is none: its run closed while it was idle, and it ended by nobody's act.
///
/// A harness can say that a worker of it was stopped and not by whom. The second version says that
/// (`stopped_by`), of such a worker alone. Where its `stopped_by` is `unknown`, the actor is none:
/// it may have been the person, a rule or an agent, and whoever shows the end says that nobody knows
/// and puts nobody there. The end of an agent that Hive started always names who stopped it. Every
/// other end is written in the first version, byte for byte as before the second.
///
/// No writer makes the end of a stopped worker of a harness that names its actor. Of the texts of one
/// id the store holds the one of the latest version, before it asks the source, so the second version,
/// which knows less, would take the place of such an end in the first, whoever wrote it. Who knows who
/// stopped a worker writes it in a version after the second, which comes with its first writer, so that
/// the later version is always the one that knows more. Such an end in the first version is read as it
/// stands.
///
/// One source can say that a worker is done and another that it was stopped, such as the hook and the
/// stream of one session. Then the stop is held, by its version as by the order of those two sources,
/// which is true of a worker that went on after it was done and was then stopped. A worker has one end
/// under its id, so the stop is held as well where the worker was stopped, went on under its id and was
/// then done. Whoever writes the second version has to settle that case.
///
/// The kind is keyed by its occurrence, as the start is. The end of a worker that a harness
/// reported names the worker as the start does (`worker`), and its id is derived from that key, so
/// that a hook sent again writes nothing new. Hive writes the end of an agent that it started,
/// with no worker and a made id.
///
/// No event takes an end back on its own. A session of the agent that goes on, by
/// `session.resumed` or by a later generation, takes back the agent's end and its run's, and only
/// the agent's where a template started the agent: the projection takes them back, and this event
/// stays in the log as it was. Serialised as
/// `{"outcome":"done","worker":null}`, and in the second version as
/// `{"outcome":"stopped","worker":{"session":"<id>","harness_id":"a11"},"stopped_by":"unknown"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finished {
    /// How the agent ended.
    pub outcome: AgentOutcome,
    /// The worker as the harness that started it names it, the key of this end, or `None` for an
    /// agent that Hive started.
    pub worker: Option<Worker>,
    /// That nobody knows who stopped it, or `None` where the actor says who did, or where nobody
    /// stopped it. It stands only in the second version, which this build writes for an end that has
    /// it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "StoppedBy")]
    pub stopped_by: Option<StoppedBy>,
}

/// What a harness that says that its worker was stopped says of who did it. Serialised as
/// `"unknown"`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StoppedBy {
    /// The harness does not say who, so nobody knows.
    Unknown,
}

/// The second version of `agent.finished`, which says that nobody knows who stopped a worker.
const SECOND: Version = match Version::new(2) {
    Some(version) => version,
    None => Version::FIRST,
};

impl Finished {
    /// An end with this outcome, of the worker that a harness reported, or of an agent that Hive started
    /// where there is none. No event is made of a worker that was stopped by this one
    /// ([`Finished::stopped_by_unknown`]).
    ///
    /// Who makes an end makes it here and not by its fields, so that a later version of the kind adds a
    /// field without a change to them.
    pub const fn of(outcome: AgentOutcome, worker: Option<Worker>) -> Self {
        Self {
            outcome,
            worker,
            stopped_by: None,
        }
    }

    /// The end of a worker that was stopped, where its harness does not say by whom.
    pub const fn stopped_by_unknown(worker: Worker) -> Self {
        Self {
            outcome: AgentOutcome::Stopped,
            worker: Some(worker),
            stopped_by: Some(StoppedBy::Unknown),
        }
    }
}

impl Kind for Finished {
    const NAME: &'static str = "agent.finished";
    const VERSION: Version = SECOND;
    const OLDEST: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Agent, Depth::Agent);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.worker.as_ref().map(|worker| &worker.harness_id)
    }

    fn key_session(&self) -> Option<SessionId> {
        self.worker.as_ref().map(|worker| worker.session)
    }

    /// The end of a worker is about the agent derived from it. That of a stopped worker names nobody
    /// who stopped it: the second version of the same end would take its place.
    fn check_making(&self, event: &EventFields) -> Result<(), EventError> {
        Worker::check_agent(self.worker.as_ref(), event)?;
        let stopped = self.worker.is_some() && self.outcome == AgentOutcome::Stopped;
        if stopped && self.stopped_by.is_none() {
            return Err(EventError::StoppedBy);
        }
        Ok(())
    }

    /// An agent closed with its run ended by nobody's act, and names no actor. One that was
    /// stopped names who stopped it, or is a worker of a harness that does not say who did.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match (self.stopped_by, self.outcome, &event.actor) {
            (Some(StoppedBy::Unknown), AgentOutcome::Stopped, None) if self.worker.is_some() => {
                Ok(())
            }
            (Some(StoppedBy::Unknown), _, _) => Err(EventError::StoppedBy),
            (None, AgentOutcome::Closed, Some(_)) => Err(EventError::Actor),
            (None, AgentOutcome::Stopped, None) => Err(EventError::NoActor),
            (None, _, _) => Ok(()),
        }
    }

    /// The second version for an end that says that nobody knows who stopped it, and the first for
    /// every other.
    fn version(&self) -> Version {
        if self.stopped_by.is_none() {
            Version::FIRST
        } else {
            SECOND
        }
    }

    /// The second version says that nobody knows who stopped it, and always of a worker that was
    /// stopped, as this build writes it for such an end alone.
    fn schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut schema = Self::json_schema(generator);
        if let Some(required) = schema
            .get_mut("required")
            .and_then(serde_json::Value::as_array_mut)
        {
            required.extend(["worker".into(), "stopped_by".into()]);
        }
        let properties = schema.get_mut("properties");
        if let Some(properties) = properties.and_then(serde_json::Value::as_object_mut) {
            let stopped = serde_json::json!({
                "description": "How the agent ended: it was stopped.",
                "type": "string",
                "const": "stopped",
            });
            properties.insert("outcome".to_owned(), stopped);
            let either = (properties.get_mut("worker"))
                .and_then(|worker| worker.get_mut("anyOf"))
                .and_then(serde_json::Value::as_array_mut);
            if let Some(either) = either {
                either.retain(|one| one.get("type").is_none_or(|of| of != "null"));
            }
        }
        schema
    }

    /// The first version, which this build writes for every other end.
    fn older_schemas(
        generator: &mut schemars::SchemaGenerator,
    ) -> Vec<(Version, schemars::Schema)> {
        vec![(Version::FIRST, FinishedV1::json_schema(generator))]
    }

    /// The first version: it says nothing of an actor that nobody knows.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: FinishedV1 = read_kind(version, data)?;
        Ok(Self::of(old.outcome, old.worker))
    }
}

/// The first version of `agent.finished`, which this build writes for every end but that of a worker
/// of which nobody knows who stopped it, and reads through the upcast of the second. Serialised as
/// `{"outcome":"done","worker":null}`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FinishedV1 {
    /// How the agent ended.
    outcome: AgentOutcome,
    /// The worker as the harness that started it names it, the key of this end, or `None` for an
    /// agent that Hive started.
    worker: Option<Worker>,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for FinishedV1 {}

impl Kind for FinishedV1 {
    const NAME: &'static str = Finished::NAME;
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = Finished::DEPTH;
    const WHO: Who = Finished::WHO;
    const KEYING: Keying = Finished::KEYING;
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
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, made, read, round_trip, text};
    use crate::event::{EventId, EventKey, KindName};
    use crate::schema::validate::Validator;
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

    const STEP: &str = r#"{"step":"review","visit":1,"item":[]}"#;
    const TEMPLATE: &str = r#""diagnose-failures""#;

    fn started(parent: &str, step: &str, hosting: &str) -> Result<(), EventError> {
        started_by(parent, step, "null", hosting)
    }

    fn started_by(
        parent: &str,
        step: &str,
        template: &str,
        hosting: &str,
    ) -> Result<(), EventError> {
        let data = format!(
            r#"{{"parent":{parent},"step":{step},"template":{template},"name":"developer-2","role":null,"hosting":"{hosting}","brief":null}}"#
        );
        read(&text(EVENT, "agent.started", &data, "null", Depth::Agent)).map(|_| ())
    }

    #[test]
    fn an_agent_started_is_written_with_its_place_in_the_tree() {
        let by_parent = format!(
            r#"{{"parent":"{OTHER}","step":null,"template":null,"name":"developer-2","role":{{"kind":"role","role":"developer"}},"hosting":"in_session","brief":"{BRIEF}","worker":null}}"#
        );
        let actor = format!(r#"{{"kind":"agent","agent":"{OTHER}"}}"#);
        round_trip(&text(
            EVENT,
            "agent.started",
            &by_parent,
            &actor,
            Depth::Agent,
        ));
        let reported = format!(
            r#"{{"parent":null,"step":{STEP},"template":null,"name":"reviewer","role":{{"kind":"reported","name":"Code Reviewer"}},"hosting":"own_session","brief":null,"worker":null}}"#
        );
        round_trip(&text(
            EVENT,
            "agent.started",
            &reported,
            "null",
            Depth::Agent,
        ));
        let of_a_template = format!(
            r#"{{"parent":null,"step":null,"template":{TEMPLATE},"name":"diagnosis","role":null,"hosting":"own_session","brief":"{BRIEF}","worker":null}}"#
        );
        round_trip(&text(
            EVENT,
            "agent.started",
            &of_a_template,
            "null",
            Depth::Agent,
        ));
        // A step is named by its instance, never by its name alone.
        let by_name = reported.replace(STEP, r#""review""#);
        assert!(
            read(&text(
                EVENT,
                "agent.started",
                &by_name,
                "null",
                Depth::Agent
            ))
            .is_err()
        );
        for outcome in ["done", "stopped"] {
            let data = format!(r#"{{"outcome":"{outcome}","worker":null}}"#);
            round_trip(&text(EVENT, "agent.finished", &data, PERSON, Depth::Agent));
        }
        let closed = r#"{"outcome":"closed","worker":null}"#;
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

    /// The start and the end of a worker that a harness named are keyed by the worker: the id of
    /// each is derived from the session that it names, the kind and the harness's id, so that the
    /// start sent twice is one event, and its agent is the one derived from the same session and
    /// id. A writer refuses a made id, and an agent other than the derived one. An agent that Hive
    /// started names no worker and has a made id.
    #[test]
    fn the_start_and_the_end_of_a_worker_are_keyed_by_the_worker() {
        let session: SessionId = OTHER.parse().unwrap();
        let harness_id = ExternalId::try_from("a3f9c2e17b6d04e58".to_owned()).unwrap();
        let agent = AgentId::worker(session, &harness_id).to_string();
        let worker = format!(r#"{{"session":"{session}","harness_id":"{harness_id}"}}"#);
        let started = format!(
            r#"{{"parent":"{OTHER}","step":null,"template":null,"name":"explore","role":{{"kind":"reported","name":"Explore"}},"hosting":"in_session","brief":null,"worker":{worker}}}"#
        );
        let finished = format!(r#"{{"outcome":"done","worker":{worker}}}"#);
        for (kind, data) in [("agent.started", &started), ("agent.finished", &finished)] {
            let id = EventId::derived(&EventKey {
                session,
                kind: KindName::known(kind),
                harness_id: harness_id.clone(),
            })
            .to_string();
            let event = text(&id, kind, data, "null", Depth::Agent).replace(AGENT, &agent);
            round_trip(&event);
            assert!(made(&event).is_ok(), "{kind}");
            let made_id = text(EVENT, kind, data, "null", Depth::Agent).replace(AGENT, &agent);
            assert!(read(&made_id).is_ok(), "{kind}");
            assert_eq!(made(&made_id).unwrap_err(), EventError::Id, "{kind}");
            let other_agent = text(&id, kind, data, "null", Depth::Agent);
            assert!(read(&other_agent).is_ok(), "{kind}");
            assert_eq!(
                made(&other_agent).unwrap_err(),
                EventError::Worker,
                "{kind}: a start or an end of a worker about another agent than the one derived from it is made. Hold it in Worker::check_agent in src/event/agent.rs"
            );
        }
        let by_hive = [
            ("agent.started", started.replace(&worker, "null")),
            ("agent.finished", finished.replace(&worker, "null")),
        ];
        for (kind, data) in &by_hive {
            assert!(
                made(&text(EVENT, kind, data, "null", Depth::Agent)).is_ok(),
                "{kind}"
            );
        }
    }

    #[test]
    fn an_agent_as_the_actor_of_an_agent_started_is_its_parent() {
        let data = |parent: &str| {
            format!(
                r#"{{"parent":{parent},"step":null,"template":null,"name":"developer-2","role":null,"hosting":"own_session","brief":null}}"#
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
    fn a_stopped_worker_may_say_that_nobody_knows_who_stopped_it() {
        const UNKNOWN: &str = r#","stopped_by":"unknown""#;
        let session: SessionId = OTHER.parse().unwrap();
        let harness_id = ExternalId::try_from("a11".to_owned()).unwrap();
        let of_a_harness = format!(r#"{{"session":"{session}","harness_id":"a11"}}"#);
        let id = EventId::derived(&EventKey {
            session,
            kind: KindName::known("agent.finished"),
            harness_id: harness_id.clone(),
        })
        .to_string();
        let agent = AgentId::worker(session, &harness_id).to_string();
        let end = |version: u32, outcome: &str, worker: &str, said: &str, actor: &str| {
            let data = format!(r#"{{"outcome":"{outcome}","worker":{worker}{said}}}"#);
            text(&id, "agent.finished", &data, actor, Depth::Agent)
                .replace(AGENT, &agent)
                .replace(r#""version":1,"#, &format!(r#""version":{version},"#))
        };
        let worker = of_a_harness.as_str();

        let unknown = end(2, "stopped", worker, UNKNOWN, "null");
        let event = round_trip(&unknown);
        assert_eq!(event.data.version(), SECOND);
        let by_unknown = Finished::stopped_by_unknown(Worker {
            session,
            harness_id,
        });
        assert_eq!(event.data, by_unknown.into());
        assert!(made(&unknown).is_ok(), "the key is that of every other end");
        let of_another = unknown.replace(&agent, AGENT);
        assert!(read(&of_another).is_ok());
        assert_eq!(made(&of_another).unwrap_err(), EventError::Worker);

        // An end of the first version that says who did it is read as it stands, and made no more: the
        // second version, which knows less, would be held in its place.
        let known = end(1, "stopped", worker, "", PERSON);
        assert_eq!(round_trip(&known).data.version(), Version::FIRST);
        assert_eq!(made(&known).unwrap_err(), EventError::StoppedBy);
        assert!(made(&end(1, "done", worker, "", PERSON)).is_ok());
        let forgotten = read(&end(1, "stopped", worker, "", "null"));
        assert_eq!(forgotten.unwrap_err(), EventError::NoActor);

        for (outcome, worker, actor) in [
            ("stopped", worker, PERSON),
            ("stopped", "null", "null"),
            ("stopped", "null", PERSON),
            ("done", worker, "null"),
            ("closed", worker, "null"),
        ] {
            let refused = read(&end(2, outcome, worker, UNKNOWN, actor));
            assert_eq!(
                refused.unwrap_err(),
                EventError::StoppedBy,
                "{outcome}, {worker}, {actor}"
            );
        }
        for (version, said) in [
            (1, UNKNOWN),
            (2, ""),
            (2, r#","stopped_by":null"#),
            (2, r#","stopped_by":"person""#),
        ] {
            let text = end(version, "stopped", worker, said, "null");
            assert!(read(&text).is_err(), "one stored form: {version}, {said}");
        }
    }

    /// The exported schema of the second version holds what the core holds of its data: only a worker that
    /// was stopped is one of which nobody knows who stopped it.
    #[test]
    fn the_schema_takes_nobody_known_of_a_stopped_worker_alone() {
        let root = crate::schema::event().to_value();
        let validator = Validator::new(&root);
        let worker = format!(r#"{{"session":"{OTHER}","harness_id":"a11"}}"#);
        let takes = |outcome: &str, worker: &str| {
            let data =
                format!(r#"{{"outcome":"{outcome}","worker":{worker},"stopped_by":"unknown"}}"#);
            let text = text(EVENT, "agent.finished", &data, "null", Depth::Agent)
                .replace(r#""version":1,"#, r#""version":2,"#);
            let event = serde_json::from_str(&text).unwrap();
            validator.validate(&event).is_ok()
        };
        assert!(takes("stopped", &worker));
        for (outcome, worker) in [
            ("done", &*worker),
            ("closed", &*worker),
            ("stopped", "null"),
        ] {
            assert!(
                !takes(outcome, worker),
                "{outcome}, {worker}: Finished::schema"
            );
        }
    }

    #[test]
    fn an_agent_started_keeps_the_rules_of_the_agent_it_starts() {
        let parent = format!(r#""{OTHER}""#);
        assert_eq!(started(&parent, "null", "own_session"), Ok(()));
        assert_eq!(started("null", "null", "own_session"), Ok(()));
        let spine = |error| Err(EventError::Spine(error));
        assert_eq!(
            started(&parent, STEP, "own_session"),
            spine(SpineError::ParentAndStep),
            "agent.started with a parent and a step is read. An agent names at most one of a parent, a step and a template: hold that in Agent::new in src/spine/agent.rs, which the kind's check calls, and refuse a breach with SpineError::ParentAndStep"
        );
        assert_eq!(started_by("null", "null", TEMPLATE, "own_session"), Ok(()));
        for (parent, step) in [(parent.as_str(), "null"), ("null", STEP), (&parent, STEP)] {
            assert_eq!(
                started_by(parent, step, TEMPLATE, "own_session"),
                spine(SpineError::ParentAndStep),
                "agent.started by a template with the parent {parent} and the step {step} is read. An agent names at most one of a parent, a step and a template: hold that in Agent::new in src/spine/agent.rs, which the kind's check calls, and refuse a breach with SpineError::ParentAndStep"
            );
        }
        assert_eq!(
            started_by("null", "null", TEMPLATE, "in_session"),
            spine(SpineError::InSessionRoot)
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
