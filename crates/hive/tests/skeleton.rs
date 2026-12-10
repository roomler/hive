//! The walking skeleton, end to end: the scenario of `fixtures/skeleton/`, a session of Claude Code
//! that the person started, with two workers in it.
//!
//! - **On the bench** the kit plays the scenario through the dialect of Claude Code of the fake
//!   harness and the adapter of `hive-claude`, into the golden log of `fixtures/skeleton/log/`.
//! - **The tree that the daemon serves** for that log, which its projection of the tree and its
//!   views make, holds at each checkpoint of the log the runs, the agents and the sessions that
//!   the views of the log state there.
//! - **Live** the kit starts the program `hive` as the daemon, on a home of its own, and plays the
//!   scenario with processes: each session is a process of the fake harness, whose command hooks
//!   run `hive hook claude-code`, and the drive runs `hive tree`, whose output is held to
//!   `fixtures/skeleton/tree.txt`. The daemon then stops at the end of its standard input.
//!
//! The golden log is added with `HIVE_GOLDEN=add` and never written again, and `tree.txt` is
//! written with `HIVE_SNAPSHOT=write` ([`hive_testkit::golden::hold`]). The live play runs once
//! for the two tests that read it, and once for each where a runner runs each test in a process of
//! its own.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::hub::{Hub, Parts, Request};
use hive_adapter::Adapter;
use hive_api::contract::door::{Door, Token};
use hive_api::contract::views::{One, Page, RunTree, RunView};
use hive_api::server::InstallationFacts;
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, StoreId, Writer as _};
use hive_store::ingest::{Home, Ingest};
use hive_testkit::fake::args::{DIALECT, NotBuilt, program};
use hive_testkit::fake::claude::{Claude, HARNESS};
use hive_testkit::fake::dialect::Dialect;
use hive_testkit::golden::format::{Checkpoint, EVENTS, GoldenLog, VIEWS};
use hive_testkit::golden::{build, check, hold};
use hive_testkit::runner::bench::play_with;
use hive_testkit::runner::play::{Hooks, Setup, play};
use hive_testkit::runner::process::Ended;
use hive_testkit::runner::server::{Daemon, Stopped};
use hive_testkit::scenario::Scenario;
use hive_testkit::scenario::expand::{Plan, expand};
use hive_testkit::scenario::read::read;

/// The name that the scenario gives its golden log, which lies in `log/` beside it.
const LOG: &str = "skeleton";

/// The path of the project for unfiled work, as the daemon names it.
const UNFILED: &str = "unfiled";

/// The most that the live play waits for the daemon to start and to stop, and for each place: a
/// bound far past what each takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(60);

/// The folder of the fixtures of the skeleton.
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("skeleton")
}

/// The scenario of the skeleton.
fn scenario() -> Scenario {
    let file = fixtures().join("scenario.yaml");
    let text = fs::read_to_string(&file)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
    read(&file, &text).unwrap_or_else(|why| panic!("{why}"))
}

/// The plan of the scenario.
fn plan(scenario: &Scenario) -> Plan {
    expand(scenario).unwrap_or_else(|why| panic!("the scenario does not expand: {why}"))
}

/// The folder of the golden log that the scenario names.
fn log_folder(scenario: &Scenario) -> PathBuf {
    assert_eq!(
        scenario.expect.events.as_deref(),
        Some(LOG),
        "the scenario names its golden log"
    );
    fixtures().join("log")
}

#[test]
fn the_bench_plays_the_skeleton_into_its_golden_log() {
    let scenario = scenario();
    let adapter_of = |harness: &str| -> Arc<dyn Adapter> {
        assert_eq!(
            harness, HARNESS,
            "every session of the skeleton is Claude Code"
        );
        Arc::new(ClaudeCode::observing())
    };
    let dialect_of = |harness: &str| -> Box<dyn Dialect> {
        assert_eq!(
            harness, HARNESS,
            "every session of the skeleton is Claude Code"
        );
        Box::new(Claude)
    };
    let log = play_with(&plan(&scenario), &adapter_of, &dialect_of)
        .unwrap_or_else(|why| panic!("the skeleton does not play on the bench: {why}"));
    let findings = check::check(&log);
    assert!(
        findings.is_empty(),
        "the log of the skeleton breaks the rules of a golden log:\n{}",
        findings.join("\n")
    );
    let folder = log_folder(&scenario);
    for (file, text) in [
        (EVENTS, build::events_text(&log)),
        (VIEWS, build::views_text(&log)),
    ] {
        hold::golden(&folder.join(file), text.as_bytes()).unwrap_or_else(|why| panic!("{why}"));
    }
}

/// The runs, the agents and the sessions of one checkpoint, as text: a run by its id, an agent by
/// its id, its parent, its name and its hosting, and a session by its id, its agent and its
/// generation.
#[derive(PartialEq, Eq, Debug, Default)]
struct Shape {
    runs: Vec<String>,
    agents: Vec<String>,
    sessions: Vec<String>,
}

impl Shape {
    /// Each list in the order of its ids, so that two orders of one tree compare alike.
    fn sorted(mut self) -> Self {
        self.runs.sort();
        self.agents.sort();
        self.sessions.sort();
        self
    }
}

/// What the views of a checkpoint state.
fn stated(checkpoint: &Checkpoint) -> Shape {
    let views = &checkpoint.views;
    Shape {
        runs: views
            .runs
            .iter()
            .map(|run| run.run.id.to_string())
            .collect(),
        agents: views
            .agents
            .iter()
            .map(|view| {
                let agent = &view.agent;
                format!(
                    "{} {:?} {} {:?}",
                    agent.id, agent.parent, agent.name, agent.hosting
                )
            })
            .collect(),
        sessions: views
            .sessions
            .iter()
            .map(|view| {
                let session = &view.session;
                format!("{} {} {:?}", session.id, session.agent, session.generation)
            })
            .collect(),
    }
    .sorted()
}

/// The port that the door of the hub of a test is told it listens on, which the `Host` of each
/// request names: the hub holds no socket.
const PORT: u16 = 4317;

/// The tree that the daemon serves for the first events of a log, up to a checkpoint, at the time
/// of the checkpoint: the hub of a daemon, over a store that holds those events, asked for the
/// runs and for the tree of each, as `hive tree` asks. The hub catches the projection of the tree
/// up to its store, and answers from its views ([`hive_api::server::views::run_tree`]).
fn served(log: &GoldenLog, checkpoint: &Checkpoint) -> Shape {
    let clock = Arc::new(SimulatedClock::new(checkpoint.at));
    let entropy = Arc::new(SeededEntropy::new(7));
    let made = draw(clock.as_ref(), entropy.as_ref()).expect("a seeded draw");
    let mut store = MemoryStore::new(StoreId::new(made));
    let after = usize::try_from(checkpoint.after).expect("a count of events");
    if after > 0 {
        store
            .append(log.texts[..after].to_vec())
            .unwrap_or_else(|why| panic!("the store does not take the log: {why}"));
    }
    let facts = &log.views.installation;
    let unfiled = checkpoint
        .views
        .projects
        .iter()
        .find(|view| view.project.name.as_str() == UNFILED)
        .map(|view| view.project.id)
        .expect("the world of the log has the project for unfiled work");
    let token = Token::from_bytes([7; 32]);
    let bearer = format!("Bearer {}", token.as_str());
    let mut hub = Hub::new(Parts {
        store,
        ingest: Ingest::new(Home {
            node: facts.node,
            person: facts.person,
            unfiled,
        }),
        adapters: Vec::new(),
        door: Door::new(
            PORT,
            token,
            Actor::Person {
                person: facts.person,
            },
            Vec::new(),
        ),
        installation: InstallationFacts {
            node: facts.node,
            person: facts.person,
            zone: facts.zone.clone(),
        },
        clock,
        entropy,
        // The hub of this test says nothing: it has no adapter, and so no skip.
        diagnostics: Diagnostics::new().0,
    });
    let host = format!("127.0.0.1:{PORT}");
    let mut get = |path: &str| {
        let headers = [("Host", host.as_str()), ("Authorization", bearer.as_str())];
        let answer = hub.handle(&Request {
            method: "GET",
            path,
            query: "",
            headers: &headers,
            body: b"",
        });
        assert_eq!(
            answer.status,
            200,
            "GET {path}: {}",
            String::from_utf8_lossy(&answer.body)
        );
        answer.body
    };
    let runs: Page<RunView> =
        serde_json::from_slice(&get("/v1/runs")).expect("the runs are a page of runs");
    let mut shape = Shape::default();
    for run in &runs.items {
        let id = run.run.id;
        let tree: One<RunTree> = serde_json::from_slice(&get(&format!("/v1/runs/{id}/tree")))
            .expect("the tree of a run is one tree");
        shape.runs.push(tree.item.run.run.id.to_string());
        for view in &tree.item.agents {
            let agent = &view.agent;
            shape.agents.push(format!(
                "{} {:?} {} {:?}",
                agent.id, agent.parent, agent.name, agent.hosting
            ));
        }
        for view in &tree.item.sessions {
            let session = &view.session;
            shape.sessions.push(format!(
                "{} {} {:?}",
                session.id, session.agent, session.generation
            ));
        }
    }
    shape.sorted()
}

#[test]
fn the_tree_of_the_golden_log_is_its_views() {
    let scenario = scenario();
    let folder = log_folder(&scenario);
    let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
    let worked = log
        .views
        .checkpoints
        .iter()
        .filter(|checkpoint| !checkpoint.views.agents.is_empty())
        .count();
    assert!(
        worked >= 2,
        "the log has checkpoints with the agents at work, and at the end"
    );
    for checkpoint in &log.views.checkpoints {
        assert_eq!(
            served(&log, checkpoint),
            stated(checkpoint),
            "the tree after {} events, at {:?}",
            checkpoint.after,
            checkpoint.at
        );
    }
}

/// What the live play of the skeleton gave, and how its daemon stopped after it.
struct Live {
    /// What each drive that ran `hive tree` printed, or why the play failed.
    printed: Result<Vec<String>, String>,
    /// How the daemon stopped, or why it did not.
    stopped: Result<Stopped, String>,
}

/// The live play of the skeleton (the module doc), played once in this process.
fn live() -> &'static Live {
    static LIVE: OnceLock<Live> = OnceLock::new();
    LIVE.get_or_init(|| {
        let hive = Path::new(env!("CARGO_BIN_EXE_hive"));
        let mut daemon = match Daemon::start(hive, WAIT) {
            Ok(daemon) => daemon,
            Err(why) => {
                let said = format!("the daemon does not start: {why}");
                return Live {
                    printed: Err(said.clone()),
                    stopped: Err(said),
                };
            }
        };
        let plan = plan(&scenario());
        let start = Timestamp::from_unix_millis(plan.start_ms).expect("the start is a time");
        let setup = Setup {
            fake: program().unwrap_or_else(|NotBuilt(why)| panic!("{why}")),
            hive: Some(hive.to_owned()),
            runner_starts_sessions: true,
            place_wait_ms: u64::try_from(WAIT.as_millis()).expect("a wait in milliseconds"),
            drive_wait_ms: None,
            clock: Arc::new(SimulatedClock::new(start)),
            hooks: Hooks::Command(vec![
                hive.to_string_lossy().into_owned(),
                "hook".to_owned(),
                HARNESS.to_owned(),
            ]),
            variables: vec![(DIALECT.to_owned(), HARNESS.into())],
        };
        let printed = play(&plan, &daemon, &setup)
            .map(|played| played.printed)
            .map_err(|why| format!("{why:?}"));
        let stopped = daemon
            .stop(WAIT)
            .map_err(|why| format!("the daemon does not stop: {why}"));
        Live { printed, stopped }
    })
}

#[test]
fn the_skeleton_prints_the_tree_of_one_coordinator_and_two_workers() {
    let scenario = scenario();
    let printed = live()
        .printed
        .as_ref()
        .unwrap_or_else(|why| panic!("the skeleton does not play live: {why}"));
    let [tree] = printed.as_slice() else {
        panic!("one drive runs hive tree, and it printed {printed:?}");
    };
    // Siblings stand by their start and then by id, as the projection of the tree orders them.
    // End to end the time of a start is what the clock of the daemon, the system's, read as its
    // hook came, and two starts never share one: each hook is answered before the next one is
    // sent, and a process starts between the two.
    let file = fixtures().join(
        scenario
            .expect
            .tree
            .as_deref()
            .expect("the scenario names the file of its tree"),
    );
    hold::snapshot(&file, tree).unwrap_or_else(|why| panic!("{why}"));
}

#[test]
fn the_daemon_stops_clean_and_leaves_nothing() {
    let stopped = live()
        .stopped
        .as_ref()
        .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(
        stopped.ended,
        Ended::Exit(0),
        "the daemon ends by itself with 0 at the end of its standard input; its standard error:\n{}",
        stopped.errors
    );
    assert!(
        !stopped.api_file_left,
        "the daemon removes its api.json as it stops"
    );
    assert!(
        stopped.left.is_empty(),
        "nothing of the daemon runs after its stop: {:?}",
        stopped.left
    );
}
