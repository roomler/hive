//! The index of what waits gives the answers of the walk over every item: generated logs that mix requests with and
//! without the harness's id, calls, decisions, turns, ends of sessions, raises, answers, expiries, withdrawals and
//! deferrals are read through the index and through the walk that the inbox made before it, and both give the same
//! items that wait, the same requests that wait for an item or for another one, the same raises, the same things due,
//! the same next deadline, the same answered permissions whose request waits still, and the same items about a limit.

use std::collections::BTreeSet;

use hive_core::event::EventId;
use hive_core::needs::NeedsYouKind;
use hive_core::time::Timestamp;
use serde_json::{Value, json};

use super::super::due::{Due, cause, due, next};
use super::super::item::{Entry, Outcome, State};
use super::super::record::Inbox;
use super::super::source::{done, permissions};
use super::gone_on::{goes_on_in, taken_up};
use super::*;

/// A generator of numbers that is the same on every run: no randomness of the system.
struct Draws(u64);

impl Draws {
    /// A number below `below`.
    fn below(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }

    /// One of `among`.
    fn of<T: Copy>(&mut self, among: &[T]) -> T {
        let place = usize::try_from(self.below(u64::try_from(among.len()).unwrap())).unwrap();
        among[place]
    }
}

/// The sessions of a generated log, and the turns, each of one session.
const SESSIONS: u8 = 4;
const TURNS: u8 = 12;
const ITEMS: u8 = 40;

fn session_of(turn: u8) -> u8 {
    (turn - 1) % SESSIONS + 1
}

/// An item that is due to be withdrawn in the minute `minute`, by its number, with the event that took its cause away.
fn gone(log: &[String], minute: i64) -> Option<(u8, EventId)> {
    let due = due(&inbox_of(log), at(minute)).into_iter();
    let mut gone = due.filter_map(|due| match due {
        Due::Withdraw { item: id, cause } => Some(((1..=ITEMS).find(|n| item(*n) == id)?, cause)),
        Due::Expire { .. } => None,
    });
    gone.next()
}

/// A log of `events` events of every kind that the inbox reads, one a minute, with the ids of
/// its requests and of its events.
fn generated(seed: u64, events: i64) -> (Vec<String>, Vec<EventId>) {
    let mut draw = Draws(seed);
    let (mut log, mut requests, mut causes) = (Vec::new(), Vec::new(), Vec::new());
    // The session that ended last.
    let mut ended = 1;
    let mut seen = BTreeSet::new();
    let calls = ["c1", "c2", "c3", "c4", "c5", "c6"];
    let tools = ["Bash", "Read"];
    for minute in 1..=events {
        let t = u8::try_from(draw.below(u64::from(TURNS)) + 1).unwrap();
        let s = session_of(t);
        let n = u8::try_from(draw.below(u64::from(ITEMS)) + 1).unwrap();
        let call = if draw.below(3) == 0 {
            None
        } else {
            Some(draw.of(&calls))
        };
        let text = match draw.below(18) {
            0 => turn_started(minute, (s, t)),
            1 | 2 => called(minute, 1, (s, t), call, draw.of(&tools)),
            3 | 4 => {
                let asked = requested(minute, 1, (s, t), call, draw.of(&tools));
                let source = draw.of(&["hook", "launch_stream"]);
                asked.replace(r#""source":"hook""#, &format!(r#""source":"{source}""#))
            }
            5 | 6 => decided(minute, 1, (s, t), call, draw.of(&["allow", "deny"])),
            7..=9 => {
                let place = draw.of(&[At::Installation, At::Session(s), At::Turn(s, t)]);
                // A failure sits at the session that crashed.
                let (place, kind) = match (draw.below(5), requests.last()) {
                    (0, Some(request)) => {
                        (place, json!({"kind": "permission", "request": request}))
                    }
                    (1, _) => (place, json!({"kind": "done"})),
                    (2, _) => (
                        At::Session(s),
                        json!({"kind": "failure", "cause": {"kind": "crashed"}}),
                    ),
                    (3, _) => (
                        place,
                        json!({"kind": "limit", "used_up": null, "move_to": null, "window": null}),
                    ),
                    _ => (place, question()),
                };
                let later = i64::try_from(draw.below(20)).unwrap();
                let deadline = (draw.below(2) == 0).then_some(minute + 1 + later);
                raised(minute, n, place, kind, deadline)
            }
            10 => answered(
                minute,
                n,
                if draw.below(2) == 0 { person() } else { rule() },
                0,
            ),
            11 => expired(minute, n),
            12 => {
                let any = causes.last().copied().unwrap_or_else(|| event_id(0, 1));
                let (n, cause) = gone(&log, minute).unwrap_or((n, any));
                withdrawn(minute, n, cause)
            }
            13 => deferred(minute, n, minute + 10, 1),
            14 => turn_ended(minute, (s, t)),
            _ => match draw.below(6) {
                0 => session_ended(minute, s),
                1 => launched(minute, s),
                2 => taken_up(minute, 240, s),
                3 => goes_on_in(s, minute, 240, &person()),
                _ => goes_on_in(ended, minute, 240, &Value::Null),
            },
        };
        // An id derived from the harness's id of a call comes once: a second is a turn that starts.
        let id: EventId =
            serde_json::from_value(serde_json::from_str::<Value>(&text).unwrap()["id"].clone())
                .unwrap();
        let text = if seen.insert(id) {
            text
        } else {
            turn_started(minute, (s, t))
        };
        if text.contains(r#""kind":"permission.requested""#) {
            requests.push(id);
        }
        if text.contains(r#""kind":"session.ended""#) {
            ended = s;
        }
        let id: Value = serde_json::from_str::<Value>(&text).unwrap()["id"].clone();
        causes.push(serde_json::from_value(id).unwrap());
        log.push(text);
    }
    (log, requests)
}

/// The items that wait, as the walk over every item gave them.
fn waiting_walked(inbox: &Inbox) -> Vec<Entry> {
    let mut entries = inbox.entries();
    entries.retain(|entry| entry.state().waits());
    entries
}

/// The requests that no item is about, but one that went with an end of the session in `log`, and that wait, as the
/// walk over every request gave them.
fn unasked_walked(inbox: &Inbox, requests: &[EventId], log: &[String]) -> Vec<EventId> {
    let ends: BTreeSet<(EventId, SessionId)> = (log.iter())
        .map(|text| serde_json::from_str::<Value>(text).expect("JSON"))
        .filter(|event| event["kind"] == "session.ended")
        .map(|event| {
            let id = serde_json::from_value(event["id"].clone()).expect("an id");
            (
                id,
                serde_json::from_value(event["session"].clone()).expect("a session"),
            )
        })
        .collect();
    let went = |item: &NeedsYouId, session: SessionId| match inbox.entry(*item).map(|of| of.state())
    {
        Some(State::Withdrawn { cause, .. }) => ends.contains(&(cause, session)),
        _ => false,
    };
    let mut unasked: Vec<(Timestamp, EventId)> = requests
        .iter()
        .filter_map(|id| inbox.request(*id))
        .filter(|request| {
            let items = inbox.items_about(request.event);
            items.iter().all(|item| went(item, request.session))
        })
        .filter(|request| inbox.outcome(request.event) == Outcome::Pending)
        .filter(|request| inbox.on_stream(request.event) || !inbox.launched(request.session))
        .map(|request| (request.at, request.event))
        .collect();
    unasked.sort_unstable();
    unasked.dedup();
    unasked.into_iter().map(|(_, id)| id).collect()
}

/// The permissions with an answer in force whose request waits still, as the walk over every item gives
/// them.
fn answered_walked(inbox: &Inbox) -> Vec<Entry> {
    let mut entries = inbox.entries();
    entries.retain(|entry| {
        let NeedsYouKind::Permission { request } = &entry.raised.kind else {
            return false;
        };
        let waits =
            inbox.request(*request).is_some() && inbox.outcome(*request) == Outcome::Pending;
        waits && matches!(entry.state(), State::Taken(_) | State::Answered(_))
    });
    entries
}

/// The items about a limit, as the walk over every item gives them.
fn limits_walked(inbox: &Inbox) -> Vec<Entry> {
    let mut entries = inbox.entries();
    entries.retain(|entry| matches!(entry.raised.kind, NeedsYouKind::Limit { .. }));
    entries
}

/// What falls due, as the walk over every item gave it.
fn due_walked(inbox: &Inbox, now: Timestamp) -> Vec<Due> {
    waiting_walked(inbox)
        .iter()
        .filter_map(|entry| {
            let item = entry.raised.id;
            let cause = cause(inbox, entry).filter(|(at, _)| *at <= now);
            let deadline = entry
                .raised
                .deadline
                .filter(|deadline| *deadline <= now && entry.state() == State::Open);
            match (cause, deadline) {
                (Some((at, _)), Some(deadline)) if deadline < at => Some(Due::Expire { item }),
                (Some((_, cause)), _) => Some(Due::Withdraw { item, cause }),
                (None, Some(_)) => Some(Due::Expire { item }),
                (None, None) => None,
            }
        })
        .collect()
}

/// The next deadline, as the walk over every item gave it.
fn next_walked(inbox: &Inbox, now: Timestamp) -> Option<Timestamp> {
    waiting_walked(inbox)
        .iter()
        .filter(|entry| entry.state() == State::Open)
        .filter_map(|entry| entry.raised.deadline)
        .filter(|deadline| *deadline > now)
        .min()
}

/// The sessions done, as the walk over every item gave them.
fn done_walked(inbox: &Inbox, idles: &Idles) -> Vec<Option<hive_core::id::SessionId>> {
    let entries = inbox.entries();
    idles
        .0
        .iter()
        .filter(|idle| inbox.launched(idle.session))
        .filter(|idle| {
            !entries.iter().any(|entry| {
                matches!(entry.raised.kind, NeedsYouKind::Done {})
                    && entry.session == Some(idle.session)
                    && entry.raised_at >= idle.ended_at
            })
        })
        .map(|idle| Some(idle.session))
        .collect()
}

/// Every answer of the inbox, read through the index and through the walk, at every `now` of the
/// log: equal, over logs of many seeds and of each length up to the whole.
#[test]
fn the_index_of_what_waits_gives_the_answers_of_the_walk_over_every_item() {
    let (mut waited, mut again) = ((0, 0, 0, 0, 0, 0), 0);
    for seed in 0..80 {
        let (log, requests) = generated(seed, 160);
        for length in [20, 60, 100, 160] {
            let inbox = inbox_of(&log[..length]);
            let waiting = inbox.waiting();
            assert_eq!(
                waiting,
                waiting_walked(&inbox),
                "seed {seed}, {length} events"
            );
            let answered = inbox.answered();
            assert_eq!(
                answered,
                answered_walked(&inbox),
                "seed {seed}, {length} events"
            );
            let limits = inbox.limits();
            assert_eq!(
                limits,
                limits_walked(&inbox),
                "seed {seed}, {length} events"
            );
            let unasked: Vec<EventId> = inbox.unasked().iter().map(|asked| asked.event).collect();
            assert_eq!(
                unasked,
                unasked_walked(&inbox, &requests, &log[..length]),
                "seed {seed}, {length} events"
            );
            assert_eq!(
                permissions(&inbox).len(),
                unasked.len(),
                "a raise for each request that waits"
            );
            let idles = Idles((1..=SESSIONS).map(|s| idle(s, 30)).collect());
            let sessions: Vec<_> = done(&inbox, &idles)
                .iter()
                .map(|raise| raise.session)
                .collect();
            assert_eq!(sessions, done_walked(&inbox, &idles), "seed {seed}");
            for now in [0, 10, 40, 90, 170, 400] {
                let now = at(now);
                assert_eq!(
                    due(&inbox, now),
                    due_walked(&inbox, now),
                    "seed {seed}, {now}"
                );
                assert_eq!(
                    next(&inbox, now),
                    next_walked(&inbox, now),
                    "seed {seed}, {now}"
                );
            }
            for entry in inbox.entries() {
                assert_eq!(
                    inbox
                        .number(entry.raised.id)
                        .and_then(|n| inbox.by_number(n)),
                    Some(entry.raised.id),
                    "seed {seed}: a number names its item"
                );
            }
            waited.0 += waiting.len();
            waited.1 += unasked.len();
            waited.2 += inbox.entries().len() - waiting.len();
            waited.3 += due(&inbox, at(170)).len();
            waited.4 += answered.len();
            waited.5 += limits.len();
            let went = |request: &&EventId| !inbox.items_about(**request).is_empty();
            again += unasked.iter().filter(went).count();
        }
    }
    // The logs hold every case: items that wait and that closed, requests that wait, things due,
    // permissions that were answered while their request waits, and items about a limit.
    assert!(
        waited.0 > 100 && waited.1 > 20 && waited.2 > 100 && waited.3 > 20,
        "{waited:?}"
    );
    assert!(waited.4 > 20 && waited.5 > 100, "{waited:?}");
    assert!(
        again > 0,
        "a request whose item went with an end that was taken back"
    );
}

/// An item about a limit stands once among those, by its earliest raise, also where that comes after a later
/// one, and not where the earliest raise is about something else.
#[test]
fn an_item_about_a_limit_stands_where_its_earliest_raise_puts_it() {
    let limit = || json!({"kind": "limit", "used_up": null, "move_to": null, "window": null});
    let raise = |minute, n, kind| raised(minute, n, At::Installation, kind, None);
    let of = |log: &[String]| {
        let limits = inbox_of(log).limits();
        let ids = limits.iter().map(|entry| entry.raised.id);
        ids.collect::<Vec<_>>()
    };
    let mut log = vec![raise(5, 1, limit()), raise(3, 2, limit())];
    assert_eq!(of(&log), [item(2), item(1)]);
    log.push(raise(2, 1, limit()));
    assert_eq!(of(&log), [item(1), item(2)]);
    log.push(raise(1, 2, question()));
    assert_eq!(of(&log), [item(1)]);
}

/// The index depends only on the set of events: a generated log, taken in any order, gives the
/// same inbox.
#[test]
fn the_index_keeps_the_order_of_arrival_rule() {
    let (log, _) = generated(7, 60);
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
}
