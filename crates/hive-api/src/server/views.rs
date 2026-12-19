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

use std::collections::{BTreeMap, BTreeSet};

use hive_core::cost::{CacheWrite, Count, MAX_EXACT, Money, TokenCountFields, TokenCounts};
use hive_core::event::EventId;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::{Agent, AgentFields, Project, Run, Session, current_session};
use hive_core::time::{Duration, Timestamp};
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

use super::read::Projected;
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
struct Reading<'a> {
    spine: Spine<'a>,
    lines: Vec<Line>,
    runs: BTreeMap<RunId, Amounts>,
    agents: BTreeMap<AgentId, Amounts>,
}

impl<'a> Reading<'a> {
    fn of(state: &Projected<'a>) -> Self {
        let spine = Spine::of(state.tree);
        let lines = state.cost.lines(&spine, &state.world.accounts).lines;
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
}

/// The runs, newest first.
pub fn runs(state: &Projected<'_>) -> Vec<RunView> {
    let reading = Reading::of(state);
    state
        .tree
        .runs()
        .into_iter()
        .map(|run| run_view(state, &reading, run))
        .collect()
}

/// One run, or `None` where the log holds no start of it.
pub fn run(state: &Projected<'_>, run: RunId) -> Option<RunView> {
    let record = state.tree.run(run)?;
    Some(run_view(state, &Reading::of(state), record))
}

/// The tree of one run, or `None` where the log holds no start of it: its agents in the order of
/// the tree, and their sessions by agent in that order and then by generation.
pub fn run_tree(state: &Projected<'_>, run: RunId) -> Option<RunTree> {
    let record = state.tree.run(run)?;
    let reading = Reading::of(state);
    let nodes = state.tree.agents(run);
    let sessions = nodes
        .iter()
        .flat_map(|node| state.tree.sessions(node.agent.id))
        .map(|session| session_view(state, record, session))
        .collect();
    Some(RunTree {
        run: run_view(state, &reading, record),
        agents: nodes
            .iter()
            .map(|node| agent_view(state, &reading, record, node))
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

/// The agents of every run, by their starts: the earliest first, an agent without a start last,
/// then by id.
pub fn agents(state: &Projected<'_>) -> Vec<AgentView> {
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
    let spine = Spine::of(state.tree);
    let tools: Vec<ToolUse> = state
        .time
        .uses(&spine, agent, state.at)
        .into_iter()
        .map(tool_use)
        .collect();
    (!tools.is_empty()).then_some(Uses { tools })
}

/// The sessions of every run, newest first: by their starts, then by id, both descending.
pub fn sessions(state: &Projected<'_>) -> Vec<SessionView> {
    let mut sessions: Vec<SessionView> = records(state)
        .into_iter()
        .map(|(run, session)| session_view(state, run, session))
        .collect();
    sessions.sort_by_key(|view| core::cmp::Reverse((view.session.started_at, view.session.id)));
    sessions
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
pub fn placements(state: &Projected<'_>) -> Vec<PlacementView> {
    let records: BTreeMap<SessionId, &Session> = records(state)
        .into_iter()
        .map(|(_, session)| (session.id, session))
        .collect();
    let mut views: Vec<PlacementView> = state
        .decisions
        .newest_first()
        .into_iter()
        .filter_map(|decision| {
            let agent = decision.agent?;
            let run = state.tree.run(state.tree.agent(agent)?.agent.run)?;
            Some(PlacementView {
                event: EventId::try_from(decision.id.to_string()).ok()?,
                at: decision.at,
                session: decision.session,
                agent,
                run: run.id,
                project: run.project,
                decided: decision.decided.clone(),
                runs_with: records
                    .get(&decision.session)
                    .map(|session| session.placement.clone()),
            })
        })
        .collect();
    views.sort_by_key(|view| core::cmp::Reverse((view.at, view.event)));
    views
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
/// reading of the test kit leaves them out (`hive_testkit::mock_api::tasks`).
pub fn tasks(state: &Projected<'_>) -> Vec<TaskView> {
    state
        .tasks
        .tasks(&Narrowed::default())
        .into_iter()
        .filter_map(|task| {
            let record = task.record?;
            state.tree.run(record.run)?;
            Some(TaskView {
                task: record,
                session: task.session,
                created_at: task.created_at,
                changed_at: task.changed_at,
            })
        })
        .collect()
}

/// The accounts of the person's list, in the person's order, then the accounts that a reading or
/// a placement names by a fingerprint that no account of the list carries, by fingerprint. Each
/// with the newest reading of each of its windows, its sessions that have not ended, and what it
/// spent today: the lines of today under it.
pub fn accounts(state: &Projected<'_>) -> Vec<AccountView> {
    let reading = Reading::of(state);
    let accounts = &state.world.accounts;
    let mapped = Known {
        accounts,
        profiles: &state.world.profiles,
    };
    let records = records(state);
    let today = state.cost.zone().day(state.at);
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
    of_list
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
            }
        })
        .collect()
}

/// The nodes that the home knows and those that a session runs on: the home first, then by name,
/// a node without a name last, then by id. A node is online for the time of the world after its
/// last report, and the node of the daemon that answers for as long as it answers. Each with its
/// sessions that have not ended and the harnesses of its sessions, by name.
pub fn nodes(state: &Projected<'_>) -> Vec<NodeView> {
    let records = records(state);
    let home = state.world.nodes.first().map(|(node, _)| *node);
    let mut nodes: BTreeMap<NodeId, Option<String>> = state
        .world
        .nodes
        .iter()
        .map(|(node, name)| (*node, name.clone()))
        .collect();
    for (_, session) in &records {
        nodes.entry(session.placement.node()).or_insert(None);
    }
    let mut views: Vec<NodeView> = nodes
        .into_iter()
        .map(|(node, name)| {
            let seen_at = state.activity.last_report(node);
            let reports = seen_at.is_some_and(|seen| {
                seen.checked_add(state.world.online_after)
                    .is_none_or(|until| until >= state.at)
            });
            let on_node: Vec<&Session> = records
                .iter()
                .map(|(_, session)| *session)
                .filter(|session| session.placement.node() == node)
                .collect();
            let harnesses: BTreeMap<&str, &HarnessName> = on_node
                .iter()
                .map(|session| {
                    let harness = session.placement.harness();
                    (harness.as_str(), harness)
                })
                .collect();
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
                live_sessions: u32::try_from(
                    on_node
                        .iter()
                        .filter(|session| session.end.is_none())
                        .count(),
                )
                .unwrap_or(u32::MAX),
                narrowed_sessions: None,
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

fn between(from: Timestamp, to: Timestamp) -> Duration {
    to.since(from).unwrap_or(Duration::ZERO)
}

fn run_view(state: &Projected<'_>, reading: &Reading<'_>, run: &Run) -> RunView {
    let nodes = state.tree.agents(run.id);
    let needs_you = nodes
        .iter()
        .flat_map(|node| state.tree.sessions(node.agent.id))
        .filter(|session| {
            let (shown, _, idle_for) = session_state(state, session);
            shown == SessionState::Waiting
                || (shown == SessionState::Idle && idle_for == Some(IdleFor::Person))
        })
        .count();
    // A run that Hive opened around a session started by hand says when it went quiet and when it
    // closes, by the one rule of the tree that the ingest closes it by, which also says which runs
    // are not quiet, a stopped one among them.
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

fn agent_view(
    state: &Projected<'_>,
    reading: &Reading<'_>,
    run: &Run,
    node: &AgentNode,
) -> AgentView {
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
fn session_view(state: &Projected<'_>, run: &Run, session: &Session) -> SessionView {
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
    }
}

/// The account that a placement names, of either kind.
fn account_of(placement: &Placement) -> Option<&AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.as_ref()
        }
    }
}

/// A line of the projection of cost as the API's line: the model as the harness reported it, and
/// the day as its text.
fn cost_line(line: &Line) -> CostLine {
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
fn count(number: u64) -> Count {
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
        waiting: split.waiting,
    }
}

/// The time of an agent whose run has not started: none.
fn no_time() -> AgentTime {
    AgentTime {
        total: Duration::ZERO,
        model: Duration::ZERO,
        tools: Duration::ZERO,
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
    use hive_store::projections::cost::Cost;
    use hive_store::projections::cost::day::Zone;
    use hive_store::projections::tree::Tree;

    use super::*;
    use crate::server::read::fixture::id;
    use crate::server::read::{Unfollowed, Unmade, Views, World};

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
            views(&tree, &unfollowed, &world, here, at)
                .nodes()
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
        let order: Vec<(NodeId, Option<String>)> = views(&tree, &unfollowed, &world, None, at)
            .nodes()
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
        let order: Vec<(String, Option<u32>)> = views(&tree, &unfollowed, &world, None, at)
            .accounts()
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
}
