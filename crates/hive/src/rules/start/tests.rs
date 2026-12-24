use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::placement::Level;
use hive_core::id::NodeId;
use hive_core::time::Timestamp;
use hive_rules::contract::{Can, Go, RuleList as _, Subject, Through};
use hive_rules::guard::{GuardSettings, answers, unread};
use hive_rules::list::Origin;
use hive_rules::list::asker::Asked;

use super::*;
use crate::rules::making::tests::{ANSWERS, Home, deny, handles, name, runs, taking_answers};
use crate::rules::order::Settings;

/// The bound of an ask in the tests: long enough for a cold thread of the asker on a loaded
/// machine. No rule of the tests hangs.
const WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

/// The ask at `point` of a harness that lets an answer refuse, hold, rewrite and add context.
fn ask_at(point: Point) -> Ask {
    let at = Timestamp::from_unix_millis(2_000).unwrap_or_else(|error| panic!("{error:?}"));
    let node = draw(&SimulatedClock::new(at), &SeededEntropy::new(74))
        .unwrap_or_else(|_| panic!("seeded entropy draws"))
        .id(NodeId::new);
    let mut ask = Ask::new(point, Through::Hook, at, node, Subject::Lifecycle);
    ask.can = Can::new(true, true, true, true);
    ask
}

/// What the asker answers at `point`.
fn go_at(asker: &Asker, point: Point) -> Go {
    match asker.ask(ask_at(point), WITHIN) {
        Asked::Answered(answer) => answer.go,
        unreached @ Asked::Unreached { .. } => {
            panic!("the list answers at {point:?}: {unreached:?}")
        }
    }
}

/// A file whose list is refused: an agent on the call of a tool, beside a rule that stands.
fn refused_file() -> Definitions {
    let mut agent = deny("second-look", &[Point::ToolAboutToRun], Unreachable::Open);
    agent.act = hive_rules::list::defined::Act::Template {
        template: "second-look"
            .parse()
            .unwrap_or_else(|error| panic!("a template's name: {error:?}")),
        runs: Runner::Agent,
        limit: hive_core::time::Duration::from_millis(30_000)
            .unwrap_or_else(|error| panic!("{error:?}")),
    };
    Definitions {
        settings: Settings {
            cache_guard: Some(GuardSettings { large: 100_000 }),
            ..Settings::default()
        },
        rules: vec![
            deny(
                "no-stop-before-tests",
                &[Point::AgentSaysDone],
                Unreachable::Closed,
            ),
            deny("no-rm", &[Point::PermissionRequested], Unreachable::Open),
            agent,
        ],
    }
}

fn held_by_the_rule(go: &Go) -> bool {
    matches!(go, Go::Held { by, reason, item: None } if *by == name(HELD) && reason == HELD_REASON)
}

#[test]
fn a_start_whose_file_makes_a_list_puts_that_list_in_force() {
    let home = Home::new("start-made");
    let definitions = Definitions {
        settings: Settings::default(),
        rules: vec![deny(
            "no-force-push",
            &[Point::ToolAboutToRun],
            Unreachable::Closed,
        )],
    };
    let (asker, started) = start(
        home.path(),
        SanitizerRules::of_this_build(),
        Ok::<_, String>(definitions.clone()),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let Started::Made(in_force) = &started else {
        panic!("the file makes a list: {started:?}");
    };
    assert!(in_force.published.is_ok());
    assert_eq!(
        started.said(),
        None,
        "a start that made its list says nothing"
    );
    let list = asker.in_force();
    assert_eq!(
        list.rules()
            .map(|(rule, _)| rule.name().as_str())
            .collect::<Vec<_>>(),
        vec!["no-force-push", unread::NAME]
    );
    assert_eq!(in_force.table, Table::of(&list, &definitions));
    assert_eq!(table::read(home.path()), Some(in_force.table.clone()));
    assert!(matches!(
        go_at(&asker, Point::ToolAboutToRun),
        Go::Refused { by, .. } if by == name("no-force-push")
    ));
}

/// A refused file whose router advises or enforces holds each call of a tool at the start, where its
/// rule would stand, though no other rule of the file is there. At shadow there is no such rule.
#[test]
fn a_refused_file_with_the_router_holds_the_calls_of_tools_at_the_start() {
    for (router, held) in [
        (None, false),
        (Some(Level::Shadow), false),
        (Some(Level::Advise), true),
        (Some(Level::Enforce), true),
    ] {
        let mut definitions = refused_file();
        definitions.settings = Settings {
            router,
            ..Settings::default()
        };
        for rule in &mut definitions.rules {
            rule.at = vec![Point::PermissionRequested];
        }
        let home = Home::new("start-refused-router");
        let read = Ok::<_, String>(definitions);
        let (asker, started) = start(
            home.path(),
            SanitizerRules::of_this_build(),
            read,
            &handles(),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert!(matches!(started, Started::Held { .. }), "{started:?}");
        let go = go_at(&asker, Point::ToolAboutToRun);
        assert_eq!(held_by_the_rule(&go), held, "{router:?}: {go:?}");
    }
}

#[test]
fn a_start_whose_file_is_refused_holds_what_its_rules_would_decide() {
    let home = Home::new("start-refused");
    let (asker, started) = start(
        home.path(),
        SanitizerRules::of_this_build(),
        Ok::<_, String>(refused_file()),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let Started::Held {
        why,
        points,
        table: published_table,
        published,
    } = &started
    else {
        panic!("the file is refused: {started:?}");
    };
    assert!(
        why.contains("second-look"),
        "the refusal names its rule: {why}"
    );
    assert_eq!(
        points,
        &vec![
            Point::PromptSubmitted,
            Point::ToolAboutToRun,
            Point::PermissionRequested
        ],
        "the points of the rules of the file and of the guard that it switches on, but the end of a turn"
    );
    assert!(published.is_ok());
    let list = asker.in_force();
    assert_eq!(
        list.rules()
            .map(|(rule, from)| (rule.name().as_str().to_owned(), from.clone()))
            .collect::<Vec<_>>(),
        vec![
            (HELD.to_owned(), Origin::BuiltIn),
            (unread::NAME.to_owned(), Origin::BuiltIn),
        ],
        "neither the rules of the file nor the guard that it switches on are in force"
    );
    for &point in Point::ALL {
        let go = go_at(&asker, point);
        if points.contains(&point) {
            assert!(
                held_by_the_rule(&go),
                "{point:?} is asked of the person: {go:?}"
            );
        } else {
            assert_eq!(
                go,
                Go::On,
                "{point:?}, where no rule of the file stands, goes on"
            );
        }
    }
    assert_eq!(published_table, &Table::of(&list, &Definitions::default()));
    assert_eq!(table::read(home.path()).as_ref(), Some(published_table));
    for point in points {
        assert_eq!(
            published_table
                .closed_node
                .iter()
                .find(|(closed, _)| closed == point)
                .map(|(_, rule)| rule.as_str()),
            Some(HELD),
            "the shim holds {point:?} closed while the daemon is not reached"
        );
    }
    let said = started
        .said()
        .unwrap_or_else(|| panic!("the daemon says a refused start"));
    for words in [
        "refused at the start",
        "asked of the person",
        "prompt.before_send, tool.before_call, permission.before_ask;",
        "at agent.says_done and worker.after_stop, where a hook can only refuse, its rules pass",
        why.as_str(),
    ] {
        assert!(said.contains(words), "{words:?} in {said:?}");
    }
}

#[test]
fn a_start_whose_file_does_not_load_holds_every_point_but_the_ends() {
    let home = Home::new("start-unread");
    let (asker, started) = start(
        home.path(),
        SanitizerRules::of_this_build(),
        Err::<Definitions, _>("the file of rules does not load"),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let Started::Held { why, points, .. } = &started else {
        panic!("the file is refused: {started:?}");
    };
    assert_eq!(why, "the file of rules does not load");
    for &point in Point::ALL {
        let go = go_at(&asker, point);
        if ENDS.contains(&point) {
            assert!(!points.contains(&point));
            assert_eq!(
                go,
                Go::On,
                "the end {point:?} is never refused: that would make the agent work on"
            );
        } else {
            assert!(points.contains(&point));
            assert!(
                held_by_the_rule(&go),
                "{point:?} is asked of the person: {go:?}"
            );
        }
    }
    assert!(started.said().is_some());
}

#[test]
fn a_file_whose_rules_stand_only_at_the_ends_holds_nothing() {
    let home = Home::new("start-ends");
    let definitions = Definitions {
        settings: Settings::default(),
        rules: vec![
            deny("same", &[Point::AgentSaysDone], Unreachable::Closed),
            deny("same", &[Point::WorkerStopped], Unreachable::Closed),
        ],
    };
    let (asker, started) = start(
        home.path(),
        SanitizerRules::of_this_build(),
        Ok::<_, String>(definitions),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let Started::Held { points, .. } = &started else {
        panic!("two rules of one name are refused: {started:?}");
    };
    assert_eq!(points, &Vec::<Point>::new());
    assert_eq!(asker.in_force().rules().count(), 0);
    let said = started
        .said()
        .unwrap_or_else(|| panic!("the daemon says a refused start"));
    assert!(said.contains("at no point;"), "{said}");
    assert!(
        said.contains(
            "at agent.says_done and worker.after_stop, where a hook can only refuse, its rules pass"
        ),
        "{said}"
    );
}

#[test]
fn the_first_file_that_makes_a_list_after_a_refused_start_ends_the_hold() {
    let home = Home::new("start-mended");
    let (asker, _) = start(
        home.path(),
        SanitizerRules::of_this_build(),
        Ok::<_, String>(refused_file()),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(held_by_the_rule(&go_at(&asker, Point::ToolAboutToRun)));
    // A scan whose file is refused again leaves the hold in force.
    let again = put_in_force(
        &asker,
        home.path(),
        SanitizerRules::of_this_build(),
        &refused_file(),
        &handles(),
    );
    assert!(again.is_err());
    assert!(held_by_the_rule(&go_at(&asker, Point::ToolAboutToRun)));
    assert_eq!(
        table::read(home.path()).map(|table| table.rules.len()),
        Some(2),
        "the table of the hold stays"
    );
    // The file mended: its list is in force, and nothing is held.
    let mended = Definitions {
        settings: Settings::default(),
        rules: vec![deny(
            "no-rm",
            &[Point::PermissionRequested],
            Unreachable::Open,
        )],
    };
    put_in_force(
        &asker,
        home.path(),
        SanitizerRules::of_this_build(),
        &mended,
        &handles(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(go_at(&asker, Point::ToolAboutToRun), Go::On);
    assert!(matches!(
        go_at(&asker, Point::PermissionRequested),
        Go::Refused { by, .. } if by == name("no-rm")
    ));
    assert!(
        table::read(home.path())
            .is_some_and(|table| table.rules.iter().all(|row| row.name.as_str() != HELD)),
        "the table of the mended list holds no hold"
    );
}

/// The list that holds is a list as any other: it answers as the rule list's contract says, and
/// it is the same list for the same points.
#[test]
fn the_list_that_holds_is_made_for_its_points_alone() {
    let points = [Point::PromptSubmitted, Point::Idle];
    let list = held(SanitizerRules::of_this_build(), &points, &handles())
        .unwrap_or_else(|error| panic!("{error}"));
    for &point in Point::ALL {
        let go = list.answer(&ask_at(point)).go;
        assert_eq!(
            held_by_the_rule(&go),
            points.contains(&point),
            "{point:?}: {go:?}"
        );
    }
    let none = held(SanitizerRules::of_this_build(), &[], &handles())
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(none.rules().count(), 0);
}

/// The rule that keeps the person's answers needs no line of the file, so a refused file takes it
/// from no daemon that takes them, and the call of any other tool is held only where a rule of the
/// file stands at that point.
#[test]
fn a_start_whose_file_is_refused_still_keeps_the_answers_the_persons() {
    let mut elsewhere = deny("second-look", &[Point::PromptSubmitted], Unreachable::Open);
    elsewhere.act = hive_rules::list::defined::Act::Template {
        template: "second-look"
            .parse()
            .unwrap_or_else(|error| panic!("a template's name: {error:?}")),
        runs: Runner::Agent,
        limit: hive_core::time::Duration::from_millis(30_000)
            .unwrap_or_else(|error| panic!("{error:?}")),
    };
    let elsewhere = Definitions {
        settings: Settings::default(),
        rules: vec![elsewhere],
    };
    let unread = || Err("the file of rules does not load".to_owned());
    for (label, read, calls_held) in [
        ("start-answers-elsewhere", Ok(elsewhere), false),
        ("start-answers-refused", Ok(refused_file()), true),
        ("start-answers-unread", unread(), true),
    ] {
        let home = Home::new(label);
        let (asker, started) = start(
            home.path(),
            SanitizerRules::of_this_build(),
            read,
            &taking_answers(),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert!(matches!(started, Started::Held { .. }), "{label}");
        let go = |command: &str| match asker.ask(runs(command), WITHIN) {
            Asked::Answered(answer) => answer.go,
            unreached @ Asked::Unreached { .. } => panic!("{label}: {unreached:?}"),
        };
        let answered = go(ANSWERS);
        assert!(
            matches!(&answered, Go::Refused { by, .. } if *by == name(answers::NAME)),
            "{label}: {answered:?}"
        );
        assert_eq!(held_by_the_rule(&go("ls")), calls_held, "{label}");
    }
}

/// A table that an earlier run of the daemon left in the home is never what the shim reads after
/// a start: the start publishes the table of its own list over it, refused file or not.
#[test]
fn a_start_publishes_its_table_over_the_one_of_an_earlier_run() {
    let earlier = Definitions {
        settings: Settings::default(),
        rules: vec![deny(
            "an-earlier-rule",
            &[Point::AgentSaysDone],
            Unreachable::Closed,
        )],
    };
    let earlier_list =
        crate::rules::making::make(SanitizerRules::of_this_build(), &earlier, &handles())
            .unwrap_or_else(|error| panic!("{error}"));
    let earlier_table = Table::of(&earlier_list, &earlier);
    for (label, read) in [
        ("start-over-refused", Ok::<_, String>(refused_file())),
        (
            "start-over-unread",
            Err("the file of rules does not load".to_owned()),
        ),
        ("start-over-made", Ok(Definitions::default())),
    ] {
        let home = Home::new(label);
        table::publish(home.path(), &earlier_table).unwrap_or_else(|error| panic!("{error}"));
        let (asker, started) = start(
            home.path(),
            SanitizerRules::of_this_build(),
            read,
            &handles(),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let read =
            table::read(home.path()).unwrap_or_else(|| panic!("{label}: a table is published"));
        assert_ne!(
            read, earlier_table,
            "{label}: the earlier run's table is gone"
        );
        assert_eq!(
            read.closed_by(Point::AgentSaysDone, Answered::Node),
            None,
            "{label}: the earlier run's rule closes nothing, at an end that no start holds"
        );
        let published = match &started {
            Started::Made(in_force) => &in_force.table,
            Started::Held { table, .. } => table,
        };
        assert_eq!(
            &read, published,
            "{label}: the table of the start's own list"
        );
        drop(asker);
    }
}
