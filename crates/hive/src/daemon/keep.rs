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
//!
//! What a job asks before it is answered: a job of a hook asks only that what it wrote be written
//! ([`Keeper::try_run_as`] with `Durability::Written`), as do the opening of a reader, which
//! writes nothing, and each part of a body of telemetry but its last (`telemetry.rs`, In parts),
//! and every other job asks that it be synced to the disk ([`Keeper::try_run`]). The writer of the
//! store on SQLite commits a group of jobs that ask only to be written without a sync of its
//! journal, and answers them at once, and its syncer syncs the journal behind them (the module doc
//! of `hive_store::sqlite::syncer`): so the answer of a hook waits for no sync of the disk, whose
//! syncs a busy disk holds for hundreds of milliseconds, but where its group holds a job that asks
//! for one, as the last part of a body of telemetry or a close of runs does, and the whole group
//! then waits for that sync. What must not come before what a job wrote is on the disk, as the
//! removal of a file of the spool whose hook a job took, waits for [`Keeper::once_synced`].

use core::fmt;
use std::io;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;

use hive_store::contract::{MemoryStore, Reader, Store, StoreError, Writer};
use hive_store::log::writer::{Log, Refused};
use hive_store::sqlite::{Durability, SqliteStore};

use super::disk::asking_none;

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

    /// Queues `job` as [`Keeper::try_run`] does, and calls `done` once what it wrote is as
    /// durable as `durability` asks: written, so that a crash of the process loses nothing of it,
    /// or synced to the disk. A keeper whose store keeps each write at once, as the store in memory,
    /// answers every job alike.
    fn try_run_as<R, J, D>(&self, durability: Durability, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut Self::Writer) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        let _ = durability;
        self.try_run(job, done)
    }

    /// Queues `job` as [`Keeper::try_run_as`] does, and waits for room where the queue is full: it is
    /// refused only where the keeper stopped. The thread of the keeper never calls it, which would wait
    /// for itself. A keeper that cannot wait refuses a job for a full queue here too.
    fn run_as<R, J, D>(&self, durability: Durability, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut Self::Writer) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        self.try_run_as(durability, job, done)
    }

    /// Calls `then` once the store is synced through every job that was answered before this call,
    /// on the thread that synced, or at once where it is already: `then` must not block. The
    /// close of the store syncs it and calls what waits, and only a sync that failed, or a call
    /// made once the close has begun, drops `then` without a call. A keeper whose store keeps each
    /// write at once calls it at once.
    fn once_synced(&self, then: Box<dyn FnOnce() + Send>) {
        then();
    }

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
        let job: Job = Box::new(move |store| asking_none(|| done(job(store))));
        match self.queue.try_send(Order::Job(job)) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(Busy::Full),
            Err(TrySendError::Disconnected(_)) => Err(Busy::Stopped),
        }
    }

    fn run_as<R, J, D>(&self, _durability: Durability, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut MemoryStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        let job: Job = Box::new(move |store| asking_none(|| done(job(store))));
        self.queue.send(Order::Job(job)).map_err(|_| Busy::Stopped)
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
        let job = move |store: &mut SqliteStore| asking_none(|| job(store));
        let done = move |kept| asking_none(|| done(kept));
        Self::try_run(self, job, done).map_err(|refused| match refused {
            Refused::Full => Busy::Full,
            Refused::Stopped => Busy::Stopped,
        })
    }

    fn try_run_as<R, J, D>(&self, durability: Durability, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        let job = move |store: &mut SqliteStore| asking_none(|| job(store));
        let done = move |kept| asking_none(|| done(kept));
        Self::try_run_as(self, durability, job, done).map_err(|refused| match refused {
            Refused::Full => Busy::Full,
            Refused::Stopped => Busy::Stopped,
        })
    }

    fn run_as<R, J, D>(&self, durability: Durability, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        let job = move |store: &mut SqliteStore| asking_none(|| job(store));
        let done = move |kept| asking_none(|| done(kept));
        Self::run_as(self, durability, job, done).map_err(|_| Busy::Stopped)
    }

    /// The syncs of the store say when it is synced through the commits that ended
    /// (`hive_store::sqlite::syncer`, What waits for a sync).
    fn once_synced(&self, then: Box<dyn FnOnce() + Send>) {
        self.syncs().once_synced(then);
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

/// A keeper of the tests whose store holds its syncs until the test lets them go.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    use super::*;

    /// What waits for a sync of the store.
    type Then = Box<dyn FnOnce() + Send>;

    /// A keeper of the tests over the keeper `K`, the store in memory ([`InMemory`]) or the
    /// writer of the store on SQLite (`Log`), that notes what each job asked before it is
    /// answered, and holds what waits for a sync of the store ([`Keeper::once_synced`]) until the
    /// test syncs it or fails the sync: a store whose syncs the test holds. Each job is run and
    /// answered by `K` as it asked.
    #[derive(Clone)]
    pub(crate) struct Holding<K> {
        keeper: K,
        asked: Arc<Mutex<Vec<Durability>>>,
        waiting: Arc<Mutex<Vec<Then>>>,
        /// Whether the next job that waits for room is not run.
        loses: Arc<AtomicBool>,
    }

    impl Holding<InMemory> {
        /// Starts the thread of the keeper over `store`.
        pub(crate) fn start(store: MemoryStore) -> io::Result<(Self, InMemoryRunning)> {
            let (keeper, running) = InMemory::start(store, QUEUE_OF_JOBS)?;
            Ok((Self::over(keeper), running))
        }
    }

    impl<K: Keeper> Holding<K> {
        /// Holds the syncs of the store of `keeper`, which runs the jobs.
        pub(crate) fn over(keeper: K) -> Self {
            Self {
                keeper,
                asked: Arc::default(),
                waiting: Arc::default(),
                loses: Arc::default(),
            }
        }

        /// What each job asked, in the order in which the jobs were queued.
        pub(crate) fn asked(&self) -> Vec<Durability> {
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }

        /// How many wait for a sync.
        pub(crate) fn waiting(&self) -> usize {
            self.waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len()
        }

        /// Lets the store sync: hands what waits for a sync to the keeper `K`, which calls it once
        /// its store is synced, and at once where its store keeps each write at once.
        pub(crate) fn sync(&self) {
            let due =
                core::mem::take(&mut *self.waiting.lock().unwrap_or_else(PoisonError::into_inner));
            for then in due {
                self.keeper.once_synced(then);
            }
        }

        /// Has the next job that waits for room in the queue end without a run, as where the store opens no
        /// transaction for its group.
        pub(crate) fn loses_the_next(&self) {
            self.loses.store(true, Ordering::SeqCst);
        }

        /// Fails the sync of the store: drops what waits for it without a call.
        pub(crate) fn fail(&self) {
            drop(core::mem::take(
                &mut *self.waiting.lock().unwrap_or_else(PoisonError::into_inner),
            ));
        }
    }

    impl<K: Keeper> Keeper for Holding<K> {
        type Writer = K::Writer;

        fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
        where
            R: Send + 'static,
            J: FnOnce(&mut K::Writer) -> Result<R, StoreError> + Send + 'static,
            D: FnOnce(Result<R, StoreError>) + Send + 'static,
        {
            self.try_run_as(Durability::Synced, job, done)
        }

        fn try_run_as<R, J, D>(&self, durability: Durability, job: J, done: D) -> Result<(), Busy>
        where
            R: Send + 'static,
            J: FnOnce(&mut K::Writer) -> Result<R, StoreError> + Send + 'static,
            D: FnOnce(Result<R, StoreError>) + Send + 'static,
        {
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(durability);
            self.keeper.try_run_as(durability, job, done)
        }

        fn run_as<R, J, D>(&self, durability: Durability, job: J, done: D) -> Result<(), Busy>
        where
            R: Send + 'static,
            J: FnOnce(&mut K::Writer) -> Result<R, StoreError> + Send + 'static,
            D: FnOnce(Result<R, StoreError>) + Send + 'static,
        {
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(durability);
            if self.loses.swap(false, Ordering::SeqCst) {
                done(Err(StoreError::new("the store opened no transaction")));
                return Ok(());
            }
            self.keeper.run_as(durability, job, done)
        }

        fn once_synced(&self, then: Box<dyn FnOnce() + Send>) {
            self.waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(then);
        }

        fn own_view(writer: &K::Writer, read: &mut dyn FnMut(&dyn Reader)) {
            K::own_view(writer, read);
        }
    }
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

    use super::super::disk::is_a_job;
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

    /// Every way into `keeper` runs its job, and what is called behind it, as work that asks no disk.
    fn asks_no_disk<K: Keeper>(keeper: &K, name: &str) {
        let (says, said) = mpsc::channel();
        for way in ["try_run", "try_run_as", "run_as"] {
            let of_the_job = says.clone();
            let behind = says.clone();
            let job = move |_: &mut K::Writer| {
                let _ = of_the_job.send(is_a_job());
                Ok(())
            };
            let done = move |_: Result<(), StoreError>| {
                let _ = behind.send(is_a_job());
            };
            match way {
                "try_run" => keeper.try_run(job, done),
                "try_run_as" => keeper.try_run_as(Durability::Written, job, done),
                _ => keeper.run_as(Durability::Written, job, done),
            }
            .expect("the job is taken");
            for of in ["the job", "what is called behind it"] {
                assert_eq!(said.recv_timeout(WAIT), Ok(true), "{name}, {way}: {of}");
            }
        }
        assert!(!is_a_job(), "this thread runs none");
    }

    #[test]
    fn every_job_of_a_keeper_is_one_that_asks_no_disk() {
        let (keeper, running) = started(QUEUE);
        asks_no_disk(&keeper, "InMemory in crates/hive/src/daemon/keep.rs");
        running.stop().expect("the keeper stops");
        let home = TestHome::new("keeper-asks-none").expect("a home of the test");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(7)).expect("seeded entropy draws");
        let roots = Roots::of_this_process();
        let opened = SqliteStore::open(home.folder(), made, &roots, crate::cli::db::pause());
        let store = opened.expect("the store of the test opens").store;
        let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer starts");
        asks_no_disk(&log, "Log in crates/hive/src/daemon/keep.rs");
        let stopped = running.stop().and_then(SqliteStore::close);
        stopped.expect("the writer stops and the store closes");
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
