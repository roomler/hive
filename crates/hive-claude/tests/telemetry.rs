//! The telemetry of Claude Code: the entries that switch its export on, and the recorded bodies of
//! the exporter of logs, read by the adapter.
//!
//! Each folder `fixtures/telemetry/release-<version>/` is the recording of one release, a folder of
//! each run of the harness in it. A run holds `telemetry.jsonl`, one OTLP/JSON export request of
//! logs (`ExportLogsServiceRequest`) on each line, as the exporter posted it to the receiver and as
//! the relay of the canary writes it, in the form of the stage of the scrubber of the test kit
//! (`telemetry_scrub`) and as the scrubber gave it back, beside the scrubber's `recording.json` and
//! `scrubbed.json`. The file `release-<version>.expected.jsonl` beside the folder of the release
//! holds the events and the skips that the adapter gives for them, in the order of the runs by
//! name, of the bodies and of the records in each; a body is named `<run>/<line>`. It stands
//! outside the folder, since every file beside `scrubbed.json` is held to the words that the
//! scrubber writes (`hive_testkit::scrub::check`), and an event is no such file. A line is
//! `{"body":..,"kind":..,"id":..,"data":..}` for an event and `{"body":..,"skipped":..}` for a
//! skip. `HIVE_GOLDEN=add` writes the file of a release that has none, for the person to read
//! before it is committed; a file that stands is never written again.
//!
//! The last two tests hold the keys of the three sources of one session against each other (step 7
//! of block B13): the hooks, the transcript and telemetry of one invented session give one event of
//! each occurrence, and so do the recorded runs whose transcripts stand in
//! `fixtures/transcripts/release-<version>/<run>/`.

mod telemetry_scrub;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use hive_adapter::{Adapter, Cx, Input, Known, Observed, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_claude::telemetry::export::{self, LOGS_PATH};
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::{Data, EventId, Source};
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use serde_json::{Value, json};

#[test]
fn the_export_points_the_logs_alone_at_the_daemon_as_json() {
    let made = export::export(51_234, "hive telemetry headers --port 51234".to_owned());
    let keys: Vec<&str> = made.env.iter().map(|(key, _)| *key).collect();
    assert_eq!(
        keys,
        [
            "CLAUDE_CODE_ENABLE_TELEMETRY",
            "OTEL_LOGS_EXPORTER",
            "OTEL_EXPORTER_OTLP_LOGS_PROTOCOL",
            "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT",
            "CLAUDE_CODE_OTEL_HEADERS_HELPER_DEBOUNCE_MS",
        ]
    );
    assert!(
        !keys
            .iter()
            .any(|key| key.contains("METRICS") || key.contains("TRACES")),
        "no metric and no trace is pointed at Hive"
    );
    let endpoint = &made.env[3].1;
    assert_eq!(endpoint, &format!("http://127.0.0.1:51234{LOGS_PATH}"));
    assert!(export::is_hive_helper(&made.helper, &made.helper));
    assert_eq!(made.env[4].1, "60000", "the helper runs once a minute");
}

/// Hive launched no session, ended none and holds the start of none.
struct Nothing;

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

/// What the adapter makes of a body, on the node and at the time of the tests.
fn observed(bytes: &[u8]) -> Observed {
    let start = Timestamp::from_unix_millis(1_893_456_000_000)
        .unwrap_or_else(|error| panic!("a time: {error:?}"));
    let clock = SimulatedClock::new(start);
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(
        NodeId::new(start, [7; RANDOM_BYTES]),
        &clock,
        &entropy,
        &Nothing,
    );
    ClaudeCode::observing()
        .observe(Input::new(&Source::Telemetry, bytes), &cx)
        .unwrap_or_else(|error| panic!("the adapter reads telemetry: {error:?}"))
}

/// The folder of the recordings of telemetry.
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("telemetry")
}

/// The folders of the recorded releases, by name.
fn releases() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root()) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .map(|entry| entry.unwrap_or_else(|error| panic!("{error}")).path())
        .filter(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("release-"))
        })
        .collect();
    found.sort();
    found
}

/// The recorded bodies of a release, each named `<run>/<line>` with its bytes, in the order of the
/// runs by name and of the lines of each.
fn bodies(release: &Path) -> Vec<(String, Vec<u8>)> {
    let mut runs: Vec<PathBuf> = fs::read_dir(release)
        .unwrap_or_else(|error| panic!("{}: {error}", release.display()))
        .map(|entry| entry.unwrap_or_else(|error| panic!("{error}")).path())
        .filter(|path| path.join("telemetry.jsonl").is_file())
        .collect();
    runs.sort();
    let mut found = Vec::new();
    for run in runs {
        let name = run
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = fs::read_to_string(run.join("telemetry.jsonl"))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        for (index, line) in text.lines().enumerate() {
            if !line.trim().is_empty() {
                let body = telemetry_scrub::unstage(line)
                    .unwrap_or_else(|error| panic!("{name}/{}: {error}", index + 1));
                found.push((format!("{name}/{}", index + 1), body.into_bytes()));
            }
        }
    }
    found
}

/// The lines of the expected events of a release for what the adapter made of one body.
fn lines(body: &str, observed: &Observed) -> Vec<String> {
    let mut lines: Vec<String> = observed
        .events
        .iter()
        .map(|event| {
            json!({
                "body": body,
                "kind": event.data.name(),
                "id": event.id.to_string(),
                "data": serde_json::to_value(&event.data)
                    .unwrap_or_else(|error| panic!("data is JSON: {error}")),
            })
            .to_string()
        })
        .collect();
    lines.extend(
        observed
            .skipped
            .iter()
            .map(|skipped| json!({"body": body, "skipped": format!("{skipped:?}")}).to_string()),
    );
    lines
}

#[test]

fn the_recorded_bodies_of_every_version_give_their_expected_events() {
    let releases = releases();
    assert!(
        !releases.is_empty(),
        "fixtures/telemetry holds the recording of a release"
    );
    for release in releases {
        let bodies = bodies(&release);
        assert!(!bodies.is_empty(), "{} holds a body", release.display());
        let mut made: Vec<String> = Vec::new();
        let mut kinds = BTreeSet::new();
        for (name, bytes) in &bodies {
            let observed = observed(bytes);
            kinds.extend(observed.events.iter().map(|event| event.data.name()));
            made.extend(lines(name, &observed));
        }
        let name = release
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let path = root().join(format!("{name}.expected.jsonl"));
        if !path.exists() && std::env::var("HIVE_GOLDEN").as_deref() == Ok("add") {
            let text: String = made.iter().map(|line| format!("{line}\n")).collect();
            fs::write(&path, text).unwrap_or_else(|error| panic!("{error}"));
        }
        let expected = fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!(
                "{}: {error}; HIVE_GOLDEN=add writes it for the person to read",
                path.display()
            )
        });
        let expected: Vec<&str> = expected.lines().collect();
        assert_eq!(made, expected, "{}", release.display());
        assert!(
            kinds.contains("turn.started") && kinds.contains("model_request.reported"),
            "{}: a recording holds a prompt and a request at least: {kinds:?}",
            release.display()
        );
    }
}

/// The three side requests that release 2.1.354 adds use no tool of a server: the cost that the
/// harness states for each is that of its tokens alone, at the vendor's list price of its model. A
/// use would show, as the fee of the recorded search of the web does. So each is written with its
/// uses reported as none, and the search with uses that are not reported.
#[test]
fn the_side_requests_that_2_1_354_adds_cost_their_tokens_alone() {
    /// The fee of one search of the web, in micro-dollars.
    const SEARCH: i64 = 10_000;
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (name, bytes) in bodies(&root().join("release-2.1.354")) {
        let body: Value =
            serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
        let written = observed(&bytes);
        for record in body["resourceLogs"][0]["scopeLogs"][0]["logRecords"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let value = |key: &str| -> Option<&Value> {
                record["attributes"]
                    .as_array()?
                    .iter()
                    .find(|pair| pair["key"] == key)?["value"]
                    .as_object()?
                    .values()
                    .next()
            };
            let text = |key: &str| value(key).and_then(Value::as_str).unwrap_or_default();
            let count = |key: &str| -> i64 {
                value(key)
                    .and_then(|count| count.as_i64().or_else(|| count.as_str()?.parse().ok()))
                    .unwrap_or_else(|| panic!("{name}: no {key}"))
            };
            // The answer to a request names its source as well.
            if text("event.name") != "api_request" {
                continue;
            }
            let source = text("query_source");
            let fee = match source {
                "quota_check" | "agent_namer" | "agent_classifier" => 0,
                "web_search_tool" => SEARCH,
                _ => continue,
            };
            // The price of a token of the input, of the output and read from the cache, in
            // hundredths of a micro-dollar.
            let (input, output, cache_read) = match text("model") {
                "claude-haiku-5-5" => (10, 50, 1),
                "claude-haiku-4-5-20251001" => (100, 500, 10),
                other => panic!("{name}: no price of {other}"),
            };
            assert_eq!(count("cache_creation_tokens"), 0, "{name}: {source}");
            let tokens = count("input_tokens") * input
                + count("output_tokens") * output
                + count("cache_read_tokens") * cache_read;
            assert_eq!(
                count("cost_usd_micros"),
                (tokens + 50) / 100 + fee,
                "{name}: {source}"
            );
            let request = ExternalId::from_reported(text("request_id"))
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let unreported: Vec<bool> = written
                .events
                .iter()
                .filter_map(|event| match &event.data {
                    Data::ModelRequestCompleted(completed)
                        if completed.harness_id.as_ref() == Some(&request) =>
                    {
                        Some(completed.billing.uses_unreported())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(unreported, [fee > 0], "{name}: {source}");
            *seen.entry(source.to_owned()).or_default() += 1;
        }
        assert!(
            !written
                .skipped
                .contains(&hive_claude::telemetry::UNKNOWN_SOURCE),
            "{name}: a word of query_source that the table does not name"
        );
    }
    assert_eq!(
        seen,
        BTreeMap::from([
            ("agent_classifier".to_owned(), 1),
            ("agent_namer".to_owned(), 1),
            ("quota_check".to_owned(), 3),
            ("web_search_tool".to_owned(), 1),
        ]),
        "the recorded requests"
    );
}

/// The rules of the scrub of telemetry are the rules that scrubbed the recording: the rules of its
/// `scrubbed.json` under `resourceLogs`, each with its class, in every run of every release.
#[test]
fn the_rules_of_telemetry_are_the_rules_that_scrubbed_the_recording() {
    let ours: BTreeSet<(String, &str)> = telemetry_scrub::rules()
        .into_iter()
        .map(|(path, class)| (path, class.spelling()))
        .collect();
    assert_eq!(
        ours.len(),
        telemetry_scrub::rules().len(),
        "each path is named once"
    );
    let mut runs = 0;
    for release in releases() {
        for entry in fs::read_dir(&release).unwrap_or_else(|error| panic!("{error}")) {
            let scrubbed = entry
                .unwrap_or_else(|error| panic!("{error}"))
                .path()
                .join("scrubbed.json");
            let Ok(text) = fs::read_to_string(&scrubbed) else {
                continue;
            };
            let scrubbed: Value = serde_json::from_str(&text)
                .unwrap_or_else(|error| panic!("{}: {error}", release.display()));
            let theirs: BTreeSet<(String, &str)> = scrubbed["rules"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|rule| Some((rule[0].as_str()?, rule[1].as_str()?)))
                .filter(|(path, _)| path.starts_with("resourceLogs"))
                .map(|(path, class)| (path.to_owned(), class))
                .collect();
            assert_eq!(ours, theirs, "{}", release.display());
            runs += 1;
        }
    }
    assert!(runs > 0, "a recorded run holds its scrubbed.json");
}

/// A body of a fixture is kept in the form of the stage, which gives back the request that the
/// exporter posted, and that request stages again into the fixture; the stage refuses a body that
/// is no request of logs and an attribute list in which two keys stage alike.
#[test]
fn a_staged_body_unstages_into_the_request_that_the_exporter_posted_and_back() {
    let mut lines = 0;
    for release in releases() {
        for (name, bytes) in bodies(&release) {
            let posted = String::from_utf8(bytes).unwrap_or_else(|error| panic!("{error}"));
            let posted_body: Value =
                serde_json::from_str(&posted).unwrap_or_else(|error| panic!("{name}: {error}"));
            let time =
                &posted_body["resourceLogs"][0]["scopeLogs"][0]["logRecords"][0]["timeUnixNano"];
            assert!(time.is_string(), "{name}: OTLP writes a time as text");
            let staged =
                telemetry_scrub::stage(&posted).unwrap_or_else(|error| panic!("{name}: {error}"));
            let (run, line) = name.split_once('/').unwrap_or_else(|| panic!("{name}"));
            let line: usize = line.parse().unwrap_or_else(|error| panic!("{error}"));
            let fixture = fs::read_to_string(release.join(run).join("telemetry.jsonl"))
                .unwrap_or_else(|error| panic!("{error}"));
            let fixture: Value =
                serde_json::from_str(fixture.lines().nth(line - 1).unwrap_or_default())
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
            let staged: Value =
                serde_json::from_str(&staged).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(staged, fixture, "{name}");
            lines += 1;
        }
    }
    assert!(lines > 0, "a recorded body is staged");
    let invented = String::from_utf8(invented()).unwrap_or_else(|error| panic!("{error}"));
    let staged = telemetry_scrub::stage(&invented).unwrap_or_else(|error| panic!("{error}"));
    assert!(
        staged.contains(r#""session_id":{"stringValue""#),
        "{staged}"
    );
    let back: Value = serde_json::from_str(
        &telemetry_scrub::unstage(&staged).unwrap_or_else(|error| panic!("{error}")),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let invented: Value = serde_json::from_str(&invented).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(back, invented);
    assert!(telemetry_scrub::stage(r#"{"resourceSpans":[]}"#).is_err());
    // `service.version`, which a rule names, stages as `service_version`, and so does an attribute
    // of that name, which no rule names and which keeps its name as its key.
    let twice = r#"{"resourceLogs":[{"resource":{"attributes":[{"key":"service.version","value":{"stringValue":"x"}},{"key":"service_version","value":{"stringValue":"y"}}]}}]}"#;
    assert!(telemetry_scrub::stage(twice).is_err());
}

/// The scrub of telemetry keeps no name that a person chose: the name of the service and the
/// names and values of attributes of their own, as `OTEL_SERVICE_NAME` and
/// `OTEL_RESOURCE_ATTRIBUTES` set them, on the resource and on a record. The words of the harness
/// stay, and the scrubbed body still reads (decision D21 of block B13).
#[test]
fn the_scrub_of_telemetry_keeps_no_name_of_an_attribute_or_a_service_that_a_person_chose() {
    use hive_testkit::scrub::{Report, Rules, Scrubber};

    let body = r#"{"resourceLogs":[{"resource":{"attributes":[
        {"key":"service.name","value":{"stringValue":"northwind-payments-team"}},
        {"key":"service.version","value":{"stringValue":"2.1.347"}},
        {"key":"northwind.cost_center","value":{"stringValue":"cc-4471"}},
        {"key":"department","value":{"stringValue":"payments"}}]},
      "scopeLogs":[{"scope":{"name":"com.anthropic.claude_code.events","version":"2.1.347"},
        "logRecords":[{"timeUnixNano":"1894003200380000000","attributes":[
          {"key":"event.name","value":{"stringValue":"user_prompt"}},
          {"key":"session.id","value":{"stringValue":"0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60"}},
          {"key":"prompt.id","value":{"stringValue":"5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36"}},
          {"key":"northwind.jira_project","value":{"stringValue":"PAY"}}]}]}]}]}"#
        .replace('\n', "");
    let staged = telemetry_scrub::stage(&body).unwrap_or_else(|error| panic!("{error}"));
    let mut scrubber = Scrubber::new(Rules(telemetry_scrub::rules()), Vec::new());
    let mut report = Report::default();
    let scrubbed = scrubber
        .line(&staged, &mut report)
        .unwrap_or_else(|error| panic!("{error:?}"));
    let back = telemetry_scrub::unstage(&scrubbed).unwrap_or_else(|error| panic!("{error}"));
    for chosen in [
        "northwind",
        "cost_center",
        "cc-4471",
        "department",
        "payments",
        "jira_project",
        "PAY",
    ] {
        assert!(!back.contains(chosen), "{chosen} is kept: {back}");
    }
    for word in [
        "service.name",
        "service.version",
        "2.1.347",
        "event.name",
        "user_prompt",
    ] {
        assert!(
            back.contains(word),
            "{word} is a word of the harness: {back}"
        );
    }
    let observed = observed(back.as_bytes());
    assert_eq!(
        observed
            .events
            .iter()
            .map(|event| event.data.name())
            .collect::<Vec<_>>(),
        ["turn.started"],
        "{observed:?}"
    );
}

/// The keys of a record and of its resource that the reading takes (the module doc of
/// `hive_claude::telemetry::record`). Every other key is planted with text in the test below.
const READ: &[&str] = &[
    "event.name",
    "event.timestamp",
    "session.id",
    "agent_id",
    "prompt.id",
    "request_id",
    "effort",
    "duration_ms",
    "ttft_ms",
    "cost_usd_micros",
    "cost_usd",
    "tool_use_id",
    "tool_name",
    "decision",
    "success",
    "tool_result_size_bytes",
    "query_source",
    "model",
    "input_tokens",
    "output_tokens",
    "cache_read_tokens",
    "cache_creation_tokens",
    "cache_creation_5m_tokens",
    "cache_creation_1h_tokens",
    "speed",
    "service.version",
];

/// Keys that name the person, the account, the organisation or the machine, or hold text, which
/// a body may carry beside those that a recording shows.
const NAMING: &[&str] = &[
    "user.id",
    "user.email",
    "user.account_uuid",
    "user.account_id",
    "organization.id",
    "host.name",
    "host.arch",
    "os.type",
    "terminal.type",
    "anthropic.plan",
    "workspace.host_paths",
    "prompt",
    "error",
    "tool_parameters",
    "tool_input",
];

/// A text of the test planted under a key: invented, and found nowhere but where it was put.
fn planted(key: &str) -> String {
    format!("planted text of {key} by a person at example.invalid")
}

/// A body of every event that the adapter reads, invented in the forms of the page "Monitoring" of
/// the harness's docs.
fn invented() -> Vec<u8> {
    let text = |key: &str, value: &str| json!({"key": key, "value": {"stringValue": value}});
    let record = |name: &str, more: Vec<Value>| {
        let mut attributes = vec![
            text("event.name", name),
            text("event.timestamp", "2030-01-01T00:00:01.250Z"),
            text("session.id", "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60"),
            text("prompt.id", "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36"),
        ];
        attributes.extend(more);
        json!({"timeUnixNano": "1893456001250000000", "attributes": attributes})
    };
    let body = json!({"resourceLogs": [{
        "resource": {"attributes": [text("service.name", "claude-code"), text("service.version", "2.1.400")]},
        "scopeLogs": [{"logRecords": [
            record("user_prompt", vec![json!({"key": "prompt_length", "value": {"intValue": "30"}})]),
            record("api_request", vec![
                text("request_id", "req_011CVqd2X8hTzPfkJ3m"),
                text("model", "a-model"),
                text("effort", "high"),
                json!({"key": "duration_ms", "value": {"intValue": "5200"}}),
                json!({"key": "cost_usd_micros", "value": {"intValue": "12346"}}),
            ]),
            record("api_refusal", vec![text("request_id", "req_011CVqd2X8hTzPfkJ3n")]),
            record("tool_decision", vec![
                text("tool_use_id", "toolu_01HXa7pQ3vR9"),
                text("tool_name", "Bash"),
                text("decision", "accept"),
                text("source", "config"),
            ]),
            record("tool_result", vec![
                text("tool_use_id", "toolu_01HXa7pQ3vR9"),
                text("tool_name", "Bash"),
                json!({"key": "success", "value": {"boolValue": true}}),
                json!({"key": "duration_ms", "value": {"intValue": "41"}}),
            ]),
            record("api_error", vec![text("request_id", "req_011CVqd2X8hTzPfkJ3o")]),
        ]}],
    }]});
    serde_json::to_vec(&body).unwrap_or_else(|error| panic!("{error}"))
}

/// Plants text under every key of a list of attributes that the reading does not take, and under
/// every key of [`NAMING`], and gives the texts planted.
fn plant(list: &mut Vec<Value>, texts: &mut Vec<String>) {
    for pair in list.iter_mut() {
        let key = pair["key"].as_str().unwrap_or_default().to_owned();
        if !READ.contains(&key.as_str()) {
            let text = planted(&key);
            pair["value"] = json!({"stringValue": text});
            texts.push(text);
        }
    }
    for key in NAMING {
        list.retain(|pair| pair["key"] != *key);
        let text = planted(key);
        list.push(json!({"key": key, "value": {"stringValue": text}}));
        texts.push(text);
    }
}

/// A body with text planted in every record and resource, and the texts planted.
fn planted_body(bytes: &[u8]) -> (Vec<u8>, Vec<String>) {
    let mut body: Value =
        serde_json::from_slice(bytes).unwrap_or_else(|error| panic!("a body is JSON: {error}"));
    let mut texts = Vec::new();
    for resource in body["resourceLogs"].as_array_mut().into_iter().flatten() {
        if let Some(list) = resource["resource"]["attributes"].as_array_mut() {
            plant(list, &mut texts);
        }
        for scope in resource["scopeLogs"].as_array_mut().into_iter().flatten() {
            for record in scope["logRecords"].as_array_mut().into_iter().flatten() {
                record["body"] = json!({"stringValue": planted("body")});
                texts.push(planted("body"));
                if let Some(list) = record["attributes"].as_array_mut() {
                    plant(list, &mut texts);
                }
            }
        }
    }
    let bytes = serde_json::to_vec(&body).unwrap_or_else(|error| panic!("{error}"));
    (bytes, texts)
}

/// No text of a prompt, an answer, a tool or a person reaches an event: with text planted under
/// every key of every record and resource that the reading does not take, of the invented body
/// and of every recorded one, the adapter gives the events and the skips that it gives without
/// it, and no planted text stands in any of them.
#[test]
fn a_record_gives_no_text_of_a_prompt_an_answer_or_a_person() {
    let mut all = vec![("invented".to_owned(), invented())];
    for release in releases() {
        all.extend(bodies(&release));
    }
    for (name, bytes) in all {
        let plain = observed(&bytes);
        let (planted, texts) = planted_body(&bytes);
        let read = observed(&planted);
        assert!(!texts.is_empty(), "{name}: text was planted");
        assert_eq!(
            read, plain,
            "{name}: planted text changed what the adapter read"
        );
        let written = format!(
            "{}{:?}",
            serde_json::to_string(&read.events).unwrap_or_else(|error| panic!("{error}")),
            read.skipped
        );
        for text in &texts {
            assert!(
                !written.contains(text.as_str()),
                "{name}: {text} reached an event"
            );
        }
        if name == "invented" {
            assert_eq!(read.events.len(), 6, "{name}: {:?}", read.events);
        }
    }
}

/// One session seen through the three sources of Claude Code, invented in the forms that the
/// recordings show: one prompt, one request that calls one tool, the decision on the call and its
/// end. The hooks as the input of each point, the transcript as the lines of release 2.1.332, and
/// telemetry as one body of the exporter.
mod one_session {
    use serde_json::{Value, json};

    pub const SESSION: &str = "7c41d2e8-90ab-4f3c-8d1e-2b5a6c7d8e9f";
    pub const PROMPT: &str = "3e9a1b2c-4d5e-4f60-8a7b-9c0d1e2f3a4b";
    pub const REQUEST: &str = "req_011CWa9Lm2Np4Qr6St8Uv";
    pub const CALL: &str = "toolu_01Kd7Fh2Jm9Pq4Rs";
    pub const TOOL: &str = "Read";
    pub const FOLDER: &str = "/work/orchard";
    pub const VERSION: &str = "2.1.332";

    /// The inputs of the hooks of the session, each with the fields that the recordings show.
    pub fn hooks() -> Vec<Value> {
        let point = |name: &str, more: Value| {
            let mut input = json!({
                "session_id": SESSION,
                "transcript_path": "~/.claude/projects/-work-orchard/7c41d2e8.jsonl",
                "cwd": FOLDER,
                "hook_event_name": name,
            });
            if let (Some(input), Some(more)) = (input.as_object_mut(), more.as_object()) {
                input.extend(more.clone());
            }
            input
        };
        vec![
            point(
                "SessionStart",
                json!({"source": "startup", "model": "a-model"}),
            ),
            point(
                "UserPromptSubmit",
                json!({"prompt_id": PROMPT, "permission_mode": "default", "prompt": "Read the notes."}),
            ),
            point(
                "PreToolUse",
                json!({"prompt_id": PROMPT, "permission_mode": "default", "tool_name": TOOL,
                       "tool_use_id": CALL, "tool_input": {"file_path": "/work/orchard/notes.md"}}),
            ),
            point(
                "PostToolUse",
                json!({"prompt_id": PROMPT, "permission_mode": "default", "tool_name": TOOL,
                       "tool_use_id": CALL, "tool_input": {"file_path": "/work/orchard/notes.md"},
                       "tool_response": {"type": "text"}, "duration_ms": 41}),
            ),
            point(
                "Stop",
                json!({"prompt_id": PROMPT, "stop_hook_active": false}),
            ),
            point(
                "SessionEnd",
                json!({"prompt_id": PROMPT, "reason": "prompt_input_exit"}),
            ),
        ]
    }

    /// The transcript of the session, as the lines of release 2.1.332.
    pub fn transcript() -> Vec<u8> {
        let lines = [
            json!({"parentUuid": null, "isSidechain": false, "promptId": PROMPT, "type": "user",
                   "message": {"role": "user", "content": "Read the notes."},
                   "uuid": "b1a2c3d4-0001-4000-8000-000000000001", "timestamp": "2030-01-01T00:00:00.500Z",
                   "permissionMode": "default", "origin": {"kind": "human"},
                   "turnPromptId": PROMPT, "turnPosition": {"promptIndex": 1, "turnIndex": 1},
                   "sessionId": SESSION, "cwd": FOLDER, "version": VERSION}),
            json!({"parentUuid": "b1a2c3d4-0001-4000-8000-000000000001", "isSidechain": false,
                   "message": {"model": "a-model", "id": "msg_01", "type": "message", "role": "assistant",
                               "content": [{"type": "tool_use", "id": CALL, "name": TOOL,
                                            "input": {"file_path": "/work/orchard/notes.md"}}],
                               "stop_reason": "tool_use",
                               "usage": {"input_tokens": 2, "cache_creation_input_tokens": 300,
                                         "cache_read_input_tokens": 4000, "output_tokens": 50,
                                         "service_tier": "standard",
                                         "cache_creation": {"ephemeral_1h_input_tokens": 0,
                                                            "ephemeral_5m_input_tokens": 300},
                                         "speed": "standard"}},
                   "requestId": REQUEST, "type": "assistant", "effort": "medium",
                   "uuid": "b1a2c3d4-0001-4000-8000-000000000002", "timestamp": "2030-01-01T00:00:02.000Z",
                   "sessionId": SESSION, "cwd": FOLDER, "version": VERSION}),
            json!({"parentUuid": "b1a2c3d4-0001-4000-8000-000000000002", "isSidechain": false,
                   "promptId": PROMPT, "type": "user",
                   "message": {"role": "user", "content": [{"tool_use_id": CALL, "type": "tool_result",
                                                             "content": "what the notes hold"}]},
                   "uuid": "b1a2c3d4-0001-4000-8000-000000000003", "timestamp": "2030-01-01T00:00:02.100Z",
                   "toolUseResult": {"type": "text"},
                   "permissionDecision": {"decision": "accept", "source": "config"},
                   "sessionId": SESSION, "cwd": FOLDER, "version": VERSION}),
        ];
        lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>()
            .into_bytes()
    }

    /// The body of telemetry of the session.
    pub fn telemetry() -> Vec<u8> {
        let text = |key: &str, value: &str| json!({"key": key, "value": {"stringValue": value}});
        let integer =
            |key: &str, value: u64| json!({"key": key, "value": {"intValue": value.to_string()}});
        let record = |name: &str, at: &str, more: Vec<Value>| {
            let mut attributes = vec![
                text("event.name", name),
                text("event.timestamp", at),
                text("session.id", SESSION),
                text("prompt.id", PROMPT),
            ];
            attributes.extend(more);
            json!({"attributes": attributes})
        };
        let body = json!({"resourceLogs": [{
            "resource": {"attributes": [text("service.name", "claude-code"), text("service.version", VERSION)]},
            "scopeLogs": [{"logRecords": [
                record("user_prompt", "2030-01-01T00:00:00.500Z", vec![integer("prompt_length", 15)]),
                record("api_request", "2030-01-01T00:00:02.000Z", vec![
                    text("request_id", REQUEST), text("model", "a-model"), text("effort", "medium"),
                    integer("duration_ms", 1400), integer("ttft_ms", 600), integer("cost_usd_micros", 2_345),
                    text("speed", "normal"),
                ]),
                record("tool_decision", "2030-01-01T00:00:02.010Z", vec![
                    text("tool_use_id", CALL), text("tool_name", TOOL), text("decision", "accept"),
                    text("source", "config"),
                ]),
                record("tool_result", "2030-01-01T00:00:02.100Z", vec![
                    text("tool_use_id", CALL), text("tool_name", TOOL),
                    json!({"key": "success", "value": {"boolValue": true}}), integer("duration_ms", 41),
                ]),
            ]}],
        }]});
        serde_json::to_vec(&body).unwrap_or_else(|error| panic!("{error}"))
    }
}

/// What one source of the session gave: its events, each with the source.
fn of_source(source: &Source, inputs: &[Vec<u8>]) -> Vec<hive_core::event::Event> {
    let start = Timestamp::from_unix_millis(1_893_456_000_000)
        .unwrap_or_else(|error| panic!("a time: {error:?}"));
    let clock = SimulatedClock::new(start);
    // Each source draws a sequence of its own, as the processes that read them do: with one seed,
    // the first id that the hooks draw would be the first id that the transcript draws.
    let entropy = SeededEntropy::new(match source {
        Source::Hook => 7,
        Source::TranscriptImport => 8,
        _ => 9,
    });
    let cx = Cx::new(
        NodeId::new(start, [7; RANDOM_BYTES]),
        &clock,
        &entropy,
        &Nothing,
    );
    let adapter = ClaudeCode::observing();
    let mut events = Vec::new();
    for input in inputs {
        let observed = adapter
            .observe(Input::new(source, input), &cx)
            .unwrap_or_else(|error| panic!("{source:?}: {error:?}"));
        events.extend(observed.events);
    }
    events
}

/// The id that every source derives for an occurrence of a kind, from the session and the
/// harness's own id of it (`hive_core::event::EventKey`), as the hooks, the transcript and
/// telemetry each write it.
fn derived(kind: &str, harness_id: &str) -> hive_core::event::EventId {
    use hive_core::event::{EventId, EventKey, KindName};
    let declared = hive_claude::adapter::declaration();
    let start = Timestamp::from_unix_millis(1_893_456_000_000)
        .unwrap_or_else(|error| panic!("a time: {error:?}"));
    let session = Tree::by_hand(
        &declared.harness,
        declared.session_ids,
        NodeId::new(start, [7; RANDOM_BYTES]),
        &ExternalId::from_reported(one_session::SESSION).unwrap_or_else(|e| panic!("{e:?}")),
    )
    .session;
    EventId::derived(&EventKey {
        session,
        kind: KindName::try_from(kind.to_owned()).unwrap_or_else(|e| panic!("{kind}: {e:?}")),
        harness_id: ExternalId::from_reported(harness_id).unwrap_or_else(|e| panic!("{e:?}")),
    })
}

/// A fact that arrives three ways is one event: for one session seen through its hooks, its
/// transcript and its telemetry, the harness's ids of the call (`tool_use_id`), of the prompt
/// (`prompt.id`, `promptId`, `prompt_id`) and of the request (`request_id`, `requestId`) derive one
/// id of each occurrence in every source that writes it; two sources that write one occurrence
/// write it alike; the reports on one occurrence differ by their source alone; and the request is
/// written once, so that no request is counted twice.
#[test]
fn a_call_and_a_request_get_the_ids_that_the_hooks_and_telemetry_give_them() {
    use one_session::{CALL, PROMPT, REQUEST, SESSION};

    let hooks: Vec<Vec<u8>> = one_session::hooks()
        .iter()
        .map(|input| serde_json::to_vec(input).unwrap_or_else(|error| panic!("{error}")))
        .collect();
    let sources = [
        (Source::Hook, of_source(&Source::Hook, &hooks)),
        (
            Source::TranscriptImport,
            of_source(&Source::TranscriptImport, &[one_session::transcript()]),
        ),
        (
            Source::Telemetry,
            of_source(&Source::Telemetry, &[one_session::telemetry()]),
        ),
    ];
    let all: Vec<&hive_core::event::Event> =
        sources.iter().flat_map(|(_, events)| events).collect();
    let of = |source: &Source, kind: &str| -> Vec<EventId> {
        sources
            .iter()
            .filter(|(from, _)| from == source)
            .flat_map(|(_, events)| events)
            .filter(|event| event.data.name() == kind)
            .map(|event| event.id)
            .collect()
    };

    // The keys: each source derives the id of the occurrence from the harness's own id of it.
    let decided = derived("permission.decided", CALL);
    let started = derived("turn.started", PROMPT);
    let completed = derived("model_request.completed", REQUEST);
    for source in [Source::TranscriptImport, Source::Telemetry] {
        assert_eq!(of(&source, "permission.decided"), [decided], "{source:?}");
        assert_eq!(of(&source, "turn.started"), [started], "{source:?}");
    }
    assert_eq!(
        of(&Source::Telemetry, "tool.finished"),
        [derived("tool.finished", CALL)]
    );
    assert_eq!(
        of(&Source::TranscriptImport, "model_request.completed"),
        [completed]
    );
    assert_eq!(
        of(&Source::Hook, "session.started"),
        of(&Source::TranscriptImport, "session.started"),
        "the hook and the transcript start the session under one id"
    );
    assert_eq!(
        of(&Source::Hook, "session.started"),
        [derived("session.started", SESSION)]
    );
    // What the hooks write of the call and the prompt, they write under the same ids.
    for (kind, id) in [
        ("permission.decided", decided),
        ("turn.started", started),
        ("tool.finished", derived("tool.finished", CALL)),
        ("tool.called", derived("tool.called", CALL)),
    ] {
        for hooked in of(&Source::Hook, kind) {
            assert_eq!(hooked, id, "the hooks' {kind}");
        }
    }

    // Two sources that write one occurrence write it alike, in one place of the tree.
    written_alike(&all);

    // No request is counted twice: one request, written by the transcript alone, and every report
    // on it names it, each source's report under an id of its own.
    let requests: BTreeSet<EventId> = all
        .iter()
        .filter(|event| event.data.name() == "model_request.completed")
        .map(|event| event.id)
        .collect();
    assert_eq!(requests, BTreeSet::from([completed]));
    let mut reporters = BTreeSet::new();
    for (source, kind, about) in reports(&all) {
        if kind == "model_request.reported" {
            assert_eq!(about, completed, "{source} reports on the request");
            reporters.insert(source);
        }
    }
    assert_eq!(
        reporters,
        BTreeSet::from(["telemetry", "transcript_import"]),
        "the transcript and telemetry each report on the one request"
    );
}

/// Two sources that write one occurrence write it alike: the same data, in the same place of the
/// tree.
fn written_alike(all: &[&hive_core::event::Event]) {
    use hive_core::event::Keying;
    for one in all
        .iter()
        .filter(|event| event.data.keying() == Keying::Occurrence)
    {
        for other in all.iter().filter(|other| other.id == one.id) {
            assert_eq!(
                (&one.data, one.run, one.agent, one.session, one.turn),
                (
                    &other.data,
                    other.run,
                    other.agent,
                    other.session,
                    other.turn
                ),
                "{} of {:?} and of {:?}",
                one.data.name(),
                one.source,
                other.source
            );
        }
    }
}

/// Each report, as its source, its kind and the id of the event that it is on, once its id is
/// held to be the one that its event, its kind and its source derive: two reports on one event
/// differ by their source alone.
fn reports<'a>(all: &[&'a hive_core::event::Event]) -> Vec<(&'a str, &'static str, EventId)> {
    use hive_core::event::{Data, Keying, KindName, ReportKey};
    let mut found = Vec::new();
    for event in all
        .iter()
        .filter(|event| event.data.keying() == Keying::Report)
    {
        let about = match &event.data {
            Data::ModelRequestReported(reported) => reported.about,
            Data::ToolReported(reported) => reported.about,
            Data::TurnReported(reported) => reported.about,
            Data::PermissionReported(reported) => reported.about,
            Data::SessionReported(reported) => reported.about,
            other => panic!("a report of a kind that the test does not know: {other:?}"),
        };
        let kind = KindName::try_from(event.data.name().to_owned())
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(
            event.id,
            EventId::reported(&ReportKey {
                about,
                kind,
                source: event.source.clone(),
            }),
            "a report differs from another on its event by its source alone"
        );
        found.push((event.source.as_str(), event.data.name(), about));
    }
    found
}

/// The recorded transcripts of a release, as `tests/transcripts.rs` reads them: a folder of each
/// run, as the folders of the recorded telemetry, each with its `transcript.jsonl`.
const RECORDED_TRANSCRIPTS: &str = "fixtures/transcripts";

/// A recorded run by its release and its name, with what each of the three sources gave of it.
type RecordedRun = (String, [(Source, Vec<hive_core::event::Event>); 3]);

/// What the recorded runs give, by the three sources: for every run of a release whose telemetry
/// and transcript are both recorded, the transcript, the bodies of telemetry and the hooks where
/// the run recorded them (`fixtures/hooks/release-<version>/<run>/hooks.jsonl`, each line the input
/// of a hook under `input`).
fn recorded_runs() -> Vec<RecordedRun> {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for release in releases() {
        let version = release
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut runs: Vec<PathBuf> = fs::read_dir(&release)
            .unwrap_or_else(|error| panic!("{}: {error}", release.display()))
            .map(|entry| entry.unwrap_or_else(|error| panic!("{error}")).path())
            .filter(|path| path.join("telemetry.jsonl").is_file())
            .collect();
        runs.sort();
        for run in runs {
            let name = run
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let transcript = crate_root
                .join(RECORDED_TRANSCRIPTS)
                .join(&version)
                .join(&name)
                .join("transcript.jsonl");
            let Ok(transcript) = fs::read(&transcript) else {
                continue;
            };
            let read_lines = |path: PathBuf| -> Vec<String> {
                fs::read_to_string(path)
                    .map(|text| text.lines().map(str::to_owned).collect())
                    .unwrap_or_default()
            };
            let telemetry: Vec<Vec<u8>> = read_lines(run.join("telemetry.jsonl"))
                .iter()
                .map(|line| {
                    telemetry_scrub::unstage(line)
                        .unwrap_or_else(|error| panic!("{name}: {error}"))
                        .into_bytes()
                })
                .collect();
            let hooks: Vec<Vec<u8>> = read_lines(
                crate_root
                    .join("fixtures")
                    .join("hooks")
                    .join(&version)
                    .join(&name)
                    .join("hooks.jsonl"),
            )
            .iter()
            .map(|line| {
                let line: Value =
                    serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}"));
                serde_json::to_vec(&line["input"]).unwrap_or_else(|error| panic!("{error}"))
            })
            .collect();
            found.push((
                format!("{version}/{name}"),
                [
                    (Source::Hook, of_source(&Source::Hook, &hooks)),
                    (
                        Source::TranscriptImport,
                        of_source(&Source::TranscriptImport, &[transcript]),
                    ),
                    (Source::Telemetry, of_source(&Source::Telemetry, &telemetry)),
                ],
            ));
        }
    }
    found
}

/// The recorded session holds what the invented one holds: in every recorded run, two sources
/// that write one occurrence write it alike, and two reports on one event differ by their source
/// alone; and over the runs of the recording, the transcript and telemetry meet on the id of a
/// decision, of a turn and of a request at least once each, so that their keys are the same keys
/// on what the harness really wrote; and no request is written by both. A request that the
/// transcript holds no line of (`hive_claude::telemetry::record::SIDE`) is written by telemetry.
#[test]
fn the_recorded_runs_get_the_same_ids_from_the_transcript_and_telemetry() {
    let runs = recorded_runs();
    assert!(
        !runs.is_empty(),
        "a recorded run holds its telemetry and its transcript"
    );
    let mut met: BTreeSet<&str> = BTreeSet::new();
    for (name, sources) in &runs {
        let all: Vec<&hive_core::event::Event> =
            sources.iter().flat_map(|(_, events)| events).collect();
        written_alike(&all);
        let of = |source: &Source, kind: &str| -> BTreeSet<EventId> {
            sources
                .iter()
                .filter(|(from, _)| from == source)
                .flat_map(|(_, events)| events)
                .filter(|event| event.data.name() == kind)
                .map(|event| event.id)
                .collect()
        };
        for kind in ["permission.decided", "turn.started"] {
            if of(&Source::TranscriptImport, kind)
                .intersection(&of(&Source::Telemetry, kind))
                .next()
                .is_some()
            {
                met.insert(kind);
            }
        }
        let completed = of(&Source::TranscriptImport, "model_request.completed");
        assert!(
            completed
                .intersection(&of(&Source::Telemetry, "model_request.completed"))
                .next()
                .is_none(),
            "{name}: a request is written by one source, the transcript or telemetry"
        );
        if reports(&all).iter().any(|(source, kind, about)| {
            *source == "telemetry" && *kind == "model_request.reported" && completed.contains(about)
        }) {
            met.insert("model_request.completed");
        }
    }
    assert_eq!(
        met,
        BTreeSet::from([
            "model_request.completed",
            "permission.decided",
            "turn.started"
        ]),
        "the transcript and telemetry meet on the id of a request, a decision and a turn"
    );
}

/// A request of the main thread whose word of `query_source` a release writes with more after
/// `repl_main_thread`, as for a style of the output, stays the transcript's: telemetry writes no
/// copy of it, which the store would hold before the transcript's and which would carry
/// telemetry's billing and no turn (decision D19 of block B13). The recorded runs are read with
/// that word in place of `repl_main_thread`.
#[test]
fn a_main_thread_word_with_more_after_it_stays_the_transcripts_in_the_recorded_runs() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let plain = r#"{"key":"query_source","value":{"stringValue":"repl_main_thread"}}"#;
    let styled = r#"{"key":"query_source","value":{"stringValue":"repl_main_thread:outputStyle:Explanatory"}}"#;
    let mut changed = 0;
    for release in releases() {
        let version = release
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        for (name, body) in bodies(&release) {
            let posted = String::from_utf8(body).unwrap_or_else(|error| panic!("{error}"));
            if !posted.contains(plain) {
                continue;
            }
            changed += 1;
            let run = name.split_once('/').map_or(name.as_str(), |(run, _)| run);
            let Ok(transcript) = fs::read(
                crate_root
                    .join(RECORDED_TRANSCRIPTS)
                    .join(&version)
                    .join(run)
                    .join("transcript.jsonl"),
            ) else {
                continue;
            };
            let completed = |source: &Source, input: &[u8]| -> BTreeSet<EventId> {
                of_source(source, &[input.to_vec()])
                    .iter()
                    .filter(|event| event.data.name() == "model_request.completed")
                    .map(|event| event.id)
                    .collect()
            };
            let of_telemetry =
                completed(&Source::Telemetry, posted.replace(plain, styled).as_bytes());
            let of_transcript = completed(&Source::TranscriptImport, &transcript);
            assert!(
                of_telemetry.is_disjoint(&of_transcript),
                "{name}: telemetry writes a request of the main thread"
            );
        }
    }
    assert!(
        changed > 0,
        "a recorded body holds a request of the main thread"
    );
}
