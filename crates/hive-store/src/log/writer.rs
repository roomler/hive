//! The writer thread: a thread of its own owns the one writer of a store on SQLite, takes jobs
//! from a bounded queue, and answers each once what it wrote is written, or synced to the disk, as
//! the job asks ([`Durability`]).
//!
//! A job is a closure that gets the writer, `&mut SqliteStore`, which is the contract's `Writer`,
//! `Blobs` and a `Reader` of its own view, so the ingest's `take<W: Writer>` runs in a job as it
//! is. Its answer is a second closure, `done`, which the thread calls with what the job gave once
//! the group of the job committed, or with the error that kept it out. `done` must not block: the
//! daemon completes a oneshot channel of tokio in it, and the thread never touches tokio. Neither a
//! job nor a `done` queues a job with [`Log::run`]: it would wait for room that only this thread
//! makes.
//!
//! The thread takes the first job that waits and every job that waits behind it, up to
//! [`GROUP_MOST`], into one transaction, each job in a savepoint of its own: a job that fails is
//! rolled back alone, and the others of the group are kept. One commit answers them all, in the
//! order in which they came. So an idle store commits a job at once, and a busy one commits many at
//! once, and no timer gathers them. A job that panics is rolled back, and its `done` is dropped
//! without a call, which a oneshot channel reports as a sender that went away. A `done` that
//! panics stops neither the thread nor the answers after it.
//!
//! A job is handed with what it asks before it is answered. [`Log::run`] and [`Log::try_run`] hand
//! it as [`Durability::Synced`]: its group commits under `synchronous=FULL`, one sync of the
//! journal for the group, and it is answered once the store is synced through its commit, so that
//! an answer that decides never rests on what a loss of power may still take. A group that changed
//! no row writes no frame, and its commit syncs nothing, under `FULL` too: where the commit before
//! it is not synced yet, the thread wakes the syncer at once, goes on with the next group, and the
//! syncer answers the jobs of the group once its pass covered the commit (`Syncs::once_covered`).
//! Where that sync fails, or the syncer ends without it, they are answered with an error. Where a
//! sync failed before, every group commits under `FULL`, and a group that changed no row is
//! answered where the commit before it synced the journal, and otherwise with an error: no pass of
//! the syncer covers it any more. [`Log::run_as`] and [`Log::try_run_as`] may hand it as
//! [`Durability::Written`]: a group of such jobs alone commits without a sync and is answered at
//! once, and the syncer of the store syncs the journal behind it (`crate::sqlite::syncer`). The
//! thread wakes the syncer once its queue is empty, and at least once every
//! [`EVERY`](crate::sqlite::syncer::EVERY) groups of a stream that never empties it. [`Log::syncs`]
//! says how far the store is synced.
//!
//! No commit copies the journal into the database file. Once the jobs of a group are answered, the
//! thread wakes the checkpointer of the store each time that the journal grew by its bound, and
//! waits for it, for a bounded time, only where a stream of groups never let it copy the journal
//! whole (`SqliteStore::after_group`). [`Log::depth`] says how long the journal is.
//!
//! Where the transaction of a group fails, at its beginning, at a savepoint or at its commit, the
//! whole group is rolled back in the store as it stands, and every job of it is answered with the
//! error, so that no job is told that it was written when it may not have been. A commit that
//! failed may be found done all the same once the store is opened again, since the journal may
//! hold it (`SqliteStore::commit_group`).
//!
//! **A job that runs alone** ([`Log::try_alone`]) opens transactions of its own, which no group holds: the making of an
//! index is one, since it has to know that no row was written since it read the log, and holds the whole file before it
//! commits. The group before it commits and is answered first, and every job behind it waits until it is done.
//!
//! The queue is bounded: [`Log::try_run`] refuses a job when it is full, so the daemon can answer
//! that it is busy, and [`Log::run`] waits for room, for a caller on a thread of its own.
//! [`Running::stop`] lets the jobs queued before it run, and gives the store back to be closed.

use core::fmt;
use core::num::NonZeroUsize;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::thread::JoinHandle;

use crate::contract::StoreError;
use crate::sqlite::{Depth, Durability, SqliteStore, Syncs};

/// The most jobs in one group, so that one commit stays short.
pub const GROUP_MOST: usize = 256;

/// Marks a point of the kill test (`crate::sqlite::points`). It is compiled in the tests of this
/// crate alone: in the binary it is nothing. The group methods of the store mark the points of a
/// group's transaction; the thread marks what follows the commit.
macro_rules! reached {
    ($point:ident) => {
        #[cfg(test)]
        crate::sqlite::points::reached(crate::sqlite::points::Point::$point)
    };
}

/// The answer of a job: called with the end of its group, `Ok` where the group committed.
type Finish = Box<dyn FnOnce(Result<(), &StoreError>) + Send>;

/// The answers of a group whose jobs asked for a sync: given once its commit is covered by a sync
/// that passed ([`Deferred::synced`]), at once where it is, and with an error where the syncs of
/// the store drop them, as where a sync failed before the commit is covered.
struct Deferred(Vec<Finish>);

impl Deferred {
    /// Answers each job of the group, in its order: the store is synced through its commit.
    fn synced(mut self) {
        for finish in core::mem::take(&mut self.0) {
            // A `done` that panics fails its caller alone.
            let _ = catch_unwind(AssertUnwindSafe(|| finish(Ok(()))));
        }
    }
}

impl Drop for Deferred {
    /// Answers each job that the syncer did not answer with an error: its group committed, and the
    /// store is not synced through the commit.
    fn drop(&mut self) {
        let error = StoreError::new(
            "the group of the job committed, and a sync of the store failed before the store was synced through it",
        );
        for finish in core::mem::take(&mut self.0) {
            let _ = catch_unwind(AssertUnwindSafe(|| finish(Err(&error))));
        }
    }
}

/// A job as the thread runs it, given the writer, or given nothing where it does not run because
/// its group failed before it: whether to keep what it wrote, and its answer.
type Job = Box<dyn FnOnce(Option<&mut SqliteStore>) -> (bool, Finish) + Send>;

/// A job that runs outside of every group and tells what became of it itself.
type Alone = Box<dyn FnOnce(&mut SqliteStore) + Send>;

/// What ends a group before every job that waits is in it.
enum End {
    /// The group ended with the queue, or is full.
    None,
    /// This job runs next, alone.
    Alone(Alone),
    /// The thread stops.
    Stop,
}

/// What the queue carries.
enum Command {
    /// A job, and what it asks before it is answered.
    Job(Job, Durability),
    /// A job outside of every group.
    Alone(Alone),
    /// The end: the jobs before it run, and the thread gives the store back.
    Stop,
}

/// The queue of the writer thread. A clone sends to the same thread.
#[derive(Clone)]
pub struct Log {
    queue: SyncSender<Command>,
    /// How far the store is synced.
    syncs: Syncs,
    /// How long the journal of the store is.
    depth: Depth,
}

/// The writer thread, which gives the store back when it stops.
pub struct Running {
    thread: JoinHandle<SqliteStore>,
    log: Log,
}

/// Why a job was not queued. Neither the job nor its `done` ran, and both were dropped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The queue is full.
    Full,
    /// The thread stopped.
    Stopped,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Full => "the queue of the writer of the store is full",
            Self::Stopped => "the writer of the store stopped",
        })
    }
}

impl std::error::Error for Refused {}

impl Log {
    /// Starts the writer thread with the store and a queue of `queue` jobs.
    pub fn start(store: SqliteStore, queue: NonZeroUsize) -> io::Result<(Self, Running)> {
        let (sender, receiver) = sync_channel(queue.get());
        let (syncs, depth) = (store.syncs(), store.depth());
        let thread = std::thread::Builder::new()
            .name("hive-store-writer".to_owned())
            .spawn(move || work(store, &receiver))?;
        let log = Self {
            queue: sender,
            syncs,
            depth,
        };
        Ok((log.clone(), Running { thread, log }))
    }

    /// Queues a job that is answered once what it wrote is synced, and waits for room while the
    /// queue is full.
    pub fn run<R, J, D>(&self, job: J, done: D) -> Result<(), Refused>
    where
        R: Send + 'static,
        J: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        self.run_as(Durability::Synced, job, done)
    }

    /// Queues a job that is answered once what it wrote is synced, where there is room, and
    /// refuses it at once where there is none.
    pub fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Refused>
    where
        R: Send + 'static,
        J: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        self.try_run_as(Durability::Synced, job, done)
    }

    /// Queues a job that is answered once what it wrote is as `durable` as it asks, and waits for
    /// room while the queue is full.
    pub fn run_as<R, J, D>(&self, durable: Durability, job: J, done: D) -> Result<(), Refused>
    where
        R: Send + 'static,
        J: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        self.queue
            .send(Command::Job(boxed(job, done), durable))
            .map_err(|_| Refused::Stopped)
    }

    /// Queues a job that is answered once what it wrote is as `durable` as it asks, where there is
    /// room, and refuses it at once where there is none.
    pub fn try_run_as<R, J, D>(&self, durable: Durability, job: J, done: D) -> Result<(), Refused>
    where
        R: Send + 'static,
        J: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        match self.queue.try_send(Command::Job(boxed(job, done), durable)) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(Refused::Full),
            Err(TrySendError::Disconnected(_)) => Err(Refused::Stopped),
        }
    }

    /// Queues a job that runs alone, once the group before it was committed and answered, where there is room (the module
    /// doc). It opens its own transactions, and what comes behind it waits for as long as it takes. A job that panics
    /// leaves no transaction open.
    pub fn try_alone(
        &self,
        job: impl FnOnce(&mut SqliteStore) + Send + 'static,
    ) -> Result<(), Refused> {
        match self.queue.try_send(Command::Alone(Box::new(job))) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(Refused::Full),
            Err(TrySendError::Disconnected(_)) => Err(Refused::Stopped),
        }
    }

    /// How far the store of the thread is synced, which stays readable once the thread stopped.
    pub fn syncs(&self) -> &Syncs {
        &self.syncs
    }

    /// How long the journal of the store is, as the last group of the thread left it.
    pub fn depth(&self) -> &Depth {
        &self.depth
    }
}

impl Running {
    /// Stops the thread once the jobs queued before run and are answered, but for those that the
    /// syncer answers (the module doc), which it answers as the store closes at the latest, and
    /// gives the store back. A job that a clone of the log queues after it is dropped with its
    /// `done`, and every later call of a clone is refused as [`Refused::Stopped`].
    pub fn stop(self) -> Result<SqliteStore, StoreError> {
        let Self { thread, log } = self;
        // The end goes behind every job queued before it, and waits for room in a full queue.
        let _ = log.queue.send(Command::Stop);
        drop(log);
        thread
            .join()
            .map_err(|_| StoreError::new("the writer thread panicked"))
    }
}

/// A job and its answer, as the thread runs them.
fn boxed<R, J, D>(job: J, done: D) -> Job
where
    R: Send + 'static,
    J: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
    D: FnOnce(Result<R, StoreError>) + Send + 'static,
{
    Box::new(move |store: Option<&mut SqliteStore>| {
        let Some(store) = store else {
            // The group failed before the job: the job does not run, and its answer is the
            // error of the group.
            let finish: Finish = Box::new(move |ended| {
                done(Err(ended.err().map_or_else(
                    || StoreError::new("the group of the job did not run it"),
                    shared,
                )));
            });
            return (false, finish);
        };
        let gave = job(store);
        let keep = gave.is_ok();
        let finish: Finish = Box::new(move |ended| match (gave, ended) {
            (Ok(value), Ok(())) => done(Ok(value)),
            (Ok(_), Err(error)) => done(Err(shared(error))),
            (Err(error), _) => done(Err(error)),
        });
        (keep, finish)
    })
}

/// The error of a group, for one of its jobs: an error of its own with the same cause.
fn shared(error: &StoreError) -> StoreError {
    use std::error::Error as _;
    StoreError::new(
        error
            .source()
            .map_or_else(|| error.to_string(), ToString::to_string),
    )
}

/// The loop of the thread: a group after a group, until the end comes or every log is gone. After
/// each group the thread wakes the syncer at least once every
/// [`EVERY`](crate::sqlite::syncer::EVERY) groups, and once its queue
/// is empty, before it waits for the next job, and before it gives the store back.
fn work(mut store: SqliteStore, queue: &Receiver<Command>) -> SqliteStore {
    loop {
        let first = match queue.try_recv() {
            Ok(command) => command,
            Err(TryRecvError::Empty) => {
                store.sync_behind(true);
                match queue.recv() {
                    Ok(command) => command,
                    Err(_) => break,
                }
            }
            Err(TryRecvError::Disconnected) => break,
        };
        let (jobs, durability, end) = gather(first, queue);
        if !jobs.is_empty() {
            run_group(&mut store, jobs, durability);
            store.sync_behind(false);
        }
        match end {
            End::None => {}
            End::Alone(job) => {
                if catch_unwind(AssertUnwindSafe(|| job(&mut store))).is_err() {
                    store.rollback_group();
                }
            }
            End::Stop => break,
        }
    }
    store.sync_behind(true);
    store
}

/// The jobs of one group: the first command and every job that waits behind it, up to
/// [`GROUP_MOST`], what the group asks before its jobs are answered, a sync where one of them asks
/// for it, and what ended it. What waits behind the end of the thread is not taken: it is
/// dropped with the queue once the thread gives the store back.
fn gather(first: Command, queue: &Receiver<Command>) -> (Vec<Job>, Durability, End) {
    let mut jobs = Vec::new();
    let mut durability = Durability::Written;
    let mut next = Some(first);
    while let Some(command) = next {
        match command {
            Command::Job(job, asked) => {
                if asked == Durability::Synced {
                    durability = Durability::Synced;
                }
                jobs.push(job);
            }
            Command::Alone(job) => return (jobs, durability, End::Alone(job)),
            Command::Stop => return (jobs, durability, End::Stop),
        }
        if jobs.len() == GROUP_MOST {
            break;
        }
        next = queue.try_recv().ok();
    }
    (jobs, durability, End::None)
}

/// Runs the jobs of one group in one transaction, each in a savepoint, commits, and answers each
/// in its order. Where the transaction fails before the commit, the jobs after the failure do not
/// run, and the group is rolled back.
fn run_group(store: &mut SqliteStore, jobs: Vec<Job>, durability: Durability) {
    let mut answers: Vec<Finish> = Vec::with_capacity(jobs.len());
    let mut failed = store.begin_group(durability).err();
    for job in jobs {
        if failed.is_none()
            && let Err(error) = store.mark_job()
        {
            failed = Some(error);
        }
        if failed.is_some() {
            let (_, finish) = job(None);
            answers.push(finish);
            continue;
        }
        let ran = catch_unwind(AssertUnwindSafe(|| job(Some(&mut *store))));
        let ended = match ran {
            Ok((true, finish)) => {
                answers.push(finish);
                store.keep_job()
            }
            Ok((false, finish)) => {
                answers.push(finish);
                store.drop_job()
            }
            // The job panicked: what it wrote is dropped, and its `done` went with it.
            Err(_) => store.drop_job(),
        };
        if let Err(error) = ended {
            failed = Some(error);
        }
    }
    let ended = match failed {
        None => store.commit_group(),
        Some(error) => {
            store.rollback_group();
            Err(error)
        }
    };
    // A group that asked for a sync is answered once its commit is covered: at once where its
    // commit synced, and otherwise by the syncer, which the thread wakes at once, or with an error
    // where a sync failed (the module doc). Whether a sync failed is read with the rest, under the
    // lock of the syncs, so a failure that comes after the commit is never missed.
    if ended.is_ok() && durability == Durability::Synced {
        let syncs = store.syncs();
        let deferred = Deferred(answers);
        if syncs.once_covered(syncs.committed(), move || deferred.synced()) {
            store.sync_behind(true);
        }
    } else {
        for finish in answers {
            // A `done` that panics fails its caller alone.
            let _ = catch_unwind(AssertUnwindSafe(|| finish(ended.as_ref().map(|_| ()))));
        }
    }
    reached!(Answered);
    // Once its callers are answered: the journal, which the checkpointer copies beside the writer.
    store.after_group();
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{RecvTimeoutError, Sender, TryRecvError, channel};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use uuid::Uuid;

    use super::*;
    use crate::contract::{Reader, Store, Writer};
    use crate::sqlite::SqliteReader;
    use crate::sqlite::local::Roots;

    /// How long a test waits for what the writer thread sends, by the timeout of a channel: far
    /// past what it takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// The daemon shares the log among its tasks.
    const _: fn() = || {
        fn shared<T: Clone + Send + Sync + 'static>() {}
        shared::<Log>();
    };

    /// A new store in a new home of the kit. The home goes once the store is closed.
    fn opened(word: &str) -> (Home, SqliteStore) {
        let home = Home::new(word).expect("a home of the kit");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(8)).expect("a seeded source never fails");
        let opened = SqliteStore::open(
            home.folder(),
            made,
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .unwrap_or_else(|error| panic!("a new store opens: {error}"));
        (home, opened.store)
    }

    /// A queue of `jobs` jobs.
    fn queue(jobs: usize) -> NonZeroUsize {
        NonZeroUsize::new(jobs).expect("a queue holds a job")
    }

    /// The id and the text of the end of the run `n`, an event of its own.
    fn ended(n: u16) -> (Uuid, String) {
        let id = format!("019af81b-6c00-7707-8707-07070707{n:04x}");
        let text = format!(
            r#"{{"id":"{id}","at":"2026-12-07T10:00:00.000Z","node":"019af81b-6c00-7707-8707-070707070700","source":"hook","run":"{id}","kind":"run.ended","version":1,"data":{{"outcome":"closed"}}}}"#
        );
        (Uuid::parse_str(&id).expect("the id is a UUID"), text)
    }

    /// Whether a reader on a connection of its own sees the event: whether it was committed.
    fn seen(reader: &SqliteReader, id: Uuid) -> bool {
        reader.get(id).expect("the store reads").is_some()
    }

    /// Queues a job that holds the writer thread until the sender that this gives is dropped,
    /// and gives once the job runs: every job queued after it waits, and the next group takes
    /// them all.
    fn hold(log: &Log) -> Sender<()> {
        let (running, runs) = channel();
        let (go, gone) = channel::<()>();
        log.run(
            move |_: &mut SqliteStore| {
                let _ = running.send(());
                let _ = gone.recv_timeout(WAIT);
                Ok(())
            },
            |_| {},
        )
        .expect("the writer thread runs");
        runs.recv_timeout(WAIT).expect("the holding job runs");
        go
    }

    /// Stops the thread, and closes the store that it gives back.
    fn stopped(running: Running) {
        let store = running.stop().expect("the writer thread stops");
        store.close().expect("the store closes");
    }

    #[test]
    fn a_reader_sees_no_group_before_its_commit() {
        let (_home, store) = opened("writer-unseen");
        let reader = store.reader();
        let (log, running) = Log::start(store, queue(8)).expect("the writer thread starts");
        let go = hold(&log);
        let ((first, one), (second, two)) = (ended(1), ended(2));
        log.run(
            move |store: &mut SqliteStore| store.append(vec![one]),
            |_| {},
        )
        .expect("the writer thread runs");
        let (paused, pause) = channel();
        let (resume, resumed) = channel::<()>();
        let (answer, answers) = channel();
        log.run(
            move |store: &mut SqliteStore| {
                let appended = store.append(vec![two]);
                let _ = paused.send(());
                let _ = resumed.recv_timeout(WAIT);
                appended
            },
            move |appended| {
                let _ = answer.send(appended.is_ok());
            },
        )
        .expect("the writer thread runs");
        drop(go);
        pause
            .recv_timeout(WAIT)
            .expect("the last job of the group runs");
        assert!(
            !seen(&reader, first) && !seen(&reader, second),
            "a reader sees nothing of a group whose last job still runs"
        );
        drop(resume);
        assert!(
            answers
                .recv_timeout(WAIT)
                .expect("the last job of the group is answered"),
            "the group commits"
        );
        assert!(
            seen(&reader, first) && seen(&reader, second),
            "a reader sees the whole group once it committed"
        );
        drop(reader);
        stopped(running);
    }

    #[test]
    fn a_job_reads_what_the_jobs_before_it_wrote() {
        let (_home, store) = opened("writer-own-view");
        let reader = store.reader();
        let (log, running) = Log::start(store, queue(8)).expect("the writer thread starts");
        let go = hold(&log);
        let ((first, one), (_, two)) = (ended(1), ended(2));
        log.run(
            move |store: &mut SqliteStore| store.append(vec![one]),
            |_| {},
        )
        .expect("the writer thread runs");
        let (answer, answers) = channel();
        log.run(
            move |store: &mut SqliteStore| {
                let own = Reader::get(&*store, first)?.is_some();
                let other = seen(&reader, first);
                store.append(vec![two])?;
                Ok((own, other))
            },
            move |read| {
                let _ = answer.send(read);
            },
        )
        .expect("the writer thread runs");
        drop(go);
        let (own, other) = answers
            .recv_timeout(WAIT)
            .expect("the second job is answered")
            .expect("the second job reads and appends");
        assert!(
            own,
            "a job reads, through the writer, what the job before it in its group wrote"
        );
        assert!(
            !other,
            "the two jobs are of one group: another connection does not see the first yet"
        );
        stopped(running);
    }

    #[test]
    fn a_job_that_fails_is_rolled_back_alone() {
        let (_home, store) = opened("writer-fails");
        let reader = store.reader();
        let (log, running) = Log::start(store, queue(8)).expect("the writer thread starts");
        let go = hold(&log);
        let texts: Vec<(Uuid, String)> = (1..=3).map(ended).collect();
        let (answer, answers) = channel();
        for (n, (_, text)) in texts.iter().cloned().enumerate() {
            let answer = answer.clone();
            log.run(
                move |store: &mut SqliteStore| {
                    store.append(vec![text])?;
                    if n == 1 {
                        return Err(StoreError::new("the second job fails on purpose"));
                    }
                    Ok(())
                },
                move |done| {
                    let _ = answer.send((n, done.map_err(|error| error.to_string())));
                },
            )
            .expect("the writer thread runs");
        }
        drop(go);
        let answered: Vec<_> = (0..3)
            .map(|_| {
                answers
                    .recv_timeout(WAIT)
                    .expect("every job of the group is answered")
            })
            .collect();
        assert_eq!(
            answered,
            [
                (0, Ok(())),
                (
                    1,
                    Err("the store failed: the second job fails on purpose".to_owned())
                ),
                (2, Ok(())),
            ],
            "the job that failed gets its own error, and the others of its group are written"
        );
        let held: Vec<bool> = texts.iter().map(|(id, _)| seen(&reader, *id)).collect();
        assert_eq!(
            held,
            [true, false, true],
            "what the job that failed wrote is rolled back, and what the others wrote is kept"
        );
        drop(reader);
        stopped(running);
    }

    #[test]
    fn a_job_that_panics_is_rolled_back_and_its_answer_dropped() {
        let (_home, store) = opened("writer-panics");
        let reader = store.reader();
        let (log, running) = Log::start(store, queue(8)).expect("the writer thread starts");
        let go = hold(&log);
        let texts: Vec<(Uuid, String)> = (1..=4).map(ended).collect();
        let mut answers = Vec::new();
        for (n, (_, text)) in texts.iter().cloned().enumerate() {
            let (answer, answered) = channel();
            log.run(
                move |store: &mut SqliteStore| {
                    store.append(vec![text])?;
                    if n == 1 {
                        panic!("the second job panics on purpose");
                    }
                    Ok(())
                },
                move |done: Result<_, StoreError>| {
                    let _ = answer.send(done.is_ok());
                    if n == 2 {
                        panic!("the answer of the third job panics on purpose");
                    }
                },
            )
            .expect("the writer thread runs");
            answers.push(answered);
        }
        drop(go);
        let answered: Vec<_> = answers
            .iter()
            .map(|answers| answers.recv_timeout(WAIT))
            .collect();
        assert_eq!(
            answered,
            [
                Ok(true),
                Err(RecvTimeoutError::Disconnected),
                Ok(true),
                Ok(true)
            ],
            "the answer of the job that panicked is dropped without a call, and an answer that panics stops no other"
        );
        let held: Vec<bool> = texts.iter().map(|(id, _)| seen(&reader, *id)).collect();
        assert_eq!(
            held,
            [true, false, true, true],
            "what the job that panicked wrote is rolled back, and what the others wrote is kept"
        );
        let (answer, answered) = channel();
        log.run(
            |store: &mut SqliteStore| store.append(vec![ended(5).1]),
            move |done| {
                let _ = answer.send(done.is_ok());
            },
        )
        .expect("the writer thread runs on");
        assert_eq!(
            answered.recv_timeout(WAIT),
            Ok(true),
            "the thread runs the next job"
        );
        drop(reader);
        stopped(running);
    }

    /// A job alone finds what the jobs before it wrote committed, and no group open. The jobs behind it run after it, also
    /// where it panics in a transaction of its own.
    #[test]
    fn a_job_alone_runs_between_two_groups() {
        let (_home, store) = opened("writer-alone");
        let reader = Arc::new(store.reader());
        let (log, running) = Log::start(store, queue(8)).expect("the thread starts");
        let go = hold(&log);
        let (tell, told) = channel();
        let (first, last) = (ended(1), ended(2));
        let (before, after) = (first.0, last.0);
        let writes = |text: String| {
            let tell = tell.clone();
            log.try_run(
                move |store: &mut SqliteStore| store.append(vec![text]).map(|_| ()),
                move |wrote| tell.send(("a group", wrote.is_ok())).expect("it is told"),
            )
            .expect("there is room");
        };
        writes(first.1);
        for panics in [false, true] {
            let (tell, reader) = (tell.clone(), Arc::clone(&reader));
            log.try_alone(move |store| {
                let is_alone = store.begin_group(Durability::Synced).is_ok();
                let is_between = seen(&reader, before) && !seen(&reader, after);
                tell.send(("alone", is_alone && is_between))
                    .expect("it is told");
                assert!(!panics, "it ends within its transaction");
                store.rollback_group();
            })
            .expect("there is room");
        }
        writes(last.1);
        drop(go);
        let came: Vec<_> = (0..4)
            .map(|_| told.recv_timeout(WAIT).expect("each ends"))
            .collect();
        let expected = ["a group", "alone", "alone", "a group"].map(|which| (which, true));
        assert_eq!(came, expected);
        assert!(seen(&reader, after));
        stopped(running);
        log.try_alone(|_| {}).expect_err("the thread is gone");
    }

    #[test]
    fn a_full_queue_refuses_at_once() {
        let (_home, store) = opened("writer-full");
        let (log, running) = Log::start(store, queue(1)).expect("the writer thread starts");
        let go = hold(&log);
        let ((first, one), (second, two)) = (ended(1), ended(2));
        let (answer, answers) = channel();
        assert_eq!(
            log.try_run(
                move |store: &mut SqliteStore| store.append(vec![one]),
                move |done| {
                    let _ = answer.send(done.is_ok());
                },
            ),
            Ok(()),
            "the queue has room for one job"
        );
        let (refused, refusals) = channel::<bool>();
        assert_eq!(
            log.try_run(
                move |store: &mut SqliteStore| store.append(vec![two]),
                move |done| {
                    let _ = refused.send(done.is_ok());
                },
            ),
            Err(Refused::Full),
            "a job past the room of the queue is refused at once"
        );
        assert_eq!(
            refusals.try_recv(),
            Err(TryRecvError::Disconnected),
            "the job that was refused and its answer were dropped without a call"
        );
        drop(go);
        assert_eq!(
            answers.recv_timeout(WAIT),
            Ok(true),
            "the job that was queued is answered"
        );
        let store = running.stop().expect("the writer thread stops");
        assert!(
            Reader::get(&store, first)
                .expect("the store reads")
                .is_some()
        );
        assert!(
            Reader::get(&store, second)
                .expect("the store reads")
                .is_none()
        );
        assert_eq!(
            log.try_run(|_: &mut SqliteStore| Ok(()), |_| {}),
            Err(Refused::Stopped),
            "a job is refused once the thread stopped"
        );
        assert_eq!(
            log.run(|_: &mut SqliteStore| Ok(()), |_| {}),
            Err(Refused::Stopped),
            "a job is refused once the thread stopped, without a wait"
        );
        store.close().expect("the store closes");
    }

    #[test]
    fn every_answer_comes_after_its_commit() {
        let (_home, store) = opened("writer-answers");
        let reader = Arc::new(Mutex::new(store.reader()));
        let (log, running) = Log::start(store, queue(16)).expect("the writer thread starts");
        let go = hold(&log);
        let ids: Arc<Vec<Uuid>> = Arc::new((1..=10).map(|n| ended(n).0).collect());
        let (answer, answers) = channel();
        for n in 1..=10 {
            let (_, text) = ended(n);
            let (reader, answer, ids) = (Arc::clone(&reader), answer.clone(), Arc::clone(&ids));
            log.run(
                move |store: &mut SqliteStore| store.append(vec![text]),
                move |appended| {
                    let reader = reader.lock().expect("no test panics with the lock");
                    let held = ids.iter().filter(|id| seen(&reader, **id)).count();
                    let _ = answer.send((n, appended.is_ok(), held));
                },
            )
            .expect("the writer thread runs");
        }
        drop(go);
        for n in 1..=10 {
            let answered = answers
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| panic!("the job {n} is answered"));
            assert_eq!(
                answered,
                (n, true, 10),
                "each job is answered in its order, after the commit of its whole group"
            );
        }
        drop(reader);
        stopped(running);
    }

    /// The end that `Running::stop` sends goes behind the jobs queued before it: they run and are
    /// answered before the store comes back, and a job queued behind the end does not run. The
    /// test sends the end while the thread is held, so that both wait in the queue.
    #[test]
    fn stop_runs_the_queued_jobs_and_gives_the_store_back() {
        let (_home, store) = opened("writer-stop");
        let (log, running) = Log::start(store, queue(8)).expect("the writer thread starts");
        let go = hold(&log);
        let texts: Vec<(Uuid, String)> = (1..=4).map(ended).collect();
        let (answer, answers) = channel();
        for (n, (_, text)) in texts.iter().cloned().enumerate() {
            if n == 3 {
                log.queue
                    .send(Command::Stop)
                    .expect("the queue has room for the end");
            }
            let answer = answer.clone();
            log.run(
                move |store: &mut SqliteStore| store.append(vec![text]),
                move |done| {
                    let _ = answer.send((n, done.is_ok()));
                },
            )
            .expect("the writer thread runs");
        }
        drop(go);
        let store = running.stop().expect("the writer thread stops");
        let answered: Vec<_> = answers.try_iter().collect();
        assert_eq!(
            answered,
            [(0, true), (1, true), (2, true)],
            "the jobs queued before the end ran and were answered, and the one behind it was dropped without a call"
        );
        let held: Vec<bool> = texts
            .iter()
            .map(|(id, _)| Reader::get(&store, *id).expect("the store reads").is_some())
            .collect();
        assert_eq!(
            held,
            [true, true, true, false],
            "the store that comes back holds what the jobs before the end wrote"
        );
        assert_eq!(
            log.try_run(|_: &mut SqliteStore| Ok(()), |_| {}),
            Err(Refused::Stopped),
            "a job is refused once the thread stopped"
        );
        store.close().expect("the store closes");
    }

    /// A group takes every job that waits when it begins, up to [`GROUP_MOST`]: each job asks a
    /// reader on a connection of its own whether the job before it was committed, which holds
    /// only for the first job of a group.
    #[test]
    fn a_group_takes_every_job_that_waits_up_to_256() {
        let (_home, store) = opened("writer-groups");
        let reader = Arc::new(Mutex::new(store.reader()));
        let jobs = u16::try_from(GROUP_MOST + 44).expect("300 jobs");
        let (log, running) =
            Log::start(store, queue(usize::from(jobs))).expect("the writer thread starts");
        let go = hold(&log);
        let (answer, answers) = channel();
        for n in 1..=jobs {
            let (_, text) = ended(n);
            let before = (n > 1).then(|| ended(n - 1).0);
            let (reader, answer) = (Arc::clone(&reader), answer.clone());
            log.run(
                move |store: &mut SqliteStore| {
                    let reader = reader.lock().expect("no test panics with the lock");
                    let committed = before.is_some_and(|id| seen(&reader, id));
                    store.append(vec![text])?;
                    Ok(committed)
                },
                move |done| {
                    let _ = answer.send((n, done));
                },
            )
            .expect("the writer thread runs");
        }
        drop(go);
        let mut firsts = Vec::new();
        for _ in 1..=jobs {
            let (n, done) = answers.recv_timeout(WAIT).expect("every job is answered");
            if done.expect("the store appends") {
                firsts.push(usize::from(n));
            }
        }
        assert_eq!(
            firsts,
            [GROUP_MOST + 1],
            "the first group takes the 256 jobs that wait, and the second the 44 after them"
        );
        drop(reader);
        stopped(running);
    }

    /// The thread wakes the syncer once its queue is empty after a group that did not sync, and at
    /// least once every 64 groups of a stream that never empties it. Each answer of the stream
    /// queues the next job, so the queue holds a job after every group but the last: of 200
    /// groups, the 64th, the 128th and the 192nd wake the syncer, and the last once the queue is
    /// empty. A group that syncs its commit wakes nothing.
    #[test]
    fn the_syncer_is_woken_once_the_queue_is_empty_and_every_64_groups_of_a_stream() {
        const GROUPS: u16 = 200;
        /// Queues the job `n` of the stream, whose answer queues the next.
        fn stream(log: Log, n: u16, last: Sender<u64>) {
            let next = log.clone();
            log.try_run_as(
                Durability::Written,
                move |store: &mut SqliteStore| store.append(vec![ended(n).1]),
                move |done| {
                    assert!(done.is_ok(), "the job {n} of the stream appends");
                    match n < GROUPS {
                        true => stream(next, n + 1, last),
                        false => {
                            let _ = last.send(next.syncs().wakes());
                        }
                    }
                },
            )
            .expect("the queue has room for the next job of the stream");
        }
        let (_home, store) = opened("writer-wakes");
        let (log, running) = Log::start(store, queue(4)).expect("the writer thread starts");
        let syncs = log.syncs().clone();
        let (last, lasts) = channel();
        stream(log.clone(), 1, last);
        assert_eq!(
            lasts.recv_timeout(WAIT),
            Ok(3),
            "a stream of 200 groups woke the syncer at the 64th, the 128th and the 192nd"
        );
        syncs.synced(u64::from(GROUPS), WAIT);
        assert_eq!(
            syncs.wakes(),
            4,
            "the last group woke the syncer once the queue was empty"
        );
        assert_eq!(
            syncs.synced_through(),
            u64::from(GROUPS),
            "the syncer synced the store through the last group"
        );
        let (answer, answered) = channel();
        log.run(
            |store: &mut SqliteStore| store.append(vec![ended(GROUPS + 1).1]),
            move |done| {
                let _ = answer.send(done.is_ok());
            },
        )
        .expect("the writer thread runs");
        assert_eq!(answered.recv_timeout(WAIT), Ok(true));
        assert_eq!(
            (syncs.wakes(), syncs.synced_through()),
            (4, u64::from(GROUPS) + 1),
            "a group that syncs its commit wakes nothing, and the store is synced through it"
        );
        stopped(running);
    }

    /// A group whose transaction cannot begin, here because another connection holds the lock of
    /// the writer, runs none of its jobs and answers each with the error. The thread goes on with
    /// the next group once the lock is free.
    #[test]
    fn a_group_that_cannot_begin_answers_each_of_its_jobs_with_the_error() {
        let (_home, store) = opened("writer-not-begun");
        let other = rusqlite::Connection::open(store.file()).expect("a second connection opens");
        let (log, running) = Log::start(store, queue(8)).expect("the writer thread starts");
        other
            .execute_batch("BEGIN IMMEDIATE")
            .expect("the second connection takes the lock of the writer");
        let ran = Arc::new(AtomicUsize::new(0));
        let (answer, answers) = channel();
        for n in 1..=2 {
            let (ran, answer) = (Arc::clone(&ran), answer.clone());
            log.run(
                move |store: &mut SqliteStore| {
                    ran.fetch_add(1, Ordering::SeqCst);
                    store.append(vec![ended(n).1])
                },
                move |done| {
                    let _ = answer.send(done.is_ok());
                },
            )
            .expect("the writer thread runs");
        }
        for n in 1..=2 {
            assert_eq!(
                answers.recv_timeout(WAIT),
                Ok(false),
                "the job {n} is answered with the error of its group"
            );
        }
        assert_eq!(
            ran.load(Ordering::SeqCst),
            0,
            "no job of a group that did not begin runs"
        );
        other
            .execute_batch("ROLLBACK")
            .expect("the second connection lets the lock go");
        drop(other);
        log.run(
            |store: &mut SqliteStore| store.append(vec![ended(3).1]),
            move |done| {
                let _ = answer.send(done.is_ok());
            },
        )
        .expect("the writer thread runs");
        assert_eq!(
            answers.recv_timeout(WAIT),
            Ok(true),
            "the next group begins once the lock is free"
        );
        let store = running.stop().expect("the writer thread stops");
        let held: Vec<bool> = (1..=3)
            .map(|n| {
                Reader::get(&store, ended(n).0)
                    .expect("the store reads")
                    .is_some()
            })
            .collect();
        assert_eq!(
            held,
            [false, false, true],
            "only the job after the lock was written"
        );
        store.close().expect("the store closes");
    }
}
