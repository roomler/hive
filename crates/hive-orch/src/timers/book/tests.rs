//! The tests of the book of timers.

use hive_core::id::{RANDOM_BYTES, SessionId};
use hive_core::time::Duration;
use proptest::prelude::*;

use super::*;
use crate::timers::record::{CancelWhy, Cancelled, Late, LateCause, Set, TimerOutcome};

/// The instant `millis` after the start of every test.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).unwrap()
}

/// The timer of the number `n`.
fn timer(n: u8) -> TimerId {
    TimerId::new(at(0), [n; RANDOM_BYTES])
}

/// The job of every test.
fn job() -> JobName {
    "limits".parse().unwrap()
}

/// The id of the event of the number `n`.
fn event(n: u8) -> [u8; 16] {
    [n; 16]
}

/// The set of a timer, due at `due`.
fn set(n: u8, due: i64) -> Record {
    Record::Set(Set {
        timer: timer(n),
        job: job(),
        key: None,
        due: at(due),
    })
}

/// The firing of a timer due at `due`, begun at `began`.
fn fired(n: u8, due: i64, began: i64) -> Record {
    let by = Duration::from_millis(u64::try_from(began - due).unwrap()).unwrap();
    Record::Fired(Fired {
        timer: timer(n),
        job: job(),
        due: at(due),
        began: at(began),
        late: (began > due).then_some(Late {
            by,
            cause: LateCause::Away,
        }),
        outcome: TimerOutcome::Ran,
    })
}

/// The cancelling of a timer.
fn cancelled(n: u8) -> Record {
    Record::Cancelled(Cancelled {
        timer: timer(n),
        job: job(),
        why: CancelWhy::Unwanted,
    })
}

/// A timer is live from its set to its end, by a firing or a cancelling, and the live timers come
/// in the order of their due time.
#[test]
fn the_book_holds_a_timer_live_from_its_set_to_its_end() {
    let mut book = Book::new();
    assert_eq!(book.next(), None);
    book.take(at(0), Place::default(), event(1), set(1, 500));
    book.take(at(1), Place::default(), event(2), set(2, 300));
    let live: Vec<_> = book.live().into_iter().map(|(id, _)| id).collect();
    assert_eq!(live, [timer(2), timer(1)]);
    assert_eq!(book.next(), Some(at(300)));
    assert_eq!(book.of(&job(), &Place::default(), None), Some(timer(2)));
    book.take(at(310), Place::default(), event(3), fired(2, 300, 305));
    assert!(book.ended(timer(2)));
    assert_eq!(book.next(), Some(at(500)));
    assert_eq!(book.fired(&job()).len(), 1);
    book.take(at(400), Place::default(), event(4), cancelled(1));
    assert!(book.live().is_empty());
    assert_eq!(book.fired(&job()).len(), 1);
    assert_eq!(book.twice(), 0);
    let session = Place {
        session: Some(SessionId::new(at(0), [9; RANDOM_BYTES])),
        ..Place::default()
    };
    book.take(at(500), session, event(5), set(3, 900));
    assert_eq!(book.of(&job(), &Place::default(), None), None);
    assert_eq!(book.of(&job(), &session, None), Some(timer(3)));
}

/// An end that comes before its set ends the timer when the set comes, so the timer is never
/// live.
#[test]
fn an_end_before_its_set_ends_it_when_the_set_comes() {
    let mut book = Book::new();
    book.take(at(310), Place::default(), event(2), fired(1, 300, 305));
    assert!(book.ended(timer(1)));
    assert!(book.live().is_empty());
    book.take(at(0), Place::default(), event(1), set(1, 300));
    assert!(book.live().is_empty());
    assert_eq!(book.entry(timer(1)).map(|entry| entry.due), Some(at(300)));
    assert_eq!(book.fired(&job()).len(), 1);
}

/// Of two ends of one timer the earliest by time, then by id, counts, whatever order they come
/// in; the other is counted apart.
#[test]
fn two_ends_of_one_timer_count_once_and_are_counted_apart() {
    let ends = [
        (at(310), event(3), fired(1, 300, 305)),
        (at(320), event(4), cancelled(1)),
    ];
    for order in [[0, 1], [1, 0]] {
        let mut book = Book::new();
        book.take(at(0), Place::default(), event(1), set(1, 300));
        for n in order {
            let (when, id, record) = ends[n].clone();
            book.take(when, Place::default(), id, record);
        }
        assert_eq!(book.twice(), 1);
        let end = book.end(timer(1)).unwrap();
        assert_eq!((end.at, end.event), (at(310), event(3)));
        assert_eq!(book.fired(&job()).len(), 1);
    }
    let mut book = Book::new();
    book.take(at(310), Place::default(), event(5), cancelled(1));
    book.take(at(310), Place::default(), event(4), fired(1, 300, 305));
    assert_eq!(book.end(timer(1)).unwrap().event, event(4));
}

/// The book reads an event from its stored text, by its kind and its data, with the place of its
/// envelope, and leaves a text of another kind or of data that is not of its form.
#[test]
fn the_book_reads_a_stored_event_by_its_kind_and_its_data() {
    let text = |kind: &str, data: &str| {
        format!(
            r#"{{"id":"019af463-8f9b-7007-8203-040506070809","at":"2026-12-06T15:25:00.000Z","node":"019af463-8f9b-7005-8203-040506070809","source":"hive","run":null,"agent":null,"session":"019af463-8f9b-7003-8203-040506070809","turn":null,"actor":null,"kind":"{kind}","version":1,"data":{data}}}"#
        )
    };
    let data = format!(
        r#"{{"timer":"{}","job":"handoff","key":"0193f4a2","due":"2026-12-06T15:30:00.000Z"}}"#,
        timer(1)
    );
    let mut book = Book::new();
    book.take_text(&text("run.started", &data));
    book.take_text(&text("timer.set", r#"{"timer":"a timer"}"#));
    book.take_text("not an event");
    assert!(book.live().is_empty());
    book.take_text(&text("timer.set", &data));
    let live = book.live();
    let (id, entry) = live.first().expect("a live timer");
    assert_eq!(*id, timer(1));
    assert_eq!(entry.job.as_str(), "handoff");
    assert_eq!(entry.key.as_ref().map(TimerKey::as_str), Some("0193f4a2"));
    assert!(entry.place.session.is_some() && entry.place.run.is_none());
    let stamped: Timestamp = serde_json::from_str(r#""2026-12-06T15:25:00.000Z""#).unwrap();
    assert_eq!(entry.set, stamped);
}

/// One event of the property of the order of arrival: its time, its id and its record.
type Arrival = (Timestamp, [u8; 16], Record);

/// The events of a few timers, each set, some set a second time, and fired, cancelled, both or
/// neither, as a log holds them in the order it took them.
fn log() -> impl Strategy<Value = Vec<Arrival>> {
    proptest::collection::vec((0..4_u8, 0..4_u8, 0..1_000_i64), 1..6).prop_map(|timers| {
        let mut events = Vec::new();
        for (n, (ends, shape, when)) in timers.into_iter().enumerate() {
            let n = u8::try_from(n).unwrap();
            let id = |k: u8| [n * 8 + k; 16];
            events.push((at(when), id(0), set(n, when + 100)));
            if ends & 1 == 1 {
                events.push((at(when + 200), id(1), fired(n, when + 100, when + 150)));
            }
            if ends & 2 == 2 {
                let at_end = if shape & 1 == 1 {
                    when + 200
                } else {
                    when + 50
                };
                events.push((at(at_end), id(2), cancelled(n)));
            }
            if shape & 2 == 2 {
                events.push((at(when + 10), id(3), set(n, when + 400)));
            }
        }
        events
    })
}

/// What a book shows: its live timers, the set and the end that count of each timer, and the
/// count of the ends past the first.
type Shown = (
    Vec<TimerId>,
    Vec<(TimerId, Option<Entry>, Option<End>)>,
    u64,
);

/// The view of a book that the property compares.
fn shown(book: &Book) -> Shown {
    let live = book.live().into_iter().map(|(id, _)| id).collect();
    let ends = (0..6)
        .map(|n| {
            let entry = book.entry(timer(n)).cloned();
            (timer(n), entry, book.end(timer(n)).cloned())
        })
        .collect();
    (live, ends, book.twice())
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    /// The book shows the same in every order in which the events of a log come.
    #[test]
    fn the_book_is_the_same_in_every_order_of_arrival(
        (events, shuffled) in log().prop_flat_map(|events| {
            let shuffled = Just(events.clone()).prop_shuffle();
            (Just(events), shuffled)
        }),
    ) {
        let mut first = Book::new();
        for (when, id, record) in events {
            first.take(when, Place::default(), id, record);
        }
        let mut again = Book::new();
        for (when, id, record) in shuffled {
            again.take(when, Place::default(), id, record);
        }
        prop_assert_eq!(shown(&first), shown(&again));
    }
}

/// The stand-ins read only what the core reads: the canonical text of a UUID of version 7 or 8,
/// and a name of the core, which no name that Windows reserves for a device is.
#[test]
fn the_stand_ins_refuse_what_the_core_refuses() {
    let id = timer(1).to_string();
    let data = |timer: &str, job: &str| serde_json::json!({ "timer": timer, "job": job, "key": null, "due": "2026-12-06T15:25:00.000Z" });
    assert!(Record::of("timer.set", &data(&id, "limits")).is_some());
    assert!(Record::of("timer.set", &data(&id.to_uppercase(), "limits")).is_none());
    assert!(Record::of("timer.set", &data(&id.replace('-', ""), "limits")).is_none());
    let version_4 = "6f1c0a52-3d4e-4b7a-9c1d-2e3f4a5b6c7d";
    assert!(Record::of("timer.set", &data(version_4, "limits")).is_none());
    assert!(Record::of("timer.set", &data(&id, "con")).is_none());
    assert!("nul".parse::<JobName>().is_err() && "lpt1".parse::<TimerKey>().is_err());
    assert_eq!(
        serde_json::to_value(timer(1)).unwrap(),
        serde_json::json!(id)
    );
}
