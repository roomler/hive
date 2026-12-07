//! The agent, and the agents of a run.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Run, Shape, SpineError, check_forest, checked};
use crate::id::{AgentId, ReportedName, RunId};
use crate::name::{AgentName, RoleName, WorkflowStepName};
use crate::time::Timestamp;

checked! {
    /// A durable worker identity with a role, a brief and at most one parent. It lives through
    /// one or more sessions.
    ///
    /// An agent is started by another agent, its parent, by a step of the run's workflow, or by
    /// the run itself, and it never names both a parent and a step. The agent that the run itself
    /// started is the run's coordinator. An agent that another agent started is a worker. An agent
    /// is not its own parent, and an in-session worker has one. The brief and the tasks are kept
    /// with the run's plan and tasks, not here. Serialised as its fields,
    /// `{"id":"<id>","run":"<id>","parent":"<id>","step":null,"name":"developer-2","role":{"kind":"role","role":"developer"},"hosting":"own_session","end":null}`,
    /// with `"parent":null` for the coordinator and for an agent that a step started.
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
    /// The agent that started this one, or `None` where a step or the run itself started it.
    pub parent: Option<AgentId>,
    /// The step of the run's workflow that started the agent, or `None` where another agent or
    /// the run itself started it.
    pub step: Option<WorkflowStepName>,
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
    /// The agent's own rules: it is not its own parent, it names at most one of a parent and a
    /// step, and an in-session worker has a parent whose harness session hosts its sessions.
    fn check(&self) -> Result<(), SpineError> {
        if self.parent == Some(self.id) {
            return Err(SpineError::OwnParent);
        }
        if self.parent.is_some() && self.step.is_some() {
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
    /// started, with no parent and no step. An agent that a step of a workflow started is no
    /// coordinator.
    pub fn is_coordinator(&self) -> bool {
        self.parent.is_none() && self.step.is_none()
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
/// names one agent, and the roots fit the run's shape.
///
/// A run of one agent or of a swarm has one agent without a parent, its coordinator, once it has
/// agents at all, and no agent of it names a step. A workflow run may have any number of agents
/// without a parent, none included, and each of them names the step that started it.
pub fn check_agents(run: &Run, agents: &[Agent]) -> Result<(), SpineError> {
    if agents.iter().any(|a| a.run != run.id) {
        return Err(SpineError::OtherRun);
    }
    check_forest(agents.iter().map(|a| (a.id, a.parent)))?;
    let mut names = BTreeSet::new();
    if !agents.iter().all(|a| names.insert(&a.name)) {
        return Err(SpineError::DuplicateName);
    }
    let mut roots = agents.iter().filter(|a| a.parent.is_none());
    match run.shape {
        Shape::Workflow { .. } => {
            if roots.any(|a| a.step.is_none()) {
                return Err(SpineError::Step);
            }
        }
        Shape::OneAgent {} | Shape::Swarm { .. } => {
            if agents.iter().any(|a| a.step.is_some()) {
                return Err(SpineError::Step);
            }
            if roots.count() > 1 {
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

    fn started_by_step(id: &str, step: &str) -> Agent {
        let mut fields = fields(RUN, id, None, Hosting::OwnSession);
        fields.step = Some(step.parse().unwrap());
        Agent::new(fields).unwrap()
    }

    fn run_of(shape: &str) -> Run {
        let text = format!(
            r#"{{"id":"{RUN}","project":"{OTHER_RUN}","name":"export-214","trigger":"person","parent":null,"started_by":{{"kind":"person","person":"{OTHER_RUN}"}},"shape":{shape},"ticket":null,"started_at":"2026-12-06T15:25:00.000Z","end":null}}"#
        );
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn an_agent_is_written_as_its_fields() {
        let json = format!(
            r#"{{"id":"{WORKER}","run":"{RUN}","parent":"{COORDINATOR}","step":null,"name":"developer-4","role":{{"kind":"role","role":"developer"}},"hosting":"in_session","end":null}}"#
        );
        let agent: Agent = serde_json::from_str(&json).unwrap();
        assert_eq!(
            agent,
            agent_in(RUN, WORKER, Some(COORDINATOR), Hosting::InSession)
        );
        assert_eq!(serde_json::to_string(&agent).unwrap(), json);
        assert!(!agent.is_coordinator());

        let adopted = format!(
            r#"{{"id":"{COORDINATOR}","run":"{RUN}","parent":null,"step":null,"name":"coordinator","role":null,"hosting":"own_session","end":{{"at":"2026-12-06T18:37:12.000Z","outcome":"closed"}}}}"#
        );
        let agent: Agent = serde_json::from_str(&adopted).unwrap();
        assert_eq!(agent.role, None);
        assert!(agent.is_coordinator());
        assert_eq!(serde_json::to_string(&agent).unwrap(), adopted);

        let by_step = format!(
            r#"{{"id":"{REVIEW}","run":"{RUN}","parent":null,"step":"review","name":"reviewer","role":{{"kind":"role","role":"reviewer"}},"hosting":"own_session","end":{{"at":"2026-12-06T18:37:12.000Z","outcome":"done"}}}}"#
        );
        let agent: Agent = serde_json::from_str(&by_step).unwrap();
        assert!(!agent.is_coordinator());
        assert_eq!(serde_json::to_string(&agent).unwrap(), by_step);

        let absent = format!(
            r#"{{"id":"{COORDINATOR}","run":"{RUN}","name":"coordinator","hosting":"own_session"}}"#
        );
        let agent: Agent = serde_json::from_str(&absent).unwrap();
        assert_eq!(
            (agent.parent, &agent.step, &agent.role),
            (None, &None, &None)
        );
        assert_eq!(agent.end, None);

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
                "{refused}"
            );
        }
        assert_covers(agent_role());
    }

    #[test]
    fn an_agent_has_at_most_one_parent_and_is_not_its_own() {
        let two = format!(
            r#"{{"id":"{WORKER}","run":"{RUN}","parent":["{COORDINATOR}","{HELPER}"],"step":null,"name":"w","role":null,"hosting":"own_session","end":null}}"#
        );
        assert!(serde_json::from_str::<Agent>(&two).is_err());
        let own = fields(RUN, WORKER, Some(WORKER), Hosting::OwnSession);
        assert_eq!(Agent::new(own), Err(SpineError::OwnParent));
        let root = fields(RUN, COORDINATOR, None, Hosting::InSession);
        assert_eq!(Agent::new(root), Err(SpineError::InSessionRoot));
        let mut both = fields(RUN, WORKER, Some(COORDINATOR), Hosting::OwnSession);
        both.step = Some("review".parse().unwrap());
        assert_eq!(Agent::new(both), Err(SpineError::ParentAndStep));
        let mut in_step = fields(RUN, WORKER, None, Hosting::InSession);
        in_step.step = Some("review".parse().unwrap());
        assert_eq!(Agent::new(in_step), Err(SpineError::InSessionRoot));
    }

    #[test]
    fn the_agents_of_a_run_form_one_tree() {
        let run = run_of(r#"{"kind":"one_agent"}"#);
        let coordinator = agent_in(RUN, COORDINATOR, None, Hosting::OwnSession);
        let worker = agent_in(RUN, WORKER, Some(COORDINATOR), Hosting::OwnSession);
        let helper = agent_in(RUN, HELPER, Some(WORKER), Hosting::InSession);
        let tree = [coordinator.clone(), worker.clone(), helper.clone()];
        assert_eq!(check_agents(&run, &tree), Ok(()));
        assert_eq!(check_agents(&run, &[]), Ok(()));
        let swarm = run_of(r#"{"kind":"swarm","swarm":"feature-delivery"}"#);
        assert_eq!(check_agents(&swarm, &tree), Ok(()));

        let second_root = agent_in(RUN, HELPER, None, Hosting::OwnSession);
        let two_roots = [coordinator.clone(), worker.clone(), second_root];
        assert_eq!(check_agents(&run, &two_roots), Err(SpineError::Root));
        assert_eq!(check_agents(&swarm, &two_roots), Err(SpineError::Root));
        let no_root = [
            agent_in(RUN, WORKER, Some(HELPER), Hosting::OwnSession),
            helper.clone(),
        ];
        assert_eq!(check_agents(&run, &no_root), Err(SpineError::Cycle));
        let orphan = [worker.clone()];
        assert_eq!(check_agents(&run, &orphan), Err(SpineError::UnknownParent));

        let elsewhere = agent_in(OTHER_RUN, HELPER, Some(WORKER), Hosting::OwnSession);
        let across = [coordinator.clone(), worker.clone(), elsewhere];
        assert_eq!(check_agents(&run, &across), Err(SpineError::OtherRun));

        let mut namesake = fields(RUN, HELPER, Some(COORDINATOR), Hosting::OwnSession);
        namesake.name = worker.name.clone();
        let namesakes = [coordinator, worker, Agent::new(namesake).unwrap()];
        assert_eq!(
            check_agents(&run, &namesakes),
            Err(SpineError::DuplicateName)
        );
    }

    #[test]
    fn the_steps_of_a_workflow_start_agents_without_a_coordinator() {
        let workflow = run_of(r#"{"kind":"workflow","workflow":"phase"}"#);
        let red = started_by_step(WORKER, "red");
        let review = started_by_step(REVIEW, "review");
        let helper = agent_in(RUN, HELPER, Some(WORKER), Hosting::InSession);
        let steps = [red.clone(), review.clone(), helper];
        assert_eq!(check_agents(&workflow, &steps), Ok(()));
        assert_eq!(check_agents(&workflow, &[]), Ok(()));
        assert!(steps.iter().all(|agent| !agent.is_coordinator()));

        let coordinator = agent_in(RUN, COORDINATOR, None, Hosting::OwnSession);
        let with_coordinator = [red.clone(), coordinator.clone()];
        assert_eq!(
            check_agents(&workflow, &with_coordinator),
            Err(SpineError::Step)
        );
        let one_agent = run_of(r#"{"kind":"one_agent"}"#);
        assert_eq!(
            check_agents(&one_agent, core::slice::from_ref(&review)),
            Err(SpineError::Step)
        );
        let swarm = run_of(r#"{"kind":"swarm","swarm":"feature-delivery"}"#);
        let worker = agent_in(RUN, HELPER, Some(COORDINATOR), Hosting::OwnSession);
        assert_eq!(check_agents(&swarm, &[coordinator, worker]), Ok(()));
        assert_eq!(check_agents(&swarm, &[red, review]), Err(SpineError::Step));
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
