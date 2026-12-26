use std::fmt;
use std::path::Path;

use super::*;
use crate::file::{FilePath, Memory, Root};
use crate::kind::Kinds;
use crate::problem::Severity;
use crate::registry::{Origin, Snapshot, load};

// The evidence of the kind of definition `rules` for the coverage ledger: `a_rules_file_reads`
// loads a file of rules from a home, and the tests after it refuse a wrong one at its line.
// Ledger: definition: rules

/// The snapshot of a file of rules in a home.
fn loaded(text: &str) -> Snapshot {
    let memory = Memory::new();
    memory.write(&Path::new("home").join("rules.toml"), text.as_bytes());
    load(
        &Kinds::new().with(RulesKind),
        &[Root::Home(Path::new("home").to_owned())],
        &memory,
    )
}

/// The definition of the home's file of rules.
fn definition(snapshot: &Snapshot) -> RulesDefinition {
    let origin = Origin::Root(Root::Home(Path::new("home").to_owned()));
    let path = FilePath::new("rules.toml").unwrap_or_else(|| panic!("a path"));
    match snapshot.find::<RulesKind>(&origin, &path) {
        Some(loaded) => loaded.definition.clone(),
        None => panic!("the file of rules did not load: {:?}", snapshot.problems()),
    }
}

/// The line, the column and the code of each problem.
fn said(snapshot: &Snapshot) -> Vec<(u32, u32, Code)> {
    snapshot
        .problems()
        .iter()
        .map(|problem| (problem.line, problem.column, problem.code))
        .collect()
}

/// The checked name of a text.
fn named<T: std::str::FromStr>(text: &str) -> T
where
    T::Err: fmt::Debug,
{
    text.parse()
        .unwrap_or_else(|error| panic!("{text} is a name: {error:?}"))
}

/// The point of a stored name.
fn point(text: &str) -> Point {
    Point::try_from(text.to_owned()).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

#[test]
fn a_rules_file_reads() {
    let snapshot = loaded(
        r#"[cache_guard]
large = 150000

[[rule]]
name = "no-force-push"
at = ["tool.before_call"]
when = { harness = "claude-code", tool = ["Bash"], class = ["execute"], input = ["push --force"] }
do = "deny"
reason = "not from a session"
unreachable = "closed"

[[rule]]
name = "review-when-done"
at = ["agent.says_done", "run.after_end"]
when = { typed = "nobody" }
do = "template"
template = "review"
runs = "agent"
limit = "30m"
reports = true

[[rule]]
name = "say-the-branch"
at = ["prompt.before_send"]
do = "add_context"
text = "the branch is main"
"#,
    );
    assert_eq!(snapshot.problems(), &[]);
    let definition = definition(&snapshot);
    assert_eq!(
        definition.cache_guard,
        Some(CacheGuardEntry { large: 150_000 })
    );
    assert_eq!(
        definition.rules,
        [
            RuleDefinition {
                name: named("no-force-push"),
                at: vec![point("tool.before_call")],
                when: WhenEntry {
                    harness: Some(named("claude-code")),
                    typed: None,
                    tool: vec!["Bash".to_owned()],
                    class: vec![ToolClass::Execute],
                    input: vec!["push --force".to_owned()],
                },
                act: Act::Deny {
                    reason: "not from a session".to_owned(),
                },
                unreachable: Unreachable::Closed,
                reports: false,
            },
            RuleDefinition {
                name: named("review-when-done"),
                at: vec![point("agent.says_done"), point("run.after_end")],
                when: WhenEntry {
                    typed: Some(Typed::Nobody),
                    ..WhenEntry::default()
                },
                act: Act::Template {
                    template: named("review"),
                    runs: Runs::Agent,
                    limit: Duration::from_millis(30 * 60_000)
                        .unwrap_or_else(|error| panic!("{error:?}")),
                },
                unreachable: Unreachable::Open,
                reports: true,
            },
            RuleDefinition {
                name: named("say-the-branch"),
                at: vec![point("prompt.before_send")],
                when: WhenEntry::default(),
                act: Act::AddContext {
                    text: "the branch is main".to_owned(),
                },
                unreachable: Unreachable::Open,
                reports: false,
            },
        ]
    );
    // No file is no definition and no problem: the list then holds no rule of the file.
    let none = load(
        &Kinds::new().with(RulesKind),
        &[Root::Home(Path::new("home").to_owned())],
        &Memory::new(),
    );
    assert_eq!(none.problems(), &[]);
    assert!(none.all::<RulesKind>().is_empty());
}

#[test]
fn an_unknown_point_is_refused_at_its_line() {
    let snapshot = loaded(
        r#"[[rule]]
name = "no-force-push"
at = ["tool.before_call",
      "tool.before_cal"]
do = "deny"
reason = "not from a session"
"#,
    );
    assert_eq!(said(&snapshot), [(4, 7, Code::WrongValue)]);
    let message = &snapshot.problems()[0].message;
    assert!(
        message.contains("tool.before_call") && !message.contains("tool.before_cal,"),
        "the message lists the points and does not repeat the name: {message}"
    );
    // A rule on no point stands nowhere.
    let nowhere = loaded("[[rule]]\nname = \"nowhere\"\nat = []\ndo = \"allow\"\n");
    assert_eq!(said(&nowhere), [(3, 1, Code::WrongValue)]);
}

#[test]
fn an_agent_on_a_hot_point_is_refused_at_its_line() {
    let rule = |at: &str, runs: &str| {
        format!(
            "[[rule]]\nname = \"review\"\nat = [\"agent.says_done\",\n      \"{at}\"]\ndo = \"template\"\ntemplate = \"review\"\nruns = \"{runs}\"\nlimit = \"90s\"\n"
        )
    };
    // An agent stands on a point of minutes alone.
    for hot in ["tool.before_call", "session.waits"] {
        assert_eq!(
            said(&loaded(&rule(hot, "agent"))),
            [(4, 7, Code::WrongValue)],
            "an agent on {hot}"
        );
    }
    assert_eq!(said(&loaded(&rule("run.before_start", "agent"))), []);
    // A script stands on no point of milliseconds.
    assert_eq!(
        said(&loaded(&rule("permission.before_ask", "script"))),
        [(4, 7, Code::WrongValue)]
    );
    assert_eq!(said(&loaded(&rule("session.waits", "script"))), []);
    // Code stands on every point.
    assert_eq!(
        said(&loaded(
            "[[rule]]\nname = \"quiet\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n"
        )),
        []
    );
}

/// The refusal of a template on a point that may not run it names its rule, among the others of the
/// file, and stands at the point.
#[test]
fn an_agent_or_a_script_on_a_hot_point_is_refused_by_the_name_of_its_rule() {
    for (runs, what) in [("agent", "an agent"), ("script", "a script")] {
        let text = format!(
            "[[rule]]\nname = \"quiet\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n\n[[rule]]\nname = \"look-at-each-call\"\nat = [\"tool.before_call\"]\ndo = \"template\"\ntemplate = \"look\"\nruns = \"{runs}\"\nlimit = \"90s\"\n"
        );
        let snapshot = loaded(&text);
        let [problem] = snapshot.problems() else {
            panic!("{runs}: one problem, not {:?}", snapshot.problems());
        };
        assert!(
            problem
                .message
                .starts_with(&format!("the rule `look-at-each-call` runs {what} here: ")),
            "{runs}: {problem}"
        );
        assert!(
            problem.to_string().contains("rules.toml:8:7: "),
            "{runs}: at the point of the second rule: {problem}"
        );
    }
}

#[test]
fn an_action_without_what_it_needs_is_refused_at_its_line() {
    // A refusal needs its reason, said at the rule.
    assert_eq!(
        said(&loaded(
            "[[rule]]\nname = \"no\"\nat = [\"tool.before_call\"]\ndo = \"deny\"\n"
        )),
        [(1, 1, Code::MissingKey)]
    );
    // A template needs what it runs and its limit.
    assert_eq!(
        said(&loaded(
            "\n[[rule]]\nname = \"review\"\nat = [\"agent.says_done\"]\ndo = \"template\"\ntemplate = \"review\"\n"
        )),
        [(2, 1, Code::MissingKey), (2, 1, Code::MissingKey)]
    );
    // A key that the action does not take is said at the key.
    assert_eq!(
        said(&loaded(
            "[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\nreason = \"fine\"\n"
        )),
        [(5, 1, Code::WrongValue)]
    );
    // A limit that is no time is said at the limit.
    for limit in ["0m", "90", "1.5h", "2d", "m", "-1s", "99999999999999999h"] {
        let text = format!(
            "[[rule]]\nname = \"review\"\nat = [\"agent.says_done\"]\ndo = \"template\"\ntemplate = \"review\"\nruns = \"script\"\nlimit = \"{limit}\"\n"
        );
        assert_eq!(said(&loaded(&text)), [(7, 1, Code::WrongValue)], "{limit}");
    }
    assert_eq!(
        limit_of("90s").map(Duration::as_millis),
        Some(90_000),
        "seconds"
    );
    assert_eq!(limit_of("2h").map(Duration::as_millis), Some(7_200_000));
}

#[test]
fn a_name_given_twice_is_refused_at_the_second() {
    let snapshot = loaded(
        "[[rule]]\nname = \"same\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n\n[[rule]]\nname = \"same\"\nat = [\"tool.after_call\"]\ndo = \"allow\"\n",
    );
    assert_eq!(said(&snapshot), [(7, 1, Code::DuplicateName)]);
}

#[test]
fn a_rule_that_only_reports_and_fails_closed_is_refused() {
    assert_eq!(
        said(&loaded(
            "[[rule]]\nname = \"count\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\nreports = true\nunreachable = \"closed\"\n"
        )),
        [(6, 1, Code::WrongValue)]
    );
}

#[test]
fn an_empty_pattern_or_text_is_refused_at_its_line() {
    let snapshot = loaded(
        "[[rule]]\nname = \"empty\"\nat = [\"tool.before_call\"]\nwhen = { tool = [\"Bash\", \"\"], input = [\"\"] }\ndo = \"allow\"\n",
    );
    assert_eq!(
        said(&snapshot),
        [(4, 26, Code::WrongValue), (4, 40, Code::WrongValue)]
    );
}

#[test]
fn a_rule_does_not_take_the_name_of_the_guard_where_the_guard_stands() {
    let rule = "[[rule]]\nname = \"cache-guard\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n";
    let snapshot = loaded(&format!("[cache_guard]\nlarge = 150000\n\n{rule}"));
    assert_eq!(said(&snapshot), [(5, 1, Code::DuplicateName)]);
    assert!(snapshot.all::<RulesKind>().is_empty());
    // Without the guard the name is free.
    assert_eq!(said(&loaded(rule)), []);
}

/// The daemon switches on the rules of the answers and of the launches and that of an unread part, and no
/// line of the file does, so the file says at once that the name is taken, and not first where that rule stands.
#[test]
fn a_rule_does_not_take_the_name_of_a_rule_that_the_daemon_switches_on() {
    let of_the_sanitizer = OF_THE_SANITIZER.iter().copied();
    let of_the_daemon = [
        "answers-are-the-persons",
        "launches-are-the-persons",
        "unread-part",
    ];
    for name in of_the_daemon.into_iter().chain(of_the_sanitizer) {
        let rule =
            format!("[[rule]]\nname = \"{name}\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n");
        let with_the_guard = format!("{rule}\n[cache_guard]\nlarge = 150000\n");
        for text in [rule, with_the_guard] {
            let snapshot = loaded(&text);
            assert_eq!(said(&snapshot), [(2, 1, Code::DuplicateName)], "{name}");
            assert!(snapshot.all::<RulesKind>().is_empty());
        }
    }
}

#[test]
fn the_level_of_the_router_reads_and_takes_the_names_of_its_rules() {
    let rules = ["router", "router-note"].map(|name| {
        format!("[[rule]]\nname = \"{name}\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n")
    });
    for (text, level) in [
        ("shadow", Level::Shadow),
        ("advise", Level::Advise),
        ("enforce", Level::Enforce),
    ] {
        let snapshot = loaded(&format!("[router]\nlevel = \"{text}\"\n"));
        assert_eq!(snapshot.problems(), &[]);
        assert_eq!(definition(&snapshot).router, Some(RouterEntry { level }));
        // Where the table stands the names are taken, at every level.
        for rule in &rules {
            let taken = loaded(&format!("[router]\nlevel = \"{text}\"\n\n{rule}"));
            assert_eq!(
                said(&taken),
                [(5, 1, Code::DuplicateName)],
                "{text}: {rule}"
            );
        }
    }
    // Without the table the router only records, and the names are free.
    for rule in &rules {
        let free = loaded(rule);
        assert_eq!(said(&free), []);
        assert_eq!(definition(&free).router, None);
    }
}

#[test]
fn a_key_that_the_file_does_not_know_or_a_value_of_the_wrong_type_loads_no_rule() {
    for (text, why) in [
        (
            "[router]\nlevel = \"force\"\n\n[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n",
            "a level that the router does not have",
        ),
        (
            "router = [\"enforce\"]\n\n[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n",
            "a list where the table of the router belongs",
        ),
        (
            "cache_guard = [5]\n\n[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n",
            "a list where the table of the guard belongs",
        ),
        (
            "[router]\n\n[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n",
            "a table of the router without its level",
        ),
        (
            "[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\nwhy = \"fine\"\n",
            "an unknown key of a rule",
        ),
        (
            "[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\nwhen = { tools = [\"Bash\"] }\ndo = \"allow\"\n",
            "an unknown key of a condition",
        ),
        (
            "[guard]\nlarge = 1\n\n[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n",
            "an unknown table",
        ),
        (
            "[[rule]]\nname = \"yes\"\nat = \"tool.before_call\"\ndo = \"allow\"\n",
            "a text where a list belongs",
        ),
        (
            "[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\nreports = \"yes\"\n",
            "a text where a truth belongs",
        ),
        (
            "[cache_guard]\nlarge = \"many\"\n\n[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n",
            "a text where a number belongs",
        ),
    ] {
        let snapshot = loaded(text);
        assert!(!snapshot.problems().is_empty(), "{why} is said");
        assert!(
            snapshot.all::<RulesKind>().is_empty(),
            "{why} loads no rule"
        );
    }
}

#[test]
fn a_rules_file_with_crlf_reads() {
    let text = "[[rule]]\r\nname = \"say-the-branch\"\r\nat = [\"prompt.before_send\"]\r\ndo = \"add_context\"\r\ntext = \"\"\"\r\nthe branch is main\r\nand the tests pass\"\"\"\r\n";
    let snapshot = loaded(text);
    assert_eq!(snapshot.problems(), &[]);
    let rules = definition(&snapshot).rules;
    assert_eq!(rules.len(), 1);
    // The text reads the same on every system: a CRLF in it is read as LF.
    assert_eq!(
        rules[0].act,
        Act::AddContext {
            text: "the branch is main\nand the tests pass".to_owned(),
        }
    );
    // A problem in a file of CRLF is said at its line.
    let hot = text.replace("prompt.before_send", "prompt.before_sent");
    assert_eq!(said(&loaded(&hot)), [(3, 7, Code::WrongValue)]);
}

#[test]
fn a_project_file_of_rules_is_not_read() {
    let rule = "[[rule]]\nname = \"say-the-branch\"\nat = [\"prompt.before_send\"]\ndo = \"add_context\"\ntext = \"the branch is main\"\n";
    let memory = Memory::new();
    memory.write(
        &Path::new("repo").join(".hive").join("rules.toml"),
        rule.as_bytes(),
    );
    memory.write(
        &Path::new("home")
            .join("projects")
            .join("acme")
            .join("rules.toml"),
        rule.as_bytes(),
    );
    let snapshot = load(
        &Kinds::new().with(RulesKind),
        &[
            Root::Repository(Path::new("repo").to_owned()),
            Root::Kept {
                home: Path::new("home").to_owned(),
                path: FilePath::new("acme").unwrap_or_else(|| panic!("a path")),
            },
        ],
        &memory,
    );
    assert!(
        snapshot.all::<RulesKind>().is_empty(),
        "a project sets no rule"
    );
    let said: Vec<(u32, u32, Code, Severity)> = snapshot
        .problems()
        .iter()
        .map(|problem| (problem.line, problem.column, problem.code, problem.severity))
        .collect();
    assert_eq!(
        said,
        [(1, 1, Code::UnknownFile, Severity::Warning); 2],
        "each file is said as a file of no kind, and nothing else: {:?}",
        snapshot.problems()
    );
}
