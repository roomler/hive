//! The checks of an answer and of a deferral of the person, in the order of the module.

use super::super::answer::{Asked, Refusal, answer, defer};
use super::*;

/// An answer with the option `choice`, words where `words`, and the answer in force it read.
fn asked(choice: Option<u32>, words: bool, seen: Option<EventId>) -> Asked {
    Asked {
        choice,
        words,
        seen,
    }
}

/// The event of the answer `answered(minute, n, ..)`.
fn answer_event(minute: i64, n: u8) -> EventId {
    event_id(minute, 100 + n)
}

#[test]
fn an_answer_to_an_item_that_waits_open_names_an_option_or_words() {
    let inbox = inbox_of(&[raised(1, 1, At::Installation, question(), None)]);
    let fits = |choice, words| answer(&inbox, item(1), &asked(choice, words, None));
    assert!(fits(Some(0), false).is_ok());
    assert!(fits(Some(1), true).is_ok());
    assert!(fits(None, true).is_ok(), "words alone answer a question");
    assert_eq!(fits(Some(2), false).unwrap_err(), Refusal::NoSuchOption);
    assert_eq!(
        fits(Some(u32::MAX), true).unwrap_err(),
        Refusal::NoSuchOption
    );
    assert_eq!(fits(None, false).unwrap_err(), Refusal::Empty);
    assert_eq!(
        answer(
            &inbox,
            item(1),
            &asked(Some(0), false, Some(event_id(1, 9)))
        )
        .unwrap_err(),
        Refusal::Conflict(None),
        "an answer that read an answer where none is in force conflicts"
    );
    assert_eq!(
        answer(&inbox, item(2), &asked(Some(0), false, None)).unwrap_err(),
        Refusal::Unknown
    );
}

#[test]
fn the_person_overturns_a_rule_only_after_reading_its_answer() {
    let inbox = inbox_of(&[
        raised(1, 1, At::Installation, question(), None),
        answered(31, 1, rule(), 0),
    ]);
    let taken = answer_event(31, 1);
    assert_eq!(
        answer(&inbox, item(1), &asked(Some(1), false, None)).unwrap_err(),
        Refusal::Conflict(Some(taken)),
        "the rule answered since the client read the item"
    );
    assert!(answer(&inbox, item(1), &asked(Some(1), false, Some(taken))).is_ok());
    assert!(
        defer(&inbox, item(1), at(90), at(40)).is_ok(),
        "a taken item waits"
    );
}

#[test]
fn an_item_that_no_longer_waits_takes_no_command() {
    let request = event_id(0, 77);
    let log = [
        raised(1, 1, At::Installation, question(), None),
        answered(2, 1, person(), 0),
        raised(1, 2, At::Installation, question(), Some(5)),
        expired(5, 2),
        raised(1, 3, At::Installation, question(), None),
        withdrawn(3, 3, request),
    ];
    let inbox = inbox_of(&log);
    for n in 1..=3 {
        let seen = (n == 1).then(|| answer_event(2, 1));
        let refused = answer(&inbox, item(n), &asked(Some(0), false, seen)).unwrap_err();
        assert!(matches!(refused, Refusal::Closed(_)), "{n}: {refused:?}");
        assert!(!refused.to_string().ends_with("it waits."), "{refused}");
        let refused = defer(&inbox, item(n), at(90), at(10)).unwrap_err();
        assert!(matches!(refused, Refusal::Closed(_)), "{n}: {refused:?}");
    }
}

#[test]
fn a_permission_is_answered_with_an_option() {
    let request = event_id(0, 77);
    let kind = json!({"kind": "permission", "request": request});
    let inbox = inbox_of(&[raised(1, 1, At::Session(1), kind, None)]);
    assert_eq!(
        answer(&inbox, item(1), &asked(None, true, None)).unwrap_err(),
        Refusal::NoChoice
    );
    assert!(answer(&inbox, item(1), &asked(Some(1), true, None)).is_ok());
}

#[test]
fn an_item_is_put_aside_only_until_a_later_time() {
    let inbox = inbox_of(&[raised(1, 1, At::Installation, question(), None)]);
    assert_eq!(
        defer(&inbox, item(1), at(10), at(10)).unwrap_err(),
        Refusal::Passed
    );
    assert_eq!(
        defer(&inbox, item(1), at(9), at(10)).unwrap_err(),
        Refusal::Passed
    );
    assert!(defer(&inbox, item(1), at(11), at(10)).is_ok());
    assert_eq!(
        defer(&inbox, item(2), at(11), at(10)).unwrap_err(),
        Refusal::Unknown
    );
}

#[test]
fn every_refusal_says_why_in_a_sentence() {
    let refusals = [
        Refusal::Unknown,
        Refusal::Conflict(None),
        Refusal::Conflict(Some(event_id(1, 1))),
        Refusal::Empty,
        Refusal::NoSuchOption,
        Refusal::NoChoice,
        Refusal::Passed,
    ];
    for refusal in refusals {
        let said = refusal.to_string();
        assert!(said.ends_with('.'), "{said}");
        assert!(
            !said.contains('\u{2013}') && !said.contains('\u{2014}'),
            "{said}"
        );
    }
}
