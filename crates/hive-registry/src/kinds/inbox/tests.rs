//! The tests of the inbox file.

use std::path::Path;

use super::*;
use crate::file::{FilePath, Memory};
use crate::kind::Kinds;
use crate::registry::load;

// The evidence of the kind of definition `inbox` for the coverage ledger:
// `every_kind_of_the_build_reads_the_file_of_the_home_and_of_a_project` below reads both files.
// Ledger: definition: inbox

/// The id of the project of the repository of a test.
const SHOP: &str = "0193a5b2-7c00-7abc-8def-0123456789ab";

/// The id of the project that the home keeps, `other`, beside the project of the repository.
const OTHER: &str = "0193a5b2-7c00-7abc-8def-0123456789ac";

/// The snapshot of an inbox file in the home, and of one in a repository whose project is `shop`,
/// where each is given. The home also keeps the project `other`, without an inbox file.
fn loaded(home: Option<&str>, repository: Option<&str>) -> Snapshot {
    loaded_with(home, repository, None)
}

/// As [`loaded`], with an inbox file in the folder of the kept project `other`, where given.
fn loaded_with(home: Option<&str>, repository: Option<&str>, kept: Option<&str>) -> Snapshot {
    let memory = Memory::new();
    let other = Path::new("home").join("projects").join("other");
    memory.write(
        &other.join("project.toml"),
        format!("id = \"{OTHER}\"\n").as_bytes(),
    );
    if let Some(text) = kept {
        memory.write(&other.join("inbox.toml"), text.as_bytes());
    }
    if let Some(text) = home {
        memory.write(&Path::new("home").join("inbox.toml"), text.as_bytes());
    }
    let hive = Path::new("repo").join(".hive");
    memory.write(
        &hive.join("project.toml"),
        format!("id = \"{SHOP}\"\nname = \"shop\"\n").as_bytes(),
    );
    if let Some(text) = repository {
        memory.write(&hive.join("inbox.toml"), text.as_bytes());
    }
    load(
        &Kinds::new().with(ProjectKind).with(InboxKind),
        &[
            Root::Home(Path::new("home").to_owned()),
            Root::Repository(Path::new("repo").to_owned()),
        ],
        &memory,
    )
}

/// The line, the column and the code of each problem, but for the rules that wait for the person
/// ([`waiting`]), which are no fault of their file.
fn said(snapshot: &Snapshot) -> Vec<(u32, u32, Code)> {
    snapshot
        .problems()
        .iter()
        .filter(|problem| problem.code != Code::NotBuilt)
        .map(|problem| (problem.line, problem.column, problem.code))
        .collect()
}

/// The file and the line of each rule that the check says waits for the person's confirmation, each
/// a warning.
fn waiting(snapshot: &Snapshot) -> Vec<(String, u32)> {
    let waits = |problem: &&Problem| problem.code == Code::NotBuilt;
    let said: Vec<&Problem> = snapshot.problems().iter().filter(waits).collect();
    for problem in &said {
        assert_eq!(problem.severity, crate::problem::Severity::Warning);
        assert!(problem.message.contains("not in force"), "{problem}");
    }
    said.iter()
        .map(|problem| (problem.file.clone(), problem.line))
        .collect()
}

/// The build's list of kinds holds this one, so the file is read wherever definitions are loaded.
#[test]
fn every_kind_of_the_build_reads_the_file_of_the_home_and_of_a_project() {
    let memory = Memory::new();
    memory.write(
        &Path::new("home").join("inbox.toml"),
        b"[[rule]]\nname = \"later\"\nrecommended = { kinds = [\"question\"], after = \"30m\" }\n",
    );
    let hive = Path::new("repo").join(".hive");
    memory.write(
        &hive.join("project.toml"),
        format!("id = \"{SHOP}\"\nname = \"shop\"\n").as_bytes(),
    );
    memory.write(
        &hive.join("inbox.toml"),
        b"[[rule]]\nname = \"never-quietly\"\nask = { consequences = [\"deletes\"] }\n",
    );
    let snapshot = load(
        &crate::kinds::every(),
        &[
            Root::Home(Path::new("home").to_owned()),
            Root::Repository(Path::new("repo").to_owned()),
        ],
        &memory,
    );
    assert_eq!(said(&snapshot), []);
    let names: Vec<String> = in_force(&snapshot)
        .iter()
        .map(|rule| rule.name.as_str().to_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains(&"later".to_owned()) && names.contains(&"never-quietly".to_owned()));
}

/// The rules of the home's file.
fn rules(snapshot: &Snapshot) -> Vec<RuleDefinition> {
    let origin = Origin::Root(Root::Home(Path::new("home").to_owned()));
    let path = FilePath::new("inbox.toml").unwrap_or_else(|| panic!("a path"));
    match snapshot.find::<InboxKind>(&origin, &path) {
        Some(loaded) => loaded.definition.rules.clone(),
        None => panic!("the file did not load: {:?}", snapshot.problems()),
    }
}

fn class(text: &str) -> ToolClass {
    ToolClass::try_from(text.to_owned()).unwrap_or_else(|_| panic!("a class"))
}

fn pattern(text: &str) -> Pattern {
    Pattern::new(text).unwrap_or_else(|| panic!("a pattern"))
}

fn shop() -> ProjectId {
    SHOP.parse().unwrap_or_else(|_| panic!("an id"))
}

fn other() -> ProjectId {
    OTHER.parse().unwrap_or_else(|_| panic!("an id"))
}

/// The example of the module doc.
const EXAMPLE: &str = "[[rule]]\nname = \"tests\"\nprojects = [\"shop\"]\nyes = { classes = [\"execute\"], patterns = [\"cargo test*\", \"cargo nextest run*\"] }\n\n[[rule]]\nname = \"questions-after-half-an-hour\"\nrecommended = { kinds = [\"question\"], after = \"30m\" }\n\n[[rule]]\nname = \"never-quietly\"\nask = { consequences = [\"publishes\", \"merges\", \"deletes\"] }\n";

/// A rule that answers for the person reads and does nothing until the person confirmed it, and the
/// check says so at each: of the three forms the `yes` and the `recommended`, and of a project's
/// file, which may only ask, none.
#[test]
fn a_rule_that_answers_is_said_to_wait_for_the_person() {
    let asks = "[[rule]]\nname = \"own\"\nask = {}\n";
    let home = Path::new("home").join("inbox.toml").display().to_string();
    assert_eq!(
        waiting(&loaded_with(Some(EXAMPLE), Some(asks), Some(asks))),
        [(home.clone(), 1), (home, 6)]
    );
    assert_eq!(waiting(&loaded(Some(asks), None)), []);
}

#[test]
fn a_rules_file_reads_its_three_forms() {
    let snapshot = loaded(Some(EXAMPLE), None);
    assert_eq!(said(&snapshot), []);
    let rules = rules(&snapshot);
    let names: Vec<&str> = rules.iter().map(|rule| rule.name.as_str()).collect();
    assert_eq!(
        names,
        ["tests", "questions-after-half-an-hour", "never-quietly"]
    );
    assert_eq!(
        rules[0].form,
        Form::Yes {
            classes: vec![class("execute")],
            patterns: vec![pattern("cargo test*"), pattern("cargo nextest run*")],
            also: Vec::new(),
        }
    );
    assert_eq!(
        rules[1].form,
        Form::Recommended {
            kinds: vec!["question".to_owned()],
            after: Duration::from_millis(1_800_000).unwrap_or_else(|_| panic!("a wait")),
        }
    );
    assert_eq!(
        rules[2].form,
        Form::Ask {
            classes: Vec::new(),
            patterns: Vec::new(),
            consequences: vec![
                Consequence::Publishes,
                Consequence::Merges,
                Consequence::Deletes
            ],
        }
    );
}

#[test]
fn a_rules_file_with_crlf_reads() {
    let crlf = EXAMPLE.replace('\n', "\r\n");
    let snapshot = loaded(Some(&crlf), None);
    assert_eq!(said(&snapshot), []);
    assert_eq!(rules(&snapshot), rules(&loaded(Some(EXAMPLE), None)));
}

#[test]
fn a_project_file_may_only_ask() {
    for answers in [
        "[[rule]]\nname = \"all\"\nyes = { classes = [\"read\"] }\n",
        "[[rule]]\nname = \"all\"\nrecommended = { kinds = [\"question\"], after = \"1m\" }\n",
    ] {
        let snapshot = loaded(None, Some(answers));
        assert_eq!(said(&snapshot), [(1, 1, Code::WrongValue)], "{answers}");
        assert!(in_force(&snapshot).is_empty());
        // The folder of a project that the home keeps holds a project's file too.
        let snapshot = loaded_with(None, None, Some(answers));
        assert_eq!(
            said(&snapshot),
            [(1, 1, Code::WrongValue)],
            "kept: {answers}"
        );
        assert!(in_force(&snapshot).is_empty());
    }
    let asks = "[[rule]]\nname = \"pushes\"\nask = { classes = [\"execute\"], patterns = [\"git push*\"] }\n";
    let snapshot = loaded(None, Some(asks));
    assert_eq!(said(&snapshot), []);
    let rules = in_force(&snapshot);
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].project, Some(shop()));
    assert_eq!(rules[0].scope, Scope::Projects(vec![shop()]));
    let names = "[[rule]]\nname = \"pushes\"\nprojects = [\"shop\"]\nask = {}\n";
    assert_eq!(said(&loaded(None, Some(names))), [(3, 1, Code::WrongValue)]);
    assert_eq!(
        said(&loaded_with(None, None, Some(names))),
        [(3, 1, Code::WrongValue)]
    );
    let snapshot = loaded_with(None, None, Some(asks));
    assert_eq!(said(&snapshot), []);
    let rules = in_force(&snapshot);
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].project, Some(other()));
    assert_eq!(rules[0].scope, Scope::Projects(vec![other()]));
}

#[test]
fn an_execute_rule_names_its_commands() {
    // A mixed list names its patterns where any one class does.
    for class in [
        "execute",
        "write",
        "network",
        "connector:tracker",
        "read\", \"execute",
        "browser\", \"delegate\", \"write",
    ] {
        let text = format!("[[rule]]\nname = \"all\"\nyes = {{ classes = [\"{class}\"] }}\n");
        let snapshot = loaded(Some(&text), None);
        assert_eq!(said(&snapshot), [(3, 1, Code::MissingKey)], "{class}");
    }
    for class in ["read", "browser", "delegate"] {
        let text = format!("[[rule]]\nname = \"all\"\nyes = {{ classes = [\"{class}\"] }}\n");
        assert_eq!(said(&loaded(Some(&text), None)), [], "{class}");
    }
}

#[test]
fn a_rule_has_one_form_a_name_of_its_own_and_classes_and_patterns_that_read() {
    let text = "[[rule]]\nname = \"a\"\nask = {}\nyes = { classes = [\"read\"] }\n\n[[rule]]\nname = \"b\"\n\n[[rule]]\nname = \"a\"\nask = {}\n\n[[rule]]\nname = \"c\"\nask = { classes = [\"shell\"], patterns = [\"\"] }\n";
    assert_eq!(
        said(&loaded(Some(text), None)),
        [
            (1, 1, Code::WrongValue),
            (6, 1, Code::MissingKey),
            (10, 1, Code::DuplicateName),
            (15, 20, Code::WrongValue),
            (15, 42, Code::BadPattern),
        ]
    );
}

#[test]
fn a_recommended_rule_takes_only_the_kinds_a_rule_may_answer_after_a_wait_that_reads() {
    for kind in [
        "permission",
        "plan",
        "gate",
        "done",
        "review",
        "budget",
        "secret",
        "handle",
    ] {
        let text = format!(
            "[[rule]]\nname = \"a\"\nrecommended = {{ kinds = [\"{kind}\"], after = \"1m\" }}\n"
        );
        assert_eq!(
            said(&loaded(Some(&text), None)),
            [(3, 26, Code::WrongValue)],
            "{kind}"
        );
    }
    for kind in RECOMMENDED_KINDS {
        let text = format!(
            "[[rule]]\nname = \"a\"\nrecommended = {{ kinds = [\"{kind}\"], after = \"1m\" }}\n"
        );
        assert_eq!(said(&loaded(Some(&text), None)), [], "{kind}");
    }
    for after in [
        "",
        "m",
        "0s",
        "1w",
        "-1m",
        "31d",
        "1.5h",
        "99999999999999999999d",
    ] {
        assert_eq!(wait(after), None, "{after}");
    }
    for (after, millis) in [
        ("1s", 1_000),
        ("30m", 1_800_000),
        ("2h", 7_200_000),
        ("30d", LONGEST_WAIT),
    ] {
        assert_eq!(wait(after).map(u64::from), Some(millis), "{after}");
    }
}

#[test]
fn a_pattern_matches_the_whole_of_what_is_asked() {
    let cases = [
        ("cargo test*", "cargo test", true),
        ("cargo test*", "cargo test -p hive", true),
        ("cargo test*", "xcargo test", false),
        ("cargo test", "cargo test -p hive", false),
        ("*.rs", "src/main.rs", true),
        ("*.rs", "src/main.rs.bak", false),
        ("src/*/mod.rs", "src/a/b/mod.rs", true),
        ("a*a", "a", false),
        ("a*a", "aa", true),
        ("*", "", true),
        ("git *--dry-run*", "git push --dry-run origin", true),
    ];
    for (text, asked, matches) in cases {
        assert_eq!(pattern(text).matches(asked), matches, "{text} {asked}");
    }
    assert!(Pattern::new("").is_none());
    assert!(Pattern::new("a\nb").is_none());
    assert!(Pattern::new(&"a".repeat(257)).is_none());
    assert!(Pattern::new(&"a".repeat(256)).is_some());
}

#[test]
fn the_rules_in_force_find_their_projects_and_a_path_of_no_project_is_a_warning() {
    let text = "[[rule]]\nname = \"tests\"\nprojects = [\"shop\", \"elsewhere\"]\nyes = { classes = [\"read\"] }\n\n[[rule]]\nname = \"all\"\nask = {}\n";
    let snapshot = loaded(Some(text), Some("[[rule]]\nname = \"own\"\nask = {}\n"));
    assert_eq!(said(&snapshot), [(3, 21, Code::WrongValue)]);
    assert_eq!(
        snapshot.problems()[0].severity,
        crate::problem::Severity::Warning
    );
    let rules = in_force(&snapshot);
    let found: Vec<(&str, Option<ProjectId>, &Scope)> = rules
        .iter()
        .map(|rule| (rule.name.as_str(), rule.project, &rule.scope))
        .collect();
    assert_eq!(
        found,
        [
            // The kept project `other` is in the snapshot too, and the rule does not name it.
            ("tests", None, &Scope::Projects(vec![shop()])),
            ("all", None, &Scope::Everywhere),
            ("own", Some(shop()), &Scope::Projects(vec![shop()])),
        ]
    );
}

#[test]
fn a_rule_taken_out_of_the_file_is_in_force_no_longer() {
    let before = in_force(&loaded(Some(EXAMPLE), None));
    assert_eq!(before.len(), 3);
    let without = EXAMPLE.replace(
        "[[rule]]\nname = \"tests\"\nprojects = [\"shop\"]\nyes = { classes = [\"execute\"], patterns = [\"cargo test*\", \"cargo nextest run*\"] }\n\n",
        "",
    );
    let after = in_force(&loaded(Some(&without), None));
    assert_eq!(after, before[1..]);
}

#[test]
fn a_rule_in_force_names_its_file_and_its_line() {
    let home =
        "# Mine.\n[[rule]]\nname = \"first\"\nask = {}\n\n[[rule]]\nname = \"second\"\nask = {}\n";
    let snapshot = loaded(Some(home), Some("[[rule]]\nname = \"own\"\nask = {}\n"));
    let declared = declared(&snapshot);
    let rules: Vec<StandingRule> = declared.iter().map(|one| one.rule.clone()).collect();
    assert_eq!(
        rules,
        in_force(&snapshot),
        "the same rules in the same order"
    );
    let origin = Origin::Root(Root::Home(Path::new("home").to_owned()));
    let path = FilePath::new("inbox.toml").expect("a path");
    let homes = snapshot
        .shown(&origin, &path)
        .expect("the file of the home");
    let stands: Vec<(&str, u32)> = declared
        .iter()
        .map(|one| (one.rule.name.as_str(), one.line))
        .collect();
    assert_eq!(stands, [("first", 2), ("second", 6), ("own", 1)]);
    assert_eq!([&declared[0].file, &declared[1].file], [homes, homes]);
    assert!(
        declared[2].file.contains("repo") && declared[2].file != homes,
        "{}",
        declared[2].file
    );
}

#[test]
fn a_form_says_itself_in_the_words_of_its_file() {
    let written = [
        r#"yes = { classes = ["execute", "read"], patterns = ["cargo test*", "say \"a\\b\""], also = ["deletes"] }"#,
        r#"yes = { classes = ["read"] }"#,
        r#"recommended = { kinds = ["question", "failure"], after = "30m" }"#,
        r#"recommended = { kinds = ["limit"], after = "90s" }"#,
        r#"recommended = { kinds = ["limit"], after = "2h" }"#,
        r#"recommended = { kinds = ["limit"], after = "30d" }"#,
        r#"ask = { consequences = ["publishes", "merges", "deletes"] }"#,
        r#"ask = { classes = ["write"], patterns = ["*"] }"#,
        "ask = {}",
    ];
    for form in written {
        let read = rules(&loaded(
            Some(&format!("[[rule]]\nname = \"one\"\n{form}\n")),
            None,
        ));
        assert_eq!(read[0].form.says(), form);
    }
    let longer = rules(&loaded(
        Some(
            "[[rule]]\nname = \"one\"\nrecommended = { kinds = [\"limit\"], after = \"3600s\" }\n",
        ),
        None,
    ));
    assert!(
        longer[0].form.says().ends_with("after = \"1h\" }"),
        "a wait is said in the longest unit that holds it whole"
    );
}
