//! The checkpoint of the journal, off the writer's thread (D33.3 of B14).
//!
//! A commit writes its pages into the journal of write-ahead, `hive.db-wal`. A checkpoint copies
//! them into the database file, and syncs that file once it copied all of them. Once a checkpoint
//! copied the whole journal and nothing reads it, the writer's next commit writes the journal again
//! from its start. By itself SQLite runs a checkpoint inside a commit, on the writer's thread,
//! whenever the journal holds 1,000 pages: on a slow disk the sync of the database file took
//! hundreds of milliseconds there, and every caller of the group waited for it. The store turns
//! that off on the writer's connection (`wal_autocheckpoint=0`), and the journal is copied in
//! these ways instead.
//!
//! - **The checkpointer.** After each group the writer reads how long the journal is and how much
//!   of it is copied (`wal_checkpoint(NOOP)`, which copies nothing and takes no lock). Each time
//!   that the journal grew by [`AFTER`] frames since the last wake, where a part is not copied, it
//!   wakes the checkpointer: a thread of the store with a connection of its own, started the first
//!   time that it is needed, which runs a passive checkpoint. A passive checkpoint copies without
//!   the lock of the writer, which it takes for a moment at the most (below), and waits for
//!   nothing: it copies what no open read still needs from the file, and returns. So the writer
//!   commits beside it, and no commit waits for it. The wake comes once for each [`AFTER`] frames
//!   and not after every group: a pass syncs the journal before it copies, and beside a stream of
//!   groups a pass after every group would double the syncs of the journal.
//! - **A sync of the file.** A pass copies the journal as it stood when the pass began, and SQLite
//!   syncs the database file only where no commit came meanwhile. Where one came, the checkpointer
//!   syncs the file itself, through the file that SQLite holds open for its connection (# A sync
//!   of the file). So the pages that the passes copy reach the disk on the checkpointer's thread,
//!   and the sync of the file before the journal starts again has only the pages of the last copy
//!   to write.
//! - **A writer that never pauses.** Beside a writer that commits without a pause, no pass copies
//!   the whole journal, and it never starts again: B14's probe saw it grow past 100 MiB in ten
//!   seconds of a thousand hooks a second. So from [`MOST`] frames on the writer pauses: after a
//!   group, once the callers of the group are answered, it asks for a pass and waits for its end
//!   (# A wait for a pass). That pass finds no commit beside it, copies the journal whole and syncs
//!   the file, and the next group starts the journal again.
//! - **The bound of the wait.** The writer never copies the journal itself while its checkpointer
//!   runs, and it waits for no copy and no sync of the file longer than [`HOLD`] after a group. What
//!   is left to copy may take the disk far longer, and the journal grows meanwhile, past [`CAP`] and
//!   up to [`LAST`] frames. It is the wait after a group that is bound, and nothing else: a job that
//!   the writer runs beside a pass or a sync of the file may still take as long as the disk holds
//!   it.
//! - **A store that goes quiet.** A pass that leaves [`MOST`] frames or more with a part that is not
//!   copied is followed by another one, with no group that asks for it, so that a long journal is
//!   copied whole where no group comes any more, and [`Depth`] says so. A pass that could copy
//!   nothing more, as beside a read held open, is followed by none: the next group asks again.
//! - **The file of the journal.** A start of the journal from its beginning does not shrink its
//!   file. At the first commit after a start, the writer cuts a file that is longer than [`LIMIT`]
//!   bytes back to that length (`journal_size_limit`), so the file comes back after a stream or a
//!   read held open, and in between it is written over and not grown. No truncating checkpoint
//!   runs beside the writer: it holds the lock of the writer for as long as it runs, and a group
//!   that began meanwhile would be refused once its tries ran out (below).
//!
//! # The lock of the writer for a moment
//!
//! A connection that only reads the journal, or checkpoints it, takes the lock of the writer in
//! one case. Where it reads the head of the index of the journal (`hive.db-shm`) while a commit
//! writes it, it finds the two copies of the head unlike, takes the lock of the writer, reads the
//! head again under it, and lets it go: a moment. The checkpointer reads the head at the start of
//! each pass, a reader of the store at the start of each read, on whatever thread it runs, and so
//! does a connection of another program that reads the file, as `hive db check` does. Where the
//! commit had ended and the writer began its next group in that moment, the group met the lock,
//! and with `busy_timeout` at 0 it was refused with `SQLITE_BUSY`, every job of it with it. So the
//! writer's connection takes such a lock again, up to [`TRIES`] times, and yields its thread before
//! each try, so that the connection that holds the lock runs and lets it go ([`tries_again`]).
//! SQLite asks this busy handler only where another connection holds a lock that the call needs,
//! and `BEGIN IMMEDIATE` meets it before the group wrote anything, so a try again repeats nothing
//! of the group. No try sleeps or sets a timer: the tries are counted, not timed, and their time
//! is the scheduler's, which runs the other threads between them. On an idle processor the tries
//! take under a millisecond, and under heavy load up to about a second, so a lock that is held
//! for longer, by another program that writes the file, holds the group that long and still
//! refuses it once the tries ran out.
//!
//! # A read held open
//!
//! No checkpoint copies a page over one that an open read still needs from the file, and the
//! journal starts again only where nothing reads it. While a read stays open, the journal grows by
//! what the writer commits, and nothing bounds it but the end of the read: past [`MOST`] the writer
//! waits for a pass that copies what the read lets it copy, which costs nothing once that is done,
//! and past [`CAP`] it does so after every group. Each call of a reader
//! of the store is one transaction, and the read held for long is that of a pinned reader, for the
//! time of a rebuild. Once the read ends, the next checkpoint copies the rest, the next group
//! starts the journal again, and its file is cut back to [`LIMIT`] bytes.
//!
//! # A sync of the file
//!
//! The checkpointer syncs the database file through the file of its own connection, which it asks
//! SQLite for (`SQLITE_FCNTL_FILE_POINTER`), and the sync of the layer of files that opened it.
//! A second handle of the file would sync it on Windows, but on Linux and macOS the close of any
//! handle of a file lets go of every lock of the system that the process holds on it, those of
//! SQLite among them. The sync is the one that SQLite runs after a checkpoint, and on macOS it asks
//! the drive to flush its cache (`F_FULLFSYNC`), as the store has SQLite ask there
//! (`checkpoint_fullfsync`). It runs on the checkpointer's thread, after the checkpoint and outside
//! its lock, and a commit takes no lock that it holds.
//!
//! It never runs at once with the syncer's sync of the journal. The two wait for each other on the
//! disk: one that keeps it busy makes the other as slow, and on Windows a slow sync of the journal
//! holds the commits beside it (`syncer`, # A commit beside a sync). In the bench of the store on
//! Windows with 2 clients, in eight runs of each, the syncer's longest sync of a run was 836 ms at
//! the median with the two at once, 579 ms with them apart, and 405 ms where the checkpointer
//! synced no file: apart, the syncer's sync is shorter than at once, and not as short as with no
//! sync of the file. So the checkpointer takes the lock of the syncs, which the syncer holds
//! through its sync, and lets it go after its own. The writer takes no such lock, and the
//! checkpointer holds no lock of SQLite while it waits for it, as its checkpoint ended, so no wait
//! closes a circle.
//!
//! # A wait for a pass
//!
//! The writer waits for the first pass that begins after its group, with no lock of SQLite held, as
//! its group is committed. The hooks behind it wait with it. It wakes the syncer before it waits, so
//! that what it answered as written is synced meanwhile, and not after the wait.
//!
//! - **From [`MOST`] frames on** it waits after a group at whose end no pass runs and none is wanted.
//!   Where the pass takes longer than [`HOLD`], the writer goes on, and waits for no other while
//!   that one runs: a pass that takes long holds one group. A pass that follows another by itself
//!   counts as none here, since it may have begun before the group: the writer asks for the one
//!   after it.
//! - **From [`CAP`] frames on** it waits after every group, so that the groups come no faster than
//!   one in [`HOLD`] until a pass copied the journal whole. The groups of that time are few, so each
//!   pass has less to copy than the one before, and the last of them ends within a wait.
//! - **From [`LAST`] frames on** it waits however long the pass takes (# The last bound).
//!
//! Before this bound the writer copied the rest of the journal itself from [`MOST`] frames on, and
//! at the cap it waited for the pass that ran before its copy. Both waits were as long as the disk
//! took. In a simulated week of a million events on a hosted Windows runner, whose disk gave about
//! 490 writes a second, the sync of the file took 3 to 9 s on average and up to 31 s, the writer
//! waited for it for up to 31 s at the cap, its own copies took up to 31 s, and the slowest hook
//! took 46 s.
//!
//! Where no checkpointer runs, as where its thread did not start or ended, or where its pass ran no
//! checkpoint, the writer copies the rest itself from [`MOST`] frames on, in one copy that nothing
//! bounds: the journal is copied then, however slowly.
//!
//! # The last bound
//!
//! From [`LAST`] frames on, about 320 MiB, the writer waits for its pass without a bound, so that a
//! disk that keeps no pace with one group in [`HOLD`] does not fill with the journal. Where no read
//! holds the journal, the pass finds no commit beside it and copies the journal whole, so the
//! journal never holds more than [`LAST`] frames and a group. At one group in [`HOLD`], the frames
//! from [`CAP`] to [`LAST`] are minutes of a disk that ends no pass. [`Depth`] says how long the
//! journal is, so that the daemon says where it reached this bound.
//!
//! # The close, and a crash
//!
//! The close stops the checkpointer after the pass that it is in and closes its connection, so that
//! the writer's is the last: the truncating checkpoint of the close copies the rest, syncs the file
//! and empties the journal, and SQLite removes the journal and its index as the last connection
//! closes. A drop without a close stops the checkpointer the same way. A checkpoint copies only
//! what a commit wrote whole, syncs the journal before it copies, and syncs the file before the
//! journal may start again. So a crash inside a pass, between a pass and its sync of the file,
//! inside the writer's own copy, between a copy and the start of the journal, or between the stop
//! of the checkpointer and the close of the writer, loses no commit: the journal still holds every
//! page that the file may lack, the next opening reads it as SQLite's recovery finds it, and the
//! next checkpoint copies again what a pass that was cut short had copied.
//!
//! A start after a crash reads the whole journal, and the first group after it has all of it copied
//! again: what a checkpoint copied is known only to the index of the journal, which the opening
//! makes anew. In the bench of the store, six rounds beside a database of 24 MiB on machines that
//! built beside it, the opening with its check took 258 to 419 ms on Windows and 108 to 219 ms on
//! Linux with a journal of [`CAP`] frames, 157 MiB, and 476 to 772 ms and 194 to 315 ms with one of
//! [`LAST`] frames, 314 MiB: far within the 15 s that `hive daemon start` waits for the daemon to
//! answer. The first hook was answered within 57 ms, before the copy. The second waited behind it
//! for 117 to 749 ms at [`CAP`] and for 270 ms to 1.3 s at [`LAST`], where the wait has no bound.

use core::fmt;
use core::time::Duration;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use rusqlite::{Connection, OpenFlags};

/// The frames of the journal from which the checkpointer copies it: the length at which SQLite
/// would copy it inside a commit, about 4 MiB of pages of 4 KiB.
pub(super) const AFTER: u32 = 1_000;

/// The frames of the journal from which the writer waits, for up to [`HOLD`], for a pass that copies
/// it whole: ten times [`AFTER`], about 40 MiB of pages of 4 KiB.
pub(super) const MOST: u32 = 10 * AFTER;

/// The frames of the journal from which the writer waits so after every group: four times [`MOST`],
/// about 160 MiB of frames of pages of 4 KiB (# A wait for a pass).
pub(super) const CAP: u32 = 4 * MOST;

/// The frames of the journal from which the writer waits for a pass however long it takes: twice
/// [`CAP`], about 320 MiB of frames of pages of 4 KiB (# The last bound).
pub(super) const LAST: u32 = 2 * CAP;

/// The longest that the writer waits for a pass after a group, below [`LAST`].
pub(super) const HOLD: Duration = Duration::from_secs(1);

/// The bytes to which the writer cuts the file of the journal at the first commit after a start,
/// where the file is longer: about twice [`AFTER`] frames of pages of 4 KiB.
pub(super) const LIMIT: i64 = 8 << 20;

/// How many times the writer's connection tries again to take a lock that another connection
/// holds, before SQLite refuses the call (# The lock of the writer for a moment).
pub(super) const TRIES: i32 = 100;

/// Has the writer's connection try again, up to [`TRIES`] times, to take a lock that another
/// connection holds, and yield its thread before each try (# The lock of the writer for a moment).
/// It replaces the `busy_timeout` of 0, which refused the call at the first meeting. It neither
/// sleeps nor sets a timer: the tries are counted, and their time is the scheduler's.
pub(super) fn tries_again(connection: &mut Connection) -> rusqlite::Result<()> {
    connection.busy_handler(Some(|tries: i32| {
        #[cfg(test)]
        met();
        std::thread::yield_now();
        tries < TRIES
    }))
}

#[cfg(test)]
thread_local! {
    /// What a test runs each time that a writer on its thread meets a lock that another connection
    /// holds ([`meeting`]).
    static MET: core::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { core::cell::RefCell::new(None) };
}

/// Runs what the test of this thread set to run where a writer meets a lock ([`meeting`]).
#[cfg(test)]
fn met() {
    MET.with(|met| {
        if let Some(met) = met.borrow_mut().as_mut() {
            met();
        }
    });
}

/// Runs `met` each time that a writer on this thread meets a lock that another connection holds,
/// until the guard that this gives is dropped.
#[cfg(test)]
pub(super) fn meeting(met: impl FnMut() + 'static) -> Meeting {
    MET.with(|slot| *slot.borrow_mut() = Some(Box::new(met)));
    Meeting
}

/// What [`meeting`] gives: its drop ends what the test set to run.
#[cfg(test)]
pub(super) struct Meeting;

#[cfg(test)]
impl Drop for Meeting {
    fn drop(&mut self) {
        MET.with(|slot| *slot.borrow_mut() = None);
    }
}

/// The frames of the journal from which the checkpointer copies it, `after`, and from which the
/// writer waits for it, `most`. A test gives smaller ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Bounds {
    /// The frames from which the writer wakes the checkpointer.
    pub(super) after: u32,
    /// The frames from which the writer waits for a pass that copies the journal whole.
    pub(super) most: u32,
}

impl Bounds {
    /// The bounds of every store but a test's.
    pub(super) const STORE: Self = Self {
        after: AFTER,
        most: MOST,
    };
}

/// How long the journal of a store is, as the last group of its writer or the last pass of the
/// checkpointer left it, which stays readable beside the writer: what gives way to the hooks, as the
/// fold of the daemon does, reads it before it hands the writer more.
#[derive(Clone, Default, Debug)]
pub struct Depth(Arc<Long>);

/// What a [`Depth`] keeps.
#[derive(Default, Debug)]
struct Long {
    /// The frames of the journal, or none where a checkpoint copied it whole.
    frames: AtomicU32,
    /// Whether it reached [`LAST`] frames since [`Depth::reached_last`] was asked last.
    last: AtomicBool,
}

impl Depth {
    /// Keeps that nothing waits for a copy: the last pass could copy nothing more, as beside a read
    /// held open, and none follows it before the next group.
    fn rests(&self) {
        self.0.frames.store(0, Ordering::Relaxed);
    }

    /// The frames that it keeps.
    #[cfg(test)]
    pub(super) fn frames(&self) -> u32 {
        self.0.frames.load(Ordering::Relaxed)
    }

    /// Keeps how long `journal` is: nothing, where a checkpoint copied it whole.
    fn keep(&self, journal: Journal) {
        let long = if journal.behind() { journal.frames } else { 0 };
        self.0.frames.store(long, Ordering::Relaxed);
        if long >= LAST {
            self.0.last.store(true, Ordering::Relaxed);
        }
    }

    /// Whether the journal is long: at [`MOST`] frames or more, with a part that no checkpoint copied
    /// and that one is about to copy.
    pub fn is_long(&self) -> bool {
        self.0.frames.load(Ordering::Relaxed) >= MOST
    }

    /// Whether the journal reached its last bound, [`LAST`] frames, where a group waits for a copy
    /// however long it takes (# The last bound), since this was asked last: a copy that ended
    /// meanwhile hides no wait from who says it.
    pub fn reached_last(&self) -> bool {
        self.0.last.swap(false, Ordering::Relaxed)
    }
}

/// How long the journal is, and how much of it a checkpoint copied, in frames.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) struct Journal {
    /// The frames that the journal holds since it last started.
    pub(super) frames: u32,
    /// The frames of them that a checkpoint copied into the database file.
    pub(super) copied: u32,
}

impl Journal {
    /// What the journal of the database of a connection holds now: `wal_checkpoint(NOOP)`, which
    /// copies nothing and takes no lock. It is `None` where SQLite does not say, as outside the
    /// journal of write-ahead, and an error inside a transaction of the connection.
    pub(super) fn of(connection: &Connection) -> rusqlite::Result<Option<Self>> {
        said(connection, "PRAGMA wal_checkpoint(NOOP)")
    }

    /// Runs a passive checkpoint on a connection, and gives what the journal holds after it. Where
    /// another connection is inside a checkpoint, SQLite copies nothing and refuses at once, and
    /// this is `None`.
    pub(super) fn copied_by(connection: &Connection) -> rusqlite::Result<Option<Self>> {
        said(connection, "PRAGMA wal_checkpoint(PASSIVE)")
    }

    /// Whether a part of the journal is not copied.
    fn behind(self) -> bool {
        self.copied < self.frames
    }
}

/// The row of `wal_checkpoint`, a flag of a refusal and the frames of the journal and of what is
/// copied, as a [`Journal`], where SQLite gives the frames.
fn said(connection: &Connection, sql: &str) -> rusqlite::Result<Option<Journal>> {
    connection.query_row(sql, [], |row| {
        let frames: i64 = row.get(1)?;
        let copied: i64 = row.get(2)?;
        Ok(u32::try_from(frames)
            .ok()
            .zip(u32::try_from(copied).ok())
            .map(|(frames, copied)| Journal { frames, copied }))
    })
}

/// The checkpoints of the journal of a store: its bounds, and its checkpointer once it started.
/// Its drop stops the checkpointer after the pass that it is in, and closes its connection.
pub(super) struct Checkpoints {
    /// The database file.
    file: PathBuf,
    /// Whether a checkpoint syncs the database file and the journal, as every store but a test's
    /// does.
    synced: bool,
    /// The bounds of the journal.
    bounds: Bounds,
    /// The frames of the journal from which the writer waits for a pass after every group, [`CAP`]
    /// but for a test.
    cap: u32,
    /// The frames of the journal from which it waits for a pass however long it takes, [`LAST`] but
    /// for a test.
    last_bound: u32,
    /// The longest that it waits below them, [`HOLD`] but for a test.
    hold: Duration,
    /// How long the journal is, for what reads it beside the writer.
    depth: Depth,
    /// What the checkpointer and the writer share.
    shared: Arc<Shared>,
    /// The lock that the syncer holds through its sync of the journal, and the checkpointer through
    /// its sync of the file, so that the two never run at once (# A sync of the file).
    flushes: Arc<Mutex<()>>,
    /// The thread of the checkpointer, once it started.
    thread: Option<JoinHandle<()>>,
    /// Whether the thread was started, or its start tried and failed: a store whose checkpointer
    /// did not start keeps its journal to [`Bounds::most`] by the writer's own copies.
    started: bool,
    /// The frames that the journal held after the last group, by which the writer knows that it
    /// started again.
    last: u32,
    /// The frames that the journal held at the last wake of the checkpointer, 0 once it started
    /// again or was copied whole.
    woke: u32,
    /// The wakes of the checkpointer, which a test counts.
    #[cfg(test)]
    wakes: u64,
    /// What the writer did after each group, which a test reads ([`After`]).
    #[cfg(test)]
    afters: Vec<After>,
    /// What a test runs at each step of a wait of the writer for a pass ([`Awaits`]).
    #[cfg(test)]
    awaits: Option<Arc<dyn Fn(Awaits) + Send + Sync>>,
}

/// A step of the writer that waits for a pass, which a test hears.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Awaits {
    /// The writer waits, for up to [`HOLD`] or without a bound.
    Begins {
        /// Whether the wait is without a bound.
        unbounded: bool,
    },
    /// The wait ended.
    Ends {
        /// Whether the pass ended, or the bound of the wait.
        passed: bool,
    },
}

/// What the writer did after a group, which a test reads.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct After {
    /// The frames that the journal held after the group.
    pub(super) frames: u32,
    /// Whether the writer ran its own copy after the group, as it does with no checkpointer.
    pub(super) copied: bool,
    /// Whether the writer waited for a pass after the group, and whether that pass ended within
    /// the wait.
    pub(super) waited: Option<bool>,
    /// The passes that the checkpointer had ended by then.
    pub(super) passes: u64,
    /// The times that the writer had woken the checkpointer by then.
    pub(super) wakes: u64,
}

impl fmt::Debug for Checkpoints {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Checkpoints")
            .field("file", &self.file)
            .field("synced", &self.synced)
            .field("bounds", &self.bounds)
            .field("running", &self.thread.is_some())
            .finish_non_exhaustive()
    }
}

/// What the checkpointer and the writer share: the state, and its changes.
#[derive(Default)]
struct Shared {
    /// The state.
    state: Mutex<State>,
    /// Told of every change of the state.
    changed: Condvar,
}

impl Shared {
    /// The state. Nothing panics while it holds the lock, so a lock that a panic left is taken as
    /// it is.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The state of the checkpointer.
#[derive(Default)]
struct State {
    /// A group after which the journal passed [`Bounds::after`] and was not copied whole, which no
    /// pass began after.
    wanted: bool,
    /// The store closes: the checkpointer ends after the pass that it is in.
    stop: bool,
    /// The last pass left a long journal that is not copied whole, so another one follows it, with no
    /// group that asks for it (the module doc, A store that goes quiet).
    again: bool,
    /// Whether a pass runs.
    passing: bool,
    /// Whether the pass that runs follows another one by itself.
    own: bool,
    /// The passes that ended.
    passes: u64,
    /// Whether SQLite ran the checkpoint of the last pass that ended.
    ran: bool,
    /// The thread of the checkpointer ended, however it did: no pass runs any more.
    ended: bool,
    /// Whether the checkpointer leaves the sync of the file to SQLite, which the bench compares.
    #[cfg(test)]
    no_file_sync: bool,
    /// What a test holds each pass at, inside the pass and before its checkpoint.
    #[cfg(test)]
    hold: Option<Arc<dyn Fn() + Send + Sync>>,
    /// The layer of files of SQLite through which a test opens the connection of the checkpointer,
    /// where it names one.
    #[cfg(test)]
    through: Option<&'static core::ffi::CStr>,
}

impl Checkpoints {
    /// The checkpoints of the journal of a database file, whose checkpointer starts the first time
    /// that it is needed. A checkpoint of a store that is not `synced`, which only a test opens,
    /// syncs nothing.
    pub(super) fn new(file: PathBuf, synced: bool, flushes: Arc<Mutex<()>>) -> Self {
        Self {
            file,
            synced,
            bounds: Bounds {
                after: crate::probe::switch("HIVE_PROBE_AFTER").map_or(AFTER, |after| after as u32),
                ..Bounds::STORE
            },
            cap: CAP,
            last_bound: LAST,
            hold: HOLD,
            depth: Depth::default(),
            shared: Arc::default(),
            flushes,
            thread: None,
            started: false,
            last: 0,
            woke: 0,
            #[cfg(test)]
            wakes: 0,
            #[cfg(test)]
            afters: Vec::new(),
            #[cfg(test)]
            awaits: None,
        }
    }

    /// How long the journal is, for what reads it beside the writer.
    pub(super) fn depth(&self) -> Depth {
        self.depth.clone()
    }

    /// What the writer does after a group, once the callers of the group are answered, on its
    /// connection with no transaction open: it reads the journal, wakes the checkpointer each time
    /// that the journal grew by [`Bounds::after`] frames since the last wake and a part of it is
    /// not copied, and from [`Bounds::most`] frames on waits for a pass that copies the journal whole
    /// (the module doc, # A wait for a pass). An error of either is no error of the group, which is
    /// done: the journal holds what it wrote, and the next group reads the journal again.
    ///
    /// `waits` runs before the writer waits for a pass: it wakes the syncer.
    pub(super) fn after_group(&mut self, connection: &Connection, waits: impl FnOnce()) {
        let Ok(Some(journal)) = Journal::of(connection) else {
            return;
        };
        if journal.frames < self.last {
            // The journal started again.
            self.woke = 0;
        }
        self.last = journal.frames;
        crate::probe::value("frames", u64::from(journal.frames));
        crate::probe::value("behind", u64::from(journal.frames.saturating_sub(journal.copied)));
        self.depth.keep(journal);
        #[cfg(test)]
        self.afters.push(After {
            frames: journal.frames,
            copied: false,
            waited: None,
            passes: self.shared.lock().passes,
            wakes: self.wakes,
        });
        if !journal.behind() {
            self.woke = 0;
        } else if journal.frames >= self.bounds.most {
            self.past_most(connection, journal, waits);
        } else if journal.frames.saturating_sub(self.woke) >= if crate::probe::as_it_is() { AFTER } else { self.bounds.after } {
            self.woke = journal.frames;
            self.wake();
        }
    }

    /// What the writer does after a group where the journal passed [`Bounds::most`]: it asks for a
    /// pass and waits for its end, for up to [`HOLD`], so that the pass finds no commit beside it,
    /// copies the journal whole and syncs the file, and the next group starts the journal again.
    /// Below the cap it goes on at once where a pass that a group asked for runs or is wanted
    /// already, so that a pass that takes long holds one group. It copies the journal itself where no checkpointer runs, or its
    /// pass ran no checkpoint.
    fn past_most(&mut self, connection: &Connection, journal: Journal, waits: impl FnOnce()) {
        if journal.frames < self.cap {
            let state = self.shared.lock();
            if !state.ended && (state.wanted || (state.passing && !state.own)) {
                return;
            }
        }
        waits();
        self.woke = journal.frames;
        let bound = (journal.frames < self.last_bound).then_some(self.hold);
        #[cfg(test)]
        let span = super::bench::span();
        let awaited = { let _h = crate::probe::doing("w.capwait", if bound.is_some() { "bounded" } else { "unbounded" }); self.wake().and_then(|next| self.await_pass(next, bound)) };
        #[cfg(test)]
        {
            super::bench::noted(super::bench::Noted::CapWait, span, journal.frames);
            if let Some(after) = self.afters.last_mut() {
                after.waited = awaited.map(|awaited| awaited != Awaited::Over);
            }
        }
        if awaited.is_none_or(|awaited| awaited == Awaited::NotRun) {
            self.copy(connection, journal);
        }
    }

    /// Waits until the pass `next` of the checkpointer ended, for up to `bound` where one is given,
    /// with no lock of SQLite held. It is `None` where the thread of the checkpointer ended.
    fn await_pass(&self, next: u64, bound: Option<Duration>) -> Option<Awaited> {
        #[cfg(test)]
        self.told(Awaits::Begins {
            unbounded: bound.is_none(),
        });
        let runs = |state: &mut State| state.passes < next && !state.ended;
        let state = self.shared.lock();
        let changed = &self.shared.changed;
        let state = match bound {
            Some(bound) => {
                (changed.wait_timeout_while(state, bound, runs))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => (changed.wait_while(state, runs)).unwrap_or_else(PoisonError::into_inner),
        };
        let awaited = match &*state {
            State { passes, ran, .. } if *passes >= next => Some(match ran {
                true => Awaited::Ran,
                false => Awaited::NotRun,
            }),
            State { ended: true, .. } => None,
            _ => Some(Awaited::Over),
        };
        drop(state);
        #[cfg(test)]
        self.told(Awaits::Ends {
            passed: awaited.is_some_and(|awaited| awaited != Awaited::Over),
        });
        awaited
    }

    /// The writer's own copy of the rest of the journal, which held `journal` after the group, where
    /// no checkpointer copies it: a passive checkpoint on its connection, which SQLite refuses at
    /// once while another connection runs one.
    #[cfg_attr(
        not(test),
        expect(unused_variables, reason = "the journal before the copy is a test's")
    )]
    fn copy(&mut self, connection: &Connection, journal: Journal) {
        #[cfg(test)]
        let span = super::bench::span();
        let _k = crate::probe::doing("w.copy", "");
        let _copied = Journal::copied_by(connection);
        #[cfg(test)]
        {
            if let Some(after) = self.afters.last_mut() {
                after.copied = true;
            }
            if _copied
                .as_ref()
                .is_ok_and(|copied| copied.is_some_and(|copied| copied.copied > journal.copied))
            {
                point!(WriterCopied);
            }
            super::bench::noted(
                super::bench::Noted::Copy {
                    whole: _copied
                        .as_ref()
                        .is_ok_and(|copied| copied.is_some_and(|copied| !copied.behind())),
                },
                span,
                journal.frames,
            );
        }
    }

    /// Turns off the sync of the checkpoints, for a test whose writer syncs nothing either. It
    /// holds for a checkpointer that starts after it.
    #[cfg(test)]
    pub(super) fn sync_off(&mut self) {
        self.synced = false;
    }

    /// Wakes the checkpointer, and starts it the first time, and gives the number of the pass that
    /// begins after this, or `None` where no thread runs. It never waits: the lock of the state is
    /// held by the checkpointer only to read and set the state, never through a pass.
    fn wake(&mut self) -> Option<u64> {
        #[cfg(test)]
        {
            self.wakes += 1;
        }
        if !self.started {
            self.started = true;
            self.thread = start(
                self.file.clone(),
                self.synced,
                Arc::clone(&self.shared),
                (Arc::clone(&self.flushes), self.depth.clone()),
                self.bounds.most,
            )
            .ok();
        }
        self.thread.as_ref()?;
        let next = {
            let mut state = self.shared.lock();
            state.wanted = true;
            state.passes + u64::from(state.passing) + 1
        };
        self.shared.changed.notify_all();
        Some(next)
    }
}

/// How a wait of the writer for a pass ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Awaited {
    /// The pass ended, and SQLite ran its checkpoint.
    Ran,
    /// The pass ended, and SQLite ran no checkpoint: its connection did not open, or another
    /// program was inside one.
    NotRun,
    /// The bound of the wait came first.
    Over,
}

impl Drop for Checkpoints {
    fn drop(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        self.shared.lock().stop = true;
        self.shared.changed.notify_all();
        // A checkpointer that panicked has ended all the same, and its connection is closed.
        let _ = thread.join();
    }
}

/// Starts the thread of the checkpointer.
fn start(
    file: PathBuf,
    synced: bool,
    shared: Arc<Shared>,
    (flushes, depth): (Arc<Mutex<()>>, Depth),
    most: u32,
) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("hive-store-checkpoint".to_owned())
        .spawn(move || work(&file, synced, &shared, (&flushes, &depth), most))
}

/// The loop of the checkpointer: a pass after each wake, and after a pass that left `most` frames or
/// more with a part that it could still copy, until the store closes. Its connection
/// opens at its first pass, on this thread, and closes as the thread ends. A connection that does
/// not open is opened again at the next pass; a pass that fails leaves the journal to the next one,
/// and to the writer from [`Bounds::most`].
fn work(
    file: &Path,
    synced: bool,
    shared: &Shared,
    (flushes, depth): (&Mutex<()>, &Depth),
    most: u32,
) {
    let _ended = Ended(shared);
    let mut connection: Option<Connection> = None;
    loop {
        {
            let mut state = shared.lock();
            while !state.wanted && !state.again && !state.stop {
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if state.stop {
                break;
            }
            state.own = !state.wanted;
            (state.wanted, state.again) = (false, false);
            state.passing = true;
        }
        #[cfg(test)]
        {
            let hold = shared.lock().hold.clone();
            if let Some(hold) = hold {
                hold();
            }
        }
        if connection.is_none() {
            #[cfg(test)]
            let through = shared.lock().through;
            #[cfg(not(test))]
            let through = None;
            connection = own(file, synced, through).ok();
        }
        let (mut ran, mut again) = (false, false);
        if let Some(open) = &connection {
            // The bench runs the checkpoints as main ran them, with no sync of the file.
            #[cfg(test)]
            let synced = synced && !shared.lock().no_file_sync;
            let before = Journal::of(open).ok().flatten();
            ran = pass(open, synced, flushes);
            // No group may come after this pass, so it says itself how long the journal is.
            let left = Journal::of(open).ok().flatten();
            let went = before.zip(left).is_some_and(|(before, left)| {
                left.copied > before.copied || left.frames < before.frames
            });
            match left {
                Some(left) if went || !left.behind() => {
                    depth.keep(left);
                    again = left.behind() && left.frames >= most;
                }
                _ => depth.rests(),
            }
        } else {
            depth.rests();
        }
        let mut state = shared.lock();
        state.passing = false;
        state.again = again;
        state.passes += 1;
        state.ran = ran;
        drop(state);
        shared.changed.notify_all();
    }
}

/// What the end of the thread of the checkpointer leaves: no pass runs, however it ended. A thread
/// that panicked inside a pass would otherwise hold the writer that waits for it.
struct Ended<'a>(&'a Shared);

impl Drop for Ended<'_> {
    fn drop(&mut self) {
        {
            let mut state = self.0.lock();
            state.passing = false;
            state.ended = true;
        }
        self.0.changed.notify_all();
    }
}

/// One pass of the checkpointer on its connection: a passive checkpoint, and where it copied a part
/// of the journal and not all of it, a sync of the database file, which SQLite runs only after a
/// checkpoint that copied the journal whole. The sync takes the lock of the syncs, `flushes`, so
/// that the syncer does not sync the journal meanwhile. It gives whether SQLite ran the checkpoint.
/// A sync that fails leaves the pages that it did not put on the disk to
/// the next sync of the file, SQLite's before the journal starts again among them, which says the
/// failure where the file lost them (# A sync of the file).
fn pass(connection: &Connection, synced: bool, flushes: &Mutex<()>) -> bool {
    let before = Journal::of(connection).ok().flatten();
    #[cfg(test)]
    let span = super::bench::span();
    let after = { let _p = crate::probe::doing("c.pass", ""); Journal::copied_by(connection).ok().flatten() };
    #[cfg(test)]
    super::bench::noted(
        super::bench::Noted::Pass,
        span,
        after.map_or(0, |journal| journal.frames),
    );
    let Some(after) = after else {
        return false;
    };
    // A pass says the journal as it stood when the pass began, which it copied whole; the journal
    // as it stands now says whether a commit came before the pass's end, so that SQLite did not
    // sync the file.
    let now = Journal::of(connection).ok().flatten();
    if before.is_some_and(|before| after.copied <= before.copied) {
        return true;
    }
    point!(JournalCopied);
    if !synced || now.is_none_or(|now| !now.behind()) {
        return true;
    }
    let apart = { let _l = crate::probe::doing("c.lock", ""); flushes.lock().unwrap_or_else(PoisonError::into_inner) };
    #[cfg(test)]
    let span = super::bench::span();
    let synced = { let _y = crate::probe::doing("c.filesync", ""); file::sync(connection) };
    drop(apart);
    if synced.is_ok() {
        point!(FileSynced);
    }
    #[cfg(test)]
    super::bench::noted(super::bench::Noted::FileSync, span, after.copied);
    true
}

/// The sync of the database file of a connection, through the file that SQLite holds open for it.
/// A second handle of the file would do on Windows, but not on Linux and macOS: there the close of
/// any handle of a file lets go of every lock of the system that the process holds on it, those of
/// SQLite's connections among them.
#[allow(
    unsafe_code,
    reason = "the file that SQLite holds open for a connection and its sync, not in rusqlite"
)]
mod file {
    use core::ffi::{c_int, c_void};
    use core::mem::MaybeUninit;
    use core::ptr::NonNull;

    use rusqlite::{Connection, ffi};

    /// Syncs the database file of the connection, as SQLite syncs it after a checkpoint, and on
    /// macOS asks the drive to flush it, as `checkpoint_fullfsync` asks there. The connection runs
    /// no statement meanwhile: it is the checkpointer's, on its own thread.
    pub(super) fn sync(connection: &Connection) -> Result<(), c_int> {
        let mut place = MaybeUninit::<*mut ffi::sqlite3_file>::uninit();
        // SAFETY: the handle is that of an open connection, which only this thread uses, and
        // `SQLITE_FCNTL_FILE_POINTER` writes one pointer to the place that it is given.
        let found = unsafe {
            ffi::sqlite3_file_control(
                connection.handle(),
                c"main".as_ptr(),
                ffi::SQLITE_FCNTL_FILE_POINTER,
                place.as_mut_ptr().cast::<c_void>(),
            )
        };
        if found != ffi::SQLITE_OK {
            return Err(found);
        }
        // SAFETY: SQLite answers `SQLITE_OK` to `SQLITE_FCNTL_FILE_POINTER` only once it has
        // written the pointer to the place.
        let Some(file) = NonNull::new(unsafe { place.assume_init() }) else {
            return Err(found);
        };
        // SAFETY: SQLite gave the file of the database of the connection, which stays open as long
        // as the connection, and an open file has its methods.
        let synced = unsafe {
            let Some(methods) = NonNull::new(file.as_ref().pMethods.cast_mut()) else {
                return Err(ffi::SQLITE_MISUSE);
            };
            let Some(sync) = methods.as_ref().xSync else {
                return Err(ffi::SQLITE_MISUSE);
            };
            sync(
                file.as_ptr(),
                if cfg!(target_os = "macos") {
                    ffi::SQLITE_SYNC_FULL
                } else {
                    ffi::SQLITE_SYNC_NORMAL
                },
            )
        };
        match synced {
            ffi::SQLITE_OK => Ok(()),
            failed => Err(failed),
        }
    }
}

/// The connection of the checkpointer: one that may write, so that it may checkpoint, which only
/// checkpoints, waits for no lock, and syncs as the writer's commits do. A test may open it
/// `through` a layer of files of its own.
fn own(
    file: &Path,
    synced: bool,
    through: Option<&core::ffi::CStr>,
) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = match through {
        Some(layer) => Connection::open_with_flags_and_vfs(file, flags, layer)?,
        None => Connection::open_with_flags(file, flags)?,
    };
    // rusqlite waits five seconds for a lock by default, which would be a wait for real time.
    connection.busy_timeout(Duration::ZERO)?;
    connection.execute_batch(match synced {
        true => "PRAGMA synchronous = FULL; PRAGMA wal_autocheckpoint = 0;",
        false => "PRAGMA synchronous = OFF; PRAGMA wal_autocheckpoint = 0;",
    })?;
    if synced {
        super::flushed(&connection)?;
    }
    Ok(connection)
}

/// What the tests of the checkpoints set and wait for.
#[cfg(test)]
impl Checkpoints {
    /// Sets the bounds of the journal.
    pub(super) fn bound(&mut self, bounds: Bounds) {
        self.bounds = bounds;
    }

    /// Sets the frames of the journal from which the writer waits for a pass after every group, and
    /// those from which it waits however long the pass takes.
    pub(super) fn cap(&mut self, cap: u32, last: u32) {
        (self.cap, self.last_bound) = (cap, last);
    }

    /// Leaves the store without a checkpointer, as where its thread does not start, so that the
    /// writer copies the journal itself.
    pub(super) fn alone(&mut self) {
        self.started = true;
    }

    /// Sets the longest that the writer waits for a pass: none, so that no test waits for real
    /// time where a pass is held, or far past what a pass takes.
    pub(super) fn holds(&mut self, hold: Duration) {
        self.hold = hold;
    }

    /// Runs `awaits` at each step of a wait of the writer for a pass ([`Awaits`]), on its thread.
    pub(super) fn awaits(&mut self, awaits: impl Fn(Awaits) + Send + Sync + 'static) {
        self.awaits = Some(Arc::new(awaits));
    }

    /// Runs what the test set to run at a step of a wait.
    fn told(&self, step: Awaits) {
        if let Some(awaits) = &self.awaits {
            awaits(step);
        }
    }

    /// Gives the checkpointer a lock of its sync of the file apart from the syncer's, so that the
    /// two may run at once, for the bench. It holds for a checkpointer that starts after it.
    pub(super) fn apart(&mut self) {
        self.flushes = Arc::default();
    }

    /// Has the checkpointer leave the sync of the file to SQLite, as main did, for the bench.
    pub(super) fn no_file_sync(&self) {
        self.shared.lock().no_file_sync = true;
    }

    /// What the writer did after each group.
    pub(super) fn afters(&self) -> &[After] {
        &self.afters
    }

    /// Holds each pass of the checkpointer inside the pass, before its checkpoint, until `hold`
    /// returns.
    pub(super) fn hold(&self, hold: impl Fn() + Send + Sync + 'static) {
        self.shared.lock().hold = Some(Arc::new(hold));
    }

    /// Opens the connection of the checkpointer through a layer of files of the test, which holds
    /// for a checkpointer that starts after it.
    pub(super) fn through(&self, layer: &'static core::ffi::CStr) {
        self.shared.lock().through = Some(layer);
    }

    /// The wakes of the checkpointer.
    pub(super) fn wakes(&self) -> u64 {
        self.wakes
    }

    /// The frames that the journal held after the last group.
    pub(super) fn last(&self) -> u32 {
        self.last
    }

    /// The passes of the checkpointer that ended, and whether one runs.
    pub(super) fn state(&self) -> (u64, bool) {
        let state = self.shared.lock();
        (state.passes, state.passing)
    }

    /// The passes of the checkpointer that ended.
    pub(super) fn passes(&self) -> u64 {
        self.shared.lock().passes
    }

    /// Whether a pass of the checkpointer runs now.
    pub(super) fn passing(&self) -> bool {
        self.shared.lock().passing
    }

    /// Waits until no pass is wanted, follows or runs, within `wait`, a bound far past what a pass
    /// takes, and fails the test past it.
    pub(super) fn settled(&self, wait: Duration) {
        settled(&self.shared, wait);
    }

    /// What waits as [`Self::settled`] does, for a test whose store moved to the thread of its
    /// writer.
    pub(super) fn settles(&self) -> impl Fn(Duration) + Send + Sync + 'static {
        let shared = Arc::clone(&self.shared);
        move |wait| settled(&shared, wait)
    }
}

/// Waits until no pass of the checkpointer is wanted, follows another or runs, within `wait`, and
/// fails the test past it.
#[cfg(test)]
fn settled(shared: &Shared, wait: Duration) {
    let state = shared.lock();
    let (state, waited) = shared
        .changed
        .wait_timeout_while(state, wait, |state| {
            state.wanted || state.again || state.passing
        })
        .unwrap_or_else(PoisonError::into_inner);
    assert!(
        !waited.timed_out(),
        "the checkpointer settles within {wait:?}: a pass is wanted ({}), follows ({}) or runs ({})",
        state.wanted,
        state.again,
        state.passing
    );
}

#[cfg(test)]
mod tests {
    /// A journal is long from [`super::MOST`] frames on while a part of it is not copied, and that it
    /// reached [`super::LAST`] is told once, whatever a pass copied since.
    #[test]
    fn a_depth_tells_a_long_journal_and_once_that_it_reached_the_last_bound() {
        use super::{Depth, Journal, LAST, MOST};
        let (depth, copied) = (Depth::default(), 0);
        let beside = depth.clone();
        for (frames, long) in [(MOST - 1, false), (MOST, true), (LAST - 1, true)] {
            depth.keep(Journal { frames, copied });
            assert_eq!(beside.is_long(), long, "{frames} frames");
        }
        assert!(!beside.reached_last(), "below the last bound");
        depth.keep(Journal {
            frames: LAST,
            copied,
        });
        depth.keep(Journal {
            frames: LAST,
            copied: LAST,
        });
        assert!(!beside.is_long(), "a pass copied it whole");
        assert!(beside.reached_last(), "it reached the last bound before");
        assert!(!beside.reached_last(), "told once");
    }

    /// A store waits a second at the most for a pass, and from 80,000 frames on without a bound.
    #[test]
    fn a_store_waits_for_a_pass_for_a_second_at_the_most_below_its_last_bound() {
        let (_home, store) = opened("checkpoint-bounds");
        let checkpoints = &store.checkpoints;
        assert_eq!(
            (checkpoints.hold, checkpoints.cap, checkpoints.last_bound),
            (Duration::from_secs(1), 40_000, 80_000)
        );
        assert_eq!(checkpoints.bounds, Bounds::STORE);
        store.close().expect("the store closes");
    }

    use core::cell::{Cell, RefCell};
    use core::ffi::c_int;
    use core::num::NonZeroUsize;
    use core::time::Duration;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::thread::{self, JoinHandle};

    use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use rusqlite::{OpenFlags, ffi};

    use super::{AFTER, Bounds, Journal, LIMIT};
    use crate::contract::{Entry, Position, Reader, Scope, Writer as _};
    use crate::log::writer::Log;
    use crate::sqlite::unsynced::layer::{Index, on_the_index};
    use crate::sqlite::unsynced::through_the_layer;
    use crate::sqlite::{FILE, SqliteStore};

    /// How long a test waits for what another thread does, by the timeout of a channel or of a
    /// wait: far past what it takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// The bytes of the head of the file of the journal.
    const HEAD: u64 = 32;

    /// The bytes of the head of each frame of the journal, before its page.
    const FRAME_HEAD: u64 = 24;

    /// The draw that makes the id of a store of these tests.
    fn made() -> Draw {
        draw(
            &SimulatedClock::new(Timestamp::MIN),
            &SeededEntropy::new(33),
        )
        .expect("a seeded source never fails")
    }

    /// A new store of a test, which syncs nothing, in a home of the kit.
    fn opened(word: &str) -> (Home, SqliteStore) {
        let home = Home::new(word).expect("a home of the kit");
        let store = SqliteStore::open_for_a_test(home.folder(), made())
            .unwrap_or_else(|error| panic!("a new store opens: {error}"))
            .store;
        (home, store)
    }

    /// The text of the end of the run `n`, an event of its own.
    fn ended(n: u32) -> String {
        let id = format!("019af81b-6c00-7707-8707-0707{n:08x}");
        format!(
            r#"{{"id":"{id}","at":"2026-12-07T10:00:00.000Z","node":"019af81b-6c00-7707-8707-070707070700","source":"hook","run":"{id}","kind":"run.ended","version":1,"data":{{"outcome":"closed"}}}}"#
        )
    }

    /// What the journal of a store holds now.
    fn journal(store: &SqliteStore) -> Journal {
        Journal::of(&store.connection)
            .expect("the journal reads")
            .expect("SQLite says what the journal holds")
    }

    /// Appends the event `n` in a group of its own, and gives what the journal holds after it.
    fn appended(store: &mut SqliteStore, n: u32) -> Journal {
        store
            .append(vec![ended(n)])
            .unwrap_or_else(|error| panic!("the event {n} is appended: {error}"));
        journal(store)
    }

    /// The bytes of a frame of the journal of a store: its page and the head of the frame.
    fn frame(store: &SqliteStore) -> u64 {
        let page: u32 = store
            .connection
            .query_row("PRAGMA page_size", [], |row| row.get(0))
            .expect("the size of a page reads");
        u64::from(page) + FRAME_HEAD
    }

    /// The length of the file of the journal of a home, 0 where there is none.
    fn journal_file(home: &Home) -> u64 {
        std::fs::metadata(home.folder().join(format!("{FILE}-wal"))).map_or(0, |file| file.len())
    }

    /// What a stream of appends did to the journal: the most frames that it held after a group,
    /// the most frames that one group wrote, and how often the journal started again.
    #[derive(Default, Debug)]
    struct Seen {
        before: Journal,
        longest: u32,
        one: u32,
        starts: u32,
    }

    impl Seen {
        /// Takes what the journal holds after a group.
        fn after(&mut self, journal: Journal) {
            if journal.frames > self.before.frames {
                self.one = self.one.max(journal.frames - self.before.frames);
            } else {
                self.starts += 1;
                self.one = self.one.max(journal.frames);
            }
            self.longest = self.longest.max(journal.frames);
            self.before = journal;
        }
    }

    /// Holds every pass of the checkpointer of a store inside the pass until the sender that this
    /// gives is dropped, and gives the receiver that hears of each pass that the hold took.
    fn held(store: &SqliteStore) -> (Sender<()>, Receiver<()>) {
        let (entered, enters) = channel();
        let (release, released) = channel::<()>();
        let released = Mutex::new(released);
        store.checkpoints.hold(move || {
            let _ = entered.send(());
            if let Ok(released) = released.lock() {
                // A message that never comes: the hold ends once the test drops its sender.
                let _ = released.recv();
            }
        });
        (release, enters)
    }

    /// Every event of a store, in the order of their positions, as the texts that came.
    fn every_text(reader: &dyn Reader) -> Vec<String> {
        let mut texts = Vec::new();
        let mut after: Option<Position> = None;
        loop {
            let page = reader
                .read(
                    &Scope::All,
                    after.as_ref(),
                    NonZeroUsize::new(512).expect("not 0"),
                )
                .unwrap_or_else(|error| panic!("the store reads: {error:?}"));
            for entry in page.entries {
                match entry {
                    Entry::Event(stored) => texts.push(stored.text.get().to_owned()),
                    Entry::Left { id, .. } => panic!("a read of every event gave a notice of {id}"),
                }
            }
            if !page.more {
                return texts;
            }
            after = page.until;
        }
    }

    /// D33.3 of B14: where the writer pauses after a group, the checkpointer copies the journal
    /// whole once it passed its bound, and the next group starts it again, so the journal never
    /// holds more than its bound and a group. Each pause is a wait of the test for the
    /// checkpointer to settle, so that the order of the two threads is the test's.
    #[test]
    fn the_checkpointer_keeps_the_journal_within_its_bound_where_the_writer_pauses() {
        let (home, mut store) = opened("checkpoint-pauses");
        let bounds = Bounds {
            after: 32,
            most: u32::MAX,
        };
        store.checkpoints.bound(bounds);
        let mut seen = Seen::default();
        for n in 0..600 {
            seen.after(appended(&mut store, n));
            store.checkpoints.settled(WAIT);
        }
        assert!(
            store.checkpoints.passes() >= 10 && seen.starts >= 10,
            "the checkpointer copied the journal and it started again many times: {} passes, {seen:?}",
            store.checkpoints.passes()
        );
        assert!(
            seen.longest < bounds.after + seen.one,
            "the journal holds less than its bound of {} frames and a group of {}: {seen:?}",
            bounds.after,
            seen.one
        );
        let most = u64::from(bounds.after + seen.one) * frame(&store) + HEAD;
        assert!(
            journal_file(&home) <= most,
            "the file of the journal is {} bytes, at most {most}",
            journal_file(&home)
        );
        store.close().expect("the store closes");
    }

    /// D33.3 of B14: where no checkpointer runs, as where its thread does not start, the writer copies
    /// the rest itself from its bound `most`, so beside a stream of groups that never pauses the
    /// journal and its file never hold more than that bound and a group.
    #[test]
    fn a_store_without_a_checkpointer_holds_the_journal_within_its_bound() {
        let (home, mut store) = opened("checkpoint-stream");
        let bounds = Bounds {
            after: 32,
            most: 128,
        };
        store.checkpoints.bound(bounds);
        store.checkpoints.alone();
        let mut seen = Seen::default();
        for n in 0..3_000 {
            seen.after(appended(&mut store, n));
        }
        assert_eq!(store.checkpoints.passes(), 0, "no checkpointer ran");
        assert!(
            seen.starts >= 10,
            "the writer copied the journal and it started again many times: {seen:?}"
        );
        assert!(
            seen.longest < bounds.most + seen.one,
            "the journal holds less than its bound of {} frames and a group of {}: {seen:?}",
            bounds.most,
            seen.one
        );
        let most = u64::from(bounds.most + seen.one) * frame(&store) + HEAD;
        assert!(
            journal_file(&home) <= most,
            "the file of the journal is {} bytes, at most {most}",
            journal_file(&home)
        );
        store.close().expect("the store closes");
    }

    /// D33.3 of B14: no commit waits for a checkpoint. The writer commits on a thread of its own
    /// and says what the journal holds after each group, and the checkpointer, once it is woken,
    /// is held inside its pass. Past the 1,000 frames at which SQLite would copy the journal inside
    /// a commit, the journal grows with every group and nothing of it is copied, so no commit ran
    /// a checkpoint, and every group is answered within the wait, so none waited for the one that
    /// is held. Let go, the checkpointer copies the journal whole, and the next group starts it
    /// again.
    #[test]
    fn a_commit_never_waits_for_a_checkpoint() {
        /// The groups that commit, each of one event.
        const GROUPS: u32 = 1_200;
        let (_home, mut store) = opened("checkpoint-no-wait");
        let bounds = Bounds {
            after: 32,
            most: u32::MAX,
        };
        store.checkpoints.bound(bounds);
        let (release, enters) = held(&store);
        let (said, says) = channel();
        let writing = thread::spawn(move || {
            for n in 0..GROUPS {
                if said.send(appended(&mut store, n)).is_err() {
                    break;
                }
            }
            store
        });
        let mut before = Journal::default();
        let mut woken = false;
        for n in 0..GROUPS {
            let journal = says.recv_timeout(WAIT).unwrap_or_else(|_| {
                panic!("the group of the event {n} is answered within {WAIT:?}, beside a held checkpoint")
            });
            assert!(
                journal.frames > before.frames && journal.copied == 0,
                "no commit copies the journal or starts it again: after the event {n} it holds {journal:?}, and before it {before:?}"
            );
            if !woken && journal.frames >= bounds.after {
                enters
                    .recv_timeout(WAIT)
                    .expect("the checkpointer was woken, and held inside its pass");
                woken = true;
            }
            before = journal;
        }
        let mut store = writing.join().expect("the writer's thread ends");
        assert!(
            woken && before.frames > AFTER && store.checkpoints.passing(),
            "the groups beside the held checkpoint passed {AFTER} frames of the journal: {before:?}"
        );
        drop(release);
        store.checkpoints.settled(WAIT);
        let copied = journal(&store);
        assert_eq!(
            copied.copied, copied.frames,
            "the checkpointer copied the journal whole once it was let go: {copied:?}"
        );
        let again = appended(&mut store, GROUPS);
        assert!(
            again.frames < bounds.after,
            "the next group started the journal again: {again:?}"
        );
        store.close().expect("the store closes");
    }

    /// D33.3 of B14: the writer wakes the checkpointer once for each [`Bounds::after`] frames that
    /// the journal grew by, and not after every group, since each pass syncs the journal. The
    /// checkpointer is held inside its first pass, so that nothing is copied and the journal only
    /// grows: a thousand groups wake it no more often than once for each bound of frames.
    #[test]
    fn the_writer_wakes_the_checkpointer_once_for_each_bound_of_frames() {
        let (_home, mut store) = opened("checkpoint-wakes");
        let bounds = Bounds {
            after: 32,
            most: u32::MAX,
        };
        store.checkpoints.bound(bounds);
        let (release, enters) = held(&store);
        let mut last = Journal::default();
        for n in 0..1_000 {
            last = appended(&mut store, n);
        }
        enters
            .recv_timeout(WAIT)
            .expect("the checkpointer was woken, and held inside its pass");
        let wakes = store.checkpoints.wakes();
        assert!(
            wakes >= 2 && wakes <= u64::from(last.frames / bounds.after),
            "a thousand groups that wrote {} frames woke the checkpointer {wakes} times, once for each {} frames at the most",
            last.frames,
            bounds.after
        );
        drop(release);
        store.close().expect("the store closes");
    }

    /// D33.3 of B14: what bounds the journal while a read stays open is the end of the read. No
    /// checkpoint copies past the read, and the journal does not start again under it, so it grows
    /// past both bounds and its file to twice [`LIMIT`], and the read still sees the store as it
    /// stood. Once the read ends, the next group copies the journal whole, and the one after
    /// starts it again and cuts its file back to [`LIMIT`] bytes.
    #[test]
    fn a_read_held_open_holds_the_journal_until_it_ends() {
        let (home, mut store) = opened("checkpoint-read-held");
        let bounds = Bounds {
            after: 32,
            most: 128,
        };
        store.checkpoints.bound(bounds);
        store.checkpoints.holds(WAIT);
        for n in 0..4 {
            appended(&mut store, n);
        }
        let pinned = store.pinned().expect("a pinned reader opens");
        let limit = u64::try_from(LIMIT).expect("a length");
        let mut n = 4;
        while journal_file(&home) <= 2 * limit {
            appended(&mut store, n);
            store.checkpoints.settled(WAIT);
            n += 1;
            assert!(
                n < 100_000,
                "the file of the journal grows to twice {LIMIT} bytes"
            );
        }
        let long = journal(&store);
        assert!(
            long.frames > bounds.most && long.copied < long.frames,
            "while the read is open the journal grows past its bounds, and is not copied whole: {long:?}"
        );
        assert_eq!(
            pinned.counts().expect("the pinned reader reads").held,
            4,
            "the read sees the store as it stood"
        );
        drop(pinned);
        let copied = appended(&mut store, n);
        assert_eq!(
            copied.copied, copied.frames,
            "once the read ended, the writer copied the journal whole after the next group: {copied:?}"
        );
        let again = appended(&mut store, n + 1);
        assert!(
            again.frames < bounds.after,
            "the group after it started the journal again: {again:?}"
        );
        assert!(
            journal_file(&home) <= limit,
            "the file of the journal is cut back to {LIMIT} bytes: {}",
            journal_file(&home)
        );
        store.close().expect("the store closes");
    }

    /// A connection of the test that holds the lock of the writer of a store, as a connection that
    /// reads beside the writer holds it where it found the head of the index torn, or as another
    /// program holds it.
    fn holding(store: &SqliteStore) -> rusqlite::Connection {
        let other = rusqlite::Connection::open(store.file()).expect("a second connection opens");
        other
            .busy_timeout(Duration::ZERO)
            .expect("the second connection waits for no lock");
        other
            .execute_batch("BEGIN IMMEDIATE")
            .expect("the second connection takes the lock of the writer");
        other
    }

    /// A group that begins while another connection holds the lock of the writer for a moment
    /// takes the lock again and commits (# The lock of the writer for a moment), whatever the
    /// connection that holds it. The connection of the test holds the lock until the writer first
    /// meets it, and lets it go then.
    #[test]
    fn a_group_takes_again_a_lock_that_another_connection_holds_for_a_moment() {
        let (_home, mut store) = opened("checkpoint-moment");
        let other = RefCell::new(Some(holding(&store)));
        let met = Rc::new(Cell::new(0_i32));
        let meetings = Rc::clone(&met);
        let meeting = super::meeting(move || {
            meetings.set(meetings.get() + 1);
            if let Some(other) = other.borrow_mut().take() {
                other
                    .execute_batch("COMMIT")
                    .expect("the second connection lets the lock go");
            }
        });
        let done = store.append(vec![ended(1)]);
        drop(meeting);
        done.unwrap_or_else(|error| panic!("the group commits once the lock is free: {error}"));
        assert_eq!(
            met.get(),
            1,
            "the writer met the lock once, and took it at the next try"
        );
        assert_eq!(
            Reader::counts(&store).expect("the counts read").held,
            1,
            "the store holds the event of the group"
        );
    }

    /// A lock that another connection holds for longer than the tries refuses the group after
    /// [`super::TRIES`] tries again, at once: the tries count, and no try waits for real time. A
    /// writer that tries without an end is not left to hang: the connection of the test lets the
    /// lock go at twice the tries, and the group that then commits fails the test.
    #[test]
    fn a_lock_held_past_the_tries_refuses_the_group() {
        let (_home, mut store) = opened("checkpoint-held");
        let other = RefCell::new(Some(holding(&store)));
        let met = Rc::new(Cell::new(0_i32));
        let meetings = Rc::clone(&met);
        let meeting = super::meeting(move || {
            meetings.set(meetings.get() + 1);
            if meetings.get() > 2 * super::TRIES {
                drop(other.borrow_mut().take());
            }
        });
        let done = store.append(vec![ended(1)]);
        drop(meeting);
        let Err(error) = done else {
            panic!(
                "a group is refused while another connection holds the lock of the writer, and it \
                 committed after {} meetings",
                met.get()
            );
        };
        assert!(
            error.to_string().contains("database is locked"),
            "the group is refused as SQLite refuses it: {error}"
        );
        assert_eq!(
            met.get(),
            super::TRIES + 1,
            "the writer met the lock once and {} times again",
            super::TRIES
        );
    }

    /// The slot of the lock of the writer in the index of the journal, `WAL_WRITE_LOCK` of SQLite.
    const WRITER: c_int = 0;

    /// The flags of a lock of slots of the index that excludes every other connection.
    const TAKE: c_int = ffi::SQLITE_SHM_LOCK | ffi::SQLITE_SHM_EXCLUSIVE;

    /// The flags of the end of such a lock.
    const LET_GO: c_int = ffi::SQLITE_SHM_UNLOCK | ffi::SQLITE_SHM_EXCLUSIVE;

    /// A connection that reads the journal beside the writer: a reader of the store, which only
    /// reads, or the checkpointer, which runs a passive checkpoint. Each reads the head of the
    /// index of the journal first.
    #[derive(Clone, Copy, Debug)]
    enum Beside {
        Reader,
        Checkpointer,
    }

    impl Beside {
        /// A connection of this kind to a database file, set up as the store sets it up, and
        /// opened through the layer of the tests, which shows what it does on the index.
        fn open(self, file: &Path) -> rusqlite::Connection {
            let flags = match self {
                Self::Reader => OpenFlags::SQLITE_OPEN_READ_ONLY,
                Self::Checkpointer => OpenFlags::SQLITE_OPEN_READ_WRITE,
            } | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let connection = through_the_layer(file, flags);
            if let Self::Checkpointer = self {
                connection
                    .execute_batch("PRAGMA synchronous = OFF; PRAGMA wal_autocheckpoint = 0;")
                    .expect("the connection of the checkpointer is set up");
            }
            connection
        }

        /// What it does beside the writer: a read, or a pass of the checkpointer.
        fn run(self, connection: &rusqlite::Connection) -> rusqlite::Result<()> {
            match self {
                Self::Reader => connection
                    .query_row("SELECT count(*) FROM sqlite_schema", [], |row| {
                        row.get::<_, i64>(0)
                    })
                    .map(drop),
                Self::Checkpointer => Journal::copied_by(connection).map(drop),
            }
        }
    }

    /// What the connection beside the writer did, as the layer showed it.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Step {
        /// It read the first copy of the head of the index, and waits at the barrier before the
        /// second.
        Read,
        /// It took the lock of the writer, and waits holding it.
        Took,
        /// It let the lock of the writer go.
        LetGo,
    }

    /// Runs a connection of the kind `beside` to a database file on a thread of its own. It runs
    /// once, which maps the index, and then again, held by the layer where it first passes a
    /// barrier and where it first took the lock of the writer, each time until `go` tells it to go
    /// on. It tells `steps` each of its steps.
    fn beside(
        beside: Beside,
        file: PathBuf,
        steps: Sender<Step>,
        go: Receiver<()>,
    ) -> JoinHandle<rusqlite::Result<()>> {
        thread::spawn(move || {
            let connection = beside.open(&file);
            beside.run(&connection)?;
            let (mut read, mut took) = (false, false);
            let _watching = on_the_index(move |index| {
                let step = match index {
                    Index::Barrier if !read => {
                        read = true;
                        Step::Read
                    }
                    Index::Locks {
                        offset: WRITER,
                        n: 1,
                        flags: TAKE,
                        gave: ffi::SQLITE_OK,
                    } if !took => {
                        took = true;
                        Step::Took
                    }
                    Index::Locks {
                        offset: WRITER,
                        n: 1,
                        flags: LET_GO,
                        ..
                    } => {
                        let _ = steps.send(Step::LetGo);
                        return;
                    }
                    _ => return,
                };
                let _ = steps.send(step);
                let _ = go.recv_timeout(WAIT);
            });
            beside.run(&connection)
        })
    }

    /// The cause of the lock for a moment, made to happen at will by the layer of the tests: a
    /// connection of the kind `kind` beside the writer reads the first copy of the head of the
    /// index of the journal, a group commits and writes the head, and the connection reads the
    /// second copy, finds the head torn, and takes the lock of the writer to read it again (# The
    /// lock of the writer for a moment). The writer's next group meets that lock, takes it once the
    /// connection let it go, and commits. A writer that waits for no lock has that group refused.
    fn torn(kind: Beside) {
        let word = format!("checkpoint-torn-{kind:?}").to_lowercase();
        let (_home, mut store) = opened(&word);
        // Neither the store's own checkpointer nor a copy by the writer comes between.
        store.checkpoints.bound(Bounds {
            after: u32::MAX,
            most: u32::MAX,
        });
        appended(&mut store, 1);
        let (told, steps) = channel();
        let (go, held) = channel();
        let other = beside(kind, store.file().to_owned(), told, held);
        assert_eq!(
            steps.recv_timeout(WAIT),
            Ok(Step::Read),
            "{kind:?}: the connection read the first copy of the head"
        );
        appended(&mut store, 2);
        go.send(()).expect("the connection waits at the barrier");
        assert_eq!(
            steps.recv_timeout(WAIT),
            Ok(Step::Took),
            "{kind:?}: the connection found the head torn, and took the lock of the writer"
        );
        let go = Rc::new(RefCell::new(Some(go)));
        let steps = Rc::new(steps);
        let met = Rc::new(Cell::new(0_i32));
        let let_go = Rc::new(Cell::new(None));
        let meeting = super::meeting({
            let (go, steps, met, let_go) = (
                Rc::clone(&go),
                Rc::clone(&steps),
                Rc::clone(&met),
                Rc::clone(&let_go),
            );
            move || {
                met.set(met.get() + 1);
                if let Some(go) = go.borrow_mut().take() {
                    let _ = go.send(());
                    // The connection reads the head again and lets the lock go, in a moment:
                    // the writer's next try comes after it.
                    let_go.set(Some(steps.recv_timeout(WAIT)));
                }
            }
        });
        let done = store.append(vec![ended(3)]);
        drop(meeting);
        // A writer that did not meet the lock left the connection holding it: it goes on now.
        if let Some(go) = go.borrow_mut().take() {
            let _ = go.send(());
        }
        let ran = other.join().expect("the thread of the connection ends");
        done.unwrap_or_else(|error| {
            panic!("{kind:?}: the group commits once the connection let the lock go: {error}")
        });
        ran.unwrap_or_else(|error| panic!("{kind:?}: the connection ran beside: {error}"));
        assert_eq!(
            (met.get(), let_go.get()),
            (1, Some(Ok(Step::LetGo))),
            "{kind:?}: the writer met the lock once, and took it once the connection let it go"
        );
        assert_eq!(
            Reader::counts(&store).expect("the counts read").held,
            3,
            "{kind:?}: the store holds the three events"
        );
    }

    /// A group takes the lock of the writer that a reader took where it read the head of the index
    /// torn (`torn`).
    #[test]
    fn a_group_takes_the_lock_of_a_reader_that_read_a_torn_head() {
        torn(Beside::Reader);
    }

    /// A group takes the lock of the writer that the checkpointer took where it read the head of
    /// the index torn at the start of a pass (`torn`).
    #[test]
    fn a_group_takes_the_lock_of_the_checkpointer_that_read_a_torn_head() {
        torn(Beside::Checkpointer);
    }

    /// D33.3 of B14: a store whose journal the checkpointer and the writer copied many times, with
    /// many jobs in flight as the daemon writes, holds every event once it is closed and opened
    /// again, in order. The close stopped the checkpointer and closed its connection before the
    /// writer's, which copied the journal whole: no journal and no index of it is left beside the
    /// file. A drop of a store without a close leaves none either.
    #[test]
    fn a_store_closed_and_opened_again_holds_every_event() {
        /// The events appended before the close.
        const EVENTS: u32 = 3_000;
        let (home, mut store) = opened("checkpoint-reopened");
        store.checkpoints.bound(Bounds {
            after: 32,
            most: 128,
        });
        store.checkpoints.holds(WAIT);
        let (log, running) =
            Log::start(store, NonZeroUsize::new(64).expect("not 0")).expect("the writer starts");
        let (answer, answers) = channel();
        for n in 0..EVENTS {
            let answer = answer.clone();
            log.run(
                move |store: &mut SqliteStore| store.append(vec![ended(n)]),
                move |done| {
                    let _ = answer.send(done.map_err(|error| error.to_string()));
                },
            )
            .expect("the writer runs");
        }
        for n in 0..EVENTS {
            answers
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| panic!("the append {n} is answered within {WAIT:?}"))
                .unwrap_or_else(|error| panic!("an append is held: {error}"));
        }
        store = running.stop().expect("the writer gives the store back");
        store.checkpoints.settled(WAIT);
        assert!(
            store.checkpoints.passes() > 0,
            "the checkpointer copied the journal"
        );
        store.close().expect("the store closes");
        let left = |home: &Home| -> Vec<String> {
            ["-wal", "-shm"]
                .into_iter()
                .map(|ending| format!("{FILE}{ending}"))
                .filter(|name| home.folder().join(name).exists())
                .collect()
        };
        assert!(
            left(&home).is_empty(),
            "the close leaves no journal and no index of it: {:?}",
            left(&home)
        );
        let expected: Vec<String> = (0..EVENTS).map(ended).collect();
        let mut store = SqliteStore::open_for_a_test(home.folder(), made())
            .unwrap_or_else(|error| panic!("the store opens again: {error}"))
            .store;
        assert!(
            every_text(&store) == expected,
            "the store opened again holds every event, in order"
        );
        store.checkpoints.bound(Bounds {
            after: 32,
            most: 128,
        });
        store.checkpoints.holds(WAIT);
        for n in EVENTS..EVENTS + 500 {
            appended(&mut store, n);
        }
        drop(store);
        assert!(
            left(&home).is_empty(),
            "a drop leaves no journal and no index of it: {:?}",
            left(&home)
        );
        let store = SqliteStore::open_for_a_test(home.folder(), made())
            .unwrap_or_else(|error| panic!("the store opens after a drop: {error}"))
            .store;
        let expected: Vec<String> = (0..EVENTS + 500).map(ended).collect();
        assert!(
            every_text(&store) == expected,
            "the store opened after a drop holds every event, in order"
        );
        store.close().expect("the store closes");
    }
}
