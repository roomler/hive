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
//!   seconds of a thousand hooks a second. From [`MOST`] frames on, the writer copies the rest
//!   itself after a group, once the callers of the group are answered, and the next group starts
//!   the journal again. The checkpointer is not woken then, so that the writer finds the lock of
//!   the checkpoint free. Where a pass still holds it, SQLite refuses the writer's checkpoint at
//!   once, and where the checkpointer syncs the file, the writer does not copy (# A sync of the
//!   file): it tries again after its next group. So only a stream of commits that never pauses
//!   waits for a checkpoint, once every [`MOST`] frames, for the frames since the last pass and the
//!   pages that they changed. The daemon at the rate of a node pauses long before.
//! - **The bound of the journal.** The bound is in time, and a cap in frames stands behind it. Past
//!   [`MOST`] frames the writer copies after the first group at whose end no checkpoint of a pass
//!   and no sync of the file of the checkpointer runs, and it wakes the checkpointer no more, so at
//!   the most the pass that runs, one pass that was wanted before, and their syncs of the file come
//!   before its copy. The journal holds [`MOST`] frames and what the groups add in that time, which
//!   is that of the disk: in the bench of the store on Windows, with no cap, it reached 51,207
//!   frames, about 200 MiB, where a sync of the file took 1,296 ms, and under WSL 11,011 frames.
//!   From [`CAP`] frames on, the writer waits for them instead (# The cap of the journal).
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
//! copies what the read lets it copy, which costs nothing once that is done, and past [`CAP`] it
//! waits for a pass that runs before each such copy. Each call of a reader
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
//! It runs at once with neither the writer's own copy nor the syncer's sync of the journal. The
//! writer's own copy syncs the same file, and its sync would wait for the pages that the
//! checkpointer's has on their way to the disk, with the next job of the queue behind it: so the
//! writer copies nothing while the checkpointer syncs the file, and tries again after its next
//! group, as SQLite refuses its copy while a pass holds the lock of the checkpoint. And the
//! syncer's sync of the journal and the checkpointer's sync of the file wait for each other: a disk
//! that one of them keeps busy makes the other as slow, and on Windows a slow sync of the journal
//! holds the commits beside it (`syncer`, # A commit beside a sync). In the bench of the store on
//! Windows with 2 clients, in eight runs of each, the syncer's longest sync of a run was 836 ms at
//! the median with the two at once, 579 ms with them apart, and 405 ms where the checkpointer
//! synced no file: apart, the syncer's sync is shorter than at once, and not as short as with no
//! sync of the file.
//!
//! The checkpointer takes the lock of the syncs, which the syncer holds through its sync, before
//! its lock of the file, which the writer's copy tries, and lets them go after its sync. Below the
//! cap the writer only tries its lock and waits for neither, and at the cap it waits for the pass
//! that runs, with no lock of SQLite held, as its group is committed (# The cap of the journal); the
//! syncer holds the lock of the syncs alone and waits for neither of the two; and the checkpointer
//! holds no lock of SQLite while it waits, as its checkpoint ended. So no wait closes a circle, and
//! no thread waits for one that waits for it. While the checkpointer waits for a sync of the syncer
//! it holds nothing that the writer tries, so the writer copies at its most all the same.
//!
//! # The cap of the journal
//!
//! From [`CAP`] frames on, the writer copies the rest of the journal itself after every group and
//! waits for its copy, as it did before the checkpointer synced the file: it waits for the pass of
//! the checkpointer that runs, with its sync of the file and that sync's wait for a sync of the
//! syncer, lets no other pass begin until its copy ends, and copies, so that SQLite refuses no part
//! of the copy. Where no read holds the journal, the copy is whole and the next group starts the
//! journal again, so the journal never holds more than [`CAP`] frames and a group. The end of the
//! thread of the checkpointer, however it ends, leaves no pass running, so that the writer never
//! waits for a pass of a thread that panicked inside it.
//!
//! The cap is a backstop, fitted to the bench of the store so that it bites rarely. On Windows, with
//! no cap, the journal passed 40,000 frames in 2 of 16 runs of three simulated days of the change,
//! at 46,001 and 51,207 frames with 16 clients, and in 1 of 16 where the checkpointer synced the
//! file beside the syncer's sync, at 40,186 frames with 2. The streams of the bench wrote 21,000 to
//! 48,000 frames a second, so the frames from [`MOST`] to [`CAP`] are 0.6 to 1.4 s of a disk that
//! holds back the writer's copy. In six later runs with the cap the journal held at the most 11,122
//! frames, and the cap bit in none. Where it bites, the hooks behind the writer wait for the rest
//! of the pass: with a cap of 11,000 frames, which the bench set so that it bit, the writer waited
//! up to 1,349 ms there, beside a sync of the file of 1,445 ms, and the slowest hook of that run
//! took 1,355 ms.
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
//! A start after a crash reads the whole journal, and the writer's first group after it copies all
//! of it again: what a checkpoint copied is known only to the index of the journal, which the
//! opening makes anew. In the bench of the store, with a journal at the cap, 157 MiB beside a
//! database of 24 MiB, the opening with its check took 147 to 155 ms on Windows and 71 to 91 ms
//! under WSL, the first hook was answered within 1 ms, and the writer's first copy took 75 to
//! 111 ms on Windows in 5 of 6 rounds and 1,313 ms in one, and 36 to 38 ms under WSL: far within
//! the 15 s that `hive daemon start` waits for the daemon to answer.

use core::fmt;
use core::time::Duration;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread::JoinHandle;

use rusqlite::{Connection, OpenFlags};

/// The frames of the journal from which the checkpointer copies it: the length at which SQLite
/// would copy it inside a commit, about 4 MiB of pages of 4 KiB.
pub(super) const AFTER: u32 = 1_000;

/// The frames of the journal from which the writer copies the rest itself: ten times [`AFTER`],
/// about 40 MiB of pages of 4 KiB.
pub(super) const MOST: u32 = 10 * AFTER;

/// The frames of the journal from which the writer waits for its own copy: four times [`MOST`],
/// about 160 MiB of frames of pages of 4 KiB. Past it the writer waits for a pass of the
/// checkpointer that runs, with its sync of the file, and copies the rest itself before its next
/// group (# The cap of the journal).
pub(super) const CAP: u32 = 4 * MOST;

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

/// The frames of the journal from which it is copied: by the checkpointer from `after`, and by the
/// writer from `most`. A test gives smaller ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Bounds {
    /// The frames from which the writer wakes the checkpointer.
    pub(super) after: u32,
    /// The frames from which the writer copies the rest itself.
    pub(super) most: u32,
}

impl Bounds {
    /// The bounds of every store but a test's.
    pub(super) const STORE: Self = Self {
        after: AFTER,
        most: MOST,
    };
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
    /// The frames of the journal from which the writer waits for its own copy, [`CAP`] but for a
    /// test.
    cap: u32,
    /// What the checkpointer and the writer share.
    shared: Arc<Shared>,
    /// The lock that the syncer holds through its sync of the journal, and the checkpointer through
    /// its sync of the file, so that the two never run at once (# A sync of the file).
    flushes: Arc<Mutex<()>>,
    /// The thread of the checkpointer, once it started.
    thread: Option<JoinHandle<()>>,
    /// Whether the thread was started, or its start tried and failed: a store whose checkpointer
    /// did not start keeps its journal to [`Bounds::most`] by the writer alone.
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
    /// What a test runs at each step of the writer at the cap ([`AtCap`]).
    #[cfg(test)]
    at_cap: Option<Arc<dyn Fn(AtCap) + Send + Sync>>,
}

/// A step of the writer at the cap, which a test hears, in this order for each copy at the cap.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AtCap {
    /// The writer came to the cap after a group, where a pass of the checkpointer ran or not.
    Came {
        /// Whether a pass ran then.
        passing: bool,
    },
    /// The writer waits for the pass that runs, with no lock of SQLite held: told once for each
    /// copy at the cap, before its first wait.
    Waits,
    /// The writer copies the rest of the journal, and lets no pass begin until its copy ends.
    Copies {
        /// Whether a pass runs as the copy begins, which a writer that waits for it never finds.
        passing: bool,
    },
}

/// What the writer did after a group, which a test reads.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct After {
    /// The frames that the journal held after the group.
    pub(super) frames: u32,
    /// Whether the writer ran its own copy after the group, which SQLite refuses while a pass runs.
    pub(super) copied: bool,
    /// Whether the writer came to the cap after the group, where it waits for a pass that runs
    /// before its copy.
    pub(super) capped: bool,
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
    /// Held while the database file is synced outside SQLite's lock of the checkpoint: by the
    /// checkpointer through its sync of the file after a pass, which waits for it, and by the
    /// writer through its own copy below the cap, which never waits for it and copies after a
    /// later group instead (# A sync of the file). At the cap the writer takes no such lock: it
    /// waits for the pass that runs, its sync of the file with it (# The cap of the journal).
    file: Mutex<()>,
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
    /// Whether a pass runs.
    passing: bool,
    /// The writer copies the journal at the cap: no pass begins meanwhile.
    copying: bool,
    /// The passes that ended.
    passes: u64,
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
            bounds: Bounds::STORE,
            cap: CAP,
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
            at_cap: None,
        }
    }

    /// What the writer does after a group, once the callers of the group are answered, on its
    /// connection with no transaction open: it reads the journal, wakes the checkpointer each time
    /// that the journal grew by [`Bounds::after`] frames since the last wake and a part of it is
    /// not copied, and copies the rest itself where it passed [`Bounds::most`]. It copies nothing
    /// while the checkpointer syncs the file, and tries again after its next group. An error of
    /// either is no error of the group, which is done: the journal holds what it wrote, and the
    /// next group reads the journal again.
    pub(super) fn after_group(&mut self, connection: &Connection) {
        let Ok(Some(journal)) = Journal::of(connection) else {
            return;
        };
        if journal.frames < self.last {
            // The journal started again.
            self.woke = 0;
        }
        self.last = journal.frames;
        #[cfg(test)]
        self.afters.push(After {
            frames: journal.frames,
            copied: false,
            capped: false,
            passes: self.shared.lock().passes,
            wakes: self.wakes,
        });
        if !journal.behind() {
            self.woke = 0;
            return;
        }
        if journal.frames >= self.cap {
            // Past the cap the writer waits for its copy (# The cap of the journal).
            #[cfg(test)]
            let span = super::bench::span();
            self.hold_off();
            #[cfg(test)]
            {
                super::bench::noted(super::bench::Noted::CapWait, span, journal.frames);
                if let Some(after) = self.afters.last_mut() {
                    after.capped = true;
                }
            }
            self.copy(connection, journal);
            self.let_pass();
        } else if journal.frames >= self.bounds.most {
            // A copy beside the checkpointer's sync of the file would wait for it in its own sync.
            let shared = Arc::clone(&self.shared);
            let _file = match shared.file.try_lock() {
                Ok(file) => file,
                Err(TryLockError::Poisoned(file)) => file.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            };
            self.copy(connection, journal);
        } else if journal.frames.saturating_sub(self.woke) >= self.bounds.after {
            self.woke = journal.frames;
            self.wake();
        }
    }

    /// The writer's own copy of the rest of the journal, which held `journal` after the group: a
    /// passive checkpoint on its connection, which SQLite refuses at once while a pass runs.
    #[cfg_attr(
        not(test),
        expect(unused_variables, reason = "the journal before the copy is a test's")
    )]
    fn copy(&mut self, connection: &Connection, journal: Journal) {
        #[cfg(test)]
        let span = super::bench::span();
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

    /// Waits for the pass of the checkpointer that runs, with its sync of the file, and lets no
    /// other begin until [`Self::let_pass`], so that the writer's copy at the cap waits for them
    /// and SQLite refuses no part of it (# The cap of the journal). A pass that waits for a sync of
    /// the syncer holds the writer that long too; the syncer waits for neither.
    fn hold_off(&self) {
        let state = self.shared.lock();
        #[cfg(test)]
        let mut first = {
            self.told(AtCap::Came {
                passing: state.passing,
            });
            true
        };
        let mut state = self
            .shared
            .changed
            .wait_while(state, |state| {
                #[cfg(test)]
                if state.passing && core::mem::take(&mut first) {
                    self.told(AtCap::Waits);
                }
                state.passing
            })
            .unwrap_or_else(PoisonError::into_inner);
        state.copying = true;
        #[cfg(test)]
        self.told(AtCap::Copies {
            passing: state.passing,
        });
    }

    /// Lets the checkpointer begin a pass again, once the writer's copy at the cap ended.
    fn let_pass(&self) {
        self.shared.lock().copying = false;
        self.shared.changed.notify_all();
    }

    /// Turns off the sync of the checkpoints, for a test whose writer syncs nothing either. It
    /// holds for a checkpointer that starts after it.
    #[cfg(test)]
    pub(super) fn sync_off(&mut self) {
        self.synced = false;
    }

    /// Wakes the checkpointer, and starts it the first time. It never waits: the lock of the state
    /// is held by the checkpointer only to read and set the state, never through a pass.
    fn wake(&mut self) {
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
                Arc::clone(&self.flushes),
            )
            .ok();
        }
        if self.thread.is_none() {
            return;
        }
        self.shared.lock().wanted = true;
        self.shared.changed.notify_all();
    }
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
    flushes: Arc<Mutex<()>>,
) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("hive-store-checkpoint".to_owned())
        .spawn(move || work(&file, synced, &shared, &flushes))
}

/// The loop of the checkpointer: a pass after each wake, until the store closes. Its connection
/// opens at its first pass, on this thread, and closes as the thread ends. A connection that does
/// not open is opened again at the next pass; a pass that fails leaves the journal to the next one,
/// and to the writer from [`Bounds::most`].
fn work(file: &Path, synced: bool, shared: &Shared, flushes: &Mutex<()>) {
    let _ended = Ended(shared);
    let mut connection: Option<Connection> = None;
    loop {
        {
            let mut state = shared.lock();
            // While the writer copies at the cap, a pass that is wanted waits for its end.
            while (!state.wanted || state.copying) && !state.stop {
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if state.stop {
                break;
            }
            state.wanted = false;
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
        if let Some(open) = &connection {
            // The bench runs the checkpoints as main ran them, with no sync of the file.
            #[cfg(test)]
            let synced = synced && !shared.lock().no_file_sync;
            pass(open, synced, &shared.file, flushes);
        }
        let mut state = shared.lock();
        state.passing = false;
        state.passes += 1;
        drop(state);
        shared.changed.notify_all();
    }
}

/// What the end of the thread of the checkpointer leaves: no pass runs, however it ended. A thread
/// that panicked inside a pass would otherwise hold the writer at the cap for good.
struct Ended<'a>(&'a Shared);

impl Drop for Ended<'_> {
    fn drop(&mut self) {
        self.0.lock().passing = false;
        self.0.changed.notify_all();
    }
}

/// One pass of the checkpointer on its connection: a passive checkpoint, and where it copied a part
/// of the journal and not all of it, a sync of the database file, which SQLite runs only after a
/// checkpoint that copied the journal whole. The sync takes the lock of the syncs, `flushes`, so
/// that the syncer does not sync the journal meanwhile, and then `syncing`, so that the writer
/// copies nothing meanwhile. A sync that fails leaves the pages that it did not put on the disk to
/// the next sync of the file, SQLite's before the journal starts again among them, which says the
/// failure where the file lost them (# A sync of the file).
fn pass(connection: &Connection, synced: bool, syncing: &Mutex<()>, flushes: &Mutex<()>) {
    let before = Journal::of(connection).ok().flatten();
    #[cfg(test)]
    let span = super::bench::span();
    let after = Journal::copied_by(connection).ok().flatten();
    #[cfg(test)]
    super::bench::noted(
        super::bench::Noted::Pass,
        span,
        after.map_or(0, |journal| journal.frames),
    );
    let Some(after) = after else {
        return;
    };
    // A pass says the journal as it stood when the pass began, which it copied whole; the journal
    // as it stands now says whether a commit came before the pass's end, so that SQLite did not
    // sync the file.
    let now = Journal::of(connection).ok().flatten();
    if before.is_some_and(|before| after.copied <= before.copied) {
        return;
    }
    point!(JournalCopied);
    if !synced || now.is_none_or(|now| !now.behind()) {
        return;
    }
    let apart = flushes.lock().unwrap_or_else(PoisonError::into_inner);
    let held = syncing.lock().unwrap_or_else(PoisonError::into_inner);
    #[cfg(test)]
    let span = super::bench::span();
    let synced = file::sync(connection);
    drop((held, apart));
    if synced.is_ok() {
        point!(FileSynced);
    }
    #[cfg(test)]
    super::bench::noted(super::bench::Noted::FileSync, span, after.copied);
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

    /// Sets the frames of the journal from which the writer waits for its own copy.
    pub(super) fn cap(&mut self, cap: u32) {
        self.cap = cap;
    }

    /// Runs `at_cap` at each step of the writer at the cap ([`AtCap`]), on its thread and under the
    /// lock of the state, so that it must not wait: as the writer comes to the cap, as it waits for
    /// the pass that runs, and as it copies.
    pub(super) fn at_cap(&mut self, at_cap: impl Fn(AtCap) + Send + Sync + 'static) {
        self.at_cap = Some(Arc::new(at_cap));
    }

    /// Runs what the test set to run at a step of the writer at the cap.
    fn told(&self, at: AtCap) {
        if let Some(at_cap) = &self.at_cap {
            at_cap(at);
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

    /// Waits until no pass is wanted and none runs, within `wait`, a bound far past what a pass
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

/// Waits until no pass of the checkpointer is wanted and none runs, within `wait`, and fails the
/// test past it.
#[cfg(test)]
fn settled(shared: &Shared, wait: Duration) {
    let state = shared.lock();
    let (state, waited) = shared
        .changed
        .wait_timeout_while(state, wait, |state| state.wanted || state.passing)
        .unwrap_or_else(PoisonError::into_inner);
    assert!(
        !waited.timed_out(),
        "the checkpointer settles within {wait:?}: a pass is wanted ({}) or runs ({})",
        state.wanted,
        state.passing
    );
}

#[cfg(test)]
mod tests {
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

    /// D33.3 of B14: beside a stream of groups that never pauses, a pass never copies the journal
    /// whole, which the test stands for by holding the checkpointer inside its first pass for the
    /// whole stream. The writer copies the rest itself from its bound `most`, so the journal and
    /// its file never hold more than that bound and a group.
    #[test]
    fn a_stream_that_never_pauses_holds_the_journal_within_its_bound() {
        let (home, mut store) = opened("checkpoint-stream");
        let bounds = Bounds {
            after: 32,
            most: 128,
        };
        store.checkpoints.bound(bounds);
        let (release, enters) = held(&store);
        let mut seen = Seen::default();
        for n in 0..3_000 {
            seen.after(appended(&mut store, n));
        }
        enters
            .recv_timeout(WAIT)
            .expect("the checkpointer was woken, and held inside its pass");
        assert!(
            store.checkpoints.passing() && store.checkpoints.passes() == 0,
            "the checkpointer was inside its first pass for the whole stream"
        );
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
        drop(release);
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
