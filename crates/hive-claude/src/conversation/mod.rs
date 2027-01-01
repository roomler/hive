//! A line of a transcript of Claude Code for the person who reads the conversation: who said what.
//!
//! [`read`] takes one line and nothing else, by the rules of [`hive_adapter::Adapter::read_line`].
//! It knows the forms that the recordings under `crates/hive-claude/fixtures/transcripts/` hold,
//! and beside them two forms of a block that the API documents and no recording holds: an image,
//! and a thought that is kept without its text. A block of any other form is [`What::Unknown`] in
//! its place, and a line in which nothing is known is [`Line::Unknown`].
//!
//! | Line | What it gives |
//! |---|---|
//! | `assistant` | its blocks, of the agent, or of the harness where its mark says that no model answered |
//! | `user`, its results of calls | the result, and each image in it, of the tool |
//! | `user`, its text and its images | the words, of the one whom the line names |
//! | `user` with `isCompactSummary` | the compaction, with its summary |
//! | `user` of a command that the harness ran by itself | the command and what it printed, without the marks around them (`commanded.rs`) |
//! | `system`, `compact_boundary` | the compaction, with what started it |
//! | `system`, `local_command` | what a command printed, of the harness, or the command as it was typed, of nobody named |
//! | `system`, `stop_hook_summary` | what the hooks said at the end of a turn, or passed where they said nothing |
//! | `system` of a subtype that no recording holds, with a text | the text, as words of the harness |
//! | `attachment`, `queued_command` | the prompt that reached the agent while its turn ran, of the one whom the attachment names; where it holds no prompt, what the harness told the agent, of nobody named |
//! | `attachment` that somebody may have given, by the second rule below | what the harness told the agent of it, as words of the harness |
//! | a record of [`PASSED`], [`PASSED_ATTACHMENTS`] or `system` `turn_duration` | passed |
//! | a record that no recording holds, by the two rules below | passed |
//!
//! A release of the harness brings records of its own that no recording holds yet. Two rules tell
//! them from what was said, and what neither tells is not known and is said to be so:
//!
//! - **What was said stands in the chain of the conversation.** Each such line of the recordings has
//!   an id and names the line before it, and no other record does either. So a line of a type of its
//!   own that has neither, and no message and no content, is a record of the harness's own
//!   ([`CHAIN`]).
//! - **An attachment is what the harness lays into the context beside the messages**, so one that is
//!   not known is the harness's own as well, unless its name says that it may hold what somebody gave,
//!   as a file, an image or a prompt ([`GIVEN`]). Of such a one the harness keeps what it told the
//!   agent, and that is given. Where it keeps nothing of it, the line is not known.
//!
//! The census of the importer goes by no such rule: it names each shape that no recording holds.
//!
//! Each value is taken from the text of the line alone, so that one which does not read, as a text
//! that the harness cut within a surrogate pair, takes no other part of the line with it, and the
//! input of a call stays as the harness wrote it.

use std::fmt;

use hive_adapter::{By, Line, Raw, RawInput, Said, What, Whose};
use hive_core::event::tool::ToolOutcome;
use hive_core::id::ExternalId;
use hive_core::time::Timestamp;
use serde::de::{Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;

mod commanded;
mod handed;
mod title;

#[cfg(test)]
mod tests;

pub use handed::handed;
pub use title::{Title, title};

/// The types of the harness's own records, each with the reason why it is passed over: nobody said
/// it, or another line says it.
pub const PASSED: &[(&str, &str)] = &[
    ("agent-name", "a name of the session"),
    ("ai-title", "a title of the session"),
    ("api-request", "the settings of a request to the model"),
    (
        "api-request-blob",
        "a message as it was sent to the model, which has a line of its own",
    ),
    ("api-request-route", "the way that a request took"),
    (
        "api-request-shape",
        "the system prompt and the tools of a request",
    ),
    ("atis-latch", "a state of the harness"),
    (
        "bridge-session",
        "the link to a session elsewhere, with ids of the account",
    ),
    (
        "call-started",
        "the start of a call, which has a line of its own",
    ),
    ("cost-state", "the cost of the session so far"),
    (
        "data-flow-incomplete",
        "what the record of the tools and plugins left out, as codes",
    ),
    (
        "data-flow-records",
        "which tools and plugins the session touched",
    ),
    (
        "declined-call",
        "a call that was declined, whose result says so",
    ),
    (
        "derived-from",
        "the sessions that this one was derived from",
    ),
    ("file-history-delta", "a copy of a file"),
    ("file-history-snapshot", "the copies of files"),
    ("last-prompt", "the last prompt again"),
    ("mode", "a mode of the harness"),
    ("permission-mode", "the mode of permissions"),
    ("pr-link", "a pull request that the session names"),
    (
        "queue-operation",
        "a prompt that waits, which has a line of its own once the agent gets it",
    ),
    ("session-owner", "the ids of the account"),
    ("tools-used", "the names of the tools used"),
];

/// The kinds of an `attachment` that are passed over, each with its reason. What the harness lays
/// into the context of the agent by itself is no part of what was said.
pub const PASSED_ATTACHMENTS: &[(&str, &str)] = &[
    ("agent_listing_delta", "the workers on offer"),
    ("auto_mode_rules", "the rules of a mode"),
    ("command_permissions", "the tools that a command may use"),
    (
        "compact_file_reference",
        "a file that a compaction left out",
    ),
    ("credential_org", "the id of the organisation"),
    ("date", "the date"),
    ("deferred_tools_delta", "the tools on offer"),
    ("deferred_tools_record", "the tools on offer"),
    ("environment", "the system and the folder"),
    ("hook_cancelled", "a hook that was stopped"),
    ("instructions", "the files of instructions"),
    ("mcp_instructions_delta", "the instructions of servers"),
    ("model", "the name of the model"),
    ("plan_mode", "the rules of a mode"),
    ("prompt_snapshot", "the system prompt and the tools"),
    ("remote_session_change", "how a change names its session"),
    ("session_context", "the address of the account"),
    ("skill_listing", "the skills on offer"),
    ("total_tokens_reminder", "the tokens used so far"),
];

/// The fields of a line that was said, or that holds something which was. A record of a type that no
/// recording holds is the harness's own where it has none of them.
pub const CHAIN: &[&str] = &["uuid", "parentUuid", "message", "content", "attachment"];

/// What the name of a kind of attachment holds where the attachment may be what somebody gave: the
/// person, another agent, or a hook of the person's. One that no recording holds is never passed over
/// then.
pub const GIVEN: &[&str] = &[
    "audio", "command", "director", "document", "file", "folder", "hook", "image", "link", "mail",
    "mention", "message", "paste", "pdf", "prompt", "resource", "select", "url",
];

/// How many parts a line may hold. The recordings hold two at the most, and what a line gives stays
/// near its own size in memory where it holds no more of them than this. A line of more is not
/// known.
pub const MOST_PARTS: usize = 2_000;

/// The names of the fields that are read. Every other one is passed by and takes no memory.
const READ: &[&str] = &[
    "attachment",
    "commandRun",
    "compactMetadata",
    "content",
    "data",
    "hasOutput",
    "hookAdditionalContext",
    "hookErrors",
    "id",
    "input",
    "interrupted",
    "isApiErrorMessage",
    "isCompactSummary",
    "isMeta",
    "isSidechain",
    "is_error",
    "kind",
    "media_type",
    "message",
    "model",
    "name",
    "origin",
    "parentUuid",
    "preventedContinuation",
    "prompt",
    "rendered",
    "repeatsCompactSummary",
    "requestId",
    "role",
    "rowSource",
    "source",
    "source_uuid",
    "stopReason",
    "subtype",
    "text",
    "thinking",
    "timestamp",
    "toolDenialKind",
    "toolUseResult",
    "tool_name",
    "tool_use_id",
    "trigger",
    "type",
    "uuid",
];

/// The fields of an object that are read, each as its text in the line. One that stands twice counts
/// as it stands last, as the harness itself reads it.
#[derive(Default)]
struct Fields<'a>(Vec<(&'static str, &'a RawValue)>);

impl<'a> Fields<'a> {
    fn get(&self, key: &str) -> Option<&'a RawValue> {
        debug_assert!(READ.contains(&key), "{key} is named in READ");
        self.0
            .iter()
            .find_map(|(name, json)| (*name == key).then_some(*json))
    }

    fn set(&mut self, key: &str, json: &'a RawValue) {
        let Some(name) = READ.iter().copied().find(|name| *name == key) else {
            return;
        };
        match self.0.iter_mut().find(|(held, _)| *held == name) {
            Some(held) => held.1 = json,
            None => self.0.push((name, json)),
        }
    }
}

impl<'a> Deserialize<'a> for Fields<'a> {
    fn deserialize<D: Deserializer<'a>>(from: D) -> Result<Self, D::Error> {
        struct Object;

        impl<'a> Visitor<'a> for Object {
            type Value = Fields<'a>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'a>>(self, mut map: A) -> Result<Fields<'a>, A::Error> {
                let mut fields = Fields::default();
                while let Some(key) = map.next_key::<String>()? {
                    fields.set(&key, map.next_value()?);
                }
                Ok(fields)
            }
        }

        from.deserialize_map(Object)
    }
}

/// The parts of a list, each as its text in the line. A list of more than [`MOST_PARTS`] does not
/// read, and no more of it than that is ever held.
struct Parts<'a>(Vec<&'a RawValue>);

impl<'a> Deserialize<'a> for Parts<'a> {
    fn deserialize<D: Deserializer<'a>>(from: D) -> Result<Self, D::Error> {
        struct List;

        impl<'a> Visitor<'a> for List {
            type Value = Parts<'a>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_seq<A: SeqAccess<'a>>(self, mut list: A) -> Result<Parts<'a>, A::Error> {
                let mut parts = Vec::new();
                while let Some(part) = list.next_element()? {
                    if parts.len() == MOST_PARTS {
                        return Err(A::Error::custom("too many parts"));
                    }
                    parts.push(part);
                }
                Ok(Parts(parts))
            }
        }

        from.deserialize_seq(List)
    }
}

/// What the line `line` of a transcript of Claude Code is.
pub fn read(line: &[u8], whose: Whose) -> Line {
    if line.iter().all(u8::is_ascii_whitespace) {
        return Line::Passed;
    }
    let Ok(text) = std::str::from_utf8(line) else {
        return Line::NoJson;
    };
    let Some(fields) = value::<Fields<'_>>(text) else {
        return match value::<IgnoredAny>(text) {
            Some(_) => Line::Unknown { shape: None },
            None => Line::NoJson,
        };
    };
    let Some(kind) = string(&fields, "type") else {
        return Line::Unknown { shape: None };
    };
    if PASSED.iter().any(|(passed, _)| *passed == kind) {
        return Line::Passed;
    }
    let read = match kind.as_str() {
        "system" => system(&fields),
        // No release gives a subtype to a line of another type.
        _ if fields.get("subtype").is_some() => None,
        "assistant" => assistant(&fields, whose),
        "user" => user(&fields, whose),
        "attachment" => attachment(&fields),
        _ if is_name(&kind) && CHAIN.iter().all(|field| fields.get(field).is_none()) => {
            Some(Line::Passed)
        }
        _ => None,
    };
    read.unwrap_or_else(|| Line::Unknown {
        shape: Some(match second(&fields, &kind) {
            Some(second) => format!("{kind}:{second}"),
            None => kind,
        }),
    })
}

/// The second word by which a line of the type `kind` names its form, where it is a plain name: the
/// kind of an `attachment` and the `subtype` of a `system` line. Any other text of a line stays out
/// of its shape.
fn second(fields: &Fields<'_>, kind: &str) -> Option<String> {
    let second = match kind {
        "attachment" => string(&object(fields, "attachment")?, "type"),
        "system" => string(fields, "subtype"),
        _ => None,
    }?;
    is_name(&second).then_some(second)
}

/// Whether `word` is a plain name, as the harness gives one to a type.
fn is_name(word: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte);
    (1..=64).contains(&word.len()) && word.bytes().all(plain)
}

/// What was said in a line, and by whom, with the time and the request that the line states. `None`
/// where nothing of it is known, or where it holds more than [`MOST_PARTS`].
fn items(fields: &Fields<'_>, said: Vec<(By, What)>) -> Option<Line> {
    if said.len() > MOST_PARTS {
        return None;
    }
    if said
        .iter()
        .all(|(_, what)| matches!(what, What::Unknown { .. }))
    {
        return None;
    }
    let at: Option<Timestamp> = string(fields, "timestamp").and_then(|at| at.parse().ok());
    // Each part names the request, so one that is longer than an id may be is none.
    let request = string(fields, "requestId").filter(|id| ExternalId::from_reported(id).is_ok());
    Some(Line::Items(
        said.into_iter()
            .map(|(by, what)| Said {
                at,
                by,
                request: request.clone(),
                what,
            })
            .collect(),
    ))
}

fn assistant(fields: &Fields<'_>, whose: Whose) -> Option<Line> {
    let by = answerer(fields, whose);
    let said = blocks(content(fields, "assistant")?)?
        .into_iter()
        .map(|block| (by, block.read(answer)))
        .collect();
    items(fields, said)
}

/// Who gave an answer, by the marks of its line. The harness writes a line of its own in the form of
/// an answer, as for an error of the API: it marks it, or it names a model in angle brackets, which
/// no model is. A worker's answer in the file of its session is not that of the agent whose file it
/// is, and no word of [`By`] names a worker there.
fn answerer(fields: &Fields<'_>, whose: Whose) -> By {
    let model = object(fields, "message").and_then(|message| string(&message, "model"));
    let made = model.is_some_and(|model| model.starts_with('<') && model.ends_with('>'));
    if made || is(fields, "isApiErrorMessage", "true") {
        By::Harness
    } else if whose == Whose::Session && is(fields, "isSidechain", "true") {
        By::Unstated
    } else {
        By::Agent
    }
}

/// A block of an answer.
fn answer(kind: &str, block: &Fields<'_>) -> Option<What> {
    Some(match kind {
        "text" => What::Words(Raw::new(string(block, "text")?)),
        // The harness keeps an empty text where the model gave its thought in no words.
        "thinking" => What::Thinking(
            Some(string(block, "thinking")?)
                .filter(|thought| !thought.is_empty())
                .map(Raw::new),
        ),
        "redacted_thinking" => What::Thinking(None),
        "tool_use" => What::Call {
            call: optional(block, "id")?,
            tool: Raw::new(string(block, "name")?),
            input: RawInput::new(block.get("input")?),
        },
        _ => return None,
    })
}

fn user(fields: &Fields<'_>, whose: Whose) -> Option<Line> {
    if let Some(line) = commanded::user(fields, whose) {
        return Some(line);
    }
    let summary = is(fields, "isCompactSummary", "true");
    let giver = if summary {
        By::Harness
    } else {
        giver(fields, whose)
    };
    let blocks = blocks(content(fields, "user")?)?;
    let is_result = |block: &Block<'_>| block.kind.as_deref() == Some("tool_result");
    // What the line says of its result is of none of them where it holds two.
    let record = (blocks.iter().filter(|block| is_result(block)).count() == 1).then_some(fields);
    let mut said = Vec::new();
    for block in blocks {
        if is_result(&block) {
            match result(&block.fields, record) {
                Some(given) => said.extend(given.into_iter().map(|what| (By::Tool, what))),
                None => said.push((By::Tool, block.unknown())),
            }
        } else {
            said.push((giver, block.read(given)));
        }
        // Each result may hold as many parts again.
        if said.len() > MOST_PARTS {
            return None;
        }
    }
    if summary {
        said = compaction(said);
    }
    items(fields, said)
}

/// The summary of a compaction, whose texts are one, before whatever else its line holds.
fn compaction(said: Vec<(By, What)>) -> Vec<(By, What)> {
    let mut texts = Vec::new();
    let mut others = Vec::new();
    for (by, what) in said {
        match what {
            What::Words(text) => texts.push(text.as_str().to_owned()),
            what => others.push((by, what)),
        }
    }
    if !texts.is_empty() {
        let what = What::Compaction {
            trigger: None,
            text: Some(Raw::new(texts.join("\n"))),
        };
        others.insert(0, (By::Harness, what));
    }
    others
}

/// Who gave the prompt of a `user` line, as far as the line says so. Its text is never asked: any
/// text may stand in a prompt.
fn giver(fields: &Fields<'_>, whose: Whose) -> By {
    if is(fields, "isMeta", "true") {
        return By::Harness;
    }
    if !(is_absent(fields, "isMeta") || is(fields, "isMeta", "false")) {
        return By::Unstated;
    }
    if is_absent(fields, "origin") {
        // The first line of a file has a parent that is null, and in the file of a worker that is
        // the prompt which started it.
        let worker = whose == Whose::Worker || is(fields, "isSidechain", "true");
        return if worker && is(fields, "parentUuid", "null") {
            By::Caller
        } else {
            By::Unstated
        };
    }
    origin(fields)
}

/// Who gave what an object holds, by the kind of its origin and by nothing beside it. A prompt of another
/// session (`peer`) and one of a kind that no recording holds are of nobody named, and never the person's.
fn origin(fields: &Fields<'_>) -> By {
    let kind = object(fields, "origin").and_then(|origin| string(&origin, "kind"));
    match kind.as_deref() {
        Some("human") => By::Person,
        // The notice of a task that ended, which the harness writes.
        Some("task-notification") => By::Harness,
        _ => By::Unstated,
    }
}

/// A block of a prompt.
fn given(kind: &str, block: &Fields<'_>) -> Option<What> {
    match kind {
        "text" => Some(What::Words(Raw::new(string(block, "text")?))),
        "image" => image(block),
        _ => None,
    }
}

/// The result of a call, and then each part of it that is no text. Its texts are joined, each on a
/// line of its own, and a tool that it names, as a search for tools does, is one of them. `record`
/// is the line, where what it says of a result is of this one.
fn result(block: &Fields<'_>, record: Option<&Fields<'_>>) -> Option<Vec<What>> {
    let call = optional(block, "tool_use_id")?;
    let outcome = outcome(block, record)?;
    let parts = if is_absent(block, "content") {
        Vec::new()
    } else {
        blocks(block.get("content")?)?
    };
    let mut texts = Vec::new();
    let mut others = Vec::new();
    for part in parts {
        let what = part.read(|kind, part| match kind {
            "tool_reference" => Some(What::Words(Raw::new(string(part, "tool_name")?))),
            _ => given(kind, part),
        });
        match what {
            What::Words(text) => texts.push(text.as_str().to_owned()),
            what => others.push(what),
        }
    }
    let text = Raw::new(texts.join("\n"));
    others.insert(
        0,
        What::Result {
            call,
            outcome,
            text,
        },
    );
    Some(others)
}

/// How a call ended, by the marks of the harness and never by the words of the result, which may be
/// the tool's. An error that no mark explains is a failure.
fn outcome(block: &Fields<'_>, record: Option<&Fields<'_>>) -> Option<ToolOutcome> {
    let failed = is(block, "is_error", "true");
    if !(failed || is_absent(block, "is_error") || is(block, "is_error", "false")) {
        return None;
    }
    let cut_off = record
        .and_then(|record| object(record, "toolUseResult"))
        .is_some_and(|result| is(&result, "interrupted", "true"));
    let denial = record.and_then(|record| string(record, "toolDenialKind"));
    Some(match denial.as_deref() {
        _ if cut_off => ToolOutcome::Interrupted,
        Some("permission-rule" | "user-rejected") if failed => ToolOutcome::Refused,
        _ if failed => ToolOutcome::Failed,
        _ => ToolOutcome::Ok,
    })
}

/// An image whose data the line holds. One that stands elsewhere has another form.
fn image(block: &Fields<'_>) -> Option<What> {
    let source = object(block, "source")?;
    if string(&source, "type")? != "base64" {
        return None;
    }
    Some(What::Image {
        media: optional(&source, "media_type")?,
        bytes: string(&source, "data")?.len() as u64,
    })
}

fn system(fields: &Fields<'_>) -> Option<Line> {
    let mut by = By::Harness;
    let said = match string(fields, "subtype")?.as_str() {
        "compact_boundary" => {
            let trigger = if is_absent(fields, "compactMetadata") {
                None
            } else {
                optional(&object(fields, "compactMetadata")?, "trigger")?
            };
            vec![What::Compaction {
                trigger,
                text: None,
            }]
        }
        "local_command" => {
            // The line of what a command printed holds the record of its run. The line of the command
            // as it was typed holds none, and nor does it say who typed it.
            let content = string(fields, "content")?;
            let (text, is_printed) = commanded::system(&content).unwrap_or((content, false));
            if !is_printed && is_absent(fields, "commandRun") {
                by = By::Unstated;
            }
            vec![What::Words(Raw::new(text))]
        }
        "stop_hook_summary" => {
            let mut said = texts(fields, "hookErrors");
            said.append(&mut texts(fields, "hookAdditionalContext"));
            said.extend(stated(fields, "stopReason").map(words));
            // A hook that gave something or held the agent back, where the line does not say with
            // which words, is not passed over.
            let silent = ["preventedContinuation", "hasOutput"]
                .iter()
                .all(|flag| is_absent(fields, flag) || is(fields, flag, "false"));
            if said.is_empty() && silent {
                return Some(Line::Passed);
            }
            said
        }
        // How long a turn took.
        "turn_duration" => return Some(Line::Passed),
        // A line of this type is the harness's word to the person, whatever it is about.
        _ => {
            let text = string(fields, "content").filter(|text| !text.is_empty())?;
            vec![What::Words(Raw::new(text))]
        }
    };
    items(fields, said.into_iter().map(|what| (by, what)).collect())
}

/// The prompt of an attachment that came while a turn ran: its words and its images, of the one whom the
/// attachment names. `None` where it holds no prompt, or one of which nothing is known.
fn queued(fields: &Fields<'_>, attachment: &Fields<'_>) -> Option<Line> {
    let by = origin(attachment);
    let said: Vec<_> = blocks(attachment.get("prompt")?)?
        .into_iter()
        .map(|block| (by, block.read(given)))
        .collect();
    let empty = |what: &What| matches!(what, What::Words(words) if words.as_str().is_empty());
    if said.iter().all(|(_, what)| empty(what)) {
        return None;
    }
    items(fields, said)
}

fn attachment(fields: &Fields<'_>) -> Option<Line> {
    let attachment = object(fields, "attachment")?;
    let kind = string(&attachment, "type")?;
    if PASSED_ATTACHMENTS.iter().any(|(passed, _)| *passed == kind) {
        return Some(Line::Passed);
    }
    // A prompt that came while a turn ran has no `user` line: this one alone says it. The harness tells
    // the agent of it in words of its own, with the prompt among them, so those stand for it only where
    // the attachment does not hold the prompt itself, and are then of nobody named. Of any other that
    // somebody may have given it is the harness that tells the agent.
    let by = if kind == "queued_command" {
        if let Some(prompt) = queued(fields, &attachment) {
            return Some(prompt);
        }
        By::Unstated
    } else {
        let name = kind.to_ascii_lowercase();
        if is_name(&name) && !GIVEN.iter().any(|word| name.contains(word)) {
            return Some(Line::Passed);
        }
        By::Harness
    };
    let Parts(rendered) = value(fields.get("rendered")?.get())?;
    let said = rendered
        .into_iter()
        .map(|part| {
            let what = value::<Fields<'_>>(part.get())
                .and_then(|part| string(&part, "content"))
                .map_or_else(|| unknown(None, part), |text| What::Words(Raw::new(text)));
            (by, what)
        })
        .collect();
    items(fields, said)
}

/// A block of a content: its text in the line, its type, and its fields.
struct Block<'a> {
    json: &'a RawValue,
    kind: Option<String>,
    fields: Fields<'a>,
}

impl Block<'_> {
    /// What `form` makes of the block by its type, or that it is not known.
    fn read(&self, form: impl Fn(&str, &Fields<'_>) -> Option<What>) -> What {
        self.kind
            .as_deref()
            .and_then(|kind| form(kind, &self.fields))
            .unwrap_or_else(|| self.unknown())
    }

    fn unknown(&self) -> What {
        unknown(self.kind.clone(), self.json)
    }
}

fn unknown(shape: Option<String>, json: &RawValue) -> What {
    What::Unknown {
        shape,
        bytes: json.get().len() as u64,
    }
}

/// The content of the message of a line, which is one of the role `role`.
fn content<'a>(fields: &Fields<'a>, role: &str) -> Option<&'a RawValue> {
    let message = object(fields, "message")?;
    if optional(&message, "role")?.is_some_and(|named| named != role) {
        return None;
    }
    message.get("content")
}

/// The blocks of a content. A text alone is one block of text.
fn blocks(content: &RawValue) -> Option<Vec<Block<'_>>> {
    if content.get().starts_with('"') {
        return Some(vec![Block {
            json: content,
            kind: Some("text".to_owned()),
            fields: Fields(vec![("text", content)]),
        }]);
    }
    let Parts(blocks) = value(content.get())?;
    Some(
        blocks
            .into_iter()
            .map(|json| {
                let fields: Fields<'_> = value(json.get()).unwrap_or_default();
                Block {
                    json,
                    kind: string(&fields, "type"),
                    fields,
                }
            })
            .collect(),
    )
}

/// The value that `json` holds, where it is one of this form.
fn value<'a, T: Deserialize<'a>>(json: &'a str) -> Option<T> {
    serde_json::from_str(json).ok()
}

/// The object under `key`.
fn object<'a>(fields: &Fields<'a>, key: &str) -> Option<Fields<'a>> {
    value(fields.get(key)?.get())
}

/// The text under `key`.
fn string(fields: &Fields<'_>, key: &str) -> Option<String> {
    value(fields.get(key)?.get())
}

/// The text under `key`, where there is one: `Some(None)` where there is none, and `None` where
/// something else stands there.
fn optional(fields: &Fields<'_>, key: &str) -> Option<Option<String>> {
    fields.get(key).map_or(Some(None), |json| value(json.get()))
}

/// Whether the word `word` of JSON, `true`, `false` or `null`, stands under `key`.
fn is(fields: &Fields<'_>, key: &str, word: &str) -> bool {
    fields.get(key).is_some_and(|json| json.get() == word)
}

/// Whether nothing stands under `key`, or a null.
fn is_absent(fields: &Fields<'_>, key: &str) -> bool {
    fields.get(key).is_none_or(|json| json.get() == "null")
}

/// The words that a value is, or that it is not known.
fn words(json: &RawValue) -> What {
    value(json.get()).map_or_else(
        || unknown(None, json),
        |text: String| What::Words(Raw::new(text)),
    )
}

/// What stands under `key`, where it is no null and no empty text.
fn stated<'a>(fields: &Fields<'a>, key: &str) -> Option<&'a RawValue> {
    let json = fields.get(key)?;
    (!matches!(json.get(), "null" | "\"\"")).then_some(json)
}

/// Each text of the list under `key` that says something, which are none where nothing stands there.
fn texts(fields: &Fields<'_>, key: &str) -> Vec<What> {
    let Some(json) = stated(fields, key) else {
        return Vec::new();
    };
    let Some(Parts(texts)) = value(json.get()) else {
        return vec![unknown(None, json)];
    };
    texts
        .into_iter()
        .filter(|text| text.get() != "\"\"")
        .map(words)
        .collect()
}
