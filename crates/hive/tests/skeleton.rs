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
//!
//! The live play ends within [`LIVE`], whether it passes or fails at any one of its waits, so that
//! a failure says what it waited for before the runner of the tests stops the test, which says
//! nothing of it. Its program of the fake harness is built with the tests of `hive-testkit`, which
//! CI chooses with these (`tools/ci/crates.mjs`). A run without them builds the program in the
//! test, within the bound of the kit ([`BUILD_WAIT`] under nextest), and the waits of the play take
//! what is left.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use hive::cli::client::Client;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::hub::{Hub, Parts, Request};
use hive_adapter::Adapter;
use hive_api::contract::door::{Door, Token};
use hive_api::contract::views::{One, Page, RunTree, RunView};
use hive_api::server::InstallationFacts;
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::AgentId;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, StoreId, Writer as _};
use hive_store::ingest::{Home, Ingest};
use hive_testkit::fake::args::{
    BUILD_WAIT, BUILD_WAIT_OUTSIDE_NEXTEST, DIALECT, NotBuilt, build_wait, program,
};
use hive_testkit::fake::claude::{Claude, HARNESS};
use hive_testkit::fake::dialect::Dialect;
use hive_testkit::fake::engine::Surface;
use hive_testkit::golden::format::{Checkpoint, EVENTS, GoldenLog, VIEWS};
use hive_testkit::golden::{build, check, hold};
use hive_testkit::runner::bench::play_with;
use hive_testkit::runner::conductor::END_WAIT;
use hive_testkit::runner::home::REMOVE_WAIT;
use hive_testkit::runner::play::{Hooks, Setup, play};
use hive_testkit::runner::process::{Deadline, Ended, KILLED_WAIT, REAP_WAIT};
use hive_testkit::runner::server::{Daemon, Server as _, Stopped};
use hive_testkit::scenario::Scenario;
use hive_testkit::scenario::expand::{Plan, expand};
use hive_testkit::scenario::read::read;

/// The name that the scenario gives its golden log, which lies in `log/` beside it.
const LOG: &str = "skeleton";

/// The path of the project for unfiled work, as the daemon names it.
const UNFILED: &str = "unfiled";

/// The most that the live play waits for the daemon to start and to stop, for each place and for
/// its drive: a bound far past what each takes, under a second on a loaded runner, which only a
/// failure reaches. A wait takes less where the live play has less left of [`LIVE`] ([`waits`]).
const WAIT: Duration = Duration::from_secs(20);

/// How long nextest lets a test run before it stops it: the `slow-timeout` of the default profile
/// of `.config/nextest.toml`, three periods of a minute, which the profile `ci` of the checks of
/// a change keeps. A copy, which the test of the bound holds to that file.
const STOPPED_AFTER: Duration = Duration::from_secs(180);

/// The most that the live play takes, from the start of its test, under nextest: every bound on
/// its way, whether it passes or fails at any one of its waits.
///
/// - The program of the fake harness, where no run built it beside: [`BUILD_WAIT`], and the
///   [`KILLED_WAIT`] of the end of its build. A build that reaches its bound fails the test there.
/// - [`WAITS`] waits of the play, each of [`waits`], and [`KILLS`] ends after a wait, each of
///   [`KILLED_WAIT`], with a [`REAP_WAIT`] for each program that they end ([`programs`]).
/// - The end of the conductor of the play, [`END_WAIT`], and the removal of its two homes, of the
///   play and of the daemon, [`REMOVE_WAIT`] each.
/// - The end of the catcher of the play: none. Its drop waits for its server up to a read under
///   way of a connection that it serves, a minute and a second at the most, and no session of
///   the skeleton connects to it: each has the one surface `hook_command`, whose hooks go to the
///   daemon, and its stream and its transcript go to files.
///
/// It is under [`STOPPED_AFTER`], with room for what no bound holds and takes moments: the starts
/// of programs, the files of the play and what the test holds. Where nextest does not run the
/// test, as under a plain `cargo test`, the build has a long bound of its own and no runner stops
/// the test, so the bound counts from the program.
const LIVE: Duration = Duration::from_secs(165);

/// The waits of a live play that fails at one of them, each of [`WAIT`] at the most: the start
/// of the daemon, a place whose grant came at the end of its wait and whose end did not come,
/// which is two, the end of the processes of the play, the wait for the connections of its
/// sessions to end, the read of the tree from the daemon ([`workers`]), and the stop of the
/// daemon. A start of the daemon that fails ends the play there, and counts all the same.
const WAITS: u32 = 7;

/// The ends of a live play that fails, each of which gives the system [`KILLED_WAIT`] to end what
/// still runs after its wait, and the kit a [`REAP_WAIT`] for each program that it ends: of a
/// drive, of the processes of the play, and of the daemon.
const KILLS: u32 = 3;

/// The programs that the [`KILLS`] ends of a live play end, each of which takes up to a
/// [`REAP_WAIT`] past the [`KILLED_WAIT`] of its end (`runner/process.rs`): the command line of
/// a drive at its own end, every program of the play at the end of the play, each session that
/// the runner starts and each command line of a drive, and the daemon.
fn programs(plan: &Plan) -> u32 {
    let lines = plan
        .drives
        .iter()
        .filter(|(_, drive)| drive.run.is_some())
        .count();
    u32::try_from(1 + plan.scripts.len() + lines + 1).expect("a count of programs")
}

/// The homes of the live play, each of which its drop removes within [`REMOVE_WAIT`]: of the play
/// and of the daemon.
const HOMES: u32 = 2;

/// The bounds of the live play of `plan` that do not shrink with what is left of [`LIVE`]: its
/// [`KILLS`] ends with the [`REAP_WAIT`] of each of its [`programs`], the end of its conductor
/// and the removal of its [`HOMES`].
fn ends(plan: &Plan) -> Duration {
    KILLED_WAIT * KILLS + REAP_WAIT * programs(plan) + END_WAIT + REMOVE_WAIT * HOMES
}

/// The wait of each step of the live play, where it has `left` of [`LIVE`]: [`WAIT`], or less
/// where a build of the program of the fake harness took most of the bound, so that [`WAITS`] of
/// it and the [`ends`] of `plan` fit in what is left.
fn waits(left: Duration, plan: &Plan) -> Duration {
    WAIT.min(left.saturating_sub(ends(plan)) / WAITS)
}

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

/// What a session of the views says since the golden log was written: that Hive goes on with it, as it ended and the person
/// started it. The log is never written again, and the contract grows by fields that a reader may miss, so the views are
/// held to the log without it.
const GAINED: &str = r#","goes_on_in_hive":true"#;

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
    let views = build::views_text(&log);
    assert!(
        views.contains(GAINED),
        "Hive goes on with the session of the person once it ended"
    );
    for (file, text) in [
        (EVENTS, build::events_text(&log)),
        (VIEWS, views.replace(GAINED, "")),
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
    /// The workers of the run as the daemon answered its tree after the play ([`workers`]), or
    /// why it did not.
    workers: Result<Vec<Worker>, String>,
    /// How the daemon stopped, or why it did not.
    stopped: Result<Stopped, String>,
}

/// A worker of the run, as the daemon's answer to the tree of the run gives it.
#[derive(Debug)]
struct Worker {
    /// Its name, which its row of the printed tree shows.
    name: String,
    /// Its id, which orders two siblings that start at one time.
    id: AgentId,
    /// Its start, which orders siblings.
    started: Option<Timestamp>,
}

/// The live play of the skeleton (the module doc), played once in this process.
fn live() -> &'static Live {
    static LIVE_PLAY: OnceLock<Live> = OnceLock::new();
    LIVE_PLAY.get_or_init(|| {
        let started = Deadline::after(LIVE);
        let hive = Path::new(env!("CARGO_BIN_EXE_hive"));
        // The program first, which a run without the tests of the kit builds here, before a daemon
        // runs.
        let fake = program().unwrap_or_else(|NotBuilt(why)| panic!("{why}"));
        // Under nextest the build counts in the bound, as it does in the stop of nextest; outside
        // it the build has a long bound of its own, and the bound counts from the program.
        let by = if build_wait() < LIVE {
            started
        } else {
            Deadline::after(LIVE)
        };
        let plan = plan(&scenario());
        let wait = waits(by.left(), &plan);
        let mut daemon = match Daemon::start(hive, wait) {
            Ok(daemon) => daemon,
            Err(why) => {
                let said = format!("the daemon does not start: {why}");
                return Live {
                    printed: Err(said.clone()),
                    workers: Err(said.clone()),
                    stopped: Err(said),
                };
            }
        };
        let start = Timestamp::from_unix_millis(plan.start_ms).expect("the start is a time");
        let setup = Setup {
            fake,
            hive: Some(hive.to_owned()),
            runner_starts_sessions: true,
            place_wait_ms: u64::try_from(wait.as_millis()).expect("a wait in milliseconds"),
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
        let workers = match &printed {
            Ok(_) => workers(&daemon, wait),
            Err(why) => Err(format!("the play failed before the tree was read: {why}")),
        };
        let stopped = daemon
            .stop(wait)
            .map_err(|why| format!("the daemon does not stop: {why}"));
        Live {
            printed,
            workers,
            stopped,
        }
    })
}

/// The workers of the newest run of the daemon, in the order of its answer to the tree of that run
/// after the play. It asks as `hive tree` asks, through the client of the command line, the
/// newest run and then its tree, both within `wait`: one wait of the play.
fn workers(daemon: &Daemon, wait: Duration) -> Result<Vec<Worker>, String> {
    let by = Deadline::after(wait);
    let client = Client::find(daemon.home())
        .map_err(|why| format!("the home of the daemon names no daemon: {why}"))?;
    let runs: Page<RunView> = asked(&client, "/v1/runs?limit=1", by.left())?;
    let [run] = runs.items.as_slice() else {
        return Err(format!(
            "the daemon holds one run, and it gave {:?}",
            runs.items
        ));
    };
    let tree: One<RunTree> = asked(&client, &format!("/v1/runs/{}/tree", run.run.id), by.left())?;
    Ok(tree
        .item
        .agents
        .iter()
        .filter(|view| view.agent.parent.is_some())
        .map(|view| Worker {
            name: view.agent.name.to_string(),
            id: view.agent.id,
            started: view.started_at,
        })
        .collect())
}

/// The body of the answer of the daemon to `GET <target>` within `wait`, read as a `T`.
fn asked<T: serde::de::DeserializeOwned>(
    client: &Client,
    target: &str,
    wait: Duration,
) -> Result<T, String> {
    let answer = client
        .ask("GET", target, b"", wait)
        .map_err(|why| format!("GET {target} within {wait:?}: {why}"))?;
    let body = String::from_utf8_lossy(&answer.body);
    if answer.status != 200 {
        return Err(format!("GET {target} answered {}: {body}", answer.status));
    }
    serde_json::from_slice(&answer.body).map_err(|why| format!("GET {target} gave {body}: {why}"))
}

/// The live play that fails at any one of its waits ends within [`LIVE`], and so before nextest
/// stops it, also after a build of the program of the fake harness that took the whole bound of
/// the kit: with waits of a minute it took more than three, and a failure said nothing. The stop
/// of nextest is the one that `.config/nextest.toml` says, and no session of the play connects to
/// its catcher, whose end the bound does not count.
#[test]
fn the_live_play_ends_within_its_bound_before_the_runner_stops_it() {
    assert_eq!(
        stop_of_nextest(),
        STOPPED_AFTER,
        "the stop of nextest in .config/nextest.toml is not STOPPED_AFTER, the copy that the bound of the live play counts"
    );
    assert!(
        LIVE < STOPPED_AFTER,
        "the live play is bound to {LIVE:?}, which nextest does not wait for: it stops a test after {STOPPED_AFTER:?}"
    );
    let build = BUILD_WAIT + KILLED_WAIT;
    assert!(
        build < LIVE,
        "the build of the program of the fake harness may take {build:?}, the whole bound of the live play, {LIVE:?}"
    );
    assert!(
        BUILD_WAIT_OUTSIDE_NEXTEST >= LIVE,
        "outside nextest the bound of the live play counts from the program, where the bound of the build, {BUILD_WAIT_OUTSIDE_NEXTEST:?}, does not fit in it"
    );
    let plan = plan(&scenario());
    for (what, left) in [
        ("the whole bound", LIVE),
        (
            "what a build of the whole bound of the kit leaves",
            LIVE - build,
        ),
    ] {
        let wait = waits(left, &plan);
        let failing = wait * WAITS + ends(&plan);
        assert!(
            failing <= left && wait > Duration::ZERO,
            "with {what}, {left:?}, a live play that fails waits {WAITS} times {wait:?}, and its ends take {:?}: {failing:?}",
            ends(&plan)
        );
    }
    for (session, script) in plan.sessions.iter().zip(&plan.scripts) {
        assert!(
            session.surfaces.0.iter().all(|surface| matches!(
                surface,
                Surface::HookCommand | Surface::Stream | Surface::Transcript
            )),
            "the session {} of the live play has the surfaces {:?}, and one that is not a command hook, a stream or a transcript connects to the catcher of the play, whose drop waits up to a minute for it, which the bound of the live play does not count",
            script.session,
            session.surfaces.0
        );
    }
}

/// The stop of nextest: the `slow-timeout` of the default profile of `.config/nextest.toml`, its
/// period times `terminate-after`. The profile `ci` of the checks of a change has none of its own.
fn stop_of_nextest() -> Duration {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(".config")
        .join("nextest.toml");
    let text = fs::read_to_string(&file)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
    let mut section = "";
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        } else if let Some(value) = line.strip_prefix("slow-timeout") {
            found.push((section, value));
        }
    }
    assert!(
        !found.iter().any(|(section, _)| *section == "[profile.ci]"),
        "the profile ci of {} has a slow-timeout of its own, and the bound of the live play counts that of the default profile",
        file.display()
    );
    let value = found
        .iter()
        .find(|(section, _)| *section == "[profile.default]")
        .map(|(_, value)| *value)
        .unwrap_or_else(|| {
            panic!(
                "{} has no slow-timeout in its default profile",
                file.display()
            )
        });
    let number = |key: &str| -> u64 {
        let after = value
            .split_once(key)
            .map(|(_, after)| after)
            .unwrap_or_else(|| panic!("the slow-timeout `{value}` has no {key}"));
        let digits: String = after
            .trim_start_matches([' ', '=', '"'])
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().unwrap_or_else(|why| {
            panic!("the {key} of the slow-timeout `{value}` is no number: {why}")
        })
    };
    assert!(
        value.contains("period = \"") && value.contains("s\""),
        "the period of the slow-timeout `{value}` is not in seconds"
    );
    Duration::from_secs(number("period") * number("terminate-after"))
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
    // End to end the start of a worker is the time at which the system started the process of
    // its hook, which Linux counts in ticks of 10 ms, and the pause of the scenario between the
    // two spawns is on the simulated clock of the play. The two hooks run milliseconds apart, so
    // their starts may be one time, and then the ids decide. The order of the two rows is held to
    // the starts and the ids that the daemon answered, and the rest of the output to the file,
    // with the rows in the order of the spawns of the scenario.
    let workers = live()
        .workers
        .as_ref()
        .unwrap_or_else(|why| panic!("the daemon does not answer the tree: {why}"));
    let rows = rows(tree);
    let shown: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    let mut seen = shown.clone();
    seen.sort_unstable();
    let mut answered: Vec<&str> = workers.iter().map(|worker| worker.name.as_str()).collect();
    answered.sort_unstable();
    assert_eq!(
        seen, answered,
        "the printed tree shows a row for each worker that the daemon answers after the play:\n{tree}"
    );
    let order = order(workers);
    assert_eq!(
        shown, order,
        "the rows of the workers stand by their starts, and by their ids where the starts are one time, as the daemon answered them: {workers:?}\n{tree}"
    );
    let spawned: Vec<&str> = scenario
        .sessions
        .iter()
        .filter(|session| session.parent.is_some())
        .map(|session| session.id.as_str())
        .collect();
    let file = fixtures().join(
        scenario
            .expect
            .tree
            .as_deref()
            .expect("the scenario names the file of its tree"),
    );
    hold::snapshot(&file, &put(tree, &rows, &spawned)).unwrap_or_else(|why| panic!("{why}"));
}

/// The names of the two workers in the order in which the tree puts siblings: by their start, and
/// by their id where the two starts are one time.
fn order(workers: &[Worker]) -> [&str; 2] {
    let [one, two] = workers else {
        panic!("the daemon answers two workers, and it gave {workers:?}");
    };
    let (Some(one_started), Some(two_started)) = (one.started, two.started) else {
        panic!("each worker has a start in the answer of the daemon: {workers:?}");
    };
    let one_first = if one_started == two_started {
        one.id < two.id
    } else {
        one_started < two_started
    };
    if one_first {
        [one.name.as_str(), two.name.as_str()]
    } else {
        [two.name.as_str(), one.name.as_str()]
    }
}

/// The row of a worker in a printed tree.
struct Row {
    /// The place of its line in the output.
    line: usize,
    /// The column at which its name starts, after its number and its branch.
    tail: usize,
    /// The name that it shows.
    name: String,
}

/// The rows of the workers in a printed tree, top down: each line whose agent hangs on a branch,
/// `|- ` or `` `- ``.
fn rows(tree: &str) -> Vec<Row> {
    tree.split('\n')
        .enumerate()
        .filter_map(|(line, text)| {
            let tail = ["|- ", "`- "]
                .iter()
                .find_map(|branch| text.find(branch).map(|at| at + branch.len()))?;
            let name = text[tail..].split_whitespace().next()?.to_owned();
            Some(Row { line, tail, name })
        })
        .collect()
}

/// The printed tree with the rows of the workers in the order of `names`: each row keeps its
/// number and its branch, and takes the name and the columns of the worker that stands at its
/// place in that order.
fn put(tree: &str, rows: &[Row], names: &[&str]) -> String {
    assert_eq!(
        rows.len(),
        names.len(),
        "the tree shows a row for each worker of the scenario, {names:?}:\n{tree}"
    );
    let lines: Vec<&str> = tree.split('\n').collect();
    let mut put: Vec<String> = lines.iter().map(|&line| line.to_owned()).collect();
    for (row, name) in rows.iter().zip(names) {
        let from = rows
            .iter()
            .find(|other| other.name == *name)
            .unwrap_or_else(|| panic!("the tree shows no row of {name}:\n{tree}"));
        put[row.line] = format!(
            "{}{}",
            &lines[row.line][..row.tail],
            &lines[from.line][from.tail..]
        );
    }
    put.join("\n")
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
