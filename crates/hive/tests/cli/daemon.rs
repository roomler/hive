//! Every look of the command line against the daemon of this build (block B14).
//!
//! A daemon serves a golden log from the store of its home: the lines of the log are appended to
//! the store in one batch, in the order of the log, while no daemon runs, and the daemon builds its
//! projections from the store at its start, as `tests/daemon/examples.rs` of block B14 makes it.
//!
//! - [`every_look_runs_against_the_program_of_the_daemon`] starts the program `hive daemon` on a
//!   home whose store holds a golden log whole, as a person starts it
//!   (`hive_testkit::runner::server::Daemon`), and runs every command line of the snapshots
//!   (`snapshot::lines`) through the binary, as text and as JSON. Each ends with 0, or with 5
//!   where a route that it asks is of a resource that the daemon does not serve yet. The JSON
//!   reads as its routes, and no line of the text passes 80 columns. The words of each look come
//!   from the table of commands, and its asks are named in [`code_of`]. Once the daemon stopped,
//!   `hive daemon status` and every look end with 3.
//! - [`Serving`] is a daemon of this build in the process of the test, on the simulated clock of
//!   the kit at the time of a checkpoint and in the world of the log, which the script of the
//!   totals plays against (`totals.rs`). The program reads the clock of the system, whose day holds
//!   no request of a golden log, so the totals of a day are read from a daemon on the clock of the
//!   log.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration as Wait;

use hive::cli::COMMANDS;
use hive::cli::code::Code;
use hive::cli::out::text::{WIDTH, width_of};
use hive::cli::words::Kind;
use hive::daemon::command::NOT_RUNNING;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::hub::{Given, ONLINE_AFTER_REPORT_MS};
use hive::daemon::ids::write_ids;
use hive::daemon::listen::{Config, Started, serve, start_given};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::route;
use hive_api::contract::views::Installation;
use hive_api::server::read::World;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::cost::{Count, PriceTable};
use hive_core::placement::DialSetting;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::Writer as _;
use hive_store::ingest::Home as Ids;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_testkit::golden::standing::seed_world;
use hive_testkit::mock_api::golden::{Checkpoint, GoldenLog};
use hive_testkit::runner::bench;
use hive_testkit::runner::play::HOME_VAR;
use hive_testkit::runner::server::{Daemon, Server as _};
use serde_json::Value;
use tokio::sync::oneshot;

use crate::snapshot::{NOT_JSON, lines};

/// The most that a test waits for a daemon to start, to stop and to answer: far past what each
/// takes, which only a failure reaches.
pub const WAIT: Wait = Wait::from_secs(60);

/// Appends to the store of `home` the lines `lines` of `log` in one batch, in the order of the
/// log, the store made with the ids drawn at the least time where it is new. The store takes a
/// batch as it takes its lines one by one, each line that is new or replaces another a change at a
/// position of its own, and commits it once, with one sync of the disk. A line appended alone was a
/// commit and a sync of its own: some eighteen thousand for the golden logs, which held the test of
/// the looks against the program of the daemon for most of two and a half minutes on a runner of
/// Windows. The store closes before a daemon opens it.
pub fn append(home: &Path, log: &GoldenLog, lines: core::ops::Range<usize>) {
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
    if !texts.is_empty() {
        let appended = store
            .append(texts)
            .unwrap_or_else(|why| panic!("the store takes the lines {lines:?} of the log: {why}"));
        assert_eq!(
            appended.len(),
            lines.len(),
            "the store says what became of each line of the batch"
        );
    }
    store
        .close()
        .unwrap_or_else(|why| panic!("the store closes: {why}"));
}

/// The ids of a home of a node that no golden log names, so that every node of a log is judged by
/// its reports, as the kit judges it.
pub fn own_ids(log: &GoldenLog) -> Ids {
    Ids {
        node: hive_core::id::NodeId::new(Timestamp::MIN, [0x5a; hive_core::id::RANDOM_BYTES]),
        person: log.views.installation.person,
        unfiled: hive_core::id::ProjectId::new(Timestamp::MIN, [0x5b; hive_core::id::RANDOM_BYTES]),
    }
}

/// The world in which a log is played at a checkpoint, and its price table: the seed's as the kit
/// states it, and a log of the bench in the world of the bench, as the test of the views of block
/// B14 makes them.
pub fn world_of(name: &str, log: &GoldenLog, checkpoint: &Checkpoint) -> (World, PriceTable) {
    if name == "seed" {
        let stated = seed_world();
        #[allow(
            clippy::needless_update,
            reason = "the world grows, and the fields that a later block adds take their defaults here"
        )]
        let world = World {
            projects: vec![(None, stated.projects.clone())],
            accounts: stated.accounts.clone(),
            nodes: stated
                .nodes
                .iter()
                .map(|(node, name)| (*node, name.as_ref().map(ToString::to_string)))
                .collect(),
            online_after: stated.online_for,
            windows: stated.windows.clone(),
            ..World::default()
        };
        return (world, stated.prices);
    }
    let first = &log.views.checkpoints[0];
    #[allow(
        clippy::needless_update,
        reason = "the world grows, and the fields that a later block adds take their defaults here"
    )]
    let world = World {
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
        ..World::default()
    };
    (world, bench::prices(Timestamp::MIN))
}

/// A daemon of this build in the process of the test, serving on a thread until it is stopped:
/// its `api.json` in its home names it to the binary, as it names the program.
pub struct Serving {
    stop: Option<oneshot::Sender<()>>,
    end: mpsc::Receiver<std::io::Result<()>>,
}

impl Serving {
    /// The daemon of `home` started at `at` in `world` with `prices`, serving on a thread.
    pub fn start(home: &Path, at: Timestamp, (world, prices): (World, PriceTable)) -> Self {
        let started: Started = start_given(
            &Config {
                home: home.to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
            Given {
                world,
                prices: Some(prices),
                ..Given::default()
            },
        )
        .unwrap_or_else(|why| panic!("the daemon of the test starts: {why}"));
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve(started, async move {
                let _ = stops.await;
            });
            let _ = ended.send(served);
        });
        Self {
            stop: Some(stop),
            end,
        }
    }

    /// Stops the daemon, and waits within [`WAIT`] until its serving ended well.
    pub fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.end
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the serving did not end within {WAIT:?}: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }
}

/// What the binary did for `words` in the home `home`, with its output in a pipe: its code, its
/// standard output and its standard error.
pub fn ran(home: &Path, words: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_hive"))
        .args(words)
        .env(HOME_VAR, home)
        .env_remove("NO_COLOR")
        .env_remove("TERM")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap_or_else(|why| panic!("hive {} starts: {why}", words.join(" ")));
    (
        output.status.code(),
        String::from_utf8(output.stdout).expect("the output is UTF-8"),
        String::from_utf8(output.stderr).expect("the standard error is UTF-8"),
    )
}

/// The code that a look ends with against a daemon that serves `serves`: 0, or 5 where a route
/// that it asks is of a resource that the daemon does not serve yet, which it answers
/// `501 not_built`. The asks of each look are named here by hand, as only its command knows
/// them: a block that adds a look asks B15 for its line here, and for its route in `contract.rs`,
/// in the same stack. A look that is not named here fails the test.
fn code_of(command: &str, serves: &[Resource]) -> i32 {
    let members: Vec<&str> = hive::cli::status::MEMBERS
        .iter()
        .map(|(_, route)| *route)
        .collect();
    let asks: &[&str] = match command {
        "status" => &members,
        "inbox" => hive::cli::inbox::ASKS,
        "runs" => hive::cli::runs::ASKS,
        "tree" => hive::cli::tree::ASKS,
        "sessions" => hive::cli::sessions::ASKS,
        "events" => hive::cli::events::ASKS,
        "cost" => hive::cli::cost::ASKS,
        "accounts" => hive::cli::accounts::ASKS,
        "cache" => hive::cli::cache::ASKS,
        "tasks" => hive::cli::tasks::ASKS,
        // The asks of `hive jobs` (block B34), named by their routes: its module is built in the
        // change that adds the look.
        "jobs" => &["events.list"],
        // The asks of `hive why` (block B36), named by their routes for the same reason: the
        // decisions of the router, and the lists that name the runs, the projects, the nodes and
        // the accounts of a decision.
        "why" => &[
            "placements.list",
            "runs.tree",
            "projects.list",
            "nodes.list",
            "accounts.list",
        ],
        other => panic!("hive {other} is no look that this test knows: name its ASKS here"),
    };
    let served = asks
        .iter()
        .all(|id| route(id).is_some_and(|route| serves.contains(&route.resource)));
    i32::from(if served { Code::Done } else { Code::Version }.number())
}

/// What is wrong with what the looks did against the program of the daemon on the log `name`.
fn faults_against_the_program(name: &str, folder: &Path) -> Vec<String> {
    let log = GoldenLog::read(folder)
        .unwrap_or_else(|why| panic!("the golden log {name} reads: {why:?}"));
    let hive = Path::new(env!("CARGO_BIN_EXE_hive"));
    let mut daemon = Daemon::start_with(WAIT, |home| {
        write_ids(home, &own_ids(&log)).expect("the ids of the home are written");
        append(home, &log, 0..log.texts.len());
        let mut command = Command::new(hive);
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .unwrap_or_else(|why| panic!("the daemon starts on {name}: {why}"));
    let home: PathBuf = daemon.home().to_owned();
    let mut faults = Vec::new();
    let (code, installation, errors) = ran(&home, &["status", "--json"]);
    let serves: Vec<Resource> = match (code, serde_json::from_str::<Value>(&installation)) {
        (Some(0), Ok(status)) => {
            serde_json::from_value::<Installation>(status["installation"].clone())
                .map(|installation| installation.serves)
                .unwrap_or_default()
        }
        _ => {
            faults.push(format!(
                "{name}: hive status --json ended with {code:?}: {errors}"
            ));
            Vec::new()
        }
    };
    for line in lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let want = code_of(words[0], &serves);
        let mut lines = vec![words.clone()];
        if !words.iter().any(|word| NOT_JSON.contains(word)) {
            let mut json = words.clone();
            json.push("--json");
            lines.push(json);
        }
        for words in lines {
            let shown = words.join(" ");
            let (code, output, errors) = ran(&home, &words);
            if code != Some(want) {
                faults.push(format!(
                    "{name}: hive {shown} ended with {code:?}, not {want}: {errors}"
                ));
                continue;
            }
            if words.last() == Some(&"--json") {
                for printed in output.lines() {
                    let read = serde_json::from_str::<Value>(printed);
                    match read {
                        Ok(value) if printed.is_ascii() => faults.extend(
                            crate::contract::faults_of(words[0], &value)
                                .into_iter()
                                .map(|why| format!("{name}: hive {shown}: {why}")),
                        ),
                        _ => faults.push(format!(
                            "{name}: hive {shown}: {printed:?} is no line of ASCII JSON"
                        )),
                    }
                }
            } else {
                for printed in output.lines() {
                    if width_of(printed) > WIDTH {
                        faults.push(format!(
                            "{name}: hive {shown}: {printed:?} passes {WIDTH} columns"
                        ));
                    }
                }
            }
        }
    }
    let (code, _, errors) = ran(&home, &["daemon", "status"]);
    if code != Some(0) {
        faults.push(format!(
            "{name}: hive daemon status ended with {code:?} while it runs: {errors}"
        ));
    }
    match daemon.stop(WAIT) {
        Ok(stopped) if stopped.left.is_empty() => {}
        Ok(stopped) => faults.push(format!("{name}: the daemon left {:?}", stopped.left)),
        Err(why) => faults.push(format!("{name}: the daemon does not stop: {why}")),
    }
    let none = i32::from(Code::NoDaemon.number());
    let (code, _, _) = ran(&home, &["daemon", "status"]);
    if code != Some(none) {
        faults.push(format!(
            "{name}: hive daemon status ended with {code:?} once it stopped, not {none}"
        ));
    }
    for command in COMMANDS.iter().filter(|command| command.kind == Kind::Look) {
        let (code, output, _) = ran(&home, &[command.name]);
        if code != Some(none) || !output.is_empty() {
            faults.push(format!(
                "{name}: hive {} ended with {code:?} once the daemon stopped, not {none}",
                command.name
            ));
        }
    }
    faults
}

#[test]
fn the_daemon_says_none_runs_with_the_code_of_no_daemon() {
    assert_eq!(i32::from(NOT_RUNNING), i32::from(Code::NoDaemon.number()));
}

#[test]
fn every_look_runs_against_the_program_of_the_daemon() {
    let logs = crate::snapshot::logs();
    let faults: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = logs
            .iter()
            .map(|(name, folder)| scope.spawn(move || faults_against_the_program(name, folder)))
            .collect();
        runs.into_iter()
            .flat_map(|run| run.join().expect("the looks of a log ran"))
            .collect()
    });
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}
