//! The start of a hub that folds, over a reader of the log that it is given for it
//! (`Given::log`), or over the one that reads the log ahead. What a start answers over that one,
//! every other test of the fold holds whose hub is made as the daemon's is (`Hub::folding`).

use core::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hive_core::id::{ProjectId, RunId};
use hive_core::name::RunName;
use hive_store::contract::{
    Counts, Difference, Page, Position, ReadError, Reader, Scope, Store as _, StoreError, StoreId,
    Stored,
};
use hive_store::log::writer::Log;
use hive_store::sqlite::LogAhead;
use uuid::Uuid;

use super::super::super::{Given, Hub};
use super::{Bench, DAY_MS, after, latest, logs};
use crate::daemon::keep::QUEUE_OF_JOBS;
use crate::daemon::starting::Starting;

/// A reader of the log that counts the pages that it gives.
struct Counted {
    log: LogAhead,
    pages: Arc<AtomicUsize>,
}

impl Reader for Counted {
    fn store(&self) -> StoreId {
        self.log.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.pages.fetch_add(1, Ordering::SeqCst);
        self.log.read(scope, after, limit)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.log.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.log.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.log.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.log.run_named(project, name)
    }
}

/// The start takes the whole log through the reader that it is given for that, also where it says how
/// far it is, as the start of a daemon does. The hub lets that reader go as it hands its store over,
/// with whatever it holds open.
#[test]
fn the_start_reads_the_log_through_the_reader_given_for_it_and_lets_it_go() {
    for (word, says) in [("fold-ahead", false), ("fold-ahead-says", true)] {
        reads_through_the_reader(&mut forty(word), says);
    }
}

/// A bench whose store holds the log of forty agents.
fn forty(word: &str) -> Bench {
    let (_, log) = logs()
        .into_iter()
        .find(|(name, _)| name.ends_with("forty"))
        .expect("the log of forty agents");
    let mut bench = Bench::new(word, after(latest(&log.texts), DAY_MS));
    bench.append(&log.texts);
    bench
}

fn reads_through_the_reader(bench: &mut Bench, says: bool) {
    let begun = Starting::begin(bench.home.folder());
    let parts = bench.parts();
    let pages = Arc::new(AtomicUsize::new(0));
    let reader = Arc::new(Counted {
        log: parts.store.log_ahead(),
        pages: Arc::clone(&pages),
    });
    let held = Arc::downgrade(&reader);
    let given = Given {
        log: Some(reader),
        starting: says.then(|| begun.starting()),
        ..Given::default()
    };
    let last = (parts.store.reader())
        .read(&Scope::All, None, NonZeroUsize::MAX)
        .expect("the log reads")
        .until;
    let mut hub = Hub::folding(parts, given);
    assert_eq!(hub.reached(), last, "the projections hold the whole log");
    assert!(pages.load(Ordering::SeqCst) > 0, "read through the reader");
    assert!(held.upgrade().is_some(), "a start that failed reads again");
    let running = hub
        .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
        .expect("the writer starts");
    assert!(held.upgrade().is_none(), "the reader went");
    drop(hub);
    drop(running);
}

/// The daemon makes its hub with no reader for the start (`listen.rs`), and so has the log read ahead.
#[test]
fn a_hub_that_folds_and_is_given_no_reader_has_the_log_read_ahead() {
    let mut bench = forty("fold-ahead-none");
    let given = Given::default();
    assert!(given.log.is_none());
    let hub = Hub::folding(bench.parts(), given);
    assert!(hub.log.is_some(), "until the store is handed over");
}
