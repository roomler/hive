//! The telemetry of a case: the events of Claude Code as OTLP logs in JSON, posted to the endpoint
//! on loopback that `HIVE_FAKE_TELEMETRY` names (`play.rs`).
//!
//! # Where
//!
//! The variable names the endpoint of the logs as `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` names it for
//! Claude Code: `http://`, a host on loopback, a port and a path, as
//! `http://127.0.0.1:4318/v1/logs`. The host is an address of `127.0.0.0/8`, `[::1]` or
//! `localhost`. Any other endpoint is refused and the program ends with 2, so that no test sends
//! anything off its machine.
//!
//! # When
//!
//! The session posts the records that it holds at the end of each turn, before the hooks of its
//! `Stop` run, before `SessionEnd`, and at its end. Each post is one body of one `resourceLogs`
//! with one `scopeLogs`, sent as `application/json`, and the session waits for its answer at most
//! [`POST_WAIT`]. A post that fails, or whose answer has no status of 2xx, is let go and the debug
//! file of the session says so: its records are not sent again. A session whose tree was ended
//! posts nothing more.
//!
//! # The records
//!
//! Four events come from the lines of the transcript and from what the harness does beside them
//! (`transcript.rs`), with their ids and their times, whether `HIVE_FAKE_TRANSCRIPT` names a folder
//! or not:
//!
//! | Event | From | Its attributes after the common ones |
//! |---|---|---|
//! | `user_prompt` | the prompt of a turn, and a command that the person typed | `prompt.id`, `prompt_length`, `prompt` and `prompt_text` as `<REDACTED>`, and `message.uuid` of a prompt, or `command_name` and `command_source` `builtin` of a command, whose length counts its `/` |
//! | `api_request` | the first line of each request, and each side request, which writes no line | `prompt.id`, `model`, the six counts of tokens of the transcript's usage, `cost_usd`, `cost_usd_micros`, `duration_ms`, `ttft_ms`, `request_id`, `client_request_id`, `context_window_size`, `speed`, `query_source`, `effort`, `cache_outcome` and `cache_ttl` in the session's own thread or `agent.name` in a worker's and neither of a side request, `canonical_model`, the worker's `agent_id` |
//! | `tool_decision` | the start of the worker of a call of `Agent`, the result of any other call, and a call refused | `prompt.id`, `decision` (`accept` or `reject`), `source` (`config`, `user_temporary` or `user_reject`), `tool_name`, `tool_use_id`, `tool_source`, `permission_mode`, `request_id`, `model`, the worker's `agent_id`, `canonical_model` |
//! | `tool_result` | the result of a call | `prompt.id`, `tool_name`, `tool_use_id`, `success` as the text `true` or `false`, `duration_ms`, `error_type` where it failed, `tool_input_size_bytes`, `tool_result_size_bytes` where it did not fail, `decision_source` and `decision_type` in an interactive session, `request_id`, the worker's `agent_id` |
//!
//! Every record holds first `user.id`, `session.id`, `organization.id`, `user.email`,
//! `user.account_uuid`, `user.account_id`, `anthropic.provider`, `anthropic.custom_base_url`,
//! `anthropic.plan`, `terminal.type`, `event.name`, `event.timestamp` and `event.sequence`, which
//! counts the records of the process from 1. The identity among them is invented and the same in
//! every record. The resource holds `host.arch`, `os.type`, `os.version`, `service.name`
//! `claude-code` and `service.version` [`RELEASE`], and the scope is
//! `com.anthropic.claude_code.events`.
//!
//! The shapes are those of the recording of release [`RELEASE`]: the keys of the body and of each
//! record and their order, the place of each attribute, and the type of each value, as `intValue`
//! for the counts of `api_request` and `stringValue` for those of `tool_result`. The `query_source`
//! of a worker is `agent:builtin:` and its type, as the one worker of the recording had it, and
//! that of a side request names its kind, `generate_session_title`, `prompt_suggestion`,
//! `web_search_tool` or `compact` (`transcript.rs`), as B13's reader takes them. A
//! value that the scrubber replaced with a word of its own stands as the fixture holds it, as
//! `terminal.type`. The fake sends no other event of the recording, and none that the recording
//! did not meet.

use std::net::{IpAddr, Ipv6Addr};
use std::time::Duration;

use hive_core::time::Timestamp;

use super::hooks::Log;
use super::json::{Json, Object};
use super::transcript::{Called, TOKENS, Told, What};
use crate::mock_api::{client, http};

/// The release of Claude Code whose telemetry the fake sends.
pub const RELEASE: &str = "2.1.347";

/// How long the session waits for the answer to a post.
pub const POST_WAIT: Duration = Duration::from_secs(10);

/// The word that the scrubber of the recording put in the place of a value.
const SCRUBBED: &str = "alder";

/// The cost of each request in millionths of a dollar, and its time and its time to the first
/// token in milliseconds.
const REQUEST: (u64, u64, u64) = (2_100, 1_500, 600);

/// The context window of the model, as the inputs of the hooks name it.
const WINDOW: u64 = 200_000;

/// An endpoint of the logs on loopback.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Endpoint {
    /// The host and the port, as a connection takes them.
    pub address: String,
    /// The path of the logs.
    pub path: String,
}

impl Endpoint {
    /// The endpoint that `text` names, or why it is no endpoint of `http` on loopback.
    pub fn parse(text: &str) -> Result<Self, String> {
        let refused = |why: &str| {
            format!(
                "`{text}` is no endpoint of the logs on loopback, as `http://127.0.0.1:4318/v1/logs`: {why}"
            )
        };
        let rest = text
            .strip_prefix("http://")
            .ok_or_else(|| refused("it does not start with `http://`"))?;
        let (address, path) = rest
            .find('/')
            .map_or((rest, "/"), |at| (&rest[..at], &rest[at..]));
        let (host, port) = address
            .rsplit_once(':')
            .ok_or_else(|| refused("it names no port"))?;
        if port.parse::<u16>().map_or(true, |port| port == 0) {
            return Err(refused("its port is no number from 1 to 65535"));
        }
        let loopback = if host == "localhost" {
            true
        } else if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            inner.parse::<Ipv6Addr>().is_ok_and(|ip| ip.is_loopback())
        } else {
            host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        };
        if !loopback {
            return Err(refused("its host is not on loopback"));
        }
        Ok(Self {
            address: address.to_owned(),
            path: path.to_owned(),
        })
    }
}

/// The telemetry of one process: the records that it holds until its next post.
pub struct Telemetry {
    endpoint: Endpoint,
    headless: bool,
    log: Log,
    sequence: u64,
    held: Vec<Object>,
}

/// An attribute: its key, and its value of the type `kind`.
fn attribute(key: &str, kind: &str, value: impl Into<Json>) -> Json {
    Object::new()
        .with("key", key)
        .with("value", Object::new().with(kind, value))
        .into()
}

fn text(key: &str, value: &str) -> Json {
    attribute(key, "stringValue", value)
}

fn int(key: &str, value: u64) -> Json {
    attribute(key, "intValue", value)
}

/// The record's own attributes of a call that `told` tells of.
fn call_attributes(called: &Called) -> [Json; 2] {
    [
        text("tool_name", &called.tool),
        text("tool_use_id", &called.id),
    ]
}

impl Telemetry {
    /// The telemetry of a process that posts to `endpoint`, of a headless session where
    /// `headless`, which says on `log` what it could not send.
    pub fn new(endpoint: Endpoint, headless: bool, log: Log) -> Self {
        Self {
            endpoint,
            headless,
            log,
            sequence: 0,
            held: Vec::new(),
        }
    }

    /// Holds the records of what the lines of a point told, until the next post.
    pub fn tell(&mut self, told: &[Told]) {
        for one in told {
            let record = self.record(one);
            self.held.push(record);
        }
    }

    /// The record of one event.
    fn record(&mut self, told: &Told) -> Object {
        self.sequence += 1;
        let (event, own) = self.event(told);
        let at = Timestamp::from_unix_millis(told.at)
            .map(|at| at.to_string())
            .unwrap_or_default();
        let nanos = (i128::from(told.at) * 1_000_000).to_string();
        let mut attributes = vec![
            text("user.id", "user-1"),
            text("session.id", &told.session),
            text("organization.id", "organisation-1"),
            text("user.email", "person-1"),
            text("user.account_uuid", "account-1"),
            text("user.account_id", "account-1"),
            text("anthropic.provider", "firstParty"),
            attribute("anthropic.custom_base_url", "boolValue", false),
            text("anthropic.plan", SCRUBBED),
            text("terminal.type", SCRUBBED),
            text("event.name", event),
            text("event.timestamp", &at),
            int("event.sequence", self.sequence),
        ];
        attributes.extend(own);
        Object::new()
            .with("timeUnixNano", nanos.as_str())
            .with("observedTimeUnixNano", nanos.as_str())
            .with(
                "body",
                Object::new().with("stringValue", format!("claude_code.{event}")),
            )
            .with("attributes", attributes)
            .with("droppedAttributesCount", 0_u64)
    }

    /// The name of the event of `told`, and its own attributes.
    fn event(&self, told: &Told) -> (&'static str, Vec<Json>) {
        let prompt = text("prompt.id", &told.prompt);
        let agent = told
            .agent
            .as_ref()
            .map(|(agent, _)| text("agent_id", agent));
        match &told.what {
            What::Prompt { line, length } => (
                "user_prompt",
                vec![
                    prompt,
                    text("prompt_length", &length.to_string()),
                    text("prompt", "<REDACTED>"),
                    text("prompt_text", "<REDACTED>"),
                    text("message.uuid", line),
                ],
            ),
            What::Command { name } => (
                "user_prompt",
                vec![
                    prompt,
                    text("prompt_length", &(name.len() + 1).to_string()),
                    text("prompt", "<REDACTED>"),
                    text("prompt_text", "<REDACTED>"),
                    text("command_name", name),
                    text("command_source", "builtin"),
                ],
            ),
            What::Request {
                request,
                model,
                effort,
                side,
            } => {
                let (input, read, written, output) = TOKENS;
                let (micros, duration, first) = REQUEST;
                #[allow(
                    clippy::cast_precision_loss,
                    reason = "a cost of a few thousand millionths is a double exactly enough"
                )]
                let dollars = micros as f64 / 1_000_000.0;
                let mut own = vec![
                    prompt,
                    text("model", model),
                    int("input_tokens", input),
                    int("output_tokens", output),
                    int("cache_read_tokens", read),
                    int("cache_creation_tokens", written),
                    int("cache_creation_5m_tokens", 0),
                    int("cache_creation_1h_tokens", written),
                    attribute("cost_usd", "doubleValue", dollars),
                    int("cost_usd_micros", micros),
                    int("duration_ms", duration),
                    int("ttft_ms", first),
                    text("request_id", request),
                    text("client_request_id", &format!("{request}.client")),
                    int("context_window_size", WINDOW),
                    text("speed", "normal"),
                ];
                match (&told.agent, side) {
                    (_, Some(side)) => {
                        own.push(text("query_source", side));
                        own.push(text("effort", effort));
                    }
                    (Some((_, kind)), None) => {
                        own.push(text("query_source", &format!("agent:builtin:{kind}")));
                        own.push(text("effort", effort));
                        own.push(text("agent.name", kind));
                    }
                    (None, None) => {
                        let source = if self.headless {
                            "sdk"
                        } else {
                            "repl_main_thread"
                        };
                        own.push(text("query_source", source));
                        own.push(text("effort", effort));
                        own.push(text("cache_outcome", "hit"));
                        own.push(text("cache_ttl", "1h"));
                    }
                }
                own.push(text("canonical_model", model));
                own.extend(agent);
                ("api_request", own)
            }
            What::Decision {
                call,
                accepted,
                source,
                mode,
            } => {
                let mut own = vec![
                    prompt,
                    text("decision", if *accepted { "accept" } else { "reject" }),
                    text("source", source),
                ];
                own.extend(call_attributes(call));
                own.push(text("tool_source", "builtin"));
                own.push(text("permission_mode", mode));
                own.push(text("request_id", &call.request));
                own.push(text("model", &call.model));
                own.extend(agent);
                own.push(text("canonical_model", &call.model));
                ("tool_decision", own)
            }
            What::Result {
                call,
                success,
                duration_ms,
                result_bytes,
                source,
            } => {
                let mut own = vec![prompt];
                own.extend(call_attributes(call));
                own.push(text("success", if *success { "true" } else { "false" }));
                own.push(text("duration_ms", &duration_ms.to_string()));
                if !success {
                    own.push(text("error_type", "TelemetrySafeError"));
                }
                own.push(text("tool_input_size_bytes", &call.input_bytes.to_string()));
                if let Some(size) = result_bytes {
                    own.push(text("tool_result_size_bytes", &size.to_string()));
                }
                if !self.headless {
                    own.push(text("decision_source", source));
                    own.push(text("decision_type", "accept"));
                }
                own.push(text("request_id", &call.request));
                own.extend(agent);
                ("tool_result", own)
            }
        }
    }

    /// The body of a post of `records`.
    fn body(records: Vec<Object>) -> Object {
        let resource = Object::new()
            .with(
                "attributes",
                vec![
                    text("host.arch", SCRUBBED),
                    text("os.type", "windows"),
                    text("os.version", SCRUBBED),
                    text("service.name", "claude-code"),
                    text("service.version", RELEASE),
                ],
            )
            .with("droppedAttributesCount", 0_u64);
        let scope = Object::new()
            .with(
                "scope",
                Object::new()
                    .with("name", "com.anthropic.claude_code.events")
                    .with("version", RELEASE),
            )
            .with(
                "logRecords",
                records.into_iter().map(Json::from).collect::<Vec<_>>(),
            );
        Object::new().with(
            "resourceLogs",
            vec![Json::from(
                Object::new()
                    .with("resource", resource)
                    .with("scopeLogs", vec![Json::from(scope)]),
            )],
        )
    }

    /// Posts the records that it holds, where it holds any.
    pub fn send(&mut self) {
        if self.held.is_empty() {
            return;
        }
        let body = Self::body(std::mem::take(&mut self.held)).text();
        let Endpoint { address, path } = &self.endpoint;
        let headers = [
            ("Host", address.clone()),
            ("Content-Type", http::JSON.to_owned()),
        ];
        match client::ask_within(address, "POST", path, &headers, body.as_bytes(), POST_WAIT) {
            Ok(answer) if (200..300).contains(&answer.status) => {}
            Ok(answer) => self.log.line(&format!(
                "Telemetry: http://{address}{path} answered {}",
                answer.status
            )),
            Err(error) => self.log.line(&format!(
                "Telemetry: the post to http://{address}{path} failed: {error}"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::Value;

    use super::{Endpoint, RELEASE, Telemetry};
    use crate::fake::args::live::Scratch;
    use crate::fake::claude::case::{Case, Fired, Run, Start, transcript_in};
    use crate::fake::claude::hooks::Log;
    use crate::fake::claude::transcript::{Transcripts, worker_file};

    /// The `query_source` of each kind of side request.
    const SIDE: [&str; 4] = [
        "generate_session_title",
        "prompt_suggestion",
        "web_search_tool",
        "compact",
    ];

    #[test]
    fn an_endpoint_is_taken_on_loopback_alone() {
        assert_eq!(
            Endpoint::parse("http://127.0.0.1:4318/v1/logs"),
            Ok(Endpoint {
                address: "127.0.0.1:4318".to_owned(),
                path: "/v1/logs".to_owned(),
            })
        );
        for taken in [
            "http://127.3.2.1:9/telemetry/claude-code/v1/logs",
            "http://[::1]:80/v1/logs",
            "http://localhost:1",
        ] {
            assert!(Endpoint::parse(taken).is_ok(), "{taken} was refused");
        }
        assert_eq!(
            Endpoint::parse("http://localhost:1").map(|endpoint| endpoint.path),
            Ok("/".to_owned())
        );
        for refused in [
            "https://127.0.0.1:4318/v1/logs",
            "http://192.0.2.1:4318/v1/logs",
            "http://[2001:db8::1]:80/v1/logs",
            "http://example.invalid:80/v1/logs",
            "http://127.0.0.1/v1/logs",
            "http://127.0.0.1:0/v1/logs",
            "http://127.0.0.1:70000/v1/logs",
            "127.0.0.1:4318",
            "",
        ] {
            assert!(
                Endpoint::parse(refused).is_err(),
                "{refused} was taken: look at Endpoint::parse in crates/hive-testkit/src/fake/claude/telemetry.rs"
            );
        }
    }

    /// The points of a case, and the body of the records of all of them, from a run in memory.
    fn played(case: Case, headless: bool) -> (Vec<Fired>, Value) {
        let run = Run::at(
            "s1",
            Start::New,
            headless,
            "/work/shop",
            "/home/dev/.claude",
        );
        let points = case.points(&run);
        let endpoint = Endpoint::parse("http://127.0.0.1:9/v1/logs")
            .unwrap_or_else(|why| panic!("the endpoint was refused: {why}"));
        let mut transcripts = Transcripts::new(Log::default(), false, &run);
        let mut telemetry = Telemetry::new(endpoint, headless, Log::default());
        for fired in &points {
            let told = transcripts.point(fired.point, &fired.input);
            telemetry.tell(&told);
        }
        let body = Telemetry::body(std::mem::take(&mut telemetry.held)).text();
        let body = serde_json::from_str(&body).unwrap_or_else(|error| panic!("{error}: {body}"));
        (points, body)
    }

    fn records(body: &Value) -> Vec<Value> {
        body["resourceLogs"][0]["scopeLogs"][0]["logRecords"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    /// The event of a record, and its attributes in their order, each as its key and the type and
    /// the value of its value.
    fn attributes(record: &Value) -> (String, Vec<(String, String, Value)>) {
        let event = record["body"]["stringValue"]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches("claude_code.")
            .to_owned();
        let all = record["attributes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|attribute| {
                let (kind, value) = attribute["value"]
                    .as_object()
                    .and_then(|value| value.iter().next())
                    .map(|(kind, value)| (kind.clone(), value.clone()))
                    .unwrap_or_default();
                let key = attribute["key"].as_str().unwrap_or_default().to_owned();
                (key, kind, value)
            })
            .collect();
        (event, all)
    }

    /// The keys of each record, the attributes of each event in their order and the type of each
    /// of their values are those of the recording of release 2.1.347: each shape that the fake
    /// sends is one that the recording holds, but for two results that the recording did not meet,
    /// which put two of its shapes together: the failed call of an interactive session, and the
    /// call of a worker of a headless one. The side requests of each kind are sent, and the
    /// commands.
    #[test]
    fn every_record_holds_the_attributes_of_the_recording_in_their_order() {
        let common = [
            ("user.id", "s"),
            ("session.id", "s"),
            ("organization.id", "s"),
            ("user.email", "s"),
            ("user.account_uuid", "s"),
            ("user.account_id", "s"),
            ("anthropic.provider", "s"),
            ("anthropic.custom_base_url", "b"),
            ("anthropic.plan", "s"),
            ("terminal.type", "s"),
            ("event.name", "s"),
            ("event.timestamp", "s"),
            ("event.sequence", "i"),
        ];
        let tokens = "prompt.id:s model:s input_tokens:i output_tokens:i cache_read_tokens:i cache_creation_tokens:i cache_creation_5m_tokens:i cache_creation_1h_tokens:i cost_usd:d cost_usd_micros:i duration_ms:i ttft_ms:i request_id:s client_request_id:s context_window_size:i speed:s query_source:s effort:s";
        let decision = "prompt.id:s decision:s source:s tool_name:s tool_use_id:s tool_source:s permission_mode:s request_id:s model:s";
        let result = "prompt.id:s tool_name:s tool_use_id:s success:s duration_ms:s";
        let recorded: BTreeSet<String> = [
            "user_prompt prompt.id:s prompt_length:s prompt:s prompt_text:s message.uuid:s"
                .to_owned(),
            "user_prompt prompt.id:s prompt_length:s prompt:s prompt_text:s command_name:s command_source:s"
                .to_owned(),
            format!("api_request {tokens} canonical_model:s"),
            format!("api_request {tokens} cache_outcome:s cache_ttl:s canonical_model:s"),
            format!("api_request {tokens} agent.name:s canonical_model:s agent_id:s"),
            format!("tool_decision {decision} canonical_model:s"),
            format!("tool_decision {decision} agent_id:s canonical_model:s"),
            format!(
                "tool_result {result} tool_input_size_bytes:s tool_result_size_bytes:s request_id:s"
            ),
            format!("tool_result {result} error_type:s tool_input_size_bytes:s request_id:s"),
            format!(
                "tool_result {result} tool_input_size_bytes:s tool_result_size_bytes:s decision_source:s decision_type:s request_id:s"
            ),
            format!(
                "tool_result {result} tool_input_size_bytes:s tool_result_size_bytes:s decision_source:s decision_type:s request_id:s agent_id:s"
            ),
        ]
        .into_iter()
        .collect();
        let composed = [
            format!(
                "tool_result {result} error_type:s tool_input_size_bytes:s decision_source:s decision_type:s request_id:s"
            ),
            format!(
                "tool_result {result} tool_input_size_bytes:s tool_result_size_bytes:s request_id:s agent_id:s"
            ),
        ];
        let short = |kind: &str| match kind {
            "stringValue" => "s",
            "intValue" => "i",
            "doubleValue" => "d",
            "boolValue" => "b",
            _ => "?",
        };
        let mut sent = BTreeSet::new();
        let mut sources = BTreeSet::new();
        for case in Case::all() {
            for headless in [false, true] {
                let (_, body) = played(case, headless);
                let keys = |value: &Value| -> Vec<String> {
                    value
                        .as_object()
                        .map_or_else(Vec::new, |object| object.keys().cloned().collect())
                };
                if records(&body).is_empty() {
                    continue;
                }
                let resource = &body["resourceLogs"][0]["resource"];
                assert_eq!(keys(resource).len(), 2, "{resource}");
                assert_eq!(
                    body["resourceLogs"][0]["scopeLogs"][0]["scope"]["version"],
                    RELEASE
                );
                for record in records(&body) {
                    let (event, all) = attributes(&record);
                    let head: Vec<(String, &str)> = all
                        .iter()
                        .take(common.len())
                        .map(|(key, kind, _)| (key.clone(), short(kind)))
                        .collect();
                    let expected: Vec<(String, &str)> = common
                        .iter()
                        .map(|(key, kind)| ((*key).to_owned(), *kind))
                        .collect();
                    assert_eq!(head, expected, "{record}");
                    let own: Vec<String> = all
                        .iter()
                        .skip(common.len())
                        .map(|(key, kind, _)| format!("{key}:{}", short(kind)))
                        .collect();
                    let shape = format!("{event} {}", own.join(" "));
                    if let Some((_, _, source)) =
                        all.iter().find(|(key, _, _)| key == "query_source")
                    {
                        sources.insert(source.as_str().unwrap_or_default().to_owned());
                    }
                    assert!(
                        recorded.contains(&shape) || composed.contains(&shape),
                        "{} sent a record of a shape that the recording has not: look at Telemetry::event in crates/hive-testkit/src/fake/claude/telemetry.rs. {shape}",
                        case.name()
                    );
                    sent.insert(shape);
                }
            }
        }
        let missed: Vec<&String> = recorded.difference(&sent).collect();
        assert!(missed.is_empty(), "no case sends {missed:?}");
        for side in SIDE {
            assert!(
                sources.contains(side),
                "no case sends a side request {side}"
            );
        }
    }

    /// A record names the ids of the hooks and of the transcript: the prompt, the request of the
    /// line of each call, and the call. A call that ran is accepted, by the person where it asked;
    /// one that the person refused is rejected and has no result; one that failed has no size of
    /// a result and the type of its error.
    #[test]
    fn the_records_name_the_ids_and_decisions_of_the_hooks() {
        let events = |body: &Value, name: &str| -> Vec<Vec<(String, String, Value)>> {
            records(body)
                .iter()
                .map(attributes)
                .filter(|(event, _)| event == name)
                .map(|(_, all)| all)
                .collect()
        };
        let get = |all: &[(String, String, Value)], key: &str| -> Value {
            all.iter()
                .find(|(one, _, _)| one == key)
                .map(|(_, _, value)| value.clone())
                .unwrap_or_default()
        };
        let input =
            |fired: &Fired| -> Value { serde_json::from_str(&fired.input).unwrap_or_default() };
        let (points, body) = played(Case::Allowed, false);
        let prompts: Vec<Value> = points
            .iter()
            .filter(|fired| fired.point == "UserPromptSubmit")
            .map(|fired| input(fired)["prompt_id"].clone())
            .collect();
        // A command starts no turn, and names no prompt of a hook.
        let told: Vec<Value> = events(&body, "user_prompt")
            .iter()
            .filter(|all| get(all, "command_name").is_null())
            .map(|all| get(all, "prompt.id"))
            .collect();
        assert_eq!(told, prompts);
        let calls: Vec<Value> = points
            .iter()
            .filter(|fired| fired.point == "PreToolUse")
            .map(|fired| input(fired)["tool_use_id"].clone())
            .collect();
        for decided in events(&body, "tool_decision") {
            assert!(calls.contains(&get(&decided, "tool_use_id")), "{decided:?}");
            assert_eq!(get(&decided, "decision"), "accept");
            assert_eq!(get(&decided, "source"), "user_temporary");
        }
        let requests: BTreeSet<String> = events(&body, "api_request")
            .iter()
            .map(|all| get(all, "request_id").to_string())
            .collect();
        for ended in events(&body, "tool_result") {
            assert_eq!(get(&ended, "decision_source"), "user_temporary");
            assert!(requests.contains(&get(&ended, "request_id").to_string()));
        }
        let (_, body) = played(Case::RefusedByPerson, false);
        let decided = events(&body, "tool_decision");
        assert_eq!(decided.len(), 1, "{decided:?}");
        assert_eq!(get(&decided[0], "decision"), "reject");
        assert_eq!(get(&decided[0], "source"), "user_reject");
        assert!(events(&body, "tool_result").is_empty());
        let (_, body) = played(Case::Failed, true);
        let ended = events(&body, "tool_result");
        assert_eq!(get(&ended[0], "success"), "false");
        assert_eq!(get(&ended[0], "error_type"), "TelemetrySafeError");
        assert_eq!(get(&ended[0], "tool_result_size_bytes"), Value::Null);
    }

    /// The events of a body in their order, each named by its event and by its `query_source`,
    /// its tool or its command where it has one, and its `prompt_length` where it is a command.
    fn events_in(body: &Value) -> Vec<String> {
        records(body)
            .iter()
            .map(|record| {
                let (event, all) = attributes(record);
                let get = |key: &str| {
                    all.iter()
                        .find(|(one, _, _)| one == key)
                        .and_then(|(_, _, value)| value.as_str().map(str::to_owned))
                };
                match (get("query_source"), get("tool_name"), get("command_name")) {
                    (Some(source), _, _) => format!("{event} {source}"),
                    (_, Some(tool), _) => format!("{event} {tool}"),
                    (_, _, Some(command)) => format!(
                        "{event} /{command} {}",
                        get("prompt_length").unwrap_or_default()
                    ),
                    _ => event,
                }
            })
            .collect()
    }

    /// The side requests and the commands stand where the recording of 2.1.347 has them: the title
    /// of a session after its first prompt, a suggestion after each answer, the search of a call
    /// of `WebSearch` between its decision and its result, the compaction after its command, and
    /// the commands `/compact`, `/clear` and `/exit` with the length of what was typed. A
    /// headless session asks for no title and no suggestion.
    #[test]
    fn the_side_requests_and_the_commands_stand_where_the_recording_has_them() {
        let (_, body) = played(Case::WebSearch, false);
        assert_eq!(
            events_in(&body),
            [
                "user_prompt",
                "api_request generate_session_title",
                "api_request repl_main_thread",
                "tool_decision WebSearch",
                "api_request web_search_tool",
                "tool_result WebSearch",
                "api_request repl_main_thread",
                "api_request prompt_suggestion",
                "user_prompt /exit 5",
            ]
        );
        let (_, body) = played(Case::WebSearch, true);
        assert_eq!(
            events_in(&body),
            [
                "user_prompt",
                "api_request sdk",
                "tool_decision WebSearch",
                "api_request web_search_tool",
                "tool_result WebSearch",
                "api_request sdk",
            ]
        );
        let (_, body) = played(Case::Compaction, false);
        assert_eq!(
            events_in(&body),
            [
                "user_prompt",
                "api_request generate_session_title",
                "api_request repl_main_thread",
                "api_request prompt_suggestion",
                "user_prompt /compact 8",
                "api_request compact",
                "user_prompt /exit 5",
            ]
        );
        let (_, body) = played(Case::Clear, false);
        assert_eq!(
            events_in(&body),
            [
                "user_prompt",
                "api_request generate_session_title",
                "api_request repl_main_thread",
                "api_request prompt_suggestion",
                "user_prompt /clear 6",
                "user_prompt",
                "api_request generate_session_title",
                "api_request repl_main_thread",
                "api_request prompt_suggestion",
                "user_prompt /exit 5",
            ]
        );
        // The compaction names the prompt of its command.
        let prompts: Vec<String> = records(&played(Case::Compaction, false).1)
            .iter()
            .map(attributes)
            .filter(|(event, all)| {
                (event == "user_prompt"
                    && all
                        .iter()
                        .any(|(key, _, value)| key == "command_name" && value == "compact"))
                    || all
                        .iter()
                        .any(|(key, _, value)| key == "query_source" && value == "compact")
            })
            .map(|(_, all)| {
                all.iter()
                    .find(|(key, _, _)| key == "prompt.id")
                    .map(|(_, _, value)| value.to_string())
                    .unwrap_or_default()
            })
            .collect();
        assert_eq!(prompts.len(), 2, "{prompts:?}");
        assert_eq!(prompts[0], prompts[1]);
    }

    /// One clock times every file of a process and its telemetry: the first line of a worker
    /// comes after the call of `Agent` that started it, no two lines of the process share a time,
    /// and the times of the records never go back while their sequence grows.
    #[test]
    fn one_clock_times_the_lines_of_a_session_and_its_worker_and_the_records() {
        for case in [Case::WorkerWaited, Case::WorkerBackground] {
            let scratch = Scratch::new();
            let mut run = Run::at("s1", Start::New, false, "/work/shop", "/home/dev/.claude");
            run.transcript = transcript_in(scratch.path(), &run.cwd, &run.session);
            let endpoint = Endpoint::parse("http://127.0.0.1:9/v1/logs")
                .unwrap_or_else(|why| panic!("the endpoint was refused: {why}"));
            let mut transcripts = Transcripts::new(Log::default(), true, &run);
            let mut telemetry = Telemetry::new(endpoint, false, Log::default());
            let points = case.points(&run);
            for fired in &points {
                let told = transcripts.point(fired.point, &fired.input);
                telemetry.tell(&told);
            }
            let body: Value =
                serde_json::from_str(&Telemetry::body(std::mem::take(&mut telemetry.held)).text())
                    .unwrap_or_default();
            let mut last = (0, 0);
            for record in records(&body) {
                let (_, all) = attributes(&record);
                let sequence = all
                    .iter()
                    .find(|(key, _, _)| key == "event.sequence")
                    .and_then(|(_, _, value)| value.as_u64())
                    .unwrap_or_default();
                let at: u128 = record["timeUnixNano"]
                    .as_str()
                    .and_then(|nanos| nanos.parse().ok())
                    .unwrap_or_default();
                assert!(
                    sequence > last.0 && at >= last.1,
                    "a record of {} goes back in time as its sequence grows: look at Transcripts::tick in crates/hive-testkit/src/fake/claude/transcript.rs. {record}",
                    case.name()
                );
                last = (sequence, at);
            }
            let read = |path: &std::path::Path| -> Vec<Value> {
                std::fs::read_to_string(path)
                    .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
                    .lines()
                    .map(|line| serde_json::from_str(line).unwrap_or_default())
                    .collect()
            };
            let main = std::path::PathBuf::from(&run.transcript);
            let lines = read(&main);
            let launch = lines
                .iter()
                .find(|line| line["message"]["content"][0]["name"] == "Agent")
                .unwrap_or_else(|| panic!("{} has no call of Agent", case.name()));
            let started = points
                .iter()
                .find(|fired| fired.point == "SubagentStart")
                .and_then(|fired| serde_json::from_str::<Value>(&fired.input).ok())
                .unwrap_or_default();
            let worker = read(&worker_file(
                &main,
                started["agent_id"].as_str().unwrap_or_default(),
            ));
            let time = |line: &Value| line["timestamp"].as_str().unwrap_or_default().to_owned();
            assert!(
                time(&worker[0]) > time(launch),
                "the first line of the worker of {} is not later than the call that started it: {} and {}",
                case.name(),
                time(&worker[0]),
                time(launch)
            );
            let times: Vec<String> = lines
                .iter()
                .chain(&worker)
                .map(time)
                .filter(|at| !at.is_empty())
                .collect();
            let distinct: BTreeSet<&String> = times.iter().collect();
            assert_eq!(
                distinct.len(),
                times.len(),
                "{} shares a time between lines: {times:?}",
                case.name()
            );
        }
    }
}
