use std::fs;
use std::path::{Path, PathBuf};

use hive_registry::file::Memory;

use super::*;

/// A home of its own for a test, new and empty, removed at its end.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let home = std::env::temp_dir()
            .join(format!("hive-cli-rules-test-{}", std::process::id()))
            .join(name);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap_or_else(|error| panic!("the home of the test: {error}"));
        Self(home)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The files of `home` with this file of rules.
fn with_file(home: &Path, text: &str) -> Memory {
    let memory = Memory::new();
    memory.write(&home.join(file::FILE), text.as_bytes());
    memory
}

/// What `hive rules` said: its code, its output and its errors.
fn said(home: &Path, files: &Memory) -> (Code, String, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = run(home, files, &mut output, &mut errors);
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap_or_else(|error| panic!("{error}"));
    (code, text(output), text(errors))
}

/// The guard and two rules of the file, one of which fails closed.
const FILE: &str = r#"[cache_guard]
large = 150000

[[rule]]
name = "no-force-push"
at = ["tool.before_call"]
when = { tool = ["Bash"], input = ["push --force"] }
do = "deny"
reason = "not from a session"
unreachable = "closed"

[[rule]]
name = "review-when-done"
at = ["agent.says_done", "run.after_end"]
do = "template"
template = "review"
runs = "agent"
limit = "30m"
reports = true
"#;

#[test]
fn the_list_is_printed_in_the_order_in_which_it_is_asked() {
    let home = Home::new("order");
    let (code, output, errors) = said(&home.0, &with_file(&home.0, FILE));
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    assert_eq!(
        output,
        "\
The rules, in the order in which they are asked:
   1. cache-guard  from built_in  at prompt.before_send  runs code  fails open  answered on the home
   2. no-force-push  from file  at tool.before_call  runs code  fails closed  answered on the home
   3. review-when-done  from file  at agent.says_done,run.after_end  runs agent  fails open  answered on the home  reports only
   4. unread-part  from built_in  at tool.before_call  runs code  fails open  answered on the home
Where the node cannot be reached, these points refuse:
      tool.before_call by no-force-push
Where the home cannot be reached, these points refuse:
      tool.before_call by no-force-push
No daemon has published a list: where none answers, every point lets everything pass.
"
    );
    // No file: no rule.
    let (code, output, _) = said(&home.0, &Memory::new());
    assert_eq!(code, Code::Done);
    assert!(
        output.starts_with("No rule: every point lets everything pass.\n"),
        "{output}"
    );
}

/// The level of the router stands beside its rule, with the sessions that it is for, and beside no other. At
/// shadow there is no such rule.
#[test]
fn the_level_of_the_router_is_said_beside_its_rule() {
    let home = Home::new("router");
    let closes = "enforce, which closes the calls that start workers and no other";
    for (level, says, said_beside) in [
        ("advise", "advise", Some("fails open")),
        ("enforce", closes, Some("fails closed")),
        ("shadow", "shadow", None),
    ] {
        let text = format!("[router]\nlevel = \"{level}\"\n\n{FILE}");
        let (code, output, errors) = said(&home.0, &with_file(&home.0, &text));
        assert_eq!((code, errors.as_str()), (Code::Done, ""), "{level}");
        let ends = format!(
            "  level {says}, for the sessions that Hive launches and for their workers, and for no other"
        );
        let of: Vec<&str> = output
            .lines()
            .filter(|line| line.ends_with(&ends))
            .collect();
        assert_eq!(of.len(), usize::from(said_beside.is_some()), "{output}");
        assert!(
            of.iter()
                .all(|line| line.contains(said_beside.unwrap_or_default())),
            "{output}"
        );
        assert!(
            of.iter()
                .all(|line| line.contains(" router  from built_in")),
            "{output}"
        );
        assert_eq!(output.contains("router"), said_beside.is_some(), "{output}");
    }
}

#[test]
fn a_file_that_makes_no_list_is_said_with_its_line_the_list_in_force_and_the_code_1() {
    let home = Home::new("refused");
    let none = "hive rules: no daemon has published a list: where none answers, every point lets everything pass.\n";
    // A rule of the file takes the name of the guard: the file is refused at the name.
    let taken = FILE.replace("no-force-push", "cache-guard");
    let (code, output, errors) = said(&home.0, &with_file(&home.0, &taken));
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(
        errors.starts_with("hive rules: no list: the file of rules does not load\n")
            && errors.contains("rules.toml:5:1: error: each rule has a name of its own")
            && errors.ends_with(none),
        "{errors}"
    );
    // A file that puts an agent on a point of milliseconds is said with the line of its problem
    // and the name of its rule.
    let hot = FILE.replace("\"agent.says_done\", ", "\"tool.before_call\", ");
    let (code, output, errors) = said(&home.0, &with_file(&home.0, &hot));
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(
        errors.starts_with("hive rules: no list: the file of rules does not load\n")
            && errors
                .contains("rules.toml:14:7: error: the rule `review-when-done` runs an agent here: an agent stands only on a point of minutes")
            && errors.ends_with(none),
        "{errors}"
    );
    // The list that the daemon holds stays in force, and is said by its version.
    let held = making::make(
        SanitizerRules::of_this_build(),
        &making::Definitions::default(),
        &Handles {
            caches: Arc::new(NoCaches),
            profiles: Arc::new(making::NoProfiles),
            takes_answers: false,
            spawns: Arc::new(NoSpawns),
            records: None,
        },
    )
    .unwrap_or_else(|refused| panic!("{refused}"));
    let held = Table::of(&held, &making::Definitions::default());
    table::publish(&home.0, &held).unwrap_or_else(|error| panic!("{error}"));
    let (code, output, errors) = said(&home.0, &with_file(&home.0, &hot));
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(
        errors.ends_with(&format!(
            "\nhive rules: the daemon holds the list of the version {}, which stays in force.\n",
            held.version
        )),
        "{errors}"
    );
}

/// A file that loads but makes a list that is refused is said with the refusal, and the code 1:
/// here a rule closes `tool.before_call` where a profile of the home's setups still holds one of
/// Hive's hooks of the type `http`.
#[test]
fn a_list_that_is_refused_is_said_with_the_refusal_and_the_code_1() {
    let home = Home::new("http");
    let write = |path: PathBuf, text: &str| {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        }
        fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    };
    let profile = home.0.join("older");
    write(
        profile.join("settings.json"),
        r#"{"hooks":{"PreToolUse":[{"hooks":[{"type":"http","url":"http://127.0.0.1:9/hooks/claude-code"}]}]}}"#,
    );
    let record = home.0.join("setup").join("claude").join("older");
    write(record.join("record.json"), "{}");
    write(
        record.join("http.json"),
        &serde_json::json!({ "profile": profile }).to_string(),
    );
    let (code, output, errors) = said(&home.0, &with_file(&home.0, FILE));
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(
        errors.starts_with("hive rules: no list: the rule no-force-push closes tool.before_call, but the profile ")
            && errors.contains("hive setup claude writes the profile again")
            && errors.ends_with("hive rules: no daemon has published a list: where none answers, every point lets everything pass.\n"),
        "{errors}"
    );
    // Where the rule fails open, the same home makes the list.
    let open = FILE.replace("unreachable = \"closed\"", "unreachable = \"open\"");
    let (code, _, errors) = said(&home.0, &with_file(&home.0, &open));
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
}

#[test]
fn the_points_closed_where_the_node_is_lost_and_where_the_home_is_lost_are_printed_apart() {
    let rule = |name: &str| {
        name.parse::<hive_core::name::RuleName>()
            .unwrap_or_else(|error| panic!("{error:?}"))
    };
    let table = Table {
        version: "0".repeat(64),
        said: "0".repeat(64),
        rules: Vec::new(),
        closed_node: vec![(hive_rules::contract::Point::ToolAboutToRun, rule("on-node"))],
        closed_home: vec![
            (
                hive_rules::contract::Point::PromptSubmitted,
                rule("on-home"),
            ),
            (hive_rules::contract::Point::RunEnded, rule("at-the-end")),
        ],
    };
    let mut output = Vec::new();
    print(&table, None, &InForce::None, &mut output).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        String::from_utf8(output).unwrap_or_else(|error| panic!("{error}")),
        "\
No rule: every point lets everything pass.
Where the node cannot be reached, these points refuse:
      tool.before_call by on-node
Where the home cannot be reached, these points refuse:
      prompt.before_send by on-home
      run.after_end by at-the-end
No daemon has published a list: where none answers, every point lets everything pass.
"
    );
    // A list that closes nothing where the node is lost says so.
    let home_only = Table {
        closed_node: Vec::new(),
        ..table
    };
    let mut output = Vec::new();
    print(&home_only, None, &InForce::None, &mut output).unwrap_or_else(|error| panic!("{error}"));
    let output = String::from_utf8(output).unwrap_or_else(|error| panic!("{error}"));
    assert!(
        output.contains("Where the node cannot be reached, every point lets everything pass.\nWhere the home cannot be reached, these points refuse:\n"),
        "{output}"
    );
}

/// The rules that keep the person's answers and their yes to a launch are switched on by the daemon and by no
/// line of the file: the command prints each where the daemon's own list holds it, and that list is then the one
/// of the files.
#[test]
fn the_rules_of_what_is_the_persons_are_printed_where_the_daemon_holds_them() {
    let home = Home::new("answers");
    let files = with_file(&home.0, FILE);
    let definitions = file::read(&home.0, &files).unwrap_or_else(|unread| panic!("{unread}"));
    let rows = "   1. answers-are-the-persons  from built_in  at tool.before_call  runs code  fails open  answered on the home\n   2. launches-are-the-persons  from built_in  at tool.before_call  runs code  fails open  answered on the home\n";
    for takes_answers in [true, false] {
        let list = making::make(
            SanitizerRules::of_this_build(),
            &definitions,
            &Handles {
                caches: Arc::new(NoCaches),
                profiles: Arc::new(making::NoProfiles),
                takes_answers,
                spawns: Arc::new(NoSpawns),
                records: None,
            },
        )
        .unwrap_or_else(|refused| panic!("{refused}"));
        table::publish(&home.0, &Table::of(&list, &definitions))
            .unwrap_or_else(|error| panic!("{error}"));
        let (code, output, errors) = said(&home.0, &files);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(output.contains(rows), takes_answers, "{output}");
        assert!(
            output.ends_with("\nThe daemon holds this list.\n"),
            "{output}"
        );
    }
}

/// The rules of the sanitizer are printed first where the daemon holds them, and not where it does not.
#[test]
fn the_rules_of_the_sanitizer_are_printed_where_the_daemon_holds_them() {
    let home = Home::new("sanitizer");
    let files = with_file(&home.0, FILE);
    let definitions = file::read(&home.0, &files).unwrap_or_else(|unread| panic!("{unread}"));
    let guards: Arc<dyn Guards> = Arc::new(NoGuards);
    for sanitizer in [
        SanitizerRules::asking(&guards),
        SanitizerRules::of_this_build(),
    ] {
        let holds = !sanitizer.rules().is_empty();
        let handles = Handles {
            caches: Arc::new(NoCaches),
            profiles: Arc::new(making::NoProfiles),
            takes_answers: false,
            spawns: Arc::new(NoSpawns),
            records: None,
        };
        let list = making::make(sanitizer, &definitions, &handles)
            .unwrap_or_else(|refused| panic!("{refused}"));
        table::publish(&home.0, &Table::of(&list, &definitions))
            .unwrap_or_else(|error| panic!("{error}"));
        let (code, output, errors) = said(&home.0, &files);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(
            output.contains("   1. sanitizer-prompt  from sanitizer  at prompt.before_send  runs code  fails open  answered on the node\n"),
            holds,
            "{output}"
        );
        assert!(
            output.ends_with("\nThe daemon holds this list.\n"),
            "{output}"
        );
    }
}

/// A row with that name that a file gave does not say that the daemon takes answers. A build from
/// before the name was taken publishes one, where its file has such a rule.
#[test]
fn a_rule_of_the_file_with_that_name_does_not_switch_it_on() {
    let home = Home::new("answers-file");
    let files = with_file(&home.0, FILE);
    let mut definitions = file::read(&home.0, &files).unwrap_or_else(|unread| panic!("{unread}"));
    definitions.rules[0].name = answers::NAME.parse().expect("a name of a rule");
    let handles = Handles {
        caches: Arc::new(NoCaches),
        profiles: Arc::new(making::NoProfiles),
        takes_answers: false,
        spawns: Arc::new(NoSpawns),
        records: None,
    };
    let list = making::make(SanitizerRules::of_this_build(), &definitions, &handles)
        .unwrap_or_else(|refused| panic!("{refused}"));
    table::publish(&home.0, &Table::of(&list, &definitions))
        .unwrap_or_else(|error| panic!("{error}"));
    let held = table::read(&home.0).expect("the table that was published");
    assert!(
        held.rules
            .iter()
            .any(|row| row.from == Origin::File && row.name.as_str() == answers::NAME)
    );
    let (code, output, _) = said(&home.0, &files);
    assert_eq!(code, Code::Done);
    assert!(!output.contains(answers::NAME), "{output}");
}

#[test]
fn the_list_that_the_daemon_holds_is_said() {
    let home = Home::new("held");
    let files = with_file(&home.0, FILE);
    let last = |output: &str| output.lines().last().unwrap_or_default().to_owned();
    let (_, output, _) = said(&home.0, &files);
    assert_eq!(
        last(&output),
        "No daemon has published a list: where none answers, every point lets everything pass."
    );
    // The daemon holds the list of the file.
    let definitions = file::read(&home.0, &files).unwrap_or_else(|unread| panic!("{unread}"));
    let handles = Handles {
        caches: Arc::new(NoCaches),
        profiles: Arc::new(making::NoProfiles),
        takes_answers: false,
        spawns: Arc::new(NoSpawns),
        records: None,
    };
    let list = making::make(SanitizerRules::of_this_build(), &definitions, &handles)
        .unwrap_or_else(|refused| panic!("{refused}"));
    table::publish(&home.0, &Table::of(&list, &definitions))
        .unwrap_or_else(|error| panic!("{error}"));
    let (_, output, _) = said(&home.0, &files);
    assert_eq!(last(&output), "The daemon holds this list.");
    // A file whose action alone was edited makes another list than the one the daemon holds.
    let edited = with_file(
        &home.0,
        &FILE.replace("not from a session", "not from any session"),
    );
    let (_, output, _) = said(&home.0, &edited);
    assert!(
        last(&output).starts_with("The daemon holds another list"),
        "{output}"
    );
    // The daemon holds the list of another file.
    let other = making::make(
        SanitizerRules::of_this_build(),
        &making::Definitions::default(),
        &handles,
    )
    .unwrap_or_else(|refused| panic!("{refused}"));
    let other = Table::of(&other, &making::Definitions::default());
    table::publish(&home.0, &other).unwrap_or_else(|error| panic!("{error}"));
    let (code, output, _) = said(&home.0, &files);
    assert_eq!(code, Code::Done);
    assert_eq!(
        last(&output),
        format!(
            "The daemon holds another list, of the version {}: it takes this one at its next scan of the file, or refuses it.",
            other.version
        )
    );
    // A table that does not read is none.
    fs::write(table::path(&home.0), b"{}").unwrap_or_else(|error| panic!("{error}"));
    let (_, output, _) = said(&home.0, &files);
    assert!(last(&output).starts_with("No daemon has published a list"));
}
