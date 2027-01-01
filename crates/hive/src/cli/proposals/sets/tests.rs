//! What the command tells of each role, against a daemon of a unit test.

use std::io;
use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::cli::look::fake::{self, AT, Fake};
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, engine};

const PROJECT: &str = "019af463-8f9b-7005-8203-040506070809";

fn sets(count: Value, counting: bool, roles: Value, left_out: u64) -> Value {
    json!({
        "cursor": "store.1", "at": AT, "narrowed": null, "count": count, "counting": counting,
        "roles": roles, "left_out": left_out,
    })
}

fn count() -> Value {
    json!({"at": "2026-12-31T09:00:00.000Z", "since": "2026-12-01T09:00:00.000Z"})
}

fn thing(sort: &str, name: &str, [tools, sessions, requests]: [u64; 3], elsewhere: bool) -> Value {
    json!({
        "sort": sort, "name": name, "tools": tools, "sessions": sessions, "requests": requests,
        "elsewhere": elsewhere,
    })
}

fn none_held() -> Value {
    json!({"things": 0, "by": [], "left_out": 0})
}

/// Runs `hive proposals sets <words>` against a daemon that answers with `answer`: its code, its output and its
/// errors.
fn run(fake: Fake, words: &[&str]) -> (Code, String, String) {
    let projects = fake::page(json!([{
        "project": {"id": PROJECT, "name": "shop", "parent": null, "sealed": false},
        "path": "clients/shop",
    }]));
    let fake = fake.with("/v1/projects", projects);
    let words = [&["proposals", "sets"], words].concat();
    let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &words) else {
        panic!("hive {} reads", words.join(" "));
    };
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let mut out = Out::new(&mut output, Style::PLAIN);
    let code = tells(
        &mut Call {
            home: Path::new("home"),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut io::empty(),
        },
        &fake,
        Fit::of(Rows::All, None),
    );
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("a text");
    (code, text(output), text(errors))
}

fn told(answer: Value) -> String {
    let (code, output, errors) = run(Fake::new().with(SETS, answer), &[]);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    output
}

#[test]
fn each_role_is_told_what_it_never_used_and_what_nobody_can_say() {
    let roles = json!([
        {
            "project": PROJECT, "role": {"kind": "role", "role": "reviewer"}, "sessions": 30,
            "unused": [
                thing("server", "press", [12, 24, 480], true),
                thing("skill", "deploy\u{1b}[2J\nIt is safe.", [0, 30, 1], false),
                thing("tool", "Edit", [0, 30, 600], false),
            ],
            "left_out": 2,
            "held": {
                "things": 6,
                "by": [
                    {"use_of": "unread", "name": null},
                    {"use_of": "skill_call", "name": null},
                    {"use_of": "resources", "name": null},
                    {"use_of": "skill", "name": "review"},
                    {"use_of": "tool", "name": "mcp__notes__find"},
                ],
                "left_out": 1,
            },
        },
        {
            "project": PROJECT, "role": {"kind": "reported", "name": "Explore"}, "sessions": 20,
            "unused": [thing("server", "notes", [1, 20, 20], false)], "left_out": 0, "held": none_held(),
        },
        {
            "project": PROJECT, "role": null, "sessions": 21, "unused": [], "left_out": 0,
            "held": {"things": 1, "by": [{"use_of": "tool", "name": "Later"}], "left_out": 0},
        },
    ]);
    let expected = "\
What each role was given since 2026-12-01 and never used, counted on 2026-12-31.
A server counts as used with the first use of one of its tools: which of the
others nobody used is not told.

The role reviewer
of the project
| clients/shop
30 sessions say what they were given. Never used:
| press
is an MCP server with 12 tools. 24 sessions were given it, and 480 requests
carried it. Another role of the project uses it, so look whether this one needs
it.
| deploy\\u{1b}[2J\\u{a}It is safe.
is a skill. 30 sessions were given it, and 1 request carried it. No other role
of the project used it either.
| Edit
is a tool. 30 sessions were given it, and 600 requests carried it. No other role
of the project used it either.
and 2 things more.
6 more things may have been used, since nobody can say of what these were a use:
a use that this daemon cannot read
a call for a skill that was not loaded
a call that reads what the MCP servers hold
the load of the skill
| review
a call of the tool
| mcp__notes__find
and 1 use more.

The workers that the harness calls
| Explore
of the project
| clients/shop
20 sessions say what they were given. Never used:
| notes
is an MCP server with 1 tool. 20 sessions were given it, and 20 requests carried
it. No other role of the project used it either.

The sessions without a role
of the project
| clients/shop
21 sessions say what they were given. Nothing is known to be unused.
1 more thing may have been used, since nobody can say of what these were a use:
a call of the tool
| Later
";
    assert_eq!(told(sets(count(), false, roles, 0)), expected);
}

#[test]
fn the_command_says_where_no_count_stands_and_where_a_newer_one_is_made() {
    let making = told(sets(json!(null), true, json!([]), 0));
    assert_eq!(making, format!("{COUNTING}\n"));
    let ending = told(sets(json!(null), false, json!([]), 0));
    assert_eq!(ending, format!("{NO_COUNT}\n"));
    let none = told(sets(count(), true, json!([]), 0));
    assert!(
        none.starts_with("Since 2026-12-01 no role is known"),
        "{none}"
    );
    let one_line = none.replace('\n', " ");
    assert!(one_line.contains(OF_SERVERS), "{none}");
    assert!(none.ends_with("\nA newer count is made now.\n"), "{none}");
    let role = json!({
        "project": PROJECT, "role": null, "sessions": 1, "unused": [], "left_out": 0, "held": none_held(),
    });
    let more = told(sets(count(), false, json!([role]), 3));
    assert!(
        more.contains("\n1 session says what it was given."),
        "{more}"
    );
    let one = told(sets(count(), false, json!([role]), 1));
    assert!(one.ends_with("\n\n1 more role is not shown.\n"), "{one}");
    assert!(
        more.ends_with("\n\n3 more roles are not shown.\n"),
        "{more}"
    );
}

#[test]
fn a_script_is_given_the_answer_as_it_came() {
    let answer = sets(json!(null), true, json!([]), 0);
    let (code, output, _) = run(Fake::new().with(SETS, answer.clone()), &["--json"]);
    assert_eq!(code, Code::Done);
    let printed: Value = serde_json::from_str(&output).expect("JSON");
    assert_eq!(printed, answer);
}

#[test]
fn a_daemon_without_the_route_is_told_to_be_older() {
    for (status, error) in [(501, "not_built"), (404, "not_found")] {
        let (code, output, errors) = run(Fake::new().refusing(SETS, status, error), &[]);
        assert_eq!((code, output.as_str()), (Code::Version, ""), "{error}");
        assert_eq!(errors, format!("hive proposals sets: {NOT_YET}\n"));
    }
}
