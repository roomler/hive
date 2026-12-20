//! The importer of transcripts of block B13 as a part of the daemon, over the program as a person
//! runs it: `hive import transcripts <dir>` finds the events of a transcript in the log with its
//! progress, a transcript that grows while the daemon runs is followed, a stop and a start go on
//! from the progress that the stop kept with no event lost or doubled, a session that came by the
//! import alone is decided in shadow mode with no start again, a session that the log does not
//! know and whose transcript holds lines of a worker before its own is met once by its import, and an importer that does
//! not start is said while the daemon and its other parts go on.
//!
//! The transcript is the recorded one of the fixtures of the adapter of Claude Code, written into a
//! folder of a temporary home of its own, in the parts that a test cuts at the ends of lines. What
//! the log holds is held to one reading of the same lines by the adapter, in the context of the
//! node and the person of the home, of which Hive launched no session: the events of keyed ids
//! alike, and each event of a made id once, as its id is drawn anew by each reading. The daemon
//! looks at the folders on its list on its own timer, every five seconds, and the test waits for
//! what it looks for within the deadline of the kit.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use hive::daemon::home::HOME_VAR;
use hive::daemon::sources::pause;
use hive_adapter::{Adapter as _, Cx, Input, Known, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::Source;
use hive_core::id::{ExternalId, NodeId, PersonId, SessionId, WorkspaceId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::{Deadline, Ended};
use hive_testkit::runner::server::Daemon;
use serde_json::Value;

use super::collector::Collector;
use super::commands::{Started, run};
use super::live::{ask, every_event_in_order, hook};
use super::restart::OfTheHome;

/// The bound of a wait for what the importer writes: twelve of its ticks.
const WAIT: Duration = Duration::from_secs(60);

/// The start of a session, as Claude Code gives it.
const STARTED: &str = r#"{"hook_event_name":"SessionStart","session_id":"import-one","cwd":"/work/shop","source":"startup"}"#;

/// The recorded transcript of the fixtures of the adapter of Claude Code.
fn recorded() -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("hive-claude")
            .join("fixtures")
            .join("transcripts")
            .join("first-session")
            .join("transcript.jsonl"),
    )
    .unwrap_or_else(|why| panic!("the recorded transcript reads: {why}"))
}

/// The harness's id of the session of `recorded`, from its first line.
fn session_of(recorded: &[u8]) -> String {
    let first = recorded
        .split(|&byte| byte == b'\n')
        .next()
        .expect("a first line");
    let first: Value = serde_json::from_slice(first).expect("the first line is JSON");
    first["sessionId"]
        .as_str()
        .expect("the line names its session")
        .to_owned()
}

/// The length of the first `lines` whole lines of `recorded`.
fn cut(recorded: &[u8], lines: usize) -> usize {
    recorded
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'\n')
        .nth(lines - 1)
        .map(|(at, _)| at + 1)
        .expect("the transcript holds the lines")
}

/// The folder of the transcripts of a test, in a temporary home of its own, and the path of the
/// transcript of the session of `recorded` in the folder of one project under it.
struct Transcripts {
    /// The home that holds the folder, which goes with the test.
    _home: Home,
    /// The folder that `hive import transcripts` is pointed at.
    folder: PathBuf,
    /// The transcript.
    path: PathBuf,
}

impl Transcripts {
    fn new(word: &str, recorded: &[u8]) -> Self {
        let home = Home::new(word).unwrap_or_else(|why| panic!("a home of the test: {why}"));
        let folder = home.folder().join("projects");
        let path = folder
            .join("p-one")
            .join(format!("{}.jsonl", session_of(recorded)));
        fs::create_dir_all(path.parent().expect("a folder"))
            .unwrap_or_else(|why| panic!("the folder of the project is made: {why}"));
        Self {
            _home: home,
            folder,
            path,
        }
    }

    /// Appends `bytes` to the transcript, as the harness appends its lines.
    fn append(&self, bytes: &[u8]) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(bytes))
            .unwrap_or_else(|why| panic!("the transcript is appended to: {why}"));
    }

    /// The folder, as the command line is given it.
    fn word(&self) -> &str {
        self.folder.to_str().expect("the folder of a test is UTF-8")
    }
}

/// Starts the daemon of `home` in the background.
fn start(home: &Path) {
    let started = run(home, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
}

/// Stops the daemon of `home`.
fn stop(home: &Path) {
    let stopped = run(home, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
}

/// Runs `hive import transcripts` on the folder of `transcripts`, which ends once every transcript
/// under it is read to its end, and gives what it printed.
fn imported(home: &Path, transcripts: &Transcripts) -> String {
    let ran = run(home, &["import", "transcripts", transcripts.word()]);
    assert_eq!(ran.code(), Some(0), "{ran:?}");
    ran.output
}

/// Every event of the log of the daemon of `home`, in its order.
fn logged(home: &Path) -> Vec<Value> {
    every_event_in_order(&OfTheHome {
        folder: home.to_owned(),
    })
    .into_iter()
    .map(|item| item["event"].clone())
    .collect()
}

/// The events of the log that the import of a transcript wrote.
fn of_the_import(log: &[Value]) -> Vec<Value> {
    log.iter()
        .filter(|event| event["source"] == "transcript_import")
        .cloned()
        .collect()
}

/// The progress of the import of the transcript of `session` that the log holds, in its order:
/// how far each read.
fn progress_of(log: &[Value], session: &str) -> Vec<u64> {
    log.iter()
        .filter(|event| event["kind"] == "import.progressed")
        .filter(|event| event["data"]["transcript"] == session)
        .map(|event| event["data"]["read"].as_u64().expect("a count of bytes"))
        .collect()
}

/// Whether `event` has a made id, which each reading draws anew: a UUID of version 7, where a
/// keyed id is one of version 8.
fn made(event: &Value) -> bool {
    event["id"]
        .as_str()
        .and_then(|id| id.chars().nth(14))
        .is_some_and(|version| version == '7')
}

/// The events of an import as they compare: each as its text says it, but with no id where it is
/// made, in an order of their own.
pub(super) fn compared(events: &[Value]) -> Vec<String> {
    let mut compared: Vec<String> = events
        .iter()
        .map(|event| {
            let mut event = event.clone();
            if made(&event) {
                event["id"] = Value::Null;
            }
            event.to_string()
        })
        .collect();
    compared.sort();
    compared
}

/// Hive launched no session, ended none and holds the start of none.
pub(super) struct Nothing;

impl Known for Nothing {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// The node and the person of the home of the daemon, from the run that its ingest opened around
/// the session of the transcript.
pub(super) fn home_of(log: &[Value]) -> (NodeId, PersonId) {
    let opened = log
        .iter()
        .find(|event| event["kind"] == "run.started")
        .unwrap_or_else(|| panic!("the ingest opened a run around the session: {log:?}"));
    let node = opened["node"].as_str().expect("a node").parse();
    let person = opened["actor"]["person"]
        .as_str()
        .expect("the person of the home")
        .parse();
    (
        node.unwrap_or_else(|_| panic!("a node: {opened}")),
        person.unwrap_or_else(|_| panic!("a person: {opened}")),
    )
}

/// The events of one reading of `lines` by the adapter of Claude Code, in the context of the node
/// and the person of the home of `log`.
fn one_reading(lines: &[u8], log: &[Value]) -> Vec<Value> {
    let (node, person) = home_of(log);
    let clock =
        SimulatedClock::new(Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"));
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node, &clock, &entropy, &Nothing).with_person(Some(person));
    let source = Source::TranscriptImport;
    ClaudeCode::observing()
        .observe(Input::new(&source, lines), &cx)
        .unwrap_or_else(|why| panic!("the adapter reads the transcript: {why}"))
        .events
        .iter()
        .map(|event| serde_json::to_value(event).expect("an event writes"))
        .collect()
}

/// Waits within [`WAIT`] until the log of the daemon of `home` holds the events of one reading of
/// `lines`, and gives the log as it found it last.
fn holds_one_reading(home: &Path, lines: &[u8]) -> Vec<Value> {
    let deadline = Deadline::after(WAIT);
    loop {
        let log = logged(home);
        let opened = log.iter().any(|event| event["kind"] == "run.started");
        if opened && compared(&of_the_import(&log)) == compared(&one_reading(lines, &log)) {
            return log;
        }
        if deadline.passed() {
            return log;
        }
        pause(Duration::from_millis(250));
    }
}

/// Holds the log of the daemon of `home` to one reading of the whole of `recorded`: the events of
/// keyed ids alike, and each event of a made id once.
fn is_one_reading(log: &[Value], recorded: &[u8]) {
    let imported = of_the_import(log);
    let reading = one_reading(recorded, log);
    let kinds = |events: &[Value]| {
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for event in events {
            *kinds
                .entry(event["kind"].as_str().unwrap_or_default().to_owned())
                .or_default() += 1;
        }
        kinds
    };
    assert_eq!(
        kinds(&imported),
        kinds(&reading),
        "the log holds the events of one reading, each once"
    );
    assert!(
        compared(&imported) == compared(&reading),
        "the events of the import are those of one reading"
    );
}

/// `hive import transcripts` adds the folder to the list of the daemon and ends once the
/// transcript under it is read to its end: the log holds the events of its model requests and its
/// turns, filed in the run that the ingest opened around its session, and the progress of its
/// import to the end of the file.
#[test]
fn hive_import_transcripts_finds_the_events_of_a_transcript_in_the_log() {
    let recorded = recorded();
    let session = session_of(&recorded);
    let home = Started::new("import-folder");
    start(&home.folder);
    let transcripts = Transcripts::new("import-folder-projects", &recorded);
    transcripts.append(&recorded);
    let output = imported(&home.folder, &transcripts);
    assert!(
        output.contains("1 of 1 transcripts read to their end"),
        "{output}"
    );
    let log = logged(&home.folder);
    let imported = of_the_import(&log);
    let requests = imported
        .iter()
        .filter(|event| event["kind"] == "model_request.completed")
        .count();
    let turns = imported
        .iter()
        .filter(|event| event["kind"] == "turn.started")
        .count();
    assert_eq!((requests, turns), (7, 4), "{imported:?}");
    is_one_reading(&log, &recorded);
    assert_eq!(
        progress_of(&log, &session).last(),
        Some(&(recorded.len() as u64)),
        "the log holds the progress of the import to the end of the transcript"
    );
    stop(&home.folder);
}

/// A transcript that the harness appends to while the daemon runs is followed: the lines appended
/// after the import read the transcript to its end are read on, and the log holds the events of
/// one reading of the whole, none lost and none twice.
#[test]
fn a_transcript_appended_to_while_the_daemon_runs_is_followed() {
    let recorded = recorded();
    let half = cut(&recorded, 68);
    let home = Started::new("import-follow");
    start(&home.folder);
    let transcripts = Transcripts::new("import-follow-projects", &recorded);
    transcripts.append(&recorded[..half]);
    imported(&home.folder, &transcripts);
    let log = logged(&home.folder);
    is_one_reading(&log, &recorded[..half]);
    transcripts.append(&recorded[half..]);
    let log = holds_one_reading(&home.folder, &recorded);
    is_one_reading(&log, &recorded);
    stop(&home.folder);
}

/// A daemon stopped in the middle of the import of a transcript keeps the progress that waited,
/// and the daemon that starts after it goes on from there: the log holds the progress that the
/// stop wrote, and the events of one reading of the whole, none lost and none twice.
///
/// The first part of the transcript holds its one event of a made id, and its batch carries its
/// progress, as the first read of a transcript does. The second part holds events of keyed ids
/// alone, read while the daemon runs, so its progress waits, and only the stop writes it. The third
/// is appended while no daemon runs.
#[test]
fn a_daemon_stopped_in_an_import_goes_on_from_the_progress_that_its_stop_kept() {
    let recorded = recorded();
    let session = session_of(&recorded);
    let (first, second) = (cut(&recorded, 40), cut(&recorded, 90));
    let home = Started::new("import-again");
    start(&home.folder);
    let transcripts = Transcripts::new("import-again-projects", &recorded);
    transcripts.append(&recorded[..first]);
    imported(&home.folder, &transcripts);
    let log = logged(&home.folder);
    let made_in = |lines: &[u8]| {
        one_reading(lines, &log)
            .iter()
            .filter(|event| made(event))
            .count()
    };
    assert_eq!(
        made_in(&recorded[..first]),
        made_in(&recorded),
        "the first part holds every event of a made id of the transcript"
    );
    transcripts.append(&recorded[first..second]);
    let log = holds_one_reading(&home.folder, &recorded[..second]);
    is_one_reading(&log, &recorded[..second]);
    assert_eq!(
        progress_of(&log, &session),
        [first as u64],
        "the progress of the second part waits"
    );
    stop(&home.folder);
    transcripts.append(&recorded[second..]);
    start(&home.folder);
    let log = holds_one_reading(&home.folder, &recorded);
    is_one_reading(&log, &recorded);
    let progress = progress_of(&log, &session);
    assert!(
        progress.starts_with(&[first as u64, second as u64]),
        "the stop wrote the progress that waited, and the start went on from it: {progress:?}"
    );
    stop(&home.folder);
}

/// A session that came by an import alone, with no hook, is decided in shadow mode with no start
/// of the daemon again: the tick that kept its parts asks for a pass of the writer of shadow mode,
/// as the kept job of a hook does, and the log holds the shadow decision of the session of the
/// transcript (`daemon/router.rs`, The writer of shadow mode). The pass of the start came before
/// the import, so it decided nothing of it.
#[test]
fn a_session_that_came_by_an_import_alone_is_decided_in_shadow_mode_with_no_start_again() {
    let recorded = recorded();
    let home = Started::new("import-shadow");
    start(&home.folder);
    let transcripts = Transcripts::new("import-shadow-projects", &recorded);
    transcripts.append(&recorded);
    imported(&home.folder, &transcripts);
    let log = logged(&home.folder);
    let session = of_the_import(&log)
        .into_iter()
        .find(|event| event["kind"] == "session.started")
        .map(|event| event["session"].clone())
        .unwrap_or_else(|| panic!("the import started the session of the transcript: {log:?}"));
    let decided = |log: &[Value]| {
        log.iter().any(|event| {
            event["kind"] == "placement.decided"
                && event["data"]["level"] == "shadow"
                && event["session"] == session
        })
    };
    let deadline = Deadline::after(WAIT);
    loop {
        let log = logged(&home.folder);
        if decided(&log) {
            break;
        }
        assert!(
            !deadline.passed(),
            "a pass decides the session of the import in shadow mode within {WAIT:?}: {log:?}"
        );
        pause(Duration::from_millis(250));
    }
    stop(&home.folder);
}

/// The lines of `recorded` as lines of a worker of the session (`isSidechain`), which name the
/// folder of the session and start nothing: the reading of a worker writes no start of the session.
fn of_a_worker(recorded: &[u8]) -> Vec<u8> {
    let mut lines = Vec::new();
    for line in recorded.split(|&byte| byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let mut read: Value = serde_json::from_slice(line).expect("a line of JSON");
        if let Some(fields) = read.as_object_mut() {
            fields.insert("isSidechain".to_owned(), Value::Bool(true));
        }
        lines.extend(serde_json::to_vec(&read).expect("a line writes"));
        lines.push(b'\n');
    }
    lines
}

/// The import of a transcript of a session that the log does not know, whose first part holds the
/// lines of a worker of the session and no start of it, opens the run of the session and meets the
/// session once (`session.met`), under the harness of the adapter that the daemon hands the
/// ingest: `/v1/sessions` lists it in the workspace of no folder of the node. The import of the
/// rest, whose first line of the session's own starts it, meets it no second time: the start
/// replaces the meeting, so the views hold one session, the one that was met, in its run and in
/// the workspace of its folder, with one run.
#[test]
fn an_import_of_a_session_that_the_log_does_not_know_meets_it_once() {
    let recorded = recorded();
    let session = session_of(&recorded);
    let half = cut(&recorded, 68);
    let home = Started::new("import-met");
    start(&home.folder);
    let transcripts = Transcripts::new("import-met-projects", &recorded);
    let daemon = OfTheHome {
        folder: home.folder.clone(),
    };
    let viewed = || {
        let (status, page) = ask(&daemon, "GET", "/v1/sessions?limit=100", "");
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&page));
        let page: Value = serde_json::from_slice(&page).expect("a page of sessions");
        let listed: Vec<Value> = page["items"]
            .as_array()
            .expect("the items of a page")
            .iter()
            .filter(|item| item["session"]["harness_id"] == session.as_str())
            .cloned()
            .collect();
        let [listed] = listed.as_slice() else {
            panic!("one session {session} in the views: {page}");
        };
        listed.clone()
    };
    let of_kind = |log: &[Value], kind: &str| -> Vec<Value> {
        log.iter()
            .filter(|event| event["kind"] == kind)
            .cloned()
            .collect()
    };
    transcripts.append(&of_a_worker(&recorded[..half]));
    imported(&home.folder, &transcripts);
    let log = logged(&home.folder);
    assert_eq!(
        of_kind(&log, "session.started"),
        Vec::<Value>::new(),
        "the lines of a worker start no session"
    );
    let met = of_kind(&log, "session.met");
    let [met] = met.as_slice() else {
        panic!("the import meets the session of the transcript once: {met:?}");
    };
    assert_eq!(met["data"]["harness_id"], session.as_str(), "{met}");
    assert_eq!(met["data"]["harness"], "claude-code", "{met}");
    let item = viewed();
    assert_eq!(item["session"]["id"], met["session"], "{item}");
    assert_eq!(item["run"], met["run"], "{item}");
    let node: NodeId = serde_json::from_value(met["node"].clone()).expect("the node of the home");
    let unplaced = WorkspaceId::unplaced(node).to_string();
    assert_eq!(
        item["session"]["placement"]["workspace"], unplaced,
        "until a start of it says its folder, the session is in the workspace of no folder: {item}"
    );
    transcripts.append(&recorded[half..]);
    let output = imported(&home.folder, &transcripts);
    assert!(
        output.contains("1 of 1 transcripts read to their end"),
        "{output}"
    );
    let log = logged(&home.folder);
    assert_eq!(
        of_kind(&log, "session.met"),
        std::slice::from_ref(met),
        "the second import meets the session no second time"
    );
    let started = of_kind(&log, "session.started");
    assert!(
        matches!(started.as_slice(), [start] if start["session"] == met["session"] && start["run"] == met["run"]),
        "the session's own lines start the session that was met, in its run: {started:?}"
    );
    assert_eq!(of_kind(&log, "run.started").len(), 1, "one run: {log:?}");
    let item = viewed();
    assert_eq!(item["session"]["id"], met["session"], "{item}");
    assert_eq!(item["run"], met["run"], "{item}");
    assert_ne!(
        item["session"]["placement"]["workspace"], unplaced,
        "the start places the session in the workspace of its folder: {item}"
    );
    stop(&home.folder);
}

/// An importer whose memory in the home does not read does not start: the daemon says so, serves,
/// and runs its other parts, as the export, which sends the run of a session to its collector.
#[test]
fn an_importer_that_does_not_start_is_said_and_the_daemon_and_its_other_parts_go_on() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .unwrap_or_else(|why| panic!("a port of the loopback address: {why}"));
    let port = listener
        .local_addr()
        .unwrap_or_else(|why| panic!("the address of the collector: {why}"))
        .port();
    let collector = Collector::on(listener);
    let mut daemon = Daemon::start_with(WAIT, |home| {
        let settings =
            format!("endpoint = \"http://127.0.0.1:{port}\"\nsettle = 1\ninterval = 1\nlate = 1\n");
        fs::write(home.join("export.toml"), settings)
            .unwrap_or_else(|why| panic!("the settings of the export are written: {why}"));
        let memory = home.join("import");
        fs::create_dir_all(&memory)
            .unwrap_or_else(|why| panic!("the folder of the import is made: {why}"));
        fs::write(memory.join("claude-code.memory"), "no memory")
            .unwrap_or_else(|why| panic!("the memory of the import is written: {why}"));
        let mut command = Command::new(Path::new(env!("CARGO_BIN_EXE_hive")));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    hook(&daemon, STARTED);
    let sent = collector.first_traces(WAIT);
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert_eq!(
        stopped.ended,
        Ended::Exit(0),
        "the daemon ends by itself; its standard error:\n{}",
        stopped.errors
    );
    assert!(
        stopped
            .errors
            .contains("the importer of transcripts did not start")
            && stopped.errors.contains("does not read as a memory"),
        "the daemon says that the importer did not start:\n{}",
        stopped.errors
    );
    assert!(
        sent.is_some_and(|runs| runs.len() == 1),
        "the export runs beside it and sends the run of the session; the daemon said:\n{}",
        stopped.errors
    );
}
