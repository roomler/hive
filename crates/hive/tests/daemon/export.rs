//! The export of telemetry as a part of the daemon (`export.rs` of the daemon): off where the home
//! holds no `export.toml`, and on where it does, sending to a collector of the test on the loopback
//! address. The test of load runs it under load with its endpoint unreachable (`load.rs`).

use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use hive_testkit::runner::play::HOME_VAR;
use hive_testkit::runner::process::Ended;
use hive_testkit::runner::server::{Daemon, Server as _};

use super::collector::Collector;
use super::live::{every_event_in_order, hook};

/// The wait of each step: the start and the stop of the daemon, and the first post of traces.
const WAIT: Duration = Duration::from_secs(30);

/// What the daemon says where its export starts, but the endpoint.
const ON: &str = "the export sends traces and metrics to ";

/// The start of a session, as Claude Code gives it.
const STARTED: &str = r#"{"hook_event_name":"SessionStart","session_id":"export-one","cwd":"/work/shop","source":"startup"}"#;

/// A daemon of the binary whose home holds `settings` as its `export.toml`, where given.
fn daemon(settings: Option<String>) -> Daemon {
    Daemon::start_with(WAIT, |home| {
        if let Some(settings) = settings {
            fs::write(home.join("export.toml"), settings)
                .unwrap_or_else(|why| panic!("the settings of the export are written: {why}"));
        }
        let mut command = Command::new(Path::new(env!("CARGO_BIN_EXE_hive")));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .unwrap_or_else(|why| panic!("the daemon does not start: {why}"))
}

/// Stops `daemon`, which ends by itself, and gives its standard error.
fn stopped(daemon: &mut Daemon) -> String {
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert_eq!(
        stopped.ended,
        Ended::Exit(0),
        "the daemon ends by itself; its standard error:\n{}",
        stopped.errors
    );
    stopped.errors
}

/// A daemon whose home holds no `export.toml` starts no export: it says nothing of one and keeps
/// no state of one. One whose home holds it starts the export, which says so, keeps its state in
/// `export/state.json`, and sends the run of a session to the collector of its endpoint.
#[test]
fn a_daemon_starts_the_export_where_export_toml_stands_in_its_home_and_not_where_it_does_not() {
    let mut off = daemon(None);
    hook(&off, STARTED);
    let errors = stopped(&mut off);
    assert!(
        !errors.contains("export"),
        "a daemon without export.toml says nothing of an export: {errors}"
    );
    assert!(
        !off.home().join("export").exists(),
        "a daemon without export.toml keeps no state of an export"
    );

    let listener = TcpListener::bind("127.0.0.1:0")
        .unwrap_or_else(|why| panic!("a port of the loopback address: {why}"));
    let port = listener
        .local_addr()
        .unwrap_or_else(|why| panic!("the address of the collector: {why}"))
        .port();
    let collector = Collector::on(listener);
    let mut on = daemon(Some(format!(
        "endpoint = \"http://127.0.0.1:{port}\"\nsettle = 1\ninterval = 1\nlate = 1\n"
    )));
    hook(&on, STARTED);
    let runs: Vec<String> = every_event_in_order(&on)
        .iter()
        .filter(|item| item["event"]["kind"] == "run.started")
        .filter_map(|item| item["event"]["run"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(runs.len(), 1, "the session opened one run: {runs:?}");
    let sent = collector.first_traces(WAIT);
    let errors = stopped(&mut on);
    assert_eq!(
        sent,
        Some(runs.into_iter().collect()),
        "the export sends the run of the session to the collector; the daemon said:\n{errors}"
    );
    assert!(
        errors.contains(&format!("{ON}http://127.0.0.1:{port}")),
        "the daemon says that the export is on: {errors}"
    );
    assert!(
        on.home().join("export").join("state.json").is_file(),
        "the export keeps its state in export/state.json of the home"
    );
}
