//! The tests of the driver and of the batch of a firing.

use core::num::NonZeroU64;

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::event::NotAnEvent;
use hive_core::id::{AgentId, NodeId, RANDOM_BYTES, RunId, SessionId};
use hive_core::time::Duration;
use hive_store::contract::suite::check_order_of_arrival;
use hive_store::contract::{MemoryStore, Position, StoreId};

use super::*;
use crate::timers::record::{CancelWhy, Late, LateCause};
use crate::timers::when::When;

/// The instant `millis` after the start of every test.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).unwrap()
}

/// One minute, in milliseconds.
const MINUTE: i64 = 60_000;

/// The node of the tests.
fn node() -> NodeId {
    NodeId::new(at(0), [9; RANDOM_BYTES])
}

/// A job of a name.
fn job(name: &str) -> JobName {
    name.parse().unwrap()
}

/// The place of the session of the number `n`, of the agent and the run of that number.
fn session(n: u8) -> Place {
    Place {
        run: Some(RunId::new(at(0), [n; RANDOM_BYTES])),
        agent: Some(AgentId::new(at(0), [n; RANDOM_BYTES])),
        session: Some(SessionId::new(at(0), [n; RANDOM_BYTES])),
    }
}

/// Jobs of the tests: each wants what it is given, and is done at once with an outcome and texts,
/// or asks outside; it counts its runs.
struct Jobs {
    wants: Vec<(JobName, Want)>,
    run: Run,
    runs: u32,
}

impl Jobs {
    fn of(wants: Vec<(JobName, Want)>, run: Run) -> Self {
        Self {
            wants,
            run,
            runs: 0,
        }
    }
}

impl Runner for Jobs {
    fn wants(&self, _: &Book, _: &Followers, _: Timestamp) -> Vec<(JobName, Want)> {
        self.wants.clone()
    }

    fn run(&mut self, _: &Firing, _: &Followers, _: Timestamp) -> Run {
        self.runs += 1;
        self.run.clone()
    }

    fn finish(&mut self, _: &Firing, answer: Answer, _: &Followers, _: Timestamp) -> Done {
        Done {
            outcome: answer.outcome(),
            texts: Vec::new(),
        }
    }
}

/// A job that comes every five minutes.
fn every_five(name: &str) -> (JobName, Want) {
    (
        job(name),
        Want::Again(When::Every(Duration::from_millis(5 * 60_000).unwrap())),
    )
}

/// The daemon's sources of the tests, standing at `now`.
fn sources(now: Timestamp) -> (SimulatedClock, SeededEntropy) {
    (SimulatedClock::new(now), SeededEntropy::new(7))
}

/// A position of the store of the tests.
fn position() -> Position {
    Position::new(
        StoreId::new(Draw::given(at(0), [7; RANDOM_BYTES])),
        NonZeroU64::MIN,
        0,
    )
}

/// A store in memory.
fn store() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(at(0), [7; RANDOM_BYTES])))
}

/// One look of a driver at `now`.
fn look(driver: &mut Driver, book: &Book, jobs: &mut Jobs, now: Timestamp) -> Looked {
    let (clock, entropy) = sources(now);
    driver
        .look(book, &Followers::new(), jobs, now, (&clock, &entropy))
        .unwrap()
}

/// The book after it has taken every text of the batches.
fn take(book: &mut Book, batches: &[Pending]) {
    for pending in batches {
        for text in &pending.batch.texts {
            book.take_text(text);
        }
    }
}

/// The kind and the id of a stored text.
fn kind_and_id(text: &str) -> (String, String) {
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    (
        value["kind"].as_str().unwrap().to_owned(),
        value["id"].as_str().unwrap().to_owned(),
    )
}

/// The texts of the timers of a day of a job that comes every five minutes and of a job that
/// keys a timer by a session, as a driver writes them, the set of the second cancelled.
fn a_log() -> Vec<String> {
    let mut book = Book::new();
    let mut driver = Driver::new(at(0), node());
    let mut texts = Vec::new();
    let wish = Wish {
        place: session(1),
        key: Some("turn-1".parse().unwrap()),
        due: at(30 * MINUTE),
    };
    let mut jobs = Jobs::of(
        vec![
            every_five("limits"),
            (job("handoff"), Want::These(vec![wish])),
        ],
        Run::Done(Done::idle()),
    );
    for minute in [0, 6, 11, 12] {
        if minute == 12 {
            jobs.wants[1].1 = Want::These(Vec::new());
        }
        let looked = look(&mut driver, &book, &mut jobs, at(minute * MINUTE));
        take(&mut book, &looked.batches);
        texts.extend(
            looked
                .batches
                .into_iter()
                .flat_map(|pending| pending.batch.texts),
        );
    }
    texts
}

#[test]
fn a_batch_of_a_firing_holds_its_fired_its_job_texts_and_its_next_set_in_that_order() {
    let mut book = Book::new();
    let mut driver = Driver::new(at(0), node());
    let own = r#"{"a job's own event":1}"#.to_owned();
    let mut jobs = Jobs::of(
        vec![every_five("limits")],
        Run::Done(Done {
            outcome: TimerOutcome::Ran,
            texts: vec![own.clone()],
        }),
    );
    let first = look(&mut driver, &book, &mut jobs, at(0));
    take(&mut book, &first.batches);
    let looked = look(&mut driver, &book, &mut jobs, at(5 * MINUTE + 10));

    assert_eq!(looked.batches.len(), 1, "one batch: the firing");
    let batch = &looked.batches[0].batch;
    assert_eq!(batch.texts.len(), 3, "{batch:?}");
    assert_eq!(kind_and_id(&batch.texts[0]).0, "timer.fired");
    assert_eq!(
        batch.texts[1], own,
        "the job's own texts stand after the fired"
    );
    assert_eq!(kind_and_id(&batch.texts[2]).0, "timer.set");
    let (timer, _, wish) = &batch.sets[0];
    assert_eq!(
        wish.due,
        at(10 * MINUTE + 10),
        "the next time follows the firing"
    );
    assert_eq!(batch.ends.len(), 1);

    let firing = Firing {
        timer: batch.ends[0],
        job: job("limits"),
        place: Place::default(),
        key: None,
        due: at(5 * MINUTE),
        late: None,
    };
    let again = write::firing(
        Writing {
            node: node(),
            at: at(6 * MINUTE),
        },
        &firing,
        at(5 * MINUTE + 10),
        (TimerOutcome::Ran, vec![own]),
        Some(at(10 * MINUTE + 10)),
    )
    .unwrap();
    let ids = |texts: &[String]| [0, 2].map(|n| kind_and_id(&texts[n]).1);
    assert_eq!(
        ids(&again.texts),
        ids(&batch.texts),
        "a firing made again at another time draws the same ids"
    );
    assert_eq!(again.sets[0].0, *timer, "and the same id of the next timer");
}

#[test]
fn the_driver_changes_nothing_before_the_store_answers() {
    let book = Book::new();
    let mut driver = Driver::new(at(0), node());
    let mut jobs = Jobs::of(vec![every_five("limits")], Run::Done(Done::idle()));
    let first = look(&mut driver, &book, &mut jobs, at(0));
    assert_eq!(first.batches.len(), 1);
    assert_eq!(first.batches[0].batch.sets.len(), 1);

    // The store has not answered, and the book has not read the set: the timer is in no memory
    // but the flight, so the book still has no timer, and a look sets none again.
    assert!(book.live().is_empty());
    let again = look(&mut driver, &book, &mut jobs, at(MINUTE));
    assert_eq!(again, Looked::default(), "a set in flight is not set again");
    assert_eq!(
        driver.in_flight_now(),
        vec![first.batches[0].batch.sets[0].0]
    );

    // Once the book holds the set, the timer leaves the flight, and fires from the book alone.
    let mut book = book;
    take(&mut book, &first.batches);
    let due = look(&mut driver, &book, &mut jobs, at(5 * MINUTE));
    assert_eq!(due.batches.len(), 1);
    assert_eq!(jobs.runs, 1);
}

#[test]
fn an_answer_that_is_no_commit_stops_the_driver() {
    let book = Book::new();
    let mut jobs = Jobs::of(vec![every_five("limits")], Run::Done(Done::idle()));

    let mut driver = Driver::new(at(0), node());
    look(&mut driver, &book, &mut jobs, at(0));
    let failed = driver.written(Err(StoreError::new("the disk is full")));
    assert!(matches!(failed, Err(Stopped::Store(_))), "{failed:?}");
    assert!(driver.stopped());
    let (clock, entropy) = sources(at(MINUTE));
    let after = driver.look(
        &book,
        &Followers::new(),
        &mut jobs,
        at(MINUTE),
        (&clock, &entropy),
    );
    assert!(
        matches!(after, Err(Stopped::Before)),
        "a stopped driver looks no more"
    );

    let mut driver = Driver::new(at(0), node());
    look(&mut driver, &book, &mut jobs, at(0));
    let position = position();
    let refused = driver.written(Ok(vec![
        Appended::New(position),
        Appended::Refused(Refusal::NotAnEvent(NotAnEvent)),
    ]));
    assert!(matches!(refused, Err(Stopped::Refused(_))), "{refused:?}");
    assert!(driver.stopped());

    let mut driver = Driver::new(at(0), node());
    look(&mut driver, &book, &mut jobs, at(0));
    assert!(driver.written(Ok(vec![Appended::New(position)])).is_ok());
    assert!(!driver.stopped(), "a commit leaves the driver going");
}

#[test]
fn a_timer_in_flight_is_not_fired_again_by_the_next_look() {
    let mut book = Book::new();
    let mut driver = Driver::new(at(0), node());
    let mut jobs = Jobs::of(vec![every_five("limits")], Run::Outside(Ask::Limits));
    let first = look(&mut driver, &book, &mut jobs, at(0));
    take(&mut book, &first.batches);

    // The job asks outside: its firing is in flight until the book holds its end.
    let due = look(&mut driver, &book, &mut jobs, at(5 * MINUTE));
    assert_eq!(due.outside.len(), 1);
    assert_eq!(jobs.runs, 1);
    let again = look(&mut driver, &book, &mut jobs, at(6 * MINUTE));
    assert_eq!(
        again,
        Looked::default(),
        "nothing fires, cancels or sets again"
    );
    assert_eq!(jobs.runs, 1);

    let outside = due.outside.into_iter().next().unwrap();
    let pending = driver
        .finish(
            outside,
            Answer::Done(2),
            &Followers::new(),
            &mut jobs,
            at(7 * MINUTE),
        )
        .unwrap();
    let texts = &pending.batch.texts;
    let fired: serde_json::Value = serde_json::from_str(&texts[0]).unwrap();
    assert_eq!(
        fired["data"]["began"],
        serde_json::json!(at(5 * MINUTE)),
        "it began at the look"
    );
    assert_eq!(fired["data"]["outcome"], "ran");
    // Its batch is in flight too, until the book reads it, and a commit of the store alone does
    // not take it out of the flight: then the next timer is the only one.
    assert!(
        driver
            .written(Ok(vec![Appended::New(position()); texts.len()]))
            .is_ok()
    );
    let still = look(&mut driver, &book, &mut jobs, at(7 * MINUTE));
    assert_eq!(still, Looked::default());
    take(&mut book, std::slice::from_ref(&pending));
    assert_eq!(book.live().len(), 1);
    assert_eq!(book.live()[0].1.due, at(10 * MINUTE));
    assert_eq!(
        look(&mut driver, &book, &mut jobs, at(8 * MINUTE)),
        Looked::default()
    );
}

#[test]
fn a_cancel_stands_where_its_timer_stands_and_a_late_firing_says_so() {
    let mut book = Book::new();
    let mut driver = Driver::new(at(10 * MINUTE), node());
    let wish = Wish {
        place: session(2),
        key: None,
        due: at(5 * MINUTE),
    };
    let mut jobs = Jobs::of(
        vec![(job("handoff"), Want::These(vec![wish]))],
        Run::Done(Done::idle()),
    );
    let set = look(&mut driver, &book, &mut jobs, at(0));
    take(&mut book, &set.batches);
    let fired = look(&mut driver, &book, &mut jobs, at(11 * MINUTE));
    let value: serde_json::Value = serde_json::from_str(&fired.batches[0].batch.texts[0]).unwrap();
    assert_eq!(value["session"], serde_json::json!(session(2).session));
    let late: Late = serde_json::from_value(value["data"]["late"].clone()).unwrap();
    assert_eq!(late.cause, LateCause::Down);
    assert_eq!(
        fired.batches[0].batch.texts.len(),
        1,
        "a job that keys its timers sets no next"
    );

    let mut book = Book::new();
    let mut driver = Driver::new(at(0), node());
    let set = look(&mut driver, &book, &mut jobs, at(0));
    take(&mut book, &set.batches);
    jobs.wants[0].1 = Want::Off;
    let off = look(&mut driver, &book, &mut jobs, at(MINUTE));
    let value: serde_json::Value = serde_json::from_str(&off.batches[0].batch.texts[0]).unwrap();
    assert_eq!(value["kind"], "timer.cancelled");
    assert_eq!(value["session"], serde_json::json!(session(2).session));
    assert_eq!(value["data"]["why"], serde_json::json!(CancelWhy::Off));
}

#[test]
fn the_book_keeps_the_order_of_arrival_rule() {
    let log = a_log();
    assert!(
        log.iter().any(|text| text.contains("timer.cancelled")),
        "{log:?}"
    );
    assert!(
        log.iter().any(|text| text.contains("timer.fired")),
        "{log:?}"
    );
    check_order_of_arrival(store, Book::new, Clone::clone, &log);
}

#[test]
fn a_clock_moved_back_while_a_job_asks_outside_writes_its_firing_at_its_beginning() {
    let mut book = Book::new();
    let mut driver = Driver::new(at(0), node());
    let mut jobs = Jobs::of(vec![every_five("limits")], Run::Outside(Ask::Limits));
    let first = look(&mut driver, &book, &mut jobs, at(0));
    take(&mut book, &first.batches);
    let due = look(&mut driver, &book, &mut jobs, at(5 * MINUTE + 30_000));
    let outside = due.outside.into_iter().next().unwrap();
    let pending = driver
        .finish(
            outside,
            Answer::Done(1),
            &Followers::new(),
            &mut jobs,
            at(5 * MINUTE + 10_000),
        )
        .expect("a clock moved back is no fault");
    assert!(!driver.stopped());
    let fired: serde_json::Value = serde_json::from_str(&pending.batch.texts[0]).unwrap();
    assert_eq!(fired["at"], serde_json::json!(at(5 * MINUTE + 30_000)));
    assert_eq!(fired["data"]["began"], fired["at"]);
}

/// A job that wants its timer now is not started a second time while it runs, wherever the clock is
/// set, and its next time follows by its rule.
#[test]
fn a_job_that_runs_is_not_started_beside_itself_by_a_clock_set_back() {
    let (name, Want::Again(when)) = every_five("limits") else {
        unreachable!("the job comes again");
    };
    let mut book = Book::new();
    let mut driver = Driver::new(at(0), node());
    let wants = vec![(name, Want::Now(when))];
    let mut jobs = Jobs::of(wants, Run::Outside(Ask::Limits));
    let first = look(&mut driver, &book, &mut jobs, at(30 * MINUTE));
    take(&mut book, &first.batches);
    let runs = look(&mut driver, &book, &mut jobs, at(31 * MINUTE));
    assert_eq!(runs.outside.len(), 1);
    assert_eq!(runs.outside[0].next, Some(at(36 * MINUTE)));
    for minute in [10, 11, 12] {
        let back = look(&mut driver, &book, &mut jobs, at(minute * MINUTE));
        take(&mut book, &back.batches);
        assert_eq!(back.outside, [], "at {minute}");
    }
    assert_eq!(jobs.runs, 1);
}

#[test]
fn a_wish_whose_place_has_a_gap_in_its_tree_stops_the_driver() {
    let book = Book::new();
    let gap = Place {
        session: session(1).session,
        ..Place::default()
    };
    let wish = Wish {
        place: gap,
        key: None,
        due: at(5 * MINUTE),
    };
    let mut jobs = Jobs::of(
        vec![(job("handoff"), Want::These(vec![wish]))],
        Run::Done(Done::idle()),
    );
    let mut driver = Driver::new(at(0), node());
    let (clock, entropy) = sources(at(0));
    let looked = driver.look(
        &book,
        &Followers::new(),
        &mut jobs,
        at(0),
        (&clock, &entropy),
    );
    assert!(
        matches!(looked, Err(Stopped::NotMade(NotMade::Event(_)))),
        "{looked:?}"
    );
    assert!(driver.stopped());
}
