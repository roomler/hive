//! The sync of the journal behind the writer: a job is answered once what it wrote is written, or
//! once it is synced, as it asks ([`Durability`]).
//!
//! A commit of the journal of write-ahead writes its frames to the file of the journal through the
//! system, and returns. A crash of the process loses nothing of it then: the system holds what a
//! process wrote, however the process ends, and the next opening reads the frames from the journal.
//! A loss of power loses what the system had not yet written to the disk, which a sync of the file
//! puts there. So a group whose jobs ask only that what they wrote be written commits under
//! `synchronous=NORMAL`, which syncs nothing at a commit, and is answered at once. A group with a
//! job that asks for a sync commits under `synchronous=FULL`, which syncs the journal before the
//! commit returns, and is answered after it, as every group was before. The setting changes between
//! transactions, never inside one, which SQLite refuses.
//!
//! # The syncer
//!
//! The syncer is a thread of the store with a handle of its own to the file of the journal,
//! `<file>-wal`, which it opens at its first sync. It syncs the file (`fdatasync` on Linux,
//! `F_FULLFSYNC` on macOS, as `fullfsync` asks of a commit there, and `FlushFileBuffers` on
//! Windows) when the writer wakes it: after a group committed without a sync, once the queue of the
//! writer is empty, and at least once every [`EVERY`] groups of a stream that never empties it. Its
//! sync waits for a sync of the database file by the checkpointer that runs, and that sync for its
//! own, so that the two never run at once (`checkpoint`, # A sync of the file): a disk that one of
//! them keeps busy makes the other as slow. A sync of the file covers every frame written to it
//! before the sync began, through any handle: the cache of the system is the file's, not the
//! handle's, which is also what SQLite rests on where a checkpoint of another connection syncs the
//! journal before it copies it. A frame that a checkpoint copied whole into the database file,
//! before the journal started again over it, is on the disk in that file: the checkpoint syncs the
//! database file before it lets the journal start again, and the first commit after the start syncs
//! the new head of the journal. So the store is synced through every commit that ended before the
//! sync began: [`Syncs::synced_through`]. A commit under `FULL` that changed a row moves it to
//! itself. One that changed none returns at once, and writes and syncs nothing
//! (`SqliteStore::commit_group`): it moves it to itself where the store is synced through the
//! commit before it, and otherwise the writer answers the jobs of its group, which asked for a
//! sync, once a pass of the syncer covered it, and wakes the syncer at once for it
//! (`crate::log::writer`). No other answer waits for a sync. But the system may have the write of a
//! commit wait for a sync that runs beside it, on Windows and on Linux, and the answer of that commit
//! with it (# A commit beside a sync).
//!
//! What a loss of power may take is the observations answered since the last sync: a tail of the
//! commits, never one in the middle, since SQLite reads the journal up to the first frame that
//! does not hold, and every frame holds a check of the frames before it.
//!
//! # The bodies of a job
//!
//! A put of a job that asks only that what it wrote be written owes the sync of its file
//! ([`super::owed`]). A pass syncs what is owed as it begins, each file and then the names of the
//! folders, and the journal after them. Each body is owed before the commit whose rows name it ends,
//! so the store is synced through no commit whose bodies are not on the disk. A commit under `FULL`
//! syncs what is owed before it commits. Where the sync of a body fails, no journal is synced in that
//! pass, and it is a sync that failed (# A sync that fails). So is one of the opening, from the start.
//! A body whose file the opening could not open is owed as well, and the syncer runs a pass for it at once.
//!
//! # A commit beside a sync
//!
//! On Windows a flush of a file holds the writes of every handle to that file for the last part of
//! the flush, while it writes the pages of the file. On the machine of the bench of the store, a
//! write of four frames beside a flush of 57 to 73 ms of 128 MiB was held 21 to 31 ms, whether the
//! writes grew the file or went over written pages, and alike with `FlushFileBuffers` and with
//! `NtFlushBuffersFileEx` asked to sync the data alone or not to flush the drive; beside a
//! `FlushFileBuffers` of 111 to 191 ms of a file that the writes grew, 30 to 96 ms. Beside a flush
//! of another file no write took longer than 1.9 ms. So a commit that meets a flush of the journal,
//! the syncer's or the one that a checkpoint runs before it copies, waits for about the rest of it,
//! and a flush that the disk makes slow makes the commits beside it as slow. In the bench of the
//! store on Windows, the hooks answered after more than 100 ms waited for the writer's own copy of
//! the journal, which it ran then, or for a commit that met a sync of the syncer or a pass of the checkpointer, up to
//! 922 ms beside a sync of 927 ms, and in an hour of a stalling disk for commits that met neither
//! as well. No flush of Windows spares the commit. A journal opened to write through to the disk is
//! not held by a flush beside it, but each of its writes of four frames took 0.10 ms at the median
//! in the probe, against 0.005 ms, and the store does not open it so.
//!
//! On Linux a sync may hold a commit as well. In the same bench there no commit beside a sync took longer
//! than 32 ms. But on ext4, on a machine of Linux 6.8 whose disk other work shares, the disk was slow for
//! 0.7 s in one of 60 rounds of 1,000 hooks. Six commits took 25 to 101 ms then, five of them wholly
//! beside a sync of the journal of 36 to 172 ms, the longest beside the longest. In a probe there of 42
//! syncs of 19 to 165 ms, each beside one writer of single pages, 16 held a write for longer than 10 ms.
//! The longest write took 134 ms at the end of the file that was synced, 89 ms over pages that the file
//! had, 98 ms in another file of the same disk, and 1.3 ms with no sync beside it. So a journal that is
//! written over and not grown is not spared there, and neither is a commit that meets the sync of another
//! file. On macOS it was not measured.
//!
//! # A sync that fails
//!
//! A sync that fails, of the syncer or of a commit under `FULL`, does not move
//! [`Syncs::synced_through`], then or later: after a failed sync the system may have dropped what it
//! did not write, and a later sync that passes says nothing of it. The writer then commits every
//! group under `FULL`, so that no answer after the failure rests on a commit that no sync covered:
//! a group that changed a row is answered after the sync of its commit, and one that changed none,
//! whose commit synced nothing, is answered where the commit before it is covered, by a sync that
//! passed before the failure or by its own sync under `FULL` after it, and otherwise with an error
//! (`Syncs::once_covered`). The store keeps the first failure for whoever says it
//! ([`Syncs::failure`]), and tells it once to what asked to be told ([`Syncs::once_failed`]), so
//! that the daemon says it once. What waits for a sync ([`Syncs::once_synced`]) is dropped without
//! a call. The next opening of the store starts afresh.
//!
//! # What waits for a sync
//!
//! A job that asks for a sync is answered once the store is synced through its commit, at the
//! commit where it synced the journal or the commit before it is synced, and otherwise after a pass
//! of the syncer (`crate::log::writer`). Anything else that must not go before what a group wrote
//! is on the disk asks [`Syncs::once_synced`], such as the removal of a file of the spool whose
//! hooks a group took: a loss of power then never takes a hook out of the spool and out of the log
//! at once. The removal of the file of a body goes once its mark is
//! committed, so a group that removes a body is one that syncs (`SqliteStore::remove_body`).

use core::fmt;
use std::fs::File;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use super::owed::Owed;

/// The most groups that the writer commits without a sync before it wakes the syncer, where a
/// stream never empties its queue.
pub const EVERY: u64 = 64;

/// What a job asks before it is answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Durability {
    /// That what it wrote is written to the journal: a crash of the process loses nothing of it,
    /// and a loss of power may take it with the commits after the last sync. The answer of a hook
    /// that only observes.
    Written,
    /// That what it wrote is synced to the disk: the group commits under `synchronous=FULL`, and
    /// its jobs are answered after the sync of the commit. The answer of a decision, and of every
    /// job that a caller does not say otherwise of.
    Synced,
}

/// What runs once the store is synced through a commit, on the thread that synced.
type Then = Box<dyn FnOnce() + Send>;

/// What is told of the first sync that failed, with why.
type Told = Box<dyn FnOnce(&str) + Send>;

/// How far the journal of a store is synced, shared by its writer, its syncer and whoever asks.
/// A clone reads the same store.
#[derive(Clone)]
pub struct Syncs {
    shared: Arc<Shared>,
}

impl fmt::Debug for Syncs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.shared.lock();
        f.debug_struct("Syncs")
            .field("committed", &state.committed)
            .field("synced_through", &state.through)
            .field("failed", &state.failed.is_some())
            .finish_non_exhaustive()
    }
}

/// What the syncer, the writer and whoever asks share: the state, and its changes.
#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    /// The state. Nothing panics while it holds the lock, so a lock that a panic left is taken as
    /// it is.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The state of the syncs of a store.
#[derive(Default)]
struct State {
    /// The last commit that ended, counted from 1 after the opening.
    committed: u64,
    /// The last commit that ended before a sync that passed began: what the store is synced
    /// through. The opening syncs what it writes, so it starts at 0.
    through: u64,
    /// The last commit that a sync which passed covered: what the store is synced through, and
    /// after a sync that failed also a commit under `FULL` that synced the journal itself, and a
    /// commit under `FULL` right after a covered one. A job handed as synced is answered once its
    /// commit is covered (`Syncs::once_covered`).
    covered: u64,
    /// The first sync that failed, where one did.
    failed: Option<String>,
    /// What runs once the store is synced through a commit, with that commit.
    waiting: Vec<(u64, Then)>,
    /// What is told of the first sync that fails.
    told: Vec<Told>,
    /// The writer woke the syncer, and no pass began after it.
    wanted: bool,
    /// The store closes: the syncer ends once it is synced through the last commit, or a sync
    /// failed.
    stop: bool,
    /// Whether a pass runs.
    syncing: bool,
    /// The wakes of the syncer, which a test counts.
    #[cfg(test)]
    wakes: u64,
    /// The passes of the syncer that ended, which a test counts.
    #[cfg(test)]
    passes: u64,
    /// What a test runs on the thread of the syncer once it is asked for a pass, before the pass
    /// takes the last commit: a hold there is a syncer that begins late.
    #[cfg(test)]
    begins: Option<Arc<dyn Fn() + Send + Sync>>,
    /// What a test runs at each pass of the syncer, before its sync, on the thread of the syncer:
    /// it may hold the pass, and an error fails the sync.
    #[cfg(test)]
    seam: Option<Arc<dyn Fn() -> io::Result<()> + Send + Sync>>,
    /// What a test runs at each sync of the syncer as it comes to the lock of the syncs, with
    /// whether a sync of the database file holds the lock then (`checkpoint`, # A sync of the
    /// file).
    #[cfg(test)]
    at_lock: Option<Arc<dyn Fn(bool) + Send + Sync>>,
    /// What a test runs at each sync of the syncer once it holds the lock of the syncs, before the
    /// sync: it may hold the sync.
    #[cfg(test)]
    in_lock: Option<Arc<dyn Fn() + Send + Sync>>,
    /// The device and the inode of the file that the last sync of the syncer synced through its
    /// handle, which a test compares with the file of the name of the journal.
    #[cfg(all(test, unix))]
    handle: Option<(u64, u64)>,
}

impl State {
    /// Moves what the store is synced through to `commit`, where no sync failed, and takes what
    /// waited for it.
    fn synced(&mut self, commit: u64) -> Vec<Then> {
        if self.failed.is_some() || commit <= self.through {
            return Vec::new();
        }
        self.through = commit;
        self.covered = self.covered.max(commit);
        let (due, still): (Vec<_>, Vec<_>) = core::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|(at, _)| *at <= commit);
        self.waiting = still;
        due.into_iter().map(|(_, then)| then).collect()
    }

    /// Keeps the first failure, and takes what waits, to be dropped, and at the first failure what
    /// asked to be told of it.
    fn failed(&mut self, why: String) -> Fallen {
        let told = match self.failed {
            None => core::mem::take(&mut self.told),
            Some(_) => Vec::new(),
        };
        let why = self.failed.get_or_insert(why).clone();
        Fallen {
            dropped: core::mem::take(&mut self.waiting),
            told,
            why,
        }
    }
}

/// What a sync that failed lets go of, outside the lock of the state.
struct Fallen {
    /// What waited for a sync, which is dropped without a call.
    dropped: Vec<(u64, Then)>,
    /// What asked to be told of the first failure.
    told: Vec<Told>,
    /// Why the first sync failed.
    why: String,
}

impl Fallen {
    /// Drops what waited, and tells what asked why the sync failed, each once. One that panics
    /// stops no other.
    fn tell(self) {
        let Self { dropped, told, why } = self;
        let_go(dropped);
        for told in told {
            let _ = catch_unwind(AssertUnwindSafe(|| told(&why)));
        }
    }
}

/// Drops what waited for a sync without a call, outside the lock of the state. One whose drop
/// panics, as an answer given at the drop may, stops no other and no thread of the store.
fn let_go(dropped: Vec<(u64, Then)>) {
    for (_, then) in dropped {
        let _ = catch_unwind(AssertUnwindSafe(move || drop(then)));
    }
}

/// Runs what waited for a sync, outside the lock of the state. One that panics stops no other.
fn run(due: Vec<Then>) {
    for then in due {
        let _ = catch_unwind(AssertUnwindSafe(then));
    }
}

impl Syncs {
    /// The last commit that ended before a sync that passed began, counted from 1 after the
    /// opening: a loss of power keeps every commit up to it. 0 is what the opening wrote, which it
    /// synced. Where the opening could not open the file of a body whose sync was owed, it is commit 1
    /// itself, and a pass of the syncer covers it.
    pub fn synced_through(&self) -> u64 {
        self.shared.lock().through
    }

    /// The last commit that ended, counted from 1 after the opening.
    pub fn committed(&self) -> u64 {
        self.shared.lock().committed
    }

    /// The first sync that failed, where one did. From it on, every group commits under
    /// `synchronous=FULL`, and [`Syncs::synced_through`] does not move.
    pub fn failure(&self) -> Option<String> {
        self.shared.lock().failed.clone()
    }

    /// Calls `then` once the store is synced through every commit that ended before this call: at
    /// once, on this thread, where it is already; otherwise on the thread that syncs, the syncer's
    /// or the writer's at a commit under `FULL`. The close of the store syncs, in the last passes
    /// of the syncer, what it is not synced through yet, and calls what waits. Where a sync failed,
    /// `then` is dropped without a call. `then` must not block: it runs on a thread of the store,
    /// which waits for it.
    pub fn once_synced(&self, then: impl FnOnce() + Send + 'static) {
        let mut state = self.shared.lock();
        if state.failed.is_some() {
            return;
        }
        let at = state.committed;
        if at <= state.through {
            drop(state);
            run(vec![Box::new(then)]);
            return;
        }
        if state.stop {
            return;
        }
        state.waiting.push((at, Box::new(then)));
    }

    /// Calls `then` once the commit `commit` is covered by a sync that passed: at once, on this
    /// thread, where it is, and otherwise on the thread of the syncer, once its pass covered it.
    /// Where a sync failed, a commit that is not covered yet is covered only by a commit under
    /// `FULL` that synced the journal, as its own or one right before it, so `then` is dropped
    /// without a call, as it is where the store closes. Whether the commit is read covered and
    /// whether a sync failed is decided under one lock, so a failure that comes at any time is
    /// never missed. Gives whether `then` waits for the syncer. `then` must not block.
    pub(crate) fn once_covered(&self, commit: u64, then: impl FnOnce() + Send + 'static) -> bool {
        let mut state = self.shared.lock();
        if commit <= state.covered {
            drop(state);
            run(vec![Box::new(then)]);
            return false;
        }
        if state.failed.is_some() || state.stop {
            drop(state);
            drop(then);
            return false;
        }
        state.waiting.push((commit, Box::new(then)));
        true
    }

    /// Calls `then` once with why, where a sync of the store fails: at once, on this thread, where
    /// one failed already, and otherwise on the thread whose sync failed, the syncer's or the
    /// writer's. From then on the store is synced through no later commit, and every group
    /// commits under `FULL`, so that the one who asked says it once. `then` must not block.
    pub fn once_failed(&self, then: impl FnOnce(&str) + Send + 'static) {
        let mut state = self.shared.lock();
        match state.failed.clone() {
            Some(why) => {
                drop(state);
                let _ = catch_unwind(AssertUnwindSafe(|| then(&why)));
            }
            None => state.told.push(Box::new(then)),
        }
    }
}

/// The syncer of a store: its state, and its thread once it started. Its drop ends the thread
/// once it is synced through the last commit, or a sync failed, and closes its handle of the
/// journal, before the connection of the writer closes.
pub(super) struct Syncer {
    /// The file of the journal.
    journal: PathBuf,
    /// Whether a pass syncs the file, as every store but a test's does.
    synced: bool,
    shared: Arc<Shared>,
    /// The lock of the flushes of the store's threads, which the syncer holds through its sync
    /// (`checkpoint`).
    flushes: Arc<Mutex<()>>,
    /// The bodies whose sync is owed, which a pass syncs before the journal.
    owed: Arc<Owed>,
    /// The thread of the syncer, once it started.
    thread: Option<JoinHandle<()>>,
    /// Whether the thread was started, or its start tried and failed.
    started: bool,
    /// The last commit at the last wake.
    woke: u64,
}

impl fmt::Debug for Syncer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Syncer")
            .field("journal", &self.journal)
            .field("synced", &self.synced)
            .field("running", &self.thread.is_some())
            .finish_non_exhaustive()
    }
}

impl Syncer {
    /// The syncer of the journal of a database file, whose thread starts at its first wake. One of
    /// a store that is not `synced`, which only a test opens, syncs nothing, and moves
    /// [`Syncs::synced_through`] all the same.
    pub(super) fn new(file: &Path, synced: bool, flushes: Arc<Mutex<()>>, owed: Arc<Owed>) -> Self {
        let mut journal = file.as_os_str().to_owned();
        journal.push("-wal");
        Self {
            journal: PathBuf::from(journal),
            synced,
            shared: Arc::default(),
            flushes,
            owed,
            thread: None,
            started: false,
            woke: 0,
        }
    }

    /// The syncs of the store, for whoever asks.
    pub(super) fn syncs(&self) -> Syncs {
        Syncs {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Whether a sync failed, after which every group commits under `FULL`.
    pub(super) fn failed(&self) -> bool {
        self.shared.lock().failed.is_some()
    }

    /// Notes a commit that ended, under `FULL` where `full`, and whether it `changed` a row. A
    /// commit under `FULL` that changed a row synced the journal, so the store is synced through
    /// it. One under `FULL` that changed none wrote no frame, or wrote what `total_changes` does
    /// not count, as a change of the schema does, and synced it: either way the store is synced
    /// through it where it is synced through the commit before it. A commit under `NORMAL` is
    /// covered by a pass of the syncer alone, since one that changed no row may still have written
    /// a frame. After a sync that failed, such a commit moves what the store is synced through no
    /// more, and is covered all the same (`Syncs::once_covered`).
    pub(super) fn committed(&self, full: bool, changed: bool) -> u64 {
        let mut state = self.shared.lock();
        state.committed += 1;
        let commit = state.committed;
        let due = if full && (changed || state.covered + 1 == commit) {
            state.covered = commit;
            state.synced(commit)
        } else {
            Vec::new()
        };
        drop(state);
        self.shared.changed.notify_all();
        run(due);
        commit
    }

    /// Notes an opening that left a body whose sync is owed: it counts as a commit that no sync covered, so
    /// what waits for a sync waits for that body as well, and the syncer runs a pass at once.
    pub(super) fn opens_behind(&mut self) {
        self.committed(false, false);
        self.behind(true);
    }

    /// Notes a sync that failed, of a commit under `FULL`, of the syncer or of the opening.
    pub(super) fn fail(&self, why: String) {
        let fallen = self.shared.lock().failed(why);
        self.shared.changed.notify_all();
        fallen.tell();
    }

    /// What the writer does after a group, once its callers are answered: it wakes the syncer
    /// where a commit is not synced and no wake asked for it yet, once the queue of the writer is
    /// `idle`, and otherwise once [`EVERY`] commits came since the last wake.
    pub(super) fn behind(&mut self, idle: bool) {
        let committed = {
            let state = self.shared.lock();
            if state.failed.is_some() || state.committed <= state.through {
                return;
            }
            state.committed
        };
        if committed <= self.woke || (!idle && committed - self.woke < EVERY) {
            return;
        }
        self.woke = committed;
        self.wake();
    }

    /// Turns off the sync of the syncer, for a test whose writer syncs nothing either.
    #[cfg(test)]
    pub(super) fn sync_off(&mut self) {
        self.synced = false;
    }

    /// Wakes the syncer, and starts it the first time. It never waits: the lock of the state is
    /// held by the syncer only to read and set the state, never through a sync.
    fn wake(&mut self) {
        if !self.started {
            self.started = true;
            let (journal, synced, shared) =
                (self.journal.clone(), self.synced, Arc::clone(&self.shared));
            let (flushes, owed) = (Arc::clone(&self.flushes), Arc::clone(&self.owed));
            self.thread = std::thread::Builder::new()
                .name("hive-store-syncer".to_owned())
                .spawn(move || {
                    if catch_unwind(AssertUnwindSafe(|| {
                        work(&journal, synced, &shared, &flushes, &owed)
                    }))
                    .is_err()
                    {
                        ended(&shared);
                    }
                })
                .ok();
        }
        let mut state = self.shared.lock();
        #[cfg(test)]
        {
            state.wakes += 1;
        }
        if self.thread.is_none() {
            // No thread to sync: the writer commits under `FULL` from now on.
            let fallen = state.failed("the syncer of the journal did not start".to_owned());
            drop(state);
            self.shared.changed.notify_all();
            fallen.tell();
            return;
        }
        state.wanted = true;
        drop(state);
        self.shared.changed.notify_all();
    }
}

impl Drop for Syncer {
    /// Ends the thread after its last passes, which call what waits for the sync of the commits
    /// before the close, and drops what still waits once it ended: what waited for a sync that
    /// failed, or for a syncer that panicked.
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.changed.notify_all();
        if let Some(thread) = self.thread.take() {
            // A syncer that panicked has ended all the same, and its handle is closed.
            let _ = thread.join();
        }
        let dropped = core::mem::take(&mut self.shared.lock().waiting);
        let_go(dropped);
    }
}

/// The loop of the syncer: a pass after each wake, and where the store closes, passes until it is
/// synced through the last commit, or a sync failed: a pass that ran as the close came covers only
/// the commits that ended before it began. Its handle of the journal opens at its first sync and
/// closes as the thread ends.
fn work(journal: &Path, synced: bool, shared: &Shared, flushes: &Mutex<()>, owed: &Owed) {
    let mut handle: Option<File> = None;
    loop {
        let commit = {
            let mut state = shared.lock();
            while !state.wanted && !state.stop {
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            #[cfg(test)]
            if let Some(begins) = state.begins.clone() {
                drop(state);
                begins();
                state = shared.lock();
            }
            let last = state.stop;
            if last && (state.committed <= state.through || state.failed.is_some()) {
                break;
            }
            state.wanted = false;
            state.syncing = true;
            state.committed
        };
        let done = bodies(synced, flushes, owed)
            .map_err(|error| error.to_string())
            .and_then(|()| {
                pass(journal, synced, shared, flushes, &mut handle).map_err(|error| {
                    format!(
                        "the sync of the journal {} failed: {error}",
                        journal.display()
                    )
                })
            });
        let mut state = shared.lock();
        state.syncing = false;
        #[cfg(test)]
        {
            state.passes += 1;
        }
        let (due, fallen) = match done {
            Ok(()) => (state.synced(commit), None),
            Err(why) => {
                handle = None;
                (Vec::new(), Some(state.failed(why)))
            }
        };
        drop(state);
        shared.changed.notify_all();
        run(due);
        if let Some(fallen) = fallen {
            fallen.tell();
        }
    }
}

/// What a syncer whose thread panicked leaves: a sync that failed, so that what waits for a sync is
/// answered with an error at once, and not at the close, and the writer commits every group under
/// `FULL`. Its handle closed as the thread unwound.
fn ended(shared: &Shared) {
    let fallen = {
        let mut state = shared.lock();
        state.syncing = false;
        state.failed("the syncer of the journal panicked".to_owned())
    };
    shared.changed.notify_all();
    fallen.tell();
}

/// The syncs of the bodies that are owed as the pass begins, each under the lock of the syncs, which the
/// sync of the database file takes as well. A store that is not `synced` owes none.
fn bodies(synced: bool, flushes: &Mutex<()>, owed: &Owed) -> io::Result<()> {
    if !synced {
        return Ok(());
    }
    owed.sync(&|sync| {
        let _held = flushes.lock().unwrap_or_else(PoisonError::into_inner);
        sync()
    })
}

/// One sync of the journal through the syncer's own handle, which it opens where it has none. A
/// store that is not `synced` syncs nothing.
fn pass(
    journal: &Path,
    synced: bool,
    shared: &Shared,
    flushes: &Mutex<()>,
    handle: &mut Option<File>,
) -> io::Result<()> {
    #[cfg(test)]
    {
        let seam = shared.lock().seam.clone();
        if let Some(seam) = seam {
            seam()?;
        }
    }
    #[cfg(not(test))]
    let _ = shared;
    if !synced {
        return Ok(());
    }
    let file = match handle {
        Some(file) => file,
        None => handle.insert(own(journal)?),
    };
    #[cfg(test)]
    {
        let at_lock = shared.lock().at_lock.clone();
        if let Some(at_lock) = at_lock {
            at_lock(matches!(
                flushes.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ));
        }
    }
    let held = flushes.lock().unwrap_or_else(PoisonError::into_inner);
    #[cfg(test)]
    {
        let in_lock = shared.lock().in_lock.clone();
        if let Some(in_lock) = in_lock {
            in_lock();
        }
    }
    #[cfg(test)]
    let span = super::bench::span();
    let synced = file.sync_data();
    #[cfg(test)]
    super::bench::noted(super::bench::Noted::Sync, span, 0);
    drop(held);
    synced?;
    #[cfg(all(test, unix))]
    {
        use std::os::unix::fs::MetadataExt as _;
        let synced = file.metadata()?;
        shared.lock().handle = Some((synced.dev(), synced.ino()));
    }
    Ok(())
}

/// The syncer's handle of the journal: opened to write, which `FlushFileBuffers` asks on Windows,
/// never made where the file is missing and never cut. The standard library opens it on Windows
/// with the sharing of reading, writing and removal, so it keeps no connection of SQLite from the
/// file.
fn own(journal: &Path) -> io::Result<File> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(journal)
}

/// What the tests of the store set and wait for.
#[cfg(test)]
impl Syncer {
    /// The passes of the syncer that ended, and whether one runs.
    pub(super) fn state(&self) -> (u64, bool) {
        let state = self.shared.lock();
        (state.passes, state.syncing)
    }

    /// Runs `seam` at each pass of the syncer, before its sync, on the thread of the syncer: it may
    /// hold the pass, and an error fails the sync, which then does not run.
    pub(super) fn seam(&self, seam: impl Fn() -> io::Result<()> + Send + Sync + 'static) {
        self.shared.lock().seam = Some(Arc::new(seam));
    }

    /// Runs `begins` on the thread of the syncer once it is asked for a pass, before the pass takes
    /// the last commit: it may hold the pass, which then covers what the writer commits meanwhile.
    pub(super) fn begins(&self, begins: impl Fn() + Send + Sync + 'static) {
        self.shared.lock().begins = Some(Arc::new(begins));
    }

    /// Runs `at_lock` at each sync of the syncer as it comes to the lock of the syncs, on the
    /// thread of the syncer, with whether a sync of the database file holds the lock then.
    pub(super) fn at_lock(&self, at_lock: impl Fn(bool) + Send + Sync + 'static) {
        self.shared.lock().at_lock = Some(Arc::new(at_lock));
    }

    /// Runs `in_lock` at each sync of the syncer once it holds the lock of the syncs, before the
    /// sync, on the thread of the syncer: it may hold the sync.
    pub(super) fn in_lock(&self, in_lock: impl Fn() + Send + Sync + 'static) {
        self.shared.lock().in_lock = Some(Arc::new(in_lock));
    }
}

/// What the tests of the store read and wait for.
#[cfg(test)]
impl Syncs {
    /// The wakes of the syncer.
    pub(crate) fn wakes(&self) -> u64 {
        self.shared.lock().wakes
    }

    /// The passes of the syncer that ended.
    pub(crate) fn passes(&self) -> u64 {
        self.shared.lock().passes
    }

    /// The device and the inode of the file that the last sync of the syncer synced.
    #[cfg(unix)]
    pub(crate) fn handle(&self) -> Option<(u64, u64)> {
        self.shared.lock().handle
    }

    /// Waits until the store is synced through `commit`, within `wait`, a bound far past what it
    /// takes, and fails the test past it.
    pub(crate) fn synced(&self, commit: u64, wait: core::time::Duration) {
        let state = self.shared.lock();
        let (state, waited) = self
            .shared
            .changed
            .wait_timeout_while(state, wait, |state| state.through < commit)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(
            !waited.timed_out(),
            "the store is synced through {commit} within {wait:?}, and it is through {}",
            state.through
        );
    }

    /// Waits until the writer woke the syncer `wakes` times or the store is synced through its last
    /// commit, within `wait`, a bound far past what it takes, and fails the test past it. A pass
    /// that an earlier group asked for and that began late covers the last commit too, and the
    /// writer has nothing to wake the syncer for then ([`Syncer::behind`]).
    pub(crate) fn woken_or_synced(&self, wakes: u64, wait: core::time::Duration) {
        let state = self.shared.lock();
        let (state, waited) = self
            .shared
            .changed
            .wait_timeout_while(state, wait, |state| {
                state.wakes < wakes && state.through < state.committed
            })
            .unwrap_or_else(PoisonError::into_inner);
        assert!(
            !waited.timed_out(),
            "the writer wakes the syncer {wakes} times within {wait:?}, and it woke it {}, with the \
             commit {} synced of {}",
            state.wakes,
            state.through,
            state.committed
        );
    }

    /// Waits until the store closes and has the syncer end, within `wait`, a bound far past what
    /// it takes, and fails the test past it.
    pub(crate) fn stopping(&self, wait: core::time::Duration) {
        let state = self.shared.lock();
        let (state, waited) = self
            .shared
            .changed
            .wait_timeout_while(state, wait, |state| !state.stop)
            .unwrap_or_else(PoisonError::into_inner);
        drop(state);
        assert!(!waited.timed_out(), "the store closes within {wait:?}");
    }

    /// Waits until the commit `commit` ended, within `wait`, a bound far past what it takes, and
    /// fails the test past it.
    pub(crate) fn reached(&self, commit: u64, wait: core::time::Duration) {
        let state = self.shared.lock();
        let (state, waited) = self
            .shared
            .changed
            .wait_timeout_while(state, wait, |state| state.committed < commit)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(
            !waited.timed_out(),
            "the commit {commit} ends within {wait:?}, and the last that ended is {}",
            state.committed
        );
    }

    /// Waits until the syncer ended `passes` passes, within `wait`, a bound far past what they
    /// take, and fails the test past it.
    pub(crate) fn passed(&self, passes: u64, wait: core::time::Duration) {
        let state = self.shared.lock();
        let (state, waited) = self
            .shared
            .changed
            .wait_timeout_while(state, wait, |state| state.passes < passes)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(
            !waited.timed_out(),
            "the syncer ends {passes} passes within {wait:?}, and it ended {}",
            state.passes
        );
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use core::time::Duration;
    use std::sync::mpsc::{RecvTimeoutError, channel};

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::contract::Writer as _;
    use crate::log::writer::Log;
    use crate::sqlite::local::Roots;
    use crate::sqlite::{SqliteStore, moving};

    /// How long a test waits for what a thread of the store sends or does, by the timeout of a
    /// channel or a condition: far past what it takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// A new store, opened as the daemon opens it, in a new home of the kit. The home goes once the
    /// store is closed.
    fn opened(word: &str) -> (Home, SqliteStore) {
        let home = Home::new(word).expect("a home of the kit");
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9))
            .expect("a seeded source never fails");
        let opened = SqliteStore::open(
            home.folder(),
            made,
            &Roots::default(),
            moving::Pause::none(),
        )
        .unwrap_or_else(|error| panic!("a new store opens: {error}"));
        (home, opened.store)
    }

    /// The text of the end of the run `n`, an event of its own.
    fn ended(n: u32) -> String {
        let id = format!("019af81b-6c00-7707-8707-0707{n:08x}");
        format!(
            r#"{{"id":"{id}","at":"2026-12-07T10:00:00.000Z","node":"019af81b-6c00-7707-8707-070707070700","source":"hook","run":"{id}","kind":"run.ended","version":1,"data":{{"outcome":"closed"}}}}"#
        )
    }

    /// Holds each pass of the syncer of a store before its sync until the sender that this gives is
    /// dropped, within [`WAIT`].
    fn held(store: &SqliteStore) -> std::sync::mpsc::Sender<()> {
        let (go, gone) = channel::<()>();
        let gone = Mutex::new(gone);
        store.syncer.seam(move || {
            let _ = gone
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(WAIT);
            Ok(())
        });
        go
    }

    /// Appends the end of the run `n` in a job handed as written, and waits for its answer.
    fn written(log: &Log, n: u32) {
        let (answer, answered) = channel();
        log.run_as(
            Durability::Written,
            move |store: &mut SqliteStore| store.append(vec![ended(n)]),
            move |done| {
                let _ = answer.send(done.is_ok());
            },
        )
        .expect("the writer thread runs");
        assert_eq!(answered.recv_timeout(WAIT), Ok(true), "the job {n} appends");
    }

    /// What waits for a sync runs once the store is synced through every commit that ended before
    /// it asked, on the thread of the syncer, and at once on the thread that asks where the store
    /// is synced through them already. What still waits as the store closes, where the last pass
    /// of the syncer fails, is dropped without a call.
    #[test]
    fn what_waits_for_a_sync_runs_once_the_store_is_synced_through_the_commits_before_it() {
        let (_home, store) = opened("syncer-waits");
        let go = held(&store);
        let (log, running) =
            Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
        written(&log, 1);
        let (ran, runs) = channel();
        let on = ran.clone();
        log.syncs().once_synced(move || {
            let _ = on.send(std::thread::current().name().map(str::to_owned));
        });
        assert_eq!(
            runs.recv_timeout(Duration::ZERO),
            Err(RecvTimeoutError::Timeout),
            "nothing runs before the sync"
        );
        drop(go);
        assert_eq!(
            runs.recv_timeout(WAIT),
            Ok(Some("hive-store-syncer".to_owned())),
            "what waited runs on the thread of the syncer once it synced"
        );
        assert_eq!(log.syncs().synced_through(), 1);
        let on = ran.clone();
        log.syncs().once_synced(move || {
            let _ = on.send(std::thread::current().name().map(str::to_owned));
        });
        assert_eq!(
            runs.try_recv(),
            Ok(std::thread::current().name().map(str::to_owned)),
            "where the store is synced already, it runs at once on the thread that asks"
        );
        let store = running.stop().expect("the writer thread stops");
        let (gate, shut) = channel::<()>();
        let shut = Mutex::new(shut);
        store.syncer.seam(move || {
            let _ = shut
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(WAIT);
            Err(io::Error::other("the test fails the last pass"))
        });
        let syncs = store.syncs();
        let (log, running) =
            Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
        written(&log, 2);
        let (left, lefts) = channel::<()>();
        syncs.once_synced(move || {
            let _ = left.send(());
        });
        drop(gate);
        running
            .stop()
            .expect("the writer thread stops")
            .close()
            .expect("the store closes");
        assert_eq!(
            lefts.recv_timeout(WAIT),
            Err(RecvTimeoutError::Disconnected),
            "what waits for a sync that never passes is dropped without a call"
        );
    }

    /// A pass of the syncer counts only the commits that ended before its sync began: one that
    /// ended while the sync ran waits for the next pass. Each pass says that it began and waits for
    /// a permit of the test before it syncs, so that the first is held while two commits end.
    #[test]
    fn a_pass_counts_only_the_commits_that_ended_before_its_sync_began() {
        let (_home, store) = opened("syncer-began");
        let (entered, enters) = channel::<()>();
        let (permit, permits) = channel::<()>();
        let (entered, permits) = (Mutex::new(entered), Mutex::new(permits));
        store.syncer.seam(move || {
            let _ = entered
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(());
            let _ = permits
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(WAIT);
            Ok(())
        });
        let (log, running) =
            Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
        let syncs = log.syncs().clone();
        written(&log, 1);
        enters.recv_timeout(WAIT).expect("the first pass begins");
        written(&log, 2);
        written(&log, 3);
        assert_eq!((syncs.committed(), syncs.synced_through()), (3, 0));
        permit.send(()).expect("the syncer waits for a permit");
        syncs.passed(1, WAIT);
        assert_eq!(
            syncs.synced_through(),
            1,
            "the first pass began after the first commit, and the later two ended while it ran"
        );
        enters.recv_timeout(WAIT).expect("the second pass begins");
        permit.send(()).expect("the syncer waits for a permit");
        syncs.synced(3, WAIT);
        drop(permit);
        running
            .stop()
            .expect("the writer thread stops")
            .close()
            .expect("the store closes");
    }

    /// The counts of the cache of the system for a file, as `cachestat` of Linux gives them.
    #[cfg(target_os = "linux")]
    #[repr(C)]
    #[derive(Default, Debug)]
    struct Cached {
        cache: u64,
        dirty: u64,
        writeback: u64,
        evicted: u64,
        recently_evicted: u64,
    }

    /// The pages of a file in the cache of the system that are not on the disk, and those on
    /// their way there, by `cachestat` (Linux 6.5): `None` where the kernel has no such call.
    #[cfg(target_os = "linux")]
    #[allow(
        unsafe_code,
        reason = "cachestat is a call of the kernel that the standard library does not give, and the C library names no function for it"
    )]
    fn unwritten(file: &File) -> Option<(u64, u64)> {
        use std::os::fd::AsRawFd as _;
        /// The number of `cachestat`, one number on every architecture.
        const CACHESTAT: libc::c_long = 451;
        /// The range of a file that `cachestat` counts: all of it.
        #[repr(C)]
        struct Range {
            offset: u64,
            length: u64,
        }
        let range = Range {
            offset: 0,
            length: 0,
        };
        let mut cached = Cached::default();
        // SAFETY: the call reads the range and writes the counts, both of the layout that the
        // kernel names, and the handle is open for as long as the call runs.
        let done = unsafe {
            libc::syscall(
                CACHESTAT,
                file.as_raw_fd(),
                &raw const range,
                &raw mut cached,
                0_u32,
            )
        };
        (done == 0).then_some((cached.dirty, cached.writeback))
    }

    /// On Linux, a sync on the syncer's own handle of the journal leaves no page of it in the cache
    /// of the system that is not on the disk, whichever handle wrote it: the commits of jobs handed
    /// as written leave such pages, which SQLite wrote on a handle of its own, and the syncer's pass
    /// puts every one of them on the disk. A home on a file system in memory, where nothing is ever
    /// on a disk, says so and holds nothing.
    #[cfg(target_os = "linux")]
    #[test]
    fn on_linux_the_syncers_own_handle_puts_every_page_of_the_journal_on_the_disk() {
        let (home, store) = opened("syncer-pages");
        let folder = std::fs::canonicalize(home.folder()).expect("the home is there");
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        if let Some((_, system)) = crate::sqlite::local::mount_of(&mounts, &folder)
            && matches!(system, "tmpfs" | "ramfs")
        {
            eprintln!(
                "the home lies on {system}, which keeps every page in memory: the test cannot hold here"
            );
            return;
        }
        let go = held(&store);
        let journal = store.syncer.journal.clone();
        let (log, running) =
            Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
        let file = File::open(&journal).expect("the journal is there");
        let mut before = None;
        for n in 1..=8 {
            written(&log, n);
            let Some(counts) = unwritten(&file) else {
                eprintln!("the kernel has no cachestat: the test cannot hold here");
                drop(go);
                running
                    .stop()
                    .expect("the writer stops")
                    .close()
                    .expect("closes");
                return;
            };
            if counts.0 > 0 {
                before = Some(counts);
                break;
            }
        }
        let before = before.expect("the commits of jobs handed as written leave pages of the journal that are not on the disk");
        assert_eq!(log.syncs().synced_through(), 0, "no pass synced yet");
        drop(go);
        let committed = log.syncs().committed();
        log.syncs().synced(committed, WAIT);
        assert_eq!(
            unwritten(&file),
            Some((0, 0)),
            "the syncer's pass on its own handle put every page of the journal on the disk, of the {before:?} that SQLite left"
        );
        running
            .stop()
            .expect("the writer thread stops")
            .close()
            .expect("the store closes");
    }
}
