//! The tests of the runs analysed as they fold with the group of their run.

use hive_core::clock::Draw;
use hive_core::id::{NodeId, RANDOM_BYTES, SessionId};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::log::follow::Followers;

use super::*;
use crate::findings::write;

/// The instant `millis` after the start of every test.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).unwrap()
}

/// A day, in milliseconds.
const DAY: i64 = 86_400_000;

/// The random part of an id: `n` in its first two bytes and `of` in its third.
fn random(n: u16, of: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[..2].copy_from_slice(&n.to_be_bytes());
    random[2] = of;
    random
}

/// The run of the number `n`.
fn run(n: u16) -> RunId {
    RunId::new(at(0), random(n, 1))
}

/// The group of the run `n` alone.
fn group(n: u16) -> Group {
    Group::of(run(n))
}

/// The text of the marker of a pass over the run `n` at `millis`.
fn marker(n: u16, millis: i64) -> String {
    let node = NodeId::new(at(0), random(0, 9));
    let made = Draw::given(at(millis), random(n, 2));
    let took = Duration::from_millis(250).unwrap();
    let marker = write::marker(run(n), at(millis), node, made, took).expect("a marker is an event");
    serde_json::to_string(&marker).expect("an event is JSON")
}

/// A daemon in a test: its log, and what it follows of it.
struct Daemon {
    store: MemoryStore,
    seen: Followers,
}

impl Daemon {
    /// A daemon that follows the runs analysed and has seen nothing.
    fn new() -> Self {
        let mut seen = Followers::new();
        seen.add_parted(Analysed::default())
            .expect("one projection of the runs analysed");
        Self {
            store: MemoryStore::new(StoreId::new(Draw::given(at(0), [5; RANDOM_BYTES]))),
            seen,
        }
    }

    /// Appends texts to the log and follows it.
    fn take(&mut self, texts: Vec<String>) {
        self.store
            .append(texts)
            .expect("the store in memory appends");
        self.seen
            .catch_up(&self.store.reader())
            .expect("the store in memory reads");
    }

    /// The runs analysed that it follows.
    fn analysed(&self) -> &Analysed {
        self.seen
            .get::<Analysed>()
            .expect("the runs analysed are followed")
    }
}

/// The markers of a group go with it and those of another group stay; the projection then holds
/// no run of the group, and a group brought back from the log leaves it as it was.
#[test]
fn the_runs_of_a_group_go_with_it_and_come_back_with_it() {
    let mut daemon = Daemon::new();
    daemon.take(vec![marker(1, 0), marker(2, 0), marker(3, 0)]);
    let whole = daemon.analysed().clone();
    let mut both = group(1);
    both.runs.insert(run(2));
    assert!(whole.holds(&Key::Run(run(1))));
    assert!(!whole.holds(&Key::Run(run(4))));
    assert!(!whole.holds(&Key::Session(SessionId::new(at(0), random(1, 1)))));
    daemon.seen.forget_group(&both);
    let folded = daemon.analysed();
    assert_eq!(folded.len(), 1);
    assert!(!folded.has(run(1)) && !folded.has(run(2)) && folded.has(run(3)));
    assert!(!folded.holds(&Key::Run(run(1))));
    assert!(folded.holds(&Key::Run(run(3))));
    daemon
        .seen
        .bring_back(&daemon.store.reader(), &both)
        .expect("the store in memory reads");
    assert_eq!(daemon.analysed(), &whole);
}

/// Over a simulated year of a run a day, each folding with its group two days after its pass,
/// memory marks the runs of two days at most, while a twin that never folds marks every run, and
/// the two agree on every run that stands.
#[test]
fn over_a_year_memory_marks_the_runs_of_two_days() {
    const DAYS: u16 = 365;
    let mut daemon = Daemon::new();
    let mut twin = Daemon::new();
    let mut most = 0;
    for day in 0..DAYS {
        let texts = vec![marker(day, i64::from(day) * DAY)];
        daemon.take(texts.clone());
        twin.take(texts);
        if let Some(old) = day.checked_sub(2) {
            daemon.seen.forget_group(&group(old));
        }
        most = most.max(daemon.analysed().len());
        for stands in day.saturating_sub(1)..=day {
            assert_eq!(
                daemon.analysed().has(run(stands)),
                twin.analysed().has(run(stands))
            );
        }
    }
    assert!(most <= 2, "memory marked {most} runs");
    assert_eq!(twin.analysed().len(), usize::from(DAYS));
    assert!(daemon.analysed().has(run(DAYS - 1)));
    assert!(!daemon.analysed().has(run(0)));
}
