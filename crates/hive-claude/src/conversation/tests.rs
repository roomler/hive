//! The lines are invented in the forms of the recordings, or they are the lines of the scrubbed
//! recordings under `crates/hive-claude/fixtures/transcripts/`.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use hive_adapter::Adapter as _;
use hive_adapter::suite::{self, Controls, Recording, Take};
use hive_core::strategy::config;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::adapter::ClaudeCode;
use crate::transcript::probe::{RELEASES, SHAPES};

const AT: &str = "2030-01-07T08:00:02.033Z";

fn at() -> Option<Timestamp> {
    Some(AT.parse().unwrap())
}

fn read_value(line: &Value, whose: Whose) -> Line {
    read(&serde_json::to_vec(line).unwrap(), whose)
}

fn unknown(shape: &str) -> Line {
    Line::Unknown {
        shape: Some(shape.to_owned()),
    }
}

fn words(text: &str) -> What {
    What::Words(Raw::new(text))
}

/// A line that gives these things, by `by`, of no request.
fn items_by(by: By, what: impl IntoIterator<Item = What>) -> Line {
    Line::Items(
        what.into_iter()
            .map(|what| Said {
                at: at(),
                by,
                request: None,
                what,
            })
            .collect(),
    )
}

/// A `user` line with this content, whose line says nothing of who gave it.
fn user_line(content: &Value) -> Value {
    json!({
        "parentUuid": "p-1", "isSidechain": false, "promptId": "prompt-1", "type": "user",
        "message": {"role": "user", "content": content}, "uuid": "u-1", "timestamp": AT,
        "sessionId": "s-1", "cwd": "/work", "version": "2.1.354",
    })
}

fn assistant_line(content: &Value) -> Value {
    json!({
        "parentUuid": "p-1", "isSidechain": false,
        "message": {"model": "model-a", "id": "msg_1", "type": "message", "role": "assistant", "content": content},
        "requestId": "req_1", "type": "assistant", "uuid": "u-2", "timestamp": AT, "sessionId": "s-1",
    })
}

fn system_line(subtype: &str) -> Value {
    json!({"type": "system", "subtype": subtype, "timestamp": AT, "level": "info", "sessionId": "s-1"})
}

fn attachment_line(kind: &str) -> Value {
    json!({"type": "attachment", "attachment": {"type": kind}, "timestamp": AT, "sessionId": "s-1"})
}

fn with(mut line: Value, key: &str, value: Value) -> Value {
    line[key] = value;
    line
}

fn raw_input(input: &Value) -> RawInput {
    RawInput::new(&serde_json::value::to_raw_value(input).unwrap())
}

/// A part that is not known, whose JSON in the line is that of `part`.
fn unknown_part(shape: Option<&str>, part: &Value) -> What {
    What::Unknown {
        shape: shape.map(str::to_owned),
        bytes: part.to_string().len() as u64,
    }
}

fn image_block() -> Value {
    json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "aW52ZW50ZWQ="}})
}

fn image_item() -> What {
    What::Image {
        media: Some("image/png".to_owned()),
        bytes: 12,
    }
}

#[test]
fn an_answer_gives_its_blocks_in_their_order_with_the_id_of_their_request() {
    let line = assistant_line(&json!([
        {"type": "thinking", "thinking": "a thought", "signature": "s"},
        {"type": "thinking", "thinking": "", "signature": "s"},
        {"type": "redacted_thinking", "data": "sealed"},
        {"type": "text", "text": "the words"},
        {"type": "tool_use", "id": "toolu_1", "name": "Read",
         "input": {"file_path": "/work/notes.md", "deep": [{"n": 7}, null]}, "caller": {"type": "direct"}},
    ]));
    let said = |what| Said {
        at: at(),
        by: By::Agent,
        request: Some("req_1".to_owned()),
        what,
    };
    let expected = Line::Items(vec![
        said(What::Thinking(Some(Raw::new("a thought")))),
        said(What::Thinking(None)),
        said(What::Thinking(None)),
        said(words("the words")),
        said(What::Call {
            call: Some("toolu_1".to_owned()),
            tool: Raw::new("Read"),
            input: raw_input(&json!({"file_path": "/work/notes.md", "deep": [{"n": 7}, null]})),
        }),
    ]);
    for whose in [Whose::Session, Whose::Worker] {
        assert_eq!(read_value(&line, whose), expected);
    }
}

/// The harness writes an error of the API in the form of an answer. Each of its marks is enough alone.
#[test]
fn an_answer_that_the_harness_made_is_not_the_agents() {
    let line = assistant_line(&json!([{"type": "text", "text": "API Error: overloaded"}]));
    let modelled = |model: Value| {
        let mut line = line.clone();
        line["message"]["model"] = model;
        line
    };
    let marked = |mark: Value| with(line.clone(), "isApiErrorMessage", mark);
    let aside = with(line.clone(), "isSidechain", json!(true));
    for (what, line, session, worker) in [
        ("no mark", line.clone(), By::Agent, By::Agent),
        ("an error", marked(json!(true)), By::Harness, By::Harness),
        ("no error", marked(json!(false)), By::Agent, By::Agent),
        (
            "no model",
            modelled(json!("<synthetic>")),
            By::Harness,
            By::Harness,
        ),
        (
            "another name in brackets",
            modelled(json!("<none>")),
            By::Harness,
            By::Harness,
        ),
        ("one bracket", modelled(json!("<a")), By::Agent, By::Agent),
        ("a null", modelled(Value::Null), By::Agent, By::Agent),
        (
            "a worker, in the file of its session",
            aside.clone(),
            By::Unstated,
            By::Agent,
        ),
        (
            "an error of a worker",
            with(aside, "isApiErrorMessage", json!(true)),
            By::Harness,
            By::Harness,
        ),
    ] {
        for (whose, by) in [(Whose::Session, session), (Whose::Worker, worker)] {
            let Line::Items(said) = read_value(&line, whose) else {
                panic!("{what}: the line reads");
            };
            assert_eq!(said[0].by, by, "{what}, in the file of {whose:?}");
        }
    }
}

#[test]
fn a_prompt_is_the_persons_only_where_its_line_says_that_a_human_gave_it() {
    let line = |origin: Value| with(user_line(&json!("the words")), "origin", origin);
    let first = |line| with(line, "parentUuid", Value::Null);
    let human = || line(json!({"kind": "human"}));
    let plain = || user_line(&json!("the words"));
    let command = || user_line(&json!("<command-name>/tidy</command-name>"));
    for (what, given, session, worker) in [
        ("a human", human(), By::Person, By::Person),
        ("a human, first", first(human()), By::Person, By::Person),
        (
            "a human, and no word of the harness",
            with(human(), "isMeta", Value::Null),
            By::Person,
            By::Person,
        ),
        (
            "an origin that is null, first",
            first(line(Value::Null)),
            By::Unstated,
            By::Caller,
        ),
        ("no word of it", plain(), By::Unstated, By::Unstated),
        ("the first line", first(plain()), By::Unstated, By::Caller),
        ("a command", command(), By::Unstated, By::Unstated),
        (
            "the notice of a task",
            line(json!({"kind": "task-notification", "producer": "a-worker"})),
            By::Harness,
            By::Harness,
        ),
        (
            "a plugin",
            first(line(json!({"kind": "plugin", "name": "a-plugin"}))),
            By::Unstated,
            By::Unstated,
        ),
        (
            "a schedule",
            line(json!({"kind": "schedule"})),
            By::Unstated,
            By::Unstated,
        ),
        (
            "another case",
            line(json!({"kind": "Human"})),
            By::Unstated,
            By::Unstated,
        ),
        (
            "a list",
            line(json!({"kind": ["human"]})),
            By::Unstated,
            By::Unstated,
        ),
        ("a word", line(json!("human")), By::Unstated, By::Unstated),
        (
            "a mark in another place",
            with(plain(), "kind", json!("human")),
            By::Unstated,
            By::Unstated,
        ),
        (
            "the harness",
            with(plain(), "isMeta", json!(true)),
            By::Harness,
            By::Harness,
        ),
        (
            "the harness, beside a human",
            with(human(), "isMeta", json!(true)),
            By::Harness,
            By::Harness,
        ),
        (
            "a flag that is none",
            with(human(), "isMeta", json!("yes")),
            By::Unstated,
            By::Unstated,
        ),
        (
            "a worker, in the file of its session",
            with(first(plain()), "isSidechain", json!(true)),
            By::Caller,
            By::Caller,
        ),
    ] {
        for (whose, by) in [(Whose::Session, session), (Whose::Worker, worker)] {
            let Line::Items(said) = read_value(&given, whose) else {
                panic!("{what}: the line reads");
            };
            assert_eq!(said.len(), 1, "{what}");
            assert_eq!(said[0].by, by, "{what}, in the file of {whose:?}");
        }
    }
    // The images of a prompt are of the one who gave it.
    let line = with(
        user_line(&json!([{"type": "text", "text": "look"}, image_block()])),
        "origin",
        json!({"kind": "human"}),
    );
    assert_eq!(
        read_value(&line, Whose::Session),
        items_by(By::Person, [words("look"), image_item()])
    );
}

#[test]
fn a_result_is_of_the_tool_with_its_texts_joined_and_its_images_after_it() {
    let result = |failed, text: &str| What::Result {
        call: Some("toolu_1".to_owned()),
        outcome: if failed {
            ToolOutcome::Failed
        } else {
            ToolOutcome::Ok
        },
        text: Raw::new(text),
    };
    let block = |content: Value| json!({"type": "tool_result", "tool_use_id": "toolu_1", "content": content});
    for (block, expected) in [
        (
            block(json!("what it holds")),
            vec![result(false, "what it holds")],
        ),
        (
            with(block(json!("it broke")), "is_error", json!(true)),
            vec![result(true, "it broke")],
        ),
        (
            with(block(json!("it went")), "is_error", json!(false)),
            vec![result(false, "it went")],
        ),
        (
            block(json!([
                {"type": "text", "text": "one"}, image_block(), {"type": "text", "text": "two\n"}
            ])),
            vec![result(false, "one\ntwo\n"), image_item()],
        ),
        (
            block(json!([
                {"type": "tool_reference", "tool_name": "WebSearch"},
                {"type": "tool_reference", "tool_name": "WebFetch"}
            ])),
            vec![result(false, "WebSearch\nWebFetch")],
        ),
        (block(json!([])), vec![result(false, "")]),
        (block(Value::Null), vec![result(false, "")]),
        (
            json!({"type": "tool_result", "tool_use_id": "toolu_1"}),
            vec![result(false, "")],
        ),
    ] {
        // Whoever the line names gave the prompt, never the result.
        let line = with(
            user_line(&json!([block])),
            "origin",
            json!({"kind": "human"}),
        );
        assert_eq!(
            read_value(&line, Whose::Worker),
            items_by(By::Tool, expected),
            "{line}"
        );
    }
}

/// The marks are those of the recordings, where every refused call holds the first or the second.
/// The third stands in them as false alone.
#[test]
fn how_a_call_ended_is_said_by_the_marks_of_the_harness_and_never_by_words() {
    let failed =
        json!({"type": "tool_result", "content": "User rejected tool use", "is_error": true});
    let went = json!({"type": "tool_result", "content": "it went", "is_error": false});
    let marked = |blocks: Value, key: &str, mark: Value| with(user_line(&blocks), key, mark);
    let cut_off = json!({"stdout": "", "interrupted": true});
    use ToolOutcome::{Failed, Interrupted, Ok, Refused};
    for (line, expected) in [
        (user_line(&json!([failed])), vec![Failed]),
        (
            marked(json!([failed]), "toolDenialKind", json!("user-rejected")),
            vec![Refused],
        ),
        (
            marked(json!([failed]), "toolDenialKind", json!("permission-rule")),
            vec![Refused],
        ),
        (
            marked(json!([failed]), "toolDenialKind", json!("a-new-kind")),
            vec![Failed],
        ),
        (
            marked(json!([went]), "toolDenialKind", json!("user-rejected")),
            vec![Ok],
        ),
        (
            marked(json!([went]), "toolUseResult", cut_off.clone()),
            vec![Interrupted],
        ),
        (
            marked(
                json!([went]),
                "toolUseResult",
                json!({"interrupted": false}),
            ),
            vec![Ok],
        ),
        (
            marked(
                json!([failed]),
                "toolUseResult",
                json!("Error: interrupted"),
            ),
            vec![Failed],
        ),
        // A mark of the line is of neither where it holds two results.
        (
            marked(
                json!([failed, went]),
                "toolDenialKind",
                json!("user-rejected"),
            ),
            vec![Failed, Ok],
        ),
        (
            marked(json!([failed, went]), "toolUseResult", cut_off),
            vec![Failed, Ok],
        ),
    ] {
        let Line::Items(said) = read_value(&line, Whose::Session) else {
            panic!("a result reads: {line}");
        };
        let outcomes: Vec<ToolOutcome> = said
            .iter()
            .map(|said| match said.what {
                What::Result { outcome, .. } => outcome,
                _ => panic!("only results: {line}"),
            })
            .collect();
        assert_eq!(outcomes, expected, "{line}");
    }
}

#[test]
fn a_compaction_is_its_boundary_and_its_summary() {
    let boundary = with(
        with(
            system_line("compact_boundary"),
            "content",
            json!("Made shorter"),
        ),
        "compactMetadata",
        json!({"trigger": "manual", "preTokens": 45743}),
    );
    let compaction = |trigger: Option<&str>, text: Option<&str>| {
        items_by(
            By::Harness,
            [What::Compaction {
                trigger: trigger.map(str::to_owned),
                text: text.map(Raw::new),
            }],
        )
    };
    assert_eq!(
        read_value(&boundary, Whose::Session),
        compaction(Some("manual"), None)
    );
    assert_eq!(
        read_value(&system_line("compact_boundary"), Whose::Session),
        compaction(None, None)
    );
    for content in [
        json!("the summary\nof it"),
        json!([{"type": "text", "text": "the summary"}, {"type": "text", "text": "of it"}]),
    ] {
        let summary = with(user_line(&content), "isCompactSummary", json!(true));
        assert_eq!(
            read_value(&summary, Whose::Session),
            compaction(None, Some("the summary\nof it"))
        );
    }
}

/// The lines that the harness writes of a command that it runs by itself: the person reads the command as they typed
/// it and the answer, and nothing of the marks. The same text from anybody else stands as it is.
#[test]
fn a_command_of_the_harness_reads_as_it_was_typed_and_answered() {
    let of = |source: &str, text: &str| with(user_line(&json!(text)), "rowSource", json!(source));
    let marked = |args: &str| {
        format!(
            "<command-name>/compact</command-name>\n            <command-message>compact</command-message>\n            <command-args>{args}</command-args>"
        )
    };
    for (args, typed) in [
        ("", "/compact"),
        ("keep the apples", "/compact keep the apples"),
        ("a </command-args> b", "/compact a </command-args> b"),
    ] {
        assert_eq!(
            read_value(&of("local", &marked(args)), Whose::Session),
            items_by(By::Unstated, [words(typed)])
        );
    }
    let turned = "<command-message>tidy</command-message>\n<command-name>/tidy</command-name>";
    assert_eq!(
        read_value(&of("local", turned), Whose::Session),
        items_by(By::Unstated, [words("/tidy")])
    );
    let printed = "<local-command-stdout>## Baskets\n\nFour.</local-command-stdout>";
    for line in [
        of("local", printed),
        with(system_line("local_command"), "content", json!(printed)),
    ] {
        assert_eq!(
            read_value(&line, Whose::Session),
            items_by(By::Harness, [words("## Baskets\n\nFour.")])
        );
    }
    let failed = "<local-command-stderr>No basket.</local-command-stderr>";
    assert_eq!(
        read_value(&of("local", failed), Whose::Session),
        items_by(By::Harness, [words("No basket.")])
    );
    // What a compaction prints names each hook that ran, with its whole command.
    let compacted = "<local-command-stdout>Compacted PreCompact [/work/hooks/count.mjs] completed successfully</local-command-stdout>";
    let repeats = with(of("local", compacted), "repeatsCompactSummary", json!(true));
    assert_eq!(
        read_value(&repeats, Whose::Session),
        items_by(By::Harness, [words("Compacted")])
    );
    let caveat = "<local-command-caveat>For the model.</local-command-caveat>";
    let meta = |source: &str| with(of(source, caveat), "isMeta", json!(true));
    assert_eq!(read_value(&meta("harness"), Whose::Session), Line::Passed);
    assert_ne!(read_value(&meta("else"), Whose::Session), Line::Passed);
    // Whoever types the marks hides nothing by them.
    for text in [caveat, printed, compacted, &marked("")] {
        for line in [
            user_line(&json!(text)),
            of("typed", text),
            of("harness", text),
        ] {
            assert_eq!(
                read_value(&line, Whose::Session),
                items_by(By::Unstated, [words(text)]),
                "{line}"
            );
        }
    }
    for text in [
        "Count.",
        "<command-name>tidy</command-name>",
        "<command-name>/tidy",
        &format!("{} more", marked("")),
    ] {
        assert_eq!(
            read_value(&of("local", text), Whose::Session),
            items_by(By::Unstated, [words(text)])
        );
    }
}

#[test]
fn what_the_harness_says_to_the_person_is_given_as_its_words() {
    // What a command printed. Its line holds the record of the run.
    let printed = with(
        with(
            system_line("local_command"),
            "content",
            json!("It is done."),
        ),
        "commandRun",
        json!({"command": "tidy", "args": ""}),
    );
    assert_eq!(
        read_value(&printed, Whose::Session),
        items_by(By::Harness, [words("It is done.")])
    );
    // The command as it was typed. A `user` line that the harness does not say it made is a prompt as it stands.
    let typed = json!("<command-name>/tidy</command-name>");
    for (line, text) in [
        (
            with(system_line("local_command"), "content", typed.clone()),
            "/tidy",
        ),
        (user_line(&typed), "<command-name>/tidy</command-name>"),
    ] {
        assert_eq!(
            read_value(&line, Whose::Session),
            items_by(By::Unstated, [words(text)])
        );
    }
    let hooks = |errors: Value, context: Value, reason: Value| {
        let line = with(system_line("stop_hook_summary"), "hookErrors", errors);
        let line = with(
            line,
            "hookInfos",
            json!([{"command": "a-hook", "durationMs": 7}]),
        );
        with(
            with(line, "hookAdditionalContext", context),
            "stopReason",
            reason,
        )
    };
    assert_eq!(
        read_value(
            &hooks(json!(["it broke"]), json!(["mind this"]), json!("not yet")),
            Whose::Session
        ),
        items_by(
            By::Harness,
            [words("it broke"), words("mind this"), words("not yet")]
        )
    );
    let silent = hooks(json!([]), json!([]), json!(""));
    for line in [&silent, &hooks(json!([""]), Value::Null, Value::Null)] {
        assert_eq!(read_value(line, Whose::Session), Line::Passed);
    }
    for flag in ["preventedContinuation", "hasOutput"] {
        assert_eq!(
            read_value(&with(silent.clone(), flag, json!(true)), Whose::Session),
            unknown("system:stop_hook_summary"),
            "{flag}: something came of a hook, and the line does not say what"
        );
    }
}

/// A prompt that the person or the harness gave while a turn ran stands in no other line.
#[test]
fn a_prompt_that_came_while_a_turn_ran_is_given_and_never_passed_over() {
    let line = with(
        attachment_line("queued_command"),
        "rendered",
        json!([{"content": "and the other file too"}]),
    );
    assert_eq!(
        read_value(&line, Whose::Session),
        items_by(By::Unstated, [words("and the other file too")])
    );
    for rendered in [
        json!([]),
        json!("a text"),
        json!([{"content": 7}]),
        json!([7]),
    ] {
        assert_eq!(
            read_value(&with(line.clone(), "rendered", rendered), Whose::Session),
            unknown("attachment:queued_command")
        );
    }
}

/// A line of a prompt that came while a turn ran, as the harness tells the agent of it and with what the
/// attachment itself holds.
fn queued_line(prompt: &Value, origin: &Value) -> Value {
    let told = "<system-reminder>\nThe user sent a new message while you were working:\nand the other file too\n\nIMPORTANT: Look at it first.\n</system-reminder>";
    json!({
        "type": "attachment",
        "timestamp": AT,
        "attachment": {
            "type": "queued_command",
            "prompt": prompt,
            "commandMode": "prompt",
            "origin": origin,
            "humanTurn": true,
        },
        "rendered": [{"content": told}],
    })
}

/// Who gave it is said by the kind of its origin alone: the mode of the command and the mark of a turn of a
/// human stand beside a prompt of another session as well.
#[test]
fn a_prompt_that_came_while_a_turn_ran_is_its_own_words_of_whom_its_origin_names() {
    let prompt = json!("and the other file too");
    let peer = json!({
        "kind": "peer",
        "from": "a-session",
        "name": "human",
        "body": "and the other file too",
    });
    for (what, origin, by) in [
        ("another session", peer, By::Unstated),
        ("a human", json!({"kind": "human"}), By::Person),
        (
            "the notice of a task",
            json!({"kind": "task-notification", "producer": "a-worker"}),
            By::Harness,
        ),
        ("a kind of its own", json!({"kind": "errand"}), By::Unstated),
        ("another case", json!({"kind": "Human"}), By::Unstated),
        ("a list", json!({"kind": ["human"]}), By::Unstated),
        ("a word", json!("human"), By::Unstated),
        ("none", Value::Null, By::Unstated),
    ] {
        for whose in [Whose::Session, Whose::Worker] {
            assert_eq!(
                read_value(&queued_line(&prompt, &origin), whose),
                items_by(by, [words("and the other file too")]),
                "{what}"
            );
        }
    }
    // A mark of the line is none of the attachment.
    let line = with(
        queued_line(&prompt, &Value::Null),
        "origin",
        json!({"kind": "human"}),
    );
    assert_eq!(
        read_value(&line, Whose::Session),
        items_by(By::Unstated, [words("and the other file too")])
    );
    // A prompt of blocks reads as the content of a message.
    let blocks = json!([{"type": "text", "text": "look"}, image_block()]);
    assert_eq!(
        read_value(
            &queued_line(&blocks, &json!({"kind": "human"})),
            Whose::Session
        ),
        items_by(By::Person, [words("look"), image_item()])
    );
}

/// Where the attachment does not hold the prompt, what the harness told the agent stands for it, and it is
/// the person's in no such line, since the harness's own words stand around it.
#[test]
fn a_prompt_that_the_attachment_does_not_hold_is_what_the_harness_told_the_agent() {
    let human = json!({"kind": "human"});
    let told = queued_line(&Value::Null, &human)["rendered"][0]["content"].clone();
    let told = told.as_str().expect("the frame is a text");
    for prompt in [
        Value::Null,
        json!(""),
        json!(7),
        json!([]),
        json!([7]),
        json!([{"type": "a-new-block"}]),
        json!({"text": "and the other file too"}),
    ] {
        assert_eq!(
            read_value(&queued_line(&prompt, &human), Whose::Session),
            items_by(By::Unstated, [words(told)]),
            "{prompt}"
        );
    }
    let mut line = queued_line(&Value::Null, &human);
    let attachment = line["attachment"].as_object_mut().expect("an object");
    attachment.remove("prompt");
    assert_eq!(
        read_value(&line, Whose::Session),
        items_by(By::Unstated, [words(told)])
    );
}

/// The one line of the recordings, of release 2.1.354. The scrubber gave its keys invented words, since no
/// rule named them, so the test gives two of them back the names that the harness has for them.
#[test]
fn the_recorded_prompt_that_came_while_a_turn_ran_is_the_persons_own_words() {
    let is_queued = |line: &Value| line["attachment"]["type"] == "queued_command";
    let mut queued: Vec<Value> = (RECORDINGS.values())
        .flat_map(|transcript| lines(transcript))
        .map(|line| serde_json::from_slice::<Value>(line).unwrap())
        .filter(is_queued)
        .collect();
    assert_eq!(queued.len(), 1, "one line of the recordings is of the kind");
    let mut line = queued.remove(0);
    let told = |line: &Value| match read_value(line, Whose::Session) {
        Line::Items(said) => match said.as_slice() {
            [
                Said {
                    by,
                    what: What::Words(words),
                    ..
                },
            ] => (format!("{by:?}"), words.as_str().to_owned()),
            _ => panic!("the line says one thing"),
        },
        _ => panic!("the line reads"),
    };
    let (by, frame) = told(&line);
    assert_eq!(by, "Unstated");
    assert!(
        frame.lines().count() > 1,
        "the words of the harness stand around it"
    );

    let attachment = line["attachment"].as_object_mut().expect("an object");
    let prompt = attachment.remove("larch-3").expect("the prompt");
    attachment.remove("moss-8").expect("the origin");
    attachment.insert("prompt".to_owned(), prompt.clone());
    attachment.insert("origin".to_owned(), json!({"kind": "human"}));
    let prompt = prompt.as_str().expect("the prompt is a text");
    assert_eq!(prompt.split(' ').count(), 8);
    assert_eq!(told(&line), ("Person".to_owned(), prompt.to_owned()));
}

#[test]
fn the_records_of_the_harness_are_passed_over_each_with_its_reason() {
    for (kind, reason) in PASSED {
        assert!(!reason.is_empty(), "{kind}");
        assert_eq!(
            read_value(&json!({"type": kind, "sessionId": "s-1"}), Whose::Session),
            Line::Passed,
            "{kind}"
        );
    }
    for (kind, reason) in PASSED_ATTACHMENTS {
        assert!(!reason.is_empty(), "{kind}");
        assert_eq!(
            read_value(&attachment_line(kind), Whose::Worker),
            Line::Passed,
            "{kind}"
        );
    }
    assert_eq!(
        read_value(&system_line("turn_duration"), Whose::Session),
        Line::Passed
    );
    for blank in ["", " ", "\r", " \t\r\n"] {
        assert_eq!(read(blank.as_bytes(), Whose::Session), Line::Passed);
    }
}

/// The first rule: what was said stands in the chain of the conversation, so a record of a type that
/// no recording holds is the harness's own where it stands outside of it.
#[test]
fn a_new_record_outside_the_chain_of_the_conversation_is_the_harness_s_own() {
    let record =
        json!({"type": "a-new-record", "sessionId": "s-1", "timestamp": AT, "state": "words"});
    for whose in [Whose::Session, Whose::Worker] {
        assert_eq!(read_value(&record, whose), Line::Passed);
    }
    // Whatever is of the chain, or may hold what was said, is told, a null among it.
    for field in ["uuid", "parentUuid", "message", "content", "attachment"] {
        assert!(CHAIN.contains(&field));
        for value in [json!("a"), Value::Null] {
            assert_eq!(
                read_value(&with(record.clone(), field, value), Whose::Session),
                unknown("a-new-record"),
                "{field}"
            );
        }
    }
    assert_eq!(CHAIN.len(), 5);
    // No line of these types is one of the harness's own by the rule, whatever it lacks.
    for kind in ["user", "assistant", "system", "attachment"] {
        assert_eq!(
            read_value(&json!({"type": kind, "sessionId": "s-1"}), Whose::Session),
            unknown(kind)
        );
    }
}

/// The recordings are the ground of the first rule: every line of them that says something has an id
/// and names the line before it, and no record of the harness's own does either.
#[test]
fn the_chain_of_the_recordings_holds_every_line_that_was_said_and_no_other_record() {
    let mut told = [0, 0];
    for line in RECORDINGS.values().flat_map(|transcript| lines(transcript)) {
        let value: Value = serde_json::from_slice(line).unwrap();
        let kind = value["type"].as_str().unwrap();
        let own = PASSED.iter().any(|(passed, _)| *passed == kind);
        for field in ["uuid", "parentUuid"] {
            assert_eq!(value.get(field).is_none(), own, "{kind}: {field}");
        }
        told[usize::from(own)] += 1;
    }
    assert!(told.iter().all(|count| *count > 100), "{told:?}");
}

/// The second rule: what the harness lays into the context by itself is its own, and what somebody may
/// have given is said.
#[test]
fn a_new_attachment_is_the_harness_s_own_unless_its_name_says_that_somebody_gave_it() {
    for kind in ["a_new_reminder", "another.new-listing", "Task_State"] {
        assert_eq!(
            read_value(&attachment_line(kind), Whose::Session),
            Line::Passed,
            "{kind}"
        );
    }
    for word in GIVEN {
        for kind in [
            (*word).to_owned(),
            format!("a_new_{word}s"),
            word.to_ascii_uppercase(),
        ] {
            assert_eq!(
                read_value(&attachment_line(&kind), Whose::Session),
                unknown(&format!("attachment:{kind}")),
            );
        }
    }
    // What a person gives by the names that the harness has for it.
    for kind in [
        "queued_command",
        "directory",
        "selected_lines",
        "pasted_text",
        "agent_mention",
    ] {
        assert_eq!(
            read_value(&attachment_line(kind), Whose::Session),
            unknown(&format!("attachment:{kind}")),
        );
    }
}

/// Of what somebody may have given the harness keeps what it told the agent, as that a file changed.
#[test]
fn a_new_attachment_that_somebody_gave_is_what_the_harness_told_the_agent_of_it() {
    let told = json!([{"content": "The file barn.txt changed."}, {"content": "It has 7 lines."}]);
    for kind in ["edited_text_file", "hook_additional_context", "a_new_image"] {
        let line = with(attachment_line(kind), "rendered", told.clone());
        assert_eq!(
            read_value(&line, Whose::Session),
            items_by(
                By::Harness,
                [
                    words("The file barn.txt changed."),
                    words("It has 7 lines.")
                ]
            ),
            "{kind}"
        );
        // Where the line keeps no words of it, it is said to be not known.
        for rendered in [
            json!([]),
            json!("a text"),
            json!([{"content": 7}]),
            Value::Null,
        ] {
            assert_eq!(
                read_value(&with(line.clone(), "rendered", rendered), Whose::Session),
                unknown(&format!("attachment:{kind}"))
            );
        }
    }
    // What the harness lays into the context by itself stays its own, whatever it told the agent.
    let own = with(attachment_line("a_new_reminder"), "rendered", told.clone());
    assert_eq!(read_value(&own, Whose::Session), Line::Passed);
    // And a kind that is no plain name is passed over nowhere.
    let odd = with(attachment_line("two words"), "rendered", told);
    assert!(matches!(read_value(&odd, Whose::Session), Line::Items(_)));
}

/// A `system` line is the harness's word to the person, so its text is given whatever it is about.
#[test]
fn a_new_system_line_with_a_text_is_words_of_the_harness() {
    for kind in ["away_summary", "a_new_notice", "two words"] {
        let line = with(system_line(kind), "content", json!("The barn was counted."));
        for whose in [Whose::Session, Whose::Worker] {
            assert_eq!(
                read_value(&line, whose),
                items_by(By::Harness, [words("The barn was counted.")]),
                "{kind}"
            );
        }
    }
    for content in [
        Value::Null,
        json!(""),
        json!(7),
        json!(["a"]),
        json!({"text": "a"}),
    ] {
        assert_eq!(
            read_value(
                &with(system_line("a_new_notice"), "content", content),
                Whose::Session
            ),
            unknown("system:a_new_notice")
        );
    }
}

/// The record names the account and its organisation, so it gives nothing in any form, not even a
/// line that is not known.
#[test]
fn nothing_is_given_of_the_record_of_the_owner() {
    let id = "11111111-2222-4333-8444-555555555555";
    for line in [
        format!(r#"{{"type":"session-owner","accountUuid":"{id}","organizationUuid":"{id}"}}"#),
        format!(r#"{{"accountUuid":["{id}"],"new":{{"{id}":1}},"type":"session-owner"}}"#),
        format!(r#"{{"type":"session-owner","subtype":"{id}"}}"#),
        format!(r#"{{"type":"session-owner","accountUuid":"{id}\ud83d"}}"#),
        format!(
            r#"{{"type":"session-owner","accountUuid":{}"{id}"{}}}"#,
            "[".repeat(200),
            "]".repeat(200)
        ),
    ] {
        assert_eq!(
            read(line.as_bytes(), Whose::Session),
            Line::Passed,
            "{line}"
        );
    }
}

#[test]
fn a_form_that_is_not_known_is_said_to_be_so_with_its_type() {
    let text = json!({"type": "text", "text": "the words"});
    let result = |content: Value| user_line(&json!([{"type": "tool_result", "content": content}]));
    let result_with = |key: &str, value: Value| {
        let block = json!({"type": "tool_result", "content": "a"});
        user_line(&json!([with(block, key, value)]))
    };
    let source = |source: Value| user_line(&json!([{"type": "image", "source": source}]));
    for (line, shape) in [
        (
            json!({"type": "a-new-record", "uuid": "u-1"}),
            "a-new-record",
        ),
        (json!({"type": "User", "message": {}}), "User"),
        (json!({"type": ""}), ""),
        (json!({"type": "two words"}), "two words"),
        (system_line("a_new_boundary"), "system:a_new_boundary"),
        (json!({"type": "system"}), "system"),
        (attachment_line("a_new_file"), "attachment:a_new_file"),
        (json!({"type": "attachment"}), "attachment"),
        (json!({"type": "user"}), "user"),
        (
            with(user_line(&json!([text])), "subtype", json!("new")),
            "user",
        ),
        (user_line(&Value::Null), "user"),
        (result_with("is_error", json!("yes")), "user"),
        (result_with("tool_use_id", json!(7)), "user"),
        (
            source(json!({"type": "base64", "media_type": 7, "data": "aW52"})),
            "user",
        ),
        (
            with(
                user_line(&json!("a")),
                "message",
                json!({"role": 7, "content": "a"}),
            ),
            "user",
        ),
        (user_line(&json!(7)), "user"),
        (user_line(&json!([])), "user"),
        (user_line(&json!(["a text"])), "user"),
        (user_line(&json!([{"text": "no type"}])), "user"),
        (user_line(&json!([{"type": "text", "text": 7}])), "user"),
        (
            user_line(&json!([{"type": "tool_use", "name": "Read", "input": {}}])),
            "user",
        ),
        (user_line(&json!([{"type": "document"}, 7])), "user"),
        (result(json!(7)), "user"),
        (
            source(json!({"type": "url", "url": "https://example.com/a.png"})),
            "user",
        ),
        (
            source(json!({"type": "a-new-place", "data": "aW52"})),
            "user",
        ),
        (
            source(json!({"type": "base64", "media_type": "image/png"})),
            "user",
        ),
        (
            with(
                user_line(&json!("a")),
                "message",
                json!({"role": "assistant", "content": "a"}),
            ),
            "user",
        ),
        (assistant_line(&json!([])), "assistant"),
        (
            assistant_line(&json!([{"type": "tool_use", "id": "toolu_1", "name": "Read"}])),
            "assistant",
        ),
        (
            assistant_line(&json!([{"type": "tool_use", "id": 7, "name": "Read", "input": {}}])),
            "assistant",
        ),
        (assistant_line(&json!([{"type": "thinking"}])), "assistant"),
        (
            with(system_line("local_command"), "content", json!(["a"])),
            "system:local_command",
        ),
        (
            with(
                system_line("compact_boundary"),
                "compactMetadata",
                json!("manual"),
            ),
            "system:compact_boundary",
        ),
        (
            with(
                system_line("compact_boundary"),
                "compactMetadata",
                json!({"trigger": 7}),
            ),
            "system:compact_boundary",
        ),
        (
            with(
                system_line("stop_hook_summary"),
                "hookErrors",
                json!([{"text": "a"}]),
            ),
            "system:stop_hook_summary",
        ),
        (
            with(system_line("stop_hook_summary"), "hasOutput", json!("yes")),
            "system:stop_hook_summary",
        ),
    ] {
        assert_eq!(read_value(&line, Whose::Session), unknown(shape), "{line}");
    }
    for line in [
        "7",
        "null",
        "[]",
        "{}",
        "[1,2]",
        "\"user\"",
        r#"{"type":7}"#,
        r#"["user"]"#,
    ] {
        assert_eq!(
            read(line.as_bytes(), Whose::Session),
            Line::Unknown { shape: None },
            "{line}"
        );
    }
}

/// The kind of an attachment and the subtype of a system line say which form it is that is not
/// known, and they are taken only where they are plain names, so that no other text gets out.
#[test]
fn the_kind_of_a_line_that_is_not_known_is_given_where_it_is_a_plain_name() {
    let longest = "k".repeat(64);
    for kind in ["hook_success", "a-new.file2"] {
        assert_eq!(
            read_value(&attachment_line(kind), Whose::Session),
            unknown(&format!("attachment:{kind}"))
        );
    }
    for kind in ["hook_success", "a-new.kind2", longest.as_str()] {
        assert_eq!(
            read_value(&system_line(kind), Whose::Session),
            unknown(&format!("system:{kind}"))
        );
    }
    let longer = "k".repeat(65);
    for kind in [
        "",
        "two words",
        "a/b",
        "a:b",
        "me@example.com",
        "\u{e9}",
        longer.as_str(),
    ] {
        assert_eq!(
            read_value(&attachment_line(kind), Whose::Session),
            unknown("attachment")
        );
        assert_eq!(
            read_value(&system_line(kind), Whose::Session),
            unknown("system")
        );
    }
    // The other types have no second word.
    let line =
        json!({"type": "a-new-record", "subtype": "a_kind", "attachment": {"type": "a_kind"}});
    assert_eq!(read_value(&line, Whose::Session), unknown("a-new-record"));
}

#[test]
fn a_request_whose_id_is_longer_than_an_id_may_be_is_none() {
    let longest = "r".repeat(ExternalId::MAX_LEN);
    let longer = "r".repeat(ExternalId::MAX_LEN + 1);
    // Half of this one is too long once it is stored.
    let wide = "\u{e9}".repeat(ExternalId::MAX_LEN / 2);
    for (id, given) in [
        (longest.as_str(), true),
        (longer.as_str(), false),
        (wide.as_str(), false),
        ("", false),
    ] {
        let line = with(
            assistant_line(&json!([{"type": "text", "text": "a"}])),
            "requestId",
            json!(id),
        );
        let Line::Items(said) = read_value(&line, Whose::Session) else {
            panic!("the words are given whatever the id is");
        };
        assert_eq!(said[0].request.as_deref(), given.then_some(id));
    }
}

/// How many bytes the answer to a line holds.
fn held(line: &Line) -> usize {
    let text = |text: &Option<String>| text.as_ref().map_or(0, String::len);
    let Line::Items(said) = line else {
        return 0;
    };
    said.iter()
        .map(|said| {
            size_of::<Said>()
                + text(&said.request)
                + match &said.what {
                    What::Words(words) => words.as_str().len(),
                    What::Thinking(words) => words.as_ref().map_or(0, |words| words.as_str().len()),
                    What::Call { call, tool, input } => {
                        text(call) + tool.as_str().len() + input.json().len()
                    }
                    What::Result {
                        call, text: words, ..
                    } => text(call) + words.as_str().len(),
                    What::Image { media, .. } => text(media),
                    What::Compaction {
                        trigger,
                        text: words,
                    } => text(trigger) + words.as_ref().map_or(0, |words| words.as_str().len()),
                    What::Unknown { shape, .. } => text(shape),
                    _ => panic!("a form that this sum does not know"),
                }
        })
        .sum()
}

/// A line of many parts would hold many times its own size, since each part takes the room of an
/// item and names the request. So a line of too many is not known.
#[test]
fn a_line_holds_no_more_than_its_size_and_a_bounded_rest() {
    let answer = |request: &str, content: &str| {
        format!(
            r#"{{"type":"assistant","requestId":"{request}","message":{{"content":[{content}]}}}}"#
        )
    };
    let prompt =
        |content: &str| format!(r#"{{"type":"user","message":{{"content":[{content}]}}}}"#);
    let list = |part: &str, count: usize| vec![part; count].join(",");
    let word = r#"{"type":"text","text":"a"}"#;
    let result = |parts: &str| format!(r#"{{"type":"tool_result","content":[{parts}]}}"#);
    let count = |line: &str| match read(line.as_bytes(), Whose::Session) {
        Line::Items(said) => Some(said.len()),
        Line::Unknown { .. } => None,
        other => panic!("{other:?}"),
    };

    assert_eq!(
        count(&answer("r", &list(word, MOST_PARTS))),
        Some(MOST_PARTS)
    );
    assert_eq!(count(&answer("r", &list(word, MOST_PARTS + 1))), None);
    assert_eq!(count(&prompt(&list(word, MOST_PARTS + 1))), None);
    // The parts of the results count too. One result of too many is not known, beside the words.
    let half = result(&list("7", MOST_PARTS / 2));
    assert_eq!(count(&prompt(&half)), Some(1 + MOST_PARTS / 2));
    assert_eq!(count(&prompt(&list(&half, 2))), None);
    let long = result(&list("7", MOST_PARTS + 1));
    assert_eq!(count(&prompt(&format!("{word},{long}"))), Some(2));
    let queued = |count| {
        let parts = list(r#"{"content":"a"}"#, count);
        format!(
            r#"{{"type":"attachment","attachment":{{"type":"queued_command"}},"rendered":[{parts}]}}"#
        )
    };
    assert_eq!(count(&queued(MOST_PARTS)), Some(MOST_PARTS));
    assert_eq!(count(&queued(MOST_PARTS + 1)), None);
    let hooks = |errors, contexts| {
        format!(
            r#"{{"type":"system","subtype":"stop_hook_summary","hookErrors":[{}],"hookAdditionalContext":[{}]}}"#,
            list(r#""a""#, errors),
            list(r#""a""#, contexts)
        )
    };
    assert_eq!(count(&hooks(MOST_PARTS, 0)), Some(MOST_PARTS));
    assert_eq!(count(&hooks(MOST_PARTS, 1)), None);

    // The longest line that the daemon reads, of each form that could hold the most.
    let longest = 64 * 1024 * 1024;
    let room = longest - 256 * 1024;
    let id = "r".repeat(ExternalId::MAX_LEN);
    let share = "a".repeat(room / MOST_PARTS - word.len());
    let names: String = (0..room / 14).map(|n| format!(r#""n{n:08}":0,"#)).collect();
    let results = result(&list("7", MOST_PARTS - 1));
    for (what, line) in [
        ("tiny parts", answer(&id, &list("7", room / 2))),
        (
            "tiny parts of results",
            prompt(&list(&results, room / results.len())),
        ),
        (
            "one text",
            answer(
                &id,
                &format!(r#"{{"type":"text","text":"{}"}}"#, "a".repeat(room)),
            ),
        ),
        (
            "one input",
            answer(
                &id,
                &format!(
                    r#"{{"type":"tool_use","name":"a","input":[{}]}}"#,
                    list("7", room / 2)
                ),
            ),
        ),
        (
            "as many texts as may be",
            answer(
                &id,
                &list(
                    &format!(r#"{{"type":"text","text":"{share}"}}"#),
                    MOST_PARTS,
                ),
            ),
        ),
        (
            "a long request",
            answer(&"r".repeat(room), &list(word, MOST_PARTS)),
        ),
        (
            "many names",
            answer(&id, &format!("{word},{{{names}\"type\":\"a\"}}")),
        ),
    ] {
        assert!(line.len() <= longest, "{what}: {} bytes", line.len());
        let held = held(&read(line.as_bytes(), Whose::Session));
        let rest = MOST_PARTS * (size_of::<Said>() + ExternalId::MAX_LEN);
        assert!(rest < 2 * 1024 * 1024, "{rest}");
        assert!(
            held <= line.len() + rest,
            "{what}: {held} of {}",
            line.len()
        );
    }
}

#[test]
fn what_is_no_json_is_said_to_be_none() {
    for line in [
        &b"not JSON"[..],
        b"{\"type\":\"session-owner\"",
        b"{\"type\":\"user\"} {}",
        b"{'type':'user'}",
        b"\"\x01\"",
        b"{\"type\":\"user\",\"text\":\"\xff\"}",
        b"\xef\xbb\xbf{}",
        b"\0",
    ] {
        assert_eq!(read(line, Whose::Session), Line::NoJson, "{line:?}");
    }
}

/// A part that is not known stands in its place beside the parts that are, with its type and its
/// length, so that nothing of a line is left out in silence.
#[test]
fn a_part_that_is_not_known_is_said_to_be_so_between_the_others() {
    let text = json!({"type": "text", "text": "the words"});
    let new = json!({"type": "a_new_block", "text": "more"});
    let given = |line: &Value| {
        let Line::Items(said) = read_value(line, Whose::Session) else {
            panic!("a line that is known in part gives what is known: {line}");
        };
        said.into_iter()
            .map(|said| (said.by, said.what))
            .collect::<Vec<_>>()
    };
    let block = || unknown_part(Some("a_new_block"), &new);
    assert_eq!(
        given(&assistant_line(&json!([new, text, 7, {"text": "no type"}]))),
        [
            (By::Agent, block()),
            (By::Agent, words("the words")),
            (By::Agent, unknown_part(None, &json!(7))),
            (By::Agent, unknown_part(None, &json!({"text": "no type"}))),
        ]
    );
    // A result that does not read is still the tool's.
    let odd = json!({"type": "tool_result", "content": 7});
    assert_eq!(
        given(&with(
            user_line(&json!([text, new, odd])),
            "origin",
            json!({"kind": "human"})
        )),
        [
            (By::Person, words("the words")),
            (By::Person, block()),
            (By::Tool, unknown_part(Some("tool_result"), &odd)),
        ]
    );
    let result = json!({"type": "tool_result", "tool_use_id": "toolu_1", "content": [new, text]});
    assert_eq!(
        given(&user_line(&json!([result]))),
        [
            (
                By::Tool,
                What::Result {
                    call: Some("toolu_1".to_owned()),
                    outcome: ToolOutcome::Ok,
                    text: Raw::new("the words"),
                }
            ),
            (By::Tool, block()),
        ]
    );
    assert_eq!(
        given(&with(
            user_line(&json!([new, text])),
            "isCompactSummary",
            json!(true)
        )),
        [
            (
                By::Harness,
                What::Compaction {
                    trigger: None,
                    text: Some(Raw::new("the words")),
                }
            ),
            (By::Harness, block()),
        ]
    );
    let hooks = with(
        with(
            system_line("stop_hook_summary"),
            "hookErrors",
            json!([7, "it broke"]),
        ),
        "hookAdditionalContext",
        json!("no list"),
    );
    assert_eq!(
        given(&hooks),
        [
            (By::Harness, unknown_part(None, &json!(7))),
            (By::Harness, words("it broke")),
            (By::Harness, unknown_part(None, &json!("no list"))),
        ]
    );
    let queued = with(
        attachment_line("queued_command"),
        "rendered",
        json!([{"content": "the words"}, {"content": 7}]),
    );
    assert_eq!(
        given(&queued),
        [
            (By::Unstated, words("the words")),
            (By::Unstated, unknown_part(None, &json!({"content": 7}))),
        ]
    );
}

/// The input is what the harness wrote: its names in their order, its numbers in their digits, a
/// name that stands twice, and what no value of the parser holds.
#[test]
fn the_input_of_a_call_is_the_text_of_its_line() {
    let deep = |depth: usize| format!("{}7{}", "[".repeat(depth), "]".repeat(depth));
    for input in [
        r#"{"file_path":"/work/notes.md","content":"a"}"#,
        r#"{"at":12345678901234567890,"part":1.10,"far":1e999}"#,
        r#"{"b":1, "a" : [ ],"b":2}"#,
        r#"{"cut":"a half: \ud83d","other":"\ude00"}"#,
        &deep(200),
        &deep(200_000),
    ] {
        let line = format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","input": {input} ,"name":"Write"}}]}}}}"#
        );
        let Line::Items(said) = read(line.as_bytes(), Whose::Session) else {
            panic!("a call reads");
        };
        let [
            Said {
                what: What::Call { input: read, .. },
                ..
            },
        ] = said.as_slice()
        else {
            panic!("one call");
        };
        assert!(read.json() == input);
    }
}

/// The harness cuts texts, and a cut may fall into a pair. A text of Rust holds no half of one, so
/// that block alone is not known.
#[test]
fn a_value_that_does_not_read_takes_nothing_else_with_it() {
    let half = r#"{"type":"text","text":"a half: \ud83d"}"#;
    let line = format!(
        r#"{{"type":"assistant","slug":"\ud83d","message":{{"content":[{{"type":"text","text":"a"}},{half}]}}}}"#
    );
    let Line::Items(said) = read(line.as_bytes(), Whose::Session) else {
        panic!("the other block reads");
    };
    assert_eq!(said[0].what, words("a"));
    assert_eq!(
        said[1].what,
        What::Unknown {
            shape: Some("text".to_owned()),
            bytes: half.len() as u64,
        }
    );
    let alone = r#"{"type":"user","message":{"content":"a half: \ud83d"}}"#;
    assert_eq!(read(alone.as_bytes(), Whose::Session), unknown("user"));
    let deep = format!("{}7{}", "[".repeat(200), "]".repeat(200));
    for line in [
        deep.clone(),
        format!(r#"["user",{deep}]"#),
        r#""\ud83d""#.to_owned(),
        "1e999".to_owned(),
    ] {
        assert_eq!(
            read(line.as_bytes(), Whose::Session),
            Line::Unknown { shape: None },
            "{line}"
        );
    }
    let open = "[".repeat(200_000);
    assert_eq!(read(open.as_bytes(), Whose::Session), Line::NoJson);
}

#[test]
fn a_text_comes_out_byte_for_byte() {
    let marks = "\u{1b}[31mred\u{1b}[0m\u{7}\r\n\t<script>alert(1)</script> &amp; \u{202e}back\u{202c} \u{200b}\u{feff}\0 e\u{301} \u{1f600}  ";
    let long = "a line of words\n".repeat(8 * 1024 * 1024 / 16);
    for text in [marks, " ", " \n", &long] {
        let blocks = json!([{"type": "text", "text": text}]);
        for line in [
            user_line(&json!(text)),
            user_line(&blocks),
            user_line(&json!([{"type": "tool_result", "content": text}])),
            user_line(&json!([{"type": "tool_result", "content": blocks}])),
            with(user_line(&json!(text)), "isCompactSummary", json!(true)),
            assistant_line(&blocks),
            assistant_line(&json!([{"type": "thinking", "thinking": text}])),
            assistant_line(&json!([{"type": "tool_use", "name": text, "input": {}}])),
            with(system_line("local_command"), "content", json!(text)),
            with(
                system_line("stop_hook_summary"),
                "hookErrors",
                json!([text]),
            ),
            with(system_line("stop_hook_summary"), "stopReason", json!(text)),
            with(
                attachment_line("queued_command"),
                "rendered",
                json!([{"content": text}]),
            ),
        ] {
            let kind = line["type"].clone();
            let Line::Items(said) = read_value(&line, Whose::Session) else {
                panic!("a line of {kind} with a text of {} bytes reads", text.len());
            };
            let [said] = said.as_slice() else {
                panic!("one thing is said in the line of {kind}");
            };
            let (What::Words(read)
            | What::Thinking(Some(read))
            | What::Call { tool: read, .. }
            | What::Result { text: read, .. }
            | What::Compaction {
                text: Some(read), ..
            }) = &said.what
            else {
                panic!("a text in the line of {kind}");
            };
            assert!(read.as_str() == text, "{kind}, {} bytes", text.len());
        }
    }
    let Line::Items(said) = read_value(&user_line(&json!("")), Whose::Session) else {
        panic!("a prompt of no words reads");
    };
    assert_eq!(said[0].what, words(""));
    let escapes =
        r#"{"type":"user","message":{"content":"\"\\\/\b\f\n\r\t\u0041\u00e9\ud83d\ude00"}}"#;
    let Line::Items(said) = read(escapes.as_bytes(), Whose::Session) else {
        panic!("every escape reads");
    };
    assert_eq!(said[0].what, words("\"\\/\u{8}\u{c}\n\r\tA\u{e9}\u{1f600}"));
}

#[test]
fn the_order_of_the_fields_says_nothing_and_a_time_that_is_none_is_no_time() {
    let one = r#"{"type":"user","origin":{"kind":"human"},"timestamp":"2030-01-07T08:00:02.033Z","message":{"role":"user","content":[{"type":"text","text":"a"}]}}"#;
    let other = r#"{"message":{"content":[{"text":"a","type":"text"}],"role":"user"},"timestamp":"2030-01-07T08:00:02.033Z","origin":{"kind":"human"},"type":"user"}"#;
    let expected = items_by(By::Person, [words("a")]);
    assert_eq!(read(one.as_bytes(), Whose::Session), expected);
    assert_eq!(read(other.as_bytes(), Whose::Session), expected);
    // A field that stands twice counts as it stands last, as every parser of the harness reads it.
    let twice = one.replacen(r#""type":"user""#, r#""type":"mode","type":"user""#, 1);
    assert_eq!(read(twice.as_bytes(), Whose::Session), expected);
    for time in [Value::Null, json!(7), json!("yesterday")] {
        let Line::Items(said) = read_value(
            &with(user_line(&json!("a")), "timestamp", time),
            Whose::Session,
        ) else {
            panic!("a line without a time reads");
        };
        assert_eq!(said[0].at, None);
    }
}

/// The transcript of each recording, by its path under `fixtures/transcripts/`.
pub(super) static RECORDINGS: LazyLock<BTreeMap<PathBuf, Vec<u8>>> = LazyLock::new(|| {
    fn walk(root: &Path, folder: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, found);
            } else if path.ends_with("transcript.jsonl") {
                let name = folder.strip_prefix(root).unwrap().to_owned();
                found.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/transcripts");
    let mut found = BTreeMap::new();
    walk(&root, &root, &mut found);
    found
});

fn lines(transcript: &[u8]) -> impl Iterator<Item = &[u8]> {
    transcript
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
}

#[test]
fn every_line_of_every_recording_is_known_and_says_what_its_type_can_say() {
    let mut versions = BTreeSet::new();
    let mut heard = BTreeSet::new();
    let mut refused = 0;
    for (name, transcript) in RECORDINGS.iter() {
        let worker = name.ends_with("i1-sitting-worker");
        let whose = if worker {
            Whose::Worker
        } else {
            Whose::Session
        };
        let mut callers = 0;
        for (at, line) in lines(transcript).enumerate() {
            let place = format!("line {} of {}", at + 1, name.display());
            let value: Value = serde_json::from_slice(line).unwrap();
            versions.extend(value["version"].as_str().map(str::to_owned));
            let said = match read(line, whose) {
                Line::Items(said) => said,
                Line::Passed => {
                    assert!(
                        value["type"] != "user" && value["type"] != "assistant",
                        "{place}"
                    );
                    continue;
                }
                other => panic!("{place} gave {other:?}"),
            };
            assert!(!said.is_empty(), "{place}");
            for said in said {
                if let What::Result { outcome, .. } = said.what {
                    let decided = value["permissionDecision"]["decision"].as_str();
                    refused += usize::from(outcome == ToolOutcome::Refused);
                    assert!(
                        decided != Some("reject") || outcome == ToolOutcome::Refused,
                        "{place}"
                    );
                }
                assert!(said.at.is_some(), "{place} states its time");
                assert_eq!(
                    said.by == By::Person,
                    value["origin"]["kind"] == "human",
                    "{place}"
                );
                assert_eq!(
                    said.by == By::Agent,
                    value["type"] == "assistant",
                    "{place}"
                );
                assert_eq!(
                    said.request.as_deref(),
                    value["requestId"].as_str(),
                    "{place}"
                );
                callers += usize::from(said.by == By::Caller);
                heard.insert(format!("{:?}", said.by));
            }
        }
        assert_eq!(callers, usize::from(worker), "{}", name.display());
    }
    assert_eq!(
        versions,
        RELEASES
            .iter()
            .map(|release| (*release).to_owned())
            .collect()
    );
    assert_eq!(refused, 6, "the refused calls of the recordings");
    assert_eq!(
        heard.len(),
        6,
        "each giver stands in a recording: {heard:?}"
    );
}

/// The importer's table names each shape that a release wrote. One that it gains is read here, or
/// it is passed over for a reason that is written down. This list may name a kind before that table
/// does, since each is the list of a block of its own and changes in a change of its own.
#[test]
fn every_shape_that_the_importer_knows_has_a_reading_here() {
    const READ: [&str; 4] = ["assistant", "attachment", "system", "user"];
    let shapes: BTreeSet<&str> = SHAPES.iter().map(|(kind, _, _)| *kind).collect();
    let here: BTreeSet<&str> = PASSED.iter().map(|(kind, _)| *kind).chain(READ).collect();
    let missing: Vec<&&str> = shapes.difference(&here).collect();
    assert!(missing.is_empty(), "no reading here of {missing:?}");
    assert_eq!(here.len(), PASSED.len() + READ.len(), "each stands once");
}

/// A kind of attachment is passed over only because a recording showed what it is.
#[test]
fn every_attachment_that_is_passed_over_stands_in_a_recording() {
    let recorded: BTreeSet<String> = RECORDINGS
        .values()
        .flat_map(|transcript| lines(transcript))
        .map(|line| serde_json::from_slice::<Value>(line).unwrap())
        .filter(|line| line["type"] == "attachment")
        .filter_map(|line| line["attachment"]["type"].as_str().map(str::to_owned))
        .collect();
    let here: BTreeSet<String> = PASSED_ATTACHMENTS
        .iter()
        .map(|(kind, _)| *kind)
        .chain(["queued_command"])
        .map(str::to_owned)
        .collect();
    assert_eq!(recorded, here);
    assert_eq!(here.len(), PASSED_ATTACHMENTS.len() + 1, "each stands once");
}

/// A recording for each take, one after the other, so that the suite sees every one of them.
fn in_turn() -> (impl Fn(&Take) -> Recording, impl Fn() -> bool) {
    let turn = std::rc::Rc::new(Cell::new(0));
    let next = turn.clone();
    let recording = move |_: &Take| {
        let at = next.replace(next.get() + 1);
        let transcript = RECORDINGS.values().nth(at % RECORDINGS.len()).cloned();
        Recording::new(Vec::new(), transcript)
    };
    (recording, move || turn.get() >= RECORDINGS.len())
}

#[test]
fn the_suite_knows_every_line_of_the_recordings() {
    let (recording, saw_all) = in_turn();
    suite::every_line_of_a_recording_is_known_where_conversations_are_read(
        ClaudeCode::observing,
        recording,
        || Controls::No,
    );
    assert!(saw_all());
}

#[test]
fn the_suite_is_told_of_each_line_of_the_recordings_that_is_cut() {
    let (recording, saw_all) = in_turn();
    suite::a_line_that_is_not_known_is_said_to_be_so(ClaudeCode::observing, recording, || {
        Controls::No
    });
    assert!(saw_all());
}

/// The lines of the recordings that say something, and one line of each other form, none of them
/// long, so that a case is quick.
static SEEDS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    let mut forms = BTreeSet::new();
    let mut seeds = Vec::new();
    for line in RECORDINGS.values().flat_map(|transcript| lines(transcript)) {
        let value: Value = serde_json::from_slice(line).unwrap();
        let form = (
            value["type"].to_string(),
            value["subtype"].to_string(),
            value["attachment"]["type"].to_string(),
        );
        let says = matches!(
            value["type"].as_str(),
            Some("user" | "assistant" | "system")
        );
        if line.len() < 8192 && (forms.insert(form) || says) {
            seeds.push(value);
        }
    }
    seeds
});

/// Every place in `value` that holds a value, `value` itself first.
fn places(value: &Value) -> Vec<String> {
    fn walk(value: &Value, here: &str, found: &mut Vec<String>) {
        found.push(here.to_owned());
        match value {
            Value::Object(fields) => {
                for (key, value) in fields {
                    let key = key.replace('~', "~0").replace('/', "~1");
                    walk(value, &format!("{here}/{key}"), found);
                }
            }
            Value::Array(values) => {
                for (at, value) in values.iter().enumerate() {
                    walk(value, &format!("{here}/{at}"), found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(value, "", &mut found);
    found
}

fn any_value() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(Value::from),
        any::<String>().prop_map(Value::String),
        Just(json!([])),
        Just(json!({})),
        Just(json!({"kind": "plugin"})),
        Just(json!([{"type": "text", "text": "a"}, {"type": "image"}, 7])),
    ]
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn a_line_of_a_recording_with_values_replaced_gives_an_answer_and_no_person(
        seed in any::<prop::sample::Index>(),
        changes in prop::collection::vec((any::<prop::sample::Index>(), any_value()), 1..4),
        whose in prop::sample::select(vec![Whose::Session, Whose::Worker]),
    ) {
        let mut line = seed.get(&SEEDS).clone();
        for (place, value) in changes {
            let places = places(&line);
            *line.pointer_mut(place.get(&places)).unwrap() = value;
        }
        match read_value(&line, whose) {
            Line::NoJson => prop_assert!(false, "a value is JSON"),
            Line::Items(said) => {
                prop_assert!(!said.is_empty());
                prop_assert!(
                    said.iter().all(|said| said.by != By::Person)
                        || line["origin"]["kind"] == "human"
                );
            }
            Line::Unknown { shape } => {
                let shape = shape.as_deref().map(|shape| shape.split(':').next().unwrap());
                prop_assert_eq!(shape, line["type"].as_str());
            }
            Line::Passed => {
                prop_assert!(line["type"] != "user" && line["type"] != "assistant");
            }
        }
    }

    #[test]
    fn a_line_of_a_recording_with_bytes_changed_gives_an_answer(
        seed in any::<prop::sample::Index>(),
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
        cut in any::<prop::sample::Index>(),
    ) {
        let mut line = serde_json::to_vec(seed.get(&SEEDS)).unwrap();
        for (at, byte) in changes {
            let at = at.index(line.len());
            line[at] = byte;
        }
        // Whatever comes out, it comes out, and the same again.
        prop_assert_eq!(read(&line, Whose::Session), read(&line, Whose::Session));
        line.truncate(cut.index(line.len()));
        let _ = read(&line, Whose::Worker);
    }
}

#[test]
fn no_debug_of_a_line_holds_a_word_of_it() {
    let said = json!([
        {"type": "text", "text": "marigold"},
        {"type": "thinking", "thinking": "marigold"},
        {"type": "tool_use", "id": "toolu_1", "name": "marigold", "input": {"marigold": "marigold"}},
    ]);
    let result = json!([{"type": "tool_result", "content": "marigold"}, image_block()]);
    for line in [
        assistant_line(&said),
        user_line(&json!("marigold")),
        user_line(&result),
        user_line(&json!([{"type": "marigold", "text": "marigold"}])),
        with(
            user_line(&json!("marigold")),
            "isCompactSummary",
            json!(true),
        ),
        with(system_line("local_command"), "content", json!("marigold")),
        with(
            system_line("stop_hook_summary"),
            "hookErrors",
            json!(["marigold"]),
        ),
        with(
            attachment_line("queued_command"),
            "rendered",
            json!([{"content": "marigold"}]),
        ),
        json!({"type": "last-prompt", "lastPrompt": "marigold"}),
        json!({"type": "a-new-record", "text": "marigold"}),
    ] {
        let given = ClaudeCode::observing()
            .read_line(&serde_json::to_vec(&line).unwrap(), Whose::Session)
            .expect("the adapter reads conversations");
        let printed = format!("{given:?} {given:#?}");
        assert!(
            !printed.contains("marigold") && !printed.contains("aW52ZW50ZWQ"),
            "{printed}"
        );
    }
}
