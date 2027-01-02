//! The stream of a launched session: what a session that Hive launched writes on its standard
//! output, one JSON object a line, turned into events with the same keys as the hooks give.
//!
//! The hooks of the profile run in a launched session as in one started by hand (B12's setup), so
//! the stream writes what they do not say, and what both say it writes under the one id that the
//! harness's own id derives, so that the store keeps the first and writes nothing new:
//!
//! | Line | Events | Their ids |
//! |---|---|---|
//! | `system` `init` | `session.started` where Hive holds no start of the session, as `SessionStart` writes it; `session.reported` on the start with the model and the account of the session; `session.given` on the start with its tools, servers, skills and mode of permissions | the start derived from the session's id, as the hook derives it; each report on the start, from the stream |
//! | `control_request` `can_use_tool` | `permission.requested` of the call that waits, at the agent and the turn of that call | derived from the `tool_use_id` |
//! | `system` `permission_denied` | `permission.decided` as `deny` and `tool.finished` as `refused`, as `PermissionDenied` writes them | derived from the `tool_use_id` |
//! | `command_lifecycle` with the `state` `started`, of a prompt that Hive gave the session ([`begun`]) | `session.prompt_reached` | derived from the `command_uuid`, which is the id that Hive gave the prompt |
//! | `system` `task_notification` with the status `stopped`, or `task_updated` with `killed`, of a worker | `agent.finished` of that worker as `stopped`: an interrupt kills it, and no hook tells its end | derived from the worker's id, as `SubagentStop` derives it |
//! | `rate_limit_event` | `account.limit_observed` of the account that Hive gave the session, where the declaration names the stream as the writer of that kind, by the rules of [`limits`] | made |
//!
//! One event comes of no line. The harness writes none when a call that waited may run, so the control
//! says it once the session was given the yes ([`observe_allowed`]).
//!
//! Every other line gives no event, and is named as not read ([`passed`]): the calls and their
//! ends, the turns and their ends are the hooks'. One of them says that the session has reached its cap
//! ([`spent`]). A model request is not written yet: no line of the stream names the
//! prompt of its turn as the hooks name it, which the live sitting confirms.
//!
//! A request names no session and no turn. The session is the launch's, which the reader of the
//! launch gives; the agent and the turn are those of the call that waits, which the hook
//! `PreToolUse` gave before the harness asked, from what Hive holds open in the session
//! ([`hive_adapter::Known::standing`]). A request of a call that Hive does not hold open, and a
//! denial of one, gives nothing, and the skip says why.
//!
//! In a session that Hive launched, every request of a permission is keyed by the call's
//! `tool_use_id` (T130). The stream always opens its request under the id that the call's
//! `tool_use_id` derives, whatever request of the hook `PermissionRequest` stands, and the
//! control holds the request before the line's events are taken ([`waits`]), so that no answer to
//! it can come too early. The hooks derive the same id where they can name the call (B12), so
//! whichever source comes second opens nothing. A request of the hook that names no call is
//! never joined to a call by its tool or its turn: until the hooks key it, a session whose hook
//! comes first shows two requests for one call, of which the stream's is the one answered.
//!
//! The line that tells that a piece of work was stopped names it by an id alone, and not whether it was a worker
//! or a command. The line of its start does (`task_started`), so the reader of a session keeps the ids of the
//! workers that began in it ([`task`]) and gives the end of those alone ([`observe_stopped`]). A worker that came
//! to its own end is the hook's. The forms of these lines are those of live sessions of 2.1.354.
//!
//! Only `init` names the version of the harness. Every other line has the version that the reader
//! states beside it ([`hive_adapter::Input::stated`]): the version that the session's own `init`
//! named ([`init_version`]), and before that `init` the version that the launch read from the
//! program before it started the session. A version that is tested gives the token of the session
//! ([`Observed::tested`]); another, or none, is observed with a warning and gives no token.
//!
//! The harness states no time on these lines, so the time of an event is the clock's. The control
//! gives a limit the time at which its line came ([`super::control::Observing::came`]).
//!
//! The control reads the same lines for the requests that wait for Hive's answer ([`waits`]): a
//! `can_use_tool` opens one under the `tool_use_id` of its call, with the `request_id` and the
//! input that the answer names. The input stays as the session wrote it, byte for byte, so that a yes
//! lets that call run and no other. Whoever keeps the stream masks the secrets in it, and says so on the
//! line ([`MASKED`]): the input of such a request is not the one that the session wrote, and no yes goes
//! to it ([`Waiting::masked`]). A request is closed by the first of these:
//!
//! | Line | Closes |
//! |---|---|
//! | `user` with the `tool_result` of a call, or `system` `permission_denied` of it | the request of that call |
//! | `control_cancel_request` | the request of that `request_id` |
//! | `result` | every request of the main thread, whose turn ended, and none of a worker |
//! | `system` `task_notification` or `task_updated` that says that a worker ended | every request of that worker |
//! | `control_response` `success` under an id that this control gave | every request that stands before this line, also one that came after the interrupt went out: the session did the interrupt that Hive asked for ([`Waits::Answered`]) |
//!
//! Under the `request_id` of a request of the session, a `control_response` is the answer that the session was
//! given: the harness writes it back, as `--replay-user-messages` makes it. The line closes nothing. Nobody is
//! told of that request any more, and it stays for an answer that is given again after a restart: whoever keeps
//! the session has the record of the one that it was given. Every other request waits on. Under any other id
//! the line says nothing, and an `error` to an interrupt closes nothing.
//!
//! An answered request that stays goes by the lines of the table, as every other one does. For the agents of
//! a workflow no line says the result of a call or their end, so after a start of the daemon their answered
//! requests stay until the session ends or did an interrupt. They hold nothing up.
//!
//! A worker in the background goes on after the turn that started it, and so does what it asks. Claude Code
//! 2.1.354 was seen to do so:
//!
//! - The lines of a worker hold its `agent_id`, and the call that started it as `parent_tool_use_id`. Its
//!   `can_use_tool` holds its `agent_id` too.
//! - The request of a worker in the background waits on past the `result` of the turn that started it and past
//!   that of the next turn, and a yes after that lets the call run.
//! - A worker that ended says so in both lines of its task. One that is taken up again keeps its `task_id` and
//!   gets a new `run_id`.
//! - An interrupt takes back each request that waits by a `control_cancel_request`, and is answered after that.
//!   It ends every worker: one in the background before the answer, one in the foreground after it.
//! - The agents of a workflow name themselves in their requests alone. No line says their calls, the results
//!   of those or the end of each.
//!
//! The control goes by whatever names the worker: the request, the line of its call ([`Waits::Called`]), or
//! the hook of that call ([`made_by_worker`]), by which the item of the request goes too. Where nothing names
//! one, the main thread asked. What the hook alone said is not known again from a stream that is read again
//! after the turn of the call ended.
//!
//! Half of a character, which the harness writes as an escape where a text was cut, is read as U+FFFD
//! wherever it stands in a line, and hides nothing that stands beside it.

use std::borrow::Cow;

use hive_adapter::{
    Asked, Cx, Declaration, HarnessVersion, Input, Observed, OpenCall, Seen, Skipped, Tested, Tree,
    Warning,
};
use hive_core::account::Limit;
use hive_core::clock::draw;
use hive_core::event::workspace::Folder;
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReportKey, Source, agent,
    permission, session, tool,
};
use hive_core::id::{AgentId, ExternalId, RANDOM_BYTES, ReportedName, SessionId, TurnId};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_rules::guard::halves::made_whole;
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;

use crate::hooks::class;

pub mod limits;

#[cfg(test)]
mod tests;

/// The member by which a line of the stream says that something in it was masked before it was stored, and
/// that is [`UNSEARCHED`] where no secret was found. The harness writes no such member.
pub const MASKED: &str = "hive_masked";

/// What [`MASKED`] is in a line of which a part could not be searched, and in which no secret was found.
pub const UNSEARCHED: &str = "unsearched";

/// Why a line is not as the harness wrote it ([`MASKED`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Masked {
    /// A secret was found in it, and its name stands there.
    Secret,
    /// None was found, and a part of it could not be searched. Words stand in the place of that part.
    Unsearched,
}

/// The skip of a line that does not read as a line of the stream.
pub const NOT_A_LINE: Skipped = Skipped::Unreadable {
    what: "a line that does not read as a line of the stream of Claude Code",
};

/// The skip of a line that names another session than the launch's.
pub const ANOTHER_SESSION: Skipped = Skipped::Unreadable {
    what: "a line of the stream that names another session than the launch's",
};

/// The skip of a line that names no session, where no launch says whose it is.
pub const NO_SESSION: Skipped = Skipped::Unreadable {
    what: "a line of the stream that names no session, read with no launch that says whose it is",
};

/// The skip of a line whose type is no name.
pub const NO_TYPE: Skipped = Skipped::Unreadable {
    what: "a line of the stream whose type is no name",
};

/// The skip of a start that names no folder.
pub const NO_FOLDER: Skipped = Skipped::Unreadable {
    what: "a start of a session in the stream that names no folder",
};

/// The skip of a request or a denial that names no tool or no call.
pub const NO_CALL: Skipped = Skipped::Unreadable {
    what: "a request or a denial in the stream that names no tool or no id of its call",
};

/// The skip of a request or a denial of a call that Hive does not hold open.
pub const NOT_OPEN: Skipped = Skipped::Unreadable {
    what: "a request or a denial in the stream of a call that Hive does not hold open",
};

/// One line of the stream, by its `type`, with what the reader takes of it.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Line {
    /// A line of the system, by its `subtype`.
    System(Box<System>),
    /// A request of the harness that waits for Hive's answer.
    ControlRequest(ControlRequest),
    /// A limit of the account ([`limits`]).
    RateLimitEvent,
    /// A line of a type that the reader takes nothing of.
    #[serde(other)]
    Other,
}

/// A line of the system: `init` and `permission_denied` are read, and every other passes.
#[derive(Clone, Debug, Deserialize)]
struct System {
    subtype: String,
    session_id: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    #[serde(rename = "permissionMode")]
    permission_mode: Option<String>,
    claude_code_version: Option<String>,
    #[serde(rename = "apiKeySource")]
    api_key_source: Option<String>,
    tools: Option<Vec<Value>>,
    mcp_servers: Option<Vec<Value>>,
    skills: Option<Vec<Value>>,
    tool_name: Option<String>,
    tool_use_id: Option<String>,
}

/// A request of the harness that waits for an answer.
#[derive(Clone, Debug, Deserialize)]
struct ControlRequest {
    request: Request,
}

/// What a request asks, by its `subtype`: `can_use_tool` is read, and every other passes.
#[derive(Clone, Debug, Deserialize)]
struct Request {
    subtype: String,
    tool_name: Option<String>,
    tool_use_id: Option<String>,
}

/// The keys of a request that waits for an answer, each read on its own, so that one of another form hides
/// no other.
#[derive(Deserialize)]
struct Asks<'a> {
    #[serde(borrow)]
    subtype: Option<&'a RawValue>,
    #[serde(borrow)]
    tool_name: Option<&'a RawValue>,
    #[serde(borrow)]
    tool_use_id: Option<&'a RawValue>,
    #[serde(borrow)]
    agent_id: Option<&'a RawValue>,
}

/// The input of the call that a `can_use_tool` asks about, as the line holds it.
#[derive(Deserialize)]
struct Asking {
    request: AskedInput,
}

/// The one key of the request that [`Asking`] reads.
#[derive(Deserialize)]
struct AskedInput {
    input: Option<Box<RawValue>>,
}

/// A request of a call's permission that waits for Hive's answer, as the control keeps it
/// ([`super::control`]).
#[derive(Clone, Debug)]
pub struct Waiting {
    /// The id of the request, under which the answer goes.
    pub request: String,
    /// The tool of the call, and no words where the line names none.
    pub tool: String,
    /// The input of the call, byte for byte as the session asked for it, an object. Of a request that is not
    /// whole, all that the line says of it.
    pub input: Box<RawValue>,
    /// Whether the line has all that an answer needs: the id of the request, the tool, the id of the call
    /// and its input. No answer goes to a request that is not whole.
    pub whole: bool,
    /// Whether something in the line was masked, and why. A yes sends the input back, and would let another
    /// call run than the one that asked.
    pub masked: Option<Masked>,
    /// The worker that asks, where the request or the line of its call names one.
    pub worker: Option<Worker>,
}

/// A worker inside the session, as the lines of the stream name it. A line can name one in a form that does
/// not read, and then says no more than that it is a worker's.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Worker {
    /// The harness's id of it: the `agent_id` of what it says and asks, and the `task_id` of what is said of it.
    pub id: Option<String>,
    /// The id of the call that started it.
    pub started_by: Option<String>,
}

impl Worker {
    /// Whether both name the same worker: by its id where both know it, since one call can start several,
    /// and else by the call that started it.
    pub fn is(&self, other: &Self) -> bool {
        match (&self.id, &other.id) {
            (Some(id), Some(other)) => id == other,
            _ => self.started_by.is_some() && self.started_by == other.started_by,
        }
    }
}

impl Waiting {
    /// Whether the request is whole and names its call, which is `call`, and its tool: both ids read.
    pub fn names(&self, call: &str) -> bool {
        self.whole
            && ExternalId::from_reported(call).is_ok()
            && ExternalId::from_reported(&self.tool).is_ok()
    }

    /// The request with nothing that names it, or its call.
    pub fn unnamed(&self) -> Self {
        Self {
            request: String::new(),
            tool: String::new(),
            whole: false,
            ..self.clone()
        }
    }
}

impl PartialEq for Waiting {
    /// Two inputs are the same where they hold the same bytes.
    fn eq(&self, other: &Self) -> bool {
        self.request == other.request
            && self.tool == other.tool
            && self.input.get() == other.input.get()
            && self.whole == other.whole
            && self.worker == other.worker
    }
}

/// What one line of the stream says of the requests that wait for Hive's answer.
#[derive(Clone, PartialEq, Debug)]
pub enum Waits {
    /// The harness asks for the permission of the call under this `tool_use_id`, which is empty where the
    /// line names none.
    Asked(String, Waiting),
    /// These calls ran or were refused, so no request of theirs waits any longer: a `user` line
    /// with their `tool_result`, or a `system` `permission_denied` of one.
    Closed(Vec<String>),
    /// The harness took back the request under this `request_id` (`control_cancel_request`), so
    /// it waits no longer.
    Cancelled(String),
    /// The turn of the main thread ended (`result`), and no request of that thread waits any longer.
    /// One of a worker may, since a worker in the background goes on.
    Ended,
    /// This worker makes the calls under these ids (`assistant`), each of which may ask next.
    Called(Vec<String>, Worker),
    /// The worker of this `task_id` started its run of this `run_id` (`system` `task_started`). One that is
    /// taken up again starts another run. A task of another kind, as a command of the shell, says nothing.
    Runs(String, String),
    /// This worker ended, in the run of this `run_id` where the line names one (`system` `task_notification` or
    /// `task_updated`), so nothing that it asked waits any longer.
    WorkerEnded(Worker, Option<String>),
    /// The request of this `request_id` was answered (`control_response`), and whether by a `success`. It is one
    /// of Hive to the session, or one of the session, whose answer the harness writes back: the id alone
    /// tells which.
    ///
    /// Hive asks a session for an interrupt and for nothing else ([`crate::steer::interrupt`]). One that was done ended
    /// the turn and every worker, also those in the background, so nothing that was asked before its answer
    /// waits any longer. By the types of the Agent SDK the harness spares the workers where its host declares
    /// that it stops each by itself, and Hive does not.
    Answered(String, bool),
}

/// The kind of a task that is a worker (`task_type`).
const WORKER: &str = "local_agent";

/// How a task ended that ended, in `task_notification` and in `task_updated`. One that is `pending`, `running`
/// or `paused` did not.
const ENDS: [&str; 4] = ["completed", "failed", "stopped", "killed"];

/// The line with U+FFFD in place of each half of a character ([`made_whole`]), which the harness
/// writes as an escape where a text was cut. JSON takes such an escape and no text of Rust holds
/// one, so that without this the whole line would not read. A line that is no UTF-8 stays as it is.
pub(super) fn whole(line: &[u8]) -> Cow<'_, [u8]> {
    match core::str::from_utf8(line).map(made_whole) {
        Ok(Cow::Owned(text)) => Cow::Owned(text.into_bytes()),
        Ok(Cow::Borrowed(_)) | Err(_) => Cow::Borrowed(line),
    }
}

/// Whether a line of the stream says that its session works or worked: a prompt, an answer, the end of a turn, or a
/// request for a permission. One that does not read may be such a line, and counts as one.
pub fn is_work(line: &[u8]) -> bool {
    match serde_json::from_slice::<Told<'_>>(&whole(line)) {
        Ok(told) => match told.kind.as_str() {
            "user" | "assistant" | "result" => true,
            "control_request" => waits(line).is_some(),
            _ => false,
        },
        Err(_) => !line.trim_ascii().is_empty(),
    }
}

/// What a line of the stream says of the requests that wait, or `None` where it says nothing of
/// them. Half of a character anywhere in the line hides nothing of it, and stays in the input that
/// a yes sends back. A `can_use_tool` without its `request_id`, its tool, the id of its call or its input
/// waits as every other does, and for no answer that Hive could give ([`Waiting::whole`]): a yes sends the
/// input as the session asked for it, and an input made up in its place would not be that.
pub fn waits(line: &[u8]) -> Option<Waits> {
    let whole = whole(line);
    let told: Told<'_> = serde_json::from_slice(&whole).ok()?;
    match told.kind.as_str() {
        "control_request" => {
            let text = |value: Option<&RawValue>| value.and_then(read::<String>);
            let asked = told.request?;
            let request: Asks<'_> = read(asked)?;
            if text(request.subtype)? != "can_use_tool" {
                return None;
            }
            let (tool, call) = (text(request.tool_name), text(request.tool_use_id));
            // Of the line as it came, and not of the one made whole.
            let input = serde_json::from_slice::<Asking>(line);
            let input = input.ok().and_then(|asking| asking.request.input);
            let agent = request.agent_id.filter(|agent| agent.get() != "null");
            let whole = text(told.request_id).is_some()
                && tool.is_some()
                && call.as_ref().is_some_and(|call| !call.is_empty())
                && input.is_some()
                && agent.is_none_or(|agent| read::<String>(agent).is_some());
            let waiting = Waiting {
                request: told.request_id.map(id_text).unwrap_or_default(),
                tool: tool.unwrap_or_default(),
                input: input.filter(|_| whole).unwrap_or_else(|| asked.to_owned()),
                whole,
                masked: told.hive_masked.map(|says| {
                    if read::<String>(says).is_some_and(|says| says == UNSEARCHED) {
                        Masked::Unsearched
                    } else {
                        Masked::Secret
                    }
                }),
                worker: agent.map(|agent| Worker {
                    id: read(agent),
                    started_by: None,
                }),
            };
            Some(Waits::Asked(call.unwrap_or_default(), waiting))
        }
        "assistant" => {
            let names = |value: Option<&RawValue>| value.is_some_and(|value| value.get() != "null");
            if !names(told.agent_id) && !names(told.parent_tool_use_id) {
                return None;
            }
            let worker = Worker {
                id: told.agent_id.and_then(read),
                started_by: told.parent_tool_use_id.and_then(read),
            };
            let blocks: Vec<&RawValue> = read(read::<Message<'_>>(told.message?)?.content)?;
            let called: Vec<String> = blocks
                .into_iter()
                .filter_map(read::<CallBlock>)
                .map(|block| block.id)
                .collect();
            (!called.is_empty()).then_some(Waits::Called(called, worker))
        }
        "user" => {
            let blocks: Vec<&RawValue> = read(read::<Message<'_>>(told.message?)?.content)?;
            let closed: Vec<String> = blocks
                .into_iter()
                .filter_map(read::<Block>)
                .filter(|block| block.kind == "tool_result")
                .map(|block| block.tool_use_id)
                .collect();
            (!closed.is_empty()).then_some(Waits::Closed(closed))
        }
        "system" => {
            let subtype: String = read(told.subtype?)?;
            let run = told.run_id.and_then(read);
            let status = match subtype.as_str() {
                "permission_denied" => return Some(Waits::Closed(vec![read(told.tool_use_id?)?])),
                "task_started" => {
                    let kind: Option<String> = told.task_type.and_then(read);
                    let worker = kind.is_none_or(|kind| kind == WORKER);
                    return worker.then_some(Waits::Runs(read(told.task_id?)?, run?));
                }
                "task_notification" => told.status,
                "task_updated" => read::<Patch<'_>>(told.patch?)?.status,
                _ => None,
            };
            let ended = ENDS.contains(&read::<String>(status?)?.as_str());
            let worker = Worker {
                id: told.task_id.and_then(read),
                started_by: told.tool_use_id.and_then(read),
            };
            ended.then_some(Waits::WorkerEnded(worker, run))
        }
        "control_cancel_request" => Some(Waits::Cancelled(id_text(told.request_id?))),
        "control_response" => {
            let answer: Answer<'_> = read(told.response?)?;
            let done = answer.subtype.and_then(read::<String>);
            let done = done.is_some_and(|subtype| subtype == "success");
            Some(Waits::Answered(id_text(answer.request_id?), done))
        }
        "result" => Some(Waits::Ended),
        _ => None,
    }
}

/// The id of a request as text: its own words, or those of the line where it is no text.
fn id_text(id: &RawValue) -> String {
    read(id).unwrap_or_else(|| id.get().to_owned())
}

/// The value as a `T`, or `None` where it has another form.
fn read<'a, T: Deserialize<'a>>(value: &'a RawValue) -> Option<T> {
    serde_json::from_str(value.get()).ok()
}

/// The keys of a line that say what waits, each read on its own. What the line holds beside them is
/// passed over, however deep it is nested.
#[derive(Deserialize)]
struct Told<'a> {
    #[serde(rename = "type")]
    kind: String,
    #[serde(borrow)]
    subtype: Option<&'a RawValue>,
    #[serde(borrow)]
    request_id: Option<&'a RawValue>,
    #[serde(borrow)]
    request: Option<&'a RawValue>,
    #[serde(borrow)]
    message: Option<&'a RawValue>,
    #[serde(borrow)]
    tool_use_id: Option<&'a RawValue>,
    #[serde(borrow)]
    agent_id: Option<&'a RawValue>,
    #[serde(borrow)]
    parent_tool_use_id: Option<&'a RawValue>,
    #[serde(borrow)]
    task_id: Option<&'a RawValue>,
    #[serde(borrow)]
    task_type: Option<&'a RawValue>,
    #[serde(borrow)]
    run_id: Option<&'a RawValue>,
    #[serde(borrow)]
    status: Option<&'a RawValue>,
    #[serde(borrow)]
    patch: Option<&'a RawValue>,
    #[serde(borrow)]
    response: Option<&'a RawValue>,
    /// [`MASKED`].
    #[serde(borrow)]
    hive_masked: Option<&'a RawValue>,
}

/// The message of a `user` line.
#[derive(Deserialize)]
struct Message<'a> {
    #[serde(borrow)]
    content: &'a RawValue,
}

/// A block of a message that names a call.
#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    tool_use_id: String,
}

/// A block of a message that makes a call, which is the one kind of block with an id.
#[derive(Deserialize)]
struct CallBlock {
    id: String,
}

/// What a `control_response` answers, and how.
#[derive(Deserialize)]
struct Answer<'a> {
    #[serde(borrow)]
    subtype: Option<&'a RawValue>,
    #[serde(borrow)]
    request_id: Option<&'a RawValue>,
}

/// What changed of a task (`task_updated`).
#[derive(Deserialize)]
struct Patch<'a> {
    #[serde(borrow)]
    status: Option<&'a RawValue>,
}

/// The session of a line, in its tree, with what the reading needs of the context.
struct Place<'a> {
    declaration: &'a Declaration,
    tree: Tree,
    session: &'a ExternalId,
    cx: &'a Cx<'a>,
}

/// Where the session `session` stands: as Hive holds it, or as one that was started by hand.
fn tree_of(declaration: &Declaration, session: &ExternalId, cx: &Cx<'_>) -> Tree {
    cx.known.session(session).unwrap_or_else(|| {
        Tree::by_hand(
            &declaration.harness,
            declaration.session_ids,
            cx.node,
            session,
        )
    })
}

/// The worker that asks in `observed`, with its session, where the call is not of the session's own agent. A
/// request that [`observe`] tells has the agent of its call as Hive holds it, which the hook of the call named,
/// whatever the stream says of it. The item of the request goes by that agent, and so does what waits.
pub fn made_by_worker(
    declaration: &Declaration,
    observed: &Observed,
    session: &ExternalId,
    cx: &Cx<'_>,
) -> Option<(SessionId, AgentId)> {
    let asks = |event: &&Event| matches!(event.data, Data::PermissionRequested(_));
    let request = observed.events.iter().find(asks)?;
    let own = tree_of(declaration, session, cx).agent;
    let (of, agent) = (request.session?, request.agent?);
    (agent != own).then_some((of, agent))
}

/// The version that a line names where it is the `init` of the session `session`, or of no session
/// named: `None` where the line is no such `init`, and `Some(None)` where it is one that names no
/// version that reads.
pub fn init_version(bytes: &[u8], session: &ExternalId) -> Option<Option<HarnessVersion>> {
    let Ok(Line::System(system)) = serde_json::from_slice::<Line>(&whole(bytes)) else {
        return None;
    };
    let another = system
        .session_id
        .as_deref()
        .is_some_and(|named| named != session.as_str());
    if system.subtype != "init" || another {
        return None;
    }
    Some(
        system
            .claude_code_version
            .as_deref()
            .and_then(|text| HarnessVersion::from_reported(text).ok()),
    )
}

/// Where the session `session` has its key from, by a line that is its `init`: the word of the harness, or nothing
/// where the line names none. `None` where the line is no such `init`.
pub fn key_source(bytes: &[u8], session: &ExternalId) -> Option<Option<String>> {
    let Ok(Line::System(system)) = serde_json::from_slice::<Line>(&whole(bytes)) else {
        return None;
    };
    let named = system.session_id.as_deref();
    let is_its_own = named.is_none_or(|named| named == session.as_str());
    (system.subtype == "init" && is_its_own).then_some(system.api_key_source)
}

/// Turns one line of a stream into events where no launch says whose it is, as the adapter reads one
/// that it is handed: the line of the session that it names. A line that names none is skipped.
pub fn observe_named(declaration: &Declaration, input: Input<'_>, cx: &Cx<'_>) -> Observed {
    /// What names the session of a line.
    #[derive(Deserialize)]
    struct Named {
        session_id: Option<String>,
    }
    let session = serde_json::from_slice::<Named>(input.bytes)
        .ok()
        .and_then(|named| ExternalId::from_reported(named.session_id?.as_str()).ok());
    if let Some(session) = session {
        return observe(declaration, input, &session, cx);
    }
    let mut observed = Observed::default();
    token(declaration, input.stated.cloned(), &mut observed);
    observed.skipped.push(NO_SESSION);
    observed
}

/// Turns one line of the stream of the launched session `session` into events.
pub fn observe(
    declaration: &Declaration,
    input: Input<'_>,
    session: &ExternalId,
    cx: &Cx<'_>,
) -> Observed {
    let mut observed = Observed::default();
    let Ok(line) = serde_json::from_slice::<Line>(&whole(input.bytes)) else {
        token(declaration, input.stated.cloned(), &mut observed);
        observed.skipped.push(NOT_A_LINE);
        return observed;
    };
    let stated = match &line {
        Line::System(system) if system.subtype == "init" => (system.claude_code_version)
            .as_deref()
            .and_then(|text| HarnessVersion::from_reported(text).ok()),
        _ => input.stated.cloned(),
    };
    token(declaration, stated, &mut observed);
    let named = match &line {
        Line::System(system) => system.session_id.as_deref(),
        _ => None,
    };
    if named.is_some_and(|named| named != session.as_str()) {
        observed.skipped.push(ANOTHER_SESSION);
        return observed;
    }
    let tree = tree_of(declaration, session, cx);
    let place = Place {
        declaration,
        tree,
        session,
        cx,
    };
    let folder = match line {
        Line::System(system) if system.subtype == "init" => place.init(*system, &mut observed),
        Line::System(system) if system.subtype == "permission_denied" => {
            place.denied(system.tool_name, system.tool_use_id, &mut observed);
            None
        }
        Line::ControlRequest(ControlRequest { request, .. })
            if request.subtype == "can_use_tool" =>
        {
            // Of the line as it came: the text that a yes names again, byte for byte.
            let words = serde_json::from_slice::<Asking>(input.bytes)
                .ok()
                .and_then(|asking| asking.request.input)
                .map(|input| input.get().to_owned());
            place.asked(request.tool_name, request.tool_use_id, words, &mut observed);
            None
        }
        Line::RateLimitEvent if place.writes::<Limit>() => {
            place.limit(input.bytes, &mut observed);
            None
        }
        _ => {
            observed.skipped.push(passed(input.bytes));
            None
        }
    };
    let seen = Seen::new(
        place.tree.session,
        session.clone(),
        folder.map(|folder| {
            let workspace = folder.workspace(cx.node);
            (folder, workspace)
        }),
    );
    observed.with_seen(vec![seen])
}

/// The tool of a request whose own words do not name it ([`observe_unheld`]).
const UNREAD: &str = "unread";

/// The request `waiting` of the call `call`, which the line of `input` opened and whose call Hive does not
/// hold, in the turn `turn`: what [`observe`] makes of the line where Hive holds the call, with the agent
/// that `waiting` names. One of a worker, which can outlive the turn that started it, counts to that
/// turn as well. Whether the request names its call is told beside it: where the id of the call or its tool
/// does not read, it is told as a request of a tool that is not known and of no call, so that no yes goes
/// to a call that nobody could be shown.
pub fn observe_unheld(
    declaration: &Declaration,
    input: Input<'_>,
    session: &ExternalId,
    (call, waiting): (&str, &Waiting),
    turn: TurnId,
    cx: &Cx<'_>,
) -> (Observed, bool) {
    let tree = tree_of(declaration, session, cx);
    let agent = (waiting.worker.as_ref())
        .and_then(|worker| ExternalId::from_reported(worker.id.as_deref()?).ok())
        .map_or(tree.agent, |worker| AgentId::worker(tree.session, &worker));
    let mut observed = Observed::default();
    token(declaration, input.stated.cloned(), &mut observed);
    let place = Place {
        declaration,
        tree,
        session,
        cx,
    };
    let words = waiting.input.get().to_owned();
    let named = (
        ExternalId::from_reported(call),
        ExternalId::from_reported(&waiting.tool),
    );
    let names = if let (Ok(id), Ok(tool), true) = (named.0, named.1, waiting.whole) {
        let open = OpenCall::new(Some(id), tool, agent, turn);
        place.request(&waiting.tool, &open, Some(words), &mut observed);
        true
    } else {
        place.unread(agent, turn, (&waiting.request, words), &mut observed);
        false
    };
    let seen = Seen::new(place.tree.session, session.clone(), None);
    (observed.with_seen(vec![seen]), names)
}

/// The id of the command that the harness says it takes up now, or `None` for every other line. A prompt has
/// the id under which it was given. One that comes while a turn runs waits in the harness until then, and
/// may join that turn. The harness also makes commands of its own, so the reader asks whether Hive gave a
/// prompt under the id. A release that writes no such line says nothing of a prompt.
pub fn begun(line: &[u8]) -> Option<ExternalId> {
    /// The keys by which such a line is known.
    #[derive(Deserialize)]
    struct Lifecycle {
        r#type: String,
        state: String,
        command_uuid: String,
    }
    let line: Lifecycle = serde_json::from_slice(line).ok()?;
    if line.r#type != "command_lifecycle" || line.state != "started" {
        return None;
    }
    ExternalId::from_reported(&line.command_uuid).ok()
}

/// What a line says by which the harness takes up `prompt`, which Hive gave the session ([`begun`]): the
/// prompt reached it. The event names no turn, since the line names none.
pub fn observe_begun(
    declaration: &Declaration,
    input: Input<'_>,
    session: &ExternalId,
    prompt: &ExternalId,
    cx: &Cx<'_>,
) -> Observed {
    let tree = tree_of(declaration, session, cx);
    let mut observed = Observed::default();
    token(declaration, input.stated.cloned(), &mut observed);
    let place = Place {
        declaration,
        tree,
        session,
        cx,
    };
    let reached = session::PromptReached {
        harness_id: prompt.clone(),
    };
    let id = place.keyed::<session::PromptReached>(prompt);
    write(&mut observed, place.of_session(id, reached.into()));
    let seen = Seen::new(place.tree.session, session.clone(), None);
    observed.with_seen(vec![seen])
}

/// What it says that the session was given a yes to the call `call`, which waited for it: the decision
/// `allow` of its permission, at the agent and the turn of the call. No line of the stream says so before the
/// call ends. The hook of that end, the telemetry and the transcript derive the same id, so whichever comes
/// second writes nothing. It says that the yes went in and not that the call ran: where the harness refuses the
/// call after that, or its turn ends before it, the decision stays `allow` and the end of the call says the rest.
/// A call that Hive does not hold open gives no event, since its end has said it or no
/// source named the call.
pub fn observe_allowed(
    declaration: &Declaration,
    tested: &Tested,
    session: &ExternalId,
    call: &ExternalId,
    cx: &Cx<'_>,
) -> Observed {
    let tree = tree_of(declaration, session, cx);
    let mut observed = Observed::default();
    observed.tested = Some(tested.clone());
    let place = Place {
        declaration,
        tree,
        session,
        cx,
    };
    let calls = cx.known.standing(place.tree.session).calls;
    let open = (calls.into_iter()).find(|open| open.harness_id.as_ref() == Some(call));
    if let Some(open) = open {
        place.decided(
            &open,
            call,
            permission::PermissionVerdict::Allow,
            &mut observed,
        );
    }
    let seen = Seen::new(place.tree.session, session.clone(), None);
    observed.with_seen(vec![seen])
}

/// What a line says of a piece of work that the harness runs beside the main thread, by the harness's id of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Task {
    /// A worker of the session began. The hooks name it by the same id.
    Worker(ExternalId),
    /// It was stopped before it was done, as by an interrupt. The line does not say what it was.
    Stopped(ExternalId),
}

/// What a line of the stream of `session` says of such a piece of work, or `None` where it says nothing of one,
/// or not that a worker began or that something was stopped.
pub fn task(line: &[u8], session: &ExternalId) -> Option<Task> {
    /// The keys that are read of such a line.
    #[derive(Deserialize)]
    struct Told {
        r#type: String,
        subtype: String,
        session_id: Option<String>,
        task_id: String,
        task_type: Option<String>,
        status: Option<String>,
        patch: Option<Patch>,
    }
    /// What changed of the work.
    #[derive(Deserialize)]
    struct Patch {
        status: Option<String>,
    }
    let told: Told = serde_json::from_slice(&whole(line)).ok()?;
    let another = (told.session_id.as_deref()).is_some_and(|named| named != session.as_str());
    if told.r#type != "system" || another {
        return None;
    }
    let id = ExternalId::from_reported(&told.task_id).ok()?;
    let changed = told.patch.and_then(|patch| patch.status);
    match told.subtype.as_str() {
        "task_started" if told.task_type.as_deref() == Some("local_agent") => {
            Some(Task::Worker(id))
        }
        "task_notification" if told.status.as_deref() == Some("stopped") => Some(Task::Stopped(id)),
        "task_updated" if changed.as_deref() == Some("killed") => Some(Task::Stopped(id)),
        _ => None,
    }
}

/// The end of the worker `worker` of the launched session `session`, which the line of `input` tells
/// ([`Task::Stopped`]).
pub fn observe_stopped(
    declaration: &Declaration,
    input: Input<'_>,
    session: &ExternalId,
    worker: &ExternalId,
    cx: &Cx<'_>,
) -> Observed {
    let tree = cx.known.session(session).unwrap_or_else(|| {
        Tree::by_hand(
            &declaration.harness,
            declaration.session_ids,
            cx.node,
            session,
        )
    });
    let mut observed = Observed::default();
    token(declaration, input.stated.cloned(), &mut observed);
    let place = Place {
        declaration,
        tree,
        session,
        cx,
    };
    let id = place.keyed::<agent::Finished>(worker);
    // The line does not say who stopped it: the person, a rule of Hive's or the agent itself.
    let finished = agent::Finished::stopped_by_unknown(agent::Worker {
        session: place.tree.session,
        harness_id: worker.clone(),
    });
    let agent = AgentId::worker(place.tree.session, worker);
    let fields = place.fields(id, finished.into(), agent, None);
    // As the hooks write it: the worker is hosted in the session and is not the agent of it.
    write(
        &mut observed,
        EventFields {
            session: None,
            ..fields
        },
    );
    let seen = Seen::new(place.tree.session, session.clone(), None);
    observed.with_seen(vec![seen])
}

/// The skip of a line that the reader takes nothing of: its type, with the subtype of a line of the
/// system or of a request, as `system/compact_boundary`. An answer to a request of Hive that refuses
/// it, as an interrupt, is `control_response/error`.
fn passed(bytes: &[u8]) -> Skipped {
    /// What names a line.
    #[derive(Deserialize)]
    struct Named {
        r#type: String,
        subtype: Option<String>,
        request: Option<Asks>,
        response: Option<Asks>,
    }
    /// What names a request, or an answer to one.
    #[derive(Deserialize)]
    struct Asks {
        subtype: Option<String>,
    }
    let name = serde_json::from_slice::<Named>(bytes)
        .ok()
        .and_then(|line| {
            let subtype = line
                .subtype
                .or_else(|| line.request.and_then(|request| request.subtype))
                .or_else(|| {
                    let answered = line.response.and_then(|response| response.subtype);
                    answered.filter(|subtype| subtype != "success")
                });
            let name = subtype.map_or_else(
                || line.r#type.clone(),
                |subtype| format!("{}/{subtype}", line.r#type),
            );
            ReportedName::from_reported(&name)
        });
    name.map_or(NO_TYPE, |point| Skipped::PointNotRead { point })
}

/// How the skip of a line names the end of a turn that the harness ended because the session has reached the
/// most that it may spend ([`super::args::Arg::MaxBudget`]).
pub const SPENT: &str = "result/error_max_budget_usd";

/// Whether a line said that the session has reached the most that it may spend. The session still runs then, and
/// the harness ends each later turn of it in the same way: only a new start gives it more.
pub fn spent(observed: &Observed) -> bool {
    observed.skipped.iter().any(
        |skipped| matches!(skipped, Skipped::PointNotRead { point } if point.as_str() == SPENT),
    )
}

/// The token of a tested version, or the warning of an untested one or of none.
fn token(declaration: &Declaration, version: Option<HarnessVersion>, observed: &mut Observed) {
    match version {
        Some(version) => match declaration.tested(&version) {
            Ok(tested) => observed.tested = Some(tested),
            Err(untested) => observed.warnings.push(Warning::Untested(untested.version)),
        },
        None => observed.warnings.push(Warning::NoVersion),
    }
}

impl Place<'_> {
    /// The start of the session, where Hive holds none, and the stream's reports on it. Gives the
    /// folder that the line names.
    fn init(&self, system: System, observed: &mut Observed) -> Option<Folder> {
        let folder = system.cwd.as_deref().and_then(|cwd| Folder::new(cwd).ok());
        let start = self.keyed::<session::Started>(self.session);
        if !self.cx.known.started(self.tree.session) {
            let Some(folder) = &folder else {
                observed.skipped.push(NO_FOLDER);
                return None;
            };
            let started = session::Started {
                harness: self.declaration.harness.clone(),
                workspace: folder.workspace(self.cx.node),
                harness_id: Some(self.session.clone()),
            };
            if !write(observed, self.of_session(start, started.into())) {
                return Some(folder.clone());
            }
        }
        let reported = session::Reported {
            about: start,
            on: session::ReportOn::Started {
                model: system
                    .model
                    .as_deref()
                    .and_then(|model| DialSetting::from_reported(model).ok()),
                effort: None,
                account: self.cx.known.account(self.tree.session),
                derived_from: None,
            },
        };
        let report = Self::report::<session::Reported>(start);
        write(observed, self.of_session(report, reported.into()));
        let given = session::Given {
            about: start,
            on: session::GivenOn::Started {
                tools: names(system.tools.as_deref()),
                servers: names(system.mcp_servers.as_deref()),
                skills: names(system.skills.as_deref()),
                permission_mode: system
                    .permission_mode
                    .as_deref()
                    .and_then(|mode| ExternalId::from_reported(mode).ok()),
            },
        };
        let report = Self::report::<session::Given>(start);
        write(observed, self.of_session(report, given.into()));
        folder
    }

    /// The request of the permission of a call that waits for Hive's answer, and beside it the
    /// `words` of the call, so that the person is shown the call that a yes to this request grants.
    fn asked(
        &self,
        tool_name: Option<String>,
        id: Option<String>,
        words: Option<String>,
        observed: &mut Observed,
    ) {
        if let Some((name, open)) = self.open(tool_name, id, observed) {
            self.request(&name, &open, words, observed);
        }
    }

    /// The request of the permission of the call `open` of the tool that the harness names `name`, with
    /// the `words` of the call.
    fn request(&self, name: &str, open: &OpenCall, words: Option<String>, observed: &mut Observed) {
        let Some(harness_id) = open.harness_id.as_ref() else {
            return;
        };
        let requested = permission::Requested {
            harness_id: Some(harness_id.clone()),
            class: class::class_of(name, None),
            tool: open.tool.clone(),
        };
        let id = self.keyed::<permission::Requested>(harness_id);
        if write(observed, self.of_call(open, id, requested.into())) {
            observed
                .asked
                .extend(words.map(|words| Asked::new(id, words)));
        }
    }

    /// The made id of the request of a permission that the harness gave the id `request` and that names no
    /// call: of the time at which the agent of the session was made, or of no time where Hive did not make it,
    /// and of the bytes that the request would have as a key.
    fn made_of(&self, request: ExternalId) -> EventId {
        let key = EventId::derived(&EventKey {
            session: self.tree.session,
            kind: KindName::of::<permission::Requested>(),
            harness_id: request,
        });
        // The six bytes before the version and the four last ones, which hold neither it nor the variant.
        let mut bytes = [0; RANDOM_BYTES];
        let (first, last) = bytes.split_at_mut(6);
        first.copy_from_slice(&key.as_bytes()[..6]);
        last.copy_from_slice(&key.as_bytes()[12..]);
        let at = self.tree.agent.made_at().unwrap_or(Timestamp::MIN);
        EventId::new(at, bytes)
    }

    /// A request whose call or tool does not read, of the agent `agent` in the turn `turn`, with its own id
    /// and its words. It names no call, so it has no key and its id is a made one. That is made of the id of the
    /// request, so a stream that is read again tells the same event ([`Place::made_of`]). Where that does not
    /// read either, the id is drawn, and it is told again.
    fn unread(
        &self,
        agent: AgentId,
        turn: TurnId,
        (request, words): (&str, String),
        observed: &mut Observed,
    ) {
        let id = if let Ok(request) = ExternalId::from_reported(request) {
            self.made_of(request)
        } else if let Ok(drawn) = draw(self.cx.clock, self.cx.entropy) {
            drawn.id(EventId::new)
        } else {
            observed.skipped.push(Skipped::NoId {
                what: "a request of a permission",
            });
            return;
        };
        let requested = permission::Requested {
            harness_id: None,
            class: None,
            tool: ExternalId::from_reported(UNREAD).expect("a plain word"),
        };
        if write(
            observed,
            self.fields(id, requested.into(), agent, Some(turn)),
        ) {
            observed.asked.push(Asked::new(id, words));
        }
    }

    /// Whether the declaration names the stream as the one writer of a kind with no key.
    fn writes<K: Kind>(&self) -> bool {
        let writers = &self.declaration.writers.unkeyed;
        writers.get(&KindName::of::<K>()) == Some(&Source::LaunchStream)
    }

    /// A limit of the account of the session, where the line tells one ([`limits::read`]). It
    /// belongs to no run, and its id is made.
    fn limit(&self, line: &[u8], observed: &mut Observed) {
        let limit = match limits::read(line, self.cx.known.account(self.tree.session)) {
            Ok(limit) => limit,
            Err(skipped) => {
                observed.skipped.push(skipped);
                return;
            }
        };
        let Ok(drawn) = draw(self.cx.clock, self.cx.entropy) else {
            observed.skipped.push(Skipped::NoId {
                what: "a limit of the account",
            });
            return;
        };
        write(
            observed,
            EventFields {
                id: drawn.id(EventId::new),
                at: self.cx.clock.now(),
                node: self.cx.node,
                source: Source::LaunchStream,
                run: None,
                agent: None,
                session: None,
                turn: None,
                actor: None,
                data: limit.into(),
            },
        );
    }

    /// The decision of the permission of the call `open`, whose id is `harness_id`.
    fn decided(
        &self,
        open: &OpenCall,
        harness_id: &ExternalId,
        verdict: permission::PermissionVerdict,
        observed: &mut Observed,
    ) {
        let decided = permission::Decided {
            harness_id: Some(harness_id.clone()),
            tool: open.tool.clone(),
            verdict,
        };
        let id = self.keyed::<permission::Decided>(harness_id);
        write(observed, self.of_call(open, id, decided.into()));
    }

    /// A call that the harness refused: the decision `deny`, and its end as `refused`.
    fn denied(&self, tool_name: Option<String>, id: Option<String>, observed: &mut Observed) {
        let Some((_, open)) = self.open(tool_name, id, observed) else {
            return;
        };
        let Some(harness_id) = open.harness_id.as_ref() else {
            return;
        };
        self.decided(
            &open,
            harness_id,
            permission::PermissionVerdict::Deny,
            observed,
        );
        let finished = tool::Finished {
            harness_id: Some(harness_id.clone()),
            tool: open.tool.clone(),
            outcome: tool::ToolOutcome::Refused,
        };
        let id = self.keyed::<tool::Finished>(harness_id);
        write(observed, self.of_call(&open, id, finished.into()));
    }

    /// The call that Hive holds open in the session under the harness's id that a line names, with
    /// the name of its tool as the line gives it.
    fn open(
        &self,
        tool_name: Option<String>,
        id: Option<String>,
        observed: &mut Observed,
    ) -> Option<(String, OpenCall)> {
        let (Some(name), Some(id)) = (tool_name, id) else {
            observed.skipped.push(NO_CALL);
            return None;
        };
        let (Ok(tool), Ok(id)) = (
            ExternalId::from_reported(&name),
            ExternalId::from_reported(&id),
        ) else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a call of a tool, or its tool",
            });
            return None;
        };
        let open = self
            .cx
            .known
            .standing(self.tree.session)
            .calls
            .into_iter()
            .find(|call| call.harness_id.as_ref() == Some(&id) && call.tool == tool);
        if open.is_none() {
            observed.skipped.push(NOT_OPEN);
        }
        open.map(|open| (name, open))
    }

    /// The fields of an event of this session, now, from the stream.
    fn fields(&self, id: EventId, data: Data, agent: AgentId, turn: Option<TurnId>) -> EventFields {
        EventFields {
            id,
            at: self.cx.clock.now(),
            node: self.cx.node,
            source: Source::LaunchStream,
            run: Some(self.tree.run),
            agent: Some(agent),
            session: Some(self.tree.session),
            turn,
            actor: None,
            data,
        }
    }

    /// The fields of an event of the session itself, by its own agent and at no turn.
    fn of_session(&self, id: EventId, data: Data) -> EventFields {
        self.fields(id, data, self.tree.agent, None)
    }

    /// The fields of an event of a call, by its agent and at its turn.
    fn of_call(&self, open: &OpenCall, id: EventId, data: Data) -> EventFields {
        self.fields(id, data, open.agent, Some(open.turn))
    }

    /// The id of an event of a kind keyed by its occurrence, from the harness's own id of it, under
    /// the session of the line: the id that the hooks derive.
    fn keyed<K: Kind>(&self, harness_id: &ExternalId) -> EventId {
        EventId::derived(&EventKey {
            session: self.tree.session,
            kind: KindName::of::<K>(),
            harness_id: harness_id.clone(),
        })
    }

    /// The id of the stream's report of the kind `K` on the event `about`.
    fn report<K: Kind>(about: EventId) -> EventId {
        EventId::reported(&ReportKey {
            about,
            kind: KindName::of::<K>(),
            source: Source::LaunchStream,
        })
    }
}

/// The names of a list of the `init` line, each once, in the order they came: a name as a text,
/// or an object's `name`. `None` where the line has no such list; a name that is no external id is
/// left out.
fn names(list: Option<&[Value]>) -> Option<Vec<ExternalId>> {
    let mut names: Vec<ExternalId> = Vec::new();
    for item in list? {
        let name = match item {
            Value::String(name) => Some(name.as_str()),
            Value::Object(fields) => fields.get("name").and_then(Value::as_str),
            _ => None,
        };
        if let Some(name) = name.and_then(|name| ExternalId::from_reported(name).ok())
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    Some(names)
}

/// Writes an event, or skips it where it breaks a rule of its kind. Says whether it was written.
fn write(observed: &mut Observed, fields: EventFields) -> bool {
    match Event::new(fields) {
        Ok(event) => {
            observed.events.push(event);
            true
        }
        Err(_) => {
            observed.skipped.push(Skipped::Unreadable {
                what: "a line of the stream whose event breaks a rule of its kind",
            });
            false
        }
    }
}
