//! The tests of the reading of the hooks: each point with the fields that the recordings of
//! releases 2.1.332 and 2.1.346 show and invented values, and the rules of the module doc.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use hive_adapter::{
    Adapter, Asked, Cx, EndedTurn, HarnessVersion, Input, Known, Observed, OpenCall, OpenRequest,
    Seen, Skipped, Standing, Tested, Tree, Warning,
};
use hive_core::actor::Actor;
use hive_core::clock::{Entropy, NoEntropy, SeededEntropy, SimulatedClock, draw};
use hive_core::cost::Count;
use hive_core::event::workspace::Folder;
use hive_core::event::{
    Data, Event, EventId, EventKey, Keying, KindName, ReportKey, Source, agent, model_request,
    permission, session, skill, task, tool, turn,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, RANDOM_BYTES, ReportedName, RunId, SessionId, TurnId,
    WorkspaceId,
};
use hive_core::name::AgentName;
use hive_core::placement::DialSetting;
use hive_core::spine::{AgentOutcome, AgentRole, EndCause, Hosting, TurnEnd, TurnEndCause};
use hive_core::strategy::{config, reported_text};
use hive_core::time::{Duration, Timestamp};
use hive_rules::contract::{Answer, Ask, Go, Point, Subject, Through, Typed};
use proptest::prelude::*;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use hive_core::task::{TaskId, TaskStatus};

use super::payload::TASK_NOTIFICATION;
use super::point::HookPoint;
use super::{
    NO_CALL, NO_FOLDER, NO_PROMPT, NO_SKILL, NO_TASK, NO_TOOL, NOT_A_HOOK, OWN_AGENT,
    UNKNOWN_STATUS, class, not_read, status_of,
};
use crate::adapter::{ClaudeCode, declaration, harness};

/// The time of the clock of the tests: 2030-01-01T00:00:00Z.
const START_MS: i64 = 1_893_456_000_000;

/// The harness's id of the session of the tests, invented in the form that the harness gives.
const SESSION: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";

/// The folder of that session, invented.
const FOLDER: &str = "/work/shop";

/// The transcript of that session, invented in the form of the page.
const TRANSCRIPT: &str = "~/.claude/projects/-work-shop/0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60.jsonl";

/// The scratch folder of that session, invented.
const SCRATCH: &str = "~/.claude/scratchpad/0f6c1a52";

/// The harness's id of a prompt of that session, invented.
const PROMPT: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

/// The harness's id of a sub-agent of that session, invented in the recorded form: `a` and 16
/// hexadecimal digits, 17 characters in all.
const WORKER: &str = "a3e81c0d29f4b6a71";

/// The harness's id of a call of a tool, invented in the recorded form.
const CALL: &str = "toolu_01Hc7Qm2Vx9Lr4Tz8Np3Ks6W";

/// The keys that the reading takes, at one point or another ([`super::payload`]).
const READ: &[&str] = &[
    "hook_event_name",
    "session_id",
    "prompt_id",
    "cwd",
    "agent_id",
    "agent_type",
    "source",
    "model",
    "prompt",
    "expansion_type",
    "command_name",
    "tool_name",
    "tool_use_id",
    "mcp_server",
    "duration_ms",
    "tool_input",
    "tool_response",
    "is_interrupt",
    "error",
    "reason",
    "background_tasks",
    "session_crons",
];

/// The fields of every input, of the session of the tests.
fn common(point: &str) -> Value {
    json!({
        "session_id": SESSION,
        "transcript_path": TRANSCRIPT,
        "cwd": FOLDER,
        "scratchpad_dir": SCRATCH,
        "hook_event_name": point,
    })
}

/// The fields of an input inside a turn, as of release 2.1.346: the prompt, the mode, the model
/// and the size of the context window.
fn in_turn(point: &str) -> Value {
    with(
        common(point),
        &[
            ("prompt_id", json!(PROMPT)),
            ("permission_mode", json!("default")),
            ("effort", json!({"level": "medium"})),
            ("model", json!("a-model")),
            ("context_window", json!({"context_window_size": 1_000_000})),
        ],
    )
}

/// An input with these keys set.
fn with(mut input: Value, keys: &[(&str, Value)]) -> Value {
    for (key, value) in keys {
        input[*key] = value.clone();
    }
    input
}

/// An input without these keys.
fn without(mut input: Value, keys: &[&str]) -> Value {
    if let Some(fields) = input.as_object_mut() {
        for key in keys {
            fields.remove(*key);
        }
    }
    input
}

/// The input of `SessionStart`, with the recorded fields.
fn session_start() -> Value {
    with(
        common("SessionStart"),
        &[("source", json!("startup")), ("model", json!("a-model"))],
    )
}

/// The input of `SessionStart` of a session taken up again, as release 2.1.346 gives it.
fn session_resume() -> Value {
    with(
        session_start(),
        &[
            ("source", json!("resume")),
            ("seconds_since_last_response", json!(312)),
            ("context_tokens", json!(48_211)),
            ("prompt_cache_likely_expired", json!(false)),
            ("estimated_cache_write_usd", json!(0.18)),
        ],
    )
}

/// The input of `SubagentStart`, with the recorded fields.
fn subagent_start() -> Value {
    with(
        common("SubagentStart"),
        &[
            ("prompt_id", json!(PROMPT)),
            ("agent_id", json!(WORKER)),
            ("agent_type", json!("Explore")),
        ],
    )
}

/// The input of `SubagentStop`, with the recorded fields.
fn subagent_stop() -> Value {
    with(
        in_turn("SubagentStop"),
        &[
            ("agent_id", json!(WORKER)),
            ("agent_type", json!("Explore")),
            ("stop_hook_active", json!(false)),
            (
                "agent_transcript_path",
                json!(
                    "~/.claude/projects/-work-shop/0f6c1a52/subagents/agent-a3e81c0d29f4b6a71.jsonl"
                ),
            ),
            (
                "last_assistant_message",
                json!("The search found two places to change."),
            ),
            (
                "background_tasks",
                json!([{
                    "id": "b7c1",
                    "type": "agent",
                    "status": "running",
                    "description": "Read the notes.",
                    "agent_type": "general-purpose",
                }]),
            ),
            ("session_crons", json!([])),
        ],
    )
}

/// The input of `SessionEnd`, with the recorded fields.
fn session_end() -> Value {
    with(
        common("SessionEnd"),
        &[
            ("prompt_id", json!(PROMPT)),
            ("reason", json!("prompt_input_exit")),
        ],
    )
}

/// The input of `UserPromptSubmit`, with the recorded fields and this prompt.
fn prompt_submit(prompt: &str) -> Value {
    with(
        common("UserPromptSubmit"),
        &[
            ("prompt_id", json!(PROMPT)),
            ("permission_mode", json!("default")),
            ("prompt", json!(prompt)),
        ],
    )
}

/// The input of `UserPromptExpansion` of a slash command, with the recorded fields.
fn prompt_expansion() -> Value {
    with(
        common("UserPromptExpansion"),
        &[
            ("prompt_id", json!(PROMPT)),
            ("permission_mode", json!("default")),
            ("expansion_type", json!("slash_command")),
            ("command_name", json!("shop-tools:review")),
            ("command_args", json!("the last change")),
            ("command_source", json!("userSettings")),
            ("prompt", json!("/shop-tools:review the last change")),
        ],
    )
}

/// The input of `PreToolUse` of a call of this tool.
fn pre_tool_use(tool: &str) -> Value {
    with(
        in_turn("PreToolUse"),
        &[
            ("tool_name", json!(tool)),
            (
                "tool_input",
                json!({"command": "ls", "description": "List."}),
            ),
            ("tool_use_id", json!(CALL)),
        ],
    )
}

/// The input of `PermissionRequest` of a call of this tool, which names no id of the call.
fn permission_request(tool: &str) -> Value {
    with(
        in_turn("PermissionRequest"),
        &[
            ("tool_name", json!(tool)),
            ("tool_input", json!({"command": "ls"})),
            (
                "permission_suggestions",
                json!([{"type": "addRules", "behavior": "allow", "destination": "localSettings"}]),
            ),
        ],
    )
}

/// The input of `PostToolUse` of a call of this tool.
fn post_tool_use(tool: &str) -> Value {
    with(
        in_turn("PostToolUse"),
        &[
            ("tool_name", json!(tool)),
            ("tool_input", json!({"command": "ls"})),
            (
                "tool_response",
                json!({"stdout": "notes.md", "interrupted": false}),
            ),
            ("tool_use_id", json!(CALL)),
            ("duration_ms", json!(737)),
        ],
    )
}

/// The input of `PostToolUse` of a call of `Skill` that loaded the skill, or did not.
fn skill_done(success: Value) -> Value {
    with(
        post_tool_use("Skill"),
        &[
            (
                "tool_input",
                json!({"skill": "shop-tools:review", "args": "now"}),
            ),
            (
                "tool_response",
                json!({"success": success, "commandName": "shop-tools:review"}),
            ),
        ],
    )
}

/// The input of `PostToolUse` of a call of `TaskCreate` that made the task of this id in the
/// harness's own list, in the form of release 2.1.347.
fn task_made(id: Value) -> Value {
    with(
        post_tool_use("TaskCreate"),
        &[
            (
                "tool_input",
                json!({"subject": "Mend the gate", "description": "The hinge is loose"}),
            ),
            (
                "tool_response",
                json!({"task": {"id": id, "subject": "Mend the gate", "description": "The hinge is loose"}}),
            ),
        ],
    )
}

/// The input of `PostToolUse` of a call of `TaskUpdate` that asked for a status of the task `2`,
/// with the harness's answer, in the form of release 2.1.347.
fn task_moved(asked: &str, response: Value) -> Value {
    with(
        post_tool_use("TaskUpdate"),
        &[
            ("tool_input", json!({"taskId": "2", "status": asked})),
            ("tool_response", response),
        ],
    )
}

/// The harness's answer to a change of the status of the task `2` that took.
fn moved(from: &str, to: &str) -> Value {
    json!({
        "success": true,
        "taskId": "2",
        "updatedFields": ["status"],
        "statusChange": {"from": from, "to": to},
    })
}

/// The task of the harness's id given, in the list of the session of the tests.
fn mirrored(harness_id: &str) -> TaskId {
    TaskId::derived(by_hand().session, &external(harness_id))
}

/// The events of an input that are of tasks.
fn of_tasks(observed: &Observed) -> Vec<&Event> {
    observed
        .events
        .iter()
        .filter(|event| event.data.name().starts_with("task."))
        .collect()
}

/// An input inside the worker of the tests.
fn inside_the_worker(input: Value) -> Value {
    with(
        input,
        &[
            ("agent_id", json!(WORKER)),
            ("agent_type", json!("Explore")),
        ],
    )
}

/// The input of `PostToolUseFailure` of a call of this tool.
fn post_tool_use_failure(tool: &str, is_interrupt: bool) -> Value {
    with(
        in_turn("PostToolUseFailure"),
        &[
            ("tool_name", json!(tool)),
            ("tool_input", json!({"file_path": "/work/shop/gone.md"})),
            ("tool_use_id", json!(CALL)),
            ("error", json!("File does not exist.")),
            ("is_interrupt", json!(is_interrupt)),
            ("duration_ms", json!(4)),
        ],
    )
}

/// The input of `PermissionDenied`, as the reference gives it: no recording holds one, since it
/// runs in auto mode alone.
fn permission_denied(tool: &str) -> Value {
    with(
        in_turn("PermissionDenied"),
        &[
            ("permission_mode", json!("auto")),
            ("tool_name", json!(tool)),
            ("tool_input", json!({"command": "rm notes.md"})),
            ("tool_use_id", json!(CALL)),
            ("reason", json!("The classifier refused it.")),
        ],
    )
}

/// The input of `Stop`, with the recorded fields.
fn stop() -> Value {
    with(
        in_turn("Stop"),
        &[
            ("stop_hook_active", json!(false)),
            ("last_assistant_message", json!("Done.")),
            ("background_tasks", json!([])),
            ("session_crons", json!([])),
        ],
    )
}

/// The input of `StopFailure`, as the reference gives it: no recording holds one, since it needs
/// an error of the service.
fn stop_failure() -> Value {
    with(
        in_turn("StopFailure"),
        &[
            ("error", json!("rate_limit")),
            (
                "error_details",
                json!("Too many requests in the last minute."),
            ),
            ("last_assistant_message", json!("")),
        ],
    )
}

/// The input of `Interrupt` from this source, with the fields of release 2.1.346.
fn interrupt(source: &str) -> Value {
    with(
        in_turn("Interrupt"),
        &[
            ("source", json!(source)),
            ("reason", json!("stop")),
            ("via", json!("terminal")),
        ],
    )
}

/// The input of `PostCompact`, with the fields of release 2.1.346.
fn post_compact() -> Value {
    with(
        common("PostCompact"),
        &[
            ("prompt_id", json!(PROMPT)),
            ("trigger", json!("manual")),
            ("compact_summary", json!("The session read the notes.")),
        ],
    )
}

/// The input of each point that the reading reads, in the order of a session.
fn every_point() -> Vec<Value> {
    vec![
        session_start(),
        prompt_submit("Find the two places to change."),
        prompt_expansion(),
        pre_tool_use("Bash"),
        permission_request("Bash"),
        post_tool_use("Bash"),
        post_tool_use_failure("Read", false),
        permission_denied("Bash"),
        subagent_start(),
        subagent_stop(),
        stop(),
        stop_failure(),
        interrupt("user"),
        post_compact(),
        session_end(),
    ]
}

/// The inputs whose every event has a derived id: a hook sent again gives them again.
fn derived_points() -> Vec<Value> {
    vec![
        session_start(),
        prompt_submit("Find the two places to change."),
        pre_tool_use("Bash"),
        post_tool_use("Bash"),
        post_tool_use_failure("Read", false),
        permission_denied("Bash"),
        subagent_start(),
        subagent_stop(),
        session_end(),
    ]
}

fn start() -> Timestamp {
    Timestamp::from_unix_millis(START_MS)
        .unwrap_or_else(|error| panic!("the start of the tests is a time: {error:?}"))
}

fn node() -> NodeId {
    NodeId::new(start(), [7; RANDOM_BYTES])
}

/// The person of the home of the tests.
fn person() -> PersonId {
    PersonId::new(start(), [9; RANDOM_BYTES])
}

fn external(text: &str) -> ExternalId {
    ExternalId::from_reported(text)
        .unwrap_or_else(|error| panic!("{text} is an external id: {error:?}"))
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

/// The turn of the prompt of the tests.
fn the_turn() -> TurnId {
    TurnId::derived(by_hand().session, &external(PROMPT))
}

/// The worker of the tests, by its agent.
fn the_worker_agent() -> AgentId {
    AgentId::worker(by_hand().session, &external(WORKER))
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

/// Hive launched no session and ended none, and holds the start of the session of the tests.
struct Held;

impl Known for Held {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        session == by_hand().session
    }
}

/// Hive launched no session, and holds an end of the session of the tests at this time, and its start
/// where `started` says so.
struct Over {
    at: Option<Timestamp>,
    started: bool,
}

impl Known for Over {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        self.started && session == by_hand().session
    }

    fn ended_at(&self, session: SessionId) -> Option<Timestamp> {
        self.at.filter(|_| session == by_hand().session)
    }
}

/// Hive launched every session, in this tree, and ended it where `ended` says so.
struct Launched {
    tree: Tree,
    ended: bool,
}

impl Known for Launched {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        Some(self.tree)
    }

    fn ended(&self, session: SessionId) -> Option<EndCause> {
        (self.ended && session == self.tree.session).then_some(EndCause::Stopped {})
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// Hive launched no session, ended none and holds the start of none, and holds these calls and
/// requests open in the session of the tests, in the order of their times.
struct Open(Standing);

impl Known for Open {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }

    fn standing(&self, session: SessionId) -> Standing {
        if session == by_hand().session {
            self.0.clone()
        } else {
            Standing::default()
        }
    }
}

/// A call of the session's own agent in the turn of the tests that stands open.
fn own_call(id: &str, tool: &str) -> OpenCall {
    OpenCall::new(
        Some(external(id)),
        external(tool),
        by_hand().agent,
        the_turn(),
    )
}

/// A request of the session's own agent in the turn of the tests that stands open.
fn own_request(tool: &str) -> OpenRequest {
    OpenRequest::new(external(tool), by_hand().agent, the_turn())
}

/// The input of `Interrupt` by the person for this reason, with the fields of release 2.1.346.
fn interrupt_for(reason: &str) -> Value {
    with(interrupt("user"), &[("reason", json!(reason))])
}

/// The closings among the events of an input, in order: for each, its kind, the harness's id of
/// the call that keys it, and the outcome or the verdict, after the end of its turn and any
/// failure of a request.
fn closings(observed: &Observed) -> Vec<(&'static str, String, String)> {
    observed
        .events
        .iter()
        .filter_map(|event| match &event.data {
            Data::ToolFinished(finished) => Some((
                "tool.finished",
                finished.harness_id.as_ref()?.as_str().to_owned(),
                format!("{:?}", finished.outcome),
            )),
            Data::PermissionDecided(decided) => Some((
                "permission.decided",
                decided.harness_id.as_ref()?.as_str().to_owned(),
                format!("{:?}", decided.verdict),
            )),
            _ => None,
        })
        .collect()
}

/// A closing, as [`closings`] gives it.
fn closing(kind: &'static str, call: &str, how: &str) -> (&'static str, String, String) {
    (kind, call.to_owned(), how.to_owned())
}

/// A source of randomness that has none.
struct Empty;

impl Entropy for Empty {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        Err(NoEntropy)
    }
}

/// What the adapter makes of an input, at a time, with entropy of a seed, and with the person of
/// the home where one is given.
fn observed_by(
    input: &[u8],
    known: &dyn Known,
    at: Timestamp,
    entropy: &dyn Entropy,
    person: Option<PersonId>,
) -> Observed {
    let clock = SimulatedClock::new(at);
    let cx = Cx::new(node(), &clock, entropy, known).with_person(person);
    ClaudeCode::observing()
        .observe(Input::new(&Source::Hook, input), &cx)
        .unwrap_or_else(|error| panic!("the adapter reads no hook: {error:?}"))
}

fn bytes(input: &Value) -> Vec<u8> {
    serde_json::to_vec(input)
        .unwrap_or_else(|error| panic!("an input of the tests is JSON: {error}"))
}

/// What the adapter makes of an input at a time and with entropy of a seed, with no person.
fn observed_at(input: &[u8], known: &dyn Known, at: Timestamp, entropy: &dyn Entropy) -> Observed {
    observed_by(input, known, at, entropy, None)
}

/// What the adapter makes of an input at the start of the tests, with entropy of the seed 7.
fn observed(input: &Value, known: &dyn Known) -> Observed {
    observed_at(&bytes(input), known, start(), &SeededEntropy::new(7))
}

/// What the adapter makes of an input with the person of the home in the context.
fn observed_with_person(input: &Value, known: &dyn Known) -> Observed {
    observed_by(
        &bytes(input),
        known,
        start(),
        &SeededEntropy::new(7),
        Some(person()),
    )
}

/// The one event of an input, where it gave one and skipped nothing.
fn one(observed: &Observed) -> &Event {
    assert!(
        observed.skipped.is_empty(),
        "the input was skipped: {:?}",
        observed.skipped
    );
    match observed.events.as_slice() {
        [event] => event,
        events => panic!(
            "the input gave {} events, not one: {events:?}",
            events.len()
        ),
    }
}

/// The name of the kind of an event.
fn kind_of(event: &Event) -> KindName {
    KindName::try_from(event.data.name().to_owned()).unwrap()
}

/// The kinds of the events of an input, in order.
fn kinds(observed: &Observed) -> Vec<&'static str> {
    observed
        .events
        .iter()
        .map(|event| event.data.name())
        .collect()
}

/// The id of an event of a kind keyed by the harness's id given, in the session of the tests.
fn keyed(kind: KindName, harness_id: &str) -> EventId {
    EventId::derived(&EventKey {
        session: by_hand().session,
        kind,
        harness_id: external(harness_id),
    })
}

/// The id of the hook's report of a kind on an event.
fn report_on(about: EventId, kind: KindName) -> EventId {
    EventId::reported(&ReportKey {
        about,
        kind,
        source: Source::Hook,
    })
}

/// The worker of the tests, as the harness names it: the session and its agent_id.
fn the_worker() -> agent::Worker {
    agent::Worker {
        session: by_hand().session,
        harness_id: external(WORKER),
    }
}

/// Whether a text has the recorded form of the id of a sub-agent.
fn of_the_recorded_form(id: &str) -> bool {
    id.len() == 17
        && id.starts_with('a')
        && id
            .bytes()
            .skip(1)
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[test]
fn the_invented_id_of_a_worker_has_the_recorded_form() {
    assert!(
        of_the_recorded_form(WORKER),
        "{WORKER} is not `a` and 16 hexadecimal digits"
    );
    assert!(!of_the_recorded_form("a3e81c0d29f4b6a715"), "18 characters");
    assert!(!of_the_recorded_form("b3e81c0d29f4b6a71"), "no `a` first");
    assert!(!of_the_recorded_form("a3E81c0d29f4b6a71"), "a capital");
}

/// How an event's id is held: derived from the harness's id of its kind, a report on another
/// event, or made.
enum Id {
    Keyed(&'static str),
    Report(EventId),
    Made,
}

/// Each point with its events: their data, how each id is held, and whether it sits at the turn
/// of the prompt and at the worker.
#[test]
fn every_payload_shape_maps_to_its_events() {
    let tree = by_hand();
    let start_id = keyed(KindName::of::<session::Started>(), SESSION);
    let end_id = keyed(KindName::of::<tool::Finished>(), CALL);
    let bash = external("Bash");
    let read = external("Read");
    let call = Some(external(CALL));
    let finished = |tool: &ExternalId, outcome| {
        Data::ToolFinished(tool::Finished {
            harness_id: call.clone(),
            tool: tool.clone(),
            outcome,
        })
    };
    let decided = |tool: &ExternalId, verdict| {
        Data::PermissionDecided(permission::Decided {
            harness_id: call.clone(),
            tool: tool.clone(),
            verdict,
        })
    };
    let took = |ms| {
        Data::ToolReported(tool::Reported {
            about: end_id,
            on: tool::ReportOn::Finished {
                result_size: None,
                duration: Some(Duration::from_millis(ms).unwrap()),
            },
        })
    };
    let turn_ended = |cause| Data::TurnEnded(turn::Ended::of(cause));
    let cases: Vec<(Value, Vec<(Data, Id)>)> = vec![
        (
            session_start(),
            vec![
                (
                    Data::SessionStarted(session::Started {
                        harness: harness(),
                        workspace: WorkspaceId::derived(node(), FOLDER),
                        harness_id: Some(external(SESSION)),
                    }),
                    Id::Keyed(SESSION),
                ),
                (
                    Data::SessionReported(session::Reported {
                        about: start_id,
                        on: session::ReportOn::Started {
                            model: Some(DialSetting::from_reported("a-model").unwrap()),
                            effort: None,
                            account: None,
                            derived_from: Some(Vec::new()),
                        },
                    }),
                    Id::Report(start_id),
                ),
            ],
        ),
        (
            prompt_submit("Find the two places to change."),
            vec![(
                Data::TurnStarted(turn::Started {
                    harness_id: Some(external(PROMPT)),
                }),
                Id::Keyed(PROMPT),
            )],
        ),
        (
            prompt_expansion(),
            vec![(
                Data::SkillLoaded(skill::Loaded {
                    harness_id: None,
                    skill: external("shop-tools:review"),
                }),
                Id::Made,
            )],
        ),
        (
            pre_tool_use("Bash"),
            vec![(
                Data::ToolCalled(tool::Called {
                    harness_id: call.clone(),
                    tool: bash.clone(),
                    class: Some(tool::ToolClass::Execute),
                }),
                Id::Keyed(CALL),
            )],
        ),
        (
            permission_request("Bash"),
            vec![(
                Data::PermissionRequested(permission::Requested {
                    harness_id: None,
                    tool: bash.clone(),
                    class: Some(tool::ToolClass::Execute),
                }),
                Id::Made,
            )],
        ),
        (
            post_tool_use("Bash"),
            vec![
                (finished(&bash, tool::ToolOutcome::Ok), Id::Keyed(CALL)),
                (took(737), Id::Report(end_id)),
                (
                    decided(&bash, permission::PermissionVerdict::Allow),
                    Id::Keyed(CALL),
                ),
            ],
        ),
        (
            post_tool_use_failure("Read", false),
            vec![
                (finished(&read, tool::ToolOutcome::Failed), Id::Keyed(CALL)),
                (took(4), Id::Report(end_id)),
                (
                    decided(&read, permission::PermissionVerdict::Allow),
                    Id::Keyed(CALL),
                ),
            ],
        ),
        (
            post_tool_use_failure("Read", true),
            vec![
                (
                    finished(&read, tool::ToolOutcome::Interrupted),
                    Id::Keyed(CALL),
                ),
                (took(4), Id::Report(end_id)),
                (
                    decided(&read, permission::PermissionVerdict::Allow),
                    Id::Keyed(CALL),
                ),
            ],
        ),
        (
            permission_denied("Bash"),
            vec![
                (
                    decided(&bash, permission::PermissionVerdict::Deny),
                    Id::Keyed(CALL),
                ),
                (finished(&bash, tool::ToolOutcome::Refused), Id::Keyed(CALL)),
            ],
        ),
        (
            subagent_start(),
            vec![(
                Data::AgentStarted(agent::Started {
                    parent: Some(tree.agent),
                    step: None,
                    template: None,
                    name: "explore".parse().unwrap(),
                    role: ReportedName::from_reported("Explore")
                        .map(|name| AgentRole::Reported { name }),
                    hosting: Hosting::InSession,
                    brief: None,
                    worker: Some(the_worker()),
                }),
                Id::Keyed(WORKER),
            )],
        ),
        (
            subagent_stop(),
            vec![(
                Data::AgentFinished(agent::Finished::of(AgentOutcome::Done, Some(the_worker()))),
                Id::Keyed(WORKER),
            )],
        ),
        (
            stop(),
            vec![(
                turn::Ended::of(TurnEndCause::Finished {})
                    .with(turn::GoesOn::counted([], Count::ZERO))
                    .into(),
                Id::Made,
            )],
        ),
        (
            without(stop(), &["session_crons"]),
            vec![(turn_ended(TurnEndCause::Finished {}), Id::Made)],
        ),
        (
            stop_failure(),
            vec![
                (turn_ended(TurnEndCause::Finished {}), Id::Made),
                (
                    Data::ModelRequestFailed(model_request::Failed {
                        harness_id: None,
                        error: external("rate_limit"),
                    }),
                    Id::Made,
                ),
            ],
        ),
        (
            interrupt("user"),
            vec![(turn_ended(TurnEndCause::Interrupted {}), Id::Made)],
        ),
        (
            post_compact(),
            vec![(
                Data::SessionCompacted(session::Compacted {
                    context_before: None,
                    context_after: None,
                }),
                Id::Made,
            )],
        ),
        (
            session_end(),
            vec![(
                Data::SessionEnded(session::Ended {
                    cause: EndCause::Closed {},
                    harness_id: Some(external(PROMPT)),
                }),
                Id::Keyed(PROMPT),
            )],
        ),
    ];
    let mut points = BTreeSet::new();
    for (input, expected) in cases {
        let point = input["hook_event_name"].as_str().unwrap().to_owned();
        let observed = observed(&input, &Nothing);
        assert!(
            observed.skipped.is_empty(),
            "{point}: {:?}",
            observed.skipped
        );
        assert_eq!(observed.warnings, [Warning::NoVersion], "{point}");
        let data: Vec<&Data> = observed.events.iter().map(|event| &event.data).collect();
        let wanted: Vec<&Data> = expected.iter().map(|(data, _)| data).collect();
        assert_eq!(data, wanted, "{point}");
        for (event, (_, id)) in observed.events.iter().zip(&expected) {
            let kind = kind_of(event);
            match id {
                Id::Keyed(harness_id) => assert_eq!(event.id, keyed(kind, harness_id), "{point}"),
                Id::Report(about) => assert_eq!(event.id, report_on(*about, kind), "{point}"),
                Id::Made => assert!(!event.id.is_derived(), "{point}: a made id"),
            }
            let (agent, session, turn) = match event.data.name() {
                "agent.started" | "agent.finished" => (Some(the_worker_agent()), None, None),
                "session.started" | "session.reported" | "session.ended" | "session.compacted" => {
                    (Some(tree.agent), Some(tree.session), None)
                }
                _ => (Some(tree.agent), Some(tree.session), Some(the_turn())),
            };
            assert_eq!(
                (event.run, event.agent, event.session, event.turn),
                (Some(tree.run), agent, session, turn),
                "{point}: {}",
                event.data.name()
            );
            assert_eq!(
                (&event.source, event.at, event.node, event.actor.as_ref()),
                (&Source::Hook, start(), node(), None),
                "{point}"
            );
        }
        points.insert(point);
    }
    let read: BTreeSet<String> = super::point::HookPoint::READ
        .iter()
        .map(|point| point.name().to_owned())
        .collect();
    assert_eq!(points, read, "a case for each point that is read");
}

#[test]
fn a_second_session_start_gives_the_same_start() {
    let first = observed(&session_start(), &Nothing);
    let later = Timestamp::from_unix_millis(START_MS + 3_600_000)
        .unwrap_or_else(|error| panic!("an hour later is a time: {error:?}"));
    let second = observed_at(
        &bytes(&session_resume()),
        &Nothing,
        later,
        &SeededEntropy::new(8),
    );
    assert_eq!(
        kinds(&second),
        ["session.started", "session.reported", "session.resumed"]
    );
    assert_eq!(first.events[0].id, second.events[0].id);
    assert_eq!(
        first.events[1].id, second.events[1].id,
        "one report on one start"
    );
    assert_ne!(first.events[0].at, second.events[0].at, "two times");
}

#[test]
fn a_compact_start_after_a_cd_gives_nothing_where_hive_holds_the_start() {
    let compacted = with(
        session_start(),
        &[
            ("source", json!("compact")),
            ("cwd", json!(format!("{FOLDER}/app"))),
            ("prompt_id", json!(PROMPT)),
        ],
    );
    let again = observed(&compacted, &Held);
    assert!(
        again.events.is_empty() && again.skipped.is_empty(),
        "a session starts once, in the folder of its first start: {:?}, {:?}",
        again.events,
        again.skipped
    );
    let other = with(
        compacted,
        &[("session_id", json!("9d3e5f71-0a2b-4c6d-8e1f-2a3b4c5d6e7f"))],
    );
    assert_eq!(
        kinds(&observed(&other, &Held)),
        ["session.started", "session.reported"],
        "the first start of another session is written, whatever its source"
    );
}

/// A start whose origin the input does not say, a fork or a resume of a session whose start Hive
/// did not take, reports no lineage; a fresh start reports the empty one. A resume is written
/// after them.
#[test]
fn a_start_reports_its_lineage_as_far_as_the_hook_sees_it() {
    let lineage = |source: Value| {
        let resume = source == json!("resume");
        let observed = observed(&with(session_start(), &[("source", source)]), &Nothing);
        assert_eq!(
            kinds(&observed)[..2],
            ["session.started", "session.reported"]
        );
        assert_eq!(kinds(&observed).len(), if resume { 3 } else { 2 });
        let Data::SessionReported(session::Reported {
            on: session::ReportOn::Started { derived_from, .. },
            ..
        }) = &observed.events[1].data
        else {
            panic!("{:?}", observed.events[1]);
        };
        derived_from.clone()
    };
    assert_eq!(lineage(json!("startup")), Some(Vec::new()));
    assert_eq!(lineage(json!("clear")), Some(Vec::new()));
    for source in [
        json!("fork"),
        json!("resume"),
        json!("compact"),
        json!("teleport"),
        Value::Null,
        json!(7),
    ] {
        assert_eq!(lineage(source.clone()), None, "{source}");
    }
    let unnamed = observed(&without(session_start(), &["model"]), &Nothing);
    let Data::SessionReported(session::Reported {
        on: session::ReportOn::Started { model, .. },
        ..
    }) = &unnamed.events[1].data
    else {
        panic!("{:?}", unnamed.events);
    };
    assert_eq!(*model, None, "a start that names no model reports none");
}

#[test]
fn a_resume_is_resumed_and_starts_nothing() {
    let resumed = observed(&session_resume(), &Held);
    let event = one(&resumed);
    let tree = by_hand();
    assert_eq!(
        event.data,
        Data::SessionResumed(session::Resumed {
            rotation: None,
            placement: None,
        })
    );
    assert!(!event.id.is_derived(), "a made id, the hook as its writer");
    assert_eq!(
        (
            event.run,
            event.agent,
            event.session,
            event.turn,
            event.actor.as_ref()
        ),
        (
            Some(tree.run),
            Some(tree.agent),
            Some(tree.session),
            None,
            None
        )
    );
    let again = observed_at(
        &bytes(&session_resume()),
        &Held,
        start(),
        &SeededEntropy::new(8),
    );
    assert_ne!(one(&again).id, event.id, "two resumes are two events");
    // Where Hive did not take the start, the resume comes after a start whose origin is not said.
    assert_eq!(
        kinds(&observed(&session_resume(), &Nothing)),
        ["session.started", "session.reported", "session.resumed"]
    );
}

/// A start of a session that ended is its resume, whatever its source, where it comes at the time of the
/// end or after it. One from before the end, as the spool brings it late, gives nothing, nor does one of a
/// session that has not ended: a resume alone is written always. A compaction resumes nothing at any time,
/// since the harness that runs the session goes on in it.
#[test]
fn a_start_of_a_session_that_ended_is_its_resume() {
    let sources = [
        json!("startup"),
        json!("clear"),
        json!("fork"),
        json!("compact"),
        json!("teleport"),
        Value::Null,
        json!(7),
        json!("resume"),
    ];
    let at = |ms: i64| Timestamp::from_unix_millis(START_MS + ms).unwrap();
    for source in sources {
        let input = with(session_start(), &[("source", source.clone())]);
        for (ended, resumes) in [
            (Some(at(-1)), true),
            (Some(at(0)), true),
            (Some(at(1)), false),
            (None, false),
        ] {
            let resumes = (resumes && source != json!("compact")) || source == json!("resume");
            let known = Over {
                at: ended,
                started: true,
            };
            let observed = observed(&input, &known);
            assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
            let case = format!("{source}, ended at {ended:?}");
            if !resumes {
                assert!(observed.events.is_empty(), "{case}: {:?}", observed.events);
                continue;
            }
            let event = one(&observed);
            assert!(
                matches!(
                    &event.data,
                    Data::SessionResumed(session::Resumed {
                        rotation: None,
                        placement: None,
                    })
                ),
                "{case}: {event:?}"
            );
            assert_eq!((event.at, event.session), (at(0), Some(by_hand().session)));
        }
    }
    let another = with(
        session_start(),
        &[("session_id", json!("9d3e5f71-0a2b-4c6d-8e1f-2a3b4c5d6e7f"))],
    );
    let known = |started| Over {
        at: Some(at(-1)),
        started,
    };
    assert_eq!(
        kinds(&observed(&another, &known(true))),
        ["session.started", "session.reported"],
        "a session that did not end"
    );
    assert_eq!(
        kinds(&observed(&session_start(), &known(false))),
        ["session.started", "session.reported", "session.resumed"],
        "an end whose start Hive does not hold"
    );
}

/// A session that ends and starts anew under its id goes on once: the start that comes again with its
/// stamp writes nothing new, and so do the first start and a compaction of before the end that the spool
/// brings after it, and a compaction after the end.
#[test]
fn a_session_that_starts_anew_goes_on_once() {
    let unprompted = bytes(&without(session_end(), &["prompt_id"]));
    let compacted = bytes(&with(session_start(), &[("source", json!("compact"))]));
    let begins = bytes(&session_start());
    let at = |ms: i64| Timestamp::from_unix_millis(START_MS + ms).unwrap();
    let taken = Taken::default();
    for (input, ms, seed, gives) in [
        (&begins, 0, 1, &["session.started", "session.reported"][..]),
        (&unprompted, 4_000, 2, &["session.ended"]),
        (&begins, 0, 1, &[]),
        (&compacted, 2_000, 3, &[]),
        (&compacted, 30_000, 7, &[]),
        (&begins, 60_000, 4, &["session.resumed"]),
        (&begins, 60_000, 4, &[]),
        (&unprompted, 64_000, 5, &["session.ended"]),
        (&begins, 60_000, 4, &[]),
        (&begins, 70_000, 6, &["session.resumed"]),
    ] {
        let observed = observed_at(input, &taken, at(ms), &SeededEntropy::new(seed));
        assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
        assert_eq!(kinds(&observed), gives, "at {ms} ms, seed {seed}");
        taken.take(&observed.events);
    }
}

/// A resume of a session whose start Hive did not hold writes the start, its report and the
/// resume, the resume under the first draw of its input. The same input taken again under the
/// same stamp, as a hook that the shim spooled while a slow daemon took it as well, writes the
/// resume of its first time and nothing new.
#[test]
fn a_resume_taken_twice_writes_nothing_new() {
    let taken = Taken::default();
    let input = bytes(&session_resume());
    let first = observed_at(&input, &taken, start(), &SeededEntropy::new(7));
    assert!(first.skipped.is_empty(), "{:?}", first.skipped);
    assert_eq!(
        kinds(&first),
        ["session.started", "session.reported", "session.resumed"]
    );
    let drawn = draw(&SimulatedClock::new(start()), &SeededEntropy::new(7))
        .unwrap_or_else(|error| panic!("a draw: {error:?}"));
    assert_eq!(
        first.events[2].id,
        drawn.id(EventId::new),
        "the resume has the first draw of its input"
    );
    taken.take(&first.events);
    let again = observed_at(&input, &taken, start(), &SeededEntropy::new(7));
    assert_eq!(kinds(&again), ["session.resumed"]);
    assert_eq!(again.events[0], first.events[2], "nothing new");
}

#[test]
fn subagent_start_gives_a_worker_hosted_in_the_session() {
    let observed = observed(&subagent_start(), &Nothing);
    let event = one(&observed);
    let tree = by_hand();
    assert_eq!(
        (event.run, event.agent, event.session),
        (Some(tree.run), Some(the_worker_agent()), None)
    );
    let Data::AgentStarted(started) = &event.data else {
        panic!("SubagentStart gave {:?}", event.data);
    };
    let explore: AgentName = "explore".parse().unwrap();
    assert_eq!(started.parent, Some(tree.agent));
    assert_eq!(started.name, explore);
    assert_eq!(
        started.role,
        ReportedName::from_reported("Explore").map(|name| AgentRole::Reported { name }),
        "the role keeps the type as the harness spelled it"
    );
    assert_eq!(started.hosting, Hosting::InSession);
    assert_eq!(started.worker, Some(the_worker()));
    assert_eq!(event.id, keyed(KindName::of::<agent::Started>(), WORKER));
}

#[test]
fn subagent_stop_finishes_that_worker() {
    let started = observed(&subagent_start(), &Nothing);
    let finished = observed(&subagent_stop(), &Nothing);
    let (started, finished) = (one(&started), one(&finished));
    assert_eq!(
        (finished.run, finished.agent, finished.session),
        (Some(by_hand().run), started.agent, None),
        "the end is of the worker that the start started"
    );
    assert_eq!(
        finished.id,
        keyed(KindName::of::<agent::Finished>(), WORKER)
    );
}

#[test]
fn a_subagent_stop_of_an_empty_type_gives_nothing() {
    // An agent of the harness's own, or a skill that ran forked: a stop of an empty type, with no
    // start before it.
    let stop = with(subagent_stop(), &[("agent_type", json!(""))]);
    let observed = observed(&stop, &Nothing);
    assert!(observed.events.is_empty(), "{:?}", observed.events);
    assert_eq!(observed.skipped, [OWN_AGENT]);
    assert_eq!(observed.seen.len(), 1, "the session was seen all the same");
    // A stop that names no type is read as B07 read every stop: the end of its worker.
    let finished = observed_finished(&subagent_stop());
    for stop in [
        without(subagent_stop(), &["agent_type", "last_assistant_message"]),
        with(subagent_stop(), &[("agent_type", Value::Null)]),
    ] {
        assert_eq!(observed_finished(&stop), finished, "{stop}");
    }
}

/// The one event of a stop of a sub-agent, which finishes its worker.
fn observed_finished(stop: &Value) -> Event {
    let observed = observed(stop, &Nothing);
    assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
    let event = one(&observed).clone();
    assert!(
        matches!(event.data, Data::AgentFinished(_)),
        "{:?}",
        event.data
    );
    event
}

#[test]
fn a_start_of_a_type_that_is_no_name_of_an_agent_names_its_worker_worker() {
    for kind in [json!(""), json!("  "), json!("Code Reviewer"), Value::Null] {
        let input = with(subagent_start(), &[("agent_type", kind.clone())]);
        let observed = observed(&input, &Nothing);
        let Data::AgentStarted(started) = &one(&observed).data else {
            panic!("the start of a type {kind} starts no worker");
        };
        assert_eq!(started.name.as_str(), "worker", "{kind}");
        let reported = kind.as_str().and_then(ReportedName::from_reported);
        assert_eq!(
            started.role,
            reported.map(|name| AgentRole::Reported { name }),
            "{kind}"
        );
    }
}

#[test]
fn a_worker_calls_its_tools_as_itself_in_the_turn_of_its_prompt() {
    let tree = by_hand();
    let inside = |input: Value| {
        with(
            input,
            &[
                ("agent_id", json!(WORKER)),
                ("agent_type", json!("Explore")),
            ],
        )
    };
    for input in [
        inside(pre_tool_use("Glob")),
        inside(post_tool_use("Glob")),
        inside(permission_request("Glob")),
    ] {
        let observed = observed(&input, &Nothing);
        assert!(!observed.events.is_empty(), "{input}");
        for event in &observed.events {
            assert_eq!(
                (event.run, event.agent, event.session, event.turn),
                (
                    Some(tree.run),
                    Some(the_worker_agent()),
                    Some(tree.session),
                    Some(the_turn())
                ),
                "{}",
                event.data.name()
            );
        }
    }
    let nobody = observed(
        &with(pre_tool_use("Glob"), &[("agent_id", json!(""))]),
        &Nothing,
    );
    assert!(nobody.events.is_empty());
    assert_eq!(
        nobody.skipped,
        [Skipped::BadId {
            what: "the harness's id of a sub-agent"
        }]
    );
}

#[test]
fn an_allowed_call_is_decided_under_its_own_id() {
    let decision = |observed: &Observed| -> Event {
        observed
            .events
            .iter()
            .find(|event| event.data.name() == "permission.decided")
            .cloned()
            .unwrap_or_else(|| panic!("no decision: {:?}", observed.events))
    };
    let ran = decision(&observed(&post_tool_use("Bash"), &Nothing));
    let failed = decision(&observed(&post_tool_use_failure("Bash", false), &Nothing));
    let id = keyed(KindName::of::<permission::Decided>(), CALL);
    assert_eq!((ran.id, failed.id), (id, id), "one decision of one call");
    assert_eq!(
        ran.data,
        Data::PermissionDecided(permission::Decided {
            harness_id: Some(external(CALL)),
            tool: external("Bash"),
            verdict: permission::PermissionVerdict::Allow,
        })
    );
    // Another call is decided under its own id, whatever its tool.
    let other = decision(&observed(
        &with(post_tool_use("Bash"), &[("tool_use_id", json!("toolu_02"))]),
        &Nothing,
    ));
    assert_eq!(
        other.id,
        keyed(KindName::of::<permission::Decided>(), "toolu_02")
    );
    // The request names no call, and the decision does not lean on it.
    let asked = observed(&permission_request("Bash"), &Nothing);
    assert_ne!(one(&asked).id, id);
    assert_eq!(
        decision(&observed(&post_tool_use("Bash"), &Held)).data,
        ran.data,
        "a decision asks nothing of what Hive holds"
    );
}

/// A refusal in auto mode decides `deny` and ends its call as `refused`, both keyed by the call.
/// It rests on the reference: no recording holds `PermissionDenied`, which runs in auto mode alone.
#[test]
fn a_refusal_in_auto_mode_is_decided_and_its_call_refused() {
    let observed = observed(&permission_denied("Bash"), &Nothing);
    assert_eq!(kinds(&observed), ["permission.decided", "tool.finished"]);
    assert_eq!(
        observed.events[0].id,
        keyed(KindName::of::<permission::Decided>(), CALL)
    );
    assert_eq!(
        observed.events[1].id,
        keyed(KindName::of::<tool::Finished>(), CALL),
        "the end of the call that never ran, under the id that its PostToolUse would give"
    );
    let unnamed = super::observe(
        &declaration(),
        &bytes(&without(permission_denied("Bash"), &["tool_use_id"])),
        &Cx::new(
            node(),
            &SimulatedClock::new(start()),
            &SeededEntropy::new(7),
            &Nothing,
        ),
    );
    assert!(unnamed.events.is_empty());
    assert_eq!(unnamed.skipped, [NO_CALL]);
}

/// A turn that ended on an error of the service ends as `finished`, and the failure names the
/// error. It rests on the reference: no recording holds `StopFailure`.
#[test]
fn a_turn_that_failed_ends_and_names_its_error() {
    let failed = observed(&stop_failure(), &Nothing);
    assert_eq!(kinds(&failed), ["turn.ended", "model_request.failed"]);
    assert!(failed.events.iter().all(|event| !event.id.is_derived()));
    assert_ne!(failed.events[0].id, failed.events[1].id);
    for unnamed in [
        without(stop_failure(), &["error"]),
        with(stop_failure(), &[("error", json!({"type": "rate_limit"}))]),
    ] {
        let observed = observed(&unnamed, &Nothing);
        assert_eq!(kinds(&observed), ["turn.ended"], "no error, no failure");
        assert!(observed.skipped.is_empty());
    }
    let long = observed(
        &with(
            stop_failure(),
            &[("error", json!("e".repeat(ExternalId::MAX_LEN + 1)))],
        ),
        &Nothing,
    );
    assert_eq!(kinds(&long), ["turn.ended"]);
    assert_eq!(
        long.skipped,
        [Skipped::BadId {
            what: "the name of an error"
        }]
    );
}

/// A call that asked where nobody can answer, as in a headless run, is refused by the harness, and
/// no point after `PreToolUse` but the batch says so: `Stop` closes it with `deny` and `refused`,
/// each keyed by the call, at the time and in the turn of the stop, and so does a call that a rule
/// or a hook refused, which asked nothing. `StopFailure` closes as `Stop` does. It rests on the
/// runs `h4-refused` and `h5-refused-none` of release 2.1.346, and on the interactive run of
/// release 2.1.347, in which a call run in the background has its `PostToolUse` at its launch and
/// so never stands at a stop.
#[test]
fn a_refusal_where_nobody_can_be_asked_is_decided_at_stop() {
    let open = Open(Standing::new(
        vec![own_call(CALL, "Write"), own_call("toolu_02", "Bash")],
        vec![own_request("Write")],
    ));
    let stopped = observed(&stop(), &open);
    assert!(stopped.skipped.is_empty(), "{:?}", stopped.skipped);
    assert_eq!(
        kinds(&stopped),
        [
            "turn.ended",
            "permission.decided",
            "tool.finished",
            "permission.decided",
            "tool.finished"
        ]
    );
    assert_eq!(
        closings(&stopped),
        [
            closing("permission.decided", CALL, "Deny"),
            closing("tool.finished", CALL, "Refused"),
            closing("permission.decided", "toolu_02", "Deny"),
            closing("tool.finished", "toolu_02", "Refused"),
        ]
    );
    let tree = by_hand();
    for event in &stopped.events[1..] {
        let kind = kind_of(event);
        let call = match &event.data {
            Data::ToolFinished(finished) => finished.harness_id.clone(),
            Data::PermissionDecided(decided) => decided.harness_id.clone(),
            other => panic!("no closing: {other:?}"),
        };
        let call = call.unwrap_or_else(|| panic!("a closing names its call"));
        assert_eq!(event.id, keyed(kind, call.as_str()), "keyed by the call");
        assert_eq!(
            (
                event.run,
                event.agent,
                event.session,
                event.turn,
                &event.source,
                event.at,
                event.actor.as_ref()
            ),
            (
                Some(tree.run),
                Some(tree.agent),
                Some(tree.session),
                Some(the_turn()),
                &Source::Hook,
                start(),
                None
            )
        );
    }
    let failed = observed(&stop_failure(), &open);
    assert_eq!(
        kinds(&failed)[..2],
        ["turn.ended", "model_request.failed"],
        "the end and the failure first"
    );
    assert_eq!(
        closings(&failed),
        closings(&stopped),
        "StopFailure closes as Stop"
    );
    assert_eq!(
        kinds(&observed(&stop(), &Nothing)),
        ["turn.ended"],
        "nothing stands, nothing closes"
    );
}

/// The person refused the question of a call: `Interrupt` with the reason `permission_denied`,
/// and no point of the call after its request. The call of the request that stands is refused,
/// and a call of another tool that ran beside it is interrupted. It rests on the interactive run
/// `i1-sitting` of release 2.1.346, where a write was refused so.
#[test]
fn a_refusal_by_the_person_closes_its_call_as_refused() {
    let open = Open(Standing::new(
        vec![own_call("toolu_01", "Read"), own_call(CALL, "Write")],
        vec![own_request("Write")],
    ));
    let refused = observed(&interrupt_for("permission_denied"), &open);
    assert!(refused.skipped.is_empty(), "{:?}", refused.skipped);
    assert_eq!(kinds(&refused)[0], "turn.ended");
    assert_eq!(
        closings(&refused),
        [
            closing("tool.finished", "toolu_01", "Interrupted"),
            closing("permission.decided", CALL, "Deny"),
            closing("tool.finished", CALL, "Refused"),
        ]
    );
    // A refusal where no request of the turn stands is of the latest call of the session's own
    // agent: Hive holds the call of the question and not its request.
    let unasked = Open(Standing::new(
        vec![own_call("toolu_01", "Read"), own_call(CALL, "Write")],
        Vec::new(),
    ));
    assert_eq!(
        closings(&observed(&interrupt_for("permission_denied"), &unasked)),
        [
            closing("tool.finished", "toolu_01", "Interrupted"),
            closing("permission.decided", CALL, "Deny"),
            closing("tool.finished", CALL, "Refused"),
        ]
    );
}

/// Two calls of one tool in one batch, of which the second asked: the first ends while the
/// question of the second stands, and its `allow` is a decision of the same agent and tool after
/// the request, so the request no longer stands. The person refuses the question: no request
/// stands, and the latest call that stands, the one that asked, is refused.
#[test]
fn a_refusal_after_a_call_of_the_same_tool_ended_refuses_the_call_that_stands() {
    let taken = Taken::default();
    for input in [
        session_start(),
        with(pre_tool_use("Read"), &[("tool_use_id", json!("toolu_01"))]),
        pre_tool_use("Read"),
        permission_request("Read"),
        with(post_tool_use("Read"), &[("tool_use_id", json!("toolu_01"))]),
    ] {
        taken.take(&observed(&input, &taken).events);
    }
    assert!(taken.standing(by_hand().session).requests.is_empty());
    assert_eq!(
        closings(&observed(&interrupt_for("permission_denied"), &taken)),
        [
            closing("permission.decided", CALL, "Deny"),
            closing("tool.finished", CALL, "Refused"),
        ]
    );
}

/// The person let a command run and interrupted it as it ran, as in the interactive run
/// `i1-sitting` of release 2.1.346: `PreToolUse`, `PermissionRequest`, then `Interrupt` with the
/// reason `stop`, and no point of the call after it. The request stands in Hive, since no point
/// says that it was answered yes, but the call ran: it closes as `interrupted`, and no decision is
/// written. So does every other reason, and an interrupt that names none. Whether a question that
/// the person dismissed rather than refused gives such a reason rests on a recording that is still
/// to come.
#[test]
fn an_interrupt_of_a_call_that_was_let_run_closes_it_as_interrupted() {
    let open = Open(Standing::new(
        vec![own_call(CALL, "Bash")],
        vec![own_request("Bash")],
    ));
    for input in [
        interrupt_for("stop"),
        interrupt_for("rewind"),
        interrupt_for("other"),
        without(interrupt("user"), &["reason"]),
        interrupt("system"),
    ] {
        let interrupted = observed(&input, &open);
        assert!(interrupted.skipped.is_empty(), "{input}");
        assert_eq!(
            kinds(&interrupted),
            ["turn.ended", "tool.finished"],
            "{input}"
        );
        assert_eq!(
            closings(&interrupted),
            [closing("tool.finished", CALL, "Interrupted")],
            "{input}"
        );
    }
}

/// An interrupt of a call that runs and asked nothing, beside a worker in the background whose
/// call is open (case K3 of the fake harness, #283): the call of the session's own agent closes as
/// `interrupted`, and the worker's call stays open for its own `PostToolUse`. A call of an
/// earlier turn is no call of this turn, and a point that ends a turn inside a worker closes
/// nothing. `Stop` takes the same calls alone.
#[test]
fn an_interrupt_closes_only_the_calls_of_the_sessions_own_agent() {
    let earlier = TurnId::derived(
        by_hand().session,
        &external("1d9e5c3b-7a2f-4e60-9b81-3f4a5c6d7e8f"),
    );
    let open = Open(Standing::new(
        vec![
            OpenCall::new(
                Some(external("toolu_00")),
                external("Bash"),
                by_hand().agent,
                earlier,
            ),
            own_call(CALL, "Bash"),
            OpenCall::new(
                Some(external("toolu_0w")),
                external("Read"),
                the_worker_agent(),
                the_turn(),
            ),
        ],
        vec![OpenRequest::new(
            external("Read"),
            the_worker_agent(),
            the_turn(),
        )],
    ));
    let only_own = [closing("tool.finished", CALL, "Interrupted")];
    assert_eq!(closings(&observed(&interrupt_for("stop"), &open)), only_own);
    assert_eq!(
        closings(&observed(&interrupt_for("permission_denied"), &open)),
        only_own,
        "a request of a worker refuses no call of the session's own agent"
    );
    assert_eq!(
        closings(&observed(&stop(), &open)),
        [
            closing("permission.decided", CALL, "Deny"),
            closing("tool.finished", CALL, "Refused"),
        ]
    );
    let inside = with(
        stop(),
        &[
            ("agent_id", json!(WORKER)),
            ("agent_type", json!("Explore")),
        ],
    );
    assert_eq!(kinds(&observed(&inside, &open)), ["turn.ended"]);
}

/// Two calls of one tool in one batch, of which the second asked and the person refused it: the
/// request takes the latest open call of its tool, which is refused, and the call that ran
/// without a question is interrupted. Which call of a batch a refusal is of rests on a recording
/// still to come of a refusal in a batch. In the recording of release 2.1.347 the harness ran the
/// first call of a batch to its end before the second, which asked and was let run, began.
#[test]
fn a_refusal_in_a_batch_refuses_the_call_that_asked() {
    let open = Open(Standing::new(
        vec![own_call("toolu_01", "Bash"), own_call(CALL, "Bash")],
        vec![own_request("Bash")],
    ));
    assert_eq!(
        closings(&observed(&interrupt_for("permission_denied"), &open)),
        [
            closing("tool.finished", "toolu_01", "Interrupted"),
            closing("permission.decided", CALL, "Deny"),
            closing("tool.finished", CALL, "Refused"),
        ]
    );
    let both = Open(Standing::new(
        vec![own_call("toolu_01", "Bash"), own_call(CALL, "Bash")],
        vec![own_request("Bash"), own_request("Bash")],
    ));
    assert_eq!(
        closings(&observed(&interrupt_for("permission_denied"), &both)),
        [
            closing("permission.decided", "toolu_01", "Deny"),
            closing("tool.finished", "toolu_01", "Refused"),
            closing("permission.decided", CALL, "Deny"),
            closing("tool.finished", CALL, "Refused"),
        ],
        "each request takes a call of its own"
    );
}

/// Hive holds these calls and requests open in the session of the tests, and these ends of the
/// turn of the tests.
struct Ends {
    open: Standing,
    ends: Vec<EndedTurn>,
}

impl Known for Ends {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        true
    }

    fn standing(&self, session: SessionId) -> Standing {
        if session == by_hand().session {
            self.open.clone()
        } else {
            Standing::default()
        }
    }

    fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
        if (session, turn) == (by_hand().session, the_turn()) {
            self.ends.clone()
        } else {
            Vec::new()
        }
    }
}

/// A time some milliseconds from the start of the tests.
fn at_ms(ms: i64) -> Timestamp {
    Timestamp::from_unix_millis(START_MS + ms).unwrap_or_else(|error| panic!("{error:?}"))
}

/// An end of the turn of the tests by this agent, at that time from the start, of this cause.
fn ended_by(agent: AgentId, ms: i64, cause: TurnEndCause) -> EndedTurn {
    EndedTurn::new(
        agent,
        TurnEnd {
            at: at_ms(ms),
            cause,
        },
    )
}

/// An end of the turn of the tests by the session's own agent.
fn ended(ms: i64, cause: TurnEndCause) -> EndedTurn {
    ended_by(by_hand().agent, ms, cause)
}

/// A `PreToolUse` of the session's own agent that Hive takes after the end of its turn, though the
/// point came before it, closes its call at once as that end closed the calls that stood at it,
/// under the ids and at the time of that end: so the events are those of the call taken before
/// the end, whatever the order. A `Stop` refuses it; an `Interrupt` interrupts it, since the log
/// holds no reason of an interrupt; an end of the session under the turn closes nothing. An end
/// before the time of the input, as the first of two ends of a turn whose agent a hook of the
/// person kept going, closes nothing of it, and nor does an end of a worker's, or any end of a
/// call of a worker.
#[test]
fn a_call_taken_after_the_end_of_its_turn_closes_as_that_end_closed_it() {
    let called = |ends: Vec<EndedTurn>, input: &Value| {
        let known = Ends {
            open: Standing::default(),
            ends,
        };
        observed(input, &known)
    };
    let finished = TurnEndCause::Finished {};
    let interrupted = TurnEndCause::Interrupted {};
    // After a Stop: the events of the call taken before the Stop.
    let late = called(vec![ended(1_000, finished)], &pre_tool_use("Bash"));
    assert!(late.skipped.is_empty(), "{:?}", late.skipped);
    let in_order = observed_at(
        &bytes(&stop()),
        &Open(Standing::new(vec![own_call(CALL, "Bash")], Vec::new())),
        at_ms(1_000),
        &SeededEntropy::new(7),
    );
    assert_eq!(kinds(&late)[0], "tool.called");
    assert_eq!(
        late.events[1..],
        in_order.events[1..],
        "the closing of the call is that of the Stop, at its time"
    );
    assert!(
        late.events[1..]
            .iter()
            .all(|event| event.at == at_ms(1_000))
    );
    assert_eq!(
        closings(&late),
        [
            closing("permission.decided", CALL, "Deny"),
            closing("tool.finished", CALL, "Refused"),
        ]
    );
    // After an Interrupt, and at the time of the end itself.
    for ms in [1_000, 0] {
        let late = called(vec![ended(ms, interrupted)], &pre_tool_use("Bash"));
        assert_eq!(
            closings(&late),
            [closing("tool.finished", CALL, "Interrupted")]
        );
        assert_eq!(late.events[1].at, at_ms(ms));
    }
    // The first end at or after the input closes it.
    let two = called(
        vec![ended(-1_000, finished), ended(2_000, interrupted)],
        &pre_tool_use("Bash"),
    );
    assert_eq!(
        closings(&two),
        [closing("tool.finished", CALL, "Interrupted")]
    );
    assert_eq!(two.events[1].at, at_ms(2_000));
    let inside = with(
        pre_tool_use("Glob"),
        &[
            ("agent_id", json!(WORKER)),
            ("agent_type", json!("Explore")),
        ],
    );
    for (ends, input, why) in [
        (
            vec![ended(-1_000, finished)],
            pre_tool_use("Bash"),
            "an end before the input",
        ),
        (
            vec![ended(1_000, TurnEndCause::SessionEnded {})],
            pre_tool_use("Bash"),
            "an end of the session",
        ),
        (
            vec![ended_by(the_worker_agent(), 1_000, finished)],
            pre_tool_use("Bash"),
            "an end of a worker's",
        ),
        (vec![ended(1_000, finished)], inside, "a call of a worker"),
        (Vec::new(), pre_tool_use("Bash"), "no end"),
    ] {
        assert_eq!(kinds(&called(ends, &input)), ["tool.called"], "{why}");
    }
}

/// A point that closes, sent again later with another stamp, closes under the ids of its first
/// time: each closing is keyed by its call. The end of the turn has the id of its own stamp. A
/// call that names no id of the harness has no key for an end, and stays open.
#[test]
fn a_closing_sent_again_closes_under_the_same_ids() {
    let open = Open(Standing::new(
        vec![
            own_call(CALL, "Write"),
            OpenCall::new(None, external("Read"), by_hand().agent, the_turn()),
        ],
        Vec::new(),
    ));
    let later = Timestamp::from_unix_millis(START_MS + 60_000).unwrap();
    for input in [
        stop(),
        interrupt_for("stop"),
        interrupt_for("permission_denied"),
    ] {
        let input = bytes(&input);
        let first = observed_at(&input, &open, start(), &SeededEntropy::new(7));
        let again = observed_at(&input, &open, later, &SeededEntropy::new(8));
        let ids = |observed: &Observed| -> Vec<EventId> {
            observed.events[1..].iter().map(|event| event.id).collect()
        };
        assert!(!ids(&first).is_empty());
        assert_eq!(ids(&first), ids(&again));
        assert_ne!(
            first.events[0].id, again.events[0].id,
            "the end of the turn is made"
        );
        assert_eq!(
            closings(&first).len(),
            first.events.len() - 1,
            "the call with no id stays open"
        );
        assert!(closings(&first).iter().all(|(_, call, _)| call == CALL));
    }
}

#[test]
fn an_interrupt_by_the_person_names_them() {
    let actor = |input: Value, person: bool| {
        let observed = if person {
            observed_with_person(&input, &Nothing)
        } else {
            observed(&input, &Nothing)
        };
        let event = one(&observed);
        assert_eq!(
            event.data,
            Data::TurnEnded(turn::Ended::of(TurnEndCause::Interrupted {}))
        );
        event.actor.clone()
    };
    assert_eq!(
        actor(interrupt("user"), true),
        Some(Actor::Person { person: person() })
    );
    assert_eq!(
        actor(interrupt("user"), false),
        None,
        "no person in the context"
    );
    assert_eq!(actor(interrupt("system"), true), None);
    assert_eq!(actor(interrupt("session"), true), None);
    assert_eq!(actor(without(interrupt("user"), &["source"]), true), None);
}

#[test]
fn a_typed_prompt_names_the_person_where_the_context_knows_them() {
    let typed = observed_with_person(&prompt_submit("Find the two places."), &Nothing);
    assert_eq!(kinds(&typed), ["turn.started", "turn.reported"]);
    let started = typed.events[0].id;
    let report = &typed.events[1];
    assert_eq!(
        report.data,
        Data::TurnReported(turn::Reported {
            about: started,
            on: turn::ReportOn::Started {},
        })
    );
    assert_eq!(
        report.id,
        report_on(started, KindName::of::<turn::Reported>())
    );
    assert_eq!(report.actor, Some(Actor::Person { person: person() }));
    assert_eq!(report.turn, Some(the_turn()));
    let unknown = observed(&prompt_submit("Find the two places."), &Nothing);
    assert_eq!(kinds(&unknown), ["turn.started"], "no person, no report");
}

/// Hive hands a session that it launched its prompts and its interrupts, and says in kinds of its own who
/// asked: a rule or an agent may have. So the hooks of such a session name no person.
#[test]
fn a_prompt_and_an_interrupt_of_a_launched_session_name_no_person() {
    let launched = LaunchedWith(Nothing);
    let prompted = observed_with_person(&prompt_submit("Find the two places."), &launched);
    let by_hand = observed_with_person(&prompt_submit("Find the two places."), &Nothing);
    assert_eq!(
        kinds(&prompted),
        ["turn.started"],
        "look at by_hand in hooks/mod.rs"
    );
    assert_eq!(
        prompted.events[0], by_hand.events[0],
        "the start stays as it is"
    );
    let interrupted = observed_with_person(&interrupt("user"), &launched);
    let event = one(&interrupted);
    assert!(matches!(event.data, Data::TurnEnded(_)));
    assert_eq!(event.actor, None, "look at by_hand in hooks/mod.rs");
}

/// A prompt that the harness submits as the notice of a task, as of a worker in the background
/// that finished, starts its turn and names no prompter, which the core reads as the harness.
#[test]
fn a_report_of_a_worker_names_no_prompter() {
    let notice = prompt_submit(
        "<task-notification>\n<task-id>b7c1</task-id>\n<status>completed</status>\n</task-notification>",
    );
    let observed = observed_with_person(&notice, &Nothing);
    let event = one(&observed);
    assert_eq!(
        event.data,
        Data::TurnStarted(turn::Started {
            harness_id: Some(external(PROMPT)),
        })
    );
    assert_eq!(event.actor, None);
}

#[test]
fn a_prompt_is_read_without_its_text() {
    let secret = "the words of the person, never kept";
    for input in [prompt_submit(secret), prompt_expansion()] {
        let observed = observed_with_person(&input, &Nothing);
        let text = format!("{observed:?}");
        assert!(!text.contains("never kept"), "{text}");
        assert!(!text.contains("the last change"), "{text}");
    }
}

#[test]
fn a_skill_that_the_person_types_is_loaded() {
    let typed = observed(&prompt_expansion(), &Nothing);
    let event = one(&typed);
    assert_eq!(
        event.data,
        Data::SkillLoaded(skill::Loaded {
            harness_id: None,
            skill: external("shop-tools:review"),
        }),
        "the command whole, as the person typed it"
    );
    assert!(!event.id.is_derived());
    assert_eq!(event.turn, Some(the_turn()));
    for other in [
        with(
            prompt_expansion(),
            &[("expansion_type", json!("mcp_prompt"))],
        ),
        without(prompt_expansion(), &["expansion_type"]),
        without(prompt_expansion(), &["command_name"]),
    ] {
        let observed = observed(&other, &Nothing);
        assert!(observed.events.is_empty(), "{other}");
        assert_eq!(observed.skipped, [NO_SKILL], "{other}");
    }
    // The model loads a skill through `Skill`: the load is keyed by the call.
    let called = observed(&skill_done(json!(true)), &Nothing);
    assert_eq!(
        kinds(&called),
        [
            "tool.finished",
            "tool.reported",
            "permission.decided",
            "skill.loaded"
        ]
    );
    let loaded = &called.events[3];
    assert_eq!(
        loaded.data,
        Data::SkillLoaded(skill::Loaded {
            harness_id: Some(external(CALL)),
            skill: external("shop-tools:review"),
        })
    );
    assert_eq!(loaded.id, keyed(KindName::of::<skill::Loaded>(), CALL));
}

#[test]
fn a_refused_skill_is_not_loaded() {
    let loads = |input: &Value| {
        observed(input, &Nothing)
            .events
            .iter()
            .filter(|event| event.data.name() == "skill.loaded")
            .count()
    };
    for refused in [
        skill_done(json!(false)),
        skill_done(Value::Null),
        skill_done(json!("true")),
        without(skill_done(json!(true)), &["tool_response"]),
        pre_tool_use("Skill"),
        permission_request("Skill"),
        permission_denied("Skill"),
        post_tool_use_failure("Skill", false),
    ] {
        assert_eq!(loads(&refused), 0, "{refused}");
    }
    let of_another_tool = with(skill_done(json!(true)), &[("tool_name", json!("Bash"))]);
    assert_eq!(
        loads(&of_another_tool),
        0,
        "only a call of Skill loads a skill"
    );
    assert_eq!(loads(&skill_done(json!(true))), 1);
}

/// A call of `TaskCreate` mirrors the task that it made: in the second version of the kind, under
/// the id derived from the session and the harness's id, owned by the agent of the call, at the
/// turn of the call, with a made id, and with nothing of the subject or the description.
#[test]
fn a_task_made_in_the_harness_list_is_mirrored_without_its_text() {
    let tree = by_hand();
    let observed = observed(&task_made(json!("2")), &Nothing);
    assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
    assert_eq!(
        kinds(&observed),
        [
            "tool.finished",
            "tool.reported",
            "permission.decided",
            "task.created"
        ],
        "the call is read as every call is, and its task beside it"
    );
    let made = &observed.events[3];
    assert_eq!(
        made.data,
        Data::TaskCreated(task::Created {
            id: mirrored("2"),
            title: None,
            description: None,
            owner: Some(tree.agent),
            checklist: Vec::new(),
            ticket: None,
            harness_id: Some(external("2")),
        })
    );
    assert_eq!(made.data.version().get(), 2);
    assert!(!made.id.is_derived(), "made, the first draw of its input");
    assert_eq!(
        (
            made.run,
            made.agent,
            made.session,
            made.turn,
            made.actor.as_ref()
        ),
        (
            Some(tree.run),
            Some(tree.agent),
            Some(tree.session),
            Some(the_turn()),
            None
        )
    );
    let text = format!("{observed:?}");
    assert!(!text.contains("gate") && !text.contains("hinge"), "{text}");

    // A worker makes its task in the list of its session, and owns it.
    let by_worker = observed_of(&inside_the_worker(task_made(json!("4"))));
    let made = of_tasks(&by_worker);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].agent, Some(the_worker_agent()));
    let Data::TaskCreated(created) = &made[0].data else {
        panic!("{:?}", made[0].data)
    };
    assert_eq!(
        (created.id, created.owner),
        (mirrored("4"), Some(the_worker_agent()))
    );
}

/// What the adapter makes of an input, with nothing held.
fn observed_of(input: &Value) -> Observed {
    observed(input, &Nothing)
}

/// Each status of the harness's list moves the task to the status of Hive that the table of the
/// module doc gives it: the status that the task took, or else the one asked for. The agent that
/// moved it owns it.
#[test]
fn each_status_of_the_harness_moves_the_task_to_its_status_of_hive() {
    let tree = by_hand();
    let status_now = |input: &Value| -> (TaskStatus, Option<AgentId>) {
        let observed = observed_of(input);
        assert!(
            observed.skipped.is_empty(),
            "{input}: {:?}",
            observed.skipped
        );
        match of_tasks(&observed).as_slice() {
            [moved] => {
                assert!(!moved.id.is_derived(), "{input}");
                assert_eq!(moved.turn, Some(the_turn()), "{input}");
                match &moved.data {
                    Data::TaskUpdated(updated) => {
                        assert_eq!(
                            (updated.task, updated.checklist.as_ref()),
                            (mirrored("2"), None),
                            "{input}"
                        );
                        assert_eq!(updated.owner, moved.agent, "{input}");
                        (updated.status, updated.owner)
                    }
                    other => panic!("{input}: {other:?}"),
                }
            }
            other => panic!("{input}: {other:?}"),
        }
    };
    for (word, status) in [
        ("pending", TaskStatus::Todo),
        ("in_progress", TaskStatus::Doing),
        ("completed", TaskStatus::Done),
        ("deleted", TaskStatus::Dropped),
    ] {
        assert_eq!(status_of(word), Some(status), "{word}");
        assert_eq!(
            status_now(&task_moved(word, moved("pending", word))),
            (status, Some(tree.agent)),
            "{word}"
        );
    }
    let took = task_moved("in_progress", moved("pending", "completed"));
    assert_eq!(status_now(&took).0, TaskStatus::Done, "the status it took");
    let asked = task_moved(
        "in_progress",
        json!({"success": true, "taskId": "2", "updatedFields": ["status"]}),
    );
    assert_eq!(
        status_now(&asked).0,
        TaskStatus::Doing,
        "the status asked for"
    );
    let by_worker = inside_the_worker(task_moved("completed", moved("pending", "completed")));
    assert_eq!(
        status_now(&by_worker),
        (TaskStatus::Done, Some(the_worker_agent())),
        "the worker that moved it"
    );
}

/// A status that the table does not hold gives no change of the task, and the skip says so; the
/// call is read still.
#[test]
fn a_status_that_the_table_does_not_hold_gives_nothing_and_says_so() {
    for word in ["blocked", "Completed", "in progress", "done", ""] {
        assert_eq!(status_of(word), None, "{word}");
        let observed = observed_of(&task_moved(word, moved("pending", word)));
        assert!(of_tasks(&observed).is_empty(), "{word}");
        assert_eq!(observed.skipped, [UNKNOWN_STATUS], "{word}");
        assert_eq!(
            kinds(&observed),
            ["tool.finished", "tool.reported", "permission.decided"],
            "{word}"
        );
    }
}

/// A change that the harness does not say took, or that names no status, gives nothing of the task
/// and skips nothing; a call that names no id of its task, or no external id, is skipped; and no
/// other tool and no other point of a call gives a task.
#[test]
fn a_change_that_did_not_take_or_names_no_status_gives_nothing() {
    let nothing = |input: &Value| {
        let observed = observed_of(input);
        assert!(of_tasks(&observed).is_empty(), "{input}");
        observed.skipped
    };
    for response in [
        json!({"success": false, "taskId": "2", "error": "Task not found"}),
        without(moved("pending", "completed"), &["success"]),
        with(moved("pending", "completed"), &[("success", json!("true"))]),
        Value::Null,
        json!([{"type": "text", "text": "completed"}]),
    ] {
        assert!(
            nothing(&task_moved("completed", response.clone())).is_empty(),
            "{response}"
        );
    }
    let renamed = with(
        post_tool_use("TaskUpdate"),
        &[
            (
                "tool_input",
                json!({"taskId": "2", "subject": "Mend the fence"}),
            ),
            (
                "tool_response",
                json!({"success": true, "taskId": "2", "updatedFields": ["subject"]}),
            ),
        ],
    );
    assert!(
        nothing(&renamed).is_empty(),
        "a change of the subject alone"
    );
    let unnamed = with(
        task_moved("completed", moved("pending", "completed")),
        &[("tool_input", json!({"status": "completed"}))],
    );
    assert_eq!(nothing(&unnamed), [NO_TASK]);
    for id in [Value::Null, json!(2), json!(["2"])] {
        assert_eq!(nothing(&task_made(id.clone())), [NO_TASK], "{id}");
    }
    assert_eq!(
        nothing(&task_made(json!(""))),
        [Skipped::BadId {
            what: "the harness's id of a task"
        }]
    );
    for tool in ["TaskGet", "TaskList", "TaskOutput", "TodoWrite", "Bash"] {
        let made = with(task_made(json!("2")), &[("tool_name", json!(tool))]);
        assert!(nothing(&made).is_empty(), "{tool}");
        let changed = with(
            task_moved("completed", moved("pending", "completed")),
            &[("tool_name", json!(tool))],
        );
        assert!(nothing(&changed).is_empty(), "{tool}");
    }
    for point in [
        pre_tool_use("TaskCreate"),
        permission_request("TaskUpdate"),
        post_tool_use_failure("TaskUpdate", false),
        permission_denied("TaskCreate"),
    ] {
        assert!(nothing(&point).is_empty(), "{point}");
    }
}

/// An input of a task that comes again with the stamp of its first time, which the daemon draws
/// the made id from, gives the events of its first time; another stamp gives another id.
#[test]
fn a_task_sent_again_gives_its_first_events_again() {
    for input in [
        task_made(json!("2")),
        task_moved("completed", moved("in_progress", "completed")),
    ] {
        let input = bytes(&input);
        let first = observed_at(&input, &Nothing, start(), &SeededEntropy::new(11));
        let again = observed_at(&input, &Nothing, start(), &SeededEntropy::new(11));
        assert_eq!(of_tasks(&first).len(), 1);
        assert_eq!(first.events, again.events);
        let other = observed_at(&input, &Nothing, start(), &SeededEntropy::new(12));
        assert_ne!(of_tasks(&first)[0].id, of_tasks(&other)[0].id);
        assert_eq!(of_tasks(&first)[0].data, of_tasks(&other)[0].data);
    }
}

#[test]
fn session_end_ends_the_session_at_its_prompt() {
    let observed = observed(&session_end(), &Nothing);
    let event = one(&observed);
    let tree = by_hand();
    assert_eq!(
        (event.run, event.agent, event.session, event.turn),
        (Some(tree.run), Some(tree.agent), Some(tree.session), None)
    );
    assert_eq!(
        event.data,
        Data::SessionEnded(session::Ended::reported(
            EndCause::Closed {},
            &external(SESSION),
            Some(&external(PROMPT)),
        ))
    );
    assert_eq!(event.id, keyed(KindName::of::<session::Ended>(), PROMPT));
}

/// A session that ends, is taken up again and ends again has two ends, each under the key of the
/// prompt at which it ended. An end at no prompt names no id of the harness and has a made id
/// ([`two_ends_without_a_prompt_both_stand`]).
#[test]
fn a_resumed_session_ends_again_under_a_new_key() {
    let first = observed(&session_end(), &Nothing);
    let resumed = observed(&session_resume(), &Held);
    let again = observed(
        &with(
            session_end(),
            &[("prompt_id", json!("7c4e1a90-2b3d-4e5f-8a6b-9c0d1e2f3a4b"))],
        ),
        &Nothing,
    );
    let (first, again) = (one(&first), one(&again));
    assert_eq!(kinds(&resumed), ["session.resumed"]);
    assert_ne!(first.id, again.id, "two ends of one session");
    assert_eq!(
        again.id,
        keyed(
            KindName::of::<session::Ended>(),
            "7c4e1a90-2b3d-4e5f-8a6b-9c0d1e2f3a4b"
        )
    );
    let unprompted = observed(&without(session_end(), &["prompt_id"]), &Nothing);
    let unprompted = one(&unprompted);
    assert!(
        !unprompted.id.is_derived(),
        "an end at no prompt has a made id"
    );
    assert_ne!(
        unprompted.id,
        keyed(KindName::of::<session::Ended>(), SESSION),
        "the session's id keys no end"
    );
}

/// A session that is taken up and closed without an input, twice, as a person does who opens an
/// old session to look at it and closes the terminal, ends twice at no prompt. Each end names no
/// id of the harness and has an id made from the stamp of its own shim, the time and the seed
/// that the daemon gives the context, so both stand, and the resume between them takes the first
/// back. A hook that comes again with its stamp makes the id of its first time, and the store
/// keeps out the second event.
#[test]
fn two_ends_without_a_prompt_both_stand() {
    let unprompted = bytes(&without(session_end(), &["prompt_id"]));
    let at = |ms: i64| Timestamp::from_unix_millis(START_MS + ms).unwrap();
    let taken = Taken::default();
    let mut log: BTreeMap<EventId, Event> = BTreeMap::new();
    let mut ends = Vec::new();
    for (input, ms, seed) in [
        (bytes(&session_start()), 0, 1),
        (unprompted.clone(), 4_000, 2),
        (bytes(&session_resume()), 60_000, 3),
        (unprompted.clone(), 64_000, 4),
        // The second end again, with its stamp, as the spool of the shim sends it.
        (unprompted.clone(), 64_000, 4),
    ] {
        let observed = observed_at(&input, &taken, at(ms), &SeededEntropy::new(seed));
        assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
        taken.take(&observed.events);
        for event in observed.events {
            if let Data::SessionEnded(ended) = &event.data {
                assert_eq!(
                    ended,
                    &session::Ended::reported(EndCause::Closed {}, &external(SESSION), None)
                );
                assert_eq!(ended.harness_id, None, "an end at no prompt names no id");
                assert!(!event.id.is_derived(), "and has a made id");
                ends.push(event.id);
            }
            log.entry(event.id).or_insert(event);
        }
    }
    assert_eq!(ends.len(), 3, "three ends observed");
    assert_ne!(ends[0], ends[1], "two ends of one session, under two ids");
    assert_eq!(
        ends[1], ends[2],
        "the end that came again has the id of its first time"
    );
    let kept: Vec<&Event> = log
        .values()
        .filter(|event| event.data.name() == "session.ended")
        .collect();
    assert_eq!(kept.len(), 2, "both ends stand: {kept:?}");
    assert_eq!(
        log.values()
            .filter(|event| event.data.name() == "session.resumed")
            .count(),
        1,
        "the resume between them"
    );
}

/// An input that a hook sends again, later and with other randomness, as a spool of the shim
/// will, gives the events of the first time under the same ids, where its ids are derived.
#[test]
fn an_input_sent_again_gives_the_same_events() {
    let later = Timestamp::from_unix_millis(START_MS + 60_000)
        .unwrap_or_else(|error| panic!("a minute later is a time: {error:?}"));
    for input in derived_points() {
        let input = bytes(&input);
        let first = observed_at(&input, &Nothing, start(), &SeededEntropy::new(7));
        let again = observed_at(&input, &Nothing, later, &SeededEntropy::new(8));
        let ids = |observed: &Observed| -> Vec<(EventId, Data)> {
            observed
                .events
                .iter()
                .map(|event| (event.id, event.data.clone()))
                .collect()
        };
        assert!(!first.events.is_empty());
        assert_eq!(ids(&first), ids(&again));
    }
}

/// The tree of a session that Hive launched: a run and an agent that Hive made, and the session
/// that the harness's id of it derives, as for every session that the harness names.
fn launched() -> Tree {
    let at = start();
    Tree::new(
        RunId::new(at, [1; RANDOM_BYTES]),
        AgentId::new(at, [2; RANDOM_BYTES]),
        SessionId::derived(&harness(), None, &external(SESSION)),
    )
}

#[test]
fn an_end_that_hive_wrote_is_not_written_again() {
    let tree = launched();
    let ended = observed(&session_end(), &Launched { tree, ended: true });
    assert!(ended.events.is_empty(), "{:?}", ended.events);
    assert!(ended.skipped.is_empty(), "{:?}", ended.skipped);
    let running = observed(&session_end(), &Launched { tree, ended: false });
    assert_eq!(one(&running).session, Some(tree.session));
}

#[test]
fn a_session_that_hive_launched_keeps_the_tree_that_hive_gave_it() {
    let tree = launched();
    let known = Launched { tree, ended: false };
    for input in every_point() {
        let observed = observed(&input, &known);
        assert!(!observed.events.is_empty(), "{input}");
        for event in &observed.events {
            assert_eq!(event.run, Some(tree.run), "{input}");
            assert!(
                event.session == Some(tree.session) || event.data.name().starts_with("agent."),
                "{input}"
            );
        }
        assert_eq!(observed.seen[0].session, tree.session);
    }
    let worker = observed(&subagent_start(), &known);
    assert_eq!(
        one(&worker).agent,
        Some(AgentId::worker(tree.session, &external(WORKER)))
    );
}

#[test]
fn a_hook_fills_seen_with_its_folder() {
    let folder = Folder::new(FOLDER).unwrap();
    let seen = Seen::new(
        by_hand().session,
        external(SESSION),
        Some((folder.clone(), folder.workspace(node()))),
    );
    for input in every_point() {
        assert_eq!(
            observed(&input, &Nothing).seen,
            std::slice::from_ref(&seen),
            "{input}"
        );
    }
    let compacted = with(
        session_start(),
        &[
            ("source", json!("compact")),
            ("cwd", json!("/work/shop/app")),
        ],
    );
    let moved = Folder::new("/work/shop/app").unwrap();
    assert_eq!(
        observed(&compacted, &Held).seen,
        [Seen::new(
            by_hand().session,
            external(SESSION),
            Some((moved.clone(), moved.workspace(node())))
        )],
        "the folder that the input names, though its start keeps the first"
    );
    let nowhere = observed(&without(stop(), &["cwd"]), &Nothing);
    assert_eq!(
        nowhere.seen,
        [Seen::new(by_hand().session, external(SESSION), None)]
    );
    for unseen in [
        common("MessageDisplay"),
        with(stop(), &[("session_id", json!(""))]),
    ] {
        assert!(observed(&unseen, &Nothing).seen.is_empty(), "{unseen}");
    }
}

#[test]
fn a_point_not_read_is_skipped_with_why() {
    for point in [
        "MessageDisplay",
        "PostToolBatch",
        "PreSkillShellCommand",
        "PostModelSwitch",
        "Notification",
        "Setup",
    ] {
        let observed = observed(&in_turn(point), &Nothing);
        assert!(observed.events.is_empty(), "{:?}", observed.events);
        let named = ReportedName::from_reported(point).expect("a name");
        assert_eq!(observed.skipped, [Skipped::PointNotRead { point: named }]);
        assert_eq!(observed.skipped, [not_read(point)]);
        assert_eq!(observed.warnings, [Warning::NoVersion]);
    }
}

#[test]
fn an_input_that_is_no_hook_is_skipped_with_why() {
    let entropy = SeededEntropy::new(7);
    for bytes in [
        &b"not JSON"[..],
        br#"{"hook_event_name":"SessionStart"}"#,
        br#"["SessionStart"]"#,
        br#"{"hook_event_name":"","session_id":"s"}"#,
    ] {
        let observed = observed_at(bytes, &Nothing, start(), &entropy);
        assert!(observed.events.is_empty(), "{:?}", observed.events);
        assert_eq!(observed.skipped, [NOT_A_HOOK]);
    }
    let observed = observed_at(b"not JSON", &Nothing, start(), &entropy);
    assert!(observed.warnings.is_empty(), "no input of a hook was read");
}

#[test]
fn an_input_at_a_turn_or_of_a_call_without_its_id_is_skipped_with_why() {
    for input in [
        prompt_submit("x"),
        prompt_expansion(),
        pre_tool_use("Bash"),
        permission_request("Bash"),
        post_tool_use("Bash"),
        stop(),
        interrupt("user"),
    ] {
        let unprompted = observed(&without(input.clone(), &["prompt_id"]), &Nothing);
        assert!(unprompted.events.is_empty(), "{input}");
        assert_eq!(unprompted.skipped, [NO_PROMPT], "{input}");
    }
    for input in [
        pre_tool_use("Bash"),
        post_tool_use("Bash"),
        post_tool_use_failure("Bash", false),
        permission_denied("Bash"),
    ] {
        let uncalled = observed(&without(input.clone(), &["tool_use_id"]), &Nothing);
        assert!(uncalled.events.is_empty(), "{input}");
        assert_eq!(uncalled.skipped, [NO_CALL], "{input}");
        let untooled = observed(&without(input.clone(), &["tool_name"]), &Nothing);
        assert_eq!(untooled.skipped, [NO_TOOL], "{input}");
    }
    let untimed = observed(&without(post_tool_use("Bash"), &["duration_ms"]), &Nothing);
    assert_eq!(
        kinds(&untimed),
        ["tool.finished", "permission.decided"],
        "no duration, no report"
    );
}

#[test]
fn an_id_that_is_no_external_id_drops_the_reading_and_is_never_cut() {
    let long = "s".repeat(ExternalId::MAX_LEN + 1);
    for (input, key, value, what) in [
        (
            subagent_start(),
            "session_id",
            long.as_str(),
            "the harness's id of the session",
        ),
        (
            subagent_start(),
            "session_id",
            "",
            "the harness's id of the session",
        ),
        (
            subagent_start(),
            "agent_id",
            "",
            "the harness's id of a sub-agent",
        ),
        (
            stop(),
            "prompt_id",
            long.as_str(),
            "the harness's id of a prompt",
        ),
        (
            session_end(),
            "prompt_id",
            "",
            "the harness's id of a prompt",
        ),
        (
            pre_tool_use("Bash"),
            "tool_use_id",
            long.as_str(),
            "the harness's id of a call of a tool",
        ),
        (pre_tool_use("Bash"), "tool_name", "", "the name of a tool"),
        (
            prompt_expansion(),
            "command_name",
            long.as_str(),
            "the name of a skill",
        ),
    ] {
        let observed = observed(&with(input, &[(key, json!(value))]), &Nothing);
        assert!(observed.events.is_empty(), "{key}: {:?}", observed.events);
        assert_eq!(observed.skipped, [Skipped::BadId { what }], "{key}");
    }
    let nowhere = with(session_start(), &[("cwd", json!(""))]);
    assert_eq!(observed(&nowhere, &Nothing).skipped, [NO_FOLDER]);
    assert_eq!(
        observed(&without(nowhere, &["cwd"]), &Nothing).skipped,
        [NO_FOLDER]
    );
}

/// A start in a folder that no external id could hold is kept, with the workspace of its
/// bytes: a deep folder of Cyrillic names, 312 characters once percent-encoded, a deep folder
/// of names in CJK, and a long path of Windows.
#[test]
fn a_start_in_a_folder_of_any_length_and_any_script_is_kept() {
    let long = format!(r"\\?\C:\{}", r"работа\".repeat(2_000));
    for folder in [
        "/home/user/Документи/Проекти/Клиентски портал/фронтенд/компоненти",
        "/home/user/文档/项目/客户门户/前端/组件/按钮/图标/大号/深色/新版/备份/最终",
        long.as_str(),
    ] {
        let observed = observed(&with(session_start(), &[("cwd", json!(folder))]), &Nothing);
        let Data::SessionStarted(started) = &observed.events[0].data else {
            panic!("a start gives session.started: {:?}", observed.events);
        };
        assert_eq!(started.workspace, WorkspaceId::derived(node(), folder));
    }
}

/// A derived id needs no randomness. A made one does, and where the source gives none the event
/// is skipped and says so: no id is ever made up.
#[test]
fn a_derived_id_needs_no_randomness_and_a_made_one_is_skipped_without_it() {
    for input in derived_points() {
        let observed = observed_at(&bytes(&input), &Nothing, start(), &Empty);
        assert!(observed.skipped.is_empty(), "{input}");
        assert!(
            !observed.events.is_empty()
                && observed
                    .events
                    .iter()
                    .all(|event| event.id.is_derived() || event.data.keying() == Keying::Report),
            "{input}"
        );
    }
    for (input, what) in [
        (prompt_expansion(), "the load of a skill"),
        (permission_request("Bash"), "a request of a permission"),
        (stop(), "the end of a turn"),
        (interrupt("user"), "the end of a turn"),
        (post_compact(), "a compaction"),
        (session_resume(), "the resume of a session"),
        (
            without(session_end(), &["prompt_id"]),
            "the end of a session",
        ),
    ] {
        let known: &dyn Known = if what == "the resume of a session" {
            &Held
        } else {
            &Nothing
        };
        let observed = observed_at(&bytes(&input), known, start(), &Empty);
        assert!(observed.events.is_empty(), "{input}");
        assert_eq!(observed.skipped, [Skipped::NoId { what }], "{input}");
    }
}

#[test]
fn every_input_of_a_hook_is_observed_with_no_version_and_never_steered() {
    for input in every_point() {
        let observed = observed(&input, &Nothing);
        assert_eq!(observed.warnings, [Warning::NoVersion], "{input}");
        assert!(
            observed.tested.is_none() && observed.ask.is_none(),
            "{input}"
        );
    }
}

/// Every event of a hook has the id derived from the harness's id of its occurrence, or is a
/// report, or is of a kind that the declaration names the hook as the one writer of.
#[test]
fn each_event_with_a_made_id_is_of_a_kind_whose_declared_writer_is_the_hook() {
    let adapter = ClaudeCode::observing();
    let writers = &adapter.declaration().writers;
    let mut inputs = every_point();
    inputs.extend([
        session_resume(),
        skill_done(json!(true)),
        without(session_end(), &["prompt_id"]),
        task_made(json!("2")),
        task_moved("completed", moved("in_progress", "completed")),
    ]);
    let mut made = BTreeSet::new();
    for input in inputs {
        let known: &dyn Known = if input["source"] == "resume" {
            &Held
        } else {
            &Nothing
        };
        for event in observed(&input, known).events {
            let kind = kind_of(&event);
            let table = match (event.data.keying(), event.id.is_derived()) {
                (Keying::Unkeyed, _) => &writers.unkeyed,
                (Keying::Occurrence, false) => &writers.unidentified,
                _ => continue,
            };
            assert_eq!(table.get(&kind), Some(&Source::Hook), "{kind:?}");
            made.insert(event.data.name());
        }
    }
    let declared: BTreeSet<&str> = writers
        .unkeyed
        .iter()
        .chain(&writers.unidentified)
        .filter(|(_, source)| **source == Source::Hook)
        .map(|(kind, _)| kind.as_str())
        .collect();
    assert_eq!(
        made, declared,
        "the hook is declared the writer of what it makes, and no more"
    );
}

#[test]
fn what_the_dialect_of_the_kit_says_reads_into_the_events_of_its_points() {
    use hive_testkit::fake::claude::input_of;
    use hive_testkit::fake::script::{SCRIPT, Script, Step};

    let session = |session: &str, parent: Option<&str>| Script {
        script: SCRIPT,
        harness: crate::adapter::HARNESS.into(),
        version: None,
        session: session.into(),
        parent: parent.map(str::to_owned),
        model: "a-model".into(),
        workspace: "shop".into(),
        start_ms: START_MS,
        steps: Vec::new(),
    };
    let coordinator = session(SESSION, None);
    let worker = session("explore", Some(SESSION));
    let start = Step::Start { resumed_from: None };
    let end = Step::End { exit: 0 };
    let mut kinds = Vec::new();
    let mut agents = Vec::new();
    for (script, step) in [
        (&coordinator, &start),
        (&worker, &start),
        (&worker, &Step::Stop),
        (&worker, &end),
        (&coordinator, &Step::Stop),
        (&coordinator, &end),
    ] {
        let Some(input) = input_of(script, step) else {
            continue;
        };
        let observed = observed(&input, &Nothing);
        assert!(observed.skipped.is_empty(), "{input}");
        for event in observed.events {
            kinds.push(event.data.name());
            agents.push(event.agent);
        }
    }
    assert_eq!(
        kinds,
        [
            "session.started",
            "session.reported",
            "agent.started",
            "agent.finished",
            "session.ended"
        ]
    );
    let tree = by_hand();
    let worker = AgentId::worker(tree.session, &external("explore"));
    assert_eq!(
        agents,
        [
            Some(tree.agent),
            Some(tree.agent),
            Some(worker),
            Some(worker),
            Some(tree.agent)
        ]
    );
}

/// Any value of JSON, up to three levels deep.
fn json_value() -> BoxedStrategy<Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|number| json!(number)),
        reported_text().prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            proptest::collection::btree_map("[a-z_]{1,12}", inner, 0..4)
                .prop_map(|map| Value::Object(map.into_iter().collect())),
        ]
    })
    .boxed()
}

/// Keys that the reading does not take, each with any value: the fields of the page and of the
/// recordings that it leaves unread among them.
fn unknown_keys() -> BoxedStrategy<Vec<(String, Value)>> {
    let named = prop_oneof![
        proptest::sample::select(vec![
            "transcript_path",
            "scratchpad_dir",
            "permission_mode",
            "effort",
            "via",
            "trigger",
            "compact_summary",
            "command_args",
            "command_source",
            "context_window",
            "permission_suggestions",
            "error_details",
            "stop_hook_active",
            "last_assistant_message",
            "agent_transcript_path",
            "seconds_since_last_response",
            "context_tokens",
            "prompt_cache_likely_expired",
            "estimated_cache_write_usd",
        ])
        .prop_map(str::to_owned),
        "[a-z_]{1,24}".prop_filter("a key that the reading takes", |key| {
            !READ.contains(&key.as_str())
        }),
    ];
    proptest::collection::vec((named, json_value()), 0..6).boxed()
}

/// What Hive holds of a session as it takes the events of its inputs, one after the other: the
/// starts that it took, the calls and the requests that stand open, in the order in which it took
/// them, the ends of each turn, in the order of their times, and the end of each session, until a
/// resume at its time or later takes it back. Hive launched none of these
/// sessions, so it ended none either: an end that the harness reported is no end that Hive made,
/// as the daemon has it.
#[derive(Default)]
struct Taken {
    started: Mutex<BTreeSet<SessionId>>,
    open: Mutex<BTreeMap<SessionId, Standing>>,
    ends: Mutex<BTreeMap<(SessionId, TurnId), Vec<EndedTurn>>>,
    over: Mutex<BTreeMap<SessionId, Timestamp>>,
}

impl Taken {
    fn take(&self, events: &[Event]) {
        for event in events {
            let Some(session) = event.session else {
                continue;
            };
            if let Data::SessionStarted(_) = &event.data {
                self.started.lock().unwrap().insert(session);
            }
            let mut over = self.over.lock().unwrap();
            match &event.data {
                Data::SessionEnded(_) => {
                    let end = over.entry(session).or_insert(event.at);
                    *end = event.at.max(*end);
                }
                Data::SessionResumed(_) => over.retain(|of, end| *of != session || *end > event.at),
                _ => {}
            }
            if let (Data::TurnEnded(ended), Some(agent), Some(turn)) =
                (&event.data, event.agent, event.turn)
            {
                let mut ends = self.ends.lock().unwrap();
                let ends = ends.entry((session, turn)).or_default();
                let end = TurnEnd {
                    at: event.at,
                    cause: ended.cause,
                };
                ends.push(EndedTurn::new(agent, end));
                ends.sort_by_key(|ended| ended.end.at);
            }
            let mut open = self.open.lock().unwrap();
            let open = open.entry(session).or_default();
            match (&event.data, event.agent, event.turn) {
                (Data::ToolCalled(called), Some(agent), Some(turn)) => open.calls.push(
                    OpenCall::new(called.harness_id.clone(), called.tool.clone(), agent, turn),
                ),
                (Data::ToolFinished(finished), _, _) => open
                    .calls
                    .retain(|call| call.harness_id != finished.harness_id),
                (Data::PermissionRequested(requested), Some(agent), Some(turn)) => open
                    .requests
                    .push(OpenRequest::new(requested.tool.clone(), agent, turn)),
                (Data::PermissionDecided(decided), Some(agent), _) => open
                    .requests
                    .retain(|request| (request.agent, &request.tool) != (agent, &decided.tool)),
                _ => {}
            }
        }
    }
}

impl Known for Taken {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        self.started.lock().unwrap().contains(&session)
    }

    fn ended_at(&self, session: SessionId) -> Option<Timestamp> {
        self.over.lock().unwrap().get(&session).copied()
    }

    fn standing(&self, session: SessionId) -> Standing {
        self.open
            .lock()
            .unwrap()
            .get(&session)
            .cloned()
            .unwrap_or_default()
    }

    fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
        self.ends
            .lock()
            .unwrap()
            .get(&(session, turn))
            .cloned()
            .unwrap_or_default()
    }
}

/// Keeps an event as the store keeps the events of one id, whatever the order in which they came
/// (`hive_store::contract::held_first`): of two events of one id from the hook, of one version of
/// their kind, the earlier by its time, and of two at one time the first by its text.
fn hold(held: &mut BTreeMap<EventId, Event>, event: Event) {
    let text = |event: &Event| serde_json::to_string(event).unwrap_or_default();
    match held.get(&event.id) {
        Some(kept) if (kept.at, text(kept)) <= (event.at, text(&event)) => {}
        _ => {
            held.insert(event.id, event);
        }
    }
}

/// The pairs of inputs that the harness runs side by side, so that either may reach the daemon
/// first, each with whether the `PreToolUse` of the call of the tests is taken before the pair:
/// the launch of a worker and its start, an end of a turn and a point that is not read, an end of
/// a turn and the points of a worker that it launched, a call and its request, the end of a call
/// and its batch, and a point that waits and an `async` point fired just before it. Among the last
/// are the races of a call with the end of its turn: its `PreToolUse`, its request and its end
/// beside a `Stop`, and its `PreToolUse`, its request and its end beside an `Interrupt`, the
/// request beside the refusal of the person.
fn side_by_side() -> Vec<(Value, Value, bool)> {
    let inside = |input: Value| {
        with(
            input,
            &[
                ("agent_id", json!(WORKER)),
                ("agent_type", json!("Explore")),
            ],
        )
    };
    let batch = with(
        in_turn("PostToolBatch"),
        &[(
            "tool_calls",
            json!([{"tool_name": "Bash", "tool_use_id": CALL, "tool_response": "notes.md"}]),
        )],
    );
    vec![
        (
            with(
                post_tool_use("Agent"),
                &[(
                    "tool_response",
                    json!({"status": "async_launched", "agentId": WORKER}),
                )],
            ),
            subagent_start(),
            false,
        ),
        (stop(), common("MessageDisplay"), false),
        (stop(), inside(pre_tool_use("Glob")), false),
        (stop(), inside(post_tool_use("Glob")), false),
        (stop(), subagent_stop(), false),
        (pre_tool_use("Bash"), permission_request("Bash"), false),
        (post_tool_use("Bash"), batch, false),
        (post_tool_use("Bash"), stop(), false),
        (
            post_tool_use_failure("Bash", true),
            interrupt("user"),
            false,
        ),
        (
            prompt_expansion(),
            prompt_submit("/shop-tools:review"),
            false,
        ),
        (
            post_compact(),
            with(session_start(), &[("source", json!("compact"))]),
            false,
        ),
        (stop_failure(), post_tool_use("Bash"), false),
        (pre_tool_use("Bash"), stop(), false),
        (pre_tool_use("Bash"), stop_failure(), false),
        (pre_tool_use("Bash"), interrupt("user"), false),
        (permission_request("Bash"), stop(), true),
        (post_tool_use("Bash"), stop(), true),
        (post_tool_use_failure("Bash", true), interrupt("user"), true),
        (
            permission_request("Bash"),
            interrupt_for("permission_denied"),
            true,
        ),
    ]
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn a_key_the_reading_does_not_know_changes_nothing(
        point in 0..15_usize,
        keys in unknown_keys(),
    ) {
        let plain = every_point()[point].clone();
        let mut more = plain.clone();
        for (key, value) in keys {
            more[key.as_str()] = value;
        }
        // The plain input is read into its events, so that the two are not alike for being
        // refused alike.
        let read = observed(&plain, &Nothing);
        prop_assert!(!read.events.is_empty());
        prop_assert!(read.skipped.is_empty(), "{:?}", read.skipped);
        prop_assert_eq!(observed(&more, &Nothing), read);
    }

    /// Two points that the harness runs side by side give the same events in either order: each
    /// is observed with the time and the seed of its own shim, and with what Hive took of the
    /// inputs before it, and each id holds the event that the store holds of it, whatever the
    /// order in which they came. Where the session started before the pair, a call of the
    /// session's own agent and one of a worker stand open in the turn, so that a point of the pair
    /// that ends the turn closes the first and never the second, in either order. Where the pair
    /// races the call of the tests with the end of its turn, its `PreToolUse` is taken before the
    /// pair, as the latest call of the turn. It rests on the reference and on the orders of
    /// arrival that the recording of release 2.1.347, of the hooks as setup writes them, shows:
    /// a pair that reached Hive in the other order, and inputs taken late from the spool.
    #[test]
    fn points_side_by_side_give_the_same_events_in_either_order(
        pair in 0..19_usize,
        before in proptest::bool::ANY,
        seeds in (any::<u64>(), any::<u64>()),
        apart in 0..2_000_i64,
    ) {
        let (one, two, called) = side_by_side()[pair].clone();
        let stamped = [
            (bytes(&one), START_MS, seeds.0),
            (bytes(&two), START_MS + apart, seeds.1),
        ];
        let run = |order: [usize; 2]| -> BTreeMap<EventId, Event> {
            let taken = Taken::default();
            if before {
                // The session started before the pair, and a call of its own agent and one of a
                // worker stand open in the turn.
                for input in [
                    session_start(),
                    with(pre_tool_use("Read"), &[("tool_use_id", json!("toolu_09"))]),
                    with(
                        pre_tool_use("Glob"),
                        &[
                            ("tool_use_id", json!("toolu_0w")),
                            ("agent_id", json!(WORKER)),
                            ("agent_type", json!("Explore")),
                        ],
                    ),
                ] {
                    taken.take(&observed(&input, &taken).events);
                }
            }
            if called {
                taken.take(&observed(&pre_tool_use("Bash"), &taken).events);
            }
            let mut events = BTreeMap::new();
            for at in order {
                let (input, ms, seed) = &stamped[at];
                let time = Timestamp::from_unix_millis(*ms).unwrap();
                let observed = observed_at(input, &taken, time, &SeededEntropy::new(*seed));
                taken.take(&observed.events);
                for event in observed.events {
                    hold(&mut events, event);
                }
            }
            events
        };
        prop_assert_eq!(run([0, 1]), run([1, 0]));
    }

    /// A call that ran, its `PreToolUse` at one time, its `PostToolUse` later and the `Stop` of
    /// its turn later still, gives the same events in every order in which Hive takes the three,
    /// as the store holds each id: the call ran, `ok` with its `allow`. A closing has the time of
    /// its end, so the end of the call takes its id back from a closing that came first.
    #[test]
    fn a_call_that_ran_ends_as_it_ran_whatever_the_order_of_its_points_and_the_stop(
        order in Just(vec![0_usize, 1, 2]).prop_shuffle(),
        apart in (1..2_000_i64, 1..2_000_i64),
        seeds in (any::<u64>(), any::<u64>(), any::<u64>()),
    ) {
        let stamped = [
            (bytes(&pre_tool_use("Bash")), START_MS, seeds.0),
            (bytes(&post_tool_use("Bash")), START_MS + apart.0, seeds.1),
            (bytes(&stop()), START_MS + apart.0 + apart.1, seeds.2),
        ];
        let run = |order: &[usize]| -> BTreeMap<EventId, Event> {
            let taken = Taken::default();
            taken.take(&observed(&session_start(), &taken).events);
            let mut events = BTreeMap::new();
            for at in order {
                let (input, ms, seed) = &stamped[*at];
                let time = Timestamp::from_unix_millis(*ms).unwrap();
                let observed = observed_at(input, &taken, time, &SeededEntropy::new(*seed));
                taken.take(&observed.events);
                for event in observed.events {
                    hold(&mut events, event);
                }
            }
            events
        };
        let held = run(&order);
        prop_assert_eq!(&held, &run(&[0, 1, 2]));
        let ends: Vec<&tool::ToolOutcome> = held
            .values()
            .filter_map(|event| match &event.data {
                Data::ToolFinished(finished) => Some(&finished.outcome),
                _ => None,
            })
            .collect();
        prop_assert_eq!(ends, [&tool::ToolOutcome::Ok]);
    }
}

/// A second call of the tests.
const OTHER_CALL: &str = "toolu_01Vb2Nk8Rp5Ws3Yd7Lq9Jm4X";

/// A prompt of the tests before [`PROMPT`], whose turn is another.
const EARLIER_PROMPT: &str = "c4e17a93-2b6d-4f80-9a35-e1d0b7c2f648";

/// Hive launched the session of the tests, in the tree that the session has by hand, and holds of
/// it what the inner context holds.
struct LaunchedWith<K>(K);

impl<K: Known> Known for LaunchedWith<K> {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        (harness_id.as_str() == SESSION).then(by_hand)
    }

    fn ended(&self, session: SessionId) -> Option<EndCause> {
        self.0.ended(session)
    }

    fn started(&self, session: SessionId) -> bool {
        self.0.started(session)
    }

    fn standing(&self, session: SessionId) -> Standing {
        self.0.standing(session)
    }

    fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
        self.0.turn_ends(session, turn)
    }
}

/// The id of a request of a permission keyed by this call, as the stream of a launched session
/// keys the request of the call.
fn request_keyed(call: &str) -> EventId {
    keyed(KindName::of::<permission::Requested>(), call)
}

/// The one event of an input, a request of a permission, with its id.
fn request_of(observed: &Observed) -> (EventId, &permission::Requested) {
    let event = one(observed);
    let Data::PermissionRequested(requested) = &event.data else {
        panic!("a request: {event:?}");
    };
    (event.id, requested)
}

/// The person decides on the call and not on the tool, so the whole input of the call is handed over
/// beside the request, byte for byte as the harness wrote it, in a session of any version and
/// whether or not Hive can tell the call; and none of it is in an event.
#[test]
fn what_a_request_would_do_is_handed_over_as_it_was_written_and_in_no_event() {
    let input = r#"{"command": "git push \\\n  origin  export", "description": "Push \"it\"", "timeout": 1.50}"#;
    let mut request = serde_json::to_string(&without(permission_request("Bash"), &["tool_input"]))
        .expect("an input of the tests is JSON");
    request.truncate(request.len() - 1);
    let request = format!(r#"{request},"tool_input":{input}}}"#);
    let calls = Standing::new(vec![own_call(CALL, "Bash")], Vec::new());
    let known: [&dyn Known; 2] = [&Nothing, &LaunchedWith(Open(calls))];
    for known in known {
        let observed = observed_at(request.as_bytes(), known, start(), &SeededEntropy::new(7));
        let (id, _) = request_of(&observed);
        assert_eq!(observed.asked, [Asked::new(id, input.to_owned())]);
        let event = serde_json::to_string(one(&observed)).expect("an event is JSON");
        for word in ["push", "timeout", "description"] {
            assert!(!event.contains(word), "{word} stands in {event}");
        }
    }
}

/// A request with no input of its call is a request all the same, and hands over no words, so that
/// nobody is shown a call that the harness did not say. A hook of another point, whose input holds
/// the input of its call as well, hands over nothing.
#[test]
fn a_request_that_does_not_say_what_it_would_do_hands_over_no_words() {
    let unsaid = without(permission_request("Bash"), &["tool_input"]);
    let null = with(permission_request("Bash"), &[("tool_input", Value::Null)]);
    for input in [unsaid, null] {
        let observed = observed(&input, &Nothing);
        request_of(&observed);
        assert!(observed.asked.is_empty(), "{observed:?}");
    }
    let called = observed(&pre_tool_use("Bash"), &Nothing);
    assert!(called.asked.is_empty(), "{called:?}");
}

/// T130: in a session that Hive launched, a request where one call of its agent and tool stands in
/// its turn is that call's. It is keyed by the kind and the call's `tool_use_id`, as the session's
/// stream keys the request of the call, and names that id, so that the store holds one event of the
/// two, the stream's, whichever came first, and the second opens no request. It needs no entropy. A
/// call of the tool by another agent or in another turn, and a call of another tool, do not count,
/// and a worker's request is keyed by the worker's call alike.
#[test]
fn a_request_where_one_call_of_its_tool_stands_in_a_launched_session_is_keyed_by_that_call() {
    let worker_call = "toolu_01Qd5Hs8Tc2Mw7Kx4Bv9Rn3Z";
    let calls = vec![
        own_call(CALL, "Bash"),
        own_call(OTHER_CALL, "Read"),
        OpenCall::new(
            Some(external(worker_call)),
            external("Bash"),
            the_worker_agent(),
            the_turn(),
        ),
        OpenCall::new(
            Some(external("toolu_01Ge6Lp3Wz8Fy1Nq5Ct7Dj2M")),
            external("Bash"),
            by_hand().agent,
            TurnId::derived(by_hand().session, &external(EARLIER_PROMPT)),
        ),
    ];
    for requests in [Vec::new(), vec![own_request("Bash")]] {
        let known = LaunchedWith(Open(Standing::new(calls.clone(), requests)));
        let asked = observed_at(&bytes(&permission_request("Bash")), &known, start(), &Empty);
        let (id, requested) = request_of(&asked);
        assert_eq!(id, request_keyed(CALL), "keyed as the stream keys it");
        assert_eq!(requested.harness_id, Some(external(CALL)));
        assert_eq!(requested.tool, external("Bash"));
        let event = one(&asked);
        assert_eq!(
            (event.agent, event.turn),
            (Some(by_hand().agent), Some(the_turn()))
        );
        let of_the_worker = observed(&inside_the_worker(permission_request("Bash")), &known);
        let (id, requested) = request_of(&of_the_worker);
        assert_eq!(id, request_keyed(worker_call));
        assert_eq!(requested.harness_id, Some(external(worker_call)));
    }
}

/// T130: where Hive cannot tell the call of a request, its id is made and it names no call, as
/// before: in a session that Hive launched where two calls of its agent and tool stand in its turn,
/// where none stands, or where the one that stands names no id; and in a session that Hive did not
/// launch, though one call stands, since no stream there asks for the call under its id.
#[test]
fn a_request_whose_call_hive_cannot_tell_is_keyed_by_no_call() {
    let one_call = Standing::new(vec![own_call(CALL, "Bash")], Vec::new());
    let cases: Vec<(&str, Box<dyn Known>)> = vec![
        (
            "two calls of the tool stand",
            Box::new(LaunchedWith(Open(Standing::new(
                vec![own_call(CALL, "Bash"), own_call(OTHER_CALL, "Bash")],
                vec![own_request("Bash")],
            )))),
        ),
        (
            "no call of the tool stands",
            Box::new(LaunchedWith(Open(Standing::new(
                vec![own_call(OTHER_CALL, "Read")],
                Vec::new(),
            )))),
        ),
        (
            "the call that stands names no id",
            Box::new(LaunchedWith(Open(Standing::new(
                vec![OpenCall::new(
                    None,
                    external("Bash"),
                    by_hand().agent,
                    the_turn(),
                )],
                Vec::new(),
            )))),
        ),
        ("Hive did not launch the session", Box::new(Open(one_call))),
    ];
    for (case, known) in &cases {
        let asked = observed(&permission_request("Bash"), known.as_ref());
        let (id, requested) = request_of(&asked);
        assert_eq!(requested.harness_id, None, "{case}");
        for call in [CALL, OTHER_CALL] {
            assert_ne!(id, request_keyed(call), "{case}");
        }
        let without_entropy = observed_at(
            &bytes(&permission_request("Bash")),
            known.as_ref(),
            start(),
            &Empty,
        );
        assert_eq!(
            without_entropy.events,
            [],
            "{case}: a made id needs entropy"
        );
    }
}

/// T130 and T115: a call that has its decision before the request is not its call. Hive holds the
/// inputs of a launched session one after the other: where the one call of the tool ran, with the
/// decision of its `PostToolUse`, before the request, nothing stands and the request is keyed by no
/// call; where two calls of the tool start side by side and the second ran before the request, the
/// first stands alone, and the request is the first's.
#[test]
fn a_call_with_its_decision_before_the_request_is_not_its_call() {
    let other = |input: Value| with(input, &[("tool_use_id", json!(OTHER_CALL))]);
    let ran = LaunchedWith(Taken::default());
    for input in [pre_tool_use("Bash"), post_tool_use("Bash")] {
        ran.0.take(&observed(&input, &ran).events);
    }
    let asked = observed(&permission_request("Bash"), &ran);
    let (id, requested) = request_of(&asked);
    assert_eq!(
        requested.harness_id, None,
        "the call that ran is not its call"
    );
    assert_ne!(id, request_keyed(CALL));

    let side_by_side = LaunchedWith(Taken::default());
    for input in [
        pre_tool_use("Bash"),
        other(pre_tool_use("Bash")),
        other(post_tool_use("Bash")),
    ] {
        side_by_side.0.take(&observed(&input, &side_by_side).events);
    }
    let asked = observed(&permission_request("Bash"), &side_by_side);
    let (id, requested) = request_of(&asked);
    assert_eq!(
        requested.harness_id,
        Some(external(CALL)),
        "the call that stands"
    );
    assert_eq!(id, request_keyed(CALL));
}

/// The version of a recorded release.
fn a_tested_version() -> HarnessVersion {
    HarnessVersion::from_reported("2.1.347").expect("a version")
}

/// What the adapter makes of an input beside which this version is stated, with nothing held.
fn observed_stated(input: &Value, stated: Option<&HarnessVersion>) -> Observed {
    let (clock, entropy) = (SimulatedClock::new(start()), SeededEntropy::new(7));
    let cx = Cx::new(node(), &clock, &entropy, &Nothing);
    let input = bytes(input);
    ClaudeCode::observing()
        .observe(Input::new(&Source::Hook, &input).with_stated(stated), &cx)
        .expect("the adapter reads a hook")
}

/// The ask of an input beside which a tested version is stated.
fn asked(input: &Value) -> Option<Ask> {
    observed_stated(input, Some(&a_tested_version())).ask
}

/// The value of a text of JSON.
fn raw(text: &str) -> Box<RawValue> {
    RawValue::from_string(text.to_owned()).expect("a value")
}

/// An input of each point that the adapter reads.
fn one_of_each() -> Vec<Value> {
    let inputs = vec![
        session_start(),
        session_end(),
        prompt_submit("Deliver the ticket."),
        prompt_expansion(),
        pre_tool_use("Bash"),
        post_tool_use("Bash"),
        post_tool_use_failure("Read", false),
        permission_request("Bash"),
        permission_denied("Bash"),
        subagent_start(),
        subagent_stop(),
        stop(),
        stop_failure(),
        interrupt("user"),
        post_compact(),
    ];
    assert_eq!(inputs.len(), HookPoint::READ.len(), "one of each point");
    inputs
}

/// Under a tested version each point that the declaration names asks the rule list, with what
/// passes it as the harness gave it, in the session, the turn and the agent of the input. No other
/// point asks.
#[test]
fn each_point_of_the_declaration_asks_with_what_passes_it() {
    let (tool, shell) = (external("Bash"), class::class_of("Bash", None));
    assert!(shell.is_some(), "the class of the tool of the tests");
    let subjects = BTreeMap::from([
        (
            Point::PromptSubmitted,
            Subject::Prompt {
                text: "Deliver the ticket.".to_owned(),
                typed: Typed::Person,
            },
        ),
        (
            Point::ToolAboutToRun,
            Subject::ToolCall {
                tool: tool.clone(),
                class: shell.clone(),
                input: raw(&json!({"command": "ls", "description": "List."}).to_string()),
            },
        ),
        (
            Point::PermissionRequested,
            Subject::ToolCall {
                tool: tool.clone(),
                class: shell.clone(),
                input: raw(&json!({"command": "ls"}).to_string()),
            },
        ),
        (
            Point::ToolResultBack,
            Subject::ToolResult {
                tool,
                class: shell,
                output: raw(&json!({"stdout": "notes.md", "interrupted": false}).to_string()),
            },
        ),
        (
            Point::WorkerAboutToStart,
            Subject::Spawn {
                role: None,
                model: None,
                input: raw(&subagent_start().to_string()),
            },
        ),
        (Point::WorkerStopped, Subject::Lifecycle),
        (Point::AgentSaysDone, Subject::Lifecycle),
    ]);
    let (tree, declared) = (by_hand(), declaration().points);
    let mut points = BTreeSet::new();
    for input in one_of_each() {
        let Some(ask) = asked(&input) else {
            continue;
        };
        let point = ask.point;
        assert_eq!(Some(&ask.subject), subjects.get(&point), "{point:?}");
        assert_eq!(Some(&ask.can), declared.get(&point), "{point:?}");
        assert_eq!((ask.through, ask.at), (Through::Hook, start()));
        assert_eq!((ask.node, ask.harness), (node(), Some(harness())));
        let worker = matches!(point, Point::WorkerAboutToStart | Point::WorkerStopped);
        let agent = if worker {
            the_worker_agent()
        } else {
            tree.agent
        };
        assert_eq!(
            (ask.run, ask.agent, ask.session, ask.turn),
            (
                Some(tree.run),
                Some(agent),
                Some(tree.session),
                Some(the_turn())
            ),
            "{point:?}"
        );
        assert!(points.insert(point), "{point:?} asks once");
    }
    assert_eq!(points, declared.keys().copied().collect::<BTreeSet<_>>());
}

/// The version stated beside a hook changes the token, the warning and the ask, and no event: a
/// tested one gives the token, another the warning that names it, and none the warning of none.
/// Only the tested one asks.
#[test]
fn only_a_tested_version_asks_and_the_events_are_the_same_under_each() {
    let (tested, untested) = (
        a_tested_version(),
        HarnessVersion::from_reported("2.1.345").expect("a version"),
    );
    for input in one_of_each() {
        let none = observed_stated(&input, None);
        assert_eq!(none.warnings, [Warning::NoVersion]);
        assert!(none.ask.is_none() && none.tested.is_none(), "{input}");
        let other = observed_stated(&input, Some(&untested));
        assert_eq!(other.warnings, [Warning::Untested(untested.clone())]);
        assert!(other.ask.is_none() && other.tested.is_none(), "{input}");
        let steered = observed_stated(&input, Some(&tested));
        assert!(steered.warnings.is_empty(), "{input}");
        assert_eq!(steered.tested.as_ref().map(Tested::version), Some(&tested));
        assert_eq!(steered.events, none.events);
        assert_eq!(other.events, none.events);
    }
}

/// A prompt that the harness submits as the notice of a task was typed by nobody. A call inside a
/// worker is asked as the worker's.
#[test]
fn an_ask_says_who_typed_a_prompt_and_which_agent_makes_a_call() {
    let notice = format!("{TASK_NOTIFICATION}The build ended.</task-notification>");
    let ask = asked(&prompt_submit(&notice)).expect("a prompt asks");
    let nobody = Subject::Prompt {
        text: notice,
        typed: Typed::Nobody,
    };
    assert_eq!(ask.subject, nobody);
    let ask = asked(&inside_the_worker(pre_tool_use("Bash"))).expect("a call asks");
    assert_eq!(ask.agent, Some(the_worker_agent()));
}

/// What is missing from an input or has another form costs that part of the ask, and never the
/// ask, so that a rule that needs no such part still decides. A call of no tool that reads, and
/// the stop of an agent that the harness runs for itself, ask nothing.
#[test]
fn an_input_that_misses_a_part_still_asks() {
    for input in [
        without(pre_tool_use("Bash"), &["tool_input"]),
        with(pre_tool_use("Bash"), &[("tool_input", Value::Null)]),
    ] {
        let ask = asked(&input).expect("the call asks");
        let Subject::ToolCall { tool, input, .. } = ask.subject else {
            panic!("a call: {:?}", ask.subject);
        };
        assert_eq!((tool, input.get()), (external("Bash"), "null"));
    }
    let odd = with(prompt_submit(""), &[("prompt", json!({"text": "Go."}))]);
    let ask = asked(&odd).expect("the prompt asks");
    assert!(matches!(ask.subject, Subject::Prompt { text, .. } if text.is_empty()));
    let ask = asked(&without(pre_tool_use("Bash"), &["prompt_id"])).expect("the call asks");
    assert_eq!(ask.turn, None, "the input names no turn");
    assert!(asked(&without(pre_tool_use("Bash"), &["tool_name"])).is_none());
    let own = with(subagent_stop(), &[("agent_type", json!(""))]);
    assert!(asked(&own).is_none(), "an agent of the harness's own");
}

/// The handler of a hook reads from the body and the stated version alone the point and the token
/// that observing them gives, at each point that the declaration names and at no other.
#[test]
fn the_handler_reads_the_point_and_the_token_that_observing_gives() {
    let adapter = ClaudeCode::observing();
    let untested = HarnessVersion::from_reported("2.1.345").expect("a version");
    let mut points = BTreeSet::new();
    for input in one_of_each() {
        for stated in [None, Some(&untested), Some(&a_tested_version())] {
            let hooked = adapter.hooked(&bytes(&input), stated);
            let observed = observed_stated(&input, stated);
            if let Some(ask) = &observed.ask {
                assert_eq!(hooked.as_ref().map(|(point, _)| *point), Some(ask.point));
            }
            if let Some((point, token)) = hooked {
                assert_eq!(token, observed.tested, "{point:?}");
                points.insert(point);
            }
        }
    }
    assert_eq!(
        points,
        declaration()
            .points
            .keys()
            .copied()
            .collect::<BTreeSet<_>>()
    );
    for body in [&b"not a hook"[..], &bytes(&common("Notification"))] {
        assert_eq!(adapter.hooked(body, Some(&a_tested_version())), None);
    }
}

/// The adapter answers a hook of a tested version in the form of the harness, and one with no
/// token with nothing.
#[test]
fn the_adapter_answers_a_hook_of_a_tested_version_alone() {
    let adapter = ClaudeCode::observing();
    let token = observed_stated(&pre_tool_use("Bash"), Some(&a_tested_version())).tested;
    assert!(token.is_some());
    let refusal = Answer {
        go: Go::Refused {
            by: "no-bash".parse().expect("a name of a rule"),
            reason: "not in this session".to_owned(),
        },
        ..Answer::go_on()
    };
    let point = Point::ToolAboutToRun;
    let reply = adapter.reply(point, &refusal, token.as_ref());
    let reply: Value = serde_json::from_slice(&reply).expect("the reply is JSON");
    assert_eq!(
        reply,
        json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": "not in this session",
        }})
    );
    assert!(adapter.reply(point, &refusal, None).is_empty());
}

/// Every text of an input but the name of its point, by its path as `serde_json` points to it.
fn texts_of(value: &Value, at: &str) -> Vec<String> {
    match value {
        Value::String(_) if at != "/hook_event_name" => vec![at.to_owned()],
        Value::Array(values) => (values.iter().enumerate())
            .flat_map(|(index, value)| texts_of(value, &format!("{at}/{index}")))
            .collect(),
        Value::Object(fields) => (fields.iter())
            .flat_map(|(key, value)| texts_of(value, &format!("{at}/{key}")))
            .collect(),
        _ => Vec::new(),
    }
}

/// Half of a character, which JavaScript writes where it cut a text, is read as U+FFFD wherever it
/// stands: each text of an input of each point gives what the same text with that sign gives. Only
/// what a rule judges of a call or a result keeps the half as the harness wrote it.
#[test]
fn half_a_character_in_any_text_of_an_input_is_read_as_the_sign_of_a_lost_one() {
    let version = a_tested_version();
    let observe = |input: &[u8]| {
        let (clock, entropy) = (SimulatedClock::new(start()), SeededEntropy::new(7));
        let cx = Cx::new(node(), &clock, &entropy, &Nothing);
        let input = Input::new(&Source::Hook, input).with_stated(Some(&version));
        (ClaudeCode::observing().observe(input, &cx)).expect("the adapter reads a hook")
    };
    let mut texts = 0;
    for input in one_of_each() {
        for place in texts_of(&input, "") {
            let mut whole = input.clone();
            let text = whole.pointer_mut(&place).expect("a text of the input");
            *text = json!(format!("{}\u{fffd}", text.as_str().expect("a text")));
            let whole = String::from_utf8(bytes(&whole)).expect("JSON");
            let half = whole.replace('\u{fffd}', "\\ud83d");
            assert!(serde_json::from_str::<Value>(&half).is_err(), "{half}");
            let (whole, mut half) = (observe(whole.as_bytes()), observe(half.as_bytes()));
            for asked in &mut half.asked {
                asked.words = asked.words.replace("\\ud83d", "\u{fffd}");
            }
            if let Some(ask) = &mut half.ask {
                match &mut ask.subject {
                    Subject::ToolCall { input: said, .. }
                    | Subject::ToolResult { output: said, .. }
                    | Subject::Spawn { input: said, .. } => {
                        *said = raw(&said.get().replace("\\ud83d", "\u{fffd}"));
                    }
                    _ => {}
                }
            }
            let point = &input["hook_event_name"];
            assert!(!half.skipped.contains(&NOT_A_HOOK), "{point} {place}");
            assert_eq!(format!("{half:?}"), format!("{whole:?}"), "{point} {place}");
            texts += 1;
        }
    }
    assert!(texts > 100, "the inputs hold {texts} texts");
}

/// What a rule and the person see of an input with half of a character in it.
#[test]
fn an_input_with_half_a_character_asks_with_what_reads_of_it() {
    let half = |input: &Value| {
        let (clock, entropy) = (SimulatedClock::new(start()), SeededEntropy::new(7));
        let cx = Cx::new(node(), &clock, &entropy, &Nothing);
        let input = String::from_utf8(bytes(input)).expect("JSON");
        let input = input.replace("HALF", "\\ud83d");
        let version = a_tested_version();
        let input = Input::new(&Source::Hook, input.as_bytes()).with_stated(Some(&version));
        (ClaudeCode::observing().observe(input, &cx)).expect("the adapter reads a hook")
    };
    let subject = |input: &Value| half(input).ask.expect("the input asks").subject;
    let Subject::Prompt { text, typed } = subject(&prompt_submit("Deliver it. HALF")) else {
        panic!("a prompt");
    };
    assert_eq!(
        (text.as_str(), typed),
        ("Deliver it. \u{fffd}", Typed::Person)
    );
    let Subject::ToolCall { tool, .. } = subject(&pre_tool_use("BashHALF")) else {
        panic!("a call");
    };
    assert_eq!(tool, external("Bash\u{fffd}"));
    let path = json!({"file_path": "/work/shop/HALF.md"});
    let read = with(pre_tool_use("Read"), &[("tool_input", path)]);
    let Subject::ToolCall { input, .. } = subject(&read) else {
        panic!("a call");
    };
    assert_eq!(input.get(), r#"{"file_path":"/work/shop/\ud83d.md"}"#);
    // The person decides on the call as the harness wrote it: half of a character stays the escape,
    // and is told from the sign of a lost one that the agent wrote.
    for (path, words) in [
        ("/work/HALF.md", r#"{"file_path":"/work/\ud83d.md"}"#),
        ("/work/\u{fffd}.md", "{\"file_path\":\"/work/\u{fffd}.md\"}"),
    ] {
        let path = json!({ "file_path": path });
        let request = with(permission_request("Read"), &[("tool_input", path)]);
        let asked = half(&request).asked;
        let asked: Vec<&str> = asked.iter().map(|asked| asked.words.as_str()).collect();
        assert_eq!(asked, [words]);
    }
}
