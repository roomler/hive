//! The run family: a run started, a run ended.
//!
//! The envelope's run is the run the event is about. The time a run started or ended is the
//! envelope's time, and who started it is the envelope's actor. The goal, the inputs and the
//! estimate are the plan's, which the plan family carries: every run that Hive launches passes the
//! planner, a scheduled run and a run that another run started among them (`docs/concepts/
//! planner.md`). A run that Hive adopted from a session the person started by hand has no plan.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::id::{ExternalId, PersonId, ProjectId, RunId};
use crate::name::RunName;
use crate::spine::{Run, RunFields, RunOutcome, Shape, Trigger};

/// `run.started`: a trigger fired and a run began.
///
/// The actor is who pulled the trigger, and it fits the trigger. The run names a parent run
/// exactly when another run started it, and a run that a ticket event started names the ticket.
///
/// The kind has no key. Hive writes the start of a run that it launched. The start of a run that
/// Hive made up around a session started by hand, whose id is derived from that session, is
/// written by one source for its occurrence: the one that the adapter of the harness names.
/// Serialised as
/// `{"project":"<id>","name":"export-214","trigger":"person","parent":null,"shape":{"kind":"one_agent"},"ticket":null,"owner":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Started {
    /// The project the run belongs to.
    pub project: ProjectId,
    /// The run's name within its project, never given to another run of that project.
    pub name: RunName,
    /// What started the run.
    pub trigger: Trigger,
    /// The run that started this one, exactly when the trigger is a run.
    pub parent: Option<RunId>,
    /// The formation the run takes.
    pub shape: Shape,
    /// The ticket the run is linked to, by its id in the project's tracker.
    pub ticket: Option<ExternalId>,
    /// The person who owns the run: its needs-you items go to that person first
    /// (`docs/later.md`, every run has an owner). A schedule or a rule may start a run that a
    /// person owns, so the owner is not the actor. With one person it is that person.
    pub owner: PersonId,
}

impl Kind for Started {
    const NAME: &'static str = "run.started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The rules of a run that one event carries: the parent run, the actor that fits the
    /// trigger, and the ticket. They are the rules of [`Run`], held by making the run that this
    /// event starts.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let (Some(id), Some(actor)) = (event.run, &event.actor) else {
            return Err(EventError::NoActor);
        };
        Run::new(RunFields {
            id,
            project: self.project,
            name: self.name.clone(),
            trigger: self.trigger,
            parent: self.parent,
            started_by: actor.clone(),
            shape: self.shape.clone(),
            ticket: self.ticket.clone(),
            started_at: event.at,
            end: None,
        })?;
        Ok(())
    }
}

/// `run.ended`: a run reached its outcome.
///
/// A run that was closed because nothing happened on it for a set time was closed by nobody, and
/// names no actor. A run that was stopped names who stopped it, such as a person, or a rule for a
/// budget that ran out; any of the four kinds of actor may stop a run. The other outcomes name an
/// actor where one decided it.
///
/// The kind has no key. Hive writes the end of a run that it launched. The end of a run that Hive
/// made up around a session started by hand follows what a harness's source reported, and one
/// source writes it for its occurrence: the one that the adapter of the harness names.
///
/// The end is what the record says now. No event takes it back on its own: a run's end is taken
/// back when a session of one of its agents goes on, by `session.resumed` or by a later
/// generation, whatever the outcome was. Serialised as `{"outcome":"met"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ended {
    /// What became of the run's goal, or that the run was closed without a word on it.
    pub outcome: RunOutcome,
}

impl Kind for Ended {
    const NAME: &'static str = "run.ended";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match (self.outcome, &event.actor) {
            (RunOutcome::Closed, Some(_)) => Err(EventError::Actor),
            (RunOutcome::Stopped, None) => Err(EventError::NoActor),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, RUN, read, round_trip, text};
    use crate::spine::SpineError;

    fn started(trigger: &str, parent: &str, ticket: &str, actor: &str) -> Result<(), EventError> {
        let data = format!(
            r#"{{"project":"{OTHER}","name":"export-214","trigger":"{trigger}","parent":{parent},"shape":{{"kind":"swarm","swarm":"feature-delivery"}},"ticket":{ticket},"owner":"{OTHER}"}}"#
        );
        read(&text(EVENT, "run.started", &data, actor, Depth::Run)).map(|_| ())
    }

    #[test]
    fn a_run_started_is_written_with_its_trigger_shape_and_owner() {
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let data = format!(
            r#"{{"project":"{OTHER}","name":"export-215","trigger":"run","parent":"{OTHER}","shape":{{"kind":"workflow","workflow":"daily-import"}},"ticket":"PROJ-123","owner":"{OTHER}"}}"#
        );
        round_trip(&text(EVENT, "run.started", &data, &agent, Depth::Run));
        for outcome in ["met", "given_up", "failed", "closed"] {
            let data = format!(r#"{{"outcome":"{outcome}"}}"#);
            round_trip(&text(EVENT, "run.ended", &data, "null", Depth::Run));
        }
    }

    #[test]
    fn a_run_started_keeps_the_rules_of_the_run_it_starts() {
        assert_eq!(started("person", "null", "null", PERSON), Ok(()));
        let schedule = r#"{"kind":"schedule","schedule":"nightly-import"}"#;
        let spine = |error| Err(EventError::Spine(error));
        assert_eq!(
            started("person", "null", "null", schedule),
            spine(SpineError::StartedBy)
        );
        let own = format!(r#""{RUN}""#);
        let rule = r#"{"kind":"rule","rule":"until-green"}"#;
        assert_eq!(
            started("run", &own, "null", rule),
            spine(SpineError::RunParent)
        );
        assert_eq!(
            started("run", "null", "null", rule),
            spine(SpineError::RunParent)
        );
        assert_eq!(
            started("ticket", "null", "null", rule),
            spine(SpineError::NoTicket)
        );
        assert_eq!(started("ticket", "null", r#""214""#, rule), Ok(()));
        assert_eq!(
            started("person", "null", "null", "null"),
            Err(EventError::NoActor)
        );
    }

    #[test]
    fn a_run_that_closed_was_closed_by_nobody_and_one_stopped_names_who() {
        let ended = |outcome: &str, actor| {
            let data = format!(r#"{{"outcome":"{outcome}"}}"#);
            read(&text(EVENT, "run.ended", &data, actor, Depth::Run)).map(|_| ())
        };
        assert_eq!(ended("stopped", PERSON), Ok(()));
        assert_eq!(ended("stopped", "null"), Err(EventError::NoActor));
        assert_eq!(ended("closed", "null"), Ok(()));
        assert_eq!(ended("closed", PERSON), Err(EventError::Actor));
    }
}
