//! The tests of the reading of a transcript, on invented lines in the recorded forms of 2.1.332 and
//! 2.1.347.

use hive_adapter::{Adapter, Cx, Input, Known, Observed, Resume, Seen, Skipped, Tree, Warning};
use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::workspace::Folder;
use hive_core::event::{
    Data, Event, EventId, EventKey, Keying, Kind, KindName, ReportKey, Source, agent,
    model_request, permission, session, turn,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, RANDOM_BYTES, ReportedName, SessionId, TurnId,
    WorkspaceId,
};
use hive_core::spine::{AgentOutcome, AgentRole, EndCause, Hosting};
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::line::Shape;
use super::resume::{Position, REQUESTS};
use super::{
    NO_LAUNCH, NO_MODE, NO_TOOL, NOT_A_LINE, NOT_MY_RESUME, OTHER_USAGE, UNKNOWN_DECISION,
    UNKNOWN_SHAPE, census, request,
};
use crate::adapter::{ClaudeCode, declaration, harness};

/// The time of the clock of the tests: 2030-01-01T00:00:00Z.
const START_MS: i64 = 1_893_456_000_000;

/// The harness's id of the session of the tests, invented in the form that the harness gives.
const SESSION: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";

/// The folder of that session, invented.
const FOLDER: &str = "/work/shop";

/// The harness's id of a prompt, invented.
const PROMPT: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

/// The harness's id of another prompt, invented.
const LATER_PROMPT: &str = "7c1e2f30-4a5b-4c6d-8e9f-0a1b2c3d4e5f";

/// The harness's id of a worker, invented in the recorded form.
const WORKER: &str = "a3e81c0d29f4b6a71";

/// The harness's id of another worker, invented in the recorded form.
const LATER_WORKER: &str = "a7b20e4f81c3d5a96";

/// The version of the recording.
const VERSION: &str = "2.1.332";

fn start() -> Timestamp {
    Timestamp::from_unix_millis(START_MS).unwrap()
}

fn node() -> NodeId {
    NodeId::new(start(), [7; RANDOM_BYTES])
}

fn person() -> PersonId {
    PersonId::new(start(), [9; RANDOM_BYTES])
}

fn external(text: &str) -> ExternalId {
    ExternalId::from_reported(text).unwrap()
}

/// The tree of the session of the tests, started by hand.
fn tree() -> Tree {
    let declared = declaration();
    Tree::by_hand(
        &declared.harness,
        declared.session_ids,
        node(),
        &external(SESSION),
    )
}

/// What Hive knows: nothing, or the start of the session of the tests.
struct Holds {
    started: bool,
}

impl Known for Holds {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        self.started && session == tree().session
    }
}

/// The lines given, each followed by `\n`.
fn text(lines: &[Value]) -> Vec<u8> {
    lines
        .iter()
        .flat_map(|line| {
            let mut bytes = serde_json::to_vec(line).unwrap();
            bytes.push(b'\n');
            bytes
        })
        .collect()
}

/// What the adapter makes of a part, with a resume, with the person of the home or none, and with
/// what Hive holds.
fn observed_with(
    bytes: &[u8],
    resume: Option<&Resume>,
    person: Option<PersonId>,
    known: &dyn Known,
) -> Observed {
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, known).with_person(person);
    let source = Source::TranscriptImport;
    let input = match resume {
        Some(resume) => Input::resumed(&source, bytes, resume),
        None => Input::new(&source, bytes),
    };
    ClaudeCode::observing().observe(input, &cx).unwrap()
}

/// What the adapter makes of the lines given, from the start, with the person of the home.
fn observed(lines: &[Value]) -> Observed {
    observed_with(
        &text(lines),
        None,
        Some(person()),
        &Holds { started: false },
    )
}

/// The kinds of the events of an observation, in order.
fn kinds(observed: &Observed) -> Vec<&'static str> {
    observed
        .events
        .iter()
        .map(|event| event.data.name())
        .collect()
}

/// A time of the transcript, `seconds` after the start of the tests.
fn at(seconds: i64) -> String {
    Timestamp::from_unix_millis(START_MS + seconds * 1000)
        .unwrap()
        .to_string()
}

/// A line of the mode of permissions, which states no time.
fn mode_line(mode: &str) -> Value {
    json!({"type": "permission-mode", "permissionMode": mode, "sessionId": SESSION})
}

/// A prompt of the person, in the recorded form.
fn prompt(prompt: &str, seconds: i64) -> Value {
    json!({
        "parentUuid": null, "isSidechain": false, "promptId": prompt, "type": "user",
        "message": {"role": "user", "content": "Find the two places to change."},
        "turnPromptId": prompt, "turnPosition": {"promptIndex": 1, "turnIndex": 1},
        "uuid": format!("u-{seconds}"), "timestamp": at(seconds), "permissionMode": "default",
        "origin": {"kind": "human"}, "userType": "external", "entrypoint": "cli",
        "cwd": FOLDER, "sessionId": SESSION, "version": VERSION, "gitBranch": "main",
    })
}

/// A block of an answer of the request `request`, in the recorded form, with its usage and, where
/// `call` names one, a call of `Read`.
fn answer(request: &str, call: Option<&str>, seconds: i64) -> Value {
    let content = match call {
        Some(call) => {
            json!([{"type": "tool_use", "id": call, "name": "Read", "input": {"file_path": "/work/shop/notes.md"}}])
        }
        None => json!([{"type": "text", "text": "The two places are in the notes."}]),
    };
    json!({
        "parentUuid": "p", "isSidechain": false,
        "message": {
            "model": "model-a", "id": format!("msg-{request}"), "type": "message",
            "role": "assistant", "content": content, "stop_reason": "tool_use",
            "usage": {
                "input_tokens": 2, "cache_creation_input_tokens": 300,
                "cache_read_input_tokens": 4000, "output_tokens": 50,
                "server_tool_use": {"web_search_requests": 0, "web_fetch_requests": 0},
                "service_tier": "standard",
                "cache_creation": {"ephemeral_1h_input_tokens": 300, "ephemeral_5m_input_tokens": 0},
                "inference_geo": "somewhere", "speed": "standard",
            },
        },
        "thinkingDurationMs": 360, "requestId": request, "requestedModel": "model-a",
        "type": "assistant", "uuid": format!("a-{seconds}"), "timestamp": at(seconds),
        "effort": "medium", "cwd": FOLDER, "sessionId": SESSION, "version": VERSION,
    })
}

/// The result of a call, in the recorded form, with a decision where `decision` names one.
fn result(call: &str, decision: Option<&str>, seconds: i64) -> Value {
    let mut line = json!({
        "parentUuid": "p", "isSidechain": false, "promptId": PROMPT, "type": "user",
        "message": {"role": "user", "content": [{"tool_use_id": call, "type": "tool_result", "content": "what the notes hold"}]},
        "uuid": format!("r-{seconds}"), "timestamp": at(seconds),
        "toolUseResult": {"type": "text", "file": {"filePath": "/work/shop/notes.md", "content": "what the notes hold"}},
        "cwd": FOLDER, "sessionId": SESSION, "version": VERSION,
    });
    if let Some(decision) = decision {
        line["permissionDecision"] = json!({"decision": decision, "source": "config"});
    }
    line
}

/// A block of an answer of the request `request` that calls `Agent` as `call`, asking for a
/// worker of the type `kind` where it names one, in the recorded form.
fn launch(request: &str, call: &str, kind: Option<&str>, seconds: i64) -> Value {
    let mut line = answer(request, Some(call), seconds);
    let mut input = json!({"description": "Find the callers", "prompt": "Find every caller."});
    if let Some(kind) = kind {
        input["subagent_type"] = json!(kind);
    }
    line["message"]["content"] =
        json!([{"type": "tool_use", "id": call, "name": "Agent", "input": input}]);
    line
}

/// The result of the call of `Agent` `call`, which names the worker `worker` with `status`, and
/// with the type `kind` where it names one, in the recorded form.
fn launched(call: &str, worker: &str, status: &str, kind: Option<&str>, seconds: i64) -> Value {
    let mut line = result(call, Some("accept"), seconds);
    let mut tool = json!({"status": status, "agentId": worker, "prompt": "Find every caller."});
    if let Some(kind) = kind {
        tool["agentType"] = json!(kind);
    }
    line["toolUseResult"] = tool;
    line
}

/// A line of the same shape for a worker of the session.
fn of_worker(mut line: Value) -> Value {
    line["agentId"] = json!(WORKER);
    line["isSidechain"] = json!(true);
    line
}

fn keyed<K: Kind>(harness_id: &str) -> EventId {
    EventId::derived(&EventKey {
        session: tree().session,
        kind: KindName::of::<K>(),
        harness_id: external(harness_id),
    })
}

fn reported<K: Kind>(about: EventId) -> EventId {
    EventId::reported(&ReportKey {
        about,
        kind: KindName::of::<K>(),
        source: Source::TranscriptImport,
    })
}

#[test]
fn the_first_line_that_names_the_folder_starts_the_session_once() {
    let observed = observed(&[
        mode_line("default"),
        prompt(PROMPT, 1),
        prompt(LATER_PROMPT, 5),
    ]);
    assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
    assert_eq!(
        kinds(&observed),
        [
            "session.started",
            "permission.mode_set",
            "turn.started",
            "turn.reported",
            "turn.started",
            "turn.reported"
        ]
    );
    let started = &observed.events[0];
    assert_eq!(
        started.data,
        Data::SessionStarted(session::Started {
            harness: harness(),
            workspace: WorkspaceId::derived(node(), FOLDER),
            harness_id: Some(external(SESSION)),
        })
    );
    assert_eq!(started.id, keyed::<session::Started>(SESSION));
    let tree = tree();
    assert_eq!(
        (started.run, started.agent, started.session, started.turn),
        (Some(tree.run), Some(tree.agent), Some(tree.session), None)
    );
    assert_eq!(
        (&started.source, started.at, started.actor.as_ref()),
        (&Source::TranscriptImport, at(1).parse().unwrap(), None)
    );
    let folder = Folder::new(FOLDER).unwrap();
    let workspace = folder.workspace(node());
    assert_eq!(
        observed.seen,
        vec![Seen::new(
            tree.session,
            external(SESSION),
            Some((folder, workspace))
        )]
    );
}

#[test]
fn a_start_that_hive_holds_is_not_written_again() {
    let observed = observed_with(
        &text(&[prompt(PROMPT, 1)]),
        None,
        None,
        &Holds { started: true },
    );
    assert_eq!(kinds(&observed), ["permission.mode_set", "turn.started"]);
    let resume = observed.resume.unwrap();
    assert!(resume.as_str().contains(",s=1"), "{}", resume.as_str());
}

/// Hive launched the session of the tests, in the tree that the session has by hand.
struct Launched;

impl Known for Launched {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        (harness_id.as_str() == SESSION).then(tree)
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// Hive hands a session that it launched its prompts, for the person, a rule or an agent, and says itself who
/// asked. So the import of such a session names no prompter, whatever origin the harness gives.
#[test]
fn a_prompt_of_a_launched_session_names_no_person() {
    let lines = text(&[prompt(PROMPT, 1)]);
    let of = |known: &dyn Known| observed_with(&lines, None, Some(person()), known);
    let (launched, by_hand) = (of(&Launched), of(&Holds { started: false }));
    let start = ["session.started", "permission.mode_set", "turn.started"];
    assert_eq!(kinds(&launched), start);
    assert_eq!(kinds(&by_hand)[..3], start);
    assert_eq!(kinds(&by_hand)[3..], ["turn.reported"]);
    assert_eq!(
        launched.events[..],
        by_hand.events[..3],
        "the rest stays as it is"
    );
}

#[test]
fn a_prompt_starts_its_turn_once_and_names_the_person_where_the_person_prompted() {
    let mut meta = prompt(PROMPT, 1);
    meta["isMeta"] = json!(true);
    meta.as_object_mut().unwrap().remove("origin");
    let mut notice = prompt(LATER_PROMPT, 3);
    notice["origin"] = json!({"kind": "task-notification", "producer": "a-worker"});
    let observed = observed(&[meta, prompt(PROMPT, 2), notice.clone(), notice]);
    assert_eq!(
        kinds(&observed),
        [
            "session.started",
            "permission.mode_set",
            "turn.started",
            "turn.reported",
            "turn.started"
        ]
    );
    let started = &observed.events[2];
    let turn = TurnId::derived(tree().session, &external(PROMPT));
    assert_eq!(
        started.data,
        Data::TurnStarted(turn::Started {
            harness_id: Some(external(PROMPT))
        })
    );
    assert_eq!(
        (started.id, started.turn, started.at),
        (
            keyed::<turn::Started>(PROMPT),
            Some(turn),
            at(1).parse().unwrap()
        )
    );
    let report = &observed.events[3];
    assert_eq!(
        report.data,
        Data::TurnReported(turn::Reported {
            about: started.id,
            on: turn::ReportOn::Started {},
        })
    );
    assert_eq!(report.id, reported::<turn::Reported>(started.id));
    assert_eq!(
        (report.actor.as_ref(), report.turn, report.at),
        (
            Some(&Actor::Person { person: person() }),
            Some(turn),
            at(2).parse().unwrap()
        )
    );
    // With no person of the home, the turn starts and nobody is named.
    let nobody = observed_with(
        &text(&[prompt(PROMPT, 1)]),
        None,
        None,
        &Holds { started: false },
    );
    assert_eq!(
        kinds(&nobody),
        ["session.started", "permission.mode_set", "turn.started"]
    );
}

#[test]
fn the_first_line_of_a_request_writes_it_and_its_report_and_a_later_line_nothing() {
    let observed = observed(&[
        prompt(PROMPT, 1),
        answer("req_1", None, 2),
        answer("req_1", Some("toolu_1"), 2),
    ]);
    assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
    assert_eq!(
        kinds(&observed)[4..],
        ["model_request.completed", "model_request.reported"]
    );
    let completed = &observed.events[4];
    let Data::ModelRequestCompleted(data) = &completed.data else {
        panic!("{:?}", completed.data);
    };
    assert_eq!(data.harness_id, Some(external("req_1")));
    assert_eq!(data.model.as_str(), "model-a");
    assert_eq!(
        serde_json::to_value(&data.tokens).unwrap(),
        json!({"input": 2, "output": 50, "cache_read": 4000, "cache_write": [{"lifetime": 3_600_000, "tokens": 300}]})
    );
    assert_eq!(
        serde_json::to_value(&data.billing).unwrap(),
        json!({"conditions": [{"name": "service_tier", "setting": "standard"}, {"name": "speed", "setting": "standard"}], "uses": []})
    );
    assert_eq!(completed.id, keyed::<model_request::Completed>("req_1"));
    assert_eq!(
        (completed.turn, completed.at),
        (None, at(2).parse().unwrap()),
        "a request sits in the session"
    );
    let report = &observed.events[5];
    let Data::ModelRequestReported(model_request::Reported { about, on }) = &report.data else {
        panic!("{:?}", report.data);
    };
    assert_eq!(*about, completed.id);
    assert_eq!(report.id, reported::<model_request::Reported>(completed.id));
    let model_request::ReportOn::Completed {
        asked,
        effort,
        thinking,
        first_token: None,
        duration: None,
        harness_cost: None,
    } = on
    else {
        panic!("{on:?}");
    };
    assert_eq!(asked.as_ref().map(|asked| asked.as_str()), Some("model-a"));
    assert_eq!(
        effort.as_ref().map(|effort| effort.as_str()),
        Some("medium")
    );
    assert_eq!(thinking.map(|thinking| thinking.as_millis()), Some(360));
}

#[test]
fn a_later_line_of_a_request_with_other_usage_is_skipped_and_counted() {
    let mut other = answer("req_1", Some("toolu_1"), 3);
    other["message"]["usage"]["output_tokens"] = json!(51);
    let observed = observed(&[prompt(PROMPT, 1), answer("req_1", None, 2), other]);
    assert_eq!(observed.skipped, vec![OTHER_USAGE]);
    let requests = observed
        .events
        .iter()
        .filter(|event| event.data.name() == "model_request.completed")
        .count();
    assert_eq!(requests, 1, "a request is written once");
}

#[test]
fn a_usage_of_no_token_or_none_that_reads_writes_no_request() {
    let mut empty = answer("req_1", None, 2);
    empty["message"]["usage"] = json!({"input_tokens": 0, "output_tokens": 0, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0});
    let mut broken = answer("req_2", None, 3);
    broken["message"]["usage"]["input_tokens"] = json!("2");
    let mut nameless = answer("req_3", None, 4);
    nameless["message"].as_object_mut().unwrap().remove("model");
    let mut unasked = answer("req_4", None, 5);
    for key in ["requestedModel", "effort", "thinkingDurationMs"] {
        unasked.as_object_mut().unwrap().remove(key);
    }
    let observed = observed(&[prompt(PROMPT, 1), empty, broken, nameless, unasked]);
    assert_eq!(observed.skipped, vec![request::NO_USAGE, request::NO_USAGE]);
    assert_eq!(
        kinds(&observed)[4..],
        ["model_request.completed"],
        "a request that names nothing of the report has none"
    );
}

#[test]
fn a_result_with_a_decision_writes_the_decision_of_its_call() {
    let observed = observed(&[
        prompt(PROMPT, 1),
        answer("req_1", Some("toolu_1"), 2),
        result("toolu_1", Some("accept"), 3),
        answer("req_2", Some("toolu_2"), 4),
        result("toolu_2", Some("reject"), 5),
        answer("req_3", Some("toolu_3"), 6),
        result("toolu_3", None, 7),
        answer("req_4", Some("toolu_4"), 8),
        result("toolu_4", Some("maybe"), 9),
        result("toolu_9", Some("accept"), 10),
    ]);
    assert_eq!(observed.skipped, vec![UNKNOWN_DECISION, NO_TOOL]);
    let decided: Vec<&Event> = observed
        .events
        .iter()
        .filter(|event| event.data.name() == "permission.decided")
        .collect();
    // A denial is the hooks' and telemetry's to write.
    let [event] = decided.as_slice() else {
        panic!("one decision is written: {decided:?}");
    };
    assert_eq!(
        event.data,
        Data::PermissionDecided(permission::Decided {
            harness_id: Some(external("toolu_1")),
            tool: external("Read"),
            verdict: permission::PermissionVerdict::Allow,
        })
    );
    assert_eq!(event.id, keyed::<permission::Decided>("toolu_1"));
    let turn = TurnId::derived(tree().session, &external(PROMPT));
    assert_eq!((event.turn, event.agent), (Some(turn), Some(tree().agent)));
    assert!(
        !observed.resume.unwrap().as_str().contains(",c="),
        "a result ends its call"
    );
}

#[test]
fn a_line_of_a_worker_names_the_worker_and_starts_no_turn_and_no_session() {
    let observed = observed(&[
        of_worker(prompt(PROMPT, 1)),
        of_worker(answer("req_1", Some("toolu_1"), 2)),
        of_worker(result("toolu_1", Some("accept"), 3)),
    ]);
    assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
    assert_eq!(
        kinds(&observed),
        [
            "model_request.completed",
            "model_request.reported",
            "permission.decided"
        ],
        "the mode is the session's, which a worker's line names not"
    );
    let worker = AgentId::worker(tree().session, &external(WORKER));
    for event in &observed.events {
        assert_eq!(event.agent, Some(worker), "{}", event.data.name());
        assert_eq!(event.session, Some(tree().session));
    }
    assert_eq!(
        observed.events[2].turn,
        Some(TurnId::derived(tree().session, &external(PROMPT))),
        "the decision of a worker is in the turn of its session"
    );
}

/// The start of a worker as the hook `SubagentStart` writes it, of the type `kind`.
fn started_as_the_hook(worker: &str, kind: Option<&str>) -> agent::Started {
    agent::Started {
        parent: Some(tree().agent),
        step: None,
        template: None,
        name: kind
            .map_or_else(|| "worker".to_owned(), str::to_ascii_lowercase)
            .parse()
            .unwrap(),
        role: kind
            .and_then(ReportedName::from_reported)
            .map(|name| AgentRole::Reported { name }),
        hosting: Hosting::InSession,
        brief: None,
        worker: Some(agent::Worker {
            session: tree().session,
            harness_id: external(worker),
        }),
    }
}

#[test]
fn the_result_of_a_call_of_agent_starts_its_worker_as_the_hook_does_and_ends_it_where_it_completed()
{
    let observed = observed(&[
        prompt(PROMPT, 1),
        launch("req_1", "toolu_1", Some("Explore"), 2),
        launched("toolu_1", WORKER, "completed", Some("Explore"), 5),
        launch("req_2", "toolu_2", Some("Plan"), 6),
        launched("toolu_2", LATER_WORKER, "async_launched", None, 7),
    ]);
    assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
    let of_workers: Vec<(&str, EventId, Option<AgentId>, Timestamp, &Data)> = observed
        .events
        .iter()
        .filter(|event| event.data.name().starts_with("agent."))
        .map(|event| {
            assert_eq!(
                (event.run, event.session, event.turn, event.actor.as_ref()),
                (Some(tree().run), None, None, None),
                "an event of a worker is at the depth of an agent, as the hook writes it"
            );
            assert_eq!(event.source, Source::TranscriptImport);
            (
                event.data.name(),
                event.id,
                event.agent,
                event.at,
                &event.data,
            )
        })
        .collect();
    let first = AgentId::worker(tree().session, &external(WORKER));
    let later = AgentId::worker(tree().session, &external(LATER_WORKER));
    let time = |seconds| at(seconds).parse::<Timestamp>().unwrap();
    assert_eq!(
        of_workers,
        [
            (
                "agent.started",
                keyed::<agent::Started>(WORKER),
                Some(first),
                time(2),
                &Data::AgentStarted(started_as_the_hook(WORKER, Some("Explore"))),
            ),
            (
                "agent.finished",
                keyed::<agent::Finished>(WORKER),
                Some(first),
                time(5),
                &Data::AgentFinished(agent::Finished::of(
                    AgentOutcome::Done,
                    Some(agent::Worker {
                        session: tree().session,
                        harness_id: external(WORKER),
                    }),
                )),
            ),
            (
                "agent.started",
                keyed::<agent::Started>(LATER_WORKER),
                Some(later),
                time(6),
                &Data::AgentStarted(started_as_the_hook(LATER_WORKER, Some("Plan"))),
            ),
        ],
        "a worker starts at its call, named by the type of the result or else of the call, and one that runs on in the background is not ended"
    );
}

/// An answer in the file of a worker of the type `kind`, or of none that the line names.
fn answer_of(kind: Option<&str>, request: &str, seconds: i64) -> Value {
    let mut line = of_worker(answer(request, None, seconds));
    if let Some(kind) = kind {
        line["attributionAgent"] = json!(kind);
    }
    line
}

/// The events of the starts and the ends of workers.
fn of_workers(events: &[Event]) -> Vec<&Event> {
    events
        .iter()
        .filter(|event| event.data.name().starts_with("agent."))
        .collect()
}

#[test]
fn the_file_of_a_worker_starts_it_as_the_hook_does_at_its_first_line_whatever_the_cuts() {
    let time = |seconds| at(seconds).parse::<Timestamp>().unwrap();
    // The last line names another type than the first: a reading goes forward, so the worker keeps
    // the start that it has, and has no second one. No worker of a real session did so.
    for last in ["Explore", "Plan"] {
        let lines = [
            of_worker(prompt(PROMPT, 3)),
            answer_of(Some("Explore"), "req_1", 4),
            answer_of(Some("Explore"), "req_1", 5),
            answer_of(Some(last), "req_2", 6),
        ];
        for cuts in [&[][..], &[1], &[2], &[1, 2, 3]] {
            let (events, skipped) = in_parts(&lines, cuts);
            assert!(skipped.is_empty(), "cut at {cuts:?}: {skipped:?}");
            let started = of_workers(&events);
            assert_eq!(started.len(), 1, "{last}, cut at {cuts:?}: one start");
            let started = started[0];
            assert_eq!(
                (
                    started.id,
                    started.at,
                    started.agent,
                    started.session,
                    started.turn
                ),
                (
                    keyed::<agent::Started>(WORKER),
                    time(3),
                    Some(AgentId::worker(tree().session, &external(WORKER))),
                    None,
                    None
                ),
                "cut at {cuts:?}: the id and the depth of the hook, at the first line of the file"
            );
            assert_eq!(
                started.data,
                Data::AgentStarted(started_as_the_hook(WORKER, Some("Explore"))),
                "{last}, cut at {cuts:?}"
            );
            assert_eq!(
                events[0].id, started.id,
                "the start stands before the request"
            );
        }
    }
}

#[test]
fn the_file_of_a_worker_that_names_no_type_or_the_empty_one_starts_none() {
    for kind in [None, Some("")] {
        let observed = observed(&[
            of_worker(prompt(PROMPT, 1)),
            answer_of(kind, "req_1", 2),
            answer_of(kind, "req_2", 3),
        ]);
        assert!(of_workers(&observed.events).is_empty(), "{kind:?}");
        assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
        assert_eq!(
            kinds(&observed),
            [
                "model_request.completed",
                "model_request.reported",
                "model_request.completed",
                "model_request.reported"
            ],
            "{kind:?}"
        );
    }
}

#[test]
fn the_file_of_a_worker_with_no_answer_yet_starts_it_not() {
    let observed = observed(&[of_worker(prompt(PROMPT, 1))]);
    assert!(observed.events.is_empty(), "{:?}", kinds(&observed));
}

#[test]
fn a_worker_that_two_sessions_held_is_an_agent_of_each() {
    let later = "1f0e2d3c-4b5a-4968-8776-655443322110";
    let first = [
        of_worker(prompt(PROMPT, 1)),
        answer_of(Some("Plan"), "req_1", 2),
    ];
    let again = first.clone().map(|mut line| {
        line["sessionId"] = json!(later);
        line
    });
    let starts: Vec<(EventId, Option<AgentId>, Option<AgentId>)> = [first, again]
        .iter()
        .map(|lines| {
            let observed = observed(lines);
            let started = of_workers(&observed.events)[0].clone();
            let Data::AgentStarted(data) = &started.data else {
                panic!("a start of a worker");
            };
            (started.id, started.agent, data.parent)
        })
        .collect();
    assert_ne!(starts[0].0, starts[1].0, "two starts");
    assert_ne!(starts[0].1, starts[1].1, "of two agents");
    assert_eq!(starts[0].2, Some(tree().agent));
    assert_ne!(
        starts[0].2, starts[1].2,
        "each under the agent of its session"
    );
}

#[test]
fn a_call_of_agent_that_a_fork_copied_or_whose_result_names_no_worker_starts_none() {
    let observed = observed(&[
        prompt(PROMPT, 1),
        copied(launch("req_1", "toolu_1", Some("Explore"), 2)),
        launched("toolu_1", WORKER, "completed", Some("Explore"), 3),
        launch("req_2", "toolu_2", Some("Explore"), 4),
        result("toolu_2", Some("accept"), 5),
    ]);
    assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
    assert!(
        !kinds(&observed)
            .iter()
            .any(|kind| kind.starts_with("agent.")),
        "{:?}",
        kinds(&observed)
    );
}

#[test]
fn a_worker_whose_call_and_result_name_no_type_is_named_as_the_hook_names_it() {
    let observed = observed(&[
        prompt(PROMPT, 1),
        launch("req_1", "toolu_1", None, 2),
        launched("toolu_1", WORKER, "async_launched", None, 3),
    ]);
    let started: Vec<&Data> = observed
        .events
        .iter()
        .filter(|event| event.data.name() == "agent.started")
        .map(|event| &event.data)
        .collect();
    assert_eq!(
        started,
        [&Data::AgentStarted(started_as_the_hook(WORKER, None))]
    );
}

#[test]
fn a_result_that_names_a_worker_of_a_call_that_the_reading_holds_as_no_call_of_agent_is_skipped() {
    let mut task = launch("req_1", "toolu_1", Some("Explore"), 2);
    task["message"]["content"][0]["name"] = json!("Task");
    let observed = observed(&[
        prompt(PROMPT, 1),
        // A call of another tool whose result names a worker, as a call of `Task` may.
        task,
        launched("toolu_1", WORKER, "completed", Some("Explore"), 3),
        // A result of a call that no line read named.
        launched("toolu_2", LATER_WORKER, "completed", Some("Explore"), 4),
    ]);
    assert_eq!(observed.skipped, [NO_LAUNCH, NO_TOOL, NO_LAUNCH]);
    assert!(
        !kinds(&observed)
            .iter()
            .any(|kind| kind.starts_with("agent.")),
        "{:?}",
        kinds(&observed)
    );
    let decided: Vec<&str> = observed
        .events
        .iter()
        .filter_map(|event| match &event.data {
            Data::PermissionDecided(decided) => Some(decided.tool.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(decided, ["Task"], "the decision is of the tool of the call");
}

#[test]
fn a_worker_of_an_agent_of_a_plugin_has_the_name_and_the_role_that_the_hook_gives_it() {
    let kind = "review-kit:code-reviewer";
    let lines = [
        prompt(PROMPT, 1),
        launch("req_1", "toolu_1", Some(kind), 2),
        launched("toolu_1", WORKER, "async_launched", None, 3),
    ];
    let expected = agent::Started {
        role: Some(AgentRole::Reported {
            name: ReportedName::from_reported(kind).unwrap(),
        }),
        ..started_as_the_hook(WORKER, None)
    };
    for cuts in [&[][..], &[2], &[1, 2]] {
        let (events, skipped) = in_parts(&lines, cuts);
        assert!(skipped.is_empty(), "{skipped:?}");
        let started: Vec<&Data> = events
            .iter()
            .filter(|event| event.data.name() == "agent.started")
            .map(|event| &event.data)
            .collect();
        assert_eq!(
            started,
            [&Data::AgentStarted(expected.clone())],
            "cut at {cuts:?}"
        );
    }
}

/// The lines given, read in parts cut before each line that `cuts` names, each part with the
/// resume of the part before, by one context: the events and the skipped readings of all parts.
fn in_parts(lines: &[Value], cuts: &[usize]) -> (Vec<Event>, Vec<Skipped>) {
    let clock = SimulatedClock::new(start());
    let known = Holds { started: false };
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &known).with_person(Some(person()));
    let mut bounds = vec![0];
    bounds.extend_from_slice(cuts);
    bounds.push(lines.len());
    let mut resume: Option<Resume> = None;
    let (mut events, mut skipped) = (Vec::new(), Vec::new());
    for part in bounds.windows(2) {
        let source = Source::TranscriptImport;
        let bytes = text(&lines[part[0]..part[1]]);
        let input = match &resume {
            Some(resume) => Input::resumed(&source, &bytes, resume),
            None => Input::new(&source, &bytes),
        };
        let observed = ClaudeCode::observing().observe(input, &cx).unwrap();
        events.extend(observed.events);
        skipped.extend(observed.skipped);
        resume = observed.resume;
    }
    (events, skipped)
}

/// The id of a request of the length that the harness gives it, 28 characters.
fn long_request(at: usize) -> String {
    format!("req_011CW{at:0>19}")
}

/// The id of a call of the length that the harness gives it, 30 characters.
fn long_call(at: usize) -> String {
    format!("toolu_01{at:0>22}")
}

/// The harness's id of a worker, in the recorded form.
fn long_worker(at: usize) -> String {
    format!(
        "a{:016x}",
        0x3e81_c0d2_9f4b_6a00_u64 + u64::try_from(at).unwrap()
    )
}

/// A longer session: a prompt and the answers of eight requests, and then one answer that calls
/// `Read` and `Agent` `agents` times, in parallel, each asking for a worker of the type
/// `general-purpose`, and the result of each call, accepted, the result of `Read` first. Every id
/// has the length that the harness gives it. The call of `Read` is `long_call(agents)`.
fn in_flight(agents: usize) -> Vec<Value> {
    let mut lines = vec![prompt(PROMPT, 1)];
    for at in 0..REQUESTS {
        lines.push(answer(&long_request(at), None, 2));
    }
    let request = long_request(REQUESTS);
    lines.push(answer(&request, Some(&long_call(agents)), 3));
    for at in 0..agents {
        lines.push(launch(&request, &long_call(at), Some("general-purpose"), 3));
    }
    lines.push(result(&long_call(agents), Some("accept"), 4));
    for at in 0..agents {
        lines.push(launched(
            &long_call(at),
            &long_worker(at),
            "completed",
            Some("general-purpose"),
            5,
        ));
    }
    lines
}

/// The workers that the events start and end, and the calls whose decision they write with its
/// tool, each in the order of the events.
fn workers_and_decisions(events: &[Event]) -> (Vec<EventId>, Vec<EventId>, Vec<(String, String)>) {
    let (mut started, mut finished, mut decided) = (Vec::new(), Vec::new(), Vec::new());
    for event in events {
        match &event.data {
            Data::AgentStarted(_) => started.push(event.id),
            Data::AgentFinished(_) => finished.push(event.id),
            Data::PermissionDecided(decision) => decided.push((
                decision.harness_id.as_ref().unwrap().as_str().to_owned(),
                decision.tool.as_str().to_owned(),
            )),
            _ => {}
        }
    }
    (started, finished, decided)
}

#[test]
fn twelve_calls_of_agent_in_flight_after_eight_requests_start_every_worker_and_write_every_decision_however_the_transcript_is_cut()
 {
    let agents = 12;
    let lines = in_flight(agents);
    let workers: Vec<String> = (0..agents).map(long_worker).collect();
    let mut decisions = vec![(long_call(agents), String::from("Read"))];
    decisions.extend((0..agents).map(|at| (long_call(at), String::from("Agent"))));
    let expected = (
        workers
            .iter()
            .map(|worker| keyed::<agent::Started>(worker))
            .collect::<Vec<_>>(),
        workers
            .iter()
            .map(|worker| keyed::<agent::Finished>(worker))
            .collect::<Vec<_>>(),
        decisions,
    );
    let (whole, skipped) = in_parts(&lines, &[]);
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(workers_and_decisions(&whole), expected, "in one pass");
    let every: Vec<usize> = (1..lines.len()).collect();
    let mut cuts: Vec<Vec<usize>> = every.iter().map(|&at| vec![at]).collect();
    cuts.push(every);
    for cuts in cuts {
        let (events, skipped) = in_parts(&lines, &cuts);
        assert!(skipped.is_empty(), "cut at {cuts:?}: {skipped:?}");
        assert_eq!(events, whole, "cut at {cuts:?}");
    }
    // Each call of `Agent` is held once in the resume, whatever else waits.
    let calls = 1 + REQUESTS + 1 + agents;
    let resume = observed(&lines[..calls]).resume.unwrap();
    for at in 0..agents {
        assert_eq!(
            resume.as_str().matches(&long_call(at)).count(),
            1,
            "{}",
            resume.as_str()
        );
    }
}

#[test]
fn a_call_of_agent_that_the_resume_lets_go_of_is_skipped_and_starts_no_worker() {
    // Sixteen calls of `Agent` in flight beside one of `Read`, more than a resume holds with ids
    // of these lengths: the call of `Read` is let go of first, and then the oldest call of
    // `Agent`, in one pass as in parts.
    let agents = 16;
    let lines = in_flight(agents);
    let every: Vec<usize> = (1..lines.len()).collect();
    for cuts in [&[][..], &every] {
        let (events, skipped) = in_parts(&lines, cuts);
        assert_eq!(skipped, [NO_TOOL, NO_TOOL, NO_LAUNCH], "cut at {cuts:?}");
        let (started, finished, decided) = workers_and_decisions(&events);
        assert_eq!(
            started,
            (1..agents)
                .map(|at| keyed::<agent::Started>(&long_worker(at)))
                .collect::<Vec<_>>()
        );
        assert_eq!(finished.len(), agents - 1);
        assert_eq!(
            decided,
            (1..agents)
                .map(|at| (long_call(at), String::from("Agent")))
                .collect::<Vec<_>>(),
            "cut at {cuts:?}"
        );
    }
}

#[test]
fn a_mode_is_written_where_it_changes_at_the_time_of_the_next_line_that_states_one() {
    let mut planned = prompt(LATER_PROMPT, 9);
    planned["permissionMode"] = json!("plan");
    let observed = observed(&[
        mode_line("default"),
        mode_line("default"),
        prompt(PROMPT, 1),
        mode_line("acceptEdits"),
        mode_line("default"),
        answer("req_1", None, 5),
        mode_line("default"),
        planned,
    ]);
    let modes: Vec<(String, Timestamp)> = observed
        .events
        .iter()
        .filter_map(|event| match &event.data {
            Data::PermissionModeSet(set) => Some((set.mode.as_str().to_owned(), event.at)),
            _ => None,
        })
        .collect();
    assert_eq!(
        modes,
        [
            ("default".to_owned(), at(1).parse().unwrap()),
            ("plan".to_owned(), at(9).parse().unwrap()),
        ],
        "acceptEdits stood no time, and default stood before it"
    );
    for event in &observed.events {
        if let Data::PermissionModeSet(_) = event.data {
            assert!(!event.id.is_derived() && event.data.keying() == Keying::Unkeyed);
            assert_eq!((event.turn, event.actor.as_ref()), (None, None));
        }
    }
    let skipped = observed_with(
        &text(&[json!({"type": "permission-mode", "sessionId": SESSION})]),
        None,
        None,
        &Holds { started: false },
    );
    assert_eq!(skipped.skipped, vec![NO_MODE]);
}

#[test]
fn a_line_without_its_newline_waits_for_the_next_part_and_a_carriage_return_is_trimmed() {
    let mut bytes = text(&[prompt(PROMPT, 1)]);
    bytes.insert(bytes.len() - 1, b'\r');
    let whole = bytes.len();
    bytes.extend_from_slice(&serde_json::to_vec(&answer("req_1", None, 2)).unwrap());
    let first = observed(&[]);
    assert!(first.events.is_empty());
    let first = observed_with(&bytes, None, None, &Holds { started: false });
    assert!(first.skipped.is_empty(), "{:?}", first.skipped);
    assert_eq!(
        kinds(&first),
        ["session.started", "permission.mode_set", "turn.started"]
    );
    let resume = first.resume.unwrap();
    assert!(
        resume.as_str().starts_with("v1:l=1,"),
        "{}",
        resume.as_str()
    );
    let mut rest = bytes[whole..].to_vec();
    rest.push(b'\n');
    let second = observed_with(&rest, Some(&resume), None, &Holds { started: false });
    assert_eq!(
        kinds(&second),
        ["model_request.completed", "model_request.reported"]
    );
}

#[test]
fn a_line_that_does_not_read_or_is_of_an_unknown_shape_is_skipped_and_counted() {
    let mut bytes = text(&[
        prompt(PROMPT, 1),
        json!({"type": "summary", "summary": "a title", "leafUuid": "u-1"}),
        json!({"type": "system", "subtype": "a_new_boundary", "sessionId": SESSION}),
    ]);
    bytes.extend_from_slice(b"not JSON\n\n{\"no\":\"type\"}\n");
    let observed = observed_with(&bytes, None, None, &Holds { started: false });
    assert_eq!(
        observed.skipped,
        vec![UNKNOWN_SHAPE, UNKNOWN_SHAPE, NOT_A_LINE, NOT_A_LINE]
    );
    let census = census(&bytes);
    assert_eq!(
        (census.lines, census.read, census.passed, census.unreadable),
        (5, 1, 0, 2)
    );
    let version = hive_adapter::HarnessVersion::from_reported(VERSION).ok();
    let summary = Shape {
        kind: "summary".into(),
        subtype: None,
    };
    assert_eq!(census.unknown.get(&(summary, version.clone())), Some(&1));
    assert_eq!(census.unknown.values().sum::<u64>(), 2);
    assert_eq!(census.skipped_millionths(), 800_000);
}

#[test]
fn a_resume_of_another_form_reads_its_part_again_quietly() {
    let resume = Resume::new("lines=3".into()).unwrap();
    let observed = observed_with(
        &text(&[mode_line("plan"), prompt(PROMPT, 1)]),
        Some(&resume),
        None,
        &Holds { started: false },
    );
    assert_eq!(observed.skipped, vec![NOT_MY_RESUME]);
    assert_eq!(
        kinds(&observed),
        ["session.started", "turn.started"],
        "keyed events alone"
    );
    let position = Position::of(&observed.resume.unwrap()).unwrap();
    assert_eq!((position.lines, position.quiet_until), (2, 2));
    assert_eq!(position.mode.as_deref(), Some("default"));
}

#[test]
fn a_transcript_read_again_gives_its_keyed_events_again_and_no_made_one() {
    let lines = [
        mode_line("default"),
        prompt(PROMPT, 1),
        answer("req_1", Some("toolu_1"), 2),
        result("toolu_1", Some("accept"), 3),
        mode_line("plan"),
        prompt(LATER_PROMPT, 5),
    ];
    let first = observed(&lines);
    let again = super::resume::again(first.resume.as_ref());
    let second = observed_with(
        &text(&lines),
        again.as_ref(),
        Some(person()),
        &Holds { started: false },
    );
    let keyed: Vec<&Event> = first
        .events
        .iter()
        .filter(|event| event.data.keying() != Keying::Unkeyed)
        .collect();
    let again: Vec<&Event> = second.events.iter().collect();
    assert_eq!(again, keyed);
    // A line appended after the file was read again writes as before.
    let mut more = text(&lines);
    more.extend(text(&[mode_line("plan"), answer("req_9", None, 12)]));
    let third = observed_with(
        &more,
        super::resume::again(first.resume.as_ref()).as_ref(),
        None,
        &Holds { started: false },
    );
    let modes: Vec<(&str, Timestamp)> = third
        .events
        .iter()
        .filter_map(|event| match &event.data {
            Data::PermissionModeSet(set) => Some((set.mode.as_str(), event.at)),
            _ => None,
        })
        .collect();
    assert_eq!(modes, [("plan", at(12).parse().unwrap())]);
}

#[test]
fn an_untested_version_is_said_once_for_each_part_and_no_version_where_none_is_named() {
    let untested = |mut line: Value| {
        line["version"] = json!("0.0.1");
        line
    };
    let observed = observed(&[
        untested(prompt(PROMPT, 1)),
        untested(answer("req_1", None, 2)),
        answer("req_2", None, 3),
        untested(answer("req_3", None, 4)),
    ]);
    let untested = hive_adapter::HarnessVersion::from_reported("0.0.1").unwrap();
    assert!(declaration().tested(&untested).is_err());
    let said = |warning: &Warning| *warning == Warning::Untested(untested.clone());
    assert_eq!(
        observed
            .warnings
            .iter()
            .filter(|warning| said(warning))
            .count(),
        1
    );
    assert!(said(&observed.warnings[0]), "{:?}", observed.warnings);
    assert!(!observed.warnings.contains(&Warning::NoVersion));
    assert!(observed.tested.is_none() && observed.ask.is_none());
    let bare = observed_with(
        &text(&[mode_line("default")]),
        None,
        None,
        &Holds { started: false },
    );
    assert_eq!(bare.warnings, vec![Warning::NoVersion]);
    let nothing = observed_with(b"", None, None, &Holds { started: false });
    assert!(nothing.warnings.is_empty());
    assert_eq!(nothing.resume.unwrap().as_str(), "v1:l=0");
}

#[test]
fn an_id_that_is_no_external_id_skips_its_line() {
    let long = "s".repeat(ExternalId::MAX_LEN + 1);
    let mut session = answer("req_1", None, 2);
    session["sessionId"] = json!(long);
    let mut request = answer(&long, None, 3);
    request["sessionId"] = json!(SESSION);
    let mut worker = answer("req_2", None, 4);
    worker["agentId"] = json!(long);
    let observed = observed(&[session, request, worker]);
    assert_eq!(
        observed.skipped,
        vec![
            Skipped::BadId {
                what: "the harness's id of the session"
            },
            Skipped::BadId {
                what: "the harness's id of a request"
            },
            Skipped::BadId {
                what: "the harness's id of a sub-agent"
            },
        ]
    );
}

#[test]
fn every_event_of_a_line_keeps_the_rules_of_its_kind_and_every_keyed_one_is_derived() {
    let observed = observed(&[
        mode_line("default"),
        prompt(PROMPT, 1),
        answer("req_1", Some("toolu_1"), 2),
        result("toolu_1", Some("accept"), 3),
    ]);
    for event in &observed.events {
        let derived = event.data.keying() != Keying::Unkeyed;
        assert_eq!(event.id.is_derived(), derived, "{}", event.data.name());
        assert_eq!(event.source, Source::TranscriptImport);
    }
}

/// A line in the form of a fork's copy of a line of the session that it came from.
fn copied(mut line: Value) -> Value {
    line["requestSessionId"] = json!(ORIGIN);
    line
}

/// The session that the invented fork and clear came from.
const ORIGIN: &str = "2d9e4f61-7a3b-4c5d-9e8f-1a2b3c4d5e6f";

/// A `derived-from` line naming the origin by these words of `via`.
fn derived_from(vias: &[(&str, &str)]) -> Value {
    let sessions: Vec<Value> = vias
        .iter()
        .map(|(session, via)| json!({"type": "claude_code_session", "id": session, "via": via}))
        .collect();
    json!({"type": "derived-from", "v": 1, "sessionId": SESSION, "sessions": sessions})
}

#[test]
fn a_line_that_a_fork_copied_writes_nothing_and_neither_does_the_result_of_its_call() {
    let observed = observed(&[
        prompt(PROMPT, 1),
        copied(answer("req_1", Some("toolu_1"), 2)),
        result("toolu_1", Some("accept"), 3),
        answer("req_2", Some("toolu_2"), 4),
        result("toolu_2", Some("accept"), 5),
        // A line that names its own session as that of its request is no copy.
        {
            let mut own = answer("req_3", None, 6);
            own["requestSessionId"] = json!(SESSION);
            own
        },
    ]);
    assert_eq!(observed.skipped, Vec::<Skipped>::new());
    let written: Vec<(&str, Option<&ExternalId>)> = observed
        .events
        .iter()
        .map(|event| {
            let id = match &event.data {
                Data::ModelRequestCompleted(completed) => completed.harness_id.as_ref(),
                Data::PermissionDecided(decided) => decided.harness_id.as_ref(),
                _ => None,
            };
            (event.data.name(), id)
        })
        .filter(|(_, id)| id.is_some())
        .collect();
    assert_eq!(
        written,
        [
            ("model_request.completed", Some(&external("req_2"))),
            ("permission.decided", Some(&external("toolu_2"))),
            ("model_request.completed", Some(&external("req_3"))),
        ]
    );
}

#[test]
fn only_the_line_that_starts_a_turn_starts_it() {
    let command = |seconds: i64| {
        let mut line = prompt(PROMPT, seconds);
        for key in ["turnPromptId", "turnPosition", "origin", "permissionMode"] {
            line.as_object_mut().unwrap().remove(key);
        }
        line
    };
    let mut copy = prompt(LATER_PROMPT, 3);
    copy["turnPromptId"] = json!(PROMPT);
    let observed = observed(&[command(1), command(2), copy, prompt(LATER_PROMPT, 4)]);
    let started: Vec<(&str, Timestamp)> = observed
        .events
        .iter()
        .filter(|event| event.data.name().starts_with("turn."))
        .map(|event| (event.data.name(), event.at))
        .collect();
    let four = at(4).parse::<Timestamp>().unwrap();
    assert_eq!(started, [("turn.started", four), ("turn.reported", four)]);
    assert_eq!(
        observed
            .events
            .iter()
            .find(|event| event.data.name() == "turn.started")
            .unwrap()
            .id,
        keyed::<turn::Started>(LATER_PROMPT)
    );
}

#[test]
fn a_fork_names_the_session_it_came_from_and_a_clear_none_at_the_time_of_the_next_line() {
    let forked = observed(&[
        derived_from(&[(ORIGIN, "fork")]),
        mode_line("default"),
        prompt(PROMPT, 3),
    ]);
    let reports: Vec<&Event> = forked
        .events
        .iter()
        .filter(|event| event.data.name() == "session.reported")
        .collect();
    assert_eq!(reports.len(), 1);
    let start = keyed::<session::Started>(SESSION);
    assert_eq!(reports[0].id, reported::<session::Reported>(start));
    assert_eq!(reports[0].at, at(3).parse::<Timestamp>().unwrap());
    assert_eq!((reports[0].turn, &reports[0].actor), (None, &None));
    assert_eq!(
        reports[0].data,
        Data::SessionReported(session::Reported {
            about: start,
            on: session::ReportOn::Started {
                model: None,
                effort: None,
                account: None,
                derived_from: Some(vec![session::Derivation {
                    how: session::DerivedHow::Forked,
                    session: external(ORIGIN),
                }]),
            },
        })
    );
    let lineage = |vias: &[(&str, &str)], known: &Holds| {
        let bytes = text(&[derived_from(vias), prompt(PROMPT, 3)]);
        observed_with(&bytes, None, None, known)
            .events
            .into_iter()
            .filter_map(|event| match &event.data {
                Data::SessionReported(session::Reported {
                    on: session::ReportOn::Started { derived_from, .. },
                    ..
                }) => derived_from.clone(),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let unheld = Holds { started: false };
    // After a clear the line names the session before it twice, by the clear and by its
    // compaction. A clear starts the session afresh: its start is reported with no earlier
    // session, as the hooks report it, and neither the session before it nor its compaction is
    // named.
    let cleared = observed(&[
        derived_from(&[(ORIGIN, "clear"), (ORIGIN, "compact")]),
        mode_line("default"),
        prompt(PROMPT, 3),
    ]);
    let reports: Vec<&Event> = cleared
        .events
        .iter()
        .filter(|event| event.data.name() == "session.reported")
        .collect();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].id, reported::<session::Reported>(start));
    assert_eq!(reports[0].at, at(3).parse::<Timestamp>().unwrap());
    assert_eq!(
        reports[0].data,
        Data::SessionReported(session::Reported {
            about: start,
            on: session::ReportOn::Started {
                model: None,
                effort: None,
                account: None,
                derived_from: Some(Vec::new()),
            },
        })
    );
    assert_eq!(
        lineage(&[(ORIGIN, "clear")], &unheld),
        [Vec::<session::Derivation>::new()]
    );
    // The first session named by a fork or a clear is the one that says how the session began.
    assert_eq!(
        lineage(&[(ORIGIN, "clear"), (ORIGIN, "fork")], &unheld),
        [Vec::<session::Derivation>::new()]
    );
    // Where another source wrote the start, the hook's or Hive's own, the transcript still names
    // how the session began: no other source names a fork's origin (D26).
    let held = Holds { started: true };
    assert_eq!(
        lineage(&[(ORIGIN, "clear")], &held),
        [Vec::<session::Derivation>::new()]
    );
    // A compaction names the session itself, and a word that the reading does not know names
    // nothing: no lineage.
    assert!(lineage(&[(SESSION, "compact")], &unheld).is_empty());
    assert!(lineage(&[(ORIGIN, "branch")], &unheld).is_empty());
    assert!(lineage(&[(SESSION, "fork")], &unheld).is_empty());
    assert_eq!(
        lineage(&[(ORIGIN, "fork")], &held),
        lineage(&[(ORIGIN, "fork")], &unheld)
    );
    assert_eq!(lineage(&[(ORIGIN, "fork")], &held).len(), 1);
    // A worker's file names no lineage.
    let worker = observed(&[
        of_worker(derived_from(&[(ORIGIN, "fork")])),
        of_worker(prompt(PROMPT, 3)),
    ]);
    assert!(!kinds(&worker).contains(&"session.reported"));
}

/// An invented transcript of every shape that the importer reads, and of a passed one.
fn invented() -> Vec<Value> {
    vec![
        mode_line("default"),
        prompt(PROMPT, 1),
        json!({"type": "attachment", "attachment": {"type": "date"}, "sessionId": SESSION, "timestamp": at(1), "cwd": FOLDER}),
        answer("req_1", None, 2),
        answer("req_1", Some("toolu_1"), 2),
        result("toolu_1", Some("accept"), 3),
        answer("req_2", Some("toolu_2"), 4),
        mode_line("acceptEdits"),
        answer("req_2", Some("toolu_3"), 4),
        result("toolu_2", Some("accept"), 5),
        result("toolu_3", Some("reject"), 6),
        of_worker(prompt(PROMPT, 7)),
        of_worker(answer("req_3", Some("toolu_4"), 8)),
        of_worker(result("toolu_4", Some("accept"), 9)),
        prompt(LATER_PROMPT, 10),
        answer("req_4", None, 11),
        derived_from(&[(ORIGIN, "fork")]),
        copied(answer("req_5", Some("toolu_5"), 12)),
        result("toolu_5", Some("accept"), 13),
        answer("req_6", None, 14),
        launch("req_7", "toolu_6", Some("Explore"), 15),
        launch("req_8", "toolu_7", Some("Plan"), 16),
        launched("toolu_6", WORKER, "completed", None, 17),
        launched("toolu_7", LATER_WORKER, "async_launched", None, 18),
    ]
}

proptest! {
    #![proptest_config(config())]

    /// The invented transcript cut into parts at any lines, each part read with the resume of the
    /// part before, gives the events and the skipped readings of one pass.
    #[test]
    fn an_invented_transcript_cut_at_any_lines_gives_the_events_of_one_pass(
        cuts in proptest::collection::vec(any::<bool>(), 32),
    ) {
        let lines = invented();
        let clock = SimulatedClock::new(start());
        let known = Holds { started: false };
        let whole = {
            let entropy = SeededEntropy::new(7);
            let cx = Cx::new(node(), &clock, &entropy, &known).with_person(Some(person()));
            ClaudeCode::observing().observe(Input::new(&Source::TranscriptImport, &text(&lines)), &cx).unwrap()
        };
        let entropy = SeededEntropy::new(7);
        let cx = Cx::new(node(), &clock, &entropy, &known).with_person(Some(person()));
        let mut parts: Vec<Vec<Value>> = vec![Vec::new()];
        for (at, line) in lines.iter().enumerate() {
            if let Some(part) = parts.last_mut() {
                part.push(line.clone());
            }
            if cuts[at] {
                parts.push(Vec::new());
            }
        }
        let mut resume: Option<Resume> = None;
        let (mut events, mut skipped) = (Vec::new(), Vec::new());
        for part in parts {
            let source = Source::TranscriptImport;
            let bytes = text(&part);
            let input = match &resume {
                Some(resume) => Input::resumed(&source, &bytes, resume),
                None => Input::new(&source, &bytes),
            };
            let observed = ClaudeCode::observing().observe(input, &cx).unwrap();
            events.extend(observed.events);
            skipped.extend(observed.skipped);
            resume = observed.resume;
        }
        prop_assert_eq!(&events, &whole.events);
        prop_assert_eq!(skipped, whole.skipped);
        prop_assert_eq!(resume, whole.resume);
    }

    /// A part of any bytes, with any resume, reads or is skipped, and never panics.
    #[test]
    fn a_part_of_any_bytes_reads_or_is_skipped(
        bytes in proptest::collection::vec(any::<u8>(), 0..512),
        resume in proptest::option::of("[a-z0-9=,:._-]{1,40}"),
    ) {
        let resume = resume.and_then(Resume::new);
        let observed = observed_with(&bytes, resume.as_ref(), Some(person()), &Holds { started: false });
        prop_assert!(observed.resume.is_some());
    }
}

#[test]
fn the_census_of_two_transcripts_adds_up_by_shape_and_version() {
    let one = text(&[
        mode_line("default"),
        prompt(PROMPT, 1),
        answer("req_1", None, 2),
    ]);
    let two = text(&[
        prompt(LATER_PROMPT, 3),
        json!({"type": "system", "subtype": "a_new_note"}),
    ]);
    let mut both = census(&one);
    both.add(&census(&two));
    let version = hive_adapter::HarnessVersion::from_reported(VERSION).ok();
    let user = Shape {
        kind: "user".into(),
        subtype: None,
    };
    assert_eq!(
        both.known.get(&(user, version.clone())),
        Some(&(super::probe::Known::Read, 2))
    );
    let mode = Shape {
        kind: "permission-mode".into(),
        subtype: None,
    };
    assert_eq!(
        both.known.get(&(mode, None)),
        Some(&(super::probe::Known::Read, 1))
    );
    assert_eq!((both.lines, both.read, both.passed), (5, 4, 0));
    assert_eq!(both.unknown.values().sum::<u64>(), 1);
    assert_eq!(both.skipped_millionths(), 200_000);
}
