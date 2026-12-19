use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_core::id::SessionId;
use hive_core::name::{RuleName, TemplateName};
use hive_core::time::{Duration, Timestamp};
use hive_rules::contract::{Answered, ListError, Point, Runner, Unreachable, Wait};
use hive_rules::guard::{self, CacheClocks, CacheNow, GuardSettings};
use hive_rules::list::Origin;
use hive_rules::list::asker::Asker;
use hive_rules::list::defined::{Act, Definition, When};

use super::*;

/// A home of its own for a test, new and empty, a folder of its own in the folder of temporary
/// files, removed whole at its end.
pub(in crate::rules) struct Home(PathBuf);

impl Home {
    pub(in crate::rules) fn new(name: &str) -> Self {
        let home =
            std::env::temp_dir().join(format!("hive-rules-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap_or_else(|error| panic!("the home of the test: {error}"));
        Self(home)
    }

    pub(in crate::rules) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The caches of no session: Hive knows nothing of any.
pub(in crate::rules) struct NoCaches;

impl CacheClocks for NoCaches {
    fn at(&self, _: SessionId, _: Timestamp) -> Option<CacheNow> {
        None
    }
}

pub(in crate::rules) fn handles() -> Handles {
    Handles {
        caches: Arc::new(NoCaches),
    }
}

pub(in crate::rules) fn name(text: &str) -> RuleName {
    text.parse()
        .unwrap_or_else(|error| panic!("{text} is a name: {error:?}"))
}

/// A rule of the file on `at` that refuses with a reason.
pub(in crate::rules) fn deny(rule: &str, at: &[Point], unreachable: Unreachable) -> Definition {
    Definition {
        name: name(rule),
        at: at.to_vec(),
        when: When::default(),
        act: Act::Deny {
            reason: "not here".to_owned(),
        },
        unreachable,
        reports: false,
    }
}

/// A rule of the file on `at` that runs a template of `runs`.
fn template(rule: &str, at: Point, runs: Runner) -> Definition {
    Definition {
        name: name(rule),
        at: vec![at],
        when: When::default(),
        act: Act::Template {
            template: "second-look"
                .parse::<TemplateName>()
                .unwrap_or_else(|error| panic!("a template's name: {error:?}")),
            runs,
            limit: Duration::from_millis(30_000).unwrap_or_else(|error| panic!("{error:?}")),
        },
        unreachable: Unreachable::Open,
        reports: false,
    }
}

fn names(list: &Ordered) -> Vec<(String, Origin)> {
    list.rules()
        .map(|(rule, from)| (rule.name().as_str().to_owned(), from.clone()))
        .collect()
}

#[test]
fn no_file_makes_a_list_that_fails_open_everywhere() {
    let list = make(
        SanitizerRules::of_this_build(),
        &Definitions::default(),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("no file makes a list: {error}"));
    assert_eq!(
        names(&list),
        Vec::new(),
        "no file switches on no built-in rule and adds no rule of its own"
    );
    for &point in Point::ALL {
        for lost in [Answered::Node, Answered::Home] {
            assert_eq!(
                list.unreachables().closed_by(point, lost),
                None,
                "{point:?} fails open when {lost:?} is lost"
            );
        }
    }
    let table = Table::of(&list, &Definitions::default());
    assert!(table.closed_node.is_empty() && table.closed_home.is_empty());
}

/// The sanitizer's rules of this build are none, and a crate outside `hive-rules` cannot make one,
/// so that they stand first is held there, by the list's own tests and `the_sanitizer_rules_come_first`
/// of its suite. [`make`] hands them to `Ordered::of` as its first group.
#[test]
fn the_built_in_rules_stand_before_the_rules_of_the_file() {
    let definitions = Definitions {
        settings: Settings {
            cache_guard: Some(GuardSettings { large: 100_000 }),
        },
        rules: vec![
            deny(
                "no-force-push",
                &[Point::ToolAboutToRun],
                Unreachable::Closed,
            ),
            deny("no-secrets", &[Point::PromptSubmitted], Unreachable::Open),
        ],
    };
    let list = make(SanitizerRules::of_this_build(), &definitions, &handles())
        .unwrap_or_else(|error| panic!("the list is made: {error}"));
    assert_eq!(
        names(&list),
        vec![
            (guard::NAME.to_owned(), Origin::BuiltIn),
            ("no-force-push".to_owned(), Origin::File),
            ("no-secrets".to_owned(), Origin::File),
        ]
    );
    assert_eq!(
        list.unreachables()
            .closed_by(Point::ToolAboutToRun, Answered::Node),
        Some(&name("no-force-push"))
    );
}

#[test]
fn a_definition_that_puts_an_agent_on_a_hot_point_is_refused_by_name() {
    for &point in Point::ALL {
        let made = make(
            SanitizerRules::of_this_build(),
            &Definitions {
                settings: Settings::default(),
                rules: vec![template("second-look", point, Runner::Agent)],
            },
            &handles(),
        );
        if point.wait() == Wait::Minutes {
            assert!(made.is_ok(), "an agent stands on {point:?}");
            continue;
        }
        let refused = Refused::List(ListError::MayNotRun {
            rule: name("second-look"),
            point,
            runs: Runner::Agent,
        });
        match made {
            Err(error) => {
                assert_eq!(error, refused, "an agent on {point:?}");
                assert!(
                    error.to_string().contains("second-look"),
                    "the refusal names the rule: {error}"
                );
            }
            Ok(_) => panic!("an agent on {point:?} is refused"),
        }
    }
}

#[test]
fn a_definition_that_makes_no_rule_is_refused_by_name() {
    let mut empty = deny("empty-pattern", &[Point::ToolAboutToRun], Unreachable::Open);
    empty.when.tool = vec![String::new()];
    let as_code = template("as-code", Point::RunEnded, Runner::Code);
    let twice = vec![
        deny("twice", &[Point::ToolAboutToRun], Unreachable::Open),
        deny("twice", &[Point::PromptSubmitted], Unreachable::Open),
    ];
    for (rules, rule) in [
        (vec![empty], "empty-pattern"),
        (vec![as_code], "as-code"),
        (twice, "twice"),
    ] {
        let refused = make(
            SanitizerRules::of_this_build(),
            &Definitions {
                settings: Settings::default(),
                rules,
            },
            &handles(),
        )
        .err()
        .unwrap_or_else(|| panic!("{rule} is refused"));
        assert!(
            refused.to_string().contains(rule),
            "the refusal names the rule {rule}: {refused}"
        );
    }
}

#[test]
fn a_refused_list_leaves_the_last_good_list_in_force() {
    let home = Home::new("refused");
    let first = make(
        SanitizerRules::of_this_build(),
        &Definitions::default(),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let asker = Asker::start(first).unwrap_or_else(|error| panic!("the asker starts: {error}"));
    let good = Definitions {
        settings: Settings::default(),
        rules: vec![deny(
            "no-force-push",
            &[Point::ToolAboutToRun],
            Unreachable::Closed,
        )],
    };
    let in_force = put_in_force(
        &asker,
        home.path(),
        SanitizerRules::of_this_build(),
        &good,
        &handles(),
    )
    .unwrap_or_else(|error| panic!("the good list is put in force: {error}"));
    assert!(in_force.published.is_ok(), "{:?}", in_force.published);
    assert_eq!(table::read(home.path()), Some(in_force.table.clone()));

    // The refused file holds a rule that stands, and the rule that is refused: a list that
    // dropped the refused rule and kept the other would put the rule that stands in force.
    let bad = Definitions {
        settings: Settings::default(),
        rules: vec![
            deny("no-secrets", &[Point::PromptSubmitted], Unreachable::Closed),
            template("second-look", Point::ToolAboutToRun, Runner::Agent),
        ],
    };
    assert!(
        put_in_force(
            &asker,
            home.path(),
            SanitizerRules::of_this_build(),
            &bad,
            &handles(),
        )
        .is_err(),
        "an agent on a hot point is refused"
    );
    assert_eq!(
        names(&asker.in_force()),
        vec![("no-force-push".to_owned(), Origin::File)],
        "the good list stays in force"
    );
    assert_eq!(
        asker
            .unreachables()
            .closed_by(Point::ToolAboutToRun, Answered::Node),
        Some(&name("no-force-push")),
        "and so does what its points do when it cannot be asked"
    );
    assert_eq!(
        table::read(home.path()),
        Some(in_force.table),
        "and the table of the good list stays published"
    );
}
