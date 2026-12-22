//! One log record of Claude Code read as one event of the harness: what it says, by the keys of
//! the page "Monitoring" of the harness's docs, and nothing more.
//!
//! A record names its event by `event.name`, with or without the prefix `claude_code.`, its session
//! by `session.id`, its worker by `agent_id` and its prompt by `prompt.id`. Every id is read
//! through `ExternalId::from_reported`, every name of a dial through `DialSetting::from_reported`,
//! and the name of an event that is not read through `ReportedName::from_reported`. A count is a
//! JSON number or a text of decimal digits, and a truth `boolValue` or the text `true` or
//! `false`, as [`super::otlp::Attributes`] reads them; a key that is read and holds a value of
//! another form skips its record as [`super::BAD_VALUE`], where a key that is absent says nothing.
//! Money is read from `cost_usd_micros`, an integer of millionths of a dollar, and only where a
//! record names none, from the text of `cost_usd` through `Money::from_dollars`, never through a
//! float.
//!
//! An `api_request` names the part of the harness that made the request in `query_source`, and
//! [`writer`] says by it which source writes the request (decisions D14 and D19 of block B13): a
//! request of the main thread, of the headless mode or of a worker is written by the transcript,
//! which holds its line, and a side request ([`SIDE`]), of which no transcript holds a line, by
//! telemetry, from its model, its tokens and its `speed`. The words of the main thread and of a
//! worker are known by how they start, so that a release that adds to them, as for a style of the
//! output, keeps them the transcript's; any other word that the table does not name is telemetry's,
//! and is counted. Block B13 keeps the table here, and decision D19 asks the nightly shapes of
//! block B24 to carry the words, so that a word new in a release is a finding of the night.
//!
//! No other key is read. The attributes that name the person, the account, the organisation, the
//! plan, the terminal or the machine, `user.*`, `organization.id`, `anthropic.plan`,
//! `terminal.type`, `host.*` and `workspace.host_paths`, are never read, and neither is any
//! attribute that holds text of a prompt, an answer, a command or a tool: of `command_name`, only
//! that a prompt names one is read.

use hive_adapter::{HarnessVersion, Skipped};
use hive_core::cost::Money;
use hive_core::id::{ExternalId, ReportedName};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;

use super::otlp::{Attributes, LogRecord};

/// What every record of a session says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Common {
    /// The harness's id of the session: `session.id`.
    pub session: ExternalId,
    /// The harness's id of the worker that the event is of: `agent_id`, where it is in a worker.
    pub worker: Option<ExternalId>,
    /// The harness's id of the prompt of the turn: `prompt.id`, where the record names one.
    pub prompt: Option<ExternalId>,
    /// The time of the event: `event.timestamp`, or the time of the record where it names none.
    pub at: Timestamp,
    /// The version of the harness: the resource's `service.version`.
    pub version: Option<HarnessVersion>,
}

/// One event of the harness, as the adapter reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reading {
    /// `api_request`: a request of a model completed.
    ApiRequest(ApiRequest),
    /// `api_refusal`: the model refused a request.
    ApiRefusal {
        /// `request_id`.
        request: ExternalId,
    },
    /// `tool_decision`: a call of a tool was let run or not.
    ToolDecision(ToolDecision),
    /// `tool_result`: a call of a tool ended.
    ToolResult(ToolResult),
    /// `user_prompt`: a turn started, or a command of the harness was given, where the record
    /// names a `command_name`.
    UserPrompt {
        /// Whether the prompt is a command of the harness, such as `/compact`, which starts no
        /// turn.
        command: bool,
    },
    /// An event that the adapter reads nothing of, by its name without the prefix.
    NotRead(ReportedName),
}

/// What `api_request` says that the transcript does not.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ApiRequest {
    /// `request_id`: the id of the request, which the transcript names too.
    pub request: ExternalId,
    /// `effort`, where it names one.
    pub effort: Option<DialSetting>,
    /// `duration_ms`.
    pub duration_ms: Option<u64>,
    /// `ttft_ms`: the time to the first token, from 2.1.268.
    pub first_token_ms: Option<u64>,
    /// The harness's own figure, in millionths of a dollar: `cost_usd_micros`, or the text of
    /// `cost_usd` where the record names no `cost_usd_micros`.
    pub cost_micros: Option<u64>,
    /// `query_source`: the part of the harness that made the request.
    pub source: Option<String>,
    /// `model`.
    pub model: Option<String>,
    /// The tokens of the request, by class.
    pub tokens: Tokens,
    /// `speed`, the harness's word.
    pub speed: Option<String>,
}

/// The tokens of a request, as `api_request` counts them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tokens {
    /// `input_tokens`.
    pub input: Option<u64>,
    /// `output_tokens`.
    pub output: Option<u64>,
    /// `cache_read_tokens`.
    pub cache_read: Option<u64>,
    /// `cache_creation_tokens`: every write to the cache, whatever its lifetime.
    pub cache_write: Option<u64>,
    /// `cache_creation_5m_tokens`.
    pub cache_write_5m: Option<u64>,
    /// `cache_creation_1h_tokens`.
    pub cache_write_1h: Option<u64>,
}

/// Which source writes a request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Writer {
    /// The transcript, which holds a line of the request.
    Transcript,
    /// Telemetry, since no transcript holds a line of the request. `known` is false for a word of
    /// `query_source` that the table does not name, which is written and counted.
    Telemetry {
        /// Whether the table names the word.
        known: bool,
    },
}

/// The words of `query_source` of the requests that a transcript holds a line of, as they stand:
/// the headless mode.
pub const OF_THE_TRANSCRIPT: [&str; 1] = ["sdk"];

/// The beginnings of the words of `query_source` of the requests that a transcript holds a line
/// of (decision D19 of block B13): the main thread, `repl_main_thread` and whatever a release puts
/// after it, as it names a style of the output there, and a worker, `agent:` and its role, whose
/// request the worker's transcript holds.
pub const OF_THE_TRANSCRIPT_BY_START: [&str; 2] = ["repl_main_thread", "agent:"];

/// The words of `query_source` of the side requests, of which no transcript holds a line. Release
/// 2.1.347 writes the title of a session, a suggestion of a prompt, a search of the web and a
/// compaction. Release 2.1.354 adds the check of the quota, which an interactive session and one in
/// the background make at their start, and the namer and the classifier of a session in the
/// background. A release that adds one adds it here with its fixture.
pub const SIDE: [&str; 7] = [
    "generate_session_title",
    "prompt_suggestion",
    "web_search_tool",
    "compact",
    // As of release 2.1.354.
    "quota_check",
    "agent_namer",
    "agent_classifier",
];

/// The words of the side requests whose uses telemetry cannot name (decision D18 of block B13): a
/// search of the web, whose fee stands on no record that telemetry reads. Telemetry writes such a
/// request with uses that are not reported, so that its cost is unknown, and so it writes a request
/// of every word that the table does not name ([`uses_reported`]). The others use no tool of a
/// server.
pub const USES_UNREPORTED: [&str; 1] = ["web_search_tool"];

/// Whether telemetry names every use of a side request of `query_source` `source`: not for a word
/// of [`USES_UNREPORTED`], and not for a word that the table does not name.
pub fn uses_reported(source: Option<&str>) -> bool {
    source.is_some_and(|word| SIDE.contains(&word) && !USES_UNREPORTED.contains(&word))
}

/// Which source writes a request of `query_source` `source`. A record that names none is of a
/// release before `query_source`, and its request is the transcript's, as decision D1 had it. A
/// word that [`OF_THE_TRANSCRIPT`] names, or that starts as [`OF_THE_TRANSCRIPT_BY_START`] says, is
/// the transcript's; any other is telemetry's, known where [`SIDE`] names it.
pub fn writer(source: Option<&str>) -> Writer {
    match source {
        None => Writer::Transcript,
        Some(word)
            if OF_THE_TRANSCRIPT.contains(&word)
                || OF_THE_TRANSCRIPT_BY_START
                    .iter()
                    .any(|start| word.starts_with(start)) =>
        {
            Writer::Transcript
        }
        Some(word) => Writer::Telemetry {
            known: SIDE.contains(&word),
        },
    }
}

/// What `tool_decision` says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ToolDecision {
    /// `tool_use_id`, the id that the hooks name the call by.
    pub call: ExternalId,
    /// `tool_name`.
    pub tool: ExternalId,
    /// Whether `decision` is `accept`.
    pub accepted: bool,
}

/// What `tool_result` says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ToolResult {
    /// `tool_use_id`.
    pub call: ExternalId,
    /// `tool_name`.
    pub tool: ExternalId,
    /// `success`.
    pub success: Option<bool>,
    /// `duration_ms`.
    pub duration_ms: Option<u64>,
    /// `tool_result_size_bytes`.
    pub result_bytes: Option<u64>,
}

/// The names of the events that the adapter reads, as `event.name` gives them.
pub const READ: [&str; 5] = [
    "api_request",
    "api_refusal",
    "tool_decision",
    "tool_result",
    "user_prompt",
];

/// The prefix that a release may put before the name of an event (assumption A1 of the design).
pub const PREFIX: &str = "claude_code.";

/// The name that telemetry gives every tool of an MCP server, which names no tool.
pub const MCP_TOOL: &str = "mcp_tool";

/// Reads one record of a resource. A record that names no session gives
/// [`super::NO_SESSION`], and one with no time [`super::NO_TIME`]. An event that the adapter does
/// not read is [`Reading::NotRead`], by its name; a record that names no event is not read either.
pub fn read(resource: &Attributes, record: &LogRecord) -> Result<(Common, Reading), Skipped> {
    let attributes = &record.attributes;
    let common = common(resource, record)?;
    let name = attributes.text("event.name").unwrap_or_default();
    let name = name.strip_prefix(PREFIX).unwrap_or(name);
    let reading = match name {
        "api_request" => Reading::ApiRequest(ApiRequest {
            request: id(attributes, "request_id", REQUEST)?,
            effort: attributes
                .text("effort")
                .and_then(|effort| DialSetting::from_reported(effort).ok()),
            duration_ms: count(attributes, "duration_ms")?,
            first_token_ms: count(attributes, "ttft_ms")?,
            cost_micros: cost(attributes)?,
            source: attributes.text("query_source").map(str::to_owned),
            model: attributes.text("model").map(str::to_owned),
            tokens: Tokens {
                input: count(attributes, "input_tokens")?,
                output: count(attributes, "output_tokens")?,
                cache_read: count(attributes, "cache_read_tokens")?,
                cache_write: count(attributes, "cache_creation_tokens")?,
                cache_write_5m: count(attributes, "cache_creation_5m_tokens")?,
                cache_write_1h: count(attributes, "cache_creation_1h_tokens")?,
            },
            speed: attributes.text("speed").map(str::to_owned),
        }),
        "api_refusal" => Reading::ApiRefusal {
            request: id(attributes, "request_id", REQUEST)?,
        },
        "tool_decision" => {
            let accepted = match attributes.text("decision") {
                Some("accept") => true,
                Some("reject") => false,
                _ => return Err(super::NOT_A_DECISION),
            };
            Reading::ToolDecision(ToolDecision {
                call: id(attributes, "tool_use_id", CALL)?,
                tool: tool(attributes)?,
                accepted,
            })
        }
        "tool_result" => Reading::ToolResult(ToolResult {
            call: id(attributes, "tool_use_id", CALL)?,
            tool: tool(attributes)?,
            success: truth(attributes, "success")?,
            duration_ms: count(attributes, "duration_ms")?,
            result_bytes: count(attributes, "tool_result_size_bytes")?,
        }),
        "user_prompt" => Reading::UserPrompt {
            command: attributes.0.contains_key("command_name"),
        },
        other => Reading::NotRead(ReportedName::from_reported(other).ok_or(super::NO_EVENT)?),
    };
    Ok((common, reading))
}

/// What a request's id is, for the skip of a bad one.
const REQUEST: &str = "the harness's id of a request";

/// What a call's id is, for the skip of a bad one.
const CALL: &str = "the harness's id of a call of a tool";

/// What every record of a session says, or why it says too little.
fn common(resource: &Attributes, record: &LogRecord) -> Result<Common, Skipped> {
    let attributes = &record.attributes;
    let session = attributes.text("session.id").ok_or(super::NO_SESSION)?;
    let session = ExternalId::from_reported(session).map_err(|_| Skipped::BadId {
        what: "the harness's id of the session",
    })?;
    let at = match attributes.0.get("event.timestamp") {
        Some(_) => attributes
            .text("event.timestamp")
            .and_then(|text| text.parse::<Timestamp>().ok())
            .ok_or(super::BAD_VALUE)?,
        None => record
            .time_unix_nano
            .and_then(|nanos| i64::try_from(nanos / 1_000_000).ok())
            .and_then(|millis| Timestamp::from_unix_millis(millis).ok())
            .ok_or(super::NO_TIME)?,
    };
    let worker = optional(attributes, "agent_id", "the harness's id of a sub-agent")?;
    let prompt = optional(attributes, "prompt.id", "the harness's id of a prompt")?;
    let version = resource
        .text("service.version")
        .and_then(|version| HarnessVersion::from_reported(version).ok());
    Ok(Common {
        session,
        worker,
        prompt,
        at,
        version,
    })
}

/// The id of a key that the event needs: [`super::NO_ID`] where the record names none.
fn id(attributes: &Attributes, key: &str, what: &'static str) -> Result<ExternalId, Skipped> {
    let text = attributes.text(key).ok_or(super::NO_ID)?;
    ExternalId::from_reported(text).map_err(|_| Skipped::BadId { what })
}

/// The id of a key that a record may leave out.
fn optional(
    attributes: &Attributes,
    key: &str,
    what: &'static str,
) -> Result<Option<ExternalId>, Skipped> {
    attributes
        .text(key)
        .map(|text| ExternalId::from_reported(text).map_err(|_| Skipped::BadId { what }))
        .transpose()
}

/// The tool of a call, or [`super::NO_TOOL`] where the record names none, or names `mcp_tool`.
fn tool(attributes: &Attributes) -> Result<ExternalId, Skipped> {
    let name = attributes
        .text("tool_name")
        .filter(|name| *name != MCP_TOOL)
        .ok_or(super::NO_TOOL)?;
    ExternalId::from_reported(name).map_err(|_| Skipped::BadId {
        what: "the name of a tool",
    })
}

/// A count that a record may leave out: none where the key is absent, and the skip of the record
/// where it holds no count.
fn count(attributes: &Attributes, key: &str) -> Result<Option<u64>, Skipped> {
    if !attributes.0.contains_key(key) {
        return Ok(None);
    }
    attributes.count(key).map(Some).ok_or(super::BAD_VALUE)
}

/// A truth that a record may leave out: none where the key is absent, and the skip of the record
/// where it holds no truth.
fn truth(attributes: &Attributes, key: &str) -> Result<Option<bool>, Skipped> {
    if !attributes.0.contains_key(key) {
        return Ok(None);
    }
    attributes.truth(key).map(Some).ok_or(super::BAD_VALUE)
}

/// The harness's own figure of the cost of a request, in millionths of a dollar: from the integer
/// `cost_usd_micros`, or else from the text of `cost_usd` through `Money::from_dollars`. A figure
/// that is no amount of money skips the record.
fn cost(attributes: &Attributes) -> Result<Option<u64>, Skipped> {
    if attributes.0.contains_key("cost_usd_micros") {
        return count(attributes, "cost_usd_micros")?
            .map(|micros| Money::from_micros(micros).map(Money::micros))
            .transpose()
            .map_err(|_| super::BAD_VALUE);
    }
    if !attributes.0.contains_key("cost_usd") {
        return Ok(None);
    }
    attributes
        .number_text("cost_usd")
        .and_then(|text| Money::from_dollars(&text).ok())
        .map(|money| Some(money.micros()))
        .ok_or(super::BAD_VALUE)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::otlp::Value;
    use super::*;

    /// The time of the tests: 2030-01-01T00:00:00Z.
    const START_MS: i64 = 1_893_456_000_000;

    fn text(value: &str) -> Value {
        Value::Text(value.to_owned())
    }

    fn attributes(pairs: &[(&str, Value)]) -> Attributes {
        Attributes(
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.clone()))
                .collect::<BTreeMap<_, _>>(),
        )
    }

    fn resource() -> Attributes {
        attributes(&[
            ("service.name", text("claude-code")),
            ("service.version", text("2.1.400")),
        ])
    }

    /// A record of an event, with the attributes that every record has and those given.
    fn record(name: &str, more: &[(&str, Value)]) -> LogRecord {
        let mut pairs = vec![
            ("event.name", text(name)),
            ("event.timestamp", text("2030-01-01T00:00:01.250Z")),
            ("session.id", text("0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60")),
            ("prompt.id", text("5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36")),
        ];
        pairs.extend(more.iter().cloned());
        LogRecord {
            time_unix_nano: Some(1_893_456_000_000_000_000),
            attributes: attributes(&pairs),
        }
    }

    fn external(text: &str) -> ExternalId {
        ExternalId::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    fn reading(record: &LogRecord) -> Reading {
        read(&resource(), record)
            .unwrap_or_else(|skipped| panic!("{record:?} reads: {skipped:?}"))
            .1
    }

    #[test]
    fn every_record_names_its_session_prompt_time_and_version() {
        let (common, _) = read(&resource(), &record("user_prompt", &[]))
            .unwrap_or_else(|skipped| panic!("{skipped:?}"));
        assert_eq!(
            common.session,
            external("0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60")
        );
        assert_eq!(
            common.prompt,
            Some(external("5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36"))
        );
        assert_eq!(common.worker, None);
        assert_eq!(common.at.unix_millis(), START_MS + 1250, "event.timestamp");
        assert_eq!(
            common.version.as_ref().map(HarnessVersion::as_str),
            Some("2.1.400")
        );
        let mut worker = record("user_prompt", &[("agent_id", text("a3e81c0d29f4b6a71"))]);
        worker.attributes.0.remove("event.timestamp");
        let (common, _) =
            read(&Attributes::default(), &worker).unwrap_or_else(|skipped| panic!("{skipped:?}"));
        assert_eq!(common.worker, Some(external("a3e81c0d29f4b6a71")));
        assert_eq!(common.at.unix_millis(), START_MS, "the time of the record");
        assert_eq!(common.version, None);
    }

    #[test]
    fn a_record_with_no_session_or_no_time_or_a_bad_id_is_skipped() {
        let mut no_session = record("user_prompt", &[]);
        no_session.attributes.0.remove("session.id");
        assert_eq!(
            read(&resource(), &no_session),
            Err(super::super::NO_SESSION)
        );
        let mut no_time = record("user_prompt", &[]);
        no_time.attributes.0.remove("event.timestamp");
        no_time.time_unix_nano = None;
        assert_eq!(read(&resource(), &no_time), Err(super::super::NO_TIME));
        for (key, what) in [
            ("session.id", "the harness's id of the session"),
            ("agent_id", "the harness's id of a sub-agent"),
            ("prompt.id", "the harness's id of a prompt"),
        ] {
            let bad = record("user_prompt", &[(key, text(""))]);
            assert_eq!(
                read(&resource(), &bad),
                Err(Skipped::BadId { what }),
                "{key}"
            );
        }
    }

    #[test]
    fn an_api_request_reads_its_request_effort_times_and_cost() {
        let request = record(
            "claude_code.api_request",
            &[
                ("request_id", text("req_011CVqd2X8")),
                ("effort", text("high")),
                ("duration_ms", Value::Integer(5200)),
                ("ttft_ms", text("800")),
                ("cost_usd_micros", Value::Integer(12_346)),
                ("cost_usd", Value::Decimal("0.0123456".to_owned())),
                ("model", text("a-model")),
                ("speed", text("normal")),
                ("input_tokens", Value::Integer(12)),
            ],
        );
        let effort = DialSetting::from_reported("high").ok();
        assert_eq!(
            reading(&request),
            Reading::ApiRequest(ApiRequest {
                request: external("req_011CVqd2X8"),
                effort,
                duration_ms: Some(5200),
                first_token_ms: Some(800),
                cost_micros: Some(12_346),
                source: None,
                model: Some("a-model".to_owned()),
                tokens: Tokens {
                    input: Some(12),
                    ..Tokens::default()
                },
                speed: Some("normal".to_owned()),
            }),
            "the prefix claude_code. is read as no prefix"
        );
    }

    #[test]
    fn money_comes_from_the_integer_of_micros_or_the_text_of_dollars_never_a_float() {
        let cost = |pairs: &[(&str, Value)]| {
            let mut pairs = pairs.to_vec();
            pairs.push(("request_id", text("req_1")));
            match read(&resource(), &record("api_request", &pairs)).map(|read| read.1) {
                Ok(Reading::ApiRequest(request)) => Ok(request.cost_micros),
                Ok(other) => panic!("{other:?}"),
                Err(skipped) => Err(skipped),
            }
        };
        assert_eq!(
            cost(&[("cost_usd_micros", text("12346"))]),
            Ok(Some(12_346))
        );
        // 0.1 + 0.2 as floats is 0.30000000000000004; as text it is three tenths.
        assert_eq!(
            cost(&[("cost_usd", Value::Decimal("0.30000000000000004".to_owned()))]),
            Ok(Some(300_000))
        );
        assert_eq!(
            cost(&[("cost_usd", Value::Decimal("1.2345675".to_owned()))]),
            Ok(Some(1_234_568)),
            "rounded half up at the millionth, as Money::from_dollars rounds"
        );
        // As a float, 0.0001245 is a hair under it, and times a million it rounds to 124.
        assert_eq!(
            cost(&[("cost_usd", Value::Decimal("0.0001245".to_owned()))]),
            Ok(Some(125)),
            "a half of a millionth is rounded up from the text, not down from a float"
        );
        assert_eq!(
            cost(&[("cost_usd", Value::Decimal("5e-7".to_owned()))]),
            Ok(Some(1))
        );
        assert_eq!(cost(&[("cost_usd", text("0.5"))]), Ok(Some(500_000)));
        assert_eq!(
            cost(&[("cost_usd", Value::Decimal("-0.5".to_owned()))]),
            Err(super::super::BAD_VALUE)
        );
        assert_eq!(
            cost(&[("cost_usd", Value::Decimal("NaN".to_owned()))]),
            Err(super::super::BAD_VALUE)
        );
        assert_eq!(
            cost(&[
                ("cost_usd_micros", Value::Integer(-1)),
                ("cost_usd", Value::Decimal("0.5".to_owned()))
            ]),
            Err(super::super::BAD_VALUE),
            "a record that names the micros is read from them alone"
        );
        assert_eq!(cost(&[]), Ok(None));
    }

    #[test]
    fn a_count_a_time_or_a_truth_of_another_form_skips_its_record() {
        let skipped =
            |name: &str, pairs: &[(&str, Value)]| read(&resource(), &record(name, pairs)).err();
        let call = |pair: (&'static str, Value)| {
            vec![
                ("tool_use_id", text("toolu_01")),
                ("tool_name", text("Read")),
                pair,
            ]
        };
        for value in [
            text("4.5"),
            text("-3"),
            text(""),
            Value::Integer(-3),
            Value::Decimal("41.0".to_owned()),
            Value::Bool(true),
            Value::Other,
        ] {
            assert_eq!(
                skipped("tool_result", &call(("duration_ms", value.clone()))),
                Some(super::super::BAD_VALUE),
                "{value:?}"
            );
        }
        for value in [text("yes"), text("True"), Value::Integer(1), Value::Other] {
            assert_eq!(
                skipped("tool_result", &call(("success", value.clone()))),
                Some(super::super::BAD_VALUE),
                "{value:?}"
            );
        }
        for good in [
            ("duration_ms", text("41")),
            ("duration_ms", Value::Integer(41)),
            ("success", text("true")),
            ("success", Value::Bool(false)),
        ] {
            assert_eq!(
                skipped("tool_result", &call(good.clone())),
                None,
                "{good:?}"
            );
        }
        assert_eq!(
            skipped(
                "api_request",
                &[
                    ("request_id", text("req_1")),
                    ("input_tokens", text("many"))
                ]
            ),
            Some(super::super::BAD_VALUE)
        );
        assert_eq!(
            skipped("user_prompt", &[("event.timestamp", text("yesterday"))]),
            Some(super::super::BAD_VALUE),
            "a time that is named and does not read is not taken from the record instead"
        );
    }

    #[test]
    fn query_source_says_which_source_writes_a_request() {
        for word in [
            "repl_main_thread",
            "sdk",
            "agent:builtin:general-purpose",
            "agent:custom",
        ] {
            assert_eq!(writer(Some(word)), Writer::Transcript, "{word}");
        }
        assert_eq!(
            writer(None),
            Writer::Transcript,
            "a release before query_source"
        );
        for word in SIDE {
            assert_eq!(
                writer(Some(word)),
                Writer::Telemetry { known: true },
                "{word}"
            );
        }
        assert_eq!(
            writer(Some("a_new_source")),
            Writer::Telemetry { known: false }
        );
    }

    #[test]
    fn an_api_refusal_reads_its_request_and_a_request_needs_its_id() {
        assert_eq!(
            reading(&record("api_refusal", &[("request_id", text("req_2"))])),
            Reading::ApiRefusal {
                request: external("req_2")
            }
        );
        for name in ["api_request", "api_refusal"] {
            assert_eq!(
                read(&resource(), &record(name, &[])),
                Err(super::super::NO_ID)
            );
            assert_eq!(
                read(&resource(), &record(name, &[("request_id", text(""))])),
                Err(Skipped::BadId { what: REQUEST })
            );
        }
    }

    #[test]
    fn a_tool_decision_reads_accept_and_reject_and_nothing_else() {
        let decision = |word: Value| {
            record(
                "tool_decision",
                &[
                    ("tool_use_id", text("toolu_01")),
                    ("tool_name", text("Bash")),
                    ("decision", word),
                    ("source", text("config")),
                ],
            )
        };
        for (word, accepted) in [("accept", true), ("reject", false)] {
            assert_eq!(
                reading(&decision(text(word))),
                Reading::ToolDecision(ToolDecision {
                    call: external("toolu_01"),
                    tool: external("Bash"),
                    accepted,
                })
            );
        }
        for word in [text("Accept"), text("ask"), Value::Bool(true)] {
            assert_eq!(
                read(&resource(), &decision(word.clone())),
                Err(super::super::NOT_A_DECISION),
                "{word:?}"
            );
        }
    }

    #[test]
    fn a_tool_result_reads_its_call_success_and_duration() {
        let result = record(
            "tool_result",
            &[
                ("tool_use_id", text("toolu_01")),
                ("tool_name", text("Read")),
                ("success", text("false")),
                ("duration_ms", text("41")),
                ("error", text("the file does not exist")),
                ("tool_result_size_bytes", Value::Integer(2048)),
            ],
        );
        assert_eq!(
            reading(&result),
            Reading::ToolResult(ToolResult {
                call: external("toolu_01"),
                tool: external("Read"),
                success: Some(false),
                duration_ms: Some(41),
                result_bytes: Some(2048),
            })
        );
    }

    #[test]
    fn a_call_names_its_id_and_a_tool_other_than_mcp_tool() {
        for name in ["tool_decision", "tool_result"] {
            let call = |pairs: &[(&str, Value)]| {
                let mut pairs = pairs.to_vec();
                pairs.push(("decision", text("accept")));
                read(&resource(), &record(name, &pairs))
            };
            assert_eq!(
                call(&[("tool_name", text("Bash"))]),
                Err(super::super::NO_ID)
            );
            assert_eq!(
                call(&[("tool_use_id", text("toolu_01"))]),
                Err(super::super::NO_TOOL)
            );
            assert_eq!(
                call(&[
                    ("tool_use_id", text("toolu_01")),
                    ("tool_name", text(MCP_TOOL))
                ]),
                Err(super::super::NO_TOOL),
                "{name}: mcp_tool names no tool"
            );
            assert_eq!(
                call(&[("tool_use_id", text("toolu_01")), ("tool_name", text(""))]),
                Err(Skipped::BadId {
                    what: "the name of a tool"
                })
            );
        }
    }

    #[test]
    fn an_event_that_is_not_read_is_named_and_one_that_names_none_is_skipped() {
        for name in [
            "api_error",
            "compaction",
            "permission_mode_changed",
            "subagent_completed",
            "skill_activated",
            "api_retries_exhausted",
            "an_event_of_a_later_release",
        ] {
            let expected = ReportedName::from_reported(name).map(Reading::NotRead);
            assert_eq!(Some(reading(&record(name, &[]))), expected, "{name}");
            let prefixed = format!("{PREFIX}{name}");
            assert_eq!(
                Some(reading(&record(&prefixed, &[]))),
                expected,
                "{prefixed}"
            );
        }
        let mut nameless = record("user_prompt", &[]);
        nameless.attributes.0.remove("event.name");
        assert_eq!(read(&resource(), &nameless), Err(super::super::NO_EVENT));
        assert_eq!(
            read(&resource(), &record(PREFIX, &[])),
            Err(super::super::NO_EVENT)
        );
    }
}
