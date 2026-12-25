//! What a definition file may hold, and how many of its problems are said (layer `integration`), over
//! every kind that the build reads.
//!
//! A file over a bound is a problem of that file, which names it and the number, and gives nothing: no
//! entry of it is left out in silence. What the file said last holds on, a rule that denies above all, and
//! a file that never loaded gives no definition and has an error. A kind that is added to `kinds::every`
//! is held here by its patterns, with no line of its own.

use std::path::{Path, PathBuf};

use hive_core::time::Timestamp;
use hive_registry::file::{FilePath, Memory, Root, Scope};
use hive_registry::kinds::every;
use hive_registry::kinds::rules::{Act, RulesDefinition, RulesKind};
use hive_registry::place::{MOST_ENTRIES, MOST_PATHS};
use hive_registry::problem::{Code, MOST_PROBLEMS, Problem, Severity};
use hive_registry::registry::{Origin, Registry, Snapshot, load};

/// The project file of the checkout of the tests.
const PROJECT: &str = "id = \"019af463-8f9b-7001-8203-040506070809\"\nname = \"app\"\n";

/// A file of rules that denies the call of a tool.
const DENIES: &str =
    "[[rule]]\nname = \"no\"\nat = [\"tool.before_call\"]\ndo = \"deny\"\nreason = \"no\"\n";

/// The home and the checkout of the tests.
fn roots() -> [Root; 2] {
    [
        Root::Home(PathBuf::from("home")),
        Root::Repository(PathBuf::from("app")),
    ]
}

/// The path of a file below its root, from the text of a path.
fn below(path: &str) -> FilePath {
    FilePath::new(path).unwrap_or_else(|| panic!("a path: {path}"))
}

/// Writes a file below its root.
fn write(files: &Memory, root: &Root, path: &str, text: &str) {
    files.write(&below(path).under(&root.folder()), text.as_bytes());
}

/// A text of so many entries under a key that no kind knows, in the format of the file's ending.
fn holding(path: &str, entries: usize) -> String {
    let list = vec!["1"; entries - 1].join(",");
    match path.rsplit_once('.').map(|(_, ending)| ending) {
        Some("toml") => format!("zz = [{list}]\n"),
        Some("yaml") => format!("zz: [{list}]\n"),
        Some("md") => format!("---\nzz: [{list}]\n---\nThe body.\n"),
        _ => panic!("a file of no format: {path}"),
    }
}

/// The problems of one file.
fn of_file(snapshot: &Snapshot, root: &Root, path: &str) -> Vec<Problem> {
    let shown = below(path).under(&root.folder()).display().to_string();
    let problems = snapshot.problems().iter();
    problems.filter(|one| one.file == shown).cloned().collect()
}

/// Whether the problems of a file are the one of a bound: an error of the file as a whole that names the
/// numbers.
fn is_over(problems: &[Problem], numbers: &[usize]) -> bool {
    matches!(problems, [one] if one.code == Code::TooLarge
        && one.severity == Severity::Error
        && (one.line, one.column) == (1, 1)
        && numbers.iter().all(|number| one.message.contains(&number.to_string())))
}

/// A registry of the files, loaded, and what a scan of it gives once a file changed.
struct Scanned {
    registry: Registry,
    files: Memory,
    at: i64,
}

impl Scanned {
    fn new(files: Memory) -> Self {
        let mut registry = Registry::new(every(), Path::new("home"));
        registry.load(&files, Timestamp::MIN);
        registry.add_repository(Path::new("app"), &files);
        Self {
            registry,
            files,
            at: 0,
        }
    }

    /// Writes a file, and gives the snapshot of the scan after it.
    fn write(&mut self, root: &Root, path: &str, text: &str) -> std::sync::Arc<Snapshot> {
        write(&self.files, root, path, text);
        self.at += 3_600_000;
        let at = Timestamp::from_unix_millis(self.at).unwrap_or_else(|_| panic!("a time"));
        self.registry.scan(&self.files, at);
        self.registry.current()
    }
}

#[test]
fn a_file_of_any_kind_over_the_entries_says_so_and_gives_nothing() {
    let kinds = every();
    let built = kinds.names();
    let mut held = Vec::new();
    for (kind, pattern) in kinds.patterns() {
        if !built.contains(&kind) {
            continue;
        }
        let root = match pattern.scope {
            Scope::Installation => &roots()[0],
            Scope::Project => &roots()[1],
        };
        let path = pattern.glob.replace("**", "x").replace('*', "x");
        for (entries, is_in) in [(MOST_ENTRIES, true), (MOST_ENTRIES + 1, false)] {
            let files = Memory::new();
            write(&files, &roots()[1], "project.toml", PROJECT);
            write(&files, root, &path, &holding(&path, entries));
            let snapshot = load(&every(), &roots(), &files);
            let problems = of_file(&snapshot, root, &path);
            let over = is_over(&problems, &[entries, MOST_ENTRIES]);
            assert_eq!(over, !is_in, "{kind}, {entries} entries: {problems:?}");
            assert!(!problems.is_empty(), "{kind}: a key that no kind knows");
            let version = snapshot.version(&Origin::Root(root.clone()), &below(&path));
            assert_eq!(version, None, "{kind}: nothing of the file is read");
        }
        held.push(kind);
    }
    for kind in ["rules", "router", "inbox", "project", "role", "template"] {
        assert!(held.contains(&kind), "{kind}: {held:?}");
    }
}

/// The rules of the installation's file in a snapshot, where it holds any.
fn rules(snapshot: &Snapshot) -> Option<RulesDefinition> {
    let origin = Origin::Root(roots()[0].clone());
    let found = snapshot.find::<RulesKind>(&origin, &below("rules.toml"));
    found.map(|one| one.definition.clone())
}

/// A file of rules that grows past a bound is refused whole, with its own rules and all: the rule that denied
/// stays, and the refusal is an error of the file. Where the file never loaded there is no rule and the same
/// error, by which the daemon holds what the file would decide (`rules/start.rs` of the crate `hive`).
#[test]
fn a_rule_that_denies_is_never_left_out_in_silence() {
    let long = "k".repeat(2_000);
    let list = |count: usize| vec!["1"; count].join(",");
    // The rule stands in front of what is too much, and behind it.
    let over = |much: &str| [format!("{DENIES}{much}"), format!("{much}{DENIES}")];
    let too_large = Some(Code::TooLarge);
    for (texts, code, number) in [
        (
            over(&format!("zz = [{}]\n", list(9_000))),
            too_large,
            MOST_ENTRIES,
        ),
        (
            over(&format!("{long} = [{}]\n", list(1_000))),
            too_large,
            MOST_PATHS,
        ),
        (
            over(&DENIES.repeat(MOST_PROBLEMS + 5)),
            Some(Code::LeftOut),
            MOST_PROBLEMS,
        ),
        (over(&DENIES.repeat(2_000)), too_large, MOST_ENTRIES),
    ] {
        for text in texts {
            let home = &roots()[0];
            let mut scanned = Scanned::new(Memory::new());
            let before = rules(&scanned.write(home, "rules.toml", DENIES));
            let denies = |one: &RulesDefinition| matches!(one.rules[..], [ref rule] if matches!(rule.act, Act::Deny { .. }));
            assert!(before.as_ref().is_some_and(denies), "{before:?}");

            let after = scanned.write(home, "rules.toml", &text);
            assert_eq!(
                rules(&after),
                before,
                "the rule of the last good file holds"
            );
            let first = Scanned::new(Memory::new()).write(home, "rules.toml", &text);
            assert_eq!(rules(&first), None, "no part of the file is read");
            for snapshot in [after, first] {
                let problems = of_file(&snapshot, home, "rules.toml");
                let last = problems
                    .last()
                    .unwrap_or_else(|| panic!("a problem of the file"));
                assert_eq!((Some(last.code), last.severity), (code, Severity::Error));
                assert!(last.message.contains(&number.to_string()), "{last}");
                assert!(problems.len() <= MOST_PROBLEMS + 1, "{}", problems.len());
            }
        }
    }
}

/// A file of a checkout with many mistakes has the first said and the rest counted, and so does one with many
/// tiers that no file dials. What the other files say stands.
#[test]
fn a_file_has_its_first_problems_said_and_the_rest_counted() {
    let rule = |tier: &str, count: usize| {
        let ladder = vec![format!("\"{tier}\""); count].join(",");
        format!(
            "[[rule]]\nname = \"a\"\ntier = \"deep\"\nharness = \"nowhere\"\nladder = [{ladder}]\n"
        )
    };
    let checkout = &roots()[1];
    // The tier of the rule itself has no dial either.
    for (tier, code, own) in [("huge", Code::UnknownTier, 0), ("bulk", Code::NoDial, 1)] {
        for (count, left_out) in [(MOST_PROBLEMS - 1, 0), (MOST_PROBLEMS + 20, 1)] {
            let files = Memory::new();
            write(&files, checkout, "project.toml", PROJECT);
            write(&files, checkout, "router.toml", &rule(tier, count));
            let snapshot = load(&every(), &roots(), &files);
            let problems = of_file(&snapshot, checkout, "router.toml");
            let said = |code| problems.iter().filter(|one| one.code == code).count();
            assert_eq!(
                said(code),
                (count + own).min(MOST_PROBLEMS),
                "{tier}: {count}"
            );
            assert_eq!(said(Code::LeftOut), left_out, "{tier}: {count}");
            assert_eq!(problems.len(), said(code) + left_out, "{tier}: {count}");
            assert_eq!(
                snapshot.problems().len(),
                problems.len(),
                "of this file alone"
            );
        }
    }
}
