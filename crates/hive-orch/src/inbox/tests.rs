//! The tests of the inbox: where an item stands, its number, the pairing of a decision with its
//! request, what Hive raises, what falls due, and the rule of the order of arrival.

use hive_core::clock::Draw;
use hive_core::event::permission::{PermissionVerdict, Reported, Requested};
use hive_core::event::tool::Called;
use hive_core::event::{EventId, EventKey, KindName, ReadEvent, ReportKey, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, RANDOM_BYTES, RunId, SessionId, TurnId};
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::time::Timestamp;
use hive_store::contract::suite::check_order_of_arrival;
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
use serde_json::{Value, json};

use super::due::{Due, due, next};
use super::item::{Number, Outcome, State};
use super::record::Inbox;
use super::source::{Id, Idle, Question, Raise, Waits, done, permissions};

mod again;
mod answer;
mod confirmed;
mod ends;
mod exposed;
mod fold;
mod give;
mod gone_on;
mod in_force;
mod rank;
mod streamed;
mod takes;
mod waiting;

/// The instant `minutes` after the start of every test.
fn at(minutes: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + minutes * 60_000).unwrap()
}

fn random(tag: u8, n: u8) -> [u8; RANDOM_BYTES] {
    let mut bytes = [n; RANDOM_BYTES];
    bytes[0] = tag;
    bytes
}

fn session(n: u8) -> SessionId {
    SessionId::new(at(0), random(3, n))
}

fn turn(n: u8) -> TurnId {
    TurnId::new(at(0), random(4, n))
}

fn item(n: u8) -> NeedsYouId {
    NeedsYouId::new(at(0), random(5, n))
}

fn event_id(minute: i64, n: u8) -> EventId {
    EventId::new(at(minute), random(6, n))
}

const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const PERSON: &str = "019af463-8f9b-7006-8203-040506070809";

fn person() -> Value {
    json!({"kind": "person", "person": PERSON})
}

fn rule() -> Value {
    json!({"kind": "rule", "rule": "take-recommendation", "project": null})
}

/// Where an event sits: no session, or the session `n` with its run and agent, and a turn.
#[derive(Clone, Copy)]
enum At {
    Installation,
    Session(u8),
    Turn(u8, u8),
}

/// One event, as the store reads it.
fn text(id: EventId, minute: i64, place: At, actor: Value, kind: &str, data: Value) -> String {
    let (n, turn) = match place {
        At::Installation => (None, None),
        At::Session(n) => (Some(n), None),
        At::Turn(n, t) => (Some(n), Some(turn(t))),
    };
    let of_hive = ["needs_you", "secret.", "session.launched"];
    let source = if of_hive.iter().any(|begins| kind.starts_with(begins)) {
        "hive"
    } else {
        "hook"
    };
    json!({
        "id": id,
        "at": at(minute),
        "node": NodeId::new(at(0), random(1, 1)),
        "source": source,
        "run": n.map(|n| RunId::new(at(0), random(2, n))),
        "agent": n.map(|n| AgentId::new(at(0), random(7, n))),
        "session": n.map(session),
        "turn": turn,
        "actor": actor,
        "kind": kind,
        "version": 1,
        "data": data,
    })
    .to_string()
}

fn raised(minute: i64, n: u8, place: At, kind: Value, deadline: Option<i64>) -> String {
    let option = json!({"text": BODY, "then": BODY});
    text(
        event_id(minute, n),
        minute,
        place,
        Value::Null,
        "needs_you.raised",
        json!({"id": item(n), "kind": kind, "question": BODY, "options": [option.clone(), option],
            "recommended": 0, "deadline": deadline.map(at)}),
    )
}

fn question() -> Value {
    json!({"kind": "question"})
}

fn answered(minute: i64, n: u8, by: Value, choice: u32) -> String {
    text(
        event_id(minute, 100 + n),
        minute,
        At::Installation,
        by,
        "needs_you.answered",
        json!({"item": item(n), "choice": choice, "text": null}),
    )
}

fn expired(minute: i64, n: u8) -> String {
    text(
        event_id(minute, 150 + n),
        minute,
        At::Installation,
        Value::Null,
        "needs_you.expired",
        json!({"item": item(n)}),
    )
}

fn withdrawn(minute: i64, n: u8, cause: EventId) -> String {
    text(
        event_id(minute, 200 + n),
        minute,
        At::Installation,
        Value::Null,
        "needs_you.withdrawn",
        json!({"item": item(n), "cause": cause}),
    )
}

fn deferred(minute: i64, n: u8, until: i64, tag: u8) -> String {
    text(
        event_id(minute, tag),
        minute,
        At::Installation,
        person(),
        "needs_you.deferred",
        json!({"item": item(n), "until": at(until)}),
    )
}

/// The id of a request, derived from the harness's id of the call where it gives one.
fn request_id(minute: i64, n: u8, s: u8, call: Option<&str>) -> EventId {
    call.map_or_else(
        || event_id(minute, 50 + n),
        |call| {
            EventId::derived(&EventKey {
                session: session(s),
                kind: KindName::of::<Requested>(),
                harness_id: external(call),
            })
        },
    )
}

fn requested(minute: i64, n: u8, (s, t): (u8, u8), call: Option<&str>, tool: &str) -> String {
    text(
        request_id(minute, n, s, call),
        minute,
        At::Turn(s, t),
        Value::Null,
        "permission.requested",
        json!({"harness_id": call, "tool": tool, "class": "execute"}),
    )
}

fn decided_id(minute: i64, n: u8, s: u8, call: Option<&str>) -> EventId {
    call.map_or_else(
        || event_id(minute, 70 + n),
        |call| {
            EventId::derived(&EventKey {
                session: session(s),
                kind: KindName::of::<hive_core::event::permission::Decided>(),
                harness_id: external(call),
            })
        },
    )
}

fn decided(minute: i64, n: u8, (s, t): (u8, u8), call: Option<&str>, verdict: &str) -> String {
    text(
        decided_id(minute, n, s, call),
        minute,
        At::Turn(s, t),
        Value::Null,
        "permission.decided",
        json!({"harness_id": call, "tool": "Bash", "verdict": verdict}),
    )
}

fn called(minute: i64, n: u8, (s, t): (u8, u8), call: Option<&str>, tool: &str) -> String {
    let id = call.map_or_else(
        || event_id(minute, 30 + n),
        |call| {
            EventId::derived(&EventKey {
                session: session(s),
                kind: KindName::of::<Called>(),
                harness_id: external(call),
            })
        },
    );
    text(
        id,
        minute,
        At::Turn(s, t),
        Value::Null,
        "tool.called",
        json!({"harness_id": call, "tool": tool, "class": "execute"}),
    )
}

fn reported(minute: i64, about: EventId, (s, t): (u8, u8)) -> String {
    let id = EventId::reported(&ReportKey {
        about,
        kind: KindName::of::<Reported>(),
        source: Source::Hook,
    });
    text(
        id,
        minute,
        At::Turn(s, t),
        Value::Null,
        "permission.reported",
        json!({"about": about, "on": {"kind": "requested", "asked": BODY}}),
    )
}

fn turn_started(minute: i64, (s, t): (u8, u8)) -> String {
    text(
        event_id(minute, 230 + t),
        minute,
        At::Turn(s, t),
        Value::Null,
        "turn.started",
        json!({"harness_id": null}),
    )
}

fn turn_ended(minute: i64, (s, t): (u8, u8)) -> String {
    text(
        event_id(minute, 240 + t),
        minute,
        At::Turn(s, t),
        Value::Null,
        "turn.ended",
        json!({"cause": {"kind": "finished"}}),
    )
}

fn launched(minute: i64, s: u8) -> String {
    text(
        event_id(minute, 250 + s),
        minute,
        At::Session(s),
        Value::Null,
        "session.launched",
        json!({"rotation": null, "carry": null, "continues": null}),
    )
}

fn session_ended(minute: i64, s: u8) -> String {
    text(
        event_id(minute, 220 + s),
        minute,
        At::Session(s),
        Value::Null,
        "session.ended",
        json!({"cause": {"kind": "closed"}, "harness_id": null}),
    )
}

fn store() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(at(0), random(8, 8))))
}

/// The inbox of a log, each text taken in its order.
fn inbox_of(texts: &[String]) -> Inbox {
    let mut store = store();
    for text in texts {
        if let Ok(ReadEvent::Unread(unread)) = text.parse::<ReadEvent>() {
            panic!(
                "an event of the tests is read: {:?} in {text}",
                unread.error()
            );
        }
        store
            .append(vec![text.clone()])
            .expect("the store takes the text");
    }
    let mut inbox = Inbox::new();
    rebuild(&mut inbox, &store.reader()).expect("the inbox is built");
    inbox
}

fn state(inbox: &Inbox, n: u8) -> State {
    inbox.entry(item(n)).expect("the item is raised").state()
}

#[test]
fn a_rule_takes_an_item_and_the_person_closes_it() {
    let log = [
        raised(1, 1, At::Installation, question(), None),
        answered(2, 1, rule(), 0),
    ];
    let inbox = inbox_of(&log);
    assert!(
        matches!(state(&inbox, 1), State::Taken(given) if given.answer.by.is_rule()),
        "a rule's answer to a question leaves it open with the answer in force"
    );
    assert_eq!(inbox.waiting().len(), 1, "a taken item still waits");

    let mut log = log.to_vec();
    log.push(answered(3, 1, person(), 1));
    let inbox = inbox_of(&log);
    let State::Answered(given) = state(&inbox, 1) else {
        panic!("the person's answer closes it: {:?}", state(&inbox, 1));
    };
    assert_eq!(
        (given.answer.choice, given.answer.by.is_rule()),
        (Some(1), false),
        "the person's answer overturns the rule's"
    );
    assert!(inbox.waiting().is_empty(), "a closed item waits no longer");
}

#[test]
fn a_rule_closes_a_permission_that_it_lets_through() {
    let request = request_id(1, 1, 1, None);
    let log = [
        requested(1, 1, (1, 1), None, "Bash"),
        raised(
            1,
            1,
            At::Turn(1, 1),
            json!({"kind": "permission", "request": request}),
            None,
        ),
        answered(2, 1, rule(), 0),
    ];
    let inbox = inbox_of(&log);
    assert!(
        matches!(state(&inbox, 1), State::Answered(given) if given.answer.by.is_rule()),
        "{:?}",
        state(&inbox, 1)
    );
}

#[test]
fn the_first_closing_decides_where_an_item_stands() {
    let cause = event_id(9, 9);
    let log = [
        raised(1, 1, At::Installation, question(), Some(5)),
        expired(5, 1),
        answered(6, 1, person(), 0),
        raised(1, 2, At::Installation, question(), Some(5)),
        answered(4, 2, person(), 0),
        expired(5, 2),
        answered(6, 2, person(), 1),
        raised(1, 3, At::Installation, question(), Some(5)),
        withdrawn(3, 3, cause),
        expired(5, 3),
        answered(7, 3, person(), 0),
        // Two expiries: the earlier closes the item.
        raised(1, 4, At::Installation, question(), Some(5)),
        expired(7, 4),
        expired(5, 4),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        state(&inbox, 1),
        State::Expired {
            event: event_id(5, 151),
            at: at(5)
        }
    );
    assert!(
        matches!(state(&inbox, 2), State::Answered(given) if given.event == event_id(6, 102)),
        "the first answer closes the item 2 before its expiry, and the later answer is in force: \
         {:?}",
        state(&inbox, 2)
    );
    assert_eq!(
        state(&inbox, 4),
        State::Expired {
            event: event_id(5, 154),
            at: at(5)
        }
    );
    assert_eq!(
        state(&inbox, 3),
        State::Withdrawn {
            event: event_id(3, 203),
            cause,
            at: at(3)
        }
    );
    let late = inbox.entry(item(1)).unwrap();
    assert_eq!(
        late.answer().map(|given| given.event),
        Some(event_id(6, 101)),
        "an answer after the closing is kept, and changes nothing of where the item stands"
    );
}

#[test]
fn the_latest_deferral_is_in_force() {
    let log = [
        raised(1, 1, At::Installation, question(), None),
        deferred(2, 1, 30, 180),
        deferred(3, 1, 10, 181),
    ];
    let inbox = inbox_of(&log);
    let entry = inbox.entry(item(1)).unwrap();
    assert_eq!(entry.deferred.map(|deferral| deferral.until), Some(at(10)));
    assert!(entry.deferred_at(at(9)));
    assert!(
        !entry.deferred_at(at(10)),
        "it stands aside until the time, not at it"
    );
    assert_eq!(entry.state(), State::Open, "a deferred item stays open");
}

/// The inbox finds a number by halving the order of the raises, so that order has to hold after each
/// event, whatever came first.
#[test]
fn the_number_of_an_item_is_its_place_after_each_raise_in_any_order() {
    let minutes = [7, 2, 9, 2, 5, 1, 8, 5, 3, 6];
    let mut log = Vec::new();
    let mut stands: Vec<(i64, NeedsYouId)> = Vec::new();
    let mut raise = |n: u8, minute: i64| {
        log.push(raised(minute, n, At::Installation, question(), None));
        let inbox = inbox_of(&log);
        stands.retain(|(_, one)| *one != item(n));
        stands.push((minute, item(n)));
        stands.sort_unstable();
        for (place, (_, one)) in (1..).zip(&stands) {
            assert_eq!(inbox.number(*one), Some(Number(place)));
            assert_eq!(inbox.by_number(Number(place)), Some(*one));
        }
        let entries = inbox.entries().into_iter();
        let order: Vec<_> = entries.map(|entry| entry.raised.id).collect();
        let by_place: Vec<_> = stands.iter().map(|(_, one)| *one).collect();
        assert_eq!(order, by_place);
    };
    for (n, minute) in (1..).zip(minutes) {
        raise(n, minute);
    }
    // Raised again, and earlier: to the front, by one place, and among those of one minute.
    for (n, minute) in [(3, 0), (1, 5), (7, 2)] {
        raise(n, minute);
    }
}

#[test]
fn an_item_is_numbered_by_its_earliest_raise() {
    let log = [
        raised(3, 1, At::Installation, question(), None),
        raised(5, 2, At::Installation, question(), None),
        raised(4, 3, At::Installation, question(), None),
    ];
    let inbox = inbox_of(&log);
    let numbers: Vec<_> = (1..=3).map(|n| inbox.number(item(n))).collect();
    assert_eq!(numbers, [Some(Number(1)), Some(Number(3)), Some(Number(2))]);
    assert_eq!(inbox.by_number(Number(2)), Some(item(3)));
    assert_eq!(
        inbox.by_number(Number(1)),
        Some(item(1)),
        "the first number is the earliest"
    );
    assert_eq!(inbox.by_number(Number(0)), None);
    assert_eq!(inbox.by_number(Number(4)), None);

    // The second item raised again, earlier, comes first.
    let mut again = log.to_vec();
    again.push(text(
        event_id(2, 99),
        2,
        At::Installation,
        Value::Null,
        "needs_you.raised",
        serde_json::from_str::<Value>(&log[1]).unwrap()["data"].clone(),
    ));
    let inbox = inbox_of(&again);
    assert_eq!(inbox.number(item(2)), Some(Number(1)));
    assert_eq!(inbox.number(item(1)), Some(Number(2)));
    assert_eq!(inbox.entry(item(2)).unwrap().raised_by, event_id(2, 99));
    assert_eq!(inbox.entries().len(), 3, "an item raised twice is one item");

    // An answer to an item never raised makes no item.
    let inbox = inbox_of(&[answered(1, 9, person(), 0)]);
    assert!(inbox.entries().is_empty() && inbox.number(item(9)).is_none());
}

#[test]
fn a_decision_is_paired_with_its_request() {
    let log = [
        // By the harness's id, in the session 1.
        requested(1, 1, (1, 1), Some("call-1"), "Bash"),
        requested(1, 2, (1, 1), Some("call-2"), "Bash"),
        decided(2, 2, (1, 1), Some("call-2"), "deny"),
        // Without one, by the one call of its tool that stands before it, in the session 2.
        called(2, 3, (2, 2), Some("toolu-3"), "Bash"),
        requested(3, 3, (2, 2), None, "Bash"),
        called(4, 4, (2, 2), Some("toolu-4"), "Bash"),
        requested(5, 4, (2, 2), None, "Bash"),
        requested(5, 5, (2, 2), None, "Read"),
        decided(6, 6, (2, 2), Some("toolu-3"), "allow"),
        // The turn 3 of the session 3 ends with its request undecided.
        requested(6, 7, (3, 3), None, "Bash"),
        turn_ended(7, (3, 3)),
    ];
    let inbox = inbox_of(&log);
    let outcome = |minute, n, s, call| inbox.outcome(request_id(minute, n, s, call));
    assert_eq!(outcome(1, 1, 1, Some("call-1")), Outcome::Pending);
    assert_eq!(
        outcome(1, 2, 1, Some("call-2")),
        Outcome::Decided(PermissionVerdict::Deny)
    );
    assert_eq!(
        outcome(3, 3, 2, None),
        Outcome::Decided(PermissionVerdict::Allow)
    );
    assert_eq!(
        outcome(5, 4, 2, None),
        Outcome::Pending,
        "two calls stand for it"
    );
    assert_eq!(
        outcome(5, 5, 2, None),
        Outcome::Pending,
        "no call of its tool came before it"
    );
    assert_eq!(outcome(6, 7, 3, None), Outcome::Undecided);

    let unasked: Vec<_> = inbox
        .unasked()
        .iter()
        .map(|request| request.event)
        .collect();
    assert_eq!(
        unasked,
        [
            request_id(1, 1, 1, Some("call-1")),
            request_id(5, 4, 2, None),
            request_id(5, 5, 2, None)
        ]
    );
}

#[test]
fn a_call_that_ran_without_asking_answers_no_request() {
    // The adapter writes an `allow` for a call that never asked.
    let probe = [
        decided(1, 1, (1, 1), Some("toolu-a"), "allow"),
        requested(2, 2, (1, 1), None, "Bash"),
    ];
    let inbox = inbox_of(&probe);
    assert_eq!(inbox.outcome(request_id(2, 2, 1, None)), Outcome::Pending);

    // Its call came before the request, and so did its decision.
    let log = [
        called(1, 1, (1, 1), Some("toolu-a"), "Bash"),
        decided(2, 1, (1, 1), Some("toolu-a"), "allow"),
        requested(3, 2, (1, 1), None, "Bash"),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        inbox.outcome(request_id(3, 2, 1, None)),
        Outcome::Pending,
        "a call decided before the request is not the call that asks"
    );
    assert_eq!(
        inbox
            .unasked()
            .iter()
            .map(|request| request.event)
            .collect::<Vec<_>>(),
        [request_id(3, 2, 1, None)],
        "the person is asked"
    );

    // The call that asks is called after the one that ran, and is decided later.
    let mut later = log.to_vec();
    later.push(called(2, 3, (1, 1), Some("toolu-b"), "Bash"));
    later.push(decided(5, 3, (1, 1), Some("toolu-b"), "deny"));
    let inbox = inbox_of(&later);
    assert_eq!(
        inbox.outcome(request_id(3, 2, 1, None)),
        Outcome::Decided(PermissionVerdict::Deny)
    );
}

#[test]
fn two_calls_side_by_side_pair_the_request_with_its_own_call() {
    // The call that asks comes first; the other runs without asking and ends while it waits.
    let log = [
        called(1, 1, (1, 1), Some("toolu-a"), "Bash"),
        requested(2, 2, (1, 1), None, "Bash"),
        called(3, 3, (1, 1), Some("toolu-b"), "Bash"),
        decided(4, 3, (1, 1), Some("toolu-b"), "allow"),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        inbox.outcome(request_id(2, 2, 1, None)),
        Outcome::Pending,
        "a call made after the request is not the call that asks"
    );
    let mut answered = log.to_vec();
    answered.push(decided(5, 1, (1, 1), Some("toolu-a"), "deny"));
    let inbox = inbox_of(&answered);
    assert_eq!(
        inbox.outcome(request_id(2, 2, 1, None)),
        Outcome::Decided(PermissionVerdict::Deny)
    );

    // P2: both calls are made before the request; the first asks, and the second runs without
    // asking and ends with an `allow`. Two calls stand, so the request waits.
    let log = [
        called(1, 1, (1, 1), Some("toolu-a"), "Read"),
        called(2, 2, (1, 1), Some("toolu-b"), "Read"),
        requested(3, 3, (1, 1), None, "Read"),
        decided(4, 2, (1, 1), Some("toolu-b"), "allow"),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        inbox.outcome(request_id(3, 3, 1, None)),
        Outcome::Pending,
        "the allow of a call made beside it does not answer it"
    );

    // P10: both calls ask; the person allows one and refuses the other.
    let log = [
        called(1, 1, (1, 1), Some("toolu-a"), "Read"),
        called(2, 2, (1, 1), Some("toolu-b"), "Read"),
        requested(3, 3, (1, 1), None, "Read"),
        requested(4, 4, (1, 1), None, "Read"),
        decided(5, 1, (1, 1), Some("toolu-a"), "allow"),
        decided(6, 2, (1, 1), Some("toolu-b"), "deny"),
    ];
    let inbox = inbox_of(&log);
    for (minute, n) in [(3, 3), (4, 4)] {
        assert_eq!(
            inbox.outcome(request_id(minute, n, 1, None)),
            Outcome::Pending,
            "neither request takes a decision that may be of the other call"
        );
    }
}

#[test]
fn a_call_in_the_same_millisecond_as_its_request_comes_before_it() {
    let log = [
        called(1, 1, (1, 1), Some("toolu-a"), "Bash"),
        requested(1, 2, (1, 1), None, "Bash"),
        decided(2, 1, (1, 1), Some("toolu-a"), "deny"),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        inbox.outcome(request_id(1, 2, 1, None)),
        Outcome::Decided(PermissionVerdict::Deny)
    );
}

#[test]
fn a_decision_of_another_session_answers_no_request() {
    let log = [
        called(1, 1, (1, 1), Some("toolu-a"), "Bash"),
        requested(2, 2, (1, 1), None, "Bash"),
        requested(2, 3, (1, 1), Some("call-3"), "Bash"),
        // The same ids of the harness, decided in the session 2.
        decided(3, 4, (2, 1), Some("toolu-a"), "allow"),
        decided(3, 5, (2, 1), Some("call-3"), "allow"),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(inbox.outcome(request_id(2, 2, 1, None)), Outcome::Pending);
    assert_eq!(
        inbox.outcome(request_id(2, 3, 1, Some("call-3"))),
        Outcome::Pending
    );
}

#[test]
fn a_request_whose_call_cannot_be_found_waits() {
    let log = [
        // A call of another tool before it, decided after it.
        called(1, 1, (1, 1), Some("toolu-a"), "Bash"),
        requested(2, 2, (1, 1), None, "Read"),
        decided(3, 1, (1, 1), Some("toolu-a"), "allow"),
        // Two calls stand, of which the later names no id; the earlier is decided after it.
        called(0, 5, (3, 3), Some("toolu-e"), "Bash"),
        called(1, 5, (3, 3), None, "Bash"),
        requested(2, 6, (3, 3), None, "Bash"),
        decided(3, 5, (3, 3), Some("toolu-e"), "allow"),
        decided(3, 6, (3, 3), None, "allow"),
    ];
    let inbox = inbox_of(&log);
    for (n, s) in [(2, 1), (6, 3)] {
        assert_eq!(
            inbox.outcome(request_id(2, n, s, None)),
            Outcome::Pending,
            "the request {n} pairs with nothing"
        );
    }

    // The one call of its tool before it is of another turn, and decided after it.
    let log = [
        called(1, 3, (2, 9), Some("toolu-c"), "Bash"),
        requested(2, 4, (2, 2), None, "Bash"),
        decided(3, 3, (2, 9), Some("toolu-c"), "allow"),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        inbox.outcome(request_id(2, 4, 2, None)),
        Outcome::Pending,
        "a call of another turn is not its call"
    );
}

#[test]
fn a_request_with_an_id_pairs_by_its_id_alone() {
    let log = [
        called(1, 1, (1, 1), Some("call-other"), "Bash"),
        requested(1, 1, (1, 1), Some("call-1"), "Bash"),
        decided(2, 2, (1, 1), None, "allow"),
        decided(2, 3, (1, 1), Some("call-other"), "allow"),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        inbox.outcome(request_id(1, 1, 1, Some("call-1"))),
        Outcome::Pending,
        "neither a decision without an id nor one of another call decides it"
    );

    let mut log = log.to_vec();
    log.push(decided(5, 7, (1, 1), Some("call-1"), "deny"));
    let inbox = inbox_of(&log);
    assert_eq!(
        inbox.outcome(request_id(1, 1, 1, Some("call-1"))),
        Outcome::Decided(PermissionVerdict::Deny),
        "the decision of its id decides it"
    );
}

#[test]
fn hive_raises_an_item_for_each_request_that_waits() {
    let first = request_id(1, 1, 1, Some("call-1"));
    let asked = request_id(2, 2, 1, None);
    let log = [
        requested(1, 1, (1, 1), Some("call-1"), "Bash"),
        reported(1, first, (1, 1)),
        requested(2, 2, (1, 1), None, "Bash"),
        raised(
            2,
            2,
            At::Turn(1, 1),
            json!({"kind": "permission", "request": asked}),
            None,
        ),
        requested(3, 3, (2, 2), None, "Bash"),
        session_ended(4, 2),
    ];
    let inbox = inbox_of(&log);
    let raises = permissions(&inbox);
    assert_eq!(raises.len(), 1, "{raises:?}");
    let raise = &raises[0];
    assert_eq!(
        raise.id,
        Id::Derived(NeedsYouId::derived(session(1), &external("call-1")))
    );
    assert_eq!(raise.kind, NeedsYouKind::Permission { request: first });
    assert_eq!(
        raise.question,
        Question::Permission {
            tool: external("Bash"),
            asked: Some(serde_json::from_value(json!(BODY)).unwrap()),
        }
    );
    assert_eq!(
        (raise.session, raise.turn),
        (Some(session(1)), Some(turn(1)))
    );
    assert_eq!(raise.options.len(), 2);
}

/// As a question of the agent, the item of a request has the option that takes the words of the person in
/// the place of the yes, and is the same item in all else. Hive recommends no answer.
#[test]
fn the_item_of_a_request_as_a_question_takes_words_in_the_place_of_the_yes() {
    let inbox = inbox_of(&[requested(1, 1, (1, 1), Some("call-1"), "Ask")]);
    let permission = permissions(&inbox).remove(0);
    let question = permission.clone().as_question();
    let words = |raise: &Raise| -> Vec<String> {
        (raise.options.iter().map(|(text, _)| text.clone())).collect()
    };
    assert_eq!(words(&permission), ["allow", "deny"]);
    assert_eq!(words(&question), ["answer", "deny"]);
    assert_eq!(question.recommended, None);
    let options = permission.options.clone();
    assert_eq!(
        Raise {
            options,
            ..question
        },
        permission
    );
}

struct Idles(Vec<Idle>);

impl Waits for Idles {
    fn idle(&self) -> Vec<Idle> {
        self.0.clone()
    }
}

fn idle(s: u8, minute: i64) -> Idle {
    Idle {
        run: None,
        agent: None,
        session: session(s),
        ended_by: event_id(minute, 240),
        ended_at: at(minute),
    }
}

#[test]
fn hive_raises_an_item_for_a_launched_session_that_is_done() {
    let log = [
        launched(1, 1),
        launched(1, 2),
        raised(6, 2, At::Session(2), json!({"kind": "done"}), None),
    ];
    let inbox = inbox_of(&log);
    let waits = Idles(vec![idle(1, 5), idle(2, 5), idle(3, 5)]);
    let raises = done(&inbox, &waits);
    let sessions: Vec<_> = raises.iter().map(|raise| raise.session).collect();
    assert_eq!(
        sessions,
        [Some(session(1))],
        "one for the launched session without an item since its turn ended, none for a session \
         started by hand"
    );
    assert_eq!(raises[0].kind, NeedsYouKind::Done {});

    // A turn that ended after the item was raised asks again.
    let raises = done(&inbox, &Idles(vec![idle(2, 7)]));
    assert_eq!(raises.len(), 1);
}

#[test]
fn an_item_expires_at_its_deadline_unless_a_rule_took_it() {
    let log = [
        raised(1, 1, At::Installation, question(), Some(10)),
        raised(1, 2, At::Installation, question(), Some(10)),
        answered(2, 2, rule(), 0),
        raised(1, 3, At::Installation, question(), Some(20)),
    ];
    let inbox = inbox_of(&log);
    assert!(due(&inbox, at(9)).is_empty());
    assert_eq!(due(&inbox, at(10)), [Due::Expire { item: item(1) }]);
    assert_eq!(next(&inbox, at(9)), Some(at(10)));
    assert_eq!(next(&inbox, at(10)), Some(at(20)));
    assert_eq!(next(&inbox, at(20)), None);

    let mut log = log.to_vec();
    log.push(expired(10, 1));
    let inbox = inbox_of(&log);
    assert!(
        due(&inbox, at(10)).is_empty(),
        "an expired item is not due again"
    );
}

#[test]
fn an_item_is_withdrawn_when_its_cause_goes_away() {
    let decided_request = request_id(1, 1, 1, Some("call-1"));
    let ended_request = request_id(1, 2, 2, None);
    let prompted = event_id(6, 234);
    let log = [
        requested(1, 1, (1, 1), Some("call-1"), "Bash"),
        raised(
            1,
            1,
            At::Turn(1, 1),
            json!({"kind": "permission", "request": decided_request}),
            None,
        ),
        decided(3, 1, (1, 1), Some("call-1"), "allow"),
        requested(1, 2, (2, 2), None, "Bash"),
        raised(
            1,
            2,
            At::Turn(2, 2),
            json!({"kind": "permission", "request": ended_request}),
            Some(4),
        ),
        turn_ended(5, (2, 2)),
        raised(1, 3, At::Session(3), json!({"kind": "done"}), None),
        turn_started(6, (3, 4)),
        raised(1, 4, At::Session(4), question(), None),
        session_ended(7, 4),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        due(&inbox, at(7)),
        [
            Due::Withdraw {
                item: item(1),
                cause: decided_id(3, 1, 1, Some("call-1"))
            },
            Due::Expire { item: item(2) },
            Due::Withdraw {
                item: item(3),
                cause: prompted
            },
            Due::Withdraw {
                item: item(4),
                cause: event_id(7, 224)
            },
        ],
        "the deadline of the item 2 came before the end of its turn"
    );
    assert_eq!(due(&inbox, at(2)), [], "nothing is due before its time");

    // What the tick wrote closes the items: none waits, and nothing is due again.
    let mut written = log.to_vec();
    written.extend([
        withdrawn(7, 1, decided_id(3, 1, 1, Some("call-1"))),
        expired(7, 2),
        withdrawn(7, 3, prompted),
        withdrawn(7, 4, event_id(7, 224)),
    ]);
    let inbox = inbox_of(&written);
    assert!(inbox.waiting().is_empty(), "{:?}", inbox.waiting());
    assert_eq!(due(&inbox, at(8)), [], "a withdrawn item is not due again");

    let mut later = log.to_vec();
    later.push(raised(
        1,
        5,
        At::Turn(2, 2),
        json!({"kind": "permission", "request": ended_request}),
        Some(6),
    ));
    let inbox = inbox_of(&later);
    assert!(
        due(&inbox, at(7)).contains(&Due::Withdraw {
            item: item(5),
            cause: event_id(5, 242)
        }),
        "the cause before the deadline withdraws"
    );

    // A cause at the time of the deadline withdraws.
    let mut tie = log.to_vec();
    tie.push(raised(
        1,
        6,
        At::Turn(2, 2),
        json!({"kind": "permission", "request": ended_request}),
        Some(5),
    ));
    let inbox = inbox_of(&tie);
    assert!(
        due(&inbox, at(7)).contains(&Due::Withdraw {
            item: item(6),
            cause: event_id(5, 242)
        }),
        "the cause wins over a deadline at its time: {:?}",
        due(&inbox, at(7))
    );
}

#[test]
fn a_failure_and_a_secret_outlive_their_session() {
    let log = [
        session_ended(1, 1),
        raised(
            2,
            1,
            At::Session(1),
            json!({"kind": "failure", "cause": {"kind": "crashed"}}),
            None,
        ),
        raised(
            2,
            2,
            At::Session(1),
            json!({"kind": "secret", "secret": {"kind": "handle", "handle": "vault:invented/key"}}),
            None,
        ),
        raised(2, 3, At::Session(1), question(), None),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(
        due(&inbox, at(3)),
        [Due::Withdraw {
            item: item(3),
            cause: event_id(1, 221)
        }],
        "only the question waited on the session"
    );
    assert_eq!(inbox.waiting().len(), 3);
}

/// A log with every kind the inbox reads, causes and closings that cross, raises twice and late.
fn a_log() -> Vec<String> {
    let request = request_id(1, 1, 1, Some("call-1"));
    let bare = request_id(2, 2, 2, None);
    vec![
        launched(0, 1),
        turn_started(1, (1, 1)),
        requested(1, 1, (1, 1), Some("call-1"), "Bash"),
        reported(1, request, (1, 1)),
        raised(
            1,
            1,
            At::Turn(1, 1),
            json!({"kind": "permission", "request": request}),
            Some(9),
        ),
        answered(2, 1, rule(), 0),
        decided(2, 1, (1, 1), Some("call-1"), "allow"),
        requested(2, 2, (2, 2), None, "Bash"),
        requested(2, 3, (2, 2), None, "Bash"),
        decided(3, 4, (2, 2), None, "deny"),
        // The requests without an id are of the call before them; another call of the turn ran.
        called(1, 5, (2, 2), Some("toolu-5"), "Bash"),
        decided(3, 5, (2, 2), Some("toolu-5"), "allow"),
        called(3, 6, (2, 2), Some("toolu-6"), "Bash"),
        decided(3, 6, (2, 2), Some("toolu-6"), "allow"),
        raised(
            2,
            2,
            At::Turn(2, 2),
            json!({"kind": "permission", "request": bare}),
            None,
        ),
        turn_ended(4, (2, 2)),
        withdrawn(4, 2, event_id(4, 242)),
        raised(3, 3, At::Installation, question(), Some(6)),
        answered(4, 3, rule(), 0),
        answered(5, 3, person(), 1),
        expired(6, 3),
        deferred(4, 3, 8, 182),
        deferred(4, 3, 9, 183),
        raised(5, 4, At::Session(1), json!({"kind": "done"}), None),
        raised(4, 4, At::Session(1), json!({"kind": "done"}), None),
        turn_started(6, (1, 5)),
        session_ended(8, 2),
        answered(1, 9, person(), 0),
    ]
}

#[test]
fn the_inbox_keeps_the_order_of_arrival_rule() {
    let log = a_log();
    let inbox = inbox_of(&log);
    assert_eq!(inbox.entries().len(), 4, "the log raises four items");
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
}

/// The harness's id or name of the tests.
fn external(text: &str) -> ExternalId {
    serde_json::from_value(json!(text)).expect("an id of the harness")
}
