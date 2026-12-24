//! The run: what the person asked for.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::StepInstance;
use super::{SpineError, check_forest, checked};
use crate::actor::Actor;
use crate::id::{ExternalId, LoopId, PersonId, ProjectId, RunId};
use crate::name::{RunName, SwarmName, WorkflowName};
use crate::time::Timestamp;

checked! {
    /// One execution toward one goal, from its trigger to its outcome. It owns a tree of agents
    /// and is the unit the cockpit draws.
    ///
    /// A run belongs to one project. It outlives its sessions: a coordinator that rotated four
    /// times is still one run. It names a parent run exactly when another run started it, the step
    /// that opened it exactly when a rule of the parent's workflow started it, the going of a loop
    /// exactly when a loop started it, and its actor is one that can pull its trigger. Serialised
    /// as its fields,
    /// `{"id":"<id>","project":"<id>","name":"export-214","trigger":"person","parent":null,"step":null,"loop":null,"started_by":{...},"owner":"<id>","shape":{"kind":"one_agent"},"ticket":null,"started_at":"...","end":null}`.
    Run(RunFields) = "RunFields"
}

/// The fields of a run, as they are written. [`Run::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunFields {
    /// The run's id. It is what refers to the run for good.
    pub id: RunId,
    /// The project the run belongs to.
    pub project: ProjectId,
    /// The run's name within its project, such as `export-214`. With the project it is the run's
    /// address, as in `hive tree export-214`.
    pub name: RunName,
    /// What started the run.
    pub trigger: Trigger,
    /// The run that started this one, exactly when the trigger is [`Trigger::Run`].
    ///
    /// A run that a person started as a follow-up of a finished run (the linked run of
    /// `docs/concepts/run.md`) names no parent here: whether and how such a link is recorded is an
    /// open question of that page.
    pub parent: Option<RunId>,
    /// The instance of the step of the parent run's workflow that opened this run, exactly when
    /// the trigger is [`Trigger::Run`] and a rule started it: a rule of the workflow starts the
    /// child run of a `swarm` step.
    pub step: Option<StepInstance>,
    /// The going of the loop that started this run, exactly when the trigger is [`Trigger::Loop`].
    #[serde(rename = "loop")]
    pub r#loop: Option<LoopId>,
    /// Who caused the run to start. For a run the person started by hand, that person. A schedule
    /// or a rule that started it is declared by the run's project or by an ancestor of it, since a
    /// definition goes down the project tree, or is one of the installation's own. The run holds
    /// no project tree, so no rule of the run holds that.
    pub started_by: Actor,
    /// The person who owns the run, from its start: its needs-you items go to that person first.
    pub owner: PersonId,
    /// The formation that the trigger named, as `run.started` carries it, or `None` where it named
    /// none. The run's shape is the one that [`shape_of`] gives, from this and the plan.
    pub shape: Option<Shape>,
    /// The ticket the run is linked to, by its id in the tracker of the run's project. A run that a
    /// ticket event started is linked to that ticket.
    pub ticket: Option<ExternalId>,
    /// When the trigger fired, or when Hive first saw a run that the person started by hand.
    pub started_at: Timestamp,
    /// How and when the run ended, or `None` while it goes on.
    pub end: Option<RunEnd>,
}

impl RunFields {
    /// The run's own rules: the parent run, the actor of the trigger, the step that opened it, the
    /// going of a loop, and the ticket.
    fn check(&self) -> Result<(), SpineError> {
        match (self.trigger, self.parent) {
            (Trigger::Run, Some(parent)) if parent != self.id => {}
            (Trigger::Run, _) | (_, Some(_)) => return Err(SpineError::RunParent),
            (_, None) => {}
        }
        if !self.trigger.admits(&self.started_by) {
            return Err(SpineError::StartedBy);
        }
        let by_a_step =
            self.trigger == Trigger::Run && matches!(self.started_by, Actor::Rule { .. });
        if self.step.is_some() != by_a_step {
            return Err(SpineError::RunStep);
        }
        if self.r#loop.is_some() != (self.trigger == Trigger::Loop) {
            return Err(SpineError::RunLoop);
        }
        if self.trigger == Trigger::Ticket && self.ticket.is_none() {
            return Err(SpineError::NoTicket);
        }
        Ok(())
    }
}

impl Run {
    /// Whether the run's end comes before its start: a finding about the clocks, and no broken
    /// rule, because the end may come from the clock of another node.
    pub fn ends_before_start(&self) -> bool {
        self.end
            .as_ref()
            .is_some_and(|end| end.at < self.started_at)
    }
}

/// Checks runs together: they form a forest, in which no run appears twice, every parent run is
/// among them and no chain of parent runs leads in a circle, and no two runs of one project share
/// a name, so that a name within a project names one run. A name is not given again once its run
/// has ended, because an address in an older record has to keep naming that run.
pub fn check_runs(runs: &[Run]) -> Result<(), SpineError> {
    check_forest(runs.iter().map(|run| (run.id, run.parent)))?;
    let mut addresses = BTreeSet::new();
    if !runs
        .iter()
        .all(|run| addresses.insert((run.project, &run.name)))
    {
        return Err(SpineError::DuplicateName);
    }
    Ok(())
}

/// The shape of a run, from the three events that name one: the shape of its latest
/// `plan.checked`, else of its latest `plan.matched`, else what `run.started` named, which is
/// never corrected. `None` where none names one, as while the planner drafts a definition. Each
/// argument is the shape of the latest such event of the run, or `None` where it has none.
///
/// Each later word of the planner stands over the one before it, and the start is the first. The
/// projection gives [`check_agents`](super::check_agents) the shape that this returns.
pub fn shape_of<'a>(
    started: Option<&'a Shape>,
    matched: Option<&'a Shape>,
    checked: Option<&'a Shape>,
) -> Option<&'a Shape> {
    checked.or(matched).or(started)
}

/// What starts a run.
///
/// Serialised as `"person"`, `"schedule"`, `"loop"`, `"ticket"` or `"run"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// A person's prompt, through Hive or typed into a harness by hand. A person started it.
    Person,
    /// A schedule that fired. The schedule started it.
    Schedule,
    /// A loop that repeats a run until its condition holds. The loop, a rule, started it.
    Loop,
    /// An event of a ticket in the project's tracker. The project's rule for ticket events
    /// started it, or a person.
    Ticket,
    /// Another run, named as the parent. An agent of that run started it, or a rule of its
    /// workflow.
    Run,
}

impl Trigger {
    /// Whether this actor can have pulled the trigger.
    pub fn admits(self, actor: &Actor) -> bool {
        match self {
            Self::Person => matches!(actor, Actor::Person { .. }),
            Self::Schedule => matches!(actor, Actor::Schedule { .. }),
            Self::Loop => matches!(actor, Actor::Rule { .. }),
            Self::Ticket => matches!(actor, Actor::Rule { .. } | Actor::Person { .. }),
            Self::Run => matches!(actor, Actor::Agent { .. } | Actor::Rule { .. }),
        }
    }
}

/// The formation a run takes: one agent alone, a swarm or a workflow.
///
/// Serialised with its kind: `{"kind":"one_agent"}`, `{"kind":"swarm","swarm":"<name>"}` or
/// `{"kind":"workflow","workflow":"<name>"}`. A kind without fields is an empty struct variant, so
/// that it refuses an unknown field as the others do.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    /// One agent alone, as every run that Hive adopts from a session started by hand.
    OneAgent {},
    /// A swarm, by the name of its definition.
    Swarm {
        /// The swarm.
        swarm: SwarmName,
    },
    /// A workflow, by the name of its definition.
    Workflow {
        /// The workflow.
        workflow: WorkflowName,
    },
}

/// How a run ended: when, and with which outcome.
///
/// Serialised as `{"at":"2026-12-06T18:37:12.000Z","outcome":"met"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunEnd {
    /// When the run ended.
    pub at: Timestamp,
    /// What became of its goal, or that the run was closed without a word on it.
    pub outcome: RunOutcome,
}

/// What became of a run's goal, or that nobody said.
///
/// Serialised as `"met"`, `"given_up"`, `"failed"`, `"stopped"`, `"closed"` or `"not_started"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    /// The goal was met: its definition of done holds.
    Met,
    /// The run's own agents gave the goal up.
    GivenUp,
    /// The run failed: work it depends on failed and the run could not go on, such as a workflow
    /// step whose retries were spent.
    Failed,
    /// The run was stopped by a person or by a rule, such as a rule for a budget that ran out. No
    /// page lets an agent or a schedule stop a run, and a step of a workflow that a stopped child
    /// run stops is stopped by the same actor, so who stops a run and who stops a step are one set.
    Stopped,
    /// The run was closed because nothing happened on it for a set time, as an adopted run whose
    /// root agent has ended, and nobody said what became of its goal.
    Closed,
    /// The run's plan was rejected, or its item expired before the plan was ready, so no agent of
    /// the work started. Or a launch opened the run for its session, and the session never began. A run that
    /// was stopped after its plan was approved is `stopped`.
    NotStarted,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{
        any_run_fields, assert_covers, config, kinds_without_fields, shape, variants,
    };
    use proptest::prelude::*;

    const RUN: &str = "019af463-8f9b-7001-8203-040506070809";
    const PROJECT: &str = "019af463-8f9b-7002-8203-040506070809";
    const WHO: &str = "019af463-8f9b-7003-8203-040506070809";
    const PARENT: &str = "019af463-8f9b-7004-8203-040506070809";
    const PERSON: &str = r#"{"kind":"person","person":"019af463-8f9b-7003-8203-040506070809"}"#;

    const STEP: &str = r#"{"step":"split","visit":2,"item":[0,3]}"#;
    const LOOP: &str = "019af463-8f9b-7005-8203-040506070809";

    fn json(trigger: &str, parent: &str, by: &str, ticket: &str, end: &str) -> String {
        let going = if trigger == "loop" {
            format!(r#""{LOOP}""#)
        } else {
            "null".to_owned()
        };
        opened(trigger, parent, "null", &going, by, ticket, end)
    }

    fn opened(
        trigger: &str,
        parent: &str,
        step: &str,
        going: &str,
        by: &str,
        ticket: &str,
        end: &str,
    ) -> String {
        format!(
            r#"{{"id":"{RUN}","project":"{PROJECT}","name":"export-214","trigger":"{trigger}","parent":{parent},"step":{step},"loop":{going},"started_by":{by},"owner":"{WHO}","shape":{{"kind":"one_agent"}},"ticket":{ticket},"started_at":"2026-12-06T15:25:00.000Z","end":{end}}}"#
        )
    }

    fn read(text: &str) -> Result<Run, serde_json::Error> {
        serde_json::from_str(text)
    }

    #[test]
    fn a_run_is_written_as_its_fields() {
        let end = r#"{"at":"2026-12-06T18:37:12.000Z","outcome":"given_up"}"#;
        let agent = format!(r#"{{"kind":"agent","agent":"{WHO}"}}"#);
        let by_rule = r#"{"kind":"rule","rule":"ready-for-agent","project":null}"#;
        let parent = format!(r#""{PARENT}""#);
        let of_a_step = opened("run", &parent, STEP, "null", by_rule, "null", "null");
        for text in [
            json("person", "null", PERSON, "null", "null"),
            json("run", &parent, &agent, r#""214""#, end),
            json("ticket", "null", by_rule, r#""PROJ-123""#, "null"),
            json("loop", "null", by_rule, "null", "null"),
            of_a_step.clone(),
            of_a_step.replace(r#"{"kind":"one_agent"}"#, "null"),
        ] {
            let run = read(&text).unwrap();
            assert_eq!(serde_json::to_string(&run).unwrap(), text);
        }
        let ownerless = json("person", "null", PERSON, "null", "null")
            .replace(&format!(r#""owner":"{WHO}","#), "");
        assert!(read(&ownerless).is_err());
        let shapes = [
            Shape::OneAgent {},
            Shape::Swarm {
                swarm: "feature-delivery".parse().unwrap(),
            },
            Shape::Workflow {
                workflow: "daily-import".parse().unwrap(),
            },
        ];
        assert_eq!(
            serde_json::to_string(&shapes).unwrap(),
            r#"[{"kind":"one_agent"},{"kind":"swarm","swarm":"feature-delivery"},{"kind":"workflow","workflow":"daily-import"}]"#
        );
        let outcomes = [
            RunOutcome::Met,
            RunOutcome::GivenUp,
            RunOutcome::Failed,
            RunOutcome::Stopped,
            RunOutcome::Closed,
            RunOutcome::NotStarted,
        ];
        assert_eq!(
            serde_json::to_string(&outcomes).unwrap(),
            r#"["met","given_up","failed","stopped","closed","not_started"]"#
        );
        assert_eq!(variants::<RunOutcome>().len(), outcomes.len());
        let triggers = [
            Trigger::Person,
            Trigger::Schedule,
            Trigger::Loop,
            Trigger::Ticket,
            Trigger::Run,
        ];
        assert_eq!(
            serde_json::to_string(&triggers).unwrap(),
            r#"["person","schedule","loop","ticket","run"]"#
        );
        let unnamed =
            json("person", "null", PERSON, "null", "null").replace(r#""name":"export-214","#, "");
        assert!(read(&unnamed).is_err());
    }

    #[test]
    fn a_run_names_the_step_that_opened_it_exactly_when_a_rule_of_its_parent_started_it() {
        let parent = format!(r#""{PARENT}""#);
        let agent = format!(r#"{{"kind":"agent","agent":"{WHO}"}}"#);
        let rule = r#"{"kind":"rule","rule":"split-the-batch","project":null}"#;
        let fields = |trigger: Trigger, by: &str, step: bool| {
            let mut fields = read(&opened("run", &parent, STEP, "null", rule, "null", "null"))
                .unwrap()
                .into_fields();
            fields.trigger = trigger;
            fields.started_by = serde_json::from_str(by).unwrap();
            if trigger != Trigger::Run {
                fields.parent = None;
            }
            if trigger == Trigger::Loop {
                fields.r#loop = Some(LOOP.parse().unwrap());
            }
            if !step {
                fields.step = None;
            }
            Run::new(fields).map(|_| ())
        };
        assert_eq!(fields(Trigger::Run, rule, true), Ok(()));
        assert_eq!(fields(Trigger::Run, &agent, false), Ok(()));
        for (trigger, by, step) in [
            (Trigger::Run, rule, false),
            (Trigger::Run, agent.as_str(), true),
            (Trigger::Loop, rule, true),
            (Trigger::Ticket, rule, true),
            (Trigger::Person, PERSON, true),
        ] {
            assert_eq!(
                fields(trigger, by, step),
                Err(SpineError::RunStep),
                "a run with the trigger {trigger:?}, started by {by}, with the step {step} is made. A run names the step that opened it exactly when a rule of its parent's workflow started it: hold that in RunFields::check in src/spine/run.rs and refuse a breach with SpineError::RunStep"
            );
        }
    }

    #[test]
    fn a_run_names_the_going_of_a_loop_exactly_when_a_loop_started_it() {
        let rule = r#"{"kind":"rule","rule":"until-green","project":null}"#;
        let going = format!(r#""{LOOP}""#);
        assert!(read(&json("loop", "null", rule, "null", "null")).is_ok());
        let without = opened("loop", "null", "null", "null", rule, "null", "null");
        let fields = |text: &str| {
            let mut fields = read(&json("person", "null", PERSON, "null", "null"))
                .unwrap()
                .into_fields();
            let other: RunFields = serde_json::from_str(text).unwrap();
            fields.trigger = other.trigger;
            fields.started_by = other.started_by;
            fields.r#loop = other.r#loop;
            Run::new(fields)
        };
        let refused = |what: &str| {
            format!(
                "a run {what} is made. A run names the going of a loop exactly when a loop started it: hold that in RunFields::check in src/spine/run.rs and refuse a breach with SpineError::RunLoop"
            )
        };
        assert_eq!(
            fields(&without),
            Err(SpineError::RunLoop),
            "{}",
            refused("that a loop started without its going")
        );
        let stray = opened("person", "null", "null", &going, PERSON, "null", "null");
        assert_eq!(
            fields(&stray),
            Err(SpineError::RunLoop),
            "{}",
            refused("that a person started with the going of a loop")
        );
        assert!(read(&stray).is_err(), "{}", refused("read from a text"));
        let schedule = r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#;
        let scheduled = opened("schedule", "null", "null", &going, schedule, "null", "null");
        assert_eq!(
            fields(&scheduled),
            Err(SpineError::RunLoop),
            "{}",
            refused("that a schedule started with the going of a loop")
        );
    }

    #[test]
    fn the_shape_of_a_run_is_its_latest_plan_else_its_start() {
        let one = Shape::OneAgent {};
        let swarm = Shape::Swarm {
            swarm: "feature-delivery".parse().unwrap(),
        };
        let workflow = Shape::Workflow {
            workflow: "episode".parse().unwrap(),
        };
        assert_eq!(shape_of(None, None, None), None);
        assert_eq!(shape_of(Some(&one), None, None), Some(&one));
        assert_eq!(shape_of(Some(&one), Some(&swarm), None), Some(&swarm));
        assert_eq!(shape_of(None, Some(&swarm), None), Some(&swarm));
        assert_eq!(
            shape_of(Some(&one), Some(&swarm), Some(&workflow)),
            Some(&workflow)
        );
        assert_eq!(shape_of(None, None, Some(&workflow)), Some(&workflow));
        assert_eq!(shape_of(Some(&one), None, Some(&swarm)), Some(&swarm));
    }

    #[test]
    fn a_shape_without_fields_refuses_an_unknown_field() {
        assert_eq!(kinds_without_fields::<Shape>(), ["one_agent"].into());
        assert_covers(shape());
    }

    #[test]
    fn a_run_names_a_parent_run_only_when_one_started_it() {
        let agent = format!(r#"{{"kind":"agent","agent":"{WHO}"}}"#);
        for (trigger, parent, by) in [
            ("run", "null", agent.as_str()),
            ("person", &format!(r#""{PARENT}""#), PERSON),
            ("run", &format!(r#""{RUN}""#), &agent),
        ] {
            let text = json(trigger, parent, by, "null", "null");
            assert!(
                read(&text).is_err(),
                "a run with the trigger {trigger} and the parent {parent} is read. A run names a parent run exactly when another run started it: hold that in RunFields::check in src/spine/run.rs and refuse a breach with SpineError::RunParent"
            );
        }
    }

    #[test]
    fn a_run_is_started_by_an_actor_that_fits_its_trigger() {
        let actors = [
            Actor::Person {
                person: WHO.parse().unwrap(),
            },
            Actor::Agent {
                agent: WHO.parse().unwrap(),
            },
            Actor::Schedule {
                schedule: "nightly-import".parse().unwrap(),
                project: Some(PROJECT.parse().unwrap()),
            },
            Actor::Rule {
                rule: "until-green".parse().unwrap(),
                project: None,
            },
        ];
        // Which of a person, an agent, a schedule and a rule can pull each trigger.
        let table = [
            (Trigger::Person, [true, false, false, false]),
            (Trigger::Schedule, [false, false, true, false]),
            (Trigger::Loop, [false, false, false, true]),
            (Trigger::Ticket, [true, false, false, true]),
            (Trigger::Run, [false, true, false, true]),
        ];
        let named: BTreeSet<String> = table
            .iter()
            .map(|(trigger, _)| serde_json::to_string(trigger).unwrap())
            .collect();
        let every = variants::<Trigger>()
            .into_iter()
            .map(|name| format!(r#""{name}""#));
        assert_eq!(named, every.collect());
        for (trigger, admits) in table {
            for (actor, admitted) in actors.iter().zip(admits) {
                assert_eq!(trigger.admits(actor), admitted, "{trigger:?} {actor:?}");
            }
        }
        let schedule = r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#;
        let rule = r#"{"kind":"rule","rule":"until-green","project":null}"#;
        let fits = |trigger, by| read(&json(trigger, "null", by, r#""214""#, "null")).is_ok();
        assert!(fits("person", PERSON) && !fits("person", schedule));
        let fields = read(&json("ticket", "null", rule, r#""214""#, "null"))
            .unwrap()
            .into_fields();
        let unlinked = RunFields {
            ticket: None,
            ..fields
        };
        assert_eq!(Run::new(unlinked), Err(SpineError::NoTicket));
    }

    /// A schedule or a rule that starts a run may be declared by the run's project, by another
    /// project or by none, for every trigger that a schedule or a rule pulls. A rule that a parent
    /// project declares acts in the runs of its children, and the run holds no project tree, so no
    /// rule of the run can tell an ancestor from any other project: the projection, which has the
    /// tree, reports an actor whose project is neither the run's nor an ancestor of it.
    #[test]
    fn a_schedule_or_a_rule_of_any_project_or_of_none_starts_a_run() {
        let parent = format!(r#""{PARENT}""#);
        let going = format!(r#""{LOOP}""#);
        let by = |kind: &str, project: &str| {
            format!(r#"{{"kind":"{kind}","{kind}":"nightly-import","project":{project}}}"#)
        };
        for (trigger, kind, parent, step, going, ticket) in [
            ("schedule", "schedule", "null", "null", "null", "null"),
            ("loop", "rule", "null", "null", going.as_str(), "null"),
            ("ticket", "rule", "null", "null", "null", r#""214""#),
            ("run", "rule", parent.as_str(), STEP, "null", "null"),
        ] {
            let opened = |project: &str| {
                let text = opened(
                    trigger,
                    parent,
                    step,
                    going,
                    &by(kind, project),
                    ticket,
                    "null",
                );
                let fields: RunFields = serde_json::from_str(&text).unwrap();
                Run::new(fields).map(|_| ())
            };
            for (project, whose) in [
                (format!(r#""{PROJECT}""#), "the run's own project"),
                (format!(r#""{WHO}""#), "another project"),
                ("null".to_owned(), "the installation"),
            ] {
                assert_eq!(
                    opened(&project),
                    Ok(()),
                    "a run of the project {PROJECT} with the trigger {trigger}, started by a {kind} of {whose} ({project}), is refused. A schedule or a rule that a parent project declares acts in the runs of its children, and the run holds no project tree: keep RunFields::check in src/spine/run.rs free of a rule on the project of its actor, which the projection holds with the tree"
                );
            }
        }
    }

    #[test]
    fn a_name_within_a_project_names_one_run() {
        let first = read(&json("person", "null", PERSON, "null", "null")).unwrap();
        let mut fields = first.clone().into_fields();
        fields.id = PARENT.parse().unwrap();
        let namesake = Run::new(fields.clone()).unwrap();
        fields.name = "export-215".parse().unwrap();
        let other_name = Run::new(fields.clone()).unwrap();
        assert_eq!(check_runs(&[first.clone(), other_name]), Ok(()));
        assert_eq!(
            check_runs(&[first.clone(), namesake.clone()]),
            Err(SpineError::DuplicateName)
        );
        let mut elsewhere = namesake.into_fields();
        elsewhere.project = WHO.parse().unwrap();
        assert_eq!(
            check_runs(&[first.clone(), Run::new(elsewhere).unwrap()]),
            Ok(())
        );
        assert_eq!(
            check_runs(&[first.clone(), first]),
            Err(SpineError::Duplicate)
        );
    }

    #[test]
    fn runs_that_start_runs_form_a_tree() {
        let agent = format!(r#"{{"kind":"agent","agent":"{WHO}"}}"#);
        let started_by = |id: &str, name: &str, parent: &str| {
            let text = json("run", r#""parent""#, &agent, "null", "null")
                .replace(RUN, id)
                .replace("export-214", name)
                .replace(r#""parent":"parent""#, &format!(r#""parent":"{parent}""#));
            read(&text).unwrap()
        };
        let root = read(&json("person", "null", PERSON, "null", "null")).unwrap();
        let child = started_by(PARENT, "export-215", RUN);
        let grandchild = started_by(WHO, "export-216", PARENT);
        let tree = [grandchild.clone(), root.clone(), child.clone()];
        assert_eq!(check_runs(&tree), Ok(()));
        assert_eq!(
            check_runs(&[child.clone(), grandchild.clone()]),
            Err(SpineError::UnknownParent)
        );
        let looped = started_by(RUN, "export-214", WHO);
        assert_eq!(
            check_runs(&[looped, child, grandchild]),
            Err(SpineError::Cycle)
        );
    }

    #[test]
    fn an_end_before_the_start_is_a_finding_and_reads() {
        let end = r#"{"at":"2026-12-06T15:24:59.999Z","outcome":"met"}"#;
        let run = read(&json("person", "null", PERSON, "null", end)).unwrap();
        assert!(run.ends_before_start());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_run_keeps_its_rules(fields in any_run_fields()) {
            let read = read(&serde_json::to_string(&fields).unwrap());
            match Run::new(fields) {
                Ok(run) => prop_assert_eq!(read.unwrap(), run),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
