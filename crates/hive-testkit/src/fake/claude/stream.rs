//! The stream of Claude Code: what a headless session that Hive starts writes on its standard
//! output, one JSON object to a line.
//!
//! Hive starts Claude Code headless with `-p`, `--input-format stream-json`, `--output-format
//! stream-json`, `--verbose` and `--replay-user-messages`, and reads the session from its stream.
//! The dialect of Claude Code ([`super::Claude`]) takes those flags, and holds them to the rules
//! that Claude Code holds them to ([`check`]). Where the output is the stream, the program plays
//! the session in the dialect of this module ([`Stream`]): it says on the hooks what
//! [`super::Claude`] says, and writes the lines of the stream beside them.
//!
//! The shapes of the lines are taken from the pages "Run Claude Code programmatically"
//! (<https://code.claude.com/docs/en/headless>) and "Agent SDK reference" of the documentation of
//! Claude Code, until the recording of the live sitting replaces them, scrubbed. Every id, text
//! and number in them that the script does not give is invented.
//!
//! # The lines of a script
//!
//! | Step | Line |
//! |---|---|
//! | the first step that the process says | `system` `init`: the session, the model of the script, `permissionMode` from `--permission-mode` or `default`, `apiKeySource` (`ANTHROPIC_API_KEY` where that variable holds a value, else `none`), `claude_code_version`, its tools, servers, skills and roles |
//! | a prompt, where `--replay-user-messages` is given | `user`, the text of the prompt |
//! | a model request | `assistant`, a text under a message id, with its usage |
//! | a tool call | `assistant` with the `tool_use`, then `user` with its `tool_result`, an error where it failed or was refused |
//! | a permission, where `--permission-prompt-tool stdio` is given | `control_request` `can_use_tool`, with the `tool_use_id` |
//! | a question, where `--permission-prompt-tool stdio` is given | `control_request` `can_use_tool` of the tool `AskUserQuestion` |
//! | a permission that the harness denies | `system` `permission_denied`, with the tool and the `tool_use_id` |
//! | a limit | `rate_limit_event` |
//! | the end of a turn | `result` `success`: the time of the turn, its requests, the sum of their usage and the denials of the turn |
//! | the end of a turn, where the process has spent what `--max-budget-usd` gives it | `result` `error_max_budget_usd`, an error with no answer, and so at the end of each later turn |
//!
//! # What goes on in the session
//!
//! Claude Code 2.1.354 says it where it is asked to, and so does this stream. Without the flag and without the
//! variable none of these lines stands on it:
//!
//! | Where | Line |
//! |---|---|
//! | under [`STATES`], at a prompt and at whatever the turn does after it waited | `system` `session_state_changed` with `running`, before what the step says |
//! | under [`STATES`], once the session asked on the stream | `session_state_changed` with `requires_action` |
//! | under [`STATES`], at the end of a turn and at an interrupt, where no worker runs in the background | `session_state_changed` with `idle`, behind the `result` |
//! | under [`STATES`], a step [`Step::State`] | `session_state_changed` with the state that it names |
//! | under [`STATES`], at a prompt that came on the standard input under a `uuid` | `command_lifecycle` with `started` and that id, behind the `running` |
//! | under [`STATES`], a tool call whose input has `run_in_background` | `system` `background_tasks_changed` with the whole set of what runs there, past the end of the turn too: a worker for a call of `Agent`, and else a command |
//! | under [`STATES`], a step [`Step::Over`] | `background_tasks_changed` with the set that is left |
//! | with `--include-hook-events`, each command that a hook of `--settings` runs ([`of_a_hook`]) | `system` `hook_started`, and `hook_response` with its exit code once it ended |
//! | with `--include-hook-events`, a hook for which the session does not wait ([`Step::Hook`]) | the same two, each at its own step |
//!
//! **The place of `idle` is no rule of the harness.** By its page a state can come more than once, and the `idle`
//! of a turn before its `result` as well as behind it. This stream has a state where it changes, and `idle` last. A
//! script plays the rest with the step: an `idle` before the end of the turn, which then has none of its own, or a
//! state once more. At the end of a turn the harness writes no `idle` beside a worker in the background, and one beside
//! a command.
//!
//! **A hook has its lines where a command ran for it.** At a prompt, behind a tool call and at the end of a turn of the
//! session no command of `--settings` runs here, so a script that needs a hook there names it with the step. Two
//! commands at one point run one behind the other, and none stops anything by its exit code. At the points of
//! [`UNSAID`] the harness never writes that a hook began.
//!
//! A live session wrote `running`, `idle`, the set and the two lines of a hook. Known from the pages of the harness
//! alone are `requires_action`, an `idle` before the `result`, a state that comes again and the outcome `cancelled`,
//! which a hook has here that did not end in time. What an interrupt leads to is a guess. The harness writes the set
//! and the prompt that it takes up without the variable too, and the hooks of `SessionStart` without the flag. Here
//! they need them, so that a stream that asks for nothing stays as it was.
//!
//! By its page the harness holds `idle` back beside a workflow as beside a worker, and says it at the end of every turn
//! under `CLAUDE_CODE_BG_TASKS_REPORT_RUNNING=0`. Here no set holds a workflow, and that variable is not read.
//!
//! No line here stands for what else the harness writes: that a prompt is queued and completed, the prompts of its own,
//! as those of an alarm, `task_started`, `task_updated` and `task_notification` beside the set, `hook_progress`, and
//! `init` again at each turn. It writes the line of a tool call before those of the hook that is asked about the call, and
//! here it stands behind them.
//!
//! What a process spends is counted from its own start, at one invented price ([`TOKEN_MICROS`]) and by the
//! output of its requests alone. The script is played as it stands, whatever was spent: the end of a turn alone
//! says it, where the real harness starts no request more.
//!
//! Every other step writes no line. A session with a parent writes none at all: Claude Code hosts a
//! sub-agent inside the session of its parent, and the stream of that session is the parent's.
//! The `init` line comes at the first step that a process says, so a process that takes a session
//! up again says it as well. A tool call says both of its lines once it ran.
//!
//! What the session takes on its standard input, and what it answers there at once, is the doc of
//! [`input`].

use std::ffi::OsStr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::cost::Money;
use hive_core::time::Timestamp;
use serde_json::{Map, Value, json};

use super::{Claude, HARNESS};
use crate::fake::carry::Ran;
use crate::fake::dialect::{Dialect, Moment, Said, Started, Verdict};
use crate::fake::engine::{Came, Emitted, Surface, Surfaces};
use crate::fake::script::{Awaited, Decision, Script, State, Step, ToolEnd, Usage};

pub mod input;

/// The flags of the stream that the dialect of Claude Code takes, beside those of a start.
pub const FLAGS: &[&str] = &[
    "--input-format",
    "--output-format",
    "--verbose",
    "--replay-user-messages",
    "--include-hook-events",
    "--permission-prompt-tool",
    "--permission-mode",
    "--effort",
    "--max-budget-usd",
    "--agents",
    "--agent",
    "--settings",
];

/// The one form of the standard input and of the standard output that the dialect takes.
pub const FORMAT: &str = "stream-json";

/// The one tool that answers a call that asks: the standard input of the session.
pub const PROMPT_TOOL: &str = "stdio";

/// The modes of the permissions, in Claude Code's own spelling.
pub const MODES: &[&str] = &[
    "default",
    "plan",
    "acceptEdits",
    "auto",
    "dontAsk",
    "bypassPermissions",
];

/// What a token of the output of a request costs, in micro-dollars: an invented price, the same for every model.
pub const TOKEN_MICROS: u64 = 10;

/// The points at which the harness never says that a hook began, and says that one ended only where it ran in the
/// background.
pub const UNSAID: &[&str] = &["Notification", "SessionEnd", "PreCompact", "PostCompact"];

/// The tool whose call starts a worker.
const WORKER_TOOL: &str = "Agent";

/// The variable under which the session says what it does, each time that it changes.
pub const STATES: &str = "CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS";

/// What every hook is said to have written, on both of its outputs: invented, so that whoever keeps the stream can
/// be held to keep none of it.
pub const HOOK_WROTE: &str = "What the hook wrote.";

/// The variable that holds the key of an API account.
pub const KEY: &str = "ANTHROPIC_API_KEY";

/// The tools that `init` names: invented, in the names of Claude Code's own tools.
const TOOLS: &[&str] = &["Bash", "Edit", "Glob", "Grep", "Read", "Write"];

/// The text of every answer of the model: invented.
const ANSWER: &str = "The work goes on.";

/// The tool through which Claude Code asks the person a question.
const ASK_TOOL: &str = "AskUserQuestion";

/// Whether the flags of a start ask for the stream of output.
pub fn speaks(started: &Started) -> bool {
    started.output_format.as_deref() == Some(FORMAT)
}

/// Holds the flags of the stream to the rules that Claude Code holds them to: each form is the
/// stream, the stream of input needs the stream of output, the stream of output needs `-p` and
/// `--verbose`, a replay needs both streams, the hooks are said on the stream of output alone, the
/// prompt tool is the standard input and needs the stream of input, a mode is one of [`MODES`], the
/// most to spend is a number of dollars above nothing in a session with `-p`, the roles are a JSON
/// object of roles each with a description and a prompt, and the role taken is one of them.
pub fn check(started: &Started) -> Result<(), String> {
    for (flag, form) in [
        ("--input-format", &started.input_format),
        ("--output-format", &started.output_format),
    ] {
        if let Some(form) = form
            && form != FORMAT
        {
            return Err(format!(
                "`{flag} {form}` is no form that the fake harness speaks: it speaks `{FORMAT}`"
            ));
        }
    }
    let input = started.input_format.is_some();
    let output = speaks(started);
    if input && !output {
        return Err("`--input-format stream-json` needs `--output-format stream-json`".into());
    }
    if output && !(started.print && started.verbose) {
        return Err("`--output-format stream-json` needs `-p` and `--verbose`".into());
    }
    if started.replay && !(input && output) {
        return Err(
            "`--replay-user-messages` needs `--input-format stream-json` and `--output-format \
             stream-json`"
                .into(),
        );
    }
    if started.hook_events && !output {
        return Err("`--include-hook-events` needs `--output-format stream-json`".into());
    }
    if let Some(tool) = &started.prompt_tool {
        if tool != PROMPT_TOOL {
            return Err(format!(
                "`--permission-prompt-tool {tool}` names no tool that the fake harness has: it \
                 has `{PROMPT_TOOL}`"
            ));
        }
        if !input {
            return Err(
                "`--permission-prompt-tool stdio` is answered on the stream of input, and \
                 `--input-format stream-json` is not given"
                    .into(),
            );
        }
    }
    if let Some(mode) = &started.permission_mode
        && !MODES.contains(&mode.as_str())
    {
        return Err(format!(
            "`--permission-mode {mode}` is no mode: the modes are {}",
            MODES.join(", ")
        ));
    }
    if let Some(most) = &started.max_budget {
        if !started.print {
            return Err("`--max-budget-usd` needs `-p`".into());
        }
        if most_of(started).is_none_or(|most| most == Money::ZERO) {
            return Err(format!(
                "`--max-budget-usd {most}` is no number of dollars above nothing"
            ));
        }
    }
    let roles = roles(started)?;
    if let Some(agent) = &started.agent
        && !roles.contains(agent)
    {
        return Err(format!(
            "`--agent {agent}` names no role that `--agents` gives"
        ));
    }
    Ok(())
}

/// The most that the process may spend, where `--max-budget-usd` gives it as a number.
fn most_of(started: &Started) -> Option<Money> {
    Money::from_dollars(started.max_budget.as_deref()?).ok()
}

/// The names of the roles that `--agents` gives, in their order, or why its text is no roles.
fn roles(started: &Started) -> Result<Vec<String>, String> {
    let Some(text) = &started.agents else {
        return Ok(Vec::new());
    };
    let refused = |why: &str| format!("`--agents` {why}");
    let Ok(Value::Object(roles)) = serde_json::from_str::<Value>(text) else {
        return Err(refused("is no JSON object of roles"));
    };
    roles
        .iter()
        .map(|(name, role)| {
            let text_of = |field: &str| role.get(field).and_then(Value::as_str);
            match (text_of("description"), text_of("prompt")) {
                (Some(_), Some(_)) => Ok(name.clone()),
                _ => Err(refused(&format!(
                    "gives the role `{name}` without a description and a prompt"
                ))),
            }
        })
        .collect()
}

/// Where the key of a session comes from, as `init` says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeySource {
    /// No key: the person's own login.
    None,
    /// The variable [`KEY`].
    Variable,
}

impl KeySource {
    /// The source of the key, from the value of [`KEY`] in the environment of the process. An
    /// empty value is no key.
    pub fn of(value: Option<&OsStr>) -> Self {
        if value.is_some_and(|value| !value.is_empty()) {
            Self::Variable
        } else {
            Self::None
        }
    }

    /// The source as `apiKeySource` says it.
    pub fn word(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Variable => KEY,
        }
    }
}

/// Whether the value of [`STATES`] has the session say what it does: the page of the harness names `1` alone.
pub fn tells_states(value: Option<&OsStr>) -> bool {
    value.is_some_and(|value| value == "1")
}

impl State {
    /// The state in the harness's own spelling.
    const fn word(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::RequiresAction => "requires_action",
        }
    }
}

/// What the process said last of what goes on in its session.
#[derive(Debug, Default)]
struct GoesOn {
    state: Option<State>,
    /// What runs in the background, by the ids of the calls that began it, each with the tool of its call.
    background: Vec<(String, String)>,
}

impl GoesOn {
    /// Whether a worker runs in the background.
    fn has_a_worker(&self) -> bool {
        self.background.iter().any(|(_, tool)| tool == WORKER_TOOL)
    }
}

/// The dialect of Claude Code that writes the stream: one process of a headless session.
#[derive(Debug)]
pub struct Stream {
    started: Started,
    key: KeySource,
    /// Whether the process has said `init`.
    initialised: AtomicBool,
    /// What the process has spent since it started, in micro-dollars.
    spent: AtomicU64,
    /// The requests that the process wrote and that no answer has come to yet, shared with the
    /// dialect that reads its standard input ([`Stream::reader`]).
    open: Arc<input::Open>,
    /// The prompts that came under an id and that the session did not take up yet, shared in the same way.
    came: Arc<Mutex<Vec<input::Prompt>>>,
    /// Whether the process says what its session does ([`STATES`]).
    tells: bool,
    goes_on: Mutex<GoesOn>,
}

impl Stream {
    /// The stream of a process started so, with its key from this source.
    pub fn new(started: Started, key: KeySource) -> Self {
        Self {
            started,
            key,
            initialised: AtomicBool::new(false),
            spent: AtomicU64::new(0),
            open: Arc::default(),
            came: Arc::default(),
            tells: false,
            goes_on: Mutex::default(),
        }
    }

    /// The same stream, which says what the session does where `tells` says so ([`tells_states`]).
    #[must_use]
    pub fn telling(self, tells: bool) -> Self {
        Self { tells, ..self }
    }

    /// The dialect that reads the standard input of this process: it knows the requests that this
    /// one wrote, so that it refuses an answer to a request that the session did not make, and
    /// takes the answer to a permission under the id of its call.
    pub fn reader(&self) -> Self {
        Self {
            started: self.started.clone(),
            key: self.key,
            initialised: AtomicBool::new(false),
            spent: AtomicU64::new(0),
            open: Arc::clone(&self.open),
            came: Arc::clone(&self.came),
            tells: self.tells,
            goes_on: Mutex::default(),
        }
    }

    /// What the process said last of what goes on in its session.
    fn goes_on(&self) -> MutexGuard<'_, GoesOn> {
        self.goes_on.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The prompts that came under an id and that the session did not take up yet.
    fn came(&self) -> MutexGuard<'_, Vec<input::Prompt>> {
        self.came.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The line that says that the session takes up this prompt, where it came under an id and the process says it.
    fn takes_up(&self, said: &Said<'_>, text: &str) -> Option<Value> {
        let mut came = self.came();
        let nth = came.iter().position(|prompt| prompt.text == text)?;
        let prompt = came.remove(nth);
        let line = json!({ "command_uuid": prompt.id, "state": "started" });
        let named = ("command_lifecycle", None);
        let mut line = of_session(
            (&said.script.session, said.count, said.at_ms),
            13,
            named,
            line,
        );
        // The one line of these that has no id of its own.
        line.as_object_mut()?.remove("uuid");
        self.tells.then_some(line)
    }

    /// The line that says that the session is in this state from now on, where the process says it and the state is
    /// another one than before, or the step has it said again.
    fn state(&self, said: &Said<'_>, state: State) -> Option<Value> {
        let was = self.goes_on().state.replace(state);
        let n = if state == State::Running { 10 } else { 11 };
        let again = matches!(said.step, Step::State(_));
        (self.tells && (again || was != Some(state))).then(|| {
            system(
                said,
                n,
                "session_state_changed",
                json!({ "state": state.word() }),
            )
        })
    }

    /// The line that names the whole set of what runs in the background, after a change of it.
    fn background(&self, said: &Said<'_>) -> Value {
        let tasks: Vec<Value> = (self.goes_on().background.iter())
            .map(|(id, tool)| {
                let kind = if tool == WORKER_TOOL {
                    "local_agent"
                } else {
                    "local_bash"
                };
                json!({
                    "task_id": id,
                    "run_id": id,
                    "task_type": kind,
                    "description": tool,
                    "start_time": said.script.start_ms,
                })
            })
            .collect();
        system(
            said,
            12,
            "background_tasks_changed",
            json!({ "tasks": tasks }),
        )
    }

    /// The lines that stand before those of the step: that the session works, and what the step says of the background,
    /// of the state or of a hook.
    fn begins(&self, said: &Said<'_>) -> Vec<Value> {
        let mut lines = Vec::new();
        let works = match said.step {
            Step::Prompt { .. } => true,
            Step::Request(_) | Step::Tool { .. } | Step::Decided { .. } => said.turn.is_some(),
            _ => false,
        };
        if works {
            lines.extend(self.state(said, State::Running));
        }
        match said.step {
            Step::Prompt { text, .. } => lines.extend(self.takes_up(said, text)),
            Step::Over { id } => {
                let mut goes_on = self.goes_on();
                let were = goes_on.background.len();
                goes_on.background.retain(|(call, _)| call != id);
                let changed = goes_on.background.len() < were;
                drop(goes_on);
                lines.extend(changed.then(|| self.background(said)));
            }
            Step::State(state) => lines.extend(self.state(said, *state)),
            Step::Hook { id, point, exit } if self.started.hook_events => {
                let at = (said.script.session.as_str(), said.count, said.at_ms);
                let ran = exit.map(|exit| Ran {
                    answer: Some(Vec::new()),
                    exit: Some(exit),
                });
                if ran.is_some() || !UNSAID.contains(&point_of(point)) {
                    lines.push(hook(at, 20, (id, point), ran.as_ref()));
                }
            }
            _ => {}
        }
        lines
    }

    /// The line that stands behind those of the step, where the session waits for the person from then on or came to
    /// rest.
    fn rests(&self, said: &Said<'_>) -> Option<Value> {
        let asks = self.started.prompt_tool.is_some();
        match said.step {
            Step::Permission { .. } | Step::Question { .. } if asks => {
                self.state(said, State::RequiresAction)
            }
            Step::Stop | Step::Await(Awaited::Interrupt) if !self.goes_on().has_a_worker() => {
                self.state(said, State::Idle)
            }
            _ => None,
        }
    }

    /// Takes the id of a request that the process writes into the open requests, with the id of
    /// the call whose permission it asks for, or `None` for a question.
    fn opens(&self, line: &Value, call: Option<&str>) {
        if let Some(id) = line.get("request_id").and_then(Value::as_str) {
            self.open
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id.to_owned(), call.map(str::to_owned));
        }
    }

    /// The lines that one step writes, in their order, `init` first where it is the first.
    fn lines(&self, said: &Said<'_>) -> Vec<Value> {
        let script = said.script;
        let mut lines = Vec::new();
        if !self.initialised.swap(true, Ordering::SeqCst) {
            lines.push(self.init(script, said.count));
        }
        let session = script.session.as_str();
        let line = |kind: &str, n: u64, mut fields: Map<String, Value>| {
            fields.insert("type".into(), json!(kind));
            fields.insert("session_id".into(), json!(session));
            fields.insert("uuid".into(), json!(uuid(session, said.count, n)));
            Value::Object(fields)
        };
        let asks = self.started.prompt_tool.is_some();
        match said.step {
            Step::Prompt { text, .. } if self.started.replay => {
                lines.push(line("user", 0, user(json!(text))));
            }
            Step::Request(usage) => {
                let costs = usage.output.saturating_mul(TOKEN_MICROS);
                self.spent.fetch_add(costs, Ordering::SeqCst);
                let content = json!([{ "type": "text", "text": ANSWER }]);
                let message = message(script, said.count, usage.model.as_deref(), content);
                let mut fields = assistant(message);
                if let Some(Value::Object(message)) = fields.get_mut("message") {
                    message.insert("usage".into(), usage_of(&[usage]));
                }
                lines.push(line("assistant", 0, fields));
            }
            Step::Tool {
                id,
                name,
                input,
                ends,
                ..
            } => {
                let content = json!([{
                    "type": "tool_use",
                    "id": id,
                    "name": name,
                    "input": input_of(input),
                }]);
                let message = message(script, said.count, None, content);
                lines.push(line("assistant", 0, assistant(message)));
                if self.tells && runs_on(input) && matches!(ends, ToolEnd::Result { .. }) {
                    self.goes_on().background.push((id.clone(), name.clone()));
                    lines.push(self.background(said));
                }
                let (text, error) = match ends {
                    ToolEnd::Result { text } => (text, false),
                    ToolEnd::Failure { text } | ToolEnd::Refused { text } => (text, true),
                };
                let result = json!([{
                    "type": "tool_result",
                    "tool_use_id": id,
                    "content": text,
                    "is_error": error,
                }]);
                lines.push(line("user", 1, user(result)));
            }
            Step::Permission { id, tool, input } if asks => {
                let line = asked(session, said.count, tool, input_of(input), id);
                self.opens(&line, Some(id));
                lines.push(line);
            }
            Step::Question { id, text } if asks => {
                let input = json!({ "questions": [{ "question": text, "options": [] }] });
                let line = asked(session, said.count, ASK_TOOL, input, id);
                self.opens(&line, None);
                lines.push(line);
            }
            Step::Decided {
                id,
                tool,
                verdict: Decision::Deny,
            } => {
                let mut fields = Map::new();
                fields.insert("subtype".into(), json!("permission_denied"));
                fields.insert("tool_name".into(), json!(tool));
                fields.insert("tool_use_id".into(), json!(id));
                lines.push(line("system", 0, fields));
            }
            Step::Limit {
                window,
                used_percent,
                resets_at_ms,
            } => {
                let resets = script
                    .start_ms
                    .saturating_add(i64::try_from(*resets_at_ms).unwrap_or(i64::MAX))
                    / 1000;
                let status = if *used_percent >= 100 {
                    "rejected"
                } else {
                    "allowed_warning"
                };
                let mut fields = Map::new();
                fields.insert(
                    "rate_limit_info".into(),
                    json!({
                        "status": status,
                        "resetsAt": resets,
                        "rateLimitType": window,
                        "utilization": f64::from(*used_percent) / 100.0,
                    }),
                );
                lines.push(line("rate_limit_event", 0, fields));
            }
            Step::Stop => {
                let mut fields = result(said);
                if let Some(most) = most_of(&self.started) {
                    let spent = self.spent.load(Ordering::SeqCst);
                    capped(&mut fields, spent, most);
                }
                lines.push(line("result", 0, fields));
            }
            _ => {}
        }
        lines
    }

    /// The line `init` of the process.
    fn init(&self, script: &Script, count: u64) -> Value {
        let mode = self.started.permission_mode.as_deref().unwrap_or("default");
        json!({
            "type": "system",
            "subtype": "init",
            "cwd": script.workspace,
            "session_id": script.session,
            "tools": TOOLS,
            "mcp_servers": [],
            "model": script.model,
            "permissionMode": mode,
            "slash_commands": [],
            "apiKeySource": self.key.word(),
            "claude_code_version": script.version.as_deref().unwrap_or_default(),
            "output_style": "default",
            "agents": roles(&self.started).unwrap_or_default(),
            "skills": [],
            "plugins": [],
            "uuid": uuid(&script.session, count, 9),
        })
    }
}

/// A line `system` of this subtype with these fields, in the keys that Claude Code 2.1.354 was seen to write.
fn system(said: &Said<'_>, n: u64, subtype: &str, line: Value) -> Value {
    let at = (said.script.session.as_str(), said.count, said.at_ms);
    of_session(at, n, ("system", Some(subtype)), line)
}

/// The lines of the one step that a session says: the session, the count of the step and its time.
type At<'a> = (&'a str, u64, i64);

/// The line on the `nth` command that the hooks of `--settings` run for this input, at the step of this count and
/// this time: that it began, or how it `ran`. `None` at a point of [`UNSAID`], in a worker, whose hooks the stream of
/// its parent would say, and where the input does not read.
pub fn of_a_hook(
    (input, count, nth, at_ms): (&[u8], u64, u64, i64),
    ran: Option<&Ran>,
) -> Option<Emitted> {
    let input: Value = serde_json::from_slice(input).ok()?;
    let word = |key: &str| input.get(key).and_then(Value::as_str);
    let (session, point) = (word("session_id")?, word("hook_event_name")?);
    if UNSAID.contains(&point) || word("agent_id").is_some() {
        return None;
    }
    let name = word("tool_name").map_or_else(|| point.to_owned(), |tool| format!("{point}:{tool}"));
    let id = uuid(session, count, 40 + nth);
    let line = hook((session, count, at_ms), 100 + 2 * nth, (&id, &name), ran);
    Some(written(&line))
}

/// The line that says that the hook `id` of this name began, or how it `ran`.
fn hook(at: At<'_>, n: u64, (id, name): (&str, &str), ran: Option<&Ran>) -> Value {
    let mut fields = json!({ "hook_id": id, "hook_name": name, "hook_event": point_of(name) });
    let Some(ran) = ran else {
        return of_session(at, n, ("system", Some("hook_started")), fields);
    };
    let outcome = match (&ran.answer, ran.exit) {
        (_, Some(0)) => "success",
        (None, None) => "cancelled",
        _ => "error",
    };
    for key in ["output", "stdout", "stderr"] {
        fields[key] = json!(HOOK_WROTE);
    }
    fields["outcome"] = json!(outcome);
    if let Some(exit) = ran.exit {
        fields["exit_code"] = json!(exit);
    }
    of_session(at, n + 1, ("system", Some("hook_response")), fields)
}

/// The point of the hook of this name, which has the tool of its call behind a colon.
fn point_of(name: &str) -> &str {
    name.split(':').next().unwrap_or(name)
}

/// A line as it stands on the stream.
fn written(line: &Value) -> Emitted {
    Emitted {
        surface: Surface::Stream,
        bytes: format!("{line}\n").into_bytes(),
        answered: false,
    }
}

/// A line of this type, and of this subtype where it has one, with these fields and those that each line has that says
/// what goes on.
fn of_session(
    (session, count, at_ms): At<'_>,
    n: u64,
    (kind, subtype): (&str, Option<&str>),
    mut line: Value,
) -> Value {
    line["type"] = json!(kind);
    if let Some(subtype) = subtype {
        line["subtype"] = json!(subtype);
    }
    line["session_id"] = json!(session);
    line["uuid"] = json!(uuid(session, count, n));
    let written = Timestamp::from_unix_millis(at_ms).map(|at| at.to_string());
    line["written_at"] = json!(written.unwrap_or_default());
    line
}

/// Whether the input of a call has what it starts run on in the background.
fn runs_on(input: &str) -> bool {
    input_of(input)["run_in_background"] == json!(true)
}

/// The fields of a line `user` of this content.
fn user(content: Value) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert(
        "message".into(),
        json!({ "role": "user", "content": content }),
    );
    fields.insert("parent_tool_use_id".into(), Value::Null);
    fields
}

/// The fields of a line `assistant` of this message.
fn assistant(message: Value) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("message".into(), message);
    fields.insert("parent_tool_use_id".into(), Value::Null);
    fields
}

/// A message of the model, under the id of the step that says it.
fn message(script: &Script, count: u64, model: Option<&str>, content: Value) -> Value {
    json!({
        "id": format!("msg_{:024}", count),
        "type": "message",
        "role": "assistant",
        "model": model.unwrap_or(&script.model),
        "content": content,
        "stop_reason": null,
        "stop_sequence": null,
    })
}

/// The input of a tool call as Claude Code states it, an object: the input itself where it is a
/// JSON object, and else the text under `input`.
pub(super) fn input_of(input: &str) -> Value {
    match serde_json::from_str::<Value>(input) {
        Ok(object @ Value::Object(_)) => object,
        _ => json!({ "input": input }),
    }
}

/// The line that asks the standard input whether a tool call may run.
fn asked(session: &str, count: u64, tool: &str, input: Value, id: &str) -> Value {
    json!({
        "type": "control_request",
        "request_id": uuid(session, count, 2),
        "request": {
            "subtype": "can_use_tool",
            "tool_name": tool,
            "input": input,
            "permission_suggestions": [],
            "tool_use_id": id,
        },
    })
}

/// The usage of these requests, summed, in Claude Code's fields.
fn usage_of(usages: &[&Usage]) -> Value {
    let sum = |field: fn(&Usage) -> u64| usages.iter().map(|usage| field(usage)).sum::<u64>();
    json!({
        "input_tokens": sum(|usage| usage.input),
        "cache_creation_input_tokens": sum(|usage| usage.cache_write),
        "cache_read_input_tokens": sum(|usage| usage.cache_read),
        "output_tokens": sum(|usage| usage.output),
    })
}

/// The fields of the line `result` of the turn that this step ends: of the whole turn, from the prompt that began it,
/// also where another prompt joined it.
fn result(said: &Said<'_>) -> Map<String, Value> {
    let steps = &said.script.steps;
    let at = |count: u64| {
        usize::try_from(count)
            .ok()
            .and_then(|index| steps.get(index))
            .map_or(0, |timed| timed.at_ms)
    };
    let begun = super::begun(said.script, said.count).last().copied();
    let from = said.turn.and(begun).unwrap_or(said.count);
    let turn: Vec<&Step> = (from..=said.count)
        .filter_map(|count| usize::try_from(count).ok())
        .filter_map(|index| steps.get(index))
        .map(|timed| &timed.step)
        .collect();
    let usages: Vec<&Usage> = turn
        .iter()
        .filter_map(|step| match step {
            Step::Request(usage) => Some(usage),
            _ => None,
        })
        .collect();
    let denials: Vec<Value> = turn
        .iter()
        .filter_map(|step| match step {
            Step::Decided {
                id,
                tool,
                verdict: Decision::Deny,
            } => Some(json!({ "tool_name": tool, "tool_use_id": id })),
            _ => None,
        })
        .collect();
    let mut fields = Map::new();
    fields.insert("subtype".into(), json!("success"));
    fields.insert("is_error".into(), json!(false));
    fields.insert(
        "duration_ms".into(),
        json!(at(said.count).saturating_sub(at(from))),
    );
    fields.insert(
        "duration_api_ms".into(),
        json!(usages.iter().map(|usage| usage.takes_ms).sum::<u64>()),
    );
    fields.insert("num_turns".into(), json!(usages.len()));
    fields.insert("result".into(), json!(ANSWER));
    fields.insert("stop_reason".into(), json!("end_turn"));
    fields.insert("total_cost_usd".into(), json!(0));
    fields.insert("usage".into(), usage_of(&usages));
    fields.insert("permission_denials".into(), Value::Array(denials));
    fields
}

/// Says in the fields of a `result` what a process under a cap has spent, and that it has reached the cap where
/// it has: the turn ended so gives no answer.
fn capped(fields: &mut Map<String, Value>, spent: u64, most: Money) {
    let dollars = format!("{}.{:06}", spent / 1_000_000, spent % 1_000_000);
    let dollars = dollars.parse::<f64>().unwrap_or_default();
    fields.insert("total_cost_usd".into(), json!(dollars));
    if spent >= most.micros() {
        fields.insert("subtype".into(), json!("error_max_budget_usd"));
        fields.insert("is_error".into(), json!(true));
        fields.remove("result");
    }
}

/// An id in the form of a UUID, the same for the same session, step and line wherever it is
/// made: the FNV-1a hash of the session, then the line within its step, then the place of the
/// step.
fn uuid(session: &str, count: u64, n: u64) -> String {
    let hash = session
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        hash >> 32,
        (hash >> 16) & 0xffff,
        hash & 0xfff,
        n & 0xfff,
        count & 0xffff_ffff_ffff
    )
}

impl Dialect for Stream {
    fn harness(&self) -> &str {
        HARNESS
    }

    fn says(&self, said: &Said<'_>, surfaces: &Surfaces) -> Vec<Emitted> {
        let mut emitted = Claude.says(said, surfaces);
        if said.moment == Moment::Before
            || said.script.parent.is_some()
            || !surfaces.0.contains(&Surface::Stream)
        {
            return emitted;
        }
        let mut lines = self.begins(said);
        lines.extend(self.lines(said));
        lines.extend(self.rests(said));
        emitted.extend(lines.iter().map(written));
        emitted
    }

    fn reads(&self, surface: Surface, answer: &[u8]) -> Verdict {
        Claude.reads(surface, answer)
    }

    fn started(&self, args: &[String]) -> Result<Started, String> {
        Claude.started(args)
    }

    fn takes(&self, line: &[u8]) -> Option<Came> {
        self.came().extend(input::under_an_id(line));
        input::takes(line, &self.open)
    }

    fn refuses(&self, line: &[u8]) -> Option<String> {
        input::refuses(line, &self.open)
    }

    fn replies(&self, line: &[u8]) -> Option<Vec<u8>> {
        input::replies(line, &self.open, self.started.replay)
    }
}

#[cfg(test)]
mod tests;
