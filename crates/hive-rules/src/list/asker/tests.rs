//! The asker: a rule that panics or takes too long gives the answer of a list that cannot be
//! reached, and a replaced list answers the asks after it.

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use hive_core::id::{NodeId, RANDOM_BYTES};
use hive_core::name::RuleName;
use hive_core::time::Timestamp;

use super::{Asked, Asker, Unreached};
use crate::contract::{
    Action, Answer, Answered, Ask, Can, Go, Point, Rule, Runner, SanitizerRules, Subject, Through,
    Typed, Unreachable, Verdict,
};
use crate::list::{Ordered, unreached_reason};

/// A bound that no answer of these tests comes near, so that only a rule that waits passes it.
const AMPLE: Duration = Duration::from_secs(60);

/// What a rule of these tests does when it is asked.
enum Does {
    /// Gives no verdict.
    Nothing,
    /// Refuses.
    Deny,
    /// Panics.
    Panic,
    /// Waits until the test lets it go, then gives no verdict.
    Wait(Mutex<mpsc::Receiver<()>>),
    /// Refuses, and says where the text of the ask lies in the memory.
    TellWhere,
}

struct Toy {
    name: RuleName,
    points: Vec<Point>,
    unreachable: Unreachable,
    answered: Answered,
    does: Does,
}

impl Rule for Toy {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &self.points
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        self.unreachable
    }
    fn answered(&self) -> Answered {
        self.answered
    }
    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        match &self.does {
            Does::Nothing => None,
            Does::Deny => Some(Verdict::Act(Action::Deny {
                reason: format!("{} says no", self.name),
            })),
            Does::TellWhere => Some(Verdict::Act(Action::Deny {
                reason: where_it_lies(ask),
            })),
            Does::Panic => panic!("the rule {} panics on purpose", self.name),
            Does::Wait(go) => {
                let _ = go
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .recv();
                None
            }
        }
    }
}

/// Where the text of a prompt lies in the memory.
fn where_it_lies(ask: &Ask) -> String {
    match &ask.subject {
        Subject::Prompt { text, .. } => format!("{:p}", text.as_ptr()),
        _ => panic!("no prompt"),
    }
}

fn named(text: &str) -> RuleName {
    text.parse()
        .unwrap_or_else(|error| panic!("{text} is a name: {error:?}"))
}

fn toy(name: &str, unreachable: Unreachable, does: Does) -> Arc<dyn Rule> {
    Arc::new(Toy {
        name: named(name),
        points: vec![Point::ToolAboutToRun],
        unreachable,
        answered: Answered::Home,
        does,
    })
}

fn list(rules: Vec<Arc<dyn Rule>>) -> Ordered {
    Ordered::of(SanitizerRules::of_this_build(), Vec::new(), rules)
        .unwrap_or_else(|error| panic!("the list is made: {error}"))
}

fn asker(rules: Vec<Arc<dyn Rule>>) -> Asker {
    Asker::start(list(rules)).unwrap_or_else(|error| panic!("the thread starts: {error}"))
}

fn ask(point: Point, can_refuse: bool) -> Ask {
    let at =
        Timestamp::from_unix_millis(1_700_000_000_000).unwrap_or_else(|error| panic!("{error:?}"));
    let mut ask = Ask::new(
        point,
        Through::Hook,
        at,
        NodeId::new(at, [5; RANDOM_BYTES]),
        Subject::Lifecycle,
    );
    ask.can = Can::new(can_refuse, false, false, false);
    ask
}

/// The answer of a list that cannot be reached, at a point that a rule of this name closes.
fn refused_by(rule: &str) -> Answer {
    Answer {
        go: Go::Refused {
            by: named(rule),
            reason: unreached_reason(&named(rule)),
        },
        ..Answer::go_on()
    }
}

/// The text of an ask is not copied on its way to the rules: that of a long result would take the time that the ask
/// has.
#[test]
fn the_rules_are_given_the_ask_itself() {
    let asker = asker(vec![toy("tells", Unreachable::Open, Does::TellWhere)]);
    let mut ask = ask(Point::ToolAboutToRun, true);
    ask.subject = Subject::Prompt {
        text: "a".repeat(100),
        typed: Typed::Person,
    };
    let lies = where_it_lies(&ask);
    let answer = asker.ask(ask, AMPLE);
    assert_eq!(
        answer.answer().go,
        Go::Refused {
            by: named("tells"),
            reason: lies
        }
    );
}

#[test]
fn a_rule_that_panics_gives_the_answer_of_an_unreached_list() {
    let asker = asker(vec![
        toy("closes", Unreachable::Closed, Does::Nothing),
        toy("panics", Unreachable::Open, Does::Panic),
    ]);
    assert_eq!(
        asker.ask(ask(Point::ToolAboutToRun, true), AMPLE),
        Asked::Unreached {
            why: Unreached::Panicked,
            answer: refused_by("closes"),
        }
    );
    assert_eq!(
        asker.ask(ask(Point::ToolAboutToRun, false), AMPLE),
        Asked::Unreached {
            why: Unreached::Panicked,
            answer: Answer::go_on(),
        },
        "a point that cannot refuse goes on"
    );
    assert_eq!(asker.last_asked(), Some(named("panics")));
    assert_eq!(
        asker.ask(ask(Point::Idle, true), AMPLE),
        Asked::Answered(Answer::go_on()),
        "the thread lives on after a panic, and answers the next ask"
    );
    assert_eq!(asker.last_asked(), None, "no rule stands at the point");
}

#[test]
fn a_rule_that_takes_too_long_gives_the_answer_of_an_unreached_list() {
    let (go, wait) = mpsc::channel();
    let asker = asker(vec![
        toy("closes", Unreachable::Closed, Does::Nothing),
        toy("waits", Unreachable::Open, Does::Wait(Mutex::new(wait))),
    ]);
    assert_eq!(
        asker.ask(ask(Point::ToolAboutToRun, true), Duration::from_millis(1)),
        Asked::Unreached {
            why: Unreached::TooLong,
            answer: refused_by("closes"),
        }
    );
    // Until the rule returns, every ask is answered at once as unreached, and waits for nothing:
    // the ample bound would hold the test for a minute if it waited.
    for point in [Point::ToolAboutToRun, Point::Idle] {
        let answer = if point == Point::ToolAboutToRun {
            refused_by("closes")
        } else {
            Answer::go_on()
        };
        assert_eq!(
            asker.ask(ask(point, true), AMPLE),
            Asked::Unreached {
                why: Unreached::Busy,
                answer,
            },
            "{point:?}"
        );
    }
    go.send(())
        .unwrap_or_else(|error| panic!("the rule waits: {error}"));
    asker.settle();
    assert_eq!(
        asker.last_asked(),
        Some(named("waits")),
        "the rule that held it"
    );
    assert_eq!(
        asker.ask(ask(Point::Idle, true), AMPLE),
        Asked::Answered(Answer::go_on()),
        "the thread is free once the rule returns"
    );
}

#[test]
fn a_replaced_list_answers_every_later_ask() {
    let asker = asker(vec![toy("first", Unreachable::Closed, Does::Deny)]);
    let refused = |asked: Asked| match asked.answer().go.clone() {
        Go::Refused { by, .. } => by,
        other => panic!("a refusal, not {other:?}"),
    };
    assert_eq!(
        refused(asker.ask(ask(Point::ToolAboutToRun, true), AMPLE)),
        named("first")
    );
    asker.replace(list(vec![toy("second", Unreachable::Closed, Does::Deny)]));
    for _ in 0..3 {
        assert_eq!(
            refused(asker.ask(ask(Point::ToolAboutToRun, true), AMPLE)),
            named("second")
        );
    }
    let names: Vec<RuleName> = asker
        .in_force()
        .rules()
        .map(|(rule, _)| rule.name().clone())
        .collect();
    assert_eq!(names, [named("second")]);
    assert_eq!(
        asker
            .unreachables()
            .closed_by(Point::ToolAboutToRun, Answered::Node),
        Some(&named("second"))
    );
}

#[test]
fn no_profile_of_the_build_aborts_on_a_panic() {
    // The asker catches a rule's panic by unwinding. A profile that aborts on a panic would end
    // the daemon at a rule's panic instead.
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let text = std::fs::read_to_string(&manifest)
        .unwrap_or_else(|error| panic!("{}: {error}", manifest.display()));
    assert!(
        text.contains("[workspace]"),
        "the manifest of the Cargo workspace"
    );
    for line in text.lines() {
        let line: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            !line.starts_with("panic="),
            "the manifest of the Cargo workspace sets {line}: the asker of the rules needs a panic to unwind"
        );
    }
}

/// An unreached ask is answered as one whose node cannot be reached, so a closed rule of the
/// sanitizer, which is answered on the node, refuses it.
#[test]
fn an_unreached_ask_counts_the_closed_rules_answered_on_the_node() {
    let sanitizer = SanitizerRules::new(vec![Arc::new(Toy {
        name: named("node-closes"),
        points: vec![Point::ToolAboutToRun],
        unreachable: Unreachable::Closed,
        answered: Answered::Node,
        does: Does::Nothing,
    })])
    .unwrap_or_else(|error| panic!("the rules of the sanitizer: {error}"));
    let list = Ordered::of(
        sanitizer,
        Vec::new(),
        vec![toy("panics", Unreachable::Open, Does::Panic)],
    )
    .unwrap_or_else(|error| panic!("the list is made: {error}"));
    let asker = Asker::start(list).unwrap_or_else(|error| panic!("the thread starts: {error}"));
    assert_eq!(
        asker.ask(ask(Point::ToolAboutToRun, true), AMPLE),
        Asked::Unreached {
            why: Unreached::Panicked,
            answer: refused_by("node-closes"),
        }
    );
}

/// After a replace, an unreached ask is answered by the table of the new list.
#[test]
fn an_unreached_ask_after_a_replace_is_answered_by_the_table_of_the_new_list() {
    let asker = asker(vec![toy("first", Unreachable::Closed, Does::Deny)]);
    asker.replace(list(vec![toy("second", Unreachable::Closed, Does::Panic)]));
    assert_eq!(
        asker.ask(ask(Point::ToolAboutToRun, true), AMPLE),
        Asked::Unreached {
            why: Unreached::Panicked,
            answer: refused_by("second"),
        }
    );
}
