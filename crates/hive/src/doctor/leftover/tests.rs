//! The check on invented settings: each tool told by the person's list, who acts, the way out, and
//! what is not called a leftover.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hive_core::clock::Clock;
use hive_core::handle::{Handle, SecretRef};
use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES};
use hive_core::place::System;
use hive_core::time::Timestamp;
use hive_rules::sanitizer::{Finder, Hit};
use hive_store::sqlite::local::Roots;
use serde_json::{Value, json};

use super::lines::{Lines, Step};
use super::list::{FILE, List, Unread};
use super::runs::{is_the_mark, names, only_script};
use super::tools::Tool;
use super::{leftover, leftover_where};
use crate::doctor::machine::{Installed, Machine, Ran, SystemProxy};
use crate::doctor::report::{Check, Id, State};
use crate::doctor::testing::Fake;

/// The name under which the tests ask for the check. The table of the doctor gives it its own.
const ID: Id = Id::Hooks;

/// A list that names one program for each tool, and a plugin.
const LIST: &str = r#"
[status_line]
programs = ["example/status.py"]
plugins = ["example-status@example-market"]
[handoff_guard]
programs = ["example-guard.mjs"]
[idle_handoff]
programs = ["example-idle.mjs"]
[account_switch]
programs = ["example-switch"]
[session_restore]
programs = ["example-restore.ps1"]
[relay]
programs = ["example-relay.sh"]
[coordinator]
programs = ["example-hub.mjs"]
"#;

/// The value of a secret of the tests.
const SECRET: &str = "canary-51d2e84b067f3a9c";

/// Finds [`SECRET`].
struct Planted;

impl Finder for Planted {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        text.windows(SECRET.len())
            .enumerate()
            .filter(|(_, bytes)| *bytes == SECRET.as_bytes())
            .map(|(start, _)| Hit {
                start,
                end: start + SECRET.len(),
                secret: SecretRef::Handle {
                    handle: Handle::try_from("vault:example/key".to_owned()).expect("a handle"),
                },
            })
            .collect()
    }

    fn longest(&self) -> usize {
        SECRET.len()
    }
}

/// The sanitizer of the tests, open.
fn open() -> Option<Arc<dyn Finder>> {
    Some(Arc::new(Planted))
}

/// A folder of one test, removed as it drops.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("hive-leftover-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        for part in ["home", "profile", "here/.claude"] {
            fs::create_dir_all(folder.join(part)).expect("a folder of the test");
        }
        Self(folder)
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.0.join(file), text).expect("a file of the test");
    }

    /// The check over the settings of the profile, with the list of the test.
    fn check(&self, stays: fn(Tool) -> Option<&'static str>) -> Check {
        self.check_with(stays, &open)
    }

    fn check_with(
        &self,
        stays: fn(Tool) -> Option<&'static str>,
        values: &dyn Fn() -> Option<Arc<dyn Finder>>,
    ) -> Check {
        let mut machine = Fake::in_folder(&self.0);
        machine.here = self.0.join("here");
        machine.managed = vec![self.0.join("managed.json")];
        let mut given = machine.given(&self.0.join("home"));
        given.profiles = vec![self.0.join("profile")];
        leftover_where(ID, &given, stays, values)
    }

    /// The check over a profile with these handlers beside Hive's, where every tool may go.
    fn with(&self, hooks: &[(&str, Value)]) -> Check {
        self.write("home/old-tools.toml", LIST);
        self.write("profile/settings.json", &beside_hives(hooks).to_string());
        self.check(all_go)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every tool may go.
fn all_go(_: Tool) -> Option<&'static str> {
    None
}

fn command(line: &str) -> Value {
    json!({ "type": "command", "command": line })
}

/// Hive's own handler, as setup writes it.
fn hives() -> Value {
    json!({ "type": "command", "command": "/invented/bin/hive", "args": hive_claude::setup::HOOK_ARGS })
}

/// Settings with these handlers at each point, beside Hive's at the start of a session.
fn beside_hives(hooks: &[(&str, Value)]) -> Value {
    let mut points = serde_json::Map::new();
    points.insert("SessionStart".to_owned(), json!([{ "hooks": [hives()] }]));
    for (point, handler) in hooks {
        let groups = points
            .entry((*point).to_owned())
            .or_insert_with(|| json!([]));
        groups
            .as_array_mut()
            .expect("the groups")
            .push(json!({ "matcher": "", "hooks": [handler] }));
    }
    json!({ "hooks": points })
}

/// A seeded leftover of each tool, each a plain call of its script.
fn seeded() -> [(Tool, &'static str, Value); 7] {
    [
        (
            Tool::StatusLine,
            "UserPromptSubmit",
            command(r#"python3 "/opt/my tools/example/status.py" --prompt"#),
        ),
        (
            Tool::HandoffGuard,
            "SessionEnd",
            command("node /opt/invented/example-guard.mjs"),
        ),
        (
            Tool::IdleHandoff,
            "Stop",
            json!({ "type": "command", "command": "node", "args": ["C:\\my tools\\example-idle.mjs", "--tick"] }),
        ),
        (
            Tool::AccountSwitch,
            "Notification",
            command("bash /invented/bin/example-switch --note"),
        ),
        (
            Tool::SessionRestore,
            "SessionStart",
            command(r"pwsh 'C:\my tools\example-restore.ps1'"),
        ),
        (Tool::Relay, "PreToolUse", command("sh example-relay.sh")),
        (
            Tool::Coordinator,
            "PostToolUse",
            command("node /invented//example-hub.mjs --level --quiet"),
        ),
    ]
}

#[test]
fn each_seeded_leftover_hook_is_reported_with_its_file_and_its_way_out() {
    for (tool, point, handler) in seeded() {
        let place = Place::new(tool.key());
        place.write("home/old-tools.toml", LIST);
        place.write(
            "profile/settings.json",
            &beside_hives(&[(point, handler)]).to_string(),
        );
        let file = place.0.join("profile").join("settings.json");
        let check = place.check(all_go);
        assert_eq!(check.state, State::Warn, "{check:?}");
        let begins = format!("{} holds {} (", file.display(), tool.words());
        assert!(check.says.starts_with(&begins), "{}", check.says);
        assert!(
            check.says.contains(&format!(") at {point}: ")),
            "{}",
            check.says
        );
        assert!(
            check.says.contains("in a session that you start yourself it acts and Hive only records, and in one that Hive launched both act"),
            "{}",
            check.says
        );
        let advice = check.advice.expect("a way out");
        assert!(
            advice.contains(&format!(
                "take out of hooks.{point} of {} the entry at line 1, whose command is `",
                file.display()
            )),
            "{advice}"
        );
        assert!(advice.contains(tool.shown()), "{advice}");
        for other in Tool::ALL.into_iter().filter(|other| *other != tool) {
            assert!(
                !check.says.contains(&format!("holds {}", other.words())),
                "{}",
                check.says
            );
        }
    }
}

#[test]
fn a_tool_whose_work_this_build_does_not_do_is_named_and_stays() {
    let place = Place::new("stays");
    place.write("home/old-tools.toml", LIST);
    let hooks: Vec<(&str, Value)> = seeded()
        .into_iter()
        .map(|(_, point, handler)| (point, handler))
        .collect();
    place.write("profile/settings.json", &beside_hives(&hooks).to_string());
    let check = place.check(Tool::stays);
    for tool in Tool::ALL {
        assert!(
            check.says.contains(&format!("holds {} (", tool.words())),
            "{}",
            check.says
        );
        if let Some(until) = tool.stays() {
            assert!(
                check.says.contains(&format!("It stays {until}")),
                "{}",
                check.says
            );
        }
        let advised = check
            .advice
            .as_ref()
            .is_some_and(|advice| advice.contains(&format!("keep {} until", tool.words())));
        assert_eq!(
            advised,
            tool.stays().is_none(),
            "{tool:?}: {:?}",
            check.advice
        );
    }
}

#[test]
fn a_hook_that_the_list_does_not_name_is_counted_and_not_called_a_leftover() {
    let place = Place::new("others");
    place.write("home/old-tools.toml", LIST);
    place.write(
        "profile/settings.json",
        &beside_hives(&[
            ("Stop", command("node /invented/handoff-guard.mjs")),
            ("Stop", command("node /invented/my-example-guard.mjs")),
            (
                "SessionEnd",
                json!({ "type": "http", "url": "http://127.0.0.1:9/x" }),
            ),
        ])
        .to_string(),
    );
    let check = place.check(all_go);
    assert_eq!(check.state, State::Pass, "{check:?}");
    assert!(
        check.says.contains("3 hooks of other programs"),
        "{}",
        check.says
    );
    assert!(!check.says.contains(" holds "), "{}", check.says);
}

/// Every way to write a line but one is the person's to judge: the tool is seen and shown with the
/// command, and no advice names the entry.
#[test]
fn a_tool_in_any_other_line_is_shown_and_left_to_the_person() {
    for (at, line) in [
        "cat /x/example-guard.mjs",
        "node /mine/lint.mjs && node /x/example-guard.mjs",
        "node /x/example-guard.mjs; /invented/bin/hive hook claude-code",
        r#"cmd //c "node C:/mine/lint.mjs && node C:/x/example-guard.mjs""#,
        r#"powershell "a; node C:/x/example-guard.mjs""#,
        "C:/mine/start.cmd && node C:/x/example-guard.mjs",
        "node $HOME/tools/example-guard.mjs",
        "node ~/tools/example-guard.mjs",
        r"node %USERPROFILE%\tools\Example-Guard.mjs",
        "/x/example-guard.exe",
        "npx example-guard",
        "node /x/example-guard.mjs node /mine/lint.mjs",
        "node /x/example-guard.mjs --with=mine.mjs",
        "node --import=./mine.mjs /x/example-guard.mjs",
        "/mine/node /x/example-guard.mjs",
        "node /x/example-guard.mjs &> /dev/null",
        "node /x/example-guard.mjs\nnode /mine/lint.mjs",
        "node /x/{mine,example}-guard.mjs /x/example-guard.mjs",
        r#"node "/x/example-guard.mjs"-mine"#,
    ]
    .into_iter()
    .enumerate()
    {
        let check = Place::new(&format!("shown-{at}")).with(&[("Stop", command(line))]);
        assert_eq!(
            (check.state, &check.advice),
            (State::Pass, &None),
            "{line}: {check:?}"
        );
        let shown = line.replace('\n', "\\n");
        assert!(
            check.says.contains("names the handoff guard (example-guard.mjs) at Stop: at line 1 as `")
                && (check.says.contains(&format!("`{shown}`")) || line.contains('\n'))
                && check.says.contains("Look at it yourself, since it is no plain call of that program and nothing else"),
            "{line}: {}",
            check.says
        );
    }
}

#[test]
fn without_a_list_nothing_is_told_and_a_list_that_does_not_read_says_where() {
    let place = Place::new("no-list");
    place.write(
        "profile/settings.json",
        &beside_hives(&[("Stop", command("node example-guard.mjs"))]).to_string(),
    );
    let check = place.check(all_go);
    assert_eq!((check.state, check.advice.as_ref()), (State::Skip, None));
    assert!(check.says.contains(FILE), "{}", check.says);
    place.write(
        "home/old-tools.toml",
        "[handoff_guard]\nprogram = [\"a\"]\n",
    );
    let check = place.check(all_go);
    assert_eq!(check.state, State::Warn);
    assert!(check.says.contains("line 2"), "the line is named");
}

#[test]
fn where_no_hook_of_hives_stands_the_tool_acts_alone_and_is_not_left_over() {
    let place = Place::new("alone");
    place.write("home/old-tools.toml", LIST);
    place.write(
        "profile/settings.json",
        &json!({ "hooks": { "Stop": [{ "hooks": [command("node example-guard.mjs")] }] } })
            .to_string(),
    );
    let check = place.check(all_go);
    assert_eq!(check.state, State::Pass, "{check:?}");
    assert!(check.says.contains("it acts alone"), "{}", check.says);
}

#[test]
fn a_status_line_and_a_plugin_are_told_and_a_plugin_that_is_off_is_not() {
    let place = Place::new("line");
    place.write("home/old-tools.toml", LIST);
    let mut settings = beside_hives(&[]);
    settings["statusLine"] = command("python3 /x/example/status.py");
    settings["enabledPlugins"] =
        json!({ "example-status@example-market": true, "another@example-market": true });
    place.write("profile/settings.json", &settings.to_string());
    let check = place.check(all_go);
    assert_eq!(check.state, State::Warn, "{check:?}");
    assert!(
        check.says.contains("as the status line and as a plugin")
            && check.says.contains("which is this one and not Hive's"),
        "{}",
        check.says
    );
    let advice = check.advice.expect("a way out");
    assert!(
        advice.contains("take out statusLine at line 1 of")
            && advice.contains(
                "whose command is `python3 /x/example/status.py`, and run hive setup claude --config-dir "
            )
            && advice.contains(
                "set example-status@example-market to false under enabledPlugins at line 1 of"
            ),
        "{advice}"
    );
    settings["enabledPlugins"] = json!({ "example-status@example-market": false });
    settings["statusLine"] = Value::Null;
    place.write("profile/settings.json", &settings.to_string());
    assert_eq!(place.check(all_go).state, State::Pass);
}

#[test]
fn the_settings_of_the_project_and_of_the_machine_are_read_too() {
    let place = Place::new("files");
    place.write("home/old-tools.toml", LIST);
    place.write("profile/settings.json", &beside_hives(&[]).to_string());
    let hooks = json!({ "hooks": { "Stop": [{ "hooks": [command("node example-guard.mjs")] }] } });
    place.write("here/.claude/settings.local.json", &hooks.to_string());
    place.write("managed.json", &hooks.to_string());
    let check = place.check(all_go);
    assert_eq!(check.state, State::Warn, "{check:?}");
    let project = Path::new("here")
        .join(".claude")
        .join("settings.local.json");
    let project = place.0.join(project).display().to_string();
    assert!(
        check.says.contains(&format!("{project} holds")),
        "{}",
        check.says
    );
    let advice = check.advice.expect("a way out");
    assert!(
        advice.contains(&format!(
            "take out of hooks.Stop of {project} the entry at line 1, whose command is `node example-guard.mjs`"
        )),
        "{advice}"
    );
    assert!(
        advice.contains("ask the administrator of the machine to change"),
        "{advice}"
    );
    place.write("here/.claude/settings.local.json", "{");
    let check = place.check(all_go);
    assert!(
        check.says.contains(&format!("{project} cannot be read")),
        "the file is named"
    );
}

#[test]
fn a_program_is_seen_by_its_file_name_however_its_path_is_written() {
    let mark = "tools/old-guard.mjs";
    for seen in [
        "tools/old-guard.mjs",
        r"node C:\x\tools\old-guard.mjs",
        r"node C:\\x\\tools\\OLD-Guard.MJS",
        "node ./old-guard.mjs",
        "/c/elsewhere/old-guard",
        "old-guard.exe",
        "x=old-guard",
        r#"node "$HOME"/tools/"old-guard".mjs"#,
        r#"node /x/old-"guard".mjs"#,
        r"node /x/old\-guard.mjs",
        "cmd /c old-gu^ard",
        "true # old-guard",
    ] {
        assert!(names(&[seen], mark), "{seen}");
        assert!(names(&["node", "-x", seen], mark), "{seen}");
    }
    for other in [
        "",
        "node my-old-guard.mjs",
        "node old-guards.mjs",
        "old guard",
        "node old_guard.mjs",
    ] {
        assert!(!names(&[other], mark), "{other}");
    }
    // A name with a sign of another alphabet, whose small letter is longer.
    assert!(names(
        &["node /\u{130}/\u{130}x-old.mjs"],
        "\u{130}X-old.mjs"
    ));
}

#[test]
fn the_plain_form_is_one_interpreter_one_script_and_bare_options() {
    for (line, script) in [
        ("node /x/old.mjs", "/x/old.mjs"),
        ("node old.mjs", "old.mjs"),
        ("python3 '/a folder/old.py'", "/a folder/old.py"),
        (
            r#"pwsh "C:\a folder\old.ps1" -Quiet"#,
            "C:/a folder/old.ps1",
        ),
        ("bash /x//old.sh  --at --no-color ", "/x/old.sh"),
    ] {
        assert_eq!(only_script(line, None).as_deref(), Some(script), "{line}");
    }
    for line in [
        "",
        "node",
        "node ",
        "old.mjs",
        " node old.mjs",
        "Node old.mjs",
        "node -r mine.mjs old.mjs",
        "node old.mjs stop",
        "node old.mjs --at=stop",
        "node old.mjs --at mine",
        "node 'old.mjs",
        "node 'a'old.mjs",
        "node ' old.mjs'",
        "node 'a \"b\" old.mjs'",
        "node \"old.mjs\" \"--at\"",
        "node old.mjs\t--at",
        "node old.mjs\n--at",
    ] {
        assert_eq!(only_script(line, None), None, "{line}");
    }
    for sign in "&|;<>()$%~`*?[]{}!#^,@".chars() {
        for line in [
            format!("node /x{sign}y/old.mjs"),
            format!("node \"/x{sign}y/old.mjs\""),
            format!("node /x/old.mjs -a{sign}b"),
            format!("node /x/old.mjs {sign} b"),
        ] {
            assert_eq!(only_script(&line, None), None, "{line}");
        }
    }
    let args = |args: &[&str]| only_script("node", Some(args));
    assert_eq!(
        args(&["/a folder/old.mjs", "--at"]).as_deref(),
        Some("/a folder/old.mjs")
    );
    assert_eq!(args(&["old.mjs", "a b"]), None);
    assert_eq!(args(&[]), None);
}

#[test]
fn a_mark_is_the_end_of_a_path_and_one_from_a_root_is_that_path() {
    for (path, mark, is) in [
        ("/x/tools/old.mjs", "tools/old.mjs", true),
        ("/x/tools/old.mjs", r"tools\old.mjs", true),
        ("tools/old.mjs", "tools/old.mjs", true),
        ("/x/mytools/old.mjs", "tools/old.mjs", false),
        ("/x/other/old.mjs", "tools/old.mjs", false),
        ("/opt/old.mjs", "/opt/old.mjs", true),
        ("/home/a/opt/old.mjs", "/opt/old.mjs", false),
        ("C:/opt/old.mjs", r"C:\opt\old.mjs", true),
        ("/x/Old.mjs", "old.mjs", false),
        ("", "old.mjs", false),
    ] {
        assert_eq!(is_the_mark(path, mark), is, "{path} by {mark}");
    }
}

#[test]
fn a_program_of_another_member_of_the_settings_is_shown_without_advice() {
    for member in super::MEMBERS {
        for value in [
            json!("node /x/example-guard.mjs"),
            command("node /x/example-guard.mjs"),
            json!({ "path": "node /x/example-guard.mjs" }),
        ] {
            let place = Place::new(member);
            place.write("home/old-tools.toml", LIST);
            let mut settings = beside_hives(&[]);
            settings[member] = value;
            place.write("profile/settings.json", &settings.to_string());
            let check = place.check(all_go);
            assert_eq!(
                (check.state, &check.advice),
                (State::Pass, &None),
                "{check:?}"
            );
            assert!(
                check.says.contains(&format!(
                    "names the handoff guard (example-guard.mjs) at {member}: at line 1 as `node /x/example-guard.mjs`"
                )),
                "{}",
                check.says
            );
        }
    }
}

#[test]
fn a_list_refuses_a_name_that_tells_no_tool() {
    let refused = |text: &str| match List::of(text) {
        Err(Unread(why)) => why,
        Ok(_) => panic!("{text} reads"),
    };
    for name in [
        "",
        " a",
        "tools/",
        "node",
        "/usr/bin/python3.12",
        "pwsh.exe",
        "hive",
        "npx",
    ] {
        let why = refused(&format!("[relay]\nprograms = [{name:?}]\n"));
        assert!(why.contains("[relay] names the program"), "{name:?}");
    }
    // A path of Windows in double quotes, where `\t` is a tab, `\r` a return and `\b` a backspace.
    for name in [r"C:\tools\relay.mjs", r"C:\bin\restore.ps1"] {
        let why = refused(&format!("[relay]\nprograms = [\"{name}\"]\n"));
        assert!(
            why.contains("write the path with / or in single quotes"),
            "{name:?}"
        );
        assert!(List::of(&format!("[relay]\nprograms = ['{name}']\n")).is_ok());
    }
    assert!(refused("[relay]\n").contains("no program and no plugin"));
    for name in ["", "example-status", "@example-market", "example-status@"] {
        let why = refused(&format!("[relay]\nplugins = [{name:?}]\n"));
        assert!(why.contains("[relay] names the plugin"), "{name:?}");
    }
    assert!(refused("\n[another]\nprograms = [\"a\"]\n").contains("line 2"));
    let list = List::of(LIST).expect("the list of the tests reads");
    assert_eq!(list.tools().collect::<Vec<_>>(), Tool::ALL);
    assert_eq!(List::of("").expect("an empty list").tools().count(), 0);
}

#[test]
fn where_no_settings_file_was_read_the_check_is_no_pass() {
    let place = Place::new("no-profile");
    place.write("home/old-tools.toml", LIST);
    let machine = Fake::in_folder(&place.0);
    let given = machine.given(&place.0.join("home"));
    let check = leftover(ID, &given);
    assert_eq!((check.state, check.advice), (State::Skip, None));
    assert!(
        check.says.contains("no tool was looked for"),
        "{}",
        check.says
    );
    // A profile without a file, and one whose file does not read.
    let check = place.check(all_go);
    assert_eq!(check.state, State::Skip, "{check:?}");
    place.write("profile/settings.json", "{ no JSON");
    let check = place.check(all_go);
    assert_eq!(check.state, State::Warn);
    assert!(
        check.says.contains("cannot be read") && !check.says.contains("looked for"),
        "a file that does not read is no pass"
    );
}

#[test]
fn the_check_says_where_it_does_not_look() {
    let check = Place::new("elsewhere").with(&[]);
    assert_eq!(check.state, State::Pass, "{check:?}");
    assert!(
        check.says.contains("at hooks, statusLine, enabledPlugins, apiKeyHelper, awsAuthRefresh, awsCredentialExport, fileSuggestion, gcpAuthRefresh, otelHeadersHelper, policyHelper, processWrapper, subagentStatusLine of 1 settings file and nowhere else: a skill, an entry at logon, an MCP server, a file of instructions and the files of a plugin are not looked at"),
        "{}",
        check.says
    );
}

/// The advice names one entry by its file, its line, its point and its command, where another with a
/// like command stands beside it.
#[test]
fn the_way_out_names_one_entry_by_its_line_and_its_command() {
    let place = Place::new("exact");
    place.write("home/old-tools.toml", LIST);
    let mut settings = beside_hives(&[
        ("Stop", command("node /mine/guard.mjs")),
        ("Stop", command("node /old/example-guard.mjs --at-stop")),
    ]);
    settings["model"] = json!("example-guard.mjs");
    let text = format!(
        "\u{feff}{}",
        serde_json::to_string_pretty(&settings)
            .expect("JSON")
            .replace('\n', "\r\n")
    );
    place.write("profile/settings.json", &text);
    let check = place.check(all_go);
    let entry = text
        .lines()
        .position(|line| line.contains("--at-stop"))
        .expect("the command stands in the text");
    // The handler begins on one of the lines right before its command.
    let begins = (0..entry)
        .rev()
        .find(|line| {
            text.lines()
                .nth(*line)
                .is_some_and(|line| line.trim() == "{")
        })
        .expect("the handler begins");
    let advice = check.advice.expect("a way out");
    let wanted = format!(
        "take out of hooks.Stop of {} the entry at line {}, whose command is `node /old/example-guard.mjs --at-stop`",
        place.0.join("profile").join("settings.json").display(),
        begins + 1
    );
    assert!(advice.contains(&wanted), "{wanted}: {advice}");
    assert_eq!(advice.matches("the entry at line").count(), 1, "{advice}");
    assert!(!advice.contains("/mine/"), "{advice}");
}

#[test]
fn a_name_that_tells_two_programs_gives_no_advice() {
    // The second is a plain call as well, or a line that may run another program of the name.
    for other in [
        "node /mine/still-used/example-guard.mjs",
        "cd /mine && node ./example-guard.mjs",
    ] {
        let check = Place::new("two-paths").with(&[
            ("Stop", command("node /old/example-guard.mjs")),
            ("SessionEnd", command(other)),
        ]);
        assert_eq!(
            (check.state, &check.advice),
            (State::Pass, &None),
            "{check:?}"
        );
        assert!(
            check
                .says
                .contains("one of several programs that the name example-guard.mjs tells"),
            "{}",
            check.says
        );
    }
    // The same program at two points is one, and each entry is named.
    let check = Place::new("two-points").with(&[
        ("Stop", command("node /old/example-guard.mjs --stop")),
        ("SessionEnd", command("node /old/example-guard.mjs --end")),
    ]);
    let advice = check.advice.expect("a way out");
    for word in ["--stop", "--end"] {
        assert!(
            advice.contains(&format!("`node /old/example-guard.mjs {word}`")),
            "{advice}"
        );
    }
}

/// A program that the list names for two tools has one answer: none to take out.
#[test]
fn a_program_of_two_tools_is_not_said_to_be_taken_out() {
    fn all_but_the_coordinator(tool: Tool) -> Option<&'static str> {
        (tool == Tool::Coordinator).then_some("until later")
    }
    let place = Place::new("shared");
    place.write(
        "home/old-tools.toml",
        "[idle_handoff]\nprograms = [\"hub.mjs\"]\n[coordinator]\nprograms = [\"hub.mjs\"]\n",
    );
    place.write(
        "profile/settings.json",
        &beside_hives(&[("Stop", command("node /x/hub.mjs"))]).to_string(),
    );
    let check = place.check(all_but_the_coordinator);
    assert_eq!(
        (check.state, &check.advice),
        (State::Pass, &None),
        "{check:?}"
    );
    assert!(
        check.says.contains("It stays until later")
            && check
                .says
                .contains("has to do with another tool of the list as well"),
        "{}",
        check.says
    );
}

#[test]
fn a_command_is_shown_through_the_sanitizer_and_not_at_all_where_that_is_closed() {
    let place = Place::new("masked");
    let line = format!("node /x/example-guard.mjs --{SECRET}");
    let check = place.with(&[("Stop", command(&line))]);
    let advice = check.advice.expect("a way out");
    for text in [&check.says, &advice] {
        assert!(
            text.contains("`node /x/example-guard.mjs --[vault:example/key]`"),
            "the command is shown"
        );
        assert!(!text.contains(SECRET), "a value is shown");
    }
    let check = place.check_with(all_go, &|| None);
    assert_eq!((check.state, &check.advice), (State::Pass, &None));
    assert!(
        check.says.contains("in a command that is not shown")
            && check.says.contains("so nobody can say which it is")
            && !check.says.contains("/x/"),
        "a closed sanitizer shows nothing of a command"
    );
    // The vault of this home lost its first file, so the check itself finds the sanitizer closed.
    let vault = crate::vault::folder(&place.0.join("home"));
    fs::create_dir_all(&vault).expect("the folder of the vault");
    fs::write(vault.join("handles.json"), "{}").expect("a file of the vault");
    let mut machine = Fake::in_folder(&place.0);
    machine.here = place.0.join("here");
    let mut given = machine.given(&place.0.join("home"));
    given.profiles = vec![place.0.join("profile")];
    let check = leftover(ID, &given);
    assert!(
        check.says.contains("in a command that is not shown") && !check.says.contains("/x/"),
        "a closed sanitizer shows nothing of a command"
    );
}

/// Hive's status line runs the person's own, which its record keeps: a tool there is a leftover too.
#[test]
fn the_persons_own_status_line_within_hives_is_looked_at() {
    let place = Place::new("kept");
    let (home, profile) = (place.0.join("home"), place.0.join("profile"));
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    let node = NodeId::new(at, [4; RANDOM_BYTES]);
    crate::daemon::ids::write_ids(
        &home,
        &hive_store::ingest::Home {
            node,
            person: PersonId::new(at, [5; RANDOM_BYTES]),
            unfiled: ProjectId::new(at, [6; RANDOM_BYTES]),
        },
    )
    .expect("the ids of the home");
    let files = crate::setup::claude::OsFiles;
    let key = crate::setup::claude::profile_key(&files, node, &profile).expect("a key");
    let mut settings = beside_hives(&[]);
    settings["statusLine"] = command(&format!(
        "/invented/bin/hive statusline --profile {}",
        key.as_str()
    ));
    let keep = |own: &str| {
        crate::setup::claude::record::write(
            &files,
            &crate::setup::claude::record_folder(&home, &key),
            &hive_claude::setup::Record {
                before: None,
                after: serde_json::to_vec(&settings).expect("JSON"),
                chained: Some(serde_json::to_vec(own).expect("JSON")),
                made: hive_claude::setup::Made {
                    hooks: true,
                    points: Vec::new(),
                },
            },
        )
        .expect("the record of the profile");
    };
    place.write("home/old-tools.toml", LIST);
    place.write("profile/settings.json", &settings.to_string());
    keep("python3 /x/example/status.py");
    let check = place.check(all_go);
    assert_eq!(check.state, State::Warn, "{check:?}");
    assert!(
        check.says.contains("as the status line that Hive's runs")
            && check.says.contains("so both act"),
        "{}",
        check.says
    );
    let advice = check.advice.expect("a way out");
    assert!(
        advice.contains("run hive setup claude --undo")
            && advice.contains("whose command is then `python3 /x/example/status.py`"),
        "{advice}"
    );
    keep("python3 /mine/line.py");
    let check = place.check(all_go);
    assert_eq!(check.state, State::Pass, "{check:?}");
    assert!(!check.says.contains("status line that"), "{}", check.says);
}

#[test]
fn a_status_line_of_a_project_needs_no_setup_after_it() {
    let place = Place::new("project-line");
    place.write("home/old-tools.toml", LIST);
    place.write("profile/settings.json", &beside_hives(&[]).to_string());
    let line = json!({ "statusLine": command("python3 /x/example/status.py") });
    place.write("here/.claude/settings.json", &line.to_string());
    let advice = place.check(all_go).advice.expect("a way out");
    assert!(
        advice.contains("take out statusLine at line 1 of") && !advice.contains("run hive setup"),
        "{advice}"
    );
}

#[test]
fn a_file_that_turns_the_hooks_off_is_named_wherever_it_stands() {
    let place = Place::new("off");
    let hooks = [("Stop", command("node /x/example-guard.mjs"))];
    assert!(!place.with(&hooks).says.contains("disableAllHooks"));
    place.write(
        "here/.claude/settings.json",
        &json!({ "disableAllHooks": true }).to_string(),
    );
    let says = place.with(&hooks).says;
    let file = Path::new("here").join(".claude").join("settings.json");
    assert!(
        says.contains(&format!(
            "{} sets disableAllHooks, so it may not act",
            place.0.join(file).display()
        )),
        "{says}"
    );
}

#[test]
fn a_plugin_that_is_on_with_its_versions_is_on() {
    let place = Place::new("versions");
    place.write("home/old-tools.toml", LIST);
    for (on, state) in [
        (json!(["1.0.0"]), State::Warn),
        (json!(true), State::Warn),
        (json!(false), State::Pass),
        (Value::Null, State::Pass),
    ] {
        let mut settings = beside_hives(&[]);
        settings["enabledPlugins"] = json!({ "example-status@example-market": on });
        place.write("profile/settings.json", &settings.to_string());
        assert_eq!(place.check(all_go).state, state, "{on}");
    }
}

#[test]
fn the_line_of_a_value_is_that_of_the_text() {
    let text = "{\r\n \"a\": \"}\\\"],\",\r\n \"b\": [1, -2.5e3, {\"c\": null},\r\n  {\"c\":\r\n true}],\r\n \"b\\u0031\": {},\r\n \"a\": []\r\n}";
    assert!(serde_json::from_str::<Value>(text).is_ok());
    let lines = Lines::of(text).expect("the lines of the text");
    let (a, b, c) = (Step::Key("a"), Step::Key("b"), Step::Key("c"));
    for (path, line) in [
        (&[][..], Some(1)),
        (&[a][..], Some(7)),
        (&[b][..], Some(3)),
        (&[b, Step::At(2), c][..], Some(3)),
        (&[b, Step::At(3)][..], Some(4)),
        (&[b, Step::At(3), c][..], Some(5)),
        (&[Step::Key("b1")][..], Some(6)),
        (&[b, Step::At(4)][..], None),
        (&[b, c][..], None),
        (&[c][..], None),
    ] {
        assert_eq!(lines.at(path), line, "{path:?}");
    }
    assert!(Lines::of("{\"a\": [").is_none());
}

#[test]
fn a_list_may_begin_with_a_byte_order_mark_and_holds_no_more_than_its_most() {
    let place = Place::new("list-file");
    let file = place.0.join("home").join(FILE);
    let held = |text: &str| {
        place.write("home/old-tools.toml", text);
        super::list::read(&file)
    };
    let list = held(&format!("\u{feff}{LIST}")).expect("a list with a mark reads");
    assert_eq!(list.expect("a list").tools().count(), Tool::ALL.len());
    let most = usize::try_from(super::list::MOST).expect("a length");
    let long = |more: usize| format!("{LIST}{}", " ".repeat(most - LIST.len() + more));
    assert!(held(&long(0)).is_ok(), "as long as it may be");
    assert!(held(&long(1)).is_err(), "one byte more");
}

/// A profile that the person did not ask Hive for is read as well.
#[test]
fn a_profile_beside_those_of_hive_is_looked_at() {
    let place = Place::new("beside");
    place.write("home/old-tools.toml", LIST);
    let hooks = [("Stop", command("node /x/example-guard.mjs"))];
    place.write("profile/settings.json", &beside_hives(&hooks).to_string());
    let mut machine = Fake::in_folder(&place.0);
    machine.here = place.0.join("here");
    let mut given = machine.given(&place.0.join("home"));
    given.beside = vec![place.0.join("profile")];
    let check = leftover_where(ID, &given, all_go, &open);
    assert_eq!(check.state, State::Warn, "{check:?}");
}

#[test]
fn an_entry_with_a_word_that_is_no_text_gets_no_advice() {
    let handler = |more: Value| json!({ "type": "command", "command": "node", "args": ["/x/example-guard.mjs", more] });
    for (more, state) in [
        (json!("--at"), State::Warn),
        (json!(5), State::Pass),
        (json!(["--at"]), State::Pass),
    ] {
        let check = Place::new("no-text").with(&[("Stop", handler(more))]);
        assert_eq!(check.state, state, "{check:?}");
    }
}

#[test]
fn a_sign_that_moves_the_cursor_is_written_out() {
    let line = "node /x/example-guard.mjs \u{1b}[2J";
    let check = Place::new("cursor").with(&[("Stop", command(line))]);
    assert!(
        check.says.contains(r"example-guard.mjs \u{1b}[2J") && !check.says.contains('\u{1b}'),
        "{check:?}"
    );
}

/// A machine that cannot tell the folder that the doctor runs in.
struct Nowhere(Fake);

impl Machine for Nowhere {
    fn system(&self) -> System {
        self.0.system()
    }
    fn var(&self, name: &str) -> Option<OsString> {
        self.0.var(name)
    }
    fn user(&self) -> Option<PathBuf> {
        self.0.user()
    }
    fn this(&self) -> io::Result<PathBuf> {
        self.0.this()
    }
    fn here(&self) -> io::Result<PathBuf> {
        Err(io::ErrorKind::NotFound.into())
    }
    fn run(
        &self,
        program: &Path,
        words: &[OsString],
        vars: &[(OsString, OsString)],
        input: &[u8],
        most: Duration,
    ) -> io::Result<Ran> {
        self.0.run(program, words, vars, input, most)
    }
    fn clock(&self) -> &dyn Clock {
        self.0.clock()
    }
    fn roots(&self) -> Roots {
        self.0.roots()
    }
    fn long_paths(&self) -> io::Result<Option<u32>> {
        self.0.long_paths()
    }
    fn system_proxy(&self) -> io::Result<Option<SystemProxy>> {
        self.0.system_proxy()
    }
    fn logon(&self, program: &Path, home: &Path) -> io::Result<Installed> {
        self.0.logon(program, home)
    }
    fn lingering(&self) -> io::Result<Option<bool>> {
        self.0.lingering()
    }
    fn managed_settings(&self) -> Vec<PathBuf> {
        self.0.managed_settings()
    }
}

#[test]
fn where_the_folder_of_the_doctor_is_not_known_it_says_so() {
    let place = Place::new("nowhere");
    place.write("home/old-tools.toml", LIST);
    place.write("profile/settings.json", &beside_hives(&[]).to_string());
    let machine = Nowhere(Fake::in_folder(&place.0));
    let mut given = machine.0.given(&place.0.join("home"));
    given.machine = &machine;
    given.profiles = vec![place.0.join("profile")];
    let check = leftover_where(ID, &given, all_go, &open);
    assert_eq!(check.state, State::Pass, "{check:?}");
    assert!(
        check
            .says
            .contains("the settings of a project were not looked at"),
        "{}",
        check.says
    );
}
