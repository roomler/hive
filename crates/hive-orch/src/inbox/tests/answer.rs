//! The checks of an answer and of a deferral of the person, in the order of the module.

use super::super::answer::{Asked, Refusal, answer, defer};
use super::super::way::{Way, carries, way};
use super::give::{ANSWER, DENY, asks_with, named};
use super::streamed::by_stream;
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
    let fits = |choice, words| answer(&inbox, item(1), &asked(choice, words, None), at(3));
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
            &asked(Some(0), false, Some(event_id(1, 9))),
            at(3)
        )
        .unwrap_err(),
        Refusal::Conflict(None),
        "an answer that read an answer where none is in force conflicts"
    );
    assert_eq!(
        answer(&inbox, item(2), &asked(Some(0), false, None), at(3)).unwrap_err(),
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
        answer(&inbox, item(1), &asked(Some(1), false, None), at(40)).unwrap_err(),
        Refusal::Conflict(Some(taken)),
        "the rule answered since the client read the item"
    );
    assert!(answer(&inbox, item(1), &asked(Some(1), false, Some(taken)), at(40)).is_ok());
    assert!(
        defer(&inbox, item(1), at(90), at(40)).is_ok(),
        "a taken item waits"
    );
}

/// A conflict names the event of the answer in force, or says that none is.
#[test]
fn a_conflict_says_which_answer_is_in_force() {
    let taken = answer_event(31, 1);
    assert_eq!(
        Refusal::Conflict(Some(taken)).to_string(),
        format!("The answer in force, {taken}, is not the one that was read: read the item again.")
    );
    assert_eq!(
        Refusal::Conflict(None).to_string(),
        "The answer names one that was read, and none is in force: read the item again."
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
    // An answered item names the answer in force, for a client that sends a lost answer again.
    let words = [
        format!(
            "The item no longer waits: it was answered, and the answer in force is {}.",
            answer_event(2, 1)
        ),
        "The item no longer waits: it expired.".to_owned(),
        "The item no longer waits: it was withdrawn, as what it asked about went away.".to_owned(),
    ];
    for (n, said) in (1..=3).zip(words) {
        let seen = (n == 1).then(|| answer_event(2, 1));
        let refused = answer(&inbox, item(n), &asked(Some(0), false, seen), at(10)).unwrap_err();
        assert!(matches!(refused, Refusal::Closed(_)), "{n}: {refused:?}");
        assert_eq!(refused.to_string(), said, "{n}");
        let refused = defer(&inbox, item(n), at(90), at(10)).unwrap_err();
        assert!(matches!(refused, Refusal::Closed(_)), "{n}: {refused:?}");
        assert_eq!(refused.to_string(), said, "{n}");
    }
}

/// Nothing carries an answer into the terminal of a session that the person started. A yes that was
/// recorded there would stand in the log and let nothing run, and a no would refuse nothing. The person
/// may put the item aside, and what asks a question may wait for the answer in any session.
#[test]
fn a_permission_of_a_session_that_hive_did_not_launch_takes_no_answer() {
    let request = request_id(1, 1, 1, Some("call-1"));
    let permission = json!({"kind": "permission", "request": request});
    let by_hand = [
        requested(1, 1, (1, 1), Some("call-1"), "Bash"),
        raised(1, 1, At::Session(1), permission, None),
        raised(1, 2, At::Session(1), question(), None),
    ];
    let inbox = inbox_of(&by_hand);
    for asks in [
        asked(Some(0), false, None),
        asked(Some(1), false, None),
        // Whatever else is wrong with it.
        asked(None, false, Some(event_id(1, 9))),
    ] {
        let refused = answer(&inbox, item(1), &asks, at(4)).unwrap_err();
        assert_eq!(refused, Refusal::NoWay, "{asks:?}");
        assert!(
            refused.to_string().contains("its own terminal"),
            "{refused}"
        );
    }
    assert!(defer(&inbox, item(1), at(90), at(4)).is_ok(), "put aside");
    let yes = asked(Some(0), false, None);
    assert!(answer(&inbox, item(2), &yes, at(4)).is_ok(), "a question");

    let log: Vec<String> = [launched(0, 1)].into_iter().chain(by_hand).collect();
    assert!(
        answer(&inbox_of(&log), item(1), &yes, at(4)).is_ok(),
        "launched"
    );
}

/// An answer goes to a call by its id. So a permission of a launched session whose request names no call takes
/// none, and stays in the list while the session waits.
#[test]
fn a_permission_whose_request_names_no_call_takes_no_answer() {
    for (call, taken) in [(None, false), (Some("call-1"), true)] {
        let request = request_id(1, 1, 1, call);
        let permission = json!({"kind": "permission", "request": request});
        let inbox = inbox_of(&[
            launched(0, 1),
            by_stream(&requested(1, 1, (1, 1), call, "Bash")),
            raised(1, 1, At::Session(1), permission, None),
        ]);
        let entry = inbox.entry(item(1)).expect("the item");
        assert_eq!(way(&inbox, &entry), Way::Session, "the premise");
        assert_eq!(carries(&inbox, &entry), taken, "{call:?}");
        for choice in [0, 1] {
            let refused = answer(&inbox, item(1), &asked(Some(choice), false, None), at(4)).err();
            assert_eq!(refused, (!taken).then_some(Refusal::NoCall), "{call:?}");
        }
        assert!(defer(&inbox, item(1), at(90), at(4)).is_ok(), "put aside");
    }
}

/// A command that breaks several rules is refused by the first in the order of the module.
#[test]
fn the_checks_are_judged_in_their_order() {
    let request = event_id(0, 77);
    let permission = json!({"kind": "permission", "request": request});
    let inbox = inbox_of(&[
        launched(0, 1),
        raised(1, 1, At::Installation, question(), None),
        answered(2, 1, person(), 0),
        raised(1, 2, At::Installation, question(), None),
        answered(31, 2, rule(), 0),
        raised(1, 3, At::Session(1), permission, None),
    ]);
    // Closed comes before the conflict, before what the answer names, and before a time that has
    // passed.
    for wrong in [
        asked(Some(0), false, None),
        asked(Some(0), false, Some(event_id(1, 9))),
        asked(None, false, None),
        asked(Some(9), false, None),
    ] {
        let refused = answer(&inbox, item(1), &wrong, at(40)).unwrap_err();
        assert!(
            matches!(refused, Refusal::Closed(_)),
            "{wrong:?}: {refused:?}"
        );
    }
    let refused = defer(&inbox, item(1), at(5), at(40)).unwrap_err();
    assert!(matches!(refused, Refusal::Closed(_)), "{refused:?}");
    // The conflict comes before what the answer names.
    let taken = Refusal::Conflict(Some(answer_event(31, 2)));
    for wrong in [asked(None, false, None), asked(Some(9), false, None)] {
        assert_eq!(answer(&inbox, item(2), &wrong, at(40)).unwrap_err(), taken);
    }
    let read = Some(event_id(1, 9));
    assert_eq!(
        answer(&inbox, item(3), &asked(None, true, read), at(40)).unwrap_err(),
        Refusal::Conflict(None)
    );
    // An answer of nothing is refused as such, to a permission too.
    assert_eq!(
        answer(&inbox, item(3), &asked(None, false, None), at(40)).unwrap_err(),
        Refusal::Empty
    );
    // An item that the inbox does not hold is not found, whatever else is wrong.
    assert_eq!(
        answer(&inbox, item(9), &asked(None, false, read), at(40)).unwrap_err(),
        Refusal::Unknown
    );
    assert_eq!(
        defer(&inbox, item(9), at(5), at(40)).unwrap_err(),
        Refusal::Unknown
    );
}

/// Between the harness's own decision of a permission and the tick that writes the withdrawal of
/// its item, the item takes no answer: it would be recorded as the person's and reach nobody.
#[test]
fn an_item_that_fell_due_takes_no_command_before_the_tick_writes_it() {
    let request = request_id(1, 1, 1, Some("call-1"));
    let kind = json!({"kind": "permission", "request": request});
    let inbox = inbox_of(&[
        launched(0, 1),
        requested(1, 1, (1, 1), Some("call-1"), "Bash"),
        raised(1, 1, At::Session(1), kind, None),
        decided(5, 1, (1, 1), Some("call-1"), "allow"),
        raised(1, 2, At::Installation, question(), Some(5)),
    ]);
    let yes = asked(Some(0), false, None);
    assert!(answer(&inbox, item(1), &yes, at(4)).is_ok(), "before it");
    assert!(answer(&inbox, item(2), &yes, at(4)).is_ok(), "before it");
    let refused = answer(&inbox, item(1), &yes, at(5)).unwrap_err();
    let cause = decided_id(5, 1, 1, Some("call-1"));
    assert_eq!(
        refused,
        Refusal::Falls(Due::Withdraw {
            item: item(1),
            cause
        })
    );
    assert_eq!(
        refused.to_string(),
        "The item no longer waits: what it asked about went away."
    );
    assert_eq!(defer(&inbox, item(1), at(90), at(5)).unwrap_err(), refused);
    let refused = answer(&inbox, item(2), &yes, at(5)).unwrap_err();
    assert_eq!(refused, Refusal::Falls(Due::Expire { item: item(2) }));
    assert_eq!(
        refused.to_string(),
        "The item no longer waits: its deadline passed."
    );
    assert_eq!(defer(&inbox, item(2), at(90), at(5)).unwrap_err(), refused);
}

#[test]
fn a_permission_is_answered_with_an_option_alone() {
    let request = event_id(0, 77);
    let kind = json!({"kind": "permission", "request": request});
    let inbox = inbox_of(&[launched(0, 1), raised(1, 1, At::Session(1), kind, None)]);
    assert_eq!(
        answer(&inbox, item(1), &asked(None, true, None), at(3)).unwrap_err(),
        Refusal::NoChoice
    );
    for choice in [0, 1] {
        let refused = answer(&inbox, item(1), &asked(Some(choice), true, None), at(3));
        assert_eq!(refused.unwrap_err(), Refusal::NoWords);
        assert!(answer(&inbox, item(1), &asked(Some(choice), false, None), at(3)).is_ok());
    }
}

/// A question of a session takes the words of the person beside the option that answers it, and nothing
/// else but its refusal. It is known by the word of that option, so an item of the same kind that shows the
/// refusal alone takes no words.
#[test]
fn a_question_of_a_session_is_answered_in_words_beside_the_option_for_them() {
    let request = event_id(0, 77);
    let asks = |options: &[&str]| {
        let raise = asks_with(
            1,
            request,
            At::Session(1),
            &options.iter().map(|own| named(own)).collect::<Vec<_>>(),
        );
        inbox_of(&[launched(0, 1), raise])
    };
    let both = asks(&[ANSWER, DENY]);
    for (choice, words, refused) in [
        (Some(0), true, None),
        (Some(1), false, None),
        (Some(0), false, Some(Refusal::InWords)),
        (Some(1), true, Some(Refusal::WordsElsewhere)),
        (None, true, Some(Refusal::WordsElsewhere)),
        (None, false, Some(Refusal::Empty)),
        (Some(2), true, Some(Refusal::NoSuchOption)),
    ] {
        let given = answer(&both, item(1), &asked(choice, words, None), at(3));
        assert_eq!(given.err(), refused, "{choice:?}, words: {words}");
    }
    assert!(
        Refusal::InWords
            .to_string()
            .contains("beside the option that answers it")
    );
    let refusal_alone = asks(&[DENY]);
    let given = |words| answer(&refusal_alone, item(1), &asked(Some(0), words, None), at(3));
    assert!(given(false).is_ok());
    assert_eq!(given(true).unwrap_err(), Refusal::NoWords);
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
        Refusal::Falls(Due::Expire { item: item(1) }),
        Refusal::Falls(Due::Withdraw {
            item: item(1),
            cause: event_id(1, 2),
        }),
        Refusal::Conflict(None),
        Refusal::Conflict(Some(event_id(1, 1))),
        Refusal::Empty,
        Refusal::NoSuchOption,
        Refusal::NoChoice,
        Refusal::NoWords,
        Refusal::InWords,
        Refusal::WordsElsewhere,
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
