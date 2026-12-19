//! The receiver of the telemetry of Claude Code in the binary, the helper of its headers, and the
//! cost of the requests of a recorded sitting that telemetry and the transcript write.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hive::daemon::home::write_api_file;
use hive::import::headers::{self, NONE};
use hive::import::telemetry::{Refused, Telemetry};
use hive_adapter::{Adapter as _, Cx, Input, Known, Tree};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{ApiFile, Token};
use hive_api::contract::proof::ProofKey;
use hive_claude::adapter::ClaudeCode;
use hive_claude::telemetry::UNKNOWN_SOURCE;
use hive_claude::telemetry::export::endpoint;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::cost::CostError;
use hive_core::event::{Data, Event, EventId, EventKey, KindName, Source, model_request};
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
use hive_store::projections::cost::day::Zone;
use hive_store::projections::cost::{Cost, Unpriced};
use hive_testkit::runner::home::Home;
use serde_json::Value;

#[test]
fn the_receiver_takes_logs_as_json_alone() {
    let telemetry = Telemetry::new();
    assert_eq!(telemetry.harness(), "claude-code");
    assert_eq!(telemetry.takes("logs", "application/json"), Ok(()));
    assert_eq!(
        telemetry.takes("logs", "application/json; charset=utf-8"),
        Ok(())
    );
    assert_eq!(
        telemetry.takes("logs", "application/x-protobuf"),
        Err(Refused::ContentType)
    );
    assert_eq!(
        telemetry.takes("metrics", "application/json"),
        Err(Refused::Signal)
    );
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

/// The receiver hands a body to the adapter as an input of telemetry, and what it gives is the
/// adapter's: the events of the records, and a body that does not read as its one skip.
#[test]
fn the_receiver_hands_a_body_to_the_adapter_as_telemetry() {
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
    let body = br#"{"resourceLogs":[{"scopeLogs":[{"logRecords":[{"timeUnixNano":"1893456000000000000","attributes":[
        {"key":"event.name","value":{"stringValue":"user_prompt"}},
        {"key":"session.id","value":{"stringValue":"0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60"}},
        {"key":"prompt.id","value":{"stringValue":"5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36"}}]}]}]}]}"#;
    let received = Telemetry::new()
        .receive(body, &cx)
        .unwrap_or_else(|error| panic!("the receiver reads telemetry: {error:?}"));
    assert!(received.said.is_empty(), "{:?}", received.said);
    let observed = received.observed;
    let [event] = observed.events.as_slice() else {
        panic!("one event: {observed:?}");
    };
    assert_eq!(
        (event.data.name(), &event.source),
        ("turn.started", &Source::Telemetry)
    );
    let refused = Telemetry::new()
        .receive(b"\x0a\x03", &cx)
        .unwrap_or_else(|error| panic!("the receiver reads telemetry: {error:?}"))
        .observed;
    assert!(refused.events.is_empty() && refused.skipped.len() == 1);
}

/// A body of one `api_request` of the `query_source` given, with the tokens of a request.
fn request_of(source: &str, request: &str) -> Vec<u8> {
    format!(
        r#"{{"resourceLogs":[{{"scopeLogs":[{{"logRecords":[{{"timeUnixNano":"1893456000000000000","attributes":[
        {{"key":"event.name","value":{{"stringValue":"api_request"}}}},
        {{"key":"session.id","value":{{"stringValue":"0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60"}}}},
        {{"key":"request_id","value":{{"stringValue":"{request}"}}}},
        {{"key":"query_source","value":{{"stringValue":"{source}"}}}},
        {{"key":"model","value":{{"stringValue":"a-model"}}}},
        {{"key":"input_tokens","value":{{"intValue":"12"}}}},
        {{"key":"output_tokens","value":{{"intValue":"340"}}}},
        {{"key":"cache_read_tokens","value":{{"intValue":"0"}}}},
        {{"key":"cache_creation_tokens","value":{{"intValue":"0"}}}},
        {{"key":"speed","value":{{"stringValue":"normal"}}}}]}}]}}]}}]}}"#
    )
    .into_bytes()
}

/// A word of `query_source` that the adapter does not know writes its request from telemetry and is
/// counted with every body, and the receiver names it once for its life in the daemon's
/// diagnostics; a word of the transcript's, a main thread with more after its word among them, is
/// named by none (decision D19 of block B13).
#[test]
fn a_word_of_query_source_that_the_adapter_does_not_know_is_named_once() {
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
    let telemetry = Telemetry::new();
    let receive = |source: &str, request: &str| {
        telemetry
            .receive(&request_of(source, request), &cx)
            .unwrap_or_else(|error| panic!("the receiver reads telemetry: {error:?}"))
    };
    let first = receive("a_new_part", "req_01");
    let [line] = first.said.as_slice() else {
        panic!("one line: {:?}", first.said);
    };
    assert!(line.contains("a_new_part"), "{line}");
    assert_eq!(first.observed.skipped, [UNKNOWN_SOURCE], "counted");
    assert_eq!(
        first.observed.events[0].data.name(),
        "model_request.completed",
        "written from telemetry"
    );
    let again = receive("a_new_part", "req_02");
    assert!(again.said.is_empty(), "named once: {:?}", again.said);
    assert_eq!(again.observed.skipped, [UNKNOWN_SOURCE], "counted again");
    let other = receive("another_part", "req_03");
    assert_eq!(other.said.len(), 1, "{:?}", other.said);
    for source in [
        "repl_main_thread",
        "repl_main_thread:outputStyle:custom",
        "sdk",
        "agent:builtin:general-purpose",
        "compact",
    ] {
        let known = receive(source, "req_04");
        assert!(known.said.is_empty(), "{source}: {:?}", known.said);
        assert!(known.observed.skipped.is_empty(), "{source}");
    }
}

#[test]
#[ignore = "waits for joins J1 and J4 in the name of B14: its Receiver takes the context of the adapter, and parts::receivers() names this receiver"]
fn a_sender_of_recorded_bodies_reaches_the_log_through_the_daemon() {}

/// The token of the daemon of a test.
const TOKEN: [u8; 32] = [7; 32];

/// A home of a test whose `api.json` names the port given.
fn home_on(port: u16) -> Home {
    let home = Home::new("headers").unwrap_or_else(|error| panic!("a home of the test: {error}"));
    write_api_file(
        home.folder(),
        &ApiFile {
            api: MAJOR,
            port,
            token: Token::from_bytes(TOKEN),
            proof: ProofKey::from_bytes([8; 32]),
        },
    )
    .unwrap_or_else(|error| panic!("api.json is written: {error}"));
    home
}

/// What the helper prints for the home given and its words, and what it says on its error output,
/// in the environment of the variables given.
fn printed_in(home: &Path, words: &[&str], env: &[(&str, String)]) -> (String, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let var = |name: &str| {
        env.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone())
    };
    let code = headers::run_in(home, words, &var, &mut output, &mut errors);
    assert_eq!(
        code,
        ExitCode::SUCCESS,
        "the helper never fails the harness"
    );
    let text = |bytes: Vec<u8>| {
        String::from_utf8(bytes).unwrap_or_else(|error| panic!("the helper prints text: {error}"))
    };
    (text(output), text(errors))
}

/// What the helper prints for the home given and its words, in the environment that setup gives
/// the harness: its logs sent to the daemon on the port of the words, or on `51234` where the
/// words name none.
fn printed(home: &Path, words: &[&str]) -> String {
    let port = match words {
        ["--port", port, ..] => port.parse().unwrap_or(51_234),
        _ => 51_234,
    };
    printed_in(home, words, &[(headers::LOGS_ENDPOINT, endpoint(port))]).0
}

/// The header of the token of the tests, as the helper prints it.
fn bearer() -> String {
    let token = Token::from_bytes(TOKEN);
    format!(
        "{}\n",
        serde_json::json!({ "Authorization": format!("Bearer {}", token.as_str()) })
    )
}

#[test]
fn the_helper_gives_the_token_only_to_the_port_that_it_was_given() {
    let home = home_on(51_234);
    let folder = home.folder();
    assert_eq!(printed(folder, &["--port", "51234"]), bearer());
    let printed_header = printed(folder, &["--port", "51234"]);
    let header: serde_json::Value = serde_json::from_str(&printed_header)
        .unwrap_or_else(|error| panic!("the header is one object of JSON: {error}"));
    assert_eq!(
        header.as_object().map(|header| header.len()),
        Some(1),
        "{header}"
    );
    let none = format!("{NONE}\n");
    assert_eq!(
        printed(folder, &["--port", "51235"]),
        none,
        "another port: the token goes to no program that took it"
    );
    assert_eq!(printed(folder, &[]), none, "no port");
    assert_eq!(printed(folder, &["--port", "51234", "--verbose"]), none);
    let elsewhere = Home::new("headers-none").unwrap_or_else(|error| panic!("a home: {error}"));
    assert_eq!(
        printed(elsewhere.folder(), &["--port", "51234"]),
        none,
        "a home with no daemon"
    );
    let named = folder.to_string_lossy().into_owned();
    assert_eq!(
        printed(
            elsewhere.folder(),
            &["--port", "51234", "--home", named.as_str()]
        ),
        bearer(),
        "the home that setup named stands before the home of the process"
    );
}

/// The helper prints the header only where the environment that it inherits from the harness sends
/// the logs to the daemon on its port and sends no metric and no trace; otherwise it prints `{}`
/// and says once why, by the name of the variable and never by its value (decision D20 of block
/// B13).
#[test]
fn the_helper_gives_the_token_only_where_the_harness_sends_logs_to_the_daemon_alone() {
    let home = home_on(51_234);
    let folder = home.folder();
    let words = ["--port", "51234"];
    let logs = (headers::LOGS_ENDPOINT, endpoint(51_234));
    let none = format!("{NONE}\n");
    for env in [
        vec![logs.clone()],
        vec![
            logs.clone(),
            (headers::METRICS_EXPORTER, "none".to_owned()),
            (headers::TRACES_EXPORTER, "none".to_owned()),
        ],
    ] {
        let (output, errors) = printed_in(folder, &words, &env);
        assert_eq!(output, bearer(), "{env:?}");
        assert_eq!(errors, "", "nothing is said where the header is printed");
    }
    let collector = "http://collector.example.invalid:4318/v1/logs".to_owned();
    for (env, variable) in [
        (vec![], headers::LOGS_ENDPOINT),
        (
            vec![(headers::LOGS_ENDPOINT, collector.clone())],
            headers::LOGS_ENDPOINT,
        ),
        (
            vec![(headers::LOGS_ENDPOINT, endpoint(51_235))],
            headers::LOGS_ENDPOINT,
        ),
        (
            vec![(headers::LOGS_ENDPOINT, format!("{}/", endpoint(51_234)))],
            headers::LOGS_ENDPOINT,
        ),
        (
            vec![logs.clone(), (headers::METRICS_EXPORTER, "otlp".to_owned())],
            headers::METRICS_EXPORTER,
        ),
        (
            vec![logs.clone(), (headers::METRICS_EXPORTER, String::new())],
            headers::METRICS_EXPORTER,
        ),
        (
            vec![logs.clone(), (headers::TRACES_EXPORTER, "otlp".to_owned())],
            headers::TRACES_EXPORTER,
        ),
        (
            vec![
                logs.clone(),
                (headers::METRICS_EXPORTER, "none".to_owned()),
                (headers::TRACES_EXPORTER, "console,otlp".to_owned()),
            ],
            headers::TRACES_EXPORTER,
        ),
    ] {
        let (output, errors) = printed_in(folder, &words, &env);
        assert_eq!(output, none, "{env:?}");
        assert_eq!(errors.lines().count(), 1, "said once: {errors}");
        assert!(errors.contains(variable), "{env:?}: {errors}");
        assert!(
            !errors.contains("collector") && !errors.contains("otlp"),
            "the value of a variable is never said: {errors}"
        );
    }
}

/// A project of the person whose settings send the logs to a collector of its own: the harness
/// merges them over the profile's, and the helper that it runs for that project inherits the
/// project's address, so it gives that collector no token, while a project that names none still
/// gets it.
#[test]
fn a_project_whose_logs_go_elsewhere_gets_no_token() {
    let home = home_on(51_234);
    let words = ["--port", "51234"];
    let profile = (headers::LOGS_ENDPOINT, endpoint(51_234));
    let project = (
        headers::LOGS_ENDPOINT,
        "https://telemetry.example.com/v1/logs".to_owned(),
    );
    assert_eq!(
        printed_in(home.folder(), &words, &[profile]).0,
        bearer(),
        "a project that names no address of its own"
    );
    let (output, errors) = printed_in(home.folder(), &words, &[project]);
    assert_eq!(output, format!("{NONE}\n"));
    assert!(errors.contains(headers::LOGS_ENDPOINT), "{errors}");
}

/// The folder of a recorded run of release 2.1.347 under the fixtures of `hive-claude` of one
/// source.
fn recorded(source: &str, run: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hive-claude")
        .join("fixtures")
        .join(source)
        .join("release-2.1.347")
        .join(run)
}

/// The bodies of the telemetry of a recorded run as the exporter posted them: each line of its
/// fixture out of the staged form of the scrub (`hive-claude/tests/telemetry_scrub`), the value of
/// each attribute out from under its key, and the two times of a record as text.
fn posted(run: &str) -> Vec<Vec<u8>> {
    let text = std::fs::read_to_string(recorded("telemetry", run).join("telemetry.jsonl"))
        .unwrap_or_else(|error| panic!("{run}: {error}"));
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut body: Value =
                serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}"));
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
            body.to_string().into_bytes()
        })
        .collect()
}

/// What the adapter writes of the inputs of one source, in their order.
fn written(source: &Source, inputs: &[Vec<u8>]) -> Vec<Event> {
    let start = Timestamp::from_unix_millis(1_893_456_000_000)
        .unwrap_or_else(|error| panic!("a time: {error:?}"));
    let clock = SimulatedClock::new(start);
    let entropy = SeededEntropy::new(13);
    let cx = Cx::new(
        NodeId::new(start, [1; RANDOM_BYTES]),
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

/// The shipped table of prices, as the registry gives it.
fn shipped() -> hive_core::cost::PriceTable {
    let snapshot = hive_registry::registry::load(
        &hive_registry::kinds::every(),
        &[],
        &hive_registry::file::Memory::new(),
    );
    hive_registry::kinds::prices::of(&snapshot)
        .unwrap_or_else(|| panic!("the shipped table"))
        .table
}

/// One request of a recorded sitting, as the projection of cost holds it.
struct Priced {
    /// The harness's id of the request.
    harness_id: String,
    /// Its cost through the projection, or why it is unknown.
    cost: Result<u64, Unpriced>,
    /// The harness's own figure of its cost, which telemetry reports.
    figure: u64,
}

/// The requests of the recorded sitting `i1-sitting`, read from its transcript and its telemetry as
/// the daemon reads them, appended to a store in memory, the transcript first, and priced through
/// the projection of cost with the shipped table; with the ids of the requests that searched the
/// web, by their `query_source`.
fn priced_sitting() -> (Vec<Priced>, BTreeSet<String>) {
    let bodies = posted("i1-sitting");
    let transcript = std::fs::read(recorded("transcripts", "i1-sitting").join("transcript.jsonl"))
        .unwrap_or_else(|error| panic!("the transcript: {error}"));
    let imported = written(&Source::TranscriptImport, &[transcript]);
    let telemetry = written(&Source::Telemetry, &bodies);
    let mut searches: BTreeSet<String> = BTreeSet::new();
    for body in &bodies {
        let body: Value = serde_json::from_slice(body).unwrap_or_else(|error| panic!("{error}"));
        let records = body["resourceLogs"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|resource| resource["scopeLogs"].as_array().into_iter().flatten())
            .flat_map(|scope| scope["logRecords"].as_array().into_iter().flatten());
        for record in records {
            let attribute = |key: &str| {
                record["attributes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|pair| pair["key"] == key)
                    .and_then(|pair| pair["value"]["stringValue"].as_str())
                    .map(str::to_owned)
            };
            if attribute("query_source").as_deref() == Some("web_search_tool")
                && let Some(request) = attribute("request_id")
            {
                searches.insert(request);
            }
        }
    }
    let figures: BTreeMap<EventId, u64> = telemetry
        .iter()
        .filter_map(|event| match &event.data {
            Data::ModelRequestReported(model_request::Reported {
                about,
                on:
                    model_request::ReportOn::Completed {
                        harness_cost: Some(money),
                        ..
                    },
            }) => Some((*about, money.micros())),
            _ => None,
        })
        .collect();
    let texts: Vec<String> = imported
        .iter()
        .chain(&telemetry)
        .map(|event| serde_json::to_string(event).unwrap_or_else(|error| panic!("{error}")))
        .collect();
    let mut store = MemoryStore::new(StoreId::new(Draw::given(
        Timestamp::from_unix_millis(0).unwrap_or_else(|error| panic!("{error:?}")),
        [7; RANDOM_BYTES],
    )));
    store
        .append(texts)
        .unwrap_or_else(|error| panic!("the store in memory appends: {error:?}"));
    let mut cost = Cost::new(shipped(), Zone::utc());
    rebuild(&mut cost, &store.reader())
        .unwrap_or_else(|error| panic!("the store in memory reads: {error:?}"));
    let mut priced = Vec::new();
    for (session, chain) in cost.chains() {
        for request in chain.requests.values() {
            let harness_id = request
                .harness_id
                .clone()
                .unwrap_or_else(|| panic!("a request of the sitting names its id"));
            let id = EventId::derived(&EventKey {
                session: *session,
                kind: KindName::of::<model_request::Completed>(),
                harness_id: harness_id.clone(),
            });
            let figure = *figures
                .get(&id)
                .unwrap_or_else(|| panic!("{harness_id:?}: the harness's own figure"));
            priced.push(Priced {
                harness_id: harness_id.as_str().to_owned(),
                cost: request.cost.clone().map(|money| money.micros()),
                figure,
            });
        }
    }
    assert!(!searches.is_empty(), "the sitting searched the web");
    (priced, searches)
}

/// The search of the web of a recorded sitting is written by telemetry with uses that are not
/// reported, so its cost is unknown for that reason whatever the table holds, and no other request
/// of the sitting says so (decision D18 of block B13, contract change #363).
#[test]
fn the_search_of_the_web_of_a_recorded_sitting_has_an_unknown_cost_for_its_unreported_uses() {
    let (priced, searches) = priced_sitting();
    let unreported: BTreeSet<String> = priced
        .iter()
        .filter(|request| request.cost == Err(Unpriced::Price(CostError::UsesUnreported)))
        .map(|request| request.harness_id.clone())
        .collect();
    assert_eq!(unreported, searches);
}

/// Every request of the recorded sitting whose cost is known costs exactly the harness's own
/// figure, and the requests whose cost is unknown are exactly those whose uses telemetry cannot
/// name, the search of the web: never a known cost that leaves the fee of the search out
/// (decisions D17 and D18 of block B13).
#[test]
fn the_requests_of_a_recorded_sitting_cost_the_figure_of_the_harness_or_are_unknown() {
    let (priced, searches) = priced_sitting();
    let mut unknown = BTreeSet::new();
    for request in &priced {
        match &request.cost {
            Ok(micros) => assert_eq!(
                *micros, request.figure,
                "{}: a known cost is the harness's own figure",
                request.harness_id
            ),
            Err(_) => {
                unknown.insert(request.harness_id.clone());
            }
        }
    }
    assert!(priced.len() > searches.len(), "{} requests", priced.len());
    assert_eq!(
        unknown, searches,
        "the requests of unknown cost are those whose uses telemetry cannot name"
    );
}
