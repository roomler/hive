//! Where the appends of the daemon run: one thread that owns the writer of the store, and takes
//! jobs from a bounded queue in their order ([`Keeper`]).
//!
//! The daemon never writes the store on a thread of its runtime. A hook is observed and its batch
//! appended by one job on the thread of the keeper. The job's answer comes back through `done`,
//! which completes a channel of tokio and never blocks. A job that finds the queue full is refused
//! at once ([`Busy::Full`]), and the hook is answered `503 busy`, which the shim takes as a daemon
//! that did not take the hook: it spools it, and the harness goes on.
//!
//! The store on SQLite (block B08) has this shape: `Log::try_run` with a writer thread that commits
//! the jobs that wait in one group. The daemon starts that thread over its store ([`Keeper`] for
//! `Log`, here), and [`InMemory`] is the keeper of the tests that need no database: a thread over
//! the store in memory with the same rules.
//!
//! Jobs in flight: the hub hands the keeper the job of a hook and lets go of its lock, and the
//! socket waits for the answer outside it, so the hooks in flight wait in the queue together and
//! the writer commits each group once. A job reads the store as the writer sees it
//! ([`Keeper::own_view`]): what the commits and the jobs before it in its open group wrote. So the
//! ingest opens the run of a new session once, however many of its hooks share a group.

use core::fmt;
use std::io;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;

use hive_store::contract::{MemoryStore, Reader, Store, StoreError, Writer};
use hive_store::log::writer::{Log, Refused};
use hive_store::sqlite::SqliteStore;

/// The most jobs that wait for the keeper.
pub const QUEUE: usize = 1024;

/// [`QUEUE`], as the keepers take it.
pub const QUEUE_OF_JOBS: NonZeroUsize = NonZeroUsize::new(QUEUE).expect("a queue holds a job");

/// Why a job was not taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Busy {
    /// The queue is full: the daemon answers `503 busy`.
    Full,
    /// The keeper stopped: the daemon is stopping.
    Stopped,
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full => f.write_str("the queue of the store is full"),
            Self::Stopped => f.write_str("the store is stopping"),
        }
    }
}

/// The thread that owns the writer of the store, and runs each job with it, in order.
pub trait Keeper: Clone + Send + Sync + 'static {
    /// The writer that a job is given.
    type Writer: Writer;

    /// Queues `job`, and calls `done` with its result once what it wrote is kept. It never waits:
    /// a full queue is [`Busy::Full`] at once. A job that panics is undone, and its `done` is
    /// dropped without a call.
    fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut Self::Writer) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static;

    /// Reads the store as a job of this keeper sees it: the writer's own view, which holds what the
    /// jobs before the job in its open group wrote before the group commits. `read` is called once.
    fn own_view(writer: &Self::Writer, read: &mut dyn FnMut(&dyn Reader));
}

type Job = Box<dyn FnOnce(&mut MemoryStore) + Send>;

enum Order {
    Job(Job),
    Stop,
}

/// The keeper of the store in memory: one thread, one bounded queue.
#[derive(Clone, Debug)]
pub struct InMemory {
    queue: SyncSender<Order>,
}

impl fmt::Debug for Order {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Job(_) => "Job",
            Self::Stop => "Stop",
        })
    }
}

/// The thread of an [`InMemory`] keeper, which [`InMemoryRunning::stop`] ends.
#[derive(Debug)]
pub struct InMemoryRunning {
    thread: JoinHandle<MemoryStore>,
    keeper: InMemory,
}

impl InMemory {
    /// Starts the thread of the keeper over `store`, with a queue of at most `queue` jobs.
    pub fn start(store: MemoryStore, queue: NonZeroUsize) -> io::Result<(Self, InMemoryRunning)> {
        let (sender, receiver) = sync_channel(queue.get());
        let thread = std::thread::Builder::new()
            .name("hive-daemon-keeper".to_owned())
            .spawn(move || work(store, &receiver))?;
        let keeper = Self { queue: sender };
        Ok((keeper.clone(), InMemoryRunning { thread, keeper }))
    }
}

impl Keeper for InMemory {
    type Writer = MemoryStore;

    fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut MemoryStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        let job: Job = Box::new(move |store| done(job(store)));
        match self.queue.try_send(Order::Job(job)) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(Busy::Full),
            Err(TrySendError::Disconnected(_)) => Err(Busy::Stopped),
        }
    }

    /// The store in memory keeps each append at once, and a reader of it sees every one.
    fn own_view(writer: &MemoryStore, read: &mut dyn FnMut(&dyn Reader)) {
        read(&writer.reader());
    }
}

/// The writer thread of the store on SQLite (block B08) is the keeper of the daemon: it runs the
/// jobs that wait in one group, and answers each once the group is on the disk.
impl Keeper for Log {
    type Writer = SqliteStore;

    fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        Self::try_run(self, job, done).map_err(|refused| match refused {
            Refused::Full => Busy::Full,
            Refused::Stopped => Busy::Stopped,
        })
    }

    /// The writer of the store on SQLite is a reader of its own view (`hive_store::sqlite`).
    fn own_view(writer: &SqliteStore, read: &mut dyn FnMut(&dyn Reader)) {
        read(writer);
    }
}

impl InMemoryRunning {
    /// Runs the jobs that wait, ends the thread and gives the store back: the flushing stop.
    pub fn stop(self) -> io::Result<MemoryStore> {
        let _ = self.keeper.queue.send(Order::Stop);
        self.thread
            .join()
            .map_err(|_| io::Error::other("the thread of the keeper panicked"))
    }
}

fn work(mut store: MemoryStore, queue: &Receiver<Order>) -> MemoryStore {
    while let Ok(order) = queue.recv() {
        match order {
            Order::Job(job) => {
                // A job that panics drops its answer, and the keeper goes on with the next.
                let _ = catch_unwind(AssertUnwindSafe(|| job(&mut store)));
            }
            Order::Stop => break,
        }
    }
    store
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::Duration;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_store::contract::StoreId;
    use hive_store::sqlite::local::Roots;
    use hive_testkit::runner::home::Home as TestHome;

    use super::*;

    /// The wait of a test for the thread of the keeper, a channel timeout: far past what a job
    /// takes.
    const WAIT: Duration = Duration::from_secs(30);

    fn store() -> MemoryStore {
        let clock = SimulatedClock::new(Timestamp::MIN);
        MemoryStore::new(StoreId::new(
            draw(&clock, &SeededEntropy::new(7)).expect("seeded entropy draws"),
        ))
    }

    fn started(queue: usize) -> (InMemory, InMemoryRunning) {
        InMemory::start(store(), NonZeroUsize::new(queue).expect("a queue"))
            .expect("the thread of the keeper starts")
    }

    #[test]
    fn a_full_queue_refuses_at_once() {
        let (keeper, running) = started(1);
        let (began, beginning) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        keeper
            .try_run(
                move |_store| {
                    let _ = began.send(());
                    let _ = released.recv_timeout(WAIT);
                    Ok(())
                },
                |_: Result<(), StoreError>| {},
            )
            .expect("the first job is taken");
        beginning
            .recv_timeout(WAIT)
            .expect("the thread runs the first job");
        keeper
            .try_run(|_store| Ok(()), |_: Result<(), StoreError>| {})
            .expect("the second job waits in the queue of one");
        assert_eq!(
            keeper.try_run(|_store| Ok(()), |_: Result<(), StoreError>| {}),
            Err(Busy::Full),
            "a job past the queue is refused at once, while the thread is busy"
        );
        drop(release);
        running.stop().expect("the keeper stops");
        assert_eq!(
            keeper.try_run(|_store| Ok(()), |_: Result<(), StoreError>| {}),
            Err(Busy::Stopped),
            "a keeper that stopped takes no job"
        );
    }

    #[test]
    fn stop_runs_the_jobs_that_wait_and_gives_the_store_back() {
        let (keeper, running) = started(QUEUE);
        let (done, answers) = mpsc::channel();
        for n in 0..100_u32 {
            let done = done.clone();
            keeper
                .try_run(
                    move |store: &mut MemoryStore| Ok((n, store.store())),
                    move |answer| {
                        let _ = done.send(answer);
                    },
                )
                .expect("a job is taken");
        }
        drop(done);
        let id = running.stop().expect("the keeper stops").store();
        let answered: Vec<(u32, StoreId)> = answers
            .iter()
            .map(|answer| answer.expect("each job ran"))
            .collect();
        assert_eq!(
            answered,
            (0..100).map(|n| (n, id)).collect::<Vec<_>>(),
            "every job that waited ran, in its order, on the store that the stop gives back"
        );
    }

    #[test]
    fn a_job_that_panics_drops_its_answer_and_the_next_job_runs() {
        let (keeper, running) = started(QUEUE);
        let (first, first_answer) = mpsc::channel::<Result<(), StoreError>>();
        let (second, second_answer) = mpsc::channel::<Result<u8, StoreError>>();
        keeper
            .try_run(
                |_store| -> Result<(), StoreError> { panic!("a job of the test panics") },
                move |answer| {
                    let _ = first.send(answer);
                },
            )
            .expect("the job is taken");
        keeper
            .try_run(
                |_store| Ok(7),
                move |answer| {
                    let _ = second.send(answer);
                },
            )
            .expect("the next job is taken");
        assert_eq!(
            second_answer.recv_timeout(WAIT).map(Result::ok),
            Ok(Some(7)),
            "the job after one that panicked runs"
        );
        assert!(
            matches!(
                first_answer.recv_timeout(WAIT),
                Err(RecvTimeoutError::Disconnected)
            ),
            "the answer of a job that panicked is dropped without a call"
        );
        running.stop().expect("the keeper stops");
    }

    /// The writer thread of the store on SQLite refuses as every keeper refuses: a job past its
    /// queue at once as [`Busy::Full`], and every job after its stop as [`Busy::Stopped`], which
    /// the hub answers `503`.
    #[test]
    fn the_writer_of_the_store_refuses_as_a_keeper_refuses() {
        let home = TestHome::new("keeper").expect("a home of the test");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(7)).expect("seeded entropy draws");
        let store = SqliteStore::open(
            home.folder(),
            made,
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the test opens")
        .store;
        let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer starts");
        let keeper: &dyn Fn() -> Result<(), Busy> =
            &|| Keeper::try_run(&log, |_store| Ok(()), |_: Result<(), StoreError>| {});
        let (began, beginning) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        Keeper::try_run(
            &log,
            move |_store| {
                let _ = began.send(());
                let _ = released.recv_timeout(WAIT);
                Ok(())
            },
            |_: Result<(), StoreError>| {},
        )
        .expect("the first job is taken");
        beginning
            .recv_timeout(WAIT)
            .expect("the writer runs the first job");
        keeper().expect("the second job waits in the queue of one");
        assert_eq!(
            keeper(),
            Err(Busy::Full),
            "a job past the queue of the writer is refused at once, while the writer is busy"
        );
        drop(release);
        running
            .stop()
            .and_then(SqliteStore::close)
            .expect("the writer stops and the store closes");
        assert_eq!(
            keeper(),
            Err(Busy::Stopped),
            "a writer that stopped takes no job"
        );
    }
}
