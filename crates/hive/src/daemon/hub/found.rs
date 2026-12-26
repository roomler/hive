//! What the hub records of the secrets that stand in a hook, where no rule of the sanitizer acted
//! (`crate::sanitizer::noticed`): one event for each secret in a prompt, a call or a result, and one item of
//! the inbox for a secret and a session. The values are invented.

use std::sync::Arc;

use hive_claude::adapter::ClaudeCode;
use hive_core::body::BodyRef;
use hive_rules::sanitizer::rules::{PROMPT, RESULT};
use hive_store::contract::{Blobs as _, Writer as _};
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::asked::{Launched, WITHIN, no_bash};
use super::testing::{Hubbed, PORT, hub_with};
use super::{Given, Hub, Request, Served};
use crate::daemon::diagnostics::{Diagnostics, Queue};
use crate::daemon::spool::Note;
use crate::daemon::stamp::STAMP;
use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

/// A second value of the vault, and its handle.
const OTHER: &str = "planted-other-value";
const OTHER_HANDLE: &str = "vault:shop/api";

/// A release that the adapter was tested against, as the hook of a launch states it.
const TESTED: &str = "2.1.346";

/// A hub of Claude Code over a store that holds `texts`, whose vault guards two values, and which raises
/// items where `on` says so.
fn hubbed(on: bool, texts: Vec<String>) -> Hubbed {
    heard(on, texts).0
}

/// The same hub, with what its daemon says in its log.
fn heard(on: bool, texts: Vec<String>) -> (Hubbed, Queue) {
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, VALUE), (OTHER_HANDLE, OTHER)]);
    sanitizer.ready();
    let (diagnostics, queue) = Diagnostics::new();
    let hubbed = hub_with(7, move |mut parts, token| {
        parts.adapters = vec![Arc::new(ClaudeCode::observing())];
        parts.diagnostics = diagnostics;
        parts.door.steer = on;
        parts.store.append(texts).expect("the store takes the log");
        Hub::with(
            parts,
            Given {
                token: Some(token),
                guard: Some(sanitizer),
                ..Given::default()
            },
        )
    });
    (hubbed, queue)
}

/// The hook `point` of the session `s1`, which the person started, with `more` in its input.
fn hook(point: &str, more: &Value) -> Vec<u8> {
    let mut input = json!({
        "hook_event_name": point,
        "session_id": "s1",
        "prompt_id": "p1",
        "cwd": format!("/srv/{VALUE}/shop"),
    });
    for (key, value) in more.as_object().expect("an object") {
        input[key] = value.clone();
    }
    input.to_string().into_bytes()
}

/// The stamp of the `n`-th hook.
fn stamp(n: u8) -> String {
    let at = 1_893_484_800_000 + u64::from(n) * 1_000;
    format!("{at}.{}", format!("{n:02x}").repeat(16))
}

/// Posts the hook, stamped `n` seconds after the start of the case, which is answered with nothing.
fn post(hubbed: &mut Hubbed, n: u8, point: &str, more: &Value) {
    let (token, stamp) = (hubbed.token.clone(), stamp(n));
    let path = "/hooks/claude-code";
    let answer = hubbed.ask("POST", path, &token, &[(STAMP, &stamp)], &hook(point, more));
    assert_eq!((answer.status, answer.body.len()), (200, 0), "{answer:?}");
}

/// A call `id` of `Bash` with `command`, and with the result `result` where it has one.
fn call(id: &str, command: &str, result: Option<&str>) -> Value {
    let mut call = json!({
        "tool_name": "Bash",
        "tool_use_id": id,
        "tool_input": { "command": command },
    });
    if let Some(result) = result {
        call["tool_response"] = json!({ "stdout": result, "stderr": "" });
    }
    call
}

/// A turn in which one value goes into a prompt and comes back in two results, and another stands in the
/// input of a call alone.
fn turn(hubbed: &mut Hubbed) {
    post(hubbed, 1, "SessionStart", &json!({ "source": "startup" }));
    post(
        hubbed,
        2,
        "UserPromptSubmit",
        &json!({ "prompt": format!("use {VALUE}") }),
    );
    let with = format!("deploy {OTHER}");
    post(hubbed, 3, "PreToolUse", &call("t1", &with, None));
    post(hubbed, 4, "PostToolUse", &call("t1", &with, Some("done")));
    let shown = format!("{VALUE} and {VALUE}");
    for (n, id) in [(5, "t2"), (7, "t3")] {
        post(hubbed, n, "PreToolUse", &call(id, "cat notes", None));
        post(
            hubbed,
            n + 1,
            "PostToolUse",
            &call(id, "cat notes", Some(&shown)),
        );
    }
    let batch = json!({ "tool_calls": [call("t3", "cat notes", Some(&shown))] });
    post(hubbed, 9, "PostToolBatch", &batch);
    post(
        hubbed,
        10,
        "Stop",
        &json!({ "last_assistant_message": VALUE }),
    );
}

/// The events of the log whose kind begins with `kind`, each with its kind and its data.
fn of_kind(hubbed: &Hubbed, kind: &str) -> Vec<Value> {
    (hubbed.texts().iter())
        .map(|text| serde_json::from_str::<Value>(text).expect("an event reads"))
        .filter(|event| {
            event["kind"]
                .as_str()
                .is_some_and(|of| of.starts_with(kind))
        })
        .collect()
}

/// Each secret has an event that says how far it came: into the model by the prompt and by each result, and
/// no further than the log by the input of a call. The folder of the session holds a value in every hook and
/// writes nothing, and what the hook of a batch and the end of the turn repeat counts no second time.
#[test]
fn each_secret_in_a_prompt_a_call_or_a_result_has_its_event() {
    let mut hubbed = hubbed(false, Vec::new());
    turn(&mut hubbed);
    let (db, api) = (
        json!({ "kind": "handle", "handle": HANDLE }),
        json!({ "kind": "handle", "handle": OTHER_HANDLE }),
    );
    let found = of_kind(&hubbed, "secret.");
    let said: Vec<(&Value, &Value)> = (found.iter())
        .map(|event| (&event["kind"], &event["data"]))
        .collect();
    let exposed = |call: &str| json!({ "secret": db, "harness_id": call, "tool": "Bash" });
    let is = [
        (
            json!("secret.passed"),
            json!({ "door": { "kind": "typed_prompt" }, "secret": db, "event": null }),
        ),
        (
            json!("secret.caught"),
            json!({ "secret": api, "door": { "kind": "stored" }, "action": "replaced" }),
        ),
        (json!("secret.exposed"), exposed("t2")),
        (json!("secret.exposed"), exposed("t3")),
    ];
    assert_eq!(said, is.each_ref().map(|(kind, data)| (kind, data)));
    // Each names the session and the turn, as the event of the input beside it does.
    for event in &found {
        for of in ["run", "agent", "session", "turn"] {
            assert!(!event[of].is_null(), "{of}: {event}");
        }
        assert_eq!(event["source"], "hive");
    }
    assert!(
        !hubbed.texts().concat().contains(VALUE),
        "the log holds a value"
    );
    assert_eq!(
        of_kind(&hubbed, "needs_you."),
        Vec::<Value>::new(),
        "the items are off"
    );
}

/// Each text is looked at in its own hook. The hook of a typed command repeats the line that was typed, and tells nothing.
/// The words with which a request failed are those of no call, though one stands.
#[test]
fn a_secret_is_told_by_the_hook_of_its_own_text() {
    let (mut hubbed, queue) = heard(false, Vec::new());
    let typed = format!("/deploy {VALUE}");
    let expands = json!({
        "expansion_type": "slash_command", "command_name": "deploy", "command_args": VALUE,
        "command_source": "projectSettings", "prompt": typed,
    });
    let failed = json!({
        "tool_name": "Bash", "tool_use_id": "t1", "tool_input": { "command": "ls" },
        "error": format!("exit 1: {OTHER}"),
    });
    for (n, (point, more, is)) in (1..).zip([
        (
            "UserPromptSubmit",
            json!({ "prompt": typed }),
            Some(("secret.passed", HANDLE)),
        ),
        ("UserPromptExpansion", expands, None),
        ("PreToolUse", call("t1", "ls", None), None),
        (
            "PostToolUseFailure",
            failed,
            Some(("secret.exposed", OTHER_HANDLE)),
        ),
        ("PreToolUse", call("t2", "ls", None), None),
        (
            "StopFailure",
            json!({ "error": format!("bad request {VALUE}") }),
            None,
        ),
    ]) {
        let from = of_kind(&hubbed, "secret.").len();
        post(&mut hubbed, n, point, &more);
        let told = of_kind(&hubbed, "secret.").split_off(from);
        let told: Vec<(&str, &str)> = (told.iter())
            .map(|event| {
                let (kind, secret) = (&event["kind"], &event["data"]["secret"]["handle"]);
                (
                    kind.as_str().expect("a kind"),
                    secret.as_str().expect("a handle"),
                )
            })
            .collect();
        assert_eq!(told, Vec::from_iter(is), "{point}, the hook {n}");
        assert_eq!(queue.taken(), "", "{point}, the hook {n}");
    }
}

/// A prompt that names no turn makes no event, so the log of the daemon says that a secret stood in it, and names
/// neither the secret nor its handle. It says nothing of one with a turn, whose event says it.
#[test]
fn a_secret_that_no_event_can_tell_is_said_in_the_log_of_the_daemon() {
    let (mut hubbed, queue) = heard(false, Vec::new());
    let prompt = json!({ "prompt": format!("use {VALUE} and {OTHER}") });
    post(&mut hubbed, 1, "UserPromptSubmit", &prompt);
    assert_eq!(of_kind(&hubbed, "secret.").len(), 2);
    assert_eq!(queue.taken(), "");
    let mut without = prompt;
    without["prompt_id"] = Value::Null;
    post(&mut hubbed, 2, "UserPromptSubmit", &without);
    assert_eq!(of_kind(&hubbed, "secret.").len(), 2, "no event tells it");
    let said = queue.taken();
    assert!(said.contains("2 of the secrets"), "{said}");
    for hidden in [VALUE, OTHER, HANDLE, OTHER_HANDLE] {
        assert!(!said.contains(hidden), "{said}");
    }
}

/// The spool keeps a hook whose shim got no answer of the rules. Where no daemon took it, the prompt or the result
/// went on, and the person is told what the model read. Where the shim held it back in the name of a rule of the
/// sanitizer, nothing went on, and the log says what the shim did.
#[test]
fn a_hook_of_the_spool_says_whether_its_text_went_on() {
    let prompt = json!({ "prompt": format!("use {VALUE}") });
    let result = call("t1", "cat notes", Some(VALUE));
    for (point, more, rule, asked, went) in [
        ("UserPromptSubmit", &prompt, PROMPT, "hold", "secret.passed"),
        ("PostToolUse", &result, RESULT, "rewrite", "secret.exposed"),
    ] {
        for closed in [None, Some(rule.to_owned())] {
            let home = Home::new("found-late").expect("a home of the test");
            let mut hubbed = hubbed(true, Vec::new());
            hubbed.hub.ruled_by(no_bash(&home), WITHIN);
            hubbed.hub.launched_by(Launched::with("s1", TESTED));
            let is_held_back = closed.is_some();
            let note = Note {
                closed,
                stated: Some(TESTED.to_owned()),
                ..Note::default()
            };
            let served = hubbed.hub.serve_spooled(
                &Request {
                    method: "POST",
                    path: "/hooks/claude-code",
                    query: "",
                    headers: &[
                        ("Host", &format!("127.0.0.1:{PORT}")),
                        ("Authorization", &hubbed.token.clone()),
                        (STAMP, &stamp(1)),
                    ],
                    body: &hook(point, more),
                },
                &note,
                None,
                None,
            );
            let Served::Waits(waiting) = served else {
                panic!("a hook of the spool is a job of the hub");
            };
            let kept = waiting.kept_now();
            assert_eq!(hubbed.hub.answer_kept(kept).status, 200);
            let kinds: Vec<Value> = (of_kind(&hubbed, "secret.").iter())
                .map(|event| event["kind"].clone())
                .collect();
            let items = of_kind(&hubbed, "needs_you.raised").len();
            let decided: Vec<Value> = (of_kind(&hubbed, "rule.decided").iter())
                .map(|event| json!([event["data"]["rule"], event["data"]["asked"]]))
                .collect();
            if is_held_back {
                assert_eq!((kinds, items), (vec![json!("secret.caught")], 0), "{point}");
                assert_eq!(decided, [json!([rule, asked])], "{point}");
            } else {
                assert_eq!((kinds, items), (vec![json!(went)], 1), "{point}");
                assert_eq!(decided, Vec::<Value>::new(), "{point}");
            }
            assert!(!hubbed.texts().concat().contains(VALUE), "{point}");
        }
    }
}

/// Three times the same secret raises one item, and so does one that the model wrote into a call. Each names the
/// handle and how it got there, and never the value.
#[test]
fn each_secret_that_a_model_knows_raises_one_item() {
    let mut hubbed = hubbed(true, Vec::new());
    turn(&mut hubbed);
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(raised.len(), 2, "{raised:?}");
    let store = hubbed.hub.into_store().expect("the store");
    for (item, handle, how) in [
        (&raised[0], HANDLE, "in a prompt"),
        (&raised[1], OTHER_HANDLE, "in the input of a call"),
    ] {
        let data = &item["data"];
        let secret = json!({ "kind": "handle", "handle": handle });
        assert_eq!(data["kind"], json!({ "kind": "secret", "secret": secret }));
        let question: BodyRef =
            serde_json::from_value(data["question"].clone()).expect("a reference");
        let words = String::from_utf8(store.get(&question).expect("a body")).expect("words");
        assert!(words.contains(handle) && words.contains(how), "{words}");
        assert!(!words.contains(VALUE) && !words.contains(OTHER), "{words}");
    }
}

/// A hook that comes again out of the spool to another daemon, since the one that took it ended before it
/// answered, writes nothing that the log has.
#[test]
fn a_hook_that_comes_again_writes_no_second_event() {
    let mut first = hubbed(false, Vec::new());
    turn(&mut first);
    let before = first.texts();
    let mut second = hubbed(false, before.clone());
    let shown = format!("{VALUE} and {VALUE}");
    let (token, stamp) = (second.token.clone(), stamp(6));
    let served = second.hub.serve_spooled(
        &Request {
            method: "POST",
            path: "/hooks/claude-code",
            query: "",
            headers: &[
                ("Host", &format!("127.0.0.1:{PORT}")),
                ("Authorization", &token),
                (STAMP, &stamp),
            ],
            body: &hook("PostToolUse", &call("t2", "cat notes", Some(&shown))),
        },
        &Note::default(),
        None,
        None,
    );
    let Served::Waits(waiting) = served else {
        panic!("a hook of the spool is a job of the hub");
    };
    let kept = waiting.kept_now();
    assert_eq!(second.hub.answer_kept(kept).status, 200);
    let again: Vec<String> = second.texts();
    assert_eq!(again.len(), before.len(), "{:?}", again.last());
}
