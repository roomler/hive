//! The receiver of the telemetry of Claude Code of block B13 in the daemon, over the program as a
//! person runs it: the bodies that the exporter of logs of a recorded sitting posted to
//! `/telemetry/claude-code/v1/logs` reach the log as the events of one reading by the adapter, with
//! the side requests, the effort and the harness's own cost of each request; a body that does not
//! read is refused `400 bad_body` and writes nothing, as do a body of metrics (`404`) and one of
//! protobuf (`415`); the telemetry of a session that the log does not know opens the run of the
//! session and meets the session, which its hooks then join; a hook that is not the start of a
//! session whose start Hive missed meets the session once; a session met before a restart is met
//! once and started once by its hook, kept in the spool and sent again; a request that telemetry wrote ahead
//! of the import of the transcript that holds it is counted once, and a session that telemetry
//! alone names is listed and counts its requests; a body taken in parts holds each request once,
//! and sent again doubles nothing; and requests of a word that the adapter does not know are said
//! once.
//!
//! The bodies are those of the recorded sitting of release 2.1.347 of the fixtures of the adapter
//! of Claude Code, out of the staged form of the scrub as the exporter posted them, as the tests of
//! block B13 read them (`tests/telemetry.rs`). Each test starts the program `hive` as a daemon in a
//! home of its own (`runner::server::Daemon`). The daemon answers a body once its batch is kept,
//! and `hive import transcripts` ends once the transcript is read to its end, so each test reads
//! the log after the answer and waits for nothing else.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use hive::daemon::home::HOME_VAR;
use hive::daemon::spool::{BOUND, Kept, keep};
use hive::daemon::stamp::{SEED_BYTES, Stamp};
use hive::daemon::telemetry::PART_RECORDS;
use hive_adapter::{Adapter as _, Cx, Input, Skipped};
use hive_claude::adapter::ClaudeCode;
use hive_claude::telemetry::UNKNOWN_SOURCE;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::Source;
use hive_core::id::{NodeId, WorkspaceId};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Ended;
use hive_testkit::runner::server::{Daemon, Server};
use serde_json::{Value, json};

use super::commands::{Started, run, until};
use super::import::{Nothing, compared, home_of};
use super::live::{ask, every_event_in_order, hook};
use super::restart::OfTheHome;

/// The wait of the start and the stop of a daemon.
const WAIT: Duration = Duration::from_secs(30);

/// The path of the logs of Claude Code.
const LOGS: &str = "/telemetry/claude-code/v1/logs";

/// The path of the metrics of Claude Code, which the receiver does not take.
const METRICS: &str = "/telemetry/claude-code/v1/metrics";

/// The words of `query_source` of the side requests of the sitting, which telemetry alone writes.
const SIDE: [&str; 4] = [
    "generate_session_title",
    "prompt_suggestion",
    "web_search_tool",
    "compact",
];

/// The folder of the recorded sitting under the fixtures of the adapter of Claude Code of one
/// source.
fn recorded(source: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hive-claude")
        .join("fixtures")
        .join(source)
        .join("release-2.1.347")
        .join("i1-sitting")
}

/// The bodies of the telemetry of the sitting as the exporter posted them: each line of its fixture
/// out of the staged form of the scrub, the value of each attribute out from under its key, and the
/// two times of a record as text.
fn posted() -> Vec<String> {
    let text = fs::read_to_string(recorded("telemetry").join("telemetry.jsonl"))
        .unwrap_or_else(|why| panic!("the telemetry of the sitting reads: {why}"));
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut body: Value = serde_json::from_str(line).expect("a line of the fixture");
            let flatten = |list: &mut Value| {
                for pair in list.as_array_mut().into_iter().flatten() {
                    let (name, value) = pair["value"]
                        .as_object()
                        .and_then(|staged| staged.iter().next())
                        .map(|(name, value)| (name.clone(), value.clone()))
                        .unwrap_or_default();
                    pair["value"] = value;
                    if pair.get("key").is_none() {
                        pair["key"] = Value::String(name);
                    }
                }
            };
            for resource in body["resourceLogs"].as_array_mut().into_iter().flatten() {
                if let Some(list) = resource.pointer_mut("/resource/attributes") {
                    flatten(list);
                }
                for scope in resource["scopeLogs"].as_array_mut().into_iter().flatten() {
                    for record in scope["logRecords"].as_array_mut().into_iter().flatten() {
                        for time in ["timeUnixNano", "observedTimeUnixNano"] {
                            if let Some(nanos) = record.get(time).and_then(Value::as_u64) {
                                record[time] = Value::from(nanos.to_string());
                            }
                        }
                        if let Some(list) = record.get_mut("attributes") {
                            flatten(list);
                        }
                    }
                }
            }
            body.to_string()
        })
        .collect()
}

/// The records of a body, in their order.
fn records(body: &Value) -> Vec<&Value> {
    body["resourceLogs"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|resource| resource["scopeLogs"].as_array().into_iter().flatten())
        .flat_map(|scope| scope["logRecords"].as_array().into_iter().flatten())
        .collect()
}

/// The value of the attribute `key` of a record, as text: a text, or a whole number in either of
/// its forms.
fn attribute(record: &Value, key: &str) -> Option<String> {
    let value = &record["attributes"]
        .as_array()?
        .iter()
        .find(|pair| pair["key"] == key)?["value"];
    value["stringValue"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| match &value["intValue"] {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        })
}

/// A request of the bodies, as its record of `api_request` says it.
struct Asked {
    /// The harness's id of the request.
    id: String,
    /// The harness's id of the session of the request.
    session: String,
    /// Its word of `query_source`.
    source: String,
    /// Its effort.
    effort: String,
    /// The harness's own cost of it, in micro-dollars.
    micros: u64,
}

/// The requests of `bodies`, in their order.
fn asked(bodies: &[String]) -> Vec<Asked> {
    let mut asked = Vec::new();
    for body in bodies {
        let body: Value = serde_json::from_str(body).expect("a body of JSON");
        for record in records(&body) {
            if attribute(record, "event.name").as_deref() != Some("api_request") {
                continue;
            }
            let named = |key: &str| {
                attribute(record, key)
                    .unwrap_or_else(|| panic!("a request of the sitting names its {key}"))
            };
            asked.push(Asked {
                id: named("request_id"),
                session: named("session.id"),
                source: named("query_source"),
                effort: named("effort"),
                micros: named("cost_usd_micros")
                    .parse()
                    .expect("a cost in micro-dollars"),
            });
        }
    }
    asked
}

/// A daemon of a test, in a home that `prepare` is given before it starts.
fn daemon_with(prepare: impl FnOnce(&Path)) -> Daemon {
    Daemon::start_with(WAIT, |home| {
        prepare(home);
        let mut command = Command::new(Path::new(env!("CARGO_BIN_EXE_hive")));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .unwrap_or_else(|why| panic!("the daemon does not start: {why}"))
}

/// Stops the daemon of a test, which ends by itself with 0, and gives what it said.
fn stop(mut daemon: Daemon) -> String {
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

/// Posts `body` to the logs of Claude Code as the exporter posts it, as JSON with the token of
/// `api.json`, and gives the status and the body of the answer.
fn post(daemon: &impl Server, body: &str) -> (u16, Vec<u8>) {
    ask(daemon, "POST", LOGS, body)
}

/// Posts each of `bodies` and holds each to the answer of an export taken.
fn post_all(daemon: &impl Server, bodies: &[String]) {
    for body in bodies {
        let (status, answer) = post(daemon, body);
        assert_eq!(
            (status, answer.as_slice()),
            (200, &b"{}"[..]),
            "a body of the sitting is taken: {}",
            String::from_utf8_lossy(&answer)
        );
    }
}

/// Every event of the log of the daemon, in its order.
fn logged(daemon: &impl Server) -> Vec<Value> {
    every_event_in_order(daemon)
        .into_iter()
        .map(|item| item["event"].clone())
        .collect()
}

/// The events of `log` of one source.
fn of_source(log: &[Value], source: &str) -> Vec<Value> {
    log.iter()
        .filter(|event| event["source"] == source)
        .cloned()
        .collect()
}

/// The events of `events` of one kind.
fn of_kind<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
    events
        .iter()
        .filter(|event| event["kind"] == kind)
        .collect()
}

/// The events of one reading of `inputs` of `source` by the adapter of Claude Code, in the context
/// of the node and the person of the home of `log`, of which Hive launched no session.
fn one_reading(source: &Source, inputs: &[&[u8]], log: &[Value]) -> Vec<Value> {
    let (node, person) = home_of(log);
    let clock =
        SimulatedClock::new(Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"));
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node, &clock, &entropy, &Nothing).with_person(Some(person));
    let adapter = ClaudeCode::observing();
    inputs
        .iter()
        .flat_map(|input| {
            adapter
                .observe(Input::new(source, input), &cx)
                .unwrap_or_else(|why| panic!("the adapter reads the input: {why}"))
                .events
        })
        .map(|event| serde_json::to_value(&event).expect("an event writes"))
        .collect()
}

/// The bodies as the inputs of a reading.
fn inputs(bodies: &[String]) -> Vec<&[u8]> {
    bodies.iter().map(String::as_bytes).collect()
}

/// The telemetry of a recorded sitting, posted to a daemon, is in the log as the events of one
/// reading of its bodies by the adapter, in the context of the node and the person of the home: the
/// side requests of the sitting, which no transcript holds, and a report on each of its requests
/// with the effort and the harness's own cost of the request. An event of the harness that the
/// adapter does not read is said once.
#[test]
fn the_telemetry_of_a_recorded_sitting_is_in_the_log_as_one_reading() {
    let bodies = posted();
    let daemon = daemon_with(|_| {});
    post_all(&daemon, &bodies);
    let log = logged(&daemon);
    let told = of_source(&log, "telemetry");
    let reading = one_reading(&Source::Telemetry, &inputs(&bodies), &log);
    assert!(!reading.is_empty(), "the sitting says something");
    assert!(
        compared(&told) == compared(&reading),
        "the log holds the events of one reading of the bodies, each once"
    );
    let asked = asked(&bodies);
    let side: BTreeSet<&str> = asked
        .iter()
        .filter(|request| SIDE.contains(&request.source.as_str()))
        .map(|request| request.id.as_str())
        .collect();
    let written: BTreeSet<&str> = of_kind(&told, "model_request.completed")
        .iter()
        .map(|event| event["data"]["harness_id"].as_str().expect("an id"))
        .collect();
    assert!(!side.is_empty(), "the sitting made side requests");
    assert_eq!(
        written, side,
        "telemetry writes the side requests of the sitting, and no request of its transcript"
    );
    let reports = of_kind(&told, "model_request.reported");
    let on = |key: &str| {
        let mut values: Vec<String> = reports
            .iter()
            .map(|report| report["data"]["on"][key].to_string())
            .collect();
        values.sort();
        values
    };
    let mut efforts: Vec<String> = asked
        .iter()
        .map(|request| Value::String(request.effort.clone()).to_string())
        .collect();
    efforts.sort();
    let mut costs: Vec<String> = asked
        .iter()
        .map(|request| request.micros.to_string())
        .collect();
    costs.sort();
    assert_eq!(reports.len(), asked.len(), "one report on each request");
    assert_eq!(on("effort"), efforts, "the effort of each request");
    assert_eq!(
        on("harness_cost"),
        costs,
        "the harness's own cost of each request"
    );
    let said = stop(daemon);
    assert_eq!(
        said.matches("does not read the event hook_execution_start")
            .count(),
        1,
        "an event that the adapter does not read, which the sitting holds many records of, is said once:\n{said}"
    );
}

/// Posts `body` to `path` of the daemon with the token of `api.json` as `content_type`, and gives
/// the status of the answer.
fn posted_as(daemon: &impl Server, path: &str, content_type: &str, body: &str) -> u16 {
    let address = daemon.address();
    let mut stream = TcpStream::connect(address)
        .unwrap_or_else(|why| panic!("the daemon takes no connection: {why}"));
    stream
        .set_read_timeout(Some(WAIT))
        .expect("a timeout of the read");
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        daemon.token(),
        body.len()
    )
    .expect("the request is written");
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .unwrap_or_else(|why| panic!("no whole answer: {why}"));
    answer
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or_else(|| panic!("no status: {answer}"))
}

/// A body that does not read as a request of OTLP logs as JSON is answered `400 bad_body`, after
/// which an exporter drops it, and writes nothing, as does a body of metrics, which the receiver
/// does not take (`404`), and one of protobuf, which it does not read (`415`); a body that reads
/// is taken after them.
#[test]
fn a_body_of_telemetry_that_does_not_read_is_refused_and_writes_nothing() {
    let daemon = daemon_with(|_| {});
    for body in ["[", "not a body", r#"{"resourceLogs":7}"#] {
        let (status, answer) = post(&daemon, body);
        let problem: Value = serde_json::from_slice(&answer).unwrap_or_else(|why| {
            panic!(
                "{body}: a problem of JSON: {why}: {}",
                String::from_utf8_lossy(&answer)
            )
        });
        assert_eq!(
            (status, problem["error"].as_str()),
            (400, Some("bad_body")),
            "{body}: {problem}"
        );
    }
    let taken = told_of("refused-by-its-path", 1);
    let (status, answer) = ask(&daemon, "POST", METRICS, &taken);
    assert_eq!(
        status,
        404,
        "the receiver takes no metrics: {}",
        String::from_utf8_lossy(&answer)
    );
    assert_eq!(
        posted_as(&daemon, LOGS, "application/x-protobuf", &taken),
        415,
        "the receiver reads no protobuf"
    );
    assert!(
        logged(&daemon).is_empty(),
        "a body that does not read writes nothing, nor one of a signal or a content type that the receiver does not take"
    );
    post_all(&daemon, &[told_of("after-the-refused", 1)]);
    assert!(
        !logged(&daemon).is_empty(),
        "a body that reads after them is in the log"
    );
    stop(daemon);
}

/// The harness's id of a session of the test, and a body of telemetry of it: the prompt of a turn
/// and the request of the title of the session that it made, at the time `at` in seconds.
fn told_of(session: &str, at: u64) -> String {
    let nanos = (1_893_456_000 + at) * 1_000_000_000;
    let text = |key: &str, value: &str| json!({ "key": key, "value": { "stringValue": value } });
    let count =
        |key: &str, value: u64| json!({ "key": key, "value": { "intValue": value.to_string() } });
    let record = |attributes: Vec<Value>| json!({ "timeUnixNano": nanos.to_string(), "attributes": attributes });
    let prompt = format!("{session}-prompt");
    json!({ "resourceLogs": [{ "scopeLogs": [{ "logRecords": [
        record(vec![
            text("event.name", "user_prompt"),
            text("session.id", session),
            text("prompt.id", &prompt),
        ]),
        record(vec![
            text("event.name", "api_request"),
            text("session.id", session),
            text("prompt.id", &prompt),
            text("request_id", &format!("{session}-title")),
            text("query_source", "generate_session_title"),
            text("model", "a-model"),
            count("input_tokens", 1200),
            count("output_tokens", 20),
            count("cache_read_tokens", 0),
            count("cache_creation_tokens", 0),
            text("speed", "normal"),
            text("effort", "medium"),
            count("cost_usd_micros", 1300),
        ]),
    ] }] }] })
    .to_string()
}

/// The start of a session of the test as Claude Code hooks it, in the folder `work`.
fn started_in(session: &str, work: &Path) -> String {
    json!({
        "hook_event_name": "SessionStart",
        "session_id": session,
        "cwd": work.to_str().expect("a folder of a test is UTF-8"),
        "source": "startup",
    })
    .to_string()
}

/// The run of each session of `log` by the harness's id of the session, as its start names it, and
/// the project of each run, as the start of the run names it.
fn runs_of(log: &[Value]) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let sessions = of_kind(log, "session.started")
        .iter()
        .map(|event| {
            (
                event["data"]["harness_id"]
                    .as_str()
                    .expect("the harness's id of the session")
                    .to_owned(),
                event["run"].as_str().expect("a run").to_owned(),
            )
        })
        .collect();
    let projects = of_kind(log, "run.started")
        .iter()
        .map(|event| {
            (
                event["run"].as_str().expect("a run").to_owned(),
                event["data"]["project"]
                    .as_str()
                    .expect("a project")
                    .to_owned(),
            )
        })
        .collect();
    (sessions, projects)
}

/// The id of the project of the views whose path is `path`.
fn project_at(daemon: &impl Server, path: &str) -> String {
    let (status, page) = ask(daemon, "GET", "/v1/projects", "");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&page));
    let page: Value = serde_json::from_slice(&page).expect("a page of projects");
    page["items"]
        .as_array()
        .expect("the items of a page")
        .iter()
        .find(|item| item["path"] == path)
        .and_then(|item| item["project"]["id"].as_str())
        .unwrap_or_else(|| panic!("a project at {path}: {page}"))
        .to_owned()
}

/// The id of the project that the home of a test keeps, which declares the folder `work` of the
/// home.
const SHOP: &str = "019af463-8f9b-7001-8203-040506070809";

/// Telemetry of a session that the log does not know opens the run of the session at its first
/// event, as the ingest opens the run of a session started by hand (`hive_store::ingest`, 4), and
/// files it where no input said its folder (5): telemetry names none, so the run is filed under the
/// project that the home keeps for unfiled work. The hooks of the session that come after it join
/// that run: their start opens no second run, and the folder that they name, which a project
/// declares, does not file the run again, as a run is filed once, by the event that opens it. A
/// session whose hook comes first is filed by its folder, under the project that declares it, and
/// its telemetry joins its run. The concept pages say nothing of the order: the run of a session
/// "belongs to the project that declares the folder of its session" (`docs/concepts/run.md`).
///
/// The ingest meets the session that telemetry names first (`session.met`), under the harness of
/// the receiver that the daemon hands it, before the hook starts it, and meets no session that a
/// hook started. After the hook the views hold one session of it, the one that was met, in the
/// workspace of the folder that the hook named.
#[test]
fn telemetry_of_a_session_that_the_log_does_not_know_opens_its_run_and_its_hooks_join_it() {
    let daemon = daemon_of_the_shop();
    let work = daemon.home().join("work");
    let unfiled = project_at(&daemon, "unfiled");
    post_all(&daemon, &[told_of("telemetry-first", 10)]);
    hook(&daemon, &started_in("telemetry-first", &work));
    hook(&daemon, &started_in("hooks-first", &work));
    post_all(&daemon, &[told_of("hooks-first", 20)]);
    let log = logged(&daemon);
    let (sessions, projects) = runs_of(&log);
    let run_of = |session: &str| {
        sessions
            .get(session)
            .unwrap_or_else(|| panic!("the hook started {session}: {log:?}"))
            .clone()
    };
    let (first, second) = (run_of("telemetry-first"), run_of("hooks-first"));
    assert_ne!(first, second, "each session has a run of its own");
    assert_eq!(
        projects.len(),
        2,
        "the ingest opens one run for each session and no second: {projects:?}"
    );
    assert_eq!(
        (projects.get(&first), projects.get(&second)),
        (Some(&unfiled), Some(&SHOP.to_owned())),
        "the run that telemetry opened is filed under unfiled work, and the run that a hook opened under the project that declares its folder"
    );
    for (session, run) in [("telemetry-first", &first), ("hooks-first", &second)] {
        let told = of_source(&log, "telemetry");
        let in_run: Vec<&Value> = told
            .iter()
            .filter(|event| {
                event["data"]["harness_id"].as_str() == Some(&format!("{session}-title"))
            })
            .collect();
        assert!(
            matches!(in_run.as_slice(), [request] if request["run"] == run.as_str()),
            "{session}: its request of telemetry is in its run: {in_run:?}"
        );
    }
    let opened = |run: &str| {
        log.iter()
            .position(|event| event["kind"] == "run.started" && event["run"] == run)
            .expect("the start of the run")
    };
    let started = |session: &str| {
        log.iter()
            .position(|event| {
                event["kind"] == "session.started" && event["data"]["harness_id"] == session
            })
            .expect("the start of the session")
    };
    assert!(
        opened(&first) < started("telemetry-first"),
        "telemetry opened the run before the hook started the session"
    );
    let met = of_kind(&log, "session.met");
    let [met] = met.as_slice() else {
        panic!("the ingest meets the session that telemetry named first, and no other: {met:?}");
    };
    assert_eq!(met["data"]["harness_id"], "telemetry-first", "{met}");
    assert_eq!(met["run"], first.as_str(), "{met}");
    let meeting = log
        .iter()
        .position(|event| event["kind"] == "session.met")
        .expect("the meeting");
    assert!(
        opened(&first) < meeting && meeting < started("telemetry-first"),
        "telemetry met the session in the run that it opened, before the hook started it"
    );
    let page = viewed(&daemon, "/v1/sessions?limit=100");
    let listed: Vec<&Value> = page["items"]
        .as_array()
        .expect("the items of a page")
        .iter()
        .filter(|item| item["session"]["harness_id"] == "telemetry-first")
        .collect();
    let [listed] = listed.as_slice() else {
        panic!("one session of telemetry-first after its hook: {page}");
    };
    assert_eq!(listed["session"]["id"], met["session"], "{listed}");
    assert_eq!(listed["run"], first.as_str(), "{listed}");
    in_the_workspace_of(&log, listed, &work);
    stop(daemon);
}

/// A daemon of a test in whose home the project [`SHOP`] declares the folder `work` of the home.
fn daemon_of_the_shop() -> Daemon {
    daemon_with(|home| {
        let work = home.join("work");
        fs::create_dir_all(&work).unwrap_or_else(|why| panic!("the folder of work: {why}"));
        let project = home.join("projects").join("shop");
        fs::create_dir_all(&project).unwrap_or_else(|why| panic!("the folder of a project: {why}"));
        fs::write(
            project.join("project.toml"),
            format!(
                "id = \"{SHOP}\"\n\n[[workspace]]\npath = '{}'\n",
                work.display()
            ),
        )
        .unwrap_or_else(|why| panic!("the project file: {why}"));
    })
}

/// A hook of a session of the test that is not its start: the prompt `prompt` of the person, in
/// the folder `work`.
fn prompted_in(session: &str, prompt: &str, work: &Path) -> String {
    json!({
        "hook_event_name": "UserPromptSubmit",
        "session_id": session,
        "cwd": work.to_str().expect("a folder of a test is UTF-8"),
        "prompt_id": prompt,
        "permission_mode": "default",
        "model": "a-model",
        "prompt": "Mend the gate",
    })
    .to_string()
}

/// A hook that is not the start of a session whose start Hive missed, as where the hooks were set
/// up while the session ran, opens the run of the session and meets the session once, under the
/// harness of the adapter of the hooks that the daemon hands the ingest: `/v1/sessions` lists it,
/// in the workspace of no folder of the node (`WorkspaceId::unplaced`), as no start of it said its
/// folder, and the run is filed by the folder that the hook named, under the project that declares
/// it. A later hook of the session, and the same hook again, meet it no second time.
#[test]
fn a_hook_that_is_not_the_start_of_a_session_whose_start_was_missed_meets_it_once() {
    let daemon = daemon_of_the_shop();
    let work = daemon.home().join("work");
    hook(&daemon, &prompted_in("start-missed", "prompt-one", &work));
    hook(&daemon, &prompted_in("start-missed", "prompt-one", &work));
    hook(&daemon, &prompted_in("start-missed", "prompt-two", &work));
    let log = logged(&daemon);
    assert!(
        of_kind(&log, "session.started").is_empty(),
        "no hook started the session: {log:?}"
    );
    let opened = of_kind(&log, "run.started");
    let [opened] = opened.as_slice() else {
        panic!("the first hook opens one run: {opened:?}");
    };
    assert_eq!(
        opened["data"]["project"], SHOP,
        "the run is filed by the folder that the hook named: {opened}"
    );
    let met = of_kind(&log, "session.met");
    let [met] = met.as_slice() else {
        panic!("the hooks meet the session once: {met:?}");
    };
    assert_eq!(met["data"]["harness_id"], "start-missed", "{met}");
    assert_eq!(met["data"]["harness"], "claude-code", "{met}");
    assert_eq!(met["run"], opened["run"], "{met}");
    let item = session_of(&daemon, "start-missed");
    assert_eq!(item["session"]["id"], met["session"], "{item}");
    assert_eq!(item["run"], met["run"], "{item}");
    let node: NodeId = serde_json::from_value(met["node"].clone()).expect("the node of the home");
    assert_eq!(
        item["session"]["placement"]["workspace"],
        WorkspaceId::unplaced(node).to_string(),
        "until a start of it says its folder, the session is in the workspace of no folder: {item}"
    );
    stop(daemon);
}

/// The workspace of the views of a session, held to the folder that a hook named: the log records
/// that workspace once, for `folder`.
fn in_the_workspace_of(log: &[Value], item: &Value, folder: &Path) {
    let folder = folder.to_str().expect("a folder of a test is UTF-8");
    let placed: Vec<&Value> = of_kind(log, "workspace.recorded")
        .into_iter()
        .filter(|event| event["data"]["workspace"] == item["session"]["placement"]["workspace"])
        .collect();
    assert!(
        matches!(placed.as_slice(), [recorded] if recorded["data"]["folder"] == folder),
        "the session is in the workspace of the folder that the hook named: {item} {placed:?}"
    );
}

/// Telemetry that meets a session, a restart before the first hook of the session, the same body
/// again, the start of the session kept in the spool while no daemon ran and taken at the next
/// start, and then the same start again live, the same body once more and another restart: the log
/// holds one meeting of the session, one start of it and one run, and the views one session of it,
/// the one that was met, in the run that telemetry opened and in the workspace of the folder that
/// the hook named, with its request counted once in its session and in the totals.
#[test]
fn a_session_met_before_a_restart_is_met_once_and_started_once_by_its_hook_kept_in_the_spool() {
    let home = Started::new("met-restart");
    let work = home.folder.join("work");
    fs::create_dir_all(&work).unwrap_or_else(|why| panic!("the folder of work: {why}"));
    let daemon = OfTheHome {
        folder: home.folder.clone(),
    };
    let told = told_of("met-restart", 10);
    let started = started_in("met-restart", &work);
    let command = |words: &[&str]| {
        let ran = run(&home.folder, words);
        assert_eq!(ran.code(), Some(0), "{words:?}: {ran:?}");
    };
    command(&["daemon", "start"]);
    post_all(&daemon, std::slice::from_ref(&told));
    let item = session_of(&daemon, "met-restart");
    let met = of_kind(&logged(&daemon), "session.met")
        .first()
        .map(|met| (*met).clone())
        .expect("telemetry meets the session");
    let node: NodeId = serde_json::from_value(met["node"].clone()).expect("the node of the home");
    assert_eq!(
        item["session"]["placement"]["workspace"],
        WorkspaceId::unplaced(node).to_string(),
        "before its hook, the session is in the workspace of no folder: {item}"
    );
    command(&["daemon", "restart"]);
    post_all(&daemon, std::slice::from_ref(&told));
    command(&["daemon", "stop"]);
    let stamp = Stamp {
        at: Timestamp::from_unix_millis(1_893_456_020_000).expect("a time"),
        seed: [0x3c; SEED_BYTES],
    };
    let kept = keep(
        &home.folder,
        "claude-code",
        &stamp,
        started.as_bytes(),
        &BOUND,
    )
    .expect("the hook is kept");
    assert!(matches!(kept, Kept::File(_)), "{kept:?}");
    command(&["daemon", "start"]);
    assert!(
        until(|| !of_kind(&logged(&daemon), "session.started").is_empty()),
        "the daemon takes the start that the spool kept once it serves"
    );
    hook(&daemon, &started);
    post_all(&daemon, std::slice::from_ref(&told));
    command(&["daemon", "restart"]);
    let log = logged(&daemon);
    let count = |kind: &str| of_kind(&log, kind).len();
    assert_eq!(
        (
            count("session.met"),
            count("session.started"),
            count("run.started")
        ),
        (1, 1, 1),
        "one meeting of the session, one start of it and one run: {log:?}"
    );
    let item = session_of(&daemon, "met-restart");
    assert_eq!(item["session"]["id"], met["session"], "{item}");
    assert_eq!(item["run"], met["run"], "{item}");
    in_the_workspace_of(&log, &item, &work);
    assert_eq!(
        cost_at(&item, ""),
        (1, 0, 1),
        "the session counts its request once, of a model with no price"
    );
    assert_eq!(
        cost_at(&viewed(&daemon, "/v1/cost"), "/total"),
        (1, 0, 1),
        "the totals count the request once"
    );
    command(&["daemon", "stop"]);
}

/// The transcript of the sitting in a folder of a temporary home of its own, as Claude Code keeps
/// it in the folder of one project: the home, the folder that `hive import transcripts` is pointed
/// at, the transcript, and the harness's id of its session.
fn transcripts(word: &str) -> (Home, PathBuf, Vec<u8>, String) {
    let transcript = fs::read(recorded("transcripts").join("transcript.jsonl"))
        .unwrap_or_else(|why| panic!("the transcript of the sitting reads: {why}"));
    let first: Value = serde_json::from_slice(
        transcript
            .split(|&byte| byte == b'\n')
            .next()
            .expect("a first line"),
    )
    .expect("the first line is JSON");
    let session = first["sessionId"]
        .as_str()
        .expect("the line names its session")
        .to_owned();
    let home = Home::new(word).unwrap_or_else(|why| panic!("a home of the test: {why}"));
    let folder = home.folder().join("projects");
    let project = folder.join("p-one");
    fs::create_dir_all(&project).unwrap_or_else(|why| panic!("the folder of a project: {why}"));
    fs::write(project.join(format!("{session}.jsonl")), &transcript)
        .unwrap_or_else(|why| panic!("the transcript is written: {why}"));
    (home, folder, transcript, session)
}

/// A word of `query_source` that the adapter does not know, as a later release may bring.
const NEW_WORD: &str = "a_part_of_a_later_release";

/// The view of the session in `/v1/sessions` whose harness's id is `harness_id`.
fn session_of(daemon: &impl Server, harness_id: &str) -> Value {
    let (status, page) = ask(daemon, "GET", "/v1/sessions?limit=100", "");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&page));
    let page: Value = serde_json::from_slice(&page).expect("a page of sessions");
    page["items"]
        .as_array()
        .expect("the items of a page")
        .iter()
        .find(|item| item["session"]["harness_id"] == harness_id)
        .unwrap_or_else(|| panic!("the session {harness_id} in the views: {page}"))
        .clone()
}

/// The cost of a view whose cost and requests stand at `pointer`: its requests, the sum of those
/// whose cost is known, and the number of those whose cost is unknown.
fn cost_at(view: &Value, pointer: &str) -> (u64, u64, u64) {
    let count = |at: &str| {
        view.pointer(&format!("{pointer}{at}"))
            .and_then(Value::as_u64)
            .unwrap_or_else(|| panic!("{pointer}{at} of {view}"))
    };
    (
        count("/requests"),
        count("/cost/money"),
        count("/cost/unpriced"),
    )
}

/// The session of the views whose harness's id is `harness_id`: its id, and its cost, as the
/// requests, the sum of those whose cost is known, and the number of those whose cost is unknown.
fn cost_of_the_session(daemon: &impl Server, harness_id: &str) -> (String, (u64, u64, u64)) {
    let item = session_of(daemon, harness_id);
    (
        item["session"]["id"].as_str().expect("an id").to_owned(),
        cost_at(&item, ""),
    )
}

/// The view of `path`, which answers `200`.
fn viewed(daemon: &impl Server, path: &str) -> Value {
    let (status, page) = ask(daemon, "GET", path, "");
    assert_eq!(status, 200, "{path}: {}", String::from_utf8_lossy(&page));
    serde_json::from_slice(&page).unwrap_or_else(|why| panic!("{path} answers JSON: {why}"))
}

/// Telemetry of the sitting is taken before the import of its transcript reads the same requests,
/// one of them under a word of `query_source` that the adapter does not know, which both sources
/// then write. The store holds one event of each id that both sources wrote, the one that its rule
/// puts first (`hive_store::contract::held`): the request by the later version of its kind, which
/// telemetry writes with its uses not reported, and the starts of the turns and the decisions on
/// permissions, of one version, by the order of the sources, which puts `telemetry` before
/// `transcript_import`; telemetry's, each. The projection of cost counts each request once: each
/// request whose cost is known costs the harness's own figure, and those of unknown cost are the
/// search of the web, whose uses telemetry does not report, and the request of the new word, whose
/// held event is telemetry's. The daemon names the new word once, and does not say the skip that
/// counts its request.
///
/// The sitting holds a second session that telemetry alone names, which no hook and no transcript
/// of the fixtures starts. The ingest meets it (`session.met`) under the harness of the receiver
/// that the daemon hands it, so `/v1/sessions` lists it, in the workspace of no folder of the node
/// (`WorkspaceId::unplaced`) until a hook names its folder, and its side request, the title of the
/// session, counts in its session, its run and the totals. Its request of the main thread, which
/// no transcript holds, is a report that counts no request (`model_request.reported`).
#[test]
fn telemetry_held_ahead_of_the_import_of_the_transcript_counts_each_request_once() {
    let mut bodies = posted();
    let transcript_requests: BTreeSet<String> = {
        let (_home, _folder, transcript, _) = transcripts("telemetry-held-reading");
        transcript
            .split(|&byte| byte == b'\n')
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
            .filter_map(|line| line["requestId"].as_str().map(str::to_owned))
            .collect()
    };
    // One request of the main thread that the transcript holds, under the new word.
    let renamed = asked(&bodies)
        .into_iter()
        .find(|request| {
            request.source == "repl_main_thread" && transcript_requests.contains(&request.id)
        })
        .expect("a request of the main thread that the transcript holds")
        .id;
    for body in &mut bodies {
        let mut read: Value = serde_json::from_str(body).expect("a body of JSON");
        for resource in read["resourceLogs"].as_array_mut().into_iter().flatten() {
            for scope in resource["scopeLogs"].as_array_mut().into_iter().flatten() {
                for record in scope["logRecords"].as_array_mut().into_iter().flatten() {
                    if attribute(record, "request_id").as_deref() != Some(renamed.as_str()) {
                        continue;
                    }
                    for pair in record["attributes"].as_array_mut().into_iter().flatten() {
                        if pair["key"] == "query_source" {
                            pair["value"] = json!({ "stringValue": NEW_WORD });
                        }
                    }
                }
            }
        }
        *body = read.to_string();
    }
    let asked = asked(&bodies);
    assert_eq!(
        asked
            .iter()
            .filter(|request| request.source == NEW_WORD)
            .map(|request| request.id.as_str())
            .collect::<Vec<_>>(),
        [renamed.as_str()],
        "the one request is under the new word"
    );
    let daemon = daemon_with(|_| {});
    post_all(&daemon, &bodies);
    let (_home, folder, transcript, session) = transcripts("telemetry-held");
    let ran = run(
        daemon.home(),
        &[
            "import",
            "transcripts",
            folder.to_str().expect("a folder of a test is UTF-8"),
        ],
    );
    assert_eq!(ran.code(), Some(0), "{ran:?}");
    assert!(
        ran.output.contains("1 of 1 transcripts read to their end"),
        "{}",
        ran.output
    );
    let log = logged(&daemon);
    let told = one_reading(&Source::Telemetry, &inputs(&bodies), &log);
    let imported = one_reading(&Source::TranscriptImport, &[&transcript], &log);
    let by_id = |events: &[Value]| -> BTreeMap<String, Value> {
        events
            .iter()
            .map(|event| {
                (
                    event["id"].as_str().expect("an id").to_owned(),
                    event.clone(),
                )
            })
            .collect()
    };
    let (in_log, of_telemetry) = (by_id(&log), by_id(&told));
    let mut both: BTreeMap<String, usize> = BTreeMap::new();
    for event in &imported {
        let id = event["id"].as_str().expect("an id");
        let Some(written) = of_telemetry.get(id) else {
            continue;
        };
        *both
            .entry(event["kind"].as_str().expect("a kind").to_owned())
            .or_default() += 1;
        assert_eq!(
            in_log.get(id),
            Some(written),
            "the log holds telemetry's event of an id that both sources wrote: {event}"
        );
    }
    assert_eq!(
        both.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "model_request.completed",
            "permission.decided",
            "turn.started"
        ],
        "both sources write the request of the new word, and the turns and the decisions of the sitting: {both:?}"
    );
    let reading = [told, imported].concat();
    let (id, cost) = cost_of_the_session(&daemon, &session);
    let requests: BTreeSet<&str> = of_kind(&reading, "model_request.completed")
        .iter()
        .filter(|event| event["session"] == id.as_str())
        .map(|event| event["data"]["harness_id"].as_str().expect("an id"))
        .collect();
    let held: Vec<&Value> = of_kind(&log, "model_request.completed")
        .into_iter()
        .filter(|event| event["data"]["harness_id"] == renamed.as_str())
        .collect();
    assert!(
        matches!(held.as_slice(), [event] if event["source"] == "telemetry"),
        "the log holds one event of the request that both sources wrote, telemetry's: {held:?}"
    );
    let unknown: BTreeSet<&str> = asked
        .iter()
        .filter(|request| request.source == "web_search_tool" || request.id == renamed)
        .map(|request| request.id.as_str())
        .collect();
    let known: u64 = asked
        .iter()
        .filter(|request| requests.contains(request.id.as_str()))
        .filter(|request| !unknown.contains(request.id.as_str()))
        .map(|request| request.micros)
        .sum();
    assert_eq!(
        unknown.len(),
        2,
        "the search and the request of the new word"
    );
    assert_eq!(
        cost,
        (requests.len() as u64, known, unknown.len() as u64),
        "each request is counted once: those of known cost at the harness's own figure, the others as unknown"
    );
    // The second session, which telemetry alone names.
    let alone: Vec<&str> = asked
        .iter()
        .map(|request| request.session.as_str())
        .filter(|named| *named != session)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let [alone] = alone.as_slice() else {
        panic!("the sitting holds one session besides that of the transcript: {alone:?}");
    };
    let side: Vec<&Asked> = asked
        .iter()
        .filter(|request| request.session == *alone && SIDE.contains(&request.source.as_str()))
        .collect();
    let side_cost = (
        side.len() as u64,
        side.iter().map(|request| request.micros).sum::<u64>(),
        0,
    );
    assert_eq!(
        side_cost,
        (1, 134, 0),
        "the session that telemetry alone names asked one side request, the title, at 134 micro-dollars"
    );
    // Telemetry comes first here, so the ingest meets the session of the transcript as well.
    let met: Vec<&Value> = of_kind(&log, "session.met")
        .into_iter()
        .filter(|event| event["data"]["harness_id"] == *alone)
        .collect();
    let [met] = met.as_slice() else {
        panic!("the ingest meets the session that telemetry alone names once: {met:?}");
    };
    let item = session_of(&daemon, alone);
    assert_eq!(item["session"]["id"], met["session"], "{item}");
    let node: NodeId = serde_json::from_value(met["node"].clone()).expect("the node of the home");
    assert_eq!(
        item["session"]["placement"]["workspace"],
        WorkspaceId::unplaced(node).to_string(),
        "until a hook names its folder, the session is in the workspace of no folder: {item}"
    );
    assert_eq!(
        cost_at(&item, ""),
        side_cost,
        "its session counts its side request"
    );
    let run = item["run"].as_str().expect("the run of the session");
    assert_eq!(
        cost_at(&viewed(&daemon, &format!("/v1/runs/{run}")), "/item"),
        side_cost,
        "its run counts its side request"
    );
    let total = cost_at(&viewed(&daemon, "/v1/cost"), "/total");
    assert_eq!(
        total,
        (
            requests.len() as u64 + side_cost.0,
            known + side_cost.1,
            unknown.len() as u64
        ),
        "the totals count the requests of both sessions, each once"
    );
    let said = stop(daemon);
    assert_eq!(
        said.matches(NEW_WORD).count(),
        1,
        "the daemon names the new word once:\n{said}"
    );
    let Skipped::Unreadable { what: counted } = UNKNOWN_SOURCE else {
        panic!(
            "the skip of a word that the adapter does not know is of a reading that does not read"
        );
    };
    assert!(
        !said.contains(counted),
        "the skip that counts the request of the new word is not said again:\n{said}"
    );
}

/// What the daemon says once for its life where telemetry holds requests of a word of
/// `query_source` that the adapter does not know, whatever the words.
const UNKNOWN_SAID: &str = "holds requests of a query_source that the adapter does not know";

/// A body of telemetry of the session `session` of the test: the prompt of a turn, and a request
/// of the turn for each of `words`, each word its `query_source`, under ids of their own.
fn requests_of(session: &str, words: &[&str]) -> String {
    let nanos = 1_893_456_001_000_000_000_u64;
    let text = |key: &str, value: &str| json!({ "key": key, "value": { "stringValue": value } });
    let count =
        |key: &str, value: u64| json!({ "key": key, "value": { "intValue": value.to_string() } });
    let record = |attributes: Vec<Value>| json!({ "timeUnixNano": nanos.to_string(), "attributes": attributes });
    let prompt = format!("{session}-prompt");
    let mut records = vec![record(vec![
        text("event.name", "user_prompt"),
        text("session.id", session),
        text("prompt.id", &prompt),
    ])];
    records.extend(words.iter().enumerate().map(|(n, word)| {
        record(vec![
            text("event.name", "api_request"),
            text("session.id", session),
            text("prompt.id", &prompt),
            text("request_id", &format!("{session}-request-{n}")),
            text("query_source", word),
            text("model", "a-model"),
            count("input_tokens", 1200),
            count("output_tokens", 20),
            count("cache_read_tokens", 0),
            count("cache_creation_tokens", 0),
            text("speed", "normal"),
            text("effort", "medium"),
            count("cost_usd_micros", 1300),
        ])
    }));
    json!({ "resourceLogs": [{ "scopeLogs": [{ "logRecords": records }] }] }).to_string()
}

/// A body of more records than a part holds is taken in parts (`daemon/telemetry.rs`, In parts),
/// and the log holds the events of one reading of the whole body by the adapter, each request
/// once. The same body sent again, as an exporter sends a body that a busy daemon refused at a
/// later part, doubles nothing: the events of telemetry are keyed.
#[test]
fn a_body_taken_in_parts_holds_each_request_once_and_sent_again_doubles_nothing() {
    let words = vec!["generate_session_title"; 2 * PART_RECORDS + 1];
    let body = requests_of("in-parts", &words);
    let daemon = daemon_with(|_| {});
    post_all(&daemon, std::slice::from_ref(&body));
    let log = logged(&daemon);
    let told = of_source(&log, "telemetry");
    let reading = one_reading(&Source::Telemetry, &[body.as_bytes()], &log);
    assert!(
        compared(&told) == compared(&reading),
        "the log holds the events of one reading of the body, each once"
    );
    let requests: Vec<&str> = of_kind(&told, "model_request.completed")
        .iter()
        .map(|event| event["data"]["harness_id"].as_str().expect("an id"))
        .collect();
    let each: BTreeSet<&str> = requests.iter().copied().collect();
    assert_eq!(
        (requests.len(), each.len()),
        (words.len(), words.len()),
        "each request of the body once"
    );
    post_all(&daemon, &[body]);
    assert!(
        logged(&daemon) == log,
        "the body sent again writes nothing new"
    );
    stop(daemon);
}

/// That telemetry holds requests of a word of `query_source` that the adapter does not know is
/// said once for the life of the daemon, whatever the word: a word that is no name, which the
/// receiver of block B13 does not name, shows too, and the requests are written and counted.
#[test]
fn requests_of_a_word_that_is_no_name_are_said_once() {
    let daemon = daemon_with(|_| {});
    post_all(
        &daemon,
        &[
            requests_of("no-name-one", &["   "]),
            requests_of("no-name-two", &["   ", NEW_WORD]),
        ],
    );
    let told = of_source(&logged(&daemon), "telemetry");
    assert_eq!(
        of_kind(&told, "model_request.completed").len(),
        3,
        "each request is written"
    );
    let said = stop(daemon);
    assert_eq!(
        said.matches(UNKNOWN_SAID).count(),
        1,
        "that such requests come is said once:\n{said}"
    );
    assert_eq!(
        said.matches(NEW_WORD).count(),
        1,
        "the word that is a name is named once:\n{said}"
    );
}
