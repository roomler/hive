//! One line of a transcript: its shape, and the facts of the shapes that the importer reads.
//!
//! A line is a JSON object. Its shape is its `type` and, where it has one, its `subtype`, as they
//! are written. The reader takes the keys that it names and nothing else, and reads no text of a
//! message: of the content of a `user` line it reads the `tool_use_id` of each `tool_result`, the
//! `permissionDecision` that the line or the result holds, and the worker that the result of a call
//! of `Agent` names, and of an `assistant` line its usage and the id and the tool of each
//! `tool_use`, with the type of worker that a call of `Agent` asks for and the type of the worker that
//! made the request, never what the model wrote. A key of a type other than the one that the reader
//! takes reads as absent, and a usage with a count that is no count reads as no usage, so that the
//! importer skips its request and says so. A reader never panics, whatever the bytes: [`read`] is
//! what the nightly fuzzing lane of block B23 runs.

use serde_json::{Map, Value};

/// Each key that the reader takes, by its path as a rule of the scrubber of the test kit names it
/// (a list marked `[]`), with the class under which the scrubber keeps what the reader needs of
/// it: a word of the harness kept (`keep`), an id, a time, a folder, a model or a tool replaced
/// in its form. A recording scrubbed by rules that name each of them with its class reads as the
/// harness wrote it, so the rules of a recording are held to this list.
pub const READ: &[(&str, &str)] = &[
    ("type", "keep"),
    ("subtype", "keep"),
    ("sessionId", "id"),
    ("uuid", "id"),
    ("timestamp", "time"),
    ("version", "keep"),
    ("cwd", "path"),
    ("agentId", "id"),
    ("promptId", "id"),
    ("turnPromptId", "id"),
    ("isSidechain", "keep"),
    ("requestSessionId", "id"),
    ("requestId", "id"),
    ("requestedModel", "model"),
    ("effort", "keep"),
    ("attributionAgent", "person"),
    ("thinkingDurationMs", "keep"),
    ("permissionMode", "keep"),
    ("isMeta", "keep"),
    ("origin.kind", "keep"),
    ("permissionDecision.decision", "keep"),
    ("message.model", "model"),
    ("message.content[].type", "keep"),
    ("message.content[].id", "id"),
    ("message.content[].name", "tool"),
    ("message.content[].tool_use_id", "id"),
    ("message.content[].input.subagent_type", "person"),
    ("toolUseResult.agentId", "id"),
    ("toolUseResult.status", "keep"),
    ("toolUseResult.agentType", "person"),
    ("message.usage.input_tokens", "keep"),
    ("message.usage.output_tokens", "keep"),
    ("message.usage.cache_read_input_tokens", "keep"),
    ("message.usage.cache_creation_input_tokens", "keep"),
    (
        "message.usage.cache_creation.ephemeral_5m_input_tokens",
        "keep",
    ),
    (
        "message.usage.cache_creation.ephemeral_1h_input_tokens",
        "keep",
    ),
    ("message.usage.server_tool_use.web_search_requests", "keep"),
    ("message.usage.server_tool_use.web_fetch_requests", "keep"),
    ("message.usage.service_tier", "keep"),
    ("message.usage.speed", "keep"),
    ("sessions[].type", "keep"),
    ("sessions[].id", "id"),
    ("sessions[].via", "keep"),
];

/// The shape of a line: its `type`, and its `subtype` where it has one, as written.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Shape {
    /// `type`.
    pub kind: String,
    /// `subtype`.
    pub subtype: Option<String>,
}

/// One line, as the importer reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Line {
    /// `assistant`: one block of the answer of a request.
    Assistant(Assistant),
    /// `user`: a prompt, or the results of calls.
    User(User),
    /// `derived-from`: the earlier sessions of the harness that the session came from, as of
    /// release 2.1.347.
    DerivedFrom {
        /// What every line names.
        envelope: Envelope,
        /// Each item of `sessions` of the type `claude_code_session` that names its `id` and its
        /// `via` as texts, in their order. Another item is left out.
        origins: Vec<Origin>,
    },
    /// `permission-mode`: the mode at the start of a session or after a change.
    PermissionMode {
        /// What every line names.
        envelope: Envelope,
        /// `permissionMode`, where it is a text.
        mode: Option<String>,
    },
    /// Any other shape, which the probe passes over or does not know.
    Other {
        /// The shape.
        shape: Shape,
        /// What every line names.
        envelope: Envelope,
    },
}

impl Line {
    /// The shape of the line.
    pub fn shape(&self) -> Shape {
        let plain = |kind: &str| Shape {
            kind: kind.to_owned(),
            subtype: None,
        };
        match self {
            Self::Assistant(_) => plain(ASSISTANT),
            Self::User(_) => plain(USER),
            Self::PermissionMode { .. } => plain(PERMISSION_MODE),
            Self::DerivedFrom { .. } => plain(DERIVED_FROM),
            Self::Other { shape, .. } => shape.clone(),
        }
    }

    /// What the line names, whatever its shape.
    pub fn envelope(&self) -> &Envelope {
        match self {
            Self::Assistant(assistant) => &assistant.envelope,
            Self::User(user) => &user.envelope,
            Self::PermissionMode { envelope, .. }
            | Self::DerivedFrom { envelope, .. }
            | Self::Other { envelope, .. } => envelope,
        }
    }
}

/// The `type` of an answer of the model.
const ASSISTANT: &str = "assistant";
/// The `type` of a prompt or of the results of calls.
const USER: &str = "user";
/// The `type` of a line of the mode of permissions.
const PERMISSION_MODE: &str = "permission-mode";

/// The `type` of a line of the lineage of a session.
const DERIVED_FROM: &str = "derived-from";

/// An earlier session of the harness that a `derived-from` line names.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Origin {
    /// `id`: the harness's id of the earlier session.
    pub session: String,
    /// `via`: how the session came from it, `fork`, `clear`, `compact` or another word.
    pub via: String,
}

/// What a line of any shape may name.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Envelope {
    /// `sessionId`, or `session_id` where a line names only that.
    pub session: Option<String>,
    /// `uuid`.
    pub uuid: Option<String>,
    /// `timestamp`, as written.
    pub timestamp: Option<String>,
    /// `version`: the version of the harness that wrote the line.
    pub version: Option<String>,
    /// `cwd`: the folder of the session, which reaches the ingest as a place seen and never as the
    /// text of an event.
    pub cwd: Option<String>,
    /// `agentId`: the worker of a line of a worker's file.
    pub worker: Option<String>,
    /// `promptId`.
    pub prompt: Option<String>,
    /// `isSidechain`.
    pub sidechain: bool,
    /// `requestSessionId`: the session whose request the line holds. A fork copies the history of
    /// the session that it came from into its own file under its own `sessionId`, and a copied
    /// `assistant` line names the session of the copied request here.
    pub request_session: Option<String>,
}

/// An `assistant` line.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Assistant {
    /// What every line names.
    pub envelope: Envelope,
    /// `requestId`.
    pub request: Option<String>,
    /// `message.model`.
    pub model: Option<String>,
    /// `message.usage`, or `None` where the line has none or one whose counts are no counts.
    pub usage: Option<Usage>,
    /// `requestedModel`.
    pub asked: Option<String>,
    /// `effort`.
    pub effort: Option<String>,
    /// `attributionAgent`: the type of the worker that made the request, in a worker's file.
    pub kind: Option<String>,
    /// `thinkingDurationMs`.
    pub thinking_ms: Option<u64>,
    /// The calls of tools that the line holds, each `tool_use` of `message.content` with its `id`
    /// and its `name`, in their order.
    pub calls: Vec<Call>,
}

/// A call of a tool, as an answer names it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Call {
    /// `id`: the harness's id of the call, which its result names as `tool_use_id`.
    pub id: String,
    /// `name`: the tool.
    pub tool: String,
    /// `input.subagent_type`: the type of worker that a call of `Agent` asks for, where the call
    /// names one as a text.
    pub kind: Option<String>,
}

/// The usage of a request, as the harness wrote it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Usage {
    /// `input_tokens`.
    pub input: u64,
    /// `output_tokens`.
    pub output: u64,
    /// `cache_read_input_tokens`.
    pub cache_read: u64,
    /// `cache_creation_input_tokens`: every write to the cache, whatever its lifetime.
    pub cache_write: u64,
    /// `cache_creation.ephemeral_5m_input_tokens`.
    pub cache_write_5m: Option<u64>,
    /// `cache_creation.ephemeral_1h_input_tokens`.
    pub cache_write_1h: Option<u64>,
    /// `server_tool_use`, each count by its key, as written, but a count that is null.
    pub server_uses: Vec<(String, u64)>,
    /// Whether a count of `server_tool_use` is null: a use of a tool of the server that nobody
    /// counted, so that the uses of the request are not reported (decision D32 of block B13).
    pub uses_unreported: bool,
    /// `service_tier`.
    pub service_tier: Option<String>,
    /// `speed`.
    pub speed: Option<String>,
}

/// A `user` line.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct User {
    /// What every line names.
    pub envelope: Envelope,
    /// `origin.kind`: `human`, `task-notification`, `plugin` or another word.
    pub origin: Option<String>,
    /// `permissionMode`.
    pub mode: Option<String>,
    /// `isMeta`.
    pub meta: bool,
    /// `turnPromptId`: the prompt of the turn that the line starts. The line with which the harness
    /// starts a turn names its own `promptId` here; a line of a command of the harness names none,
    /// and a fork's copy of a prompt of the session it came from names that session's prompt while
    /// its `promptId` names the fork's.
    pub turn_prompt: Option<String>,
    /// The results of calls that the line holds, in their order. A line that holds one is no
    /// prompt.
    pub results: Vec<CallResult>,
}

/// The result of one call, as far as the importer reads it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CallResult {
    /// `tool_use_id`, or `None` where the result names none.
    pub call: Option<String>,
    /// `permissionDecision.decision`, of the result, or of the line where the line holds this
    /// result alone.
    pub decision: Option<String>,
    /// The worker that `toolUseResult` of the line names, where the line holds this result alone
    /// and `toolUseResult` names an `agentId` as a text: the result of a call of `Agent`.
    pub launched: Option<Launched>,
}

/// The worker that the result of a call of `Agent` names.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Launched {
    /// `toolUseResult.agentId`: the harness's id of the worker.
    pub worker: String,
    /// `toolUseResult.status`: `completed` where the worker ran to its end before the result,
    /// `async_launched` where it runs on in the background, or another word.
    pub status: Option<String>,
    /// `toolUseResult.agentType`: the type of the worker, which a result of a worker that
    /// completed names.
    pub kind: Option<String>,
}

/// Why a line does not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotALine {
    /// It is no JSON object.
    NotAnObject,
    /// It has no `type` that is a text, or a `subtype` that is no text.
    NoShape,
}

/// Reads one line, without its `\n`. It never panics.
pub fn read(bytes: &[u8]) -> Result<Line, NotALine> {
    let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(bytes) else {
        return Err(NotALine::NotAnObject);
    };
    let Some(kind) = text(&fields, "type") else {
        return Err(NotALine::NoShape);
    };
    let subtype = match fields.get("subtype") {
        None | Some(Value::Null) => None,
        Some(Value::String(subtype)) => Some(subtype.clone()),
        Some(_) => return Err(NotALine::NoShape),
    };
    let envelope = envelope(&fields);
    if subtype.is_some() {
        let shape = Shape { kind, subtype };
        return Ok(Line::Other { shape, envelope });
    }
    Ok(match kind.as_str() {
        ASSISTANT => Line::Assistant(assistant(&fields, envelope)),
        USER => Line::User(user(&fields, envelope)),
        PERMISSION_MODE => Line::PermissionMode {
            mode: text(&fields, "permissionMode"),
            envelope,
        },
        DERIVED_FROM => Line::DerivedFrom {
            origins: origins(&fields),
            envelope,
        },
        _ => Line::Other {
            shape: Shape {
                kind,
                subtype: None,
            },
            envelope,
        },
    })
}

/// The text of a key, where it is one.
fn text(fields: &Map<String, Value>, key: &str) -> Option<String> {
    fields.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The truth of a key, where it is one, and false otherwise.
fn truth(fields: &Map<String, Value>, key: &str) -> bool {
    fields.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// The object of a key, where it is one.
fn object<'a>(fields: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    fields.get(key).and_then(Value::as_object)
}

fn envelope(fields: &Map<String, Value>) -> Envelope {
    Envelope {
        session: text(fields, "sessionId").or_else(|| text(fields, "session_id")),
        uuid: text(fields, "uuid"),
        timestamp: text(fields, "timestamp"),
        version: text(fields, "version"),
        cwd: text(fields, "cwd"),
        worker: text(fields, "agentId"),
        prompt: text(fields, "promptId"),
        sidechain: truth(fields, "isSidechain"),
        request_session: text(fields, "requestSessionId"),
    }
}

/// The earlier sessions of a `derived-from` line.
fn origins(fields: &Map<String, Value>) -> Vec<Origin> {
    fields
        .get("sessions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|item| text(item, "type").as_deref() == Some("claude_code_session"))
        .filter_map(|item| {
            Some(Origin {
                session: text(item, "id")?,
                via: text(item, "via")?,
            })
        })
        .collect()
}

/// The blocks of `message.content`, where it is a list.
fn blocks(message: Option<&Map<String, Value>>) -> impl Iterator<Item = &Map<String, Value>> {
    message
        .and_then(|message| message.get("content"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
}

fn assistant(fields: &Map<String, Value>, envelope: Envelope) -> Assistant {
    let message = object(fields, "message");
    let calls = blocks(message)
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_use"))
        .filter_map(|block| {
            Some(Call {
                id: text(block, "id")?,
                tool: text(block, "name")?,
                kind: object(block, "input").and_then(|input| text(input, "subagent_type")),
            })
        })
        .collect();
    Assistant {
        envelope,
        request: text(fields, "requestId"),
        model: message.and_then(|message| text(message, "model")),
        usage: message
            .and_then(|message| object(message, "usage"))
            .and_then(usage),
        asked: text(fields, "requestedModel"),
        effort: text(fields, "effort"),
        kind: text(fields, "attributionAgent"),
        thinking_ms: fields.get("thinkingDurationMs").and_then(Value::as_u64),
        calls,
    }
}

/// A count of a usage: absent or null reads as `absent`, as the API documents a count that it
/// does not give, and anything but a whole number from 0 reads as no count.
fn count(fields: &Map<String, Value>, key: &str, absent: Option<u64>) -> Result<Option<u64>, ()> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(absent),
        Some(value) => value.as_u64().map(Some).ok_or(()),
    }
}

/// A word of a usage: absent or null reads as none, and anything but a text as no usage.
fn word(fields: &Map<String, Value>, key: &str) -> Result<Option<String>, ()> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(word)) => Ok(Some(word.clone())),
        Some(_) => Err(()),
    }
}

fn usage(fields: &Map<String, Value>) -> Option<Usage> {
    let read = || -> Result<Usage, ()> {
        let need = |key| count(fields, key, None)?.ok_or(());
        let (cache_write_5m, cache_write_1h) = match fields.get("cache_creation") {
            None | Some(Value::Null) => (None, None),
            Some(Value::Object(split)) => (
                count(split, "ephemeral_5m_input_tokens", None)?,
                count(split, "ephemeral_1h_input_tokens", None)?,
            ),
            Some(_) => return Err(()),
        };
        let (server_uses, uses_unreported) = match fields.get("server_tool_use") {
            None | Some(Value::Null) => (Vec::new(), false),
            Some(Value::Object(uses)) => (
                uses.iter()
                    .filter(|(_, count)| !count.is_null())
                    .map(|(unit, count)| {
                        count.as_u64().map(|count| (unit.clone(), count)).ok_or(())
                    })
                    .collect::<Result<_, _>>()?,
                uses.values().any(Value::is_null),
            ),
            Some(_) => return Err(()),
        };
        Ok(Usage {
            input: need("input_tokens")?,
            output: need("output_tokens")?,
            cache_read: count(fields, "cache_read_input_tokens", Some(0))?.unwrap_or(0),
            cache_write: count(fields, "cache_creation_input_tokens", Some(0))?.unwrap_or(0),
            cache_write_5m,
            cache_write_1h,
            server_uses,
            uses_unreported,
            service_tier: word(fields, "service_tier")?,
            speed: word(fields, "speed")?,
        })
    };
    read().ok()
}

fn user(fields: &Map<String, Value>, envelope: Envelope) -> User {
    let message = object(fields, "message");
    let decision = |fields: &Map<String, Value>| {
        object(fields, "permissionDecision").and_then(|decided| text(decided, "decision"))
    };
    let mut results: Vec<CallResult> = blocks(message)
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_result"))
        .map(|block| CallResult {
            call: text(block, "tool_use_id"),
            decision: decision(block),
            launched: None,
        })
        .collect();
    if let [only] = results.as_mut_slice() {
        only.decision = only.decision.take().or_else(|| decision(fields));
        only.launched = object(fields, "toolUseResult").and_then(|result| {
            Some(Launched {
                worker: text(result, "agentId")?,
                status: text(result, "status"),
                kind: text(result, "agentType"),
            })
        });
    }
    User {
        envelope,
        origin: object(fields, "origin").and_then(|origin| text(origin, "kind")),
        mode: text(fields, "permissionMode"),
        meta: truth(fields, "isMeta"),
        turn_prompt: text(fields, "turnPromptId"),
        results,
    }
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;

    /// An invented assistant line in the recorded form of 2.1.332, with a thinking block, a call
    /// and the usage of its request.
    const ANSWER: &str = r#"{"parentUuid":"p-1","isSidechain":false,"message":{"model":"model-a","id":"msg_1","type":"message","role":"assistant","content":[{"type":"thinking","thinking":"a thought","signature":"s"},{"type":"tool_use","id":"toolu_1","name":"Read","input":{"file_path":"/work/notes.md"}}],"stop_reason":"tool_use","usage":{"input_tokens":2,"cache_creation_input_tokens":300,"cache_read_input_tokens":4000,"output_tokens":50,"server_tool_use":{"web_search_requests":1,"web_fetch_requests":0},"service_tier":"standard","cache_creation":{"ephemeral_1h_input_tokens":300,"ephemeral_5m_input_tokens":0},"inference_geo":"somewhere","speed":"standard","fallback_credit":null}},"thinkingDurationMs":360,"apiBlockIndex":0,"requestId":"req_1","requestedModel":"model-a","type":"assistant","uuid":"u-1","timestamp":"2030-01-07T08:00:02.033Z","effort":"medium","sessionId":"s-1","cwd":"/work","version":"2.1.332"}"#;

    #[test]
    fn an_assistant_line_of_2_1_332_reads_its_request_usage_and_calls() {
        let Ok(Line::Assistant(answer)) = read(ANSWER.as_bytes()) else {
            panic!("an answer reads");
        };
        assert_eq!(answer.request.as_deref(), Some("req_1"));
        assert_eq!(answer.model.as_deref(), Some("model-a"));
        assert_eq!(answer.asked.as_deref(), Some("model-a"));
        assert_eq!(answer.effort.as_deref(), Some("medium"));
        assert_eq!(answer.thinking_ms, Some(360));
        assert_eq!(
            answer.calls,
            vec![Call {
                id: "toolu_1".into(),
                tool: "Read".into(),
                kind: None,
            }]
        );
        assert_eq!(
            answer.usage,
            Some(Usage {
                input: 2,
                output: 50,
                cache_read: 4000,
                cache_write: 300,
                cache_write_5m: Some(0),
                cache_write_1h: Some(300),
                server_uses: vec![
                    ("web_fetch_requests".into(), 0),
                    ("web_search_requests".into(), 1)
                ],
                uses_unreported: false,
                service_tier: Some("standard".into()),
                speed: Some("standard".into()),
            })
        );
        let envelope = &answer.envelope;
        assert_eq!(envelope.session.as_deref(), Some("s-1"));
        assert_eq!(envelope.version.as_deref(), Some("2.1.332"));
        assert_eq!(envelope.cwd.as_deref(), Some("/work"));
        assert_eq!(
            envelope.timestamp.as_deref(),
            Some("2030-01-07T08:00:02.033Z")
        );
        assert!(!envelope.sidechain && envelope.worker.is_none() && envelope.prompt.is_none());
    }

    #[test]
    fn a_usage_whose_count_is_no_count_reads_as_no_usage() {
        for (from, to) in [
            (r#""input_tokens":2"#, r#""input_tokens":"2""#),
            (r#""input_tokens":2,"#, ""),
            (r#""output_tokens":50"#, r#""output_tokens":-1"#),
            (
                r#""cache_read_input_tokens":4000"#,
                r#""cache_read_input_tokens":4000.5"#,
            ),
            (r#""web_search_requests":1"#, r#""web_search_requests":{}"#),
            (r#""speed":"standard""#, r#""speed":2"#),
            (
                r#""ephemeral_1h_input_tokens":300"#,
                r#""ephemeral_1h_input_tokens":"300""#,
            ),
            (r#""input_tokens":2"#, r#""input_tokens":null"#),
        ] {
            let broken = ANSWER.replacen(from, to, 1);
            assert_ne!(broken, ANSWER, "{from}");
            let Ok(Line::Assistant(answer)) = read(broken.as_bytes()) else {
                panic!("{to}: the line still reads");
            };
            assert_eq!(answer.usage, None, "{to}");
            assert_eq!(answer.request.as_deref(), Some("req_1"), "{to}");
        }
        // A key of the usage that is absent where an older release wrote none reads as nothing.
        let older = ANSWER.replacen(r#""cache_read_input_tokens":4000,"#, "", 1);
        let Ok(Line::Assistant(answer)) = read(older.as_bytes()) else {
            panic!("an older answer reads");
        };
        assert_eq!(answer.usage.map(|usage| usage.cache_read), Some(0));
    }

    /// A count that is null, as the API documents a count that it does not give and as a proxy may
    /// write it, reads as the count that is absent: 0 for the reads and the writes of the cache and
    /// no split of a write. The request is read, never missed. A count of a use of a tool of the
    /// server that is null is no use and no count of none: a use that nobody counted, so the uses
    /// of the request are not reported (decision D32 of block B13).
    #[test]
    fn a_null_count_reads_as_the_absent_one() {
        let nulled = [
            ("cache_read_input_tokens", "4000"),
            ("cache_creation_input_tokens", "300"),
            ("ephemeral_1h_input_tokens", "300"),
            ("web_fetch_requests", "0"),
        ]
        .iter()
        .fold(ANSWER.to_owned(), |line, (key, count)| {
            line.replacen(&format!("\"{key}\":{count}"), &format!("\"{key}\":null"), 1)
        });
        assert_eq!(nulled.matches(":null").count(), 5, "{nulled}");
        let Ok(Line::Assistant(answer)) = read(nulled.as_bytes()) else {
            panic!("a line of null counts reads");
        };
        let usage = answer.usage.expect("a usage of null counts reads");
        assert_eq!(
            (
                usage.input,
                usage.output,
                usage.cache_read,
                usage.cache_write,
                usage.cache_write_5m,
                usage.cache_write_1h
            ),
            (2, 50, 0, 0, Some(0), None)
        );
        assert_eq!(usage.server_uses, [("web_search_requests".to_owned(), 1)]);
        assert!(
            usage.uses_unreported,
            "a null count of a use is a use not reported"
        );
        let counted = ANSWER.replacen(r#","web_fetch_requests":0"#, "", 1);
        assert_ne!(counted, ANSWER);
        let Ok(Line::Assistant(answer)) = read(counted.as_bytes()) else {
            panic!("a line with a count left out reads");
        };
        let usage = answer.usage.expect("a usage with a count left out reads");
        assert!(
            !usage.uses_unreported,
            "a count that is left out is no use, as before"
        );
    }

    #[test]
    fn a_result_line_of_2_1_332_reads_its_call_and_the_decision_of_the_line() {
        let line = r#"{"parentUuid":"p-2","isSidechain":false,"promptId":"prompt-1","type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_1","type":"tool_result","content":"what the file holds"}]},"uuid":"u-2","timestamp":"2030-01-07T08:00:03.146Z","toolUseResult":{"type":"text"},"permissionDecision":{"decision":"accept","source":"config","reasonType":"mode"},"sessionId":"s-1","cwd":"/work","version":"2.1.332"}"#;
        let Ok(Line::User(user)) = read(line.as_bytes()) else {
            panic!("a result reads");
        };
        assert_eq!(
            user.results,
            vec![CallResult {
                call: Some("toolu_1".into()),
                decision: Some("accept".into()),
                launched: None,
            }]
        );
        assert_eq!(user.envelope.prompt.as_deref(), Some("prompt-1"));
        assert!(user.origin.is_none() && user.mode.is_none() && !user.meta);
        // Two results and one decision of the line: the decision is of neither.
        let two = line.replacen(
            r#"[{"tool_use_id":"toolu_1","type":"tool_result","content":"what the file holds"}]"#,
            r#"[{"tool_use_id":"toolu_1","type":"tool_result","content":"a"},{"tool_use_id":"toolu_2","type":"tool_result","content":"b","permissionDecision":{"decision":"reject"}}]"#,
            1,
        );
        let Ok(Line::User(user)) = read(two.as_bytes()) else {
            panic!("two results read");
        };
        assert_eq!(
            user.results,
            vec![
                CallResult {
                    call: Some("toolu_1".into()),
                    decision: None,
                    launched: None,
                },
                CallResult {
                    call: Some("toolu_2".into()),
                    decision: Some("reject".into()),
                    launched: None,
                }
            ]
        );
    }

    #[test]
    fn a_prompt_line_of_2_1_332_reads_its_origin_mode_and_prompt() {
        let line = r#"{"parentUuid":null,"isSidechain":false,"promptId":"prompt-1","type":"user","message":{"role":"user","content":"Find the two places to change."},"uuid":"u-0","timestamp":"2030-01-07T08:00:00.635Z","permissionMode":"default","origin":{"kind":"human"},"sessionId":"s-1","cwd":"/work","version":"2.1.332"}"#;
        let Ok(Line::User(user)) = read(line.as_bytes()) else {
            panic!("a prompt reads");
        };
        assert_eq!(user.origin.as_deref(), Some("human"));
        assert_eq!(user.mode.as_deref(), Some("default"));
        assert!(user.results.is_empty() && !user.meta);
        let meta = line.replacen(r#""type":"user""#, r#""type":"user","isMeta":true"#, 1);
        let Ok(Line::User(user)) = read(meta.as_bytes()) else {
            panic!("a meta prompt reads");
        };
        assert!(user.meta);
    }

    #[test]
    fn a_lineage_line_of_2_1_347_reads_each_earlier_session_and_how() {
        let Ok(Line::DerivedFrom { origins, envelope }) = read(
            br#"{"type":"derived-from","v":1,"sessionId":"s-2","sessions":[{"type":"claude_code_session","id":"s-1","via":"clear"},{"type":"claude_code_session","id":"s-1","via":"compact"},{"type":"another_session","id":"s-0","via":"fork"},{"type":"claude_code_session","id":7,"via":"fork"},"s-9"]}"#,
        ) else {
            panic!("a lineage reads");
        };
        assert_eq!(envelope.session.as_deref(), Some("s-2"));
        assert_eq!(
            origins,
            [
                Origin {
                    session: "s-1".into(),
                    via: "clear".into()
                },
                Origin {
                    session: "s-1".into(),
                    via: "compact".into()
                }
            ]
        );
        let Ok(Line::DerivedFrom { origins, .. }) =
            read(br#"{"type":"derived-from","sessions":{}}"#)
        else {
            panic!("a lineage of no list reads");
        };
        assert!(origins.is_empty());
    }

    #[test]
    fn a_copied_line_names_the_session_of_its_request() {
        let line = read(
            br#"{"type":"assistant","sessionId":"s-2","requestSessionId":"s-1","requestId":"req_1"}"#,
        )
        .unwrap();
        assert_eq!(line.envelope().request_session.as_deref(), Some("s-1"));
        let line = read(br#"{"type":"assistant","sessionId":"s-2","requestId":"req_1"}"#).unwrap();
        assert_eq!(line.envelope().request_session, None);
    }

    #[test]
    fn the_lines_of_a_mode_and_of_other_shapes_read_their_shape() {
        let Ok(Line::PermissionMode { mode, envelope }) =
            read(br#"{"type":"permission-mode","permissionMode":"plan","sessionId":"s-1"}"#)
        else {
            panic!("a mode reads");
        };
        assert_eq!(
            (mode.as_deref(), envelope.session.as_deref()),
            (Some("plan"), Some("s-1"))
        );
        let Ok(line) = read(br#"{"type":"system","subtype":"turn_duration","durationMs":5}"#)
        else {
            panic!("a system line reads");
        };
        assert_eq!(
            line.shape(),
            Shape {
                kind: "system".into(),
                subtype: Some("turn_duration".into())
            }
        );
        // A subtype names the shape whatever the type, so a user line of a subtype is another
        // shape, which the probe does not know.
        let Ok(line) = read(br#"{"type":"user","subtype":"new"}"#) else {
            panic!("a user line of a subtype reads");
        };
        assert!(matches!(line, Line::Other { .. }), "{line:?}");
    }

    #[test]
    fn a_line_that_is_no_object_or_has_no_type_does_not_read() {
        for (bytes, why) in [
            (&b"not JSON"[..], NotALine::NotAnObject),
            (b"[1,2]", NotALine::NotAnObject),
            (b"\"user\"", NotALine::NotAnObject),
            (b"{\"type\":\"user\"", NotALine::NotAnObject),
            (b"", NotALine::NotAnObject),
            (b"{}", NotALine::NoShape),
            (b"{\"type\":7}", NotALine::NoShape),
            (b"{\"type\":\"system\",\"subtype\":[]}", NotALine::NoShape),
        ] {
            assert_eq!(read(bytes), Err(why), "{}", String::from_utf8_lossy(bytes));
        }
    }

    #[test]
    fn no_text_of_a_message_is_read() {
        let Ok(line) = read(ANSWER.as_bytes()) else {
            panic!("an answer reads");
        };
        let read = format!("{line:?}");
        for text in ["a thought", "/work/notes.md", "somewhere", "msg_1"] {
            assert!(!read.contains(text), "{text} was read: {read}");
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_line_of_any_bytes_reads_or_is_refused(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
            let _ = read(&bytes);
        }

        #[test]
        fn a_line_of_any_json_reads_or_is_refused(
            kind in proptest::option::of("[a-z-]{1,12}"),
            keys in proptest::collection::btree_map(
                proptest::sample::select(vec![
                    "subtype", "message", "usage", "permissionMode", "origin", "sessionId",
                    "requestId", "isMeta", "isSidechain", "timestamp", "promptId", "agentId",
                ]),
                prop_oneof![
                    Just(Value::Null),
                    any::<bool>().prop_map(Value::Bool),
                    any::<i64>().prop_map(Value::from),
                    "[ -~]{0,8}".prop_map(Value::String),
                    Just(serde_json::json!({"content": [{"type": "tool_result"}], "usage": {"input_tokens": 1}})),
                ],
                0..6,
            ),
        ) {
            let mut fields: Map<String, Value> = keys.into_iter().map(|(key, value)| (key.to_owned(), value)).collect();
            if let Some(kind) = kind {
                fields.insert("type".into(), Value::String(kind));
            }
            let bytes = serde_json::to_vec(&Value::Object(fields)).unwrap_or_default();
            let _ = read(&bytes);
        }
    }
}
