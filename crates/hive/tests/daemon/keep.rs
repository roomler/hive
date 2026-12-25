//! The mode `keep` of the program, `hive daemon keep`: the keeper of one launched session, as the
//! daemon's spawn starts it. The session outlives the spawn that started it, a spawn made again
//! takes it up with its stream from the start, and an end leaves no process of it. A keeper that
//! nobody told what to keep keeps nothing and says that it failed.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::launched::keeper::{Record, TREE};
use hive::daemon::launched::spawn::KeeperSpawn;
use hive::daemon::sources::SystemClock;
use hive_claude::launch::env::{EnvPlan, EnvValue};
use hive_claude::launch::spawn::{Lines, Plan, Spawn};
use hive_core::id::ExternalId;
use hive_testkit::fake::args::{DIALECT, HOME, VARIABLES};
use hive_testkit::fake::install::{Folder, Installed};
use hive_testkit::fake::orphan::runs;
use hive_testkit::fake::script::{Awaited, SCRIPT, Script, Step, Timed};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;

/// The bound of each wait, far past what a loaded machine takes.
const WAIT: Duration = Duration::from_secs(60);

/// The harness's id of the session, invented.
const SESSION: &str = "7d0c2b5e-3f61-4a9d-8e27-5b1f6c0a9d34";

/// The lines that a spawn gives, as the test hears them.
struct Heard(Mutex<Sender<Vec<u8>>>);

impl Lines for Heard {
    fn line(&self, _: u64, line: &[u8]) {
        let _ = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(line.to_vec());
    }
}

/// Lines to give a spawn, and where the test hears them.
fn heard() -> (Arc<dyn Lines>, Receiver<Vec<u8>>) {
    let (sender, receiver) = mpsc::channel();
    (Arc::new(Heard(Mutex::new(sender))), receiver)
}

/// The daemon's spawn, whose keepers are the built program in its mode `keep`.
fn spawn() -> KeeperSpawn {
    KeeperSpawn::new(
        Path::new(env!("CARGO_BIN_EXE_hive")).to_owned(),
        vec!["daemon".into(), "keep".into()],
        Arc::new(SystemClock),
        Diagnostics::new().0,
    )
}

/// The fake harness installed in `home`, whose session waits for its stop.
fn installed(home: &Home) -> Installed {
    let kit = hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"));
    let folder = Folder::new(home.folder().join("harness"), kit)
        .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
    let installed = Installed::at(folder.installed().folder().to_path_buf());
    installed
        .install(Some("1.0.0"))
        .expect("the harness is installed");
    let steps = [
        Step::Start { resumed_from: None },
        Step::Await(Awaited::Stop),
        Step::End { exit: 0 },
    ];
    installed
        .put(&Script {
            script: SCRIPT,
            harness: "hive-fake".into(),
            version: Some("1.0.0".into()),
            session: SESSION.into(),
            parent: None,
            model: "orchard-1".into(),
            workspace: "orchard".into(),
            start_ms: 1_790_000_000_000,
            steps: steps
                .into_iter()
                .zip(0..)
                .map(|(step, turn_of)| Timed {
                    at_ms: turn_of * 1000,
                    turn_of,
                    step,
                })
                .collect(),
        })
        .expect("the script");
    installed
}

/// The plan of the session of the harness installed in `installed`.
fn plan(installed: &Installed, home: &Home) -> Plan {
    // It adds to an empty plan, so a field that a plan gets later leaves this test as it is.
    let mut env = EnvPlan::default();
    env.remove.extend(VARIABLES);
    env.set.extend([
        (HOME, EnvValue::Path(installed.folder().to_path_buf())),
        // The name of the dialect, which a value of a path carries as its text.
        (DIALECT, EnvValue::Path(PathBuf::from("native"))),
    ]);
    Plan {
        program: hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}")),
        args: vec!["--session-id".into(), SESSION.into()],
        env,
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("one"),
        session: ExternalId::from_reported(SESSION).expect("an id"),
    }
}

#[test]
fn a_session_under_the_mode_keep_outlives_its_spawn_and_ends_with_no_process_left() {
    let home = Home::new("daemon-keep").expect("a folder");
    let harness = installed(&home);
    let (lines, first) = heard();
    let begun = spawn();
    let process = begun
        .start(&plan(&harness, &home), lines)
        .unwrap_or_else(|error| {
            panic!("no session started under `hive daemon keep`: {error}: look at Command::Keep in crates/hive/src/daemon/command.rs")
        });
    let line = first
        .recv_timeout(WAIT)
        .expect("the session writes its first line");
    drop(begun);
    let again = spawn();
    let (lines, second) = heard();
    again
        .attach(&process, 0, lines)
        .unwrap_or_else(|error| panic!("the session is not taken up again: {error}"));
    assert_eq!(
        second.recv_timeout(WAIT).as_ref(),
        Ok(&line),
        "a spawn made again does not read the stream from its start"
    );
    assert!(
        harness.running().iter().any(|line| line.contains(SESSION)),
        "the session did not outlive the spawn that started it"
    );
    let record = std::fs::read(home.folder().join("sessions").join("one").join(TREE))
        .expect("the record of the tree");
    let record: Record = serde_json::from_slice(&record).expect("the record reads");
    again
        .end(&process)
        .unwrap_or_else(|error| panic!("the session does not end: {error}"));
    // The keeper goes once it told the end, so a follower finds none before long.
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    while again.attach(&process, 0, heard().0).is_ok() {
        assert!(!deadline.passed(), "the keeper of an ended session runs on");
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
    // By its id: the note of a session that runs stays where a signal ended the harness.
    while runs(record.harness) != Ok(false) {
        assert!(!deadline.passed(), "the harness of the ended session runs");
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
}

#[test]
fn a_keeper_that_nobody_told_what_to_keep_fails_and_keeps_nothing() {
    let home = Home::new("daemon-keep-nothing").expect("a folder");
    let status = Command::new(env!("CARGO_BIN_EXE_hive"))
        .args(["daemon", "keep"])
        .env("HIVE_HOME", home.folder().join("home"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("the program runs");
    assert_eq!(status.code(), Some(1), "a keeper with nothing to keep");
    assert!(
        !home.folder().join("home").exists(),
        "a keeper with nothing to keep wrote in the home"
    );
}
