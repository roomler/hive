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

use std::num::NonZeroU32;

use hive_rules::contract::{Answer, Can, Go};
use hive_rules::list::record;

use super::NAME;
use crate::daemon::placing::lost::Told;

/// What waits for the word of the person: lost events, and indexes of the store of which nothing says whether an event is
/// lost with one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unknown {
    events: u64,
    indexes: u64,
    /// How many of the events nobody can accept, since `hive db accept` cannot name them.
    nameless: u64,
}

impl From<NonZeroU32> for Unknown {
    /// So many lost events, and no index.
    fn from(events: NonZeroU32) -> Self {
        Self {
            events: events.get().into(),
            indexes: 0,
            nameless: 0,
        }
    }
}

impl From<Told> for Unknown {
    fn from(told: Told) -> Self {
        Self {
            events: told.events(),
            indexes: told.indexes(),
            nameless: told.nameless(),
        }
    }
}

/// What nobody knows any more where the content of events of the log is lost, in one sentence with the
/// command that names them, and in another the command that shows what ends the waiting: the word of the person at that
/// command, a start or a backup. `of` is whose stop or limit one of them may have been, and at whose terminal that
/// command takes a word.
///
/// An index that does not agree with the log is what a loss of power leaves, mostly with no event lost. So it is told as
/// that and never as a lost event.
///
/// An event of which the number alone is left is named by no command, and no word and no start ends the waiting for it. So
/// the words send nobody to a command for its name. They say that a backup from before the damage ends it, and which command
/// says how that is taken back.
pub(super) fn not_known(what: Unknown, of: &str) -> String {
    let nameless = what.nameless.min(what.events);
    let names = |them: &str| match nameless {
        0 => format!(" (`hive db check` names {them})"),
        _ => String::new(),
    };
    let lost = match what.events {
        0 => None,
        1 => Some(format!(
            "What one event of Hive's log said is lost, and it may have been a stop or a limit of {of}{}.",
            names("it")
        )),
        events => Some(format!(
            "What {events} events of Hive's log said is lost, and a stop or a limit of {of} may be among them{}.",
            names("them")
        )),
    };
    let gone = (nameless > 0).then(|| {
        let which = match nameless {
            all if all == what.events => String::new(),
            some => format!("{some} of "),
        };
        let (named, accepted) = match (what.events, nameless) {
            (1, _) => ("it", "it"),
            (_, 1) => ("them", "that one"),
            _ => ("them", "these"),
        };
        format!(
            "`hive db accept` cannot name {which}{named}, so nobody can accept {accepted}, and Hive goes on asking until a backup from before the damage is back."
        )
    });
    let served =
        "Every event that the log holds is served, and nothing says whether one more is missing.";
    let indexes = match what.indexes {
        0 => None,
        1 => Some(format!(
            "An index of Hive's store does not agree with the log, as after the power went. {served}"
        )),
        indexes => Some(format!(
            "{indexes} indexes of Hive's store do not agree with the log, as after the power went. {served}"
        )),
    };
    let ends = match lost {
        Some(_) if nameless == what.events && what.indexes == 0 => {
            "says how the backup is taken back"
        }
        Some(_) if nameless > 0 => "shows the rest and says how the backup is taken back",
        Some(_) => "shows what is lost and what ends this",
        None => "shows more of it and ends this with a yes",
    };
    let said: Vec<String> = lost.into_iter().chain(gone).chain(indexes).collect();
    format!(
        "{} `hive db accept`, at a terminal of {of}, {ends}.",
        said.join(" ")
    )
}

/// What the person reads where they are asked about a worker, since events of the log are lost or an index does not agree
/// with it. The coordinator reads it where nobody is asked.
pub fn question(what: Unknown) -> String {
    let lost = not_known(what, "the person");
    format!(
        "{lost} Until then no worker of this session starts before the person says yes to one. After that Hive does not ask about it again in this session, unless more is lost."
    )
}

/// Asks the person about a call that starts workers, to which the list gave `answer` at a point that lets an answer
/// do what `can` says: the question for `what` waits, and then `more`, what else they have to know before they say yes.
/// It gives what the router asked for by that, for the record, or `None` where a rule refused the call or holds it
/// already. Whether the person is asked is what the answer says then.
pub fn asks(
    answer: &mut Answer,
    can: Can,
    what: Unknown,
    more: &[String],
) -> Option<record::Asked> {
    let mut words = question(what);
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
    use std::num::NonZeroU64;

    use super::*;

    fn number(events: u32) -> Unknown {
        let events = NonZeroU32::new(events).unwrap_or_else(|| panic!("a number"));
        events.into()
    }

    /// An index that does not agree with the log is told as that and as no lost event, beside those that are lost and alone.
    #[test]
    fn an_index_that_does_not_agree_is_told_as_no_lost_event() {
        // The daemon counts an index as one of those that wait.
        let of = |events: u64, indexes: u64| {
            let all = NonZeroU64::new(events + indexes).unwrap_or_else(|| panic!("a number"));
            question(Told::new(all, indexes).into())
        };
        let one = of(0, 1);
        let begins = "An index of Hive's store does not agree with the log, as after the power went. Every event that the log holds is served, and nothing says whether one more is missing. `hive db accept`, at a terminal of the person, shows more of it and ends this with a yes. Until then no worker";
        assert!(one.starts_with(begins), "{one}");
        assert!(!one.contains("said is lost"), "{one}");
        assert!(of(0, 2).starts_with("2 indexes of Hive's store do not agree"));
        let both = of(1, 1);
        assert!(both.starts_with("What one event of Hive's log said is lost"));
        let after = "names it). An index of Hive's store does not agree with the log";
        assert!(both.contains(after), "{both}");
        assert!(
            both.contains("shows what is lost and what ends this"),
            "{both}"
        );
    }

    /// Of an event of which the number alone is left no sentence promises a name or that a yes or a start ends the waiting. The
    /// words say that a backup does, whether it is the only one, one of several or stands beside an index.
    #[test]
    fn what_no_command_names_is_said_with_the_backup_that_ends_it() {
        const SERVED: &str = "An index of Hive's store does not agree with the log, as after the power went. Every event that the log holds is served, and nothing says whether one more is missing.";
        for (events, nameless, indexes, says) in [
            (
                1,
                1,
                0,
                "What one event of Hive's log said is lost, and it may have been a stop or a limit of yours. `hive db accept` cannot name it, so nobody can accept it, and Hive goes on asking until a backup from before the damage is back. `hive db accept`, at a terminal of yours, says how the backup is taken back.".to_owned(),
            ),
            (
                4,
                4,
                0,
                "What 4 events of Hive's log said is lost, and a stop or a limit of yours may be among them. `hive db accept` cannot name them, so nobody can accept these, and Hive goes on asking until a backup from before the damage is back. `hive db accept`, at a terminal of yours, says how the backup is taken back.".to_owned(),
            ),
            (
                4,
                1,
                0,
                "What 4 events of Hive's log said is lost, and a stop or a limit of yours may be among them. `hive db accept` cannot name 1 of them, so nobody can accept that one, and Hive goes on asking until a backup from before the damage is back. `hive db accept`, at a terminal of yours, shows the rest and says how the backup is taken back.".to_owned(),
            ),
            (
                4,
                3,
                0,
                "What 4 events of Hive's log said is lost, and a stop or a limit of yours may be among them. `hive db accept` cannot name 3 of them, so nobody can accept these, and Hive goes on asking until a backup from before the damage is back. `hive db accept`, at a terminal of yours, shows the rest and says how the backup is taken back.".to_owned(),
            ),
            (
                1,
                1,
                1,
                format!("What one event of Hive's log said is lost, and it may have been a stop or a limit of yours. `hive db accept` cannot name it, so nobody can accept it, and Hive goes on asking until a backup from before the damage is back. {SERVED} `hive db accept`, at a terminal of yours, shows the rest and says how the backup is taken back."),
            ),
        ] {
            let all = NonZeroU64::new(events + indexes).unwrap_or_else(|| panic!("a number"));
            let told = Told::new(all, indexes).lacking(nameless);
            assert_eq!(not_known(told.into(), "yours"), says);
            let asked = question(told.into());
            let begins = says.replace("yours", "the person");
            let ends = " Until then no worker of this session starts before the person says yes to one. After that Hive does not ask about it again in this session, unless more is lost.";
            assert_eq!(asked, format!("{begins}{ends}"));
            assert!(!asked.contains("restart") && !asked.contains("hive db check"), "{asked}");
        }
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
                "`hive db accept`, at a terminal of the person, shows what is lost and what ends this. Until then no worker",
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
