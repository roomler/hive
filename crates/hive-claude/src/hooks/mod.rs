//! The hooks of Claude Code: the input of one hook, read into events.
//!
//! A hook hands the harness's own JSON to its command on standard input, or posts it. Every input
//! names its point (`hook_event_name`) and the session (`session_id`), and a hook that fires
//! inside a sub-agent names that sub-agent too (`agent_id`). The reading takes the keys it knows
//! and ignores every other, so a release that adds a key changes nothing. [`point`] names each
//! point that the adapter reads, [`payload`] reads the keys of each point that an event takes and
//! no other, and [`class`] gives a tool its class from its name.
//!
//! "Derived" below means an id derived from the session, the kind and the harness's id named, so
//! that an input that a hook sends again gives the events of the first time under the same ids,
//! and the store keeps the first of each and writes nothing new. "Made" means an id made from the
//! clock and the entropy of the context, under a kind whose one writer the declaration names as
//! the hook ([`crate::versions::writers`]).
//!
//! | Point | Events | Their ids |
//! |---|---|---|
//! | `SessionStart` | `startup` or `clear`: `session.started`, and `session.reported` on it with `derived_from` the empty list and the model where the input names one. `fork`: the same, with `derived_from` none, since the input names no origin. `resume`: `session.resumed`, and before it, where Hive does not hold the start of the session, the start and its report as of `fork`. `compact`, no source, or a word that the reading does not know: nothing where Hive holds the start, and else as `fork`. Whatever the source but `compact`, `session.resumed` too where Hive holds an end of the session from the time of the input or before it | the start derived from the session's id; the report on the start; the resume made, the first draw of its input |
//! | `SessionEnd` | `session.ended` as `closed`, through `session::Ended::reported` | derived from `prompt_id`; made where the input names none |
//! | `UserPromptSubmit` | `turn.started`; and `turn.reported` with the person as its actor, where the context names the person, the prompt does not begin with the tag of a task's notice, and Hive did not launch the session ([Whose a prompt is](#whose-a-prompt-is)) | derived from `prompt_id`; the report on the start |
//! | `UserPromptExpansion` | `skill.loaded` of `command_name` whole, where `expansion_type` is `slash_command` | made |
//! | `PreToolUse` | `tool.called`, with its class ([`class`]); and, where the turn of the session's own agent ended at or after the time of the input, the closing of that end ([The closings](#the-closings)) | derived from `tool_use_id`; the closing as at that end |
//! | `PermissionRequest` | `permission.requested`, with the class of its tool, and the call's `tool_use_id` where it is keyed; beside it, and in no event, what the call would do ([`Observed::asked`]) | derived from the `tool_use_id` of its call where Hive launched the session and one call of its agent and tool stands in its turn ([The request of a call](#the-request-of-a-call)); made elsewhere, since the input names no id of its call |
//! | `PostToolUse` | `tool.finished` as `ok`; `tool.reported` with `duration_ms`; `permission.decided` as `allow`; for `Skill` whose `tool_response.success` is true, `skill.loaded` of `tool_input.skill`; for `TaskCreate` and `TaskUpdate`, the events of a task of the harness's own list ([The task list](#the-task-list)) | derived from `tool_use_id`; the report on the end; the event of a task made, the first draw of its input |
//! | `PostToolUseFailure` | `tool.finished` as `interrupted` where `is_interrupt` is true and `failed` otherwise; `tool.reported` with `duration_ms`; `permission.decided` as `allow`, since the call ran | derived from `tool_use_id`; the report on the end |
//! | `PermissionDenied` | `permission.decided` as `deny`, and `tool.finished` as `refused` | derived from `tool_use_id` |
//! | `SubagentStart` | `agent.started`: a worker of the session's agent, hosted in its session, named by its type | derived from `agent_id` |
//! | `SubagentStop` | `agent.finished` of that worker, as `done`; nothing where `agent_type` is the empty text; a stop that names no type is read as B07 read it | derived from `agent_id` |
//! | `Stop` | `turn.ended` as `finished`, with what goes on in the session after it, where the input says both how much work is in its background and how many prompts wait for their time ([What goes on](#what-goes-on)); and the closings of the turn: `permission.decided` as `deny` and `tool.finished` as `refused` for each call that stands | made; each closing derived from the `tool_use_id` of its call |
//! | `StopFailure` | `turn.ended` as `finished`, and `model_request.failed` with the name of the error where it names one; and the closings of `Stop` | made; the closings as at `Stop` |
//! | `Interrupt` | `turn.ended` as `interrupted`, with the person as its actor where the context names the person, `source` is `user` and Hive did not launch the session ([Whose a prompt is](#whose-a-prompt-is)); and the closings of the turn: where `reason` is `permission_denied`, `permission.decided` as `deny` and `tool.finished` as `refused` for the call of each request that stands, or for the latest call that stands where no request of the turn stands, and `tool.finished` as `interrupted` for every other call that stands | made; the closings as at `Stop` |
//! | `PostCompact` | `session.compacted`, with no sizes and no actor | made |
//!
//! Every event of a point inside a worker names the worker as its agent, the agent that
//! `agent_id` derives under the session (`hive_core::id::AgentId::worker`), and every event at the
//! depth of a turn names the turn of the input's `prompt_id` (`hive_core::id::TurnId::derived`).
//! A point at the depth of a turn whose input names no `prompt_id`, and a point of a call whose
//! input names no `tool_use_id`, gives nothing, and the skip says why. Every point that is read
//! names its session in [`Observed::seen`], with the folder of its `cwd`.
//!
//! # Whose a prompt is
//!
//! The hook of a prompt says what was submitted and not who asked for it. In a session that the person
//! started by hand it is what they typed. Into a session that Hive launched, Hive hands each prompt and each
//! interrupt, which a rule or an agent may have asked for, and it writes who did in kinds of its own
//! (`session.launched`, `session.prompted`, `session.interrupted`). So in such a session no hook names the
//! person, also where the person took it up by hand: the turn then has no prompter, and none is guessed.
//!
//! The harness states no time in a hook, so the time of an event is the clock's. Nor does it state
//! its own version. Hive's launch states it beside the hooks of a session that it starts
//! ([`hive_adapter::Input::stated`]), and an input with a tested version stated has its token, and
//! asks the rule list at each point that the declaration names ([`ask`]). An input with another
//! version stated is observed with [`Warning::Untested`], and one with none, as of a session that
//! the person started, with [`Warning::NoVersion`]: observed, and never steered. The events are the
//! same in each case.
//!
//! Some inputs give nothing, each by a rule. A start of a session whose start Hive holds
//! ([`hive_adapter::Known::started`]) gives none again: the harness reports a start again when the
//! session is resumed or compacted, and the folder (`cwd`) may have moved in between, but a session
//! starts once, and its folder is that of the first start of it that Hive took. A start of a session
//! that ended gives its resume, whatever the harness calls it ([`hive_adapter::Known::ended_at`]): a
//! harness may start a session anew under an id that it used before, and with nothing written the
//! session would stay ended while a process runs in it. A compaction alone gives none: the harness
//! that compacts a session ran it before, and starts nothing. Where Hive holds an end all the same, as
//! of another harness that ran the session beside it, the next act of the session takes that back, the
//! `session.compacted` of the compaction among them. The end counts where it is not later than the
//! input, so a start from before the end, which the spool brings late, gives nothing. The end of a
//! session that Hive ended ([`hive_adapter::Known::ended`]) gives nothing: Hive wrote that end, as
//! what it meant. A stop of a sub-agent of an empty type gives nothing: that is an agent that the
//! harness runs for itself, or a skill that runs forked, and neither started as a worker.
//!
//! Each reading but the closings leans on its one input, and on what Hive holds of the start and
//! the end of its session, and on no other input: two points that the harness runs side by side
//! give the same events in either order.
//!
//! # What goes on
//!
//! A session whose turn ended may still work: a command, a worker or a call of a tool runs on in its
//! background, or a prompt waits in it for its time, and all of it ends with the session. The harness
//! alone knows, and says it at `Stop`, in `background_tasks` and `session_crons`. The page says of the two that
//! they tell a session that is done from one that waits for its background to wake it, that they are there
//! where the harness can ask, and that they are empty where nothing goes on. So the end of the turn says
//! what goes on where the input holds both lists, and says nothing of it where one is missing. Not said is
//! never nothing. A piece of work of a kind that the page does not name is `other`, and counts.
//!
//! `StopFailure` and `Interrupt` hold neither list. `SubagentStop` holds both, of the session above the
//! worker, whose turn it does not end: the harness wakes that session, and its own `Stop` says them again.
//!
//! # The closings
//!
//! The harness ends no call that it refused, and no call that an interrupt cut off: a call whose
//! question nobody could answer, or that a deny rule or a hook refused, has no point after
//! `PreToolUse` but the batch, and a call whose question the person refused, or that runs when
//! the person interrupts the turn, has none at all. No point says how a question was answered
//! either. So the points that end a turn close what the turn leaves open, from what Hive holds open
//! in the session before the input ([`hive_adapter::Known::standing`]): the calls of the session's
//! own agent in the turn of the input, with its requests there, which say which call a refusal is
//! of. They close nothing of a worker, whose calls end at its own points, after the turn that
//! launched it as well. Each closing is keyed by the call that it closes, as its own end would be,
//! so a closing that comes again is the same event; a call that names no id of the harness has no
//! key for an end, and stays open.
//!
//! - **`Stop` and `StopFailure`**: the turn ended in order, so a call that stands never ran: the
//!   harness refused it. Each gets `permission.decided` as `deny` and `tool.finished` as
//!   `refused`.
//! - **`Interrupt` whose reason is `permission_denied`**: the person refused the question that
//!   stood. Each request that stands takes the latest open call of its tool that no other request
//!   took, which gets `deny` and `refused`; every other call that stands was cut off as it ran,
//!   and gets `tool.finished` as `interrupted`. Where no request of the turn stands, of any
//!   agent, Hive took the call of the question and not its request, or the request was paired
//!   with the end of another call of the same tool: the latest call of the session's own agent
//!   that stands is the call refused. A request names no id of its call, so a request is paired
//!   with a call by its tool; a request of a release that names its call would pair by the call.
//! - **`Interrupt` of any other reason, or of none**: the person stopped a turn whose calls ran.
//!   Every call that stands gets `interrupted`, and no decision: a decision is written at the end
//!   of a call that a point reports, at a refusal, and nowhere else. A request that stands there
//!   may have been answered yes, and no point says so, so it stays undecided in the record, a
//!   known limit. The recording of release 2.1.347 holds one, of a command that the person let
//!   run and then stopped, at an `Interrupt` whose reason is `stop`; no recording shows that every
//!   request that stands at `stop` was answered.
//!
//! Each closing has the time of the point that closes, the time of the end of its turn, which is
//! later than the end of any call of the turn that a point reports. The store holds for an id the
//! event that comes first by its version, its source, its time and its text, whatever the order in
//! which they came, so the end of a call that ran takes its id back from a closing that Hive took
//! before it, as `ok` with its `allow`. The end of a call and the point that ends its turn, where
//! the harness fires both within one tick of the system's timer, bear one stamp and so one time,
//! and the text then decides: the end `ok` and its `allow` keep their ids over a closing `refused`
//! and its `deny`, but a closing `interrupted` keeps its id over the end `ok` of a call whose
//! `PreToolUse` or end Hive takes after the `Interrupt`, a known limit.
//!
//! A closing leans on what Hive took before its input, so the points that close wait for their hook
//! (`point::HookPoint::waits`). The hooks of the points before it run beside the harness, and one
//! of them can still reach Hive after the end of its turn. A `PreToolUse` of the session's own
//! agent whose turn ended at or after the time of its input ([`hive_adapter::Known::turn_ends`])
//! closes its call at once, as the first such end closed the calls that stood at it, and at the
//! time of that end: `deny` and `refused` after `Stop` and `StopFailure`, and `interrupted` after
//! `Interrupt`, since the log holds no reason of an interrupt. The daemon tells such an input no
//! end whose input it keeps, and takes that end again after the input, so that the end closes the
//! call by the reason of its own input, as it would have had the input come first (`ends.rs` and
//! the hub of the daemon of the crate `hive`, The ends taken again): the rule here closes the call
//! where the daemon keeps no input of the end. This is so of the first take of the input alone: a
//! `PreToolUse` that Hive took before the end, and that comes again after it from the spool of a
//! shim whose answer came late, would close `interrupted` the call that the `Interrupt` refused,
//! so the daemon takes each input once, by its stamp (`daemon/taken.rs` of the crate `hive`). A `PermissionRequest` that comes after the end of its turn finds no call of its
//! own that stands, since its call was closed by that end or closed itself at once, and closes
//! nothing. An end that came before the time of the input closed no call of it: a hook of the
//! person's own that keeps the agent going at `Stop` gives the turn a further end each time, and
//! the calls between two ends are closed by the later. Hive tells the ends of a turn while its
//! session stands, so a `PreToolUse` that reaches Hive after the end of its session finds no end of
//! its turn, and its call stays open.
//!
//! A run without a terminal cancels at the end of its last turn each hook that does not wait and
//! still runs, and ends the process of each within about a second and a half, before `SessionEnd`
//! fires, as the recording of release 2.1.347 shows. What the shim of such a hook had not posted
//! or kept in the spool by then never reaches Hive, a known limit: a call whose `PreToolUse` is
//! lost is missing, and one whose end is lost stays as the end of its turn left it. The points
//! that wait are not cancelled so.
//!
//! The closings rest on two things that the recording of release 2.1.347 shows: a call run in the
//! background gets its `PostToolUse` at its launch, before the `Stop` of its turn, and a question
//! that the person dismisses with Esc ends in an interrupt of the reason `permission_denied`, as a
//! refusal does.
//!
//! An end that names no `prompt_id`, as of a session that took no input since it started or since
//! it was taken up again, names no id of the harness and has a made id, as
//! `session::Ended::reported` gives it, and the declaration names the hook as its one writer. The
//! harness's id of the session keys no end: a session that is taken up and closed without an input
//! twice ends twice, and each end stands. The daemon draws the made id from the stamp of the shim,
//! so a hook that comes again, which the daemon takes once, gives the end of its first time and no
//! second one.
//!
//! # The request of a call
//!
//! The input of `PermissionRequest` names no id of the call that asks. In a session that Hive
//! launched, the session's stream asks for the same call under its `tool_use_id` and opens its
//! request under the id that it derives (T130), so the hook keys its request by a call where it can
//! tell the call, and the two are one event: the store holds the stream's, which comes before the
//! hook's by its source (`held_first` of `hive-store`), in place of the hook's where the hook came
//! first, and the second source opens no request. It can tell the call where exactly one call of
//! the agent and the tool of the input stands in the turn of the input
//! ([`hive_adapter::Known::standing`]): the daemon answers what stands as of the time of the input,
//! so the call was made at or before the request, and a call that stands has no decision, since
//! every decision that Hive writes of a call comes with its end. The request is then keyed as the
//! stream keys it, by the kind and that call's `tool_use_id`, and names that id. Where no call of
//! the tool stands in the turn, or more than one, or the one that stands names no id, the request
//! is the request of no call that Hive can tell, and its id is made, as in a session that Hive did
//! not launch: there no stream asks for the call, and a request keyed by the wrong call would fold
//! into that call's request and be lost, where one with a made id stands as its own. A writer of a
//! decision of a call that still runs, as an answer of the person, would need
//! [`hive_adapter::Known::standing`] to name it, so that such a call no longer counts.
//!
//! What stands is what Hive took before the input. A request that reaches Hive before the
//! `PreToolUse` of its own call, or after the end of its own call, while one other call of the tool
//! stands, is keyed by that other call. In a session that Hive launched the stream opens the
//! request of the call that asks all the same, under that call's own id, so the person sees at most
//! one request more and never one less: the other call's, where that call did not ask itself, which
//! that call's own end closes. Where it did ask, the hook's request is one event with that call's
//! own request, and nothing is added.
//!
//! # The task list
//!
//! The harness keeps a list of tasks for each session, which the tools `TaskCreate` and
//! `TaskUpdate` change, and the hook after a call of either says what changed, once the change
//! stands, with the id of the task in the list. Hive mirrors the list into the events of tasks: a
//! task made is `task.created` in its second version, with the harness's id of it as `harness_id`
//! and the id of the task derived from the session and that id
//! (`hive_core::task::TaskId::derived`), so that two sessions whose lists both hold a task `1` hold
//! two tasks; a change is `task.updated` of that task. The agent of the call owns the task: the
//! session's own agent, or the worker whose `agent_id` the input names, and after a change the
//! agent that moved it. The recording of release 2.1.347 shows that the task that a worker makes
//! takes the next id of the list of its session, so a worker keeps no list of its own. The reading
//! takes the id and the status of a task and never its subject or its description, which are the
//! model's text, so a mirrored task has no title until the store may keep a body.
//!
//! | Status of the harness | Status of Hive |
//! |---|---|
//! | `pending` | `todo` |
//! | `in_progress` | `doing` |
//! | `completed` | `done` |
//! | `deleted` | `dropped` |
//!
//! A change is read where `tool_response.success` is true and a status is named: the status that
//! the task took, `tool_response.statusChange.to`, or else the one asked for, `tool_input.status`.
//! A change of anything else, a subject or a dependency, gives nothing, since nothing that Hive
//! shows of a task changed. A status that the table does not hold gives nothing, and the skip says
//! so: no status is guessed. Neither kind has a key, and the hook is the one writer of both
//! ([`crate::versions::writers`]), so each event has a made id, the first draw of its input, and an
//! input that comes again gives its first event again. The tools that only read the list
//! (`TaskGet`, `TaskList`, `TaskOutput`) and the older `TodoWrite`, which writes the whole list
//! with no id for an item, give nothing of a task.

mod ask;
pub mod class;
pub mod payload;
pub mod point;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use hive_adapter::{
    Asked, Cx, Declaration, HarnessVersion, Observed, OpenCall, Seen, Skipped, Tested, Tree,
    Warning,
};
use hive_core::actor::Actor;
use hive_core::clock::draw;
use hive_core::event::workspace::Folder;
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReportKey, Source, agent,
    model_request, permission, session, skill, task, tool, turn,
};
use hive_core::id::{AgentId, ExternalId, PersonId, ReportedName, TurnId};
use hive_core::name::AgentName;
use hive_core::placement::DialSetting;
use hive_core::spine::{AgentOutcome, AgentRole, EndCause, Hosting, TurnEndCause};
use hive_core::task::{TaskId, TaskStatus};
use hive_core::time::{Duration, Timestamp};
use hive_rules::contract::{Ask, Point, Subject, Through};

use self::payload::{Common, NotRead, Payload, TaskKeys};
use self::point::HookPoint;

/// Why an input that is no JSON of a hook is skipped.
pub const NOT_A_HOOK: Skipped = Skipped::Unreadable {
    what: "an input that does not read as the input of a hook of Claude Code",
};

/// Why an input of a point that the adapter does not read is skipped: the point as the harness
/// named it ([`point`]). An input that names no point is no input of a hook.
pub fn not_read(point: &str) -> Skipped {
    ReportedName::from_reported(point).map_or(NOT_A_HOOK, |point| Skipped::PointNotRead { point })
}

/// Why a start of a session that names no folder is skipped: its workspace is derived from the
/// folder (`hive_core::event::workspace::Folder::workspace`).
pub const NO_FOLDER: Skipped = Skipped::Unreadable {
    what: "a start of a session that names no folder",
};

/// Why an input at the depth of a turn that names no prompt is skipped: its turn is derived from
/// the prompt's id.
pub const NO_PROMPT: Skipped = Skipped::Unreadable {
    what: "a hook at the depth of a turn that names no prompt",
};

/// Why an input of a call that names no tool is skipped.
pub const NO_TOOL: Skipped = Skipped::Unreadable {
    what: "a hook of a call that names no tool",
};

/// Why an input of a call that names no id of the call is skipped: its events are keyed by it.
pub const NO_CALL: Skipped = Skipped::Unreadable {
    what: "a hook of a call that names no id of the call",
};

/// Why an expansion of a prompt that is no slash command, or names no command, is skipped: only a
/// slash command loads a skill.
pub const NO_SKILL: Skipped = Skipped::Unreadable {
    what: "an expansion of a prompt that names no slash command",
};

/// Why a stop of a sub-agent of an empty type is skipped: it is an agent of the harness's own, or
/// a skill that ran forked, and neither started as a worker. The recordings write that type as the
/// empty text; a stop that names no type at all is read as B07 read every stop.
pub const OWN_AGENT: Skipped = Skipped::Unreadable {
    what: "a stop of a sub-agent of an empty type",
};

/// Why the end of a call of `TaskCreate` or `TaskUpdate` that names no id of its task is skipped:
/// the id of the task is derived from it.
pub const NO_TASK: Skipped = Skipped::Unreadable {
    what: "a call of the harness's list of tasks that names no id of its task",
};

/// Why a change of a task to a status that [`status_of`] does not hold is skipped: no status is
/// guessed.
pub const UNKNOWN_STATUS: Skipped = Skipped::Unreadable {
    what: "a change of a task to a status that the adapter does not know",
};

/// The status of Hive that a status of the harness's own list of tasks is, as the table of [The
/// task list](self#the-task-list) says, or `None` for a word that the table does not hold.
pub fn status_of(word: &str) -> Option<TaskStatus> {
    match word {
        "pending" => Some(TaskStatus::Todo),
        "in_progress" => Some(TaskStatus::Doing),
        "completed" => Some(TaskStatus::Done),
        "deleted" => Some(TaskStatus::Dropped),
        _ => None,
    }
}

/// The point of a rule and the token of a hook, from its body and the version stated beside it,
/// `stated`, alone: `Some` at a point that the declaration names
/// ([`hive_adapter::Adapter::hooked`]).
pub fn hooked(
    declaration: &Declaration,
    bytes: &[u8],
    stated: Option<&HarnessVersion>,
) -> Option<(Point, Option<Tested>)> {
    let (point, _, _) = payload::read(bytes).ok()?;
    let point = point.rule_point()?;
    declaration.points.contains_key(&point).then(|| {
        let tested = stated.and_then(|version| declaration.tested(version).ok());
        (point, tested)
    })
}

/// Keeps the token of the version stated beside an input, or the warning that it has none.
fn versioned(declaration: &Declaration, stated: Option<&HarnessVersion>, observed: &mut Observed) {
    match stated.map(|version| declaration.tested(version)) {
        Some(Ok(tested)) => observed.tested = Some(tested),
        Some(Err(untested)) => observed.warnings.push(Warning::Untested(untested.version)),
        None => observed.warnings.push(Warning::NoVersion),
    }
}

/// The events of one input of a hook beside which no version is stated ([`observe_stated`]).
pub fn observe(declaration: &Declaration, bytes: &[u8], cx: &Cx<'_>) -> Observed {
    observe_stated(declaration, bytes, None, cx)
}

/// The events of one input of a hook, and what it asks of the rule list, where the version
/// stated beside it, `stated`, is tested.
pub fn observe_stated(
    declaration: &Declaration,
    bytes: &[u8],
    stated: Option<&HarnessVersion>,
    cx: &Cx<'_>,
) -> Observed {
    let mut observed = Observed::default();
    let (point, common, payload) = match payload::read(bytes) {
        Ok(read) => read,
        Err(NotRead::NotAHook) => {
            observed.skipped.push(NOT_A_HOOK);
            return observed;
        }
        Err(NotRead::Point(point)) => {
            versioned(declaration, stated, &mut observed);
            observed.skipped.push(not_read(&point));
            return observed;
        }
    };
    versioned(declaration, stated, &mut observed);
    let Ok(session) = ExternalId::from_reported(&common.session_id) else {
        observed.skipped.push(Skipped::BadId {
            what: "the harness's id of the session",
        });
        return observed;
    };
    let tree = cx.known.session(&session).unwrap_or_else(|| {
        Tree::by_hand(
            &declaration.harness,
            declaration.session_ids,
            cx.node,
            &session,
        )
    });
    let folder = common.cwd.as_deref().and_then(|cwd| Folder::new(cwd).ok());
    let place = Place {
        declaration,
        tree,
        session,
        folder,
        cx,
    };
    if observed.tested.is_some() {
        observed.ask = point.rule_point().and_then(|rule_point| {
            let subject = ask::subject(point, &common, &payload, bytes)?;
            place.ask(rule_point, &common, subject)
        });
    }
    place.read(point, &common, payload, &mut observed);
    if point == HookPoint::PermissionRequest {
        let request = (observed.events.iter())
            .find(|event| matches!(event.data, Data::PermissionRequested(_)))
            .map(|event| event.id);
        if let (Some(request), Some(words)) = (request, ask::call_asked(bytes)) {
            observed.asked.push(Asked::new(request, words));
        }
    }
    let seen = Seen::new(
        place.tree.session,
        place.session.clone(),
        place
            .folder
            .map(|folder| (folder.clone(), folder.workspace(cx.node))),
    );
    observed.with_seen(vec![seen])
}

/// The session of an input, in the tree, with what the reading needs of the context.
struct Place<'a> {
    declaration: &'a Declaration,
    tree: Tree,
    /// The harness's id of the session.
    session: ExternalId,
    /// The folder that the input names, where it names one that is a folder.
    folder: Option<Folder>,
    cx: &'a Cx<'a>,
}

/// How a point that ends a turn closes the calls that the turn leaves open (the module doc, The
/// closings).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Closing {
    /// `Stop` and `StopFailure`: every call that stands was refused.
    Refuse,
    /// `Interrupt` whose reason is `permission_denied`: the call of each request that stands was
    /// refused, and every other call that stands was interrupted.
    RefuseAsked,
    /// `Interrupt` of any other reason: every call that stands was interrupted.
    Interrupt,
}

/// A call as its end and its decision are written: the agent that made it, its turn, the
/// harness's id of it and its tool, and the time of the events.
struct Ending<'c> {
    agent: AgentId,
    turn: TurnId,
    harness_id: &'c ExternalId,
    tool: &'c ExternalId,
    at: Timestamp,
}

/// The call of a tool that an input is of: the tool, and the harness's id of the call where the
/// point names one.
struct Call {
    tool: ExternalId,
    name: String,
    id: Option<ExternalId>,
}

impl Place<'_> {
    /// The ask of an input of `subject` at `point`, where the declaration names that point. It
    /// names the agent and the turn as far as the input names them: an id that does not read is
    /// reported as skipped by the reading of the events, and the point is asked all the same.
    fn ask(&self, point: Point, common: &Common, subject: Subject) -> Option<Ask> {
        let can = *self.declaration.points.get(&point)?;
        let at = self.cx.clock.now();
        let mut ask = Ask::new(point, Through::Hook, at, self.cx.node, subject);
        ask.harness = Some(self.declaration.harness.clone());
        ask.run = Some(self.tree.run);
        ask.agent = match common.agent_id.as_deref() {
            None => Some(self.tree.agent),
            Some(id) => ExternalId::from_reported(id)
                .ok()
                .map(|id| AgentId::worker(self.tree.session, &id)),
        };
        ask.session = Some(self.tree.session);
        ask.turn = common
            .prompt_id
            .as_deref()
            .and_then(|prompt| ExternalId::from_reported(prompt).ok())
            .map(|prompt| TurnId::derived(self.tree.session, &prompt));
        ask.can = can;
        Some(ask)
    }

    /// The events of an input of a point that the adapter reads.
    fn read(&self, point: HookPoint, common: &Common, payload: Payload, observed: &mut Observed) {
        match payload {
            Payload::Start { source, model } => {
                self.session_started(source.as_deref(), model.as_deref(), observed);
            }
            Payload::End => self.session_ended(common, observed),
            Payload::Prompt { notice } => self.prompted(common, notice, observed),
            Payload::Expansion {
                expansion_type,
                command_name,
            } => self.expanded(
                common,
                expansion_type.as_deref(),
                command_name.as_deref(),
                observed,
            ),
            Payload::ToolCall {
                tool_name,
                tool_use_id,
                server,
            } => self.called(common, tool_name, tool_use_id, server.as_deref(), observed),
            Payload::PermissionAsked { tool_name, server } => {
                self.asked(common, tool_name, server.as_deref(), observed);
            }
            Payload::ToolDone {
                tool_name,
                tool_use_id,
                duration_ms,
                skill,
                success,
                task,
            } => self.done(
                common,
                tool_name,
                tool_use_id,
                duration_ms,
                (skill, success, task),
                observed,
            ),
            Payload::ToolFailed {
                tool_name,
                tool_use_id,
                is_interrupt,
                duration_ms,
            } => self.failed(
                common,
                tool_name,
                tool_use_id,
                is_interrupt,
                duration_ms,
                observed,
            ),
            Payload::PermissionDenied {
                tool_name,
                tool_use_id,
            } => self.denied(common, tool_name, tool_use_id, observed),
            Payload::Worker if point == HookPoint::SubagentStart => {
                self.worker_started(common, observed);
            }
            Payload::Worker => self.worker_finished(common, observed),
            Payload::Stopped { goes_on } => {
                let ended = turn::Ended::of(TurnEndCause::Finished {});
                let ended = match goes_on {
                    Some(goes_on) => ended.with(goes_on),
                    None => ended,
                };
                self.turn_ended(common, ended, None, observed);
                self.close(common, Closing::Refuse, observed);
            }
            Payload::StopFailed { error } => {
                let ended = turn::Ended::of(TurnEndCause::Finished {});
                self.turn_ended(common, ended, None, observed);
                self.request_failed(common, error.as_deref(), observed);
                self.close(common, Closing::Refuse, observed);
            }
            Payload::Interrupted { source, refused } => {
                let person = self
                    .by_hand()
                    .filter(|_| source.as_deref() == Some("user"))
                    .map(|person| Actor::Person { person });
                let ended = turn::Ended::of(TurnEndCause::Interrupted {});
                self.turn_ended(common, ended, person, observed);
                let closing = if refused {
                    Closing::RefuseAsked
                } else {
                    Closing::Interrupt
                };
                self.close(common, closing, observed);
            }
            Payload::Compacted => self.compacted(observed),
        }
    }

    /// The fields of an event of this session, now, from the hook.
    fn fields(
        &self,
        id: EventId,
        data: Data,
        agent: AgentId,
        turn: Option<TurnId>,
        actor: Option<Actor>,
    ) -> EventFields {
        self.fields_at(self.cx.clock.now(), id, data, agent, turn, actor)
    }

    /// The fields of an event of this session at a time, from the hook.
    fn fields_at(
        &self,
        at: Timestamp,
        id: EventId,
        data: Data,
        agent: AgentId,
        turn: Option<TurnId>,
        actor: Option<Actor>,
    ) -> EventFields {
        EventFields {
            id,
            at,
            node: self.cx.node,
            source: Source::Hook,
            run: Some(self.tree.run),
            agent: Some(agent),
            session: Some(self.tree.session),
            turn,
            actor,
            data,
        }
    }

    /// The fields of an event of the session itself, by its own agent and at no turn.
    fn of_session(&self, id: EventId, data: Data) -> EventFields {
        self.fields(id, data, self.tree.agent, None, None)
    }

    /// The id of an event of a kind keyed by its occurrence, from the harness's own id of it, under
    /// the session of the input.
    fn keyed<K: Kind>(&self, harness_id: &ExternalId) -> EventId {
        EventId::derived(&EventKey {
            session: self.tree.session,
            kind: KindName::of::<K>(),
            harness_id: harness_id.clone(),
        })
    }

    /// The id of the hook's report of the kind `K` on the event `about`.
    fn report<K: Kind>(about: EventId) -> EventId {
        EventId::reported(&ReportKey {
            about,
            kind: KindName::of::<K>(),
            source: Source::Hook,
        })
    }

    /// A made id, or the skip of the event where the context's source of randomness gives none.
    fn made(&self, what: &'static str, observed: &mut Observed) -> Option<EventId> {
        match draw(self.cx.clock, self.cx.entropy) {
            Ok(draw) => Some(draw.id(EventId::new)),
            Err(_) => {
                observed.skipped.push(Skipped::NoId { what });
                None
            }
        }
    }

    /// The agent that an input is of: the worker that its `agent_id` names under the session, or
    /// the session's own agent where it names none.
    fn agent(&self, common: &Common, observed: &mut Observed) -> Option<AgentId> {
        let Some(id) = common.agent_id.as_deref() else {
            return Some(self.tree.agent);
        };
        if let Ok(id) = ExternalId::from_reported(id) {
            Some(AgentId::worker(self.tree.session, &id))
        } else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a sub-agent",
            });
            None
        }
    }

    /// The prompt that an input names, by the harness's id of it, with the turn that it derives.
    fn turn(&self, common: &Common, observed: &mut Observed) -> Option<(TurnId, ExternalId)> {
        let Some(prompt) = common.prompt_id.as_deref() else {
            observed.skipped.push(NO_PROMPT);
            return None;
        };
        if let Ok(prompt) = ExternalId::from_reported(prompt) {
            Some((TurnId::derived(self.tree.session, &prompt), prompt))
        } else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a prompt",
            });
            None
        }
    }

    /// The agent and the turn of an input at the depth of a turn.
    fn in_turn(&self, common: &Common, observed: &mut Observed) -> Option<(AgentId, TurnId)> {
        let agent = self.agent(common, observed)?;
        let (turn, _) = self.turn(common, observed)?;
        Some((agent, turn))
    }

    /// The call that an input of a tool is of. `keyed` says whether the point keys its events by
    /// the harness's id of the call, which it must then name.
    fn call(
        tool_name: Option<String>,
        tool_use_id: Option<String>,
        keyed: bool,
        observed: &mut Observed,
    ) -> Option<Call> {
        let Some(name) = tool_name else {
            observed.skipped.push(NO_TOOL);
            return None;
        };
        let Ok(tool) = ExternalId::from_reported(&name) else {
            observed.skipped.push(Skipped::BadId {
                what: "the name of a tool",
            });
            return None;
        };
        let id = match (tool_use_id, keyed) {
            (_, false) => None,
            (None, true) => {
                observed.skipped.push(NO_CALL);
                return None;
            }
            (Some(id), true) => {
                if let Ok(id) = ExternalId::from_reported(&id) {
                    Some(id)
                } else {
                    observed.skipped.push(Skipped::BadId {
                        what: "the harness's id of a call of a tool",
                    });
                    return None;
                }
            }
        };
        Some(Call { tool, name, id })
    }

    fn session_started(&self, source: Option<&str>, model: Option<&str>, observed: &mut Observed) {
        // The harness calls the start of a session that ended a start, as of any other, where it takes the
        // id for a new one: it resumes the session. One from before the end came late and resumes nothing.
        let ended = self.cx.known.ended_at(self.tree.session);
        // The harness that compacts a session goes on in it, and starts nothing.
        let compacts = source == Some("compact");
        let anew = !compacts && ended.is_some_and(|end| end <= self.cx.clock.now());
        // A resume is written always, under the first draw of its input, so that a resume taken
        // twice under one stamp writes its first time again and nothing new; the start and its
        // report come before it where Hive does not hold the start.
        let resumed = (source == Some("resume") || anew)
            .then(|| self.made("the resume of a session", observed));
        if !self.cx.known.started(self.tree.session) {
            self.started_here(source, model, observed);
        }
        // A start again of a session that started gives nothing else: its folder stays that of
        // the first start of it that Hive took (the module doc).
        if let Some(Some(id)) = resumed {
            let resumed = session::Resumed {
                rotation: None,
                placement: None,
            };
            write(observed, self.of_session(id, resumed.into()));
        }
    }

    /// The start of a session whose start Hive does not hold, and its report.
    fn started_here(&self, source: Option<&str>, model: Option<&str>, observed: &mut Observed) {
        let derived_from = match source {
            Some("startup" | "clear") => Some(Vec::new()),
            // A fork, or a resume, a compaction or a start of a word that the reading does not know
            // of a session whose start Hive did not take: the input names no origin.
            _ => None,
        };
        // The folder as the harness reported it, of any length and in any script: the workspace
        // is derived from its bytes, and the event holds the id and nothing of the folder.
        let Some(folder) = &self.folder else {
            observed.skipped.push(NO_FOLDER);
            return;
        };
        let started = session::Started {
            harness: self.declaration.harness.clone(),
            workspace: folder.workspace(self.cx.node),
            harness_id: Some(self.session.clone()),
        };
        let id = self.keyed::<session::Started>(&self.session);
        if !write(observed, self.of_session(id, started.into())) {
            return;
        }
        let reported = session::Reported {
            about: id,
            on: session::ReportOn::Started {
                model: model.and_then(|model| DialSetting::from_reported(model).ok()),
                effort: None,
                account: None,
                derived_from,
            },
        };
        let report = Self::report::<session::Reported>(id);
        write(observed, self.of_session(report, reported.into()));
    }

    fn session_ended(&self, common: &Common, observed: &mut Observed) {
        if self.cx.known.ended(self.tree.session).is_some() {
            // Hive ended the session and wrote its end, as what it meant.
            return;
        }
        let prompt = match common.prompt_id.as_deref().map(ExternalId::from_reported) {
            Some(Ok(prompt)) => Some(prompt),
            Some(Err(_)) => {
                observed.skipped.push(Skipped::BadId {
                    what: "the harness's id of a prompt",
                });
                return;
            }
            None => None,
        };
        let ended = session::Ended::reported(EndCause::Closed {}, &self.session, prompt.as_ref());
        // An end at a prompt is keyed by it; an end at no prompt has a made id (the module doc).
        let id = match &prompt {
            Some(prompt) => self.keyed::<session::Ended>(prompt),
            None => {
                let Some(id) = self.made("the end of a session", observed) else {
                    return;
                };
                id
            }
        };
        write(observed, self.of_session(id, ended.into()));
    }

    /// The person, where what this session is told by hand is theirs: the context names them, and Hive did
    /// not launch the session (the module doc, Whose a prompt is).
    fn by_hand(&self) -> Option<PersonId> {
        let launched = self.cx.known.session(&self.session).is_some();
        self.cx.person.filter(|_| !launched)
    }

    fn prompted(&self, common: &Common, notice: bool, observed: &mut Observed) {
        let Some(agent) = self.agent(common, observed) else {
            return;
        };
        let Some((turn, prompt)) = self.turn(common, observed) else {
            return;
        };
        let id = self.keyed::<turn::Started>(&prompt);
        let started = turn::Started {
            harness_id: Some(prompt),
        };
        if !write(
            observed,
            self.fields(id, started.into(), agent, Some(turn), None),
        ) {
            return;
        }
        // A prompt that the harness submitted as a task's notice names no prompter, which the core
        // reads as the harness; a typed one names the person, where the hook may (`Self::by_hand`).
        let Some(person) = self.by_hand().filter(|_| !notice) else {
            return;
        };
        let reported = turn::Reported {
            about: id,
            on: turn::ReportOn::Started {},
        };
        let report = Self::report::<turn::Reported>(id);
        let actor = Some(Actor::Person { person });
        write(
            observed,
            self.fields(report, reported.into(), agent, Some(turn), actor),
        );
    }

    fn expanded(
        &self,
        common: &Common,
        expansion_type: Option<&str>,
        command_name: Option<&str>,
        observed: &mut Observed,
    ) {
        let (Some("slash_command"), Some(command)) = (expansion_type, command_name) else {
            observed.skipped.push(NO_SKILL);
            return;
        };
        let Ok(skill) = ExternalId::from_reported(command) else {
            observed.skipped.push(Skipped::BadId {
                what: "the name of a skill",
            });
            return;
        };
        let Some((agent, turn)) = self.in_turn(common, observed) else {
            return;
        };
        let Some(id) = self.made("the load of a skill", observed) else {
            return;
        };
        let loaded = skill::Loaded {
            harness_id: None,
            skill,
        };
        write(
            observed,
            self.fields(id, loaded.into(), agent, Some(turn), None),
        );
    }

    fn called(
        &self,
        common: &Common,
        tool_name: Option<String>,
        tool_use_id: Option<String>,
        server: Option<&str>,
        observed: &mut Observed,
    ) {
        let Some(call) = Self::call(tool_name, tool_use_id, true, observed) else {
            return;
        };
        let Some((agent, turn)) = self.in_turn(common, observed) else {
            return;
        };
        let Some(harness_id) = call.id else {
            return;
        };
        let called = tool::Called {
            harness_id: Some(harness_id.clone()),
            tool: call.tool,
            class: class::class_of(&call.name, server),
        };
        let id = self.keyed::<tool::Called>(&harness_id);
        let tool = called.tool.clone();
        if write(
            observed,
            self.fields(id, called.into(), agent, Some(turn), None),
        ) && common.agent_id.is_none()
        {
            self.closed_after_its_end(turn, &harness_id, &tool, observed);
        }
    }

    fn asked(
        &self,
        common: &Common,
        tool_name: Option<String>,
        server: Option<&str>,
        observed: &mut Observed,
    ) {
        let Some(call) = Self::call(tool_name, None, false, observed) else {
            return;
        };
        let Some((agent, turn)) = self.in_turn(common, observed) else {
            return;
        };
        let harness_id = self.asking(agent, turn, &call.tool);
        let id = match &harness_id {
            Some(harness_id) => self.keyed::<permission::Requested>(harness_id),
            None => {
                let Some(id) = self.made("a request of a permission", observed) else {
                    return;
                };
                id
            }
        };
        let requested = permission::Requested {
            harness_id,
            class: class::class_of(&call.name, server),
            tool: call.tool,
        };
        write(
            observed,
            self.fields(id, requested.into(), agent, Some(turn), None),
        );
    }

    /// The harness's id of the call whose permission an input of `PermissionRequest` asks for,
    /// where Hive can tell it ([The request of a call](self#the-request-of-a-call)): in a session
    /// that Hive launched, the id of the one call of the agent and the tool that stands in the turn.
    fn asking(&self, agent: AgentId, turn: TurnId, tool: &ExternalId) -> Option<ExternalId> {
        self.cx.known.session(&self.session)?;
        let standing = self.cx.known.standing(self.tree.session);
        let mut calls = standing
            .calls
            .into_iter()
            .filter(|call| call.agent == agent && call.turn == turn && call.tool == *tool);
        let call = calls.next()?;
        if calls.next().is_some() {
            return None;
        }
        call.harness_id
    }

    /// The end of a call that ran, as `ok`, `failed` or `interrupted`: its end, the report of how
    /// long it ran where the input says, and the decision that let it run.
    fn ran(
        &self,
        common: &Common,
        call: Call,
        outcome: tool::ToolOutcome,
        duration_ms: Option<u64>,
        observed: &mut Observed,
    ) -> Option<(AgentId, TurnId, ExternalId)> {
        let (agent, turn) = self.in_turn(common, observed)?;
        let harness_id = call.id?;
        let ending = Ending {
            agent,
            turn,
            harness_id: &harness_id,
            tool: &call.tool,
            at: self.cx.clock.now(),
        };
        let end = self.keyed::<tool::Finished>(&harness_id);
        let duration = duration_ms.and_then(|ms| Duration::from_millis(ms).ok());
        if self.finished(&ending, outcome, observed)
            && let Some(duration) = duration
        {
            let reported = tool::Reported {
                about: end,
                on: tool::ReportOn::Finished {
                    result_size: None,
                    duration: Some(duration),
                },
            };
            let report = Self::report::<tool::Reported>(end);
            write(
                observed,
                self.fields(report, reported.into(), agent, Some(turn), None),
            );
        }
        self.decided(&ending, permission::PermissionVerdict::Allow, observed);
        Some((agent, turn, harness_id.clone()))
    }

    /// The end of a call, keyed by the call, and whether it was kept.
    fn finished(
        &self,
        ending: &Ending<'_>,
        outcome: tool::ToolOutcome,
        observed: &mut Observed,
    ) -> bool {
        let finished = tool::Finished {
            harness_id: Some(ending.harness_id.clone()),
            tool: ending.tool.clone(),
            outcome,
        };
        let id = self.keyed::<tool::Finished>(ending.harness_id);
        write(observed, self.of_call(ending, id, finished.into()))
    }

    /// The decision of the permission of a call, keyed by the call.
    fn decided(
        &self,
        ending: &Ending<'_>,
        verdict: permission::PermissionVerdict,
        observed: &mut Observed,
    ) {
        let decided = permission::Decided {
            harness_id: Some(ending.harness_id.clone()),
            tool: ending.tool.clone(),
            verdict,
        };
        let id = self.keyed::<permission::Decided>(ending.harness_id);
        write(observed, self.of_call(ending, id, decided.into()));
    }

    /// The fields of an end or a decision of a call, at its turn and its time.
    fn of_call(&self, ending: &Ending<'_>, id: EventId, data: Data) -> EventFields {
        self.fields_at(ending.at, id, data, ending.agent, Some(ending.turn), None)
    }

    fn done(
        &self,
        common: &Common,
        tool_name: Option<String>,
        tool_use_id: Option<String>,
        duration_ms: Option<u64>,
        (skill, success, task): (Option<String>, Option<bool>, TaskKeys),
        observed: &mut Observed,
    ) {
        let Some(call) = Self::call(tool_name, tool_use_id, true, observed) else {
            return;
        };
        let name = call.name.clone();
        let Some((agent, turn, harness_id)) =
            self.ran(common, call, tool::ToolOutcome::Ok, duration_ms, observed)
        else {
            return;
        };
        match name.as_str() {
            "TaskCreate" => return self.task_made(agent, turn, task.made, observed),
            "TaskUpdate" => return self.task_moved(agent, turn, task, success, observed),
            _ => {}
        }
        // A call of `Skill` loaded its skill where the harness says it succeeded, and else loaded
        // nothing.
        let Some(skill) = skill.filter(|_| name == "Skill" && success == Some(true)) else {
            return;
        };
        let Ok(skill) = ExternalId::from_reported(&skill) else {
            observed.skipped.push(Skipped::BadId {
                what: "the name of a skill",
            });
            return;
        };
        let loaded = skill::Loaded {
            harness_id: Some(harness_id.clone()),
            skill,
        };
        let id = self.keyed::<skill::Loaded>(&harness_id);
        write(
            observed,
            self.fields(id, loaded.into(), agent, Some(turn), None),
        );
    }

    /// A task that a call of `TaskCreate` made in the harness's own list ([The task
    /// list](self#the-task-list)), owned by the agent of the call.
    fn task_made(
        &self,
        agent: AgentId,
        turn: TurnId,
        made: Option<String>,
        observed: &mut Observed,
    ) {
        let Some(harness_id) = Self::task_id(made, observed) else {
            return;
        };
        let Some(id) = self.made("a task of the harness's list", observed) else {
            return;
        };
        let created = task::Created {
            id: TaskId::derived(self.tree.session, &harness_id),
            title: None,
            description: None,
            owner: Some(agent),
            checklist: Vec::new(),
            ticket: None,
            harness_id: Some(harness_id),
        };
        write(
            observed,
            self.fields(id, created.into(), agent, Some(turn), None),
        );
    }

    /// A change of the status of a task of the harness's own list that a call of `TaskUpdate`
    /// made, where the harness says it took ([The task list](self#the-task-list)).
    fn task_moved(
        &self,
        agent: AgentId,
        turn: TurnId,
        task: TaskKeys,
        success: Option<bool>,
        observed: &mut Observed,
    ) {
        let Some(word) = task.to.or(task.asked).filter(|_| success == Some(true)) else {
            return;
        };
        let Some(status) = status_of(&word) else {
            observed.skipped.push(UNKNOWN_STATUS);
            return;
        };
        let Some(harness_id) = Self::task_id(task.changed, observed) else {
            return;
        };
        let Some(id) = self.made("a change of a task of the harness's list", observed) else {
            return;
        };
        let updated = task::Updated {
            task: TaskId::derived(self.tree.session, &harness_id),
            status,
            owner: Some(agent),
            checklist: None,
        };
        write(
            observed,
            self.fields(id, updated.into(), agent, Some(turn), None),
        );
    }

    /// The harness's id of a task of its list, or the skip of the input where it names none, or
    /// none that is an external id.
    fn task_id(id: Option<String>, observed: &mut Observed) -> Option<ExternalId> {
        let Some(id) = id else {
            observed.skipped.push(NO_TASK);
            return None;
        };
        let id = ExternalId::from_reported(&id).ok();
        if id.is_none() {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a task",
            });
        }
        id
    }

    fn failed(
        &self,
        common: &Common,
        tool_name: Option<String>,
        tool_use_id: Option<String>,
        is_interrupt: Option<bool>,
        duration_ms: Option<u64>,
        observed: &mut Observed,
    ) {
        let Some(call) = Self::call(tool_name, tool_use_id, true, observed) else {
            return;
        };
        let outcome = if is_interrupt == Some(true) {
            tool::ToolOutcome::Interrupted
        } else {
            tool::ToolOutcome::Failed
        };
        self.ran(common, call, outcome, duration_ms, observed);
    }

    fn denied(
        &self,
        common: &Common,
        tool_name: Option<String>,
        tool_use_id: Option<String>,
        observed: &mut Observed,
    ) {
        let Some(call) = Self::call(tool_name, tool_use_id, true, observed) else {
            return;
        };
        let Some((agent, turn)) = self.in_turn(common, observed) else {
            return;
        };
        let Some(harness_id) = call.id else {
            return;
        };
        let ending = Ending {
            agent,
            turn,
            harness_id: &harness_id,
            tool: &call.tool,
            at: self.cx.clock.now(),
        };
        self.refused(&ending, observed);
    }

    /// A call that the harness refused, keyed by the call: the decision `deny`, and its end as
    /// `refused`.
    fn refused(&self, ending: &Ending<'_>, observed: &mut Observed) {
        self.decided(ending, permission::PermissionVerdict::Deny, observed);
        self.finished(ending, tool::ToolOutcome::Refused, observed);
    }

    /// Closes what the turn of an input that ends it leaves open: the calls of the session's own
    /// agent in that turn that Hive holds open, as the closing says (the module doc, The
    /// closings). A point inside a worker, or one that names no prompt, closes nothing; the end of
    /// its turn said why it skipped.
    fn close(&self, common: &Common, closing: Closing, observed: &mut Observed) {
        if common.agent_id.is_some() {
            return;
        }
        let prompt = common
            .prompt_id
            .as_deref()
            .and_then(|prompt| ExternalId::from_reported(prompt).ok());
        let Some(prompt) = prompt else {
            return;
        };
        let (agent, turn) = (self.tree.agent, TurnId::derived(self.tree.session, &prompt));
        let standing = self.cx.known.standing(self.tree.session);
        let calls: Vec<&OpenCall> = standing
            .calls
            .iter()
            .filter(|call| call.agent == agent && call.turn == turn)
            .collect();
        let refused: BTreeSet<usize> = match closing {
            Closing::Refuse => (0..calls.len()).collect(),
            Closing::Interrupt => BTreeSet::new(),
            // A refusal where no request of the turn stands, of any agent, is of a call whose
            // request Hive does not hold: the latest call of the session's own agent.
            Closing::RefuseAsked if !standing.requests.iter().any(|asked| asked.turn == turn) => {
                calls.len().checked_sub(1).into_iter().collect()
            }
            Closing::RefuseAsked => {
                let mut refused = BTreeSet::new();
                let asked = standing
                    .requests
                    .iter()
                    .filter(|request| request.agent == agent && request.turn == turn);
                for request in asked {
                    let latest = (0..calls.len())
                        .rev()
                        .find(|at| !refused.contains(at) && calls[*at].tool == request.tool);
                    refused.extend(latest);
                }
                refused
            }
        };
        let now = self.cx.clock.now();
        for (at, call) in calls.iter().enumerate() {
            let Some(harness_id) = &call.harness_id else {
                continue;
            };
            let ending = Ending {
                agent: call.agent,
                turn: call.turn,
                harness_id,
                tool: &call.tool,
                at: now,
            };
            if refused.contains(&at) {
                self.refused(&ending, observed);
            } else {
                self.finished(&ending, tool::ToolOutcome::Interrupted, observed);
            }
        }
    }

    /// Closes the call of a `PreToolUse` of the session's own agent whose turn ended at or after
    /// the time of the input, though Hive takes the input after that end (the module doc, The
    /// closings): as the first such end closed the calls that stood at it, at the time of that
    /// end. An end at `Stop` or `StopFailure` refuses it; an end at `Interrupt` interrupts it,
    /// since the log holds no reason of an interrupt; an end of the session under the turn closes
    /// nothing, as it closes nothing at its own point.
    fn closed_after_its_end(
        &self,
        turn: TurnId,
        call: &ExternalId,
        tool: &ExternalId,
        observed: &mut Observed,
    ) {
        let now = self.cx.clock.now();
        let ends = self.cx.known.turn_ends(self.tree.session, turn);
        let Some(first) = ends
            .iter()
            .filter(|ended| ended.agent == self.tree.agent && now <= ended.end.at)
            .min_by_key(|ended| ended.end.at)
        else {
            return;
        };
        let ending = Ending {
            agent: self.tree.agent,
            turn,
            harness_id: call,
            tool,
            at: first.end.at,
        };
        match first.end.cause {
            TurnEndCause::Finished {} => self.refused(&ending, observed),
            TurnEndCause::Interrupted {} => {
                self.finished(&ending, tool::ToolOutcome::Interrupted, observed);
            }
            TurnEndCause::SessionEnded {} => {}
        }
    }

    /// The worker that a start or an end of a sub-agent is about, as the harness names it, under
    /// the session of the input, and the id of its agent.
    fn worker(&self, common: &Common, observed: &mut Observed) -> Option<(agent::Worker, AgentId)> {
        let id = common
            .agent_id
            .as_deref()
            .and_then(|id| ExternalId::from_reported(id).ok());
        let Some(id) = id else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a sub-agent",
            });
            return None;
        };
        let agent = AgentId::worker(self.tree.session, &id);
        let worker = agent::Worker {
            session: self.tree.session,
            harness_id: id,
        };
        Some((worker, agent))
    }

    /// The fields of an event of a worker: at the depth of an agent, in the run of the session.
    fn of_worker(&self, id: EventId, data: Data, agent: AgentId) -> EventFields {
        EventFields {
            session: None,
            ..self.fields(id, data, agent, None, None)
        }
    }

    fn worker_started(&self, common: &Common, observed: &mut Observed) {
        let Some((worker, agent)) = self.worker(common, observed) else {
            return;
        };
        let id = self.keyed::<agent::Started>(&worker.harness_id);
        let kind = common.agent_type.as_deref();
        let name = kind
            .map(str::to_ascii_lowercase)
            .and_then(|text| text.parse::<AgentName>().ok())
            .or_else(|| "worker".parse().ok());
        let Some(name) = name else {
            return;
        };
        let started = agent::Started {
            parent: Some(self.tree.agent),
            step: None,
            template: None,
            name,
            role: kind
                .and_then(ReportedName::from_reported)
                .map(|name| AgentRole::Reported { name }),
            hosting: Hosting::InSession,
            brief: None,
            worker: Some(worker),
        };
        write(observed, self.of_worker(id, started.into(), agent));
    }

    fn worker_finished(&self, common: &Common, observed: &mut Observed) {
        if common.agent_type.as_deref() == Some("") {
            observed.skipped.push(OWN_AGENT);
            return;
        }
        let Some((worker, agent)) = self.worker(common, observed) else {
            return;
        };
        let id = self.keyed::<agent::Finished>(&worker.harness_id);
        let finished = agent::Finished::of(AgentOutcome::Done, Some(worker));
        write(observed, self.of_worker(id, finished.into(), agent));
    }

    fn turn_ended(
        &self,
        common: &Common,
        ended: turn::Ended,
        actor: Option<Actor>,
        observed: &mut Observed,
    ) {
        let Some((agent, turn)) = self.in_turn(common, observed) else {
            return;
        };
        let Some(id) = self.made("the end of a turn", observed) else {
            return;
        };
        write(
            observed,
            self.fields(id, ended.into(), agent, Some(turn), actor),
        );
    }

    fn request_failed(&self, common: &Common, error: Option<&str>, observed: &mut Observed) {
        // A failure that names no error is not written: the kind holds the error's name.
        let Some(error) = error else {
            return;
        };
        let Ok(error) = ExternalId::from_reported(error) else {
            observed.skipped.push(Skipped::BadId {
                what: "the name of an error",
            });
            return;
        };
        let Some((agent, turn)) = self.in_turn(common, observed) else {
            return;
        };
        let Some(id) = self.made("a failure of a request of a model", observed) else {
            return;
        };
        let failed = model_request::Failed {
            harness_id: None,
            error,
        };
        write(
            observed,
            self.fields(id, failed.into(), agent, Some(turn), None),
        );
    }

    fn compacted(&self, observed: &mut Observed) {
        let Some(id) = self.made("a compaction", observed) else {
            return;
        };
        let compacted = session::Compacted {
            context_before: None,
            context_after: None,
        };
        write(observed, self.of_session(id, compacted.into()));
    }
}

/// Makes an event and keeps it, or skips the input where it breaks a rule of its kind. It says
/// whether the event was kept.
fn write(observed: &mut Observed, fields: EventFields) -> bool {
    match Event::new(fields) {
        Ok(event) => {
            observed.events.push(event);
            true
        }
        Err(_) => {
            observed.skipped.push(Skipped::Unreadable {
                what: "an input whose event breaks a rule of its kind",
            });
            false
        }
    }
}
