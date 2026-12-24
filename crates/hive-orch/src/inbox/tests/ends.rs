//! What ends the wait of a request that nobody decided, and of the other items that wait on a session:
//! the end of what waits, and no end of another one or of an earlier time.

use hive_core::event::agent;

use super::*;

/// The worker `w` inside the session `s`.
fn worker(s: u8, w: &str) -> AgentId {
    AgentId::worker(session(s), &external(w))
}

/// The event `text` with the worker `w` of the session `s` as its agent.
pub(super) fn of_worker(text: &str, s: u8, w: &str) -> String {
    let mut event: Value = serde_json::from_str(text).expect("an event");
    event["agent"] = json!(worker(s, w));
    event.to_string()
}

/// The end of the worker `w` of the session `s`, which names the session as its key alone.
pub(super) fn finished(minute: i64, s: u8, w: &str) -> String {
    let id = EventId::derived(&EventKey {
        session: session(s),
        kind: KindName::of::<agent::Finished>(),
        harness_id: external(w),
    });
    let data = json!({"outcome": "done", "worker": {"session": session(s), "harness_id": w}});
    let text = text(
        id,
        minute,
        At::Session(s),
        Value::Null,
        "agent.finished",
        data,
    );
    let mut event: Value = serde_json::from_str(&of_worker(&text, s, w)).expect("an event");
    event["session"] = Value::Null;
    event.to_string()
}

/// A further end of a turn, beside [`turn_ended`].
fn ended_again(minute: i64, (s, t): (u8, u8)) -> String {
    text(
        event_id(minute, 210 + t),
        minute,
        At::Turn(s, t),
        Value::Null,
        "turn.ended",
        json!({"cause": {"kind": "finished"}}),
    )
}

/// The session `s` goes on after its end.
pub(super) fn resumed(minute: i64, s: u8) -> String {
    text(
        event_id(minute, 170 + s),
        minute,
        At::Session(s),
        Value::Null,
        "session.resumed",
        json!({"rotation": null, "placement": null}),
    )
}

/// The item `n` about the request of the call `call` of the session 1.
fn about(minute: i64, n: u8, call: &str) -> String {
    let request = request_id(minute, n, 1, Some(call));
    let kind = json!({"kind": "permission", "request": request});
    raised(minute, n, At::Turn(1, 1), kind, None)
}

/// What the inbox of `log` raises items for.
fn asks(log: &[String]) -> Vec<EventId> {
    let inbox = inbox_of(log);
    let mut asks: Vec<_> = inbox.unasked().iter().map(|one| one.event).collect();
    asks.sort_unstable();
    asks
}

/// What is due an hour later, of the inbox of `log` and `then`.
fn then(log: &[String], then: &[String]) -> Vec<Due> {
    due(&inbox_of(&[log, then].concat()), at(60))
}

#[test]
fn a_request_of_a_worker_waits_on_after_the_turn_that_launched_it() {
    let one = request_id(2, 1, 1, Some("call-1"));
    let before = of_worker(&requested(2, 1, (1, 1), Some("call-1"), "Bash"), 1, "w1");
    let after = of_worker(&requested(4, 2, (1, 1), Some("call-2"), "Bash"), 1, "w1");
    let other = request_id(4, 2, 1, Some("call-2"));
    let of_turn = requested(2, 3, (1, 1), Some("call-3"), "Bash");
    let mut both = vec![one, other];
    both.sort_unstable();
    let log = [before, of_turn, turn_ended(3, (1, 1)), after];
    assert_eq!(
        asks(&log),
        both,
        "the request of the turn's own agent ended with it"
    );
    let inbox = inbox_of(&log);
    assert_eq!(inbox.outcome(one), Outcome::Pending);
    let own = request_id(2, 3, 1, Some("call-3"));
    assert_eq!(inbox.outcome(own), Outcome::Undecided);

    // An item about it stays until the worker ends, whoever else ends.
    let with_items = [&log[..], &[about(4, 1, "call-1"), about(4, 2, "call-2")]].concat();
    assert_eq!(then(&with_items, &[]), []);
    let others = [
        finished(5, 1, "w2"),
        ended_again(6, (1, 1)),
        session_ended(6, 2),
    ];
    assert_eq!(then(&with_items, &others), []);
    let withdraw = |n, cause| Due::Withdraw {
        item: item(n),
        cause,
    };
    let end = finished(7, 1, "w1");
    let id = serde_json::from_str::<Value>(&end).unwrap()["id"].clone();
    let id: EventId = serde_json::from_value(id).unwrap();
    assert_eq!(
        then(&with_items, &[end]),
        [withdraw(1, id), withdraw(2, id)]
    );
    let session = session_ended(8, 1);
    let ended = event_id(8, 221);
    assert_eq!(
        then(&with_items, &[session]),
        [withdraw(1, ended), withdraw(2, ended)]
    );
    let allowed = decided(8, 1, (1, 1), Some("call-1"), "allow");
    let decision = decided_id(8, 1, 1, Some("call-1"));
    assert_eq!(then(&with_items, &[allowed]), [withdraw(1, decision)]);
}

/// A worker that the session takes up again asks after its end, and its harness ends it a second time
/// under the same id.
#[test]
fn an_end_before_a_request_ends_nothing_of_it() {
    let call = request_id(4, 1, 1, Some("call-1"));
    let asked = requested(4, 1, (1, 1), Some("call-1"), "Bash");
    // A hook of the person kept the agent going at the first end of the turn.
    let log = [turn_ended(3, (1, 1)), asked.clone()];
    assert_eq!(asks(&log), [call]);
    let again = [&log[..], &[ended_again(5, (1, 1))]].concat();
    assert_eq!(asks(&again), []);
    // One at the time of the request ends it.
    let same = [asked.clone(), ended_again(4, (1, 1))];
    assert_eq!(asks(&same), []);

    let of_one = of_worker(&asked, 1, "w1");
    let worker = [finished(3, 1, "w1"), of_one.clone()];
    assert_eq!(asks(&worker), [call]);
    assert_eq!(asks(&[of_one, finished(4, 1, "w1")]), []);

    let session = [session_ended(3, 1), resumed(3, 1), asked.clone()];
    assert_eq!(asks(&session), [call]);
    assert_eq!(asks(&[&session[..], &[session_ended(4, 1)]].concat()), []);

    // Nor does it take the item about the request away, also where nothing says that the session went
    // on but the request itself.
    let ends = [turn_ended(3, (1, 1)), session_ended(3, 1)];
    let log = [&ends[..], &[asked, about(4, 1, "call-1")]].concat();
    assert_eq!(then(&log, &[]), []);
}

/// Several ends may come after a request. The first of them, by its time, ended it, and the item names that
/// one as its cause, of whichever kind it is and in whatever order they came.
#[test]
fn the_first_end_after_a_request_is_the_cause() {
    let asked = requested(2, 1, (1, 1), Some("call-1"), "Bash");
    let log = [asked, about(2, 1, "call-1")];
    let (turn, session) = (event_id(4, 241), event_id(3, 221));
    for (ends, cause) in [
        (
            [
                turn_ended(4, (1, 1)),
                ended_again(5, (1, 1)),
                session_ended(6, 1),
            ],
            turn,
        ),
        (
            [
                session_ended(6, 1),
                ended_again(5, (1, 1)),
                turn_ended(4, (1, 1)),
            ],
            turn,
        ),
        (
            [
                turn_ended(4, (1, 1)),
                session_ended(5, 1),
                session_ended(3, 1),
            ],
            session,
        ),
    ] {
        let withdraw = Due::Withdraw {
            item: item(1),
            cause,
        };
        assert_eq!(then(&log, &ends), [withdraw], "Inbox::ended: {ends:?}");
    }
}

#[test]
fn a_session_that_goes_on_after_its_end_keeps_what_was_raised_since() {
    let done = |minute, n| raised(minute, n, At::Session(1), json!({"kind": "done"}), None);
    let asks = |minute, n| raised(minute, n, At::Session(1), question(), None);
    let withdraw = |n, minute| Due::Withdraw {
        item: item(n),
        cause: event_id(minute, 221),
    };
    let log = [
        done(1, 1),
        session_ended(2, 1),
        resumed(3, 1),
        done(4, 2),
        asks(4, 3),
    ];
    assert_eq!(then(&log, &[]), [withdraw(1, 2)]);
    let ended = [session_ended(5, 1)];
    assert_eq!(
        then(&log, &ended),
        [withdraw(1, 2), withdraw(2, 5), withdraw(3, 5)]
    );
    // The last time that it went on counts, also where that is the time of the item.
    let twice = [
        session_ended(2, 1),
        resumed(3, 1),
        session_ended(4, 1),
        resumed(5, 1),
        done(6, 1),
        asks(5, 2),
    ];
    assert_eq!(then(&twice, &[]), []);
    // An item that Hive wrote a moment after the end, of a session that did not go on, goes with it.
    let late = [session_ended(2, 1), done(3, 1)];
    assert_eq!(then(&late, &[]), [withdraw(1, 2)]);
    assert_eq!(then(&late, &[resumed(4, 1)]), [withdraw(1, 2)]);

    // A turn that starts after the end says that the session goes on as a resume does. One of before the end
    // or of after the item says nothing, nor does one of another session.
    let turned = |minute, s| {
        [
            session_ended(2, 1),
            turn_started(minute, (s, 1)),
            asks(4, 1),
        ]
    };
    assert_eq!(then(&turned(3, 1), &[]), []);
    assert_eq!(then(&turned(3, 1), &ended), [withdraw(1, 5)]);
    for (minute, s) in [(1, 1), (5, 1), (3, 2)] {
        assert_eq!(
            then(&turned(minute, s), &[]),
            [withdraw(1, 2)],
            "{minute} of {s}"
        );
    }
    // The later of a resume and of a start of a turn counts.
    let both = [
        resumed(1, 1),
        session_ended(2, 1),
        turn_started(3, (1, 1)),
        done(4, 1),
    ];
    assert_eq!(then(&both, &[]), []);
    let both = [
        turn_started(1, (1, 1)),
        session_ended(2, 1),
        resumed(3, 1),
        done(4, 1),
    ];
    assert_eq!(then(&both, &[]), []);
}

#[test]
fn what_ended_is_the_same_whatever_the_order_in_which_it_came() {
    let log = [
        of_worker(&requested(2, 1, (1, 1), Some("call-1"), "Bash"), 1, "w1"),
        of_worker(&requested(4, 2, (1, 1), Some("call-2"), "Bash"), 1, "w1"),
        of_worker(&requested(5, 3, (1, 1), Some("call-3"), "Bash"), 1, "w2"),
        requested(4, 4, (1, 1), Some("call-4"), "Bash"),
        turn_ended(3, (1, 1)),
        ended_again(6, (1, 1)),
        finished(4, 1, "w1"),
        session_ended(4, 1),
        resumed(5, 1),
        about(5, 3, "call-3"),
        raised(6, 5, At::Session(1), json!({"kind": "done"}), None),
        session_ended(7, 1),
        turn_started(8, (1, 2)),
        raised(9, 6, At::Session(1), question(), None),
    ];
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
}
