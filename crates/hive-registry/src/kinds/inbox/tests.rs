//! The tests of the inbox file.

use std::io;
use std::path::{Path, PathBuf};

use hive_core::time::Timestamp;

use super::*;
use crate::file::{FilePath, Files, Item, Memory, Stamp};
use crate::kind::Kinds;
use crate::kinds::prices::PricesKind;
use crate::registry::{Registry, load};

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
fn a_class_that_a_rule_names_twice_is_held_once_in_the_order_of_the_file() {
    let text = "[[rule]]\nname = \"a\"\nask = { classes = [\"write\", \"connector:b\", \"write\", \"read\", \"connector:b\"] }\n";
    let snapshot = loaded(Some(text), None);
    assert_eq!(said(&snapshot), []);
    let of_file = snapshot.all::<InboxKind>();
    let forms: Vec<&Form> = of_file
        .iter()
        .flat_map(|one| one.definition.rules.iter().map(|rule| &rule.form))
        .collect();
    let [Form::Ask { classes, .. }] = forms[..] else {
        panic!("one rule that asks: {forms:?}");
    };
    let expected = ["write", "connector:b", "read"].map(class);
    assert_eq!(classes[..], expected);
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

/// The files of a home and of repositories, each a path below the folder of the test with its text,
/// loaded with the home and each of `repositories` as a root.
fn laid(files: &[(&str, String)], repositories: &[&str]) -> Snapshot {
    let memory = Memory::new();
    for (path, text) in files {
        let path: PathBuf = Path::new(path).components().collect();
        memory.write(&path, text.as_bytes());
    }
    let mut roots = vec![Root::Home(Path::new("home").to_owned())];
    roots.extend(
        repositories
            .iter()
            .map(|path| Root::Repository(Path::new(path).to_owned())),
    );
    load(
        &Kinds::new().with(ProjectKind).with(InboxKind),
        &roots,
        &memory,
    )
}

/// The id of a project of a test.
fn id(last: char) -> String {
    format!("0193a5b2-7c00-7abc-8def-0123456789a{last}")
}

fn in_projects(names: &str) -> String {
    format!("[[rule]]\nname = \"tests\"\nprojects = [{names}]\nyes = {{ classes = [\"read\"] }}\n")
}

/// The rules of a snapshot as a person confirms them.
fn spelled_of(snapshot: &Snapshot) -> Vec<SpelledAt> {
    spelled(snapshot, &projects(snapshot))
}

/// The path of each project in which a rule is spelled to hold.
fn held_by(snapshot: &Snapshot, rule: &Spelled) -> Vec<String> {
    let Reach::Projects(held) = &rule.holds_in else {
        panic!("the rule holds everywhere");
    };
    let path = |id: &ProjectId| {
        let projects = projects(snapshot);
        let at = projects.iter().find(|at| at.project == *id);
        at.expect("a project of the tree").path.clone()
    };
    held.iter().map(path).collect()
}

/// The path of each project in which the one rule of the home is spelled to hold.
fn held(snapshot: &Snapshot) -> Vec<String> {
    let spelled = spelled_of(snapshot);
    held_by(snapshot, &spelled.first().expect("the rule").rule)
}

/// A person confirms a rule for the projects that they see. So each project under a named one is
/// spelled, and one that is put under it later is a change of what is spelled.
#[test]
fn a_rule_is_spelled_with_each_project_in_which_it_holds() {
    let project = |last: char| format!("id = \"{}\"\n", id(last));
    let kept =
        |name: &str, last: char| (format!("home/projects/{name}/project.toml"), project(last));
    let files = |more: bool| {
        let mut files = vec![
            (
                "home/inbox.toml".to_owned(),
                in_projects("\"tools\", \"clients\", \"tools\""),
            ),
            kept("clients", '1'),
            // By the bytes of the paths `clients-old` and `clients/a-b` stand before `clients/a/b`.
            kept("clients-old", '2'),
            kept("clients/a", '3'),
            kept("clients/a-b", '4'),
            kept("clients/a/b", '5'),
        ];
        files.extend(more.then(|| kept("clients/new", '6')));
        files
    };
    let snapshot = |more| {
        let files = files(more);
        let files: Vec<(&str, String)> = files
            .iter()
            .map(|(path, text)| (path.as_str(), text.clone()))
            .collect();
        laid(&files, &[])
    };
    assert_eq!(
        held(&snapshot(false)),
        ["clients", "clients/a", "clients/a-b", "clients/a/b"],
        "a rule holds in the projects that it names and in each under them. Spell each of them, or the person confirms a rule for projects that they do not see"
    );
    assert_eq!(
        held(&snapshot(true)),
        [
            "clients",
            "clients/a",
            "clients/a-b",
            "clients/a/b",
            "clients/new"
        ]
    );
    let whole = snapshot(false);
    let spelled = spelled_of(&whole);
    assert_eq!(
        spelled[0].rule.names,
        ["clients", "tools"],
        "the paths that the file names are not all spelled, in their order and each once. Then the person does not see that a rule names a path at which no project stands yet"
    );
    let held = projects(&whole);
    let paths: Vec<&str> = held.iter().map(|at| at.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "clients",
            "clients-old",
            "clients/a",
            "clients/a-b",
            "clients/a/b"
        ]
    );
    let of = |last: char| Some(id(last).parse::<ProjectId>().expect("an id"));
    let above: Vec<Option<ProjectId>> = held.iter().map(|at| at.parent).collect();
    assert_eq!(
        above,
        [None, None, of('1'), of('1'), of('3')],
        "each project stands with the one under which it is"
    );
}

/// A session can write a project file that claims the path of another project. The tree then leaves
/// both out, and no rule holds in either.
#[test]
fn a_rule_is_spelled_for_no_project_that_the_tree_leaves_out() {
    let of = |last: char, name: &str| format!("id = \"{}\"\nname = \"{name}\"\n", id(last));
    let home = ("home/inbox.toml", in_projects("\"shop\""));
    let own = ("repo/.hive/project.toml", of('1', "shop"));
    let one = laid(&[home.clone(), own.clone()], &["repo"]);
    assert_eq!(held(&one), ["shop"]);
    let false_one = ("other/.hive/project.toml", of('2', "shop"));
    let both = laid(&[home.clone(), own, false_one], &["repo", "other"]);
    assert_eq!(
        held(&both),
        Vec::<String>::new(),
        "two project files claim one path, and a rule is spelled for one of them. Take the projects from the tree, or a session gives its own project the rules of another"
    );
    let files: Vec<(String, String)> = (claims(&both).into_iter())
        .map(|claim| (claim.path, claim.project.to_string()))
        .collect();
    assert_eq!(
        files,
        [("shop".to_owned(), id('2')), ("shop".to_owned(), id('1'))],
        "both claim it, and the person is told which file does"
    );
    let none = laid(&[home], &[]);
    assert_eq!(
        held(&none),
        Vec::<String>::new(),
        "it names a project and holds in none"
    );
}

/// Two checkouts of one project may say two paths of it, as after a branch that renames it. Nobody can tell
/// which of the two a person means, whichever the tree holds, so no rule holds in the project or under it.
#[test]
fn a_project_whose_files_disagree_is_none_in_which_a_rule_holds() {
    let of = |last: char, name: &str, parent: &str| {
        let parent = match parent {
            "" => String::new(),
            parent => format!("parent = \"{parent}\"\n"),
        };
        format!("id = \"{}\"\nname = \"{name}\"\n{parent}", id(last))
    };
    let files = |of_two: String| {
        [
            ("home/inbox.toml", String::new()),
            ("top/.hive/project.toml", of('1', "top", "")),
            ("one/.hive/project.toml", of('2', "shop", "top")),
            ("two/.hive/project.toml", of_two),
            ("part/.hive/project.toml", of('3', "part", "top/shop")),
        ]
    };
    let roots = [["top", "one", "two", "part"], ["part", "two", "one", "top"]];
    for (of_two, held) in [
        (
            of('2', "shop", "top"),
            &["top", "top/shop", "top/shop/part"][..],
        ),
        (of('2', "store", "top"), &["top"]),
        (of('2', "shop", ""), &["top"]),
        (of('4', "shop", "top"), &["top"]),
    ] {
        for roots in roots {
            let laid = laid(&files(of_two.clone()), &roots);
            let projects = projects(&laid).into_iter().map(|at| at.path);
            assert_eq!(
                projects.collect::<Vec<_>>(),
                held,
                "a rule holds in a project of which another checkout says something else: {of_two}"
            );
        }
    }
}

/// Of two files that disagree about a project one may stand, and the tree holds the project by that one: the
/// file of a main checkout goes before that of its worktree, and that of a folder which the home lists before
/// one that was only found. Which of the two that is, a session can change with a file or a `.git` of its own.
/// So the project is in the list only where they agree, with the one path that they give, and with it what
/// lies below it.
#[test]
fn a_project_that_one_file_holds_in_the_tree_against_another_is_none_in_which_a_rule_holds() {
    let of = |last: char, name: &str, parent: &str| {
        format!(
            "id = \"{}\"\nname = \"{name}\"\nparent = \"{parent}\"\n",
            id(last)
        )
    };
    let listing = "[[workspace]]\npath = \"/work/one\"\n";
    let git = "gitdir: /work/one/.git/worktrees/two\n";
    let whole = ["top", "top/shop", "top/shop/part"];
    for (listing, git) in [(listing, ""), ("", git), (listing, git)] {
        for (of_two, held) in [
            (of('2', "shop", "top"), &whole[..]),
            (of('2', "store", "top"), &["top"]),
            (of('4', "shop", "top"), &["top"]),
        ] {
            let mut files = vec![
                ("home/inbox.toml", in_projects("\"top\"")),
                (
                    "home/projects/top/project.toml",
                    format!("id = \"{}\"\n{listing}", id('1')),
                ),
                ("/work/one/.hive/project.toml", of('2', "shop", "top")),
                ("/work/two/.hive/project.toml", of_two.clone()),
                ("/work/part/.hive/project.toml", of('3', "part", "top/shop")),
            ];
            if !git.is_empty() {
                files.push(("/work/one/.git/HEAD", "ref: refs/heads/main\n".to_owned()));
                files.push(("/work/two/.git", git.to_owned()));
            }
            for roots in [
                ["/work/one", "/work/two", "/work/part"],
                ["/work/part", "/work/two", "/work/one"],
            ] {
                let laid = laid(&files, &roots);
                let tree = project::tree(&laid).projects;
                let stands = tree.iter().any(|one| one.id.to_string() == id('2'));
                assert!(
                    stands,
                    "the premise: the tree holds it by the file that stands: {of_two}, {listing:?}, {git:?}"
                );
                let paths = projects(&laid).into_iter().map(|at| at.path);
                assert_eq!(
                    paths.collect::<Vec<_>>(),
                    held,
                    "a rule is confirmed for a project of which a file says something else: placed in crates/hive-registry/src/kinds/inbox/mod.rs, {of_two}"
                );
                assert_eq!(self::held(&laid), held);
            }
        }
    }
}

/// A rule is declared for what either of two files says that disagree about a project, so that one that asks
/// goes on asking. Nothing is confirmed until they agree, since the later one of them does not read.
#[test]
fn a_rule_is_declared_for_both_of_two_files_that_disagree_and_one_of_them_does_not_read() {
    let of = |last: char, name: &str| format!("id = \"{}\"\nname = \"{name}\"\n", id(last));
    for (of_two, ids, agree) in [
        (of('2', "shop"), &['2'][..], true),
        (of('2', "store"), &['2'], false),
        (of('4', "shop"), &['2', '4'], false),
    ] {
        for roots in [["one", "two"], ["two", "one"]] {
            let files = [
                ("home/inbox.toml", in_projects("\"shop\"")),
                ("one/.hive/project.toml", of('2', "shop")),
                ("two/.hive/project.toml", of_two.clone()),
            ];
            let laid = laid(&files, &roots);
            let declared = declared(&laid);
            assert_eq!(declared.len(), 1);
            let Scope::Projects(holds_in) = &declared[0].rule.scope else {
                panic!("it names a project: {declared:?}");
            };
            let holds_in: BTreeSet<String> = holds_in.iter().map(ToString::to_string).collect();
            let ids: BTreeSet<String> = ids.iter().map(|last| id(*last)).collect();
            assert_eq!(holds_in, ids, "{of_two}");
            let unread = unread(&laid);
            let lie_in: Vec<&LiesIn> = unread.iter().map(|one| &one.lies_in).collect();
            let later = LiesIn::Checkout("two".into());
            assert_eq!(
                lie_in,
                if agree { vec![] } else { vec![&later] },
                "{of_two}"
            );
        }
    }
}

/// What a project file claims beside its id and its path: the folders that it names, each with its node.
#[test]
fn a_claim_names_the_node_of_each_folder() {
    let text = format!(
        "id = \"{SHOP}\"\nname = \"shop\"\n\n[[workspace]]\npath = \"/work/shop\"\n\n[[workspace]]\nnode = \"laptop\"\npath = \"/work/shop\"\n"
    );
    let snapshot = laid(&[("repo/.hive/project.toml", text)], &["repo"]);
    let claims = claims(&snapshot);
    assert_eq!(claims.len(), 1);
    let folders: Vec<(Option<String>, &str)> = (claims[0].folders.iter())
        .map(|(node, folder)| (node.as_ref().map(ToString::to_string), folder.as_str()))
        .collect();
    assert_eq!(
        folders,
        [
            (None, "/work/shop"),
            (Some("laptop".to_owned()), "/work/shop")
        ],
        "a folder of another node is taken for one of this one, and the file claims a project here"
    );
}

/// A folder on another machine is none of a claim, so that nobody asks the disk for it, and its file
/// counts as one that does not read. The other folders and what it says of its project stay, since a project
/// that moves with such a file moves all the same. One of another node is that node's to ask for, and one on
/// the share of the file itself is asked for, since the daemon reads from there already.
#[test]
fn a_file_that_names_a_folder_on_another_machine_counts_as_one_that_does_not_read() {
    let (machine, other) = match cfg!(windows) {
        true => (r"\\server\share", r"\\server\other"),
        false => ("/net/server", "/net/other"),
    };
    let on_it = format!("{machine}/repo");
    let on_it = on_it.as_str();
    for (why, checkout, node, path, reads_so) in [
        ("a folder of this node", "repo", "", "/work/part", true),
        ("one on another machine", "repo", "", machine, false),
        (
            "one of another node",
            "repo",
            "node = \"laptop\"\n",
            machine,
            true,
        ),
        ("one beside the file", on_it, "", machine, true),
        ("one of a third machine", on_it, "", other, false),
    ] {
        let text = format!(
            "id = \"{SHOP}\"\nname = \"shop\"\n\n[[workspace]]\npath = \"/work/shop\"\n\n[[workspace]]\n{node}path = '{path}/part'\n"
        );
        let file = format!("{checkout}/.hive/project.toml");
        let snapshot = laid(&[(file.as_str(), text)], &[checkout]);
        let claims = claims(&snapshot);
        assert_eq!(claims.len(), 1, "{why}");
        let said = (claims[0].project, claims[0].path.as_str());
        assert_eq!(said, (SHOP.parse().expect("an id"), "shop"), "{why}");
        assert_eq!(claims[0].folders.len(), 1 + usize::from(reads_so), "{why}");
        let files = unread(&snapshot);
        assert_eq!(files.is_empty(), reads_so, "{why}: {files:?}");
        if let Some(file) = files.first() {
            assert!(file.file.ends_with("project.toml"), "{why}: {files:?}");
            assert_eq!(file.lies_in, LiesIn::Checkout(checkout.into()), "{why}");
        }
        assert!(reads(&snapshot), "it is not the installation's own");
    }
}

/// A rule of the file of a project holds in it and in each under it. Every checkout of the project may
/// declare one of a name, and each is a rule of its own file.
#[test]
fn a_rule_of_a_project_is_spelled_for_each_checkout_with_the_projects_under_it() {
    let shop = format!("id = \"{SHOP}\"\nname = \"shop\"\n");
    let part = format!("id = \"{}\"\nname = \"part\"\nparent = \"shop\"\n", id('1'));
    let bolt = format!(
        "id = \"{}\"\nname = \"bolt\"\nparent = \"shop/part\"\n",
        id('2')
    );
    let asks = "[[rule]]\nname = \"own\"\nask = {}\n".to_owned();
    let home = "[[rule]]\nname = \"all\"\nyes = { classes = [\"read\"] }\n".to_owned();
    let snapshot = laid(
        &[
            ("home/inbox.toml", home),
            ("one/.hive/project.toml", shop.clone()),
            ("one/.hive/inbox.toml", asks.clone()),
            ("part/.hive/project.toml", part),
            ("bolt/.hive/project.toml", bolt),
            ("two/.hive/project.toml", shop),
            ("two/.hive/inbox.toml", asks),
        ],
        &["one", "two", "part", "bolt"],
    );
    let spelled = spelled_of(&snapshot);
    assert_eq!(spelled.len(), 3);
    let (all, own) = (&spelled[0], &spelled[1..]);
    assert_eq!(all.rule.holds_in, Reach::Everywhere);
    assert_eq!((all.rule.project, all.checkout.as_deref()), (None, None));
    for (one, checkout) in own.iter().zip(["one", "two"]) {
        assert_eq!(one.checkout.as_deref(), Some(Path::new(checkout)));
        assert!(one.rule.file.contains(checkout), "{}", one.rule.file);
        assert_eq!(one.rule.project, Some(self::shop()));
        assert_eq!(
            held_by(&snapshot, &one.rule),
            ["shop", "shop/part", "shop/part/bolt"],
            "the rule asks in each project under its own, however far down, and the person does not see that. That project could leave it unseen"
        );
    }
    assert_eq!((all.line, own[0].line), (1, 1));
}

/// The registry keeps what a file said last while it does not load. So whether the file of the home
/// reads is asked apart: a rule of a file that does not read answers nothing.
#[test]
fn the_file_of_the_home_reads_where_it_loads_or_is_not_there() {
    let warned = in_projects("\"elsewhere\"");
    assert!(reads(&loaded(None, None)), "a home without the file");
    assert!(reads(&loaded(Some(EXAMPLE), None)));
    assert!(
        reads(&loaded(Some(&warned), None)),
        "a warning keeps no file out"
    );
    assert!(
        reads(&loaded(Some(EXAMPLE), Some("[[rule]]\nname = 1\n"))),
        "a project's own file says nothing of the installation's"
    );

    // What stands before the first load says nothing of the file.
    let kinds = || Kinds::new().with(ProjectKind).with(InboxKind);
    let repository = Root::Repository(Path::new("repo").to_owned());
    for roots in [&[][..], &[repository]] {
        assert!(
            !reads(&load(&kinds(), roots, &Memory::new())),
            "no home is loaded, and its file is taken as one without a rule: every rule lapses at the start of the daemon"
        );
    }

    let memory = Memory::new();
    let home = Path::new("home");
    let at = |seconds: i64| {
        Timestamp::from_unix_millis(1_893_484_800_000 + seconds * 1000).expect("a time")
    };
    memory.write(&home.join("inbox.toml"), EXAMPLE.as_bytes());
    let mut registry = Registry::new(Kinds::new().with(ProjectKind).with(InboxKind), home);
    assert!(reads(&registry.load(&memory, at(0))));
    memory.write(&home.join("inbox.toml"), b"[[rule]]\nname = \"te");
    registry.scan(&memory, at(60)).expect("a change");
    let broken = registry.current();
    assert_eq!(
        declared(&broken).len(),
        3,
        "the registry keeps what the file said"
    );
    assert!(
        !reads(&broken),
        "the file of the home does not load, and its rules are taken as if it did. Say that it does not read, or a rule answers that no file declares any more"
    );
    memory.write(&home.join("inbox.toml"), EXAMPLE.as_bytes());
    registry.scan(&memory, at(120)).expect("a change");
    assert!(reads(&registry.current()));
}

/// A file system one of whose folders cannot be listed, as after a change of rights.
struct Shut(Memory, PathBuf);

impl Files for Shut {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        if folder == self.1 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.0.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.0.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.0.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonical(path)
    }
}

/// Nobody knows every rule while the file of one project does not read, and a file of another kind
/// says nothing of it.
#[test]
fn every_file_that_may_declare_a_rule_reads_or_the_whole_does_not() {
    let broken = "[[rule]]\nname = 1\n";
    let warned = in_projects("\"elsewhere\"");
    assert_eq!(unread(&loaded(None, None)), [], "no file is there");
    assert_eq!(unread(&loaded(Some(&warned), None)), [], "a warning");
    let checkout = |path: &str| LiesIn::Checkout(path.into());
    let kept_for = |path: &str| LiesIn::Kept(path.to_owned());
    for (whose, snapshot, lies_in) in [
        ("the home", loaded(Some(broken), None), LiesIn::Home),
        ("a checkout", loaded(None, Some(broken)), checkout("repo")),
        (
            "a kept project",
            loaded_with(None, None, Some(broken)),
            kept_for("other"),
        ),
    ] {
        let files = unread(&snapshot);
        assert_eq!(
            files.len(),
            1,
            "the file of {whose} does not load: {files:?}"
        );
        assert!(files[0].file.ends_with("inbox.toml"), "{files:?}");
        assert_eq!(files[0].lies_in, lies_in, "the file of {whose}");
    }

    let kinds = Kinds::new().with(ProjectKind).with(InboxKind);
    let home = Path::new("home");
    let kept = home.join("projects").join("other");
    let roots = [Root::Home(home.to_owned())];
    let memory = || {
        let memory = Memory::new();
        memory.write(&home.join("inbox.toml"), EXAMPLE.as_bytes());
        memory.write(&kept.join("project.toml"), b"id = 1\n");
        memory
    };
    let snapshot = load(&kinds, &roots, &memory());
    assert_ne!(said(&snapshot), [], "the file of the project does not load");
    let files = unread(&snapshot);
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(
        files[0].file.ends_with("project.toml"),
        "nobody knows the projects of the rules while the file of one does not load: {files:?}"
    );
    assert_eq!(files[0].lies_in, kept_for("other"));
    for (shut, lies_in) in [
        (kept.clone(), kept_for("other")),
        (home.join("projects"), kept_for("")),
    ] {
        let snapshot = load(&kinds, &roots, &Shut(memory(), shut));
        assert!(reads(&snapshot), "the folder is not the installation's own");
        let files = unread(&snapshot);
        let lie_in: Vec<&LiesIn> = files.iter().map(|one| &one.lies_in).collect();
        assert_eq!(
            lie_in,
            [&lies_in],
            "nobody could list the folder of a project, which may hold rules: {:?}",
            said(&snapshot)
        );
    }
}

/// A file whose limit is wider than one above it loads, so the rules of its project go on answering.
#[test]
fn an_error_of_a_file_that_loads_all_the_same_stops_no_rule() {
    let of = |code| Problem::error("project.toml", 5, 1, code, "x");
    assert!(!stops(&of(Code::WiderLimit)));
    for code in [Code::WrongValue, Code::DuplicateId, Code::Unreadable] {
        assert!(stops(&of(code)), "{code:?}");
    }
    let warned = |code| Problem::warning("project.toml", 5, 1, code, "x");
    assert!(stops(&warned(Code::Unreadable)));
    assert!(!stops(&warned(Code::Elsewhere)));
}

/// A file of another kind declares no rule and no project, so it stops none where it does not load.
#[test]
fn a_file_of_another_kind_that_does_not_load_is_not_named() {
    let kinds = (Kinds::new().with(ProjectKind).with(InboxKind)).with(PricesKind);
    let home = Path::new("home");
    let memory = Memory::new();
    memory.write(&home.join("prices.toml"), b"[[price]\n");
    let snapshot = load(&kinds, &[Root::Home(home.to_owned())], &memory);
    assert_ne!(said(&snapshot), [], "the premise: the file does not load");
    assert_eq!(unread(&snapshot), []);
    assert!(reads(&snapshot));
}

/// A project may lie in the checkout of another one, and one project is kept in the folder of the one
/// above it. What does not read stops the project whose file it is, and not the one around it.
#[test]
fn a_file_that_does_not_read_lies_in_the_innermost_folder_around_it() {
    let kinds = Kinds::new().with(ProjectKind).with(InboxKind);
    let (home, repo) = (Path::new("home"), Path::new("repo"));
    let inner = repo.join("inner");
    let below = home.join("projects").join("shop").join("part");
    let memory = Memory::new();
    for folder in [&inner.join(".hive"), &below] {
        memory.write(&folder.join("project.toml"), b"id = 1\n");
    }
    let of_repo = format!("id = \"{SHOP}\"\nname = \"shop\"\n");
    memory.write(&repo.join(".hive").join("project.toml"), of_repo.as_bytes());
    let root = |folder: &Path| Root::Repository(folder.to_owned());
    for checkouts in [[root(repo), root(&inner)], [root(&inner), root(repo)]] {
        let mut roots = vec![Root::Home(home.to_owned())];
        roots.extend(checkouts);
        let files = unread(&load(&kinds, &roots, &memory));
        let lie_in: Vec<LiesIn> = files.into_iter().map(|one| one.lies_in).collect();
        assert_eq!(
            lie_in,
            [
                LiesIn::Kept("shop/part".to_owned()),
                LiesIn::Checkout(inner.clone())
            ],
        );
    }
}

#[test]
fn the_file_of_a_home_that_cannot_be_listed_does_not_read() {
    let memory = Memory::new();
    memory.write(&Path::new("home").join("inbox.toml"), EXAMPLE.as_bytes());
    let kinds = Kinds::new().with(ProjectKind).with(InboxKind);
    let snapshot = load(
        &kinds,
        &[Root::Home(Path::new("home").to_owned())],
        &Shut(memory, PathBuf::from("home")),
    );
    assert!(declared(&snapshot).is_empty(), "nothing of it was read");
    assert!(
        !reads(&snapshot),
        "nobody could list the folder of the home, and its file is taken as deleted. Say that it does not read, or every rule lapses where a folder is shut for a moment"
    );
}
