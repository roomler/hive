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
use crate::id::{AgentId, LoopId};
use crate::name::{WorkflowStepName, define_name};
use crate::needs::NeedsYouId;
use crate::task::{ExitStatus, TaskId};
use crate::time::{Duration, Timestamp};

/// `schedule.fired`: the time rule of a schedule fired, and what came of it.
///
/// The actor is a schedule: the schedule that fired, by its name and the project whose files
/// declare it, or none for a schedule of the installation's own, as every actor that is a schedule
/// names it; the firing names no project of its own, so the scope is said once. A firing that
/// started its work belongs to the run it opened, or to the agent it prompted, and every other
/// firing belongs to no run. Every firing is recorded, also one that was skipped or deferred. A
/// firing that was deferred or held names the conditions of the schedule that did not hold, in the
/// order node, account, budget, and every other firing names none. A held firing raises a needs-you
/// item, which names this event, so the firing names no item. Serialised as
/// `{"due":"2026-12-06T02:00:00.000Z","outcome":"deferred","unmet":["account"]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fired {
    /// When the firing was due by the time rule. A firing caught up after downtime was due before
    /// the envelope's time.
    pub due: Timestamp,
    /// What came of the firing.
    pub outcome: FiringOutcome,
    /// The conditions of the schedule that did not hold, in the order node, account, budget, each
    /// once: one or more where the firing was deferred or held, and none otherwise.
    #[schemars(extend("uniqueItems" = true))]
    pub unmet: Vec<FiringCondition>,
}

impl Kind for Fired {
    const NAME: &'static str = "schedule.fired";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Agent);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The actor is a schedule. A firing that started its work belongs to a run and every other to
    /// none. The unmet conditions are in their order, each once, and there exactly when the firing
    /// was deferred or held ([`EventError::Firing`]).
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if !matches!(event.actor, Some(Actor::Schedule { .. })) {
            return Err(EventError::Actor);
        }
        let waits = matches!(self.outcome, FiringOutcome::Deferred | FiringOutcome::Held);
        let in_order = self.unmet.windows(2).all(|pair| pair[0] < pair[1]);
        if !in_order || self.unmet.is_empty() == waits {
            return Err(EventError::Firing);
        }
        let in_run = event.run.is_some();
        match (self.outcome == FiringOutcome::Started, in_run) {
            (true, false) => Err(EventError::TooShallow),
            (false, true) => Err(EventError::TooDeep),
            _ => Ok(()),
        }
    }
}

/// A condition of a schedule, which must hold for a firing to start its work
/// (`docs/concepts/scheduler.md`). Ordered as the page lists them.
///
/// Serialised as `"node"`, `"account"` or `"budget"`.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FiringCondition {
    /// The node is online.
    Node,
    /// The account has headroom.
    Account,
    /// The budget allows it.
    Budget,
}

/// What came of a firing (`docs/concepts/scheduler.md`).
///
/// Serialised as `"started"`, `"queued"`, `"skipped"`, `"deferred"`, `"held"` or `"missed"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FiringOutcome {
    /// The work started: a run was opened, or an existing agent was prompted. Whether the run's
    /// plan got ready and an agent of its work started is said by the run's end, and not here.
    Started,
    /// The last firing still runs, and this one waits for it.
    Queued,
    /// The last firing still runs, and the schedule skips this one.
    Skipped,
    /// A condition does not hold now and will hold later, such as a limit that resets.
    Deferred,
    /// A condition does not hold and it matters: a needs-you item that names the firing was
    /// raised instead.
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
/// its process ended where it ran, and passed exactly when it returned 0, and names what the
/// process printed as a body, whose tail is the last lines that a page shows; the time it took is
/// the time between the step's two events. A swarm step opens a child run, which a rule of the
/// workflow started and which names this step instance in its own start; the workflow has no
/// coordinator. The child's end is the fact, and this end is derived from it once: a child that met
/// its goal passed the step, a child that was stopped stopped it, with the same actor, and every
/// other end of the child failed it. So this event names no child run, and a child whose end is
/// taken back does not open the step again. A gate that a person answered names the needs-you item,
/// whose answer names who, and passed or failed by it, since a gate has those two endings; a gate
/// that a check decided names none, and so does a step that was stopped, since a stop is no answer.
/// The actor is none, a person or a rule. Where its `outcome` is `stopped`, the actor is a person
/// or a rule: who stopped it, as who stops a run. Where its `outcome` is `passed` or `failed`, the
/// actor is none: so no decision is said in two places. Serialised as
/// `{"step":"review","kind":"script","visit":1,"item":[],"outcome":"passed","exit":{"kind":"code","code":0},"output":"sha256:...","answered":null,"outputs":[{"name":"summary","body":"sha256:..."}]}`.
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
    /// What the process of a script step printed, as a body, where it ran and its output was kept.
    /// Only a script step names one.
    pub output: Option<BodyRef>,
    /// The needs-you item whose answer decided a gate step, where a person was asked, so that the
    /// step passed or failed by it; a step that was stopped names none. The item names this step
    /// instance as well: this end stands for how the step ended and which item
    /// decided it, and a reader of both events reports a difference.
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

    /// A script step's exit fits its outcome, and only a script step names an exit or an output;
    /// only a gate that passed or failed names an answer; the outputs are sorted by name, each
    /// once; and only a step that was stopped names an actor, a person or a rule.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let script = self.kind == WorkflowStepKind::Script;
        let passed = self.outcome == StepOutcome::Passed;
        if self
            .exit
            .is_some_and(|exit| !script || exit.passed() != passed)
        {
            return Err(EventError::Step);
        }
        if self.output.is_some() && !script {
            return Err(EventError::Step);
        }
        let answerable =
            self.kind == WorkflowStepKind::Gate && self.outcome != StepOutcome::Stopped;
        if self.answered.is_some() && !answerable {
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
    /// It was stopped before it ended, by a person or by a rule, as a run is stopped.
    Stopped,
}

/// `loop.iteration`: a loop went round once, and its condition was checked
/// (`docs/concepts/loop.md`).
///
/// The actor is a rule: the loop, by its name. The iteration belongs to the run, or to the agent
/// that the loop prompts, and names the going of the loop it belongs to, which every iteration of
/// that going and every run that its body opened name alike. It says how the condition was checked,
/// by its kind: a script names how it ended, how long it took and what it printed, and held exactly
/// when it returned 0; a checklist names its task, a verifier its agent and the review, and a
/// person the needs-you item whose answer decided. What the condition printed and the diff that the
/// iteration produced are bodies, by which Hive compares iterations for progress. Where the loop
/// stopped after this iteration, the stop rule that fired is named, and a loop whose condition held
/// stops by that and by no stop rule; a loop that a stop rule ended raises a needs-you item that
/// names this iteration. Serialised as
/// `{"loop":"<id>","number":3,"condition":"not_held","checked":{"kind":"script","exit":{"kind":"code","code":1},"took":1200,"output":null},"diff":null,"stopped":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Iteration {
    /// The going of the loop that this iteration belongs to.
    pub r#loop: LoopId,
    /// Which iteration it is, from 1 to 4294967295.
    pub number: NonZeroU32,
    /// Whether the condition held after it. Where a person decided it, this is the answer as it
    /// stood when the iteration was written, and it stands for the iteration; a later answer
    /// that overturns it is a fact of the item, as a review and its tick are, and a reader of
    /// both events reports the difference.
    pub condition: ConditionResult,
    /// How the condition was checked, by its kind.
    pub checked: ConditionCheck,
    /// The diff that the iteration produced, as a body, or `None` where its body produced none.
    pub diff: Option<BodyRef>,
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

    /// The actor is a rule. A script's exit fits the condition, and a condition that held names no
    /// stop rule ([`EventError::Iteration`]).
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if !matches!(event.actor, Some(Actor::Rule { .. })) {
            return Err(EventError::Actor);
        }
        let held = self.condition == ConditionResult::Held;
        let exit_fits = match self.checked {
            ConditionCheck::Script { exit, .. } => exit.passed() == held,
            _ => true,
        };
        if !exit_fits || (held && self.stopped.is_some()) {
            return Err(EventError::Iteration);
        }
        Ok(())
    }
}

/// How the condition of a loop was checked, by its kind (`docs/concepts/loop.md`): a script's exit
/// code, a complete checklist, a verifier agent's verdict, or a person's answer.
///
/// Serialised with its kind:
/// `{"kind":"script","exit":{"kind":"code","code":0},"took":1200,"output":"sha256:..."}`,
/// `{"kind":"checklist","task":"<id>"}`, `{"kind":"verifier","agent":"<id>","review":"sha256:..."}`
/// or `{"kind":"person","item":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConditionCheck {
    /// A script ran, and its exit code decided: the condition held exactly when it returned 0.
    Script {
        /// How it ended.
        exit: ExitStatus,
        /// How long it took.
        took: Duration,
        /// What it printed, as a body, or `None` where nothing was kept. Its tail is the last lines
        /// that a page shows.
        output: Option<BodyRef>,
    },
    /// The checklist of a task decided: the condition held where every item was ticked.
    Checklist {
        /// The task.
        task: TaskId,
    },
    /// A verifier agent decided, with a review.
    Verifier {
        /// The verifier.
        agent: AgentId,
        /// Its review, as a body.
        review: BodyRef,
    },
    /// A person decided, by the answer to a needs-you item, a question about the loop's condition.
    Person {
        /// The item whose answer decided. The item is a question, which its own event says, so
        /// only a reader of both events sees a difference.
        item: NeedsYouId,
    },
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
    /// The loop's own budget, which its definition states.
    Budget,
    /// The time allowed.
    WallClock,
    /// No change across the iterations allowed without progress.
    NoProgress,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Event;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::strategy::{assert_covers, condition_check, kinds_without_fields, schedule_fired};
    use proptest::strategy::Strategy;

    #[test]
    fn the_generators_draw_every_unmet_condition_and_every_check_of_a_condition() {
        assert_covers(condition_check());
        assert_covers(
            schedule_fired().prop_filter_map("a firing that names no unmet condition", |fired| {
                fired.unmet.first().copied()
            }),
        );
        assert!(kinds_without_fields::<ConditionCheck>().is_empty());
    }

    const NIGHTLY: &str = r#"{"kind":"schedule","schedule":"nightly-import","project":"019af463-8f9b-7006-8203-040506070809"}"#;
    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    /// The data of a firing, with this outcome and these unmet conditions.
    fn firing(outcome: &str, unmet: &str) -> String {
        format!(r#"{{"due":"2026-12-06T02:00:00.000Z","outcome":"{outcome}","unmet":{unmet}}}"#)
    }

    /// Reads a firing whose unmet conditions fit its outcome.
    fn fired(outcome: &str, actor: &str, depth: Depth) -> Result<(), EventError> {
        let waits = matches!(outcome, "deferred" | "held");
        let data = firing(outcome, if waits { r#"["account"]"# } else { "[]" });
        read(&text(EVENT, "schedule.fired", &data, actor, depth)).map(|_| ())
    }

    #[test]
    fn a_firing_is_the_schedule_s_and_belongs_to_a_run_when_it_started_one() {
        let started = firing("started", "[]");
        round_trip(&text(
            EVENT,
            "schedule.fired",
            &started,
            NIGHTLY,
            Depth::Run,
        ));
        // A schedule of the installation's own names no project, and the firing names none either.
        let own =
            r#"{"due":"2026-12-06T02:00:00.000Z","outcome":"held","unmet":["node","budget"]}"#;
        let installation = r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#;
        round_trip(&text(
            EVENT,
            "schedule.fired",
            own,
            installation,
            Depth::Installation,
        ));
        let with_project =
            firing("skipped", "[]").replace("}", &format!(r#","project":"{OTHER}"}}"#));
        assert!(matches!(
            read(&text(
                EVENT,
                "schedule.fired",
                &with_project,
                NIGHTLY,
                Depth::Installation
            )),
            Err(EventError::Data { .. })
        ));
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
    fn a_firing_names_the_conditions_that_did_not_hold_exactly_when_it_waits() {
        let read_firing = |outcome: &str, unmet: &str| {
            let depth = if outcome == "started" {
                Depth::Run
            } else {
                Depth::Installation
            };
            let data = firing(outcome, unmet);
            read(&text(EVENT, "schedule.fired", &data, NIGHTLY, depth)).map(|_| ())
        };
        for unmet in [
            r#"["node"]"#,
            r#"["budget"]"#,
            r#"["account","budget"]"#,
            r#"["node","account","budget"]"#,
        ] {
            for outcome in ["deferred", "held"] {
                assert_eq!(read_firing(outcome, unmet), Ok(()), "{outcome} {unmet}");
            }
        }
        for outcome in ["started", "queued", "skipped", "missed"] {
            assert_eq!(read_firing(outcome, "[]"), Ok(()), "{outcome}");
        }
        let broken = [
            ("deferred", "[]"),
            ("held", "[]"),
            ("started", r#"["node"]"#),
            ("queued", r#"["account"]"#),
            ("skipped", r#"["budget"]"#),
            ("missed", r#"["node","budget"]"#),
            ("held", r#"["budget","node"]"#),
            ("deferred", r#"["account","account"]"#),
        ];
        for (outcome, unmet) in broken {
            assert_eq!(
                read_firing(outcome, unmet),
                Err(EventError::Firing),
                "schedule.fired with the outcome {outcome} and the unmet conditions {unmet} is read. A firing names the conditions that did not hold, in the order node, account, budget and each once, exactly when it was deferred or held. Hold that in Fired::check in src/event/schedule.rs and refuse a breach with EventError::Firing"
            );
        }
        let unknown = firing("held", r#"["weather"]"#);
        assert!(matches!(
            read(&text(
                EVENT,
                "schedule.fired",
                &unknown,
                NIGHTLY,
                Depth::Installation
            )),
            Err(EventError::Data { .. })
        ));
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
    fn a_step_ends_by_its_kind_and_only_a_script_step_names_what_it_printed() {
        let finished = |kind: &str, outcome: &str, exit: &str, output: &str, actor: &str| {
            let data = format!(
                r#"{{"step":"review","kind":"{kind}","visit":1,"item":[],"outcome":"{outcome}","exit":{exit},"output":{output},"answered":null,"outputs":[]}}"#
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
        let printed = format!(r#""{BODY}""#);
        let ok = finished("script", "passed", &code(0), &printed, "null").unwrap();
        round_trip(&serde_json::to_string(&ok).unwrap());
        assert!(finished("swarm", "passed", "null", "null", "null").is_ok());
        assert!(finished("script", "failed", &code(2), "null", "null").is_ok());
        assert!(finished("script", "failed", "null", "null", "null").is_ok());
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
        for kind in ["agent", "swarm", "gate", "wait", "foreach"] {
            for (outcome, actor) in [("passed", "null"), ("failed", "null"), ("stopped", PERSON)] {
                assert_eq!(
                    finished(kind, outcome, "null", &printed, actor).map(|_| ()),
                    step,
                    "workflow.step_finished of a step of the kind {kind} that {outcome} and names what a process printed is read. Only a script step names an output: hold that in StepFinished::check in src/event/schedule.rs and refuse a breach with EventError::Step"
                );
            }
        }
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let by_agent = finished("agent", "stopped", "null", "null", &agent);
        assert_eq!(by_agent.unwrap_err(), EventError::Actor);
        let stopped_by_nobody = finished("agent", "stopped", "null", "null", "null");
        assert_eq!(stopped_by_nobody.unwrap_err(), EventError::NoActor);
        // The child run of a swarm step names the step instance in its own start, so the end of
        // the step names no run.
        let with_run = format!(
            r#"{{"step":"review","kind":"swarm","visit":1,"item":[],"outcome":"passed","exit":null,"output":null,"run":"{OTHER}","answered":null,"outputs":[]}}"#
        );
        assert!(matches!(
            read(&text(
                EVENT,
                "workflow.step_finished",
                &with_run,
                "null",
                Depth::Run
            )),
            Err(EventError::Data { .. })
        ));
    }

    #[test]
    fn a_gate_names_the_item_that_answered_it_and_no_actor() {
        let item = format!(r#""{OTHER}""#);
        let gate = |kind: &str, answered: &str, actor: &str| {
            let data = format!(
                r#"{{"step":"approve","kind":"{kind}","visit":2,"item":[0,4],"outcome":"failed","exit":null,"output":null,"answered":{answered},"outputs":[]}}"#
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
        // A gate ends with the decision, or it is stopped with its step before anyone decided, and
        // then its step's end names no answer (`docs/concepts/workflow.md`).
        let stopped = |answered: &str| {
            let data = format!(
                r#"{{"step":"approve","kind":"gate","visit":2,"item":[0,4],"outcome":"stopped","exit":null,"output":null,"answered":{answered},"outputs":[]}}"#
            );
            read(&text(
                EVENT,
                "workflow.step_finished",
                &data,
                PERSON,
                Depth::Run,
            ))
            .map(|_| ())
        };
        assert_eq!(stopped("null"), Ok(()));
        assert_eq!(
            stopped(&item),
            Err(EventError::Step),
            "workflow.step_finished of a gate that was stopped and names the item that answered it is read. A gate passes or fails by the answer of its item, and a stop is no answer (docs/concepts/workflow.md): hold that in StepFinished::check in src/event/schedule.rs and refuse a breach with EventError::Step"
        );
    }

    #[test]
    fn a_step_carries_its_outputs_sorted_by_name_each_once() {
        let output = |name: &str| format!(r#"{{"name":"{name}","body":"{BODY}"}}"#);
        let finished = |outputs: &[&str]| {
            let outputs: Vec<String> = outputs.iter().map(|name| output(name)).collect();
            let data = format!(
                r#"{{"step":"draft","kind":"agent","visit":1,"item":[],"outcome":"passed","exit":null,"output":null,"answered":null,"outputs":[{}]}}"#,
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

    const LOOP: &str = r#"{"kind":"rule","rule":"until-green","project":null}"#;

    /// Reads an iteration of the going `OTHER` of a loop.
    fn iteration(
        number: u32,
        condition: &str,
        checked: &str,
        stopped: &str,
        actor: &str,
    ) -> Result<Event, EventError> {
        let data = format!(
            r#"{{"loop":"{OTHER}","number":{number},"condition":"{condition}","checked":{checked},"diff":null,"stopped":{stopped}}}"#
        );
        read(&text(EVENT, "loop.iteration", &data, actor, Depth::Run))
    }

    /// A check of a condition by a script that ended with this status.
    fn script(exit: &str) -> String {
        format!(r#"{{"kind":"script","exit":{exit},"took":1200,"output":null}}"#)
    }

    #[test]
    fn a_loop_goes_round_by_its_rule_and_its_condition_fits_its_script() {
        let code = |code: u32| script(&format!(r#"{{"kind":"code","code":{code}}}"#));
        let ok = iteration(3, "not_held", &code(1), r#""no_progress""#, LOOP).unwrap();
        round_trip(&serde_json::to_string(&ok).unwrap());
        assert!(iteration(4, "held", &code(0), "null", LOOP).is_ok());
        assert!(iteration(u32::MAX, "held", &code(0), "null", LOOP).is_ok());
        assert!(matches!(
            iteration(0, "held", &code(0), "null", LOOP),
            Err(EventError::Data { .. })
        ));
        let wrong = Err(EventError::Iteration);
        assert_eq!(
            iteration(2, "held", &code(1), "null", LOOP).map(|_| ()),
            wrong
        );
        assert_eq!(
            iteration(
                2,
                "held",
                &script(r#"{"kind":"signal","signal":9}"#),
                "null",
                LOOP
            )
            .map(|_| ()),
            wrong
        );
        assert_eq!(
            iteration(2, "not_held", &code(0), "null", LOOP).map(|_| ()),
            wrong
        );
        let stopped = iteration(2, "held", &code(0), r#""budget""#, LOOP);
        assert_eq!(stopped.map(|_| ()), wrong);
        let by_person = iteration(1, "held", &code(0), "null", PERSON);
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
        let untimed = r#"{"kind":"script","exit":{"kind":"code","code":0},"output":null}"#;
        assert!(matches!(
            iteration(1, "held", untimed, "null", LOOP),
            Err(EventError::Data { .. })
        ));
    }

    #[test]
    fn a_loop_names_how_its_condition_was_checked_by_its_kind() {
        let checks = [
            format!(r#"{{"kind":"checklist","task":"{OTHER}"}}"#),
            format!(r#"{{"kind":"verifier","agent":"{AGENT}","review":"{BODY}"}}"#),
            format!(r#"{{"kind":"person","item":"{OTHER}"}}"#),
        ];
        for checked in &checks {
            for condition in ["held", "not_held"] {
                let event = iteration(2, condition, checked, "null", LOOP).unwrap();
                round_trip(&serde_json::to_string(&event).unwrap());
            }
            let stopped = iteration(2, "not_held", checked, r#""max_iterations""#, LOOP);
            assert!(stopped.is_ok(), "{checked}");
            let held_and_stopped = iteration(2, "held", checked, r#""wall_clock""#, LOOP);
            assert_eq!(
                held_and_stopped.unwrap_err(),
                EventError::Iteration,
                "{checked}"
            );
        }
        let with_diff = format!(
            r#"{{"loop":"{OTHER}","number":2,"condition":"not_held","checked":{},"diff":"{BODY}","stopped":null}}"#,
            checks[0]
        );
        round_trip(&text(
            EVENT,
            "loop.iteration",
            &with_diff,
            LOOP,
            Depth::Agent,
        ));
        for checked in [
            r#"{"kind":"model"}"#.to_owned(),
            format!(r#"{{"kind":"checklist","task":"{OTHER}","exit":{{"kind":"code","code":0}}}}"#),
            format!(r#"{{"kind":"verifier","agent":"{AGENT}"}}"#),
        ] {
            assert!(
                matches!(
                    iteration(2, "held", &checked, "null", LOOP),
                    Err(EventError::Data { .. })
                ),
                "{checked}"
            );
        }
    }
}
