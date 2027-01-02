//! The views of the daemon, made from the projections that it follows ([`Projected`]).
//!
//! A view embeds the record of `hive-core` as the projection of the tree holds it, and adds what
//! the contract names beside it (`contract/views.rs`), each figure from the projection that holds
//! it:
//!
//! - **The tree and the activity** (block B09): the runs, the agents and the sessions, each
//!   session with its generation and its placement, the state of a session and since when, every
//!   placement that the router decided, whatever its level, and the last report of each node.
//! - **Cost** (block B10): the lines of cost, the finest grain that every sum of cost reads, so
//!   that the cost of a run, an agent and an account is the sum of its lines, as `cost.get` sums
//!   them; the cost, the requests and the tokens of a session; its cache and its context, the
//!   window of its model from the world.
//! - **Time** (block B10): the time of an agent, split into model, tools and waiting, the duration
//!   and the agent time of a run, and what each agent used.
//! - **Limits** (block B10): the newest reading of each window of an account.
//! - **Tasks** (block B10): the tasks of each run and of each agent, those that Hive keeps and those
//!   mirrored from a harness's own list, counted on the card of a run and of an agent, and listed
//!   with their records.
//!
//! A figure that a sum of the projections holds past what a number of the API holds is shown as
//! the largest that it holds ([`MAX_EXACT`]).
//!
//! A list reads the records of the tree that its filters keep after the place of its page, in its
//! order, and builds the views of its page alone ([`run_records`], [`agent_records`],
//! [`session_records`], [`placement_records`]); one item is found by its id among the records of
//! its run ([`listed_agent`], [`listed_session`]). The lists of every view (`every_run` and the
//! like) are what the tests hold those reads to: no route builds them.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::cost::{CacheWrite, Count, MAX_EXACT, Money, TokenCountFields, TokenCounts};
use hive_core::event::EventId;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::{Agent, AgentFields, Project, Run, Session, current_session};
use hive_core::time::{Duration, Timestamp};
use hive_store::log::fold::Group;
use hive_store::projections::cache::context::ContextState;
use hive_store::projections::cache::view::CacheState;
use hive_store::projections::cost::amounts::{Amounts, Tokens};
use hive_store::projections::cost::lines::{Line, listed};
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::limits::{Known, LimitState};
use hive_store::projections::tasks::{self, Narrowed};
use hive_store::projections::time::split::Split;
use hive_store::projections::time::uses::ToolUsed;
use hive_store::projections::tree::AgentNode;
use hive_store::projections::tree::activity::{Idle, Online, State, StateAt};
use hive_store::projections::tree::decisions::Decision;
use hive_store::projections::tree::last::Last;

use super::lists::{Order, Place};
use super::read::{Keep, Projected};
use crate::contract::cost::{CostAmounts, CostLine};
use crate::contract::query::Day;
use crate::contract::tasks::TaskView;
use crate::contract::views::{
    AccountView, AgentTime, AgentView, CacheView, ContextView, CostSum, HarnessSeen, IdleFor,
    LimitView, NodeState, NodeView, PlacementView, Progress, ProjectView, RunTree, RunView,
    SessionState, SessionView, ToolUse, Uses,
};

/// What one answer reads of cost once: the lines of the projection of cost against the tree of
/// the moment, and their sums by run and by agent.
pub(crate) struct Reading<'a> {
    spine: Spine<'a>,
    lines: Vec<Line>,
    runs: BTreeMap<RunId, Amounts>,
    agents: BTreeMap<AgentId, Amounts>,
}

impl<'a> Reading<'a> {
    pub(crate) fn of(state: &Projected<'a>) -> Self {
        let spine = Spine::of(state.tree);
        let lines = state.cost.lines(&spine, &state.world.accounts).lines;
        Self::summed(spine, lines)
    }

    /// The reading of the runs `runs` and the sessions `sessions` alone, the runs and the
    /// sessions of whole groups of the tree, as a step of the fold reads the groups that it folds
    /// (`Spine::of_runs`, `Cost::lines_of`): what it says of those runs, their agents and their
    /// sessions is what [`Reading::of`] says of them, at the cost of those groups and not of
    /// memory.
    pub(crate) fn of_runs(
        state: &Projected<'a>,
        runs: &BTreeSet<RunId>,
        sessions: &BTreeSet<SessionId>,
    ) -> Self {
        let spine = Spine::of_runs(state.tree, runs);
        let lines = (state.cost)
            .lines_of(&spine, &state.world.accounts, sessions)
            .lines;
        Self::summed(spine, lines)
    }

    /// The reading of the group of the run `run` (`Tree::group`), which holds every run, agent
    /// and session that an event names with one of its own: what it says of a run, an agent or a
    /// session of that group is what [`Reading::of`] says of it, at the cost of the group and not
    /// of memory. It is what the answer about one run or one agent reads, which holds the hub while
    /// a hook waits for it.
    fn of_group(state: &Projected<'a>, run: RunId) -> Self {
        let group = state.tree.group(run).unwrap_or_else(|| Group::of(run));
        Self::of_runs(state, &group.runs, &group.sessions)
    }

    /// The reading of `lines` over `spine`, with their sums by run and by agent.
    fn summed(spine: Spine<'a>, lines: Vec<Line>) -> Self {
        #[cfg(test)]
        READ.with(|read| read.set(read.get() + lines.len()));
        let mut runs: BTreeMap<RunId, Amounts> = BTreeMap::new();
        let mut agents: BTreeMap<AgentId, Amounts> = BTreeMap::new();
        for line in &lines {
            runs.entry(line.run).or_default().add(&line.amounts);
            agents.entry(line.agent).or_default().add(&line.amounts);
        }
        Self {
            spine,
            lines,
            runs,
            agents,
        }
    }

    /// The sums of a run.
    fn run(&self, run: RunId) -> Amounts {
        self.runs.get(&run).cloned().unwrap_or_default()
    }

    /// The sums of an agent.
    fn agent(&self, agent: AgentId) -> Amounts {
        self.agents.get(&agent).cloned().unwrap_or_default()
    }

    /// What an agent used, read over the spine of this reading ([`uses_by`]).
    pub(crate) fn uses(&self, state: &Projected<'_>, agent: AgentId) -> Option<Uses> {
        uses_by(state, &self.spine, agent)
    }
}

/// Every run, newest first: what the tests hold the pages to.
pub(crate) fn every_run(state: &Projected<'_>) -> Vec<RunView> {
    let reading = Reading::of(state);
    state
        .tree
        .runs()
        .into_iter()
        .map(|run| run_view(state, &reading, run))
        .collect()
}

/// The runs of the tree that `keep` keeps, newest first, after `after`, at most `most`: their
/// records, of which no view is built.
pub(crate) fn run_records<'t>(
    state: &Projected<'t>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Vec<&'t Run> {
    state
        .tree
        .runs()
        .into_iter()
        .filter(|run| {
            keep.run_record(run)
                && is_after(after, Order::NewestFirst, run_place(run))
                && keep.sifted(|| empty_run(state, run))
        })
        .take(most)
        .collect()
}

/// One run of the list of the runs, or `None` where the list holds none of this id: an absorbed
/// run stands in the run that absorbed it, under that run's id.
pub fn run(state: &Projected<'_>, run: RunId) -> Option<RunView> {
    let record = state.tree.run(run).filter(|record| record.id == run)?;
    Some(run_view(state, &Reading::of_group(state, run), record))
}

/// The place of a run in the list of the runs.
fn run_place(run: &Run) -> Place {
    Place::of(Some(run.started_at), run.id.as_bytes())
}

/// Whether a place comes after `after` in `order`, where a place is named.
fn is_after(after: Option<Place>, order: Order, place: Place) -> bool {
    after.is_none_or(|after| order.after(place, after))
}

/// The tree of one run, or `None` where the log holds no start of it: its agents in the order of
/// the tree, and their sessions by agent in that order and then by generation.
pub fn run_tree(state: &Projected<'_>, run: RunId) -> Option<RunTree> {
    state.tree.run(run)?;
    run_tree_with(state, &Reading::of_group(state, run), run)
}

/// [`run_tree`], with what the answer read of cost.
pub(crate) fn run_tree_with(
    state: &Projected<'_>,
    reading: &Reading<'_>,
    run: RunId,
) -> Option<RunTree> {
    let record = state.tree.run(run)?;
    let nodes = state.tree.agents(run);
    let sessions = nodes
        .iter()
        .flat_map(|node| state.tree.sessions(node.agent.id))
        .map(|session| session_view(state, record, session))
        .collect();
    Some(RunTree {
        run: run_view(state, reading, record),
        agents: nodes
            .iter()
            .map(|node| agent_view(state, reading, record, node))
            .collect(),
        sessions,
    })
}

/// The projects, in the order of the tree, each with its path.
pub fn projects(state: &Projected<'_>) -> Vec<ProjectView> {
    state
        .projects
        .iter()
        .map(|project| ProjectView {
            project: project.clone(),
            path: project_path(state.projects, project.id),
        })
        .collect()
}

/// The agents of every run that `keep` keeps, by their starts, after `after`, at most `most`:
/// their records with their runs, of which no view is built.
pub(crate) fn agent_records<'t>(
    state: &Projected<'t>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Vec<(&'t Run, &'t AgentNode)> {
    let tree = state.tree;
    let mut agents: Vec<(Place, &Run, &AgentNode)> = tree
        .runs()
        .into_iter()
        .filter(|run| keep.projects_hold(run.project) && keep.sifted(|| empty_run(state, run)))
        .flat_map(|run| {
            tree.agents(run.id).into_iter().filter_map(move |node| {
                let place = Place::of(tree.started_at(node.agent.id), node.agent.id.as_bytes());
                (keep.agent_record(run.project, &node.agent)
                    && is_after(after, Order::OldestFirst, place))
                .then_some((place, run, node))
            })
        })
        .collect();
    agents.sort_by_key(|(place, _, _)| place.key());
    agents
        .into_iter()
        .take(most)
        .map(|(_, run, node)| (run, node))
        .collect()
}

/// An agent of the list of the agents with its run, or `None` where the list holds none of this
/// id: an absorbed agent stands in the agent that absorbed it, under that agent's id.
pub(crate) fn listed_agent<'t>(
    state: &Projected<'t>,
    agent: AgentId,
) -> Option<(&'t Run, &'t AgentNode)> {
    let tree = state.tree;
    let node = tree.agent(agent).filter(|node| node.agent.id == agent)?;
    let run = tree.run(node.agent.run)?;
    tree.agents(run.id)
        .into_iter()
        .any(|listed| listed.agent.id == agent)
        .then_some((run, node))
}

/// One agent of the list of the agents, or `None` where the list holds none of this id.
pub fn agent(state: &Projected<'_>, agent: AgentId) -> Option<AgentView> {
    let (run, node) = listed_agent(state, agent)?;
    Some(agent_view(
        state,
        &Reading::of_group(state, run.id),
        run,
        node,
    ))
}

/// Every agent of every run, by their starts: the earliest first, an agent without a start last,
/// then by id. What the tests hold the pages to.
pub(crate) fn every_agent(state: &Projected<'_>) -> Vec<AgentView> {
    let reading = Reading::of(state);
    let mut agents: Vec<AgentView> = state
        .tree
        .runs()
        .into_iter()
        .flat_map(|run| {
            state
                .tree
                .agents(run.id)
                .into_iter()
                .map(|node| agent_view(state, &reading, run, node))
                .collect::<Vec<_>>()
        })
        .collect();
    agents.sort_by_key(|view| {
        (
            view.started_at.map_or(i64::MAX, Timestamp::unix_millis),
            view.agent.id,
        )
    });
    agents
}

/// What an agent used, its tools by class, or `None` where it called no tool.
pub fn uses(state: &Projected<'_>, agent: AgentId) -> Option<Uses> {
    uses_by(state, &Spine::of(state.tree), agent)
}

/// [`uses`] over a spine of the tree that the caller built once: the rows of a step of the fold
/// read the uses of each of their agents over the spine of the step's reading, and never build one
/// an agent.
fn uses_by(state: &Projected<'_>, spine: &Spine<'_>, agent: AgentId) -> Option<Uses> {
    let tools: Vec<ToolUse> = state
        .time
        .uses(spine, agent, state.at)
        .into_iter()
        .map(tool_use)
        .collect();
    (!tools.is_empty()).then_some(Uses { tools })
}

/// Every session of every run, newest first: by their starts, then by id, both descending. What
/// the tests hold the pages to.
pub(crate) fn every_session(state: &Projected<'_>) -> Vec<SessionView> {
    let mut sessions: Vec<SessionView> = records(state)
        .into_iter()
        .map(|(run, session)| session_view(state, run, session))
        .collect();
    sessions.sort_by_key(|view| core::cmp::Reverse((view.session.started_at, view.session.id)));
    sessions
}

/// The sessions of every run that `keep` keeps, newest first, after `after`, at most `most`:
/// their records with their runs, of which no view is built. A filter of the state reads the
/// state of the session at the time of the answer.
pub(crate) fn session_records<'t>(
    state: &Projected<'t>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Vec<(&'t Run, &'t Session)> {
    let tree = state.tree;
    let mut sessions: Vec<(&Run, &Session)> = tree
        .runs()
        .into_iter()
        .filter(|run| {
            keep.projects_hold(run.project)
                && keep.run.is_none_or(|id| id == run.id)
                && keep.sifted(|| empty_run(state, run))
        })
        .flat_map(|run| {
            tree.agents(run.id)
                .into_iter()
                .flat_map(move |node| tree.sessions(node.agent.id))
                .map(move |session| (run, session))
        })
        .filter(|(run, session)| {
            let place = Place::of(Some(session.started_at), session.id.as_bytes());
            is_after(after, Order::NewestFirst, place)
                && keep.session_record(run.project, run.id, session, || {
                    let (shown, _, idle_for) = session_state(state, session);
                    (shown, needs(shown, idle_for))
                })
        })
        .collect();
    sessions.sort_by_key(|(_, session)| core::cmp::Reverse((session.started_at, session.id)));
    sessions.truncate(most);
    sessions
}

/// A session of the list of the sessions with the run that shows it, or `None` where the list
/// holds none of this id: the sessions of the agents of its run, as the list reads them.
pub(crate) fn listed_session<'t>(
    state: &Projected<'t>,
    session: SessionId,
) -> Option<(&'t Run, &'t Session)> {
    let tree = state.tree;
    let (run, _) = tree.run_and_agent(session)?;
    let run = tree.run(run)?;
    tree.agents(run.id)
        .into_iter()
        .flat_map(|node| tree.sessions(node.agent.id))
        .find(|record| record.id == session)
        .map(|record| (run, record))
}

/// One session of the list of the sessions, or `None` where the list holds none of this id.
pub fn session(state: &Projected<'_>, session: SessionId) -> Option<SessionView> {
    let (run, record) = listed_session(state, session)?;
    Some(session_view(state, run, record))
}

/// Every placement that the router decided, whatever its level, newest first: by their times, then
/// by the ids of their events, both descending. A decision in shadow mode is one that the person
/// reads, so the list holds it, as the contract and the mock do.
///
/// Each is the decision as its event says it ([`Decisions`]): the choice with its reason and its
/// level, at the time of the event. Its agent is the agent of its envelope, its run the run that
/// the tree holds that agent in, and its project the project of that run. What the session runs
/// with is the placement of its record, or `null` where the tree holds no record of it yet. A
/// decision whose envelope names no agent, or whose agent or run the log has not started, stands
/// in no run and no project, and the list gives it once they start.
///
/// [`Decisions`]: hive_store::projections::tree::decisions::Decisions
pub(crate) fn every_placement(state: &Projected<'_>) -> Vec<PlacementView> {
    placement_records(state, &Keep::default(), None, usize::MAX)
}

/// The placements that `keep` keeps, newest first, after `after`, at most `most`
/// ([`every_placement`]).
pub(crate) fn placement_records(
    state: &Projected<'_>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Vec<PlacementView> {
    placements_where(state, keep, (after, most), |_| true)
}

/// The placements of the sessions `sessions` alone, as [`every_placement`] gives them and in its
/// order, as a step of the fold reads the groups that it folds: each other decision is passed
/// over by its session, before anything is read or made of it.
pub(crate) fn placements_of(
    state: &Projected<'_>,
    sessions: &BTreeSet<SessionId>,
) -> Vec<PlacementView> {
    placements_where(state, &Keep::default(), (None, usize::MAX), |session| {
        sessions.contains(&session)
    })
}

/// [`placement_records`] of the decisions whose session `of` takes.
fn placements_where(
    state: &Projected<'_>,
    keep: &Keep,
    (after, most): (Option<Place>, usize),
    of: impl Fn(SessionId) -> bool,
) -> Vec<PlacementView> {
    let mut decided: Vec<(&Decision, AgentId, &Run, EventId)> = state
        .decisions
        .newest_first()
        .into_iter()
        .filter(|decision| of(decision.session))
        .filter_map(|decision| {
            let agent = decision.agent?;
            let run = state.tree.run(state.tree.agent(agent)?.agent.run)?;
            let event = EventId::try_from(decision.id.to_string()).ok()?;
            let place = Place::of(Some(decision.at), event.as_bytes());
            (keep.placement_record(run.project, run.id, decision.session)
                && is_after(after, Order::NewestFirst, place))
            .then_some((decision, agent, run, event))
        })
        .collect();
    decided.sort_by_key(|(decision, _, _, event)| core::cmp::Reverse((decision.at, *event)));
    decided.truncate(most);
    decided
        .into_iter()
        .map(|(decision, agent, run, event)| PlacementView {
            event,
            at: decision.at,
            session: decision.session,
            agent,
            run: run.id,
            project: run.project,
            decided: decision.decided.clone(),
            runs_with: listed_session(state, decision.session)
                .map(|(_, session)| session.placement.clone()),
        })
        .collect()
}

/// The counts of the tasks of a card, as the projection of tasks holds them.
fn progress(counted: tasks::Progress) -> Progress {
    Progress {
        done: counted.done,
        of: counted.of,
    }
}

/// The tasks, in the order of their creation, by `created_at` and then by id, each with its
/// record whole: every task whose creation the projection of tasks holds in a run that the tree
/// holds. A task that only a change names has no record, and a task in a run that the log has not
/// started stands in no project, so neither is listed until its creation or its run comes, as the
/// reading of the test kit leaves them out (`hive_testkit::mock_api::tasks`): `keep` keeps those
/// whose run the answer knows, and those of the list that it narrows to.
pub fn tasks(state: &Projected<'_>, keep: impl Fn(&TaskView) -> bool) -> Vec<TaskView> {
    state
        .tasks
        .tasks(&Narrowed::default())
        .into_iter()
        .filter_map(|task| {
            Some(TaskView {
                task: task.record?,
                session: task.session,
                created_at: task.created_at,
                changed_at: task.changed_at,
            })
        })
        .filter(keep)
        .collect()
}

/// The accounts of the person's list, in the person's order, then the accounts that a reading or
/// a placement names by a fingerprint that no account of the list carries, by fingerprint. Each
/// with the newest reading of each of its windows, its sessions that have not ended, and what it
/// spent today: the lines of today under it. Beside the records of the tree, `named` holds the
/// accounts that the placements of the folded sessions name, and `folded` the lines of the folded
/// sessions, of which those of today count.
pub fn accounts(
    state: &Projected<'_>,
    named: &[AccountRef],
    folded: &[CostLine],
) -> Vec<AccountView> {
    let reading = Reading::of(state);
    let accounts = &state.world.accounts;
    let mapped = Known {
        accounts,
        profiles: &state.world.profiles,
    };
    let records = records(state);
    let today = state.cost.zone().day(state.at);
    let today_text = day(today);
    let mut known: BTreeSet<String> = BTreeSet::new();
    let named = state
        .limits
        .accounts(accounts)
        .into_iter()
        .chain(records.iter().flat_map(|(_, session)| {
            state
                .tree
                .placements(session.id)
                .into_iter()
                .filter_map(|(_, placement)| account_of(&placement).cloned())
        }))
        .chain(named.iter().cloned())
        .map(|reference| listed(accounts, &reference))
        .filter_map(|reference| match reference {
            AccountRef::Fingerprint { fingerprint } => known
                .insert(fingerprint.as_str().to_owned())
                .then_some(fingerprint),
            AccountRef::Listed { .. } => None,
        })
        .collect::<Vec<_>>();
    let mut named = named;
    named.sort_by(|one, other| one.as_str().cmp(other.as_str()));
    let of_list = accounts.iter().zip(1..).map(|(account, order)| {
        (
            AccountRef::Listed {
                account: account.id,
            },
            Some(account.clone()),
            Some(order),
        )
    });
    let of_prints = named
        .into_iter()
        .map(|fingerprint| (AccountRef::Fingerprint { fingerprint }, None, None));
    let mut views: Vec<AccountView> = of_list
        .chain(of_prints)
        .map(|(reference, account, order)| {
            let live = records
                .iter()
                .filter(|(_, session)| {
                    session.end.is_none()
                        && account_of(&session.placement)
                            .is_some_and(|named| listed(accounts, named) == reference)
                })
                .count();
            let mut spent = Amounts::default();
            for line in reading
                .lines
                .iter()
                .filter(|line| line.day == today && line.account.as_ref() == Some(&reference))
            {
                spent.add(&line.amounts);
            }
            for line in folded.iter().filter(|line| {
                line.day == today_text
                    && line
                        .account
                        .as_ref()
                        .is_some_and(|account| listed(accounts, account) == reference)
            }) {
                spent.money = spent
                    .money
                    .saturating_add(u128::from(line.amounts.cost.money.micros()));
                spent.unpriced = spent
                    .unpriced
                    .saturating_add(line.amounts.cost.unpriced.get());
            }
            AccountView {
                limits: state
                    .limits
                    .of_known(&reference, mapped, state.at)
                    .into_iter()
                    .map(limit_view)
                    .collect(),
                reference,
                account,
                order,
                live_sessions: u32::try_from(live).unwrap_or(u32::MAX),
                today: cost_sum(spent.money, spent.unpriced),
                narrowed_today: None,
                state: None,
                last: None,
            }
        })
        .collect();
    let listed_as = |view: &AccountView| view.account.as_ref().map(|account| account.id);
    let live = |account| {
        (views.iter()).any(|view| view.live_sessions > 0 && listed_as(view) == Some(account))
    };
    let ordered = state.made.ordered(mapped, &live, state.at);
    for said in ordered {
        if let Some(view) = (views.iter_mut()).find(|view| listed_as(view) == Some(said.account)) {
            view.state = said.state;
            view.last = said.last;
        }
    }
    views
}

/// What a session says of its node: the list of the nodes reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seen {
    /// The node that it runs on.
    pub node: NodeId,
    /// Its harness.
    pub harness: HarnessName,
    /// Whether it has not ended.
    pub live: bool,
    /// The project of its run.
    pub project: ProjectId,
}

/// The nodes that the home knows and those that a session runs on: the home first, then by name,
/// a node without a name last, then by id. A node is online for the time of the world after its
/// last report, and the node of the daemon that answers for as long as it answers. Each with its
/// sessions that have not ended and the harnesses of its sessions, by name, and, where `narrowed`
/// chooses projects, with its sessions that have not ended in them. Beside the records of the
/// tree, `folded` holds what the folded sessions say of their nodes.
pub fn nodes(
    state: &Projected<'_>,
    folded: &[Seen],
    narrowed: Option<&BTreeSet<ProjectId>>,
) -> Vec<NodeView> {
    let seen: Vec<Seen> = records(state)
        .into_iter()
        .map(|(run, session)| Seen {
            node: session.placement.node(),
            harness: session.placement.harness().clone(),
            live: session.end.is_none(),
            project: run.project,
        })
        .chain(folded.iter().cloned())
        .collect();
    let home = state.world.nodes.first().map(|(node, _)| *node);
    let mut nodes: BTreeMap<NodeId, Option<String>> = state
        .world
        .nodes
        .iter()
        .map(|(node, name)| (*node, name.clone()))
        .collect();
    for session in &seen {
        nodes.entry(session.node).or_insert(None);
    }
    let mut views: Vec<NodeView> = nodes
        .into_iter()
        .map(|(node, name)| {
            let seen_at = state.activity.last_report(node);
            let reports = seen_at.is_some_and(|seen| {
                seen.checked_add(state.world.online_after)
                    .is_none_or(|until| until >= state.at)
            });
            let on_node: Vec<&Seen> = seen.iter().filter(|seen| seen.node == node).collect();
            let harnesses: BTreeMap<&str, &HarnessName> = on_node
                .iter()
                .map(|seen| (seen.harness.as_str(), &seen.harness))
                .collect();
            let live = |set: Option<&BTreeSet<ProjectId>>| {
                let live = on_node
                    .iter()
                    .filter(|seen| seen.live && set.is_none_or(|set| set.contains(&seen.project)));
                u32::try_from(live.count()).unwrap_or(u32::MAX)
            };
            NodeView {
                node,
                name: name.as_deref().and_then(|name| name.parse().ok()),
                home: home == Some(node),
                state: if reports || state.here == Some(node) {
                    NodeState::Online
                } else {
                    NodeState::Offline
                },
                seen_at,
                live_sessions: live(None),
                narrowed_sessions: narrowed.map(|set| live(Some(set))),
                harnesses: harnesses
                    .into_values()
                    .map(|harness| HarnessSeen {
                        harness: harness.clone(),
                        version: None,
                    })
                    .collect(),
            }
        })
        .collect();
    views.sort_by(|one, other| {
        let key = |view: &NodeView| {
            (
                !view.home,
                view.name.is_none(),
                view.name.as_ref().map(|name| name.as_str().to_owned()),
                view.node,
            )
        };
        key(one).cmp(&key(other))
    });
    views
}

/// The lines of cost, as the projection of cost reads them against the tree of the moment.
pub fn cost_lines(state: &Projected<'_>) -> Vec<CostLine> {
    Reading::of(state).lines.iter().map(cost_line).collect()
}

/// The lines of cost of the days from `from` to `to`, each where it is given, as [`cost_lines`]
/// gives them: a line of another day is not mapped into the answer.
pub(crate) fn cost_lines_within(
    state: &Projected<'_>,
    from: Option<&Day>,
    to: Option<&Day>,
) -> Vec<CostLine> {
    let within = |line: &&Line| {
        let day = line.day.to_string();
        from.is_none_or(|from| day.as_str() >= from.as_str())
            && to.is_none_or(|to| day.as_str() <= to.as_str())
    };
    Reading::of(state)
        .lines
        .iter()
        .filter(within)
        .map(cost_line)
        .collect()
}

/// The lines of cost of the sessions `sessions` alone, as [`cost_lines`] gives them, at the cost of the
/// runs that these sessions and the agents of their events count in and not of memory: what one that
/// keeps sums of the lines reads after a batch.
pub fn cost_lines_of_sessions(
    state: &Projected<'_>,
    sessions: &BTreeSet<SessionId>,
) -> Vec<CostLine> {
    let mut runs = BTreeSet::new();
    for session in sessions {
        let of_requests = (state.cost.chain(*session).into_iter())
            .flat_map(|chain| chain.parts.keys().filter_map(|(agent, _, _)| *agent));
        let of_status = state.cost.status_cost(*session);
        let agents = of_requests.chain(of_status.and_then(|status| status.agent));
        let of_agents = agents.filter_map(|agent| state.tree.agent(agent));
        runs.extend(of_agents.map(|node| node.agent.run));
        runs.extend(state.tree.run_and_agent(*session).map(|(run, _)| run));
    }
    let reading = Reading::of_runs(state, &runs, sessions);
    reading.lines.iter().map(cost_line).collect()
}

/// The lines of cost of the sessions that `of` takes, as [`cost_lines`] gives them, in its order.
pub(crate) fn cost_lines_of(
    reading: &Reading<'_>,
    of: impl Fn(SessionId) -> bool,
) -> Vec<CostLine> {
    reading
        .lines
        .iter()
        .filter(|line| of(line.session))
        .map(cost_line)
        .collect()
}

/// A day of the projection of cost as the API writes it.
pub fn day(day: hive_store::projections::cost::day::Day) -> Day {
    day.to_string()
        .parse()
        .unwrap_or_else(|_| unreachable!("a day of cost is written as a day of the API"))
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

/// Every session of the tree with its run, by run, agent and generation.
fn records<'t>(state: &Projected<'t>) -> Vec<(&'t Run, &'t Session)> {
    let tree = state.tree;
    tree.runs()
        .into_iter()
        .flat_map(|run| {
            tree.agents(run.id)
                .into_iter()
                .flat_map(move |node| tree.sessions(node.agent.id))
                .map(move |session| (run, session))
        })
        .collect()
}

/// Whether nothing was asked in a run, as `RunsQuery::empty` says: Hive opened it around a session
/// started by hand, it holds one agent, and every session of it ended ([`Tree::quiet`]) without a
/// turn, a question, a request, a compaction or a tool call, and it has no task. A program that
/// starts a harness only to read something from it leaves such a run each time.
///
/// A session that went on after an end is not empty either, since somebody came back to it. What is
/// not known is not empty: an agent of which a session folded apart from it, and a run of which
/// nothing says that Hive opened it.
///
/// [`Tree::quiet`]: hive_store::projections::tree::Tree::quiet
pub(crate) fn empty_run(state: &Projected<'_>, run: &Run) -> bool {
    if state.tree.quiet(run.id).is_none() || state.tasks.progress(run.id).is_some() {
        return false;
    }
    let nodes = state.tree.agents(run.id);
    let [node] = nodes.as_slice() else {
        return false;
    };
    let sessions = state.tree.sessions(node.agent.id);
    let last = sessions.last().map(|session| session.generation.get());
    let whole = last.is_some_and(|last| usize::try_from(last).is_ok_and(|n| n == sessions.len()));
    whole && sessions.iter().all(|session| nothing_asked(state, session))
}

/// Whether nothing that was kept of a session says that something was asked in it: nothing of the
/// requests of the model and of its cost, no call and no end of a call, and nothing that moved it
/// but its start and its end.
fn nothing_asked(state: &Projected<'_>, session: &Session) -> bool {
    let id = session.id;
    !state.cost.asked_in(id)
        && !state.activity.moved_beyond_its_ends(id)
        && (state.time.track(id))
            .is_none_or(|track| track.calls.is_empty() && track.ends.is_empty())
}

fn between(from: Timestamp, to: Timestamp) -> Duration {
    to.since(from).unwrap_or(Duration::ZERO)
}

/// Whether a session in a state needs the person, as `SessionView::needs_you` says.
fn needs(shown: SessionState, idle_for: Option<IdleFor>) -> bool {
    shown == SessionState::Waiting
        || (shown == SessionState::Idle && idle_for == Some(IdleFor::Person))
}

#[cfg(test)]
thread_local! {
    /// The views of runs, agents and sessions built on this thread, which a test counts.
    pub(crate) static BUILT: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    /// The lines of cost mapped into an answer on this thread, which a test counts.
    pub(crate) static MAPPED: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    /// The lines of cost read for an answer on this thread ([`Reading`]), which a test counts.
    static READ: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// Counts a view built, in a test.
fn built() {
    #[cfg(test)]
    BUILT.with(|built| built.set(built.get() + 1));
}

/// The view of a run.
pub(crate) fn run_view(state: &Projected<'_>, reading: &Reading<'_>, run: &Run) -> RunView {
    built();
    let nodes = state.tree.agents(run.id);
    let needs_you = nodes
        .iter()
        .flat_map(|node| state.tree.sessions(node.agent.id))
        .filter(|session| {
            let (shown, _, idle_for) = session_state(state, session);
            needs(shown, idle_for)
        })
        .count();
    // A run that Hive opened around a session started by hand, or that a launch opened by itself,
    // says when it went quiet and when it closes, by the one rule of the tree that the ingest
    // closes it by, which also says which runs are not quiet, a stopped one among them.
    let quiet = state.tree.quiet(run.id);
    let until = quiet.map_or_else(
        || run.end.as_ref().map_or(state.at, |end| end.at),
        |quiet| quiet.since,
    );
    let time = state.time.run(&reading.spine, run.id, state.at);
    let amounts = reading.run(run.id);
    RunView {
        run: run.clone(),
        project_path: project_path(state.projects, run.project),
        duration: time.map_or_else(|| between(run.started_at, until), |time| time.duration),
        agent_time: time.map_or(Duration::ZERO, |time| time.agent_time),
        cost: cost_sum(amounts.money, amounts.unpriced),
        requests: count(amounts.requests),
        agents: u32::try_from(nodes.len()).unwrap_or(u32::MAX),
        needs_you: u32::try_from(needs_you).unwrap_or(u32::MAX),
        tasks: state.tasks.progress(run.id).map(progress),
        quiet_since: quiet.map(|quiet| quiet.since),
        closes_at: quiet.map(|quiet| quiet.closes_at),
    }
}

/// The view of an agent of a run.
pub(crate) fn agent_view(
    state: &Projected<'_>,
    reading: &Reading<'_>,
    run: &Run,
    node: &AgentNode,
) -> AgentView {
    built();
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
    let amounts = reading.agent(node.agent.id);
    AgentView {
        agent,
        project: run.project,
        started_at: state.tree.started_at(node.agent.id),
        current: current_session(&sessions).map(|session| session.id),
        generations: u32::try_from(sessions.len()).unwrap_or(u32::MAX),
        time: state
            .time
            .agent(&reading.spine, node.agent.id, state.at)
            .map_or_else(no_time, agent_time),
        cost: cost_sum(amounts.money, amounts.unpriced),
        requests: count(amounts.requests),
        tokens: tokens(&amounts.tokens),
        tasks: state.tasks.progress_of(node.agent.id).map(progress),
    }
}

/// The state of a session at the time of the answer, since when, and what it waits for where it
/// is idle: the last of its states, or `lost` where it has not ended and its node is not online
/// ([`Tree::state`]). A session that the tree holds no state of shows `starting` from its start.
///
/// [`Tree::state`]: hive_store::projections::tree::Tree::state
fn session_state(
    state: &Projected<'_>,
    session: &Session,
) -> (SessionState, Timestamp, Option<IdleFor>) {
    let online = Online {
        after_report: state.world.online_after,
        here: state.here,
    };
    let at = state
        .tree
        .state(session.id, state.activity, state.at, online)
        .unwrap_or(StateAt {
            state: State::Starting,
            since: session.started_at,
        });
    let (shown, idle_for) = match at.state {
        State::Starting => (SessionState::Starting, None),
        State::Running => (SessionState::Running, None),
        State::Idle(Idle::Person) => (SessionState::Idle, Some(IdleFor::Person)),
        State::Idle(Idle::Unknown) => (SessionState::Idle, Some(IdleFor::Unknown)),
        State::Waiting => (SessionState::Waiting, None),
        State::Compacting => (SessionState::Compacting, None),
        State::Ended => (SessionState::Ended, None),
        State::Lost => (SessionState::Lost, None),
    };
    (shown, at.since, idle_for)
}

/// A session with its state, its cache, its context, its compactions and what its requests cost.
pub(crate) fn session_view(state: &Projected<'_>, run: &Run, session: &Session) -> SessionView {
    built();
    let (shown, since, idle_for) = session_state(state, session);
    let windows = &state.world.windows;
    let window = |model: &DialSetting| {
        windows
            .iter()
            .find(|(known, _)| known == model)
            .map(|(_, window)| *window)
    };
    let amounts = state.cost.session_amounts(session.id);
    SessionView {
        session: session.clone(),
        run: run.id,
        project: run.project,
        state: shown,
        since,
        idle_for,
        cache: state
            .cost
            .cache(session.id, state.at)
            .as_ref()
            .map(cache_view),
        context: state.cost.context(session.id, &window).map(context_view),
        compactions: count(state.cost.compactions(session.id)),
        cost: cost_sum(amounts.money, amounts.unpriced),
        requests: count(amounts.requests),
        tokens: tokens(&amounts.tokens),
        run_by_hive: state.tree.run_by_hive(session.id),
        taken_since: (state.tree.processes(session.id)).and_then(Last::in_it_since),
        goes_on_in_hive: state.tree.goes_on_in_hive(session.id),
    }
}

/// The account that a placement names, of either kind.
pub(crate) fn account_of(placement: &Placement) -> Option<&AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.as_ref()
        }
    }
}

/// A line of the projection of cost as the API's line: the model as the harness reported it, and
/// the day as its text.
fn cost_line(line: &Line) -> CostLine {
    #[cfg(test)]
    MAPPED.with(|mapped| mapped.set(mapped.get() + 1));
    CostLine {
        project: line.project,
        run: line.run,
        agent: line.agent,
        session: line.session,
        tier: line.tier,
        role: line.role.clone(),
        account: line.account.clone(),
        node: line.node,
        harness: line.harness.clone(),
        model: line.model.clone(),
        day: day(line.day),
        last_at: line.last_at,
        amounts: amounts(&line.amounts),
    }
}

/// What a group of requests consumed, as the API writes it.
fn amounts(amounts: &Amounts) -> CostAmounts {
    CostAmounts {
        cost: cost_sum(amounts.money, amounts.unpriced),
        requests: count(amounts.requests),
        tokens: tokens(&amounts.tokens),
        cold_starts: count(amounts.cold_starts),
        cold_start_cost: cost_sum(amounts.cold_money, amounts.cold_unpriced),
    }
}

/// A sum as a number of the API: the largest it holds, past it.
fn exact(sum: u128) -> u64 {
    u64::try_from(sum.min(u128::from(MAX_EXACT))).unwrap_or(MAX_EXACT)
}

/// A count as the API writes it.
pub(crate) fn count(number: u64) -> Count {
    Count::new(number.min(MAX_EXACT)).unwrap_or(Count::ZERO)
}

/// The micro-dollars of the requests whose cost is known, and the requests whose cost is unknown.
fn cost_sum(money: u128, unpriced: u64) -> CostSum {
    CostSum {
        money: Money::from_micros(exact(money)).unwrap_or(Money::ZERO),
        unpriced: count(unpriced),
    }
}

/// Tokens by class as the API writes them.
fn tokens(tokens: &Tokens) -> TokenCounts {
    let cache_write = tokens
        .cache_write
        .iter()
        .filter_map(|(lifetime, written)| {
            Some(CacheWrite {
                lifetime: *lifetime,
                tokens: Count::new(exact(*written)).ok()?,
            })
        })
        .collect();
    TokenCounts::new(TokenCountFields {
        input: count(exact(tokens.input)),
        output: count(exact(tokens.output)),
        cache_read: count(exact(tokens.cache_read)),
        cache_write,
    })
    .unwrap_or(TokenCounts::ZERO)
}

/// The cache of a session as the API writes it: what the next message costs on a cold cache, or
/// one request of unknown cost where the prices do not price it.
fn cache_view(cache: &CacheState) -> CacheView {
    CacheView {
        warm: cache.warm,
        lifetime: cache.lifetime.duration(),
        cold_at: cache.cold_at,
        cold_start: match &cache.cold_start {
            Ok(money) => CostSum {
                money: *money,
                unpriced: Count::ZERO,
            },
            Err(_) => cost_sum(0, 1),
        },
    }
}

/// The context of a session as the API writes it.
fn context_view(context: ContextState) -> ContextView {
    ContextView {
        tokens: context.tokens,
        window: context.window,
        share: context.share,
    }
}

/// An agent's time as the API writes it.
fn agent_time(split: Split) -> AgentTime {
    AgentTime {
        total: split.total,
        model: split.model,
        tools: split.tools,
        tools_unknown: split.tools_unknown,
        waiting: split.waiting,
    }
}

/// The time of an agent whose run has not started: none.
fn no_time() -> AgentTime {
    AgentTime {
        total: Duration::ZERO,
        model: Duration::ZERO,
        tools: Duration::ZERO,
        tools_unknown: false,
        waiting: Duration::ZERO,
    }
}

/// What an agent used of a tool as the API writes it.
fn tool_use(used: ToolUsed) -> ToolUse {
    ToolUse {
        tool: used.tool,
        class: used.class,
        calls: count(used.calls),
        failures: count(used.failures),
        time: used.time,
    }
}

/// A window of an account as the API writes it.
fn limit_view(state: LimitState) -> LimitView {
    LimitView {
        limit: state.limit,
        read_at: state.read_at,
        used_now: state.used_now,
        burn_per_hour: state.burn_per_hour,
        used_up_at: state.used_up_at,
    }
}

#[cfg(test)]
mod tests {
    use hive_core::account::{Account, AccountFields, AccountKind};
    use hive_core::cost::CacheLifetime;
    use hive_core::id::AccountId;
    use hive_store::projections::cost::Cost;
    use hive_store::projections::cost::day::Zone;
    use hive_store::projections::tree::Tree;

    use super::*;
    use crate::contract::error::Problem;
    use crate::contract::findings::FindingView;
    use crate::contract::router::RouterSessionView;
    use crate::contract::views::{AccountState, LastPlacement};
    use crate::server::read::fixture::id;
    use crate::server::read::{Made, Ordered, Unfollowed, Unmade, Views, World};

    /// A time of the tests.
    fn time(text: &str) -> Timestamp {
        text.parse().expect("a time")
    }

    /// The views of a log of no events, in a world, at a time, with `here` the node that answers.
    fn views<'a>(
        tree: &'a Tree,
        unfollowed: &'a Unfollowed,
        world: &'a World,
        here: Option<NodeId>,
        at: Timestamp,
    ) -> Projected<'a> {
        Projected {
            tree,
            activity: &unfollowed.activity,
            decisions: &unfollowed.decisions,
            cost: &unfollowed.cost,
            time: &unfollowed.time,
            limits: &unfollowed.limits,
            tasks: &unfollowed.tasks,
            projects: &[],
            world,
            made: &Unmade,
            here,
            at,
            rows: None,
        }
    }

    /// A sum of the projections past what a number of the API holds shows as the largest that it
    /// holds, and never as a smaller number: money, a count and tokens.
    #[test]
    fn a_sum_past_what_the_api_holds_is_shown_as_the_largest_it_holds() {
        let past = u128::from(MAX_EXACT) + 1;
        let largest = Money::from_micros(MAX_EXACT).expect("the largest amount");
        assert_eq!(
            cost_sum(past, u64::MAX),
            CostSum {
                money: largest,
                unpriced: Count::new(MAX_EXACT).expect("the largest count"),
            }
        );
        assert_eq!(
            cost_sum(u128::from(MAX_EXACT), 0).money,
            largest,
            "the largest amount itself"
        );
        assert_eq!(cost_sum(7, 0).money.micros(), 7, "a sum within the bound");
        let hour = CacheLifetime::new(Duration::from_millis(3_600_000).expect("an hour"))
            .expect("a lifetime");
        let counted = tokens(&Tokens {
            input: past,
            output: 3,
            cache_read: u128::MAX,
            cache_write: BTreeMap::from([(hour, past)]),
        });
        assert_eq!(
            (
                counted.input.get(),
                counted.output.get(),
                counted.cache_read.get(),
                counted
                    .cache_write
                    .iter()
                    .map(|write| write.tokens.get())
                    .sum::<u64>()
            ),
            (MAX_EXACT, 3, MAX_EXACT, MAX_EXACT)
        );
    }

    /// The node of the daemon that answers is online while it answers, though it never reported,
    /// and a node that never reported is offline. Judged by its reports alone, as the kit judges
    /// it, the home is offline too.
    #[test]
    fn the_node_that_answers_is_online_and_a_node_without_a_report_is_not() {
        let (tree, unfollowed) = (Tree::default(), Unfollowed::default());
        let (home, other) = (id::<NodeId>(1), id::<NodeId>(2));
        let world = World {
            nodes: vec![(home, None), (other, None)],
            ..World::default()
        };
        let at = time("2030-01-07T08:00:00.000Z");
        let states = |here: Option<NodeId>| {
            nodes(&views(&tree, &unfollowed, &world, here, at), &[], None)
                .into_iter()
                .map(|view| (view.node, view.home, view.state, view.seen_at))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            states(Some(home)),
            [
                (home, true, NodeState::Online, None),
                (other, false, NodeState::Offline, None)
            ]
        );
        assert_eq!(
            states(None),
            [
                (home, true, NodeState::Offline, None),
                (other, false, NodeState::Offline, None)
            ]
        );
    }

    /// The nodes are the home first, then by name, a node without a name last, then by id,
    /// whatever the order in which the world names them.
    #[test]
    fn the_nodes_are_the_home_first_then_by_name_then_by_id() {
        let (tree, unfollowed) = (Tree::default(), Unfollowed::default());
        let node = |n: u32| id::<NodeId>(n);
        let world = World {
            nodes: vec![
                (node(9), Some("zeta".to_owned())),
                (node(5), None),
                (node(4), Some("beta".to_owned())),
                (node(3), None),
                (node(6), Some("alpha".to_owned())),
            ],
            ..World::default()
        };
        let at = time("2030-01-07T08:00:00.000Z");
        let order: Vec<(NodeId, Option<String>)> =
            nodes(&views(&tree, &unfollowed, &world, None, at), &[], None)
                .into_iter()
                .map(|view| (view.node, view.name.map(|name| name.as_str().to_owned())))
                .collect();
        let named = |n: u32, name: &str| (node(n), Some(name.to_owned()));
        assert_eq!(
            order,
            [
                named(9, "zeta"),
                named(6, "alpha"),
                named(4, "beta"),
                (node(3), None),
                (node(5), None)
            ]
        );
    }

    /// The accounts of the person's list come in the person's order, each with its place in it.
    #[test]
    fn the_accounts_are_in_the_person_s_order() {
        let (tree, unfollowed) = (Tree::default(), Unfollowed::default());
        let account = |n: u32, name: &str| {
            Account::new(AccountFields {
                id: id(0x600 + n),
                name: name.parse().expect("a name"),
                provider: "provider".parse().expect("a name"),
                kind: AccountKind::Subscription,
                fingerprint: None,
                tags: Vec::new(),
            })
            .expect("an account")
        };
        let world = World {
            accounts: vec![
                account(3, "third"),
                account(1, "first"),
                account(2, "second"),
            ],
            ..World::default()
        };
        let at = time("2030-01-07T08:00:00.000Z");
        let order: Vec<(String, Option<u32>)> =
            accounts(&views(&tree, &unfollowed, &world, None, at), &[], &[])
                .into_iter()
                .map(|view| {
                    let name = view.account.map(|account| account.name.as_str().to_owned());
                    (name.unwrap_or_default(), view.order)
                })
                .collect();
        assert_eq!(
            order,
            [
                ("third".to_owned(), Some(1)),
                ("first".to_owned(), Some(2)),
                ("second".to_owned(), Some(3))
            ]
        );
    }

    /// A daemon that keeps the order says of each account what the order makes of it, and is told on which
    /// of them a session runs. An account that it does not name says nothing, and one that is not in the
    /// list is left out.
    #[test]
    fn the_accounts_say_what_the_daemon_makes_of_the_order() {
        use hive_store::contract::{MemoryStore, Writer as _};

        /// The account of the log on which its sessions run.
        const RUNS: &str = "01b8ee4e-5040-71a9-8227-0e3f00326cf8";
        /// The person's list: that one, and two on which no session runs yet.
        const ACCOUNTS: [&str; 3] = [
            RUNS,
            "01b8ee4e-5040-73d4-aa99-01d463149a5b",
            "01b8ee4e-5040-763a-901d-bac34f9b5037",
        ];
        const UNLISTED: &str = "01b8ee4e-5040-7999-8203-040506070809";

        struct Says {
            last: LastPlacement,
        }

        impl Made for Says {
            fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
                Ok(Vec::new())
            }

            fn router_session(&self, _: SessionId) -> Result<Option<RouterSessionView>, Problem> {
                Ok(None)
            }

            fn findings(&self) -> Result<Vec<FindingView>, Problem> {
                Ok(Vec::new())
            }

            fn ordered(
                &self,
                _: Known<'_>,
                live: &dyn Fn(AccountId) -> bool,
                at: Timestamp,
            ) -> Vec<Ordered> {
                [RUNS, ACCOUNTS[2], UNLISTED]
                    .map(|account| {
                        let account = account.parse().expect("an id");
                        Ordered {
                            account,
                            state: Some(if live(account) {
                                AccountState::InUse {}
                            } else {
                                AccountState::Skipped { until: Some(at) }
                            }),
                            last: live(account).then(|| self.last.clone()),
                        }
                    })
                    .to_vec()
            }
        }

        // The golden log up to its second checkpoint: two sessions run on the first account.
        let log = hive_testkit::golden::logs()
            .join("export-214")
            .join(hive_testkit::golden::format::EVENTS);
        let text = std::fs::read_to_string(log).expect("the golden log reads");
        let mut store = MemoryStore::new(crate::server::read::fixture::store_id());
        for line in text.lines().take(731) {
            store
                .append(vec![line.to_owned()])
                .expect("the store takes a line");
        }
        let (tree, unfollowed) = rebuilt(&store);
        let account = |(id, name): (&str, &str)| {
            Account::new(AccountFields {
                id: id.parse().expect("an id"),
                name: name.parse().expect("a name"),
                provider: "provider".parse().expect("a name"),
                kind: AccountKind::Subscription,
                fingerprint: None,
                tags: Vec::new(),
            })
            .expect("an account")
        };
        let listed = ACCOUNTS.into_iter().zip(["first", "second", "third"]);
        let world = World {
            accounts: listed.map(account).collect(),
            ..World::default()
        };
        let at = time("2030-01-07T08:00:00.000Z");
        let views = || views(&tree, &unfollowed, &world, None, at);
        let decided = every_placement(&views()).remove(0);
        let last = LastPlacement {
            event: decided.event,
            at: decided.at,
            session: decided.session,
            decided: decided.decided,
        };
        let shown = |made: &dyn Made| -> Vec<(u32, Option<AccountState>, Option<LastPlacement>)> {
            let all = accounts(&Projected { made, ..views() }, &[], &[]);
            all.into_iter()
                .map(|view| (view.live_sessions, view.state, view.last))
                .collect()
        };
        let skipped = Some(AccountState::Skipped { until: Some(at) });
        let says = Says { last: last.clone() };
        assert_eq!(
            shown(&says),
            [
                (2, Some(AccountState::InUse {}), Some(last)),
                (0, None, None),
                (0, skipped, None)
            ]
        );
        assert_eq!(
            shown(&Unmade),
            [(2, None, None), (0, None, None), (0, None, None)]
        );
        for view in accounts(&views(), &[], &[]) {
            let written = serde_json::to_value(view).expect("a view writes as JSON");
            assert!(
                written.get("state").is_none() && written.get("last").is_none(),
                "an answer leaves out what the server does not say: {written}"
            );
        }
    }

    /// The day of the answer is its day in the zone in which the projection of cost counts its
    /// days: half past eleven at night in `UTC` is the next day in a zone an hour ahead of it.
    #[test]
    fn today_is_the_day_of_the_answer_in_the_zone_of_cost() {
        let tree = Tree::default();
        let world = World::default();
        let at = time("2030-01-07T23:30:00.000Z");
        let utc = Unfollowed::default();
        let ahead = Unfollowed {
            cost: Cost::new(
                utc.cost.prices().clone(),
                Zone::named("Europe/Vienna").expect("a zone"),
            ),
            ..Unfollowed::default()
        };
        let today = |unfollowed: &Unfollowed| {
            views(&tree, unfollowed, &world, None, at)
                .today()
                .as_str()
                .to_owned()
        };
        assert_eq!(
            (today(&utc), today(&ahead)),
            ("2030-01-07".to_owned(), "2030-01-08".to_owned())
        );
    }

    /// A log of 150 runs: the golden log `permission` of the kit 150 times over, the ids of its
    /// runs, agents and sessions in each copy its own.
    fn hundred_and_fifty() -> (Tree, Unfollowed) {
        use hive_store::contract::{MemoryStore, Writer as _};

        let log = hive_testkit::golden::logs()
            .join("permission")
            .join(hive_testkit::golden::format::EVENTS);
        let text = std::fs::read_to_string(log).expect("the golden log reads");
        let mut store = MemoryStore::new(crate::server::read::fixture::store_id());
        for copy in 0..150_u32 {
            let ids = format!("01b8fb63-{:04x}-", 0x6000 + copy);
            for line in text.lines() {
                store
                    .append(vec![line.replace("01b8fb63-5000-", &ids)])
                    .expect("the store takes a line");
            }
        }
        rebuilt(&store)
    }

    /// The tree and the projections of a store in memory, rebuilt from its log.
    fn rebuilt(store: &hive_store::contract::MemoryStore) -> (Tree, Unfollowed) {
        use hive_store::contract::{Projection, Store as _, rebuild};

        let reader = store.reader();
        let rebuilt = |projection: &mut dyn Projection| {
            rebuild(projection, &reader).expect("the store in memory reads");
        };
        let (mut tree, mut unfollowed) = (Tree::default(), Unfollowed::default());
        rebuilt(&mut tree);
        rebuilt(&mut unfollowed.activity);
        rebuilt(&mut unfollowed.decisions);
        rebuilt(&mut unfollowed.cost);
        rebuilt(&mut unfollowed.time);
        rebuilt(&mut unfollowed.limits);
        rebuilt(&mut unfollowed.tasks);
        (tree, unfollowed)
    }

    /// The golden logs `permission`, `nightly-import` and `cache` of the kit in one store,
    /// whose lines of cost lie on three days, one a log.
    fn three_days() -> (Tree, Unfollowed) {
        use hive_store::contract::{MemoryStore, Writer as _};

        let mut store = MemoryStore::new(crate::server::read::fixture::store_id());
        for name in ["permission", "nightly-import", "cache"] {
            let log = hive_testkit::golden::logs()
                .join(name)
                .join(hive_testkit::golden::format::EVENTS);
            let text = std::fs::read_to_string(log).expect("the golden log reads");
            for line in text.lines() {
                store
                    .append(vec![line.to_owned()])
                    .expect("the store takes a line");
            }
        }
        rebuilt(&store)
    }

    /// The views built on this thread while `read` runs.
    fn counted<T>(read: impl FnOnce() -> T) -> (T, usize) {
        BUILT.with(|built| built.set(0));
        let read = read();
        (read, BUILT.with(core::cell::Cell::get))
    }

    /// A page of 100 runs, agents or sessions of a log that holds more builds the views of its
    /// items and no other, and so does each page after it and one run, agent or session by its
    /// id, where the log holds 150 runs and more than 100 agents and sessions.
    #[test]
    fn a_page_of_a_hundred_builds_at_most_a_hundred_views() {
        let (tree, unfollowed) = hundred_and_fifty();
        let world = World::default();
        let at = time("2030-01-08T08:00:00.000Z");
        let state = views(&tree, &unfollowed, &world, None, at);
        let (every, built) = counted(|| every_run(&state).len());
        assert_eq!((every, built), (150, 150), "every view of the runs");
        let (every, built) = counted(|| every_session(&state).len());
        assert!(
            every > 100 && built == every,
            "every view of the sessions: {every}"
        );
        let (every, built) = counted(|| every_agent(&state).len());
        assert!(
            every > 100 && built == every,
            "every view of the agents: {every}"
        );
        let keep = Keep::default();
        let (page, built) = counted(|| Views::runs(&state, &keep, None, 100).expect("a page"));
        assert_eq!((page.0.len(), page.1, built), (100, true, 100), "the runs");
        let last = page.0.last().map(crate::server::lists::run_place);
        let (rest, built) = counted(|| Views::runs(&state, &keep, last, 100).expect("a page"));
        assert_eq!(
            (rest.0.len(), rest.1, built),
            (50, false, 50),
            "the runs after"
        );
        let (page, built) = counted(|| Views::agents(&state, &keep, None, 100).expect("a page"));
        assert_eq!(
            (page.0.len(), page.1, built),
            (100, true, 100),
            "the agents"
        );
        let (page, built) = counted(|| Views::sessions(&state, &keep, None, 100).expect("a page"));
        assert_eq!(
            (page.0.len(), page.1, built),
            (100, true, 100),
            "the sessions"
        );
        let first = &page.0[0];
        let (run, agent, session) = (first.run, first.session.agent, first.session.id);
        let shown = Keep {
            states: Some([first.state].into()),
            ..Keep::default()
        };
        let (page, built) = counted(|| Views::sessions(&state, &shown, None, 7).expect("a page"));
        assert_eq!((page.0.len(), built), (7, 7), "the sessions in a state");
        let (_, built) = counted(|| Views::run(&state, run).expect("a run"));
        assert_eq!(built, 1, "one run");
        let (_, built) = counted(|| Views::agent(&state, agent).expect("an agent"));
        assert_eq!(built, 1, "one agent");
        let (_, built) = counted(|| Views::session(&state, session).expect("a session"));
        assert_eq!(built, 1, "one session");
    }

    /// Through each list route, a page of 100 builds the views of its items and no other, and the
    /// walk from its first page to its last gives every item once, as every view gives it; one
    /// run, agent or session by its id builds one view.
    #[test]
    fn each_list_route_builds_the_views_of_its_page_alone() {
        use crate::contract::cursor::Cursor;
        use crate::contract::routes::ROUTES;
        use crate::server::{InstallationFacts, State, served};
        use hive_store::contract::{MemoryStore, Store as _};

        let (tree, unfollowed) = hundred_and_fifty();
        let world = World::default();
        let at = time("2030-01-08T08:00:00.000Z");
        let projected = views(&tree, &unfollowed, &world, None, at);
        let store = MemoryStore::new(crate::server::read::fixture::store_id());
        let reader = store.reader();
        let installation = InstallationFacts {
            node: id(1),
            person: id(2),
            zone: "UTC".to_owned(),
        };
        let cursor = Cursor::of("test", "1").expect("a cursor");
        let state = State {
            installation: &installation,
            views: &projected,
            reader: &reader,
            store: crate::server::read::fixture::store_id(),
            cursor: &cursor,
            at,
        };
        let route = |id: &str| {
            ROUTES
                .iter()
                .find(|route| route.id == id)
                .unwrap_or_else(|| panic!("the route {id}"))
        };
        let every = |items: serde_json::Value| items.as_array().cloned().expect("a list");
        let lists = [
            ("runs.list", every(serde_json::json!(every_run(&projected)))),
            (
                "agents.list",
                every(serde_json::json!(every_agent(&projected))),
            ),
            (
                "sessions.list",
                every(serde_json::json!(every_session(&projected))),
            ),
        ];
        for (id, all) in lists {
            assert!(all.len() > 100, "{id} holds more than a page");
            let (mut walked, mut next) = (Vec::new(), None::<String>);
            loop {
                let query = next.map_or_else(
                    || "limit=100".to_owned(),
                    |next| format!("limit=100&next={next}"),
                );
                BUILT.with(|built| built.set(0));
                let answer = served(route(id), &[], None, &query, b"", &state).expect("a page");
                let built = BUILT.with(core::cell::Cell::get);
                let page: serde_json::Value = serde_json::from_slice(&answer.body).expect("a page");
                let items = page["items"].as_array().expect("the items of a page");
                assert_eq!(
                    built,
                    items.len(),
                    "{id} {query} built the views of its page alone"
                );
                walked.extend(items.iter().cloned());
                next = page["next"].as_str().map(ToOwned::to_owned);
                if next.is_none() {
                    break;
                }
            }
            assert_eq!(
                walked, all,
                "{id} walked gives every item once, as every view gives it"
            );
        }
        let session = &every_session(&projected)[0];
        let items = [
            ("runs.get", "run", session.run.to_string()),
            ("agents.get", "agent", session.session.agent.to_string()),
            ("sessions.get", "session", session.session.id.to_string()),
        ];
        for (id, name, value) in &items {
            BUILT.with(|built| built.set(0));
            let answer =
                served(route(id), &[(name, value)], None, "", b"", &state).expect("an item");
            assert_eq!(answer.status, 200, "{id}");
            assert_eq!(BUILT.with(core::cell::Cell::get), 1, "{id} built one view");
        }
    }

    /// The lines of cost of a window of days are those of every line that fall in it, and a line
    /// of another day is not mapped into the answer.
    #[test]
    fn the_lines_of_cost_of_a_window_map_the_lines_of_its_days_alone() {
        let (tree, unfollowed) = hundred_and_fifty();
        let world = World::default();
        let at = time("2030-01-08T08:00:00.000Z");
        let state = views(&tree, &unfollowed, &world, None, at);
        let every = cost_lines(&state);
        let days: BTreeSet<String> = every
            .iter()
            .map(|line| line.day.as_str().to_owned())
            .collect();
        assert!(!every.is_empty(), "the log costs");
        let day = |text: &str| -> Day { text.parse().expect("a day") };
        for asked in days
            .iter()
            .map(String::as_str)
            .chain(["2000-01-01", "2100-01-01"])
        {
            let (from, to) = (day(asked), day(asked));
            MAPPED.with(|mapped| mapped.set(0));
            let within = cost_lines_within(&state, Some(&from), Some(&to));
            let mapped = MAPPED.with(core::cell::Cell::get);
            let expected: Vec<CostLine> = every
                .iter()
                .filter(|line| line.day.as_str() == asked)
                .cloned()
                .collect();
            assert_eq!(within, expected, "the lines of {asked}");
            assert_eq!(mapped, expected.len(), "the lines mapped for {asked}");
        }
        MAPPED.with(|mapped| mapped.set(0));
        assert_eq!(cost_lines_within(&state, None, None), every, "no window");
        assert_eq!(MAPPED.with(core::cell::Cell::get), every.len());
    }

    /// What `state` says of each run and each agent read by its id is what a reading of everything
    /// in memory says of it: the run, its tree and the agent.
    fn one_as_in_the_whole(state: &Projected<'_>, log: &str) {
        let whole = Reading::of(state);
        for record in state.tree.runs() {
            assert_eq!(
                run(state, record.id),
                Some(run_view(state, &whole, record)),
                "the run {} of {log}",
                record.id
            );
            assert_eq!(
                run_tree(state, record.id),
                run_tree_with(state, &whole, record.id),
                "the tree of the run {} of {log}",
                record.id
            );
            for node in state.tree.agents(record.id) {
                assert_eq!(
                    agent(state, node.agent.id),
                    Some(agent_view(state, &whole, record, node)),
                    "the agent {} of {log}",
                    node.agent.id
                );
            }
        }
    }

    /// One run, its tree and one agent read the group of the run alone and say what a reading of
    /// everything in memory says of them, over each golden log of the kit and over all of them in
    /// one store.
    #[test]
    fn one_run_and_one_agent_are_as_a_reading_of_everything_has_them() {
        use hive_store::contract::{MemoryStore, Writer as _};

        let logs = crate::export::spans::sample::golden_logs();
        let world = World::default();
        let at = time("2030-01-08T08:00:00.000Z");
        let mut all = MemoryStore::new(crate::server::read::fixture::store_id());
        for (name, texts) in &logs {
            let mut store = MemoryStore::new(crate::server::read::fixture::store_id());
            for text in texts {
                store
                    .append(vec![text.clone()])
                    .expect("the store takes a line");
                all.append(vec![text.clone()])
                    .expect("the store takes a line");
            }
            let (tree, unfollowed) = rebuilt(&store);
            one_as_in_the_whole(&views(&tree, &unfollowed, &world, None, at), name);
        }
        let (tree, unfollowed) = rebuilt(&all);
        one_as_in_the_whole(&views(&tree, &unfollowed, &world, None, at), "all of them");
    }

    /// The runs of a lead and of a worker, with the agent of each.
    struct Pair {
        lead: (RunId, AgentId),
        worker: (RunId, AgentId),
    }

    /// Adds to `store` a run whose lead works in a session of its own, and a run whose worker the lead
    /// started in that session, with one request of each. Its ids are those of the pair `number`.
    fn a_lead_and_its_worker(store: &mut hive_store::contract::MemoryStore, number: u32) -> Pair {
        use hive_core::id::{PersonId, TurnId, WorkspaceId};
        use hive_store::contract::Writer as _;
        use serde_json::{Value, json};

        let base = number * 0x100;
        let session = id::<SessionId>(base + 1);
        let pair = Pair {
            lead: (id(base + 2), id(base + 3)),
            worker: (id(base + 4), id(base + 5)),
        };
        let ((lead_run, lead), (worker_run, worker)) = (pair.lead, pair.worker);
        let starts = |name: &str| {
            json!({
                "project": id::<ProjectId>(0xf01), "name": name, "trigger": "person", "parent": null,
                "step": null, "loop": null, "shape": null, "ticket": null,
                "owner": id::<PersonId>(0xf02),
            })
        };
        let agent_starts = |name: &str, hosting: &str, parent: Option<AgentId>, worker: Value| {
            json!({
                "parent": parent, "step": null, "template": null, "name": name, "role": null,
                "hosting": hosting, "brief": null, "worker": worker,
            })
        };
        let session_starts = json!({
            "harness": "hive-fake", "workspace": id::<WorkspaceId>(0xf03),
            "harness_id": format!("s-{number}"),
        });
        let request = |harness_id: &str| {
            json!({
                "harness_id": harness_id, "model": "fake-model",
                "tokens": {"input": 10, "output": 1, "cache_read": 0, "cache_write": []},
                "billing": {"conditions": [], "uses": []},
            })
        };
        let hosted = json!({"session": session, "harness_id": "w"});
        let lines = [
            ("run.started", lead_run, None, None, starts("lead")),
            (
                "agent.started",
                lead_run,
                Some(lead),
                None,
                agent_starts("lead", "own_session", None, Value::Null),
            ),
            (
                "session.started",
                lead_run,
                Some(lead),
                Some(session),
                session_starts,
            ),
            ("run.started", worker_run, None, None, starts("worker")),
            (
                "agent.started",
                worker_run,
                Some(worker),
                None,
                agent_starts("worker", "in_session", Some(lead), hosted),
            ),
            (
                "model_request.completed",
                lead_run,
                Some(lead),
                Some(session),
                request("r1"),
            ),
            (
                "model_request.completed",
                worker_run,
                Some(worker),
                Some(session),
                request("r2"),
            ),
        ];
        for (second, (kind, run, agent, session, data)) in (0_u32..).zip(lines) {
            let is_request = kind == "model_request.completed";
            let is_run = kind == "run.started";
            let person = json!({"kind": "person", "person": id::<PersonId>(0xf02)});
            let text = json!({
                "id": id::<EventId>(base + 0x10 + second),
                "at": format!("2030-01-07T08:00:{second:02}.000Z"),
                "node": id::<NodeId>(0xf04),
                "source": if session.is_some() { "hook" } else { "hive" },
                "run": run, "agent": agent, "session": session,
                "turn": is_request.then(|| id::<TurnId>(0xf05)),
                "actor": is_run.then_some(person),
                "kind": kind, "version": 1, "data": data,
            });
            store
                .append(vec![text.to_string()])
                .expect("the store takes a line");
        }
        pair
    }

    /// Over a log of some groups, one run, its tree and one agent read the lines of cost of their own
    /// group and of no other, where a page of the runs reads those of all.
    #[test]
    fn one_run_and_one_agent_read_the_lines_of_their_group_alone() {
        use hive_store::contract::MemoryStore;

        let mut store = MemoryStore::new(crate::server::read::fixture::store_id());
        let pairs: Vec<Pair> = (1..=5)
            .map(|number| a_lead_and_its_worker(&mut store, number))
            .collect();
        let (tree, unfollowed) = rebuilt(&store);
        let world = World::default();
        let at = time("2030-01-08T08:00:00.000Z");
        let state = views(&tree, &unfollowed, &world, None, at);
        let read = |ask: &dyn Fn()| {
            READ.with(|read| read.set(0));
            ask();
            READ.with(core::cell::Cell::get)
        };
        assert_eq!(read(&|| drop(every_run(&state))), 10, "every run");
        for (one, node) in [pairs[2].lead, pairs[2].worker] {
            assert_eq!(read(&|| drop(run(&state, one))), 2, "one run");
            assert_eq!(read(&|| drop(run_tree(&state, one))), 2, "its tree");
            assert_eq!(read(&|| drop(agent(&state, node))), 2, "an agent of it");
        }
    }

    /// A worker in a run of its own that works in the session of the agent that started it: what its
    /// requests cost counts in its run, though the session stands under an agent of the other run.
    /// The answers about either run hold it as a reading of everything in memory does.
    #[test]
    fn the_cost_of_a_worker_in_the_session_of_another_run_counts_in_its_own() {
        use hive_store::contract::MemoryStore;

        let mut store = MemoryStore::new(crate::server::read::fixture::store_id());
        let pair = a_lead_and_its_worker(&mut store, 1);
        let (tree, unfollowed) = rebuilt(&store);
        let world = World::default();
        let at = time("2030-01-08T08:00:00.000Z");
        let state = views(&tree, &unfollowed, &world, None, at);
        let requests = |of: RunId| run(&state, of).expect("the run").requests.get();
        assert_eq!((requests(pair.lead.0), requests(pair.worker.0)), (1, 1));
        one_as_in_the_whole(&state, "a worker in the session of another run");
    }

    /// Over a log whose lines of cost lie on three days, each window of those days, open at
    /// either end or at both, holds the lines of every day from its first to its last, and maps
    /// those alone; a window whose first day is after its last holds none.
    #[test]
    fn a_window_of_several_days_holds_the_lines_of_each_of_its_days() {
        let (tree, unfollowed) = three_days();
        let world = World::default();
        let at = time("2030-01-10T08:00:00.000Z");
        let state = views(&tree, &unfollowed, &world, None, at);
        let every = cost_lines(&state);
        let days: BTreeSet<String> = every
            .iter()
            .map(|line| line.day.as_str().to_owned())
            .collect();
        assert_eq!(
            days.iter().map(String::as_str).collect::<Vec<_>>(),
            ["2030-01-07", "2030-01-08", "2030-01-09"],
            "the days of the lines of cost"
        );
        let day = |text: &str| -> Day { text.parse().expect("a day") };
        let ends: Vec<Option<Day>> = core::iter::once(None)
            .chain(days.iter().map(|text| Some(day(text))))
            .collect();
        let mut empty = 0_usize;
        for from in &ends {
            for to in &ends {
                MAPPED.with(|mapped| mapped.set(0));
                let within = cost_lines_within(&state, from.as_ref(), to.as_ref());
                let mapped = MAPPED.with(core::cell::Cell::get);
                let expected: Vec<CostLine> = every
                    .iter()
                    .filter(|line| {
                        from.as_ref()
                            .is_none_or(|from| line.day.as_str() >= from.as_str())
                            && to
                                .as_ref()
                                .is_none_or(|to| line.day.as_str() <= to.as_str())
                    })
                    .cloned()
                    .collect();
                assert_eq!(within, expected, "the lines from {from:?} to {to:?}");
                assert_eq!(
                    mapped,
                    expected.len(),
                    "the lines mapped from {from:?} to {to:?}"
                );
                empty += usize::from(expected.is_empty());
            }
        }
        assert_eq!(
            empty, 3,
            "a window whose first day is after its last holds none"
        );
    }
}
