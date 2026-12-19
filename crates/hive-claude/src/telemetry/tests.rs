//! The tests of the reading of telemetry: one for each row of the table of the module doc and for
//! each of its rules.

use hive_adapter::{
    Adapter, Cx, Declaration, HarnessVersion, Input, Known, Observed, Seen, Skipped, Tree,
    VersionRange, Warning,
};
use hive_core::clock::{Entropy, NoEntropy, SeededEntropy, SimulatedClock};
use hive_core::cost::{Count, Money};
use hive_core::event::{
    Data, Event, EventId, EventKey, Keying, KindName, ReportKey, Source, model_request, permission,
    tool, turn,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, RANDOM_BYTES, ReportedName, RunId, SessionId, TurnId,
};
use hive_core::placement::DialSetting;
use hive_core::spine::EndCause;
use hive_core::strategy::config;
use hive_core::time::{Duration, Timestamp};
use proptest::prelude::*;
use serde_json::{Value, json};

use super::{
    BAD_VALUE, NO_PROMPT, NO_TOOL, NO_USAGE, NOT_OTLP, UNKNOWN_SOURCE, observe, record as reader,
};
use crate::adapter::{ClaudeCode, declaration};

/// The time of the clock of the tests: 2030-01-01T00:00:00Z.
const START_MS: i64 = 1_893_456_000_000;

/// The time that the records of the tests state, a second and a quarter later.
const STATED: &str = "2030-01-01T00:00:01.250Z";

/// The harness's id of the session of the tests, invented in the form that the harness gives.
const SESSION: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";

/// The harness's id of a prompt of that session, invented.
const PROMPT: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

/// The harness's id of a sub-agent of that session, invented in the recorded form.
const WORKER: &str = "a3e81c0d29f4b6a71";

/// The harness's id of a request, invented in the form of the vendor's ids.
const REQUEST: &str = "req_011CVqd2X8hTzPfkJ3m";

/// The harness's id of a call of a tool, invented in the form of the vendor's ids.
const CALL: &str = "toolu_01HXa7pQ3vR9";

/// The version of the harness that the records of the tests name.
const VERSION: &str = "2.1.400";

fn start() -> Timestamp {
    Timestamp::from_unix_millis(START_MS)
        .unwrap_or_else(|error| panic!("the start of the tests is a time: {error:?}"))
}

fn stated() -> Timestamp {
    STATED
        .parse()
        .unwrap_or_else(|error| panic!("{STATED} is a time: {error:?}"))
}

fn node() -> NodeId {
    NodeId::new(start(), [7; RANDOM_BYTES])
}

fn external(text: &str) -> ExternalId {
    ExternalId::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

/// The tree of the session of the tests, started by hand.
fn by_hand() -> Tree {
    let declared = declaration();
    Tree::by_hand(
        &declared.harness,
        declared.session_ids,
        node(),
        &external(SESSION),
    )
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

/// Hive launched every session, in this tree.
struct Launched(Tree);

impl Known for Launched {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        Some(self.0)
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        true
    }
}

/// A source of randomness that has none.
struct Empty;

impl Entropy for Empty {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        Err(NoEntropy)
    }
}

/// A string attribute.
fn text(key: &str, value: &str) -> Value {
    json!({"key": key, "value": {"stringValue": value}})
}

/// An integer attribute, written as the mapping writes one: a string of digits.
fn integer(key: &str, value: u64) -> Value {
    json!({"key": key, "value": {"intValue": value.to_string()}})
}

/// A boolean attribute.
fn truth(key: &str, value: bool) -> Value {
    json!({"key": key, "value": {"boolValue": value}})
}

/// A record of an event of the session of the tests, in its prompt, with the attributes given.
fn record(name: &str, more: Vec<Value>) -> Value {
    let mut attributes = vec![
        text("event.name", name),
        text("event.timestamp", STATED),
        text("session.id", SESSION),
        text("prompt.id", PROMPT),
    ];
    attributes.extend(more);
    json!({
        "timeUnixNano": "1893456000000000000",
        "body": {"stringValue": format!("claude_code.{name}")},
        "attributes": attributes,
    })
}

/// A body of one resource of the version given, or of none, with the records given.
fn body_of(version: Option<&str>, records: Vec<Value>) -> Vec<u8> {
    let mut resource = vec![text("service.name", "claude-code")];
    if let Some(version) = version {
        resource.push(text("service.version", version));
    }
    let body = json!({
        "resourceLogs": [{
            "resource": {"attributes": resource},
            "scopeLogs": [{
                "scope": {"name": "com.anthropic.claude_code.events", "version": VERSION},
                "logRecords": records,
            }],
        }],
    });
    serde_json::to_vec(&body).unwrap_or_else(|error| panic!("a body is JSON: {error}"))
}

fn body(records: Vec<Value>) -> Vec<u8> {
    body_of(Some(VERSION), records)
}

/// What the adapter makes of a body, with the context given.
fn observed_with(bytes: &[u8], known: &dyn Known, entropy: &dyn Entropy) -> Observed {
    let clock = SimulatedClock::new(start());
    let cx = Cx::new(node(), &clock, entropy, known);
    ClaudeCode::observing()
        .observe(Input::new(&Source::Telemetry, bytes), &cx)
        .unwrap_or_else(|error| panic!("the adapter reads no telemetry: {error:?}"))
}

/// What the adapter makes of a body of records of the session of the tests, by hand.
fn observed(records: Vec<Value>) -> Observed {
    observed_with(&body(records), &Nothing, &SeededEntropy::new(7))
}

/// The events of a body that skipped nothing.
fn events(observed: &Observed) -> &[Event] {
    assert!(
        observed.skipped.is_empty(),
        "the body was skipped: {:?}",
        observed.skipped
    );
    &observed.events
}

/// The id of an event of a kind keyed by the harness's id given, in the session of the tests: the
/// id that the hooks and the transcript derive for the same occurrence.
fn keyed(kind: KindName, harness_id: &str) -> EventId {
    EventId::derived(&EventKey {
        session: by_hand().session,
        kind,
        harness_id: external(harness_id),
    })
}

/// The id of telemetry's report of a kind on the event given.
fn report(kind: KindName, about: EventId) -> EventId {
    EventId::reported(&ReportKey {
        about,
        kind,
        source: Source::Telemetry,
    })
}

/// The turn of the prompt of the tests.
fn the_turn() -> TurnId {
    TurnId::derived(by_hand().session, &external(PROMPT))
}

/// Holds that an event is of telemetry, at the stated time, in the session and the turn given, by
/// the session's own agent, and names no actor.
fn placed(event: &Event, turn: Option<TurnId>) {
    let tree = by_hand();
    assert_eq!(
        (&event.source, event.at, event.node, event.actor.as_ref()),
        (&Source::Telemetry, stated(), node(), None),
        "{event:?}"
    );
    assert_eq!(
        (event.run, event.agent, event.session, event.turn),
        (Some(tree.run), Some(tree.agent), Some(tree.session), turn),
        "{event:?}"
    );
}

fn api_request() -> Value {
    record(
        "api_request",
        vec![
            text("request_id", REQUEST),
            text("model", "a-model"),
            text("effort", "high"),
            integer("duration_ms", 5200),
            integer("ttft_ms", 800),
            integer("cost_usd_micros", 12_346),
            json!({"key": "cost_usd", "value": {"doubleValue": 0.012_345_6}}),
            integer("input_tokens", 12),
            integer("output_tokens", 3400),
            integer("cache_read_tokens", 171_000),
            integer("cache_creation_tokens", 2200),
            text("speed", "normal"),
        ],
    )
}

#[test]
fn an_api_request_reports_on_the_request_that_the_transcript_writes() {
    let observed = observed(vec![api_request()]);
    let [event] = events(&observed) else {
        panic!("one event: {:?}", observed.events);
    };
    let about = keyed(KindName::of::<model_request::Completed>(), REQUEST);
    assert_eq!(
        event.data,
        Data::ModelRequestReported(model_request::Reported {
            about,
            on: model_request::ReportOn::Completed {
                asked: None,
                effort: DialSetting::from_reported("high").ok(),
                first_token: Duration::from_millis(800).ok(),
                duration: Duration::from_millis(5200).ok(),
                thinking: None,
                harness_cost: Money::from_micros(12_346).ok(),
            },
        })
    );
    assert_eq!(
        event.id,
        report(KindName::of::<model_request::Reported>(), about)
    );
    placed(event, Some(the_turn()));
    assert!(
        observed
            .events
            .iter()
            .all(|event| event.data.name() != "model_request.completed"),
        "telemetry never writes the request itself"
    );
}

/// An `api_request` of `query_source` `source`, with the tokens of a side request.
fn side_request(source: &str) -> Value {
    let mut request = api_request();
    if let Some(list) = request["attributes"].as_array_mut() {
        list.push(text("query_source", source));
        list.push(integer("cache_creation_5m_tokens", 200));
        list.push(integer("cache_creation_1h_tokens", 2000));
    }
    request
}

#[test]
fn a_side_request_is_written_by_telemetry_and_every_other_by_the_transcript() {
    let about = keyed(KindName::of::<model_request::Completed>(), REQUEST);
    for source in [
        "repl_main_thread",
        "repl_main_thread:outputStyle:Explanatory",
        "sdk",
        "agent:builtin:general-purpose",
    ] {
        let observed = observed(vec![side_request(source)]);
        let names: Vec<&str> = events(&observed)
            .iter()
            .map(|event| event.data.name())
            .collect();
        assert_eq!(names, ["model_request.reported"], "{source}");
    }
    for source in reader::SIDE {
        let observed = observed(vec![side_request(source)]);
        assert!(
            observed.skipped.is_empty(),
            "{source}: {:?}",
            observed.skipped
        );
        let [completed, reported] = events(&observed) else {
            panic!("{source}: two events: {:?}", observed.events);
        };
        let Data::ModelRequestCompleted(request) = &completed.data else {
            panic!("{source}: {:?}", completed.data);
        };
        assert_eq!(
            completed.id, about,
            "the id that the transcript would derive"
        );
        assert_eq!(request.harness_id, Some(external(REQUEST)));
        assert_eq!(
            request.model,
            DialSetting::from_reported("a-model").unwrap_or_else(|e| panic!("{e:?}"))
        );
        let tokens = serde_json::to_value(&request.tokens).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(tokens["input"], 12, "{tokens}");
        assert_eq!(tokens["output"], 3400, "{tokens}");
        assert_eq!(tokens["cache_read"], 171_000, "{tokens}");
        let billing = serde_json::to_value(&request.billing).unwrap_or_else(|e| panic!("{e}"));
        let mut written =
            json!({"conditions": [{"name": "speed", "setting": "normal"}], "uses": []});
        if reader::USES_UNREPORTED.contains(&source) {
            // A search of the web, whose fee telemetry does not see (decision D18 of block B13).
            written["uses_unreported"] = json!(true);
        }
        assert_eq!(
            billing, written,
            "{source}: the harness's own word, never translated"
        );
        placed(completed, None);
        assert_eq!(reported.data.name(), "model_request.reported");
    }
    let observed = observed(vec![side_request("a_new_source")]);
    assert_eq!(observed.skipped, [UNKNOWN_SOURCE], "a new word is counted");
    let names: Vec<&str> = observed
        .events
        .iter()
        .map(|event| event.data.name())
        .collect();
    assert_eq!(names, ["model_request.completed", "model_request.reported"]);
    let Data::ModelRequestCompleted(request) = &observed.events[0].data else {
        panic!("{:?}", observed.events[0].data);
    };
    assert!(
        request.billing.uses_unreported(),
        "the uses of a request of a new word are not named"
    );
}

/// Each word of `query_source` that the table does not name is given once for a body, in the order
/// of its records, beside the requests that it writes; a word of the transcript or of a known
/// side request is given by none (decision D19 of block B13).
#[test]
fn a_word_that_the_table_does_not_name_is_given_once_for_a_body() {
    let declaration = declaration();
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &Nothing);
    let bytes = body(vec![
        side_request("a_new_part"),
        side_request("repl_main_thread:outputStyle:Explanatory"),
        side_request("compact"),
        side_request("another_part"),
        side_request("a_new_part"),
    ]);
    let (observed, unknown) = super::observe_naming(&declaration, &bytes, &cx);
    let names: Vec<&str> = unknown.iter().map(ReportedName::as_str).collect();
    assert_eq!(names, ["a_new_part", "another_part"]);
    assert_eq!(
        observed.skipped, [UNKNOWN_SOURCE; 3],
        "each request is counted"
    );
    assert_eq!(observed, observe(&declaration, &bytes, &cx));
    assert_eq!(
        reader::writer(Some("sdk:more")),
        reader::Writer::Telemetry { known: false },
        "the headless mode is named by its word alone"
    );
}

#[test]
fn a_side_request_whose_usage_does_not_read_is_skipped_and_its_report_stands() {
    for key in ["model", "input_tokens", "cache_creation_tokens"] {
        let mut request = side_request("compact");
        if let Some(list) = request["attributes"].as_array_mut() {
            list.retain(|pair| pair["key"] != key);
        }
        let observed = observed(vec![request]);
        assert_eq!(observed.skipped, [NO_USAGE], "{key}");
        let names: Vec<&str> = observed
            .events
            .iter()
            .map(|event| event.data.name())
            .collect();
        assert_eq!(names, ["model_request.reported"], "{key}");
    }
    let mut split = side_request("compact");
    if let Some(list) = split["attributes"].as_array_mut() {
        list.retain(|pair| pair["key"] != "cache_creation_1h_tokens");
        list.push(integer("cache_creation_1h_tokens", 1));
    }
    let observed = self::observed(vec![split]);
    assert_eq!(
        observed.skipped,
        [NO_USAGE],
        "a split of the writes that does not add up"
    );
    let mut none = record(
        "api_request",
        vec![
            text("request_id", REQUEST),
            text("query_source", "compact"),
            text("model", "a-model"),
        ],
    );
    if let Some(list) = none["attributes"].as_array_mut() {
        for key in [
            "input_tokens",
            "output_tokens",
            "cache_read_tokens",
            "cache_creation_tokens",
        ] {
            list.push(integer(key, 0));
        }
    }
    let observed = self::observed(vec![none]);
    assert!(
        events(&observed).is_empty() && observed.skipped.is_empty(),
        "a usage of no token is no request: {:?} {:?}",
        observed.events,
        observed.skipped
    );
}

#[test]
fn a_value_of_another_form_skips_its_record_and_writes_nothing_of_it() {
    let mut odd = side_request("compact");
    if let Some(list) = odd["attributes"].as_array_mut() {
        list.retain(|pair| pair["key"] != "output_tokens");
        list.push(text("output_tokens", "3400.5"));
    }
    let observed = observed(vec![odd, result(true, Some(41))]);
    assert_eq!(observed.skipped, [BAD_VALUE]);
    let names: Vec<&str> = observed
        .events
        .iter()
        .map(|event| event.data.name())
        .collect();
    assert_eq!(
        names,
        ["tool.finished", "tool.reported"],
        "the next record is read"
    );
}

#[test]
fn an_api_request_that_says_nothing_of_its_own_writes_nothing_and_one_of_no_prompt_is_of_the_session()
 {
    let bare = record("api_request", vec![text("request_id", REQUEST)]);
    let observed = observed(vec![bare]);
    assert!(events(&observed).is_empty(), "{:?}", observed.events);
    let mut between = api_request();
    if let Some(list) = between["attributes"].as_array_mut() {
        list.retain(|pair| pair["key"] != "prompt.id");
    }
    let observed = self::observed(vec![between]);
    let [event] = events(&observed) else {
        panic!("one event: {:?}", observed.events);
    };
    placed(event, None);
}

#[test]
fn an_api_refusal_marks_the_request_refused() {
    let observed = observed(vec![record(
        "api_refusal",
        vec![text("request_id", REQUEST)],
    )]);
    let [event] = events(&observed) else {
        panic!("one event: {:?}", observed.events);
    };
    assert_eq!(
        event.data,
        Data::ModelRequestRefused(model_request::Refused {
            harness_id: external(REQUEST)
        })
    );
    assert_eq!(
        event.id,
        keyed(KindName::of::<model_request::Refused>(), REQUEST)
    );
    placed(event, Some(the_turn()));
}

fn decision(word: &str, tool: &str) -> Value {
    record(
        "tool_decision",
        vec![
            text("tool_use_id", CALL),
            text("tool_name", tool),
            text("decision", word),
            text("source", "user_temporary"),
        ],
    )
}

#[test]
fn a_tool_decision_decides_the_permission_of_its_call() {
    for (word, verdict) in [
        ("accept", permission::PermissionVerdict::Allow),
        ("reject", permission::PermissionVerdict::Deny),
    ] {
        let observed = observed(vec![decision(word, "Bash")]);
        let [event] = events(&observed) else {
            panic!("{word}: one event: {:?}", observed.events);
        };
        assert_eq!(
            event.data,
            Data::PermissionDecided(permission::Decided {
                harness_id: Some(external(CALL)),
                tool: external("Bash"),
                verdict,
            }),
            "{word}"
        );
        assert_eq!(event.id, keyed(KindName::of::<permission::Decided>(), CALL));
        placed(event, Some(the_turn()));
    }
}

fn result(success: bool, duration_ms: Option<u64>) -> Value {
    let mut more = vec![
        text("tool_use_id", CALL),
        text("tool_name", "Read"),
        truth("success", success),
        text("decision_type", "accept"),
    ];
    if let Some(ms) = duration_ms {
        more.push(integer("duration_ms", ms));
        more.push(integer("tool_result_size_bytes", 2048));
    }
    record("tool_result", more)
}

#[test]
fn a_tool_result_that_succeeded_ends_its_call_ok_and_reports_its_duration() {
    let observed = observed(vec![result(true, Some(41))]);
    let [finished, reported] = events(&observed) else {
        panic!("two events: {:?}", observed.events);
    };
    let end = keyed(KindName::of::<tool::Finished>(), CALL);
    assert_eq!(
        finished.data,
        Data::ToolFinished(tool::Finished {
            harness_id: Some(external(CALL)),
            tool: external("Read"),
            outcome: tool::ToolOutcome::Ok,
        })
    );
    assert_eq!(finished.id, end);
    assert_eq!(
        reported.data,
        Data::ToolReported(tool::Reported {
            about: end,
            on: tool::ReportOn::Finished {
                result_size: Count::new(2048).ok(),
                duration: Duration::from_millis(41).ok(),
            },
        })
    );
    assert_eq!(reported.id, report(KindName::of::<tool::Reported>(), end));
    placed(finished, Some(the_turn()));
    placed(reported, Some(the_turn()));
}

#[test]
fn a_tool_result_that_failed_writes_no_end_and_still_reports_its_duration() {
    let observed = observed(vec![result(false, Some(41))]);
    let [reported] = events(&observed) else {
        panic!("one event: {:?}", observed.events);
    };
    assert_eq!(
        reported.data.name(),
        "tool.reported",
        "telemetry does not tell failed from interrupted from refused"
    );
    let observed = self::observed(vec![result(false, None)]);
    assert!(events(&observed).is_empty(), "{:?}", observed.events);
    for (key, value) in [
        ("duration_ms", integer("duration_ms", 41)),
        (
            "tool_result_size_bytes",
            integer("tool_result_size_bytes", 2048),
        ),
    ] {
        let mut alone = result(false, None);
        if let Some(list) = alone["attributes"].as_array_mut() {
            list.push(value);
        }
        let observed = self::observed(vec![alone]);
        let [reported] = events(&observed) else {
            panic!("{key} alone is a report: {:?}", observed.events);
        };
        let Data::ToolReported(tool::Reported {
            on:
                tool::ReportOn::Finished {
                    result_size,
                    duration,
                },
            ..
        }) = &reported.data
        else {
            panic!("{:?}", reported.data);
        };
        assert_eq!(
            (result_size.is_some(), duration.is_some()),
            (key == "tool_result_size_bytes", key == "duration_ms"),
            "{key}"
        );
    }
    let mut unsaid = result(true, None);
    if let Some(list) = unsaid["attributes"].as_array_mut() {
        list.retain(|pair| pair["key"] != "success");
    }
    let observed = self::observed(vec![unsaid]);
    assert!(
        events(&observed).is_empty(),
        "a result that does not say it succeeded ends nothing: {:?}",
        observed.events
    );
}

#[test]
fn a_user_prompt_starts_the_turn_of_its_prompt() {
    let observed = observed(vec![record(
        "user_prompt",
        vec![
            integer("prompt_length", 42),
            text("prompt", "Find the two places to change."),
        ],
    )]);
    let [event] = events(&observed) else {
        panic!("one event: {:?}", observed.events);
    };
    assert_eq!(
        event.data,
        Data::TurnStarted(turn::Started {
            harness_id: Some(external(PROMPT))
        })
    );
    assert_eq!(event.id, keyed(KindName::of::<turn::Started>(), PROMPT));
    placed(event, Some(the_turn()));
}

#[test]
fn a_command_of_the_harness_starts_no_turn() {
    let command = record(
        "user_prompt",
        vec![
            text("command_name", "compact"),
            text("command_source", "builtin"),
            integer("prompt_length", 8),
        ],
    );
    let observed = observed(vec![command]);
    assert!(
        events(&observed).is_empty() && observed.skipped.is_empty(),
        "{:?} {:?}",
        observed.events,
        observed.skipped
    );
}

#[test]
fn an_event_in_a_turn_of_no_prompt_is_skipped_with_why() {
    for record in [
        decision("accept", "Bash"),
        result(true, Some(41)),
        self::record("user_prompt", Vec::new()),
    ] {
        let mut record = record;
        if let Some(list) = record["attributes"].as_array_mut() {
            list.retain(|pair| pair["key"] != "prompt.id");
        }
        let observed = observed(vec![record.clone()]);
        assert!(observed.events.is_empty(), "{record}");
        assert_eq!(observed.skipped, vec![NO_PROMPT], "{record}");
    }
}

#[test]
fn the_events_of_a_worker_name_the_worker_in_the_session() {
    let mut records = vec![
        api_request(),
        decision("accept", "Bash"),
        result(true, Some(41)),
    ];
    for record in &mut records {
        if let Some(list) = record["attributes"].as_array_mut() {
            list.push(text("agent_id", WORKER));
        }
    }
    let observed = observed(records);
    let tree = by_hand();
    let worker = AgentId::worker(tree.session, &external(WORKER));
    assert_eq!(events(&observed).len(), 4);
    for event in &observed.events {
        assert_eq!(
            (event.run, event.agent, event.session),
            (Some(tree.run), Some(worker), Some(tree.session)),
            "{event:?}"
        );
    }
}

#[test]
fn a_call_of_a_tool_of_an_mcp_server_is_skipped_since_telemetry_names_no_tool() {
    let mut mcp_result = result(true, Some(41));
    if let Some(list) = mcp_result["attributes"].as_array_mut() {
        list.retain(|pair| pair["key"] != "tool_name");
        list.push(text("tool_name", "mcp_tool"));
    }
    let observed = observed(vec![decision("accept", "mcp_tool"), mcp_result]);
    assert!(observed.events.is_empty(), "{:?}", observed.events);
    assert_eq!(observed.skipped, vec![NO_TOOL, NO_TOOL]);
}

#[test]
fn an_event_that_is_not_read_is_skipped_by_its_name() {
    let names = [
        "api_error",
        "compaction",
        "permission_mode_changed",
        "subagent_completed",
        "skill_activated",
        "api_retries_exhausted",
        "an_event_of_a_later_release",
    ];
    let records = names
        .iter()
        .map(|name| {
            record(
                name,
                vec![
                    text("error", "Overloaded: try again"),
                    text("request_id", REQUEST),
                ],
            )
        })
        .collect();
    let observed = observed(records);
    assert!(observed.events.is_empty(), "{:?}", observed.events);
    let points: Vec<Skipped> = names
        .iter()
        .filter_map(|name| ReportedName::from_reported(name))
        .map(|point| Skipped::PointNotRead { point })
        .collect();
    assert_eq!(observed.skipped, points);
}

#[test]
fn a_body_that_is_no_request_of_logs_gives_its_skip_and_nothing_else() {
    for bytes in [
        &b"not JSON"[..],
        b"{}",
        br#"{"resourceMetrics":[]}"#,
        &[0x0a, 0x03, 0x12, 0x01],
    ] {
        let observed = observed_with(bytes, &Nothing, &SeededEntropy::new(7));
        let mut refused = Observed::default();
        refused.skipped.push(NOT_OTLP);
        assert_eq!(observed, refused);
    }
}

#[test]
fn a_record_that_does_not_read_is_skipped_alone() {
    let mut nameless = record("user_prompt", Vec::new());
    if let Some(list) = nameless["attributes"].as_array_mut() {
        list.retain(|pair| pair["key"] != "session.id");
    }
    let observed = observed(vec![nameless, api_request()]);
    assert_eq!(observed.skipped, vec![super::NO_SESSION]);
    assert_eq!(observed.events.len(), 1, "{:?}", observed.events);
}

#[test]
fn every_session_of_a_body_is_seen_once_with_no_folder() {
    let other = "9d3e5f71-0a2b-4c6d-8e1f-2a3b4c5d6e7f";
    let mut elsewhere = record("user_prompt", Vec::new());
    if let Some(list) = elsewhere["attributes"].as_array_mut() {
        list.retain(|pair| pair["key"] != "session.id");
        list.push(text("session.id", other));
    }
    let observed = observed(vec![
        api_request(),
        elsewhere,
        record("user_prompt", Vec::new()),
        record("api_error", Vec::new()),
    ]);
    let session = |id: &str| {
        let declared = declaration();
        Tree::by_hand(
            &declared.harness,
            declared.session_ids,
            node(),
            &external(id),
        )
        .session
    };
    assert_eq!(
        observed.seen,
        vec![
            Seen::new(session(SESSION), external(SESSION), None),
            Seen::new(session(other), external(other), None),
        ]
    );
}

#[test]
fn a_session_that_hive_launched_keeps_the_tree_that_hive_gave_it() {
    let tree = Tree::new(
        RunId::new(start(), [1; RANDOM_BYTES]),
        AgentId::new(start(), [2; RANDOM_BYTES]),
        SessionId::derived(&crate::adapter::harness(), None, &external(SESSION)),
    );
    let observed = observed_with(
        &body(vec![api_request(), result(true, Some(41))]),
        &Launched(tree),
        &SeededEntropy::new(7),
    );
    assert_eq!(events(&observed).len(), 3);
    for event in &observed.events {
        assert_eq!(
            (event.run, event.agent, event.session),
            (Some(tree.run), Some(tree.agent), Some(tree.session))
        );
    }
}

/// Every record that the adapter reads, once.
fn every_row() -> Vec<Value> {
    vec![
        record("user_prompt", Vec::new()),
        api_request(),
        record("api_refusal", vec![text("request_id", REQUEST)]),
        decision("accept", "Bash"),
        result(true, Some(41)),
    ]
}

#[test]
fn a_body_sent_again_gives_the_same_events_and_needs_no_randomness() {
    let first = observed(every_row());
    let again = observed_with(&body(every_row()), &Nothing, &Empty);
    assert_eq!(first, again);
    assert_eq!(events(&first).len(), 6);
    for event in &first.events {
        assert!(event.id.is_derived(), "{event:?}");
        let keying = event.data.keying();
        assert!(
            matches!(keying, Keying::Occurrence | Keying::Report),
            "telemetry writes keyed kinds alone: {}",
            event.data.name()
        );
    }
}

#[test]
fn the_version_of_the_resource_decides_the_token_and_the_warnings() {
    let declared = || {
        let mut declared = declaration();
        let version = |text| {
            HarnessVersion::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
        };
        declared
            .tested
            .extend(VersionRange::new(version("2.1.300"), version("2.1.450")));
        declared
    };
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &Nothing);
    let of = |version: Option<&str>| {
        observe(
            &declared(),
            &body_of(version, vec![record("user_prompt", Vec::new())]),
            &cx,
        )
    };
    let tested = of(Some(VERSION));
    assert!(tested.warnings.is_empty(), "{:?}", tested.warnings);
    assert_eq!(
        tested.tested.as_ref().map(|t| t.version().as_str()),
        Some(VERSION)
    );
    assert!(declared().gives(tested.tested.as_ref().unwrap_or_else(|| panic!("a token"))));
    let later = of(Some("2.2.0"));
    assert_eq!(
        later.warnings,
        vec![Warning::Untested(
            HarnessVersion::from_reported("2.2.0").unwrap_or_else(|e| panic!("{e:?}"))
        )]
    );
    assert_eq!(later.tested, None);
    let none = of(None);
    assert_eq!(none.warnings, vec![Warning::NoVersion]);
    assert_eq!(none.tested, None);
    for observed in [&tested, &later, &none] {
        assert!(observed.ask.is_none(), "telemetry asks nothing");
        assert_eq!(observed.events.len(), 1, "observed all the same");
    }
    let two_sessions = {
        let mut elsewhere = record("user_prompt", Vec::new());
        if let Some(list) = elsewhere["attributes"].as_array_mut() {
            list.retain(|pair| pair["key"] != "session.id");
            list.push(text("session.id", "9d3e5f71-0a2b-4c6d-8e1f-2a3b4c5d6e7f"));
        }
        observe(
            &declared(),
            &body(vec![record("user_prompt", Vec::new()), elsewhere]),
            &cx,
        )
    };
    assert_eq!(
        two_sessions.tested, None,
        "a token is of one session, and a body of two gives none"
    );
    let unread = observe(&declared(), &body(Vec::new()), &cx);
    assert_eq!(
        (unread.tested, unread.warnings),
        (None, Vec::new()),
        "a body of no record says nothing of a version"
    );
}

/// Every attribute that names the person, the account, the organisation or the machine, and
/// every one that holds text, each with an invented value that no event may hold.
const PLANTED: &[(&str, &str)] = &[
    ("user.id", "planted-user-id-4f1e"),
    ("user.email", "planted.person@example.invalid"),
    ("user.account_uuid", "planted-account-7c2d"),
    ("user.account_id", "planted-account-id-91ab"),
    ("organization.id", "planted-organisation-3e8f"),
    ("host.name", "planted-host-b7"),
    ("host.arch", "planted-arch-c1"),
    ("os.type", "planted-os-d2"),
    ("terminal.type", "planted-terminal-e3"),
    ("workspace.host_paths", "/planted/folder/of/the/person"),
    ("prompt", "Planted words of a prompt"),
    ("error", "Planted words of an error"),
    ("tool_parameters", "{\"command\":\"planted-command\"}"),
    ("tool_input", "planted-input"),
    ("model", "planted-model"),
    ("source", "planted-source"),
    ("speed", "planted-speed"),
];

#[test]
fn no_attribute_that_names_a_person_or_holds_text_reaches_an_event() {
    let mut records = every_row();
    for record in &mut records {
        if let Some(list) = record["attributes"].as_array_mut() {
            list.extend(PLANTED.iter().map(|(key, value)| text(key, value)));
        }
    }
    let observed = observed(records);
    assert_eq!(events(&observed).len(), 6);
    let written = serde_json::to_string(&observed.events)
        .unwrap_or_else(|error| panic!("events are JSON: {error}"));
    for (key, value) in PLANTED {
        assert!(
            !written.contains(value),
            "{key}: its value reached an event: {written}"
        );
    }
    assert_eq!(observed, self::observed(every_row()));
}

/// A body of the records that the adapter reads, cut at a byte or with one byte changed.
fn damaged() -> impl Strategy<Value = Vec<u8>> {
    let whole = body(every_row());
    let length = whole.len();
    prop_oneof![
        (0..length).prop_map({
            let whole = whole.clone();
            move |cut| whole[..cut].to_vec()
        }),
        (0..length, any::<u8>()).prop_map(move |(at, byte)| {
            let mut changed = whole.clone();
            changed[at] = byte;
            changed
        }),
        proptest::collection::vec(any::<u8>(), 0..256),
    ]
}

proptest! {
    #![proptest_config(config())]

    /// A body of any bytes reads into events of telemetry alone, each keyed and in the session of
    /// a record, or is refused with its one skip; the reader never panics.
    #[test]
    fn a_body_of_any_bytes_reads_or_is_refused(bytes in damaged()) {
        let observed = observed_with(&bytes, &Nothing, &SeededEntropy::new(7));
        if observed.skipped.first() == Some(&NOT_OTLP) {
            prop_assert_eq!(observed.skipped.len(), 1);
            prop_assert!(observed.events.is_empty() && observed.seen.is_empty());
        }
        for event in &observed.events {
            prop_assert_eq!(&event.source, &Source::Telemetry);
            prop_assert!(event.id.is_derived());
            prop_assert!(observed.seen.iter().any(|seen| Some(seen.session) == event.session));
        }
    }
}

/// The declaration of the adapter names no writer of a kind with no key: telemetry writes none.
#[test]
fn telemetry_needs_no_writer_in_the_declaration() {
    let adapter = ClaudeCode::observing();
    let declared: &Declaration = adapter.declaration();
    let unkeyed = |name: &str| {
        declared
            .writers
            .unkeyed
            .iter()
            .any(|(kind, source)| kind.as_str() == name && *source == Source::Telemetry)
    };
    for event in observed(every_row()).events {
        assert!(!unkeyed(event.data.name()), "{}", event.data.name());
    }
}
