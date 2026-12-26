//! A file of rules over a bound of a definition file never lets pass in silence what its rules deny: from
//! the file in the home, through the registry and the reader of the rules, to the list that the daemon has
//! in force.
//!
//! A daemon that starts with such a file has no list before it, so it holds what the file would decide, and
//! says why with the file and the number. One that runs keeps the list of the last file that loaded.

use std::sync::Arc;
use std::time::Duration;

use hive::rules::daemon::Rules;
use hive::rules::file::{FILE, of_snapshot};
use hive::rules::making::NoProfiles;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::NodeId;
use hive_core::time::Timestamp;
use hive_registry::file::{MOST_FILES, Memory};
use hive_registry::kinds::every;
use hive_registry::place::MOST_ENTRIES;
use hive_registry::registry::Registry;
use hive_rules::contract::{Ask, Can, Go, Point, Subject, Through};
use hive_rules::list::asker::Asked;
use hive_testkit::runner::home::Home;

/// A rule that denies the call of a tool.
const DENIES: &str =
    "[[rule]]\nname = \"no\"\nat = [\"tool.before_call\"]\ndo = \"deny\"\nreason = \"no\"\n";

/// The bound of an ask, long enough for a cold thread on a loaded machine. No rule of the test hangs.
const WITHIN: Duration = Duration::from_secs(5);

/// What the list in force says of the call of a tool.
fn at_a_call(rules: &Rules) -> Go {
    let at = Timestamp::from_unix_millis(2_000).expect("a time");
    let drawn = draw(&SimulatedClock::new(at), &SeededEntropy::new(28)).expect("an id is drawn");
    let node = drawn.id(NodeId::new);
    let mut ask = Ask::new(
        Point::ToolAboutToRun,
        Through::Hook,
        at,
        node,
        Subject::Lifecycle,
    );
    ask.can = Can::new(true, true, true, true);
    match rules.asker().ask(ask, WITHIN) {
        Asked::Answered(answer) => answer.go,
        unreached @ Asked::Unreached { .. } => panic!("the list answers: {unreached:?}"),
    }
}

/// The file with more entries than a definition holds behind its rule.
fn over() -> String {
    let list = vec!["1"; MOST_ENTRIES].join(",");
    format!("{DENIES}zz = [{list}]\n")
}

/// Whether what the daemon says names the file and the bound.
fn names_the_bound(said: &[String]) -> bool {
    let said = said.join("\n");
    said.contains(FILE) && said.contains(&MOST_ENTRIES.to_string())
}

#[test]
fn a_start_with_a_file_over_a_bound_holds_what_it_would_deny_and_says_so() {
    let home = Home::new("rules-too-large-start").expect("a home of the test");
    let files = Memory::new();
    files.write(&home.folder().join(FILE), over().as_bytes());
    let mut registry = Registry::new(every(), home.folder());
    let snapshot = registry.load(&files, Timestamp::MIN);
    let read = of_snapshot(&snapshot, home.folder());
    let (rules, said) = Rules::start(home.folder(), read, Arc::new(NoProfiles), false)
        .unwrap_or_else(|why| panic!("the asker does not start: {why}"));
    assert!(names_the_bound(&said), "{said:?}");
    let go = at_a_call(&rules);
    assert!(matches!(go, Go::Held { .. }), "{go:?}");
}

/// The walk of the home ends at a number of files. The file of rules is taken before all others, so the rule
/// that denies is in force from the start, however many files stand in a folder whose name comes first.
#[test]
fn a_rule_that_denies_is_in_force_however_many_files_stand_beside_its_own() {
    let home = Home::new("rules-too-large-beside").expect("a home of the test");
    let files = Memory::new();
    files.write(&home.folder().join(FILE), DENIES.as_bytes());
    for n in 0..MOST_FILES + 10 {
        let role = home.folder().join("roles").join(format!("r{n}.md"));
        files.write(&role, b"---\ndescription: one\n---\nThe body.\n");
    }
    let mut registry = Registry::new(every(), home.folder());
    let snapshot = registry.load(&files, Timestamp::MIN);
    let read = of_snapshot(&snapshot, home.folder());
    let (rules, said) = Rules::start(home.folder(), read, Arc::new(NoProfiles), false)
        .unwrap_or_else(|why| panic!("the asker does not start: {why}"));
    assert_eq!(said, Vec::<String>::new());
    let go = at_a_call(&rules);
    assert!(
        matches!(&go, Go::Refused { by, .. } if by.as_str() == "no"),
        "{go:?}"
    );
}

#[test]
fn a_file_that_grows_over_a_bound_leaves_the_rule_that_denies_in_force() {
    let home = Home::new("rules-too-large-later").expect("a home of the test");
    let files = Memory::new();
    let write = |text: &str| files.write(&home.folder().join(FILE), text.as_bytes());
    write(DENIES);
    let mut registry = Registry::new(every(), home.folder());
    let snapshot = registry.load(&files, Timestamp::MIN);
    let read = |snapshot| of_snapshot(snapshot, home.folder());
    let (rules, said) = Rules::start(home.folder(), read(&snapshot), Arc::new(NoProfiles), false)
        .unwrap_or_else(|why| panic!("the asker does not start: {why}"));
    assert_eq!(said, Vec::<String>::new());
    let denied = |go: &Go| matches!(go, Go::Refused { by, .. } if by.as_str() == "no");
    assert!(denied(&at_a_call(&rules)));

    write(&over());
    let at = Timestamp::from_unix_millis(3_600_000).expect("a time");
    let changed = registry.scan(&files, at).expect("the scan sees the file");
    rules.take(read(&changed.snapshot));
    let go = at_a_call(&rules);
    assert!(denied(&go), "{go:?}");
    // The daemon says how many problems the files have, and this one names the file and the bound.
    let problems = changed.snapshot.problems().iter();
    let said: Vec<String> = problems.map(ToString::to_string).collect();
    assert!(names_the_bound(&said), "{said:?}");
}
