//! The daemon's own views (`server::read::Projected`) against the golden views of the test kit:
//! each golden log of the bench, cut at each checkpoint, in a store in memory, the projections of
//! blocks B09 and B10 rebuilt from that store, and every view that the server answers from held to
//! the views of the checkpoint, and the tasks to what the kit reads of the log
//! (`hive_testkit::mock_api::tasks`), since the golden views hold no list of tasks.
//!
//! The logs play in the world of the bench, as the tests of the numbers of block B10 make it
//! (`crates/hive-store/tests/numbers/world.rs`): its price table from the start of time, the
//! windows of its models, the accounts and the nodes of the first checkpoint, the projects of the
//! checkpoint, the zone of the log, and a node online for the hour after its last report that the
//! kit states (`seed_world().online_for`). No node is the daemon's (`Projected::here` is `None`),
//! so every node is judged by its reports alone, as the reading of the kit judges it.
//!
//! The seed log of the mock plays in its own world (`seed_world`), and every view that the server
//! answers from is held to its views as those of the bench are, with what each session runs with,
//! which the seed log states in a report after each start (#269).
//!
//! Where the views and the projections differ by what a block has not built, the test states the
//! difference and holds it, and does not hide it:
//!
//! - A window that its latest reading reads whole is used up at the first of the readings of its
//!   period that read it whole (block B10, `LimitState::used_up_at`), where the kit states no time
//!   ([`USED_UP`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_api::contract::cost::CostTable;
use hive_api::contract::tasks::TaskView;
use hive_api::contract::views::{
    AccountView, CostSum, IdleFor, NodeState, NodeView, Page, Progress, SessionState, SessionView,
};
use hive_api::server::Answered;
use hive_api::server::read::{Every, Projected, Unmade, Whole, World};
use hive_core::cost::{Count, PriceTable};
use hive_core::event::placement::Level;
use hive_core::id::{AgentId, ExternalId, NodeId, RunId, SessionId};
use hive_core::placement::DialSetting;
use hive_core::task::{TaskId, TaskStatus};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{MemoryStore, Projection, Reader, Store, Writer, rebuild};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::Limits;
use hive_store::projections::tasks::Tasks;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
use hive_testkit::golden::standing::{Standing, Stated, seed_world};
use hive_testkit::mock_api::golden::{Checkpoint, GoldenLog};
use hive_testkit::runner::bench;
use serde::de::DeserializeOwned;

use super::Served;
use super::golden::Logged;

/// Where a difference between a view and the golden views is mended.
const VIEWS: &str = "crates/hive-api/src/server/views.rs";

/// The checkpoints at which a window that its latest reading reads whole is used up, by the rules
/// of the burn rate of block B10, where the kit states no time: the log, the checkpoint and the
/// time. The test of the limits of B10 states the same
/// (`a_window_read_whole_in_a_golden_log_is_used_up_at_its_first_whole_reading`).
const USED_UP: [(&str, u32, &str); 3] = [
    ("export-214", 3442, "2030-01-04T21:13:00.000Z"),
    ("export-214", 3820, "2030-01-04T21:13:00.000Z"),
    ("export-214", 4332, "2030-01-04T21:13:00.000Z"),
];

/// The folders of the golden logs of the bench, in order.
pub fn folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(hive_testkit::golden::logs())
        .expect("the folder of the golden logs of the kit reads")
        .map(|entry| entry.expect("an entry of the folder of the logs").path())
        .filter(|path| path.join(hive_testkit::golden::format::EVENTS).is_file())
        .collect();
    folders.sort();
    folders
}

/// The name of the folder of a golden log.
pub fn name_of(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The world that the bench plays a log in at a checkpoint.
pub fn world_of(log: &GoldenLog, checkpoint: &Checkpoint) -> World {
    let first = &log.views.checkpoints[0];
    World {
        projects: vec![(
            None,
            checkpoint
                .views
                .projects
                .iter()
                .map(|view| view.project.clone())
                .collect(),
        )],
        accounts: first
            .views
            .accounts
            .iter()
            .filter_map(|view| view.account.clone())
            .collect(),
        profiles: Vec::new(),
        nodes: first
            .views
            .nodes
            .iter()
            .map(|view| (view.node, view.name.as_ref().map(ToString::to_string)))
            .collect(),
        online_after: seed_world().online_for,
        windows: bench::MODELS
            .iter()
            .map(|model| {
                (
                    DialSetting::from_reported(model.name).expect("a model of the bench"),
                    Count::new(model.window).expect("a window is a count"),
                )
            })
            .collect(),
    }
}

/// The projections that the daemon follows, rebuilt from a store.
pub struct Rebuilt {
    /// The tree.
    pub tree: Tree,
    /// The activity.
    pub activity: Activity,
    /// Every decision of a placement.
    pub decisions: Decisions,
    /// Cost.
    pub cost: Cost,
    /// Time.
    pub time: Time,
    /// Limits.
    pub limits: Limits,
    /// Tasks.
    pub tasks: Tasks,
}

impl Rebuilt {
    /// The projections of the texts that a store holds, cost priced by `prices` and its days
    /// counted in `zone`.
    pub fn of(store: &MemoryStore, prices: PriceTable, zone: Zone) -> Self {
        let reader = store.reader();
        Self {
            tree: rebuilt_from(Tree::default(), &reader),
            activity: rebuilt_from(Activity::default(), &reader),
            decisions: rebuilt_from(Decisions::default(), &reader),
            cost: rebuilt_from(Cost::new(prices, zone), &reader),
            time: rebuilt_from(Time::default(), &reader),
            limits: rebuilt_from(Limits::default(), &reader),
            tasks: rebuilt_from(Tasks::default(), &reader),
        }
    }

    /// The views over these projections, in a world, at a time, with `here` the node of the
    /// daemon that answers.
    pub fn projected<'a>(
        &'a self,
        world: &'a World,
        here: Option<NodeId>,
        at: Timestamp,
    ) -> Projected<'a> {
        Projected {
            tree: &self.tree,
            activity: &self.activity,
            decisions: &self.decisions,
            cost: &self.cost,
            time: &self.time,
            limits: &self.limits,
            tasks: &self.tasks,
            projects: world
                .projects
                .first()
                .map_or(&[], |(_, projects)| projects.as_slice()),
            world,
            made: &Unmade,
            here,
            at,
            rows: None,
        }
    }

    /// Every view over these projections as whole lists ([`Every`]), as the server read them
    /// before it read pages.
    pub fn every<'a>(&'a self, world: &'a World, here: Option<NodeId>, at: Timestamp) -> Every<'a> {
        Every(self.projected(world, here, at))
    }
}

/// A projection rebuilt from every event that a reader reads.
fn rebuilt_from<P: Projection>(mut projection: P, reader: &dyn Reader) -> P {
    rebuild(&mut projection, reader).expect("the store in memory reads");
    projection
}

/// A store in memory that holds the given lines of a log, each given alone, as the format of a
/// golden log gives them.
pub fn store_of(texts: &[String]) -> MemoryStore {
    let mut store = MemoryStore::new(super::store_id());
    for text in texts {
        store
            .append(vec![text.clone()])
            .unwrap_or_else(|why| panic!("the store takes the line {text}: {why}"));
    }
    store
}

/// The projections of the first `after` lines of a golden log of the bench, in its world.
fn bench_at(log: &GoldenLog, after: u32) -> Rebuilt {
    let zone = Zone::named(&log.views.installation.zone).expect("the zone of a golden log");
    Rebuilt::of(
        &store_of(&log.texts[..after as usize]),
        bench::prices(Timestamp::MIN),
        zone,
    )
}

/// The golden log of the bench of that name.
fn named(name: &str) -> GoldenLog {
    let folder = folders()
        .into_iter()
        .find(|folder| name_of(folder) == name)
        .unwrap_or_else(|| panic!("the kit holds the golden log {name}"));
    GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"))
}

/// The tasks of a golden log at a checkpoint, as the test kit reads the route of the tasks over
/// its texts: the golden views hold no list of tasks.
fn tasks_of(log: &GoldenLog, checkpoint: &Checkpoint) -> Vec<TaskView> {
    let taken = hive_testkit::mock_api::golden::taken(&log.texts);
    hive_testkit::mock_api::tasks(&log.texts, &taken, checkpoint.after, &checkpoint.views)
        .into_iter()
        .map(|(_, view)| view)
        .collect()
}

/// A list of values as their texts, sorted: the cost lines, which the server sums in any order.
fn as_set<T: serde::Serialize>(values: &[T]) -> Vec<String> {
    let mut texts: Vec<String> = values
        .iter()
        .map(|value| serde_json::to_string(value).expect("a view is written as JSON"))
        .collect();
    texts.sort();
    texts
}

/// Every view that the server answers from, over the projections of blocks B09 and B10 rebuilt at
/// each checkpoint of each golden log of the bench, is the view of the checkpoint: the projects,
/// the runs and the tree of each, the agents and what each used, the sessions with their states,
/// caches and contexts, the placements, the accounts with their limits and what each spent today,
/// the nodes, the cost lines, and the day of the answer.
#[test]
fn the_daemon_s_views_are_the_golden_views_at_every_checkpoint() {
    let mut used_up = Vec::new();
    for folder in folders() {
        let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
        let name = name_of(&folder);
        for checkpoint in &log.views.checkpoints {
            let case = format!("{name} after {} events: {VIEWS}", checkpoint.after);
            let world = world_of(&log, checkpoint);
            let rebuilt = bench_at(&log, checkpoint.after);
            let projected = rebuilt.every(&world, None, checkpoint.at);
            let views = &checkpoint.views;
            assert_eq!(projected.today(), checkpoint.today, "the day of {case}");
            assert_eq!(
                projected.project_views(),
                views.projects,
                "the projects of {case}"
            );
            let runs = views.runs.as_slice();
            assert_eq!(projected.runs(), runs, "the runs of {case}");
            let agents = views.agents.as_slice();
            assert_eq!(projected.agents(), agents, "the agents of {case}");
            assert_eq!(
                projected.tasks(),
                tasks_of(&log, checkpoint),
                "the tasks of {case}"
            );
            for run in runs {
                let tree = projected
                    .run_tree(run.run.id)
                    .unwrap_or_else(|| panic!("the tree of the run {} of {case}", run.run.id));
                assert_eq!(&tree.run, run, "the run of the tree of {case}");
                let mut ids: Vec<_> = tree.agents.iter().map(|view| view.agent.id).collect();
                ids.sort();
                let mut of_run: Vec<_> = agents
                    .iter()
                    .filter(|view| view.agent.run == run.run.id)
                    .map(|view| view.agent.id)
                    .collect();
                of_run.sort();
                assert_eq!(ids, of_run, "the agents of the tree of {case}");
                for view in &tree.agents {
                    assert!(
                        agents.contains(view),
                        "the agent {} of the tree of {case} is the agent of the list",
                        view.agent.id
                    );
                }
                for view in &tree.sessions {
                    assert!(
                        views.sessions.contains(view),
                        "the session {} of the tree of {case} is the session of the list",
                        view.session.id
                    );
                }
            }
            for agent in agents {
                let id = agent.agent.id;
                let golden = views
                    .uses
                    .iter()
                    .find(|uses| uses.agent == id)
                    .map(|uses| uses.uses.clone());
                assert_eq!(projected.uses(id), golden, "the uses of {id} of {case}");
            }
            assert_eq!(
                projected.sessions(),
                views.sessions,
                "the sessions of {case}"
            );
            assert_eq!(
                projected.placements(),
                views.placements,
                "the placements of {case}"
            );
            let mut accounts = projected.accounts();
            for account in &mut accounts {
                for limit in &mut account.limits {
                    if let Some(at) = limit.used_up_at.take() {
                        used_up.push((name.clone(), checkpoint.after, at));
                    }
                }
            }
            let golden: Vec<AccountView> = views.accounts.clone();
            assert_eq!(accounts, golden, "the accounts of {case}");
            assert_eq!(projected.nodes(), views.nodes, "the nodes of {case}");
            assert_eq!(
                as_set(&projected.cost_lines()),
                as_set(&views.cost_lines),
                "the cost lines of {case}"
            );
        }
    }
    let stated: Vec<(String, u32, Timestamp)> = USED_UP
        .iter()
        .map(|(name, after, at)| ((*name).to_owned(), *after, at.parse().expect("a time")))
        .collect();
    assert_eq!(
        used_up, stated,
        "a window read whole is used up at its first whole reading, where the kit states no time"
    );
}

/// The state of each session of a list: its id, its state, since when, and what it waits for.
fn states_of(views: &[SessionView]) -> Vec<(SessionId, SessionState, Timestamp, Option<IdleFor>)> {
    views
        .iter()
        .map(|view| (view.session.id, view.state, view.since, view.idle_for))
        .collect()
}

/// A node is online up to and at the time of the world after its last report, and offline a
/// millisecond later; the node of the daemon that answers stays online.
#[test]
fn a_node_is_online_for_the_time_of_the_world_after_its_last_report() {
    let log = named("permission");
    let end = log.views.checkpoints.last().expect("a last checkpoint");
    let world = world_of(&log, end);
    let rebuilt = bench_at(&log, end.after);
    let seen = end.views.nodes[0]
        .seen_at
        .expect("the node of the log reported");
    let until = seen.checked_add(world.online_after).expect("a time");
    let after = until
        .checked_add(Duration::from_millis(1).expect("a millisecond"))
        .expect("a time");
    let node = |here: Option<NodeId>, at: Timestamp| {
        let view = rebuilt.every(&world, here, at).nodes()[0].clone();
        (view.state, view.seen_at)
    };
    assert_eq!(
        [node(None, seen), node(None, until), node(None, after)],
        [
            (NodeState::Online, Some(seen)),
            (NodeState::Online, Some(seen)),
            (NodeState::Offline, Some(seen))
        ],
        "an hour after its last report and no later: {VIEWS}"
    );
    let home = world.nodes[0].0;
    assert_eq!(
        node(Some(home), after),
        (NodeState::Online, Some(seen)),
        "the node that answers: {VIEWS}"
    );
}

/// A session that has not ended is lost from the time its node stops counting as online, and the
/// sessions of the node of the daemon that answers are not: that node reports them while it
/// answers.
#[test]
fn a_session_is_lost_where_its_node_no_longer_reports_but_not_on_the_node_that_answers() {
    let log = named("permission");
    let end = log.views.checkpoints.last().expect("a last checkpoint");
    let world = world_of(&log, end);
    let rebuilt = bench_at(&log, end.after);
    let seen = end.views.nodes[0]
        .seen_at
        .expect("the node of the log reported");
    let until = seen.checked_add(world.online_after).expect("a time");
    let after = until
        .checked_add(Duration::from_millis(1).expect("a millisecond"))
        .expect("a time");
    let states = |here: Option<NodeId>, at: Timestamp| {
        states_of(&rebuilt.every(&world, here, at).sessions())
    };
    let golden = states_of(&end.views.sessions);
    assert!(
        golden
            .iter()
            .any(|(_, state, _, _)| *state != SessionState::Ended),
        "a session of the log has not ended"
    );
    assert_eq!(
        states(None, until),
        golden,
        "while the node counts as online"
    );
    let lost: Vec<_> = golden
        .iter()
        .map(|(id, state, since, idle_for)| {
            if *state == SessionState::Ended {
                (*id, *state, *since, *idle_for)
            } else {
                (*id, SessionState::Lost, until, None)
            }
        })
        .collect();
    assert_eq!(
        states(None, after),
        lost,
        "lost from the end of the hour after the last report: {VIEWS}"
    );
    assert_eq!(
        states(Some(world.nodes[0].0), after),
        golden,
        "on the node that answers: {VIEWS}"
    );
}

/// The accounts are those of the person's list in its order, then those known only by a
/// fingerprint that a reading names, by fingerprint, whatever the order in which their readings
/// came.
#[test]
fn accounts_known_by_a_fingerprint_follow_the_list_by_fingerprint() {
    let log = named("export-214");
    let end = log.views.checkpoints.last().expect("a last checkpoint");
    let world = world_of(&log, end);
    let reading = log
        .texts
        .iter()
        .find(|text| text.contains(r#""kind":"account.limit_observed""#))
        .expect("export-214 reads a limit");
    let print = "6f415836ad1e13bf";
    assert!(reading.contains(print) && reading.contains(r#"7c3b","at""#));
    let another = |id: &str, fingerprint: &str| {
        reading
            .replace(r#"7c3b","at""#, &format!(r#"{id}","at""#))
            .replace(print, fingerprint)
    };
    let mut texts = log.texts.clone();
    texts.push(another("7c3c", "fedcba9876543210"));
    texts.push(another("7c3d", "0123456789abcdef"));
    let rebuilt = Rebuilt::of(
        &store_of(&texts),
        bench::prices(Timestamp::MIN),
        Zone::utc(),
    );
    let order: Vec<String> = rebuilt
        .every(&world, None, end.at)
        .accounts()
        .iter()
        .map(|view| serde_json::to_string(&view.reference).expect("a reference"))
        .collect();
    let mut expected: Vec<String> = world
        .accounts
        .iter()
        .map(|account| format!(r#"{{"kind":"listed","account":"{}"}}"#, account.id))
        .collect();
    expected.extend(
        ["0123456789abcdef", print, "fedcba9876543210"]
            .iter()
            .map(|print| format!(r#"{{"kind":"fingerprint","fingerprint":"{print}"}}"#)),
    );
    assert_eq!(order, expected, "{VIEWS}");
}

/// The seed log of the mock in its world: its projects, its runs and agents with their tasks, its
/// sessions, its placements, its accounts, its two nodes, the home and a named one, and its lines
/// of cost are those of its views at every checkpoint. So the runs that the seed ends in no order
/// of their starts, `teaser-1` and `promo-3` among them, and the agent of `promo-3` that runs in
/// two sessions are held whole (#278). What each session runs with states the model and the
/// account that the seed log reports after each start (#269). Its placements are decisions that the
/// tree does not keep, one at the level `shadow` among them, and the daemon lists them all the same
/// (`views::placements`): a decision in shadow mode is one that the person reads. The seed may hold
/// decisions at other levels beside it, and the views of the checkpoint say each.
#[test]
fn the_views_of_the_seed_are_its_golden_views() {
    let log = GoldenLog::read(&hive_testkit::mock_api::seed::folder())
        .unwrap_or_else(|why| panic!("{why}"));
    let stated = seed_world();
    let world = world_of_seed(&stated);
    let zone = Zone::named(&stated.zone).expect("the zone of the seed");
    let mut decided = Vec::new();
    for checkpoint in &log.views.checkpoints {
        let case = format!("the seed after {} events: {VIEWS}", checkpoint.after);
        let rebuilt = Rebuilt::of(
            &store_of(&log.texts[..checkpoint.after as usize]),
            stated.prices.clone(),
            zone.clone(),
        );
        let projected = rebuilt.every(&world, None, checkpoint.at);
        let views = &checkpoint.views;
        assert_eq!(
            projected.project_views(),
            views.projects,
            "the projects of {case}"
        );
        assert_eq!(projected.runs(), views.runs, "the runs of {case}");
        assert_eq!(projected.agents(), views.agents, "the agents of {case}");
        assert_eq!(
            projected.tasks(),
            tasks_of(&log, checkpoint),
            "the tasks of {case}"
        );
        assert_eq!(
            projected.sessions(),
            views.sessions,
            "the sessions of {case}"
        );
        let placements = projected.placements();
        assert_eq!(placements, views.placements, "the placements of {case}");
        decided.extend(placements.iter().map(|view| view.decided.level));
        assert_eq!(
            projected.accounts(),
            views.accounts,
            "the accounts of {case}"
        );
        assert_eq!(projected.nodes(), views.nodes, "the nodes of {case}");
        assert_eq!(
            as_set(&projected.cost_lines()),
            as_set(&views.cost_lines),
            "the cost lines of {case}"
        );
    }
    assert!(
        decided.contains(&Level::Shadow),
        "the seed decides a placement at the level shadow: {decided:?}"
    );
}

/// The world that the seed log of the mock states, in which it plays.
pub fn world_of_seed(stated: &Stated) -> World {
    World {
        projects: vec![(None, stated.projects.clone())],
        accounts: stated.accounts.clone(),
        profiles: Vec::new(),
        nodes: stated
            .nodes
            .iter()
            .map(|(node, name)| (*node, name.as_ref().map(ToString::to_string)))
            .collect(),
        online_after: stated.online_for,
        windows: stated.windows.clone(),
    }
}

/// What the lines of tasks after the seed log hold: the lines, the session, the run and the agent of
/// the list of a harness, the worker, and the run, the agent and the id of the task that Hive keeps.
struct Mirrored {
    lines: Vec<String>,
    session: SessionId,
    run: RunId,
    agent: AgentId,
    worker: AgentId,
    other_run: RunId,
    other_agent: AgentId,
    kept: TaskId,
}

/// The lines of a list of a harness's tasks after the seed log, in the session of the seed whose
/// run has a second agent: three tasks, `1`, `2` and `3`, made by the agent of the session; the
/// first moved to done, the second to done by a change that comes first in the log and to doing by
/// an earlier one after it, and the third dropped by the second agent of the run, a worker. And a
/// task that Hive keeps, in no session, in a run of another project, owned by an agent of that run
/// and left todo; a task that Hive keeps in a run that the log never started; and a change of a
/// task that the log never made. Neither of the last two is listed.
fn mirrored_list(log: &GoldenLog) -> Mirrored {
    let views = &log
        .views
        .checkpoints
        .last()
        .expect("a last checkpoint")
        .views;
    let (session, worker) = views
        .sessions
        .iter()
        .find_map(|view| {
            let worker = views.agents.iter().find(|agent| {
                agent.agent.run == view.run && agent.agent.id != view.session.agent
            })?;
            Some((view, worker.agent.id))
        })
        .expect("a session of the seed whose run has a second agent");
    let (run, agent, session) = (session.run, session.session.agent, session.session.id);
    let project_of = |run: RunId| {
        views
            .runs
            .iter()
            .find(|view| view.run.id == run)
            .map(|view| view.run.project)
    };
    let other_run = views
        .runs
        .iter()
        .find(|view| Some(view.run.project) != project_of(run))
        .expect("a run of the seed in another project")
        .run
        .id;
    let other_agent = views
        .agents
        .iter()
        .find(|view| view.agent.run == other_run)
        .expect("an agent of the other run")
        .agent
        .id;
    let node = log.views.installation.node;
    let person = log.views.installation.person;
    let mirrored = |harness: &str| {
        TaskId::derived(
            session,
            &ExternalId::from_reported(harness).expect("a harness's id of the test"),
        )
    };
    let event = |id: u8, at: &str, by: AgentId, kind: &str, version: u8, data: String| {
        format!(
            r#"{{"id":"01a24f00-0000-700e-8f00-0000000000{id:02x}","at":"2026-12-06T{at}.000Z","node":"{node}","source":"hook","run":"{run}","agent":"{by}","session":"{session}","turn":null,"actor":{{"kind":"agent","agent":"{by}"}},"kind":"{kind}","version":{version},"data":{data}}}"#
        )
    };
    let made = |id: u8, at: &str, harness: &str| {
        event(
            id,
            at,
            agent,
            "task.created",
            2,
            format!(
                r#"{{"id":"{}","title":null,"description":null,"owner":"{agent}","checklist":[],"ticket":null,"harness_id":"{harness}"}}"#,
                mirrored(harness)
            ),
        )
    };
    let moved = |id: u8, at: &str, harness: &str, status: &str, by: AgentId| {
        event(
            id,
            at,
            by,
            "task.updated",
            1,
            format!(
                r#"{{"task":"{}","status":"{status}","owner":"{by}","checklist":null}}"#,
                mirrored(harness)
            ),
        )
    };
    let at_kept: Timestamp = "2026-12-06T09:59:55.000Z"
        .parse()
        .expect("a time of the test");
    let kept = TaskId::new(at_kept, [0x4b; hive_core::id::RANDOM_BYTES]);
    let title = "5".repeat(64);
    let unstarted = RunId::new(at_kept, [0x52; hive_core::id::RANDOM_BYTES]);
    let stray = TaskId::new(at_kept, [0x53; hive_core::id::RANDOM_BYTES]);
    let lines = vec![
        made(1, "09:59:10", "1"),
        made(2, "09:59:20", "2"),
        made(3, "09:59:30", "3"),
        moved(4, "09:59:40", "1", "done", agent),
        moved(5, "09:59:45", "2", "done", agent),
        moved(6, "09:59:35", "2", "doing", agent),
        moved(7, "09:59:50", "3", "dropped", worker),
        format!(
            r#"{{"id":"01a24f00-0000-700e-8f00-000000000008","at":"{at_kept}","node":"{node}","source":"hive","run":"{other_run}","agent":null,"session":null,"turn":null,"actor":{{"kind":"person","person":"{person}"}},"kind":"task.created","version":1,"data":{{"id":"{kept}","title":"sha256:{title}","description":null,"owner":"{other_agent}","checklist":[],"ticket":null}}}}"#
        ),
        format!(
            r#"{{"id":"01a24f00-0000-700e-8f00-000000000009","at":"{at_kept}","node":"{node}","source":"hive","run":"{unstarted}","agent":null,"session":null,"turn":null,"actor":{{"kind":"person","person":"{person}"}},"kind":"task.created","version":1,"data":{{"id":"{stray}","title":"sha256:{title}","description":null,"owner":"{other_agent}","checklist":[],"ticket":null}}}}"#
        ),
        moved(10, "09:59:58", "9", "doing", agent),
    ];
    Mirrored {
        lines,
        session,
        run,
        agent,
        worker,
        other_run,
        other_agent,
        kept,
    }
}

/// A list of a harness's tasks, mirrored into the seed log of the mock beside a task that Hive
/// keeps in a run of another project, is counted on the cards of its run and of its agents and
/// listed by the route of the tasks over the daemon's projections as the kit reads the log: the
/// runs and the agents are those of the kit's own reading of the log (`Standing`), counts of tasks
/// and all; the route gives what it gives over the kit's reading of the route
/// (`hive_testkit::mock_api::tasks`), and each narrowing, by project, run, owner and session, gives
/// the tasks that it names and no other; and a walk of one item a page gives the whole list.
#[test]
fn a_mirrored_list_is_counted_and_listed_as_the_kit_reads_it() {
    let seed = GoldenLog::read(&hive_testkit::mock_api::seed::folder())
        .unwrap_or_else(|why| panic!("{why}"));
    let Mirrored {
        lines,
        session,
        run,
        agent,
        worker,
        other_run,
        other_agent,
        kept,
    } = mirrored_list(&seed);
    let mut texts = seed.texts.clone();
    texts.extend(lines);
    let stated = seed_world();
    let world = world_of_seed(&stated);
    let zone = Zone::named(&stated.zone).expect("the zone of the seed");
    let mut last = seed
        .views
        .checkpoints
        .last()
        .expect("a last checkpoint")
        .clone();
    let mut standing = Standing::new(seed_world());
    for text in &texts {
        standing
            .take(text)
            .unwrap_or_else(|why| panic!("the kit reads the line {text}: {why:?}"));
    }
    last.after = u32::try_from(texts.len()).expect("a few lines");
    last.views = standing.views(last.at);
    let rebuilt = Rebuilt::of(&store_of(&texts), stated.prices.clone(), zone);
    let projected = rebuilt.every(&world, None, last.at);
    assert_eq!(projected.runs(), last.views.runs, "the runs: {VIEWS}");
    assert_eq!(projected.agents(), last.views.agents, "the agents: {VIEWS}");
    let counted = |of: Option<Progress>| of.map(|progress| (progress.done, progress.of));
    let run_view = |id: RunId| {
        projected
            .runs()
            .into_iter()
            .find(|view| view.run.id == id)
            .expect("a run of the tasks")
    };
    let of_agent = |id: AgentId| {
        projected
            .agents()
            .into_iter()
            .find(|view| view.agent.id == id)
            .and_then(|view| counted(view.tasks))
    };
    assert_eq!(
        (
            counted(run_view(run).tasks),
            of_agent(agent),
            of_agent(worker),
            counted(run_view(other_run).tasks),
            of_agent(other_agent)
        ),
        (
            Some((2, 3)),
            Some((2, 3)),
            Some((0, 0)),
            Some((0, 1)),
            Some((0, 2))
        ),
        "the run counts its four tasks but the dropped one, two done and the one that only a change names doing; its agent owns the two and that one, and the worker the dropped one; the other run counts the task that Hive keeps, todo, and its agent that one and the one in the run that the log never started"
    );
    let project = run_view(run).run.project;
    let other_project = run_view(other_run).run.project;
    let mut views = seed.views.clone();
    views.checkpoints.push(last.clone());
    let log = Arc::new(GoldenLog { texts, views });
    let listed = projected.tasks();
    assert_eq!(listed, tasks_of(&log, &last), "the tasks: {VIEWS}");
    let named = |view: &TaskView| {
        (
            view.task
                .harness_id
                .as_ref()
                .map_or_else(|| view.task.id.to_string(), |id| id.as_str().to_owned()),
            view.task.status,
            view.session,
        )
    };
    let all = [
        ("1".to_owned(), TaskStatus::Done, Some(session)),
        ("2".to_owned(), TaskStatus::Done, Some(session)),
        ("3".to_owned(), TaskStatus::Dropped, Some(session)),
        (kept.to_string(), TaskStatus::Todo, None),
    ];
    assert_eq!(
        listed.iter().map(named).collect::<Vec<_>>(),
        all,
        "the list of the harness in its order, each in the status of its latest change, then the task that Hive keeps"
    );
    let logged = Logged::new(Arc::clone(&log), super::store_id(), last.after);
    let mut served = Served::new(logged);
    for (target, expected) in [
        ("/v1/tasks".to_owned(), &all[..]),
        (format!("/v1/tasks?run={run}"), &all[..3]),
        (format!("/v1/tasks?run={other_run}"), &all[3..]),
        (format!("/v1/tasks?agent={agent}"), &all[..2]),
        (format!("/v1/tasks?agent={worker}"), &all[2..3]),
        (format!("/v1/tasks?agent={other_agent}"), &all[3..]),
        (format!("/v1/tasks?session={session}"), &all[..3]),
        // The project of the other run lies under the project of the list, so that one names
        // every task, and the other one the task that Hive keeps alone.
        (format!("/v1/tasks?project={project}"), &all[..]),
        (format!("/v1/tasks?project={other_project}"), &all[3..]),
        (
            format!("/v1/tasks?project={project}&agent={agent}"),
            &all[..2],
        ),
    ] {
        let golden: Page<TaskView> = get_over(&mut served, None, &target);
        let answered: Page<TaskView> = get_over(&mut served, Some(&projected), &target);
        assert_eq!(answered, golden, "GET {target}: {VIEWS}");
        assert_eq!(
            answered.items.iter().map(named).collect::<Vec<_>>(),
            expected,
            "GET {target}: the tasks that it names"
        );
    }
    let mut walked = Vec::new();
    let mut target = "/v1/tasks?limit=1".to_owned();
    for _ in 0..=all.len() {
        let page: Page<TaskView> = get_over(&mut served, Some(&projected), &target);
        walked.extend(page.items);
        match page.next {
            Some(next) => target = format!("/v1/tasks?limit=1&next={}", next.as_str()),
            None => break,
        }
    }
    assert_eq!(walked, listed, "a walk of one task a page");
}

/// What an account spent today is what the requests of the day of the answer cost: a day after the
/// last checkpoint of a log, no account spent anything, and the lines of cost are as they were.
#[test]
fn an_account_spent_today_what_the_requests_of_the_day_of_the_answer_cost() {
    let log = named("export-214");
    let end = log.views.checkpoints.last().expect("a last checkpoint");
    let world = world_of(&log, end);
    let rebuilt = bench_at(&log, end.after);
    let spent = |at: Timestamp| {
        rebuilt
            .every(&world, None, at)
            .accounts()
            .into_iter()
            .map(|view| view.today.money.micros())
            .collect::<Vec<_>>()
    };
    let golden: Vec<u64> = end
        .views
        .accounts
        .iter()
        .map(|view| view.today.money.micros())
        .collect();
    assert!(
        golden.iter().any(|money| *money > 0),
        "an account of the log spent something on its last day"
    );
    assert_eq!(spent(end.at), golden, "on the day of the checkpoint");
    let day_after = end
        .at
        .checked_add(Duration::from_millis(86_400_000).expect("a day"))
        .expect("a time");
    assert_eq!(
        spent(day_after),
        vec![0; golden.len()],
        "a day later, nothing was spent that day: {VIEWS}"
    );
    assert_eq!(
        as_set(&rebuilt.every(&world, None, day_after).cost_lines()),
        as_set(&end.views.cost_lines),
        "the lines of cost stay"
    );
}

/// The body of a `GET` that the server of a test answered `200`, read as `T`, the server reading
/// `over` where it is given and the golden views where it is not.
fn get_over<T: DeserializeOwned>(
    served: &mut Served,
    over: Option<&dyn hive_api::server::read::Views>,
    target: &str,
) -> T {
    match served.answered_over(over, "GET", target, b"") {
        Answered::Whole(answer) => {
            assert_eq!(
                answer.status,
                200,
                "GET {target}: {}",
                String::from_utf8_lossy(&answer.body)
            );
            serde_json::from_slice(&answer.body).unwrap_or_else(|why| panic!("GET {target}: {why}"))
        }
        Answered::Stream(_) | Answered::List(_) => panic!("GET {target} is answered whole"),
    }
}

/// The share of the chosen projects that the routes mark over the projections is the share that
/// they mark over the golden views, at every checkpoint of every golden log of the bench and for
/// each project of the checkpoint: what each account spent today on those projects
/// (`narrowed_today`), the live sessions of each node on them (`narrowed_sessions`), and the table
/// of their cost by project, account, day and model.
#[test]
fn the_routes_mark_the_share_of_the_chosen_projects_as_over_the_golden_views() {
    let mut spent = 0_usize;
    for folder in folders() {
        let log = Arc::new(GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}")));
        let name = name_of(&folder);
        for checkpoint in &log.views.checkpoints {
            let world = world_of(&log, checkpoint);
            let rebuilt = bench_at(&log, checkpoint.after);
            let projected = rebuilt.projected(&world, None, checkpoint.at);
            let logged = Logged::new(Arc::clone(&log), super::store_id(), checkpoint.after);
            let mut served = Served::new(logged);
            for view in &checkpoint.views.projects {
                let project = view.project.id;
                let case = format!(
                    "{name} after {} events, project {project}: {VIEWS}",
                    checkpoint.after
                );
                let marked = |page: Page<AccountView>| {
                    let items: Vec<(String, Option<CostSum>)> = page
                        .items
                        .iter()
                        .map(|item| {
                            let reference = serde_json::to_string(&item.reference);
                            (reference.expect("a reference"), item.narrowed_today)
                        })
                        .collect();
                    (page.narrowed, items)
                };
                let target = format!("/v1/accounts?project={project}");
                let golden = marked(get_over(&mut served, None, &target));
                let answered = marked(get_over(&mut served, Some(&projected), &target));
                assert_eq!(answered, golden, "the accounts of {case}");
                spent += golden
                    .1
                    .iter()
                    .filter(|(_, today)| today.is_some_and(|sum| sum.money.micros() > 0))
                    .count();
                let sessions = |page: Page<NodeView>| {
                    let items: Vec<_> = page
                        .items
                        .iter()
                        .map(|item| (item.node, item.narrowed_sessions))
                        .collect();
                    (page.narrowed, items)
                };
                let target = format!("/v1/nodes?project={project}");
                let golden = sessions(get_over(&mut served, None, &target));
                let answered = sessions(get_over(&mut served, Some(&projected), &target));
                assert_eq!(answered, golden, "the nodes of {case}");
                let target = format!("/v1/cost?by=project,account,day,model&project={project}");
                let golden: CostTable = get_over(&mut served, None, &target);
                let answered: CostTable = get_over(&mut served, Some(&projected), &target);
                assert_eq!(answered, golden, "the cost of {case}");
            }
        }
    }
    assert!(
        spent > 0,
        "an account spent something today on a chosen project"
    );
}
