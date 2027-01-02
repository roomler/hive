//! The scheduler in the daemon, on a clock that the test moves by hand (`docs/concepts/scheduler.md`,
//! the module doc of `hub.rs`, The scheduler): the hub of a home looks on the clock as the tick of
//! its socket does, hands each batch to the store and gives the answer back, and answers each ask
//! of a job through the seams that no block has joined yet. A daemon that stops and starts again is
//! a second hub over the same store.

use std::sync::Arc;
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::hub::{Hub, Parts};
use hive::scheduler::{self, NotJoined, Seams};
use hive_api::contract::door::{Door, Token};
use hive_api::server::InstallationFacts;
use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::timer::{Fired, LateCause, TimerOutcome};
use hive_core::id::{NodeId, PersonId, ProjectId};
use hive_core::time::{Duration as Length, Timestamp};
use hive_orch::jobs::limits;
use hive_orch::jobs::settings::FILE;
use hive_orch::timers::book::Book;
use hive_orch::timers::drive::Answer;
use hive_orch::timers::record::JobName;
use hive_store::contract::{MemoryStore, Store as _, StoreId};
use hive_store::ingest::{Home as IngestHome, Ingest};
use hive_store::log::follow::Followers;
use hive_testkit::runner::home::Home;

/// The time at which the first daemon of a case opens.
const T0: i64 = 1_893_484_800_000;

/// The file of the jobs of a home whose `limits` job asks every minute.
const EVERY_MINUTE: &str = "[limits]\non = true\nevery = \"1m\"\n";

/// The ids of the home, the same for each daemon of a case.
#[derive(Clone, Copy)]
struct Ids {
    node: NodeId,
    person: PersonId,
    unfiled: ProjectId,
}

/// A home of the kit with a `jobs.toml` of this text, or none, its ids, a clock at [`T0`] and an
/// empty store.
fn home(word: &str, jobs: Option<&str>) -> (Home, Ids, SimulatedClock, MemoryStore) {
    let home = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
    if let Some(text) = jobs {
        std::fs::write(home.folder().join(FILE), text).expect("the file of the jobs is written");
    }
    let clock = SimulatedClock::new(at(0));
    let entropy = SeededEntropy::new(34);
    let made = || draw(&clock, &entropy).expect("seeded entropy draws");
    let ids = Ids {
        node: made().id(NodeId::new),
        person: made().id(PersonId::new),
        unfiled: made().id(ProjectId::new),
    };
    let store = MemoryStore::new(StoreId::new(made()));
    (home, ids, clock, store)
}

/// The time `millis` after [`T0`].
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(T0 + millis).expect("a time")
}

/// A daemon of the home that opens now, by the clock, over `store`, with the seams `seams`.
fn daemon(
    home: &Home,
    ids: Ids,
    clock: &SimulatedClock,
    store: MemoryStore,
    seams: Arc<dyn Seams>,
) -> Hub<MemoryStore> {
    let token = Token::from_bytes([7; 32]);
    let person = Actor::Person { person: ids.person };
    let mut hub = Hub::new(Parts {
        store,
        ingest: Ingest::new(IngestHome {
            node: ids.node,
            person: ids.person,
            unfiled: ids.unfiled,
        }),
        adapters: Vec::new(),
        door: Door::new(4317, token, person, Vec::new()),
        installation: InstallationFacts {
            node: ids.node,
            person: ids.person,
            zone: "UTC".to_owned(),
        },
        clock: Arc::new(clock.clone()),
        // Each daemon of a case draws its own ids.
        entropy: Arc::new(SeededEntropy::new(
            u64::try_from(clock_now(clock).unix_millis()).expect("a time after the epoch"),
        )),
        diagnostics: Diagnostics::new().0,
    });
    hub.schedule(home.folder(), clock_now(clock), seams);
    hub
}

/// The time of the clock.
fn clock_now(clock: &SimulatedClock) -> Timestamp {
    use hive_core::clock::Clock as _;
    clock.now()
}

/// One tick of the scheduler of the socket, on this thread: the look, the answer of the store to
/// each batch, and each ask answered through the seams.
fn tick(hub: &mut Hub<MemoryStore>) {
    let looking = hub.look_on_the_clock();
    for waiting in looking.waits {
        hub.timers_written(waiting.kept_now());
    }
    for firing in looking.outside {
        let answer = scheduler::answer(&firing.ask, looking.seams.as_ref());
        if let Some(waiting) = hub.fired_outside(firing, answer) {
            hub.timers_written(waiting.kept_now());
        }
    }
}

/// The firings of the job `limits` that the log holds, in the order of their due times.
fn fired(store: &MemoryStore) -> Vec<Fired> {
    let mut seen = Followers::new();
    seen.add(Book::new()).expect("one book");
    seen.rebuild(&store.reader())
        .expect("the store in memory reads");
    let book = seen.get::<Book>().expect("the book is followed");
    let job: JobName = limits::NAME.parse().expect("the name of the job");
    let mut fired: Vec<Fired> = book
        .fired(&job)
        .into_iter()
        .map(|(_, fired)| fired.clone())
        .collect();
    fired.sort_by_key(|fired| fired.due);
    assert_eq!(book.twice(), 0, "no timer ends twice");
    fired
}

/// The length of `millis` milliseconds.
fn length(millis: u64) -> Length {
    Length::from_millis(millis).expect("a length")
}

/// The store of a hub of the tests, which writes its store itself.
fn store_of(hub: Hub<MemoryStore>) -> MemoryStore {
    hub.into_store()
        .expect("the hub of a test writes its store itself")
}

/// Seams whose every ask is done, once.
struct Done;

impl Seams for Done {
    fn limits(&self) -> Answer {
        Answer::Done(1)
    }

    fn keep_warm(&self, _session: hive_core::id::SessionId) -> Answer {
        Answer::Done(1)
    }

    fn handoff(&self, _session: hive_core::id::SessionId) -> Answer {
        Answer::Done(1)
    }

    fn analyse(&self) -> Answer {
        Answer::Done(1)
    }

    fn roll_up(&self, _turns: &[hive_core::id::TurnId]) -> Answer {
        Answer::Done(1)
    }

    fn propose(&self) -> Answer {
        Answer::Done(1)
    }
}

#[test]
fn a_home_without_jobs_toml_sets_no_timer_on_the_tick() {
    let (home, ids, clock, store) = home("timers-none", None);
    let mut hub = daemon(&home, ids, &clock, store, Arc::new(NotJoined));
    for _ in 0..4 {
        assert!(
            hub.schedule_wait() <= hive_orch::timers::plan::LOOK_EVERY,
            "the tick waits at most the time between two looks"
        );
        let looking = hub.look_on_the_clock();
        assert!(looking.waits.is_empty() && looking.outside.is_empty());
        clock.advance(length(60_000));
    }
    let store = store_of(hub);
    assert!(fired(&store).is_empty());
    let mut seen = Followers::new();
    seen.add(Book::new()).expect("one book");
    seen.rebuild(&store.reader())
        .expect("the store in memory reads");
    assert!(
        seen.get::<Book>()
            .expect("the book is followed")
            .timers()
            .is_empty(),
        "the log holds no timer"
    );
}

#[test]
fn a_short_job_fires_at_its_times_once_each_in_order() {
    let (home, ids, clock, store) = home("timers-short", Some(EVERY_MINUTE));
    let mut hub = daemon(&home, ids, &clock, store, Arc::new(NotJoined));
    tick(&mut hub);
    let first = hub.schedule_wait();
    assert!(
        first > Duration::ZERO && first <= hive_orch::timers::plan::LOOK_EVERY,
        "{first:?}"
    );
    for _ in 0..3 {
        clock.advance(length(60_000));
        // A look again at the same time fires nothing twice.
        tick(&mut hub);
        tick(&mut hub);
    }
    let fired = fired(&store_of(hub));
    let dues: Vec<i64> = fired
        .iter()
        .map(|fired| fired.due.unix_millis() - T0)
        .collect();
    assert_eq!(dues, [60_000, 120_000, 180_000], "{fired:?}");
    for one in &fired {
        assert_eq!(one.late, None, "{one:?}");
        assert_eq!(one.began, one.due, "{one:?}");
        // No seam has joined: each firing asked, and did nothing.
        assert_eq!(one.outcome, TimerOutcome::Idle, "{one:?}");
    }
}

#[test]
fn an_ask_that_a_seam_does_ends_its_firing_as_ran() {
    let (home, ids, clock, store) = home("timers-done", Some(EVERY_MINUTE));
    let mut hub = daemon(&home, ids, &clock, store, Arc::new(Done));
    tick(&mut hub);
    clock.advance(length(60_000));
    tick(&mut hub);
    let fired = fired(&store_of(hub));
    assert_eq!(fired.len(), 1, "{fired:?}");
    assert_eq!(fired[0].outcome, TimerOutcome::Ran);
}

#[test]
fn a_timer_due_while_the_process_stood_still_fires_once_late_by_cause_away() {
    let (home, ids, clock, store) = home("timers-away", Some(EVERY_MINUTE));
    let mut hub = daemon(&home, ids, &clock, store, Arc::new(NotJoined));
    tick(&mut hub);
    // The process stands still past three of its times, and goes on.
    clock.advance(length(60_000 * 3 + 10_000));
    tick(&mut hub);
    tick(&mut hub);
    let fired = fired(&store_of(hub));
    assert_eq!(fired.len(), 1, "it fires once: {fired:?}");
    let late = fired[0].late.expect("it is late");
    assert_eq!(late.cause, LateCause::Away);
    assert_eq!(late.by, length(60_000 * 2 + 10_000));
    assert_eq!(fired[0].due, at(60_000));
}

#[test]
fn a_timer_due_while_no_daemon_ran_fires_once_late_by_cause_down_after_the_start() {
    let (home, ids, clock, store) = home("timers-down", Some(EVERY_MINUTE));
    let mut hub = daemon(&home, ids, &clock, store, Arc::new(NotJoined));
    tick(&mut hub);
    let store = store_of(hub);
    // No daemon runs for five minutes.
    clock.advance(length(60_000 * 5));
    let mut hub = daemon(&home, ids, &clock, store, Arc::new(NotJoined));
    tick(&mut hub);
    tick(&mut hub);
    // Its next time follows that firing.
    clock.advance(length(60_000));
    tick(&mut hub);
    let fired = fired(&store_of(hub));
    assert_eq!(fired.len(), 2, "{fired:?}");
    let late = fired[0].late.expect("the first is late");
    assert_eq!(late.cause, LateCause::Down);
    assert_eq!(late.by, length(60_000 * 4));
    assert_eq!(fired[1].late, None, "{:?}", fired[1]);
    assert_eq!(fired[1].due, at(60_000 * 6));
}
