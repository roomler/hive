//! A planted value comes through each door of a session: in a prompt, in the input of a call and in its
//! result, plain, in each form that the matcher knows, and inside a string of JSON in a string of JSON. The
//! session is one that Hive launched, and then one that the person started by hand.
//!
//! No answer of the daemon holds a value or a part of one, and no file of its home does: neither the log, nor
//! the bodies, nor what is set aside. In the launched session the prompt is held, the call is refused and the
//! result comes back with the handle, each at the first answer that lets a text go on at all, and in the other
//! nothing is held.

use hive_testkit::canary::{Canary, MARKER, forms_of};
use serde_json::{Value, json};

use crate::daemon::{AGAIN, Answered, Kept, Serving, handle, launched};

/// The seed of the planted values, which is any number.
const SEED: u64 = 30_12;

/// The texts in which `value` is planted: each form of it, and one inside a string of JSON in a string.
fn planted(value: &[u8]) -> Vec<String> {
    let mut texts: Vec<String> = forms_of(value)
        .into_iter()
        .map(|(_, form)| String::from_utf8(form).expect("a form of text"))
        .collect();
    let plain = String::from_utf8(value.to_vec()).expect("a value of text");
    let inside = json!({ "body": json!({ "password": plain }).to_string() });
    texts.push(inside.to_string());
    texts
}

/// The answer to the hook `point` of `session`, with the keys of `more`.
fn answered(kept: &mut Kept, session: &str, point: &str, more: Value) -> Answered {
    let mut hook = json!({
        "session_id": session,
        "transcript_path": format!("/work/{session}/session.jsonl"),
        "cwd": format!("/work/{session}"),
        "hook_event_name": point,
        "prompt_id": "prompt-1",
        "permission_mode": "default",
    });
    let keys = hook.as_object_mut().expect("an object");
    keys.extend(more.as_object().expect("an object").clone());
    if session == launched(0) {
        kept.post(&hook.to_string())
    } else {
        kept.post_by_hand(&hook.to_string())
    }
}

/// The answer to a hook at which no rule is asked, or of a session that the person started.
fn posted(kept: &mut Kept, session: &str, point: &str, more: Value) -> String {
    let answer = answered(kept, session, point, more);
    assert_eq!(answer.status, 200, "{point}: {}", answer.body);
    answer.body
}

/// The first answer to a hook of the launched session that the daemon judged. The harness goes by each of these, so
/// the first counts and no later one. The daemon runs on its real clock, and on a busy machine it may have no time
/// for a hook: it answers `503` then, with which the hook lets nothing go on, and the hook is posted again,
/// [`AGAIN`] times at the most.
fn judged(kept: &mut Kept, session: &str, point: &str, more: Value) -> String {
    for _ in 0..AGAIN {
        let answer = answered(kept, session, point, more.clone());
        if answer.status == 200 {
            return answer.body;
        }
        assert_eq!(answer.status, 503, "{point}: {}", answer.body);
    }
    panic!("nobody judged the {point}");
}

/// Plays a session that meets each of `texts` at each door, and gives the answers at the prompts, at the
/// calls and at the results.
fn played(kept: &mut Kept, session: &str, texts: &[String]) -> [Vec<String>; 3] {
    let is_launched = session == launched(0);
    let ask = if is_launched { judged } else { posted };
    let starts = json!({ "source": "startup" });
    posted(kept, session, "SessionStart", starts);
    let (mut prompts, mut calls, mut results) = (Vec::new(), Vec::new(), Vec::new());
    for (n, text) in texts.iter().enumerate() {
        let prompt = json!({ "prompt": format!("connect with {text} now") });
        prompts.push(ask(kept, session, "UserPromptSubmit", prompt));
        let call = |command: String| {
            json!({
                "tool_name": "Bash",
                "tool_use_id": format!("{session}-{n}"),
                "tool_input": { "command": command },
            })
        };
        let refused = call(format!("deploy --with '{text}'"));
        calls.push(ask(kept, session, "PreToolUse", refused));
        let mut result = call("just show".to_owned());
        result["tool_use_id"] = format!("{session}-result-{n}").into();
        result["tool_response"] = json!({ "stdout": format!("it is {text}\n"), "stderr": "" });
        results.push(ask(kept, session, "PostToolUse", result));
    }
    posted(kept, session, "Stop", json!({ "stop_hook_active": false }));
    posted(kept, session, "SessionEnd", json!({ "reason": "other" }));
    [prompts, calls, results]
}

/// The canary at the doors of a session (the module doc).
#[test]
fn no_planted_value_comes_through_a_door_of_a_session() {
    let canary = Canary::new(SEED, 2);
    let daemon = Serving::start("sanitizer-doors", canary.values().to_vec());
    let mut kept = daemon.kept();
    let sessions = [(launched(0), 0), ("by-hand-doors".to_owned(), 1)];
    let mut answers = Vec::new();
    for (session, n) in &sessions {
        let texts = planted(&canary.values()[*n]);
        answers.push(played(&mut kept, session, &texts));
    }
    drop(kept);
    let home = daemon.stop();
    for (at, answer) in answers.iter().flatten().flatten().enumerate() {
        let found = canary.search("an answer", answer.as_bytes());
        assert_eq!(found, [], "the answer {at} holds a value");
    }
    let found = canary
        .search_tree(home.folder(), &[])
        .unwrap_or_else(|why| panic!("the home is not searched: {why}"));
    assert_eq!(found, [], "a file of the home holds a value");
    let [launched, by_hand] = answers.try_into().expect("two sessions");
    let [prompts, calls, results] = launched;
    let handle = handle(0);
    for prompt in &prompts {
        assert!(prompt.contains(r#""decision":"block""#), "{prompt}");
        assert!(prompt.contains(&handle), "{prompt}");
    }
    for call in &calls {
        assert!(call.contains(r#""permissionDecision":"deny""#), "{call}");
        assert!(call.contains(&handle), "{call}");
    }
    for result in &results {
        assert!(result.contains("updatedToolOutput"), "{result}");
        assert!(result.contains(&handle), "{result}");
    }
    for answer in by_hand.iter().flatten() {
        for word in ["block", "deny", "updatedToolOutput", "vault:"] {
            assert!(
                !answer.contains(word),
                "a session by hand is held: {answer}"
            );
        }
    }
}

/// The search of the test finds a value where one stands, so that nothing found says something.
#[test]
fn the_search_finds_what_is_planted() {
    let canary = Canary::new(SEED, 2);
    let value = &canary.values()[1];
    assert!(value.starts_with(MARKER.as_bytes()));
    for text in planted(value) {
        assert_ne!(canary.search("a text", text.as_bytes()), []);
    }
}
