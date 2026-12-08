//! The agent, and the agents of a run.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Shape, SpineError, StepInstance, check_forest, checked};
use crate::id::{AgentId, ReportedName, RunId};
use crate::name::{AgentName, RoleName, TemplateName};
use crate::time::Timestamp;

checked! {
    /// A durable worker identity with a role, a brief and at most one parent. It lives through
    /// one or more sessions.
    ///
    /// An agent is started by another agent, its parent, by a step of the run's workflow, by a
    /// template, or by the run itself, and it names at most one of a parent, a step and a
    /// template. The agent that the run itself started is the run's coordinator. An agent that
    /// another agent started is a worker. An agent is not its own parent, and an in-session worker
    /// has one, so the agent of a template has a session of its own.
    ///
    /// The agent of a template sits in the run that its template acts on, and a use that acts on
    /// no single run, such as a diagnosis over many runs or a pass of the optimizer, sits in a run
    /// of its own that names no shape. A session of such an agent that goes on takes back the
    /// agent's end and never its run's. The brief and the tasks are kept with the run's plan and
    /// tasks, not here. Serialised as its fields,
    /// `{"id":"<id>","run":"<id>","parent":"<id>","step":null,"template":null,"name":"developer-2","role":{"kind":"role","role":"developer"},"hosting":"own_session","end":null}`,
    /// with `"parent":null` for the coordinator and for an agent that a step or a template
    /// started.
    Agent(AgentFields) = "AgentFields"
}

/// The fields of an agent, as they are written. [`Agent::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentFields {
    /// The agent's id. It stays across rotations.
    pub id: AgentId,
    /// The run the agent works on.
    pub run: RunId,
    /// The agent that started this one, or `None` where a step, a template or the run itself
    /// started it.
    pub parent: Option<AgentId>,
    /// The instance of the step of the run's workflow that started the agent, or `None` where
    /// something else started it.
    pub step: Option<StepInstance>,
    /// The template whose agent rung started the agent, or `None` where something else started
    /// it. It is the source of the link between the agent and the template.
    pub template: Option<TemplateName>,
    /// The agent's name within its run, such as `developer-2`. With the run it is the agent's
    /// address.
    pub name: AgentName,
    /// The role the agent was started in, or `None` where nothing gave it one, as for the agent of
    /// a session that the person started by hand and Hive adopted.
    pub role: Option<AgentRole>,
    /// Whether the agent's sessions are hosted inside its parent's harness session or are harness
    /// sessions of their own.
    pub hosting: Hosting,
    /// How and when the agent ended, or `None` while it goes on.
    pub end: Option<AgentEnd>,
}

impl AgentFields {
    /// The agent's own rules: it is not its own parent, it names at most one of a parent, a step
    /// and a template, and an in-session worker has a parent whose harness session hosts its
    /// sessions.
    fn check(&self) -> Result<(), SpineError> {
        if self.parent == Some(self.id) {
            return Err(SpineError::OwnParent);
        }
        let starters = [
            self.parent.is_some(),
            self.step.is_some(),
            self.template.is_some(),
        ];
        if starters.into_iter().filter(|named| *named).count() > 1 {
            return Err(SpineError::ParentAndStep);
        }
        if self.hosting == Hosting::InSession && self.parent.is_none() {
            return Err(SpineError::InSessionRoot);
        }
        Ok(())
    }
}

impl Agent {
    /// Whether the agent is the coordinator: the agent at the root of its run that the run itself
    /// started, with no parent, no step and no template. An agent that a step of a workflow or a
    /// template started is no coordinator.
    pub fn is_coordinator(&self) -> bool {
        self.parent.is_none() && self.step.is_none() && self.template.is_none()
    }
}

/// The role an agent was started in: a role of Hive by its name, or what a harness reported for a
/// worker it started natively, kept as reported.
///
/// Serialised with its kind: `{"kind":"role","role":"reviewer"}` or
/// `{"kind":"reported","name":"Code Reviewer"}`. An agent that nothing gave a role has none, and
/// its `role` is `null`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentRole {
    /// A role of Hive, by the name of its definition.
    Role {
        /// The role.
        role: RoleName,
    },
    /// What a harness reported as the kind of a worker it started natively, such as `Explore` or
    /// `Code Reviewer`. It is kept as the harness spelled it, case and spaces and all, and is not
    /// read as a role of Hive.
    Reported {
        /// The name as reported.
        name: ReportedName,
    },
}

/// How a worker is hosted.
///
/// Serialised as `"in_session"` or `"own_session"`. A role file spells the second `own-session`
/// (`docs/concepts/agent.md`), and the record stores `own_session`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Hosting {
    /// The harness's native sub-agent, inside the parent's process. Its sessions are its own, each
    /// one context window and one transcript, and are hosted inside the parent's harness session.
    /// It shares the parent's harness, account and node, and ends with the parent's session.
    InSession,
    /// A separate harness process, which may be placed anywhere and survives its parent.
    OwnSession,
}

/// How an agent ended: when, and with which outcome.
///
/// Serialised as `{"at":"2026-12-06T18:37:12.000Z","outcome":"done"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentEnd {
    /// When the agent ended.
    pub at: Timestamp,
    /// How it ended.
    pub outcome: AgentOutcome,
}

/// How an agent ended (`docs/concepts/agent.md`, the outer loop).
///
/// Serialised as `"done"`, `"stopped"` or `"closed"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentOutcome {
    /// The agent said it was done, and the check behind it held.
    Done,
    /// The agent was stopped, by a person, a rule or an exhausted budget.
    Stopped,
    /// The agent's run was closed with the agent idle: nobody said that it was done, and nothing
    /// stopped it. This is the usual end of the agent of a session that a person started by hand.
    Closed,
}

/// Checks the agents of one run: each works on the run, they form a forest in which an address
/// names one agent, and the roots fit the run's shape, the one that
/// [`shape_of`](super::shape_of) gives from the run's start and its plan.
///
/// An agent that a template started may sit at the root of a run of any shape. Beside those, a run
/// of one agent or of a swarm has one agent without a parent, its coordinator, once it has agents
/// at all, and no agent of it names a step. A workflow run may have any number of agents without a
/// parent, none included, and each of them names the step or the template that started it. A run
/// of no shape has no agent that names a step, and every agent of it without a parent names its
/// template.
pub fn check_agents(run: RunId, shape: Option<&Shape>, agents: &[Agent]) -> Result<(), SpineError> {
    if agents.iter().any(|a| a.run != run) {
        return Err(SpineError::OtherRun);
    }
    check_forest(agents.iter().map(|a| (a.id, a.parent)))?;
    let mut names = BTreeSet::new();
    if !agents.iter().all(|a| names.insert(&a.name)) {
        return Err(SpineError::DuplicateName);
    }
    let mut others = agents
        .iter()
        .filter(|a| a.parent.is_none() && a.template.is_none());
    match shape {
        Some(Shape::Workflow { .. }) => {
            if others.any(|a| a.step.is_none()) {
                return Err(SpineError::Step);
            }
        }
        Some(Shape::OneAgent {} | Shape::Swarm { .. }) | None => {
            if agents.iter().any(|a| a.step.is_some()) {
                return Err(SpineError::Step);
            }
            let most = usize::from(shape.is_some());
            if others.count() > most {
                return Err(SpineError::Root);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{agent_role, any_agent_fields, assert_covers, config};
    use proptest::prelude::*;

    const RUN: &str = "019af463-8f9b-7001-8203-040506070809";
    const OTHER_RUN: &str = "019af463-8f9b-7002-8203-040506070809";
    const COORDINATOR: &str = "019af463-8f9b-7003-8203-040506070809";
    const WORKER: &str = "019af463-8f9b-7004-8203-040506070809";
    const HELPER: &str = "019af463-8f9b-7005-8203-040506070809";
    const REVIEW: &str = "019af463-8f9b-7006-8203-040506070809";

    fn fields(run: &str, id: &str, parent: Option<&str>, hosting: Hosting) -> AgentFields {
        AgentFields {
            id: id.parse().unwrap(),
            run: run.parse().unwrap(),
            parent: parent.map(|p| p.parse().unwrap()),
            step: None,
            template: None,
            name: format!("developer-{}", &id[17..18]).parse().unwrap(),
            role: Some(AgentRole::Role {
                role: "developer".parse().unwrap(),
            }),
            hosting,
            end: None,
        }
    }

    fn agent_in(run: &str, id: &str, parent: Option<&str>, hosting: Hosting) -> Agent {
        Agent::new(fields(run, id, parent, hosting)).unwrap()
    }

    /// The first visit of a step, for no item.
    fn instance(step: &str) -> StepInstance {
        StepInstance {
            step: step.parse().unwrap(),
            visit: core::num::NonZeroU32::MIN,
            item: Vec::new(),
        }
    }

    fn started_by_step(id: &str, step: &str) -> Agent {
        let mut fields = fields(RUN, id, None, Hosting::OwnSession);
        fields.step = Some(instance(step));
        Agent::new(fields).unwrap()
    }

    fn started_by_template(id: &str, template: &str) -> Agent {
        let mut fields = fields(RUN, id, None, Hosting::OwnSession);
        fields.template = Some(template.parse().unwrap());
        Agent::new(fields).unwrap()
    }

    /// The shape of a run, from its text, or `None` for `null`.
    fn shaped(shape: &str) -> Option<Shape> {
        serde_json::from_str(shape).unwrap()
    }

    /// The check of the agents of the run `RUN`, with the shape that the run has.
    fn check(shape: &Option<Shape>, agents: &[Agent]) -> Result<(), SpineError> {
        check_agents(RUN.parse().unwrap(), shape.as_ref(), agents)
    }

    #[test]
    fn an_agent_is_written_as_its_fields() {
        let json = format!(
            r#"{{"id":"{WORKER}","run":"{RUN}","parent":"{COORDINATOR}","step":null,"template":null,"name":"developer-4","role":{{"kind":"role","role":"developer"}},"hosting":"in_session","end":null}}"#
        );
        let agent: Agent = serde_json::from_str(&json).unwrap();
        assert_eq!(
            agent,
            agent_in(RUN, WORKER, Some(COORDINATOR), Hosting::InSession)
        );
        assert_eq!(serde_json::to_string(&agent).unwrap(), json);
        assert!(!agent.is_coordinator());

        let adopted = format!(
            r#"{{"id":"{COORDINATOR}","run":"{RUN}","parent":null,"step":null,"template":null,"name":"coordinator","role":null,"hosting":"own_session","end":{{"at":"2026-12-06T18:37:12.000Z","outcome":"closed"}}}}"#
        );
        let agent: Agent = serde_json::from_str(&adopted).unwrap();
        assert_eq!(agent.role, None);
        assert!(agent.is_coordinator());
        assert_eq!(serde_json::to_string(&agent).unwrap(), adopted);

        let by_step = format!(
            r#"{{"id":"{REVIEW}","run":"{RUN}","parent":null,"step":{{"step":"review","visit":1,"item":[]}},"template":null,"name":"reviewer","role":{{"kind":"role","role":"reviewer"}},"hosting":"own_session","end":{{"at":"2026-12-06T18:37:12.000Z","outcome":"done"}}}}"#
        );
        let agent: Agent = serde_json::from_str(&by_step).unwrap();
        assert!(!agent.is_coordinator());
        assert_eq!(serde_json::to_string(&agent).unwrap(), by_step);

        let absent = format!(
            r#"{{"id":"{COORDINATOR}","run":"{RUN}","name":"coordinator","hosting":"own_session"}}"#
        );
        let agent: Agent = serde_json::from_str(&absent).unwrap();
        assert_eq!(
            (agent.parent, &agent.step, &agent.template, &agent.role),
            (None, &None, &None, &None)
        );
        assert_eq!(agent.end, None);

        let by_template = by_step
            .replace(
                r#""step":{"step":"review","visit":1,"item":[]},"template":null"#,
                r#""step":null,"template":"diagnose-failures""#,
            )
            .replace(r#""name":"reviewer""#, r#""name":"diagnosis""#);
        let agent: Agent = serde_json::from_str(&by_template).unwrap();
        assert!(!agent.is_coordinator());
        assert_eq!(serde_json::to_string(&agent).unwrap(), by_template);

        let hostings = [Hosting::InSession, Hosting::OwnSession];
        assert_eq!(
            serde_json::to_string(&hostings).unwrap(),
            r#"["in_session","own_session"]"#
        );
        let outcomes = [
            AgentOutcome::Done,
            AgentOutcome::Stopped,
            AgentOutcome::Closed,
        ];
        assert_eq!(
            serde_json::to_string(&outcomes).unwrap(),
            r#"["done","stopped","closed"]"#
        );
    }

    #[test]
    fn a_role_a_harness_reported_is_kept_as_reported() {
        for reported in [
            r#"{"kind":"reported","name":"Explore"}"#,
            r#"{"kind":"reported","name":"Code Reviewer"}"#,
        ] {
            let role: AgentRole = serde_json::from_str(reported).unwrap();
            assert_eq!(serde_json::to_string(&role).unwrap(), reported);
        }
        for refused in [
            r#"{"kind":"role","role":"Explore"}"#,
            r#"{"kind":"role","role":"code reviewer"}"#,
            r#"{"kind":"reported","name":"Code Reviewer "}"#,
            r#"{"kind":"reported","role":"explore"}"#,
            r#"{"kind":"none"}"#,
        ] {
            assert!(
                serde_json::from_str::<AgentRole>(refused).is_err(),
                "the role {refused} is read. A role of Hive is a name of its grammar, and a reported role names the harness's own name of it: hold that in the reader of AgentRole in src/spine/agent.rs"
            );
        }
        assert_covers(agent_role());
    }

    #[test]
    fn an_agent_has_at_most_one_parent_and_is_not_its_own() {
        let two = format!(
            r#"{{"id":"{WORKER}","run":"{RUN}","parent":["{COORDINATOR}","{HELPER}"],"step":null,"template":null,"name":"w","role":null,"hosting":"own_session","end":null}}"#
        );
        assert!(serde_json::from_str::<Agent>(&two).is_err());
        let own = fields(RUN, WORKER, Some(WORKER), Hosting::OwnSession);
        assert_eq!(Agent::new(own), Err(SpineError::OwnParent));
        let root = fields(RUN, COORDINATOR, None, Hosting::InSession);
        assert_eq!(Agent::new(root), Err(SpineError::InSessionRoot));
        let mut in_step = fields(RUN, WORKER, None, Hosting::InSession);
        in_step.step = Some(instance("review"));
        assert_eq!(Agent::new(in_step), Err(SpineError::InSessionRoot));
        let mut of_a_template = fields(RUN, WORKER, None, Hosting::InSession);
        of_a_template.template = Some("diagnose-failures".parse().unwrap());
        assert_eq!(Agent::new(of_a_template), Err(SpineError::InSessionRoot));
    }

    #[test]
    fn an_agent_names_at_most_one_of_a_parent_a_step_and_a_template() {
        let parent: AgentId = COORDINATOR.parse().unwrap();
        let template: TemplateName = "diagnose-failures".parse().unwrap();
        for named in 0..8_u8 {
            let mut fields = fields(RUN, WORKER, None, Hosting::OwnSession);
            fields.parent = (named & 1 != 0).then_some(parent);
            fields.step = (named & 2 != 0).then(|| instance("review"));
            fields.template = (named & 4 != 0).then(|| template.clone());
            let made = Agent::new(fields).map(|_| ());
            let expected = if named.count_ones() > 1 {
                Err(SpineError::ParentAndStep)
            } else {
                Ok(())
            };
            assert_eq!(
                made, expected,
                "an agent that names the parent, the step and the template as {named:03b} says (one bit each, the parent last) is made as shown. An agent names at most one of a parent, a step and a template: hold that in AgentFields::check in src/spine/agent.rs and refuse a breach with SpineError::ParentAndStep"
            );
        }
    }

    #[test]
    fn the_agents_of_a_run_form_one_tree() {
        let run = shaped(r#"{"kind":"one_agent"}"#);
        let coordinator = agent_in(RUN, COORDINATOR, None, Hosting::OwnSession);
        let worker = agent_in(RUN, WORKER, Some(COORDINATOR), Hosting::OwnSession);
        let helper = agent_in(RUN, HELPER, Some(WORKER), Hosting::InSession);
        let tree = [coordinator.clone(), worker.clone(), helper.clone()];
        assert_eq!(check(&run, &tree), Ok(()));
        assert_eq!(check(&run, &[]), Ok(()));
        let swarm = shaped(r#"{"kind":"swarm","swarm":"feature-delivery"}"#);
        assert_eq!(check(&swarm, &tree), Ok(()));

        let second_root = agent_in(RUN, HELPER, None, Hosting::OwnSession);
        let two_roots = [coordinator.clone(), worker.clone(), second_root];
        for shape in [&run, &swarm] {
            assert_eq!(
                check(shape, &two_roots),
                Err(SpineError::Root),
                "a run of the shape {shape:?} with two agents that neither a parent nor a template started is held. A run of one agent or of a swarm has one root besides the agents of templates: hold that in check_agents in src/spine/agent.rs and refuse a breach with SpineError::Root"
            );
        }
        let no_root = [
            agent_in(RUN, WORKER, Some(HELPER), Hosting::OwnSession),
            helper.clone(),
        ];
        assert_eq!(check(&run, &no_root), Err(SpineError::Cycle));
        let orphan = [worker.clone()];
        assert_eq!(check(&run, &orphan), Err(SpineError::UnknownParent));

        let elsewhere = agent_in(OTHER_RUN, HELPER, Some(WORKER), Hosting::OwnSession);
        let across = [coordinator.clone(), worker.clone(), elsewhere];
        assert_eq!(check(&run, &across), Err(SpineError::OtherRun));

        let mut namesake = fields(RUN, HELPER, Some(COORDINATOR), Hosting::OwnSession);
        namesake.name = worker.name.clone();
        let namesakes = [coordinator, worker, Agent::new(namesake).unwrap()];
        assert_eq!(check(&run, &namesakes), Err(SpineError::DuplicateName));
    }

    #[test]
    fn the_steps_of_a_workflow_start_agents_without_a_coordinator() {
        let workflow = shaped(r#"{"kind":"workflow","workflow":"phase"}"#);
        let red = started_by_step(WORKER, "red");
        let review = started_by_step(REVIEW, "review");
        let helper = agent_in(RUN, HELPER, Some(WORKER), Hosting::InSession);
        let steps = [red.clone(), review.clone(), helper];
        assert_eq!(check(&workflow, &steps), Ok(()));
        assert_eq!(check(&workflow, &[]), Ok(()));
        assert!(steps.iter().all(|agent| !agent.is_coordinator()));

        let coordinator = agent_in(RUN, COORDINATOR, None, Hosting::OwnSession);
        let with_coordinator = [red.clone(), coordinator.clone()];
        assert_eq!(check(&workflow, &with_coordinator), Err(SpineError::Step));
        let one_agent = shaped(r#"{"kind":"one_agent"}"#);
        assert_eq!(
            check(&one_agent, core::slice::from_ref(&review)),
            Err(SpineError::Step)
        );
        let swarm = shaped(r#"{"kind":"swarm","swarm":"feature-delivery"}"#);
        let worker = agent_in(RUN, HELPER, Some(COORDINATOR), Hosting::OwnSession);
        assert_eq!(check(&swarm, &[coordinator.clone(), worker]), Ok(()));
        assert_eq!(
            check(&swarm, &[red.clone(), review.clone()]),
            Err(SpineError::Step)
        );

        // A run of no shape, whose trigger named none and whose plan names none yet, has no agent
        // that a step started, and every agent of it without a parent is a template's.
        let none = shaped("null");
        assert_eq!(check(&none, &[]), Ok(()));
        assert_eq!(
            check(&none, core::slice::from_ref(&coordinator)),
            Err(SpineError::Root),
            "a run of no shape with a root agent that no template started is held. A run of no shape has only the agents of templates at its roots: hold that in check_agents in src/spine/agent.rs and refuse a breach with SpineError::Root"
        );
        assert_eq!(check(&none, &[red]), Err(SpineError::Step));
    }

    #[test]
    fn the_agent_of_a_template_sits_at_a_root_of_a_run_of_any_shape() {
        let diagnosis = started_by_template(REVIEW, "diagnose-failures");
        let summary = started_by_template(HELPER, "summarise-the-day");
        let coordinator = agent_in(RUN, COORDINATOR, None, Hosting::OwnSession);
        let red = started_by_step(WORKER, "red");
        let templates = [diagnosis.clone(), summary.clone()];
        assert!(templates.iter().all(|agent| !agent.is_coordinator()));
        for shape in [
            r#"{"kind":"one_agent"}"#,
            r#"{"kind":"swarm","swarm":"feature-delivery"}"#,
        ] {
            let shape = shaped(shape);
            let with_coordinator = [coordinator.clone(), diagnosis.clone(), summary.clone()];
            assert_eq!(check(&shape, &with_coordinator), Ok(()));
            assert_eq!(check(&shape, &templates), Ok(()));
        }
        let workflow = shaped(r#"{"kind":"workflow","workflow":"phase"}"#);
        assert_eq!(check(&workflow, &[red.clone(), diagnosis.clone()]), Ok(()));
        // A use of a template that acts on no single run sits in a run of its own of no shape.
        let none = shaped("null");
        assert_eq!(check(&none, &templates), Ok(()));
        assert_eq!(
            check(&none, &[diagnosis.clone(), coordinator]),
            Err(SpineError::Root),
            "a run of no shape with the agent of a template and a root agent that no template started is held. A run of no shape has only the agents of templates at its roots: hold that in check_agents in src/spine/agent.rs and refuse a breach with SpineError::Root"
        );
        assert_eq!(check(&none, &[diagnosis, red]), Err(SpineError::Step));
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_an_agent_keeps_its_rules(fields in any_agent_fields()) {
            let read = serde_json::from_str::<Agent>(&serde_json::to_string(&fields).unwrap());
            match Agent::new(fields) {
                Ok(agent) => prop_assert_eq!(read.unwrap(), agent),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
