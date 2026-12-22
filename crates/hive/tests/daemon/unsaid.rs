//! What a daemon keeps and says of the words of a sender that passed no matcher, over the program
//! as a person runs it: planted values (`hive_testkit::canary`) stand in the end of a turn, in the
//! name of a point of a hook, in the name of an event and the `query_source` of a request of
//! telemetry, and in the parameters that a route quotes back to its own sender. None of them stands
//! in what the daemon says, nor in the record of the ends of turns in its home (`ends.rs`).

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use hive::daemon::home::HOME_VAR;
use hive::daemon::stamp::{SEED_BYTES, Stamp};
use hive::daemon::{ends, logs, taken};
use hive_core::time::Timestamp;
use hive_testkit::canary::Canary;
use hive_testkit::runner::process::Ended;
use hive_testkit::runner::server::{Daemon, Server as _};
use serde_json::{Value, json};

use super::commands::until;
use super::live::{ask, hook, stamped_hook};

/// The wait of the start and the stop of a daemon.
const WAIT: Duration = Duration::from_secs(30);

/// The time of the first hook of the test.
const FROM: i64 = 1_893_456_000_000;

/// The body of one record of telemetry with these attributes.
fn record(attributes: &[(&str, &str)]) -> String {
    let attributes: Vec<Value> = attributes
        .iter()
        .map(|(key, value)| json!({ "key": key, "value": { "stringValue": value } }))
        .collect();
    let nanos = (FROM * 1_000_000).to_string();
    json!({ "resourceLogs": [{ "scopeLogs": [{ "logRecords": [
        { "timeUnixNano": nanos, "attributes": attributes }
    ] }] }] })
    .to_string()
}

#[test]
fn a_word_that_passed_no_matcher_stands_in_no_line_and_in_no_kept_end() {
    let canary = Canary::new(14, 6);
    let values: Vec<String> = canary
        .values()
        .iter()
        .map(|value| String::from_utf8(value.clone()).expect("a canary value is text"))
        .collect();
    let [ended, point, event, source, quoted, name] = values.as_slice() else {
        panic!("six values were asked for");
    };
    let mut daemon = Daemon::start_with(WAIT, |home| {
        let mut command = Command::new(Path::new(env!("CARGO_BIN_EXE_hive")));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    // On a busy machine the daemon can say for a while that it still starts.
    assert!(
        until(|| ask(&daemon, "GET", "/v1/installation", "").0 == 200),
        "the daemon serves"
    );

    let turn = [
        json!({ "hook_event_name": "SessionStart", "source": "startup" }),
        json!({ "hook_event_name": "UserPromptSubmit", "prompt": "Count the parcels." }),
        json!({ "hook_event_name": "Stop", "last_assistant_message": ended, "later_key": ended }),
    ];
    for (n, mut body) in (0..).zip(turn) {
        body["session_id"] = json!("unsaid-session");
        body["prompt_id"] = json!("unsaid-prompt");
        body["cwd"] = json!("/work/shop");
        let stamp = Stamp {
            at: Timestamp::from_unix_millis(FROM + n * 1000).expect("a time"),
            seed: [u8::try_from(n + 1).expect("a small number"); SEED_BYTES],
        };
        stamped_hook(&daemon, &stamp, &body.to_string());
    }
    let kept = daemon.home().join(taken::TAKEN).join(ends::FOLDER);
    let files = fs::read_dir(&kept).expect("the record of the ends").count();
    assert_eq!(files, 1, "the end of the turn is kept");
    let found = canary.search_tree(&kept, &[]).expect("the record reads");
    assert!(found.is_empty(), "the record of the ends holds {found:?}");

    hook(
        &daemon,
        &json!({ "hook_event_name": point, "session_id": "unsaid-session" }).to_string(),
    );
    let telemetry = [
        record(&[("event.name", event), ("session.id", "unsaid-session")]),
        record(&[
            ("event.name", "api_request"),
            ("session.id", "unsaid-session"),
            ("prompt.id", "unsaid-prompt"),
            ("request_id", "unsaid-request"),
            ("query_source", source),
            ("model", "a-model"),
        ]),
    ];
    for body in telemetry {
        let (status, _) = ask(&daemon, "POST", "/telemetry/claude-code/v1/logs", &body);
        assert_eq!(status, 200, "the body of telemetry is taken");
    }

    let mut answers = Vec::new();
    for target in [
        format!("/v1/runs/{quoted}"),
        format!("/v1/sessions/{quoted}"),
        format!("/v1/events/{quoted}"),
        format!("/v1/events?after={quoted}%20"),
        format!("/v1/events/live?after={quoted}%20"),
        format!("/v1/runs?{name}={quoted}"),
        format!("/v1/{quoted}"),
    ] {
        let (status, answer) = ask(&daemon, "GET", &target, "");
        assert!((400..500).contains(&status), "a refusal, not {status}");
        answers.extend(answer);
    }
    let (status, answer) = ask(&daemon, "POST", &format!("/hooks/{name}"), "{}");
    assert!((400..500).contains(&status), "a refusal, not {status}");
    answers.extend(answer);
    assert!(
        !canary.search("the answers", &answers).is_empty(),
        "a route quotes a parameter back to its sender, so the search of the log says something"
    );

    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert_eq!(stopped.ended, Ended::Exit(0));
    let found = canary.search("the standard error", stopped.errors.as_bytes());
    assert!(found.is_empty(), "the daemon says {found:?}");
    let logs = daemon.home().join(logs::LOGS);
    if logs.exists() {
        let found = canary.search_tree(&logs, &[]).expect("the logs read");
        assert!(found.is_empty(), "the logs of the home hold {found:?}");
    }
    for said in [
        "does not read its point, which is none that Hive knows",
        "does not read an event, which is none that Hive knows",
        "holds requests of a query_source that the adapter does not know",
    ] {
        assert_eq!(
            stopped.errors.matches(said).count(),
            1,
            "the daemon says once that such a word came: {said}"
        );
    }
}
