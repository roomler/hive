//! What the server answers from: every view of phase 1 as of one cursor ([`Views`]), and the
//! daemon's own views, made from its projections and its world ([`Projected`]).
//!
//! The server answers every route but those of events from [`Views`], the lists of the contract
//! unnarrowed and in the order of each route, as the golden views of the test kit hold them
//! (`hive_testkit::mock_api::golden::Views`). It narrows, filters and pages them itself
//! (`lists.rs`). So one server answers from two sources alike:
//!
//! - the daemon's [`Projected`]: the tree and the activity of the run tree (block B09), cost, time,
//!   limits and tasks (block B10), mapped into the views in `views.rs`, with the world that the
//!   files of the person say ([`World`], block B11);
//! - in a test, the golden views of a checkpoint, behind a type of the test that holds them.
//!
//! The list of the router and the list of the findings are made by the daemon's own crate, from
//! projections that this crate does not know: the ledger of shadow mode (block B19) beside the
//! projection of cost, and the findings that the detectors of the analyser recorded (block B20)
//! beside the tree. They reach [`Projected`] through [`Made`].
//!
//! The events are read from the store itself (`events.rs`), never from a view.

use hive_core::account::Account;
use hive_core::cost::{Count, PriceTable, PriceTableFields};
use hive_core::id::{AgentId, NodeId, ProfileKey, ProjectId, RunId};
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::spine::Project;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::Position;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::Limits;
use hive_store::projections::tasks::Tasks;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;

use super::views;
use crate::contract::cost::CostLine;
use crate::contract::error::Problem;
use crate::contract::findings::FindingView;
use crate::contract::query::Day;
use crate::contract::router::RouterSessionView;
use crate::contract::tasks::TaskView;
use crate::contract::views::{
    AccountView, AgentView, NodeView, PlacementView, ProjectView, RunTree, RunView, SessionView,
    Uses,
};

/// Every view of phase 1, as of the cursor of the answer.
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

    /// The runs, newest first.
    fn runs(&self) -> Vec<RunView>;

    /// The tree of one run, or `None` where the log holds no start of it.
    fn run_tree(&self, run: RunId) -> Option<RunTree>;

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

    /// The cost lines, the finest grain of cost, which the server sums by `cost::table`.
    fn cost_lines(&self) -> Vec<CostLine>;

    /// The day of the answer in the zone of the installation, in which the share of a day is
    /// counted (`narrowed_today`).
    fn today(&self) -> Day;

    /// The list of the router: one item for each session that the server knows, newest first by
    /// the start of the session and then by its id, as `sessions.list` orders its items. A list
    /// that cannot be made, as one with a sum past what the API holds, is refused.
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem>;

    /// The findings of the detectors: one item for each finding about a run whose project the
    /// server knows, newest first by its time and then by the id of its event, as
    /// `placements.list` orders its items.
    fn findings(&self) -> Vec<FindingView>;
}

/// The lists that the daemon makes beside its projections, from what this crate does not know:
/// the list of the router, from the ledger of shadow mode (block B19) and the projection of cost,
/// and the list of the findings, from the findings that the analyser recorded (block B20).
pub trait Made {
    /// The list of the router, as [`Views::router_sessions`] gives it.
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem>;

    /// The findings, as [`Views::findings`] gives them.
    fn findings(&self) -> Vec<FindingView>;
}

/// The lists of a daemon that makes none: each list empty, as before the first event.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unmade;

impl Made for Unmade {
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
        Ok(Vec::new())
    }

    fn findings(&self) -> Vec<FindingView> {
        Vec::new()
    }
}

/// The views lent for one judgement: called with what judges by them, which it calls once, so that
/// a daemon lends its views under the lock of its hub for that judgement alone and reads its log
/// outside it (`events::read_lent`, `Stream::next_lent`).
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

/// The daemon's views: its projections and its world as of one cursor, at the time of the answer.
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
        self.tree.run(run).map(|record| record.project)
    }

    fn project_views(&self) -> Vec<ProjectView> {
        views::projects(self)
    }

    fn runs(&self) -> Vec<RunView> {
        views::runs(self)
    }

    fn run_tree(&self, run: RunId) -> Option<RunTree> {
        views::run_tree(self, run)
    }

    fn agents(&self) -> Vec<AgentView> {
        views::agents(self)
    }

    fn uses(&self, agent: AgentId) -> Option<Uses> {
        views::uses(self, agent)
    }

    fn sessions(&self) -> Vec<SessionView> {
        views::sessions(self)
    }

    fn placements(&self) -> Vec<PlacementView> {
        views::placements(self)
    }

    fn tasks(&self) -> Vec<TaskView> {
        views::tasks(self)
    }

    fn accounts(&self) -> Vec<AccountView> {
        views::accounts(self)
    }

    fn nodes(&self) -> Vec<NodeView> {
        views::nodes(self)
    }

    fn cost_lines(&self) -> Vec<CostLine> {
        views::cost_lines(self)
    }

    /// The day of the answer in the zone in which the projection of cost counts its days.
    fn today(&self) -> Day {
        views::day(self.cost.zone().day(self.at))
    }

    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
        self.made.router_sessions()
    }

    fn findings(&self) -> Vec<FindingView> {
        self.made.findings()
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

    impl Views for Fixed {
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

        fn findings(&self) -> Vec<FindingView> {
            Vec::new()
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
