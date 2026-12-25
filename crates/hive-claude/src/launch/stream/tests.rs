//! The tests of the stream of a launched session.

use hive_adapter::{
    Asked, Cx, Declaration, Input, Known, Observed, OpenCall, OpenRequest, Skipped, Standing, Tree,
    Warning,
};
use hive_core::account::Limit;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::{Data, EventId, EventKey, KindName, Source, permission, session, tool};
use hive_core::id::{
    AccountFingerprint, AgentId, ExternalId, NodeId, RANDOM_BYTES, ReportedName, RunId, SessionId,
    TurnId,
};
use hive_core::placement::AccountRef;
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use proptest::prelude::*;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::{
    ANOTHER_SESSION, MASKED, Masked, NO_CALL, NO_SESSION, NO_TYPE, NOT_A_LINE, NOT_OPEN, SPENT,
    Task, UNSEARCHED, Waiting, Waits, Worker, begun, init_version, is_work, limits, observe,
    observe_allowed, observe_begun, observe_named, spent, task, waits,
};
use crate::adapter::{declaration, harness};

const SESSION: &str = "5b1e9c2d-7a40-4f3e-9d61-0c8a2f4b7e15";
const FOLDER: &str = "/work/orchard";
const TESTED: &str = "2.1.347";
const CALL: &str = "toolu_01Orchard";
const PROMPT: &str = "4d2c8e1a-9b7f-4a63-8e05-1f3b6c9d2a47";
const START_MS: i64 = 1_790_000_000_000;

fn start() -> Timestamp {
    Timestamp::from_unix_millis(START_MS)
        .unwrap_or_else(|error| panic!("the start of the tests is a time: {error:?}"))
}

fn node() -> NodeId {
    NodeId::new(start(), [7; RANDOM_BYTES])
}

fn external(text: &str) -> ExternalId {
    ExternalId::from_reported(text).unwrap_or_else(|error| panic!("{text} is an id: {error:?}"))
}

fn session_id() -> SessionId {
    SessionId::derived(&harness(), None, &external(SESSION))
}

fn tree() -> Tree {
    Tree::new(
        RunId::new(start(), [1; RANDOM_BYTES]),
        AgentId::new(start(), [2; RANDOM_BYTES]),
        session_id(),
    )
}

fn turn() -> TurnId {
    TurnId::derived(session_id(), &external(PROMPT))
}

/// The harness's id of a call that a worker in the session made.
const OF_THE_WORKER: &str = "toolu_of_the_worker";

/// The worker in the session.
fn worker() -> AgentId {
    AgentId::worker(session_id(), &external("a worker"))
}

/// Hive launched the session of the tests, in [`tree`], holds its start where `started` says, and
/// holds open the calls of `calls`, by their harness's id and tool, each of the session's agent but
/// [`OF_THE_WORKER`].
struct Launched {
    started: bool,
    calls: Vec<(&'static str, &'static str)>,
    /// The account that Hive gave the session, where it knows one.
    account: Option<AccountRef>,
    /// The tools of the requests that stand, of the session's agent at the turn of the tests.
    requests: Vec<&'static str>,
}

impl Launched {
    fn new() -> Self {
        Self {
            started: false,
            calls: Vec::new(),
            account: None,
            requests: Vec::new(),
        }
    }

    fn holding(calls: Vec<(&'static str, &'static str)>) -> Self {
        Self {
            started: true,
            calls,
            account: None,
            requests: Vec::new(),
        }
    }

    /// As [`Launched::holding`], with requests of these tools standing, as the hook
    /// `PermissionRequest` opens them.
    fn asking(calls: Vec<(&'static str, &'static str)>, requests: Vec<&'static str>) -> Self {
        Self {
            started: true,
            calls,
            account: None,
            requests,
        }
    }
}

impl Known for Launched {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        (harness_id.as_str() == SESSION).then(tree)
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        self.started && session == session_id()
    }

    fn account(&self, session: SessionId) -> Option<AccountRef> {
        self.account.clone().filter(|_| session == session_id())
    }

    fn standing(&self, session: SessionId) -> Standing {
        if session != session_id() {
            return Standing::default();
        }
        let calls = self
            .calls
            .iter()
            .map(|(id, tool)| {
                let agent = if *id == OF_THE_WORKER {
                    worker()
                } else {
                    tree().agent
                };
                OpenCall::new(Some(external(id)), external(tool), agent, turn())
            })
            .collect();
        let requests = self
            .requests
            .iter()
            .map(|tool| OpenRequest::new(external(tool), tree().agent, turn()))
            .collect();
        Standing::new(calls, requests)
    }
}

/// What the stream makes of a line of the session of the tests, with this version stated beside it.
fn observed_with(line: &[u8], known: &dyn Known, stated: Option<&str>) -> Observed {
    observed_as(&declaration(), line, known, stated)
}

/// As [`observed_with`], under another declaration.
fn observed_as(
    declaration: &Declaration,
    line: &[u8],
    known: &dyn Known,
    stated: Option<&str>,
) -> Observed {
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, known);
    let stated = stated.map(|text| {
        hive_adapter::HarnessVersion::from_reported(text)
            .unwrap_or_else(|error| panic!("{text} is a version: {error:?}"))
    });
    let input = Input::new(&Source::LaunchStream, line).with_stated(stated.as_ref());
    observe(declaration, input, &external(SESSION), &cx)
}

/// A line that the adapter is handed with no launch is of the session that it names. One that names
/// none is skipped and says so, with the token of its version, and gives no event.
#[test]
fn a_line_read_with_no_launch_is_of_the_session_that_it_names() {
    let known = Launched::holding(vec![]);
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &known);
    let stated = hive_adapter::HarnessVersion::from_reported(TESTED).expect("a version");
    let named = |line: &Value| {
        let line = bytes(line);
        let input = Input::new(&Source::LaunchStream, &line).with_stated(Some(&stated));
        observe_named(&declaration(), input, &cx)
    };
    let mut line = init(TESTED);
    assert_eq!(named(&line).skipped, []);
    assert_eq!(named(&line).seen.len(), 1);
    line.as_object_mut()
        .expect("an object")
        .remove("session_id");
    let observed = named(&line);
    assert_eq!(observed.skipped, [NO_SESSION]);
    assert_eq!(observed.events, []);
    assert!(observed.seen.is_empty());
    assert!(
        observed.tested.is_some(),
        "the token of the version is lost"
    );
}

/// The line in which the harness says what became of the command `id`, as release 2.1.354 writes it.
fn lifecycle(id: &str, state: &str) -> Value {
    json!({ "type": "command_lifecycle", "command_uuid": id, "state": state,
        "written_at": "2030-01-01T00:00:00.000Z", "session_id": SESSION })
}

/// A line of the harness names the command that it takes up now. No line of another state or another type
/// does, and none whose id does not read.
#[test]
fn the_line_of_a_command_that_begins_names_it_and_no_other_does() {
    let id = "5ede7d82-cbd1-4e6b-9fc9-cc56c499ae38";
    assert_eq!(begun(&bytes(&lifecycle(id, "started"))), Some(external(id)));
    for state in ["queued", "completed", "cancelled", "Started"] {
        assert_eq!(begun(&bytes(&lifecycle(id, state))), None, "{state}");
    }
    let mut unnamed = lifecycle(id, "started");
    unnamed["command_uuid"] = Value::Null;
    let mut other = lifecycle(id, "started");
    other["type"] = json!("user");
    for line in [unnamed, other, lifecycle("", "started"), init(TESTED)] {
        assert_eq!(begun(&bytes(&line)), None, "{line}");
    }
    assert_eq!(begun(b"no line"), None);
}

/// A prompt that the harness takes up reached the session: one event of the session, at no turn, under the
/// prompt's own id, so that a line which is read again gives the same event. Read as any line, it gives none.
#[test]
fn a_prompt_that_the_harness_takes_up_reached_its_session() {
    let known = Launched::holding(vec![]);
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &known);
    let stated = hive_adapter::HarnessVersion::from_reported(TESTED).expect("a version");
    let line = lifecycle("prompt-1", "started");
    let reached = || {
        let line = bytes(&line);
        let input = Input::new(&Source::LaunchStream, &line).with_stated(Some(&stated));
        observe_begun(
            &declaration(),
            input,
            &external(SESSION),
            &external("prompt-1"),
            &cx,
        )
    };
    let said = reached();
    assert!(said.tested.is_some() && said.skipped.is_empty());
    let [event] = &said.events[..] else {
        panic!("one event: {:?}", said.events);
    };
    let harness_id = external("prompt-1");
    assert_eq!(event.data, session::PromptReached { harness_id }.into());
    assert_eq!((event.session, event.turn), (Some(session_id()), None));
    assert_eq!(
        (event.agent, event.run),
        (Some(tree().agent), Some(tree().run))
    );
    assert_eq!(event.source, Source::LaunchStream);
    clock.advance(hive_core::time::Duration::from_millis(5).expect("a time"));
    assert_eq!(reached().events[0].id, event.id, "read again");
    let any = observed(&line, &known);
    assert_eq!(any.events, []);
    assert_eq!(any.skipped.len(), 1);
}

/// A yes that the session was given is the decision of its call: one event under the id that the hook of the
/// end of the call derives, at the agent and the turn of the call, however often it is said. A call that Hive
/// does not hold open gives none.
#[test]
fn a_yes_that_the_session_was_given_decides_the_call_that_waited() {
    let known = Launched::holding(vec![
        ("another", "Read"),
        (OF_THE_WORKER, "Bash"),
        (CALL, "Bash"),
    ]);
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &known);
    let declared = declaration();
    let version = hive_adapter::HarnessVersion::from_reported(TESTED).expect("a version");
    let tested = declared.tested(&version).expect("a tested version");
    let allowed =
        |call: &str| observe_allowed(&declared, &tested, &external(SESSION), &external(call), &cx);
    let said = allowed(CALL);
    let [event] = &said.events[..] else {
        panic!("one event: {:?}", said.events);
    };
    let decided = permission::Decided {
        harness_id: Some(external(CALL)),
        tool: external("Bash"),
        verdict: permission::PermissionVerdict::Allow,
    };
    assert_eq!(event.data, decided.into());
    let key = EventKey {
        session: session_id(),
        kind: KindName::of::<permission::Decided>(),
        harness_id: external(CALL),
    };
    assert_eq!(event.id, EventId::derived(&key));
    assert_eq!(
        (event.session, event.turn),
        (Some(session_id()), Some(turn()))
    );
    assert_eq!(
        (event.agent, event.run),
        (Some(tree().agent), Some(tree().run))
    );
    assert_eq!(event.source, Source::LaunchStream);
    assert!(said.tested.is_some() && said.skipped.is_empty() && said.warnings.is_empty());
    clock.advance(hive_core::time::Duration::from_millis(5).expect("a time"));
    assert_eq!(allowed(CALL).events[0].id, event.id, "said again");
    assert_eq!(allowed("a call that ended").events, []);
    let of_the_worker = allowed(OF_THE_WORKER).events;
    let agents: Vec<_> = of_the_worker.iter().map(|event| event.agent).collect();
    assert_eq!(
        agents,
        [Some(worker())],
        "the call of a worker is decided at the worker"
    );
}

fn observed(line: &Value, known: &dyn Known) -> Observed {
    observed_with(&bytes(line), known, Some(TESTED))
}

fn bytes(line: &Value) -> Vec<u8> {
    serde_json::to_vec(line).unwrap_or_else(|error| panic!("a line of the tests is JSON: {error}"))
}

fn raw(text: &str) -> Box<RawValue> {
    RawValue::from_string(text.to_owned()).expect("a value of JSON")
}

fn init(version: &str) -> Value {
    json!({
        "type": "system",
        "subtype": "init",
        "cwd": FOLDER,
        "session_id": SESSION,
        "tools": ["Bash", "Read", "Bash", "mcp__notes__find"],
        "mcp_servers": [{ "name": "notes", "status": "connected" }],
        "model": "claude-orchard-1",
        "permissionMode": "default",
        "apiKeySource": "none",
        "claude_code_version": version,
        "skills": ["tidy"],
        "uuid": "8c3f1d2e-6a5b-4c7d-9e8f-0a1b2c3d4e5f",
    })
}

fn asked(tool: &str, id: &str) -> Value {
    json!({
        "type": "control_request",
        "request_id": "2a7e4c1b-3d9f-4b8a-a6c5-7e1d0f2b9c38",
        "request": {
            "subtype": "can_use_tool",
            "tool_name": tool,
            "input": { "command": "ls" },
            "permission_suggestions": [],
            "tool_use_id": id,
        },
    })
}

fn denied(tool: &str, id: &str) -> Value {
    json!({
        "type": "system",
        "subtype": "permission_denied",
        "session_id": SESSION,
        "tool_name": tool,
        "tool_use_id": id,
    })
}

/// The data of each event, in order.
fn data(observed: &Observed) -> Vec<&Data> {
    observed.events.iter().map(|event| &event.data).collect()
}

/// What the hooks make of a body, for the session of the tests, with what Hive holds.
fn hooked(body: &Value, known: &dyn Known) -> Observed {
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, known);
    crate::hooks::observe(&declaration(), &bytes(body), &cx)
}

#[test]
fn an_init_starts_the_session_under_the_id_that_the_hook_derives() {
    let known = Launched::new();
    let stream = observed(&init(TESTED), &known);
    let hook = hooked(
        &json!({
            "hook_event_name": "SessionStart",
            "session_id": SESSION,
            "cwd": FOLDER,
            "source": "startup",
        }),
        &known,
    );
    let start = |observed: &Observed| -> EventId {
        observed
            .events
            .iter()
            .find(|event| matches!(&event.data, Data::SessionStarted(_)))
            .map(|event| event.id)
            .unwrap_or_else(|| panic!("a start in {observed:?}"))
    };
    assert_eq!(start(&stream), start(&hook));
    assert!(
        stream
            .events
            .iter()
            .all(|event| event.source == Source::LaunchStream
                && event.session == Some(session_id())
                && event.run == Some(tree().run)),
        "{stream:?}"
    );
    assert_eq!(stream.skipped, []);
    let seen = stream
        .seen
        .first()
        .unwrap_or_else(|| panic!("a session seen"));
    assert_eq!(seen.session, session_id());
    assert!(seen.folder.is_some(), "the folder of the init is seen");
}

#[test]
fn an_init_reports_the_model_and_what_the_session_was_given() {
    let observed = observed(&init(TESTED), &Launched::new());
    let [
        Data::SessionStarted(_),
        Data::SessionReported(reported),
        Data::SessionGiven(given),
    ] = data(&observed)[..]
    else {
        panic!("a start and its two reports: {observed:?}");
    };
    let session::ReportOn::Started { model, .. } = &reported.on;
    assert!(model.is_some(), "the model of the init");
    let session::GivenOn::Started {
        tools,
        servers,
        skills,
        permission_mode,
    } = &given.on;
    let names = |list: &Option<Vec<ExternalId>>| -> Vec<String> {
        list.iter()
            .flatten()
            .map(|name| name.as_str().to_owned())
            .collect()
    };
    assert_eq!(names(tools), ["Bash", "Read", "mcp__notes__find"]);
    assert_eq!(names(servers), ["notes"]);
    assert_eq!(names(skills), ["tidy"]);
    assert_eq!(
        permission_mode.as_ref().map(ExternalId::as_str),
        Some("default")
    );
}

#[test]
fn an_init_of_a_session_whose_start_hive_holds_only_reports() {
    let observed = observed(&init(TESTED), &Launched::holding(Vec::new()));
    assert!(
        matches!(
            data(&observed)[..],
            [Data::SessionReported(_), Data::SessionGiven(_)]
        ),
        "{observed:?}"
    );
}

#[test]
fn an_init_taken_again_gives_the_same_events() {
    let known = Launched::new();
    let first = observed(&init(TESTED), &known);
    let again = observed(&init(TESTED), &known);
    let ids = |observed: &Observed| -> Vec<EventId> {
        observed.events.iter().map(|event| event.id).collect()
    };
    assert_eq!(ids(&first), ids(&again));
}

#[test]
fn a_tested_init_gives_the_token_of_its_version() {
    let observed = observed_with(&bytes(&init(TESTED)), &Launched::new(), None);
    let tested = observed
        .tested
        .clone()
        .unwrap_or_else(|| panic!("a token: {observed:?}"));
    assert_eq!(tested.version().to_string(), TESTED);
    assert_eq!(observed.warnings, []);
}

#[test]
fn an_untested_init_gives_a_warning_and_no_token() {
    // The init names its own version, which stands above the one stated beside the line.
    let observed = observed_with(&bytes(&init("2.0.1")), &Launched::new(), Some(TESTED));
    assert!(observed.tested.is_none());
    assert!(
        matches!(observed.warnings[..], [Warning::Untested(_)]),
        "{observed:?}"
    );
}

#[test]
fn a_line_with_no_version_stated_gives_no_token() {
    let observed = observed_with(&bytes(&asked("Bash", CALL)), &Launched::new(), None);
    assert!(observed.tested.is_none());
    assert_eq!(observed.warnings, [Warning::NoVersion]);
}

#[test]
fn the_version_of_a_session_is_read_from_its_own_init_alone() {
    let session = external(SESSION);
    let named = |line: &Value| {
        init_version(&bytes(line), &session)
            .map(|version| version.map(|version| version.to_string()))
    };
    assert_eq!(named(&init("2.0.1")), Some(Some("2.0.1".to_owned())));
    let mut unnamed = init("2.0.1");
    unnamed["session_id"] = Value::Null;
    assert_eq!(named(&unnamed), Some(Some("2.0.1".to_owned())));
    assert_eq!(named(&init("not a version")), Some(None));
    let mut other = init("2.0.1");
    other["session_id"] = json!("0f9e8d7c-6b5a-4938-8271-605f4e3d2c1b");
    assert_eq!(named(&other), None);
    let ended = json!({ "type": "result", "subtype": "success", "session_id": SESSION });
    assert_eq!(named(&ended), None);
    assert_eq!(init_version(b"not a line", &session), None);
}

/// The first line of a session and what the harness writes of itself say nothing of a turn. A line that does not read may
/// be of one.
#[test]
fn a_line_of_a_turn_says_that_the_session_works() {
    let of = |kind: &str| json!({ "type": kind, "session_id": SESSION });
    let asks = |what: &str| json!({ "type": "control_request", "request_id": "1", "request": { "subtype": what } });
    for (line, works) in [
        (bytes(&init("2.0.1")), false),
        (bytes(&of("rate_limit_event")), false),
        (bytes(&asks("hook_callback")), false),
        (b"".to_vec(), false),
        (b"  \r".to_vec(), false),
        (bytes(&of("user")), true),
        (bytes(&of("assistant")), true),
        (bytes(&of("result")), true),
        (bytes(&asks("can_use_tool")), true),
        (br#"{"type":"assis"#.to_vec(), true),
    ] {
        let text = String::from_utf8_lossy(&line);
        assert_eq!(is_work(&line), works, "{text}");
    }
}

#[test]
fn a_line_gives_the_token_of_the_version_stated_beside_it() {
    let line = json!({ "type": "result", "subtype": "success", "session_id": SESSION });
    let observed = observed(&line, &Launched::new());
    assert!(observed.tested.is_some(), "{observed:?}");
}

#[test]
fn a_request_of_a_call_that_stands_is_keyed_by_the_call_at_its_turn() {
    let observed = observed(
        &asked("Bash", CALL),
        &Launched::holding(vec![(CALL, "Bash")]),
    );
    let [event] = &observed.events[..] else {
        panic!("one request: {observed:?}");
    };
    let Data::PermissionRequested(requested) = &event.data else {
        panic!("a request: {event:?}");
    };
    assert_eq!(
        requested.harness_id.as_ref().map(ExternalId::as_str),
        Some(CALL)
    );
    assert_eq!(requested.tool.as_str(), "Bash");
    assert!(requested.class.is_some(), "Bash has a class");
    assert_eq!(event.turn, Some(turn()));
    assert_eq!(event.agent, Some(tree().agent));
    let again = self::observed(
        &asked("Bash", CALL),
        &Launched::holding(vec![(CALL, "Bash")]),
    );
    assert_eq!(
        again.events[0].id, event.id,
        "a request taken again is the same"
    );
    let _: &permission::Requested = requested;
}

/// T130 as amended: in a session that Hive launched, the stream always opens its request under the
/// id that the call's `tool_use_id` derives, whatever request of the hook `PermissionRequest`
/// stands. A request of the hook that names no call is never joined to a call by its tool or its
/// turn: not where it is of the call's tool and the call stands alone, not where it is of another
/// tool, and not where another call of the tool stands.
#[test]
fn the_stream_opens_its_request_under_its_call_whatever_request_of_the_hook_stands() {
    let alone = observed(
        &asked("Bash", CALL),
        &Launched::holding(vec![(CALL, "Bash")]),
    );
    let [keyed] = &alone.events[..] else {
        panic!("one request: {alone:?}");
    };
    for known in [
        Launched::asking(vec![(CALL, "Bash"), ("toolu_01Read", "Read")], vec!["Bash"]),
        Launched::asking(vec![(CALL, "Bash")], vec!["Read"]),
        Launched::asking(
            vec![(CALL, "Bash"), ("toolu_01Other", "Bash")],
            vec!["Bash"],
        ),
    ] {
        let observed = observed(&asked("Bash", CALL), &known);
        let [event] = &observed.events[..] else {
            panic!("the stream opens its request: {observed:?}");
        };
        assert!(
            matches!(&event.data, Data::PermissionRequested(requested)
                if requested.harness_id.as_ref().map(ExternalId::as_str) == Some(CALL)),
            "{event:?}"
        );
        assert_eq!(event.id, keyed.id, "under the id that the call derives");
        assert_eq!(observed.skipped, []);
        assert!(observed.tested.is_some(), "{observed:?}");
    }
}

#[test]
fn a_request_of_a_call_that_hive_does_not_hold_open_gives_nothing() {
    for known in [
        Launched::holding(Vec::new()),
        Launched::holding(vec![("toolu_01Other", "Bash")]),
        Launched::holding(vec![(CALL, "Read")]),
    ] {
        let observed = observed(&asked("Bash", CALL), &known);
        assert_eq!(observed.events, []);
        assert_eq!(observed.skipped, [NOT_OPEN]);
    }
}

#[test]
fn a_request_that_names_no_call_gives_nothing() {
    let mut line = asked("Bash", CALL);
    line["request"]
        .as_object_mut()
        .map(|request| request.remove("tool_use_id"));
    let observed = observed(&line, &Launched::holding(vec![(CALL, "Bash")]));
    assert_eq!(observed.events, []);
    assert_eq!(observed.skipped, [NO_CALL]);
}

#[test]
fn a_denial_gives_the_events_of_the_hook_under_their_ids() {
    let known = Launched::holding(vec![(CALL, "Bash")]);
    let stream = observed(&denied("Bash", CALL), &known);
    let hook = hooked(
        &json!({
            "hook_event_name": "PermissionDenied",
            "session_id": SESSION,
            "cwd": FOLDER,
            "prompt_id": PROMPT,
            "tool_name": "Bash",
            "tool_use_id": CALL,
        }),
        &known,
    );
    let ids = |observed: &Observed| -> Vec<EventId> {
        observed.events.iter().map(|event| event.id).collect()
    };
    assert_eq!(ids(&stream), ids(&hook), "{stream:?} {hook:?}");
    let [
        Data::PermissionDecided(decided),
        Data::ToolFinished(finished),
    ] = data(&stream)[..]
    else {
        panic!("a decision and an end: {stream:?}");
    };
    assert_eq!(decided.verdict, permission::PermissionVerdict::Deny);
    assert_eq!(finished.outcome, tool::ToolOutcome::Refused);
}

#[test]
fn a_line_of_another_session_gives_nothing() {
    let mut line = init(TESTED);
    line["session_id"] = json!("9e8d7c6b-5a49-4382-a1b0-c9d8e7f6a5b4");
    let observed = observed(&line, &Launched::new());
    assert_eq!(observed.events, []);
    assert_eq!(observed.skipped, [ANOTHER_SESSION]);
}

#[test]
fn a_line_that_is_not_json_is_skipped() {
    let observed = observed_with(b"{\"type\": \"system\"", &Launched::new(), Some(TESTED));
    assert_eq!(observed.events, []);
    assert_eq!(observed.skipped, [NOT_A_LINE]);
    assert!(observed.tested.is_some(), "the stated version stands");
}

#[test]
fn the_lines_that_the_hooks_say_give_no_event_and_are_named_as_not_read() {
    let known = Launched::holding(vec![(CALL, "Bash")]);
    for (line, name) in [
        (
            json!({ "type": "assistant", "session_id": SESSION, "parent_tool_use_id": null,
            "message": { "id": "msg_01", "content": [{ "type": "tool_use", "id": CALL, "name": "Bash" }] } }),
            "assistant",
        ),
        (
            json!({ "type": "user", "session_id": SESSION, "parent_tool_use_id": null,
            "message": { "content": [{ "type": "tool_result", "tool_use_id": CALL }] } }),
            "user",
        ),
        (
            json!({ "type": "result", "subtype": "success", "session_id": SESSION }),
            "result/success",
        ),
        (
            json!({ "type": "control_response", "response": { "subtype": "success" } }),
            "control_response",
        ),
        (
            json!({ "type": "control_response", "response": { "subtype": "error", "request_id": "r2", "error": "no turn" } }),
            "control_response/error",
        ),
        (
            json!({ "type": "system", "subtype": "compact_boundary", "session_id": SESSION }),
            "system/compact_boundary",
        ),
        (
            json!({ "type": "control_request", "request_id": "r1", "request": { "subtype": "hook_callback" } }),
            "control_request/hook_callback",
        ),
        (
            json!({ "type": "a_type_of_a_later_release" }),
            "a_type_of_a_later_release",
        ),
        (
            json!({ "type": "result", "subtype": "success", "session_id": SESSION }),
            "result/success",
        ),
        (
            json!({ "type": "result", "subtype": "error_max_budget_usd", "is_error": true, "session_id": SESSION }),
            SPENT,
        ),
    ] {
        let observed = observed(&line, &known);
        assert_eq!(observed.events, [], "{line}");
        assert_eq!(spent(&observed), name == SPENT, "{line}");
        let point = ReportedName::from_reported(name).expect("a name");
        assert_eq!(
            observed.skipped,
            [Skipped::PointNotRead { point }],
            "{line}"
        );
    }
    let nameless = observed(&json!({ "type": " " }), &known);
    assert_eq!(nameless.skipped, [NO_TYPE]);
}

/// A worker begins by the line of its start alone, and was killed by either of the two lines that say so. Whether
/// what was stopped was a worker no line of an end says, so alone it gives no event.
#[test]
fn a_line_says_that_a_worker_began_or_that_something_was_killed() {
    let began = Some(Task::Worker(external("a11")));
    let killed = Some(Task::Stopped(external("a11")));
    let line = |subtype: &str, own: Value| {
        let mut line = json!({
            "type": "system", "subtype": subtype, "task_id": "a11", "session_id": SESSION,
        });
        for (key, value) in own.as_object().expect("an object") {
            line[key.as_str()] = value.clone();
        }
        line
    };
    let worker = json!({ "task_type": "local_agent" });
    for (told, says) in [
        (line("task_started", worker.clone()), began),
        (
            line("task_started", json!({ "task_type": "local_bash" })),
            None,
        ),
        (line("task_started", json!({})), None),
        (line("task_progress", worker), None),
        (
            line("task_notification", json!({ "status": "stopped" })),
            killed.clone(),
        ),
        (
            line("task_notification", json!({ "status": "completed" })),
            None,
        ),
        (
            line("task_updated", json!({ "patch": { "status": "killed" } })),
            killed,
        ),
        (
            line(
                "task_updated",
                json!({ "patch": { "status": "completed" } }),
            ),
            None,
        ),
        (line("task_updated", json!({ "patch": {} })), None),
        (line("task_updated", json!({ "status": "killed" })), None),
        (
            line(
                "task_notification",
                json!({ "status": "stopped", "task_id": "" }),
            ),
            None,
        ),
        (
            line(
                "task_notification",
                json!({ "status": "stopped", "task_id": 7 }),
            ),
            None,
        ),
        (
            line(
                "task_notification",
                json!({ "status": "stopped", "session_id": PROMPT }),
            ),
            None,
        ),
        (
            line(
                "task_notification",
                json!({ "status": "stopped", "type": "user" }),
            ),
            None,
        ),
        (json!({ "type": "system" }), None),
    ] {
        assert_eq!(task(&bytes(&told), &external(SESSION)), says, "{told}");
        assert_eq!(observed(&told, &Launched::new()).events, [], "{told}");
    }
    assert_eq!(task(b"no line", &external(SESSION)), None);
}

/// A limit in the stream is the account's that Hive gave the session, where the declaration names
/// the stream as its writer. Where Hive knows no account the line gives no event and no error, and
/// where another source is the writer the line is named as not read.
#[test]
fn a_limit_is_written_for_the_account_of_the_session_by_its_one_writer() {
    let account = AccountRef::Fingerprint {
        fingerprint: AccountFingerprint::try_from(String::from("3f9a0c12b7e4d561"))
            .unwrap_or_else(|error| panic!("a fingerprint: {error}")),
    };
    let line = bytes(&json!({
        "type": "rate_limit_event",
        "session_id": SESSION,
        "rate_limit_info": {
            "status": "allowed_warning",
            "rateLimitType": "five_hour",
            "resetsAt": START_MS / 1000 + 60,
            "utilization": 0.875,
        },
    }));
    let written_by = |source: Option<Source>| {
        let mut declared = declaration();
        let writers = &mut declared.writers.unkeyed;
        writers.remove(&KindName::of::<Limit>());
        writers.extend(source.map(|source| (KindName::of::<Limit>(), source)));
        declared
    };
    let known = |account: Option<AccountRef>| Launched {
        account,
        ..Launched::new()
    };
    let stream = written_by(Some(Source::LaunchStream));

    let placed = known(Some(account.clone()));
    let observed = observed_as(&stream, &line, &placed, Some(TESTED));
    assert_eq!(observed.skipped, []);
    let [event] = observed.events.as_slice() else {
        panic!("one reading: {observed:?}");
    };
    assert_eq!(event.source, Source::LaunchStream);
    assert_eq!((event.run, event.agent, event.session), (None, None, None));
    let Data::AccountLimitObserved(limit) = &event.data else {
        panic!("a limit: {event:?}");
    };
    assert_eq!(limit.account, account);
    assert_eq!(limit.used.parts(), 875_000);

    let observed = observed_as(&stream, &line, &known(None), Some(TESTED));
    assert_eq!(observed.events, []);
    assert_eq!(observed.skipped, [limits::NO_ACCOUNT]);

    for source in [None, Some(Source::StatusLine)] {
        let observed = observed_as(&written_by(source), &line, &placed, Some(TESTED));
        assert_eq!(observed.events, []);
        let point = ReportedName::from_reported("rate_limit_event")
            .unwrap_or_else(|| panic!("the type is a name"));
        assert_eq!(observed.skipped, [Skipped::PointNotRead { point }]);
    }
}

proptest! {
    #[test]
    fn any_bytes_are_read_or_skipped(line in proptest::collection::vec(any::<u8>(), 0..256)) {
        let observed = observed_with(&line, &Launched::holding(vec![(CALL, "Bash")]), Some(TESTED));
        prop_assert!(observed.tested.is_some());
        prop_assert!(observed.skipped.len() <= 1);
    }
}

#[test]
fn a_skip_names_what_it_could_not_read() {
    for skipped in [NOT_A_LINE, ANOTHER_SESSION, NOT_OPEN, NO_CALL, NO_TYPE] {
        let Skipped::Unreadable { what } = skipped else {
            panic!("an unreadable line: {skipped:?}");
        };
        assert!(what.starts_with("a "), "{what}");
    }
}

/// The words of a call go with its own request, as the very text that stands on the line: its spaces,
/// the order of its fields, a field that stands twice and half of a character. A line of a call that no yes could answer
/// gives none.
#[test]
fn the_words_of_a_call_go_with_its_request_as_they_stand_on_the_line() {
    let known = Launched::holding(vec![(CALL, "Bash")]);
    let observe_call = |line: &[u8]| observed_with(line, &known, Some(TESTED));
    let shown = r#"{ "file":"b", "command": "rm \u0061", "command":"ls \ud83d",  "n":1.0 }"#;
    let whole = String::from_utf8(bytes(&asked("Bash", CALL))).expect("a line of text");
    let line = whole.replace(r#"{"command":"ls"}"#, shown);
    assert_ne!(line, whole);
    let observed = observe_call(line.as_bytes());
    let request = observed
        .events
        .iter()
        .find(|event| matches!(event.data, Data::PermissionRequested(_)))
        .expect("the call asks")
        .id;
    assert_eq!(observed.asked, [Asked::new(request, shown.into())]);
    let Some(Waits::Asked(_, waiting)) = waits(line.as_bytes()) else {
        panic!("the call does not wait");
    };
    assert_eq!(
        waiting.input.get(),
        shown,
        "what is shown is not what waits"
    );
    let twice = line.replace(r#""input":"#, r#""input":{"command":"pwd"},"input":"#);
    for odd in [&twice, &whole.replace(r#"{"command":"ls"}"#, "null")] {
        let Some(Waits::Asked(_, waiting)) = waits(odd.as_bytes()) else {
            panic!("nobody hears that it waits: {odd}");
        };
        assert!(!waiting.whole, "{odd}");
        assert_eq!(observe_call(odd.as_bytes()).asked, [], "{odd}");
    }
}

/// A `can_use_tool` opens a request under the id of its call, with the id of the request and the
/// input that an answer names. One that lacks its id, its tool, its call or its input waits as well, and
/// is not whole, so that no answer goes to it: it holds what the line says of it.
#[test]
fn a_request_waits_under_its_call_with_its_id_and_its_input() {
    assert_eq!(
        waits(&bytes(&asked("Bash", CALL))),
        Some(Waits::Asked(
            CALL.into(),
            Waiting {
                worker: None,
                request: "2a7e4c1b-3d9f-4b8a-a6c5-7e1d0f2b9c38".into(),
                tool: "Bash".into(),
                input: raw(r#"{"command":"ls"}"#),
                whole: true,
                masked: None,
            }
        ))
    );
    for (says, masked) in [
        (json!(true), Masked::Secret),
        (json!(UNSEARCHED), Masked::Unsearched),
    ] {
        let mut line = asked("Bash", CALL);
        line[MASKED] = says;
        let Some(Waits::Asked(_, waiting)) = waits(&bytes(&line)) else {
            panic!("a request with something masked in it waits");
        };
        assert!(waiting.whole);
        assert_eq!(waiting.masked, Some(masked));
    }
    let mut odd = Vec::new();
    for field in [
        "/request_id",
        "/request/tool_name",
        "/request/tool_use_id",
        "/request/input",
    ] {
        let mut line = asked("Bash", CALL);
        let (at, name) = field.rsplit_once('/').unwrap();
        line.pointer_mut(if at.is_empty() { "" } else { at })
            .and_then(Value::as_object_mut)
            .unwrap()
            .remove(name);
        odd.push((field, line));
    }
    for (field, value) in [
        ("/request/input", Value::Null),
        ("/request_id", json!(7)),
        ("/request/tool_name", json!(7)),
        ("/request/tool_use_id", json!("")),
        ("/request/agent_id", json!(7)),
    ] {
        let mut line = asked("Bash", CALL);
        let (at, name) = field.rsplit_once('/').unwrap();
        line.pointer_mut(at).unwrap()[name] = value;
        odd.push((field, line));
    }
    for (field, line) in odd {
        let Some(Waits::Asked(call, waiting)) = waits(&bytes(&line)) else {
            panic!("{field}: nobody hears that it waits: {line}");
        };
        assert!(!waiting.whole && !waiting.names(&call), "{field}: {line}");
        let says: Value = serde_json::from_str(waiting.input.get()).unwrap();
        assert_eq!(says, line["request"], "{field}");
    }
    let mut other = asked("Bash", CALL);
    other["request"]["subtype"] = json!("interrupt");
    assert_eq!(waits(&bytes(&other)), None);
}

/// The line as JavaScript writes it where each `HALF` was cut to half of a character.
fn cut(line: &Value) -> Vec<u8> {
    let text = line.to_string();
    let half = text.replace("HALF", "\\ud83d");
    assert_ne!(half, text, "the line holds a half");
    assert!(serde_json::from_str::<Value>(&half).is_err(), "{half}");
    half.into_bytes()
}

/// Half of a character hides no request and no end of one, and stays in the input of the call.
#[test]
fn half_a_character_in_a_line_hides_nothing_of_what_waits() {
    let mut request = asked("Bash", CALL);
    request["request"]["input"] = json!({ "command": "ls # HALF" });
    request["request"]["description"] = json!("Lists HALF");
    let Some(Waits::Asked(call, waiting)) = waits(&cut(&request)) else {
        panic!("a request that waits");
    };
    assert_eq!(call, CALL);
    assert_eq!(waiting.input.get(), r#"{"command":"ls # \ud83d"}"#);
    // Nor does one in the name of the tool, which is read with the sign of a lost character.
    let Some(Waits::Asked(_, waiting)) = waits(&cut(&asked("mcp__one__HALF", CALL))) else {
        panic!("a request that waits");
    };
    assert_eq!(waiting.tool, "mcp__one__\u{fffd}");

    let ran = json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "text", "text": "HALF" },
        { "type": "tool_result", "tool_use_id": CALL, "content": "done HALF" },
    ] } });
    assert_eq!(waits(&cut(&ran)), Some(Waits::Closed(vec![CALL.into()])));
    let mut refused = denied("Bash", CALL);
    refused["message"] = json!("HALF");
    let closed = Some(Waits::Closed(vec![CALL.into()]));
    assert_eq!(waits(&cut(&refused)), closed);
    let result = json!({ "type": "result", "subtype": "success", "result": "Done HALF" });
    assert_eq!(waits(&cut(&result)), Some(Waits::Ended));
}

/// The input of a call goes on byte for byte, also one that no value of `serde_json` holds, and so
/// does a result beside which a call ends.
#[test]
fn a_request_waits_with_an_input_that_no_value_holds() {
    let deep = format!("{}{}", "[".repeat(300), "]".repeat(300));
    for input in [
        format!(r#"{{"of":{deep}}}"#),
        r#"{"of":1e400}"#.to_owned(),
        r#"{"of":123456789012345678901234567890, "and":1.0}"#.to_owned(),
    ] {
        let line = asked("Bash", CALL).to_string();
        let line = line.replace(r#"{"command":"ls"}"#, &input);
        let Some(Waits::Asked(_, waiting)) = waits(line.as_bytes()) else {
            panic!("a request that waits: {line}");
        };
        assert_eq!(waiting.input.get(), input);
    }
    let ran = format!(
        r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"{CALL}","content":{deep}}}]}}}}"#
    );
    let closed = Some(Waits::Closed(vec![CALL.into()]));
    assert_eq!(waits(ran.as_bytes()), closed);
}

/// Half of a character hides neither the start of a session nor a request from the events.
#[test]
fn half_a_character_in_a_line_is_no_skip() {
    let mut start = init(TESTED);
    start["tools"] = json!(["Bash", "HALF"]);
    assert_eq!(
        init_version(&cut(&start), &external(SESSION)),
        init_version(&bytes(&init(TESTED)), &external(SESSION))
    );
    let known = Launched::holding(vec![(CALL, "Bash")]);
    let mut request = asked("Bash", CALL);
    request["request"]["input"] = json!({ "command": "ls HALF" });
    for (line, events) in [(start, 2), (request, 1)] {
        let observed = observed_with(&cut(&line), &known, Some(TESTED));
        assert_eq!(observed.skipped, [], "{line}");
        assert!(observed.events.len() >= events, "{line}: {observed:?}");
    }
    assert_eq!(
        observed_with(b"{\"type\":", &known, Some(TESTED)).skipped,
        [NOT_A_LINE],
        "what does not read is said"
    );
}

/// The result of a call and its denial close its request, the harness's cancel takes back the
/// request under its id, the end of the turn closes them all, and every other line says nothing
/// of them.
#[test]
fn a_result_a_denial_and_the_end_of_the_turn_close_what_waits() {
    let ran = json!({
        "type": "user",
        "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": CALL, "content": "done", "is_error": false },
            { "type": "text", "text": "and more" },
        ] },
    });
    assert_eq!(waits(&bytes(&ran)), Some(Waits::Closed(vec![CALL.into()])));
    assert_eq!(
        waits(&bytes(&denied("Bash", CALL))),
        Some(Waits::Closed(vec![CALL.into()]))
    );
    assert_eq!(
        waits(&bytes(&json!({
            "type": "control_cancel_request",
            "request_id": "2a7e4c1b-3d9f-4b8a-a6c5-7e1d0f2b9c38",
        }))),
        Some(Waits::Cancelled(
            "2a7e4c1b-3d9f-4b8a-a6c5-7e1d0f2b9c38".into()
        ))
    );
    assert_eq!(
        waits(&bytes(&json!({ "type": "control_cancel_request" }))),
        None,
        "a cancel without its id takes back nothing"
    );
    assert_eq!(
        waits(&bytes(&json!({ "type": "result", "subtype": "success" }))),
        Some(Waits::Ended)
    );
    let prompt = json!({ "type": "user", "message": { "role": "user", "content": "Go on." } });
    for line in [prompt, init(TESTED)] {
        assert_eq!(waits(&bytes(&line)), None, "{line}");
    }
    assert_eq!(waits(b"not json"), None);
}

/// A worker as a line names it, by its id and by the call that started it.
fn named(id: Option<&str>, started_by: Option<&str>) -> Worker {
    Worker {
        id: id.map(Into::into),
        started_by: started_by.map(Into::into),
    }
}

/// The request of a worker names it, also where its id does not read, and that of the main thread names none.
#[test]
fn a_request_names_the_worker_that_asks() {
    for (says, asks) in [
        (json!("worker-1"), Some(named(Some("worker-1"), None))),
        (json!(7), Some(Worker::default())),
        (Value::Null, None),
    ] {
        let mut line = asked("Bash", CALL);
        line["request"]["agent_id"] = says;
        let Some(Waits::Asked(_, waiting)) = waits(&bytes(&line)) else {
            panic!("a request that waits: {line}");
        };
        assert_eq!(waiting.worker, asks, "{line}");
    }
}

/// Two names are of one worker by its id where both hold it, and by the call that started it where one does not. Two
/// that share nothing, or hold nothing, are not.
#[test]
fn a_worker_is_known_by_its_id_and_else_by_its_start() {
    let one = named(Some("worker-1"), Some("toolu_start"));
    for (other, same) in [
        (named(Some("worker-1"), None), true),
        (named(Some("worker-1"), Some("toolu_again")), true),
        (named(Some("worker-2"), Some("toolu_start")), false),
        (named(None, Some("toolu_start")), true),
        (named(None, Some("toolu_again")), false),
        (Worker::default(), false),
    ] {
        assert_eq!((one.is(&other), other.is(&one)), (same, same), "{other:?}");
    }
    assert!(!Worker::default().is(&Worker::default()), "nobody is named");
}

/// The calls of a message are said with the worker that makes them, whichever way the line names it. Those of the
/// main thread, and a message without a call, say nothing.
#[test]
fn a_message_names_the_worker_that_makes_its_calls() {
    let mut line = json!({
        "type": "assistant",
        "agent_id": "worker-1",
        "parent_tool_use_id": "toolu_start",
        "message": { "role": "assistant", "content": [
            { "type": "text", "text": "Both now." },
            { "type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {} },
            { "type": "tool_use", "id": "toolu_2", "name": "Bash", "input": {} },
        ] },
    });
    let calls = || vec!["toolu_1".to_owned(), "toolu_2".to_owned()];
    for (id, started_by) in [
        (Some("worker-1"), Some("toolu_start")),
        (Some("worker-1"), None),
        (None, Some("toolu_start")),
    ] {
        line["agent_id"] = json!(id);
        line["parent_tool_use_id"] = json!(started_by);
        let called = Waits::Called(calls(), named(id, started_by));
        assert_eq!(waits(&bytes(&line)), Some(called), "{line}");
    }
    line["agent_id"] = json!("worker-1");
    line["message"]["content"] = json!([{ "type": "text", "text": "Done." }]);
    assert_eq!(waits(&bytes(&line)), None, "no call");
    line["message"]["content"] = json!([{ "type": "tool_use", "id": "toolu_1" }]);
    line["agent_id"] = Value::Null;
    line["parent_tool_use_id"] = Value::Null;
    assert_eq!(waits(&bytes(&line)), None, "the main thread");
}

/// Both lines of the end of a task say that the worker ended, however it did, and in which run. A task that
/// goes on, or that is held, did not end. The start of a worker says its run.
#[test]
fn the_lines_of_a_task_say_its_run_and_its_end() {
    let of = |subtype: &str, more: Value| {
        let mut line = json!({
            "type": "system", "subtype": subtype, "task_id": "worker-1", "run_id": "run-1",
        });
        line.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        waits(&bytes(&line))
    };
    let runs = Waits::Runs("worker-1".into(), "run-1".into());
    for kind in [json!("local_agent"), json!(null)] {
        let says = of("task_started", json!({ "task_type": kind }));
        assert_eq!(says, Some(runs.clone()), "{kind}");
    }
    let shell = json!({ "task_type": "local_bash" });
    assert_eq!(of("task_started", shell), None, "it is no worker");
    assert_eq!(of("task_started", json!({ "run_id": null })), None);
    let ended = |started_by, run: Option<&str>| {
        let worker = named(Some("worker-1"), started_by);
        Some(Waits::WorkerEnded(worker, run.map(Into::into)))
    };
    for status in ["completed", "failed", "stopped", "killed"] {
        let says = json!({ "status": status, "tool_use_id": "toolu_start" });
        assert_eq!(
            of("task_notification", says),
            ended(Some("toolu_start"), Some("run-1"))
        );
        let says = json!({ "patch": { "status": status }, "run_id": null });
        assert_eq!(of("task_updated", says), ended(None, None), "{status}");
    }
    for status in ["pending", "running", "paused"] {
        let says = json!({ "status": status, "patch": { "status": status } });
        for subtype in ["task_notification", "task_updated", "task_progress"] {
            assert_eq!(of(subtype, says.clone()), None, "{subtype} {status}");
        }
    }
    let says = json!({ "status": "completed", "patch": { "description": "Picks." } });
    assert_eq!(of("task_updated", says), None, "the patch says no status");
    assert_eq!(of("task_progress", json!({ "status": "completed" })), None);
}

/// An answer says the request that it answers, by the id beside its subtype, and whether by a success: that to an
/// interrupt, and that to a request of the session as it comes back. Without that id it says nothing.
#[test]
fn an_answer_names_the_request_that_it_answers() {
    for (response, done) in [
        (json!({ "subtype": "success", "response": {} }), true),
        (
            json!({ "subtype": "success", "response": { "behavior": "deny", "request_id": "req-9" } }),
            true,
        ),
        (json!({ "subtype": "error", "error": "Not now." }), false),
        (json!({}), false),
    ] {
        let mut line = json!({ "type": "control_response", "response": response });
        assert_eq!(waits(&bytes(&line)), None, "{line}");
        line["request_id"] = json!("req-8");
        assert_eq!(waits(&bytes(&line)), None, "{line}");
        line["response"]["request_id"] = json!("req-1");
        let says = Waits::Answered("req-1".into(), done);
        assert_eq!(waits(&bytes(&line)), Some(says), "{line}");
    }
    assert_eq!(waits(&bytes(&json!({ "type": "control_response" }))), None);
}
