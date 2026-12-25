//! What goes into the sessions that asked: the answer to its own request alone, by the call of that
//! request.

use hive_core::body::BodyRef;
use hive_core::event::permission::PermissionVerdict::{self, Allow, Deny};
use hive_store::log::fold::{Group, Parted as _};
use serde_json::{Value, json};

use super::super::answer::{Asked, Refusal, change, defer_with};
use super::super::give::{Give, gives};
use super::super::item::Entry;
use super::super::record::REWAITED;
use super::ends::{finished, of_worker};
use super::streamed::{body, by_stream, says, with};
use super::*;

/// The call of the request of most tests.
const CALL: &str = "toolu-1";

/// The bodies of Hive's own words for the options of a permission, by the hash of the words.
const ALLOW: &str = "sha256:410083735735a10e658a19edd1704e606c9dd112e225825b63fafeded766c8b9";
pub(super) const DENY: &str =
    "sha256:3026a0ca485e5831657ba0120fa8dd66b3425427bfb0a2be0db743e2305cc7c5";

/// The body of the word by which a question of a session takes an answer.
pub(super) const ANSWER: &str =
    "sha256:0db52f4076c082518412afd3dd3576e2cb0c63703fd7fed5e23ade60efef31d9";

/// A body by its text.
pub(super) fn named(body: &str) -> BodyRef {
    BodyRef::try_from(body.to_owned()).expect("a reference")
}

/// The raise of item 1 for the request `request` at `place`, as Hive writes one with `options` options:
/// the refusal alone, or the yes before it. A third has the words of the body 12.
fn asks(request: EventId, place: At, options: usize) -> String {
    asks_at(2, request, place, options)
}

/// The same raise in the minute `minute`.
fn asks_at(minute: i64, request: EventId, place: At, options: usize) -> String {
    let words = [named(ALLOW), named(DENY), body(12)];
    let from = usize::from(options == 1);
    asks_with(minute, request, place, &words[from..from + options])
}

/// The same raise with an option for each of `words`, and with the body 9 as its question.
pub(super) fn asks_with(minute: i64, request: EventId, place: At, words: &[BodyRef]) -> String {
    let options: Vec<Value> = (words.iter().zip(20..))
        .map(|(words, then)| json!({"text": words, "then": body(then)}))
        .collect();
    text(
        event_id(minute, 1),
        minute,
        place,
        Value::Null,
        "needs_you.raised",
        json!({"id": item(1), "kind": {"kind": "permission", "request": request},
            "question": body(9), "options": options, "recommended": null, "deadline": null}),
    )
}

/// Session 1, which Hive launched, asks for a permission on its stream, and an item with `options`
/// options is raised about it.
pub(super) fn asked(options: usize) -> Vec<String> {
    vec![
        launched(0, 1),
        by_stream(&requested(1, 1, (1, 1), Some(CALL), "Bash")),
        asks(request_id(1, 1, 1, Some(CALL)), At::Turn(1, 1), options),
    ]
}

/// The verdicts that go into a session after `log`.
fn verdicts(log: &[String]) -> Vec<PermissionVerdict> {
    let gives = gives(&inbox_of(log));
    gives.into_iter().map(|give| give.verdict).collect()
}

#[test]
fn an_answer_goes_to_its_own_request_with_what_the_item_showed() {
    let inbox = inbox_of(&with(&asked(2), &[answered(3, 1, person(), 0)]));
    let given = Give {
        item: item(1),
        record: event_id(3, 101),
        session: session(1),
        call: external(CALL),
        tool: external("Bash"),
        verdict: Allow,
        question: body(9),
        chosen: named(ALLOW),
    };
    assert_eq!(gives(&inbox), std::slice::from_ref(&given));

    let inbox = inbox_of(&with(&asked(2), &[answered(3, 1, person(), 1)]));
    let refused = Give {
        verdict: Deny,
        chosen: named(DENY),
        ..given
    };
    assert_eq!(gives(&inbox), [refused]);
}

/// An item that could not show its call is raised with the refusal alone, which then stands first. No
/// other number of options is one of Hive's, and words alone choose none: nothing of them is a yes.
#[test]
fn only_the_first_of_two_options_lets_a_call_run() {
    for (options, choice, verdict) in [
        (2, 0, Some(Allow)),
        (2, 1, Some(Deny)),
        (2, 2, None),
        (1, 0, Some(Deny)),
        (1, 1, None),
        (3, 0, None),
        (3, 2, None),
    ] {
        let log = with(&asked(options), &[answered(3, 1, person(), choice)]);
        let expected: Vec<_> = verdict.into_iter().collect();
        assert_eq!(verdicts(&log), expected, "{choice} of {options}");
    }
    let words = text(
        event_id(3, 101),
        3,
        At::Turn(1, 1),
        person(),
        "needs_you.answered",
        json!({"item": item(1), "choice": null, "text": body(30)}),
    );
    assert_eq!(verdicts(&with(&asked(2), &[words])), []);
}

/// An answer is given for as long as its request waits, and to no other: not once the harness decided
/// it, not once its turn or its session ended, and not where the item was closed by something else.
#[test]
fn an_answer_whose_request_waits_no_longer_goes_nowhere() {
    let yes = answered(4, 1, person(), 0);
    let waits = with(&asked(2), std::slice::from_ref(&yes));
    assert_eq!(verdicts(&waits), [Allow]);
    assert_eq!(verdicts(&asked(2)), [], "nobody answered it");
    for (what, after) in [
        ("decided", decided(5, 1, (1, 1), Some(CALL), "allow")),
        ("its turn ended", turn_ended(5, (1, 1))),
        ("its session ended", session_ended(5, 1)),
    ] {
        assert_eq!(verdicts(&with(&waits, &[after])), [], "{what}");
    }
    for (what, after) in [
        (
            "another call",
            decided(5, 1, (1, 1), Some("toolu-2"), "deny"),
        ),
        ("another turn", turn_ended(5, (1, 2))),
        ("another session", session_ended(5, 2)),
    ] {
        assert_eq!(verdicts(&with(&waits, &[after])), [Allow], "{what}");
    }
    for closed in [
        expired(3, 1),
        withdrawn(3, 1, request_id(1, 1, 1, Some(CALL))),
    ] {
        assert_eq!(verdicts(&with(&asked(2), &[closed, yes.clone()])), []);
    }
}

/// A worker inside a session goes on after the turn that launched it, and so does what it asks for. Its
/// answer is given after the end of that turn too, and no longer once the worker or the session ended.
#[test]
fn a_worker_that_goes_on_after_its_turn_is_given_its_answer() {
    let log = [
        launched(0, 1),
        of_worker(
            &by_stream(&requested(1, 1, (1, 1), Some(CALL), "Bash")),
            1,
            "w1",
        ),
        asks(request_id(1, 1, 1, Some(CALL)), At::Turn(1, 1), 2),
        turn_ended(3, (1, 1)),
        answered(4, 1, person(), 0),
    ];
    assert_eq!(verdicts(&log), [Allow]);
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
    let another = with(&log, &[finished(5, 1, "w2")]);
    assert_eq!(verdicts(&another), [Allow], "another worker ended");
    for (what, end) in [
        ("the worker ended", finished(5, 1, "w1")),
        ("its session ended", session_ended(5, 1)),
    ] {
        let ended = with(&log, &[end]);
        assert_eq!(verdicts(&ended), [], "{what}");
        check_order_of_arrival(store, Inbox::new, Clone::clone, &ended);
    }
}

/// No call is guessed: a request that names none is given nothing, also where one call alone could be
/// meant. Nor is one given into a session that Hive did not launch, or through an item that sits at
/// another session than its request.
#[test]
fn an_answer_goes_by_the_id_of_its_call_into_a_launched_session_alone() {
    let bare = request_id(1, 1, 1, None);
    let yes = answered(3, 1, person(), 0);
    let log = [
        launched(0, 1),
        called(0, 1, (1, 1), Some(CALL), "Bash"),
        by_stream(&requested(1, 1, (1, 1), None, "Bash")),
        asks(bare, At::Turn(1, 1), 2),
        yes.clone(),
    ];
    assert_eq!(verdicts(&log), []);

    let by_hand = with(&asked(2)[1..], std::slice::from_ref(&yes));
    assert_eq!(verdicts(&by_hand), []);

    let request = request_id(1, 1, 1, Some(CALL));
    let by_hook = [
        launched(0, 1),
        requested(1, 1, (1, 1), Some(CALL), "Bash"),
        asks(request, At::Turn(1, 1), 2),
        yes.clone(),
    ];
    assert_eq!(verdicts(&by_hook), [], "a hook alone asked it");
    let elsewhere = [
        launched(0, 1),
        launched(0, 2),
        by_stream(&requested(1, 1, (1, 1), Some(CALL), "Bash")),
        asks(request, At::Turn(2, 2), 2),
        yes,
    ];
    assert_eq!(verdicts(&elsewhere), []);
}

/// The answer in force is the one that goes in: a rule's until the person gives another, and never a later
/// one of a rule.
#[test]
fn the_answer_in_force_goes_in_and_no_other() {
    let by_rule = with(&asked(2), &[answered(3, 1, rule(), 0)]);
    let first = gives(&inbox_of(&by_rule));
    assert_eq!(first.len(), 1);
    assert_eq!(
        (first[0].verdict, first[0].record),
        (Allow, event_id(3, 101))
    );
    let overturned = with(&by_rule, &[answered(4, 1, person(), 1)]);
    let newest = gives(&inbox_of(&overturned));
    assert_eq!(newest.len(), 1, "one answer to one request");
    assert_eq!(
        (newest[0].verdict, newest[0].record),
        (Deny, event_id(4, 101))
    );
    let again = with(&overturned, &[answered(5, 1, rule(), 0)]);
    assert_eq!(gives(&inbox_of(&again)), newest);
}

/// The daemon alone writes an answer. What a hook, an import or telemetry says is none, whoever it names.
#[test]
fn an_answer_that_the_daemon_did_not_write_is_none() {
    let yes = answered(3, 1, person(), 0);
    let source = "\"source\":\"hive\"";
    assert!(yes.contains(source), "{yes}");
    for other in ["hook", "transcript_import", "telemetry", "launch_stream"] {
        let said = yes.replace(source, &format!("\"source\":\"{other}\""));
        let log = with(&asked(2), &[said]);
        assert_eq!(verdicts(&log), [], "{other}");
        let entry = inbox_of(&log).entry(item(1)).expect("the item");
        assert!(entry.state().waits() && entry.answer().is_none(), "{other}");
    }
}

/// A session that the fold forgets takes its requests with it, so an answer to one of them is held no
/// more, also where its item was raised at another session, which stays.
#[test]
fn what_was_answered_goes_with_the_session_that_asked() {
    let request = request_id(1, 1, 1, Some(CALL));
    let mut inbox = inbox_of(&[
        launched(0, 1),
        by_stream(&requested(1, 1, (1, 1), Some(CALL), "Bash")),
        asks(request, At::Turn(2, 1), 2),
        answered(3, 1, person(), 1),
    ]);
    assert_eq!(inbox.answered_held(), 1);
    let mut group = Group::of(RunId::new(at(0), random(9, 1)));
    group.sessions.insert(session(1));
    inbox.forget(&group);
    assert_eq!(inbox.answered_held(), 0);
}

/// A yes stands on Hive's own word for it, at its place in every raise of the item. An answer to a raise
/// with the refusal alone chose the first option, and so it does not turn into a yes where an earlier
/// raise with both options comes late.
#[test]
fn a_yes_stands_on_the_word_for_it_in_every_raise() {
    let request = request_id(1, 1, 1, Some(CALL));
    let raise = |minute, options| asks_at(minute, request, At::Turn(1, 1), options);
    let of = |raises: &[String], choice| {
        let log = with(
            &with(&asked(2)[..2], raises),
            &[answered(5, 1, person(), choice)],
        );
        check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
        verdicts(&log)
    };
    assert_eq!(of(&[raise(3, 1)], 0), [Deny]);
    assert_eq!(of(&[raise(3, 1), raise(2, 2)], 0), [], "no word of it");
    assert_eq!(of(&[raise(3, 1), raise(2, 2)], 1), [Deny]);
    assert_eq!(of(&[raise(3, 2), raise(2, 2)], 0), [Allow], "said twice");
    let turned = [named(DENY), named(ALLOW)];
    let turned = asks_with(2, request, At::Turn(1, 1), &turned);
    assert_eq!(
        of(std::slice::from_ref(&turned), 0),
        [],
        "the other way round"
    );
    assert_eq!(of(&[turned, raise(3, 2)], 0), [], "said by the later alone");
}

/// The answer to a question goes in where it holds words of the person, and its refusal as any no. An answer
/// that holds no words says nothing to the question, a standing rule's among them, and where one raise of the
/// item offered a yes and another the answer, neither was chosen for certain.
#[test]
fn the_answer_to_a_question_goes_in_where_it_holds_words() {
    let request = request_id(1, 1, 1, Some(CALL));
    let raise = |minute, first: &str| {
        asks_with(
            minute,
            request,
            At::Turn(1, 1),
            &[named(first), named(DENY)],
        )
    };
    let says = |by, choice: u32, words: Option<BodyRef>| {
        let data = json!({"item": item(1), "choice": choice, "text": words});
        text(
            event_id(5, 101),
            5,
            At::Turn(1, 1),
            by,
            "needs_you.answered",
            data,
        )
    };
    let of = |raises: &[String], answer: String| -> Vec<_> {
        let log = with(&with(&asked(2)[..2], raises), &[answer]);
        check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
        let gives = gives(&inbox_of(&log));
        gives
            .into_iter()
            .map(|give| (give.verdict, give.chosen))
            .collect()
    };
    let (question, permission) = (raise(2, ANSWER), raise(3, ALLOW));
    let one = std::slice::from_ref(&question);
    assert_eq!(
        of(one, says(person(), 0, Some(body(30)))),
        [(Allow, named(ANSWER))]
    );
    assert_eq!(of(one, says(person(), 1, None)), [(Deny, named(DENY))]);
    assert_eq!(
        of(one, says(person(), 0, None)),
        [],
        "a yes answers nothing"
    );
    assert_eq!(
        of(one, says(rule(), 0, None)),
        [],
        "a rule answers no question"
    );
    let both = [question, permission.clone()];
    assert_eq!(of(&both, says(person(), 0, Some(body(30)))), []);
    // Words that came beside a yes reach nobody, and the yes stands.
    let yes = of(&[permission], says(person(), 0, Some(body(30))));
    assert_eq!(yes, [(Allow, named(ALLOW))]);
}

/// The first raise of an item names its request, so the end of another request, which a later raise names,
/// takes no answer out, and that of its own does, in whatever order the two raises come.
#[test]
fn the_first_raise_of_an_item_names_its_request() {
    let own = request_id(1, 1, 1, Some(CALL));
    let other = request_id(1, 1, 1, Some("toolu-2"));
    let log = [
        launched(0, 1),
        by_stream(&requested(1, 1, (1, 1), Some(CALL), "Bash")),
        by_stream(&requested(1, 1, (1, 2), Some("toolu-2"), "Bash")),
        asks_at(2, own, At::Turn(1, 1), 2),
        asks_at(3, other, At::Turn(1, 1), 2),
        answered(4, 1, person(), 0),
    ];
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
    for (what, turn, held) in [("the other's", 2, 1), ("its own", 1, 0)] {
        let ended = with(&log, &[turn_ended(5, (1, turn))]);
        assert_eq!(inbox_of(&ended).answered_held(), held, "{what}");
        check_order_of_arrival(store, Inbox::new, Clone::clone, &ended);
    }
}

/// The end of a turn looks at the answers to its own requests alone, however many others wait, since each
/// end comes by there.
#[test]
fn the_end_of_a_turn_looks_at_its_own_requests_alone() {
    let log = with(&asked(2), &[answered(3, 1, person(), 0)]);
    let looked = |log: &[String]| {
        let before = REWAITED.with(std::cell::Cell::get);
        inbox_of(log);
        REWAITED.with(std::cell::Cell::get) - before
    };
    let without = looked(&log);
    for (what, turn, more) in [("another turn", 2, 0), ("its own", 1, 1)] {
        let ended = with(&log, &[turn_ended(5, (1, turn))]);
        assert_eq!(looked(&ended) - without, more, "{what}");
    }
}

/// The person changes an answer that its session may not have, with one that names it, while the request
/// waits. One that names an answer of before, or none, conflicts, and it is the answer in force that is asked
/// after. The item can be put aside for as long, and neither is taken once the session has the answer.
#[test]
fn an_answer_that_may_not_have_arrived_may_be_changed_while_its_request_waits() {
    let log = with(&asked(2), &[answered(3, 1, person(), 0)]);
    let in_force = event_id(3, 101);
    let in_force_is = |event: Option<EventId>| {
        move |entry: &Entry| entry.answer().map(|given| given.event) == event
    };
    let changed = |log: &[String], seen, under_way: Option<EventId>| {
        let asks = Asked {
            choice: Some(1),
            words: false,
            seen,
        };
        let under_way = in_force_is(under_way);
        change(&inbox_of(log), item(1), &asks, &under_way, at(6)).map(drop)
    };
    assert_eq!(changed(&log, Some(in_force), Some(in_force)), Ok(()));
    let closed = |judged| matches!(judged, Err(Refusal::Closed(_)));
    let given = changed(&log, Some(in_force), None);
    assert!(closed(given), "the session has it");
    let before = Some(event_id(2, 101));
    for seen in [before, None] {
        let conflicts = Err(Refusal::Conflict(Some(in_force)));
        assert_eq!(changed(&log, seen, Some(in_force)), conflicts, "{seen:?}");
        let judged = changed(&log, seen, before);
        assert!(closed(judged), "{seen:?}: the session has the one in force");
    }
    let ended = with(&log, &[turn_ended(5, (1, 1))]);
    for seen in [Some(in_force), None] {
        let judged = changed(&ended, seen, Some(in_force));
        assert!(closed(judged), "{seen:?}: its request ended");
    }
    let aside = |log: &[String], until, under_way: Option<EventId>| {
        let under_way = in_force_is(under_way);
        defer_with(&inbox_of(log), item(1), at(until), &under_way, at(6)).map(drop)
    };
    assert_eq!(aside(&log, 30, Some(in_force)), Ok(()));
    assert_eq!(aside(&log, 6, Some(in_force)), Err(Refusal::Passed));
    assert!(closed(aside(&log, 30, None)), "the session has it");
    assert!(closed(aside(&ended, 30, Some(in_force))), "it ended");
}

/// The index of what was answered depends only on the set of events, also where the request comes after
/// the item about it, and where the turn ended before the answer came. It holds no item whose request
/// ended, so that a tick does not walk every answer that was ever given.
#[test]
fn what_was_answered_keeps_the_order_of_arrival_rule() {
    let log = [
        asked(2),
        vec![
            answered(3, 1, rule(), 0),
            answered(4, 1, person(), 1),
            says(
                1,
                request_id(1, 1, 1, Some(CALL)),
                (1, 1),
                Source::LaunchStream,
                &body(2),
            ),
        ],
    ]
    .concat();
    assert_eq!(verdicts(&log), [Deny]);
    assert_eq!(inbox_of(&log).answered_held(), 1);
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
    let ended = with(&log, &[turn_ended(5, (1, 1))]);
    assert_eq!(verdicts(&ended), []);
    assert_eq!(inbox_of(&ended).answered_held(), 0);
    check_order_of_arrival(store, Inbox::new, Clone::clone, &ended);
    // An earlier raise of the item that comes late takes it to another place.
    let request = request_id(1, 1, 1, Some(CALL));
    let late = with(&log, &[asks_at(1, request, At::Turn(1, 1), 2)]);
    assert_eq!(verdicts(&late), [Deny], "it is listed once");
    assert_eq!(inbox_of(&late).answered_held(), 1);
    check_order_of_arrival(store, Inbox::new, Clone::clone, &late);
}
