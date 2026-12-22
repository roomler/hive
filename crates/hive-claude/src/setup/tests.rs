use std::collections::BTreeSet;

use super::*;

const BINARY: &str = "/opt/hive/hive";
const KEY: &str = "0123456789abcdef";

fn entries() -> Entries {
    Entries {
        binary: BINARY.into(),
        status_line: format!("{BINARY}{STATUS_WORDS}{KEY}"),
        home: None,
        form: Form::Command,
    }
}

/// The entries of setup in the form `http`, for the daemon at the port 4317, with an invented key.
fn http() -> Entries {
    Entries {
        form: Form::Http {
            url: hook_url(4317),
            key: "an-invented-key-of-forty-three-characters-0".to_owned(),
        },
        ..entries()
    }
}

/// In the form `http` each point but the start and the points that a rule can close gets a hook of
/// the type `http` with the key in its header and no `async`, with a timeout of one second but at
/// the points that hand the spool ahead, and none at the end of a session; the start, the points
/// that a rule can close and the status line stay commands.
#[test]
fn the_form_http_posts_where_no_rule_can_close_and_the_start_and_the_status_line_stay_commands() {
    let planned = plan(None, &http()).expect("setup plans on no file");
    let after: Value = serde_json::from_slice(&planned.after).expect("JSON");
    let command: Value =
        serde_json::from_slice(&plan(None, &entries()).expect("setup plans").after).expect("JSON");
    for point in HookPoint::READ {
        let handlers = &after[HOOKS][point.name()][0]["hooks"];
        assert_eq!(
            handlers.as_array().map(Vec::len),
            Some(1),
            "{}",
            point.name()
        );
        let handler = &handlers[0];
        if *point == HookPoint::SessionStart {
            assert_eq!(handler["type"], "command", "the start stays a command");
            assert_eq!(handler["command"], BINARY);
            continue;
        }
        if point.closable() {
            assert_eq!(
                handler,
                &command[HOOKS][point.name()][0]["hooks"][0],
                "{}: a point that a rule can close stays the command: look at handler in crates/hive-claude/src/setup/mod.rs",
                point.name()
            );
            continue;
        }
        let mut expected = serde_json::json!({
            "type": "http",
            "url": "http://127.0.0.1:4317/hooks/claude-code",
            "headers": {"Authorization": "Bearer an-invented-key-of-forty-three-characters-0"},
        });
        match point {
            HookPoint::SessionEnd => {}
            HookPoint::StopFailure | HookPoint::Interrupt => {
                expected["timeout"] = Value::from(TIMEOUT);
            }
            _ => expected["timeout"] = Value::from(HTTP_TIMEOUT),
        }
        assert_eq!(
            handler,
            &expected,
            "{}: look at handler in crates/hive-claude/src/setup/mod.rs",
            point.name()
        );
        assert!(is_hive_handler(handler), "{}", point.name());
    }
    assert_eq!(after[STATUS_LINE]["type"], "command");
    assert_eq!(
        undo(&planned.after, &planned.record).expect("undo"),
        None,
        "undo of a file that setup made removes it"
    );
    let before = SETTINGS_OF_THE_PERSON.as_bytes();
    let planned = plan(Some(before), &http()).expect("setup plans");
    assert_eq!(
        undo(&planned.after, &planned.record)
            .expect("undo")
            .as_deref(),
        Some(before),
        "undo gives the bytes before"
    );
    let found = undo_unrecorded(&planned.after)
        .expect("undo without a record")
        .after
        .expect("undo without a record finds Hive's groups");
    assert!(
        !text(&found).contains("\"http\""),
        "undo without a record finds the hooks of the form http: {}",
        text(&found)
    );
}

/// A point that a rule can close is a command that runs the binary of Hive in every form, with and
/// without a home, so that no hook of the type `http` stands where a rule can close: such a hook
/// fails open with the daemon down. Such a command is `async` where the harness does not wait,
/// as in the form `command`.
#[test]
fn every_point_that_a_rule_can_close_is_a_command_of_hive_in_every_form() {
    let closable: Vec<HookPoint> = HookPoint::READ
        .iter()
        .copied()
        .filter(|point| point.closable())
        .collect();
    assert!(!closable.is_empty());
    for (form, entries) in [
        ("command", entries()),
        ("http", http()),
        ("command with a home", homed()),
        (
            "http with a home",
            Entries {
                form: http().form,
                ..homed()
            },
        ),
    ] {
        let after: Value =
            serde_json::from_slice(&plan(None, &entries).expect("setup plans").after)
                .expect("JSON");
        for point in &closable {
            let handler = &after[HOOKS][point.name()][0]["hooks"][0];
            assert_eq!(
                handler["type"],
                "command",
                "{form}, {}: a point that a rule can close is never of the type http: look at handler in crates/hive-claude/src/setup/mod.rs",
                point.name()
            );
            assert_eq!(handler["command"], BINARY, "{form}, {}", point.name());
            let mut args = serde_json::json!(["hook", "claude-code"]);
            if let Some(home) = &entries.home {
                args = serde_json::json!(["hook", "claude-code", HOME_WORD, home]);
            }
            assert_eq!(handler["args"], args, "{form}, {}", point.name());
            assert_eq!(
                handler.get("async"),
                (!point.waits()).then_some(&Value::Bool(true)),
                "{form}, {}",
                point.name()
            );
            assert!(is_hive_handler(handler), "{form}, {}", point.name());
        }
    }
}

/// A settings file of the person's, for the form `http`.
const SETTINGS_OF_THE_PERSON: &str =
    "{\n  \"model\": \"sonnet\",\n  \"hooks\": {\n    \"Stop\": []\n  }\n}\n";

/// The home of Hive of the tests where setup ran under one other than the default.
const HOME: &str = "/srv/hive homes/one";

/// The entries of setup under the home of the tests.
fn homed() -> Entries {
    let key = ProfileKey::try_from(KEY.to_owned()).unwrap();
    Entries {
        status_line: status_line_command(BINARY, &key, Some(HOME), System::Linux, Shell::Posix),
        home: Some(HOME.to_owned()),
        ..entries()
    }
}

fn planned(before: &str) -> Planned {
    plan(Some(before.as_bytes()), &entries())
        .unwrap_or_else(|why| panic!("setup plans on {before:?}: {why}"))
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("UTF-8")
}

/// The group that setup writes at a point, laid out by hand as the harness lays out its settings,
/// at the indentation `base` and the step `step`.
fn group_text(point: HookPoint, base: &str, step: &str, newline: &str) -> String {
    let at = |depth: usize| format!("{base}{}", step.repeat(depth));
    let mut members = vec![
        format!("{}\"type\": \"command\"", at(3)),
        format!("{}\"command\": \"{BINARY}\"", at(3)),
        [
            format!("{}\"args\": [", at(3)),
            format!("{}\"hook\",", at(4)),
            format!("{}\"claude-code\"", at(4)),
            format!("{}]", at(3)),
        ]
        .join(newline),
    ];
    if !point.waits() {
        members.push(format!("{}\"async\": true", at(3)));
    }
    if point != HookPoint::SessionEnd {
        members.push(format!("{}\"timeout\": 5", at(3)));
    }
    [
        "{".to_owned(),
        format!("{}\"hooks\": [", at(1)),
        format!("{}{{", at(2)),
        members.join(&format!(",{newline}")),
        format!("{}}}", at(2)),
        format!("{}]", at(1)),
        format!("{base}}}"),
    ]
    .join(newline)
}

#[test]
fn undo_of_a_file_as_setup_left_it_gives_the_bytes_before() {
    let before = b"{\r\n  \"theme\": \"dark\"\r\n}\r\n";
    let planned = plan(Some(before), &entries()).unwrap();
    assert_ne!(planned.after, before);
    let undone = undo(&planned.after, &planned.record).unwrap();
    assert_eq!(undone.as_deref(), Some(&before[..]));
    let fresh = plan(None, &entries()).unwrap();
    assert_eq!(
        undo(&fresh.after, &fresh.record).unwrap(),
        None,
        "where there was no file, undo of the file as setup left it says that there is none"
    );
}

#[test]
fn a_file_without_hooks_or_a_status_line_gets_both_at_its_end_in_its_own_layout() {
    let before = "{\r\n\t\"theme\": \"dark\"\r\n}";
    let after = planned(before).after;
    let mut want = String::from("{\r\n\t\"theme\": \"dark\",\r\n\t\"hooks\": {");
    for (index, point) in HookPoint::READ.iter().enumerate() {
        if index > 0 {
            want.push(',');
        }
        want.push_str(&format!(
            "\r\n\t\t\"{}\": [\r\n\t\t\t{}\r\n\t\t]",
            point.name(),
            group_text(*point, "\t\t\t", "\t", "\r\n")
        ));
    }
    want.push_str(&format!(
        "\r\n\t}},\r\n\t\"statusLine\": {{\r\n\t\t\"type\": \"command\",\r\n\t\t\"command\": \"{BINARY} statusline --profile {KEY}\"\r\n\t}}\r\n}}"
    ));
    assert_eq!(text(&after), want);
}

/// What the harness does with `async` at each point is held by the recording of release 2.1.347,
/// of the hooks as setup writes them: a run without a terminal cancels such a hook at the end of
/// its last turn, and the harness waits for the points that setup writes without it. That an
/// interrupt waits whatever setup writes is not shown there, since setup writes no `async` at
/// that point. The test holds what setup writes.
#[test]
fn each_point_read_gets_one_group_of_hive_that_is_async_but_where_the_harness_waits() {
    let after = plan(None, &entries()).unwrap().after;
    let value: Value = serde_json::from_slice(&after).unwrap();
    let hooks = value["hooks"].as_object().unwrap();
    let points: BTreeSet<&str> = hooks.keys().map(String::as_str).collect();
    let read: BTreeSet<&str> = HookPoint::READ.iter().map(|point| point.name()).collect();
    assert_eq!(
        points, read,
        "setup registers the points read, and no other"
    );
    for point in HookPoint::READ {
        let groups = hooks[point.name()].as_array().unwrap();
        assert_eq!(groups.len(), 1, "{}", point.name());
        let handlers = groups[0]["hooks"].as_array().unwrap();
        assert_eq!(handlers.len(), 1);
        let handler = &handlers[0];
        assert_eq!(handler["type"], "command");
        assert_eq!(handler["command"], BINARY);
        assert_eq!(handler["args"], serde_json::json!(["hook", "claude-code"]));
        assert_eq!(
            handler.get("timeout"),
            (*point != HookPoint::SessionEnd).then_some(&Value::from(TIMEOUT)),
            "{}: a timeout of Hive's but at the end of a session",
            point.name()
        );
        assert_eq!(
            handler.get("async"),
            (!point.waits()).then_some(&Value::Bool(true)),
            "{}: async where the harness does not wait, and none where it waits",
            point.name()
        );
        assert!(is_hive_handler(handler));
        assert!(
            groups[0].get("matcher").is_none(),
            "a group of Hive's matches every tool"
        );
    }
    assert_eq!(
        value["statusLine"],
        serde_json::json!({"type": "command", "command": format!("{BINARY} statusline --profile {KEY}")})
    );
}

/// Setup writes `async` at every point but the four that the harness waits for: the end of a
/// session and the two ends of a turn, the last points of a run without a terminal, which ends an
/// `async` hook that still runs at its teardown, and an interrupt, whose `async` the harness
/// ignores. The set rests on the recording of release 2.1.347, of the hooks as setup writes them.
#[test]
fn the_points_that_wait_are_the_end_of_a_session_the_ends_of_a_turn_and_an_interrupt() {
    let waits: BTreeSet<&str> = HookPoint::READ
        .iter()
        .filter(|point| point.waits())
        .map(|point| point.name())
        .collect();
    let d17: BTreeSet<&str> = ["SessionEnd", "Stop", "StopFailure", "Interrupt"]
        .into_iter()
        .filter(|name| HookPoint::named(name).is_some())
        .collect();
    assert_eq!(waits, d17);
}

#[test]
fn hives_entries_go_at_the_end_of_the_lists_and_objects_that_are_there() {
    let before = concat!(
        "{\n",
        "    \"hooks\": {\n",
        "        \"Stop\": [\n",
        "            {\n",
        "                \"hooks\": [{\"type\": \"command\", \"command\": \"echo done\"}]\n",
        "            }\n",
        "        ],\n",
        "        \"Notification\": []\n",
        "    }\n",
        "}\n"
    );
    let planned = planned(before);
    let after = text(&planned.after);
    let stop = HookPoint::named("Stop").unwrap();
    assert!(
        after.starts_with(&format!(
            "{{\n    \"hooks\": {{\n        \"Stop\": [\n            {{\n                \"hooks\": [{{\"type\": \"command\", \"command\": \"echo done\"}}]\n            }},\n            {}\n        ],\n        \"Notification\": [],\n        \"",
            group_text(stop, "            ", "    ", "\n")
        )),
        "{after}"
    );
    assert!(
        planned
            .record
            .made
            .points
            .iter()
            .all(|point| point != "Stop")
    );
    assert!(!planned.record.made.hooks);
    let value: Value = serde_json::from_slice(&planned.after).unwrap();
    assert_eq!(
        value["hooks"]["Notification"],
        serde_json::json!([]),
        "a point that is not read is left"
    );
    assert_eq!(value["hooks"]["Stop"].as_array().unwrap().len(), 2);
}

#[test]
fn a_list_on_one_line_gets_hives_group_on_that_line() {
    let before = "{\n  \"hooks\": {\"Stop\": [{\"hooks\": []}]}\n}\n";
    let after = planned(before).after;
    let stop = HookPoint::named("Stop").unwrap();
    let compact = serde_json::to_string(&group(stop, &entries()).value()).unwrap();
    let rendered = spaced_out(&group(stop, &entries()).render(
        &Style {
            indent: String::new(),
            newline: "\n",
            lines: false,
        },
        "",
    ));
    assert!(
        text(&after).starts_with(&format!(
            "{{\n  \"hooks\": {{\"Stop\": [{{\"hooks\": []}}, {rendered}], \""
        )),
        "{}",
        text(&after)
    );
    let value: Value = serde_json::from_slice(&after).unwrap();
    assert_eq!(
        value["hooks"]["Stop"][1],
        serde_json::from_str::<Value>(&compact).unwrap()
    );
    let one_line = "{\"hooks\":{}}";
    let after = planned(one_line).after;
    assert!(
        !after.contains(&b'\n'),
        "a file of one line stays on one line"
    );
    assert!(
        text(&after).starts_with("{\"hooks\":{\"SessionStart\":[{\"hooks\":[{\"type\":\"command\"")
    );
}

#[test]
fn the_persons_status_line_keeps_its_members_and_its_command_is_kept_in_the_record() {
    let before = "{\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"jq -r '\\\"[\\\\(.model.display_name)]\\\"'\",\n    \"padding\": 2,\n    \"refreshInterval\": 5\n  }\n}\n";
    let planned = planned(before);
    let after = text(&planned.after);
    assert!(after.contains(&format!(
        "\"command\": \"{BINARY} statusline --profile {KEY}\",\n    \"padding\": 2,\n    \"refreshInterval\": 5\n  }}"
    )));
    assert_eq!(
        planned.record.chained.as_deref(),
        Some(&b"\"jq -r '\\\"[\\\\(.model.display_name)]\\\"'\""[..])
    );
    assert_eq!(
        chained_command(&planned.record).as_deref(),
        Some("jq -r '\"[\\(.model.display_name)]\"'")
    );
    let undone = undo(&planned.after, &planned.record).unwrap();
    assert_eq!(undone.as_deref(), Some(before.as_bytes()));
}

#[test]
fn a_file_that_holds_a_hook_or_the_status_line_of_hive_is_set_already() {
    let set = planned("{}").after;
    assert_eq!(plan(Some(&set), &entries()), Err(SetupError::AlreadySet));
    for before in [
        "{\"hooks\": {\"Notification\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"hive\", \"args\": [\"hook\", \"claude-code\"]}]}]}}",
        "{\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"/usr/bin/hive hook claude-code\"}]}]}}",
        "{\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"http\", \"url\": \"http://127.0.0.1:7/hooks/claude-code\"}]}]}}",
        "{\"statusLine\": {\"type\": \"command\", \"command\": \"hive statusline --profile 0123456789abcdef\"}}",
    ] {
        assert_eq!(
            plan(Some(before.as_bytes()), &entries()),
            Err(SetupError::AlreadySet),
            "{before}"
        );
    }
    for before in [
        "{\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"hive\", \"args\": [\"hook\"]}]}]}}",
        "{\"statusLine\": {\"type\": \"command\", \"command\": \"hive statusline --profile me\"}}",
    ] {
        assert!(
            plan(Some(before.as_bytes()), &entries()).is_ok(),
            "{before}"
        );
    }
}

#[test]
fn a_file_that_the_harness_would_not_read_as_setup_needs_is_left() {
    let cases: [(&str, SetupError); 10] = [
        ("{\"a\": 1,}", SetupError::NotJson { at: 8 }),
        ("// mine\n{}", SetupError::NotJson { at: 0 }),
        ("[]", SetupError::NotAnObject),
        ("\"text\"", SetupError::NotAnObject),
        (
            "{\"hooks\": []}",
            SetupError::Shape {
                key: "hooks".into(),
            },
        ),
        (
            "{\"hooks\": {\"Stop\": {}}}",
            SetupError::Shape {
                key: "hooks.Stop".into(),
            },
        ),
        (
            "{\"statusLine\": \"echo\"}",
            SetupError::Shape {
                key: "statusLine".into(),
            },
        ),
        (
            "{\"statusLine\": {\"type\": \"command\"}}",
            SetupError::Shape {
                key: "statusLine".into(),
            },
        ),
        (
            "{\"hooks\": {}, \"hooks\": {}}",
            SetupError::Twice {
                key: "hooks".into(),
            },
        ),
        (
            "{\"hooks\": {\"Stop\": [], \"Stop\": []}}",
            SetupError::Twice {
                key: "hooks.Stop".into(),
            },
        ),
    ];
    for (before, why) in cases {
        assert_eq!(
            plan(Some(before.as_bytes()), &entries()),
            Err(why),
            "{before}"
        );
    }
}

#[test]
fn a_file_of_white_space_alone_is_read_as_an_empty_object_and_comes_back() {
    let planned = plan(Some(b" \n"), &entries()).unwrap();
    assert_eq!(planned.after, plan(None, &entries()).unwrap().after);
    assert_eq!(planned.record.before.as_deref(), Some(&b" \n"[..]));
    assert_eq!(
        undo(&planned.after, &planned.record).unwrap().as_deref(),
        Some(&b" \n"[..])
    );
}

#[test]
fn undo_after_a_change_elsewhere_takes_out_what_setup_added_and_keeps_the_change() {
    let before = "{\n  \"theme\": \"dark\",\n  \"hooks\": {\n    \"Stop\": []\n  }\n}\n";
    let planned = planned(before);
    let now = text(&planned.after).replace("\"dark\"", "\"light\"");
    let undone = undo(now.as_bytes(), &planned.record).unwrap().unwrap();
    assert_eq!(text(&undone), before.replace("\"dark\"", "\"light\""));
}

#[test]
fn undo_after_the_harness_wrote_the_file_again_gives_the_settings_before_in_its_layout() {
    let before = "{\"theme\":\"dark\",\"statusLine\":{\"type\":\"command\",\"command\":\"mine\",\"padding\":1},\"hooks\":{\"Stop\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"echo\"}]}]}}";
    let planned = planned(before);
    let rewritten =
        serde_json::to_vec_pretty(&serde_json::from_slice::<Value>(&planned.after).unwrap())
            .unwrap();
    let undone = undo(&rewritten, &planned.record).unwrap().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&undone).unwrap(),
        serde_json::from_str::<Value>(before).unwrap()
    );
}

#[test]
fn undo_where_none_of_hives_entries_stands_changes_nothing() {
    let planned = planned("{\"theme\": \"dark\"}");
    assert_eq!(
        undo(b"{\"theme\": \"dark\"}", &planned.record),
        Err(SetupError::NotFound)
    );
    assert_eq!(
        undo(b"not json", &planned.record),
        Err(SetupError::NotJson { at: 0 })
    );
}

#[test]
fn undo_after_the_person_took_out_some_of_hives_groups_takes_out_the_rest() {
    let planned = planned("{}");
    let mut value: Value = serde_json::from_slice(&planned.after).unwrap();
    value["hooks"].as_object_mut().unwrap().remove("Stop");
    let now = serde_json::to_vec_pretty(&value).unwrap();
    assert_eq!(
        undo(&now, &planned.record).unwrap().as_deref(),
        Some(&b"{}"[..])
    );
}

#[test]
fn a_status_line_of_the_person_set_after_setup_is_left_and_the_hooks_go() {
    let planned = planned("{\n  \"a\": 1\n}\n");
    let mut value: Value = serde_json::from_slice(&planned.after).unwrap();
    value["statusLine"]["command"] = Value::String("my own".into());
    let now = serde_json::to_vec_pretty(&value).unwrap();
    let undone = undo(&now, &planned.record).unwrap().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&undone).unwrap(),
        serde_json::json!({"a": 1, "statusLine": {"type": "command", "command": "my own"}})
    );
}

#[test]
fn the_status_line_command_is_bare_where_the_path_is_plain_and_quoted_for_its_shell_otherwise() {
    let key = ProfileKey::try_from(KEY.to_owned()).unwrap();
    let tail = format!(" statusline --profile {KEY}");
    let cases = [
        (
            "/opt/hive/hive",
            System::Linux,
            Shell::Posix,
            format!("/opt/hive/hive{tail}"),
        ),
        (
            "/home/a b/it's/hive",
            System::Linux,
            Shell::Posix,
            format!("'/home/a b/it'\\''s/hive'{tail}"),
        ),
        (
            "/Users/dev/bin/h\u{e9}ve",
            System::MacOs,
            Shell::Posix,
            format!("'/Users/dev/bin/h\u{e9}ve'{tail}"),
        ),
        (
            "C:\\Users\\dev\\bin\\hive.exe",
            System::Windows,
            Shell::PowerShell,
            format!("C:/Users/dev/bin/hive.exe{tail}"),
        ),
        (
            "C:\\Program Files\\Hive\\hive.exe",
            System::Windows,
            Shell::Posix,
            format!("'C:/Program Files/Hive/hive.exe'{tail}"),
        ),
        (
            "C:\\Users\\O'Dea\\hive.exe",
            System::Windows,
            Shell::PowerShell,
            format!("& 'C:/Users/O''Dea/hive.exe'{tail}"),
        ),
        ("-x", System::Linux, Shell::Posix, format!("'-x'{tail}")),
    ];
    for (binary, system, shell, want) in cases {
        let command = status_line_command(binary, &key, None, system, shell);
        assert_eq!(command, want, "{binary}");
        assert!(is_hive_status_line(&command));
    }
    assert!(!is_hive_status_line("hive statusline --profile 0123"));
    assert!(!is_hive_status_line("my own status line"));
}

/// Where setup ran under a home other than the default, each hook names it after `--home`, in the
/// form with no shell, and the status line names it after the key, quoted for its shell as the
/// binary is. Hive's handlers and status line are known with the home and without it, and a file
/// that holds either is set up already.
#[test]
fn the_hooks_and_the_status_line_name_the_home_of_setup_where_it_is_not_the_default() {
    let value: Value = serde_json::from_slice(&plan(None, &homed()).unwrap().after).unwrap();
    for point in HookPoint::READ {
        let handler = &value["hooks"][point.name()][0]["hooks"][0];
        assert_eq!(
            handler["args"],
            serde_json::json!(["hook", "claude-code", "--home", HOME]),
            "{}",
            point.name()
        );
        assert!(is_hive_handler(handler));
    }
    let line = value["statusLine"]["command"].as_str().unwrap();
    assert_eq!(
        line,
        format!("{BINARY} statusline --profile {KEY} --home '{HOME}'")
    );
    assert!(is_hive_status_line(line));
    let key = ProfileKey::try_from(KEY.to_owned()).unwrap();
    for (home, system, shell, want) in [
        (
            "/srv/hive",
            System::Linux,
            Shell::Posix,
            " --home /srv/hive",
        ),
        (
            "C:\\Users\\O'Dea\\h\u{e9}ve",
            System::Windows,
            Shell::PowerShell,
            " --home 'C:/Users/O''Dea/h\u{e9}ve'",
        ),
        (
            "C:\\Users\\O'Dea\\h\u{e9}ve",
            System::Windows,
            Shell::Posix,
            " --home 'C:/Users/O'\\''Dea/h\u{e9}ve'",
        ),
    ] {
        let command = status_line_command(BINARY, &key, Some(home), system, shell);
        assert_eq!(
            command,
            format!("{BINARY} statusline --profile {KEY}{want}")
        );
        assert!(is_hive_status_line(&command), "{command}");
    }
    assert!(!is_hive_status_line(&format!(
        "{BINARY} statusline --profile {KEY} --other x"
    )));
    for words in [
        serde_json::json!(["hook", "claude-code", "--home"]),
        serde_json::json!(["hook", "claude-code", "--other", HOME]),
        serde_json::json!(["hook", "claude-code", "--home", HOME, "more"]),
        serde_json::json!(["hook", "claude-code", "--home", 7]),
        serde_json::json!(["hook", "claude-code", LAUNCHED_WORD]),
        serde_json::json!(["hook", "claude-code", LAUNCHED_WORD, "--home", HOME]),
        serde_json::json!(["hook", "claude-code", "--home", HOME, LAUNCHED_WORD]),
    ] {
        let handler = serde_json::json!({"type": "command", "command": BINARY, "args": words});
        assert!(!is_hive_handler(&handler), "{words}");
    }
    let shell_form = serde_json::json!({"type": "command", "command": format!("{BINARY} hook claude-code --home /srv/hive")});
    assert!(is_hive_handler(&shell_form));
    for before in [
        "{\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"hive\", \"args\": [\"hook\", \"claude-code\", \"--home\", \"/srv/other\"]}]}]}}",
        "{\"statusLine\": {\"type\": \"command\", \"command\": \"hive statusline --profile 0123456789abcdef --home /srv/other\"}}",
    ] {
        assert_eq!(
            plan(Some(before.as_bytes()), &entries()),
            Err(SetupError::AlreadySet),
            "{before}"
        );
    }
    // Undo with the record takes out the entries that name the home as it takes out the others.
    let before = "{\n  \"statusLine\": {\"type\": \"command\", \"command\": \"mine\"}\n}\n";
    let planned = plan(Some(before.as_bytes()), &homed()).unwrap();
    let mut now: Value = serde_json::from_slice(&planned.after).unwrap();
    now["theme"] = Value::from("dark");
    let now = serde_json::to_vec_pretty(&now).unwrap();
    let undone = undo(&now, &planned.record).unwrap().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&undone).unwrap(),
        serde_json::json!({"statusLine": {"type": "command", "command": "mine"}, "theme": "dark"})
    );
}

/// Undo without a record takes out each group that holds Hive's handlers alone, with or without a
/// home, and every byte of the person's stays: their groups, and the lists and the objects around
/// Hive's, which it cannot tell setup made. It leaves Hive's status line and names it. A group of
/// Hive's handler beside another changes nothing, and a file without Hive's entries is not found.
#[test]
fn undo_without_a_record_takes_out_hives_hooks_and_names_its_status_line() {
    let before = "{\n  \"model\": \"sonnet\",\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [{\"type\": \"command\", \"command\": \"notify-send done\"}]\n      }\n    ]\n  },\n  \"statusLine\": {\"type\": \"command\", \"command\": \"mine\", \"padding\": 1}\n}\n";
    for set in [entries(), homed()] {
        let planned = plan(Some(before.as_bytes()), &set).unwrap();
        let undone = undo_unrecorded(&planned.after).unwrap();
        assert_eq!(
            undone.status_line.as_deref(),
            Some(set.status_line.as_str())
        );
        let after = undone.after.unwrap();
        let mut want: Value = serde_json::from_str(before).unwrap();
        for point in HookPoint::READ {
            if point.name() != "Stop" {
                want["hooks"][point.name()] = serde_json::json!([]);
            }
        }
        want["statusLine"]["command"] = Value::from(set.status_line.clone());
        assert_eq!(serde_json::from_slice::<Value>(&after).unwrap(), want);
        assert!(
            text(&after).starts_with("{\n  \"model\": \"sonnet\",\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [{\"type\": \"command\", \"command\": \"notify-send done\"}]\n      }\n    ],"),
            "{}",
            text(&after)
        );
        assert_eq!(
            undo_unrecorded(&after),
            Ok(Unrecorded {
                after: None,
                status_line: Some(set.status_line.clone())
            }),
            "undo again finds the status line alone"
        );
    }
    // The status line of the person, put back by hand, and the hooks of Hive's gone: nothing.
    assert_eq!(
        undo_unrecorded(before.as_bytes()),
        Err(SetupError::NotFound)
    );
    let fresh = plan(None, &entries()).unwrap().after;
    let mut value: Value = serde_json::from_slice(&fresh).unwrap();
    value["statusLine"]["command"] = Value::from("mine");
    let undone = undo_unrecorded(&serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    assert_eq!(
        undone.status_line, None,
        "a status line of the person stays"
    );
    assert!(undone.after.is_some());
    // A group of Hive's handler beside a handler of the person's, or with a matcher, was changed.
    for group in [
        serde_json::json!({"hooks": [{"type": "command", "command": BINARY, "args": ["hook", "claude-code"]}, {"type": "command", "command": "mine"}]}),
        serde_json::json!({"matcher": "Bash", "hooks": [{"type": "command", "command": BINARY, "args": ["hook", "claude-code"]}]}),
    ] {
        let now = serde_json::to_vec(&serde_json::json!({"hooks": {"Stop": [group]}})).unwrap();
        assert_eq!(
            undo_unrecorded(&now),
            Err(SetupError::Changed {
                key: "hooks.Stop".to_owned()
            })
        );
    }
    assert_eq!(undo_unrecorded(b"[]"), Err(SetupError::NotAnObject));
}

#[test]
fn the_key_of_a_profile_is_that_of_the_core_for_this_harness() {
    let node: NodeId = "019af463-8f9b-7002-8203-040506070809".parse().unwrap();
    let folder = Folder::new("/home/dev/.claude").unwrap();
    assert_eq!(profile_key(node, &folder).as_str(), "44729f2ac1c0c193");
    let other = Folder::new("/home/dev/.claude-work").unwrap();
    assert_ne!(profile_key(node, &other), profile_key(node, &folder));
}

#[test]
fn the_diff_names_each_changed_line_with_three_lines_around_it() {
    let before: String = (1..=20).map(|line| format!("{line}\n")).collect();
    let after = before
        .replace("\n2\n", "\ntwo\n")
        .replace("\n15\n", "\nfifteen\n");
    assert_eq!(
        diff("p/settings.json", before.as_bytes(), after.as_bytes()),
        concat!(
            "--- p/settings.json\n+++ p/settings.json\n",
            "@@ -1,5 +1,5 @@\n 1\n-2\n+two\n 3\n 4\n 5\n",
            "@@ -12,7 +12,7 @@\n 12\n 13\n 14\n-15\n+fifteen\n 16\n 17\n 18\n",
        )
    );
    assert_eq!(
        diff("s", b"a\n", b"a\nb"),
        "--- s\n+++ s\n@@ -1 +1,2 @@\n a\n+b\n\\ No newline at end of file\n"
    );
    assert_eq!(
        diff("s", b"", b"{}\n"),
        "--- s\n+++ s\n@@ -0,0 +1 @@\n+{}\n"
    );
    assert_eq!(diff("s", b"x\r\n", b"x\r\n"), "--- s\n+++ s\n");
}

/// What Hive's hooks of the form `http` name is read from the file whatever its layout: the
/// address and the header of each, none in the form `command`, and nothing of a file that does not
/// read. Neither form puts one at a point that a rule can close.
#[test]
fn the_address_and_the_key_that_the_hooks_of_the_form_http_name_are_read_whatever_the_layout() {
    let planned = plan(None, &http()).expect("setup plans on no file");
    let named = http_named(&planned.after).expect("the file reads");
    assert_eq!(
        named,
        BTreeSet::from([(
            hook_url(4317),
            "Bearer an-invented-key-of-forty-three-characters-0".to_owned()
        )])
    );
    let value: Value = serde_json::from_slice(&planned.after).expect("the file reads");
    let laid_out = serde_json::to_vec(&value).expect("the file writes");
    assert_ne!(laid_out, planned.after);
    assert_eq!(http_named(&laid_out), Some(named));
    let command = plan(None, &entries()).expect("setup plans on no file");
    assert_eq!(http_named(&command.after), Some(BTreeSet::new()));
    assert_eq!(http_named(b"{ not json"), None);
    assert_eq!(http_closable(&planned.after), Some(BTreeSet::new()));
    assert_eq!(http_closable(&command.after), Some(BTreeSet::new()));
    assert_eq!(http_closable(b"{ not json"), None);
}
