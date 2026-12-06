//! The row of schedule, loop and workflow: a schedule fired, a loop went round, a step of a
//! workflow started or finished (`docs/concepts/scheduler.md`, `loop.md`, `workflow.md`).
//!
//! The inputs and the outputs that the row of `event.md` names are bodies: the inputs of a run are
//! the plan's, and a step's outputs are the artifacts and the bodies it produced.

use core::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::name::WorkflowStepName;
use crate::time::Timestamp;

/// `schedule.fired`: the time rule of a schedule fired, and what came of it.
///
/// The actor is the schedule. A firing that started its work belongs to the run it started, or to
/// the agent it prompted, and every other firing belongs to no run. Every firing is recorded, also
/// one that was skipped or deferred. Serialised as `{"due":"2026-12-06T02:00:00.000Z","outcome":"started"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fired {
    /// When the firing was due by the time rule. A firing caught up after downtime was due before
    /// the envelope's time.
    pub due: Timestamp,
    /// What came of the firing.
    pub outcome: FiringOutcome,
}

impl Kind for Fired {
    const NAME: &'static str = "schedule.fired";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Agent);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if !matches!(event.actor, Some(Actor::Schedule { .. })) {
            return Err(EventError::Actor);
        }
        let in_run = event.run.is_some();
        match (self.outcome == FiringOutcome::Started, in_run) {
            (true, false) => Err(EventError::TooShallow),
            (false, true) => Err(EventError::TooDeep),
            _ => Ok(()),
        }
    }
}

/// What came of a firing (`docs/concepts/scheduler.md`).
///
/// Serialised as `"started"`, `"queued"`, `"skipped"`, `"deferred"`, `"held"` or `"missed"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FiringOutcome {
    /// The work started: a run, or a prompt to an existing agent.
    Started,
    /// The last firing still runs, and this one waits for it.
    Queued,
    /// The last firing still runs, and the schedule skips this one.
    Skipped,
    /// A condition does not hold now and will hold later, such as a limit that resets.
    Deferred,
    /// A condition does not hold and it matters: a needs-you item was raised instead.
    Held,
    /// The firing was missed during downtime, and the schedule's catch-up rule skips it.
    Missed,
}

/// `workflow.step_started`: a step of the run's workflow started.
///
/// The workflow is the run's, by its plan, and the definition decides the steps: the event names no
/// actor. An agent that the step started names the step in its own start. A step of the kind
/// `swarm` opens a child run of the shape `swarm`. A workflow may come back to a step, as a failed
/// check sends the work back to an earlier one, so each start names which visit of the step it is.
/// Serialised as `{"step":"review","kind":"agent","visit":1,"item":[]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepStarted {
    /// The step, by its name in the workflow.
    pub step: WorkflowStepName,
    /// What kind of step it is.
    pub kind: WorkflowStepKind,
    /// Which visit of the step in this run it is, from 1.
    pub visit: NonZeroU32,
    /// For a step inside a `foreach`, the place of the item it works on at each level, from 0,
    /// the outermost first. A `foreach` fans out a step, which may be a `foreach` itself. Empty for
    /// a step outside any `foreach`.
    pub item: Vec<u32>,
}

impl Kind for StepStarted {
    const NAME: &'static str = "workflow.step_started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// The six kinds of step of a workflow (`docs/concepts/workflow.md`).
///
/// Serialised as `"agent"`, `"swarm"`, `"script"`, `"gate"`, `"wait"` or `"foreach"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStepKind {
    /// One agent with a brief.
    Agent,
    /// A swarm on a sub-goal, in a child run.
    Swarm,
    /// A command whose exit code decides pass or fail.
    Script,
    /// A decision of a person or a check.
    Gate,
    /// A wait for an event or a time.
    Wait,
    /// The same steps for each item of a list.
    Foreach,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{EVENT, PERSON, read, round_trip, text};

    const NIGHTLY: &str = r#"{"kind":"schedule","schedule":"nightly-import"}"#;

    fn fired(outcome: &str, actor: &str, depth: Depth) -> Result<(), EventError> {
        let data = format!(r#"{{"due":"2026-12-06T02:00:00.000Z","outcome":"{outcome}"}}"#);
        read(&text(EVENT, "schedule.fired", &data, actor, depth)).map(|_| ())
    }

    #[test]
    fn a_firing_is_the_schedule_s_and_belongs_to_a_run_when_it_started_one() {
        let data = r#"{"due":"2026-12-06T02:00:00.000Z","outcome":"started"}"#;
        round_trip(&text(EVENT, "schedule.fired", data, NIGHTLY, Depth::Run));
        assert_eq!(fired("started", NIGHTLY, Depth::Agent), Ok(()));
        for outcome in ["queued", "skipped", "deferred", "held", "missed"] {
            assert_eq!(fired(outcome, NIGHTLY, Depth::Installation), Ok(()));
            assert_eq!(
                fired(outcome, NIGHTLY, Depth::Run),
                Err(EventError::TooDeep)
            );
        }
        assert_eq!(
            fired("started", NIGHTLY, Depth::Installation),
            Err(EventError::TooShallow)
        );
        assert_eq!(fired("started", PERSON, Depth::Run), Err(EventError::Actor));
        assert_eq!(
            fired("skipped", "null", Depth::Installation),
            Err(EventError::NoActor)
        );
    }

    #[test]
    fn a_step_of_a_workflow_starts_by_its_definition() {
        for kind in ["agent", "swarm", "script", "gate", "wait", "foreach"] {
            let data = format!(r#"{{"step":"review","kind":"{kind}","visit":2,"item":[3,0]}}"#);
            round_trip(&text(
                EVENT,
                "workflow.step_started",
                &data,
                "null",
                Depth::Run,
            ));
        }
        let first = r#"{"step":"review","kind":"agent","visit":0,"item":[]}"#;
        let none = read(&text(
            EVENT,
            "workflow.step_started",
            first,
            "null",
            Depth::Run,
        ));
        assert!(matches!(none, Err(EventError::Data { .. })));
        let data = r#"{"step":"review","kind":"agent","visit":1,"item":[]}"#;
        let by_person = read(&text(
            EVENT,
            "workflow.step_started",
            data,
            PERSON,
            Depth::Run,
        ));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
    }
}
