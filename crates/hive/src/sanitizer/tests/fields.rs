//! What the readers of Claude Code make of a line of which a field was withheld. Whoever knows something
//! by a string reads an empty one in its place ([`hive_rules::sanitizer::Input::emptied`]), and none may be
//! taken for something else: the call of a worker for one of the session's own agent, or a count that
//! nobody read for zero. The lines are invented.

use hive_adapter::{Adapter as _, Cx, Input, Known, Skipped, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_claude::hooks::OWN_AGENT;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::Source;
use hive_core::id::{ExternalId, NodeId, SessionId};
use hive_core::spine::EndCause;
use hive_rules::sanitizer::input;
use serde_json::{Value, json};

use super::super::Values;
use super::{at, guarding};

/// Hive holds no session.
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

/// The events that the reader of `source` makes of `line`, each without its id, which can be a made one,
/// and what it skipped.
fn read(source: &Source, line: &[u8]) -> (Vec<Value>, Vec<Skipped>) {
    let (clock, entropy) = (SimulatedClock::new(at(0)), SeededEntropy::new(7));
    let cx = Cx::new(NodeId::new(at(7), [2; 10]), &clock, &entropy, &Nothing);
    let mut line = line.to_vec();
    line.push(b'\n');
    let observed = ClaudeCode::observing()
        .observe(Input::new(source, &line), &cx)
        .expect("a source of the adapter");
    let events = observed.events.iter().map(|event| {
        let mut event = serde_json::to_value(event).expect("an event is JSON");
        event.as_object_mut().expect("an object").remove("id");
        event
    });
    (events.collect(), observed.skipped)
}

/// A hook at `point` with these fields beside those of every hook.
fn hook(point: &str, more: Value) -> Value {
    let mut hook = json!({
        "hook_event_name": point,
        "session_id": "s-1",
        "transcript_path": "/srv/acme/s-1.jsonl",
        "cwd": "/srv/acme",
    });
    let (Some(fields), Value::Object(more)) = (hook.as_object_mut(), more) else {
        panic!("the fields of {point}");
    };
    fields.extend(more);
    hook
}

/// A call of a worker, before and after it.
fn call(point: &str) -> Value {
    let more = json!({
        "prompt_id": "p-1",
        "agent_id": "a-1",
        "agent_type": "reviewer",
        "tool_name": "Read",
        "tool_input": { "file_path": "/srv/acme/notes.md" },
        "tool_response": {},
        "tool_use_id": "toolu_1",
    });
    hook(point, more)
}

/// An answer of a worker in a transcript, or of the session's own agent.
fn answer(worker: bool) -> Value {
    let mut answer = json!({
        "type": "assistant",
        "sessionId": "s-1",
        "cwd": "/srv/acme",
        "isSidechain": worker,
        "requestId": "req_1",
        "timestamp": "2030-01-07T08:00:02.033Z",
        "uuid": "u-1",
        "version": "2.1.332",
        "message": {
            "model": "model-a",
            "role": "assistant",
            "content": [],
            "usage": {
                "input_tokens": 2,
                "output_tokens": 50,
                "cache_read_input_tokens": 4000,
                "cache_creation_input_tokens": 300,
            },
        },
    });
    if worker {
        answer["agentId"] = "a-1".into();
    }
    answer
}

/// `line` as whoever knows something by it reads it where `field` was withheld.
fn without(line: &Value, field: &str, values: &Values) -> Vec<u8> {
    let mut held = line.clone();
    // More layers of escapes than are read.
    *held.pointer_mut(field).expect("a field of the line") =
        format!("x\\{}", "x5c".repeat(40)).into();
    let held = input(held.to_string().as_bytes(), values).expect("it is withheld");
    assert_eq!(held.withheld().len(), 1, "{field}: {held:?}");
    held.emptied()
}

/// Of a line without the field nothing is known that the whole line does not say, and less than that. The
/// reader says what it left out, but for the folder of a line of a transcript, since a later line of the
/// session can name it. Whoever gave the line tells the person of that as of all that was withheld.
#[test]
fn a_field_that_was_withheld_is_taken_for_nothing_else() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let values = sanitizer.values().expect("the vault is open");
    let counts = [
        "input_tokens",
        "output_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ]
    .map(|count| format!("/message/usage/{count}"));
    let counts: Vec<&str> = counts.iter().map(String::as_str).collect();
    let of_a_call = [
        "/session_id",
        "/prompt_id",
        "/agent_id",
        "/tool_use_id",
        "/tool_name",
    ];
    let start = json!({ "source": "startup", "model": "model-a" });
    let prompt = json!({ "prompt_id": "p-1", "prompt": "Deliver the ticket." });
    let cases: [(Source, Value, &[&str]); 8] = [
        (
            Source::Hook,
            hook("SessionStart", start),
            &["/session_id", "/cwd"],
        ),
        (
            Source::Hook,
            hook("UserPromptSubmit", prompt),
            &["/session_id", "/prompt_id"],
        ),
        (Source::Hook, call("PreToolUse"), &of_a_call),
        (Source::Hook, call("PostToolUse"), &of_a_call),
        (
            Source::TranscriptImport,
            answer(true),
            &["/sessionId", "/agentId", "/requestId"],
        ),
        (
            Source::TranscriptImport,
            answer(false),
            &["/sessionId", "/requestId"],
        ),
        (Source::TranscriptImport, answer(false), &counts),
        (Source::TranscriptImport, answer(false), &["/cwd"]),
    ];
    for (source, line, fields) in cases {
        let (whole, said) = read(&source, line.to_string().as_bytes());
        for &field in fields {
            let (events, skipped) = read(&source, &without(&line, field, &values));
            let known = events.iter().all(|event| whole.contains(event));
            assert!(
                known && events.len() < whole.len(),
                "{field}: {events:#?} of {whole:#?}"
            );
            let says = skipped.len() > said.len();
            assert_eq!(
                says,
                field != "/cwd" || source == Source::Hook,
                "{field}: {skipped:?}"
            );
        }
    }
}

/// Two fields say something by an empty string, or are done without. Claude Code gives its own agent an
/// empty type, so the end of a worker whose type was withheld is told of none, and its reader says so in
/// the words for that agent. A line of a transcript whose time does not read has that of its reading, and
/// the reader says nothing of it. So whoever gives the line tells the person what was withheld.
#[test]
fn two_fields_that_were_withheld_are_read_as_empty() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let values = sanitizer.values().expect("the vault is open");
    let of_worker = json!({ "prompt_id": "p-1", "agent_id": "a-1", "agent_type": "reviewer" });
    let end = hook("SubagentStop", of_worker);
    let finished = |events: &[Value]| {
        let mut kinds = events.iter().map(|event| &event["kind"]);
        kinds.any(|kind| kind == "agent.finished")
    };
    let (whole, _) = read(&Source::Hook, end.to_string().as_bytes());
    assert!(finished(&whole), "{whole:#?}");
    let (events, skipped) = read(&Source::Hook, &without(&end, "/agent_type", &values));
    assert!(!finished(&events), "{events:#?}");
    assert!(skipped.contains(&OWN_AGENT), "{skipped:?}");

    let line = answer(false);
    let (mut whole, said) = read(&Source::TranscriptImport, line.to_string().as_bytes());
    let emptied = without(&line, "/timestamp", &values);
    let (mut events, skipped) = read(&Source::TranscriptImport, &emptied);
    assert_eq!(skipped, said);
    let times = |events: &mut Vec<Value>| -> Vec<Value> {
        let times = events.iter_mut().map(|event| event["at"].take());
        times.collect()
    };
    let (stated, now) = (times(&mut whole), times(&mut events));
    assert!(!whole.is_empty() && stated.iter().all(|time| !now.contains(time)));
    assert_eq!(events, whole, "the same but for the time");
}
