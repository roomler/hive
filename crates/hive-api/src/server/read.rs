//! What the server answers from: the views of phase 1 as of one cursor, read where they are asked
//! for ([`Views`]), and the daemon's own views, made from its projections, the answer rows of the
//! groups that folded and its world ([`Projected`]).
//!
//! The server answers every route but those of events from [`Views`]: a list as one page after a
//! place, with the filters of its query, in the order of its route, and one run, agent or session
//! by its id. So no answer builds a view that it does not give (`lists::paged`). One server
//! answers from two sources alike:
//!
//! - the daemon's [`Projected`]: the tree and the activity of the run tree (block B09), cost, time,
//!   limits and tasks (block B10), mapped into the views in `views.rs`, with the world that the
//!   files of the person say ([`World`], block B11), and the answer rows of the groups that folded
//!   out of memory (`rows.rs`), each read in the one order of its list with memory;
//! - in a test, the golden views of a checkpoint, behind a type of the test that holds them as
//!   whole lists ([`Whole`]), which the server filters and pages as the lists of the mock are.
//!
//! The list of the router and the list of the findings are made by the daemon's own crate, from
//! projections that this crate does not know: the ledger of shadow mode (block B19) beside the
//! projection of cost, and the findings that the detectors of the analyser recorded (block B20)
//! beside the tree. They reach [`Projected`] through [`Made`]. The list of the router is read a
//! page at a time across memory and the rows, as the runs are: the fold writes the item of each
//! session of a group as its row (`rows.rs`, the family `router`), so that a page holds the
//! sessions of a folded group once the ledger forgets them.
//!
//! The events are read from the store itself (`events.rs`), never from a view.

use std::collections::BTreeSet;

use hive_core::account::Account;
use hive_core::cost::{Count, PriceTable, PriceTableFields};
use hive_core::id::{AccountId, AgentId, NodeId, ProfileKey, ProjectId, RunId, SessionId};
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::spine::{Agent, Project, Run, Session};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Position, Reader};
use hive_store::log::fold::{FoldedRead, Mark};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::{Known, Limits};
use hive_store::projections::tasks::Tasks;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;

use super::lists::{self, Order, Place, within};
use super::{rows, views};
use crate::contract::cost::CostLine;
use crate::contract::error::Problem;
use crate::contract::findings::FindingView;
use crate::contract::query::Day;
use crate::contract::router::RouterSessionView;
use crate::contract::tasks::TaskView;
use crate::contract::views::{
    AccountState, AccountView, AgentView, LastPlacement, NodeView, PlacementView, ProjectView,
    RunTree, RunView, SessionState, SessionView, Uses,
};

/// The views of phase 1 as of the cursor of the answer, read where they are asked for: a page of
/// a list, the items that [`Keep`] keeps after a place in the order of the list, and one item by
/// its id. A view that cannot be read, as where the store of the rows fails, is refused.
pub trait Views {
    /// The project tree as it stands now, in its order.
    fn projects(&self) -> &[Project];

    /// The project tree as it stood at a position of the log, by which a narrowed read of events
    /// admits the event at that position (`Narrowing::admits`).
    fn projects_at(&self, position: &Position) -> &[Project];

    /// The project of a run, as its start says, or `None` where its start has not come.
    fn project_of(&self, run: RunId) -> Option<ProjectId>;

    /// The projects, in the order of the tree.
    fn project_views(&self) -> Vec<ProjectView>;

    /// The runs that `keep` keeps, newest first, after the place `after`, at most `most`,
    /// and whether more follow.
    fn runs(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<RunView>, bool), Problem>;

    /// One run of the list of the runs, or `None` where the list holds none of this id.
    fn run(&self, run: RunId) -> Result<Option<RunView>, Problem>;

    /// The tree of one run, or `None` where the log holds no start of it.
    fn run_tree(&self, run: RunId) -> Result<Option<RunTree>, Problem>;

    /// The agents that `keep` keeps, by their starts, after the place `after`, at most `most`,
    /// and whether more follow.
    fn agents(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<AgentView>, bool), Problem>;

    /// One agent of the list of the agents, or `None` where the list holds none of this id.
    fn agent(&self, agent: AgentId) -> Result<Option<AgentView>, Problem>;

    /// What one agent used, or `None` where it used nothing.
    fn uses(&self, agent: AgentId) -> Result<Option<Uses>, Problem>;

    /// The sessions that `keep` keeps, newest first, after the place `after`, at most `most`,
    /// and whether more follow.
    fn sessions(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<SessionView>, bool), Problem>;

    /// One session of the list of the sessions, or `None` where the list holds none of this id.
    fn session(&self, session: SessionId) -> Result<Option<SessionView>, Problem>;

    /// How many items of `list` belong to an empty run and pass every other filter of `keep`, after
    /// the place `after` and not after `until`, each where one is given.
    fn left_out(
        &self,
        list: Sifted,
        keep: &Keep,
        after: Option<Place>,
        until: Option<Place>,
    ) -> Result<u64, Problem>;

    /// The placements that `keep` keeps, newest first, after the place `after`, at most `most`,
    /// and whether more follow.
    fn placements(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<PlacementView>, bool), Problem>;

    /// The tasks that `keep` keeps, in the order of their creation, after the place `after`, at
    /// most `most`, and whether more follow: `agent` keeps the tasks that it owns.
    fn tasks(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<TaskView>, bool), Problem>;

    /// The accounts, in the person's order, each with `narrowed_today` left `None`.
    fn accounts(&self) -> Result<Vec<AccountView>, Problem>;

    /// The nodes, the home first, each with the sessions that have not ended in the projects of
    /// `narrowed` as `narrowed_sessions`, or with it left `None` where no project is chosen.
    fn nodes(&self, narrowed: Option<&BTreeSet<ProjectId>>) -> Result<Vec<NodeView>, Problem>;

    /// The cost lines, the finest grain of cost, which the server sums by `cost::table`: at least
    /// those of the days from `from` to `to`, each where it is given.
    fn cost_lines(&self, from: Option<&Day>, to: Option<&Day>) -> Result<Vec<CostLine>, Problem>;

    /// The day of the answer in the zone of the installation, in which the share of a day is
    /// counted (`narrowed_today`).
    fn today(&self) -> Day;

    /// The list of the router: of the items that `keep` keeps by their projects and their run,
    /// one for each session that the server knows, newest first by the start of the session and
    /// then by its id, as `sessions.list` orders its items, those after the place `after`, at most
    /// `most`, and whether more follow. A list that cannot be made, as one with a sum past what
    /// the API holds, is refused.
    fn router_sessions(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<RouterSessionView>, bool), Problem>;

    /// The findings of the detectors: one item for each finding about a run whose project the
    /// server knows, newest first by its time and then by the id of its event, as
    /// `placements.list` orders its items. A row of a folded run that does not read is an error.
    fn findings(&self) -> Result<Vec<FindingView>, Problem>;
}

/// Every view of phase 1 as whole lists, unnarrowed and in the order of each route: the golden
/// views of the test kit hold them so (`hive_testkit::mock_api::golden::Views`). A type that
/// gives them is read as [`Views`] by filtering and paging each list, as the mock reads its views.
pub trait Whole {
    /// The project tree as it stands now, in its order.
    fn projects(&self) -> &[Project];

    /// The project tree as it stood at a position of the log ([`Views::projects_at`]).
    fn projects_at(&self, position: &Position) -> &[Project];

    /// The project of a run, as its start says, or `None` where its start has not come.
    fn project_of(&self, run: RunId) -> Option<ProjectId>;

    /// The projects, in the order of the tree.
    fn project_views(&self) -> Vec<ProjectView>;

    /// The runs, newest first.
    fn runs(&self) -> Vec<RunView>;

    /// The tree of one run, or `None` where the log holds no start of it.
    fn run_tree(&self, run: RunId) -> Option<RunTree>;

    /// Whether a run is empty (`RunsQuery::empty`). Views that do not say it hold none.
    fn empty(&self, _run: RunId) -> bool {
        false
    }

    /// The agents, by their starts.
    fn agents(&self) -> Vec<AgentView>;

    /// What one agent used, or `None` where it used nothing.
    fn uses(&self, agent: AgentId) -> Option<Uses>;

    /// The sessions, newest first.
    fn sessions(&self) -> Vec<SessionView>;

    /// The placements, newest first.
    fn placements(&self) -> Vec<PlacementView>;

    /// The tasks, in the order of their creation: by `created_at`, then by id.
    fn tasks(&self) -> Vec<TaskView>;

    /// The accounts, in the person's order, each with `narrowed_today` left `None`.
    fn accounts(&self) -> Vec<AccountView>;

    /// The nodes, the home first, each with `narrowed_sessions` left `None`.
    fn nodes(&self) -> Vec<NodeView>;

    /// The cost lines, the finest grain of cost.
    fn cost_lines(&self) -> Vec<CostLine>;

    /// The day of the answer in the zone of the installation.
    fn today(&self) -> Day;

    /// The list of the router, whole and newest first ([`Views::router_sessions`]).
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem>;

    /// The findings of the detectors ([`Views::findings`]).
    fn findings(&self) -> Result<Vec<FindingView>, Problem>;
}

/// What a list keeps: each filter that is set holds, and a list sets only those of its query.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Keep {
    /// The project of the item is in this set: the expanded set of the query.
    pub projects: Option<BTreeSet<ProjectId>>,
    /// The run of the item: of an agent its own run, of a session and a placement the run that
    /// the list shows it in, of a task its run.
    pub run: Option<RunId>,
    /// The agent of a session, or the agent that owns a task.
    pub agent: Option<AgentId>,
    /// The session of a placement or of a task.
    pub session: Option<SessionId>,
    /// The node of a session.
    pub node: Option<NodeId>,
    /// The name of a run or of an agent.
    pub name: Option<String>,
    /// A run that ended (`true`) or not (`false`).
    pub ended: Option<bool>,
    /// A run that ended at this time or after it.
    pub ended_since: Option<Timestamp>,
    /// The state of a session is one of these.
    pub states: Option<BTreeSet<SessionState>>,
    /// A session that needs the person (`true`) or not (`false`).
    pub needs_you: Option<bool>,
    /// What belongs to an empty run (`true`) or to every other run (`false`).
    pub empty: Option<bool>,
}

/// A list that can leave out what belongs to an empty run ([`Views::left_out`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sifted {
    /// The runs.
    Runs,
    /// The agents.
    Agents,
    /// The sessions.
    Sessions,
}

impl Sifted {
    /// The order of the list.
    pub fn order(self) -> Order {
        match self {
            Self::Runs | Self::Sessions => Order::NewestFirst,
            Self::Agents => Order::OldestFirst,
        }
    }
}

impl Keep {
    /// Whether the set of projects, where one is chosen, holds a project.
    pub fn projects_hold(&self, project: ProjectId) -> bool {
        within(self.projects.as_ref(), project)
    }

    /// Whether it keeps what belongs to a run, with `empty` whether the run is empty, which it
    /// asks only where the filter is set.
    pub fn sifted(&self, empty: impl FnOnce() -> bool) -> bool {
        self.empty.is_none_or(|wanted| wanted == empty())
    }

    /// Whether it keeps a run.
    pub fn run(&self, view: &RunView) -> bool {
        self.run_record(&view.run)
    }

    /// Whether it keeps the record of a run.
    pub fn run_record(&self, run: &Run) -> bool {
        self.projects_hold(run.project)
            && self.ended.is_none_or(|ended| run.end.is_some() == ended)
            && self
                .ended_since
                .is_none_or(|since| run.end.as_ref().is_some_and(|end| end.at >= since))
            && self
                .name
                .as_ref()
                .is_none_or(|name| name == run.name.as_str())
    }

    /// Whether it keeps an agent.
    pub fn agent(&self, view: &AgentView) -> bool {
        self.agent_record(view.project, &view.agent)
    }

    /// Whether it keeps the record of an agent of a run in `project`.
    pub fn agent_record(&self, project: ProjectId, agent: &Agent) -> bool {
        self.projects_hold(project)
            && self.run.is_none_or(|run| run == agent.run)
            && self
                .name
                .as_ref()
                .is_none_or(|name| name == agent.name.as_str())
    }

    /// Whether it keeps a session.
    pub fn session(&self, view: &SessionView) -> bool {
        self.session_record(view.project, view.run, &view.session, || {
            (view.state, view.needs_you())
        })
    }

    /// Whether it keeps the record of a session that the list shows in the run `run` of
    /// `project`, with `state` its state and whether it needs the person, which it asks only where
    /// a filter reads them.
    pub fn session_record(
        &self,
        project: ProjectId,
        run: RunId,
        session: &Session,
        state: impl FnOnce() -> (SessionState, bool),
    ) -> bool {
        let kept = self.projects_hold(project)
            && self.run.is_none_or(|id| id == run)
            && self.agent.is_none_or(|agent| agent == session.agent)
            && self
                .node
                .is_none_or(|node| node == session.placement.node());
        if !kept || (self.states.is_none() && self.needs_you.is_none()) {
            return kept;
        }
        let (shown, needs) = state();
        self.states
            .as_ref()
            .is_none_or(|states| states.contains(&shown))
            && self.needs_you.is_none_or(|needs_you| needs_you == needs)
    }

    /// Whether it keeps a placement.
    pub fn placement(&self, view: &PlacementView) -> bool {
        self.placement_record(view.project, view.run, view.session)
    }

    /// Whether it keeps a placement of a session that the list shows in the run `run` of
    /// `project`.
    pub fn placement_record(&self, project: ProjectId, run: RunId, session: SessionId) -> bool {
        self.projects_hold(project)
            && self.run.is_none_or(|id| id == run)
            && self.session.is_none_or(|id| id == session)
    }

    /// Whether it keeps an item of the list of the router: by its project and its run.
    pub fn router_session(&self, view: &RouterSessionView) -> bool {
        self.projects_hold(view.project) && self.run.is_none_or(|run| run == view.run)
    }

    /// Whether it keeps a task of a run in `project`: a task whose run has no project is kept by
    /// no list.
    pub fn task(&self, view: &TaskView, project: Option<ProjectId>) -> bool {
        project.is_some_and(|project| self.projects_hold(project))
            && self.run.is_none_or(|run| run == view.task.run)
            && self
                .agent
                .is_none_or(|agent| Some(agent) == view.task.owner)
            && self
                .session
                .is_none_or(|session| Some(session) == view.session)
    }
}

/// The items of a whole list after `after` in `order` that `keep` keeps, at most `most`, and
/// whether more follow.
fn kept<T>(
    items: Vec<T>,
    after: Option<Place>,
    most: usize,
    order: Order,
    place: impl Fn(&T) -> Place,
    keep: impl Fn(&T) -> bool,
) -> (Vec<T>, bool) {
    let mut items: Vec<T> = items
        .into_iter()
        .filter(|item| keep(item) && after.is_none_or(|after| order.after(place(item), after)))
        .take(most.saturating_add(1))
        .collect();
    let more = items.len() > most;
    items.truncate(most);
    (items, more)
}

impl<W: Whole> Views for W {
    fn projects(&self) -> &[Project] {
        Whole::projects(self)
    }

    fn projects_at(&self, position: &Position) -> &[Project] {
        Whole::projects_at(self, position)
    }

    fn project_of(&self, run: RunId) -> Option<ProjectId> {
        Whole::project_of(self, run)
    }

    fn project_views(&self) -> Vec<ProjectView> {
        Whole::project_views(self)
    }

    fn runs(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<RunView>, bool), Problem> {
        let runs = Whole::runs(self);
        Ok(kept(
            runs,
            after,
            most,
            Order::NewestFirst,
            lists::run_place,
            |view| keep.run(view) && keep.sifted(|| self.empty(view.run.id)),
        ))
    }

    fn run(&self, run: RunId) -> Result<Option<RunView>, Problem> {
        Ok(Whole::runs(self)
            .into_iter()
            .find(|view| view.run.id == run))
    }

    fn run_tree(&self, run: RunId) -> Result<Option<RunTree>, Problem> {
        Ok(Whole::run_tree(self, run))
    }

    fn agents(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<AgentView>, bool), Problem> {
        let agents = Whole::agents(self);
        Ok(kept(
            agents,
            after,
            most,
            Order::OldestFirst,
            lists::agent_place,
            |view| keep.agent(view) && keep.sifted(|| self.empty(view.agent.run)),
        ))
    }

    fn agent(&self, agent: AgentId) -> Result<Option<AgentView>, Problem> {
        Ok(Whole::agents(self)
            .into_iter()
            .find(|view| view.agent.id == agent))
    }

    fn uses(&self, agent: AgentId) -> Result<Option<Uses>, Problem> {
        Ok(Whole::uses(self, agent))
    }

    fn sessions(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<SessionView>, bool), Problem> {
        let sessions = Whole::sessions(self);
        Ok(kept(
            sessions,
            after,
            most,
            Order::NewestFirst,
            lists::session_place,
            |view| keep.session(view) && keep.sifted(|| self.empty(view.run)),
        ))
    }

    fn session(&self, session: SessionId) -> Result<Option<SessionView>, Problem> {
        Ok(Whole::sessions(self)
            .into_iter()
            .find(|view| view.session.id == session))
    }

    fn left_out(
        &self,
        list: Sifted,
        keep: &Keep,
        after: Option<Place>,
        until: Option<Place>,
    ) -> Result<u64, Problem> {
        let keep = Keep {
            empty: Some(true),
            ..keep.clone()
        };
        let places: Vec<Place> = match list {
            Sifted::Runs => (Views::runs(self, &keep, after, usize::MAX)?.0.iter())
                .map(lists::run_place)
                .collect(),
            Sifted::Agents => (Views::agents(self, &keep, after, usize::MAX)?.0.iter())
                .map(lists::agent_place)
                .collect(),
            Sifted::Sessions => (Views::sessions(self, &keep, after, usize::MAX)?.0.iter())
                .map(lists::session_place)
                .collect(),
        };
        Ok(lists::up_to(places, list.order(), until))
    }

    fn placements(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<PlacementView>, bool), Problem> {
        let placements = Whole::placements(self);
        Ok(kept(
            placements,
            after,
            most,
            Order::NewestFirst,
            lists::placement_place,
            |view| keep.placement(view),
        ))
    }

    fn tasks(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<TaskView>, bool), Problem> {
        let tasks = Whole::tasks(self);
        Ok(kept(
            tasks,
            after,
            most,
            Order::OldestFirst,
            lists::task_place,
            |view| keep.task(view, Whole::project_of(self, view.task.run)),
        ))
    }

    fn accounts(&self) -> Result<Vec<AccountView>, Problem> {
        Ok(Whole::accounts(self))
    }

    fn nodes(&self, narrowed: Option<&BTreeSet<ProjectId>>) -> Result<Vec<NodeView>, Problem> {
        let mut nodes = Whole::nodes(self);
        if let Some(set) = narrowed {
            let sessions = Whole::sessions(self);
            for item in &mut nodes {
                let live = sessions.iter().filter(|view| {
                    view.session.end.is_none()
                        && view.session.placement.node() == item.node
                        && set.contains(&view.project)
                });
                item.narrowed_sessions = Some(u32::try_from(live.count()).unwrap_or(u32::MAX));
            }
        }
        Ok(nodes)
    }

    fn cost_lines(&self, _from: Option<&Day>, _to: Option<&Day>) -> Result<Vec<CostLine>, Problem> {
        Ok(Whole::cost_lines(self))
    }

    fn today(&self) -> Day {
        Whole::today(self)
    }

    fn router_sessions(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<RouterSessionView>, bool), Problem> {
        let items = Whole::router_sessions(self)?;
        Ok(kept(
            items,
            after,
            most,
            Order::NewestFirst,
            lists::router_place,
            |view| keep.router_session(view),
        ))
    }

    fn findings(&self) -> Result<Vec<FindingView>, Problem> {
        Whole::findings(self)
    }
}

/// The lists that the daemon makes beside its projections, from what this crate does not know:
/// the list of the router, from the ledger of shadow mode (block B19) and the projection of cost,
/// and the list of the findings, from the findings that the analyser recorded (block B20).
pub trait Made {
    /// The list of the router, whole and newest first, as [`Views::router_sessions`] orders it:
    /// one item for each session that the projections that make it hold.
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem>;

    /// The item of one session as [`Made::router_sessions`] gives it, or `None` where the list
    /// gives none of this session. The fold writes it as the row of the session in the family
    /// `router` (`rows.rs`), while the projections that make it still hold the session.
    fn router_session(&self, session: SessionId) -> Result<Option<RouterSessionView>, Problem>;

    /// The findings, as [`Views::findings`] gives them.
    fn findings(&self) -> Result<Vec<FindingView>, Problem>;

    /// What the order of the person makes of the accounts of the list `listed` at `at`, where `live` says
    /// on which of them a session runs that has not ended ([`AccountView::state`], [`AccountView::last`]).
    /// An account that it does not name has neither, and a daemon that keeps no order names none.
    fn ordered(
        &self,
        _listed: Known<'_>,
        _live: &dyn Fn(AccountId) -> bool,
        _at: Timestamp,
    ) -> Vec<Ordered> {
        Vec::new()
    }
}

/// What the order of the person makes of one account of the list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ordered {
    /// The account.
    pub account: AccountId,
    /// How the order uses it.
    pub state: Option<AccountState>,
    /// The newest decision of the router that chose it.
    pub last: Option<LastPlacement>,
}

/// The lists of a daemon that makes none: each list empty, as before the first event.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unmade;

impl Made for Unmade {
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
        Ok(Vec::new())
    }

    fn router_session(&self, _session: SessionId) -> Result<Option<RouterSessionView>, Problem> {
        Ok(None)
    }

    fn findings(&self) -> Result<Vec<FindingView>, Problem> {
        Ok(Vec::new())
    }
}

/// The views lent for one judgement: called with what judges by them, which it calls, so that
/// a daemon lends its views under the lock of its hub for that judgement alone and reads its log
/// outside it (`events::read_lent`, `Stream::next_lent`). What judges may be called again with the
/// views as they stand later, where the first held less than it asked for, and its last call alone
/// stands: it keeps nothing of those before.
pub type Lend<'l> = dyn Fn(&mut dyn FnMut(&dyn Views)) + 'l;

/// What the files of the person say, which no event says: the project tree with its moves, the
/// accounts in the person's order with the account of each profile by its key, the names of the
/// nodes and the context windows of the models.
/// The daemon builds it from the definition files of the person (block B11), the project of the
/// home for unfiled work first in its tree; a world that names no project and no node holds that
/// project and the home's node alone.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct World {
    /// The project tree from each position on: the first entry holds from the start of the log,
    /// and each later one after its position, the newest that the projections had reached where
    /// the registry saw the tree move, up to the position of the next.
    pub projects: Vec<(Option<Position>, Vec<Project>)>,
    /// The accounts, in the person's order.
    pub accounts: Vec<Account>,
    /// The account of each profile of the node of the home, by the key by which a reading of a
    /// status names its profile, as the person's accounts file gives it (block B11), the first of a
    /// key standing. The limits of a reading of a session that neither a report nor a placement
    /// gives an account are read as those of the account of its profile by this map (block B10).
    pub profiles: Vec<(ProfileKey, AccountRef)>,
    /// The nodes that the home knows, the home first, with the names the person gave them.
    pub nodes: Vec<(NodeId, Option<String>)>,
    /// How long a node counts as online after its last report (`Online::after_report` of the run
    /// tree): an hour, as in the test kit.
    pub online_after: Duration,
    /// The context window of each model whose window is known, as the harness names the model.
    /// The context of a session on a model that it does not name has no window and no share.
    pub windows: Vec<(DialSetting, Count)>,
}

/// The answer rows of the groups that folded out of memory (`rows.rs`): the rows of one mark, and
/// the log, from which a group that the rows of that mark do not hold is made again by its runs
/// and its sessions where a view of it is asked for.
#[derive(Clone, Copy)]
pub struct Rows<'a> {
    /// The rows.
    pub folds: &'a dyn FoldedRead,
    /// The mark of the rows that the answers read.
    pub mark: Mark,
    /// The log.
    pub log: &'a dyn Reader,
    /// What the folded groups name of the world, which the hub keeps beside the rows.
    pub named: &'a rows::Named,
}

/// The daemon's views: its projections and its world as of one cursor, at the time of the answer,
/// and the answer rows of what folded out of its projections.
#[derive(Clone, Copy)]
pub struct Projected<'a> {
    /// The tree (block B09).
    pub tree: &'a Tree,
    /// The activity of the sessions and the last report of each node, beside the tree (block
    /// B09).
    pub activity: &'a Activity,
    /// Every decision of a placement, whatever its level, beside the tree (block B09).
    pub decisions: &'a Decisions,
    /// Cost, with the cache and the context of each session (block B10).
    pub cost: &'a Cost,
    /// Time, with what each agent used (block B10).
    pub time: &'a Time,
    /// The readings of the limits of the accounts (block B10).
    pub limits: &'a Limits,
    /// The tasks of the runs (block B10).
    pub tasks: &'a Tasks,
    /// The project tree as it stands now.
    pub projects: &'a [Project],
    /// The world.
    pub world: &'a World,
    /// The lists that the daemon makes beside its projections ([`Made`]).
    pub made: &'a dyn Made,
    /// The node of the daemon that answers, online for as long as it answers (`Online::here` of
    /// the run tree), or `None` to judge every node by its reports alone, as the reading of the
    /// test kit does.
    pub here: Option<NodeId>,
    /// The time of the answer.
    pub at: Timestamp,
    /// The answer rows of the groups that folded, or `None` where no group folds: every answer
    /// is then read from the projections alone.
    pub rows: Option<Rows<'a>>,
}

/// B09's activity and B10's projections before their first event: what the daemon answers from
/// until it follows them.
#[derive(Clone, Debug)]
pub struct Unfollowed {
    /// No activity.
    pub activity: Activity,
    /// No decision.
    pub decisions: Decisions,
    /// No cost, priced by a table of no rows in `UTC`.
    pub cost: Cost,
    /// No time.
    pub time: Time,
    /// No reading of a limit.
    pub limits: Limits,
    /// No task.
    pub tasks: Tasks,
}

impl Default for Unfollowed {
    fn default() -> Self {
        let prices = PriceTable::new(PriceTableFields {
            as_of: Timestamp::MIN,
            neutral: Vec::new(),
            tokens: Vec::new(),
            uses: Vec::new(),
        })
        .unwrap_or_else(|_| unreachable!("a table of no rows keeps every rule of a table"));
        Self {
            activity: Activity::default(),
            decisions: Decisions::default(),
            cost: Cost::new(prices, Zone::utc()),
            time: Time::default(),
            limits: Limits::default(),
            tasks: Tasks::default(),
        }
    }
}

impl Views for Projected<'_> {
    fn projects(&self) -> &[Project] {
        self.projects
    }

    fn projects_at(&self, position: &Position) -> &[Project] {
        self.world
            .projects
            .iter()
            .rev()
            .find(|(from, _)| from.is_none_or(|from| position.after(&from) == Some(true)))
            .map_or(self.projects, |(_, tree)| tree.as_slice())
    }

    fn project_of(&self, run: RunId) -> Option<ProjectId> {
        rows::project_of(self, run)
    }

    fn project_views(&self) -> Vec<ProjectView> {
        views::projects(self)
    }

    fn runs(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<RunView>, bool), Problem> {
        rows::runs(self, keep, after, most)
    }

    fn run(&self, run: RunId) -> Result<Option<RunView>, Problem> {
        rows::run(self, run)
    }

    fn run_tree(&self, run: RunId) -> Result<Option<RunTree>, Problem> {
        rows::run_tree(self, run)
    }

    fn agents(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<AgentView>, bool), Problem> {
        rows::agents(self, keep, after, most)
    }

    fn agent(&self, agent: AgentId) -> Result<Option<AgentView>, Problem> {
        rows::agent(self, agent)
    }

    fn uses(&self, agent: AgentId) -> Result<Option<Uses>, Problem> {
        rows::uses(self, agent)
    }

    fn sessions(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<SessionView>, bool), Problem> {
        rows::sessions(self, keep, after, most)
    }

    fn session(&self, session: SessionId) -> Result<Option<SessionView>, Problem> {
        rows::session(self, session)
    }

    fn left_out(
        &self,
        list: Sifted,
        keep: &Keep,
        after: Option<Place>,
        until: Option<Place>,
    ) -> Result<u64, Problem> {
        rows::left_out(self, list, keep, after, until)
    }

    fn placements(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<PlacementView>, bool), Problem> {
        rows::placements(self, keep, after, most)
    }

    fn tasks(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<TaskView>, bool), Problem> {
        let tasks = views::tasks(self, |task| {
            after.is_none_or(|after| Order::OldestFirst.after(lists::task_place(task), after))
                && keep.task(task, self.project_of(task.task.run))
        });
        Ok(kept(
            tasks,
            None,
            most,
            Order::OldestFirst,
            lists::task_place,
            |_| true,
        ))
    }

    fn accounts(&self) -> Result<Vec<AccountView>, Problem> {
        rows::accounts(self)
    }

    fn nodes(&self, narrowed: Option<&BTreeSet<ProjectId>>) -> Result<Vec<NodeView>, Problem> {
        rows::nodes(self, narrowed)
    }

    fn cost_lines(&self, from: Option<&Day>, to: Option<&Day>) -> Result<Vec<CostLine>, Problem> {
        rows::cost_lines(self, from, to)
    }

    /// The day of the answer in the zone in which the projection of cost counts its days.
    fn today(&self) -> Day {
        views::day(self.cost.zone().day(self.at))
    }

    fn router_sessions(
        &self,
        keep: &Keep,
        after: Option<Place>,
        most: usize,
    ) -> Result<(Vec<RouterSessionView>, bool), Problem> {
        rows::router_sessions(self, keep, after, most)
    }

    fn findings(&self) -> Result<Vec<FindingView>, Problem> {
        self.made.findings()
    }
}

/// Every view of the daemon's projections as a whole list, built for every run, agent and session
/// that they hold, as the server read them before it read pages: what a test holds the pages and
/// the reads of [`Projected`] to. No route reads it.
#[derive(Clone, Copy)]
pub struct Every<'a>(pub Projected<'a>);

impl Whole for Every<'_> {
    fn projects(&self) -> &[Project] {
        Views::projects(&self.0)
    }

    fn projects_at(&self, position: &Position) -> &[Project] {
        Views::projects_at(&self.0, position)
    }

    fn project_of(&self, run: RunId) -> Option<ProjectId> {
        self.0.tree.run(run).map(|record| record.project)
    }

    fn project_views(&self) -> Vec<ProjectView> {
        views::projects(&self.0)
    }

    fn runs(&self) -> Vec<RunView> {
        views::every_run(&self.0)
    }

    fn run_tree(&self, run: RunId) -> Option<RunTree> {
        views::run_tree(&self.0, run)
    }

    fn empty(&self, run: RunId) -> bool {
        (self.0.tree.run(run)).is_some_and(|run| views::empty_run(&self.0, run))
    }

    fn agents(&self) -> Vec<AgentView> {
        views::every_agent(&self.0)
    }

    fn uses(&self, agent: AgentId) -> Option<Uses> {
        views::uses(&self.0, agent)
    }

    fn sessions(&self) -> Vec<SessionView> {
        views::every_session(&self.0)
    }

    fn placements(&self) -> Vec<PlacementView> {
        views::every_placement(&self.0)
    }

    fn tasks(&self) -> Vec<TaskView> {
        views::tasks(&self.0, |task| self.0.tree.run(task.task.run).is_some())
    }

    fn accounts(&self) -> Vec<AccountView> {
        views::accounts(&self.0, &[], &[])
    }

    fn nodes(&self) -> Vec<NodeView> {
        views::nodes(&self.0, &[], None)
    }

    fn cost_lines(&self) -> Vec<CostLine> {
        views::cost_lines(&self.0)
    }

    fn today(&self) -> Day {
        Views::today(&self.0)
    }

    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
        self.0.made.router_sessions()
    }

    fn findings(&self) -> Result<Vec<FindingView>, Problem> {
        self.0.made.findings()
    }
}

/// What the tests of the server read from: a project tree, the projects of a few runs, and the
/// texts of events in them, written here from the values of their envelopes.
#[cfg(test)]
pub(crate) mod fixture {
    use hive_core::id::{ProjectId, RunId, SessionId};
    use hive_core::spine::{Project, ProjectFields};
    use hive_store::contract::{MemoryStore, StoreId, Writer};

    use super::*;

    /// The id of the store of a test.
    pub(crate) fn store_id() -> StoreId {
        StoreId::from_uuid(uuid::Uuid::from_bytes([0x5a; 16]))
    }

    /// An id of the kind `T` from the number `n`, of a form that every id of `hive-core` reads.
    pub(crate) fn id<T: core::str::FromStr>(n: u32) -> T {
        format!(
            "019af463-8f9b-7{:03x}-8203-0405060708{:02x}",
            n >> 8,
            n & 0xff
        )
        .parse()
        .unwrap_or_else(|_| unreachable!("the id of a test reads"))
    }

    /// Three projects, `0` with its child `1`, and `2` beside them, and three runs: `0` in project
    /// 1, `1` in project 2 and `2` in project 0.
    #[derive(Clone, Debug)]
    pub(crate) struct Fixed {
        pub(crate) projects: Vec<Project>,
        pub(crate) runs: Vec<(RunId, ProjectId)>,
    }

    impl Fixed {
        pub(crate) fn new() -> Self {
            let project = |n: u32, parent: Option<u32>| {
                Project::new(ProjectFields {
                    id: id(0x100 + n),
                    name: format!("project-{n}").parse().expect("a name"),
                    parent: parent.map(|parent| id(0x100 + parent)),
                    sealed: false,
                })
                .expect("a project")
            };
            let projects = vec![project(0, None), project(1, Some(0)), project(2, None)];
            let runs = [(0, 1), (1, 2), (2, 0)]
                .into_iter()
                .map(|(run, project)| (run_id(run), projects[project].id))
                .collect();
            Self { projects, runs }
        }

        /// The project of index `n`.
        pub(crate) fn project(&self, n: usize) -> ProjectId {
            self.projects[n].id
        }
    }

    pub(crate) fn run_id(n: u32) -> RunId {
        id(0x200 + n)
    }

    pub(crate) fn session_id(n: u32) -> SessionId {
        id(0x300 + n)
    }

    impl Whole for Fixed {
        fn projects(&self) -> &[Project] {
            &self.projects
        }

        fn projects_at(&self, _position: &Position) -> &[Project] {
            &self.projects
        }

        fn project_of(&self, run: RunId) -> Option<ProjectId> {
            self.runs
                .iter()
                .find(|(known, _)| *known == run)
                .map(|(_, project)| *project)
        }

        fn project_views(&self) -> Vec<ProjectView> {
            Vec::new()
        }

        fn runs(&self) -> Vec<RunView> {
            Vec::new()
        }

        fn run_tree(&self, _run: RunId) -> Option<RunTree> {
            None
        }

        fn agents(&self) -> Vec<AgentView> {
            Vec::new()
        }

        fn uses(&self, _agent: AgentId) -> Option<Uses> {
            None
        }

        fn sessions(&self) -> Vec<SessionView> {
            Vec::new()
        }

        fn placements(&self) -> Vec<PlacementView> {
            Vec::new()
        }

        fn accounts(&self) -> Vec<AccountView> {
            Vec::new()
        }

        fn tasks(&self) -> Vec<TaskView> {
            Vec::new()
        }

        fn nodes(&self) -> Vec<NodeView> {
            Vec::new()
        }

        fn cost_lines(&self) -> Vec<CostLine> {
            Vec::new()
        }

        fn today(&self) -> Day {
            "2026-12-06".parse().expect("a day")
        }

        fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
            Ok(Vec::new())
        }

        fn findings(&self) -> Result<Vec<FindingView>, Problem> {
            Ok(Vec::new())
        }
    }

    /// The text of an event of a kind that no build knows, so that a store keeps it unread: the id
    /// of number `id`, of the run `run` and its session or of no run, of the kind `kind`, written
    /// in `version`, which a store holds over a text of a lower version of the same id.
    pub(crate) fn text(id_number: u32, version: u32, run: Option<u32>, kind: &str) -> String {
        let quoted =
            |value: Option<String>| value.map_or_else(|| "null".to_owned(), |v| format!("\"{v}\""));
        format!(
            r#"{{"id":"{}","at":"2026-12-06T09:00:00.000Z","node":"{}","source":"hook","run":{},"agent":null,"session":{},"turn":null,"actor":null,"kind":"{kind}","version":{version},"data":{{"step":{id_number}}}}}"#,
            id::<uuid::Uuid>(0x400 + id_number),
            id::<uuid::Uuid>(0x500),
            quoted(run.map(|run| run_id(run).to_string())),
            quoted(run.map(|run| session_id(run).to_string())),
        )
    }

    /// A store of a test with `texts` appended one at a time.
    pub(crate) fn store_of(texts: &[String]) -> MemoryStore {
        let mut store = MemoryStore::new(store_id());
        for text in texts {
            store
                .append(vec![text.clone()])
                .expect("the store of a test takes a text");
        }
        store
    }
}
