//! The views of the tree, made from the projection of the tree.
//!
//! A view embeds the record of `hive-core` as the projection holds it, and adds what the contract
//! names beside it (`contract/views.rs`). The walking skeleton fills what the tree alone says: the
//! starts, the durations as of the time of the answer, the states that a start and an end give,
//! and the counts of the tree. A figure whose projection is not built yet is the figure of a log
//! that holds none of its events: no cost, no request, no token, no task, and no time in a model or
//! in a tool, so the time of an agent is all waiting. Blocks B09 and B10 fill them from their
//! projections, in these functions.

use hive_core::cost::{Count, TokenCounts};
use hive_core::id::{ProjectId, RunId};
use hive_core::spine::{Agent, AgentFields, Project, Run, Session, current_session};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::tree::AgentNode;

use super::State;
use crate::contract::views::{
    AgentTime, AgentView, CostSum, RunTree, RunView, SessionState, SessionView,
};

/// The runs, newest first.
pub fn runs(state: &State<'_>) -> Vec<RunView> {
    state
        .tree
        .runs()
        .into_iter()
        .map(|run| run_view(state, run))
        .collect()
}

/// One run, or `None` where the log holds no start of it.
pub fn run(state: &State<'_>, run: RunId) -> Option<RunView> {
    state.tree.run(run).map(|record| run_view(state, record))
}

/// The tree of one run, or `None` where the log holds no start of it: its agents in the order of
/// the tree, and their sessions by agent in that order and then by generation.
pub fn run_tree(state: &State<'_>, run: RunId) -> Option<RunTree> {
    let record = state.tree.run(run)?;
    let nodes = state.tree.agents(run);
    let sessions = nodes
        .iter()
        .flat_map(|node| state.tree.sessions(node.agent.id))
        .map(|session| session_view(record, session))
        .collect();
    Some(RunTree {
        run: run_view(state, record),
        agents: nodes
            .iter()
            .map(|node| agent_view(state, record, node))
            .collect(),
        sessions,
    })
}

/// The path of a project in the project tree: its name under the names of its parents, or the
/// empty text for a project that the tree does not hold.
pub fn project_path(projects: &[Project], project: ProjectId) -> String {
    let mut names = Vec::new();
    let mut at = Some(project);
    while let Some(id) = at {
        let Some(known) = projects.iter().find(|known| known.id == id) else {
            break;
        };
        if names.len() == projects.len() {
            break;
        }
        names.push(known.name.as_str());
        at = known.parent;
    }
    names.reverse();
    names.join("/")
}

fn between(from: Timestamp, to: Timestamp) -> Duration {
    to.since(from).unwrap_or(Duration::ZERO)
}

fn run_view(state: &State<'_>, run: &Run) -> RunView {
    let nodes = state.tree.agents(run.id);
    let agent_time = nodes
        .iter()
        .map(|node| agent_time(state, node).total)
        .fold(Duration::ZERO, |sum, one| {
            sum.checked_add(one).unwrap_or(sum)
        });
    let needs_you = nodes
        .iter()
        .flat_map(|node| state.tree.sessions(node.agent.id))
        .filter(|session| session_view(run, session).needs_you())
        .count();
    let until = run.end.as_ref().map_or(state.at, |end| end.at);
    RunView {
        run: run.clone(),
        project_path: project_path(state.projects, run.project),
        duration: between(run.started_at, until),
        agent_time,
        cost: CostSum::default(),
        requests: Count::ZERO,
        agents: u32::try_from(nodes.len()).unwrap_or(u32::MAX),
        needs_you: u32::try_from(needs_you).unwrap_or(u32::MAX),
        tasks: None,
    }
}

/// The time of an agent: from its start, as the tree counts it ([`Tree::started_at`]), to its end
/// as the tree counts it ([`Tree::end`]), which for an agent hosted in its parent's session comes
/// no later than the end of that session, or to the time of the answer, and none for an agent
/// without a start. The skeleton counts no time in a model or in a tool, so all of it is waiting.
///
/// [`Tree::started_at`]: hive_store::projections::tree::Tree::started_at
/// [`Tree::end`]: hive_store::projections::tree::Tree::end
fn agent_time(state: &State<'_>, node: &AgentNode) -> AgentTime {
    let total = state
        .tree
        .started_at(node.agent.id)
        .map_or(Duration::ZERO, |from| {
            let until = state.tree.end(node.agent.id).map_or(state.at, |end| end.at);
            between(from, until)
        });
    AgentTime {
        total,
        model: Duration::ZERO,
        tools: Duration::ZERO,
        waiting: total,
    }
}

fn agent_view(state: &State<'_>, run: &Run, node: &AgentNode) -> AgentView {
    let sessions: Vec<Session> = state
        .tree
        .sessions(node.agent.id)
        .into_iter()
        .cloned()
        .collect();
    // The agent shows with its end as the tree counts it, so that an agent hosted in a session
    // that ended shows as running no longer.
    let end = state.tree.end(node.agent.id);
    let agent = if end == node.agent.end {
        node.agent.clone()
    } else {
        Agent::new(AgentFields {
            end,
            ..node.agent.clone().into_fields()
        })
        .unwrap_or_else(|_| node.agent.clone())
    };
    AgentView {
        agent,
        project: run.project,
        started_at: state.tree.started_at(node.agent.id),
        current: current_session(&sessions).map(|session| session.id),
        generations: u32::try_from(sessions.len()).unwrap_or(u32::MAX),
        time: agent_time(state, node),
        cost: CostSum::default(),
        requests: Count::ZERO,
        tokens: TokenCounts::ZERO,
        tasks: None,
    }
}

/// A session, `starting` from its start and `ended` from its end. The states between them come
/// from the turns and the permissions, which block B09 reads.
fn session_view(run: &Run, session: &Session) -> SessionView {
    let (state, since) = match &session.end {
        Some(end) => (SessionState::Ended, end.at),
        None => (SessionState::Starting, session.started_at),
    };
    SessionView {
        session: session.clone(),
        run: run.id,
        project: run.project,
        state,
        since,
        idle_for: None,
        cache: None,
        context: None,
        compactions: Count::ZERO,
        cost: CostSum::default(),
        requests: Count::ZERO,
        tokens: TokenCounts::ZERO,
    }
}
