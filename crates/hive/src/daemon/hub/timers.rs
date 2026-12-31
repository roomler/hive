//! The scheduler in the hub (the module doc of the hub, The scheduler): no look while the
//! projections do not follow the log, and a scheduler that an answer which is no commit stopped is
//! opened again at the next look, over the book that the projections read from the log, and with
//! the time that the daemon opened; the tick never looks again at once. The time tests of the
//! scheduler in the daemon are in `tests/timers.rs`.

use std::sync::Arc;

use hive_core::clock::{Clock as _, SimulatedClock};
use hive_core::event::timer::LateCause;
use hive_core::time::{Duration, Timestamp};
use hive_orch::jobs::limits;
use hive_orch::jobs::settings::FILE;
use hive_orch::timers::book::Book;
use hive_orch::timers::plan::LOOK_EVERY;
use hive_orch::timers::record::JobName;
use hive_store::contract::StoreError;
use hive_testkit::runner::home::Home;

use super::testing::hub_with;
use super::{Hub, Kept, LEAST_WAIT, NotWritten, lock};
use crate::scheduler::{self, NotJoined, started};
use hive_store::contract::MemoryStore;

/// A hub of a home whose `limits` job asks every minute, on a clock that the test moves, and the
/// queue of what it says.
fn scheduled(
    home: &Home,
) -> (
    Hub<MemoryStore>,
    SimulatedClock,
    super::super::diagnostics::Queue,
) {
    std::fs::write(
        home.folder().join(FILE),
        "[limits]\non = true\nevery = \"1m\"\n",
    )
    .expect("the file of the jobs is written");
    let clock =
        SimulatedClock::new(Timestamp::from_unix_millis(1_893_484_800_000).expect("a time"));
    let moved = clock.clone();
    let mut hubbed = hub_with(34, move |mut parts, _token| {
        parts.clock = Arc::new(moved);
        Hub::new(parts)
    });
    let queue = hubbed.hub.own_queue();
    let opened = clock.now();
    hubbed
        .hub
        .schedule(home.folder(), opened, Arc::new(NotJoined));
    (hubbed.hub, clock, queue)
}

/// One tick of the scheduler, with the answer of the store to each batch as `answer` gives it.
fn tick(hub: &mut Hub<MemoryStore>, answer: impl Fn(Kept) -> Kept) {
    let looking = hub.look_on_the_clock();
    for waiting in looking.waits {
        hub.timers_written(answer(waiting.kept_now()));
    }
    for firing in looking.outside {
        let asked = scheduler::answer(&firing.ask, looking.seams.as_ref());
        if let Some(waiting) = hub.fired_outside(firing, asked) {
            hub.timers_written(answer(waiting.kept_now()));
        }
    }
}

/// The answer of the store as it gave it.
fn as_given(kept: Kept) -> Kept {
    kept
}

/// The timers of the book that the hub follows, and how many times its `limits` job fired.
fn book_of(hub: &Hub<MemoryStore>) -> (usize, usize) {
    let followers = hub.projections();
    let book = followers.get::<Book>().expect("the hub follows the book");
    let job: JobName = limits::NAME.parse().expect("the name of the job");
    (book.timers().len(), book.fired(&job).len())
}

#[test]
fn the_hub_does_not_look_while_its_projections_do_not_follow_the_log() {
    let home = Home::new("hub-timers-unfolded").unwrap_or_else(|error| panic!("{error}"));
    let (mut hub, clock, _queue) = scheduled(&home);
    tick(&mut hub, as_given);
    assert_eq!(book_of(&hub), (1, 0), "the first look sets the timer");
    // A fold failed: the projections stand reset until a fold passes.
    hub.unfolded = Some(StoreError::new("the test fails the fold"));
    clock.advance(Duration::from_millis(60_000).expect("a length"));
    let looking = hub.look_on_the_clock();
    assert!(
        looking.waits.is_empty() && looking.outside.is_empty(),
        "no look over an empty book"
    );
    // The fold passes again, and the timer fires once.
    hub.catch_up_under_the_lock();
    assert!(hub.unfolded.is_none());
    tick(&mut hub, as_given);
    tick(&mut hub, as_given);
    assert_eq!(
        book_of(&hub),
        (2, 1),
        "one timer fired, and the next is set"
    );
}

#[test]
fn an_answer_that_is_no_commit_stops_the_scheduler_until_the_next_look_opens_it_again() {
    let home = Home::new("hub-timers-stopped").unwrap_or_else(|error| panic!("{error}"));
    let (mut hub, clock, queue) = scheduled(&home);
    // The store kept the batch of the set, but its answer was lost.
    tick(&mut hub, |_| Kept(Err(NotWritten::Lost), None));
    let said = queue.taken();
    assert!(
        said.contains("the scheduler stopped") && said.contains("the next look opens it again"),
        "{said}"
    );
    assert!(
        hub.scheduling
            .as_ref()
            .is_some_and(|scheduling| lock(&scheduling.scheduler).stopped())
    );
    // A stopped scheduler waits a whole round before it looks again, so that a store that keeps
    // refusing is not asked again on every turn.
    assert_eq!(hub.schedule_wait(), LOOK_EVERY);
    // The next look opens it again over the book read from the log, which holds the set: it is
    // not set twice.
    tick(&mut hub, as_given);
    assert_eq!(book_of(&hub), (1, 0), "the timer is set once");
    clock.advance(Duration::from_millis(60_000).expect("a length"));
    tick(&mut hub, as_given);
    tick(&mut hub, as_given);
    assert_eq!(book_of(&hub), (2, 1), "it fires once, and the next is set");
    assert!(queue.taken().is_empty(), "nothing more is said");
}

#[test]
fn the_tick_waits_while_the_ask_of_a_firing_is_outside() {
    let home = Home::new("hub-timers-outside").unwrap_or_else(|error| panic!("{error}"));
    let (mut hub, clock, _queue) = scheduled(&home);
    tick(&mut hub, as_given);
    clock.advance(Duration::from_millis(60_000).expect("a length"));
    let looking = hub.look_on_the_clock();
    for waiting in looking.waits {
        hub.timers_written(waiting.kept_now());
    }
    assert_eq!(looking.outside.len(), 1, "the job asks outside");
    // The timer stands due in the book while its ask is outside, and the tick does not look again
    // at once.
    assert!(
        hub.schedule_wait() >= LEAST_WAIT,
        "{:?}",
        hub.schedule_wait()
    );
    for firing in looking.outside {
        let asked = scheduler::answer(&firing.ask, looking.seams.as_ref());
        if let Some(waiting) = hub.fired_outside(firing, asked) {
            hub.timers_written(waiting.kept_now());
        }
    }
    assert_eq!(book_of(&hub), (2, 1), "it fired once, and the next is set");
}

#[test]
fn a_timer_due_before_the_scheduler_is_opened_again_is_late_away_and_not_down() {
    let home = Home::new("hub-timers-reopen").unwrap_or_else(|error| panic!("{error}"));
    let (mut hub, clock, _queue) = scheduled(&home);
    // The answer of the store to the set was lost, and the scheduler stopped while the daemon ran.
    tick(&mut hub, |_| Kept(Err(NotWritten::Lost), None));
    clock.advance(Duration::from_millis(180_000).expect("a length"));
    tick(&mut hub, as_given);
    tick(&mut hub, as_given);
    let followers = hub.projections();
    let book = followers.get::<Book>().expect("the hub follows the book");
    let job: JobName = limits::NAME.parse().expect("the name of the job");
    let fired = book.fired(&job);
    assert_eq!(fired.len(), 1, "{fired:?}");
    let late = fired[0].1.late.expect("it began late");
    // Due a minute after the daemon opened, while it ran: away, though the scheduler opened again
    // after it was due.
    assert_eq!(late.cause, LateCause::Away);
    assert_eq!(late.by, Duration::from_millis(120_000).expect("a length"));
}

#[test]
fn a_scheduler_opened_again_reads_jobs_toml_again_and_says_where_it_does_not_read() {
    let home = Home::new("hub-timers-reread").unwrap_or_else(|error| panic!("{error}"));
    let (mut hub, _clock, queue) = scheduled(&home);
    tick(&mut hub, |_| Kept(Err(NotWritten::Lost), None));
    let _ = queue.taken();
    std::fs::write(home.folder().join(FILE), "[limits]\non = yes\n")
        .expect("the file of the jobs is written");
    tick(&mut hub, as_given);
    let said = queue.taken();
    assert!(
        said.contains(FILE) && said.contains("every job is off"),
        "{said}"
    );
    assert!(
        (hub.scheduling.as_ref())
            .is_some_and(|scheduling| lock(&scheduling.scheduler).jobs().names().is_empty())
    );
}

#[test]
fn a_scheduler_stopped_over_a_due_timer_waits_a_whole_round() {
    let home = Home::new("hub-timers-refused").unwrap_or_else(|error| panic!("{error}"));
    let (mut hub, clock, _queue) = scheduled(&home);
    tick(&mut hub, as_given);
    clock.advance(Duration::from_millis(60_000).expect("a length"));
    // The store refuses the batch of the firing: the timer stands due in the book, and the tick
    // does not ask the store again before a whole round.
    tick(&mut hub, |_| {
        Kept(
            Err(NotWritten::Store(StoreError::new("the test refuses"))),
            None,
        )
    });
    assert!(
        hub.scheduling
            .as_ref()
            .is_some_and(|scheduling| lock(&scheduling.scheduler).stopped())
    );
    assert_eq!(hub.schedule_wait(), LOOK_EVERY);
}

#[test]
fn a_start_by_hand_of_a_job_that_is_off_is_told_once() {
    let home = Home::new("hub-timers-news").unwrap_or_else(|error| panic!("{error}"));
    let (mut hub, _clock, queue) = scheduled(&home);
    let name = "proposals".parse().expect("a name");
    started::leave(home.folder(), &name).expect("the mark stands");
    let mut said = String::new();
    for _ in 0..4 {
        tick(&mut hub, as_given);
        said.push_str(&queue.taken());
    }
    let told = said.matches("the job proposals was not started by hand");
    assert_eq!(told.count(), 1, "{said}");
}
