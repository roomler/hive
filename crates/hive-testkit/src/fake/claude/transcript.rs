//! The transcripts that a case writes, where `HIVE_FAKE_TRANSCRIPT` names a folder (`play.rs`).
//!
//! # Where
//!
//! The folder takes the place of `projects/` of the configuration folder. The transcript of a
//! session is `<session>.jsonl` in a folder named after the folder of the session, each character
//! that is no ASCII letter or digit written `-`, which its hooks name in `transcript_path`. The
//! transcript of a worker is `agent-<id>.jsonl` in `<session>/subagents/` beside it, which
//! `SubagentStop` names in `agent_transcript_path`. Where the variable is not set, the fake writes
//! no transcript, and the hooks name the files under `projects/` of the configuration folder.
//!
//! # The lines
//!
//! The lines follow the points of the session in the order in which the harness fires them, and
//! the lines of a point are written before its hooks run, so that a hook finds them in the file.
//! A file that is there already is written on, as a resumed session goes on in its file.
//!
//! | Point | Lines |
//! |---|---|
//! | the first line of a session's file in an interactive process | `mode` and `permission-mode` before it |
//! | `UserPromptSubmit` | the prompt, `user`, whose `origin.kind` is `human`, or `task-notification` where the prompt is the notice of a task |
//! | `PreToolUse` | the call, `assistant` with one `tool_use` and the `stop_reason` `tool_use`: in a request of its own after a line of `user`, and in the request of the line before after a call |
//! | `PostToolUse`, `PostToolUseFailure` | the result, `user` with one `tool_result`, its `toolUseResult` and its `permissionDecision` |
//! | `Interrupt` of a call that the person refused, `permission_denied` | the result of the call, an error that says so, refused before it ran, and the line of the interrupt, `user` with one `text` |
//! | any other `Interrupt` | where the session has calls of its own with no result, the result of each, an error that says the person stopped it, and the line of the interrupt |
//! | `Stop` | the answer, `assistant` with one `text` and `end_turn`, in a request of its own, and in an interactive session `system` `turn_duration` |
//! | `SubagentStart` | the prompt of the worker, in its file |
//! | `SubagentStop` of a worker with a type | the answer of the worker, in its file |
//!
//! The call and the result of a worker, whose input names its `agent_id`, go to its file. No other
//! point writes a line: a call refused without a question has no result, and an interrupt leaves
//! the calls of a worker open, as the worker goes on.
//!
//! # The shapes
//!
//! Each line of an interactive session holds the keys of its line in the transcript of release
//! [`RELEASE`] in `crates/hive-claude/fixtures/transcripts/`, an interactive session, in their
//! order, and names that release in `version`. A headless session, started with `-p`, writes the
//! headless shape of the recordings of release 2.1.347: no `mode` and `permission-mode` lines, a
//! prompt with `sentAtMs` and `rowSource` and no `origin`, no `session_id`, no
//! `serverClassifierRequest` and no `turn_duration` line.
//!
//! The recording of 2.1.332 holds no worker, no failed call and no refused call, and those of
//! 2.1.347 hold all three. A line of a worker holds `isSidechain` true and `agentId`, after
//! `promptId` on a line of `user` and after `isSidechain` on a line of `assistant`, and no
//! `session_id` and no key of the turn of a person, as the lines of the worker of 2.1.347 do. The
//! result of a failed call holds its error as its content and as its `toolUseResult`, and the keys
//! of its block in the order of the failed call of 2.1.347, `type`, `content`, `is_error` true and
//! `tool_use_id`. The result of a call of `Bash` or `PowerShell` that did not fail holds
//! `is_error` false at the end of its block and `sandboxed` false after its `toolUseResult`, as
//! those of 2.1.332 do. A call that asked (`PermissionRequest`) has the `permissionDecision` of a
//! person who allowed it once, and any other the decision of the mode. A call that the person
//! refused is written as the refused call of 2.1.347: its block as that of a failed call, with the
//! harness's words for a refusal, `toolUseResult` the text `User rejected tool use`,
//! `toolDenialKind` `user-rejected` and `toolDenialBeforeRun` true, no `permissionDecision`, and
//! the line of the interrupt after it, `[Request interrupted by user for tool use]`, with its
//! `rowSource`. No recording holds a call that an interrupt stopped: its result is composed from
//! that of the refused call, without `toolDenialKind` and `toolDenialBeforeRun`, with the
//! harness's words for a call cancelled, and the same line of the interrupt after it.
//!
//! # The values
//!
//! The values are invented. The prompt, the call and its result, the answer and the ids of
//! sessions, prompts, calls and workers are those of the inputs. The ids of lines, requests and
//! messages are named after the file, the start of the process and a number, as
//! `<stem>.<start>.line-<n>`, where `<stem>` is the name of the file without `.jsonl`, `<start>`
//! the word of the start that the ids of the hooks carry (`start`, `resume` or `fork`), and `<n>`
//! the number of the line in the file. A process that writes on in a file counts on from what the
//! file holds, its lines and its requests, so that no id stands twice in it. Where the files are
//! not written, the word of the start keeps the ids of a resumed process apart from those of the
//! process before it, as it keeps the ids of the hooks apart. A request that writes no line, a
//! side request below, is named after its kind and the number of lines of the file, as
//! `<stem>.<start>.title-<n>`.
//!
//! The times come from one clock of the process, for all its files, the session's and its
//! workers', and its telemetry: each line and each event of the telemetry that has no line takes
//! the next time, 100 ms after the one before it. The clock of a new session starts at
//! 2030-01-07T08:00:00.000Z, and that of a resumed or forked one 90 minutes later, as the
//! `seconds_since_last_response` of its `SessionStart` says; where a file that the process writes
//! on holds a later line, the clock goes on after it. The fake reads no clock. A value that the
//! scrubber replaced with a word of its own in the recording of 2.1.332 stands as the findings of
//! the recording of 2.1.347 name it where they do, as `inference_geo` `global`, and else as the
//! fixture holds it, as `gitBranch`. A line that cannot be written is let go, and the debug file
//! of the session says so.
//!
//! # What the telemetry is told
//!
//! The same lines give the events that the telemetry of the session tells of (`telemetry.rs`),
//! with their ids and their times, whether the files are written or not. Beside them it is told
//! what writes no line, as the recording of 2.1.347 holds it:
//!
//! | Side request, its `query_source` | When |
//! |---|---|
//! | `generate_session_title` | after the first prompt of a session that an interactive process starts, or that `/clear` starts |
//! | `prompt_suggestion` | after the answer of each turn of an interactive session |
//! | `web_search_tool` | between the decision and the result of a call of `WebSearch` |
//! | `compact` | at `PostCompact` |
//!
//! and the commands that the person types, which start no turn: `/compact` at `PreCompact`, and
//! `/clear` and `/exit` at the `SessionEnd` that they give.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use hive_core::time::Timestamp;
use serde_json::Value;
use serde_json::value::RawValue;

use super::case::{MODEL, Run, Start};
use super::hooks::Log;
use super::json::{Json, Object, null};

/// The release of Claude Code whose transcript lines the fake writes.
pub const RELEASE: &str = "2.1.332";

/// The time at which the clock of a new session's process starts, 2030-01-07T08:00:00.000Z, in
/// milliseconds.
const FIRST_MS: i64 = 1_894_003_200_000;

/// How much later the clock of a resumed or forked session's process starts: the 90 minutes since
/// the last answer that its `SessionStart` names.
const LATER_MS: i64 = 5_400_000;

/// The time from one line or event of a process to the next, in milliseconds.
const STEP_MS: i64 = 100;

/// The word that the scrubber of the recording put in the place of a value.
const SCRUBBED: &str = "alder";

/// The harness's words for a call that the person refused, as its result and its `toolUseResult`.
const REFUSED: (&str, &str) = (
    "The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). STOP what you are doing and wait for the user to tell you how to proceed.",
    "User rejected tool use",
);

/// The harness's words for a call that an interrupt stopped.
const CANCELLED: &str = "The user doesn't want to take this action right now. STOP what you are doing and wait for the user to tell you how to proceed.";

/// The harness's line of an interrupt that stopped a call.
const INTERRUPTED: &str = "[Request interrupted by user for tool use]";

/// The input of a point, each key with the JSON text of its value.
type Input = BTreeMap<String, Box<RawValue>>;

/// What the lines of a point tell the telemetry of the session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Told {
    /// The time of its line, or of the event where it has none, in milliseconds since 1970.
    pub at: i64,
    /// The session.
    pub session: String,
    /// The `prompt_id` of the turn, or empty.
    pub prompt: String,
    /// The worker, by its id and its type, where the line is a worker's.
    pub agent: Option<(String, String)>,
    /// What happened.
    pub what: What,
}

/// What a point did, as the telemetry of the session tells it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum What {
    /// A prompt started a turn, on its line `line`, `length` characters long.
    Prompt { line: String, length: u64 },
    /// The person typed the built-in command `name`, which starts no turn.
    Command { name: &'static str },
    /// A request to the model started, on its first line, or, as a side request of the kind
    /// `side`, with no line.
    Request {
        request: String,
        model: String,
        effort: String,
        /// The `query_source` of a side request.
        side: Option<&'static str>,
    },
    /// A call was allowed or refused, by the source `source` of the harness's words.
    Decision {
        call: Called,
        accepted: bool,
        source: &'static str,
        mode: String,
    },
    /// A call that ran ended.
    Result {
        call: Called,
        success: bool,
        duration_ms: u64,
        /// The size of its result, where it did not fail.
        result_bytes: Option<u64>,
        source: &'static str,
    },
}

/// A call, as the telemetry names it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Called {
    /// Its `tool_use_id`.
    pub id: String,
    /// Its tool.
    pub tool: String,
    /// The request of its line.
    pub request: String,
    /// The model of its request.
    pub model: String,
    /// The size of its input.
    pub input_bytes: u64,
}

/// The transcripts of one process: its files, its clock, and the calls that have no result yet.
pub struct Transcripts {
    log: Log,
    /// Whether the lines go to their files, or are only counted for the telemetry.
    write: bool,
    /// The word of the start of the process, which the ids of its lines and requests carry.
    start: &'static str,
    headless: bool,
    /// The time of the next line or event of the process, in milliseconds.
    clock: i64,
    /// Whether the harness asks for a title of the session after its next prompt.
    untitled: bool,
    files: BTreeMap<PathBuf, File>,
    calls: Vec<Call>,
}

/// One file, as this process writes it.
struct File {
    /// The name of the file without `.jsonl`, which the ids of its lines start with.
    stem: String,
    /// The lines in it.
    lines: u64,
    /// The `uuid` of its last line.
    parent: Option<String>,
    /// Whether the process wrote a line in it.
    written: bool,
    /// Whether its last line is a line of `user`, after which a call starts a request.
    after_user: bool,
    /// The request of its last line of `assistant`, its message and the number of its blocks.
    request: Option<(String, String, u64)>,
    /// The requests in it.
    requests: u64,
    /// The turns that this process started in it.
    turns: u64,
    /// The number of the line of the prompt of the turn, and its time.
    turn_from: (u64, i64),
    /// The model of the last input that named one.
    model: Option<String>,
}

impl File {
    /// The file at `path`, with what it holds where `read`: its lines, the `uuid` of its last, its
    /// requests, and the time of its last line that has one.
    fn open(path: &Path, read: bool) -> (Self, Option<i64>) {
        let before = if read {
            fs::read_to_string(path).unwrap_or_default()
        } else {
            String::new()
        };
        let lines: Vec<Value> = before
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).unwrap_or_default())
            .collect();
        let parent = lines
            .iter()
            .rev()
            .find_map(|line| line.get("uuid")?.as_str().map(str::to_owned));
        let requests: BTreeSet<&str> = lines
            .iter()
            .filter_map(|line| line.get("requestId")?.as_str())
            .collect();
        let last = lines.iter().rev().find_map(|line| {
            let at: Timestamp = line.get("timestamp")?.as_str()?.parse().ok()?;
            Some(at.unix_millis())
        });
        let count_of = count(lines.len());
        let file = Self {
            stem: path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default(),
            lines: count_of,
            parent,
            written: false,
            after_user: true,
            request: None,
            requests: count(requests.len()),
            turns: 0,
            turn_from: (count_of, 0),
            model: None,
        };
        (file, last)
    }
}

/// The next line of a file: its `uuid`, its parent, the number of lines before it, and its time.
struct Next {
    uuid: String,
    parent: Option<String>,
    number: u64,
    at: i64,
}

/// A call that has no result yet.
struct Call {
    file: PathBuf,
    called: Called,
    input: String,
    /// The `uuid` of the line of its `tool_use`.
    line: String,
    asked: bool,
    /// Whether the telemetry was told that it was allowed.
    decided: bool,
}

/// The text of the key `key` of an input, where it is a string.
fn text(input: &Input, key: &str) -> Option<String> {
    let value: Value = serde_json::from_str(input.get(key)?.get()).ok()?;
    value.as_str().map(str::to_owned)
}

/// The JSON text of the key `key` of an input.
fn raw(input: &Input, key: &str) -> Option<String> {
    input.get(key).map(|value| value.get().to_owned())
}

/// The length of a text, as a count.
fn count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// A time of the clock, as a line writes it.
fn time_of(at: i64) -> String {
    Timestamp::from_unix_millis(at)
        .map(|at| at.to_string())
        .unwrap_or_default()
}

/// The transcript of the worker `agent` of the session whose transcript is `main`.
pub fn worker_file(main: &Path, agent: &str) -> PathBuf {
    let stem = main.to_string_lossy();
    Path::new(stem.trim_end_matches(".jsonl"))
        .join("subagents")
        .join(format!("agent-{agent}.jsonl"))
}

/// The tokens of each request: those read and written fresh, those read from the cache and
/// written to it for an hour, and those of the answer. The telemetry names the same.
pub const TOKENS: (u64, u64, u64, u64) = (2, 4_000, 1_200, 60);

/// The usage of a request, the same on each of its lines.
fn usage() -> Object {
    let (input, read, written, output) = TOKENS;
    let pair = |first: (&str, u64), second: (&str, u64)| {
        Object::new()
            .with(first.0, first.1)
            .with(second.0, second.1)
    };
    let iteration = Object::new()
        .with("input_tokens", input)
        .with("output_tokens", output)
        .with("cache_read_input_tokens", read)
        .with("cache_creation_input_tokens", written)
        .with(
            "cache_creation",
            pair(
                ("ephemeral_5m_input_tokens", 0),
                ("ephemeral_1h_input_tokens", written),
            ),
        )
        .with("type", "message");
    Object::new()
        .with("input_tokens", input)
        .with("cache_creation_input_tokens", written)
        .with("cache_read_input_tokens", read)
        .with("output_tokens", output)
        .with(
            "output_tokens_details",
            Object::new().with("thinking_tokens", 0_u64),
        )
        .with(
            "server_tool_use",
            pair(("web_search_requests", 0), ("web_fetch_requests", 0)),
        )
        .with("service_tier", "standard")
        .with(
            "cache_creation",
            pair(
                ("ephemeral_1h_input_tokens", written),
                ("ephemeral_5m_input_tokens", 0),
            ),
        )
        .with("inference_geo", "global")
        .with("iterations", vec![Json::from(iteration)])
        .with("speed", "standard")
        .with("fallback_credit", null())
}

/// The id of the task that the notice of a task names between `<task-id>` and `</task-id>`.
fn task_of(notice: &str) -> String {
    notice
        .split_once("<task-id>")
        .and_then(|(_, rest)| rest.split_once("</task-id>"))
        .map(|(id, _)| id.to_owned())
        .unwrap_or_default()
}

/// The word that the id of a side request of the `query_source` `source` carries.
fn side_word(source: &str) -> &'static str {
    match source {
        "generate_session_title" => "title",
        "prompt_suggestion" => "suggestion",
        "web_search_tool" => "search",
        _ => "compact",
    }
}

/// The input of a point and the file that its lines go to: the session's, or its worker's.
struct Of<'a> {
    input: &'a Input,
    path: PathBuf,
    /// The worker, by its id and its type.
    agent: Option<(String, String)>,
    headless: bool,
}

impl Of<'_> {
    fn session(&self) -> String {
        text(self.input, "session_id").unwrap_or_default()
    }

    fn prompt(&self) -> String {
        text(self.input, "prompt_id").unwrap_or_default()
    }

    fn mode(&self) -> String {
        text(self.input, "permission_mode").unwrap_or_else(|| "default".to_owned())
    }

    fn told(&self, at: i64, what: What) -> Told {
        Told {
            at,
            session: self.session(),
            prompt: self.prompt(),
            agent: self.agent.clone(),
            what,
        }
    }

    /// The keys that open a line: its parent, whether it is a worker's, and on a line of `user`
    /// its `promptId`, each before the worker's `agentId`.
    fn head(&self, parent: Option<&String>, prompt: Option<String>) -> Object {
        let mut line = Object::new()
            .with("parentUuid", parent.map_or_else(null, Json::from))
            .with("isSidechain", self.agent.is_some());
        if let Some(prompt) = prompt {
            line.put("promptId", prompt);
        }
        if let Some((agent, _)) = &self.agent {
            line.put("agentId", agent);
        }
        line
    }

    /// The keys that close a line, after `session_id` where a line of the session of an
    /// interactive process holds it.
    fn tail(&self, mut line: Object, session_id: bool) -> Object {
        let session = self.session();
        if session_id && self.agent.is_none() && !self.headless {
            line.put("session_id", &session);
        }
        line.with("userType", "external")
            .with("entrypoint", "cli")
            .with("cwd", text(self.input, "cwd").unwrap_or_default())
            .with("sessionId", session)
            .with("version", RELEASE)
            .with("gitBranch", SCRUBBED)
            .with("dataFlowOn", true)
    }
}

impl Transcripts {
    /// The transcripts of the process of `run`, which writes its lines to their files where
    /// `write`, and says on `log` what it could not write.
    pub fn new(log: Log, write: bool, run: &Run) -> Self {
        let clock = if run.start == Start::New {
            FIRST_MS
        } else {
            FIRST_MS + LATER_MS
        };
        Self {
            log,
            write,
            start: run.start.label(),
            headless: run.headless,
            clock,
            untitled: false,
            files: BTreeMap::new(),
            calls: Vec::new(),
        }
    }

    /// Writes the lines of one point that the session fires, with its input, and gives what they
    /// tell the telemetry.
    pub fn point(&mut self, point: &str, input: &str) -> Vec<Told> {
        let Ok(input) = serde_json::from_str::<Input>(input) else {
            return Vec::new();
        };
        let Some(main) = text(&input, "transcript_path").map(PathBuf::from) else {
            return Vec::new();
        };
        let agent = text(&input, "agent_id")
            .filter(|agent| !agent.is_empty())
            .map(|agent| (agent, text(&input, "agent_type").unwrap_or_default()));
        let path = agent
            .as_ref()
            .map_or_else(|| main.clone(), |(agent, _)| worker_file(&main, agent));
        let of = Of {
            input: &input,
            path,
            agent,
            headless: self.headless,
        };
        let worker = of.agent.is_some();
        let reason = text(&input, "reason").unwrap_or_default();
        match point {
            "SessionStart" => {
                let source = text(&input, "source").unwrap_or_default();
                self.untitled = !self.headless && matches!(source.as_str(), "startup" | "clear");
                Vec::new()
            }
            "UserPromptSubmit" => {
                let mut told = vec![self.prompt(&of)];
                if std::mem::take(&mut self.untitled) {
                    told.push(self.side(&of, "generate_session_title"));
                }
                told
            }
            "PreToolUse" => self.call(&of).into_iter().collect(),
            "PermissionRequest" => {
                self.asked(&of);
                Vec::new()
            }
            "PermissionDenied" => self.denied(&of).into_iter().collect(),
            "Interrupt" if reason == "permission_denied" => self.refused(&of).into_iter().collect(),
            "Interrupt" => {
                self.interrupted(&of);
                Vec::new()
            }
            "PostToolUse" => self.result(&of, false),
            "PostToolUseFailure" => self.result(&of, true),
            "Stop" => {
                let mut told: Vec<Told> = self.answer(&of).into_iter().collect();
                if !self.headless {
                    told.push(self.side(&of, "prompt_suggestion"));
                }
                told
            }
            "PreCompact" => vec![self.command(&of, "compact")],
            "PostCompact" => vec![self.side(&of, "compact")],
            "SessionEnd" => match reason.as_str() {
                "clear" => vec![self.command(&of, "clear")],
                "prompt_input_exit" => vec![self.command(&of, "exit")],
                _ => Vec::new(),
            },
            "SubagentStart" if worker => {
                let told = self.launched(&of, &main).into_iter().collect();
                self.worker_prompt(&of);
                told
            }
            "SubagentStop" if of.agent.as_ref().is_some_and(|(_, kind)| !kind.is_empty()) => {
                self.worker_answer(&of).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// The file at `path`, read once where the lines are written. Where it holds a line later than
    /// the clock, the clock goes on after it.
    fn file(&mut self, path: &Path) -> &mut File {
        let write = self.write;
        let clock = &mut self.clock;
        self.files.entry(path.to_path_buf()).or_insert_with(|| {
            let (file, last) = File::open(path, write);
            if let Some(last) = last {
                *clock = (*clock).max(last.saturating_add(STEP_MS));
            }
            file
        })
    }

    /// The time of the next line or event of the process, in the file at `path`, which moves the
    /// clock on.
    fn tick(&mut self, path: &Path) -> i64 {
        self.file(path);
        let at = self.clock;
        self.clock = self.clock.saturating_add(STEP_MS);
        at
    }

    /// The next line of the file of `of`, after the lines that open a session's file where an
    /// interactive process writes its first line there.
    fn next(&mut self, of: &Of<'_>) -> Next {
        let session = of.session();
        let mode = of.mode();
        let opening = !self.headless && of.agent.is_none();
        let file = self.file(&of.path);
        let opens = opening && !file.written;
        file.written = true;
        if opens {
            let lines = [
                Object::new()
                    .with("type", "mode")
                    .with("mode", "normal")
                    .with("sessionId", &session),
                Object::new()
                    .with("type", "permission-mode")
                    .with("permissionMode", mode)
                    .with("sessionId", &session),
            ];
            for line in &lines {
                self.append(&of.path, line, None);
            }
        }
        let at = self.tick(&of.path);
        let start = self.start;
        let file = self.file(&of.path);
        Next {
            uuid: format!("{}.{start}.line-{}", file.stem, file.lines + 1),
            parent: file.parent.clone(),
            number: file.lines,
            at,
        }
    }

    /// Appends one line to the file at `path`, whose `uuid` is `uuid` where it has one.
    fn append(&mut self, path: &Path, line: &Object, uuid: Option<String>) {
        if self.write {
            let written = path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| OpenOptions::new().create(true).append(true).open(path))
                .and_then(|mut out| out.write_all(format!("{}\n", line.text()).as_bytes()));
            if let Err(error) = written {
                self.log.line(&format!(
                    "Transcript: a line of {} was not written: {error}",
                    path.display()
                ));
            }
        }
        let file = self.file(path);
        file.lines += 1;
        if uuid.is_some() {
            file.parent = uuid;
        }
    }

    /// Appends a line of `user`, after which a call starts a request of its own.
    fn user_line(&mut self, path: &Path, line: &Object, uuid: String) {
        self.append(path, line, Some(uuid));
        self.file(path).after_user = true;
    }

    /// The prompt of a person, or the notice of a task, that starts a turn.
    fn prompt(&mut self, of: &Of<'_>) -> Told {
        let next = self.next(of);
        let prompt = text(of.input, "prompt").unwrap_or_default();
        let prompt_id = of.prompt();
        let notice = prompt.starts_with("<task-notification>");
        let file = self.file(&of.path);
        file.turns += 1;
        file.turn_from = (next.number, next.at);
        let turns = file.turns;
        let mut line = of
            .head(next.parent.as_ref(), Some(prompt_id.clone()))
            .with("type", "user")
            .with(
                "message",
                Object::new()
                    .with("role", "user")
                    .with("content", prompt.as_str()),
            )
            .with("uuid", &next.uuid)
            .with("timestamp", time_of(next.at))
            .with("permissionMode", of.mode());
        if !self.headless {
            let origin = if notice {
                Object::new()
                    .with("kind", "task-notification")
                    .with("producer", "session-task")
                    .with("runId", task_of(&prompt))
            } else {
                Object::new().with("kind", "human")
            };
            line.put("origin", origin);
        }
        line.put("promptSource", SCRUBBED);
        if notice || self.headless {
            line.put("sentAtMs", u64::try_from(next.at).unwrap_or_default());
            line.put("rowSource", SCRUBBED);
        }
        line.put("turnOrigin", SCRUBBED);
        line.put("turnPromptId", &prompt_id);
        line.put(
            "turnPosition",
            Object::new()
                .with("promptIndex", 1_u64)
                .with("turnIndex", turns),
        );
        if notice {
            line.put("queueSkipAttachments", true);
        }
        let line = of.tail(line, false);
        self.user_line(&of.path, &line, next.uuid.clone());
        of.told(
            next.at,
            What::Prompt {
                line: next.uuid,
                length: count(prompt.chars().count()),
            },
        )
    }

    /// A command of the person, which starts no turn and writes no line.
    fn command(&mut self, of: &Of<'_>, name: &'static str) -> Told {
        let at = self.tick(&of.path);
        of.told(at, What::Command { name })
    }

    /// A request of the harness of the kind `source` that writes no line.
    fn side(&mut self, of: &Of<'_>, source: &'static str) -> Told {
        let at = self.tick(&of.path);
        let start = self.start;
        let file = self.file(&of.path);
        let request = format!("{}.{start}.{}-{}", file.stem, side_word(source), file.lines);
        let model = file.model.clone().unwrap_or_else(|| MODEL.0.to_owned());
        of.told(
            at,
            What::Request {
                request,
                model,
                effort: "medium".to_owned(),
                side: Some(source),
            },
        )
    }

    /// A line of `assistant` with `content`, which ends its message with `stop`: its `uuid`, its
    /// request and its model, and what it tells where it starts a request. A call after a call
    /// stays in the request of the line before it.
    fn assistant(
        &mut self,
        of: &Of<'_>,
        content: Json,
        stop: &str,
    ) -> (String, Called, Option<Told>) {
        let next = self.next(of);
        let named = text(of.input, "model");
        let start = self.start;
        let file = self.file(&of.path);
        if named.is_some() {
            file.model.clone_from(&named);
        }
        let model = file.model.clone().unwrap_or_else(|| MODEL.0.to_owned());
        let request = match file.request.take() {
            Some((id, message, blocks)) if stop == "tool_use" && !file.after_user => {
                (id, message, blocks + 1)
            }
            _ => {
                file.requests += 1;
                (
                    format!("{}.{start}.request-{}", file.stem, file.requests),
                    format!("{}.{start}.message-{}", file.stem, file.requests),
                    1,
                )
            }
        };
        file.request = Some(request.clone());
        file.after_user = false;
        let (request, message, block) = request;
        let effort = of
            .input
            .get("effort")
            .and_then(|effort| serde_json::from_str::<Value>(effort.get()).ok())
            .and_then(|effort| effort["level"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "medium".to_owned());
        let mut line = of.head(next.parent.as_ref(), None).with(
            "message",
            Object::new()
                .with("model", model.as_str())
                .with("id", message)
                .with("type", "message")
                .with("role", "assistant")
                .with("content", vec![content])
                .with("container", null())
                .with("stop_reason", stop)
                .with("stop_sequence", null())
                .with("stop_details", null())
                .with("usage", usage())
                .with("input_transformations", Vec::<Json>::new())
                .with("diagnostics", null())
                .with("context_management", null()),
        );
        if stop == "tool_use" {
            line.put("toolInputStreamMs", 40_u64);
        }
        if !self.headless {
            line.put("serverClassifierRequest", format!("{request}.classifier"));
        }
        let line = line
            .with("apiBlockIndex", block)
            .with("requestId", &request)
            .with("requestRef", format!("{request}.ref"))
            .with("requestedModel", model.as_str())
            .with("promptCacheRequested", SCRUBBED)
            .with("type", "assistant")
            .with("uuid", &next.uuid)
            .with("timestamp", time_of(next.at))
            .with("advisorModel", model.as_str())
            .with("effort", effort.as_str())
            .with("perTurnEffort", effort.as_str())
            .with("madeBy", SCRUBBED);
        let line = of.tail(line, true);
        self.append(&of.path, &line, Some(next.uuid.clone()));
        let told = (block == 1).then(|| {
            of.told(
                next.at,
                What::Request {
                    request: request.clone(),
                    model: model.clone(),
                    effort,
                    side: None,
                },
            )
        });
        let called = Called {
            id: String::new(),
            tool: String::new(),
            request,
            model,
            input_bytes: 0,
        };
        (next.uuid, called, told)
    }

    /// The call of a tool.
    fn call(&mut self, of: &Of<'_>) -> Option<Told> {
        let id = text(of.input, "tool_use_id").unwrap_or_default();
        let tool = text(of.input, "tool_name").unwrap_or_default();
        let input = raw(of.input, "tool_input").unwrap_or_else(|| "{}".to_owned());
        let content = Object::new()
            .with("type", "tool_use")
            .with("id", &id)
            .with("name", &tool)
            .with("input", Json::Raw(input.clone()))
            .with("caller", Object::new().with("type", "direct"));
        let (line, mut called, told) = self.assistant(of, content.into(), "tool_use");
        called.id = id;
        called.tool = tool;
        called.input_bytes = count(input.len());
        self.calls.push(Call {
            file: of.path.clone(),
            called,
            input,
            line,
            asked: false,
            decided: false,
        });
        told
    }

    /// The question of a call: the last call of the file of the same tool and input that has no
    /// result yet asked the person.
    fn asked(&mut self, of: &Of<'_>) {
        let tool = text(of.input, "tool_name").unwrap_or_default();
        let input = raw(of.input, "tool_input").unwrap_or_default();
        if let Some(call) =
            self.calls.iter_mut().rev().find(|call| {
                call.file == of.path && call.called.tool == tool && call.input == input
            })
        {
            call.asked = true;
        }
    }

    /// The launch of a worker, allowed as its worker starts: the last call of `Agent` of the
    /// session's file that no decision was told of.
    fn launched(&mut self, of: &Of<'_>, main: &Path) -> Option<Told> {
        let call = self
            .calls
            .iter_mut()
            .rev()
            .find(|call| call.file == main && call.called.tool == "Agent" && !call.decided)?;
        call.decided = true;
        let source = if call.asked {
            "user_temporary"
        } else {
            "config"
        };
        let called = call.called.clone();
        let at = self.tick(main);
        let mut told = of.told(
            at,
            What::Decision {
                call: called,
                accepted: true,
                source,
                mode: of.mode(),
            },
        );
        // The call is the session's own, and not its worker's.
        told.agent = None;
        Some(told)
    }

    /// The call whose id the input names, taken from those that have no result yet.
    fn take(&mut self, of: &Of<'_>) -> Option<Call> {
        let id = text(of.input, "tool_use_id").unwrap_or_default();
        self.calls
            .iter()
            .position(|call| call.called.id == id)
            .map(|at| self.calls.remove(at))
    }

    /// A call that was refused: by the person where it asked, and else by the configuration.
    fn denied(&mut self, of: &Of<'_>) -> Option<Told> {
        let call = self.take(of)?;
        let at = self.tick(&of.path);
        Some(of.told(
            at,
            What::Decision {
                source: if call.asked { "user_reject" } else { "config" },
                call: call.called,
                accepted: false,
                mode: text(of.input, "permission_mode").unwrap_or_default(),
            },
        ))
    }

    /// The result of a call that did not run, an error with `said` as its content, and with
    /// `used` as its `toolUseResult`: refused by the person where `refused`, and else stopped by
    /// an interrupt.
    fn not_run(&mut self, of: &Of<'_>, call: &Call, said: &str, used: &str, refused: bool) {
        let next = self.next(of);
        let block = Object::new()
            .with("type", "tool_result")
            .with("content", said)
            .with("is_error", true)
            .with("tool_use_id", &call.called.id);
        let mut line = of
            .head(next.parent.as_ref(), Some(of.prompt()))
            .with("type", "user")
            .with(
                "message",
                Object::new()
                    .with("role", "user")
                    .with("content", vec![Json::from(block)]),
            )
            .with("uuid", &next.uuid)
            .with("timestamp", time_of(next.at))
            .with("toolUseResult", used);
        if refused {
            line.put("toolDenialKind", "user-rejected");
            line.put("toolDenialBeforeRun", true);
        }
        line.put("sourceToolAssistantUUID", &call.line);
        let line = of.tail(line, true);
        self.user_line(&of.path, &line, next.uuid);
    }

    /// The line of an interrupt that stopped a call.
    fn interrupt_line(&mut self, of: &Of<'_>) {
        let next = self.next(of);
        let said = Object::new().with("type", "text").with("text", INTERRUPTED);
        let line = of
            .head(next.parent.as_ref(), Some(of.prompt()))
            .with("type", "user")
            .with(
                "message",
                Object::new()
                    .with("role", "user")
                    .with("content", vec![Json::from(said)]),
            )
            .with("rowSource", SCRUBBED)
            .with("uuid", &next.uuid)
            .with("timestamp", time_of(next.at));
        let line = of.tail(line, true);
        self.user_line(&of.path, &line, next.uuid);
    }

    /// The refusal of the person: the last call that asked and has no result, whose result and
    /// the line of the interrupt are written where the call is the session's own.
    fn refused(&mut self, of: &Of<'_>) -> Option<Told> {
        let at = self.calls.iter().rposition(|call| call.asked)?;
        let call = self.calls.remove(at);
        let time = self.tick(&call.file);
        if call.file == of.path {
            let (said, used) = REFUSED;
            self.not_run(of, &call, said, used, true);
            self.interrupt_line(of);
        }
        Some(of.told(
            time,
            What::Decision {
                call: call.called,
                accepted: false,
                source: "user_reject",
                mode: text(of.input, "permission_mode").unwrap_or_default(),
            },
        ))
    }

    /// An interrupt that stops the calls of the session's own that have no result: the result of
    /// each, and the line of the interrupt after them. The calls of a worker stay open.
    fn interrupted(&mut self, of: &Of<'_>) {
        let (stopped, open): (Vec<Call>, Vec<Call>) = std::mem::take(&mut self.calls)
            .into_iter()
            .partition(|call| call.file == of.path);
        self.calls = open;
        if stopped.is_empty() {
            return;
        }
        for call in &stopped {
            self.not_run(of, call, CANCELLED, CANCELLED, false);
        }
        self.interrupt_line(of);
    }

    /// The result of a call, a failure where `failed`, and the decision that let it run.
    fn result(&mut self, of: &Of<'_>, failed: bool) -> Vec<Told> {
        let id = text(of.input, "tool_use_id").unwrap_or_default();
        let tool = text(of.input, "tool_name").unwrap_or_default();
        let call = self.take(of);
        let asked = call.as_ref().is_some_and(|call| call.asked);
        let source = if asked { "user_temporary" } else { "config" };
        let mut told = Vec::new();
        // The decision that let the call run, and the search of a call of `WebSearch`, come
        // before its result.
        if let Some(call) = call.as_ref().filter(|call| !call.decided) {
            let at = self.tick(&of.path);
            told.push(of.told(
                at,
                What::Decision {
                    call: call.called.clone(),
                    accepted: true,
                    source,
                    mode: text(of.input, "permission_mode").unwrap_or_default(),
                },
            ));
        }
        if tool == "WebSearch" && !failed {
            told.push(self.side(of, "web_search_tool"));
        }
        let next = self.next(of);
        let shell = matches!(tool.as_str(), "Bash" | "PowerShell");
        let (block, used, size) = if failed {
            let error = text(of.input, "error").unwrap_or_default();
            let block = Object::new()
                .with("type", "tool_result")
                .with("content", error.as_str())
                .with("is_error", true)
                .with("tool_use_id", &id);
            (block, Json::from(error), None)
        } else {
            let response = raw(of.input, "tool_response").unwrap_or_else(|| "null".to_owned());
            let value: Value = serde_json::from_str(&response).unwrap_or_default();
            let content = value["stdout"]
                .as_str()
                .map_or_else(|| response.clone(), str::to_owned);
            let size = count(response.len());
            let mut block = Object::new()
                .with("tool_use_id", &id)
                .with("type", "tool_result")
                .with("content", content);
            if shell {
                block.put("is_error", false);
            }
            (block, Json::Raw(response), Some(size))
        };
        let decision = if asked {
            Object::new()
                .with("decision", "accept")
                .with("source", "user_temporary")
                .with("grantScope", "once")
                .with("reasonCode", "unknown")
        } else {
            Object::new()
                .with("decision", "accept")
                .with("source", "config")
                .with("reasonType", "mode")
        };
        let from = call
            .as_ref()
            .map_or_else(null, |call| Json::from(&call.line));
        let mut line = of
            .head(next.parent.as_ref(), Some(of.prompt()))
            .with("type", "user")
            .with(
                "message",
                Object::new()
                    .with("role", "user")
                    .with("content", vec![Json::from(block)]),
            )
            .with("uuid", &next.uuid)
            .with("timestamp", time_of(next.at))
            .with("toolUseResult", used);
        if shell && !failed {
            line.put("sandboxed", false);
        }
        let line = line
            .with("sourceToolAssistantUUID", from)
            .with("permissionDecision", decision);
        let line = of.tail(line, true);
        self.user_line(&of.path, &line, next.uuid);
        let Some(call) = call else {
            return Vec::new();
        };
        let duration =
            serde_json::from_str::<Value>(&raw(of.input, "duration_ms").unwrap_or_default())
                .ok()
                .and_then(|duration| duration.as_u64())
                .unwrap_or_default();
        told.push(of.told(
            next.at,
            What::Result {
                call: call.called,
                success: !failed,
                duration_ms: duration,
                result_bytes: size,
                source,
            },
        ));
        told
    }

    /// The answer that ends a turn, and in an interactive session the time that the turn took.
    fn answer(&mut self, of: &Of<'_>) -> Option<Told> {
        let said = text(of.input, "last_assistant_message").unwrap_or_default();
        let content = Object::new().with("type", "text").with("text", said);
        let (_, _, told) = self.assistant(of, content.into(), "end_turn");
        if self.headless {
            return told;
        }
        let next = self.next(of);
        let (from, since) = self.file(&of.path).turn_from;
        let messages = next.number.saturating_sub(from);
        let line = of
            .head(next.parent.as_ref(), None)
            .with("type", "system")
            .with("subtype", "turn_duration")
            .with(
                "durationMs",
                u64::try_from(next.at.saturating_sub(since)).unwrap_or_default(),
            )
            .with("messageCount", messages)
            .with("timestamp", time_of(next.at))
            .with("uuid", &next.uuid)
            .with("isMeta", false);
        let line = of.tail(line, false);
        self.append(&of.path, &line, Some(next.uuid));
        told
    }

    /// The prompt of a worker, the first line of its file.
    fn worker_prompt(&mut self, of: &Of<'_>) {
        let next = self.next(of);
        let line = of
            .head(next.parent.as_ref(), text(of.input, "prompt_id"))
            .with("type", "user")
            .with(
                "message",
                Object::new()
                    .with("role", "user")
                    .with("content", "Look at the orders."),
            )
            .with("uuid", &next.uuid)
            .with("timestamp", time_of(next.at));
        let line = of.tail(line, false);
        self.user_line(&of.path, &line, next.uuid);
    }

    /// The answer of a worker, the last line of its file.
    fn worker_answer(&mut self, of: &Of<'_>) -> Option<Told> {
        let said = text(of.input, "last_assistant_message").unwrap_or_default();
        let content = Object::new().with("type", "text").with("text", said);
        let (_, _, told) = self.assistant(of, content.into(), "end_turn");
        told
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fmt;
    use std::fs;
    use std::path::{Path, PathBuf};

    use serde::de::{Deserializer, MapAccess, Visitor};
    use serde_json::Value;
    use serde_json::value::RawValue;

    use super::{CANCELLED, INTERRUPTED, REFUSED, RELEASE, Told, Transcripts, What};
    use crate::fake::args::live::Scratch;
    use crate::fake::claude::case::{Case, Fired, Run, Start, transcript_in};
    use crate::fake::claude::hooks::Log;

    /// The transcript of the release whose lines the fake writes, an interactive session.
    const RECORDED: &str =
        include_str!("../../../../hive-claude/fixtures/transcripts/first-session/transcript.jsonl");

    /// Lines of the recording of release 2.1.347 of an interactive session, of the kinds that the
    /// transcript of 2.1.332 has none of: each as its kind, its keys and the keys of its block. A
    /// call that the person refused, and the line of the interrupt after it.
    const INTERACTIVE_347: [(&str, &str, &str); 2] = [
        (
            "user:tool_result",
            "parentUuid isSidechain promptId type message uuid timestamp toolUseResult toolDenialKind toolDenialBeforeRun sourceToolAssistantUUID session_id userType entrypoint cwd sessionId version gitBranch dataFlowOn",
            "type content is_error tool_use_id",
        ),
        (
            "user:text",
            "parentUuid isSidechain promptId type message rowSource uuid timestamp session_id userType entrypoint cwd sessionId version gitBranch dataFlowOn",
            "type text",
        ),
    ];

    /// The lines of the recordings of release 2.1.347 of headless sessions, each as its kind, its
    /// keys and the keys of its block: the prompt, a call, an answer, the result of a call, and
    /// the result of a failed call.
    const HEADLESS_347: [(&str, &str, &str); 5] = [
        (
            "user:text",
            "parentUuid isSidechain promptId type message uuid timestamp permissionMode promptSource sentAtMs rowSource turnOrigin turnPromptId turnPosition userType entrypoint cwd sessionId version gitBranch dataFlowOn",
            "",
        ),
        (
            "assistant:tool_use",
            "parentUuid isSidechain message toolInputStreamMs wireToolInputs apiBlockIndex requestId requestRef requestedModel promptCacheRequested type uuid timestamp advisorModel effort perTurnEffort madeBy userType entrypoint cwd sessionId version gitBranch dataFlowOn",
            "type id name input caller",
        ),
        (
            "assistant:text",
            "parentUuid isSidechain message apiBlockIndex requestId requestRef requestedModel promptCacheRequested type uuid timestamp advisorModel effort perTurnEffort madeBy userType entrypoint cwd sessionId version gitBranch dataFlowOn",
            "type text",
        ),
        (
            "user:tool_result",
            "parentUuid isSidechain promptId type message uuid timestamp toolUseResult sourceToolAssistantUUID toolResultScreened permissionDecision userType entrypoint cwd sessionId version gitBranch dataFlowOn",
            "tool_use_id type content",
        ),
        (
            "user:tool_result",
            "parentUuid isSidechain promptId type message uuid timestamp toolUseResult sedge-4 sourceToolAssistantUUID permissionDecision userType entrypoint cwd sessionId version gitBranch dataFlowOn",
            "type content is_error tool_use_id",
        ),
    ];

    /// The keys of the lines of 2.1.347 that no line of 2.1.332 holds, which the fake does not
    /// write, and `sedge-4`, a key that the scrubber renamed.
    const NEWER: [&str; 3] = ["wireToolInputs", "toolResultScreened", "sedge-4"];

    /// The keys that a line of an interactive session holds and one of a headless session does not.
    const INTERACTIVE_ONLY: [&str; 3] = ["origin", "session_id", "serverClassifierRequest"];

    /// The keys of a JSON object, in the order of its text.
    struct Keys(Vec<(String, Box<RawValue>)>);

    impl<'de> serde::Deserialize<'de> for Keys {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct Visit;
            impl<'de> Visitor<'de> for Visit {
                type Value = Keys;
                fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                    out.write_str("an object")
                }
                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Keys, A::Error> {
                    let mut all = Vec::new();
                    while let Some(entry) = map.next_entry::<String, Box<RawValue>>()? {
                        all.push(entry);
                    }
                    Ok(Keys(all))
                }
            }
            deserializer.deserialize_map(Visit)
        }
    }

    /// The keys of the object `text`, in their order, or of its object at `path`.
    fn keys(text: &str, path: &[&str]) -> Vec<String> {
        let Ok(Keys(all)) = serde_json::from_str::<Keys>(text) else {
            return Vec::new();
        };
        match path.split_first() {
            None => all.into_iter().map(|(key, _)| key).collect(),
            Some((first, rest)) => all
                .iter()
                .find(|(key, _)| key == first)
                .map(|(_, value)| keys(value.get(), rest))
                .unwrap_or_default(),
        }
    }

    /// The keys of the first block of the message of the line `text`, in their order, where its
    /// content is a list of blocks.
    fn block(text: &str) -> Vec<String> {
        let Ok(Keys(all)) = serde_json::from_str::<Keys>(text) else {
            return Vec::new();
        };
        let content = all
            .iter()
            .find(|(key, _)| key == "message")
            .and_then(|(_, message)| serde_json::from_str::<Keys>(message.get()).ok())
            .and_then(|Keys(message)| {
                message
                    .into_iter()
                    .find(|(key, _)| key == "content")
                    .map(|(_, content)| content)
            });
        content
            .and_then(|content| serde_json::from_str::<Vec<Box<RawValue>>>(content.get()).ok())
            .and_then(|blocks| blocks.first().map(|first| keys(first.get(), &[])))
            .unwrap_or_default()
    }

    /// The kind of a line: its type and subtype, the blocks of its message, and its origin, or
    /// `task-notification` where its prompt is the notice of a task and it names no origin.
    fn kind(line: &Value) -> String {
        let mut kind = line["type"].as_str().unwrap_or_default().to_owned();
        let mut add = |word: &str| {
            kind.push(':');
            kind.push_str(word);
        };
        if let Some(subtype) = line["subtype"].as_str() {
            add(subtype);
        }
        match &line["message"]["content"] {
            Value::String(_) => add("text"),
            Value::Array(blocks) => {
                for block in blocks {
                    add(block["type"].as_str().unwrap_or_default());
                }
            }
            _ => {}
        }
        if let Some(origin) = line["origin"]["kind"].as_str() {
            add(origin);
        } else if notice(line) {
            add("task-notification");
        }
        kind
    }

    /// Whether a line is the prompt of the notice of a task.
    fn notice(line: &Value) -> bool {
        line["message"]["content"]
            .as_str()
            .is_some_and(|text| text.starts_with("<task-notification>"))
    }

    /// Whether `part` stands in `whole` in its order, with other keys between.
    fn in_order(part: &[String], whole: &[String]) -> bool {
        let mut rest = whole.iter();
        part.iter().all(|key| rest.any(|other| other == key))
    }

    /// A recorded line: its kind, its keys, the keys of its block, and those of its message and of
    /// its usage where they are held.
    struct Shape {
        kind: String,
        keys: Vec<String>,
        block: Vec<String>,
        message: Option<(Vec<String>, Vec<String>)>,
    }

    impl Shape {
        fn of_line(line: &str) -> Self {
            Self {
                kind: kind(&read(line)),
                keys: keys(line, &[]),
                block: block(line),
                message: Some((keys(line, &["message"]), keys(line, &["message", "usage"]))),
            }
        }

        fn of_table((kind, keys, block): (&str, &str, &str)) -> Self {
            let words = |text: &str| text.split_whitespace().map(str::to_owned).collect();
            Self {
                kind: kind.to_owned(),
                keys: words(keys),
                block: words(block),
                message: None,
            }
        }

        /// The shape without the keys `left`.
        fn without(mut self, left: &[&str]) -> Self {
            self.keys.retain(|key| !left.contains(&key.as_str()));
            self
        }
    }

    /// Holds the line `line` of the case `case` to the recorded `shapes`: its keys, but for the
    /// `agentId` of a worker, stand in a recorded line of its kind in their order, with the keys of
    /// its message and its usage as that line holds them where it holds them, and the keys of its
    /// block are those of a block of a recorded line of its kind.
    fn holds_a_shape(line: &str, shapes: &[Shape], case: Case, path: &Path) {
        let kind = kind(&read(line));
        let mut own = keys(line, &[]);
        own.retain(|key| key != "agentId");
        let message = (keys(line, &["message"]), keys(line, &["message", "usage"]));
        let fits = shapes.iter().any(|shape| {
            shape.kind == kind
                && in_order(&own, &shape.keys)
                && shape.message.as_ref().is_none_or(|held| *held == message)
        });
        assert!(
            fits,
            "a line of {} in {} holds no keys of a recorded line of its kind {kind}: look at transcript.rs in crates/hive-testkit/src/fake/claude. The line: {line}",
            case.name(),
            path.display()
        );
        let blocked = block(line);
        assert!(
            shapes
                .iter()
                .any(|shape| shape.kind == kind && shape.block == blocked),
            "a line of {} of the kind {kind} holds a block whose keys no recorded line of its kind holds: look at transcript.rs in crates/hive-testkit/src/fake/claude. The line: {line}",
            case.name()
        );
    }

    /// The lines of the recording of 2.1.332 and those of 2.1.347 of an interactive session.
    fn interactive_shapes() -> Vec<Shape> {
        RECORDED
            .lines()
            .map(Shape::of_line)
            .chain(INTERACTIVE_347.into_iter().map(Shape::of_table))
            .collect()
    }

    /// A run of the session `s1` in the folder `/work/shop`, whose transcript is in `folder`.
    fn run_in(headless: bool, start: Start, folder: &Path) -> Run {
        let mut run = Run::at("s1", start, headless, "/work/shop", "/home/dev/.claude");
        run.transcript = transcript_in(folder, &run.cwd, &run.session);
        run
    }

    /// The points of a case played into transcripts in `folder`, which the inputs name.
    fn written(case: Case, headless: bool, start: Start, folder: &Path) -> Vec<Fired> {
        let run = run_in(headless, start, folder);
        let points = case.points(&run);
        let mut transcripts = Transcripts::new(Log::default(), true, &run);
        for fired in &points {
            transcripts.point(fired.point, &fired.input);
        }
        points
    }

    /// What the points of a case told, played with no files written.
    fn told(case: Case, headless: bool, start: Start) -> Vec<Told> {
        let run = Run::at("s1", start, headless, "/work/shop", "/home/dev/.claude");
        let mut transcripts = Transcripts::new(Log::default(), false, &run);
        case.points(&run)
            .iter()
            .flat_map(|fired| transcripts.point(fired.point, &fired.input))
            .collect()
    }

    /// Every file under `folder`, with its text.
    fn files(folder: &Path) -> Vec<(PathBuf, String)> {
        let mut found = Vec::new();
        let mut open = vec![folder.to_path_buf()];
        while let Some(at) = open.pop() {
            for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    open.push(path);
                } else {
                    let text = fs::read_to_string(&path).unwrap_or_default();
                    found.push((path, text));
                }
            }
        }
        found.sort();
        found
    }

    fn read(line: &str) -> Value {
        serde_json::from_str(line).unwrap_or_else(|error| panic!("{line} is no JSON: {error}"))
    }

    fn input(fired: &Fired) -> Value {
        read(&fired.input)
    }

    /// Each line of an interactive session holds the keys of a recorded line of its kind, in their
    /// order, the keys of its message and its usage as that line holds them, and the keys of a
    /// recorded block of its kind; its prompts hold their `origin`, and its lines of `assistant`
    /// their `serverClassifierRequest` and `session_id`. A worker's line holds `agentId` beside
    /// them, which the recording has no worker to show.
    #[test]
    fn an_interactive_session_writes_the_keys_of_the_recorded_lines_in_their_order() {
        let shapes = interactive_shapes();
        let mut kinds = BTreeSet::new();
        for case in Case::all() {
            let scratch = Scratch::new();
            written(case, false, Start::New, scratch.path());
            for (path, text) in files(scratch.path()) {
                for line in text.lines() {
                    holds_a_shape(line, &shapes, case, &path);
                    let value = read(line);
                    let kind = kind(&value);
                    if value.get("version").is_some() {
                        assert_eq!(value["version"], RELEASE, "{line}");
                    }
                    if value["isSidechain"] == false {
                        let wanted: &[&str] = if value.get("turnPromptId").is_some() {
                            &["origin"]
                        } else if value["type"] == "assistant" {
                            &["serverClassifierRequest", "session_id"]
                        } else {
                            &[]
                        };
                        for key in wanted {
                            assert!(
                                value.get(key).is_some(),
                                "a line of {} of an interactive session has no {key}: {line}",
                                case.name()
                            );
                        }
                    }
                    kinds.insert(kind);
                }
            }
        }
        let expected = [
            "assistant:text",
            "assistant:tool_use",
            "mode",
            "permission-mode",
            "system:turn_duration",
            "user:text",
            "user:text:human",
            "user:text:task-notification",
            "user:tool_result",
        ];
        assert_eq!(
            kinds,
            expected.iter().map(|kind| (*kind).to_owned()).collect()
        );
    }

    /// A headless session writes the headless shape of the recordings of 2.1.347: no line opens
    /// its file, none holds a key of an interactive session alone, and no turn ends with its
    /// duration. Its prompts and its lines of `assistant` hold the keys of the recorded ones in
    /// their order, but for those that 2.1.332 did not have, and every other line those of a
    /// recorded line of its kind, of a headless session where the recordings hold one, and else of
    /// an interactive one without the keys of an interactive session alone.
    #[test]
    fn a_headless_session_writes_the_headless_keys_of_the_recordings() {
        let headless: Vec<Shape> = HEADLESS_347.into_iter().map(Shape::of_table).collect();
        let shapes: Vec<Shape> = HEADLESS_347
            .into_iter()
            .map(Shape::of_table)
            .chain(
                interactive_shapes()
                    .into_iter()
                    .map(|shape| shape.without(&INTERACTIVE_ONLY)),
            )
            .collect();
        let mut kinds = BTreeSet::new();
        for case in Case::all() {
            let scratch = Scratch::new();
            written(case, true, Start::New, scratch.path());
            for (path, text) in files(scratch.path()) {
                for line in text.lines() {
                    holds_a_shape(line, &shapes, case, &path);
                    let value = read(line);
                    let kind = kind(&value);
                    for key in INTERACTIVE_ONLY {
                        assert!(
                            value.get(key).is_none(),
                            "a line of {} of a headless session holds {key}: {line}",
                            case.name()
                        );
                    }
                    let exact = value["isSidechain"] == false
                        && (value["type"] == "assistant"
                            || (value.get("turnPromptId").is_some() && !notice(&value)));
                    if exact {
                        let own = keys(line, &[]);
                        let fits = headless.iter().any(|shape| {
                            let mut recorded = shape.keys.clone();
                            recorded.retain(|key| !NEWER.contains(&key.as_str()));
                            shape.kind == kind && recorded == own
                        });
                        assert!(
                            fits,
                            "a line of {} of the kind {kind} holds other keys than the recorded line of a headless session: look at transcript.rs in crates/hive-testkit/src/fake/claude. The line: {line}",
                            case.name()
                        );
                    }
                    kinds.insert(kind);
                }
            }
        }
        let expected = [
            "assistant:text",
            "assistant:tool_use",
            "user:text",
            "user:text:task-notification",
            "user:tool_result",
        ];
        assert_eq!(
            kinds,
            expected.iter().map(|kind| (*kind).to_owned()).collect()
        );
    }

    /// The ids of the lines are those of the hooks: the prompt of each `UserPromptSubmit`, the
    /// call of each `PreToolUse`, and its result, in the file of the session or of its worker.
    /// A call that asked was allowed by the person. The block of a failed call is an error, with
    /// its keys in the recorded order, and that of a call of `Bash` that did not fail says that it
    /// is none, at its end.
    #[test]
    fn the_lines_name_the_prompts_calls_and_workers_of_the_hooks() {
        for case in [
            Case::WorkerWaited,
            Case::Allowed,
            Case::AllowedByHook,
            Case::Failed,
            Case::InterruptedThenNotified,
            Case::Batch,
        ] {
            let scratch = Scratch::new();
            let points = written(case, false, Start::New, scratch.path());
            let lines: Vec<(PathBuf, String)> = files(scratch.path())
                .into_iter()
                .flat_map(|(path, text)| {
                    text.lines()
                        .map(|line| (path.clone(), line.to_owned()))
                        .collect::<Vec<_>>()
                })
                .collect();
            let find = |wanted: &dyn Fn(&Value) -> bool| {
                lines
                    .iter()
                    .map(|(path, line)| (path.clone(), read(line), line.clone()))
                    .find(|(_, line, _)| wanted(line))
                    .unwrap_or_else(|| panic!("no such line of {}: {lines:#?}", case.name()))
            };
            let mut asked = BTreeSet::new();
            for fired in &points {
                let input = input(fired);
                let file = input["transcript_path"].as_str().map(PathBuf::from);
                let place = |line_file: &Path| match input["agent_id"].as_str() {
                    Some(agent) => line_file.ends_with(format!("agent-{agent}.jsonl")),
                    None => Some(line_file) == file.as_deref(),
                };
                match fired.point {
                    "UserPromptSubmit" => {
                        let (at, line, _) = find(&|line| {
                            line["promptId"] == input["prompt_id"]
                                && line["message"]["content"] == input["prompt"]
                        });
                        assert!(place(&at), "{}", at.display());
                        assert_eq!(line["permissionMode"], input["permission_mode"]);
                    }
                    "PermissionRequest" => {
                        asked.insert(input["tool_input"].to_string());
                    }
                    "PreToolUse" => {
                        let (at, line, _) = find(&|line| {
                            line["message"]["content"][0]["id"] == input["tool_use_id"]
                        });
                        assert!(place(&at), "{}", at.display());
                        assert_eq!(line["message"]["content"][0]["name"], input["tool_name"]);
                        assert_eq!(line["message"]["content"][0]["input"], input["tool_input"]);
                    }
                    "PostToolUse" | "PostToolUseFailure" => {
                        let id = &input["tool_use_id"];
                        let (at, line, text) =
                            find(&|line| line["message"]["content"][0]["tool_use_id"] == *id);
                        assert!(place(&at), "{}", at.display());
                        let (_, call, _) = find(&|line| line["message"]["content"][0]["id"] == *id);
                        assert_eq!(line["sourceToolAssistantUUID"], call["uuid"]);
                        let source = if asked.contains(&input["tool_input"].to_string()) {
                            "user_temporary"
                        } else {
                            "config"
                        };
                        assert_eq!(line["permissionDecision"]["source"], source, "{line}");
                        let failed = fired.point == "PostToolUseFailure";
                        let shell = input["tool_name"] == "Bash";
                        let (error, order): (Option<bool>, &[&str]) = if failed {
                            (Some(true), &["type", "content", "is_error", "tool_use_id"])
                        } else if shell {
                            (Some(false), &["tool_use_id", "type", "content", "is_error"])
                        } else {
                            (None, &["tool_use_id", "type", "content"])
                        };
                        assert_eq!(
                            line["message"]["content"][0]["is_error"].as_bool(),
                            error,
                            "{line}"
                        );
                        assert_eq!(block(&text), order, "{line}");
                        assert_eq!(
                            line["sandboxed"].as_bool(),
                            (shell && !failed).then_some(false)
                        );
                    }
                    "SubagentStop" if input["agent_type"] != "" => {
                        let path = input["agent_transcript_path"].as_str().unwrap_or_default();
                        let text = fs::read_to_string(path)
                            .unwrap_or_else(|error| panic!("{path}: {error}"));
                        for line in text.lines().map(read) {
                            assert_eq!(line["agentId"], input["agent_id"], "{line}");
                            assert_eq!(line["isSidechain"], true, "{line}");
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// A call that the person refused has the result that the harness writes for a refusal, and
    /// the line of the interrupt after it; a call of the session's own that an interrupt stopped
    /// has the result of a call cancelled, and the same line after it. The call of a worker that
    /// runs beside the interrupt stays open and has its own result after it.
    #[test]
    fn a_call_refused_or_stopped_by_an_interrupt_has_its_result_and_the_line_of_the_interrupt() {
        for (case, said, used, denial) in [
            (
                Case::RefusedByPerson,
                REFUSED.0,
                REFUSED.1,
                Some("user-rejected"),
            ),
            (Case::Interrupted, CANCELLED, CANCELLED, None),
            (Case::InterruptedBesideWorker, CANCELLED, CANCELLED, None),
        ] {
            for headless in [false, true] {
                let scratch = Scratch::new();
                let points = written(case, headless, Start::New, scratch.path());
                let interrupt = points
                    .iter()
                    .position(|fired| fired.point == "Interrupt")
                    .unwrap_or_else(|| panic!("{} has no interrupt", case.name()));
                let stopped = input(&points[interrupt]);
                // The session's own call before the interrupt that has no result before it.
                let call = points[..interrupt]
                    .iter()
                    .rev()
                    .map(input)
                    .find(|one| {
                        one["hook_event_name"] == "PreToolUse" && one.get("agent_id").is_none()
                    })
                    .unwrap_or_else(|| panic!("{} has no call", case.name()));
                let main = stopped["transcript_path"].as_str().unwrap_or_default();
                let lines: Vec<Value> = fs::read_to_string(main)
                    .unwrap_or_else(|error| panic!("{main}: {error}"))
                    .lines()
                    .map(read)
                    .collect();
                let at = lines
                    .iter()
                    .position(|line| {
                        line["message"]["content"][0]["tool_use_id"] == call["tool_use_id"]
                    })
                    .unwrap_or_else(|| panic!("the call of {} has no result", case.name()));
                let result = &lines[at];
                let what = format!("{}, headless {headless}: {result}", case.name());
                assert_eq!(result["message"]["content"][0]["is_error"], true, "{what}");
                assert_eq!(result["message"]["content"][0]["content"], said, "{what}");
                assert_eq!(result["toolUseResult"], used, "{what}");
                assert_eq!(result["toolDenialKind"].as_str(), denial, "{what}");
                assert_eq!(
                    result["toolDenialBeforeRun"].as_bool(),
                    denial.map(|_| true),
                    "{what}"
                );
                assert!(result.get("permissionDecision").is_none(), "{what}");
                assert_eq!(result["promptId"], stopped["prompt_id"], "{what}");
                let after = &lines[at + 1];
                assert_eq!(
                    after["message"]["content"][0]["text"], INTERRUPTED,
                    "{what}"
                );
                assert_eq!(after["parentUuid"], result["uuid"], "{what}");
                assert_eq!(after["promptId"], stopped["prompt_id"], "{what}");
                if case == Case::InterruptedBesideWorker {
                    // The worker's call ends after the interrupt, with its own result.
                    let read_call = points[..interrupt]
                        .iter()
                        .map(input)
                        .find(|one| {
                            one["hook_event_name"] == "PreToolUse" && one.get("agent_id").is_some()
                        })
                        .unwrap_or_else(|| panic!("no call of the worker"));
                    let worker =
                        Path::new(main)
                            .with_extension("")
                            .join("subagents")
                            .join(format!(
                                "agent-{}.jsonl",
                                read_call["agent_id"].as_str().unwrap_or_default()
                            ));
                    let results: Vec<Value> = fs::read_to_string(&worker)
                        .unwrap_or_else(|error| panic!("{}: {error}", worker.display()))
                        .lines()
                        .map(read)
                        .filter(|line| {
                            line["message"]["content"][0]["tool_use_id"] == read_call["tool_use_id"]
                        })
                        .collect();
                    assert_eq!(results.len(), 1, "{what}");
                    assert!(results[0].get("permissionDecision").is_some(), "{what}");
                }
            }
        }
    }

    /// The ids of the requests and messages of the lines of `lines`.
    fn ids(lines: &[Value]) -> (BTreeSet<String>, BTreeSet<String>) {
        let mut requests = BTreeSet::new();
        let mut messages = BTreeSet::new();
        for line in lines {
            if let Some(request) = line["requestId"].as_str() {
                requests.insert(request.to_owned());
            }
            if let Some(message) = line["message"]["id"].as_str() {
                messages.insert(message.to_owned());
            }
        }
        (requests, messages)
    }

    /// A resumed session goes on in its file: no id of a line, a request or a message stands
    /// twice in it, its first line has the last line before it as its parent, and its times go
    /// on. Where the files are not written, the requests and the prompts of the resumed process
    /// have ids that the process before it did not give, and later times. No message names an
    /// id, so that no id is logged.
    #[test]
    fn a_session_resumed_goes_on_in_its_file() {
        for headless in [false, true] {
            let scratch = Scratch::new();
            written(Case::Allowed, headless, Start::New, scratch.path());
            let before = files(scratch.path());
            assert_eq!(before.len(), 1, "{} files", before.len());
            let first: Vec<Value> = before[0].1.lines().map(read).collect();
            written(Case::Allowed, headless, Start::Resumed, scratch.path());
            let after = files(scratch.path());
            let all: Vec<Value> = after[0].1.lines().map(read).collect();
            assert_eq!(all[..first.len()], first[..]);
            let uuids: Vec<&Value> = all.iter().filter_map(|line| line.get("uuid")).collect();
            let unique: BTreeSet<String> = uuids.iter().map(ToString::to_string).collect();
            assert!(
                unique.len() == uuids.len(),
                "an id of a line stands twice in the file, headless {headless}: look at Transcripts::next in crates/hive-testkit/src/fake/claude/transcript.rs"
            );
            let (requests, messages) = ids(&first);
            let (more_requests, more_messages) = ids(&all[first.len()..]);
            assert!(
                !requests.is_empty() && !more_requests.is_empty(),
                "a process wrote no request"
            );
            assert!(
                requests.is_disjoint(&more_requests),
                "the resumed process names a request of the process before it, headless {headless}: look at Transcripts::assistant in crates/hive-testkit/src/fake/claude/transcript.rs"
            );
            assert!(
                messages.is_disjoint(&more_messages),
                "the resumed process names a message of the process before it, headless {headless}"
            );
            let last = first.iter().rev().find_map(|line| line.get("uuid"));
            let next = all[first.len()..]
                .iter()
                .find(|line| line.get("uuid").is_some())
                .map(|line| &line["parentUuid"]);
            assert!(
                next == last,
                "the first line of the resumed process has not the last line before it as its parent, headless {headless}"
            );
            let times: Vec<&str> = all
                .iter()
                .filter_map(|line| line["timestamp"].as_str())
                .collect();
            assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");
            assert_eq!(times[0], "2030-01-07T08:00:00.000Z");
            // With no files, the ids and the times of the resumed process stand apart all the
            // same.
            let first = told(Case::Allowed, headless, Start::New);
            let then = told(Case::Allowed, headless, Start::Resumed);
            let named = |told: &[Told]| -> Vec<String> {
                told.iter()
                    .filter_map(|one| match &one.what {
                        What::Request { request, .. } => Some(request.clone()),
                        What::Prompt { line, .. } => Some(line.clone()),
                        _ => None,
                    })
                    .collect()
            };
            let every: Vec<String> = named(&first).into_iter().chain(named(&then)).collect();
            let distinct: BTreeSet<&String> = every.iter().collect();
            assert!(
                distinct.len() == every.len(),
                "an id of a request or a prompt told with no files stands twice, headless {headless}: look at Transcripts::next and Transcripts::assistant in crates/hive-testkit/src/fake/claude/transcript.rs"
            );
            let ended = first.iter().map(|one| one.at).max().unwrap_or_default();
            let began = then.iter().map(|one| one.at).min().unwrap_or_default();
            assert!(
                ended < began,
                "the resumed process told of a time before the end of the process before it, headless {headless}: {ended} and {began}"
            );
        }
    }
}
