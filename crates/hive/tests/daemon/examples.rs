//! The real server against every request and response example of the contract
//! (`hive_testkit::mock_api::check`), the first line of the checklist of the block, and the views
//! of the real daemon against the golden views of the kit.
//!
//! Each test starts the daemon in the process of the test, in a home of its own whose store holds
//! the lines of a golden log, appended in the order of the log in one batch up to each checkpoint
//! (`append`), on the simulated clock of the kit at the time of a checkpoint
//! (`listen::start_given`). The daemon serves on a thread of the test until the test stops it.
//!
//! The check of the examples runs twice: on the stand-in (`Given::stand_in`), the golden views of
//! the seed at its last checkpoint, with the events of the seed from the daemon's own store; and on
//! the daemon's own views, in the world of the seed (`seed_world`), whose log states the model and
//! the account of its sessions (#269). Each run holds that the check left out exactly the resources
//! that this build does not serve and that are not reserved, as the server's list of what it serves
//! and the crates that the daemon names give them, and that none of them is of phase 1. The views of the daemon's own projections are held to
//! the golden views at every checkpoint of every golden log and of the seed
//! (`views_match_the_golden_views_at_every_checkpoint`).

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, mpsc};
use std::thread;
use std::time::Duration as Wait;

use hive::cli::client::read_answer;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::hub::{Given, ONLINE_AFTER_REPORT_MS};
use hive::daemon::ids::write_ids;
use hive::daemon::listen::{Config, Started, serve, start_given};
use hive::daemon::parts;
use hive::daemon::router::Policies;
use hive_analyse::findings::rated::{FILE, LEAST_RATED};
use hive_api::contract::findings::FindingView;
use hive_api::contract::resource::Resource;
use hive_api::contract::router::{RouterDecision, RouterSessionView};
use hive_api::contract::tasks::TaskView;
use hive_api::contract::views::{
    AccountView, AgentView, NodeView, Page, PlacementView, ProjectView, RunView, SessionView,
};
use hive_api::server::SERVES;
use hive_api::server::read::World;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::cost::Count;
use hive_core::placement::Tier;
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::time::{Duration, Timestamp};
use hive_router::contract::{Dial, Policy};
use hive_router::shadow::decide::Facts;
use hive_router::shadow::writer::OfRoutes;
use hive_store::contract::{Appended, Position, Writer};
use hive_store::ingest::Home as Ids;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_testkit::golden::standing::seed_world;
use hive_testkit::mock_api::check::{DEV_ORIGIN, run_bounded_asking};
use hive_testkit::mock_api::golden::{Checkpoint, GoldenLog};
use hive_testkit::runner::bench;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde::de::DeserializeOwned;
use tokio::sync::oneshot;

use crate::golden::{Golden, finding_items, router_items};

/// The most that a test waits for each step: a socket and channel timeout far past what a step
/// takes, which only a failure reaches.
const WAIT: Wait = Wait::from_secs(60);

/// The bound of the test of the views at every checkpoint, under the three minutes after which
/// nextest stops a test (`.config/nextest.toml`): the test fails at the first checkpoint that it
/// has not reached by then, and names it, where nextest would stop it and say nothing.
const VIEWS_WITHIN: Wait = Wait::from_secs(150);

/// The time of the last checkpoint of the seed, at which the examples of the contract are written.
const SEED_AT: &str = "2026-12-06T10:00:00.000Z";

/// The windows of the bench whose readings are used up at a time that the kit does not state,
/// which the daemon states at their first whole reading: by the log and the checkpoint, as the
/// test of the server holds them (`tests/server/projected.rs`, `USED_UP`).
const USED_UP: &[(&str, u32, &str)] = &[
    ("export-214", 3442, "2030-01-04T21:13:00.000Z"),
    ("export-214", 3820, "2030-01-04T21:13:00.000Z"),
    ("export-214", 4332, "2030-01-04T21:13:00.000Z"),
];

/// Appends to the store of `home` the lines `lines` of `log` in one batch, in the order of the
/// log, and gives the position that each line took, or `None` for a line that the store kept out.
/// The store takes a batch as it takes its lines one by one, each line that is new or replaces
/// another a change at a position of its own ([`Writer::append`]), and commits it once, with one
/// sync of the disk. A line appended alone was a commit and a sync of its own: some eighteen
/// thousand for the golden logs, which held the test of the views for most of two minutes on a
/// runner of Windows, and past the three of nextest on a slow one. The store closes before the
/// daemon opens it.
fn append(home: &Path, log: &GoldenLog, lines: core::ops::Range<usize>) -> Vec<Option<Position>> {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(11)).expect("seeded entropy draws");
    let mut store = SqliteStore::open(
        home,
        made,
        &Roots::of_this_process(),
        hive::cli::db::pause(),
    )
    .unwrap_or_else(|why| panic!("the store of the home opens: {why}"))
    .store;
    let texts = log.texts[lines.clone()].to_vec();
    let positions = if texts.is_empty() {
        Vec::new()
    } else {
        store
            .append(texts)
            .unwrap_or_else(|why| panic!("the store takes the lines {lines:?} of the log: {why}"))
            .iter()
            .map(|appended| match appended {
                Appended::New(position) | Appended::Replaced { position, .. } => Some(*position),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        positions.len(),
        lines.len(),
        "the store says what became of each line of the batch"
    );
    store
        .close()
        .unwrap_or_else(|why| panic!("the store closes: {why}"));
    positions
}

/// A daemon of a test, serving on a thread until the test stops it.
struct Serving {
    port: u16,
    token: String,
    proof: String,
    /// Whether the daemon runs with the setting steer on.
    steer: bool,
    stop: Option<oneshot::Sender<()>>,
    end: mpsc::Receiver<std::io::Result<()>>,
}

impl Serving {
    /// The daemon of `home` started at `at`, in the mode of development where `dev`, its hub given
    /// `beside`, serving on a thread.
    fn start(home: &Path, at: Timestamp, dev: bool, beside: Given) -> Self {
        let started: Started = start_given(
            &Config {
                home: home.to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: dev.then(|| DEV_ORIGIN.to_owned()),
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
            beside,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test starts: {why}"));
        let (port, token, proof) = (
            started.port,
            started.token.as_str().to_owned(),
            started.proof.text(),
        );
        let hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let steer = hub.door().steer;
        drop(hub);
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve(started, async move {
                let _ = stops.await;
            });
            let _ = ended.send(served);
        });
        Self {
            port,
            token,
            proof,
            steer,
            stop: Some(stop),
            end,
        }
    }

    /// The body of `GET target`, answered `200`, read as `T`.
    fn get<T: DeserializeOwned>(&self, target: &str) -> T {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        let request = format!(
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
            self.port, self.token
        );
        stream
            .write_all(request.as_bytes())
            .unwrap_or_else(|why| panic!("GET {target}: the request is not written: {why}"));
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        let answered = read_answer(&answer).unwrap_or_else(|| {
            panic!(
                "GET {target}: the answer does not read: {}",
                String::from_utf8_lossy(&answer)
            )
        });
        assert_eq!(
            answered.status,
            200,
            "GET {target}: {}",
            String::from_utf8_lossy(&answered.body)
        );
        serde_json::from_slice(&answered.body)
            .unwrap_or_else(|why| panic!("GET {target}: the body is JSON: {why}"))
    }

    /// Every item of a list that pages, page after page.
    fn all<T: DeserializeOwned>(&self, path: &str) -> Vec<T> {
        let mut items = Vec::new();
        let mut target = format!("{path}?limit=1000");
        loop {
            let page: Page<T> = self.get(&target);
            items.extend(page.items);
            let Some(next) = page.next else { break };
            target = format!("{path}?limit=1000&next={}", next.as_str());
        }
        items
    }

    /// Stops the daemon, and waits within [`WAIT`] until its serving ended well.
    fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.end
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the serving did not end within {WAIT:?}: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }
}

/// The seed log of the mock.
fn seed() -> GoldenLog {
    GoldenLog::read(&hive_testkit::mock_api::seed::folder()).unwrap_or_else(|why| panic!("{why}"))
}

/// The ids of a home of a node that no golden log names, so that the node that answers is no node
/// of a log, and every node of a log is judged by its reports, as the kit judges it.
fn own_ids(log: &GoldenLog) -> Ids {
    Ids {
        node: hive_core::id::NodeId::new(Timestamp::MIN, [0x5a; hive_core::id::RANDOM_BYTES]),
        person: log.views.installation.person,
        unfiled: hive_core::id::ProjectId::new(Timestamp::MIN, [0x5b; hive_core::id::RANDOM_BYTES]),
    }
}

/// The ids of a home whose node and person are those of the installation of `log`, as the
/// examples of the contract name them.
fn ids_of(log: &GoldenLog, unfiled: hive_core::id::ProjectId) -> Ids {
    Ids {
        node: log.views.installation.node,
        person: log.views.installation.person,
        unfiled,
    }
}

/// An item of the router without what the server makes of the requests of its session, its
/// prediction and its drift, which a golden log does not give (`router_items`).
fn of_the_log(mut item: RouterSessionView) -> RouterSessionView {
    item.prediction = None;
    item.drift = None;
    item
}

/// A finding without the words of its detector and whether its detector is shown, which the mock
/// does not make as a build does (`finding_items`).
fn found(mut item: FindingView) -> FindingView {
    item.statement.clear();
    item.shown = false;
    item
}

/// The resources of the contract that a daemon of this build does not serve where its setting steer
/// is as `steer` says, and that are not reserved: those that the check would leave out of it, from
/// what the server serves ([`SERVES`]) and from the resources of the crates that the daemon names
/// and that stand with that setting ([`parts::serves`]), and not from a list of names. It holds no resource of phase 1, as the build serves every one:
/// what it holds is of a later phase that the contract builds before the daemon serves it, as
/// `secrets` behind the switch of phase 2.
fn not_served(steer: bool) -> std::collections::BTreeSet<&'static str> {
    let wired: Vec<Resource> = parts::serves()
        .iter()
        .filter(|serve| serve.stands(steer))
        .flat_map(|serve| serve.resources().iter().copied())
        .collect();
    Resource::ALL
        .into_iter()
        .filter(|resource| {
            !resource.reserved() && !SERVES.contains(resource) && !wired.contains(resource)
        })
        .map(Resource::name)
        .collect()
}

/// Runs the whole check of the examples against the daemon of a test under the bounds that end it
/// well within the three minutes of nextest (#164), stops the daemon, and holds that the check
/// found no failure and left out exactly the resources that this build does not serve
/// ([`not_served`]), none of them of phase 1.
fn checked(serving: Serving) {
    let (failures, asked) = run_bounded_asking(
        &format!("127.0.0.1:{}", serving.port),
        &serving.token,
        &serving.proof,
        Wait::from_secs(10),
        Wait::from_secs(120),
    );
    let steer = serving.steer;
    serving.stop();
    assert!(
        failures.is_empty(),
        "{} failures of the check:\n{}",
        failures.len(),
        failures
            .iter()
            .map(|failure| format!("{}: {}", failure.place, failure.what))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let unserved = not_served(steer);
    assert_eq!(
        Resource::ALL
            .into_iter()
            .filter(|resource| resource.phase() == Some(1))
            .map(Resource::name)
            .filter(|name| unserved.contains(name))
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::new(),
        "the resources of phase 1 that this build does not serve"
    );
    assert_eq!(
        asked.unserved, unserved,
        "the resources that the check left out, as this build does not serve them"
    );
}

#[test]
fn the_real_server_satisfies_every_example_of_the_contract() {
    let home = Home::new("examples").expect("a home of the test");
    let log = seed();
    let last = log.views.checkpoints.last().expect("a last checkpoint");
    let unfiled = last.views.projects[0].project.id;
    write_ids(home.folder(), &ids_of(&log, unfiled)).expect("the ids of the home are written");
    let positions = append(home.folder(), &log, 0..log.texts.len());
    let after = last.after;
    let at: Timestamp = SEED_AT.parse().expect("a time");
    assert_eq!(
        last.at, at,
        "the examples are written at the last checkpoint of the seed"
    );
    let stand_in = Golden::new(Arc::new(log), after, positions);
    let serving = Serving::start(
        home.folder(),
        at,
        true,
        Given {
            stand_in: Some(Arc::new(stand_in)),
            ..Given::default()
        },
    );
    checked(serving);
}

#[test]
fn the_real_server_satisfies_every_example_of_the_contract_on_its_own_views() {
    let home = Home::new("examples-own").expect("a home of the test");
    let log = seed();
    let last = log.views.checkpoints.last().expect("a last checkpoint");
    write_ids(
        home.folder(),
        &ids_of(&log, last.views.projects[0].project.id),
    )
    .expect("the ids of the home are written");
    append(home.folder(), &log, 0..log.texts.len());
    let (world, prices) = seed_world_of();
    let serving = Serving::start(
        home.folder(),
        last.at,
        true,
        Given {
            world,
            prices: Some(prices),
            ..Given::default()
        },
    );
    checked(serving);
}

/// Takes from an account of the daemon what the order of the person makes of it, which the views of the
/// kit do not state. The daemon says a state of each account of the list and of no other, and the newest
/// of `placements`, which stand newest first, that chose it.
fn unordered(account: &mut AccountView, placements: &[PlacementView]) {
    let state = account.state.take();
    assert_eq!(state.is_some(), account.account.is_some(), "{state:?}");
    let chosen = account
        .account
        .as_ref()
        .map(|one| AccountRef::Listed { account: one.id });
    let newest = chosen.and_then(|chosen| {
        let mut all = placements.iter();
        all.find(|view| view.decided.placement.account.as_ref() == Some(&chosen))
    });
    let last = account.last.take();
    assert_eq!(
        last.map(|last| (last.event, last.at, last.session, last.decided)),
        newest.map(|view| (view.event, view.at, view.session, view.decided.clone()))
    );
}

/// The world of the seed as the kit states it, and its price table.
fn seed_world_of() -> (World, hive_core::cost::PriceTable) {
    let stated = seed_world();
    let world = World {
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
    };
    (world, stated.prices)
}

/// The world in which the bench plays a log at a checkpoint: the projects of the checkpoint, the
/// accounts and the nodes of the first checkpoint, the windows of the models of the bench, and a
/// node online for the hour after its last report, as the test of the server makes it.
fn bench_world(log: &GoldenLog, checkpoint: &Checkpoint) -> World {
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
        online_after: Duration::from_millis(ONLINE_AFTER_REPORT_MS).expect("an hour"),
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

/// The golden logs of the kit's own folder, by name.
fn bench_logs() -> Vec<(String, PathBuf)> {
    let mut folders: Vec<(String, PathBuf)> = std::fs::read_dir(hive_testkit::golden::logs())
        .expect("the folder of the golden logs reads")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join(hive_testkit::golden::format::EVENTS).is_file())
        .map(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            (name, path)
        })
        .collect();
    folders.sort();
    folders
}

/// The tasks of a golden log at a checkpoint, as the test kit reads the route of the tasks over
/// its texts (`hive_testkit::mock_api::tasks`): the golden views hold no list of tasks.
fn tasks_of(log: &GoldenLog, checkpoint: &Checkpoint) -> Vec<TaskView> {
    let taken = hive_testkit::mock_api::golden::taken(&log.texts);
    hive_testkit::mock_api::tasks(&log.texts, &taken, checkpoint.after, &checkpoint.views)
        .into_iter()
        .map(|(_, view)| view)
        .collect()
}

/// The daemon, started on its own store and its own projections at each checkpoint of each golden
/// log of the kit, answers the golden views of the checkpoint over its socket: the projects, the
/// runs and the agents with their counts of tasks, the sessions, the placements, the list of the
/// router as the mock makes it but for what the server makes of the requests (`of_the_log`), the
/// findings as the mock makes them but for their words and whether they are shown (`found`), the
/// accounts with their limits, and the nodes, and the tasks as the kit reads them from the log.
/// The store of its home grows by the lines of each checkpoint while the daemon is stopped, and the
/// daemon rebuilds its projections from it at its start, in the world of the bench and with its
/// price table. Its node is a node of its own, which no log names (`own_ids`), so that every node
/// of a log is judged by its reports, as the kit judges it.
///
/// The seed is held as the test of the server holds it, in its own world: every view, so the runs
/// that it ends in no order of their starts and the agent of `promo-3` that runs in two sessions
/// (#278), with what each session runs with, which states the model and the account that the seed
/// log reports after each start (#269).
#[test]
fn views_match_the_golden_views_at_every_checkpoint() {
    let bound = Deadline::after(VIEWS_WITHIN);
    let within = |case: &str| {
        assert!(
            !bound.passed(),
            "the test of the views did not reach {case} within {VIEWS_WITHIN:?}, its bound under the stop of nextest"
        );
    };
    let mut used_up = Vec::new();
    for (name, folder) in bench_logs() {
        let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
        let home = Home::new("views").expect("a home of the test");
        write_ids(home.folder(), &own_ids(&log)).expect("the ids of the home are written");
        let mut appended = 0;
        let mut positions = Vec::new();
        for checkpoint in &log.views.checkpoints {
            let case = format!("{name} after {} events", checkpoint.after);
            within(&case);
            let to = checkpoint.after as usize;
            positions.extend(append(home.folder(), &log, appended..to));
            appended = to;
            let serving = Serving::start(
                home.folder(),
                checkpoint.at,
                false,
                Given {
                    world: bench_world(&log, checkpoint),
                    prices: Some(bench::prices(Timestamp::MIN)),
                    ..Given::default()
                },
            );
            let views = &checkpoint.views;
            let projects: Page<ProjectView> = serving.get("/v1/projects");
            assert_eq!(projects.items, views.projects, "the projects of {case}");
            let runs: Vec<RunView> = serving.all("/v1/runs");
            assert_eq!(runs, views.runs, "the runs of {case}");
            let agents: Vec<AgentView> = serving.all("/v1/agents");
            assert_eq!(agents, views.agents, "the agents of {case}");
            let tasks: Vec<TaskView> = serving.all("/v1/tasks");
            assert_eq!(tasks, tasks_of(&log, checkpoint), "the tasks of {case}");
            let sessions: Vec<SessionView> = serving.all("/v1/sessions");
            assert_eq!(sessions, views.sessions, "the sessions of {case}");
            let placements: Vec<PlacementView> = serving.all("/v1/placements");
            assert_eq!(placements, views.placements, "the placements of {case}");
            let router: Vec<RouterSessionView> = serving.all("/v1/router/sessions");
            assert_eq!(
                router.into_iter().map(of_the_log).collect::<Vec<_>>(),
                router_items(views),
                "the router of {case}"
            );
            let findings: Vec<FindingView> = serving.all("/v1/findings");
            assert_eq!(
                findings.into_iter().map(found).collect::<Vec<_>>(),
                finding_items(&log.texts[..to], &positions, views)
                    .into_iter()
                    .map(found)
                    .collect::<Vec<_>>(),
                "the findings of {case}"
            );
            let mut accounts: Page<AccountView> = serving.get("/v1/accounts");
            for account in &mut accounts.items {
                for limit in &mut account.limits {
                    if let Some(at) = limit.used_up_at.take() {
                        used_up.push((name.clone(), checkpoint.after, at));
                    }
                }
                unordered(account, &views.placements);
            }
            assert_eq!(accounts.items, views.accounts, "the accounts of {case}");
            let nodes: Page<NodeView> = serving.get("/v1/nodes");
            assert_eq!(nodes.items, views.nodes, "the nodes of {case}");
            serving.stop();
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

    let log = seed();
    let home = Home::new("views-seed").expect("a home of the test");
    write_ids(home.folder(), &own_ids(&log)).expect("the ids of the home are written");
    let (world, prices) = seed_world_of();
    let mut appended = 0;
    let mut placed = 0;
    for checkpoint in &log.views.checkpoints {
        let case = format!("the seed after {} events", checkpoint.after);
        within(&case);
        let to = checkpoint.after as usize;
        append(home.folder(), &log, appended..to);
        appended = to;
        let serving = Serving::start(
            home.folder(),
            checkpoint.at,
            false,
            Given {
                world: world.clone(),
                prices: Some(prices.clone()),
                ..Given::default()
            },
        );
        let views = &checkpoint.views;
        let projects: Page<ProjectView> = serving.get("/v1/projects");
        assert_eq!(projects.items, views.projects, "the projects of {case}");
        let runs: Vec<RunView> = serving.all("/v1/runs");
        assert_eq!(runs, views.runs, "the runs of {case}");
        let agents: Vec<AgentView> = serving.all("/v1/agents");
        assert_eq!(agents, views.agents, "the agents of {case}");
        let tasks: Vec<TaskView> = serving.all("/v1/tasks");
        assert_eq!(tasks, tasks_of(&log, checkpoint), "the tasks of {case}");
        let sessions: Vec<SessionView> = serving.all("/v1/sessions");
        assert_eq!(sessions, views.sessions, "the sessions of {case}");
        let placements: Vec<PlacementView> = serving.all("/v1/placements");
        assert_eq!(placements, views.placements, "the placements of {case}");
        placed += placements.len();
        let mut accounts: Page<AccountView> = serving.get("/v1/accounts");
        for account in &mut accounts.items {
            unordered(account, &views.placements);
        }
        assert_eq!(accounts.items, views.accounts, "the accounts of {case}");
        let nodes: Page<NodeView> = serving.get("/v1/nodes");
        assert_eq!(nodes.items, views.nodes, "the nodes of {case}");
        serving.stop();
    }
    assert!(placed > 0, "the seed decides placements");
}

/// The list of the findings that the daemon serves shows a detector as the ratings of its home put
/// it, read at each answer: over the sample of the kit with findings (`findings`), no detector is
/// shown while the home holds no rating, as no detector is on by default, and once the file of
/// ratings holds [`LEAST_RATED`] ratings right of one detector, the next answer shows that detector
/// and no other. The test of the views leaves out whether a detector is shown (`found`), so this
/// test holds it.
#[test]
fn the_findings_show_a_detector_that_the_ratings_of_the_home_put_on() {
    let folder = hive_testkit::golden::samples::Sample::Findings.folder();
    let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
    let last = log.views.checkpoints.last().expect("a last checkpoint");
    let home = Home::new("findings-rated").expect("a home of the test");
    write_ids(home.folder(), &own_ids(&log)).expect("the ids of the home are written");
    append(home.folder(), &log, 0..log.texts.len());
    let serving = Serving::start(
        home.folder(),
        last.at,
        false,
        Given {
            world: bench_world(&log, last),
            ..Given::default()
        },
    );
    let shown = |serving: &Serving| -> Vec<(String, bool)> {
        serving
            .all::<FindingView>("/v1/findings")
            .into_iter()
            .map(|item| (item.detector.as_str().to_owned(), item.shown))
            .collect()
    };
    let before = shown(&serving);
    assert_eq!(
        before.len(),
        5,
        "the sample holds five findings: {before:?}"
    );
    assert!(
        before.iter().all(|(_, shown)| !shown),
        "no detector is shown without a rating: {before:?}"
    );
    let rated = "tree-idle";
    let lines: String = (1..=LEAST_RATED)
        .map(|n| {
            format!(
                "{}\n",
                serde_json::json!({
                    "finding": format!("finding-{n}"),
                    "detector": rated,
                    "run": "",
                    "verdict": "right",
                })
            )
        })
        .collect();
    std::fs::write(home.folder().join(FILE), lines).expect("the file of ratings is written");
    let after = shown(&serving);
    serving.stop();
    assert_eq!(
        after
            .iter()
            .map(|(detector, shown)| (detector.as_str(), *shown))
            .collect::<Vec<_>>(),
        before
            .iter()
            .map(|(detector, _)| (detector.as_str(), detector == rated))
            .collect::<Vec<_>>(),
        "the detector rated right {LEAST_RATED} times is shown, and no other"
    );
    assert!(
        after.iter().any(|(detector, _)| detector == rated),
        "the sample holds a finding of {rated}: {after:?}"
    );
}

/// Policies of a test: a policy whose default tier `standard` has a dial on the harness of each
/// session where `dial`, and on no harness where not, so that the router refuses each session
/// with no dial of its tier.
struct Dialled {
    dial: bool,
}

impl Policies for Dialled {
    fn policy(&self, facts: &Facts, _: Option<&hive_core::place::Folder>) -> OfRoutes {
        let dials = if self.dial {
            vec![Dial::new(
                facts.found.harness().clone(),
                Tier::Standard,
                DialSetting::from_reported("made-up-model").expect("a model"),
                None,
                1,
            )]
        } else {
            Vec::new()
        };
        OfRoutes::By(Policy::new(Tier::Standard, dials))
    }
}

/// The shadow decisions that the log of a daemon holds, by the ids of their events, as the list of
/// the events gives each event inside its item.
fn shadow_decisions(serving: &Serving) -> Vec<String> {
    serving
        .get::<Page<serde_json::Value>>("/v1/events?kind=placement.decided&limit=1000")
        .items
        .into_iter()
        .filter(|item| {
            item["event"]["kind"] == "placement.decided"
                && item["event"]["data"]["level"] == "shadow"
        })
        .map(|item| item["event"]["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// The daemon decides in shadow mode, at its start, every session of the log that has no decision
/// (the module doc of `daemon/router.rs`): over the first golden log of the kit, each session of the list of the router
/// reads as decided once the start is over, and a second start decides nothing again. Where the
/// policy has no dial of the tier of a session on its harness, the router refuses it, and the list
/// reads it as refused, from the refusals that the writer keeps.
#[test]
fn the_start_decides_each_session_in_shadow_mode_once() {
    let (name, folder) = bench_logs().into_iter().next().expect("a golden log");
    let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
    let last = log.views.checkpoints.last().expect("a last checkpoint");
    let (world, prices) = (bench_world(&log, last), bench::prices(Timestamp::MIN));
    let start = |home: &Path, dial: bool| {
        Serving::start(
            home,
            last.at,
            false,
            Given {
                world: world.clone(),
                prices: Some(prices.clone()),
                policies: Some(Arc::new(Dialled { dial })),
                ..Given::default()
            },
        )
    };
    let home = Home::new("shadow").expect("a home of the test");
    write_ids(home.folder(), &own_ids(&log)).expect("the ids of the home are written");
    append(home.folder(), &log, 0..log.texts.len());
    let serving = start(home.folder(), true);
    let router: Vec<RouterSessionView> = serving.all("/v1/router/sessions");
    assert!(!router.is_empty(), "the log {name} holds sessions");
    let undecided: Vec<_> = router
        .iter()
        .filter(|item| !matches!(item.decision, RouterDecision::Decided { .. }))
        .map(|item| item.session)
        .collect();
    assert_eq!(undecided, Vec::new(), "every session of {name} is decided");
    let first = shadow_decisions(&serving);
    assert!(!first.is_empty(), "the start wrote shadow decisions");
    serving.stop();
    let serving = start(home.folder(), true);
    assert_eq!(
        shadow_decisions(&serving),
        first,
        "a second start decides nothing again"
    );
    serving.stop();

    let home = Home::new("shadow-refused").expect("a home of the test");
    write_ids(home.folder(), &own_ids(&log)).expect("the ids of the home are written");
    append(home.folder(), &log, 0..log.texts.len());
    let serving = start(home.folder(), false);
    let router: Vec<RouterSessionView> = serving.all("/v1/router/sessions");
    let wrote = shadow_decisions(&serving);
    serving.stop();
    assert_eq!(
        wrote,
        Vec::<String>::new(),
        "a refused session is not decided"
    );
    let refused = router
        .iter()
        .filter(|item| matches!(item.decision, RouterDecision::Refused { .. }))
        .count();
    let decided_before = router
        .iter()
        .filter(|item| matches!(item.decision, RouterDecision::Decided { .. }))
        .count();
    assert_eq!(
        refused + decided_before,
        router.len(),
        "each session of {name} that the log decided nothing for reads as refused"
    );
    assert!(refused > 0, "the router refused a session of {name}");
}
