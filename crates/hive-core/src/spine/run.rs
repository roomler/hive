//! The run: what the person asked for.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{SpineError, check_forest, checked};
use crate::actor::Actor;
use crate::id::{ExternalId, ProjectId, RunId};
use crate::name::{RunName, SwarmName, WorkflowName};
use crate::time::Timestamp;

checked! {
    /// One execution toward one goal, from its trigger to its outcome. It owns a tree of agents
    /// and is the unit the cockpit draws.
    ///
    /// A run belongs to one project. It outlives its sessions: a coordinator that rotated four
    /// times is still one run. It names a parent run exactly when another run started it, and its
    /// actor is one that can pull its trigger. Serialised as its fields,
    /// `{"id":"<id>","project":"<id>","name":"export-214","trigger":"person","parent":null,"started_by":{...},"shape":{"kind":"one_agent"},"ticket":null,"started_at":"...","end":null}`.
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
    /// Who caused the run to start. For a run the person started by hand, that person.
    pub started_by: Actor,
    /// The formation the run takes.
    pub shape: Shape,
    /// The ticket the run is linked to, by its id in the tracker of the run's project. A run that a
    /// ticket event started is linked to that ticket.
    pub ticket: Option<ExternalId>,
    /// When the trigger fired, or when Hive first saw a run that the person started by hand.
    pub started_at: Timestamp,
    /// How and when the run ended, or `None` while it goes on.
    pub end: Option<RunEnd>,
}

impl RunFields {
    /// The run's own rules: the parent run, the actor of the trigger, and the ticket.
    fn check(&self) -> Result<(), SpineError> {
        match (self.trigger, self.parent) {
            (Trigger::Run, Some(parent)) if parent != self.id => {}
            (Trigger::Run, _) | (_, Some(_)) => return Err(SpineError::RunParent),
            (_, None) => {}
        }
        if !self.trigger.admits(&self.started_by) {
            return Err(SpineError::StartedBy);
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
/// Serialised as `"met"`, `"given_up"`, `"failed"`, `"stopped"` or `"closed"`.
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
    /// The run was stopped, by a person, a rule or an exhausted budget.
    Stopped,
    /// The run was closed because nothing happened on it for a set time, as an adopted run whose
    /// root agent has ended, and nobody said what became of its goal.
    Closed,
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

    fn json(trigger: &str, parent: &str, by: &str, ticket: &str, end: &str) -> String {
        format!(
            r#"{{"id":"{RUN}","project":"{PROJECT}","name":"export-214","trigger":"{trigger}","parent":{parent},"started_by":{by},"shape":{{"kind":"one_agent"}},"ticket":{ticket},"started_at":"2026-12-06T15:25:00.000Z","end":{end}}}"#
        )
    }

    fn read(text: &str) -> Result<Run, serde_json::Error> {
        serde_json::from_str(text)
    }

    #[test]
    fn a_run_is_written_as_its_fields() {
        let end = r#"{"at":"2026-12-06T18:37:12.000Z","outcome":"given_up"}"#;
        let agent = format!(r#"{{"kind":"agent","agent":"{WHO}"}}"#);
        let by_rule = r#"{"kind":"rule","rule":"ready-for-agent"}"#;
        for text in [
            json("person", "null", PERSON, "null", "null"),
            json("run", &format!(r#""{PARENT}""#), &agent, r#""214""#, end),
            json("ticket", "null", by_rule, r#""PROJ-123""#, "null"),
        ] {
            let run = read(&text).unwrap();
            assert_eq!(serde_json::to_string(&run).unwrap(), text);
        }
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
        ];
        assert_eq!(
            serde_json::to_string(&outcomes).unwrap(),
            r#"["met","given_up","failed","stopped","closed"]"#
        );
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
            assert!(read(&text).is_err(), "{trigger} {parent}");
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
            },
            Actor::Rule {
                rule: "until-green".parse().unwrap(),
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
        let schedule = r#"{"kind":"schedule","schedule":"nightly-import"}"#;
        let rule = r#"{"kind":"rule","rule":"until-green"}"#;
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
