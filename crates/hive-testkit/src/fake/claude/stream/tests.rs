use std::collections::BTreeSet;
use std::ffi::OsString;
use std::iter;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;

use hive_adapter::HarnessVersion;
use hive_adapter::suite::StandIn;

use super::*;
use crate::fake::args::live::{Process, Scratch, WAIT, the_program};
use crate::fake::args::{DIALECT, HOME};
use crate::fake::catch::Catcher;
use crate::fake::claude::Asking;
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
    lines_of(Engine::new(script, Box::new(stream), surfaces).going_on_at(going_on))
}

/// What the session of this engine writes on its stream until it waits or ends, and the count of what it said on
/// its hooks.
fn lines_of(mut engine: Engine) -> (Vec<Value>, usize) {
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
            (taken.replay, taken.hook_events),
            taken.prompt_tool.as_deref(),
        ),
        (true, Some(FORMAT), true, (true, false), Some(PROMPT_TOOL))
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
        vec!["-p", "--include-hook-events", "--session-id", "s1"],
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

/// What each line says of what goes on in the session: a state, the kinds of the set in the background, or a hook
/// with its name and how it ended, and of every other line its kind.
fn goes_on(lines: &[Value]) -> Vec<String> {
    let word = |value: &Value| value.as_str().unwrap_or("?").to_owned();
    let of = |(line, kind): (&Value, String)| match kind.as_str() {
        "system/session_state_changed" => word(&line["state"]),
        "system/background_tasks_changed" => {
            let tasks = line["tasks"].as_array().expect("a list");
            let kinds: Vec<String> = tasks.iter().map(|task| word(&task["task_type"])).collect();
            format!("[{}]", kinds.join(" "))
        }
        "system/hook_started" => format!("{} begins", word(&line["hook_name"])),
        "system/hook_response" => {
            let (name, outcome) = (word(&line["hook_name"]), word(&line["outcome"]));
            format!("{name} {outcome} {}", line["exit_code"])
        }
        _ => kind,
    };
    lines.iter().zip(kinds(lines)).map(of).collect()
}

/// A prompt, which nobody typed where `nobody` says so.
fn prompt(text: &str, nobody: bool) -> Step {
    Step::Prompt {
        text: text.into(),
        nobody,
    }
}

/// A call of this tool which ran, and which has what it starts run on in the background where `on` says so.
fn call(id: &str, tool: &str, on: bool) -> Step {
    Step::Tool {
        id: id.into(),
        name: tool.into(),
        input: json!({ "run_in_background": on }).to_string(),
        takes_ms: 10,
        ends: ToolEnd::Result {
            text: "Done.".into(),
        },
    }
}

/// These steps as a script whose session starts first and ends with 0, each step 10 ms behind the one before it.
fn steps(steps: Vec<Step>) -> Script {
    let start = Step::Start { resumed_from: None };
    let steps = iter::once(start)
        .chain(steps)
        .chain([Step::End { exit: 0 }]);
    of_claude((0..).step_by(10).zip(steps).collect())
}

/// What the session of these steps writes, with these flags beside those of a headless start, where it is asked for
/// what it does and where it is not.
fn asked_and_not(script: &Script, flags: &[&'static str]) -> [Vec<Value>; 2] {
    [true, false].map(|tells| {
        let stream = Stream::new(started(&headless(flags)), KeySource::None).telling(tells);
        let surfaces = Surfaces(vec![Surface::HookCommand, Surface::Stream]);
        lines_of(Engine::new(script.clone(), Box::new(stream), surfaces)).0
    })
}

/// A session says that it works, waits for the person and rests where it is asked to, and each state once. One that
/// is asked for nothing says the rest alone, line for line.
#[test]
fn a_session_says_what_goes_on_in_it_where_it_is_asked_to() {
    let (id, tool) = ("call-1".to_owned(), "Bash".to_owned());
    let script = steps(vec![
        // A request outside a turn is no work of the agent's.
        request(1, 1, 1),
        prompt("Run it.", false),
        Step::Permission {
            id: id.clone(),
            tool: tool.clone(),
            input: "{}".into(),
        },
        Step::Decided {
            id,
            tool,
            verdict: Decision::Allow,
        },
        call("call-1", "Bash", false),
        Step::Question {
            id: "question-1".into(),
            text: "Which one?".into(),
        },
        Step::Stop,
    ]);
    let [lines, unasked] = asked_and_not(&script, &[]);
    assert_eq!(
        goes_on(&lines),
        [
            "system/init",
            "assistant",
            "running",
            "user",
            "control_request",
            "requires_action",
            "running",
            "assistant",
            "user",
            "control_request",
            "requires_action",
            "result/success",
            "idle",
        ]
    );
    // Each has the time of the step that says it.
    let times: Vec<&Value> = (lines.iter())
        .filter(|line| line["state"].is_string())
        .map(|line| &line["written_at"])
        .collect();
    let at = |ms: i64| {
        let at = Timestamp::from_unix_millis(script.start_ms + ms).expect("a time");
        json!(at.to_string())
    };
    assert_eq!(
        times,
        [20, 30, 40, 60, 70].map(at).iter().collect::<Vec<_>>()
    );
    let rest = |lines: &[Value]| -> Vec<Value> {
        let is_state = |line: &&Value| line["subtype"] == json!("session_state_changed");
        (lines.iter().filter(|line| !is_state(line)))
            .cloned()
            .collect()
    };
    assert_eq!(unasked, rest(&lines));
    // Without the prompt tool it asks nobody on its stream, so it waits for nobody there.
    let alone = Stream::new(
        started(&["-p", "--output-format", FORMAT, "--verbose"]),
        KeySource::None,
    );
    let surfaces = Surfaces(vec![Surface::Stream]);
    let engine = Engine::new(script.clone(), Box::new(alone.telling(true)), surfaces);
    let states: Vec<String> = (goes_on(&lines_of(engine).0).into_iter())
        .filter(|said| ["idle", "running", "requires_action"].contains(&said.as_str()))
        .collect();
    assert_eq!(states, ["running", "idle"]);
}

/// A worker and a command go on behind the end of their turn, as in a live session: no `idle` comes while the worker
/// runs, and one comes beside the command. Each leaves the set by itself, a prompt that nobody typed changes nothing
/// of it, and a call that failed left nothing.
#[test]
fn what_runs_in_the_background_is_named_until_it_is_over() {
    let over = |id: &str| Step::Over { id: id.into() };
    let mut failed = call("call-3", "Bash", true);
    if let Step::Tool { ends, .. } = &mut failed {
        *ends = ToolEnd::Failure {
            text: "No such folder.".into(),
        };
    }
    let script = steps(vec![
        prompt("Run them.", false),
        call("call-1", "Bash", true),
        call("call-2", "Agent", true),
        failed,
        Step::Stop,
        over("call-2"),
        over("call-2"),
        prompt("The worker is over.", true),
        Step::Stop,
        prompt("A hook woke the session.", true),
        Step::Stop,
        over("call-1"),
        prompt("The command is over.", true),
        Step::Stop,
    ]);
    let [lines, unasked] = asked_and_not(&script, &[]);
    assert_eq!(
        goes_on(&lines),
        [
            "system/init",
            "running",
            "user",
            "assistant",
            "[local_bash]",
            "user",
            "assistant",
            "[local_bash local_agent]",
            "user",
            "assistant",
            "user",
            "result/success",
            "[local_bash]",
            "user",
            "result/success",
            "idle",
            "running",
            "user",
            "result/success",
            "idle",
            "[]",
            "running",
            "user",
            "result/success",
            "idle",
        ]
    );
    assert!(unasked.iter().all(|line| line.get("tasks").is_none()));
    let set = lines.iter().find(|line| line["tasks"].is_array());
    assert_eq!(
        set.expect("a set")["tasks"],
        json!([{
            "task_id": "call-1", "run_id": "call-1", "task_type": "local_bash", "description": "Bash",
            "start_time": script.start_ms,
        }])
    );
}

/// A script has the harness say a state where the stand-in would not: `idle` before the `result` of its turn, which
/// then has none behind it, and a state once more.
#[test]
fn a_script_can_say_a_state_before_the_end_of_its_turn_and_again() {
    let script = steps(vec![
        prompt("Run it.", false),
        Step::State(State::Running),
        Step::State(State::Idle),
        Step::Stop,
        Step::State(State::Idle),
        Step::State(State::RequiresAction),
    ]);
    let [lines, unasked] = asked_and_not(&script, &[]);
    assert_eq!(
        goes_on(&lines),
        [
            "system/init",
            "running",
            "user",
            "running",
            "idle",
            "result/success",
            "idle",
            "requires_action",
        ]
    );
    assert_eq!(goes_on(&unasked), ["system/init", "user", "result/success"]);
}

/// A hook for which the session does not wait ends where its script says so: behind the end of its turn, before the
/// turn that the session begins by itself, or never. At a point at which the harness never says that one began, its
/// end alone has a line.
#[test]
fn a_hook_that_the_session_does_not_wait_for_ends_behind_the_turn() {
    let hook = |id: &str, point: &str, exit| Step::Hook {
        id: id.into(),
        point: point.into(),
        exit,
    };
    let script = steps(vec![
        prompt("Run it.", false),
        hook("first", "PostToolUse:Bash", None),
        hook("other", "PreCompact", None),
        Step::Stop,
        hook("other", "PreCompact", Some(0)),
        hook("first", "PostToolUse:Bash", Some(2)),
        prompt("The hook woke the session.", true),
        hook("second", "Stop", None),
        Step::Stop,
    ]);
    let [lines, _] = asked_and_not(&script, &["--include-hook-events"]);
    assert_eq!(
        goes_on(&lines),
        [
            "system/init",
            "running",
            "user",
            "PostToolUse:Bash begins",
            "result/success",
            "idle",
            "PreCompact success 0",
            "PostToolUse:Bash error 2",
            "running",
            "user",
            "Stop begins",
            "result/success",
            "idle",
        ]
    );
    let of_hooks: Vec<String> = (lines.iter())
        .filter(|line| line.get("hook_id").is_some())
        .map(|line| format!("{} {}", line["hook_id"], line["hook_event"]))
        .collect();
    let expected = [
        r#""first" "PostToolUse""#,
        r#""other" "PreCompact""#,
        r#""first" "PostToolUse""#,
        r#""second" "Stop""#,
    ];
    assert_eq!(of_hooks, expected);
    let [unasked, _] = asked_and_not(&script, &[]);
    assert!(unasked.iter().all(|line| line.get("hook_id").is_none()));
}

/// The line on a command that a hook of the settings runs, by the input of the hook.
fn of_a_hook_at(input: &Value, nth: u64, ran: Option<&Ran>) -> Option<Value> {
    let text = input.to_string();
    let line = of_a_hook((text.as_bytes(), 4, nth, START_MS), ran)?;
    assert_eq!((line.surface, line.answered), (Surface::Stream, false));
    assert!(line.bytes.ends_with(b"\n"));
    Some(serde_json::from_slice(&line.bytes).expect("a line is JSON"))
}

/// The two lines on one command name it by one id and no other command has it, and the last one says how it ended.
/// A hook at the end of the session has none, and neither has one of a worker or of an input that is none.
#[test]
fn a_command_of_a_hook_is_said_to_begin_and_to_end_as_it_did() {
    let input = json!({ "session_id": "s1", "hook_event_name": "PreToolUse", "tool_name": "Bash" });
    let ran = |answer: Option<&str>, exit| Ran {
        answer: answer.map(|text| text.as_bytes().to_vec()),
        exit,
    };
    for (ran, expected) in [
        (ran(Some("{}"), Some(0)), "PreToolUse:Bash success 0"),
        (ran(Some(""), Some(2)), "PreToolUse:Bash error 2"),
        // It did not start, a signal ended it, or its wait was over.
        (ran(None, Some(1)), "PreToolUse:Bash error 1"),
        (ran(Some(""), None), "PreToolUse:Bash error null"),
        (ran(None, None), "PreToolUse:Bash cancelled null"),
    ] {
        let ended = of_a_hook_at(&input, 0, Some(&ran)).expect("a line");
        assert_eq!(ended.get("exit_code").is_some(), ran.exit.is_some());
        assert_eq!(goes_on(&[ended]), [expected]);
    }
    let well = ran(Some(""), Some(0));
    let lines: Vec<Value> = [(0, None), (0, Some(&well)), (1, None), (1, Some(&well))]
        .into_iter()
        .filter_map(|(nth, ran)| of_a_hook_at(&input, nth, ran))
        .collect();
    let ids: Vec<&Value> = lines.iter().map(|line| &line["hook_id"]).collect();
    assert_eq!((ids[0], ids[2]), (ids[1], ids[3]));
    assert_ne!(ids[0], ids[2]);
    let own: BTreeSet<String> = lines.iter().map(|line| line["uuid"].to_string()).collect();
    assert_eq!(own.len(), 4);
    let with = |key: &str, value: &str| {
        let mut input = input.clone();
        input[key] = json!(value);
        input
    };
    for (input, lines) in [
        (with("hook_event_name", "SessionStart"), true),
        (with("hook_event_name", "SessionEnd"), false),
        (with("agent_id", "worker"), false),
        (json!([]), false),
    ] {
        for ran in [None, Some(&well)] {
            let line = of_a_hook_at(&input, 0, ran);
            assert_eq!(line.is_some(), lines, "{input}");
        }
    }
}

/// The keys of a line, each with the type of a value that is no text.
fn keys(line: &Value) -> String {
    let fields = line.as_object().expect("an object");
    let mut keys: Vec<String> = (fields.iter())
        .map(|(key, value)| match value {
            Value::String(text) => {
                assert!(!text.is_empty(), "{key}");
                key.clone()
            }
            Value::Number(_) => format!("{key}: number"),
            Value::Array(_) => format!("{key}: list"),
            _ => format!("{key}: another"),
        })
        .collect();
    keys.sort_unstable();
    keys.join(" ")
}

/// The keys of each of the lines and the type of each value, as a live session of Claude Code 2.1.354 had them.
#[test]
fn the_lines_on_what_goes_on_have_the_keys_of_claude_code() {
    let script = steps(vec![prompt("Run it.", false), call("call-1", "Bash", true)]);
    let [mut lines, _] = asked_and_not(&script, &[]);
    let input = json!({ "session_id": "s1", "hook_event_name": "Stop" });
    let well = Ran {
        answer: Some(Vec::new()),
        exit: Some(0),
    };
    lines.extend([None, Some(&well)].map(|ran| of_a_hook_at(&input, 0, ran).expect("a line")));
    for (subtype, expected) in [
        (
            "session_state_changed",
            "session_id state subtype type uuid written_at",
        ),
        (
            "background_tasks_changed",
            "session_id subtype tasks: list type uuid written_at",
        ),
        (
            "hook_started",
            "hook_event hook_id hook_name session_id subtype type uuid written_at",
        ),
        (
            "hook_response",
            "exit_code: number hook_event hook_id hook_name outcome output session_id stderr stdout subtype type uuid written_at",
        ),
    ] {
        let line = lines.iter().find(|line| line["subtype"] == json!(subtype));
        assert_eq!(keys(line.expect("a line")), expected, "{subtype}");
    }
}

/// An interrupt ends the turn, and the session comes to rest, but where a worker goes on in the background. A session
/// says each state once, where it changes.
#[test]
fn an_interrupted_session_comes_to_rest() {
    for (tool, expected) in [
        ("Bash", &["running", "idle", "running", "idle"][..]),
        ("Agent", &["running"]),
    ] {
        assert_eq!(states_of_an_interrupt(tool), expected, "{tool}");
    }
}

/// The states that a session says which starts a call of `tool` in the background, is interrupted, is given another
/// prompt and ends its turn.
fn states_of_an_interrupt(tool: &str) -> Vec<String> {
    let script = of_claude(vec![
        (0, Step::Start { resumed_from: None }),
        (
            0,
            Step::Prompt {
                text: "Count.".into(),
                nobody: false,
            },
        ),
        (1, call("call-1", tool, true)),
        (2, Step::Await(Awaited::Interrupt)),
        (3, Step::Await(Awaited::FollowUp)),
        (4, Step::Stop),
        (5, Step::End { exit: 0 }),
    ]);
    let stream = Stream::new(started(&headless(&[])), KeySource::None).telling(true);
    let mut engine = Engine::new(script, Box::new(stream), Surfaces(vec![Surface::Stream]));
    engine.came(Came::Interrupt);
    engine.came(Came::FollowUp("Go on.".into()));
    (goes_on(&lines_of(engine).0).into_iter())
        .filter(|said| ["idle", "running", "requires_action"].contains(&said.as_str()))
        .collect()
}

/// A turn is named by an id of the harness's own. The hooks of one turn have one, those of another turn another, and
/// none has the id under which a prompt came. No line of the stream names it. A prompt that comes while a turn runs
/// joins that turn, and the end of the session has the id of the last one.
#[test]
fn no_hook_names_its_turn_by_the_id_under_which_the_prompt_came() {
    let script = of_claude(
        (0..)
            .zip([
                Step::Start { resumed_from: None },
                Step::Await(Awaited::FollowUp),
                call("call-1", "Bash", false),
                call("call-2", "Bash", false),
                Step::Stop,
                Step::Await(Awaited::FollowUp),
                call("call-3", "Bash", false),
                Step::Await(Awaited::FollowUp),
                call("call-4", "Bash", false),
                Step::Await(Awaited::Interrupt),
                prompt("Nobody typed it.", true),
                call("call-5", "Bash", false),
                Step::Stop,
                Step::End { exit: 0 },
            ])
            .collect(),
    );
    let stream = Stream::new(started(&headless(&[])), KeySource::None).telling(true);
    let reader = stream.reader();
    let surfaces = Surfaces(vec![Surface::HookCommand, Surface::Stream]);
    let mut engine = Engine::new(script, Box::new(Asking(Box::new(stream))), surfaces);
    let given = ["given-1", "given-2", "given-3"];
    for id in given {
        let line =
            json!({ "type": "user", "uuid": id, "message": { "role": "user", "content": id } });
        engine.came(reader.takes(line.to_string().as_bytes()).expect("a prompt"));
    }
    engine.came(Came::Interrupt);
    let (mut named, mut lines) = (Vec::new(), String::new());
    while let Next::Say(emitted) = engine.step() {
        for one in emitted {
            let text = String::from_utf8(one.bytes).expect("a text");
            if one.surface == Surface::Stream {
                lines.push_str(&text);
                continue;
            }
            engine.answered(one.surface, b"{}");
            let input: Value = serde_json::from_str(&text).expect("the input of a hook");
            named.extend(input["prompt_id"].as_str().map(str::to_owned));
        }
    }
    assert!(given.iter().all(|id| lines.contains(id)), "{lines}");
    let turns: BTreeSet<&String> = named.iter().collect();
    assert_eq!(turns.len(), 3, "{named:?}");
    for id in &turns {
        assert!(
            !given.contains(&id.as_str()) && !lines.contains(*id),
            "{id}"
        );
    }
    let [first, second, third] = [0, 2, 4].map(|at| &named[at]);
    assert_eq!(
        named.iter().collect::<Vec<_>>(),
        [first, first, second, second, third, third],
        "the five calls and the end of the session"
    );
}

/// A worker does not know which turn of its parent started it: its hooks name the first, in each turn of its own.
#[test]
fn the_hooks_of_a_worker_name_the_first_turn_of_its_parent() {
    let script = Script {
        session: "explore".into(),
        parent: Some("coordinator".into()),
        ..steps(vec![
            prompt("Look.", false),
            Step::Stop,
            prompt("Look again.", false),
            call("call-1", "Bash", false),
            Step::Stop,
        ])
    };
    let surfaces = Surfaces(vec![Surface::HookCommand]);
    let mut engine = Engine::new(script, Box::new(Asking(Box::new(Claude))), surfaces);
    let mut named = Vec::new();
    while let Next::Say(emitted) = engine.step() {
        for one in emitted {
            engine.answered(one.surface, b"{}");
            let input: Value = serde_json::from_slice(&one.bytes).expect("the input of a hook");
            let word = |key: &str| input[key].as_str().unwrap_or("?").to_owned();
            named.push((word("hook_event_name"), word("prompt_id")));
        }
    }
    let expected = [
        "SubagentStart",
        "SubagentStop",
        "PreToolUse",
        "SubagentStop",
    ]
    .map(|point| (point.to_owned(), "coordinator.prompt".to_owned()));
    assert_eq!(named, expected);
}

/// The `result` of a turn is that of the whole turn, from the prompt that began it, also where another prompt joined
/// it. The next turn counts for itself.
#[test]
fn the_result_of_a_turn_that_a_prompt_joined_counts_from_its_first_prompt() {
    let script = steps(vec![
        prompt("One.", false),
        request(1, 1, 1),
        Step::Decided {
            id: "call-1".into(),
            tool: "Bash".into(),
            verdict: Decision::Deny,
        },
        prompt("Two.", false),
        request(2, 1, 1),
        Step::Stop,
        prompt("Three.", false),
        request(4, 1, 1),
        Step::Stop,
    ]);
    let [_, lines] = asked_and_not(&script, &[]);
    let results: Vec<_> = (lines.iter())
        .filter(|line| line["type"] == "result")
        .map(|line| {
            (
                line["num_turns"].as_u64(),
                line["duration_ms"].as_u64(),
                line["usage"]["input_tokens"].as_u64(),
                line["permission_denials"].as_array().map(Vec::len),
            )
        })
        .collect();
    assert_eq!(
        results,
        [
            (Some(2), Some(50), Some(3), Some(1)),
            (Some(1), Some(20), Some(4), Some(0)),
        ]
    );
}

/// A prompt that came under an id is named as the session takes it up, behind the word that it works, and once. One
/// that came without an id is not, and neither is any where nobody asked for what goes on.
#[test]
fn a_prompt_that_came_under_an_id_is_named_as_it_is_taken_up() {
    let script = || {
        of_claude(vec![
            (0, Step::Start { resumed_from: None }),
            (1, Step::Await(Awaited::FollowUp)),
            (2, Step::Stop),
            (3, Step::Await(Awaited::FollowUp)),
            (4, Step::Stop),
            (5, Step::Await(Awaited::FollowUp)),
            (6, Step::Stop),
            (7, Step::End { exit: 0 }),
        ])
    };
    let line = |text: &str, id: Option<&str>| {
        let mut line = json!({ "type": "user", "message": { "role": "user", "content": text } });
        if let Some(id) = id {
            line["uuid"] = json!(id);
        }
        line.to_string().into_bytes()
    };
    for tells in [true, false] {
        let stream = Stream::new(started(&headless(&[])), KeySource::None).telling(tells);
        let reader = stream.reader();
        let mut engine = Engine::new(script(), Box::new(stream), Surfaces(vec![Surface::Stream]));
        for (text, id) in [
            ("Count.", Some("prompt-1")),
            ("Go on.", None),
            ("Count.", Some("prompt-3")),
        ] {
            engine.came(reader.takes(&line(text, id)).expect("a prompt"));
        }
        let lines = lines_of(engine).0;
        let named: Vec<(&Value, &Value, &Value)> = (lines.iter().zip(&lines[1..]))
            .filter(|(_, line)| line["type"] == json!("command_lifecycle"))
            .map(|(before, line)| (&before["state"], &line["state"], &line["command_uuid"]))
            .collect();
        // As the record of the line in `hive_claude::launch::stream` has them, which names no `uuid` of its own.
        let told = lines
            .iter()
            .find(|line| line["type"] == json!("command_lifecycle"));
        assert!(
            told.is_none_or(|line| keys(line) == "command_uuid session_id state type written_at"),
            "{told:?}"
        );
        let (works, begins) = (&json!("running"), &json!("started"));
        let (first, third) = (&json!("prompt-1"), &json!("prompt-3"));
        let expected = [(works, begins, first), (works, begins, third)];
        assert_eq!(named, if tells { &expected[..] } else { &[] });
        assert!(reader.takes(&line("", Some("prompt-4"))).is_none());
    }
}

/// The one value of the variable that the page of the harness names asks for the state.
#[test]
fn the_state_is_asked_for_by_the_variable() {
    for (value, asks) in [
        (Some("1"), true),
        (Some("true"), false),
        (Some("0"), false),
        (Some(""), false),
        (None, false),
    ] {
        assert_eq!(tells_states(value.map(OsStr::new)), asks, "{value:?}");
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

/// The program says each command that the hooks of `--settings` run, with the exit code that it had, where the flag
/// asks for it, and its state where the variable does. It says no hook that it does not run, as the one at the end of
/// a turn, and none at the end of the session.
#[test]
fn the_program_says_the_hooks_that_it_runs_and_its_state_where_it_is_asked_to() {
    let scratch = Scratch::new();
    let script = steps(vec![
        prompt("Run it.", false),
        call("call-1", "Bash", false),
        Step::Stop,
    ]);
    let folder = harness(&scratch, &script);
    // The program itself as the command of a hook: it ends with 2 where its words say nothing to it, and as a shim
    // with 1 where nobody can be at the address.
    let command = |words: &[&str]| {
        let program = the_program().display().to_string();
        json!({ "type": "command", "command": program, "args": words, "timeout": 60 })
    };
    let (one, two) = (["shim", "hook", "--to", "nowhere"], ["shim"]);
    let settings = json!({ "hooks": {
        "SessionStart": [{ "hooks": [command(&one)] }],
        "PreToolUse": [{ "hooks": [command(&two), command(&one)] }],
        "Stop": [{ "hooks": [command(&one)] }],
        "SessionEnd": [{ "hooks": [command(&one)] }],
    } });
    let file = scratch.path().join("given.json");
    std::fs::write(&file, settings.to_string()).expect("the settings of the test");
    let file = file.display().to_string();
    let at_the_start = ["SessionStart begins", "SessionStart error 1"];
    let before_the_call = [
        "PreToolUse:Bash begins",
        "PreToolUse:Bash error 2",
        "PreToolUse:Bash begins",
        "PreToolUse:Bash error 1",
    ];
    let plain = ["system/init", "user", "assistant", "user", "result/success"];
    for (given, flag, tells) in [
        (true, true, true),
        (true, true, false),
        (true, false, true),
        (false, true, false),
        (true, false, false),
    ] {
        let mut flags = HEADLESS.to_vec();
        if given {
            flags.extend(["--settings", &file]);
        }
        if flag {
            flags.push("--include-hook-events");
        }
        let mut vars: Vec<(&str, OsString)> = vec![
            (HOME, folder.installed().folder().as_os_str().to_owned()),
            (DIALECT, HARNESS.into()),
        ];
        if tells {
            vars.push((STATES, "1".into()));
        }
        let (written, code) = Process::start(&flags, &vars).rest();
        let lines: Vec<Value> = (written.iter())
            .map(|line| serde_json::from_str(line).expect("a line of the stream is JSON"))
            .collect();
        let mut expected = plain.map(str::to_owned).to_vec();
        if tells {
            expected.push("idle".into());
            expected.insert(1, "running".into());
        }
        if given && flag {
            // Before the call, which stands behind the prompt.
            let call = expected.iter().position(|word| word == "assistant");
            let call = call.expect("a call");
            expected.splice(call..call, before_the_call.map(str::to_owned));
            expected.splice(0..0, at_the_start.map(str::to_owned));
        }
        assert_eq!(
            (goes_on(&lines), code),
            (expected, 0),
            "settings {given}, flag {flag}, variable {tells}: look at Session::place in crates/hive-testkit/src/fake/program.rs"
        );
    }
}

/// The line that a hook began stands on the stream while its command runs, and its end follows. A command that outlasts
/// its wait is ended, and its hook is said to be cancelled, without an exit code. The hooks of each call have an id of
/// their own and the time of the call.
#[test]
fn a_hook_is_said_to_begin_before_its_command_ends_and_to_be_cancelled_where_it_outlasts_its_wait()
{
    let scratch = Scratch::new();
    let script = steps(vec![
        prompt("Run them.", false),
        call("call-1", "Bash", false),
        call("call-2", "Edit", false),
        Step::Stop,
    ]);
    let folder = harness(&scratch, &script);
    // The command of the first call is held until the test lets it go, and that of the second for good.
    let (lets_go, let_go) = mpsc::channel::<()>();
    let (let_go, asked) = (Mutex::new(let_go), AtomicUsize::new(0));
    let catcher = Catcher::start(move |_| {
        if asked.fetch_add(1, Ordering::SeqCst) > 0 {
            return None;
        }
        let let_go = let_go.lock().unwrap_or_else(PoisonError::into_inner);
        let_go.recv_timeout(WAIT).ok().map(|()| Vec::new())
    })
    .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
    let (program, to) = (
        the_program().display().to_string(),
        catcher.address().to_string(),
    );
    let hook = |tool: &str, wait: f64| {
        json!({ "matcher": tool, "hooks": [{
            "type": "command", "command": program, "args": ["shim", "hook", "--to", to], "timeout": wait,
        }] })
    };
    let settings = json!({ "hooks": { "PreToolUse": [hook("Bash", 60.0), hook("Edit", 0.25)] } });
    let file = scratch.path().join("given.json");
    std::fs::write(&file, settings.to_string()).expect("the settings of the test");
    let file = file.display().to_string();
    let flags = headless(&["--include-hook-events"]);
    let flags: Vec<&str> = flags.into_iter().chain(["--settings", &file]).collect();
    let vars: Vec<(&str, OsString)> = vec![
        (HOME, folder.installed().folder().as_os_str().to_owned()),
        (DIALECT, HARNESS.into()),
    ];
    let mut process = Process::start(&flags, &vars);
    // Where the line came behind the command, none would come here: the command waits for this test.
    let mut written: Vec<String> = (0..3).map(|_| process.line()).collect();
    lets_go.send(()).expect("the command waits");
    let (rest, code) = process.rest();
    written.extend(rest);
    let lines: Vec<Value> = (written.iter())
        .map(|line| serde_json::from_str(line).expect("a line of the stream is JSON"))
        .collect();
    assert_eq!(
        (goes_on(&lines), code),
        (
            [
                "system/init",
                "user",
                "PreToolUse:Bash begins",
                "PreToolUse:Bash success 0",
                "assistant",
                "user",
                "PreToolUse:Edit begins",
                "PreToolUse:Edit cancelled null",
                "assistant",
                "user",
                "result/success",
            ]
            .map(str::to_owned)
            .to_vec(),
            0
        ),
        "look at Session::place in crates/hive-testkit/src/fake/program.rs and at Commands::run in crates/hive-testkit/src/fake/carry.rs"
    );
    let of_hooks: Vec<(&Value, &Value)> = (lines.iter())
        .filter(|line| line.get("hook_id").is_some())
        .map(|line| (&line["hook_id"], &line["written_at"]))
        .collect();
    let [first, first_end, second, second_end] = of_hooks[..] else {
        panic!("two hooks with two lines each: {of_hooks:?}");
    };
    assert_eq!((first, second), (first_end, second_end));
    assert_ne!(first.0, second.0, "two calls, and two hooks");
    let at = |ms: i64| {
        let at = Timestamp::from_unix_millis(script.start_ms + ms).expect("a time");
        json!(at.to_string())
    };
    assert_eq!((first.1, second.1), (&at(20), &at(30)));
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
