//! The tests of the book of timers.

use hive_core::id::{AgentId, RANDOM_BYTES, RunId, SessionId};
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

/// The run of the group that folds in the tests of the fold.
fn run() -> RunId {
    RunId::new(at(0), [41; RANDOM_BYTES])
}

/// The agent of that group.
fn agent() -> AgentId {
    AgentId::new(at(0), [42; RANDOM_BYTES])
}

/// The session of that group.
fn session() -> SessionId {
    SessionId::new(at(0), [43; RANDOM_BYTES])
}

/// The group that folds: [`run`], [`agent`] and [`session`].
fn group() -> Group {
    let mut group = Group::of(run());
    group.agents.insert(agent());
    group.sessions.insert(session());
    group
}

/// The place of the timer of the number `n` in the tests of the fold: of no place, at the run, at
/// the agent alone, which never folds, at the session, or at a run of another group.
fn place_of(n: u8) -> Place {
    match n % 5 {
        0 => Place::default(),
        1 => Place {
            run: Some(run()),
            ..Place::default()
        },
        2 => Place {
            agent: Some(agent()),
            ..Place::default()
        },
        3 => Place {
            run: Some(run()),
            agent: Some(agent()),
            session: Some(session()),
        },
        _ => Place {
            run: Some(RunId::new(at(0), [44; RANDOM_BYTES])),
            ..Place::default()
        },
    }
}

/// The number of a timer of the tests.
fn number(timer_id: TimerId) -> u8 {
    (0..8)
        .find(|n| timer(*n) == timer_id)
        .expect("a timer of the tests")
}

/// Whether the place of the timer of the number `n` is of [`group`] and folds with it: at its run
/// or at its session, and not at its agent alone.
fn of_group(n: u8) -> bool {
    matches!(n % 5, 1 | 3)
}

/// A book of each kind that took the events of a log at the places of [`place_of`].
fn books(events: &[Arrival]) -> [Book; 2] {
    let mut books = [Book::new(), Book::bounded()];
    for book in &mut books {
        for (when, id, record) in events.iter().cloned() {
            let place = place_of(number(record.timer()));
            book.take(when, place, id, record);
        }
    }
    books
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    /// A book forgets every timer that stands at a run or a session of a group that folds, and
    /// only those: a timer at an agent alone stays. Once the events that the group brings back
    /// come, those of its runs and of its sessions, in any order, it is the book that never folded.
    #[test]
    fn a_group_that_folds_and_comes_back_leaves_the_book_as_it_was(
        (events, back) in log().prop_flat_map(|events| {
            let back: Vec<Arrival> = events
                .iter()
                .filter(|(_, _, record)| of_group(number(record.timer())))
                .cloned()
                .collect();
            (Just(events), Just(back).prop_shuffle())
        }),
    ) {
        for whole in books(&events) {
            let mut folded = whole.clone();
            folded.forget(&group());
            for key in group().keys() {
                prop_assert!(!folded.holds(&key), "{:?}", key);
            }
            for n in 0..6 {
                let gone = of_group(n);
                prop_assert_eq!(folded.entry(timer(n)).is_none() || !gone, true);
                prop_assert_eq!(folded.end(timer(n)).is_none() || !gone, true);
                if !gone {
                    prop_assert_eq!(folded.entry(timer(n)), whole.entry(timer(n)));
                    prop_assert_eq!(folded.end(timer(n)), whole.end(timer(n)));
                }
            }
            for (when, id, record) in back.iter().cloned() {
                let place = place_of(number(record.timer()));
                folded.take(when, place, id, record);
            }
            prop_assert_eq!(&folded, &whole);
        }
    }

    /// Of the timers of no place, a bounded book shows what the scheduler reads as the book that
    /// keeps every timer does, after each event of a log in its order, where the sets of a timer
    /// come before its end and a timer ends once, as the drive writes them: the live timers, the
    /// next due time, whether a timer that it holds has ended, and the latest firing of the job.
    /// It holds no more than its live timers, the timer whose end came last and that of the latest
    /// firing.
    #[test]
    fn a_bounded_book_shows_what_the_scheduler_reads_and_keeps_two_ended_timers(events in log()) {
        let mut events = events;
        events.sort_by_key(|(_, _, record)| {
            (number(record.timer()), !matches!(record, Record::Set(_)))
        });
        // A timer that ends twice is counted apart (`Book::twice`): of its two ends, an earlier
        // cancelling takes the place of its firing, and the firing that a bounded book let go for
        // it does not come back.
        let mut ended = BTreeSet::new();
        events.retain(|(_, _, record)| {
            matches!(record, Record::Set(_)) || ended.insert(record.timer())
        });
        let (mut whole, mut bounded) = (Book::new(), Book::bounded());
        for (when, id, record) in events {
            whole.take(when, Place::default(), id, record.clone());
            bounded.take(when, Place::default(), id, record);
            prop_assert_eq!(bounded.live(), whole.live());
            prop_assert_eq!(bounded.next(), whole.next());
            for held in bounded.timers() {
                prop_assert_eq!(bounded.ended(held), whole.ended(held));
                prop_assert_eq!(bounded.entry(held), whole.entry(held));
            }
            let latest = |book: &Book| {
                book.fired(&job()).iter().map(|(_, fired)| fired.began).max()
            };
            prop_assert_eq!(latest(&bounded), latest(&whole));
            let ended = bounded.timers().iter().filter(|held| bounded.ended(**held)).count();
            prop_assert!(ended <= 2, "{:?}", bounded);
        }
    }
}

/// Of a job of no place that fired, fired again and was cancelled, a bounded book keeps the live
/// timer, the timer of the latest end and that of the latest firing, and lets the first go; the
/// book that keeps every timer keeps it.
#[test]
fn a_bounded_book_keeps_the_latest_end_and_the_latest_firing_of_a_job_of_no_place() {
    let events = [
        (at(0), event(1), set(1, 100)),
        (at(150), event(2), fired(1, 100, 110)),
        (at(150), event(3), set(2, 200)),
        (at(250), event(4), fired(2, 200, 210)),
        (at(250), event(5), set(3, 300)),
        (at(260), event(6), cancelled(3)),
        (at(260), event(7), set(4, 400)),
    ];
    let (mut whole, mut bounded) = (Book::new(), Book::bounded());
    for (when, id, record) in events.clone() {
        whole.take(when, Place::default(), id, record.clone());
        bounded.take(when, Place::default(), id, record);
    }
    assert_eq!(whole.timers(), [timer(1), timer(2), timer(3), timer(4)]);
    assert_eq!(bounded.timers(), [timer(2), timer(3), timer(4)]);
    assert_eq!(bounded.live(), whole.live());
    let fired: Vec<TimerId> = bounded
        .fired(&job())
        .iter()
        .map(|(_, fired)| fired.timer)
        .collect();
    assert_eq!(fired, [timer(2)]);
    // A timer at a place is never let go so: it folds with its group.
    let mut placed = Book::bounded();
    for (when, id, record) in events {
        placed.take(when, place_of(1), id, record);
    }
    assert_eq!(placed.timers(), whole.timers());
    assert!(placed.holds(&Key::Run(run())));
    // A reset keeps the kind of the book.
    bounded.reset();
    assert_eq!(bounded, Book::bounded());
}

/// A bounded book keeps the timer whose end came last, even where the clock was moved back and its
/// time comes before an earlier end: the drive, which waits for the end of a firing that it wrote,
/// finds it ended.
#[test]
fn a_bounded_book_keeps_the_end_that_came_last_after_the_clock_moved_back() {
    let mut book = Book::bounded();
    book.take(at(0), Place::default(), event(1), set(1, 400));
    book.take(at(500), Place::default(), event(2), fired(1, 400, 450));
    // The clock moved back: the next timer is set, and fires, before the time of the first end.
    book.take(at(100), Place::default(), event(3), set(2, 150));
    book.take(at(200), Place::default(), event(4), fired(2, 150, 160));
    assert!(book.ended(timer(2)), "{book:?}");
    assert!(book.live().is_empty());
}

/// A record reads only what the core reads: the canonical text of a UUID of version 7 or 8,
/// and a name of the core, which no name that Windows reserves for a device is.
#[test]
fn a_record_reads_only_what_the_core_reads() {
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
