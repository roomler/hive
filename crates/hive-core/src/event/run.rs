//! The run family: a run started, the definitions that it took, a run ended.
//!
//! The envelope's run is the run the event is about. The time a run started or ended is the
//! envelope's time, and who started it is the envelope's actor. A run starts at its trigger. The
//! goal, the inputs and the estimate are the plan's, which the plan family carries after the
//! start: every run that Hive launches passes the planner, a scheduled run and a run that another
//! run started among them (`docs/concepts/planner.md`). A run whose plan is rejected, or whose
//! plan's item expires before the plan is ready, ends as `not_started`: no agent of the work
//! starts. A run that Hive adopted from a session the person started by
//! hand has no planner pass and no event of the plan family: what the harness reports as its plan
//! is the importer's to record (block B13).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Source, Version, Who};
use crate::actor::Actor;
use crate::id::{ExternalId, LoopId, PersonId, ProjectId, RunId};
use crate::name::{RoleName, RunName};
use crate::plan::DefinitionVersion;
use crate::spine::{Run, RunFields, RunOutcome, Shape, StepInstance, Trigger};

/// `run.started`: a trigger fired and a run began, before its plan and before the first agent of
/// the work.
///
/// The actor is a person, an agent, a schedule or a rule: who pulled the trigger, and it fits the
/// trigger. Where its `trigger` is `person`, the actor is a person. Where its `trigger` is
/// `schedule`, the actor is a schedule. Where its `trigger` is `loop`, the actor is a rule: the
/// loop. Where its `trigger` is `ticket`, the actor is a person or a rule. Where its `trigger` is
/// `run`, the actor is an agent or a rule: an agent of the parent run, or a rule of its workflow.
/// The run names a parent run exactly when another run started it, the step of the parent's
/// workflow that opened it exactly when a rule of that workflow started it, the going of a loop
/// exactly when a loop started it, and a run that a ticket event started names the ticket.
///
/// The kind has no key. Hive writes the start of a run that it launched. The start of a run that
/// Hive made up around a session started by hand, whose id is derived from that session, is
/// written by the ingest of the home, once, from the source `hive`, right before the start of
/// that session: an adapter knows no project, person or name of a run, and a session that only an
/// importer saw has its run as well. The ingest asks the tree and the batch that it composes, so a
/// second start of the session, from another source or after a restart, opens nothing.
/// Serialised as
/// `{"project":"<id>","name":"export-214","trigger":"person","parent":null,"step":null,"loop":null,"shape":{"kind":"one_agent"},"ticket":null,"owner":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Started {
    /// The project the run belongs to. A run that Hive adopted belongs to the project that
    /// declares the folder of its session, or the nearest folder above it, on that node, and Hive
    /// keeps a project of its own for a folder that no project declares.
    pub project: ProjectId,
    /// The run's name within its project, never given to another run of that project.
    pub name: RunName,
    /// What started the run.
    pub trigger: Trigger,
    /// The run that started this one, exactly when the trigger is a run.
    pub parent: Option<RunId>,
    /// The instance of the step of the parent run's workflow that opened this run, exactly when
    /// the trigger is a run and a rule is the actor: a rule of the workflow starts the child run
    /// of a `swarm` step (`docs/concepts/workflow.md`). The child's end is the step's outcome.
    pub step: Option<StepInstance>,
    /// The going of the loop that started this run, exactly when the trigger is a loop, so that
    /// the runs of one going are told apart from those of the next.
    #[serde(rename = "loop")]
    pub r#loop: Option<LoopId>,
    /// The formation that the trigger named: `one_agent` for a run that Hive adopted, a swarm or a
    /// workflow where the trigger named one, and `null` where it named none, as for a request that
    /// the planner matches or drafts. It is never corrected: the shape of the run is that of its
    /// latest `plan.checked`, else of its latest `plan.matched`, else this
    /// ([`shape_of`](crate::spine::shape_of)).
    pub shape: Option<Shape>,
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
    /// trigger, the step that opened it, the going of a loop, and the ticket. They are the rules
    /// of [`Run`], held by making the run that this event starts.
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
            step: self.step.clone(),
            r#loop: self.r#loop,
            started_by: actor.clone(),
            owner: self.owner,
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
/// The actor is none, a person, an agent, a schedule or a rule. Where its `outcome` is `met`,
/// `given_up` or `failed`, the actor is none, a person, an agent, a schedule or a rule: such an
/// end names an actor where one decided it. Where its `outcome` is `stopped`, the actor is a
/// person or a rule. A rule stops a run for a budget that ran out, and no page lets an agent or a
/// schedule stop a run; a step of a workflow whose child run was stopped is stopped by the same
/// actor, so the two sets are one. Where its `outcome` is `closed`, the actor is none: such a run
/// was closed by nobody, because nothing happened on it for a set time. Where its `outcome` is
/// `not_started`, the actor is none, a person or a rule. It names who rejected its plan, and no
/// actor where the plan's item expired. One command writes `plan.rejected` and this end, with one
/// actor.
///
/// The kind has no key. Hive writes the end of a run that it launched. The end of a run that Hive
/// made up around a session started by hand follows what a harness's source reported, and one
/// source writes it for its occurrence: the one that the adapter of the harness names.
///
/// The end is what the record says now. No event takes it back on its own: a run's end is taken
/// back when a session of one of its agents that no template started goes on, by
/// `session.resumed` or by a later generation, whatever the outcome was. Serialised as `{"outcome":"met"}`.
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

    /// A closed run names no actor, a stopped run a person or a rule, and a run that did not
    /// start a person, a rule or none.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let person_or_rule = matches!(event.actor, Some(Actor::Person { .. } | Actor::Rule { .. }));
        match (self.outcome, &event.actor) {
            (RunOutcome::Closed, Some(_)) => Err(EventError::Actor),
            (RunOutcome::Stopped, None) => Err(EventError::NoActor),
            (RunOutcome::Stopped | RunOutcome::NotStarted, Some(_)) if !person_or_rule => {
                Err(EventError::Actor)
            }
            _ => Ok(()),
        }
    }
}

/// `run.defined`: the version of each definition that stood for a run when Hive opened it, of the
/// kinds project, router, role and prices (`docs/concepts/project.md`, the sketch).
///
/// They are the definitions of the snapshot of the definition files by which Hive filed the run,
/// under the project that its `run.started` names. For a run that a hook opened, that is the
/// snapshot that stood at its start; for a run that an import opened after the fact, it is the one
/// that stood at the import, as for the run's project. A file that changes while the run goes on
/// leaves the run on the version named here, and a run that opens after the change names the new
/// one.
///
/// The list names every file of the four kinds that the snapshot holds with a version and that
/// comes from Hive, from the installation, or from a root of the run's project or of a project
/// above it in the project tree. A file that no longer loads is named with the version that it
/// last loaded with, which is what the snapshot keeps and the run reads. A file that never loaded
/// has no version and is not named, and neither is a kind of which those roots hold no file: a
/// definition that is absent is not named, and the list says that none stood by leaving it out.
/// Two checkouts of one project may give two versions of one file, and each is named. The list
/// has no upper bound, and it may be empty. It names no file by its path and no place of a
/// machine: the kind, the origin and the name of a role name the file.
///
/// Only Hive writes it, with no actor and with a made id, once for each run, in the batch that
/// holds the run's start, right after `run.started`, at the time of the run's start, so that a
/// crash never leaves the start without it. A later
/// kind of definition whose files a run stands on, such as a swarm or a workflow, joins the list as
/// a new variant of [`Definition`], in a new version of this kind. Serialised as
/// `{"definitions":[{"kind":"router","origin":{"kind":"shipped"},"version":"sha256:..."},{"kind":"role","origin":{"kind":"project","project":"<id>"},"role":"reviewer","version":"sha256:..."}]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Defined {
    /// The definitions, in the order of [`Definition`], each once.
    pub definitions: Vec<Definition>,
}

impl Kind for Defined {
    const NAME: &'static str = "run.defined";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only Hive writes it, and it names its definitions in their order, each once
    /// ([`EventError::Defined`]).
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let in_order = self.definitions.windows(2).all(|pair| pair[0] < pair[1]);
        if event.source != Source::Hive || !in_order {
            return Err(EventError::Defined);
        }
        Ok(())
    }
}

/// One definition that stood for a run: its kind, where its file comes from, the name of a role,
/// and the version of the file. A leaf type of `run.defined`.
///
/// The project, the router and the prices have one file in a root, `project.toml`,
/// `router.toml` and `prices.toml`, so the kind and the origin name the file. A role is named by
/// its name, the stem of its file `roles/<name>.md`. The version is the version of the file, as
/// the registry of the definition files gives it, `sha256:` and the hash of its text, and opaque
/// here as everywhere ([`DefinitionVersion`]).
///
/// The order of a list of them is by kind, in the order project, router, role, prices; then by
/// origin, in the order of [`DefinitionOrigin`]; then a role by its name; then by version. It is
/// the order of the type. Serialised with its kind:
/// `{"kind":"project","origin":{"kind":"project","project":"<id>"},"version":"sha256:..."}`, or
/// `{"kind":"role","origin":{"kind":"installation"},"role":"reviewer","version":"sha256:..."}`.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Definition {
    /// The file of a project, which declares it.
    Project {
        /// Where the file comes from.
        origin: DefinitionOrigin,
        /// The version of the file.
        version: DefinitionVersion,
    },
    /// The rules of the router, its default and its tiers.
    Router {
        /// Where the file comes from.
        origin: DefinitionOrigin,
        /// The version of the file.
        version: DefinitionVersion,
    },
    /// A role.
    Role {
        /// Where the file comes from.
        origin: DefinitionOrigin,
        /// The role, by its name.
        role: RoleName,
        /// The version of the file.
        version: DefinitionVersion,
    },
    /// The price table.
    Prices {
        /// Where the file comes from.
        origin: DefinitionOrigin,
        /// The version of the file.
        version: DefinitionVersion,
    },
}

/// Where the file of a definition comes from: Hive ships it, the installation keeps it in the
/// home, or a project keeps it in a root of its own, a checkout of its repository or its folder in
/// the home. A leaf type of `run.defined`, in this order.
///
/// Serialised with its kind: `{"kind":"shipped"}`, `{"kind":"installation"}` or
/// `{"kind":"project","project":"<id>"}`. A kind without fields is an empty struct variant, so that
/// it refuses an unknown field as the other does.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DefinitionOrigin {
    /// A file that Hive ships, built into the binary.
    Shipped {},
    /// A file of the installation's own, in the home.
    Installation {},
    /// A file of a root of a project.
    Project {
        /// The project, which the project file of the same root declares.
        project: ProjectId,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Data;
    use crate::event::tests::{
        AGENT, EVENT, NODE, OTHER, PERSON, RUN, made, read, round_trip, text,
    };
    use crate::spine::SpineError;

    const STEP: &str = r#"{"step":"split","visit":1,"item":[2]}"#;
    const RULE: &str = r#"{"kind":"rule","rule":"until-green","project":null}"#;
    const SWARM: &str = r#"{"kind":"swarm","swarm":"feature-delivery"}"#;

    /// The data of a `run.started`, with its trigger, parent, step, loop, shape and ticket.
    fn data(
        trigger: &str,
        parent: &str,
        step: &str,
        going: &str,
        shape: &str,
        ticket: &str,
    ) -> String {
        format!(
            r#"{{"project":"{OTHER}","name":"export-214","trigger":"{trigger}","parent":{parent},"step":{step},"loop":{going},"shape":{shape},"ticket":{ticket},"owner":"{OTHER}"}}"#
        )
    }

    fn started(trigger: &str, parent: &str, ticket: &str, actor: &str) -> Result<(), EventError> {
        let data = data(trigger, parent, "null", "null", SWARM, ticket);
        read(&text(EVENT, "run.started", &data, actor, Depth::Run)).map(|_| ())
    }

    /// A start by the trigger and the actor given, which names the step and the loop given, and a
    /// parent exactly when the trigger is a run.
    fn opened(step: &str, going: &str, trigger: &str, actor: &str) -> Result<(), EventError> {
        let parent = if trigger == "run" {
            format!(r#""{OTHER}""#)
        } else {
            "null".to_owned()
        };
        let data = data(trigger, &parent, step, going, SWARM, "null");
        read(&text(EVENT, "run.started", &data, actor, Depth::Run)).map(|_| ())
    }

    #[test]
    fn a_run_started_is_written_with_its_trigger_shape_and_owner() {
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let parent = format!(r#""{OTHER}""#);
        let workflow = r#"{"kind":"workflow","workflow":"daily-import"}"#;
        let going = format!(r#""{NODE}""#);
        for (data, actor) in [
            (
                data("run", &parent, "null", "null", workflow, r#""PROJ-123""#),
                agent.as_str(),
            ),
            (data("run", &parent, STEP, "null", "null", "null"), RULE),
            (data("loop", "null", "null", &going, SWARM, "null"), RULE),
        ] {
            round_trip(&text(EVENT, "run.started", &data, actor, Depth::Run));
        }
        for outcome in ["met", "given_up", "failed", "closed", "not_started"] {
            let data = format!(r#"{{"outcome":"{outcome}"}}"#);
            round_trip(&text(EVENT, "run.ended", &data, "null", Depth::Run));
        }
    }

    #[test]
    fn a_run_started_keeps_the_rules_of_the_run_it_starts() {
        assert_eq!(started("person", "null", "null", PERSON), Ok(()));
        let schedule = r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#;
        let spine = |error| Err(EventError::Spine(error));
        assert_eq!(
            started("person", "null", "null", schedule),
            spine(SpineError::StartedBy)
        );
        let own = format!(r#""{RUN}""#);
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        assert_eq!(
            started("run", &own, "null", &agent),
            spine(SpineError::RunParent)
        );
        assert_eq!(
            started("run", "null", "null", &agent),
            spine(SpineError::RunParent)
        );
        assert_eq!(
            started("ticket", "null", "null", RULE),
            spine(SpineError::NoTicket)
        );
        assert_eq!(started("ticket", "null", r#""214""#, RULE), Ok(()));
        // A schedule that another project declares, such as the run's parent project, starts it:
        // the project tree is the projection's to hold.
        let inherited =
            format!(r#"{{"kind":"schedule","schedule":"nightly-import","project":"{AGENT}"}}"#);
        assert_eq!(
            started("schedule", "null", "null", &inherited),
            Ok(()),
            "run.started of the project {OTHER} by a schedule of the project {AGENT} is refused. A schedule that a parent project declares starts runs of its children: keep RunFields::check in src/spine/run.rs free of a rule on the project of its actor"
        );
        assert_eq!(
            started("person", "null", "null", "null"),
            Err(EventError::NoActor)
        );
    }

    #[test]
    fn a_run_started_names_its_step_and_its_loop_exactly_where_they_started_it() {
        let going = format!(r#""{NODE}""#);
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let spine = |error| Err(EventError::Spine(error));
        assert_eq!(opened(STEP, "null", "run", RULE), Ok(()));
        assert_eq!(opened("null", "null", "run", &agent), Ok(()));
        assert_eq!(opened("null", &going, "loop", RULE), Ok(()));
        for (step, going, trigger, actor, error) in [
            ("null", "null", "run", RULE, SpineError::RunStep),
            (STEP, "null", "run", agent.as_str(), SpineError::RunStep),
            (STEP, "null", "person", PERSON, SpineError::RunStep),
            (STEP, going.as_str(), "loop", RULE, SpineError::RunStep),
            ("null", "null", "loop", RULE, SpineError::RunLoop),
            (
                "null",
                going.as_str(),
                "person",
                PERSON,
                SpineError::RunLoop,
            ),
            ("null", going.as_str(), "run", RULE, SpineError::RunStep),
        ] {
            assert_eq!(
                opened(step, going, trigger, actor),
                spine(error),
                "run.started with the step {step}, the going {going}, the trigger {trigger} and the actor {actor} is read. A run names the step that opened it exactly when a rule of its parent's workflow started it, and the going of a loop exactly when a loop started it: hold that in RunFields::check in src/spine/run.rs, which the kind's check calls, and refuse a breach with SpineError::{error:?}"
            );
        }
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
        // A plan that a rule rejected, or whose item expired.
        assert_eq!(ended("not_started", RULE), Ok(()));
        assert_eq!(ended("not_started", "null"), Ok(()));
    }

    /// A person or a rule stops a run and rejects its plan, and an agent or a schedule does
    /// neither: `workflow.md` lets a stopped child run stop its step with the same actor, and a
    /// step is stopped by a person or a rule.
    #[test]
    fn a_person_or_a_rule_stops_a_run_or_rejects_its_plan() {
        let ended = |outcome: &str, actor: &str| {
            let data = format!(r#"{{"outcome":"{outcome}"}}"#);
            read(&text(EVENT, "run.ended", &data, actor, Depth::Run)).map(|_| ())
        };
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let schedule = r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#;
        for outcome in ["stopped", "not_started"] {
            for actor in [PERSON, RULE] {
                assert_eq!(ended(outcome, actor), Ok(()), "{outcome} {actor}");
            }
            for actor in [agent.as_str(), schedule] {
                assert_eq!(
                    ended(outcome, actor),
                    Err(EventError::Actor),
                    "run.ended {outcome} by {actor} is read. A person or a rule stops a run and rejects its plan, as a person or a rule stops a step of a workflow: hold that in Ended::check in src/event/run.rs and refuse a breach with EventError::Actor"
                );
            }
        }
        for outcome in ["met", "given_up", "failed"] {
            for actor in [PERSON, RULE, agent.as_str(), schedule, "null"] {
                assert_eq!(ended(outcome, actor), Ok(()), "{outcome} {actor}");
            }
        }
    }

    /// The version of a file of one text, and of the text after a change, which comes after it in
    /// the order of versions.
    const BEFORE: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const AFTER: &str = "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    /// A definition of this kind, from this origin, with this version, and for a role this name.
    fn file(kind: &str, origin: &str, role: Option<&str>, version: &str) -> String {
        let role = role.map_or_else(String::new, |role| format!(r#","role":"{role}""#));
        format!(r#"{{"kind":"{kind}","origin":{origin}{role},"version":"{version}"}}"#)
    }

    /// The origin of a file of the project `OTHER`.
    fn of_project() -> String {
        format!(r#"{{"kind":"project","project":"{OTHER}"}}"#)
    }

    const SHIPPED: &str = r#"{"kind":"shipped"}"#;
    const INSTALLATION: &str = r#"{"kind":"installation"}"#;

    /// The text of a record of these definitions with this actor and depth, from the source
    /// `hive`.
    fn by_hive(definitions: &[String], actor: &str, depth: Depth) -> String {
        let data = format!(r#"{{"definitions":[{}]}}"#, definitions.join(","));
        text(EVENT, "run.defined", &data, actor, depth)
            .replace(r#""source":"hook""#, r#""source":"hive""#)
    }

    /// A record of these definitions as Hive writes it: in the run, by nobody.
    fn defined(definitions: &[String]) -> String {
        by_hive(definitions, "null", Depth::Run)
    }

    /// Every kind from every origin that a file of it comes from, in the order of the list: two
    /// checkouts of one project that give two versions of its file, and a role of one name from
    /// the installation and from the project.
    fn every_file() -> Vec<String> {
        let project = of_project();
        vec![
            file("project", &project, None, BEFORE),
            file("project", &project, None, AFTER),
            file("router", SHIPPED, None, AFTER),
            file("router", INSTALLATION, None, BEFORE),
            file("router", &project, None, BEFORE),
            file("role", INSTALLATION, Some("reviewer"), BEFORE),
            file("role", &project, Some("planner"), AFTER),
            file("role", &project, Some("reviewer"), BEFORE),
            file("prices", SHIPPED, None, BEFORE),
            file("prices", INSTALLATION, None, AFTER),
        ]
    }

    /// A run names each definition that stood for it by its kind, its origin, the name of a role
    /// and its version, in their order, and Hive writes the record in the run, by nobody, with a
    /// made id. A run for which none stood names none.
    #[test]
    fn a_run_names_the_versions_of_the_definitions_that_it_took() {
        let event = round_trip(&defined(&every_file()));
        let Data::RunDefined(record) = &event.data else {
            panic!("a record of the definitions of a run: {event:?}");
        };
        assert_eq!(record.definitions.len(), 10);
        let project = ProjectId::try_from(OTHER.to_owned()).unwrap();
        assert_eq!(
            record.definitions[7],
            Definition::Role {
                origin: DefinitionOrigin::Project { project },
                role: "reviewer".parse().unwrap(),
                version: DefinitionVersion::new(BEFORE.to_owned().try_into().unwrap()),
            }
        );
        assert_eq!(event.data.keying(), Keying::Unkeyed);
        assert!(made(&defined(&every_file())).is_ok());
        round_trip(&defined(&[]));
    }

    /// The order of a list is the order of the type: by kind, project, router, role, prices; then
    /// by origin, shipped, installation, a project; then a role by its name; then by version.
    #[test]
    fn the_order_of_the_definitions_is_kind_origin_role_and_version() {
        let mut sorted = every_file();
        let read = |definitions: &[String]| read(&defined(definitions)).map(|_| ());
        assert_eq!(read(&sorted), Ok(()));
        for at in 0..sorted.len() - 1 {
            let mut swapped = sorted.clone();
            swapped.swap(at, at + 1);
            assert_eq!(
                read(&swapped),
                Err(EventError::Defined),
                "run.defined with the definition {} before {} is read. A record names its definitions in the order of Definition, by kind, origin, the name of a role and version: hold that in Defined::check in src/event/run.rs and refuse a breach with EventError::Defined",
                swapped[at],
                swapped[at + 1]
            );
        }
        let twice = sorted.remove(3);
        sorted.insert(3, twice.clone());
        sorted.insert(3, twice);
        assert_eq!(
            read(&sorted),
            Err(EventError::Defined),
            "run.defined that names one definition twice is read: refuse it in Defined::check with EventError::Defined"
        );
    }

    /// Only Hive records the definitions of a run, in the run and by nobody.
    #[test]
    fn only_hive_records_the_definitions_of_a_run() {
        let hive = defined(&every_file());
        for source in ["hook", "telemetry", "transcript_import", "status_line"] {
            let other = hive.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
            assert_eq!(
                read(&other).map(|_| ()),
                Err(EventError::Defined),
                "run.defined from the source {source} is read. Only Hive knows the definitions of a run: refuse another source in Defined::check in src/event/run.rs with EventError::Defined"
            );
        }
        let files = every_file();
        assert_eq!(
            read(&by_hive(&files, PERSON, Depth::Run)).map(|_| ()),
            Err(EventError::Actor)
        );
        assert_eq!(
            read(&by_hive(&files, "null", Depth::Agent)).map(|_| ()),
            Err(EventError::TooDeep)
        );
        assert_eq!(
            read(&by_hive(&files, "null", Depth::Installation)).map(|_| ()),
            Err(EventError::TooShallow)
        );
    }

    /// A definition holds the fields of its kind and no other: a role and only a role names its
    /// name, and only the origin of a project names the project.
    #[test]
    fn a_definition_holds_the_fields_of_its_kind() {
        let project = of_project();
        for broken in [
            file("role", INSTALLATION, None, BEFORE),
            file("router", INSTALLATION, Some("reviewer"), BEFORE),
            file("project", r#"{"kind":"project"}"#, None, BEFORE),
            file(
                "project",
                &format!(r#"{{"kind":"shipped","project":"{OTHER}"}}"#),
                None,
                BEFORE,
            ),
            file("workflow", &project, None, BEFORE),
            file("prices", r#"{"kind":"home"}"#, None, BEFORE),
            file("prices", SHIPPED, None, ""),
            format!(r#"{{"kind":"prices","origin":{SHIPPED}}}"#),
        ] {
            assert!(
                matches!(
                    read(&defined(core::slice::from_ref(&broken))),
                    Err(EventError::Data { .. })
                ),
                "{broken}"
            );
        }
    }
}
