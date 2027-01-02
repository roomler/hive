//! The answer rows of the groups that fold out of the daemon's memory, and the reads that join
//! them to what memory holds.
//!
//! A group of runs that ended past the hold folds: its answers stand as rows of the store
//! (`hive_store::log::fold`), written by the view code that answers from memory ([`of_group`]), and
//! its state leaves the projections. The content of a row is this crate's: each family holds one
//! kind of answer as the API gives it, under the key and at the place in the order of its list
//! that the list reads, with the columns that its filters read.
//!
//! - **A page** reads the records that memory holds and the rows of the family, each after the
//!   place of the page and kept by its filters, and joins them in the one order of the list
//!   ([`merged`]). It builds the views of its page alone.
//! - **Memory wins.** A row of a run, an agent, a session, a decision or a line whose run, agent
//!   or session memory holds is left out: a group brought back stands in memory while its rows
//!   stay, and no read sees it twice. A row of the list of the router is left out where the tree
//!   holds its session, or where the list that the daemon makes from its ledger gives it
//!   ([`super::read::Made`]): a ledger that does not forget a folded group shows its sessions
//!   once.
//! - **A part that reads the world is finished at the read**: the path of the project of a run,
//!   the account of a line as the accounts of the world list it, the window of a session's context
//!   and its share from the windows of the present settings, of which the row keeps what the log
//!   says ([`Window`]), and the workspace that shows the place of a placement, which a later start
//!   or record moves ([`in_place`]).
//! - **The log is the fallback** of one run, agent or session that neither memory nor the rows of
//!   the mark of the answers hold, where the keys find its group folded under another mark: the
//!   group is made again from its events, read by run and by session through the indexes
//!   `events_of_run` and `events_of_session`, and the view is built from that alone.
//!
//! - **A filter that no folded group can meet reads no rows**: the runs and the sessions that have
//!   not ended, the sessions that need the person, and the sessions, agents and placements of a
//!   run that memory holds whole. The lines of cost stop at the end of the window asked for.
//!
//! The list of the router is read in the same way as the sessions: the fold writes the item of
//! each session of the group as the daemon makes it from the ledger of shadow mode and the
//! projection of cost ([`ROUTER`]), and a page joins the list that the daemon makes, which holds
//! the sessions that its ledger holds, and the rows of that family. A page reads the rows after its
//! place until it holds one more than it gives, and never the whole family, so that the memory of a
//! request does not grow with the folded sessions.
//!
//! **An empty run** (`RunsQuery::empty`) has its rows of the run, its agent and its sessions in
//! families of their own ([`EMPTY_RUNS`], [`EMPTY_AGENTS`], [`EMPTY_SESSIONS`]), so that a list that
//! leaves them out reads none of them, however many stand between two runs that it shows, and
//! counts them by the index alone: such a row holds no data, and its answer is read from the tree
//! of its run, which is a row of the same group.
//!
//! The lists of the accounts and of the nodes read no session row: they read what the folded
//! groups name of the world ([`Named`]), which the hub keeps, so that neither their time nor the
//! memory of a request grows with the folded sessions.

use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::account::Share;
use hive_core::cost::Count;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::{Run, Session};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, ReadError, Scope, StoreError, Stored};
use hive_store::log::fold::{self, FoldedRead, Group, Key, Mark, Narrow, Parted, Row};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::lines::listed;
use hive_store::projections::limits::Limits;
use hive_store::projections::time::Time;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
use hive_store::projections::tree::{AgentNode, Tree};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::lists::{
    Order, Place, agent_place, placement_place, router_place, run_place, session_place, up_to,
};
use super::read::{Keep, Projected, Rows, Sifted};
use super::views::{self, Reading, Seen};
use crate::contract::cost::CostLine;
use crate::contract::error::{ErrorCode, Problem};
use crate::contract::query::Day;
use crate::contract::router::RouterSessionView;
use crate::contract::views::{
    AccountView, AgentView, NodeView, PlacementView, RunTree, RunView, SessionState, SessionView,
    Uses,
};

/// The family of the view of a run of the list of the runs, keyed by its id.
pub const RUNS: &str = "run";
/// The family of the tree of a run, keyed by each run of the group that the tree gives, an
/// absorbed run among them, whose row holds the tree of the run that absorbed it.
pub const TREES: &str = "tree";
/// The family of the view of an agent of the list of the agents, keyed by its id.
pub const AGENTS: &str = "agent";
/// The family of what an agent used, keyed by its id, where it used anything.
pub const USES: &str = "uses";
/// The family of a session of the list of the sessions ([`SessionRow`]), keyed by its id.
pub const SESSIONS: &str = "session";
/// The family of an empty run of the list of the runs, in place of [`RUNS`]: a row without data,
/// whose answer is in the tree of the run ([`TREES`]).
pub const EMPTY_RUNS: &str = "empty_run";
/// The family of the agent of an empty run, in place of [`AGENTS`], without data as [`EMPTY_RUNS`].
pub const EMPTY_AGENTS: &str = "empty_agent";
/// The family of a session of an empty run, in place of [`SESSIONS`], without data as
/// [`EMPTY_RUNS`].
pub const EMPTY_SESSIONS: &str = "empty_session";
/// The family of a placement of the list of the placements, keyed by the id of its event.
pub const PLACEMENTS: &str = "placement";
/// The family of a line of cost, keyed by its session and its number among the lines of that
/// session.
pub const COSTS: &str = "cost";
/// The family of an item of the list of the router, keyed by the id of its session, at the place of
/// the list (`lists::router_place`), with its project, its run, its agent and its session. It holds
/// the item as the daemon made it when the row was written (`Made::router_session`).
pub const ROUTER: &str = "router";

/// The format of the rows that this build writes and reads, which the mark of the rows holds, so
/// that rows of another format are never read as these. It is raised as well where a rule of another
/// crate gives another answer that a row holds, as `Tree::goes_on_in_hive` of `hive-store`.
pub const FORMAT: u32 = 6;

/// How many rows a scan reads at a time.
const SCAN: usize = 1000;

/// The rows that a count of the empty runs reads first ([`left_out`]). It counts those between the
/// first and the last item of a page, which are mostly few, and a row takes about 4 µs to read: with
/// a first read of [`SCAN`] rows a list that left out 15 took 8.3 ms, and with this one 4.8.
const COUNTED_FIRST: usize = 128;

/// The most rows that a count of the empty runs reads at a time, which hold no data. Its reads grow to
/// it from [`COUNTED_FIRST`], each eight times the one before, so that a count of many takes few reads.
const COUNTED: usize = 64 * SCAN;

/// A session as its row holds it: its view, the accounts that its placements name, which the list
/// of the accounts reads, and what the window of its context is read from, which the read finishes
/// with the windows of the present settings ([`Window`]).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct SessionRow {
    /// The view.
    pub view: SessionView,
    /// The accounts that its placements name, as they name them.
    pub named: Vec<AccountRef>,
    /// What the window of its context is read from, `None` where nothing names one.
    pub window: Option<Window>,
}

/// What the window of a session's context is read from, as the log holds it: the window that the
/// log states, or the model whose window the settings give. The window and the share of a folded
/// session are finished at the read, as memory finishes them, so that a change of the windows
/// after the fold is read as it would be from memory.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Window {
    /// The window that the log states.
    Stated(Count),
    /// The model whose window the windows of the settings give.
    Of(DialSetting),
}

/// The tree of a run as its row holds it: the tree, and what the window of the context of each of
/// its sessions is read from ([`Window`]).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TreeRow {
    /// The tree.
    pub tree: RunTree,
    /// What the window of each of its sessions is read from, where something names one.
    pub windows: BTreeMap<SessionId, Window>,
}

impl TreeRow {
    /// A session of the tree as the row of a session holds it, or `None` where the tree holds none
    /// of this id. It names the account of the placement that the session ran with, the one
    /// placement of a session of an empty run: only a resume, after which a run is not empty, or a
    /// launch sets another.
    fn session(&self, session: SessionId) -> Option<SessionRow> {
        let view = (self.tree.sessions.iter()).find(|view| view.session.id == session)?;
        let named = views::account_of(&view.session.placement);
        Some(SessionRow {
            view: view.clone(),
            named: named.cloned().into_iter().collect(),
            window: self.windows.get(&session).cloned(),
        })
    }
}

/// What the folded groups name of the world, which the lists of the accounts and of the nodes
/// read in place of the rows: the accounts that the placements of their sessions name, and the
/// node, the harness and the project of each of their sessions. The hub keeps it beside the rows,
/// adds to it in the job that folds a group ([`Named::add`]) and seeds it from the rows at its
/// start ([`Named::seed`]). It grows with the accounts and the nodes, never with the sessions.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Named {
    /// The accounts, by the text of each.
    accounts: BTreeMap<String, AccountRef>,
    /// The harnesses, by node, harness and project.
    seen: BTreeMap<(NodeId, String, ProjectId), HarnessName>,
}

impl Named {
    /// Adds what the session rows among `rows` name, as the fold writes the rows of a group.
    pub fn add(&mut self, rows: &[Row]) -> Result<(), StoreError> {
        for row in rows {
            if row.family == SESSIONS {
                self.name(read(row)?)?;
            } else if row.family == EMPTY_SESSIONS {
                let run = row.run.map(|run| run.to_string());
                let tree = (rows.iter())
                    .find(|tree| tree.family == TREES && Some(&tree.key) == run.as_ref());
                self.name(empty_session(row, tree)?)?;
            }
        }
        Ok(())
    }

    /// Adds what a session names.
    fn name(&mut self, held: SessionRow) -> Result<(), StoreError> {
        for account in held.named {
            let text = serde_json::to_string(&account).map_err(StoreError::new)?;
            self.accounts.insert(text, account);
        }
        let placement = &held.view.session.placement;
        let harness = placement.harness().clone();
        let key = (
            placement.node(),
            harness.as_str().to_owned(),
            held.view.project,
        );
        self.seen.insert(key, harness);
        Ok(())
    }

    /// What the session rows of a mark name, read a page at a time.
    pub fn seed(folds: &dyn FoldedRead, mark: &Mark) -> Result<Self, StoreError> {
        let mut named = Self::default();
        let size = NonZeroUsize::new(SCAN).unwrap_or(NonZeroUsize::MIN);
        for family in [SESSIONS, EMPTY_SESSIONS] {
            let mut from = None;
            loop {
                let order = fold::Order::OldestFirst;
                let rows = folds.page(mark, family, order, from, &Narrow::default(), size)?;
                if family == SESSIONS {
                    named.add(&rows)?;
                } else {
                    for row in &rows {
                        let tree = tree_of(folds, mark, row)?;
                        named.name(empty_session(row, tree.as_ref())?)?;
                    }
                }
                match rows.last() {
                    Some(last) if rows.len() == size.get() => from = Some(last.place),
                    _ => break,
                }
            }
        }
        Ok(named)
    }
}

/// What a row holds.
fn read<T: DeserializeOwned>(row: &Row) -> Result<T, StoreError> {
    serde_json::from_str(row.data.as_deref().unwrap_or_default()).map_err(StoreError::new)
}

/// The row of the tree of the run that a row names.
fn tree_of(folds: &dyn FoldedRead, mark: &Mark, row: &Row) -> Result<Option<Row>, StoreError> {
    match row.run {
        Some(run) => folds.row(mark, TREES, &run.to_string()),
        None => Ok(None),
    }
}

/// The session of a row of an empty run, from the row of the tree of its run.
fn empty_session(row: &Row, tree: Option<&Row>) -> Result<SessionRow, StoreError> {
    let tree: Option<TreeRow> = tree.map(read).transpose()?;
    (tree.zip(row.session))
        .and_then(|(tree, session)| tree.session(session))
        .ok_or_else(|| StoreError::new(format!("no tree holds the session {}", row.key)))
}

/// The rows of a group as the fold writes them, from the projections that hold it whole: the view
/// and the tree of each of its runs, the view and the uses of each of its agents, each of its
/// sessions, the placements of its sessions and their lines of cost, and the item of the list of
/// the router of each of its sessions, as the daemon makes it from what it holds beside the
/// projections (`Made::router_session`), which still hold the group. A run, an agent or a session
/// that no list shows has no row, since no answer gives it, and a session of which the list of the
/// router gives no item has no row of that family.
pub fn of_group(state: &Projected<'_>, group: &Group) -> Result<Vec<Row>, StoreError> {
    Making::of(state, core::slice::from_ref(group)).rows(group)
}

/// What the rows of the groups of one step of the fold read of memory, read once for all of them
/// and never once a group: the reading of cost, and the placements and the lines of cost of their
/// sessions, each in the order of its list ([`Making::rows`]). It reads the runs and the sessions
/// of those groups alone, and passes over every other decision by its session, so that what a step
/// reads grows with the groups that it folds and not with what memory holds: what it says of those
/// groups is what a reading of all memory says of them, since a group's events name no run, agent
/// or session of another group (`Tree::group`).
pub struct Making<'s, 'a> {
    state: &'s Projected<'a>,
    reading: Reading<'a>,
    placements: Vec<PlacementView>,
    lines: Vec<CostLine>,
}

impl<'s, 'a> Making<'s, 'a> {
    /// What the rows of `groups` read of `state`.
    pub fn of(state: &'s Projected<'a>, groups: &[Group]) -> Self {
        let sessions: BTreeSet<SessionId> = groups
            .iter()
            .flat_map(|group| group.sessions.iter().copied())
            .collect();
        // The runs of the groups, with the run of each of their agents and of the agent of each
        // of their sessions, as the tree shows each: a part of a durable agent, a group of its
        // own, has its agent and its sessions in the run of the rest that it is of.
        let tree = state.tree;
        let runs: BTreeSet<RunId> = (groups.iter())
            .flat_map(|group| {
                let agents =
                    (group.agents.iter()).filter_map(|agent| Some(tree.agent(*agent)?.agent.run));
                let sessions = (group.sessions.iter())
                    .filter_map(|session| Some(tree.run_and_agent(*session)?.0));
                group.runs.iter().copied().chain(agents).chain(sessions)
            })
            .filter_map(|run| Some(tree.run(run)?.id))
            .collect();
        let reading = Reading::of_runs(state, &runs, &sessions);
        let placements = views::placements_of(state, &sessions);
        let lines = views::cost_lines_of(&reading, |session| sessions.contains(&session));
        Self {
            state,
            reading,
            placements,
            lines,
        }
    }

    /// The rows of a group of those that it was made for ([`of_group`]).
    pub fn rows(&self, group: &Group) -> Result<Vec<Row>, StoreError> {
        let (state, reading) = (self.state, &self.reading);
        let mut rows = Vec::new();
        // The empty runs of the group, whose trees are rows of it.
        let mut empty: BTreeSet<RunId> = BTreeSet::new();
        for run in &group.runs {
            let Some(record) = state.tree.run(*run) else {
                continue;
            };
            let view = views::run_view(state, reading, record);
            let tree = views::run_tree_with(state, reading, *run).unwrap_or_else(|| {
                unreachable!("a run that the tree holds has a tree");
            });
            let mut row = keyed(
                TREES,
                run.to_string(),
                Some(record.started_at),
                run.as_bytes(),
            );
            row.project = Some(record.project);
            let windows = (tree.sessions.iter())
                .filter_map(|view| Some((view.session.id, window_of(state, view.session.id)?)))
                .collect();
            rows.push(with_data(row, &TreeRow { tree, windows })?);
            if record.id == *run {
                if views::empty_run(state, record) {
                    empty.insert(*run);
                }
                let family = sifted(&empty, *run, RUNS, EMPTY_RUNS);
                let mut row = row_of(family, run_place(&view), run.as_bytes());
                row.project = Some(record.project);
                row.run = Some(record.id);
                row.name = Some(record.name.as_str().to_owned());
                row.ended = record.end.as_ref().map(|end| end.at);
                rows.push(match family {
                    RUNS => with_data(row, &view)?,
                    _ => row,
                });
            }
        }
        for agent in &group.agents {
            let Some((run, node)) = views::listed_agent(state, *agent) else {
                continue;
            };
            let view = views::agent_view(state, reading, run, node);
            let family = sifted(&empty, run.id, AGENTS, EMPTY_AGENTS);
            let mut row = row_of(family, agent_place(&view), agent.as_bytes());
            row.project = Some(view.project);
            row.run = Some(view.agent.run);
            row.agent = Some(*agent);
            row.name = Some(view.agent.name.as_str().to_owned());
            rows.push(match family {
                AGENTS => with_data(row, &view)?,
                _ => row,
            });
            if let Some(uses) = reading.uses(state, *agent) {
                let row = keyed(USES, agent.to_string(), None, agent.as_bytes());
                rows.push(with_data(row, &uses)?);
            }
        }
        for session in &group.sessions {
            let Some((run, record)) = views::listed_session(state, *session) else {
                continue;
            };
            let view = views::session_view(state, run, record);
            let named = state
                .tree
                .placements(*session)
                .iter()
                .filter_map(|(_, placement)| views::account_of(placement).cloned())
                .collect();
            let family = sifted(&empty, run.id, SESSIONS, EMPTY_SESSIONS);
            let mut row = row_of(family, session_place(&view), session.as_bytes());
            row.project = Some(view.project);
            row.run = Some(view.run);
            row.agent = Some(record.agent);
            row.session = Some(*session);
            row.node = Some(record.placement.node());
            row.ended = record.end.as_ref().map(|end| end.at);
            if family == EMPTY_SESSIONS {
                rows.push(row);
                continue;
            }
            let window = window_of(state, *session);
            rows.push(with_data(
                row,
                &SessionRow {
                    view,
                    named,
                    window,
                },
            )?);
        }
        for session in &group.sessions {
            let made = (self.state.made)
                .router_session(*session)
                .map_err(|problem| StoreError::new(problem.message))?;
            let Some(view) = made else {
                continue;
            };
            let mut row = row_of(ROUTER, router_place(&view), session.as_bytes());
            row.project = Some(view.project);
            row.run = Some(view.run);
            row.agent = Some(view.agent);
            row.session = Some(view.session);
            rows.push(with_data(row, &view)?);
        }
        for view in &self.placements {
            if !group.sessions.contains(&view.session) {
                continue;
            }
            let mut row = row_of(PLACEMENTS, placement_place(view), view.event.as_bytes());
            row.project = Some(view.project);
            row.run = Some(view.run);
            row.agent = Some(view.agent);
            row.session = Some(view.session);
            rows.push(with_data(row, view)?);
        }
        let mut numbers: BTreeMap<SessionId, usize> = BTreeMap::new();
        for line in (self.lines.iter()).filter(|line| group.sessions.contains(&line.session)) {
            let number = numbers.entry(line.session).or_default();
            let key = format!("{}/{number}", line.session);
            *number += 1;
            let digest: [u8; 32] = Sha256::digest(key.as_bytes()).into();
            let mut id = [0; 16];
            id.copy_from_slice(&digest[..16]);
            let mut row = keyed(COSTS, key, Some(line.last_at), &id);
            row.project = Some(line.project);
            row.run = Some(line.run);
            row.agent = Some(line.agent);
            row.session = Some(line.session);
            row.node = Some(line.node);
            rows.push(with_data(row, line)?);
        }
        Ok(rows)
    }
}

/// What the window of a session's context is read from, as memory reads it (`Cost::context`): the
/// model whose window it asks the settings for, or else the window that the log states. `None`
/// where the session has no context or nothing names its window.
fn window_of(state: &Projected<'_>, session: SessionId) -> Option<Window> {
    let asked: core::cell::RefCell<Option<DialSetting>> = core::cell::RefCell::default();
    let windows = &state.world.windows;
    let window = |model: &DialSetting| {
        *asked.borrow_mut() = Some(model.clone());
        windows
            .iter()
            .find(|(known, _)| known == model)
            .map(|(_, window)| *window)
    };
    let context = state.cost.context(session, &window)?;
    match asked.into_inner() {
        Some(model) => Some(Window::Of(model)),
        None => context.window.map(Window::Stated),
    }
}

/// The context of a session of a row, finished with the windows of the present settings, as memory
/// finishes it: the window from what the row says it is read from, and the share of it that the
/// context fills, in parts per million rounded down, at most the whole.
fn context_finished(state: &Projected<'_>, view: &mut SessionView, window: Option<&Window>) {
    let Some(context) = view.context.as_mut() else {
        return;
    };
    context.window = match window {
        Some(Window::Stated(window)) => Some(*window),
        Some(Window::Of(model)) => (state.world.windows.iter())
            .find(|(known, _)| known == model)
            .map(|(_, window)| *window),
        None => None,
    };
    context.share = context.window.and_then(|window| {
        let whole = u128::from(window.get());
        let parts = (whole != 0)
            .then(|| (u128::from(context.tokens.get()) * 1_000_000 / whole).min(1_000_000))?;
        Share::per_million(u32::try_from(parts).ok()?).ok()
    });
}

/// A placement of a row in the workspace that shows its place now, as memory shows it
/// (`Tree::place`): the place of a workspace is a read of the world, which a later start or a
/// later record at a workspace of the same place moves, and the places stay in memory and fold
/// nothing. The row keeps the workspace that showed the place at the fold, which stays in that
/// place, so the place is read again from it.
fn in_place(state: &Projected<'_>, placement: &mut Placement) {
    let named = placement.workspace();
    let Some(shown) = (state.tree.place(named))
        .map(|place| place.workspace)
        .filter(|shown| *shown != named)
    else {
        return;
    };
    let mut fields = placement.clone().into_fields();
    match &mut fields {
        PlacementFields::Chosen { workspace, .. } | PlacementFields::Observed { workspace, .. } => {
            *workspace = shown;
        }
    }
    if let Ok(moved) = Placement::new(fields) {
        *placement = moved;
    }
}

/// A tree of a row, with the context and the place of each of its sessions finished
/// ([`context_finished`], [`in_place`]) and the path of the project of its run.
fn tree_finished(state: &Projected<'_>, row: TreeRow) -> RunTree {
    let TreeRow { mut tree, windows } = row;
    tree.run = finished(state, tree.run);
    for view in &mut tree.sessions {
        let window = windows.get(&view.session.id);
        context_finished(state, view, window);
        session_in_place(state, view);
    }
    tree
}

/// A session of a row, with its context and its place finished ([`context_finished`],
/// [`in_place`]).
fn session_finished(state: &Projected<'_>, row: SessionRow) -> SessionView {
    let SessionRow {
        mut view, window, ..
    } = row;
    context_finished(state, &mut view, window.as_ref());
    session_in_place(state, &mut view);
    view
}

/// The session of a view in the workspace that shows its place now ([`in_place`]).
fn session_in_place(state: &Projected<'_>, view: &mut SessionView) {
    let mut fields = view.session.clone().into_fields();
    in_place(state, &mut fields.placement);
    if let Ok(session) = hive_core::spine::Session::new(fields) {
        view.session = session;
    }
}

/// The family of what belongs to a run: `other` where the run is among the empty ones.
fn sifted(
    empty: &BTreeSet<RunId>,
    run: RunId,
    family: &'static str,
    other: &'static str,
) -> &'static str {
    match empty.contains(&run) {
        true => other,
        false => family,
    }
}

/// A row of a family, keyed by the text of an id, at the place of a list.
fn row_of(family: &str, place: Place, id: &[u8; 16]) -> Row {
    keyed(family, Uuid::from_bytes(*id).to_string(), place.at, id)
}

/// The place of a row in the order of its list.
fn place_of(row: &Row) -> Place {
    Place {
        at: row.place.at,
        id: row.place.id,
    }
}

/// A row of a family under a key, at a time and an id.
fn keyed(family: &str, key: String, at: Option<Timestamp>, id: &[u8; 16]) -> Row {
    Row::new(
        family,
        key,
        fold::Place {
            at,
            id: Uuid::from_bytes(*id),
        },
    )
}

/// A row with an answer as its data.
fn with_data<T: Serialize>(mut row: Row, answer: &T) -> Result<Row, StoreError> {
    row.data = Some(serde_json::to_string(answer).map_err(StoreError::new)?);
    Ok(row)
}

/// A failure of the store of the rows or of the log as the refusal of an answer.
fn failed(error: impl core::fmt::Display) -> Problem {
    Problem::new(
        ErrorCode::Internal,
        format!("The rows of the folded runs were not read: {error}"),
    )
}

/// The answer that a row holds.
fn answer<T: DeserializeOwned>(row: &Row) -> Result<T, Problem> {
    let data = row
        .data
        .as_deref()
        .ok_or_else(|| failed(format!("the row {} holds no answer", row.key)))?;
    serde_json::from_str(data).map_err(failed)
}

impl Rows<'_> {
    /// Hands each row of a family that `narrow` holds after the place `after` in `order` to
    /// `take`, read `size` rows at a time, until the family ends or `take` says to stop, so that
    /// no more than one read is held at once.
    fn each(
        &self,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        size: usize,
        take: impl FnMut(&Row) -> Result<bool, Problem>,
    ) -> Result<(), Problem> {
        let sizes = core::iter::repeat(size.clamp(1, SCAN));
        self.each_by(family, order, after, narrow, sizes, take)
    }

    /// [`Rows::each`] with the size of each read by itself, one after the other.
    fn each_by(
        &self,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        mut sizes: impl Iterator<Item = usize>,
        mut take: impl FnMut(&Row) -> Result<bool, Problem>,
    ) -> Result<(), Problem> {
        let order = match order {
            Order::NewestFirst => fold::Order::NewestFirst,
            Order::OldestFirst => fold::Order::OldestFirst,
        };
        let mut from = after.map(|place| fold::Place {
            at: place.at,
            id: place.id,
        });
        loop {
            let size = sizes.next().and_then(NonZeroUsize::new);
            let size = size.unwrap_or(NonZeroUsize::MIN);
            let rows = self
                .folds
                .page(&self.mark, family, order, from, narrow, size)
                .map_err(failed)?;
            for row in &rows {
                if !take(row)? {
                    return Ok(());
                }
            }
            match rows.last() {
                Some(last) if rows.len() == size.get() => from = Some(last.place),
                _ => return Ok(()),
            }
        }
    }

    /// The answers of the rows of a family that `narrow` holds and `keep` keeps, after the place
    /// `after` in `order`, at most `most`, each at its place.
    fn page<T: DeserializeOwned>(
        &self,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        most: usize,
        keep: impl Fn(&Row, &T) -> bool,
    ) -> Result<Vec<(Place, T)>, Problem> {
        let mut kept = Vec::new();
        if most == 0 {
            return Ok(kept);
        }
        self.each(family, order, after, narrow, most, |row| {
            let answer: T = answer(row)?;
            if keep(row, &answer) {
                kept.push((place_of(row), answer));
            }
            Ok(kept.len() < most)
        })?;
        Ok(kept)
    }

    /// The answers of a list that sifts, after the place `after` in `order`, at most `most`: those
    /// of the family `families.0`, of the rows of empty runs `families.1`, or of both in the one
    /// order, as `empty` wants them. A row that `keep` does not keep is left out, and `pick` finds
    /// the answer of an empty row in the tree of its run. Both families are asked for before one that
    /// fails ends the list, and so is the tree of each empty row on the page, so that a daemon that
    /// reads what an answer asked for before it answers reads them at once and not one after the other.
    #[expect(clippy::too_many_arguments, reason = "the parts of one read of a list")]
    fn sifted<T: DeserializeOwned>(
        &self,
        families: (&str, &str),
        empty: Option<bool>,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        most: usize,
        keep: impl Fn(&Row) -> bool,
        pick: impl Fn(TreeRow, &Row) -> Option<T>,
    ) -> Result<Vec<(Place, T)>, Problem> {
        let plain = match empty {
            Some(true) => Ok(Vec::new()),
            _ => self.page(families.0, order, after, narrow, most, |row, _| keep(row)),
        };
        if empty == Some(false) || most == 0 {
            return plain;
        }
        let mut empties = Vec::new();
        let read = self.each(families.1, order, after, narrow, most, |row| {
            if keep(row) {
                empties.push(row.clone());
            }
            Ok(empties.len() < most)
        });
        let plain = plain?.into_iter().map(|one| (one.0, one)).collect();
        read?;
        // The place of a row says whether it is on the page, so the trees of those that are on it are
        // read and no other: each is the whole tree of a run, read for one answer in it.
        let empties = empties.into_iter().map(|row| (place_of(&row), row));
        let (items, _) = merged(plain, empties.collect(), order, most);
        let picked: Vec<_> = items
            .into_iter()
            .map(|item| match item {
                Item::Memory(one) => Ok(one),
                Item::Row(row) => Ok((place_of(&row), self.picked(&row, &pick)?)),
            })
            .collect();
        picked.into_iter().collect()
    }

    /// The answer of a row of an empty run, which `pick` finds in the tree of the run.
    fn picked<T>(
        &self,
        row: &Row,
        pick: impl Fn(TreeRow, &Row) -> Option<T>,
    ) -> Result<T, Problem> {
        let tree = tree_of(self.folds, &self.mark, row).map_err(failed)?;
        let tree = tree.map(|tree| answer(&tree)).transpose()?;
        tree.and_then(|tree| pick(tree, row))
            .ok_or_else(|| failed(format!("no tree holds the answer of the row {}", row.key)))
    }

    /// The answer of the row of a key in a list that sifts ([`Rows::sifted`]).
    fn one_sifted<T: DeserializeOwned>(
        &self,
        families: (&str, &str),
        key: &str,
        pick: impl Fn(TreeRow, &Row) -> Option<T>,
    ) -> Result<Option<T>, Problem> {
        if let Some(answer) = self.one(families.0, key)? {
            return Ok(Some(answer));
        }
        let row = (self.folds)
            .row(&self.mark, families.1, key)
            .map_err(failed)?;
        row.map(|row| self.picked(&row, pick)).transpose()
    }

    /// The answer of the row of a key in a family.
    fn one<T: DeserializeOwned>(&self, family: &str, key: &str) -> Result<Option<T>, Problem> {
        self.folds
            .row(&self.mark, family, key)
            .map_err(failed)?
            .map(|row| answer(&row))
            .transpose()
    }

    /// The projections of the group that a key finds folded under another mark alone, made again
    /// from its events in the log, or `None` where no group of it is folded, or where the rows of
    /// the mark hold it.
    fn made_again(&self, state: &Projected<'_>, key: &Key) -> Result<Option<Scratch>, Problem> {
        let found = self.folds.found(key).map_err(failed)?;
        if found.is_empty() || found.iter().any(|at| at.mark == self.mark) {
            return Ok(None);
        }
        let mut group = Group::of(found[0].group);
        for at in &found {
            if let Some(held) = self.folds.group(at.group).map_err(failed)? {
                group.join(held);
            }
        }
        let scopes = group.runs.iter().map(|run| Scope::Run(*run));
        let scopes = scopes.chain(
            group
                .sessions
                .iter()
                .map(|session| Scope::Session(*session)),
        );
        let mut events: BTreeMap<u64, Stored> = BTreeMap::new();
        for scope in scopes {
            let mut after = None;
            loop {
                let page = self
                    .log
                    .read(
                        &scope,
                        after.as_ref(),
                        NonZeroUsize::new(SCAN).unwrap_or(NonZeroUsize::MIN),
                    )
                    .map_err(|error| match error {
                        ReadError::Stale(_) => failed("the log was made again during the read"),
                        ReadError::Store(error) => failed(error),
                    })?;
                for stored in page.entries.iter().filter_map(|entry| entry.event()) {
                    events.insert(stored.position.change().get(), stored.clone());
                }
                if !page.more {
                    break;
                }
                after = page.until;
            }
        }
        let mut scratch = Scratch {
            tree: Tree::default(),
            activity: Activity::default(),
            decisions: Decisions::default(),
            cost: Cost::new(state.cost.prices().clone(), state.cost.zone().clone()),
            time: Time::default(),
            limits: Limits::default(),
        };
        for stored in events.values() {
            scratch.tree.apply(stored);
            scratch.activity.apply(stored);
            scratch.decisions.apply(stored);
            scratch.cost.apply(stored);
            scratch.time.apply(stored);
            scratch.limits.apply(stored);
        }
        Ok(Some(scratch))
    }
}

/// The projections of one group made again from the log ([`Rows`]), over which its views are
/// built as from memory, with the tasks and the world of the answer.
struct Scratch {
    tree: Tree,
    activity: Activity,
    decisions: Decisions,
    cost: Cost,
    time: Time,
    limits: Limits,
}

impl Scratch {
    /// The views over the group, with the rest of the answer as `state` holds it.
    fn projected<'s>(&'s self, state: &Projected<'s>) -> Projected<'s> {
        Projected {
            tree: &self.tree,
            activity: &self.activity,
            decisions: &self.decisions,
            cost: &self.cost,
            time: &self.time,
            limits: &self.limits,
            rows: None,
            ..*state
        }
    }
}

/// One item of a page: from memory, to be built, or a row's answer.
enum Item<M, R> {
    Memory(M),
    Row(R),
}

/// The first `most` items of memory and of the rows in the one order of a list, each of the two
/// in that order already and holding one more than `most` where it can, and whether more follow.
fn merged<M, R>(
    memory: Vec<(Place, M)>,
    rows: Vec<(Place, R)>,
    order: Order,
    most: usize,
) -> (Vec<Item<M, R>>, bool) {
    let mut memory = memory.into_iter().peekable();
    let mut rows = rows.into_iter().peekable();
    let mut items = Vec::new();
    while items.len() <= most {
        let first = match (memory.peek(), rows.peek()) {
            (Some((one, _)), Some((other, _))) => !order.after(*one, *other),
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => break,
        };
        match first {
            true => items.extend(memory.next().map(|(_, item)| Item::Memory(item))),
            false => items.extend(rows.next().map(|(_, item)| Item::Row(item))),
        }
    }
    let more = items.len() > most;
    items.truncate(most);
    (items, more)
}

/// Whether memory holds a run, an agent or a session: its row is then left out.
fn held(state: &Projected<'_>, key: &Key) -> bool {
    Parted::holds(state.tree, key)
}

/// Whether memory holds a run and every session of its agents, so that no row of a session or a
/// placement of it stands. A run that memory holds has no folded group, but for the sessions that
/// fold as parts while their agent stands: they leave a gap in the generations of the sessions of
/// the agent, whose latest session counts every session before it.
fn whole_in_memory(state: &Projected<'_>, run: RunId) -> bool {
    held(state, &Key::Run(run))
        && state.tree.agents(run).iter().all(|node| {
            let sessions = state.tree.sessions(node.agent.id);
            let last = sessions.iter().map(|session| session.generation.get());
            usize::try_from(last.max().unwrap_or(0)).is_ok_and(|last| last <= sessions.len())
        })
}

/// Whether no folded session can meet the filters of a list of the sessions: every folded session
/// has ended and needs nothing of the person, and a run whole in memory has none.
fn no_folded_session(state: &Projected<'_>, keep: &Keep) -> bool {
    keep.needs_you == Some(true)
        || keep
            .states
            .as_ref()
            .is_some_and(|states| !states.contains(&SessionState::Ended))
        || keep.run.is_some_and(|run| whole_in_memory(state, run))
}

/// The run of a tree.
fn run_in(row: TreeRow, _: &Row) -> Option<RunView> {
    Some(row.tree.run)
}

/// The agent of a tree that a row names.
fn agent_in(row: TreeRow, of: &Row) -> Option<AgentView> {
    (row.tree.agents.into_iter()).find(|view| Some(view.agent.id) == of.agent)
}

/// The session of a tree that a row names.
fn session_in(row: TreeRow, of: &Row) -> Option<SessionRow> {
    row.session(of.session?)
}

/// What the columns of the rows of a list that sifts are held to for `keep`, or `None` where no
/// folded row can pass its filters.
fn narrowed(state: &Projected<'_>, list: Sifted, keep: &Keep) -> Option<Narrow> {
    let of_projects = Narrow {
        projects: keep.projects.clone(),
        ..Narrow::default()
    };
    match list {
        // A group folds once its run has ended: no row holds a run that has not.
        Sifted::Runs => (keep.ended != Some(false)).then(|| Narrow {
            name: keep.name.clone(),
            ended: keep.ended,
            ended_since: keep.ended_since,
            ..of_projects
        }),
        Sifted::Agents => {
            let whole = keep.run.is_some_and(|run| held(state, &Key::Run(run)));
            (!whole).then(|| Narrow {
                run: keep.run,
                name: keep.name.clone(),
                ..of_projects
            })
        }
        Sifted::Sessions => (!no_folded_session(state, keep)).then_some(Narrow {
            run: keep.run,
            agent: keep.agent,
            node: keep.node,
            ..of_projects
        }),
    }
}

/// Whether memory holds what a row of a list that sifts is of: the row is then left out.
fn in_memory(state: &Projected<'_>, list: Sifted, row: &Row) -> bool {
    let key = match list {
        Sifted::Runs => row.run.map(Key::Run),
        Sifted::Agents => row.agent.map(Key::Agent),
        Sifted::Sessions => row.session.map(Key::Session),
    };
    key.is_some_and(|key| held(state, &key))
}

/// How many items of a list belong to an empty run and pass the other filters of `keep`, between
/// two places ([`super::read::Views::left_out`]): of the rows it reads the index alone, since a
/// row of an empty run holds no data.
pub(crate) fn left_out(
    state: &Projected<'_>,
    list: Sifted,
    keep: &Keep,
    after: Option<Place>,
    until: Option<Place>,
) -> Result<u64, Problem> {
    let keep = Keep {
        empty: Some(true),
        ..keep.clone()
    };
    let (order, most) = (list.order(), usize::MAX);
    let (places, family): (Vec<Place>, _) = match list {
        Sifted::Runs => {
            let runs = views::run_records(state, &keep, after, most).into_iter();
            let place = |run: &Run| Place::of(Some(run.started_at), run.id.as_bytes());
            (runs.map(place).collect(), EMPTY_RUNS)
        }
        Sifted::Agents => {
            let agents = views::agent_records(state, &keep, after, most).into_iter();
            let place = |(_, node): (_, &AgentNode)| {
                let id = node.agent.id;
                Place::of(state.tree.started_at(id), id.as_bytes())
            };
            (agents.map(place).collect(), EMPTY_AGENTS)
        }
        Sifted::Sessions => {
            let sessions = views::session_records(state, &keep, after, most).into_iter();
            let place = |(_, session): (_, &Session)| {
                Place::of(Some(session.started_at), session.id.as_bytes())
            };
            (sessions.map(place).collect(), EMPTY_SESSIONS)
        }
    };
    let mut left_out = up_to(places, order, until);
    if let Some((rows, narrow)) = state.rows.zip(narrowed(state, list, &keep)) {
        let sizes =
            core::iter::successors(Some(COUNTED_FIRST), |size| Some((size * 8).min(COUNTED)));
        rows.each_by(family, order, after, &narrow, sizes, |row| {
            let within = until.is_none_or(|until| !order.after(place_of(row), until));
            left_out += u64::from(within && !in_memory(state, list, row));
            Ok(within)
        })?;
    }
    Ok(left_out)
}

/// The view of a run of a row, with the path of its project as the tree of the answer says it.
fn finished(state: &Projected<'_>, mut view: RunView) -> RunView {
    view.project_path = views::project_path(state.projects, view.run.project);
    view
}

/// The runs of a page ([`super::read::Views::runs`]).
pub(crate) fn runs(
    state: &Projected<'_>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Result<(Vec<RunView>, bool), Problem> {
    let memory: Vec<_> = views::run_records(state, keep, after, most.saturating_add(1))
        .into_iter()
        .map(|run| (Place::of(Some(run.started_at), run.id.as_bytes()), run))
        .collect();
    let rows = match state.rows.zip(narrowed(state, Sifted::Runs, keep)) {
        None => Vec::new(),
        Some((rows, narrow)) => rows.sifted(
            (RUNS, EMPTY_RUNS),
            keep.empty,
            Order::NewestFirst,
            after,
            &narrow,
            most.saturating_add(1),
            |row| !in_memory(state, Sifted::Runs, row),
            run_in,
        )?,
    };
    let mut reading = None;
    let (items, more) = merged(memory, rows, Order::NewestFirst, most);
    let items = items
        .into_iter()
        .map(|item| match item {
            Item::Memory(run) => views::run_view(
                state,
                reading.get_or_insert_with(|| Reading::of(state)),
                run,
            ),
            Item::Row(view) => finished(state, view),
        })
        .collect();
    Ok((items, more))
}

/// One run ([`super::read::Views::run`]).
pub(crate) fn run(state: &Projected<'_>, run: RunId) -> Result<Option<RunView>, Problem> {
    let key = Key::Run(run);
    match state.rows {
        Some(rows) if !held(state, &key) => {
            if let Some(view) = rows.one_sifted((RUNS, EMPTY_RUNS), &run.to_string(), run_in)? {
                return Ok(Some(finished(state, view)));
            }
            Ok(rows
                .made_again(state, &key)?
                .and_then(|scratch| views::run(&scratch.projected(state), run)))
        }
        _ => Ok(views::run(state, run)),
    }
}

/// The tree of one run ([`super::read::Views::run_tree`]).
pub(crate) fn run_tree(state: &Projected<'_>, run: RunId) -> Result<Option<RunTree>, Problem> {
    let key = Key::Run(run);
    match state.rows {
        Some(rows) if !held(state, &key) => {
            if let Some(row) = rows.one::<TreeRow>(TREES, &run.to_string())? {
                return Ok(Some(tree_finished(state, row)));
            }
            Ok(rows
                .made_again(state, &key)?
                .and_then(|scratch| views::run_tree(&scratch.projected(state), run)))
        }
        _ => Ok(views::run_tree(state, run)),
    }
}

/// The project of a run: from memory, or from the tree of its row, under the mark of the answers
/// or under any mark that the keys find it folded under. A read of the rows that fails gives
/// `None`, as a run whose start has not come.
pub(crate) fn project_of(state: &Projected<'_>, run: RunId) -> Option<ProjectId> {
    let key = Key::Run(run);
    let rows = match state.rows {
        Some(rows) if !held(state, &key) => rows,
        _ => return state.tree.run(run).map(|record| record.project),
    };
    let text = run.to_string();
    let marks = rows.folds.found(&key).ok()?.into_iter().map(|at| at.mark);
    core::iter::once(rows.mark)
        .chain(marks)
        .find_map(|mark| rows.folds.row(&mark, TREES, &text).ok().flatten())
        .and_then(|row| row.project)
}

/// The agents of a page ([`super::read::Views::agents`]).
pub(crate) fn agents(
    state: &Projected<'_>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Result<(Vec<AgentView>, bool), Problem> {
    let memory: Vec<_> = views::agent_records(state, keep, after, most.saturating_add(1))
        .into_iter()
        .map(|(run, node)| {
            let started = state.tree.started_at(node.agent.id);
            (Place::of(started, node.agent.id.as_bytes()), (run, node))
        })
        .collect();
    let rows = match state.rows.zip(narrowed(state, Sifted::Agents, keep)) {
        None => Vec::new(),
        Some((rows, narrow)) => rows.sifted(
            (AGENTS, EMPTY_AGENTS),
            keep.empty,
            Order::OldestFirst,
            after,
            &narrow,
            most.saturating_add(1),
            |row| !in_memory(state, Sifted::Agents, row),
            agent_in,
        )?,
    };
    let mut reading = None;
    let (items, more) = merged(memory, rows, Order::OldestFirst, most);
    let items = items
        .into_iter()
        .map(|item| match item {
            Item::Memory((run, node)) => {
                let reading = reading.get_or_insert_with(|| Reading::of(state));
                views::agent_view(state, reading, run, node)
            }
            Item::Row(view) => view,
        })
        .collect();
    Ok((items, more))
}

/// One agent ([`super::read::Views::agent`]).
pub(crate) fn agent(state: &Projected<'_>, agent: AgentId) -> Result<Option<AgentView>, Problem> {
    let key = Key::Agent(agent);
    match state.rows {
        Some(rows) if !held(state, &key) => {
            let families = (AGENTS, EMPTY_AGENTS);
            if let Some(view) = rows.one_sifted(families, &agent.to_string(), agent_in)? {
                return Ok(Some(view));
            }
            Ok(rows
                .made_again(state, &key)?
                .and_then(|scratch| views::agent(&scratch.projected(state), agent)))
        }
        _ => Ok(views::agent(state, agent)),
    }
}

/// What one agent used ([`super::read::Views::uses`]).
pub(crate) fn uses(state: &Projected<'_>, agent: AgentId) -> Result<Option<Uses>, Problem> {
    let key = Key::Agent(agent);
    match state.rows {
        Some(rows) if !held(state, &key) => {
            if rows.one::<AgentView>(AGENTS, &agent.to_string())?.is_some() {
                return rows.one::<Uses>(USES, &agent.to_string());
            }
            // The agent of an empty run called no tool, so nothing is read of the log for it.
            let empty = rows.folds.row(&rows.mark, EMPTY_AGENTS, &agent.to_string());
            if empty.map_err(failed)?.is_some() {
                return Ok(None);
            }
            Ok(rows
                .made_again(state, &key)?
                .and_then(|scratch| views::uses(&scratch.projected(state), agent)))
        }
        _ => Ok(views::uses(state, agent)),
    }
}

/// The sessions of a page ([`super::read::Views::sessions`]).
pub(crate) fn sessions(
    state: &Projected<'_>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Result<(Vec<SessionView>, bool), Problem> {
    let memory: Vec<_> = views::session_records(state, keep, after, most.saturating_add(1))
        .into_iter()
        .map(|(run, session)| {
            let place = Place::of(Some(session.started_at), session.id.as_bytes());
            (place, (run, session))
        })
        .collect();
    // Every filter of a session is one of a column, or of its state, which is `ended` in every row
    // and needs nothing of the person ([`no_folded_session`]).
    let rows = match state.rows.zip(narrowed(state, Sifted::Sessions, keep)) {
        None => Vec::new(),
        Some((rows, narrow)) => rows.sifted(
            (SESSIONS, EMPTY_SESSIONS),
            keep.empty,
            Order::NewestFirst,
            after,
            &narrow,
            most.saturating_add(1),
            |row| !in_memory(state, Sifted::Sessions, row),
            session_in,
        )?,
    };
    let (items, more) = merged(memory, rows, Order::NewestFirst, most);
    let items = items
        .into_iter()
        .map(|item| match item {
            Item::Memory((run, session)) => views::session_view(state, run, session),
            Item::Row(row) => session_finished(state, row),
        })
        .collect();
    Ok((items, more))
}

/// One session ([`super::read::Views::session`]).
pub(crate) fn session(
    state: &Projected<'_>,
    session: SessionId,
) -> Result<Option<SessionView>, Problem> {
    let key = Key::Session(session);
    match state.rows {
        Some(rows) if !held(state, &key) => {
            let families = (SESSIONS, EMPTY_SESSIONS);
            if let Some(row) = rows.one_sifted(families, &session.to_string(), session_in)? {
                return Ok(Some(session_finished(state, row)));
            }
            Ok(rows
                .made_again(state, &key)?
                .and_then(|scratch| views::session(&scratch.projected(state), session)))
        }
        _ => Ok(views::session(state, session)),
    }
}

/// The placements of a page ([`super::read::Views::placements`]).
pub(crate) fn placements(
    state: &Projected<'_>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Result<(Vec<PlacementView>, bool), Problem> {
    let memory: Vec<_> = views::placement_records(state, keep, after, most.saturating_add(1))
        .into_iter()
        .map(|view| (placement_place(&view), view))
        .collect();
    let rows = match state.rows {
        Some(_)
            if keep.run.is_some_and(|run| whole_in_memory(state, run))
                || keep
                    .session
                    .is_some_and(|session| held(state, &Key::Session(session))) =>
        {
            Vec::new()
        }
        None => Vec::new(),
        Some(rows) => {
            let narrow = Narrow {
                projects: keep.projects.clone(),
                run: keep.run,
                session: keep.session,
                ..Narrow::default()
            };
            rows.page(
                PLACEMENTS,
                Order::NewestFirst,
                after,
                &narrow,
                most.saturating_add(1),
                |row, _: &PlacementView| state.decisions.get(row.place.id).is_none(),
            )?
        }
    };
    let (items, more) = merged(memory, rows, Order::NewestFirst, most);
    let items = items
        .into_iter()
        .map(|item| match item {
            Item::Memory(view) => view,
            Item::Row(mut view) => {
                if let Some(runs_with) = view.runs_with.as_mut() {
                    in_place(state, runs_with);
                }
                view
            }
        })
        .collect();
    Ok((items, more))
}

/// The list of the router of a page ([`super::read::Views::router_sessions`]): the items that the
/// daemon makes ([`super::read::Made`]), bounded by what its memory holds, and the rows of the
/// family [`ROUTER`], each kept by the projects and the run of `keep` and after the place, in the
/// one order of the list. A row whose session the tree holds, or that the list that the daemon
/// makes gives, is left out.
pub(crate) fn router_sessions(
    state: &Projected<'_>,
    keep: &Keep,
    after: Option<Place>,
    most: usize,
) -> Result<(Vec<RouterSessionView>, bool), Problem> {
    let made = state.made.router_sessions()?;
    let listed: BTreeSet<SessionId> = made.iter().map(|view| view.session).collect();
    let memory: Vec<_> = made
        .into_iter()
        .filter(|view| {
            keep.router_session(view)
                && after.is_none_or(|after| Order::NewestFirst.after(router_place(view), after))
        })
        .take(most.saturating_add(1))
        .map(|view| (router_place(&view), view))
        .collect();
    let rows = match state.rows {
        Some(_) if keep.run.is_some_and(|run| whole_in_memory(state, run)) => Vec::new(),
        None => Vec::new(),
        Some(rows) => {
            let narrow = Narrow {
                projects: keep.projects.clone(),
                run: keep.run,
                ..Narrow::default()
            };
            rows.page(
                ROUTER,
                Order::NewestFirst,
                after,
                &narrow,
                most.saturating_add(1),
                |_, view: &RouterSessionView| {
                    !held(state, &Key::Session(view.session)) && !listed.contains(&view.session)
                },
            )?
        }
    };
    let (items, more) = merged(memory, rows, Order::NewestFirst, most);
    let items = items
        .into_iter()
        .map(|item| match item {
            Item::Memory(view) | Item::Row(view) => view,
        })
        .collect();
    Ok((items, more))
}

/// The lines of cost of the folded sessions, at least those of the days from `from` to `to`, each
/// where it is given, with the account of each as the accounts of the world list it.
fn folded_lines(
    state: &Projected<'_>,
    from: Option<&Day>,
    to: Option<&Day>,
) -> Result<Vec<CostLine>, Problem> {
    let Some(rows) = state.rows else {
        return Ok(Vec::new());
    };
    // A line stands at the time of its last request, which falls on its day in the zone of the
    // installation: two days on either side of a day in UTC hold every zone.
    const DAY_MS: i64 = 86_400_000;
    let edge = |day: &Day, days: i64| {
        format!("{}T00:00:00.000Z", day.as_str())
            .parse::<Timestamp>()
            .ok()
            .and_then(|at| Timestamp::from_unix_millis(at.unix_millis() + days * DAY_MS).ok())
    };
    let after = from.and_then(|from| edge(from, -2)).map(|at| Place {
        at: Some(at),
        id: Uuid::nil(),
    });
    let until = to.and_then(|to| edge(to, 3));
    let mut lines = Vec::new();
    rows.each(
        COSTS,
        Order::OldestFirst,
        after,
        &Narrow::default(),
        SCAN,
        |row| {
            let line: CostLine = answer(row)?;
            let past = until.is_some_and(|until| row.place.at.is_none_or(|at| at > until));
            if !past {
                lines.extend(folded_line(state, row, line));
            }
            Ok(!past)
        },
    )?;
    Ok(lines)
}

/// A line of cost of a row with its account as the accounts of the world list it, or `None` where
/// memory holds its session.
fn folded_line(state: &Projected<'_>, row: &Row, mut line: CostLine) -> Option<CostLine> {
    let is_held = row
        .session
        .is_some_and(|session| held(state, &Key::Session(session)));
    let accounts = &state.world.accounts;
    line.account = line.account.map(|account| listed(accounts, &account));
    (!is_held).then_some(line)
}

/// The lines of cost of the rows that `narrow` takes, of the sessions that memory does not hold.
fn folded_lines_of(state: &Projected<'_>, narrow: &Narrow) -> Result<Vec<CostLine>, Problem> {
    let mut lines = Vec::new();
    if let Some(rows) = state.rows {
        let order = Order::OldestFirst;
        rows.each(COSTS, order, None, narrow, SCAN, |row| {
            lines.extend(folded_line(state, row, answer(row)?));
            Ok(true)
        })?;
    }
    Ok(lines)
}

/// The lines of cost of one folded session, or none where memory holds it or no row does, at the cost
/// of its rows and not of all that folded: what one that keeps sums of the lines reads of a session
/// that the log speaks of and that memory does not hold.
///
/// # Errors
///
/// Where a row does not read.
pub fn cost_lines_of_session(
    state: &Projected<'_>,
    session: SessionId,
) -> Result<Vec<CostLine>, Problem> {
    let narrow = Narrow {
        session: Some(session),
        ..Narrow::default()
    };
    folded_lines_of(state, &narrow)
}

/// The folded sessions with a line of cost in a run, at the cost of the rows of that run: what one
/// that keeps sums of the lines reads where a run stands again.
///
/// # Errors
///
/// Where a row does not read.
pub fn sessions_of_cost_in(
    state: &Projected<'_>,
    run: RunId,
) -> Result<BTreeSet<SessionId>, Problem> {
    let narrow = Narrow {
        run: Some(run),
        ..Narrow::default()
    };
    let lines = folded_lines_of(state, &narrow)?.into_iter();
    Ok(lines.map(|line| line.session).collect())
}

/// The accounts ([`super::read::Views::accounts`]).
pub(crate) fn accounts(state: &Projected<'_>) -> Result<Vec<AccountView>, Problem> {
    let named: Vec<AccountRef> = state
        .rows
        .map(|rows| rows.named.accounts.values().cloned().collect())
        .unwrap_or_default();
    let today = views::day(state.cost.zone().day(state.at));
    let lines = folded_lines(state, Some(&today), Some(&today))?;
    Ok(views::accounts(state, &named, &lines))
}

/// The nodes ([`super::read::Views::nodes`]).
pub(crate) fn nodes(
    state: &Projected<'_>,
    narrowed: Option<&BTreeSet<ProjectId>>,
) -> Result<Vec<NodeView>, Problem> {
    let seen: Vec<Seen> = state
        .rows
        .map(|rows| {
            let seen = rows.named.seen.iter();
            seen.map(|((node, _, project), harness)| Seen {
                node: *node,
                harness: harness.clone(),
                live: false,
                project: *project,
            })
            .collect()
        })
        .unwrap_or_default();
    Ok(views::nodes(state, &seen, narrowed))
}

/// The lines of cost ([`super::read::Views::cost_lines`]): the lines of memory of the days asked
/// for, and at least those of the rows.
pub(crate) fn cost_lines(
    state: &Projected<'_>,
    from: Option<&Day>,
    to: Option<&Day>,
) -> Result<Vec<CostLine>, Problem> {
    let mut lines = views::cost_lines_within(state, from, to);
    lines.extend(folded_lines(state, from, to)?);
    Ok(lines)
}

#[cfg(test)]
mod tests;
