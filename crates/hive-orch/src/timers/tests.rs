//! The tests of the simulated clock: the scheduler driven in turns of a test's daemon
//! ([`super::port::turn`]) over a store in memory, with the time given to each turn, so that a
//! clock moved back or forward, a restart, an append that fails, a change of summer time or of
//! the zone, and a whole year, run in a moment and on every system alike.

use std::collections::BTreeMap;

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::id::{AgentId, NodeId, RANDOM_BYTES, RunId, SessionId};
use hive_core::strategy::config;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Appended, MemoryStore, Store as _, StoreError, StoreId, catch_up};
use hive_store::log::follow::Followers;
use hive_testkit::runner::process::Deadline;
use proptest::prelude::*;

use super::book::Book;
use super::drive::{Answer, Done, Driver, Run, Runner};
use super::plan::{self, Firing, Want, Wish};
use super::port::{Over, Port, Sources, turn};
use super::record::{JobName, Place, TimerId, TimerKey, TimerOutcome};
use super::when::{Daily, JobZone, When};

/// One minute, in milliseconds.
const MINUTE: i64 = 60_000;

/// The instant `millis` after the start of the tests.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).expect("an instant of Hive")
}

/// An instant written out.
fn instant(text: &str) -> Timestamp {
    text.parse().expect("an instant")
}

/// A job of a name.
fn job(name: &str) -> JobName {
    name.parse().expect("a name of a job")
}

/// The place of the session of the number `n`, of the agent and the run of that number.
fn session(n: u8) -> Place {
    Place {
        run: Some(RunId::new(at(0), [n; RANDOM_BYTES])),
        agent: Some(AgentId::new(at(0), [n; RANDOM_BYTES])),
        session: Some(SessionId::new(at(0), [n; RANDOM_BYTES])),
    }
}

/// A rule of every `minutes` minutes.
fn every(minutes: u64) -> When {
    When::Every(Duration::from_millis(minutes * 60_000).expect("a length"))
}

/// A rule of a time of day in a zone.
fn daily(hour: u8, minute: u8, zone: &str) -> When {
    When::Daily(Daily {
        hour,
        minute,
        zone: JobZone::named(zone).expect("a zone of the bundled database"),
    })
}

/// Jobs that want what they are given, and are done at once.
struct Fixed(Vec<(JobName, Want)>);

impl Runner for Fixed {
    fn wants(&self, _: &Book, _: &Followers, _: Timestamp) -> Vec<(JobName, Want)> {
        self.0.clone()
    }

    fn run(&mut self, _: &Firing, _: &Followers, _: Timestamp) -> Run {
        Run::Done(Done {
            outcome: TimerOutcome::Ran,
            texts: Vec::new(),
        })
    }

    fn finish(&mut self, _: &Firing, answer: Answer, _: &Followers, _: Timestamp) -> Done {
        Done {
            outcome: answer.outcome(),
            texts: Vec::new(),
        }
    }
}

/// How the next append fails.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fail {
    /// Before the store commits it.
    Before,
    /// After the store committed it.
    After,
}

/// A port over a store in memory whose next append may fail.
struct Faulty {
    over: Over<MemoryStore>,
    fail: Option<Fail>,
}

impl Port for Faulty {
    fn append(&mut self, texts: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        match self.fail.take() {
            Some(Fail::Before) => Err(StoreError::new("the append fails before its commit")),
            Some(Fail::After) => {
                self.over.append(texts)?;
                Err(StoreError::new("the answer is lost after the commit"))
            }
            None => self.over.append(texts),
        }
    }

    fn catch_up(&mut self, book: &mut Book) -> Result<(), StoreError> {
        self.over.catch_up(book)
    }
}

/// A daemon of the simulated clock: its book, which keeps what stands as the daemon's does, its
/// store, its driver, the time, and the source of randomness of its start, which goes on from turn
/// to turn as the daemon's does.
struct Daemon {
    book: Book,
    port: Faulty,
    driver: Driver,
    now: Timestamp,
    starts: u64,
    entropy: SeededEntropy,
    /// The turns taken.
    turns: u64,
    /// Every how many turns the index of the live timers is checked against every timer that
    /// the book knows, which a test of many turns makes rarer, or never, to keep within its time.
    check_every: u64,
}

impl Daemon {
    /// A daemon that opens at `now` over an empty store.
    fn at(now: Timestamp) -> Self {
        let store = MemoryStore::new(StoreId::new(Draw::given(now, [3; RANDOM_BYTES])));
        Self {
            book: Book::bounded(),
            port: Faulty {
                over: Over::new(store),
                fail: None,
            },
            driver: Driver::new(now, node()),
            now,
            starts: 1,
            entropy: SeededEntropy::new(1),
            turns: 0,
            check_every: 1,
        }
    }

    /// Opens again at the time it stands at: a new driver over a book read again from the store.
    fn restart(&mut self) {
        self.starts += 1;
        self.entropy = SeededEntropy::new(self.starts);
        self.book = Book::bounded();
        self.port.over.read_again();
        self.port
            .catch_up(&mut self.book)
            .expect("the store is read");
        self.driver = Driver::new(self.now, node());
        self.live_is_its_index();
    }

    /// The live timers that the book keeps in their own index are those of every timer it knows
    /// that was set and has not ended, in the order of their due time, then of their id.
    fn live_is_its_index(&self) {
        let book = &self.book;
        let indexed: Vec<TimerId> = book.live().into_iter().map(|(id, _)| id).collect();
        let mut known: Vec<(Timestamp, TimerId)> = book
            .timers()
            .into_iter()
            .filter(|timer| !book.ended(*timer))
            .filter_map(|timer| Some((book.entry(timer)?.due, timer)))
            .collect();
        known.sort_unstable();
        let known: Vec<TimerId> = known.into_iter().map(|(_, id)| id).collect();
        assert_eq!(
            indexed, known,
            "the index of the live timers at {:?}",
            self.now
        );
    }

    /// One turn at the time it stands at; a driver that stops opens again, as the daemon does.
    fn turn(&mut self, jobs: &mut Fixed) {
        let clock = SimulatedClock::new(self.now);
        let sources = Sources {
            clock: &clock,
            entropy: &self.entropy,
            answer: &|_| Answer::Done(1),
        };
        let turned = turn(
            &mut self.driver,
            &mut self.port,
            &mut self.book,
            jobs,
            self.now,
            &sources,
        );
        if turned.is_err() {
            self.restart();
        }
        self.turns += 1;
        if self.turns.is_multiple_of(self.check_every) {
            self.live_is_its_index();
        }
    }

    /// Moves the time by `millis`, forward or back.
    fn moved(&mut self, millis: i64) {
        self.now = Timestamp::from_unix_millis(self.now.unix_millis() + millis)
            .expect("an instant of Hive");
    }

    /// Turns every `step` milliseconds until `until`.
    fn run_until(&mut self, jobs: &mut Fixed, until: Timestamp, step: i64) {
        while self.now <= until {
            self.turn(jobs);
            self.moved(step);
        }
    }

    /// The book of every timer of its store, which keeps those that the daemon's book let go.
    fn whole(&self) -> Book {
        let mut whole = Book::new();
        catch_up(&mut whole, &self.port.over.store.reader(), None).expect("the store is read");
        whole
    }

    /// The due times of the firings of a job, at a place where it is given, earliest first, as
    /// the store holds them.
    fn fired(&self, name: &str, place: Option<Place>) -> Vec<Timestamp> {
        let whole = self.whole();
        let mut dues: Vec<Timestamp> = whole
            .fired(&job(name))
            .into_iter()
            .filter(|(_, fired)| {
                place.is_none_or(|place| {
                    whole
                        .entry(fired.timer)
                        .is_some_and(|entry| entry.place == place)
                })
            })
            .map(|(_, fired)| fired.due)
            .collect();
        dues.sort_unstable();
        dues
    }
}

/// The node of the daemon.
fn node() -> NodeId {
    NodeId::new(at(0), [8; RANDOM_BYTES])
}

/// Whether a list holds no value twice.
fn once_each(dues: &[Timestamp]) -> bool {
    dues.windows(2).all(|two| two[0] != two[1])
}

/// What happens to the daemon between two turns.
#[derive(Clone, Debug)]
enum Op {
    /// The job `these` wishes a timer at the session `n`, due at a minute after the start.
    Want(u8, i64),
    /// The job `these` no longer wishes the timer at the session `n`.
    Drop(u8),
    /// The time goes on by seconds.
    Advance(i64),
    /// The clock jumps by minutes, back or forward.
    Jump(i64),
    /// The daemon opens again.
    Restart,
    /// The next append fails, before or after its commit.
    Fails(Fail),
}

/// The operations of the property.
fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0..4_u8, 1..120_i64).prop_map(|(n, due)| Op::Want(n, due)),
        (0..4_u8).prop_map(Op::Drop),
        (1..900_i64).prop_map(Op::Advance),
        (-60..60_i64).prop_map(Op::Jump),
        Just(Op::Restart),
        Just(Op::Fails(Fail::Before)),
        Just(Op::Fails(Fail::After)),
    ]
}

/// The jobs of the property: `every` each minute, and `these` with the wishes it holds.
fn jobs_of(wished: &BTreeMap<u8, i64>) -> Fixed {
    let wishes = wished
        .iter()
        .map(|(n, due)| Wish {
            place: session(*n),
            key: None,
            due: at(due * MINUTE),
        })
        .collect();
    Fixed(vec![
        (job("every"), Want::Again(every(1))),
        (job("these"), Want::These(wishes)),
    ])
}

proptest! {
    #![proptest_config(config())]

    /// Whatever sets, cancels, restarts, clock jumps and failed appends come, no timer ends
    /// twice, no wish fires twice for one due time at one place, and once the time has passed
    /// every due time, every wish that stands has fired once and nothing due is left live.
    #[test]
    fn every_live_timer_fires_once_whatever_sets_cancels_restarts_and_jumps_come(
        ops in proptest::collection::vec(op(), 1..40),
    ) {
        let mut daemon = Daemon::at(at(0));
        let mut wished = BTreeMap::new();
        for op in ops {
            match op {
                Op::Want(n, due) => {
                    wished.insert(n, due);
                }
                Op::Drop(n) => {
                    wished.remove(&n);
                }
                Op::Advance(seconds) => daemon.moved(seconds * 1_000),
                Op::Jump(minutes) => daemon.moved(minutes * MINUTE),
                Op::Restart => daemon.restart(),
                Op::Fails(fail) => daemon.port.fail = Some(fail),
            }
            daemon.turn(&mut jobs_of(&wished));
        }
        let last = daemon.now.max(at(120 * MINUTE));
        let until = Timestamp::from_unix_millis(last.unix_millis() + 3 * MINUTE).expect("an instant");
        daemon.run_until(&mut jobs_of(&wished), until, 30_000);
        // The last turn is at the time the daemon stands at.
        daemon.turn(&mut jobs_of(&wished));

        prop_assert_eq!(daemon.book.twice(), 0);
        for n in 0..4 {
            let dues = daemon.fired("these", Some(session(n)));
            prop_assert!(once_each(&dues), "the session {} fired {:?}", n, dues);
            if let Some(due) = wished.get(&n) {
                prop_assert!(dues.contains(&at(due * MINUTE)), "the wish of {} at {} fired {:?}", n, due, dues);
            }
        }
        let now = daemon.now;
        prop_assert!(daemon.book.live().iter().all(|(_, entry)| entry.due > now));
    }
}

/// A clock moved back fires no timer twice and no due time twice after the move, and the job
/// comes again within its length from the new time, not at the time that its last firing gave.
#[test]
fn a_clock_moved_back_fires_nothing_twice_and_holds_no_job_back() {
    let mut jobs = Fixed(vec![(job("limits"), Want::Again(every(5)))]);
    let mut daemon = Daemon::at(at(0));
    daemon.run_until(&mut jobs, at(30 * MINUTE), 30_000);
    let before: Vec<_> = daemon
        .whole()
        .fired(&job("limits"))
        .into_iter()
        .map(|(_, fired)| fired.timer)
        .collect();
    assert_eq!(before.len(), 6);
    daemon.now = at(10 * MINUTE);
    daemon.run_until(&mut jobs, at(40 * MINUTE), 30_000);
    assert_eq!(daemon.book.twice(), 0);
    let mut after: Vec<(Timestamp, Timestamp)> = daemon
        .whole()
        .fired(&job("limits"))
        .into_iter()
        .filter(|(_, fired)| !before.contains(&fired.timer))
        .map(|(_, fired)| (fired.began, fired.due))
        .collect();
    after.sort_unstable();
    let dues: Vec<Timestamp> = after.iter().map(|(_, due)| *due).collect();
    assert!(once_each(&dues), "{after:?}");
    assert!(
        after
            .first()
            .is_some_and(|(began, _)| *began >= at(10 * MINUTE) && *began <= at(15 * MINUTE)),
        "the job came again within its length of the move back: {after:?}"
    );
    assert_eq!(
        after.len(),
        6,
        "every five minutes from the move to the end: {after:?}"
    );
}

/// A daily job at 02:30 in a zone whose clocks go from 02:00 to 03:00 fires once that day, just
/// after the gap, and at 02:30 the next day.
#[test]
fn a_daily_job_in_the_skipped_hour_fires_after_the_gap() {
    let mut jobs = Fixed(vec![(
        job("retention"),
        Want::Again(daily(2, 30, "Europe/Vienna")),
    )]);
    let mut daemon = Daemon::at(instant("2026-03-28T12:00:00.000Z"));
    daemon.run_until(&mut jobs, instant("2026-03-30T12:00:00.000Z"), 15 * MINUTE);
    assert_eq!(
        daemon.fired("retention", None),
        [
            instant("2026-03-29T01:00:00.000Z"),
            instant("2026-03-30T00:30:00.000Z"),
        ]
    );
}

/// A daily job at 02:30 in a zone whose clocks go from 03:00 back to 02:00 fires once that day,
/// at the first 02:30.
#[test]
fn a_daily_job_in_the_repeated_hour_fires_once() {
    let mut jobs = Fixed(vec![(
        job("retention"),
        Want::Again(daily(2, 30, "Europe/Vienna")),
    )]);
    let mut daemon = Daemon::at(instant("2026-10-24T12:00:00.000Z"));
    daemon.run_until(&mut jobs, instant("2026-10-26T12:00:00.000Z"), 15 * MINUTE);
    assert_eq!(
        daemon.fired("retention", None),
        [
            instant("2026-10-25T00:30:00.000Z"),
            instant("2026-10-26T01:30:00.000Z"),
        ]
    );
}

/// A change of the zone of the installation, which a daemon reads at its start, replans a daily
/// job that is not yet due at its time in the new zone.
#[test]
fn a_change_of_the_zone_of_the_installation_replans_a_daily_job() {
    let mut daemon = Daemon::at(instant("2026-01-10T12:00:00.000Z"));
    daemon.turn(&mut Fixed(vec![(
        job("retention"),
        Want::Again(daily(3, 0, "UTC")),
    )]));
    let live: Vec<Timestamp> = daemon
        .book
        .live()
        .iter()
        .map(|(_, entry)| entry.due)
        .collect();
    assert_eq!(live, [instant("2026-01-11T03:00:00.000Z")]);
    daemon.moved(MINUTE);
    daemon.restart();
    let mut moved = Fixed(vec![(
        job("retention"),
        Want::Again(daily(3, 0, "Europe/Vienna")),
    )]);
    daemon.run_until(&mut moved, instant("2026-01-11T12:00:00.000Z"), 15 * MINUTE);
    assert_eq!(
        daemon.fired("retention", None),
        [instant("2026-01-11T02:00:00.000Z")]
    );
    assert_eq!(daemon.book.twice(), 0);
}

/// A year of a job every five minutes and a daily job at 02:30 in a zone with summer time, looked
/// at as the daemon looks, never waiting longer than [`plan::LOOK_EVERY`], runs within a minute:
/// each due time fires once, and the daily job once a day.
#[test]
fn a_year_of_timers_runs_within_a_minute_across_two_changes_of_summer_time() {
    let deadline = Deadline::after(core::time::Duration::from_secs(60));
    let mut jobs = Fixed(vec![
        (job("limits"), Want::Again(every(5))),
        (job("retention"), Want::Again(daily(2, 30, "Europe/Vienna"))),
    ]);
    let start = instant("2026-01-01T00:00:00.000Z");
    let end = instant("2027-01-01T00:00:00.000Z");
    let mut daemon = Daemon::at(start);
    // A check reads every timer of the year, so the year checks its index once, at its end.
    daemon.check_every = u64::MAX;
    // The book holds what stands: the live timer of each job, and of each the timer of its latest
    // end and of its latest firing, the same on the last day as on the first.
    let mut held = 0;
    while daemon.now < end {
        assert!(
            !deadline.passed(),
            "the year ran past its minute at {}",
            daemon.now
        );
        daemon.turn(&mut jobs);
        held = held.max(daemon.book.timers().len());
        let wait = plan::wait(&daemon.book, daemon.now);
        daemon.moved(i64::try_from(wait.as_millis()).unwrap_or(i64::MAX).max(1));
    }
    daemon.live_is_its_index();
    let daily = daemon.fired("retention", None);
    assert_eq!(daily.len(), 365);
    assert!(once_each(&daily));
    assert!(daily.contains(&instant("2026-03-29T01:00:00.000Z")));
    assert!(daily.contains(&instant("2026-10-25T00:30:00.000Z")));
    let limits = daemon.fired("limits", None);
    assert!(once_each(&limits));
    assert!(
        limits.len() >= 365 * 288 - 1,
        "{} firings of limits",
        limits.len()
    );
    assert_eq!(daemon.book.twice(), 0);
    assert!(held <= 2 * 3, "the book held {held} timers");
    assert!(daemon.whole().timers().len() > 365 * 288);
    // A book read again from the log, as at a start, holds what the live book holds.
    let mut again = Book::bounded();
    catch_up(&mut again, &daemon.port.over.store.reader(), None).expect("the store is read");
    assert_eq!(again, daemon.book);
}

/// Two timers of no place of one job cancelled in one look leave the flight once the bounded book
/// took their ends, though the book let the first go as the second ended: the driver keeps no id
/// that the book no longer holds.
#[test]
fn a_timer_that_the_bounded_book_let_go_leaves_the_flight() {
    let wish = |key: &str| Wish {
        place: Place::default(),
        key: Some(key.parse::<TimerKey>().expect("a key")),
        due: at(24 * 60 * MINUTE),
    };
    let mut jobs = Fixed(vec![(
        job("these"),
        Want::These(vec![wish("a"), wish("b")]),
    )]);
    let mut daemon = Daemon::at(at(0));
    daemon.turn(&mut jobs);
    assert_eq!(daemon.book.live().len(), 2);
    let mut off = Fixed(vec![(job("these"), Want::Off)]);
    daemon.moved(MINUTE);
    daemon.turn(&mut off);
    assert_eq!(daemon.book.live().len(), 0);
    assert_eq!(daemon.book.timers().len(), 1, "{:?}", daemon.book);
    daemon.moved(MINUTE);
    daemon.turn(&mut off);
    assert_eq!(daemon.driver.in_flight_now(), []);
}
