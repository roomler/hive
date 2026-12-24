//! The list of tasks, against answers of a daemon written by hand.

use serde_json::{Value, json};

use super::*;
use crate::cli::look::fake::{self, Fake, ran};
use crate::cli::out::text::width_of;

const BODY: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const RUN: u16 = 12;
const DEVELOPER: u16 = 701;

/// The task `n`, with these lines, each with whether it is checked, and these words of its own.
fn task(n: u16, lines: &[(Value, bool)], fields: Value) -> Value {
    let checklist: Vec<Value> = (100..)
        .zip(lines)
        .map(|(n, (by, checked))| {
            let check = json!({
                "at": fake::AT,
                "by": {"kind": "agent", "agent": fake::id::<hive_core::id::AgentId>(DEVELOPER)},
                "evidence": {"kind": "agent", "commit": null, "workspace": null},
            });
            json!({
                "id": fake::id::<hive_core::task::ChecklistItemId>(n),
                "text": BODY,
                "by": by,
                "check": if *checked { check } else { Value::Null },
            })
        })
        .collect();
    let mut view = json!({
        "task": {
            "id": fake::id::<hive_core::task::TaskId>(n),
            "run": fake::id::<hive_core::id::RunId>(RUN),
            "title": BODY,
            "description": null,
            "owner": fake::id::<hive_core::id::AgentId>(DEVELOPER),
            "status": "in_review",
            "checklist": checklist,
            "ticket": null,
            "harness_id": null,
        },
        "session": null,
        "created_at": fake::after(-60),
        "changed_at": fake::after(-3),
    });
    for (name, value) in fields.as_object().expect("the words of a task") {
        view["task"][name] = value.clone();
    }
    view
}

fn holding(tasks: &[Value]) -> Fake {
    let run = fake::run_view(RUN, "ep-7", "shop", 5, (0, 0), 1, 0, None);
    let agent = fake::agent_view(DEVELOPER, RUN, "developer-1");
    let tree = json!({"run": run, "agents": [agent], "sessions": []});
    Fake::new()
        .with("/v1/tasks", fake::page(json!(tasks)))
        .with("/v1/runs/", fake::one(tree))
}

fn agent() -> Value {
    json!({"kind": "agent"})
}

fn person() -> Value {
    json!({"kind": "person"})
}

/// A task of Hive and one of a harness's own list are told apart, each with its owner and its run
/// by their names, how much of its checklist is checked and who has to tick the rest.
#[test]
fn a_task_shows_whose_list_holds_it_and_who_it_waits_for() {
    let script = json!({"kind": "script", "command": BODY});
    let lines = [(agent(), true), (person(), false), (script, false)];
    let mirrored = json!({"harness_id": "3", "title": null, "status": "doing", "owner": null});
    let fake = holding(&[task(1, &lines, json!({})), task(2, &[], mirrored)]);
    let (code, text, errors) = ran(&fake, &["tasks"]);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    let rows: Vec<Vec<&str>> = text
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert_eq!(
        rows,
        [
            vec![
                "1",
                "06070809",
                "hive",
                "developer-1",
                "ep-7",
                "1/3",
                "script,",
                "person",
                "in_review",
                "3m"
            ],
            vec!["2", "06070809", "#3", "-", "ep-7", "-", "-", "doing", "3m"],
        ],
        "{text}"
    );
    assert!(text.lines().all(|line| width_of(line) <= WIDTH), "{text}");
}

/// A dropped task waits for nobody, and a page without a task says so.
#[test]
fn a_dropped_task_waits_for_nobody() {
    let dropped = task(1, &[(person(), false)], json!({"status": "dropped"}));
    let (_, text, _) = ran(&holding(&[dropped]), &["tasks"]);
    assert!(text.contains("0/1") && !text.contains("person"), "{text}");
    let (code, text, _) = ran(&holding(&[]), &["tasks"]);
    assert_eq!((code, text.as_str()), (Code::Done, "No task.\n"));
}

/// Each word asks the API for what it names, and `--json` gives the page as it came and asks for
/// no name.
#[test]
fn the_words_narrow_as_the_api_does() {
    let run = fake::id::<hive_core::id::RunId>(RUN).to_string();
    let agent = fake::id::<hive_core::id::AgentId>(DEVELOPER).to_string();
    let session = fake::id::<hive_core::id::SessionId>(1).to_string();
    let fake = holding(&[task(1, &[], json!({}))]);
    let (code, json, errors) = ran(
        &fake,
        &[
            "tasks",
            "--run",
            &run,
            "--agent",
            &agent,
            "--session",
            &session,
            "--limit",
            "5",
            "--json",
        ],
    );
    assert_eq!(code, Code::Done, "{errors}");
    let page: Value = serde_json::from_str(&json).expect("a page");
    assert_eq!(page["items"].as_array().map(Vec::len), Some(1));
    let asked: Vec<String> = (fake.asked().into_iter())
        .filter(|target| !target.starts_with("/v1/installation"))
        .collect();
    assert_eq!(
        asked,
        [format!(
            "/v1/tasks?run={run}&session={session}&agent={agent}&limit=5"
        )]
    );
}
