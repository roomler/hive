use std::fs;
use std::sync::Arc;

use hive_adapter::HarnessVersion;
use hive_core::clock::{Clock as _, SimulatedClock};
use hive_core::event::placement::Level;
use hive_core::time::Timestamp;
use hive_rules::contract::{Ask, Go, Rule, Runner, SanitizerRules, Unreachable, Verdict};
use hive_rules::list::asker::ASK_MOST;
use hive_rules::list::defined::Defined;
use hive_rules::list::{Ordered, unreached_reason};

use super::*;
use crate::cli::hook::Around;
use crate::daemon::ruled::{Due, Since};
use crate::rules::making::tests::{Home, deny, handles, name};
use crate::rules::making::{Definitions, make};

/// Every way an answer at a point may be let: nothing, each one alone, and all.
const CANS: [Can; 6] = [
    Can::new(false, false, false, false),
    Can::new(true, false, false, false),
    Can::new(false, true, false, false),
    Can::new(false, false, true, false),
    Can::new(false, false, false, true),
    Can::new(true, true, true, true),
];

/// Two rules that close the call of a tool, in this order, and one that leaves the prompt open.
fn closing() -> Definitions {
    Definitions {
        settings: crate::rules::order::Settings::default(),
        rules: vec![
            deny("no-secrets", &[Point::PromptSubmitted], Unreachable::Open),
            deny(
                "no-force-push",
                &[Point::ToolAboutToRun, Point::PermissionRequested],
                Unreachable::Closed,
            ),
            deny("no-rm", &[Point::ToolAboutToRun], Unreachable::Closed),
        ],
    }
}

#[test]
fn with_no_table_every_point_fails_open() {
    let home = Home::new("fallback-none");
    for &point in Point::ALL {
        assert_eq!(fallback(home.path(), point), Fallback::Open, "{point:?}");
    }
    let list = make(SanitizerRules::of_this_build(), &closing(), &handles())
        .unwrap_or_else(|error| panic!("{error}"));
    table::publish(home.path(), &Table::of(&list, &closing()))
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        fallback(home.path(), Point::ToolAboutToRun),
        Fallback::Closed(name("no-force-push"))
    );
    // A table that does not read is no table: the daemon's word is gone with it.
    fs::write(
        table::path(home.path()),
        b"{\"format\":1,\"closed\":{\"node\":{\"tool.before_call\":\"no-force-push\"}}}",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    for &point in Point::ALL {
        assert_eq!(
            fallback(home.path(), point),
            Fallback::Open,
            "{point:?} by a table that does not read"
        );
    }
    for &point in Point::ALL {
        for can in CANS {
            assert_eq!(Fallback::Open.answer(point, can), Answer::go_on());
        }
    }
}

#[test]
fn a_closed_point_of_the_table_gives_the_refusal_of_its_first_closed_rule() {
    let home = Home::new("fallback-closed");
    let list = make(SanitizerRules::of_this_build(), &closing(), &handles())
        .unwrap_or_else(|error| panic!("{error}"));
    table::publish(home.path(), &Table::of(&list, &closing()))
        .unwrap_or_else(|error| panic!("{error}"));
    let first = fallback(home.path(), Point::ToolAboutToRun);
    assert_eq!(first, Fallback::Closed(name("no-force-push")));
    assert_eq!(
        fallback(home.path(), Point::PromptSubmitted),
        Fallback::Open,
        "a rule that fails open closes nothing"
    );
    let answer = first.answer(Point::ToolAboutToRun, Can::new(true, true, true, true));
    assert_eq!(
        answer.go,
        Go::Refused {
            by: name("no-force-push"),
            reason: unreached_reason(&name("no-force-push")),
        }
    );
    assert!(
        answer.rewritten.is_none() && answer.context.is_empty() && answer.matched.is_empty(),
        "the refusal adds nothing else"
    );
    assert_eq!(
        first.answer(Point::ToolAboutToRun, Can::new(false, true, true, true)),
        Answer::go_on(),
        "where the point cannot refuse, the shim's answer goes on"
    );
}

/// The shim answers a point as the daemon's asker answers it where the list cannot be reached:
/// by the same rule, with the same reason, for every point and every way the harness lets an
/// answer there, for a list of the file's rules alone and for one with a rule built in that is
/// answered on the node.
#[test]
fn the_shim_answers_by_the_table_as_the_asker_answers_an_unreached_list() {
    let made = make(SanitizerRules::of_this_build(), &closing(), &handles())
        .unwrap_or_else(|error| panic!("{error}"));
    shim_answers_as_the_asker(&Home::new("fallback-asker"), &made);
    shim_answers_as_the_asker(&Home::new("fallback-asker-node"), &with_a_node_rule());
}

fn shim_answers_as_the_asker(home: &Home, list: &Ordered) {
    table::publish(home.path(), &Table::of(list, &closing()))
        .unwrap_or_else(|error| panic!("{error}"));
    for &point in Point::ALL {
        for can in CANS {
            assert_eq!(
                fallback(home.path(), point).answer(point, can),
                list.unreachables()
                    .answer(point, Answered::Node, can.and(point.most()).refuse),
                "{point:?} where the harness lets {can:?}"
            );
        }
    }
}

/// A rule built in, answered on the node, that fails closed on the call of a tool and on its
/// result, and refuses nothing when it is asked.
struct OnTheNode(RuleName);

impl Rule for OnTheNode {
    fn name(&self) -> &RuleName {
        &self.0
    }
    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun, Point::ToolResultBack]
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Closed
    }
    fn answered(&self) -> Answered {
        Answered::Node
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        None
    }
}

/// The list of [`OnTheNode`] before the rules of [`closing`].
fn with_a_node_rule() -> Ordered {
    let file = closing()
        .rules
        .into_iter()
        .map(|definition| {
            Arc::new(Defined::new(definition).unwrap_or_else(|error| panic!("{error:?}")))
                as Arc<dyn Rule>
        })
        .collect();
    Ordered::of(
        SanitizerRules::of_this_build(),
        vec![Arc::new(OnTheNode(name("on-the-node")))],
        file,
    )
    .unwrap_or_else(|error| panic!("the list is made: {error}"))
}

/// The daemon is lost with the node, so a rule answered there closes its points for the shim,
/// though it is lost with the home on none of them.
#[test]
fn a_rule_answered_on_the_node_that_fails_closed_closes_its_points_for_the_shim() {
    let home = Home::new("fallback-node");
    let list = with_a_node_rule();
    let table = Table::of(&list, &closing());
    assert_eq!(
        table.closed_by(Point::ToolResultBack, Answered::Home),
        None,
        "the rule is answered on the node, so it closes nothing where the home is lost"
    );
    table::publish(home.path(), &table).unwrap_or_else(|error| panic!("{error}"));
    for point in [Point::ToolAboutToRun, Point::ToolResultBack] {
        assert_eq!(
            fallback(home.path(), point),
            Fallback::Closed(name("on-the-node")),
            "{point:?}"
        );
    }
}

/// Where nobody can be asked of a call that starts workers, the router refuses it at enforce, and the rule that
/// closes the point does so at each level. No other call is closed by the router.
#[test]
fn a_call_that_starts_workers_is_closed_by_the_router_where_no_rule_closes_its_point() {
    let home = Home::new("fallback-workers");
    let at = Point::ToolAboutToRun;
    assert_eq!(fallback_of_workers(home.path(), at), Fallback::Open);
    for level in [None, Some(Level::Advise), Some(Level::Enforce)] {
        for closes in [false, true] {
            let mut definitions = closing();
            definitions.settings.router = level;
            if !closes {
                definitions.rules.truncate(1);
            }
            let list = make(SanitizerRules::of_this_build(), &definitions, &handles())
                .unwrap_or_else(|error| panic!("{error}"));
            table::publish(home.path(), &Table::of(&list, &definitions))
                .unwrap_or_else(|error| panic!("{error}"));
            let of_the_point = fallback(home.path(), at);
            let expected = if closes {
                Fallback::Closed(name("no-force-push"))
            } else {
                Fallback::Open
            };
            assert_eq!(of_the_point, expected, "{level:?}, {closes}");
            let of_workers = match level {
                Some(Level::Enforce) if !closes => Fallback::Closed(name("router")),
                _ => expected,
            };
            assert_eq!(
                fallback_of_workers(home.path(), at),
                of_workers,
                "{level:?}, {closes}"
            );
        }
    }
}

/// The wait at a closed point holds an answer that comes a second after the call: the daemon still asks the rules
/// by then and gives what they say, and the shim still waits. Past the wait neither does, so a daemon that
/// hangs costs a call that long and no longer.
#[test]
fn an_answer_that_comes_after_a_second_is_taken_and_a_daemon_that_hangs_costs_two() {
    let began = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let after = |ms: u64| {
        let clock = SimulatedClock::new(began);
        clock.advance(hive_core::time::Duration::from_millis(ms).expect("a duration"));
        clock
    };
    let since = Since {
        at: began,
        most: ASK_MOST,
    };
    let due = Due::of(since, "claude-code", (Point::ToolAboutToRun, false), true);
    let now = after(1_000).now();
    assert!(!due.is_late(now), "a second after the call");
    assert_eq!(due.asks_within(now, ASK_MOST), ASK_MOST, "a whole ask");
    assert!(!due.is_over(after(1_999).now()));
    assert!(due.is_over(after(2_000).now()));

    let launch = Around {
        made: Some(began),
        stated: HarnessVersion::from_reported("2.1.354").ok(),
        ..Around::here("claude-code", &[])
    };
    let call = br#"{"hook_event_name":"PreToolUse","session_id":"one","tool_name":"Bash"}"#;
    let waits = |start: u64| launch.waits_for("claude-code", call, &after(start)).1;
    assert_eq!(waits(0), Duration::from_secs(2));
    assert_eq!(
        waits(2_490),
        Duration::from_secs(2),
        "the slowest start that was measured"
    );
}
