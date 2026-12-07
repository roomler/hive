//! The row of schedule, loop and workflow: a schedule fired, a loop went round, a step of a
//! workflow started or finished (`docs/concepts/scheduler.md`, `loop.md`, `workflow.md`).
//!
//! The inputs and the outputs that the row of `event.md` names are bodies: the inputs of a run are
//! the plan's, and a step's outputs are the artifacts and the bodies it produced. Only Hive
//! writes these kinds, and none of them has a key. A firing and an iteration say who prompted
//! the turn that follows: the schedule, or the rule of the loop.

use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::body::BodyRef;
use crate::id::RunId;
use crate::name::{WorkflowStepName, define_name};
use crate::needs::NeedsYouId;
use crate::task::ExitStatus;
use crate::time::Timestamp;

/// `schedule.fired`: the time rule of a schedule fired, and what came of it.
///
/// The actor is the schedule. A firing that started its work belongs to the run it started, or to
/// the agent it prompted, and every other firing belongs to no run. Every firing is recorded, also
/// one that was skipped or deferred. Serialised as `{"due":"2026-12-06T02:00:00.000Z","outcome":"started"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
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
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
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
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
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
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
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

/// `workflow.step_finished`: a step of the run's workflow ended, with its outcome and its outputs.
///
/// It names the step, its kind, its visit and its item again, so that the rules of the end lie in
/// this one event and a workflow can go on from its events after a crash. A script step names how
/// its process ended where it ran, and passed exactly when it returned 0. A swarm step names the
/// child run it opened, which a rule of the workflow started and whose outcome is the step's; the
/// workflow has no coordinator. A gate that a person answered names the needs-you item, whose
/// answer names who; a gate that a check decided names none. A step that was stopped names who
/// stopped it, a person or a rule, and every other end names no actor, so no decision is said in
/// two places. Serialised as
/// `{"step":"review","kind":"swarm","visit":1,"item":[],"outcome":"passed","exit":null,"run":"<id>","answered":null,"outputs":[{"name":"summary","body":"sha256:..."}]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepFinished {
    /// The step, by its name in the workflow.
    pub step: WorkflowStepName,
    /// The kind of step, as it started.
    pub kind: WorkflowStepKind,
    /// Which visit of the step in this run it is, from 1, as it started.
    pub visit: NonZeroU32,
    /// For a step inside a `foreach`, the place of its item at each level, as it started.
    pub item: Vec<u32>,
    /// How the step ended.
    pub outcome: StepOutcome,
    /// How the process of a script step ended, where it ran.
    pub exit: Option<ExitStatus>,
    /// The child run that a swarm step opened, once it was opened.
    pub run: Option<RunId>,
    /// The needs-you item whose answer decided a gate step, where a person was asked.
    pub answered: Option<NeedsYouId>,
    /// What the step produced, by name, each as a body, sorted by name and each name once, as the
    /// plan carries the inputs of a run. A later step reads them by name.
    pub outputs: Vec<Output>,
}

/// One output of a step: its name and the body that holds it.
///
/// Serialised as `{"name":"summary","body":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Output {
    /// The name.
    pub name: OutputName,
    /// The value, as a body.
    pub body: BodyRef,
}

define_name! {
    /// The name of an output of a step, such as `summary` or `patch`.
    OutputName
}

impl Kind for StepFinished {
    const NAME: &'static str = "workflow.step_finished";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let script = self.kind == WorkflowStepKind::Script;
        let passed = self.outcome == StepOutcome::Passed;
        if self
            .exit
            .is_some_and(|exit| !script || exit.passed() != passed)
        {
            return Err(EventError::Step);
        }
        let swarm = self.kind == WorkflowStepKind::Swarm;
        if self.run.is_some() && (!swarm || self.run == event.run) {
            return Err(EventError::Step);
        }
        if self.answered.is_some() && self.kind != WorkflowStepKind::Gate {
            return Err(EventError::Step);
        }
        if !self
            .outputs
            .windows(2)
            .all(|pair| pair[0].name < pair[1].name)
        {
            return Err(EventError::Step);
        }
        match (self.outcome, &event.actor) {
            (StepOutcome::Stopped, Some(Actor::Person { .. } | Actor::Rule { .. })) => Ok(()),
            (StepOutcome::Stopped, None) => Err(EventError::NoActor),
            (_, None) => Ok(()),
            (_, Some(_)) => Err(EventError::Actor),
        }
    }
}

/// How a step of a workflow ended. Serialised as `"passed"`, `"failed"` or `"stopped"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepOutcome {
    /// The step did its work: the agent was done, the script returned 0, the gate said yes, the
    /// child run met its goal, the wait was over.
    Passed,
    /// It did not: the script failed, the gate said no, the child run did not meet its goal.
    Failed,
    /// It was stopped before it ended.
    Stopped,
}

/// `loop.iteration`: a loop went round once, and its condition was checked
/// (`docs/concepts/loop.md`).
///
/// The actor is the loop, a rule, by its name. The iteration belongs to the run, or to the agent
/// that the loop prompts. A condition that is a script names how it ended, and held exactly when
/// it returned 0. What the condition printed is a body, by which Hive compares iterations for
/// progress. Where the loop stopped after this iteration, the stop rule that fired is named, and a
/// loop whose condition held stops by that and by no stop rule. Serialised as
/// `{"number":3,"condition":"not_held","exit":{"kind":"code","code":1},"output":null,"stopped":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Iteration {
    /// Which iteration it is, from 1 to 4294967295.
    pub number: NonZeroU32,
    /// Whether the condition held after it.
    pub condition: ConditionResult,
    /// How the script of the condition ended, for a condition that is a script.
    pub exit: Option<ExitStatus>,
    /// What the condition printed, as a body, or `None`.
    pub output: Option<BodyRef>,
    /// The stop rule that ended the loop after this iteration, or `None` where it goes on or the
    /// condition held.
    pub stopped: Option<StopRule>,
}

impl Kind for Iteration {
    const NAME: &'static str = "loop.iteration";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Agent);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if !matches!(event.actor, Some(Actor::Rule { .. })) {
            return Err(EventError::Actor);
        }
        let held = self.condition == ConditionResult::Held;
        let exit_fits = self.exit.is_none_or(|exit| exit.passed() == held);
        if !exit_fits || (held && self.stopped.is_some()) {
            return Err(EventError::Iteration);
        }
        Ok(())
    }
}

/// Whether a loop's condition held. Serialised as `"held"` or `"not_held"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConditionResult {
    /// The check passed: the loop is done.
    Held,
    /// The check did not pass.
    NotHeld,
}

/// The stop rules of a loop (`docs/concepts/loop.md`). Serialised as `"max_iterations"`,
/// `"budget"`, `"wall_clock"` or `"no_progress"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StopRule {
    /// The most iterations allowed.
    MaxIterations,
    /// The budget of the loop.
    Budget,
    /// The time allowed.
    WallClock,
    /// No change across the iterations allowed without progress.
    NoProgress,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, RUN, read, round_trip, text};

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

    #[test]
    fn a_step_ends_by_its_kind_and_a_swarm_step_names_its_child_run() {
        let finished = |kind: &str, outcome: &str, exit: &str, run: &str, actor: &str| {
            let data = format!(
                r#"{{"step":"review","kind":"{kind}","visit":1,"item":[],"outcome":"{outcome}","exit":{exit},"run":{run},"answered":null,"outputs":[]}}"#
            );
            read(&text(
                EVENT,
                "workflow.step_finished",
                &data,
                actor,
                Depth::Run,
            ))
        };
        let code = |code: u32| format!(r#"{{"kind":"code","code":{code}}}"#);
        let child = format!(r#""{OTHER}""#);
        let own = format!(r#""{RUN}""#);
        let ok = finished("swarm", "passed", "null", &child, "null").unwrap();
        round_trip(&serde_json::to_string(&ok).unwrap());
        assert!(finished("script", "passed", &code(0), "null", "null").is_ok());
        assert!(finished("script", "failed", &code(2), "null", "null").is_ok());
        assert!(finished("wait", "stopped", "null", "null", PERSON).is_ok());
        let step = Err(EventError::Step);
        assert_eq!(
            finished("script", "passed", &code(1), "null", "null").map(|_| ()),
            step
        );
        assert_eq!(
            finished("script", "failed", &code(0), "null", "null").map(|_| ()),
            step
        );
        assert_eq!(
            finished("agent", "passed", &code(0), "null", "null").map(|_| ()),
            step
        );
        assert_eq!(
            finished("agent", "passed", "null", &child, "null").map(|_| ()),
            step
        );
        assert_eq!(
            finished("swarm", "passed", "null", &own, "null").map(|_| ()),
            step
        );
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let by_agent = finished("agent", "stopped", "null", "null", &agent);
        assert_eq!(by_agent.unwrap_err(), EventError::Actor);
        let stopped_by_nobody = finished("agent", "stopped", "null", "null", "null");
        assert_eq!(stopped_by_nobody.unwrap_err(), EventError::NoActor);
    }

    #[test]
    fn a_gate_names_the_item_that_answered_it_and_no_actor() {
        let item = format!(r#""{OTHER}""#);
        let gate = |kind: &str, answered: &str, actor: &str| {
            let data = format!(
                r#"{{"step":"approve","kind":"{kind}","visit":2,"item":[0,4],"outcome":"failed","exit":null,"run":null,"answered":{answered},"outputs":[]}}"#
            );
            read(&text(
                EVENT,
                "workflow.step_finished",
                &data,
                actor,
                Depth::Run,
            ))
        };
        round_trip(&serde_json::to_string(&gate("gate", &item, "null").unwrap()).unwrap());
        assert!(gate("gate", "null", "null").is_ok());
        assert_eq!(gate("gate", &item, PERSON).unwrap_err(), EventError::Actor);
        assert_eq!(gate("wait", &item, "null").unwrap_err(), EventError::Step);
    }

    #[test]
    fn a_step_carries_its_outputs_sorted_by_name_each_once() {
        let body = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        let output = |name: &str| format!(r#"{{"name":"{name}","body":"{body}"}}"#);
        let finished = |outputs: &[&str]| {
            let outputs: Vec<String> = outputs.iter().map(|name| output(name)).collect();
            let data = format!(
                r#"{{"step":"draft","kind":"agent","visit":1,"item":[],"outcome":"passed","exit":null,"run":null,"answered":null,"outputs":[{}]}}"#,
                outputs.join(",")
            );
            read(&text(
                EVENT,
                "workflow.step_finished",
                &data,
                "null",
                Depth::Run,
            ))
        };
        round_trip(&serde_json::to_string(&finished(&["patch", "summary"]).unwrap()).unwrap());
        assert_eq!(
            finished(&["summary", "patch"]).unwrap_err(),
            EventError::Step
        );
        assert_eq!(finished(&["patch", "patch"]).unwrap_err(), EventError::Step);
    }

    #[test]
    fn a_loop_goes_round_by_its_rule_and_its_condition_fits_its_script() {
        const LOOP: &str = r#"{"kind":"rule","rule":"until-green"}"#;
        let iteration = |number: u32, condition: &str, exit: &str, stopped: &str, actor: &str| {
            let data = format!(
                r#"{{"number":{number},"condition":"{condition}","exit":{exit},"output":null,"stopped":{stopped}}}"#
            );
            read(&text(EVENT, "loop.iteration", &data, actor, Depth::Run))
        };
        let code = |code: u32| format!(r#"{{"kind":"code","code":{code}}}"#);
        let ok = iteration(3, "not_held", &code(1), r#""no_progress""#, LOOP).unwrap();
        round_trip(&serde_json::to_string(&ok).unwrap());
        assert!(iteration(4, "held", &code(0), "null", LOOP).is_ok());
        assert!(iteration(1, "held", "null", "null", LOOP).is_ok());
        assert!(iteration(u32::MAX, "held", "null", "null", LOOP).is_ok());
        assert!(matches!(
            iteration(0, "held", "null", "null", LOOP),
            Err(EventError::Data { .. })
        ));
        let wrong = Err(EventError::Iteration);
        assert_eq!(
            iteration(2, "held", &code(1), "null", LOOP).map(|_| ()),
            wrong
        );
        assert_eq!(
            iteration(2, "not_held", &code(0), "null", LOOP).map(|_| ()),
            wrong
        );
        let stopped = iteration(2, "held", "null", r#""budget""#, LOOP);
        assert_eq!(stopped.map(|_| ()), wrong);
        let by_person = iteration(1, "held", "null", "null", PERSON);
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
    }
}
