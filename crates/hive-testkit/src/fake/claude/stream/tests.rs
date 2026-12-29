use std::collections::BTreeSet;
use std::ffi::OsString;

use hive_adapter::HarnessVersion;
use hive_adapter::suite::StandIn;

use super::*;
use crate::fake::args::live::{Process, Scratch, the_program};
use crate::fake::args::{DIALECT, HOME};
use crate::fake::engine::{Engine, Next};
use crate::fake::install::{Folder, Install};
use crate::fake::script::example::{START_MS, script};
use crate::fake::script::{Awaited, Timed};

/// The flags with which Hive starts a headless session `coordinator`.
const HEADLESS: &[&str] = &[
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--replay-user-messages",
    "--permission-prompt-tool",
    "stdio",
    "--session-id",
    "coordinator",
];

/// The roles of the tests, as `--agents` gives them.
const ROLES: &str =
    r#"{"reviewer":{"description":"Reviews a change.","prompt":"Review the change."}}"#;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// `HEADLESS` with these flags after it.
fn headless(more: &[&'static str]) -> Vec<&'static str> {
    HEADLESS.iter().chain(more).copied().collect()
}

/// A start of Claude Code with these flags, or the test fails.
fn started(flags: &[&str]) -> Started {
    Claude
        .started(&args(flags))
        .unwrap_or_else(|why| panic!("the start {flags:?} is refused: {why}"))
}

/// A script of the session `coordinator` of Claude Code, of these steps.
fn of_claude(steps: Vec<(u64, Step)>) -> Script {
    Script {
        harness: HARNESS.into(),
        ..script(steps)
    }
}

/// One model request.
fn request(input: u64, output: u64, takes_ms: u64) -> Step {
    Step::Request(Usage {
        input,
        cache_read: 10,
        cache_write: 5,
        output,
        takes_ms,
        model: None,
    })
}

/// A session of one turn: it starts, prompts, makes a request, ends its turn and ends.
fn one_turn() -> Script {
    of_claude(vec![
        (0, Step::Start { resumed_from: None }),
        (
            0,
            Step::Prompt {
                text: "Review the change.".into(),
                nobody: false,
            },
        ),
        (1000, request(100, 20, 800)),
        (2000, Step::Stop),
        (3000, Step::End { exit: 0 }),
    ])
}

/// What a session of this script writes on its stream, each line read as JSON, from the step at
/// `going_on` until it waits or ends, in the dialect of the stream started with these flags and
/// this key, and the count of what it said on its hooks.
fn played(script: Script, flags: &[&str], key: KeySource, going_on: u64) -> (Vec<Value>, usize) {
    let stream = Stream::new(started(flags), key);
    let surfaces = Surfaces(vec![Surface::HookCommand, Surface::Stream]);
    let mut engine = Engine::new(script, Box::new(stream), surfaces).going_on_at(going_on);
    let mut lines = Vec::new();
    let mut hooks = 0;
    while let Next::Say(emitted) = engine.step() {
        for one in emitted {
            if one.surface == Surface::Stream {
                let text = String::from_utf8(one.bytes).expect("a line of the stream is text");
                let line = text
                    .strip_suffix('\n')
                    .filter(|line| !line.contains('\n'))
                    .unwrap_or_else(|| panic!("{text:?} is not one line with its line feed"));
                lines.push(serde_json::from_str(line).expect("a line of the stream is JSON"));
                assert!(!one.answered, "a line of the stream waits for no answer");
            } else {
                hooks += 1;
                if one.answered {
                    engine.answered(one.surface, b"{}");
                }
            }
        }
    }
    (lines, hooks)
}

/// The kind of each line: its type, and its subtype where it has one.
fn kinds(lines: &[Value]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            let kind = line["type"].as_str().unwrap_or("?");
            match line.get("subtype").and_then(Value::as_str) {
                Some(subtype) => format!("{kind}/{subtype}"),
                None => kind.to_owned(),
            }
        })
        .collect()
}

#[test]
fn the_flags_of_the_stream_are_taken_and_held_to_the_rules_of_claude_code() {
    let taken = started(&headless(&[
        "--permission-mode",
        "plan",
        "--effort",
        "high",
        "--agents",
        ROLES,
        "--agent",
        "reviewer",
        "--model",
        "model-a",
    ]));
    assert!(speaks(&taken));
    assert_eq!(
        (
            taken.print,
            taken.input_format.as_deref(),
            taken.verbose,
            taken.replay,
            taken.prompt_tool.as_deref(),
        ),
        (true, Some(FORMAT), true, true, Some(PROMPT_TOOL))
    );
    assert_eq!(
        (
            taken.permission_mode.as_deref(),
            taken.effort.as_deref(),
            taken.agents.as_deref(),
            taken.agent.as_deref(),
            taken.id(),
        ),
        (
            Some("plan"),
            Some("high"),
            Some(ROLES),
            Some("reviewer"),
            Ok("coordinator".to_owned())
        )
    );
    for mode in MODES {
        assert!(
            Claude
                .started(&args(&headless(&["--permission-mode", mode])))
                .is_ok()
        );
    }
    assert!(!speaks(&started(&["-p", "--session-id", "s1"])));
    let without_role = r#"{"reviewer":{"description":"Reviews a change."}}"#;
    for refused in [
        vec![
            "-p",
            "--output-format",
            "json",
            "--verbose",
            "--session-id",
            "s1",
        ],
        vec![
            "-p",
            "--output-format",
            "stream-json",
            "--input-format",
            "text",
            "--verbose",
        ],
        vec!["-p", "--input-format", "stream-json", "--session-id", "s1"],
        vec![
            "--output-format",
            "stream-json",
            "--verbose",
            "--session-id",
            "s1",
        ],
        vec!["-p", "--output-format", "stream-json", "--session-id", "s1"],
        vec![
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--replay-user-messages",
        ],
        vec![
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-prompt-tool",
            "stdio",
        ],
        headless(&["--permission-prompt-tool", "stdio"]),
        headless(&["--verbose"]),
        vec![
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-prompt-tool",
            "mcp__hive__ask",
        ],
        headless(&["--permission-mode", "everything"]),
        headless(&["--agents", "[]"]),
        headless(&["--agents", without_role]),
        headless(&["--agents", ROLES, "--agent", "developer"]),
        headless(&["--agent", "reviewer"]),
        headless(&["--effort"]),
        headless(&["--max-budget-usd"]),
        headless(&["--max-budget-usd", "0"]),
        headless(&["--max-budget-usd", "0.000000"]),
        headless(&["--max-budget-usd", "two"]),
        vec!["--session-id", "s1", "--max-budget-usd", "2"],
    ] {
        assert!(
            Claude.started(&args(&refused)).is_err(),
            "{refused:?} is taken"
        );
    }
}

/// A process counts what it spends from its own start, and the end of the turn that reaches its cap says so, as
/// does the end of each later one. A process that has room left, or no cap, ends its turns as before.
#[test]
fn a_process_that_has_spent_its_cap_says_so_at_the_end_of_each_turn() {
    let prompt = |text: &str| Step::Prompt {
        text: text.into(),
        nobody: false,
    };
    let turns = || {
        of_claude(vec![
            (0, Step::Start { resumed_from: None }),
            (0, prompt("The first part.")),
            (1000, request(100, 20, 800)),
            (2000, Step::Stop),
            (3000, prompt("The second part.")),
            (4000, request(100, 30, 800)),
            (5000, Step::Stop),
            (6000, prompt("The third part.")),
            (7000, request(100, 1, 800)),
            (8000, Step::Stop),
            (9000, Step::End { exit: 0 }),
        ])
    };
    let ends = |most: Option<&'static str>, going_on: u64| {
        let flags = headless(&most.map_or_else(Vec::new, |most| vec!["--max-budget-usd", most]));
        let (lines, _) = played(turns(), &flags, KeySource::None, going_on);
        lines
            .into_iter()
            .filter(|line| line["type"] == json!("result"))
            .map(|line| {
                let answers = line.get("result").is_some();
                assert_eq!(line["is_error"], json!(!answers), "{line}");
                (
                    line["subtype"].as_str().unwrap_or("?").to_owned(),
                    answers,
                    line["total_cost_usd"].clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let went = |cost: f64| ("success".to_owned(), true, json!(cost));
    let over = |cost: f64| ("error_max_budget_usd".to_owned(), false, json!(cost));
    // Twenty tokens, then thirty, then one, at ten micro-dollars each.
    assert_eq!(
        ends(Some("0.000500"), 0),
        [went(0.0002), over(0.0005), over(0.00051)],
        "the second turn reaches the cap"
    );
    assert_eq!(
        ends(Some("0.000501"), 0),
        [went(0.0002), went(0.0005), over(0.00051)],
        "one micro-dollar more leaves room for the third"
    );
    assert_eq!(
        ends(Some("0.000500"), 4),
        [went(0.0003), went(0.00031)],
        "a process that goes on counts from its own start"
    );
    let free = ("success".to_owned(), true, json!(0));
    assert_eq!(ends(None, 0), [free.clone(), free.clone(), free]);
}

#[test]
fn init_says_the_version_the_mode_the_roles_and_where_the_key_comes_from() {
    assert_eq!(KeySource::of(None), KeySource::None);
    assert_eq!(KeySource::of(Some(OsStr::new(""))), KeySource::None);
    assert_eq!(
        KeySource::of(Some(OsStr::new("sk-invented"))),
        KeySource::Variable
    );
    let flags = headless(&["--permission-mode", "plan", "--agents", ROLES]);
    for (key, word) in [
        (KeySource::None, "none"),
        (KeySource::Variable, "ANTHROPIC_API_KEY"),
    ] {
        let (lines, _) = played(one_turn(), &flags, key, 0);
        let init = &lines[0];
        assert_eq!(kinds(&lines[..1]), ["system/init"]);
        assert_eq!(
            (
                init["apiKeySource"].as_str(),
                init["claude_code_version"].as_str(),
                init["permissionMode"].as_str(),
                init["session_id"].as_str(),
                init["model"].as_str(),
                init["cwd"].as_str(),
            ),
            (
                Some(word),
                Some("1.0.0"),
                Some("plan"),
                Some("coordinator"),
                Some("model-a"),
                Some("shop-backend")
            )
        );
        assert_eq!(init["agents"], json!(["reviewer"]));
        assert!(
            init["tools"]
                .as_array()
                .is_some_and(|tools| !tools.is_empty())
        );
    }
    let (lines, _) = played(one_turn(), HEADLESS, KeySource::None, 0);
    assert_eq!(lines[0]["permissionMode"], json!("default"));
    assert_eq!(lines[0]["agents"], json!([]));
}

#[test]
fn each_step_writes_its_lines_of_the_stream() {
    let failed = Step::Tool {
        id: "coordinator.t2".into(),
        name: "Read".into(),
        input: r#"{"file_path":"notes.md"}"#.into(),
        takes_ms: 100,
        ends: ToolEnd::Failure {
            text: "no such file".into(),
        },
    };
    let script = of_claude(vec![
        (0, Step::Start { resumed_from: None }),
        (
            0,
            Step::Prompt {
                text: "Deliver the ticket.".into(),
                nobody: false,
            },
        ),
        (1000, request(1200, 900, 4000)),
        (
            6000,
            crate::fake::script::example::tool("coordinator.t1", "cargo test"),
        ),
        (46_000, failed),
        (
            46_200,
            Step::Permission {
                id: "coordinator.p1".into(),
                tool: "Bash".into(),
                input: "git push".into(),
            },
        ),
        (
            50_000,
            Step::Decided {
                id: "coordinator.p1".into(),
                tool: "Bash".into(),
                verdict: Decision::Deny,
            },
        ),
        (
            51_000,
            Step::Question {
                id: "coordinator.q1".into(),
                text: "Which branch?".into(),
            },
        ),
        (
            52_000,
            Step::Limit {
                window: "five_hour".into(),
                used_percent: 80,
                resets_at_ms: 3_600_000,
            },
        ),
        (53_000, request(300, 100, 1000)),
        (60_000, Step::Stop),
        (61_000, Step::End { exit: 0 }),
    ]);
    let (lines, hooks) = played(script, HEADLESS, KeySource::None, 0);
    assert_eq!(
        kinds(&lines),
        [
            "system/init",
            "user",
            "assistant",
            "assistant",
            "user",
            "assistant",
            "user",
            "control_request",
            "system/permission_denied",
            "control_request",
            "rate_limit_event",
            "assistant",
            "result/success",
        ]
    );
    assert_eq!(
        hooks, 2,
        "the hooks of the start and of the end are said beside the stream"
    );
    assert_eq!(
        lines[1]["message"],
        json!({ "role": "user", "content": "Deliver the ticket." })
    );
    let answer = &lines[2]["message"];
    assert_eq!(
        (answer["id"].as_str(), answer["model"].as_str()),
        (Some("msg_000000000000000000000002"), Some("model-a"))
    );
    assert_eq!(
        answer["usage"],
        json!({
            "input_tokens": 1200,
            "cache_creation_input_tokens": 5,
            "cache_read_input_tokens": 10,
            "output_tokens": 900,
        })
    );
    assert_eq!(
        lines[3]["message"]["content"],
        json!([{ "type": "tool_use", "id": "coordinator.t1", "name": "Bash", "input": { "input": "cargo test" } }])
    );
    assert_eq!(
        lines[4]["message"]["content"],
        json!([{ "type": "tool_result", "tool_use_id": "coordinator.t1", "content": "ok", "is_error": false }])
    );
    assert_eq!(
        lines[5]["message"]["content"][0]["input"],
        json!({ "file_path": "notes.md" })
    );
    assert_eq!(lines[6]["message"]["content"][0]["is_error"], json!(true));
    let asked = &lines[7]["request"];
    assert_eq!(
        (
            asked["subtype"].as_str(),
            asked["tool_name"].as_str(),
            asked["tool_use_id"].as_str()
        ),
        (Some("can_use_tool"), Some("Bash"), Some("coordinator.p1"))
    );
    assert!(
        lines[7]["request_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert_eq!(
        (
            lines[8]["tool_name"].as_str(),
            lines[8]["tool_use_id"].as_str()
        ),
        (Some("Bash"), Some("coordinator.p1"))
    );
    let question = &lines[9]["request"];
    assert_eq!(
        (
            question["tool_name"].as_str(),
            question["tool_use_id"].as_str(),
            question["input"]["questions"][0]["question"].as_str(),
        ),
        (
            Some("AskUserQuestion"),
            Some("coordinator.q1"),
            Some("Which branch?")
        )
    );
    assert_ne!(lines[7]["request_id"], lines[9]["request_id"]);
    assert_eq!(
        lines[10]["rate_limit_info"],
        json!({
            "status": "allowed_warning",
            "resetsAt": (START_MS + 3_600_000) / 1000,
            "rateLimitType": "five_hour",
            "utilization": 0.8,
        })
    );
    let result = &lines[12];
    assert_eq!(
        (
            result["duration_ms"].as_u64(),
            result["duration_api_ms"].as_u64(),
            result["num_turns"].as_u64(),
            result["is_error"].as_bool(),
        ),
        (Some(60_000), Some(5000), Some(2), Some(false))
    );
    assert_eq!(
        result["usage"],
        json!({
            "input_tokens": 1500,
            "cache_creation_input_tokens": 10,
            "cache_read_input_tokens": 20,
            "output_tokens": 1000,
        })
    );
    assert_eq!(
        result["permission_denials"],
        json!([{ "tool_name": "Bash", "tool_use_id": "coordinator.p1" }])
    );
    let keyed: Vec<&Value> = lines
        .iter()
        .filter(|line| line["type"] != json!("control_request"))
        .collect();
    assert!(
        keyed
            .iter()
            .all(|line| line["session_id"] == json!("coordinator"))
    );
    let ids: BTreeSet<&str> = keyed
        .iter()
        .filter_map(|line| line["uuid"].as_str())
        .collect();
    assert_eq!(ids.len(), keyed.len(), "each line has an id of its own");
}

#[test]
fn without_a_replay_or_the_prompt_tool_a_prompt_and_a_request_write_no_line() {
    let script = of_claude(vec![
        (0, Step::Start { resumed_from: None }),
        (
            0,
            Step::Prompt {
                text: "Review the change.".into(),
                nobody: false,
            },
        ),
        (
            1000,
            Step::Permission {
                id: "coordinator.p1".into(),
                tool: "Bash".into(),
                input: "git push".into(),
            },
        ),
        (
            1000,
            Step::Decided {
                id: "coordinator.p1".into(),
                tool: "Bash".into(),
                verdict: Decision::Deny,
            },
        ),
        (
            1500,
            Step::Question {
                id: "coordinator.q1".into(),
                text: "Which branch?".into(),
            },
        ),
        (2000, Step::Stop),
        (3000, Step::End { exit: 0 }),
    ]);
    let flags = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--session-id",
        "coordinator",
    ];
    let (lines, _) = played(script, &flags, KeySource::None, 0);
    assert_eq!(
        kinds(&lines),
        ["system/init", "system/permission_denied", "result/success"]
    );
}

#[test]
fn a_worker_writes_no_line_and_a_process_that_goes_on_says_init_first() {
    let worker = Script {
        session: "explore".into(),
        parent: Some("coordinator".into()),
        ..one_turn()
    };
    let (lines, hooks) = played(worker, HEADLESS, KeySource::None, 0);
    assert_eq!((lines, hooks), (Vec::<Value>::new(), 2));
    let mut later = one_turn();
    let after = |at_ms, turn_of, step| Timed {
        at_ms,
        turn_of,
        step,
    };
    let go_on = Step::Prompt {
        text: "Go on.".into(),
        nobody: false,
    };
    later.steps.extend([
        after(8000, 6, go_on),
        after(10_000, 7, request(1, 1, 1)),
        after(11_000, 8, Step::Stop),
    ]);
    let (lines, _) = played(later, HEADLESS, KeySource::None, 5);
    assert_eq!(
        kinds(&lines),
        ["system/init", "user", "assistant", "result/success"]
    );
    assert_eq!(lines[1]["message"]["content"], json!("Go on."));
}

/// The installed harness of a test, in the dialect of Claude Code, of version 1.0.0, with one
/// script.
fn harness(scratch: &Scratch, script: &Script) -> Folder {
    let folder = Folder::with_dialect(scratch.path().join("harness"), the_program(), HARNESS)
        .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
    let version = HarnessVersion::from_reported("1.0.0")
        .unwrap_or_else(|error| panic!("1.0.0 is a version: {error:?}"));
    folder.install(Some(version));
    folder.script(script.clone());
    folder
}

#[test]
fn the_program_writes_the_stream_where_its_flags_ask_for_it() {
    let scratch = Scratch::new();
    let folder = harness(&scratch, &one_turn());
    let home = folder.installed().folder().as_os_str().to_owned();
    for (key, word) in [("", "none"), ("sk-invented", "ANTHROPIC_API_KEY")] {
        let vars: Vec<(&str, OsString)> = vec![
            (HOME, home.clone()),
            (DIALECT, HARNESS.into()),
            (KEY, key.into()),
        ];
        let mut process = Process::start(HEADLESS, &vars);
        let (written, code) = process.rest();
        let lines: Vec<Value> = written
            .iter()
            .map(|line| serde_json::from_str(line).expect("a line of the stream is JSON"))
            .collect();
        assert_eq!(
            (kinds(&lines), code),
            (
                vec![
                    "system/init".to_owned(),
                    "user".into(),
                    "assistant".into(),
                    "result/success".into()
                ],
                0
            ),
            "the program did not write the stream: look at session in crates/hive-testkit/src/fake/program.rs"
        );
        assert_eq!(
            (
                lines[0]["apiKeySource"].as_str(),
                lines[0]["claude_code_version"].as_str()
            ),
            (Some(word), Some("1.0.0"))
        );
    }
}

#[test]
fn a_folder_made_with_a_dialect_starts_its_processes_in_it() {
    let scratch = Scratch::new();
    let flags = args(HEADLESS);
    let claude = harness(&scratch, &one_turn());
    claude
        .start(&flags)
        .unwrap_or_else(|error| panic!("a headless start in the dialect of Claude Code: {error}"));
    let native = Folder::new(scratch.path().join("native"), the_program())
        .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
    native.install(None);
    native.script(one_turn());
    assert!(
        native.start(&flags).is_err(),
        "the native dialect took the flags of Claude Code's stream"
    );
}

#[test]
fn the_program_takes_the_stream_of_input_and_answers_a_request_at_once() {
    let script = of_claude(vec![
        (0, Step::Start { resumed_from: None }),
        (
            0,
            Step::Prompt {
                text: "Review the change.".into(),
                nobody: false,
            },
        ),
        (1000, request(100, 20, 800)),
        (
            1500,
            Step::Permission {
                id: "coordinator.p1".into(),
                tool: "Bash".into(),
                input: "git push".into(),
            },
        ),
        (
            1600,
            Step::Decided {
                id: "coordinator.p1".into(),
                tool: "Bash".into(),
                verdict: Decision::Allow,
            },
        ),
        (2000, Step::Stop),
        (3000, Step::Await(Awaited::FollowUp)),
        (4000, request(120, 30, 800)),
        (5000, Step::Await(Awaited::Interrupt)),
        (6000, Step::End { exit: 0 }),
    ]);
    let scratch = Scratch::new();
    let folder = harness(&scratch, &script);
    let home = folder.installed().folder().as_os_str().to_owned();
    let vars: Vec<(&str, OsString)> = vec![(HOME, home), (DIALECT, HARNESS.into())];
    let mut process = Process::start(HEADLESS, &vars);
    let read = |process: &Process| -> Value {
        let line = process.line();
        serde_json::from_str(&line).unwrap_or_else(|error| panic!("{line:?} is no JSON: {error}"))
    };
    let first: Vec<Value> = (0..5).map(|_| read(&process)).collect();
    assert_eq!(
        kinds(&first),
        [
            "system/init",
            "user",
            "assistant",
            "control_request",
            "result/success"
        ]
    );
    // An answer to the request of the session is taken and written back, and changes nothing where no
    // step waits for it, and a request that the harness does not know is answered with an error at once.
    let asked = first[3]["request_id"]
        .as_str()
        .unwrap_or_else(|| panic!("the request has no id: {}", first[3]));
    let allowed = json!({
        "type": "control_response",
        "response": {
            "subtype": "success",
            "request_id": asked,
            "response": { "behavior": "allow", "updatedInput": {} },
        },
    });
    process.send(&allowed.to_string());
    assert_eq!(
        read(&process),
        allowed,
        "the answer did not come back: look at replies in crates/hive-testkit/src/fake/claude/stream/input.rs"
    );
    process.send(r#"{"type":"control_request","request_id":"req-invented-2","request":{"subtype":"set_model"}}"#);
    let error = read(&process);
    assert_eq!(
        (
            error["type"].as_str(),
            error["response"]["subtype"].as_str(),
            error["response"]["request_id"].as_str()
        ),
        (
            Some("control_response"),
            Some("error"),
            Some("req-invented-2")
        ),
        "the request was not answered at once: look at read_input in crates/hive-testkit/src/fake/program.rs"
    );
    process.send(
        r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Add the tests."}]}}"#,
    );
    let turn: Vec<Value> = (0..2).map(|_| read(&process)).collect();
    assert_eq!(
        (kinds(&turn), turn[0]["message"]["content"].as_str()),
        (
            vec!["user".to_owned(), "assistant".into()],
            Some("Add the tests.")
        ),
        "the user message was not the follow-up that the session waited for: look at takes in crates/hive-testkit/src/fake/claude/stream/input.rs"
    );
    process.send(r#"{"type":"control_request","request_id":"req-invented-3","request":{"subtype":"interrupt"}}"#);
    let (rest, code) = process.rest();
    let rest: Vec<Value> = rest
        .iter()
        .map(|line| serde_json::from_str(line).expect("a line of the stream is JSON"))
        .collect();
    assert_eq!(
        (rest, code),
        (
            vec![json!({
                "type": "control_response",
                "response": { "subtype": "success", "request_id": "req-invented-3", "response": {} },
            })],
            0
        ),
        "the interrupt was not answered, or not taken: the session should answer it and end"
    );
}

/// The answer comes back before anything that the session does by it, where the session was started with
/// `--replay-user-messages`, and does not come back without that flag.
#[test]
fn the_program_takes_the_answer_to_a_permission_that_its_session_waits_for() {
    let script = of_claude(vec![
        (0, Step::Start { resumed_from: None }),
        (
            0,
            Step::Prompt {
                text: "Push the branch.".into(),
                nobody: false,
            },
        ),
        (
            1000,
            Step::Permission {
                id: "coordinator.t1".into(),
                tool: "Bash".into(),
                input: "git push".into(),
            },
        ),
        (1000, Step::Await(Awaited::Answer)),
        (
            1500,
            Step::Tool {
                id: "coordinator.t1".into(),
                name: "Bash".into(),
                input: "git push".into(),
                takes_ms: 500,
                ends: ToolEnd::Result {
                    text: "Pushed.".into(),
                },
            },
        ),
        (2500, Step::Stop),
        (3000, Step::End { exit: 0 }),
    ]);
    let ran = vec!["assistant", "user", "result/success"];
    let refused = [vec!["system/permission_denied"], ran.clone()].concat();
    for (behavior, rest_kinds, error, replay) in [
        ("allow", ran.clone(), false, true),
        ("deny", refused, true, true),
        ("allow", ran, false, false),
    ] {
        let mut flags = HEADLESS.to_vec();
        flags.retain(|flag| replay || *flag != "--replay-user-messages");
        let scratch = Scratch::new();
        let folder = harness(&scratch, &script);
        let home = folder.installed().folder().as_os_str().to_owned();
        let vars: Vec<(&str, OsString)> = vec![(HOME, home), (DIALECT, HARNESS.into())];
        let mut process = Process::start(&flags, &vars);
        // A prompt comes back by the same flag.
        let before = if replay { 3 } else { 2 };
        let first: Vec<Value> = (0..before)
            .map(|_| {
                let line = process.line();
                serde_json::from_str(&line)
                    .unwrap_or_else(|error| panic!("{line:?} is no JSON: {error}"))
            })
            .collect();
        let mut said = vec!["system/init", "user", "control_request"];
        said.retain(|kind| replay || *kind != "user");
        assert_eq!(kinds(&first), said);
        let answer = json!({
            "type": "control_response",
            "response": {
                "subtype": "success",
                "request_id": first[before - 1]["request_id"],
                "response": { "behavior": behavior, "updatedInput": {} },
            },
        });
        process.send(&answer.to_string());
        let (rest, code) = process.rest();
        let mut rest: Vec<Value> = rest
            .iter()
            .map(|line| serde_json::from_str(line).expect("a line of the stream is JSON"))
            .collect();
        if replay {
            assert_eq!(rest.remove(0), answer, "the answer comes back first");
        }
        let result = rest
            .iter()
            .find(|line| line["type"] == "user")
            .map(|line| line["message"]["content"][0]["is_error"].clone());
        assert_eq!(
            (kinds(&rest), result, code),
            (
                rest_kinds.iter().map(|kind| (*kind).to_owned()).collect(),
                Some(json!(error)),
                0
            ),
            "the answer {behavior} was not taken as the decision of the permission that the session waited for: look at takes in crates/hive-testkit/src/fake/claude/stream/input.rs"
        );
    }
}

#[test]
fn the_program_ends_a_session_with_1_at_a_line_of_its_input_that_it_cannot_read() {
    let script = of_claude(vec![
        (0, Step::Start { resumed_from: None }),
        (
            0,
            Step::Prompt {
                text: "Review the change.".into(),
                nobody: false,
            },
        ),
        (1000, request(100, 20, 800)),
        (2000, Step::Stop),
        (3000, Step::Await(Awaited::FollowUp)),
        (4000, Step::End { exit: 0 }),
    ]);
    let answer_to_nothing = r#"{"type":"control_response","response":{"subtype":"success","request_id":"req-invented-1","response":{"behavior":"allow","updatedInput":{}}}}"#;
    for (line, says) in [
        ("not json", "no JSON object"),
        (answer_to_nothing, "no request of the session"),
    ] {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &script);
        let home = folder.installed().folder().as_os_str().to_owned();
        let vars: Vec<(&str, OsString)> = vec![(HOME, home), (DIALECT, HARNESS.into())];
        let mut process = Process::start(HEADLESS, &vars);
        process.send(line);
        let (written, code) = process.rest();
        assert_eq!(
            (written.len(), code),
            (4, 1),
            "the session did not end with 1 after its turn: look at read_input in crates/hive-testkit/src/fake/program.rs"
        );
        let errors: Vec<String> = std::iter::from_fn(|| process.error_line_or_end()).collect();
        assert!(
            errors
                .iter()
                .any(|error| error.contains(&format!("{line:?}")) && error.contains(says)),
            "the session did not say which line it could not read, and why: {errors:?}"
        );
    }
}
