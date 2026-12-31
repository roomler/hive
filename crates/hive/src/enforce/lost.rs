//! The question about a worker while what some events of the log said is lost (`docs/concepts/storage.md`).
//!
//! One of these events may have been a stop or a limit of the person. So no worker of a session that Hive
//! launched starts then before the person said yes to one of that session. The router answers as it does where
//! every event is known: it places the worker, advises or refuses. The question comes after the whole list of
//! rules, and it stands in the way of no refusal ([`asks`]):
//!
//! - **A refusal stands**, the one of the router and that of every other rule, and nobody is asked about that
//!   call. A yes to what the log lost is none to what it did not lose.
//! - **A call that another rule holds** is held by that rule, and its reason gets the question, so that the
//!   person knows of both before they say yes.
//! - **Every other call is held**, as the rules left it: after a yes the worker starts where the router placed
//!   it. So is a call to which the list gave no answer in time and that would go on.
//! - **Where the harness holds no call** for the person, the call is refused.
//!
//! Whether the person said yes in the session already is the daemon's to know (`crate::daemon::placing::lost`).

use std::num::NonZeroU64;

use hive_rules::contract::{Answer, Can, Go};
use hive_rules::list::record;

use super::NAME;

/// What nobody knows any more where the content of `events` events of the log is lost, in one sentence with the
/// command that names them. `of` is whose stop or limit one of them may have been.
pub(super) fn not_known(events: NonZeroU64, of: &str) -> String {
    match events.get() {
        1 => format!(
            "What one event of Hive's log said is lost, and it may have been a stop or a limit of {of} (`hive db check` names it)."
        ),
        events => format!(
            "What {events} events of Hive's log said is lost, and a stop or a limit of {of} may be among them (`hive db check` names them)."
        ),
    }
}

/// What the person reads where they are asked about a worker, since what `events` events of the log said is lost.
/// The coordinator reads it where nobody is asked.
pub fn question(events: NonZeroU64) -> String {
    let lost = not_known(events, "the person");
    format!(
        "{lost} So no worker of this session starts before the person says yes to one. After that Hive does not ask about it again in this session, unless more is lost."
    )
}

/// Asks the person about a call that starts workers, to which the list gave `answer` at a point that lets an answer
/// do what `can` says: the question for `events`, and then `more`, what else they have to know before they say yes.
/// It gives what the router asked for by that, for the record, or `None` where a rule refused the call or holds it
/// already. Whether the person is asked is what the answer says then.
pub fn asks(
    answer: &mut Answer,
    can: Can,
    events: NonZeroU64,
    more: &[String],
) -> Option<record::Asked> {
    let mut words = question(events);
    for more in more {
        words.push(' ');
        words.push_str(more);
    }
    let by = || {
        NAME.parse()
            .unwrap_or_else(|error| unreachable!("{NAME} is a name of a rule: {error:?}"))
    };
    match &mut answer.go {
        Go::Held { reason, .. } => {
            // The reason is the person's own text, which may end as a sentence or not.
            let stop = if reason.ends_with(['.', '!', '?']) {
                ""
            } else {
                "."
            };
            *reason = format!("{reason}{stop} {words}");
            None
        }
        Go::On if can.hold => {
            answer.go = Go::Held {
                by: by(),
                reason: words,
                item: None,
            };
            Some(record::Asked::Hold)
        }
        Go::On if can.refuse => {
            answer.go = Go::Refused {
                by: by(),
                reason: words,
            };
            Some(record::Asked::Deny)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(events: u64) -> NonZeroU64 {
        NonZeroU64::new(events).unwrap_or_else(|| panic!("a number"))
    }

    fn answer(go: Go) -> Answer {
        Answer {
            go,
            ..Answer::go_on()
        }
    }

    fn of_another() -> hive_core::name::RuleName {
        "mine".parse().unwrap_or_else(|_| panic!("a name"))
    }

    #[test]
    fn the_question_says_the_number_the_command_that_names_them_and_how_far_a_yes_goes() {
        for (events, says) in [
            (1, "What one event of Hive's log said is lost, and it may"),
            (3, "What 3 events of Hive's log said is lost, and a stop"),
        ] {
            let words = question(number(events));
            assert!(words.starts_with(says), "{words}");
            for says in [
                "`hive db check`",
                "a limit of the person",
                "before the person says yes to one",
                "not ask about it again in this session, unless more is lost",
            ] {
                assert!(words.contains(says), "{words}");
            }
        }
    }

    #[test]
    fn a_call_that_goes_on_waits_for_the_person_and_is_refused_where_the_harness_holds_none() {
        let more = ["Nothing holds it.".to_owned()];
        let words = format!("{} Nothing holds it.", question(number(2)));
        let mut on = answer(Go::On);
        on.context = vec!["an advice".to_owned()];
        let mut held = on.clone();
        let asked = asks(
            &mut held,
            Can::new(true, true, true, true),
            number(2),
            &more,
        );
        assert_eq!(asked, Some(record::Asked::Hold));
        assert_eq!(held.context, on.context, "the rules' own words stay");
        assert!(
            matches!(&held.go, Go::Held { by, reason, item: None } if by.as_str() == NAME && *reason == words),
            "{:?}",
            held.go
        );
        let mut refused = on.clone();
        let can = Can::new(true, false, true, true);
        let asked = asks(&mut refused, can, number(2), &more);
        assert_eq!(asked, Some(record::Asked::Deny));
        assert!(
            matches!(&refused.go, Go::Refused { by, reason } if by.as_str() == NAME && *reason == words),
            "{:?}",
            refused.go
        );
        let can = Can::new(false, false, false, true);
        let mut left = on.clone();
        assert_eq!(asks(&mut left, can, number(2), &more), None);
        assert_eq!(left, on);
    }

    #[test]
    fn a_refusal_stands_and_a_hold_of_another_rule_gets_the_question_beside_its_own_reason() {
        let can = Can::new(true, true, true, true);
        let refusal = answer(Go::Refused {
            by: of_another(),
            reason: "no reviewer today".to_owned(),
        });
        let mut refused = refusal.clone();
        assert_eq!(asks(&mut refused, can, number(1), &[]), None);
        assert_eq!(refused, refusal, "nobody is asked past it");
        for (own, ended) in [
            ("read it first", "read it first."),
            ("read it first.", "read it first."),
            ("really?", "really?"),
            ("not now!", "not now!"),
        ] {
            let mut held = answer(Go::Held {
                by: of_another(),
                reason: own.to_owned(),
                item: None,
            });
            assert_eq!(asks(&mut held, can, number(1), &[]), None);
            let says = format!("{ended} {}", question(number(1)));
            assert!(
                matches!(&held.go, Go::Held { by, reason, .. } if *by == of_another() && *reason == says),
                "{:?}",
                held.go
            );
        }
    }
}
