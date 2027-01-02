//! The task that looks at the processes of Hive which run on though their session counts as ended (`hub/runs_on.rs`), on
//! a time that the test moves: it looks soon after an end was told and once more ten seconds later, and it holds no
//! lock of the hub while it asks the system.

use hive_core::clock::SimulatedClock;
use hive_core::id::SessionId;
use hive_store::contract::MemoryStore;

use super::*;
use crate::daemon::hub::inboxed::runs_on::{Case, Part};
use crate::daemon::launched::keeper::Record;
use crate::daemon::ruled::Launches;

/// The part of the case, which counts how often it was asked with the lock of the hub held.
struct Free {
    of: Arc<Part>,
    hub: std::sync::Weak<Mutex<Hub<MemoryStore>>>,
    under_the_lock: std::sync::atomic::AtomicUsize,
}

impl Launches for Free {
    fn version(&self, harness: &str, session: &str) -> Option<hive_adapter::HarnessVersion> {
        self.of.version(harness, session)
    }

    fn held(&self) -> Option<std::collections::BTreeSet<SessionId>> {
        self.of.held()
    }

    fn runs(
        &self,
        sessions: &std::collections::BTreeSet<SessionId>,
    ) -> std::collections::BTreeMap<SessionId, Record> {
        let hub = self.hub.upgrade().expect("the hub of the test");
        if matches!(hub.try_lock(), Err(std::sync::TryLockError::WouldBlock)) {
            self.under_the_lock.fetch_add(1, Ordering::SeqCst);
        }
        self.of.runs(sessions)
    }
}

/// Moves the time of the runtime and the clock of the hub by `millis`, and lets what is due run to its end.
async fn pass(clock: &SimulatedClock, millis: u64) {
    clock.advance(hive_core::time::Duration::from_millis(millis).expect("a time"));
    tokio::time::advance(Duration::from_millis(millis)).await;
    for _ in 0..200 {
        let _ = tokio::task::spawn_blocking(std::thread::yield_now).await;
    }
}

/// An end that a hook told is looked at two seconds later, and not at the tick of a minute, and a second time ten
/// seconds after that. The record is in the log then, and what comes after costs no more than the question which
/// sessions are held.
#[test]
fn an_end_is_looked_at_soon_and_once_more_ten_seconds_later() {
    let mut case = Case::new();
    case.opens();
    case.ends();
    let (clock, part) = (Arc::clone(&case.clock), Arc::clone(&case.part));
    let hub = Arc::new(Mutex::new(case.hubbed.hub));
    let launches = Arc::new(Free {
        of: Arc::clone(&part),
        hub: Arc::downgrade(&hub),
        under_the_lock: std::sync::atomic::AtomicUsize::new(0),
    });
    let known = Arc::clone(&launches) as Arc<dyn Launches>;
    hub.lock().expect("the hub").launched_by(known);
    let asked = || part.asked.load(Ordering::SeqCst);
    let stands = Arc::new(AtomicBool::new(true));
    let of_the_task = Arc::clone(&stands);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("a runtime of the test");
    runtime.block_on(async {
        let its: Stands = Arc::new(move || of_the_task.load(Ordering::SeqCst));
        let task = tokio::spawn(look_who_runs_on(Arc::clone(&hub), its));
        pass(&clock, 0).await;
        pass(&clock, 1_900).await;
        assert_eq!(asked(), 0, "what told the end may not be kept yet");
        pass(&clock, 200).await;
        assert_eq!(asked(), 1, "the first look");
        pass(&clock, 9_000).await;
        assert_eq!(asked(), 1, "it waits");
        pass(&clock, 2_000).await;
        assert_eq!(asked(), 3, "the second look, and the writer");
        for _ in 0..3 {
            pass(&clock, 61_000).await;
        }
        assert_eq!(asked(), 3, "the end is taken back");
        assert!(!task.is_finished(), "it looks as long as the home stands");
        stands.store(false, Ordering::SeqCst);
        pass(&clock, 61_000).await;
        assert!(task.is_finished(), "it ends with the home");
    });
    assert_eq!(
        launches.under_the_lock.load(Ordering::SeqCst),
        1,
        "the writer alone"
    );
}
