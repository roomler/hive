//! The turn family: a turn started, a turn ended, and what a source reports of a turn.
//!
//! The envelope's turn is the turn the event is about. Who prompted a turn is not on its start,
//! since the sources of a start differ in knowing it. Where Hive prompted, the kind that Hive wrote
//! when it did says who: a loop's iteration names its rule, a message between agents its sender, a
//! firing its schedule and the launch of a session who asked for it. Where a source saw a person or
//! another agent prompt, that source's report says so ([`Reported`]). A turn that neither gives a
//! prompter was prompted by the harness or by Hive itself, such as with the note that a background
//! worker finished. [`prompter`] makes the prompter of the turn's record from that actor.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::id::ExternalId;
use crate::spine::{Prompter, TurnEndCause};

/// `turn.started`: a prompt went in.
///
/// Every source of a turn's start reports it alike: the turn and the harness's own id of its
/// prompt, where the harness gives one, from which the event's id is derived. It names no actor,
/// because the sources differ in knowing who prompted. Who did is said by a kind that Hive wrote
/// when it prompted, such as `loop.iteration`, `agent.message_sent`, `schedule.fired` or
/// `session.launched`, and by `turn.reported` where a source saw a person or another agent prompt
/// (see the module). Serialised as `{"harness_id":"..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Started {
    /// The harness's own id of the turn's prompt, where the harness gives one.
    pub harness_id: Option<ExternalId>,
}

impl Kind for Started {
    const NAME: &'static str = "turn.started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// Who prompted a turn, as the turn's record says it, from the actor of the event that says who:
/// `turn.reported`, or the kind that Hive wrote when it prompted. No actor is the harness or Hive.
///
/// It says what the log was told, which a source can have wrong, and is no ground for a right: what somebody
/// may do follows from the credential of their request.
pub fn prompter(actor: Option<&Actor>) -> Prompter {
    match actor {
        None => Prompter::System {},
        Some(Actor::Person { person }) => Prompter::Person { person: *person },
        Some(Actor::Agent { agent }) => Prompter::Agent { agent: *agent },
        Some(Actor::Schedule { schedule, project }) => Prompter::Schedule {
            schedule: schedule.clone(),
            project: *project,
        },
        Some(Actor::Rule { rule, project }) => Prompter::Rule {
            rule: rule.clone(),
            project: *project,
        },
    }
}

/// `turn.reported`: what a source saw of a turn that its start does not say, a source's report.
///
/// It names the turn's start by its event's id. The actor is a person or another agent: who the
/// source saw prompt the turn, a person who typed into the harness, or another agent where the
/// harness reports that one agent prompted another without Hive, as a parent that starts a worker
/// inside the harness. A schedule or a rule prompts through Hive, which says so in its own kinds,
/// so neither is the actor here, and neither is the turn's own agent. It names the kind of the
/// event it is about, a start, and carries no fact beside its actor. Serialised as
/// `{"about":"<id>","on":{"kind":"started"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    /// The id of the event that this report adds to.
    pub about: EventId,
    /// The kind of that event.
    pub on: ReportOn,
}

/// The kind of the event of the turn family that a report is about, by the second word of its
/// name, with the facts that fit it. A turn's start is the one kind reported on, with no fact.
/// Serialised as `{"kind":"started"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "TurnReportOn")]
pub enum ReportOn {
    /// A `turn.started`.
    Started {},
}

impl Kind for Reported {
    const NAME: &'static str = "turn.reported";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Report;

    /// The prompter that a source saw is a person or another agent.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match &event.actor {
            Some(Actor::Person { .. }) => Ok(()),
            Some(Actor::Agent { agent }) if event.agent != Some(*agent) => Ok(()),
            _ => Err(EventError::Actor),
        }
    }

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

/// `turn.ended`: a turn finished, was interrupted, or its session ended under it.
///
/// The actor is none, a person, an agent, a schedule or a rule. Where its `cause` is `finished` or
/// `session_ended`, the actor is none. Where its `cause` is `interrupted`, the actor is none, a
/// person, an agent, a schedule or a rule: who interrupted it, where the harness says. The kind has
/// no key: one source writes it for its occurrence, the one that the adapter of the harness names.
/// Serialised as `{"cause":{"kind":"interrupted"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ended {
    /// Why the turn ended.
    pub cause: TurnEndCause,
}

impl Ended {
    /// An end by this cause.
    ///
    /// Who makes an end makes it here and not by its fields, so that a later version of the kind adds a
    /// field without a change to them.
    pub const fn of(cause: TurnEndCause) -> Self {
        Self { cause }
    }
}

impl Kind for Ended {
    const NAME: &'static str = "turn.ended";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if self.cause != (TurnEndCause::Interrupted {}) && event.actor.is_some() {
            return Err(EventError::Actor);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, made, read, round_trip, text};
    use crate::event::{KindName, ReportKey, Source};

    #[test]
    fn a_turn_is_written_with_why_it_ended_and_no_prompter_on_its_start() {
        let start = |actor| {
            read(&text(
                EVENT,
                "turn.started",
                r#"{"harness_id":null}"#,
                actor,
                Depth::Turn,
            ))
            .map(|_| ())
        };
        assert_eq!(start("null"), Ok(()));
        let schedule = r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#;
        for actor in [PERSON, schedule] {
            assert_eq!(start(actor), Err(EventError::Actor));
        }
        round_trip(&text(
            EVENT,
            "turn.started",
            r#"{"harness_id":"msg_01"}"#,
            "null",
            Depth::Turn,
        ));
        let project = Some(OTHER.parse().unwrap());
        let until_green = Prompter::Rule {
            rule: "until-green".parse().unwrap(),
            project,
        };
        let rule = Actor::Rule {
            rule: "until-green".parse().unwrap(),
            project,
        };
        assert_eq!(prompter(Some(&rule)), until_green);
        assert_eq!(prompter(None), Prompter::System {});
        let ended = |cause: &str, actor| {
            let data = format!(r#"{{"cause":{{"kind":"{cause}"}}}}"#);
            read(&text(EVENT, "turn.ended", &data, actor, Depth::Turn)).map(|_| ())
        };
        assert_eq!(ended("interrupted", PERSON), Ok(()));
        assert_eq!(ended("interrupted", "null"), Ok(()));
        for cause in ["finished", "session_ended"] {
            assert_eq!(ended(cause, "null"), Ok(()));
            assert_eq!(ended(cause, PERSON), Err(EventError::Actor));
        }
    }

    #[test]
    fn a_source_reports_a_person_or_another_agent_as_the_prompter_of_a_turn() {
        let data = format!(r#"{{"about":"{EVENT}","on":{{"kind":"started"}}}}"#);
        let reported = |actor: &str| {
            read(&text(EVENT, "turn.reported", &data, actor, Depth::Turn)).map(|_| ())
        };
        let agent = |id: &str| format!(r#"{{"kind":"agent","agent":"{id}"}}"#);
        assert_eq!(reported(PERSON), Ok(()));
        assert_eq!(reported(&agent(OTHER)), Ok(()));
        for actor in [
            agent(AGENT),
            r#"{"kind":"rule","rule":"until-green","project":null}"#.to_owned(),
            r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#.to_owned(),
        ] {
            assert_eq!(reported(&actor), Err(EventError::Actor), "{actor}");
        }
        assert_eq!(reported("null"), Err(EventError::NoActor));
        let on_an_end = data.replace("started", "ended");
        assert!(matches!(
            read(&text(
                EVENT,
                "turn.reported",
                &on_an_end,
                PERSON,
                Depth::Turn
            )),
            Err(EventError::Data { .. })
        ));
    }

    #[test]
    fn a_report_has_the_id_derived_from_its_event_kind_and_source() {
        let data = format!(r#"{{"about":"{EVENT}","on":{{"kind":"started"}}}}"#);
        let id = EventId::reported(&ReportKey {
            about: EVENT.parse().unwrap(),
            kind: KindName::known("turn.reported"),
            source: Source::Hook,
        })
        .to_string();
        let event = text(&id, "turn.reported", &data, PERSON, Depth::Turn);
        assert!(made(&event).is_ok());
        let made_id = text(EVENT, "turn.reported", &data, PERSON, Depth::Turn);
        assert!(read(&made_id).is_ok());
        assert_eq!(made(&made_id).unwrap_err(), EventError::Id);
        let other_source = event.replace(r#""source":"hook""#, r#""source":"telemetry""#);
        assert_eq!(made(&other_source).unwrap_err(), EventError::Id);
    }
}
