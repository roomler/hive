use std::path::Path;
use std::sync::Arc;

use hive_core::event::placement::Level;
use hive_core::name::TemplateName;
use hive_core::time::Duration;
use hive_registry::file::{Files, Memory};
use hive_registry::kinds::rules::{
    ANSWERS_NAME, GUARD_NAME, LAUNCHES_NAME, NOTE_NAME, OF_THE_SANITIZER, POINTS, ROUTER_NAME,
    UNREAD_NAME, Wait as KindWait,
};
use hive_rules::contract::{Point, Runner, Wait};
use hive_rules::list::Origin;
use hive_rules::points::NAMES;
use hive_rules::sanitizer::rules::Guards;

use super::*;
use crate::rules::making::tests::{handles, name};
use crate::rules::making::{Refused, make};
use crate::rules::table::Table;
use crate::sanitizer::guards::HomeGuards;
use crate::sanitizer::tests::guarding;

/// The home of the tests, in memory.
fn home() -> &'static Path {
    Path::new("home")
}

/// The files of a home with this file of rules.
fn with_file(text: &str) -> Memory {
    let memory = Memory::new();
    memory.write(&home().join(FILE), text.as_bytes());
    memory
}

#[test]
fn the_registry_knows_the_points_as_the_rules_do() {
    let kind: Vec<(&str, KindWait)> = POINTS.to_vec();
    let rules: Vec<(&str, KindWait)> = NAMES
        .iter()
        .map(|(point, name)| {
            let wait = match point.wait() {
                Wait::Milliseconds => KindWait::Milliseconds,
                Wait::Seconds => KindWait::Seconds,
                Wait::Minutes => KindWait::Minutes,
            };
            (*name, wait)
        })
        .collect();
    assert_eq!(
        kind, rules,
        "the copy of the points in the registry's kind rules"
    );
    assert_eq!(NAMES.len(), Point::ALL.len());
    // The name of the guard, which a rule of the file does not take where the guard stands.
    assert_eq!(
        GUARD_NAME,
        hive_rules::guard::NAME,
        "the copy of the guard's name"
    );
    // The name of the rule of the answers, which no rule of the file takes.
    assert_eq!(
        ANSWERS_NAME,
        hive_rules::guard::answers::NAME,
        "the copy of the name of the rule of the answers"
    );
    assert_eq!(
        LAUNCHES_NAME,
        hive_rules::guard::launches::NAME,
        "the copy of the name of the rule of the launches"
    );
    assert_eq!(
        ROUTER_NAME,
        crate::enforce::NAME,
        "the copy of the name of the router's rule"
    );
    assert_eq!(
        NOTE_NAME,
        crate::enforce::NOTE,
        "the copy of the name of the rule that says what the router could not ask"
    );
    assert_eq!(
        UNREAD_NAME,
        hive_rules::guard::unread::NAME,
        "the copy of the name of the rule of an unread part"
    );
    // The names of the rules of the sanitizer, which no rule of the file takes, in the order of the list.
    let guards: Arc<dyn Guards> = Arc::new(HomeGuards::new(guarding().0));
    let sanitizer = hive_rules::contract::SanitizerRules::asking(&guards);
    let names: Vec<&str> = (sanitizer.rules().iter().chain(sanitizer.last()))
        .map(|rule| rule.name().as_str())
        .collect();
    assert_eq!(
        OF_THE_SANITIZER[..],
        names,
        "the copy of the names of the sanitizer's rules"
    );
    // What a template may run where is the same on both sides.
    for (point, _) in NAMES {
        for (runs, runner) in [
            (kind::Runs::Script, Runner::Script),
            (kind::Runs::Agent, Runner::Agent),
        ] {
            let stored = points::stored(*point);
            let waits = kind::wait_of(&stored)
                .unwrap_or_else(|| panic!("the registry knows {}", stored.as_str()));
            assert_eq!(
                waits.may_run(runs),
                point.wait().may_run(runner),
                "{runner:?} on {}",
                stored.as_str()
            );
        }
    }
}

#[test]
fn a_file_reads_into_the_definitions_of_the_list() {
    let files = with_file(
        r#"[cache_guard]
large = 150000

[router]
level = "enforce"

[[rule]]
name = "no-force-push"
at = ["tool.before_call"]
when = { tool = ["Bash"], input = ["push --force"], typed = "person" }
do = "deny"
reason = "not from a session"
unreachable = "closed"

[[rule]]
name = "review-when-done"
at = ["agent.says_done"]
do = "template"
template = "review"
runs = "agent"
limit = "30m"
reports = true

[[rule]]
name = "keep-the-shell"
at = ["tool.before_call", "permission.before_ask"]
when = { harness = "claude-code", class = ["execute"], typed = "nobody" }
do = "hold"
reason = "the person looks first"

[[rule]]
name = "let-results-pass"
at = ["tool.after_call"]
do = "allow"

[[rule]]
name = "say-the-branch"
at = ["prompt.before_send"]
do = "add_context"
text = "the branch is main"

[[rule]]
name = "lint-when-waiting"
at = ["session.waits"]
do = "template"
template = "lint"
runs = "script"
limit = "90s"
"#,
    );
    let definitions = read(home(), &files).unwrap_or_else(|unread| panic!("{unread}"));
    assert_eq!(
        definitions,
        Definitions {
            settings: Settings {
                cache_guard: Some(GuardSettings { large: 150_000 }),
                router: Some(Level::Enforce),
            },
            rules: vec![
                Definition {
                    name: name("no-force-push"),
                    at: vec![Point::ToolAboutToRun],
                    when: When {
                        typed: Some(Typed::Person),
                        tool: vec!["Bash".to_owned()],
                        input: vec!["push --force".to_owned()],
                        ..When::default()
                    },
                    act: Act::Deny {
                        reason: "not from a session".to_owned(),
                    },
                    unreachable: Unreachable::Closed,
                    reports: false,
                },
                Definition {
                    name: name("review-when-done"),
                    at: vec![Point::AgentSaysDone],
                    when: When::default(),
                    act: Act::Template {
                        template: "review"
                            .parse::<TemplateName>()
                            .unwrap_or_else(|error| panic!("{error:?}")),
                        runs: Runner::Agent,
                        limit: Duration::from_millis(1_800_000)
                            .unwrap_or_else(|error| panic!("{error:?}")),
                    },
                    unreachable: Unreachable::Open,
                    reports: true,
                },
                Definition {
                    name: name("keep-the-shell"),
                    at: vec![Point::ToolAboutToRun, Point::PermissionRequested],
                    when: When {
                        harness: Some(
                            "claude-code"
                                .parse()
                                .unwrap_or_else(|error| panic!("{error:?}")),
                        ),
                        typed: Some(Typed::Nobody),
                        class: vec![hive_core::event::tool::ToolClass::Execute],
                        ..When::default()
                    },
                    act: Act::Hold {
                        reason: "the person looks first".to_owned(),
                    },
                    unreachable: Unreachable::Open,
                    reports: false,
                },
                Definition {
                    name: name("let-results-pass"),
                    at: vec![Point::ToolResultBack],
                    when: When::default(),
                    act: Act::Allow,
                    unreachable: Unreachable::Open,
                    reports: false,
                },
                Definition {
                    name: name("say-the-branch"),
                    at: vec![Point::PromptSubmitted],
                    when: When::default(),
                    act: Act::AddContext {
                        text: "the branch is main".to_owned(),
                    },
                    unreachable: Unreachable::Open,
                    reports: false,
                },
                Definition {
                    name: name("lint-when-waiting"),
                    at: vec![Point::Idle],
                    when: When::default(),
                    act: Act::Template {
                        template: "lint"
                            .parse::<TemplateName>()
                            .unwrap_or_else(|error| panic!("{error:?}")),
                        runs: Runner::Script,
                        limit: Duration::from_millis(90_000)
                            .unwrap_or_else(|error| panic!("{error:?}")),
                    },
                    unreachable: Unreachable::Open,
                    reports: false,
                },
            ],
        }
    );
    // The list of the file: the guard and the router, then the rules of the file in their order.
    let list = make(
        hive_rules::contract::SanitizerRules::of_this_build(),
        &definitions,
        &handles(),
    )
    .unwrap_or_else(|refused| panic!("{refused}"));
    let table = Table::of(&list, &definitions);
    let rows: Vec<(&str, &Origin)> = table
        .rules
        .iter()
        .map(|row| (row.name.as_str(), &row.from))
        .collect();
    assert_eq!(
        rows,
        [
            ("cache-guard", &Origin::BuiltIn),
            ("router", &Origin::BuiltIn),
            ("router-note", &Origin::BuiltIn),
            ("no-force-push", &Origin::File),
            ("review-when-done", &Origin::File),
            ("keep-the-shell", &Origin::File),
            ("let-results-pass", &Origin::File),
            ("say-the-branch", &Origin::File),
            ("lint-when-waiting", &Origin::File),
            ("unread-part", &Origin::BuiltIn),
        ]
    );
}

#[test]
fn a_file_that_does_not_load_makes_no_list() {
    // No file: no setting and no rule, so every point fails open.
    assert_eq!(read(home(), &Memory::new()), Ok(Definitions::default()));
    // A file that is there and does not load gives no definitions, never the default.
    for text in [
        "[[rule]]\nname = \"no\"\nat = [\"tool.before_call\"]\ndo = \"deny\"\n",
        "[[rule]]\nname = \"no\"\nat = [\"tool.before_cal\"]\ndo = \"allow\"\n",
        "[[rule]\n",
        "[cache_guard]\nlarge = -1\n",
    ] {
        match read(home(), &with_file(text)) {
            Err(Unread::Problems(problems)) => {
                assert!(!problems.is_empty(), "{text:?} is said with its problems");
                assert!(
                    problems.iter().all(|problem| problem.file.ends_with(FILE)),
                    "{problems:?}"
                );
            }
            other => panic!("{text:?} gave {other:?}"),
        }
    }
    // A file that loads beside one of another kind that does not is read.
    let files =
        with_file("[[rule]]\nname = \"yes\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n");
    files.write(&home().join("router.toml"), b"[[rule]\n");
    assert_eq!(
        read(home(), &files).map(|definitions| definitions.rules.len()),
        Ok(1)
    );
}

#[test]
fn a_point_that_the_rules_do_not_know_makes_no_list() {
    let mut definition = RulesDefinition::default();
    definition.rules.push(RuleDefinition {
        name: name("elsewhere"),
        at: vec![
            hive_core::event::template::Point::try_from("tool.elsewhere".to_owned())
                .unwrap_or_else(|error| panic!("{error:?}")),
        ],
        when: kind::WhenEntry::default(),
        act: kind::Act::Allow,
        unreachable: kind::Unreachable::Open,
        reports: false,
    });
    assert_eq!(
        definitions(&definition),
        Err(Unread::UnknownPoint(name("elsewhere")))
    );
    // And a definition that the list refuses is refused by the name of its rule.
    let hot =
        with_file("[[rule]]\nname = \"count\"\nat = [\"tool.before_call\"]\ndo = \"allow\"\n");
    let mut definitions = read(home(), &hot).unwrap_or_else(|unread| panic!("{unread}"));
    definitions.rules.push(definitions.rules[0].clone());
    assert!(matches!(
        make(
            hive_rules::contract::SanitizerRules::of_this_build(),
            &definitions,
            &handles()
        ),
        Err(Refused::List(_))
    ));
}

/// The files of a memory whose home cannot be listed.
struct Unlisted(Memory);

impl Files for Unlisted {
    fn items(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
        if folder == home() {
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        }
        self.0.items(folder)
    }

    fn stamp(&self, file: &Path) -> std::io::Result<Option<hive_registry::file::Stamp>> {
        self.0.stamp(file)
    }

    fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        self.0.read(file)
    }

    fn canonical(&self, path: &Path) -> std::io::Result<std::path::PathBuf> {
        self.0.canonical(path)
    }
}

#[test]
fn a_home_that_cannot_be_listed_makes_no_list() {
    let files = Unlisted(with_file(
        "[[rule]]\nname = \"no\"\nat = [\"tool.before_call\"]\ndo = \"deny\"\nreason = \"no\"\n",
    ));
    match read(home(), &files) {
        Err(Unread::Problems(problems)) => assert!(
            problems
                .iter()
                .any(|problem| problem.code == hive_registry::problem::Code::Unreadable),
            "{problems:?}"
        ),
        other => panic!("a home that cannot be listed gave {other:?}"),
    }
}

#[test]
fn a_file_that_broke_after_a_good_one_keeps_its_last_definitions_and_says_its_problems() {
    let good =
        "[[rule]]\nname = \"no\"\nat = [\"tool.before_call\"]\ndo = \"deny\"\nreason = \"no\"\n";
    let files = with_file(good);
    let mut registry =
        hive_registry::registry::Registry::new(hive_registry::kinds::every(), home());
    let snapshot = registry.load(&files, hive_core::time::Timestamp::MIN);
    let before = of_snapshot(&snapshot, home()).unwrap_or_else(|unread| panic!("{unread}"));
    assert_eq!(before.rules.len(), 1);
    // The file breaks: the scan keeps its last definition, so the list before stays in force,
    // and the snapshot says the refusal, which the daemon takes from its problems.
    files.write(&home().join(FILE), b"[[rule]\n");
    // A minute on: past the next scan, which comes `SCAN_EVERY_MS` after the load.
    let later = hive_core::time::Timestamp::from_unix_millis(60_000)
        .unwrap_or_else(|error| panic!("{error:?}"));
    let changed = registry
        .scan(&files, later)
        .unwrap_or_else(|| panic!("the scan sees the broken file"));
    assert_eq!(of_snapshot(&changed.snapshot, home()), Ok(before));
    assert!(
        changed
            .snapshot
            .problems()
            .iter()
            .any(|problem| problem.file.ends_with(FILE)),
        "{:?}",
        changed.snapshot.problems()
    );
}
