//! The event store on SQLite: the file `hive.db` in the home, its write-ahead journal beside it,
//! and the bodies under `blobs/`. It holds the contract of `crate::contract` and passes its suite.
//!
//! # One writer, and readers of their own
//!
//! [`SqliteStore`] is the one writer. It holds the one connection that writes, and the writer
//! thread of `crate::log::writer` owns it, so that no task of tokio waits on a disk. A reader,
//! [`SqliteReader`], reads on a connection of its own that only reads: at its first call it takes
//! one that the store kept, or opens one. Each of its calls is one transaction of reading, so it
//! sees the store as it stood when the call began. At its drop the store keeps its connection for
//! the readers to come, four at the most, where no transaction and no statement is open on it.
//! The writer is a reader as well, of its own view: a job on the writer thread reads what the jobs
//! before it in the same group wrote, before the group commits.
//!
//! # Durable when answered, and synced behind
//!
//! The journal is the journal of write-ahead (`journal_mode=WAL`). A job says what it asks
//! before it is answered ([`Durability`]): that what it wrote is written, or that it is synced. A
//! group whose jobs ask only that commits under `synchronous=NORMAL`: the commit writes its frames
//! to the journal through the system and syncs nothing, so a crash of the process loses nothing of
//! it, and the syncer of the store syncs the journal behind it (`syncer`). A group with a job that
//! asks for a sync commits under `synchronous=FULL`: the commit returns once the system says that
//! the journal is on the disk, and on macOS `fullfsync=ON` asks the drive to say so too. The store
//! says how far it is synced ([`Syncs`]), and from a sync that failed on it commits every group
//! under `FULL`. Every connection that may copy the journal into the file, the checkpointer's and
//! the one of a check, syncs as the writer's does, from the one place that names the flags of the
//! drive (`flushed`). A caller is answered after the commit of its group returned, never before. A
//! commit that fails is answered with its error, and the journal may hold it all the same: the next
//! opening then recovers it, with the files of its bodies, which the store keeps until then
//! (`SqliteStore::commit_group`). The writer takes every
//! job that waits when it starts a group, so a busy store commits many jobs at once and an idle
//! one commits each at once, and no timer gathers them. No call of the store sleeps or sets a
//! timer of its own: a move onto a name waits only by the pause that its caller gives (`moving`).
//! Every connection of the store but the writer's waits for no lock (`busy_timeout` 0). The
//! writer's connection takes again, a bounded number of times, a lock that another connection
//! holds for a moment (below). The tries are counted, not timed, and their time is the
//! scheduler's: under a millisecond on an idle processor and up to about a second under heavy
//! load. So a call of the writer can wait that long on another program that holds the lock,
//! before it is refused. Each opening reads the whole file and runs `quick_check`
//! before it writes anything, and makes a new file of one that SQLite calls damaged (`anew`).
//!
//! No commit copies the journal into the file: a checkpointer of the store does that beside the
//! writer, on a connection and a thread of its own, and syncs the file where SQLite does not, and
//! the writer waits for it, for a bounded time, only where a stream of commits never pauses for it
//! (`checkpoint`). A connection that reads the journal beside the writer, the checkpointer's, a
//! reader's or one of another program, takes the lock of the writer for a moment where it reads
//! the head of the index of the journal while a commit writes it, so the writer's connection
//! takes such a lock again, from its opening on.
//!
//! # One writer for as long as it lives
//!
//! The writer holds an exclusive lock of the system on a file beside the database, `hive.db.lock`
//! ([`LOCK`]), from the first thing that its opening does to its drop. The opening takes it
//! without a wait, so a second opening of the same file is refused at once with
//! [`OpenError::Busy`], whether the first writer is idle or inside a group, and before it sweeps a
//! part of a body, copies the file, migrates it or writes anything. The lock ends with the store,
//! or with its process, so a writer that was killed leaves no lock behind: the file of the lock
//! may stay, and holds nothing. The store lets the lock go by name at its close or its drop, and
//! does not wait for its handle to close: on Linux and macOS a child that another thread of the
//! process forks holds a copy of the handle until it runs its program, and the lock would stay
//! with that copy. A reader, on a connection of its own, takes no lock. This lock
//! guards the file of the store; the daemon's lock of its home (block B14) stays the guard of the
//! home as a whole.
//!
//! # SQLite in the binary
//!
//! SQLite is compiled into the binary from the source that `libsqlite3-sys` holds, the feature
//! `bundled` of `rusqlite`, so the three systems run one version of it. No other crate of the
//! workspace names SQLite: what another crate needs of the database, this module gives in the
//! terms of the contract.

/// Marks a point of the kill test (`points`) in the code of the store. It is compiled in the tests
/// of this crate alone: in the binary it is nothing.
macro_rules! point {
    ($point:ident) => {
        #[cfg(test)]
        $crate::sqlite::points::reached($crate::sqlite::points::Point::$point)
    };
}

pub mod anew;
pub mod backup;
pub mod local;
pub mod moving;
pub mod rollup;
pub mod schema;
mod seek;
pub mod syncer;

mod ahead;
mod append;
#[cfg(test)]
mod bench;
mod bodies;
mod checkpoint;
pub mod damaged;
mod folded;
pub mod indexes;
#[cfg(test)]
mod kill;
pub(crate) mod owed;
#[cfg(test)]
pub(crate) mod points;
mod read;
mod reread;
#[cfg(test)]
mod soak;
#[cfg(test)]
mod suite;
#[cfg(test)]
pub(crate) mod unsynced;

use core::fmt;
use core::num::NonZeroUsize;
use core::str::FromStr;
use core::time::Duration;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use hive_core::body::BodyRef;
use hive_core::clock::Draw;
use hive_core::event::{KindName, ReadEvent};
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, OpenFlags, params};
use serde_json::Value;
use serde_json::value::RawValue;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use crate::blobs::Files;
use crate::contract::{
    Appended, BlobError, Blobs, Claim, Counts, Difference, Earlier, KindOrFamily, Page, Passed,
    Position, ReadError, Reader, Scope, Store, StoreError, StoreId, Stored, Writer,
};
pub use ahead::LogAhead;
pub use checkpoint::Depth;
use damaged::DamagedRows;
use indexes::{Accepted, Hidden, Index};
use local::{NotLocal, Roots};
use reread::{Again, Held, Now};
use rollup::{NotRolled, RollUp, RolledUp};
use schema::{Migration, NotTaken};
pub use syncer::{Durability, Syncs};

/// The name of the database file in the home.
pub const FILE: &str = "hive.db";

/// The name of the file beside the database on which the writer holds its lock.
pub const LOCK: &str = "hive.db.lock";

/// The most connections of readers that a store keeps for the readers to come ([`Idle`]).
const IDLE: usize = 4;

/// The connections of readers that were let go, each one that may wait ([`keepable`]), which the
/// next reader of the store takes before it opens one: on a disk that the system scans as a file
/// is opened, each opening of a connection after a change costs milliseconds, and a read on an
/// open one does not.
type Idle = Arc<Mutex<Vec<Connection>>>;

/// The one writer of a store on SQLite, which is also the reader of its own view.
#[derive(Debug)]
pub struct SqliteStore {
    id: StoreId,
    file: PathBuf,
    blobs: Files,
    /// The group of the writer thread that is open, where one is: an append is then a savepoint
    /// inside it, and otherwise a transaction of its own.
    group: Option<Group>,
    /// The checkpoints of the journal, and the checkpointer once it started. Its drop stops the
    /// checkpointer and closes its connection before the connection that writes closes.
    checkpoints: checkpoint::Checkpoints,
    /// The syncer of the journal, once it started. Its drop ends it and closes its handle of the
    /// journal before the connection that writes closes.
    syncer: syncer::Syncer,
    /// The setting `synchronous` of the connection that writes, which a group sets as its jobs ask.
    level: Level,
    /// The connections of readers that were let go. They drop before the connection that writes,
    /// so that it is the last to close, and the close of the store takes them first.
    idle: Idle,
    /// The rows of the log that do not read, as the store and its readers met them.
    damaged: DamagedRows,
    /// The connection that writes, opened with `SQLITE_OPEN_READ_WRITE`.
    connection: Connection,
    /// The file of the lock of the writer, locked for the life of the store. It is the last field,
    /// so that a drop lets the lock go after the connection is closed.
    lock: WriterLock,
}

/// A group of jobs of the writer thread, inside one transaction.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Group {
    /// The jobs that ran in it.
    jobs: u32,
    /// How many bodies waited on the list of the blob store when the group began: those that the
    /// group puts or removes come after them ([`Files::leave_to_the_sweep`]).
    waiting: usize,
    /// What its jobs ask before they are answered: a sync, or that what they wrote is written.
    durability: Durability,
    /// Whether its commit syncs the journal, where the group changed a row.
    syncs: bool,
    /// The rows that the connection had changed when the group began: a commit of a group that
    /// changed none returns at once, and writes and syncs nothing.
    changes: u64,
}

/// The setting `synchronous` of the connection that writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    /// Nothing is synced: the store of a test that holds what the store keeps and not the disk.
    Off,
    /// A commit syncs nothing, and a checkpoint syncs the journal and the file.
    Normal,
    /// A commit syncs the journal before it returns.
    Full,
}

/// A reader of a store on SQLite, on a connection of its own: one that a reader of the store let
/// go, or one opened at its first call. Its drop gives the connection back to the store, where the
/// store is still open, its last call did not fail, and no transaction and no statement that is
/// not done is open on it.
#[derive(Debug)]
pub struct SqliteReader {
    id: StoreId,
    file: PathBuf,
    /// The connection, opened with `SQLITE_OPEN_READ_ONLY` or taken from the store at the first
    /// call, and opened again at the call after one that failed.
    connection: Mutex<Option<Connection>>,
    /// The connections that the store keeps for its readers.
    idle: Weak<Mutex<Vec<Connection>>>,
    /// The rows of the log that do not read, which the readers of a store note in one place.
    damaged: DamagedRows,
}

impl SqliteReader {
    /// Another reader of the same store, on a connection of its own.
    fn another(&self) -> Self {
        Self {
            id: self.id,
            file: self.file.clone(),
            connection: Mutex::new(None),
            idle: Weak::clone(&self.idle),
            damaged: self.damaged.clone(),
        }
    }

    /// A connection that the store keeps, where it keeps one.
    fn kept(&self) -> Option<Connection> {
        let idle = self.idle.upgrade()?;
        let mut idle = idle.lock().ok()?;
        idle.pop()
    }
}

impl Drop for SqliteReader {
    fn drop(&mut self) {
        let Some(connection) = self.connection.get_mut().ok().and_then(Option::take) else {
            return;
        };
        if !keepable(&connection) {
            return;
        }
        if let Some(idle) = self.idle.upgrade()
            && let Ok(mut idle) = idle.lock()
            && idle.len() < IDLE
        {
            idle.push(connection);
        }
    }
}

/// Whether a connection that a reader lets go may wait for the next reader: it is in no
/// transaction, and no statement on it was stepped and is not done. Either holds the state of the
/// store that it read, so that the next reader would miss what the writer committed since: such a
/// connection closes instead.
fn keepable(connection: &Connection) -> bool {
    connection.is_autocommit() && !connection.is_busy()
}

/// A reader that holds one transaction of reading from its making to its drop, so that every call
/// sees the store as it stood at one change. A rebuild of every projection reads through one, and
/// no event comes again in it.
#[derive(Debug)]
pub struct Pinned {
    id: StoreId,
    /// The connection, with `BEGIN` run and the snapshot taken by a first read.
    connection: Mutex<Connection>,
    /// The rows of the log that do not read, as for a [`SqliteReader`].
    damaged: DamagedRows,
}

/// A store that was opened, with what the opening did.
#[derive(Debug)]
pub struct Opened {
    /// The store.
    pub store: SqliteStore,
    /// Whether the file was made by this opening: it held no table before.
    pub made: bool,
    /// The migrations that ran on a file that an earlier build made, where any did. A file that
    /// this opening made runs every migration and is no migration of an earlier file.
    pub migrated: Option<Migrated>,
    /// What the opening read again, where a build before read other kinds.
    pub reread: Reread,
    /// The check that ran because the last writer did not stop cleanly, where it ran. The one problem that it may hold
    /// is that an index of the events has another number of entries than the table has rows ([`indexes`]).
    pub checked: Option<backup::Integrity>,
    /// What the opening did to a file that SQLite calls damaged: it made a new one of what reads ([`anew`]).
    pub renewed: Option<anew::Renewed>,
    /// Why this opening made no new file of one that SQLite calls damaged, and goes on with the file as it is.
    pub left: Option<Left>,
}

/// A damaged file that an opening left in its place.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Left {
    /// What SQLite finds wrong with it.
    pub problems: Vec<String>,
    /// Why no new file was made.
    pub why: String,
    /// Whether that is a reason of the moment, as a disk without room, so that the next start tries again.
    pub for_now: bool,
}

/// What an opening found of a store before it wrote anything into its file.
struct Look {
    found: Found,
    /// The migrations that the file lacks.
    missing: &'static [Migration],
    /// The check after a stop that was not clean, and the indexes whose number of entries differs.
    checked: Option<(backup::Integrity, Vec<Index>)>,
}

impl Look {
    /// Looks at the file of a store, and gives nothing where there is none yet.
    fn at(
        file: &Path,
        migrations: &'static [Migration],
        whole: bool,
    ) -> Result<Option<Self>, OpenError> {
        match std::fs::metadata(file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            _ => {}
        }
        // On Linux and on macOS the locks of SQLite go with the first handle on the file that this process closes. So the file is
        // read before SQLite has it.
        let through = whole.then(|| anew::pages::read_through(file));
        let connection = looking(file).map_err(|error| opening(file, error))?;
        let look = Self::on(&connection, file, migrations, through, false);
        point!(AnewLooked);
        look
    }

    /// The look on a connection that the caller has. After a clean stop it looks at the whole file only where the caller read
    /// `through` it, and else at the last change of each table alone. The mark of a clean stop is missing while a daemon
    /// `runs`, which makes it as it stops.
    fn on(
        connection: &Connection,
        file: &Path,
        migrations: &'static [Migration],
        through: Option<io::Result<()>>,
        runs: bool,
    ) -> Result<Option<Self>, OpenError> {
        let found = Found::of(connection).map_err(|error| opening(file, error))?;
        if found.tables == 0 {
            return Ok(None);
        }
        if found.application != schema::APPLICATION_ID {
            return Err(OpenError::NotHive(file.to_owned()));
        }
        let Ok(version) = u32::try_from(found.version) else {
            return Err(OpenError::NotHive(file.to_owned()));
        };
        let missing = schema::missing_of(migrations, version).map_err(OpenError::Schema)?;
        let (_, clean) = store_row(connection, file)?;
        let clean = clean || runs;
        let checked = match through {
            None if clean => {
                torn(connection, file, version, false)?;
                None
            }
            through => {
                let does_read = through.is_none_or(|through| through.is_ok());
                looked(connection, file, version, clean, does_read)?
            }
        };
        Ok(Some(Self {
            found,
            missing,
            checked,
        }))
    }
}

/// Asks a file that is to become a store for whatever an opening asks of one, and gives what the look at it found. After that
/// no opening meets anything in its rows for the first time. The migrations that it lacks run, and its events are read again
/// where another build read them last, as the opening does both, and all of that is undone.
fn would_open(file: &Path, migrations: &'static [Migration]) -> Result<Look, OpenError> {
    let none = || OpenError::NotHive(file.to_owned());
    let look = Look::at(file, migrations, true)?.ok_or_else(none)?;
    let failed = |error| opening(file, error);
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(file, flags).map_err(failed)?;
    // A stop leaves no journal of this beside the file, which SQLite would take for that of the next one of the name.
    connection
        .execute_batch("PRAGMA journal_mode = MEMORY; PRAGMA foreign_keys = ON; BEGIN IMMEDIATE")
        .map_err(failed)?;
    read::last(&connection).map_err(OpenError::Store)?;
    migrate(&connection, look.missing)?;
    if !is_read_as(&connection, kinds()).map_err(OpenError::Store)? {
        let means = reread::Means::here();
        reread_of(&connection, &connection, kinds(), read_held, means).map_err(failed)?;
    }
    connection.execute(OPENED, []).map_err(failed)?;
    bodies::owed(&connection).map_err(failed)?;
    damaged::older(&connection).map_err(failed)?;
    connection.execute_batch("ROLLBACK").map_err(failed)?;
    connection.close().map_err(|(_, error)| failed(error))?;
    Ok(look)
}

/// Takes the mark of a clean stop from a store that is opened.
const OPENED: &str = "UPDATE store SET clean = 0 WHERE one = 1";

/// A connection for a look at a file that may be damaged. It writes nothing, and a journal that a stop left stays beside the
/// file as it is, also at the close (`backup::leaving`): the two are the damaged store together. It may write all the same, as SQLite
/// asks the rules of the schema (`CHECK`) only on such a connection.
fn looking(file: &Path) -> rusqlite::Result<Connection> {
    let leaves = backup::leaving(file) == OpenFlags::SQLITE_OPEN_READ_ONLY;
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut connection = Connection::open_with_flags(file, flags)?;
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, leaves)?;
    checkpoint::tries_again(&mut connection)?;
    connection.execute_batch("PRAGMA query_only = ON")?;
    Ok(connection)
}

/// The connection that writes, set up as the store needs it.
fn writing(file: &Path, care: Care) -> Result<Connection, OpenError> {
    let failed = |error| opening(file, error);
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut connection = Connection::open_with_flags(file, flags).map_err(failed)?;
    // rusqlite waits five seconds for a lock by default, which would be a wait for real time:
    // the writer takes again at once a lock that another connection holds for a moment
    // (`checkpoint`), and a lock held for longer refuses the call after a bounded number of
    // tries.
    checkpoint::tries_again(&mut connection).map_err(failed)?;
    set_up(&connection, file, care.synced)?;
    Ok(connection)
}

/// What an opening does for the place and the disk, beside what it does for the file. Every build
/// that is not a test opens with [`Care::ALL`], and only a test build has a way to leave a part
/// out.
#[derive(Clone, Copy, Debug)]
struct Care {
    /// Whether the place of the folder is judged ([`local::judge`]).
    judged: bool,
    /// Whether the commits and the files of the bodies are synced to the disk.
    synced: bool,
    /// Whether the file is looked at whole also where its last writer stopped cleanly, and a new one is made of one
    /// that SQLite calls damaged ([`anew`]). Without it the opening refuses what it finds.
    renews: bool,
}

impl Care {
    /// The care of every opening of the daemon and of `hive db`: the place is judged, and every
    /// commit and every body is synced.
    const ALL: Self = Self {
        judged: true,
        synced: true,
        renews: true,
    };
}

/// The migrations that an opening ran.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Migrated {
    /// The version of the file before.
    pub from: u32,
    /// The version after.
    pub to: u32,
    /// The copy of the file before the migrations.
    pub copy: PathBuf,
    /// Whether the opening vacuumed the file after them, where they left a quarter of its pages
    /// free or more (`vacuum_freed`).
    pub vacuumed: bool,
}

/// What an opening read again, where the build that read the held events last read other kinds:
/// the events that this build reads and that one did not, the starts of runs that it reads by
/// whether their run holds their name, in the order of their positions (N5 on #4), and the events
/// that this build cannot read and that one did.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Reread {
    /// The events that this build reads and a build before did not.
    pub read: u64,
    /// The held starts of runs that this build reads whose run holds their name now.
    pub claimed: u64,
    /// The held starts of runs that this build reads under a name that another run holds: the
    /// count of contested starts of the store from now on.
    pub contested: u64,
    /// The events that this build cannot read and a build before read: a later build, whose
    /// kinds this build does not know all of.
    pub unread: u64,
}

/// Why a store was not opened.
#[derive(Debug)]
#[non_exhaustive]
pub enum OpenError {
    /// The file would lie on a network share or in a synced folder.
    NotLocal(NotLocal),
    /// The schema of the file is not taken: a newer Hive wrote it.
    Schema(NotTaken),
    /// The file is no store of Hive: no database, or a database whose application id is another
    /// and which holds tables.
    NotHive(PathBuf),
    /// The file is damaged: what the check found.
    Damaged {
        /// The file.
        file: PathBuf,
        /// What the check found.
        problems: Vec<String>,
    },
    /// Another writer holds the file: a store that is open on it, in this process or another,
    /// whose lock beside the file ([`LOCK`]) refuses a second opening at once, or a program that
    /// holds the lock of SQLite's writer.
    Busy(PathBuf),
    /// The folder or the file cannot be made or read.
    Io(io::Error),
    /// The store cannot be read or written.
    Store(StoreError),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotLocal(why) => why.fmt(f),
            Self::Schema(why) => why.fmt(f),
            Self::NotHive(file) => write!(f, "{} is no database of Hive", file.display()),
            Self::Damaged { file, problems } => write!(
                f,
                "{} is damaged: {}. Restore a backup (`hive db backup` writes one), or move the file away to start again",
                file.display(),
                problems.join("; ")
            ),
            Self::Busy(file) => write!(
                f,
                "another program writes {}: is a daemon of this home running?",
                file.display()
            ),
            Self::Io(error) => error.fmt(f),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for OpenError {}

impl SqliteStore {
    /// Opens the store of a home, `<home>/hive.db` and `<home>/blobs/`, and makes it where it is
    /// missing, with an id of its own from `made`. The opening judges the place of the folder
    /// ([`local::judge`]), refuses a file of another program or of a newer Hive, looks at the whole file, runs
    /// the migrations that the file lacks after a copy of it, and reads the held events again where the build
    /// that read them last read other kinds.
    ///
    /// It makes a new file of what reads of one that SQLite calls damaged, and keeps the old one beside it
    /// ([`anew`], [`Opened::renewed`]). That a count of an index differs is no such damage ([`Opened::checked`]).
    /// Where the disk does not give the file, where another program holds it, or where no new one can be made,
    /// the opening refuses it. It does so before it writes to it, so a file that it refuses is left as it was.
    ///
    /// `pause` is what the store does between two tries of a move onto a name that another
    /// program holds ([`moving`]): of the copy before a migration, and of every put of the store's
    /// life. The store never waits on its own: the daemon and `hive db` give a pause that waits on
    /// the timer of the daemon's sources, and a test gives one that waits for nothing.
    pub fn open(
        home: &Path,
        made: Draw,
        roots: &Roots,
        pause: moving::Pause,
    ) -> Result<Opened, OpenError> {
        Self::open_telling(home, made, roots, pause, &|| ())
    }

    /// [`SqliteStore::open`], which runs `renews` once it begins to make a new file of a damaged one: that takes
    /// minutes where the store is large.
    pub fn open_telling(
        home: &Path,
        made: Draw,
        roots: &Roots,
        pause: moving::Pause,
        renews: &dyn Fn(),
    ) -> Result<Opened, OpenError> {
        let care = Care::ALL;
        Self::opened(home, made, roots, pause, schema::MIGRATIONS, care, renews)
    }

    /// [`SqliteStore::open`] for a test that holds what the store keeps, and neither the place nor
    /// the disk: it judges no place and syncs nothing, from the first statement on the file, so a
    /// commit and a put wait for no disk. It makes no new file of a damaged one either: it takes one that was
    /// closed cleanly as it is, so that a test sees what a store does whose file is damaged while it runs. Only a test
    /// build has it. The tests of the place and of the sync, the kill rounds and every test of an opening open as
    /// the daemon does.
    #[cfg(test)]
    pub(crate) fn open_for_a_test(home: &Path, made: Draw) -> Result<Opened, OpenError> {
        Self::open_with(
            home,
            made,
            &Roots::default(),
            moving::Pause::none(),
            schema::MIGRATIONS,
            Care {
                judged: false,
                synced: false,
                renews: false,
            },
        )
    }

    /// [`SqliteStore::open`] with a list of migrations and the care of the opening ([`Care`]), as a test gives them.
    #[cfg(test)]
    fn open_with(
        home: &Path,
        made: Draw,
        roots: &Roots,
        pause: moving::Pause,
        migrations: &'static [Migration],
        care: Care,
    ) -> Result<Opened, OpenError> {
        Self::opened(home, made, roots, pause, migrations, care, &|| ())
    }

    fn opened(
        home: &Path,
        made: Draw,
        roots: &Roots,
        pause: moving::Pause,
        migrations: &'static [Migration],
        care: Care,
        renews: &dyn Fn(),
    ) -> Result<Opened, OpenError> {
        std::fs::create_dir_all(home).map_err(OpenError::Io)?;
        if care.judged {
            local::judge(home, roots).map_err(OpenError::NotLocal)?;
        }
        let file = home.join(FILE);
        // Which folder the home is comes before all that may take long, so that the bodies are those of the
        // home whose database this opens, whatever stands at the path by then.
        let folder = crate::blobs::folder_at(home);
        // The lock comes before anything of the store is read or written.
        let lock = writer_lock(home, &file)?;
        let failed = |error| opening(&file, error);
        // The id of a new store, which says when this is.
        let id = StoreId::new(made);
        anew::goes_back(home, &file, &pause).map_err(OpenError::Io)?;
        // Nothing is written before the file was looked at, so a file that is refused stays as it was.
        let look = || Look::at(&file, migrations, care.renews);
        let looked = match look() {
            // What SQLite calls damaged is looked at once more, on a new connection.
            Err(OpenError::Damaged { .. }) if care.renews => {
                point!(AnewSeen);
                match look() {
                    Err(OpenError::Damaged { problems, .. }) => Err(problems),
                    again => Ok(again?),
                }
            }
            first => Ok(first?),
        };
        let (looked, renewed, left) = match looked {
            Ok(looked) => {
                anew::sweeps(home);
                (looked, None, None)
            }
            Err(problems) => {
                point!(AnewAgain);
                let made = || {
                    if let Some(refusal) = anew::Refusal::kept(&file, &problems, false) {
                        return Err(refusal);
                    }
                    renews();
                    let of = anew::Of {
                        home,
                        file: &file,
                        at: anew::made_at(id),
                        migrations,
                        pause: &pause,
                        synced: care.synced,
                    };
                    anew::made(&of, problems.clone())
                };
                match made() {
                    // The new file was looked at before it took the name: nothing is found in it for the first time from here on.
                    Ok((renewed, look)) => (Some(look), Some(renewed), None),
                    // The opening does with the file what it does without a new one.
                    Err(refusal) => {
                        let why = refusal.why.clone();
                        if let Err(error) = anew::gives_back(home, &file, &pause) {
                            let why = format!("{why}. And its names cannot be put back: {error}");
                            return Err(not_anew(&file, problems, why));
                        }
                        match Look::at(&file, migrations, false) {
                            Ok(look) => {
                                anew::goes_on(&file, &problems, &refusal);
                                let for_now = !refusal.is_of_the_file;
                                let left = Left {
                                    problems,
                                    why,
                                    for_now,
                                };
                                (look, None, Some(left))
                            }
                            Err(_) => return Err(not_anew(&file, problems, why)),
                        }
                    }
                }
            }
        };
        let connection = writing(&file, care)?;
        let new = looked.is_none();
        let (found, missing, checked) = match looked {
            None => (None, migrations, None),
            Some(look) => (Some(look.found), look.missing, look.checked),
        };
        let (checked, differ) = checked.unzip();
        let migrated = if new {
            immediate(&connection, &file, |connection| {
                connection
                    .pragma_update(None, "application_id", schema::APPLICATION_ID)
                    .map_err(failed)?;
                migrate(connection, migrations)?;
                connection
                    .execute(
                        "INSERT INTO store (one, id) VALUES (1, ?1)",
                        params![id.as_uuid().as_bytes()],
                    )
                    .map_err(failed)?;
                Ok(())
            })?;
            None
        } else {
            match missing.last() {
                None => None,
                Some(last) => {
                    let from = found.map_or(0, |found| found.version_number());
                    let state = read::last(&connection).map_err(OpenError::Store)?;
                    let copy = copy_name(home, from, state.0);
                    if !holds(&copy, state) {
                        copy_before(&connection, &file, &copy, &pause)?;
                    }
                    point!(Copied);
                    immediate(&connection, &file, |connection| {
                        migrate(connection, missing)
                    })?;
                    let vacuumed = vacuum_freed(&connection);
                    Some(Migrated {
                        from,
                        to: last.version,
                        copy,
                        vacuumed,
                    })
                }
            }
        };
        let reread = immediate(&connection, &file, |connection| {
            let reread = reread(connection, &file).map_err(OpenError::Store)?;
            connection.execute(OPENED, []).map_err(failed)?;
            point!(Reread);
            Ok(reread)
        })?;
        let (id, _) = store_row(&connection, &file)?;
        let damaged = DamagedRows::of(id);
        if checked.is_some() {
            damaged.is_after_a_crash();
        }
        for index in differ.into_iter().flatten() {
            damaged.stops(index);
        }
        let mut blobs = Files::new(home.join(crate::blobs::FOLDER), folder, pause, care.synced);
        if checked.is_some() {
            // The bodies that nobody synced before the stop are held to their hash, before the sweep,
            // which removes the file of each that did not hold.
            immediate(&connection, &file, |connection| {
                bodies::hold(connection, &mut blobs).map_err(failed)
            })?;
            // What a put or a removal that the stop cut left among the bodies goes, as far as the
            // system lets it go now: a file that it holds waits, and goes later. A sweep that
            // fails is owed, so that the close leaves the store marked as not stopped cleanly and
            // the next opening sweeps again. The opening goes on: a file that is left over is
            // waste and no damage.
            //
            // The opening that made the file of a damaged one sweeps nothing: one changed bit in the row of a body calls it
            // removed, and its file would go. What is left over then goes at the opening after the next such stop.
            if renewed.is_none() && bodies::sweep(&connection, &mut blobs).is_err() {
                blobs.owe_sweep();
            }
        }
        damaged.holds_older(damaged::older(&connection).map_err(failed)?);
        // The work of the opening is done, with the default ([`Temporary`]).
        Temporary::Memory.set(&connection).map_err(failed)?;
        let flushes = Arc::default();
        let mut syncer = syncer::Syncer::new(
            &file,
            care.synced,
            Arc::clone(&flushes),
            Arc::clone(blobs.unsynced()),
        );
        // A body that the opening could not sync may not be on the disk, and the store says so.
        if let Some(why) = blobs.unsynced().failure() {
            syncer.fail(format!("at the opening, {why}"));
        } else if !blobs.unsynced().nothing_waits() {
            syncer.opens_behind();
        }
        Ok(Opened {
            store: Self {
                id,
                blobs,
                checkpoints: checkpoint::Checkpoints::new(file.clone(), care.synced, flushes),
                syncer,
                level: match care.synced {
                    true => Level::Full,
                    false => Level::Off,
                },
                file,
                group: None,
                idle: Idle::default(),
                damaged,
                connection,
                lock,
            },
            made: new,
            migrated,
            reread,
            checked,
            renewed,
            left,
        })
    }

    /// The database file.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// The rows of the log that do not read, as this store and each of its readers met them since the
    /// opening ([`damaged`]). The handle goes on counting, also once the store is the writer thread's:
    /// after a read of the whole log, as the start of the daemon makes it, the count is that of the log.
    pub fn damaged_rows(&self) -> DamagedRows {
        self.damaged.clone()
    }

    /// A reader that sees the store as it stands now, for as long as it lives ([`Pinned`]). It
    /// sees what the writer committed, and nothing of a group that is open.
    pub fn pinned(&self) -> Result<Pinned, StoreError> {
        let connection = reading(&self.file)?;
        connection.execute_batch("BEGIN").map_err(StoreError::new)?;
        // The transaction takes its state of the store at its first read.
        read::last(&connection)?;
        Ok(Pinned {
            id: self.id,
            connection: Mutex::new(connection),
            damaged: self.damaged.clone(),
        })
    }

    /// A reader on a read-only connection of its own, opened now, so that an error of the file
    /// comes here and not at its first read: each live stream of a server reads on one, and a
    /// slow client holds no other reader back. Each of its calls reads one state of the store,
    /// as [`Store::reader`]'s do.
    pub fn open_reader(&self) -> Result<SqliteReader, StoreError> {
        let connection = reading(&self.file)?;
        // The first read takes the header of the file and the journal's index, which a
        // connection only opens at its first statement.
        read::last(&connection)?;
        Ok(SqliteReader {
            id: self.id,
            file: self.file.clone(),
            connection: Mutex::new(Some(connection)),
            idle: Arc::downgrade(&self.idle),
            damaged: self.damaged.clone(),
        })
    }

    /// A reader of the store that reads the log ahead of its caller, for a caller that takes the whole
    /// log while nobody writes to it, as the start of the daemon ([`LogAhead`]). What is written
    /// meanwhile comes with a later page or with the next read, as `more` says.
    pub fn log_ahead(&self) -> LogAhead {
        LogAhead::new(self.reader())
    }

    /// Makes each index of the events anew that is not that of the log, as a read of the whole log found
    /// ([`DamagedRows::indexes`]), in one transaction. From then on each read by one gives every event of the log,
    /// and none counts as lacking ([`indexes`]).
    ///
    /// Where anything else counts ([`DamagedRows::unknown`]), as a row that is damaged or an event that is lost, an index
    /// may be all that still names it, and nothing is written. So it is where the store took a change since that read,
    /// where the file would not be whole with the new index, and where SQLite fails, as on a full disk. The error says why.
    /// Reads by a kind, a run or a session go through the table then, and the ids that the index of the ids does not
    /// give are looked for once, so that no append takes an event that the store holds for a new one.
    ///
    /// It writes about as many bytes as the index holds, then calls `holding` and reads the whole file of the store,
    /// which takes the longest by far. Nobody else writes meanwhile, so the daemon asks for it at its start, before
    /// it takes anything.
    pub fn makes_indexes_anew(&mut self, holding: impl FnOnce()) -> Result<(), StoreError> {
        let differ: BTreeSet<Index> = self.damaged.indexes().into_iter().collect();
        if differ.is_empty() {
            return Ok(());
        }
        let made = self.makes_anew(&differ, &Accepted::default(), holding);
        if made.is_err() && differ.contains(&Index::Ids) {
            let of = read::Of {
                store: self.id,
                damaged: &self.damaged,
            };
            let Hidden { ids, twice } = one_read(&self.connection, |connection| {
                indexes::hidden(connection, of)
            })?;
            self.damaged.hides(ids);
            if let (Err(why), Some(first)) = (&made, twice.first()) {
                return Err(StoreError::new(format!(
                    "{why}. The log holds {} of the events twice, which no index of the ids can hold, the first of them is {first}",
                    twice.len()
                )));
            }
        }
        made
    }

    /// Makes each index of the events anew that is not that of the log, after a person was shown what keeps them from that,
    /// and `accepted` it: the indexes that do not agree with the log ([`DamagedRows::disagree`]), and the damaged rows and
    /// lost events ([`DamagedRows::rows`]).
    ///
    /// It reads the whole log once more and looks for all of it anew, but where the last such read is of the log as it stands,
    /// as at a start. Where something counts that is not among
    /// the `accepted`, as where one more index differs since, it writes nothing, and the error says why. So it does
    /// wherever else [`SqliteStore::makes_indexes_anew`] would write nothing. Where SQLite refuses a page of an index, it
    /// may refuse to free that page as well, and then each of them stays. The lost events that something named leave the log
    /// with it, so that nothing counts them any more. A damaged row counts as before.
    ///
    /// All of them are made in one transaction, as the file has to be whole after it, and it is not while one of them holds
    /// another number of entries than the table has rows. So nobody can ask for one of them alone.
    ///
    /// It takes the time of a read of the whole log, of the write of these indexes and of a read of the whole file, during
    /// which nothing else is written. It is a job of its own: in a group that wrote before it, it fails.
    pub fn makes_accepted_anew(
        &mut self,
        accepted: &Accepted,
        holding: impl FnOnce(),
    ) -> Result<(), StoreError> {
        if !self.damaged.read_to(read::last(&self.connection)?.0) {
            let ahead = self.log_ahead();
            let mut at = None;
            loop {
                let page = ahead.read(&Scope::All, at.as_ref(), AT_ONCE);
                let page = page.map_err(StoreError::new)?;
                if !page.more {
                    break;
                }
                at = page.until;
            }
        }
        let differ: BTreeSet<Index> = self.damaged.indexes().into_iter().collect();
        if differ.is_empty() {
            return Ok(());
        }
        self.makes_anew(&differ, accepted, holding)
    }

    /// Makes indexes anew that a read of the whole log found to be others than it gives, where no sign of a lost event is
    /// there but those that are `accepted`. Where the making fails, the damaged rows note that the indexes stay
    /// ([`DamagedRows::left_the_indexes`]).
    fn makes_anew(
        &mut self,
        indexes: &BTreeSet<Index>,
        accepted: &Accepted,
        holding: impl FnOnce(),
    ) -> Result<(), StoreError> {
        let log = (self.damaged.may_be_made_anew(accepted)).map_err(StoreError::new)?;
        if read::last(&self.connection)?.0 != log.last {
            return Err(StoreError::new(
                "the store took a change since the log was read",
            ));
        }
        let made = self.unit(
            |error| error,
            |connection, _| indexes::make(connection, indexes, &log, holding),
        );
        match made {
            Ok(made) => self.damaged.made_anew(&made, &log),
            Err(error) => {
                self.damaged.leaves_the_indexes();
                return Err(error);
            }
        }
        Ok(())
    }

    /// Turns off the sync of the commits of the connection that writes, so that a commit returns
    /// without waiting for the disk. It is for a test that opens a store as the daemon does and
    /// then holds what the store keeps and not the disk; a store that a test opens with
    /// [`SqliteStore::open_for_a_test`] syncs nothing already. Only a test build has it: every
    /// store that the daemon opens syncs each commit, as the opening sets it.
    #[cfg(test)]
    pub(crate) fn sync_off(&mut self) -> Result<(), StoreError> {
        self.checkpoints.sync_off();
        self.syncer.sync_off();
        self.connection
            .pragma_update(None, "synchronous", "OFF")
            .map_err(StoreError::new)?;
        self.level = Level::Off;
        Ok(())
    }

    /// How long the journal of the store is, for whoever asks: a clone stays with the caller once the
    /// store moves to the writer thread.
    pub fn depth(&self) -> Depth {
        self.checkpoints.depth()
    }

    /// How far the journal of the store is synced, for whoever asks: a clone stays with the caller
    /// once the store moves to the writer thread.
    pub fn syncs(&self) -> Syncs {
        self.syncer.syncs()
    }

    /// The number of the commit that the group that is open makes where it commits, counted from 1
    /// after the opening as [`Syncs::committed`] counts, where a group is open.
    #[cfg(test)]
    pub(crate) fn group_commit(&self) -> Option<u64> {
        self.group.map(|_| self.syncer.syncs().committed() + 1)
    }

    /// Runs `work` as one unit of writing, on the connection of the writer and the files of the
    /// bodies: inside the job of the group that is open, or in a group of its own, which commits
    /// before this returns. Where `work` fails, its caller keeps nothing of it: a unit in a group
    /// of its own is rolled back, and one inside a job leaves the job to the writer thread, which
    /// drops it. Where the commit of a group of its own fails, the store as it stands holds
    /// nothing of it, and the next opening may find it done ([`SqliteStore::commit_group`]). The
    /// error is the caller's: an error of the store becomes one by `stored`, such as a roll-up's
    /// refusal or an error of the blob store.
    fn unit<T, E>(
        &mut self,
        stored: fn(StoreError) -> E,
        work: impl FnOnce(&Connection, &mut Files) -> Result<T, E>,
    ) -> Result<T, E> {
        self.unit_as(Durability::Synced, stored, work)
    }

    /// Runs `work` as [`SqliteStore::unit`] does, and a group of its own commits as durable as
    /// `durability` asks. A commit that is only written stands after every commit before it in the
    /// journal, so a loss of power takes it before them. In a job, the group that is open says how
    /// durable its commit is.
    fn unit_as<T, E>(
        &mut self,
        durability: Durability,
        stored: fn(StoreError) -> E,
        work: impl FnOnce(&Connection, &mut Files) -> Result<T, E>,
    ) -> Result<T, E> {
        if self.group.is_some() {
            self.group_writes().map_err(stored)?;
            return work(&self.connection, &mut self.blobs);
        }
        self.begin_group(durability).map_err(stored)?;
        let done = match work(&self.connection, &mut self.blobs) {
            Ok(value) => self.commit_group().map(|()| value).map_err(stored),
            Err(error) => {
                self.rollback_group();
                Err(error)
            }
        };
        self.after_group();
        done
    }

    /// Stops the writer cleanly: the mark that the next opening needs no check, and a checkpoint
    /// that empties the journal. A group that is open is rolled back.
    pub fn close(self) -> Result<(), StoreError> {
        let Self {
            connection,
            mut blobs,
            lock,
            idle,
            checkpoints,
            syncer,
            damaged,
            ..
        } = self;
        // The checkpointer ends after the pass that it is in, and its connection and those that
        // readers let go close first, so that the writer's is the last: its checkpoint below then
        // finds the lock of the checkpoint free. The syncer ends once it is synced through the last
        // commit, or a sync failed, and closes its handle of the journal, which SQLite removes as
        // the writer's connection closes.
        drop(checkpoints);
        let syncs = syncer.syncs();
        drop(syncer);
        drop(idle);
        let is_whole = damaged.may_be_marked_clean();
        let closed = closed(connection, &mut blobs, syncs.failure().is_some(), is_whole);
        // The lock of the writer ends once its connection is closed, and not before.
        drop(lock);
        closed
    }

    /// Closes the store once the whole log was read, as the daemon does. After a stop that was not clean only what else
    /// is owed leaves it marked then.
    #[cfg(test)]
    fn close_read(self) -> Result<(), StoreError> {
        let ahead = self.log_ahead();
        let page = ahead.read(&Scope::All, None, NonZeroUsize::MAX);
        assert!(!page.expect("the log reads").more, "one page holds it");
        drop(ahead);
        self.close()
    }

    /// Rolls the steps of one turn up into one summary ([`rollup`]), in the job of the group that
    /// is open or in a group of its own. A roll-up that is refused writes nothing.
    pub fn roll_up(&mut self, roll: RollUp) -> Result<RolledUp, NotRolled> {
        let (store, damaged) = (self.id, self.damaged.clone());
        self.unit(NotRolled::Store, |connection, _| {
            savepoint(connection, "roll", |connection| {
                let of = read::Of {
                    store,
                    damaged: &damaged,
                };
                rollup::roll(connection, of, &roll)
            })
        })
    }

    /// Removes the body of a reference after its time, and gives whether there was one. The
    /// reference stays in the events that name it, and a later `get` of it is
    /// `BlobError::Removed`. The removal runs in the group that is open, or in a group of its
    /// own, and the file goes once it is committed: at once outside a group, and after the commit
    /// of the group inside one. Where the system holds the file then, it goes after a later
    /// commit, or at a later removal of the same body. Where the commit fails, the file stays
    /// until the next opening, which knows whether the removal lasted.
    ///
    /// Inside a group whose transaction SQLite rolled back, it is refused, and it marks nothing
    /// and removes no file (`SqliteStore::group_writes`). Inside a group that does not sync its
    /// commit, of jobs handed as [`Durability::Written`], it is refused as well: the file goes once
    /// the mark is committed, and a loss of power could take a mark that was not synced, and leave
    /// a reference whose file is gone.
    pub fn remove_body(&mut self, body: &BodyRef) -> Result<bool, BlobError> {
        if let Some(group) = self.group
            && group.durability == Durability::Written
        {
            return Err(BlobError::Store(StoreError::new(
                "a body is removed only in a job handed as synced, so that its file goes after its mark is on the disk",
            )));
        }
        self.unit(BlobError::Store, |connection, files| {
            bodies::remove(connection, files, body)
        })
    }

    /// Begins a group of the writer thread: `BEGIN IMMEDIATE`, which takes the lock of the writer
    /// at once, so that a second writer is refused here and not at a later write. Before it, it
    /// sets `synchronous` as the jobs of the group ask, which SQLite takes only between
    /// transactions: `NORMAL` where each asks only that what it writes be written, and `FULL` where
    /// one asks for a sync, or where a sync failed ([`syncer`]). It notes how many bodies wait on
    /// the list of the blob store, so that a commit that fails leaves to the sweep only those of the
    /// group ([`SqliteStore::commit_group`]).
    pub(crate) fn begin_group(&mut self, durability: Durability) -> Result<(), StoreError> {
        if self.group.is_some() || !self.connection.is_autocommit() {
            return Err(StoreError::new(
                "a group begins only where no group and no transaction is open",
            ));
        }
        let syncs = self.set_level(durability)?;
        self.connection
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(StoreError::new)?;
        self.blobs.later(!syncs);
        self.group = Some(Group {
            jobs: 0,
            waiting: self.blobs.waiting(),
            durability,
            syncs,
            changes: self.connection.total_changes(),
        });
        point!(GroupBegun);
        Ok(())
    }

    /// Sets `synchronous` for a group of jobs that ask `durability`, where it differs, and gives
    /// whether the commit of the group syncs the journal. A store that syncs nothing, which only a
    /// test opens, stays so, and its group counts as synced where its jobs ask for a sync. Once a sync
    /// failed no body is owed any more, and the files of those that wait for theirs are closed.
    fn set_level(&mut self, durability: Durability) -> Result<bool, StoreError> {
        if self.syncer.failed() {
            self.blobs.unsynced().closes();
        }
        let wanted = match (self.level, durability, self.syncer.failed()) {
            (Level::Off, ..) => return Ok(durability == Durability::Synced),
            (_, Durability::Written, false) => Level::Normal,
            _ => Level::Full,
        };
        if wanted != self.level {
            self.connection
                .execute_batch(match wanted {
                    Level::Normal => "PRAGMA synchronous = NORMAL",
                    Level::Off | Level::Full => "PRAGMA synchronous = FULL",
                })
                .map_err(StoreError::new)?;
            self.level = wanted;
        }
        Ok(wanted == Level::Full)
    }

    /// Marks the start of a job of the group: `SAVEPOINT job`. It refuses where the transaction
    /// of the group is no longer open: SQLite rolls a whole transaction back on some errors, such
    /// as `SQLITE_FULL` and `SQLITE_IOERR`, and a savepoint outside a transaction would begin one
    /// of its own, in which the job would be committed alone.
    pub(crate) fn mark_job(&mut self) -> Result<(), StoreError> {
        self.group_open()?;
        self.connection
            .execute_batch("SAVEPOINT job")
            .map_err(StoreError::new)?;
        if let Some(group) = &mut self.group {
            group.jobs += 1;
        }
        Ok(())
    }

    /// Keeps what the job wrote: `RELEASE job`. It refuses where the transaction of the group is
    /// no longer open.
    pub(crate) fn keep_job(&mut self) -> Result<(), StoreError> {
        self.group_open()?;
        self.connection
            .execute_batch("RELEASE job")
            .map_err(StoreError::new)
    }

    /// Drops what the job wrote: `ROLLBACK TO job` and `RELEASE job`. It refuses where the
    /// transaction of the group is no longer open.
    pub(crate) fn drop_job(&mut self) -> Result<(), StoreError> {
        self.group_open()?;
        self.connection
            .execute_batch("ROLLBACK TO job; RELEASE job")
            .map_err(StoreError::new)
    }

    /// Commits the group, and gives once the system says that it is on the disk.
    ///
    /// A group whose transaction SQLite rolled back before the commit wrote nothing: it is
    /// refused here and rolled back, and the files of its puts go at once. Where the commit itself
    /// fails, the group is rolled back, so that the store as it stands holds nothing of it and the
    /// next group finds no transaction open. Its outcome is known only at the next opening, all
    /// the same: a commit that failed at the sync of the journal, after the journal was written,
    /// is recovered from the journal by the opening after a stop of the process. So the files of
    /// the bodies that the group put or removed stay for the life of the store, and the sweep of
    /// the next opening is owed, which keeps the file of each body whose row came back present and
    /// removes the others ([`Files::leave_to_the_sweep`]). A body that waited before the group
    /// began, whose file the system did not let go, is no body of the group: the rollback tries
    /// its file again, as the end of every group does.
    ///
    /// A commit that ended is counted, and one that synced the journal moves what the store is
    /// synced through to it ([`Syncs`]): a commit under `FULL` of a group that changed a row. A
    /// group that changed none, as of a job that only reads, writes no frame, so SQLite's commit
    /// returns at once and syncs nothing, under `FULL` too: under `FULL` it moves what the store is
    /// synced through to it where the store is synced through the commit before it, and the
    /// writer answers the jobs of the group that asked for a sync once the store is synced through
    /// it (`crate::log::writer`). A change of the schema writes frames that `total_changes` does not
    /// count, and under `FULL` syncs them, so it is counted so too. A
    /// row changed and rolled back to the savepoint of its job leaves its pages written all the
    /// same, so its commit writes and syncs the journal. A commit whose sync of the journal failed,
    /// under `FULL` or at the head of a journal that starts again, is a sync that failed: the
    /// store commits every group under `FULL` from then on, and is never synced through more.
    pub(crate) fn commit_group(&mut self) -> Result<(), StoreError> {
        if let Err(error) = self.group_open() {
            self.rollback_group();
            return Err(error);
        }
        self.settle_what_is_owed();
        point!(Committing);
        #[cfg(test)]
        let met = bench::recording().then(|| {
            (
                bench::Span::start(),
                self.syncer.state(),
                self.checkpoints.state(),
            )
        });
        let committed = self.connection.execute_batch("COMMIT");
        #[cfg(test)]
        if let Some((span, (synced, syncing), (passed, passing))) = met {
            let took = span.took();
            let (synced_after, syncing_after) = self.syncer.state();
            let (passed_after, passing_after) = self.checkpoints.state();
            let frames = checkpoint::Journal::of(&self.connection)
                .ok()
                .flatten()
                .map_or(0, |journal| journal.frames);
            bench::note(
                bench::Noted::Commit {
                    restart: frames < self.checkpoints.last(),
                    full: self.group.is_some_and(|group| group.syncs),
                    sync: syncing || syncing_after || synced_after != synced,
                    pass: passing || passing_after || passed_after != passed,
                },
                took,
                frames,
            );
        }
        let group = self.group.take();
        let waiting = group.map_or(0, |group| group.waiting);
        match committed {
            Ok(()) => {
                let changed = self.connection.total_changes();
                self.syncer.committed(
                    group.is_some_and(|group| group.syncs),
                    group.is_some_and(|group| changed > group.changes),
                );
                point!(Committed);
                bodies::settle(&self.connection, &mut self.blobs);
                Ok(())
            }
            Err(error) => {
                if unsynced(&error) {
                    self.syncer.fail(format!(
                        "the sync of the journal of {} at a commit failed: {error}",
                        self.file.display()
                    ));
                }
                self.blobs.leave_to_the_sweep(waiting);
                self.rollback_group();
                Err(StoreError::new(error))
            }
        }
    }

    /// What a group that changed a row does with the bodies whose sync is owed, before it commits. A
    /// commit that syncs the journal puts every commit before it on the disk, so it syncs the bodies of
    /// them all first. A sync that fails is a sync of the store that failed ([`syncer`]): the commit
    /// goes on, and the store is synced through it no more. The marks of the bodies that were synced
    /// since the last such group go with it.
    fn settle_what_is_owed(&mut self) {
        let Some(group) = self.group else {
            return;
        };
        if self.connection.total_changes() == group.changes {
            return;
        }
        if group.syncs
            && !self.syncer.failed()
            && let Err(error) = self.blobs.unsynced().sync(&|sync| sync())
        {
            self.syncer.fail(format!("before a commit, {error}"));
        }
        bodies::unmark(&self.connection, &self.blobs);
    }

    /// What the writer does after a group, once its callers are answered: it reads the journal,
    /// wakes the checkpointer each time that the journal grew by its bound, and waits for it, for
    /// a bounded time, where a stream of groups never let it copy the journal whole
    /// (`checkpoint`). It wakes the syncer before it waits. It does nothing while a group or a
    /// transaction is open, and nothing of it fails the group, which is done.
    pub(crate) fn after_group(&mut self) {
        if self.group.is_none() && self.connection.is_autocommit() {
            let syncer = &mut self.syncer;
            (self.checkpoints).after_group(&self.connection, || syncer.behind(true));
        }
    }

    /// What the writer thread does after a group, once its callers are answered: it wakes the
    /// syncer where a commit is not synced, once the queue of the thread is `idle`, and otherwise
    /// once [`syncer::EVERY`] groups committed since the last wake.
    pub(crate) fn sync_behind(&mut self, idle: bool) {
        self.syncer.behind(idle);
    }

    /// Rolls the group back, and leaves no transaction open, whatever it finds: a group whose
    /// transaction SQLite already rolled back, or no group at all. The files of the puts of the
    /// group whose rows went with it go, but for those that a failed commit left to the sweep.
    pub(crate) fn rollback_group(&mut self) {
        if !self.connection.is_autocommit() {
            // `ROLLBACK` sets the connection back to autocommit even where it gives an error.
            let _ = self.connection.execute_batch("ROLLBACK");
        }
        self.group = None;
        // The files of the puts of the group whose rows went with it.
        bodies::settle(&self.connection, &mut self.blobs);
    }

    /// Whether the transaction of a group is open: there is a group, and SQLite did not roll its
    /// transaction back.
    fn group_open(&self) -> Result<(), StoreError> {
        match (&self.group, self.connection.is_autocommit()) {
            (Some(_), false) => Ok(()),
            (None, _) => Err(StoreError::new("no group is open")),
            (Some(_), true) => Err(StoreError::new(
                "SQLite rolled the transaction of the group back, so nothing of the group is kept",
            )),
        }
    }

    /// Whether a method may write now: outside a group, where it writes in a transaction of its
    /// own, or inside a group whose transaction is open ([`SqliteStore::group_open`]). Every
    /// method that writes asks it before its first write, through `unit` or by itself, so that
    /// none writes once SQLite rolled the transaction of a group back: on the connection in
    /// autocommit, it would commit alone what the group's jobs are told was not kept.
    fn group_writes(&self) -> Result<(), StoreError> {
        match self.group {
            Some(_) => self.group_open(),
            None => Ok(()),
        }
    }
}

/// Whether a commit failed at a sync of the journal.
fn unsynced(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.extended_code == rusqlite::ffi::SQLITE_IOERR_FSYNC
    )
}

/// What the header and the schema of a file say, read before anything is written to it.
struct Found {
    /// `PRAGMA application_id`.
    application: i32,
    /// `PRAGMA user_version`, which SQLite keeps as a signed number.
    version: i64,
    /// The tables of the file.
    tables: i64,
}

impl Found {
    /// What the file says. A file that is no database gives `SQLITE_NOTADB` here.
    fn of(connection: &Connection) -> rusqlite::Result<Self> {
        Ok(Self {
            application: connection.query_row("PRAGMA application_id", [], |row| row.get(0))?,
            version: connection.query_row("PRAGMA user_version", [], |row| row.get(0))?,
            tables: connection.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table'",
                [],
                |row| row.get(0),
            )?,
        })
    }

    /// The version, which the opening took for a number of a migration before.
    fn version_number(&self) -> u32 {
        u32::try_from(self.version).unwrap_or_default()
    }
}

/// The most memory, in KiB, that the writer's connection keeps of the pages of the file
/// (`cache_size`). The rows of a folded group go into the indexes of `folded_rows` at the places of
/// its ids, which are random, so each row reads the inner pages of up to eleven indexes on its way
/// down. Under the 2 MiB of SQLite's default those pages no longer stayed in memory once a node
/// folded some days of groups, and each row read them again from the file: on one machine, in the
/// soak at scale 81, the job of a step of the fold, 32 groups, grew from 44 to 170 ms as the
/// folded rows grew, and with 32 MiB it held at 24 to 54 ms. The readers keep the default, as
/// each read is one short transaction over the pages that it needs.
pub(crate) const CACHE_KIB: i64 = 32 * 1024;

/// Sets the connection that writes as the store needs it: the journal of write-ahead, a commit
/// that returns once the journal is on the disk and copies nothing of it into the file, a file of
/// the journal cut back to [`checkpoint::LIMIT`] bytes at the first commit after the journal
/// starts again, a page cache of [`CACHE_KIB`], and the foreign keys of the schema. A connection
/// that is not `synced`, which only a test opens ([`Care`]), syncs nothing from its first
/// statement, the switch to the journal of write-ahead included. Its temporary storage stays the
/// default of SQLite until the opening is done ([`Temporary`]).
fn set_up(connection: &Connection, file: &Path, synced: bool) -> Result<(), OpenError> {
    let failed = |error| opening(file, error);
    if !synced {
        connection
            .execute_batch("PRAGMA synchronous = OFF")
            .map_err(failed)?;
    }
    let mode: String = connection
        .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
        .map_err(failed)?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(OpenError::Store(StoreError::new(format!(
            "the journal of write-ahead was refused for {}, whose journal is {mode}",
            file.display()
        ))));
    }
    connection
        .execute_batch(match synced {
            true => "PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;",
            false => "PRAGMA foreign_keys = ON;",
        })
        .map_err(failed)?;
    // The checkpointer copies the journal beside the writer (`checkpoint`), and no commit does.
    connection
        .execute_batch(&format!(
            "PRAGMA wal_autocheckpoint = 0; PRAGMA journal_size_limit = {};",
            checkpoint::LIMIT
        ))
        .map_err(failed)?;
    connection
        .execute_batch(&format!("PRAGMA cache_size = -{CACHE_KIB};"))
        .map_err(failed)?;
    flushed(connection).map_err(failed)?;
    Ok(())
}

/// Where SQLite keeps the temporary storage of the writer's connection (`temp_store`), which
/// holds the journal of each savepoint. Each job of the writer runs in a savepoint, and once that
/// journal holds more than 64 KiB, SQLite moves it into a temporary file under the default, at a
/// cost to the job that waits for it, on the path of a hook. SQLite empties the journal when the
/// savepoint of the job is released, so in memory it holds one job at the most. The writer keeps
/// it in memory from the end of its opening on: the work of the opening, the check, the copy, the
/// migrations, the reread and the sweep, keeps the default, as a later migration may build an
/// index over the log. So does the drop of a mark of the folded rows outside a job
/// (`SqliteStore::drop_mark`), one statement whose journal grows with the log. SQLite takes the
/// setting at the start of a transaction, so a group keeps the one that held at its start. A
/// reader's connection keeps the default, since the sort of a read may grow with the log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Temporary {
    /// The default of SQLite: a file, once the journal outgrows its bound.
    Default,
    /// In memory, whatever its size.
    Memory,
}

impl Temporary {
    /// Sets the writer's connection to keep its temporary storage here. SQLite takes it at the
    /// start of the next transaction.
    pub(crate) fn set(self, connection: &Connection) -> rusqlite::Result<()> {
        connection.execute_batch(match self {
            Self::Default => "PRAGMA temp_store = DEFAULT",
            Self::Memory => "PRAGMA temp_store = MEMORY",
        })
    }
}

/// Sets a connection to ask the drive to flush its cache at each sync, as every connection of the
/// store that may write does where it syncs: the writer's, the checkpointer's and the one of a
/// check that may copy a journal into the file. On macOS `fsync` leaves the data in the cache of
/// the drive, and `F_FULLFSYNC` flushes it, at a commit (`fullfsync`) and at a copy of the journal
/// into the file (`checkpoint_fullfsync`). The other systems ask nothing more. This is the one
/// place that names the two flags, so that the connections cannot drift apart.
fn flushed(connection: &Connection) -> rusqlite::Result<()> {
    if cfg!(target_os = "macos") {
        connection.execute_batch("PRAGMA fullfsync = ON; PRAGMA checkpoint_fullfsync = ON;")?;
    }
    Ok(())
}

/// Runs `work` in a transaction that takes the lock of the writer at its start, so that a second
/// writer is refused there and at once, and commits it where `work` gives `Ok`. Otherwise it rolls
/// the transaction back, and nothing of `work` was written.
fn immediate<T>(
    connection: &Connection,
    file: &Path,
    work: impl FnOnce(&Connection) -> Result<T, OpenError>,
) -> Result<T, OpenError> {
    connection
        .execute_batch("BEGIN IMMEDIATE")
        .map_err(|error| opening(file, error))?;
    let done = work(connection).and_then(|value| {
        connection
            .execute_batch("COMMIT")
            .map(|()| value)
            .map_err(|error| opening(file, error))
    });
    if done.is_err() && !connection.is_autocommit() {
        let _ = connection.execute_batch("ROLLBACK");
    }
    done
}

/// Runs migrations in order, and sets the version of the file to the last. It runs inside the
/// transaction of the opening, so a migration that fails leaves nothing of any.
fn migrate(connection: &Connection, migrations: &[Migration]) -> Result<(), OpenError> {
    for migration in migrations {
        let ran = connection
            .execute_batch(migration.sql)
            .map_err(|error| error.to_string())
            .and_then(|()| match migration.then {
                Some(then) => then(connection).map_err(|error| error.to_string()),
                None => Ok(()),
            });
        ran.map_err(|error| {
            OpenError::Store(StoreError::new(format!(
                "the migration {} ({}) did not run: {error}",
                migration.version, migration.name
            )))
        })?;
    }
    if let Some(last) = migrations.last() {
        connection
            .pragma_update(None, "user_version", last.version)
            .map_err(|error| OpenError::Store(StoreError::new(error)))?;
    }
    point!(Migrated);
    Ok(())
}

/// Vacuums the file where the migrations that just ran left a quarter of its pages free or more,
/// and gives whether it did. A migration that makes a table again, as migration 5 does with the
/// folded rows, writes the new table beside the old one and drops the old one, whose pages go to
/// the free list. The vacuum runs in the default temporary storage of the opening
/// ([`Temporary`]): SQLite writes a copy of the file, about the size of the vacuumed file, into
/// the temporary folder of the system (`%TEMP%` on Windows, `TMPDIR`, `/var/tmp` or `/tmp`
/// elsewhere), not the home, and the pages that it writes back go through the journal. On a store
/// of 84,000 folded groups in the form before migration 5, 2,100,000 rows in a file of 3,693 MB,
/// the opening took 55 s with its copy, the migration and the vacuum, and left a file of 434 MB;
/// the memory of SQLite peaked at 66 MB, and the disk held up to 8,856 MB at once: the file, the
/// copy of 3,559 MB that the opening makes before any migration, a journal of 1,269 MB at the end,
/// and up to 718 MB of temporary files. A vacuum that fails, as on a drive or a temporary folder
/// that fills, leaves the file as the migrations left it, and the opening goes on: the free pages
/// wait for later writes.
fn vacuum_freed(connection: &Connection) -> bool {
    let count = |pragma: &str| connection.query_row(pragma, [], |row| row.get::<_, i64>(0));
    let (Ok(pages), Ok(free)) = (count("PRAGMA page_count"), count("PRAGMA freelist_count")) else {
        return false;
    };
    free > 0 && free * 4 >= pages && connection.execute_batch("VACUUM").is_ok()
}

/// Copies the database into a new file, as it stands at one change (`VACUUM INTO`).
fn copy_into(connection: &Connection, into: &Path) -> rusqlite::Result<()> {
    let Some(into) = into.to_str() else {
        return Err(rusqlite::Error::InvalidPath(into.to_owned()));
    };
    connection.execute("VACUUM INTO ?1", [into]).map(|_| ())
}

/// The name of the copy before a migration of a file at a version and a last change:
/// `hive.db.before-<version>-<last change>`, beside the file. It names the state that the copy
/// holds, so that a copy of an earlier state of the file keeps a name of its own, and is never
/// taken for a copy of the file as it stands.
fn copy_name(home: &Path, version: u32, last: u64) -> PathBuf {
    home.join(format!("{FILE}.before-{version}-{last}"))
}

/// Whether a copy before a migration holds the state of the file: the same last change, with the
/// same check, which chains every change before it from the id of the store. A copy that is not
/// there, that does not open, or that holds another state, does not, and is made again. The
/// measure is the log: what the store holds beside it, its bodies, claims and counts, may be
/// older in a copy that is kept.
fn holds(copy: &Path, state: (u64, Option<u32>)) -> bool {
    if !copy.exists() {
        return false;
    }
    // The connection is closed before the copy is made again over it, which Windows refuses
    // while SQLite holds the file open.
    reading(copy)
        .and_then(|connection| read::last(&connection))
        .is_ok_and(|held| held == state)
}

/// Copies the database before a migration onto `copy`, over a copy of another state that may be
/// there, so that a copy under that name is whole: `VACUUM INTO` writes it beside the name as
/// `<copy>.part`, which is synced and moved onto the name, and on Linux and macOS the folder is
/// synced after the move. The move replaces what is there at once, so a stop leaves the copy that
/// was there or the new one, each whole. A part that a stop inside a copy left, whole or cut, is
/// removed and made again, since `VACUUM INTO` writes only into a file that is empty or not there.
/// A move that another program refuses is tried again with `pause` between the tries
/// ([`moving::moved`]).
fn copy_before(
    connection: &Connection,
    file: &Path,
    copy: &Path,
    pause: &moving::Pause,
) -> Result<(), OpenError> {
    let mut part = copy.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let failed = |error: io::Error, said: String| {
        OpenError::Io(io::Error::new(error.kind(), format!("{said}: {error}")))
    };
    match std::fs::remove_file(&part) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(failed(
                error,
                format!(
                    "{} is left by a copy before a migration that stopped, and it is not removed",
                    part.display()
                ),
            ));
        }
    }
    let written = copy_into(connection, &part)
        .map_err(|error| opening(file, error))
        .and_then(|()| {
            // Windows flushes a file only through a handle that may write it. Nothing is written.
            std::fs::OpenOptions::new()
                .write(true)
                .open(&part)
                .and_then(|written| written.sync_all())
                .map_err(|error| {
                    failed(
                        error,
                        format!(
                            "the copy before a migration in {} is not synced",
                            part.display()
                        ),
                    )
                })
        });
    if let Err(error) = written {
        let _ = std::fs::remove_file(&part);
        return Err(error);
    }
    point!(CopyWritten);
    moving::moved(&part, copy, moving::Onto::Replaced, pause).map_err(|error| {
        failed(
            error,
            format!(
                "the copy before a migration is whole in {}, and it was not moved onto {}, which the next opening tries again",
                part.display(),
                copy.display()
            ),
        )
    })?;
    named(copy).map_err(|error| {
        failed(
            error,
            format!(
                "the folder of {} is not synced after the copy before a migration",
                copy.display()
            ),
        )
    })
}

/// Puts the name of a file on the disk: on Linux and macOS a sync of its folder, which a move
/// needs to last through a lost power supply. Windows gives the standard library no handle of a
/// folder to sync, and its file system logs the move.
fn named(file: &Path) -> io::Result<()> {
    if cfg!(unix) {
        let folder = match file.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder,
            _ => Path::new("."),
        };
        std::fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// Closes the connection of the writer cleanly: a group that is open is rolled back, the bodies
/// whose sync is owed are synced, those that wait are tried once more, the mark that the next opening
/// needs no check is written where nothing waits any longer, and a checkpoint empties the journal. Where a file still waits, or
/// the sweep of the opening is owed, the store stays marked as not stopped cleanly, so that the
/// next opening sweeps the bodies. So it does where a body is not synced, since its sync fails or one
/// `failed` before, and the next opening holds that body to its hash. Where it is not `is_whole`, as after a stop that was not
/// clean nobody read the whole log yet or an index that differs from it is still as it was
/// ([`DamagedRows::may_be_marked_clean`]), it stays marked as well, and the next opening checks it again.
fn closed(
    connection: Connection,
    blobs: &mut Files,
    failed: bool,
    is_whole: bool,
) -> Result<(), StoreError> {
    if !connection.is_autocommit() {
        connection
            .execute_batch("ROLLBACK")
            .map_err(StoreError::new)?;
    }
    let settled = bodies::settle(&connection, blobs);
    let owed = blobs.unsynced();
    let synced = owed.nothing_waits() || (!failed && owed.sync(&|sync| sync()).is_ok());
    if settled && synced && is_whole {
        if owed.held_any() {
            connection
                .execute("DELETE FROM bodies_owed", [])
                .map_err(StoreError::new)?;
        }
        connection
            .execute("UPDATE store SET clean = 1 WHERE one = 1", [])
            .map_err(StoreError::new)?;
    }
    // A reader that holds an older state keeps a part of the journal: the checkpoint then
    // stops there, says so in its row, and the next opening goes on from the journal.
    connection
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .map_err(StoreError::new)?;
    connection
        .close()
        .map_err(|(_, error)| StoreError::new(error))
}

/// Takes the lock of the writer of a file: an exclusive lock of the system on [`LOCK`] beside it,
/// made where it is missing, taken without a wait. A lock that another store holds, in this
/// process or another, is [`OpenError::Busy`]. The standard library takes it with `flock` on
/// Linux and macOS and with `LockFileEx` on Windows: on each, a second handle of the file is
/// refused, in the same process as in another, and the lock ends when the handle is closed, at the
/// drop of the store or at the end of its process, however the process ended.
fn writer_lock(home: &Path, file: &Path) -> Result<WriterLock, OpenError> {
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.join(LOCK))
        .map_err(OpenError::Io)?;
    match lock.try_lock() {
        Ok(()) => Ok(WriterLock(lock)),
        Err(std::fs::TryLockError::WouldBlock) => Err(OpenError::Busy(file.to_owned())),
        Err(std::fs::TryLockError::Error(error)) => Err(OpenError::Io(error)),
    }
}

/// The lock of the writer on the file [`LOCK`], which its drop lets go by name before the handle
/// closes. Closing the handle alone does not end the lock while a copy of the handle lives: the
/// lock belongs to the open file, which a child forked on Linux or macOS shares until it runs its
/// program, and which a duplicated handle shares on Windows. Letting go by name ends it at once
/// for every copy, so a close followed by an opening of the same store is never refused.
#[derive(Debug)]
struct WriterLock(std::fs::File);

impl Drop for WriterLock {
    fn drop(&mut self) {
        // A failure leaves the lock to the close of the handle, which follows.
        let _ = self.0.unlock();
    }
}

/// The id of the store, and whether its last writer stopped cleanly.
fn store_row(connection: &Connection, file: &Path) -> Result<(StoreId, bool), OpenError> {
    let row = connection.query_row("SELECT id, clean FROM store WHERE one = 1", [], |row| {
        Ok((row.get::<_, [u8; 16]>(0)?, row.get::<_, bool>(1)?))
    });
    match row {
        Ok((id, clean)) => Ok((StoreId::from_uuid(Uuid::from_bytes(id)), clean)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Err(OpenError::Damaged {
            file: file.to_owned(),
            problems: vec!["the table store holds no row".to_owned()],
        }),
        Err(error) => Err(opening(file, error)),
    }
}

/// The look of every opening at a file before it writes anything into it: the last change of each table (`torn`), and
/// SQLite's check of every page and row. It gives what the check of a store found whose last writer did not stop cleanly.
///
/// SQLite walks each tree from its end, which is slow where the system does not hold the file, and the read of the caller from
/// its start to its end (`anew::pages::read_through`) makes it hold it: over a million events the check takes 2 s after it and
/// up to 20 s without it. A start reads the whole log in any case.
///
/// After a clean stop only damage refuses the file. Where the disk does not give a part of it (`does_read`), or the check does
/// not run, the opening goes on: what it reads next says so where it needs that part. An index with another number of entries
/// than its table has rows is judged by the read of the whole log (`indexes`).
fn looked(
    connection: &Connection,
    file: &Path,
    schema: u32,
    clean: bool,
    does_read: bool,
) -> Result<Option<(backup::Integrity, Vec<Index>)>, OpenError> {
    torn(connection, file, schema, !clean)?;
    if !clean {
        return check(connection, file).map(Some);
    }
    if does_read && let Err(damaged @ OpenError::Damaged { .. }) = check(connection, file) {
        return Err(damaged);
    }
    Ok(None)
}

/// What the next start of a daemon does with its database ([`next_start`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NextStart {
    /// It takes the file as it is. SQLite finds nothing wrong with it.
    Takes,
    /// SQLite calls the file damaged, as these lines say, and the start tries to make a new one of what still reads ([`anew`]).
    MakesAnew(Vec<String>),
    /// SQLite calls the file damaged, no new one is made of it, and the start goes on with it as it is.
    GoesOn(Left),
    /// It refuses the file and leaves it as it is.
    Refuses {
        /// What SQLite finds wrong with it, and nothing where that is not the reason.
        problems: Vec<String>,
        /// Why no new file is made of a damaged one, or what else stands in the way.
        why: String,
        /// Whether no new file is made for a reason of the moment, as a home that holds too many old ones, so that the start after
        /// it is gone makes one.
        for_now: bool,
    },
}

/// What the next start does with a database file. Where a daemon `runs` over it, that is the start after it stopped cleanly.
///
/// It is the look of the opening, in one transaction of a connection that writes nothing, so it may run beside a daemon of
/// another process. The process that calls it has the store not open itself: on Linux and on macOS that one would lose its
/// locks ([`anew::pages`]). It says nothing of what a start does not look at, as an event whose text changed: [`backup::check`]
/// finds that.
pub fn next_start(file: &Path, runs: bool) -> NextStart {
    let refuses = |problems, why: String| NextStart::Refuses {
        problems,
        why,
        for_now: false,
    };
    if !file.is_file() {
        let none = format!("there is no database at {}", file.display());
        return refuses(Vec::new(), none);
    }
    // The file is read before SQLite has it, as in the opening ([`Look::at`]).
    let look = |through: Option<io::Result<()>>| {
        let connection = looking(file).and_then(|connection| {
            connection.execute_batch("BEGIN")?;
            Ok(connection)
        });
        let connection = connection.map_err(|error| opening(file, error))?;
        Look::on(&connection, file, schema::MIGRATIONS, through, runs)
    };
    let problems = match look(Some(anew::pages::read_through(file))) {
        Ok(Some(_)) => return NextStart::Takes,
        Ok(None) => return refuses(Vec::new(), OpenError::NotHive(file.to_owned()).to_string()),
        Err(OpenError::Damaged { problems, .. }) => problems,
        Err(error) => return refuses(Vec::new(), error.to_string()),
    };
    match anew::hinders(file, &problems, runs) {
        Ok(_) => NextStart::MakesAnew(problems),
        Err(refusal) => {
            let (why, for_now) = (refusal.why, !refusal.is_of_the_file);
            match look(None) {
                Ok(_) => NextStart::GoesOn(Left {
                    problems,
                    why,
                    for_now,
                }),
                Err(_) => NextStart::Refuses {
                    problems,
                    why,
                    for_now,
                },
            }
        }
    }
}

/// The refusal of a damaged file of which no new one is made, with the reason.
fn not_anew(file: &Path, problems: Vec<String>, why: String) -> OpenError {
    let why = format!("no new file is made of what reads of it: {why}");
    OpenError::Damaged {
        file: file.to_owned(),
        problems: problems.into_iter().chain([why]).collect(),
    }
}

/// `PRAGMA quick_check` on the connection, and the counts of the store, where the last writer did
/// not stop cleanly. A file in which the check finds a problem is refused, but for one problem: an index of the
/// events has another number of entries than the table has rows. A store that was closed cleanly opens with that as well.
/// What the check says of it stays in the answer, with those indexes beside it: each counts as damaged from then on, and
/// none is made anew before a person says so (`indexes::lost`). So no store opens in silence in which the check found
/// something, and where it names no such index, the file is refused.
fn check(
    connection: &Connection,
    file: &Path,
) -> Result<(backup::Integrity, Vec<Index>), OpenError> {
    let mut problems = Vec::new();
    connection
        .pragma_query(None, "quick_check", |row| {
            problems.push(row.get::<_, String>(0)?);
            Ok(())
        })
        .map_err(|error| opening(file, error))?;
    if problems == ["ok"] {
        problems.clear();
    }
    let differ = problems.iter().map(|problem| Index::of_problem(problem));
    let differ = differ.collect::<Option<Vec<Index>>>();
    let Some(differ) = differ else {
        return Err(OpenError::Damaged {
            file: file.to_owned(),
            problems,
        });
    };
    let schema: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|error| opening(file, error))?;
    let counts = read::counts(connection).map_err(OpenError::Store)?;
    let found = backup::Integrity {
        schema,
        counts,
        problems,
        damaged: Vec::new(),
    };
    Ok((found, differ))
}

/// Refuses a file that holds a later change than the last one that the row of the store names: a part of the last write did
/// not reach the disk, as the commit of an event writes both. What is lost with it nobody can say, and the next event would
/// not get a change of its own.
///
/// It runs before the migrations, so it asks for nothing that the `schema` of the file does not have yet ([`Index::since`]).
/// One that it should have and does not is an error.
///
/// Every opening asks `changes` and the table of the events for their last key, whatever the mark of a clean stop says, which
/// stands in the row of the store. An index has to be read whole for that, so only the opening after a stop that was not clean
/// asks those (`by_the_indexes`). After a clean stop such an entry is found by the read of the whole log, and is a sign of a
/// lost event (`indexes::lost`). Where SQLite refuses the page that holds a last key, the file is refused as well: nobody
/// knows then at which change the next event can stand.
fn torn(
    connection: &Connection,
    file: &Path,
    schema: u32,
    by_the_indexes: bool,
) -> Result<(), OpenError> {
    let failed = |error| opening(file, error);
    let named = connection.query_row("SELECT last FROM store", [], |row| row.get::<_, i64>(0));
    let named = named.map_err(failed)?;
    let tables = ["changes", "events NOT INDEXED"].map(|table| {
        let name = table.trim_end_matches(" NOT INDEXED");
        (format!("the table {name}"), table.to_owned())
    });
    let indexes = Index::ALL.into_iter();
    let indexes = indexes.filter(|index| by_the_indexes && index.since() <= schema);
    let indexes = indexes.map(|index| (index.to_string(), format!("({})", index.entries())));
    let tables = tables.into_iter().map(|one| (one, false));
    for ((holds, of), is_index) in tables.chain(indexes.map(|one| (one, true))) {
        let last = format!("SELECT max(change) FROM {of}");
        let last = connection.query_row(&last, [], |row| row.get::<_, Option<i64>>(0));
        // SQLite takes garbage in an index for the length of an entry, and says that there is no memory for it. The check of the file
        // says what is so then.
        let has_no_memory =
            |error: &rusqlite::Error| error.sqlite_error_code() == Some(ErrorCode::OutOfMemory);
        if is_index && last.as_ref().is_err_and(has_no_memory) {
            continue;
        }
        let last = last.map_err(failed)?;
        if let Some(last) = last.filter(|last| *last > named) {
            return Err(OpenError::Damaged {
                file: file.to_owned(),
                problems: vec![format!(
                    "the last write did not reach the disk whole: {holds} holds the change {last}, and the row of the store names {named} as the last one"
                )],
            });
        }
    }
    Ok(())
}

/// The events of a page of a read of the whole log.
const AT_ONCE: NonZeroUsize = NonZeroUsize::new(1_000).expect("a page holds an event");

/// The mark of the kinds that this build reads: the SHA-256 of the name and the version of every
/// kind that the exported schema of `hive-core` lists, in the order of their names. Two builds
/// whose kinds are the same read the same texts: from the freeze, a kind that reads less or more
/// than its version did is a new version (`docs/concepts/event.md`).
fn kinds() -> &'static [u8; 32] {
    static KINDS: OnceLock<[u8; 32]> = OnceLock::new();
    KINDS.get_or_init(|| mark_of(&listed(hive_core::schema::event().as_value())))
}

/// The SHA-256 of names and versions of kinds, in their order.
fn mark_of(kinds: &[(&str, u64)]) -> [u8; 32] {
    let mut mark = Sha256::new();
    for (name, version) in kinds {
        mark.update(name.as_bytes());
        mark.update([0]);
        mark.update(version.to_be_bytes());
    }
    mark.finalize().into()
}

/// The name and the version of every kind that an exported schema of an event lists, one to each
/// branch of its `oneOf`, in the order of their names.
fn listed(schema: &Value) -> Vec<(&str, u64)> {
    let mut kinds: Vec<(&str, u64)> = schema
        .get("oneOf")
        .and_then(Value::as_array)
        .map(|branches| {
            branches
                .iter()
                .filter_map(|branch| {
                    let properties = branch.get("properties")?;
                    Some((
                        properties.get("kind")?.get("const")?.as_str()?,
                        properties.get("version")?.get("const")?.as_u64()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    kinds.sort_unstable();
    kinds
}

/// Reads every held event again, in the order of their changes, where the build that read them
/// last read other kinds than this one, as the mark of the store's row says, and makes again from
/// them what the store derives from reading an event (D17 of B08). It runs inside the transaction
/// of the opening, so a stop inside it leaves the old state with the old mark. Where the mark is
/// this build's, it reads nothing.
fn reread(connection: &Connection, file: &Path) -> Result<Reread, StoreError> {
    reread_by(connection, file, kinds(), read_held, reread::Means::here())
}

/// A held text as this build reads it: its event, where this build reads it in full. "Cannot
/// read" is judged as the append judges it.
fn read_held(text: String) -> Option<ReadEvent> {
    RawValue::from_string(text)
        .ok()
        .and_then(|text| ReadEvent::from_text_stated(text).ok())
        .map(|(event, _)| event)
        .filter(|event| matches!(event, ReadEvent::Read(_)))
}

/// [`reread`] by a build of a mark and a reading of its own, which a test gives to stand for
/// another build.
///
/// Each held event is marked as `read` reads it, both ways: unread where it cannot, and read where
/// it can. A row that says "read" and whose text `read` cannot read is marked where the text is the one
/// that came, by the check of its change. Otherwise the row is damaged, and it stays as it is. `unread` and `contested` of the store's row start from nothing: `unread` counts the
/// held events that `read` cannot read, and `contested` the held starts of runs that it reads
/// under a name that another run of the project holds. Each start that it reads claims its name
/// in the order of the changes, as an append claims it. A name stays with the run that holds it,
/// for good, so the claims are not made from nothing: a name that a claim with no start, a text
/// that is no longer held, or a start that only another build reads gave to a run is kept, and a
/// start under it is contested. `held` does not depend on what a build reads, and `replaced`,
/// `kept_out`, `refused` and the records of differences are of texts as they came, which the
/// store no longer holds, so they stay as they are. It then writes the mark.
///
/// The log is read on a connection beside the one that writes. The rows of a damaged file that SQLite
/// refuses are passed by (`seek`), and it lets no transaction write or commit in which it refused one.
///
/// The texts are decoded on the threads that `means` names, and what they give is written here, one
/// event after the other in the order of the changes, as with no other thread ([`reread::in_order`]).
fn reread_by(
    connection: &Connection,
    file: &Path,
    mark: &[u8; 32],
    read: impl Fn(String) -> Option<ReadEvent> + Sync,
    means: reread::Means,
) -> Result<Reread, StoreError> {
    if is_read_as(connection, mark)? {
        return Ok(Reread::default());
    }
    let log = reading(file)?;
    placed(
        &log,
        reread_of(connection, &log, mark, read, means).map_err(StoreError::new),
    )
}

/// Whether a build of a mark read the events of a store last.
fn is_read_as(connection: &Connection, mark: &[u8; 32]) -> Result<bool, StoreError> {
    let held: Option<Vec<u8>> = connection
        .query_row("SELECT kinds FROM store WHERE one = 1", [], |row| {
            row.get(0)
        })
        .map_err(StoreError::new)?;
    Ok(held.as_deref() == Some(mark.as_slice()))
}

/// [`reread_by`], which reads the log of `log`, a connection of its own, and writes on `connection`.
fn reread_of(
    connection: &Connection,
    log: &Connection,
    mark: &[u8; 32],
    read: impl Fn(String) -> Option<ReadEvent> + Sync,
    means: reread::Means,
) -> rusqlite::Result<Reread> {
    let mut done = Reread::default();
    let mut set = connection.prepare("UPDATE events SET unread = ?2 WHERE change = ?1")?;
    let mut unread_now = 0_u64;
    let mut after = 0_i64;
    let most = i64::try_from(means.part).unwrap_or(i64::MAX);
    let store: Vec<u8> =
        log.query_row("SELECT id FROM store WHERE one = 1", [], |row| row.get(0))?;
    let store = StoreId::from_uuid(Uuid::from_slice(&store).unwrap_or_default());
    // The events are read a part at a time, so that a store of many is never in memory whole.
    let next = || -> rusqlite::Result<Vec<Held>> {
        let part = reread::held(log, store, after, most)?;
        after = part.last().map_or(after, |last| last.change);
        Ok(part)
    };
    // Whether the log holds the text that came for a change, where it says so.
    let mut checks = append::Came::new(log, store);
    let mut came =
        |change: i64, text: &str| -> rusqlite::Result<Option<bool>> { checks.is_it(change, text) };
    let take = |again: Again| -> rusqlite::Result<()> {
        if matches!(again.now, Now::Damaged) {
            // The row stays as it is, and what its mark says is counted.
            unread_now += u64::from(again.unread);
            return Ok(());
        }
        if let Now::Unread(text) = &again.now {
            let is_it = came(again.change, text.get())?;
            if !again.unread && is_it != Some(true) {
                // The build before read the text that came, and nothing says that this is that one: the row
                // is damaged.
                return Ok(());
            }
            if again.unread && is_it == Some(false) {
                // No build read the text that came, and this is another one. The row says from now on that
                // Hive read it, so it counts as damaged.
                set.execute(params![again.change, false])?;
                return Ok(());
            }
            unread_now += 1;
            if !again.unread {
                set.execute(params![again.change, true])?;
                done.unread += 1;
            }
            return Ok(());
        }
        if again.unread {
            set.execute(params![again.change, false])?;
            done.read += 1;
        }
        if let Now::Start(project, name, run) = again.now {
            match append::claim(connection, project, &name, run)? {
                Claim::Held => done.claimed += 1,
                Claim::Taken { .. } => done.contested += 1,
            }
        }
        Ok(())
    };
    reread::in_order(means, next, &read, take)?;
    connection.execute(
        "UPDATE store SET unread = ?1, contested = ?2, kinds = ?3 WHERE one = 1",
        params![count(unread_now), count(done.contested), mark.as_slice()],
    )?;
    Ok(done)
}

/// A count as SQLite keeps it.
fn count(count: u64) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// A change or a count as SQLite keeps it, a signed number of 64 bits.
fn signed(number: u64) -> Result<i64, StoreError> {
    i64::try_from(number)
        .map_err(|_| StoreError::new(format!("{number} is more than SQLite keeps in a number")))
}

/// Runs `work` in a savepoint of its own, and keeps what it wrote where it gives `Ok`. Where it
/// fails, what it wrote is rolled back, unless SQLite rolled the whole transaction back already.
/// Outside a transaction, the savepoint is a transaction of its own; inside one, it nests.
fn savepoint<T, E: From<StoreError>>(
    connection: &Connection,
    name: &str,
    work: impl FnOnce(&Connection) -> Result<T, E>,
) -> Result<T, E> {
    connection
        .execute_batch(&format!("SAVEPOINT {name}"))
        .map_err(StoreError::new)?;
    match work(connection) {
        Ok(value) => {
            connection
                .execute_batch(&format!("RELEASE {name}"))
                .map_err(StoreError::new)?;
            Ok(value)
        }
        Err(error) => {
            if !connection.is_autocommit() {
                let _ = connection.execute_batch(&format!("ROLLBACK TO {name}; RELEASE {name}"));
            }
            Err(error)
        }
    }
}

/// Runs a read in a savepoint of its own. SQLite commits no transaction in which it refused a row, also
/// one that only reads, and the read may have passed that row by (`seek`): then what it gave stands, and
/// the transaction, which wrote nothing, is rolled back.
fn one_read<T>(
    connection: &Connection,
    read: impl FnOnce(&Connection) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    let mut given = None;
    let ended = savepoint(connection, "read", |connection| {
        given = Some(read(connection)?);
        Ok(())
    });
    match (ended, given) {
        (Ok(()), Some(given)) => Ok(given),
        (Err(error), Some(given)) if refused(&error) => {
            if !connection.is_autocommit() {
                connection
                    .execute_batch("ROLLBACK")
                    .map_err(StoreError::new)?;
            }
            Ok(given)
        }
        (Err(error), _) => Err(error),
        (Ok(()), None) => unreachable!("a read that gives nothing is an error"),
    }
}

/// Whether an error of the store is that SQLite refused what it found in the file.
fn refused(error: &StoreError) -> bool {
    std::error::Error::source(error)
        .and_then(|error| error.downcast_ref::<rusqlite::Error>())
        .is_some_and(seek::refused)
}

/// A connection that only reads the file of a store, and waits for no lock.
fn reading(file: &Path) -> Result<Connection, StoreError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(file, flags).map_err(StoreError::new)?;
    connection
        .busy_timeout(Duration::ZERO)
        .map_err(StoreError::new)?;
    Ok(connection)
}

/// A connection that reads a store: the writer's, which sees what its group wrote, a reader's or a
/// pinned one's. Each call is one transaction of reading, or nests in the transaction that is open
/// on the connection.
trait Reads {
    /// The store read.
    fn id(&self) -> StoreId;

    /// Where the rows that do not read are noted.
    fn damaged(&self) -> &DamagedRows;

    /// The store, as a read takes it.
    fn of(&self) -> read::Of<'_> {
        read::Of {
            store: self.id(),
            damaged: self.damaged(),
        }
    }

    /// Runs `read` on the connection, in one transaction of reading.
    fn reading<T>(
        &self,
        read: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError>;
}

impl Reads for SqliteStore {
    fn id(&self) -> StoreId {
        self.id
    }

    fn damaged(&self) -> &DamagedRows {
        &self.damaged
    }

    fn reading<T>(
        &self,
        read: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        one_read(&self.connection, read)
    }
}

impl Reads for SqliteReader {
    fn id(&self) -> StoreId {
        self.id
    }

    fn damaged(&self) -> &DamagedRows {
        &self.damaged
    }

    fn reading<T>(
        &self,
        read: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let mut connection = self.connection.lock().map_err(|_| {
            StoreError::new("a panic left a reader of the store in the middle of a call")
        })?;
        if connection.is_none() {
            *connection = Some(match self.kept() {
                Some(kept) => kept,
                None => reading(&self.file)?,
            });
        }
        let Some(open) = connection.as_ref() else {
            return Err(StoreError::new("the connection of a reader did not open"));
        };
        let done = placed(open, one_read(open, read));
        if done.is_err() {
            // The next call opens the file again.
            *connection = None;
        }
        done
    }
}

impl Reads for Pinned {
    fn id(&self) -> StoreId {
        self.id
    }

    fn damaged(&self) -> &DamagedRows {
        &self.damaged
    }

    fn reading<T>(
        &self,
        read: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let connection = self.connection.lock().map_err(|_| {
            StoreError::new("a panic left a pinned reader of the store in the middle of a call")
        })?;
        if connection.is_autocommit() {
            // SQLite rolls a transaction back on some errors of the disk or of memory. A read
            // after it would see the store as it stands, and no longer as it stood.
            return Err(StoreError::new(
                "the pinned reader lost its transaction, so it no longer reads one state of the store",
            ));
        }
        placed(&connection, one_read(&connection, read))
    }
}

/// What a read gives, where SQLite refused a page of the file with the name of the file and of the
/// command that says which page it is.
fn placed<T>(connection: &Connection, read: Result<T, StoreError>) -> Result<T, StoreError> {
    match read {
        Err(error) if refused(&error) => Err(StoreError::new(format!(
            "{} is damaged: {}. `hive db check` names the place, and a backup is the way back",
            connection.path().unwrap_or("the file of the store"),
            backup::cause(&error)
        ))),
        read => read,
    }
}

/// Implements the contract's `Reader` for a type that reads through [`Reads`].
macro_rules! reader {
    ($type:ty) => {
        impl Reader for $type {
            fn store(&self) -> StoreId {
                Reads::id(self)
            }

            fn read(
                &self,
                scope: &Scope,
                after: Option<&Position>,
                limit: NonZeroUsize,
            ) -> Result<Page, ReadError> {
                let of = Reads::of(self);
                match self.reading(|connection| read::page(connection, of, scope, after, limit)) {
                    Ok(Ok(page)) => Ok(page),
                    Ok(Err(stale)) => Err(ReadError::Stale(stale)),
                    Err(error) => Err(ReadError::Store(error)),
                }
            }

            fn of_kind(
                &self,
                kind: &KindName,
                after: Option<&Position>,
                limit: NonZeroUsize,
            ) -> Result<Page, ReadError> {
                let of = Reads::of(self);
                match self
                    .reading(|connection| read::page_of_kind(connection, of, kind, after, limit))
                {
                    Ok(Ok(page)) => Ok(page),
                    Ok(Err(stale)) => Err(ReadError::Stale(stale)),
                    Err(error) => Err(ReadError::Store(error)),
                }
            }

            fn of_kinds(
                &self,
                kinds: &[KindOrFamily],
                after: Option<&Position>,
                limit: NonZeroUsize,
            ) -> Result<Page, ReadError> {
                let of = Reads::of(self);
                match self
                    .reading(|connection| read::page_of_kinds(connection, of, kinds, after, limit))
                {
                    Ok(Ok(page)) => Ok(page),
                    Ok(Err(stale)) => Err(ReadError::Stale(stale)),
                    Err(error) => Err(ReadError::Store(error)),
                }
            }

            fn ids_of(
                &self,
                scope: &Scope,
                until: u64,
                _page: NonZeroUsize,
            ) -> Result<Vec<(Uuid, Option<SessionId>)>, StoreError> {
                let of = Reads::of(self);
                self.reading(|connection| read::ids_of(connection, of, scope, until))
            }

            fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
                self.reading(|connection| read::earlier(connection, id, before))
            }

            fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
                let of = Reads::of(self);
                self.reading(|connection| read::get(connection, of, id))
            }

            fn counts(&self) -> Result<Counts, StoreError> {
                let mut counts = self.reading(read::counts)?;
                // A row that does not read is unread, whether or not it says so itself.
                counts.unread += Reads::damaged(self).unmarked();
                Ok(counts)
            }

            fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
                self.reading(|connection| read::difference(connection, id))
            }

            fn run_named(
                &self,
                project: ProjectId,
                name: &RunName,
            ) -> Result<Option<RunId>, StoreError> {
                self.reading(|connection| read::run_named(connection, project, name))
            }
        }
    };
}

reader!(SqliteStore);
reader!(SqliteReader);
reader!(Pinned);

/// An id that the store keeps as the sixteen bytes of its UUID, read back as its type, or `None`
/// where the bytes are no id of that type.
fn id_of<T: FromStr>(bytes: [u8; 16]) -> Option<T> {
    Uuid::from_bytes(bytes)
        .hyphenated()
        .to_string()
        .parse()
        .ok()
}

/// An error of SQLite at the opening: another writer that holds the lock is [`OpenError::Busy`],
/// a file that is no database is [`OpenError::NotHive`], and a damaged one is
/// [`OpenError::Damaged`].
fn opening(file: &Path, error: rusqlite::Error) -> OpenError {
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => {
            OpenError::Busy(file.to_owned())
        }
        Some(ErrorCode::NotADatabase) => OpenError::NotHive(file.to_owned()),
        Some(ErrorCode::DatabaseCorrupt) => OpenError::Damaged {
            file: file.to_owned(),
            problems: vec![error.to_string()],
        },
        _ => OpenError::Store(StoreError::new(error)),
    }
}

impl Writer for SqliteStore {
    fn store(&self) -> StoreId {
        self.id
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        let (store, damaged) = (self.id, self.damaged.clone());
        self.unit(core::convert::identity, |connection, _| {
            let made = savepoint(connection, "batch", |connection| {
                point!(BatchMarked);
                let of = read::Of {
                    store,
                    damaged: &damaged,
                };
                append::batch(connection, of, &batch)
            })?;
            point!(BatchReleased);
            Ok(made)
        })
    }

    fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError> {
        self.unit(core::convert::identity, |connection, _| {
            let claim = append::claim(connection, project, name, run).map_err(StoreError::new)?;
            point!(ClaimWritten);
            Ok(claim)
        })
    }
}

impl Blobs for SqliteStore {
    /// Writes the file of the body, and its row of `bodies` after it, in the group that is open
    /// or in a group of its own, which commits before it returns: a file without a row is a body
    /// that a later put of it finds, never a reference without a body. Inside a group whose
    /// transaction SQLite rolled back, it is refused, and it writes neither the file nor the row.
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        self.unit(BlobError::Store, |connection, files| {
            bodies::put(connection, files, &body)
        })
    }

    /// The body of a reference: its row of `bodies` says whether the store gave it and whether
    /// the body was removed, and its file gives it, held to its hash.
    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        bodies::get(&self.connection, &self.blobs, body)
    }
}

impl Store for SqliteStore {
    type Reader = SqliteReader;

    fn reader(&self) -> SqliteReader {
        SqliteReader {
            id: self.id,
            file: self.file.clone(),
            connection: Mutex::new(None),
            idle: Arc::downgrade(&self.idle),
            damaged: self.damaged.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::{Data, Stated, Version};
    use hive_core::id::{AgentId, NodeId, SessionId, TurnId};
    use hive_core::strategy::{changed_text, config, data, event_of, generators, unread_text};
    use hive_core::time::Timestamp;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home;
    use proptest::prelude::*;
    use proptest::sample::select;
    use proptest::strategy::ValueTree as _;
    use proptest::test_runner::TestRunner;
    use serde_json::{Value, json};

    use super::*;
    use crate::contract::{Counts, Entry, MemoryStore};
    use crate::log::writer::Log;

    /// The draw that makes the id of a store of these tests.
    fn made(seed: u64) -> Draw {
        let clock = SimulatedClock::new(Timestamp::MIN);
        draw(&clock, &SeededEntropy::new(seed)).expect("a seeded source never fails")
    }

    /// A home of the kit.
    fn home(word: &str) -> Home {
        Home::new(word).expect("a home of the kit")
    }

    /// Opens the store of a home with the migrations of this build, or fails the test.
    fn open(home: &Home, seed: u64) -> Opened {
        SqliteStore::open(
            home.folder(),
            made(seed),
            &Roots::default(),
            moving::Pause::none(),
        )
        .unwrap_or_else(|error| panic!("the store opens: {error}"))
    }

    /// Opens the store of a home with a list of migrations.
    fn open_with(home: &Home, migrations: &'static [Migration]) -> Result<Opened, OpenError> {
        SqliteStore::open_with(
            home.folder(),
            made(1),
            &Roots::default(),
            moving::Pause::none(),
            migrations,
            Care::ALL,
        )
    }

    /// The database file of a home.
    fn file_of(home: &Home) -> PathBuf {
        home.folder().join(FILE)
    }

    /// A connection of the test to a database file, which waits for no lock.
    fn connect(file: &Path) -> Connection {
        let connection = Connection::open(file).expect("the file opens");
        connection.busy_timeout(Duration::ZERO).expect("no wait");
        connection
    }

    /// The bytes of a file.
    fn bytes(file: &Path) -> Vec<u8> {
        std::fs::read(file).unwrap_or_else(|error| panic!("{} reads: {error}", file.display()))
    }

    /// The number that a statement gives.
    fn number(connection: &Connection, sql: &str) -> i64 {
        connection
            .query_row(sql, [], |row| row.get(0))
            .unwrap_or_else(|error| panic!("{sql}: {error}"))
    }

    /// The names of the tables of a database, in order.
    fn tables(connection: &Connection) -> Vec<String> {
        let mut names = connection
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
            .expect("the tables are listed");
        names
            .query_map([], |row| row.get(0))
            .expect("the tables are listed")
            .collect::<rusqlite::Result<_>>()
            .expect("the tables are listed")
    }

    /// The migrations of this build and one more after them, whose SQL is `sql`.
    fn with_one_more(sql: &'static str) -> &'static [Migration] {
        let mut migrations = schema::MIGRATIONS.to_vec();
        migrations.push(Migration {
            version: schema::known() + 1,
            name: "later",
            sql,
            then: None,
        });
        Box::leak(migrations.into_boxed_slice())
    }

    /// A file of 200 rows of 3,000 bytes, a page each, and its pages and free pages once the first
    /// `freed` rows are deleted, one at a time: each delete leaves the page of its row free.
    fn freed_file(home: &Home, name: &str, freed: i64) -> (Connection, i64, i64) {
        let connection = Connection::open(home.folder().join(name)).expect("the file opens");
        connection
            .execute_batch(
                "CREATE TABLE t (n INTEGER PRIMARY KEY, data BLOB NOT NULL); \
                 WITH RECURSIVE n (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < 200) \
                 INSERT INTO t SELECT n, zeroblob(3000) FROM n;",
            )
            .expect("the rows are written");
        for n in 1..=freed {
            connection
                .execute("DELETE FROM t WHERE n = ?1", [n])
                .expect("a row goes");
        }
        let (pages, free) = pages_and_free(&connection);
        (connection, pages, free)
    }

    /// The pages of a file and its free pages.
    fn pages_and_free(connection: &Connection) -> (i64, i64) {
        let count = |pragma: &str| {
            connection
                .query_row(pragma, [], |row| row.get::<_, i64>(0))
                .expect("the pragma reads")
        };
        (count("PRAGMA page_count"), count("PRAGMA freelist_count"))
    }

    /// The opening vacuums a file where a quarter of its pages or more stand free, and no other:
    /// of two files alike, the one with the fewest rows deleted that leave a quarter of its pages
    /// free is vacuumed and holds no free page after, and the one with a row fewer deleted, more
    /// than a fifth of its pages free, keeps them. A bound of a half, or of a twentieth, fails one
    /// of the two.
    #[test]
    fn the_opening_vacuums_a_file_from_a_quarter_of_its_pages_free() {
        let home = home("vacuum-quarter");
        let (probe, mut pages, mut free) = freed_file(&home, "probe.db", 0);
        assert_eq!(free, 0, "a file of no delete holds no free page");
        let mut freed = 0;
        while free * 4 < pages {
            freed += 1;
            probe
                .execute("DELETE FROM t WHERE n = ?1", [freed])
                .expect("a row goes");
            (pages, free) = pages_and_free(&probe);
        }
        drop(probe);
        let (above, pages, free) = freed_file(&home, "above.db", freed);
        assert!(
            free * 4 >= pages && free * 3 < pages,
            "a quarter of the pages and less than a third stand free: {free} of {pages}"
        );
        assert!(
            vacuum_freed(&above),
            "the file of a quarter free is vacuumed"
        );
        assert_eq!(
            pages_and_free(&above).1,
            0,
            "the vacuum leaves no free page"
        );

        let (below, pages, free) = freed_file(&home, "below.db", freed - 1);
        assert!(
            free * 4 < pages && free * 5 >= pages,
            "less than a quarter of the pages and a fifth or more stand free: {free} of {pages}"
        );
        assert!(
            !vacuum_freed(&below),
            "the file of less than a quarter free is not vacuumed"
        );
        assert_eq!(
            pages_and_free(&below),
            (pages, free),
            "the free pages stand"
        );
    }

    #[test]
    fn a_new_home_gets_a_store_of_the_last_version() {
        let home = home("store-new");
        let opened = open(&home, 1);
        assert!(opened.made, "the file is made");
        assert_eq!(
            opened.migrated, None,
            "a file that the opening made is no migration"
        );
        assert_eq!(opened.reread, Reread::default());
        assert_eq!(opened.checked, None, "a new file is not checked");
        let id = Writer::store(&opened.store);
        assert_eq!(id, StoreId::new(made(1)), "the id is the one of the draw");
        opened.store.close().expect("the store closes");

        let file = connect(&file_of(&home));
        assert_eq!(
            number(&file, "PRAGMA application_id"),
            i64::from(schema::APPLICATION_ID)
        );
        assert_eq!(
            number(&file, "PRAGMA user_version"),
            i64::from(schema::known())
        );
        let journal: String = file
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("the journal mode reads");
        assert_eq!(journal, "wal");
        assert_eq!(
            tables(&file),
            [
                "bodies",
                "bodies_owed",
                "changes",
                "differences",
                "events",
                "folded_data",
                "folded_groups",
                "folded_keys",
                "folded_marks",
                "folded_rows",
                "latest",
                "moved",
                "names",
                "pruned",
                "removed",
                "store"
            ]
        );
        drop(file);

        let again = open(&home, 2);
        assert!(!again.made, "the file is there");
        assert_eq!(
            Writer::store(&again.store),
            id,
            "the id is the one of the file"
        );
        assert_eq!(again.migrated, None);
        assert_eq!(
            again.checked, None,
            "a store that was closed is not checked"
        );
        again.store.close().expect("the store closes");
    }

    #[test]
    fn a_file_of_a_newer_hive_is_refused_and_left_as_it_was() {
        let home = home("store-newer");
        open(&home, 1).store.close().expect("the store closes");
        let newer = schema::known() + 1;
        connect(&file_of(&home))
            .pragma_update(None, "user_version", newer)
            .expect("the version is set");
        let before = bytes(&file_of(&home));
        match SqliteStore::open(
            home.folder(),
            made(1),
            &Roots::default(),
            moving::Pause::none(),
        ) {
            Err(OpenError::Schema(NotTaken::Newer { found, known })) => {
                assert_eq!((found, known), (newer, schema::known()));
            }
            other => panic!("a file of a newer Hive is refused, and the opening gave {other:?}"),
        }
        assert_eq!(bytes(&file_of(&home)), before, "the file is left as it was");
    }

    #[test]
    fn a_file_of_another_program_is_refused() {
        let home = home("store-other");
        connect(&file_of(&home))
            .execute_batch("CREATE TABLE notes (text TEXT)")
            .expect("another program makes its table");
        let before = bytes(&file_of(&home));
        match SqliteStore::open(
            home.folder(),
            made(1),
            &Roots::default(),
            moving::Pause::none(),
        ) {
            Err(OpenError::NotHive(file)) => assert_eq!(file, file_of(&home)),
            other => {
                panic!("a database of another program is refused, and the opening gave {other:?}")
            }
        }
        assert_eq!(bytes(&file_of(&home)), before, "the file is left as it was");

        let home = self::home("store-no-database");
        std::fs::write(file_of(&home), "notes of another program\n".repeat(64))
            .expect("the file is written");
        let before = bytes(&file_of(&home));
        match SqliteStore::open(
            home.folder(),
            made(1),
            &Roots::default(),
            moving::Pause::none(),
        ) {
            Err(OpenError::NotHive(file)) => assert_eq!(file, file_of(&home)),
            other => {
                panic!("a file that is no database is refused, and the opening gave {other:?}")
            }
        }
        assert_eq!(bytes(&file_of(&home)), before, "the file is left as it was");
    }

    #[test]
    fn a_migration_that_fails_leaves_the_file_as_it_was_and_its_copy_beside_it() {
        let home = home("store-migration");
        open(&home, 1).store.close().expect("the store closes");
        let before = bytes(&file_of(&home));
        let known = schema::known();

        // The later migration makes a table, and then fails.
        let failing = with_one_more(
            "CREATE TABLE later (one INTEGER) STRICT; INSERT INTO nowhere VALUES (1);",
        );
        match open_with(&home, failing) {
            Err(OpenError::Store(error)) => {
                let message = error.to_string();
                assert!(
                    message.contains(&format!("migration {}", known + 1)),
                    "the message names the migration: {message}"
                );
            }
            other => panic!("a migration that fails fails the opening, and it gave {other:?}"),
        }
        assert_eq!(bytes(&file_of(&home)), before, "the file is left as it was");
        // The store holds no change, so its copy is named for the change 0.
        let copy = copy_name(home.folder(), known, 0);
        assert!(
            !home
                .folder()
                .join(format!("{FILE}.before-{known}-0.part"))
                .exists(),
            "the copy is moved onto its name, and nothing of it is left beside it"
        );
        let copied = bytes(&copy);
        {
            let copy = connect(&copy);
            assert_eq!(number(&copy, "PRAGMA user_version"), i64::from(known));
            assert_eq!(
                number(&copy, "PRAGMA application_id"),
                i64::from(schema::APPLICATION_ID)
            );
            assert_eq!(tables(&copy), tables(&connect(&file_of(&home))));
        }

        // A later opening whose migration runs keeps the copy that is there.
        let passing = with_one_more("CREATE TABLE later (one INTEGER) STRICT;");
        let opened =
            open_with(&home, passing).unwrap_or_else(|error| panic!("the migration runs: {error}"));
        assert_eq!(
            opened.migrated,
            Some(Migrated {
                from: known,
                to: known + 1,
                copy: copy.clone(),
                vacuumed: false,
            })
        );
        opened.store.close().expect("the store closes");
        assert_eq!(bytes(&copy), copied, "the copy that was there is kept");
        let file = connect(&file_of(&home));
        assert_eq!(number(&file, "PRAGMA user_version"), i64::from(known + 1));
        assert!(tables(&file).contains(&"later".to_owned()));
    }

    /// The migrations of this build and one after them that fails.
    fn failing() -> &'static [Migration] {
        with_one_more("CREATE TABLE later (one INTEGER) STRICT; INSERT INTO nowhere VALUES (1);")
    }

    /// The migrations of this build and one after them that runs.
    fn passing() -> &'static [Migration] {
        with_one_more("CREATE TABLE later (one INTEGER) STRICT;")
    }

    /// The first texts of the sample `ep-7`.
    fn ep7(count: usize) -> Vec<String> {
        Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .take(count)
            .collect()
    }

    /// The state that a file of a store holds, its last change with its check, and the events
    /// that it holds.
    fn state_of(file: &Path) -> ((u64, Option<u32>), i64) {
        let connection = reading(file).expect("the file opens");
        let last = read::last(&connection).expect("the last change reads");
        (last, number(&connection, "SELECT held FROM store"))
    }

    /// Appends texts to the store of a home, as the build before the migration does, and gives
    /// the last change of the store with its check.
    fn appended_before(home: &Home, texts: &[String]) -> (u64, Option<u32>) {
        let mut store = open(home, 1).store;
        store
            .append(texts.to_vec())
            .expect("the texts are appended");
        let last = read::last(&store.connection).expect("the last change reads");
        store.close().expect("the store closes");
        last
    }

    /// The names of the indexes of the events that a file holds.
    fn events_indexes(file: &Path) -> Vec<String> {
        let connection = connect(file);
        let mut read = connection
            .prepare(
                "SELECT name FROM sqlite_schema WHERE type = 'index' AND tbl_name = 'events' \
                 AND name NOT LIKE 'sqlite%' ORDER BY name",
            )
            .expect("the schema reads");
        read.query_map([], |row| row.get(0))
            .and_then(|rows| rows.collect())
            .expect("the schema reads")
    }

    /// A home of the version before the index of the kinds, with events in it, gets the index at its
    /// next opening, and a read of a kind gives what it gave. An opening that the system stopped
    /// after the index was built and before the version was set leaves the file without it, as the
    /// two are one transaction, and the opening after it builds it.
    #[test]
    fn a_home_of_the_version_before_gets_the_index_of_the_kinds_also_after_a_stop() {
        let home = home("store-kind-index");
        let before = &schema::MIGRATIONS[..7];
        let mut store = open_with(&home, before)
            .unwrap_or_else(|error| panic!("the version before opens: {error}"))
            .store;
        store.append(ep7(200)).expect("the texts are appended");
        store.close().expect("the store closes");
        let held = ["events_again", "events_of_run", "events_of_session"];
        assert_eq!(events_indexes(&file_of(&home)), held);

        let stopped = Migration {
            sql: concat!(
                include_str!("../../migrations/0008-events-of-kind.sql"),
                "INSERT INTO nowhere VALUES (1);"
            ),
            ..schema::MIGRATIONS[7]
        };
        let stopped = Box::leak([before, &[stopped]].concat().into_boxed_slice());
        assert!(open_with(&home, stopped).is_err(), "the opening ends");
        assert_eq!(events_indexes(&file_of(&home)), held);

        let opened = open(&home, 1);
        let ran = opened.migrated.as_ref().map(|ran| (ran.from, ran.to));
        assert_eq!(ran, Some((7, schema::known())));
        let reader = opened.store.reader();
        let whole = NonZeroUsize::MAX;
        let every = reader.read(&Scope::All, None, whole).expect("it reads");
        let kind = KindName::try_from("turn.started".to_owned()).expect("a name of a kind");
        let of_kind = reader.of_kind(&kind, None, whole).expect("it reads");
        let changes = |page: &Page| -> Vec<u64> {
            let events = page.entries.iter().filter_map(Entry::event);
            events
                .filter(|event| event.stated.kind.as_ref() == Some(&kind))
                .map(|event| event.position.change().get())
                .collect()
        };
        assert!(!changes(&of_kind).is_empty(), "the texts hold the kind");
        assert_eq!(changes(&of_kind), changes(&every));
        opened.store.close().expect("the store closes");
        assert!(events_indexes(&file_of(&home)).contains(&"events_of_kind".to_owned()));
    }

    /// Finding 4 of the review: a migration fails, the build before appends more, and the
    /// migration then runs. The copy that the opening reports holds the file as the opening found
    /// it, with every event, and the copy that the failed migration made keeps its own name and
    /// what it held.
    #[test]
    fn the_copy_before_a_migration_holds_the_file_as_the_migration_found_it() {
        let home = home("store-copy-state");
        let known = schema::known();
        let texts = ep7(16);
        let first = appended_before(&home, &texts[..8]);
        assert!(open_with(&home, failing()).is_err(), "the migration fails");
        let earlier = copy_name(home.folder(), known, first.0);
        assert_eq!(state_of(&earlier), (first, 8));

        let second = appended_before(&home, &texts[8..]);
        assert_ne!(first, second);
        let opened = open_with(&home, passing())
            .unwrap_or_else(|error| panic!("the migration runs: {error}"));
        let copy = copy_name(home.folder(), known, second.0);
        assert_eq!(
            opened.migrated,
            Some(Migrated {
                from: known,
                to: known + 1,
                copy: copy.clone(),
                vacuumed: false,
            })
        );
        opened.store.close().expect("the store closes");
        assert_eq!(
            state_of(&copy),
            (second, 16),
            "the copy that is reported holds every event that the file held before the migration"
        );
        assert_eq!(
            state_of(&earlier),
            (first, 8),
            "the copy of an earlier state is left as it was"
        );
        let mut beside: Vec<PathBuf> = std::fs::read_dir(home.folder())
            .expect("the home lists")
            .map(|entry| entry.expect("an entry of the home").path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("hive.db.before"))
            })
            .collect();
        beside.sort();
        let mut copies = vec![earlier, copy];
        copies.sort();
        assert_eq!(
            beside, copies,
            "beside the file stand the two copies, and nothing of their making or their reading"
        );
    }

    /// A migration that fails and is tried again with no change of the file between them reuses
    /// the copy that the first made: the copy is written once, counted at its point, and the
    /// opening whose migration runs reports it.
    #[test]
    fn a_migration_tried_again_with_no_change_between_writes_its_copy_once() {
        let home = home("store-copy-again");
        let known = schema::known();
        let last = appended_before(&home, &ep7(8));
        let copy = copy_name(home.folder(), known, last.0);
        let written = points::visits(points::Point::CopyWritten);
        for _ in 0..2 {
            assert!(open_with(&home, failing()).is_err(), "the migration fails");
        }
        let copied = bytes(&copy);
        let opened = open_with(&home, passing())
            .unwrap_or_else(|error| panic!("the migration runs: {error}"));
        assert_eq!(
            opened.migrated.map(|migrated| migrated.copy),
            Some(copy.clone())
        );
        opened.store.close().expect("the store closes");
        assert_eq!(
            points::visits(points::Point::CopyWritten) - written,
            1,
            "three openings that migrate the same state write one copy"
        );
        assert_eq!(
            bytes(&copy),
            copied,
            "the copy is the one that was made first"
        );
    }

    /// A file under the name of the copy that holds another state, or no store at all, is not
    /// taken for the copy: the opening makes the copy again over it, through its part and the
    /// move, and the copy then holds the state of the file.
    #[test]
    fn a_copy_under_the_name_that_holds_another_state_is_made_again() {
        let home = home("store-copy-other");
        let known = schema::known();
        let texts = ep7(8);

        // A copy of the store after four of the texts, under the name of the store after eight.
        let mut store = open(&home, 1).store;
        store
            .append(texts[..4].to_vec())
            .expect("the texts are appended");
        let other = home.folder().join("a copy of another state");
        backup::backup(&file_of(&home), &other).expect("a copy of the store");
        store
            .append(texts[4..].to_vec())
            .expect("the texts are appended");
        let last = read::last(&store.connection).expect("the last change reads");
        store.close().expect("the store closes");
        let copy = copy_name(home.folder(), known, last.0);

        // No store under the name: the failing migration makes the copy again over it.
        std::fs::write(&copy, "a file that is no store\n").expect("the file is written");
        let written = points::visits(points::Point::CopyWritten);
        assert!(open_with(&home, failing()).is_err(), "the migration fails");
        assert_eq!(points::visits(points::Point::CopyWritten) - written, 1);
        assert_eq!(state_of(&copy), (last, 8));

        // Another state under the name: the migration that runs makes the copy again over it.
        let held = state_of(&other);
        assert_ne!(held.0, last, "the other copy holds another state");
        std::fs::rename(&other, &copy).expect("the other copy takes the name");
        let opened = open_with(&home, passing())
            .unwrap_or_else(|error| panic!("the migration runs: {error}"));
        assert_eq!(
            opened.migrated.map(|migrated| migrated.copy),
            Some(copy.clone())
        );
        opened.store.close().expect("the store closes");
        assert_eq!(points::visits(points::Point::CopyWritten) - written, 2);
        assert_eq!(state_of(&copy), (last, 8));
        assert!(
            !home
                .folder()
                .join(format!("{FILE}.before-{known}-{}.part", last.0))
                .exists(),
            "nothing of the copy is left beside it"
        );
    }

    /// D11: the opening gives its pause to the move of the copy before a migration. On Windows a
    /// copy of another state under the name, which another program holds open and lets go at the
    /// second pause, is replaced at the third try, and the copy then holds the state of the file.
    /// Linux and macOS replace it at the first.
    #[test]
    fn the_copy_before_a_migration_waits_with_the_pause_of_the_opening() {
        let home = home("store-copy-held");
        let last = appended_before(&home, &ep7(4));
        let copy = copy_name(home.folder(), schema::known(), last.0);
        std::fs::write(&copy, "a copy of another state\n").expect("the file is written");
        let mut open = std::fs::OpenOptions::new();
        open.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            /// `FILE_SHARE_READ`: others may read the file, and neither write, move nor remove it.
            const SHARE_READ: u32 = 1;
            open.share_mode(SHARE_READ);
        }
        let holder = std::sync::Arc::new(Mutex::new(Some(
            open.open(&copy).expect("the copy is held"),
        )));
        let letting = std::sync::Arc::clone(&holder);
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counted = std::sync::Arc::clone(&calls);
        let pause = moving::Pause::new(move |_| {
            if counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 == 2 {
                *letting.lock().expect("no panic held the lock") = None;
            }
        });
        let opened = SqliteStore::open_with(
            home.folder(),
            made(1),
            &Roots::default(),
            pause,
            passing(),
            Care::ALL,
        )
        .unwrap_or_else(|error| panic!("the migration runs: {error}"));
        opened.store.close().expect("the store closes");
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::SeqCst),
            if cfg!(windows) { 2 } else { 0 },
            "the pauses of the opening before the try that moved"
        );
        assert_eq!(state_of(&copy), (last, 4));
        drop(holder);
    }

    /// The texts of the starts of two runs of one project under one name, each read in full.
    fn two_starts_under_one_name() -> Vec<String> {
        let generator = generators()
            .into_iter()
            .find(|generator| generator.name == "run.started")
            .expect("hive-core has a generator of run.started");
        let mut runner = TestRunner::new(config());
        let mut starts: Vec<Value> = (0..2)
            .map(|_| {
                let event = event_of(generator.data.clone())
                    .new_tree(&mut runner)
                    .expect("a start is drawn")
                    .current();
                serde_json::to_value(&event).expect("an event is JSON")
            })
            .collect();
        let (project, name) = (
            starts[0]["data"]["project"].clone(),
            starts[0]["data"]["name"].clone(),
        );
        starts[1]["data"]["project"] = project;
        starts[1]["data"]["name"] = name;
        assert_ne!(
            starts[0]["run"], starts[1]["run"],
            "the starts are of two runs"
        );
        starts.iter().map(Value::to_string).collect()
    }

    /// The event of a text as this build reads it, and what the text states of its envelope.
    fn read_text(text: &str) -> (ReadEvent, Stated) {
        let raw = RawValue::from_string(text.to_owned()).expect("the text is JSON");
        ReadEvent::from_text_stated(raw).expect("the text is an event")
    }

    #[test]
    fn an_opening_claims_the_names_of_the_starts_it_now_reads() {
        let home = home("store-reread");
        let opened = open(&home, 1);
        let id = Writer::store(&opened.store);
        opened.store.close().expect("the store closes");

        // A build before this one stored two starts under one name and could not read them.
        let starts = two_starts_under_one_name();
        {
            let file = connect(&file_of(&home));
            file.execute_batch("BEGIN").expect("a transaction");
            let mut before = id.as_uuid().as_bytes().to_vec();
            for (change, text) in (1_i64..).zip(&starts) {
                let check = append::check_of(&before, text);
                file.execute(append::CHANGE, params![change, check])
                    .expect("the change is written");
                let (_, stated) = read_text(text);
                append::write_event(
                    &mut file.prepare(append::EVENT).expect("a statement"),
                    change,
                    change,
                    &stated,
                    true,
                    text,
                )
                .expect("the event is written");
                before = check.to_be_bytes().to_vec();
            }
            file.execute_batch(
                "UPDATE store SET last = 2, held = 2, unread = 2, kinds = zeroblob(32); COMMIT",
            )
            .expect("the counts and the mark of the build before are written");
        }

        let opened = open(&home, 1);
        assert_eq!(
            opened.reread,
            Reread {
                read: 2,
                claimed: 1,
                contested: 1,
                unread: 0,
            }
        );
        let store = opened.store;
        let counts = read::counts(&store.connection).expect("the counts read");
        assert_eq!((counts.held, counts.unread, counts.contested), (2, 0, 1));
        assert_eq!(
            number(
                &store.connection,
                "SELECT count(*) FROM events WHERE unread = 1"
            ),
            0
        );
        let (first, _) = read_text(&starts[0]);
        let (project, name, run) = append::start_of(&first).expect("the first text is a start");
        let holder: [u8; 16] = store
            .connection
            .query_row(
                append::NAME_HOLDER,
                params![project.as_bytes(), name.as_str()],
                |row| row.get(0),
            )
            .expect("the name is held");
        assert_eq!(holder, *run.as_bytes(), "the name is the first start's");
        store.close().expect("the store closes");

        assert_eq!(
            open(&home, 1).reread,
            Reread::default(),
            "nothing is read again twice"
        );
    }

    /// The first texts of the sample `ep-7`, among them one of the kind `later.thing`, which this
    /// build does not read.
    fn ep_7_with_a_later_kind() -> Vec<String> {
        let texts: Vec<String> = Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .take(70)
            .collect();
        assert!(
            texts
                .iter()
                .any(|text| text.contains(r#""kind":"later.thing""#)),
            "the first texts of ep-7 hold an event of a later kind"
        );
        texts
    }

    /// The counts that the store in memory gives for some batches.
    fn counts_in_memory(id: StoreId, batches: &[Vec<String>]) -> Counts {
        let mut memory = MemoryStore::new(id);
        for batch in batches {
            memory
                .append(batch.clone())
                .expect("the store in memory appends");
        }
        memory
            .reader()
            .counts()
            .expect("the store in memory counts")
    }

    /// What a later build's opening writes, as far as this build sees it: the later build reads
    /// every held event, so it marks each read and counts none unread, and writes its own mark.
    fn opened_by_a_later_build(home: &Home) {
        connect(&file_of(home))
            .execute_batch(
                "BEGIN; UPDATE events SET unread = 0; UPDATE store SET unread = 0, kinds = randomblob(32); COMMIT",
            )
            .expect("the later build's reread is written");
    }

    #[test]
    fn the_mark_of_the_kinds_lists_every_kind_of_this_build_once() {
        let schema = hive_core::schema::event();
        let listed = listed(schema.as_value());
        let mut names: Vec<&str> = listed.iter().map(|(name, _)| *name).collect();
        names.dedup();
        let mut known = Data::KINDS.to_vec();
        known.sort_unstable();
        assert_eq!(names, known, "the schema lists each kind of the build once");
        assert!(listed.iter().all(|(_, version)| *version >= 1));
        assert_eq!(mark_of(&listed), *kinds());
        // A build with one kind in its next version, or with one kind more, has another mark.
        let mut next = listed.clone();
        next[0].1 += 1;
        assert_ne!(mark_of(&next), *kinds());
        let mut more = listed.clone();
        more.push(("later.thing", 1));
        assert_ne!(mark_of(&more), *kinds());
    }

    /// The reviewer's case: a later build reads an event of `later.thing` and marks it read, then
    /// this build opens the file. It cannot read the event, so the store counts it unread, as the
    /// store in memory does for the same texts.
    #[test]
    fn an_opening_after_a_later_build_counts_the_events_that_this_build_cannot_read() {
        let home = home("store-later-build");
        let texts = ep_7_with_a_later_kind();
        let mut store = open(&home, 1).store;
        let id = Writer::store(&store);
        store.append(texts.clone()).expect("the texts are held");
        store.close().expect("the store closes");
        let memory = counts_in_memory(id, &[texts]);
        assert!(memory.unread >= 1, "{memory:?}");

        opened_by_a_later_build(&home);
        assert_eq!(whole(&home).unread, 0, "the later build reads all");

        let opened = open(&home, 1);
        assert_eq!(
            (opened.reread.read, opened.reread.unread),
            (0, memory.unread)
        );
        assert_eq!(opened.store.counts().expect("the counts read"), memory);
        opened.store.close().expect("the store closes");
        assert_eq!(whole(&home), memory);
    }

    /// An opening whose mark is the one in the store's row reads nothing again: a mark of an event
    /// that is not this build's is left as it stands.
    #[test]
    fn an_opening_with_the_same_mark_reads_nothing_again() {
        let home = home("store-same-mark");
        let mut store = open(&home, 1).store;
        store
            .append(ep_7_with_a_later_kind())
            .expect("the texts are held");
        store.close().expect("the store closes");
        // The marks are set as no build reads them, and the mark of the row is left this build's.
        connect(&file_of(&home))
            .execute_batch("UPDATE events SET unread = 0; UPDATE store SET unread = 0")
            .expect("the marks are written");

        let opened = open(&home, 1);
        assert_eq!(opened.reread, Reread::default());
        assert_eq!(opened.store.counts().expect("the counts read").unread, 0);
        opened.store.close().expect("the store closes");
    }

    /// A file that goes forward to a later build and back again, with texts appended by this build
    /// between: at each opening of this build, every count of the store is the one of the store in
    /// memory for the same texts, and the full check holds the count of the unread events to the
    /// marks of the events. The texts hold a start under a name that another run holds, a text
    /// that comes twice and a text that is no event, so that no count is 0 but `replaced` and
    /// `differing`.
    #[test]
    fn a_file_that_goes_forward_and_back_counts_as_the_store_in_memory_each_time() {
        let home = home("store-forward-back");
        let mut runner = TestRunner::new(config());
        let mut drawn = |strategy: BoxedStrategy<String>| {
            strategy
                .new_tree(&mut runner)
                .expect("a text is drawn")
                .current()
        };
        let mut first = ep_7_with_a_later_kind();
        let again = first
            .iter()
            .find(|text| !text.contains(r#""kind":"run.started""#))
            .expect("a text of ep-7 that starts no run")
            .clone();
        first.extend(two_starts_under_one_name());
        first.extend([again, "this text is no event".to_owned()]);
        let mut batches = vec![first];
        let mut store = open(&home, 1).store;
        let id = Writer::store(&store);
        store
            .append(batches[0].clone())
            .expect("the texts are appended");
        store.close().expect("the store closes");
        let memory = counts_in_memory(id, &batches);
        assert!(
            memory.unread >= 1
                && memory.contested == 1
                && memory.kept_out >= 1
                && memory.refused == 1,
            "{memory:?}"
        );
        for round in 0..3 {
            opened_by_a_later_build(&home);
            let mut store = open(&home, 1).store;
            assert_eq!(
                store.counts().expect("the counts read"),
                counts_in_memory(id, &batches),
                "back from the later build, round {round}"
            );
            // This build appends between: an event that it reads, and two that it cannot.
            let batch = vec![
                drawn(
                    event_of(data())
                        .prop_map(|event| serde_json::to_string(&event).expect("an event is JSON"))
                        .boxed(),
                ),
                drawn(unread_text().prop_map(|(text, _)| text).boxed()),
                drawn(unread_text().prop_map(|(text, _)| text).boxed()),
            ];
            store.append(batch.clone()).expect("the batch is held");
            batches.push(batch);
            store.close().expect("the store closes");
            let memory = counts_in_memory(id, &batches);
            assert_eq!(whole(&home), memory, "after the appends, round {round}");
            assert_eq!(
                open(&home, 1).reread,
                Reread::default(),
                "an opening of this build again reads nothing, round {round}"
            );
            assert_eq!(whole(&home), memory);
        }
    }

    /// The counts of the store, where its full check finds nothing wrong.
    fn whole(home: &Home) -> Counts {
        let integrity =
            backup::check(&file_of(home), backup::Depth::Full).expect("the file is checked");
        assert_eq!(integrity.problems, Vec::<String>::new());
        integrity.counts
    }

    /// The mark of the kinds of the later build of these tests.
    const LATER: [u8; 32] = [7; 32];

    /// A text with its version one later than this build writes: this build keeps it unread.
    fn one_version_later(text: &str) -> String {
        let mut value: Value = serde_json::from_str(text).expect("a text is JSON");
        let version = value["version"].as_u64().expect("a text has a version");
        value["version"] = (version + 1).into();
        value.to_string()
    }

    /// How the later build of these tests reads a text: as this build, and a start of a run of the
    /// later version as its form of this version, which this build cannot read.
    fn read_by_the_later_build(version: u64) -> impl Fn(String) -> Option<ReadEvent> + Sync {
        move |text: String| {
            let mut value: Value = serde_json::from_str(&text).ok()?;
            if value["kind"] == json!("run.started")
                && value["version"].as_u64() == Some(version + 1)
            {
                value["version"] = version.into();
            }
            read_held(value.to_string())
        }
    }

    /// The later build opens the file: it reads the held events again by its own reading, in the
    /// transaction of an opening, and writes its mark.
    fn opened_by_the_later_build(home: &Home, version: u64) -> Reread {
        let file = connect(&file_of(home));
        file.execute_batch("BEGIN IMMEDIATE")
            .expect("a transaction");
        let (read, means) = (read_by_the_later_build(version), reread::Means::here());
        let reread = reread_by(&file, &file_of(home), &LATER, read, means)
            .expect("the later build reads the events again");
        file.execute_batch("COMMIT").expect("the opening commits");
        reread
    }

    /// The counts of the store and the run that holds a name, as a reader of the file reads them.
    fn counts_and_holder(
        home: &Home,
        project: ProjectId,
        name: &RunName,
    ) -> (Counts, Option<RunId>) {
        let file = connect(&file_of(home));
        let counts = read::counts(&file).expect("the counts read");
        let holder = read::run_named(&file, project, name).expect("the name is read");
        (counts, holder)
    }

    /// The counts of the store in memory for some batches, and the run that holds a name there.
    fn in_memory(
        id: StoreId,
        batches: &[Vec<String>],
        project: ProjectId,
        name: &RunName,
    ) -> (Counts, Option<RunId>) {
        let mut memory = MemoryStore::new(id);
        for batch in batches {
            memory
                .append(batch.clone())
                .expect("the store in memory appends");
        }
        let reader = memory.reader();
        (
            reader.counts().expect("the store in memory counts"),
            reader
                .run_named(project, name)
                .expect("the store in memory reads the name"),
        )
    }

    /// Two starts under one name, the second of a later version, and the version that this build
    /// writes of a start.
    fn a_start_and_a_later_one() -> (String, String, String, u64) {
        let starts = two_starts_under_one_name();
        let version: Value = serde_json::from_str(&starts[1]).expect("a start is JSON");
        let version = version["version"].as_u64().expect("a start has a version");
        let later = one_version_later(&starts[1]);
        assert!(
            read_held(later.clone()).is_none(),
            "this build keeps the start of a later version unread"
        );
        let [first, second]: [String; 2] = starts.try_into().expect("two starts");
        (first, second, later, version)
    }

    /// D17 of B08: a start of a later version under a name that a start of this version holds.
    /// The later build reads it and counts it contested, this build cannot read it and counts
    /// nothing, and going back and forward twice, each opening counts as the store in memory of its
    /// build counts the same texts. The name stays with the start of this version.
    #[test]
    fn a_contested_start_of_a_later_version_counts_as_the_store_in_memory_each_way() {
        let home = home("store-contested-later");
        let (first, second, later, version) = a_start_and_a_later_one();
        let (project, name, run) = {
            let (event, _) = read_text(&first);
            let (project, name, run) = append::start_of(&event).expect("a start");
            (project, name.clone(), run)
        };
        let mut store = open(&home, 1).store;
        let id = Writer::store(&store);
        store
            .append(vec![first.clone(), later.clone()])
            .expect("the starts are appended");
        store.close().expect("the store closes");
        let here = in_memory(id, &[vec![first.clone(), later]], project, &name);
        let there = in_memory(id, &[vec![first, second]], project, &name);
        assert_eq!((here.0.contested, there.0.contested), (0, 1));
        assert_eq!((here.1, there.1), (Some(run), Some(run)));
        assert_eq!(counts_and_holder(&home, project, &name), here);

        for round in 0..2 {
            let forward = opened_by_the_later_build(&home, version);
            assert_eq!((forward.read, forward.contested), (1, 1), "round {round}");
            assert_eq!(
                counts_and_holder(&home, project, &name),
                there,
                "forward, round {round}"
            );
            let back = open(&home, 1);
            assert_eq!((back.reread.unread, back.reread.contested), (1, 0));
            back.store.close().expect("the store closes");
            assert_eq!(
                counts_and_holder(&home, project, &name),
                here,
                "back, round {round}"
            );
            assert_eq!(whole(&home), here.0);
        }
    }

    /// A name that a start of a later version holds stays with its run when the file goes back to
    /// this build, which cannot read that start: a name is never given to another run. So a start
    /// of this version under it, appended after, is contested in this build, where the store in
    /// memory of this build, which never read the later start, gives the name to it. The count is
    /// still made again from the held events at each opening, and never added to.
    #[test]
    fn a_name_that_a_start_of_a_later_version_holds_stays_with_its_run_after_going_back() {
        let home = home("store-later-holds");
        let (first, second, later, version) = a_start_and_a_later_one();
        let (project, name, run, holder) = {
            let (event, _) = read_text(&first);
            let (project, name, run) = append::start_of(&event).expect("a start");
            let (second, _) = read_text(&second);
            let (_, _, holder) = append::start_of(&second).expect("a start");
            (project, name.clone(), run, holder)
        };
        let mut store = open(&home, 1).store;
        let id = Writer::store(&store);
        store
            .append(vec![later.clone()])
            .expect("the later start is appended");
        store.close().expect("the store closes");
        opened_by_the_later_build(&home, version);

        let mut store = open(&home, 1).store;
        store
            .append(vec![first.clone()])
            .expect("the start of this version is appended");
        store.close().expect("the store closes");
        let here = in_memory(id, &[vec![later], vec![first.clone()]], project, &name);
        assert_eq!(
            here.1,
            Some(run),
            "the store in memory gives the name to the start it reads"
        );
        for round in 0..2 {
            let (counts, held_by) = counts_and_holder(&home, project, &name);
            assert_eq!(held_by, Some(holder), "back, round {round}");
            assert_eq!(counts.contested, 1, "back, round {round}");
            assert_eq!(
                Counts {
                    contested: here.0.contested,
                    ..counts
                },
                here.0,
                "every other count is the store in memory's, round {round}"
            );
            opened_by_the_later_build(&home, version);
            let there = in_memory(
                id,
                &[vec![second.clone()], vec![first.clone()]],
                project,
                &name,
            );
            assert_eq!(
                counts_and_holder(&home, project, &name),
                there,
                "forward, round {round}"
            );
            open(&home, 1).store.close().expect("the store closes");
        }
    }

    #[test]
    fn no_crate_but_the_store_names_sqlite() {
        let store = Path::new(env!("CARGO_MANIFEST_DIR"));
        let crates = store.parent().expect("the folder of the crates");
        let mut read = 0;
        let mut named = Vec::new();
        let mut folders = vec![crates.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let entries = std::fs::read_dir(&folder)
                .unwrap_or_else(|error| panic!("{} lists: {error}", folder.display()));
            for entry in entries {
                let path = entry.expect("an entry of the folder").path();
                if path == store || path.file_name().is_some_and(|name| name == "target") {
                    continue;
                }
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let manifest = path.file_name().is_some_and(|name| name == "Cargo.toml");
                let rust = path.extension().is_some_and(|extension| extension == "rs");
                if !manifest && !rust {
                    continue;
                }
                read += 1;
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("{} reads: {error}", path.display()));
                if text.contains("rusqlite") || text.contains("libsqlite3") {
                    named.push(path);
                }
            }
        }
        assert!(
            read > 100,
            "the walk read every crate, and found {read} files"
        );
        assert!(
            named.is_empty(),
            "only hive-store names SQLite, and these files name it too: {named:?}"
        );
    }

    #[test]
    fn the_sqlite_of_the_binary_is_3_54_1() {
        assert_eq!(rusqlite::version(), "3.54.1");
        assert_eq!(rusqlite::version_number(), 3_054_001);
    }

    #[test]
    fn an_unclean_stop_is_checked_at_the_next_opening() {
        let home = home("store-unclean");
        // No close: the mark of a clean stop is not written.
        drop(open(&home, 1).store);
        let again = open(&home, 1);
        assert_eq!(
            again.checked,
            Some(backup::Integrity {
                schema: schema::known(),
                counts: Counts::default(),
                problems: Vec::new(),
                damaged: Vec::new(),
            })
        );
        // Nobody read the log, so nobody knows yet whether an index agrees with it.
        again.store.close().expect("the store closes");
        let again = open(&home, 1);
        assert!(again.checked.is_some(), "the file is checked once more");
        assert!(the_log(&again.store).is_empty());
        again.store.close().expect("the store closes");
        assert_eq!(open(&home, 1).checked, None, "a clean stop is not checked");
    }

    /// The whole log, as the start of the daemon takes it.
    fn the_log(store: &SqliteStore) -> Vec<crate::contract::Stored> {
        let ahead = store.log_ahead();
        let page = ahead.read(&Scope::All, None, NonZeroUsize::MAX);
        let page = page.expect("the log reads");
        assert!(!page.more, "one page holds it");
        let events = page.entries.iter().filter_map(Entry::event);
        events.cloned().collect()
    }

    /// Each index is asked for from the version of the schema that brought it, so a store of an older one opens.
    #[test]
    fn each_index_of_the_events_came_with_its_version_of_the_schema() {
        for known in 1..=schema::MIGRATIONS.len() {
            let connection = Connection::open_in_memory().expect("it opens");
            migrate(&connection, &schema::MIGRATIONS[..known]).expect("the schema is made");
            for index in Index::ALL {
                let sql = format!("SELECT count(*) FROM ({})", index.entries());
                let is_there = connection.prepare(&sql).is_ok();
                let version = schema::MIGRATIONS[known - 1].version;
                assert_eq!(is_there, index.since() <= version, "{version}: {index}");
            }
        }
    }

    /// A store of each schema up to that of this build opens with every event, also after a stop that was not clean: the
    /// opening looks at the file before the migrations, and asks for nothing that came with a later one. The check and the
    /// copy of the file ask for nothing of that either, also where a row does not read.
    #[test]
    fn a_store_of_each_older_schema_opens_whatever_the_stop_before_was() {
        let mut texts = ep7(65);
        let next = texts.pop().expect("a text");
        for known in 1..=schema::MIGRATIONS.len() {
            for (is_clean, is_hurt) in [(true, false), (false, false), (true, true)] {
                let what = format!("the schema {known}, clean {is_clean}, a damaged row {is_hurt}");
                let home = home("store-older");
                let before = open_with(&home, &schema::MIGRATIONS[..known]);
                let mut store = before.expect("the store of the schema opens").store;
                let appended = store.append(texts.clone());
                appended.expect("the texts are appended");
                let counts = store.reader().counts().expect("the counts read");
                if is_hurt {
                    let sql = "UPDATE events SET text = 'no JSON' WHERE change = 20";
                    let made = store.connection.execute(sql, []).expect("it is written");
                    assert_eq!(made, 1);
                }
                match is_clean {
                    true => store.close().expect("the store closes"),
                    // No close: the mark of a clean stop is not written.
                    false => drop(store),
                }
                let file = file_of(&home);
                let found = backup::check(&file, backup::Depth::Full).expect("the file is checked");
                assert_eq!(found.schema as usize, known, "{what}");
                let of_the_row =
                    |problem: &String| problem.starts_with("the row of the change 20, ");
                assert!(found.problems.iter().all(of_the_row), "{what}: {found:?}");
                assert_eq!(found.damaged.len(), usize::from(is_hurt), "{what}");
                let into = home.folder().join("a-copy.db");
                let copied = backup::backup(&file, &into);
                let copied = copied.unwrap_or_else(|error| panic!("{what}: {error}"));
                assert_eq!((copied.unread, copied.lacks), (usize::from(is_hurt), 0));

                let opened = open_with(&home, schema::MIGRATIONS);
                let opened = opened.unwrap_or_else(|error| panic!("{what}: {error}"));
                assert_eq!(opened.checked.is_none(), is_clean, "{what}");
                let ran = opened.migrated.map(|ran| (ran.from as usize, ran.to));
                let is_older = known < schema::MIGRATIONS.len();
                assert_eq!(ran, is_older.then_some((known, schema::known())), "{what}");
                let mut store = opened.store;
                let ids = |events: &[crate::contract::Stored]| -> Vec<uuid::Uuid> {
                    events.iter().map(|event| event.stated.id).collect()
                };
                let log = the_log(&store);
                assert_eq!(log.len() as u64, counts.held, "{what}");
                let now = store.reader().counts().expect("the counts read");
                assert_eq!(now.unread, counts.unread + u64::from(is_hurt), "{what}");
                assert_eq!(
                    (now.held, now.replaced, now.differing),
                    (counts.held, 0, 0),
                    "{what}"
                );
                let damaged = store.damaged_rows();
                assert_eq!(damaged.count(), u64::from(is_hurt), "{what}");
                assert_eq!(damaged.indexes(), [], "{what}");
                let taken = store.append(vec![next.clone()]).expect("it is taken");
                assert!(matches!(taken[..], [Appended::New(_)]), "{what}: {taken:?}");
                let last = ids(&the_log(&store));
                assert_eq!(last[..log.len()], ids(&log)[..], "{what}");
                assert_eq!(last.len(), log.len() + 1, "{what}");
                store.close().expect("the store closes");
                let opened = open_with(&home, schema::MIGRATIONS).expect("the store opens");
                assert!(opened.checked.is_none(), "{what}: it stopped cleanly");
            }
        }
    }

    /// A store lost an index that its schema has. After a stop that was not clean it is refused, whatever its schema is, and
    /// nothing of the file changes: what the index could say of the last writes is gone.
    #[test]
    fn a_store_that_lost_an_index_of_its_schema_is_refused_after_a_stop_that_was_not_clean() {
        let names = [
            ("events_of_kind", 8),
            ("events_of_run", 1),
            ("events_of_session", 1),
        ];
        for known in 1..=schema::MIGRATIONS.len() {
            for (name, since) in names {
                if known < since {
                    continue;
                }
                let home = home("store-lost-index");
                let before = open_with(&home, &schema::MIGRATIONS[..known]);
                let mut store = before.expect("the store of the schema opens").store;
                store.append(ep7(8)).expect("the texts are appended");
                let gone = store
                    .connection
                    .execute_batch(&format!("DROP INDEX {name}"));
                gone.expect("the index goes");
                drop(store);
                let refused = open_with(&home, schema::MIGRATIONS);
                let why = refused.expect_err("the store is refused").to_string();
                assert!(why.contains(name), "the schema {known}, {name}: {why}");
                let version =
                    connect(&file_of(&home))
                        .query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0));
                assert_eq!(version.expect("the version reads") as usize, known);
            }
        }
    }

    /// D1 and D21.3: the store that the daemon opens syncs each commit of its writer thread that a
    /// job asks to sync, with the journal of write-ahead: `synchronous` is FULL, and on macOS
    /// `fullfsync` and `checkpoint_fullfsync` are on, so that the drive flushes its cache too. It
    /// syncs the file of each body that it puts as well. A group of jobs handed as written commits
    /// under NORMAL, which syncs at a checkpoint and not at a commit. The stores that the tests of
    /// what the store keeps open (`SqliteStore::open_for_a_test`) sync nothing, so this is the test
    /// that holds the sync. It holds the temporary storage as well: in memory on the writer's
    /// connection once it is open (`temp_store` MEMORY), and the default of SQLite on a reader's
    /// and a pinned reader's ([`Temporary`]).
    #[test]
    fn a_store_opened_as_the_daemon_opens_it_syncs_each_commit_that_a_job_asks_to_sync() {
        let home = home("store-synced");
        let store = open(&home, 1).store;
        let (log, running) =
            Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
        let (level, levels) = std::sync::mpsc::channel();
        log.run_as(
            Durability::Written,
            |store: &mut SqliteStore| Ok(number(&store.connection, "PRAGMA synchronous")),
            move |read| {
                let _ = level.send(read.map_err(|error| error.to_string()));
            },
        )
        .expect("the job is queued");
        let written = levels
            .recv_timeout(Duration::from_secs(60))
            .expect("the job was answered within the wait")
            .expect("the job read the setting of the connection");
        let (answer, answered) = std::sync::mpsc::channel();
        log.run(
            |store: &mut SqliteStore| {
                store
                    .put(crate::blobs::clean::passed(b"a body that the daemon puts"))
                    .map_err(StoreError::new)?;
                let connection = &store.connection;
                let journal: String = connection
                    .query_row("PRAGMA journal_mode", [], |row| row.get(0))
                    .map_err(StoreError::new)?;
                Ok((
                    journal,
                    number(connection, "PRAGMA synchronous"),
                    number(connection, "PRAGMA fullfsync"),
                    number(connection, "PRAGMA checkpoint_fullfsync"),
                    store.blobs.bodies_synced(),
                    number(connection, "PRAGMA temp_store"),
                ))
            },
            move |read| {
                let _ = answer.send(read.map_err(|error| error.to_string()));
            },
        )
        .expect("the job is queued");
        let (journal, synchronous, fullfsync, checkpoint, bodies, temporary) = answered
            .recv_timeout(Duration::from_secs(60))
            .expect("the job was answered within the wait")
            .expect("the job read the settings of the connection");
        let store = running
            .stop()
            .expect("the writer thread gives the store back");
        let reader = store.open_reader().expect("a reader opens");
        let read = number(
            reader
                .connection
                .lock()
                .expect("the reader's connection is not poisoned")
                .as_ref()
                .expect("the reader holds its connection"),
            "PRAGMA temp_store",
        );
        let pinned = store.pinned().expect("a pinned reader opens");
        let held = number(
            &pinned
                .connection
                .lock()
                .expect("the pinned reader's connection is not poisoned"),
            "PRAGMA temp_store",
        );
        drop((reader, pinned));
        store.close().expect("the store closes");
        /// The number of `synchronous` for FULL.
        const FULL: i64 = 2;
        /// The number of `synchronous` for NORMAL.
        const NORMAL: i64 = 1;
        let macos = i64::from(cfg!(target_os = "macos"));
        assert_eq!(journal, "wal");
        assert_eq!(
            synchronous, FULL,
            "the writer syncs each commit that a job asks to sync (2 is FULL, 1 NORMAL, 0 OFF)"
        );
        assert_eq!(
            written, NORMAL,
            "the writer syncs no commit of jobs handed as written"
        );
        assert_eq!(
            (fullfsync, checkpoint),
            (macos, macos),
            "the drive flushes its cache at each sync on macOS, and the other systems ask nothing more"
        );
        assert_eq!(
            bodies, 1,
            "the store syncs the file of the body that it puts"
        );
        /// The number of `temp_store` for the default of SQLite.
        const DEFAULT: i64 = 0;
        /// The number of `temp_store` for MEMORY.
        const MEMORY: i64 = 2;
        assert_eq!(
            (temporary, read, held),
            (MEMORY, DEFAULT, DEFAULT),
            "the writer keeps its temporary storage in memory, and a reader and a pinned reader \
             keep the default (0 is DEFAULT, 1 FILE, 2 MEMORY)"
        );
    }

    /// The work of the opening runs with the temporary storage of SQLite at its default, a file,
    /// and the writer keeps it in memory once the opening is done ([`Temporary`]). A trigger of the
    /// test reads the setting where the reread of the opening marks the store as not stopped
    /// cleanly, the last write of the opening before its sweep.
    #[test]
    fn the_work_of_the_opening_keeps_the_default_temporary_storage() {
        let home = home("store-opening-temporary");
        let store = open(&home, 1).store;
        store
            .connection
            .execute_batch(
                "CREATE TABLE probe (setting INTEGER NOT NULL);
                 CREATE TRIGGER probe_clean AFTER UPDATE OF clean ON store BEGIN
                     INSERT INTO probe (setting) SELECT temp_store FROM pragma_temp_store;
                 END;",
            )
            .expect("the probe of the test is made");
        store.close().expect("the store closes");
        connect(&file_of(&home))
            .execute_batch("DELETE FROM probe")
            .expect("the probe is emptied of the close");
        let store = open(&home, 1).store;
        let settings: Vec<i64> = {
            let mut read = store
                .connection
                .prepare("SELECT setting FROM probe ORDER BY rowid")
                .expect("the probe reads");
            read.query_map([], |row| row.get(0))
                .expect("the probe reads")
                .collect::<Result<_, _>>()
                .expect("the probe reads")
        };
        let writer = number(&store.connection, "PRAGMA temp_store");
        store.close().expect("the store closes");
        /// The number of `temp_store` for the default of SQLite.
        const DEFAULT: i64 = 0;
        /// The number of `temp_store` for MEMORY.
        const MEMORY: i64 = 2;
        assert_eq!(
            (settings, writer),
            (vec![DEFAULT], MEMORY),
            "the opening writes with the default, and the writer keeps memory once it is open"
        );
    }

    /// The writer's connection keeps [`CACHE_KIB`] of pages, and the connection of the store's
    /// reader the default of SQLite.
    #[test]
    fn the_writer_keeps_its_page_cache_and_a_reader_the_default() {
        let home = home("store-cache");
        let store = open(&home, 1).store;
        let reader = store
            .reader()
            .reading(|connection| Ok(number(connection, "PRAGMA cache_size")))
            .expect("the store's reader reads");
        let caches = (number(&store.connection, "PRAGMA cache_size"), reader);
        store.close().expect("the store closes");
        assert_eq!(caches, (-CACHE_KIB, -2000));
    }

    /// A body is removed only in a job handed as synced: in a job handed as written, whose commit
    /// syncs nothing, the removal is refused, and the body and its file stay, so that a loss of
    /// power cannot take a mark that was not synced after its file went.
    #[test]
    fn a_body_is_removed_only_in_a_job_handed_as_synced() {
        let home = home("store-removed-synced");
        let mut store = open(&home, 1).store;
        let body = store
            .put(crate::blobs::clean::passed(b"a body that is removed later"))
            .expect("a body is put");
        let place = store.blobs.root().to_path_buf();
        let (log, running) =
            Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
        let removal = |durable: Durability| {
            let (answer, answered) = std::sync::mpsc::channel();
            let body = body.clone();
            log.run_as(
                durable,
                move |store: &mut SqliteStore| store.remove_body(&body).map_err(StoreError::new),
                move |removed| {
                    let _ = answer.send(removed.map_err(|error| error.to_string()));
                },
            )
            .expect("the job is queued");
            answered
                .recv_timeout(Duration::from_secs(60))
                .expect("the job was answered within the wait")
        };
        let files = || {
            walk(&place)
                .into_iter()
                .filter(|path| path.is_file())
                .count()
        };
        let refused = removal(Durability::Written);
        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.contains("handed as synced")),
            "a removal in a job handed as written gives {refused:?}"
        );
        assert_eq!(files(), 1, "the file of the body stays");
        assert_eq!(
            removal(Durability::Synced),
            Ok(true),
            "a removal in a job handed as synced removes the body"
        );
        assert_eq!(
            files(),
            0,
            "the file of the body goes once its mark is committed"
        );
        running
            .stop()
            .expect("the writer thread gives the store back")
            .close()
            .expect("the store closes");
    }

    /// Every path under a folder, at any depth.
    fn walk(folder: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.extend(walk(&path));
            }
            found.push(path);
        }
        found
    }

    /// Opens the store of a home a second time, which is refused as busy, or fails the test.
    fn refused_as_busy(home: &Home, while_: &str) {
        match SqliteStore::open(
            home.folder(),
            made(1),
            &Roots::default(),
            moving::Pause::none(),
        ) {
            Err(OpenError::Busy(file)) => assert_eq!(file, file_of(home)),
            other => panic!("a second writer {while_} is refused, and the opening gave {other:?}"),
        }
    }

    /// Finding 5 of the review: a second opening of a file whose writer lives is refused at once,
    /// whether the first writer is idle or inside a group, and a reader takes no lock. Once the
    /// first writer is dropped, or closed, the file opens again.
    #[test]
    fn a_second_writer_is_refused_at_once() {
        let home = home("store-second");
        let mut store = open(&home, 1).store;
        assert_eq!(
            number(&store.connection, "PRAGMA busy_timeout"),
            0,
            "a handler, not a timeout, bounds the writer's tries (SQLite reads 0 under any handler)"
        );
        refused_as_busy(&home, "while the first is idle");
        store
            .begin_group(Durability::Synced)
            .expect("a group begins");
        refused_as_busy(&home, "while the first holds a group");
        store.commit_group().expect("the group commits");
        refused_as_busy(&home, "after a group of the first");

        // Readers on connections of their own, opened beside the writer, take no lock.
        let reader = store
            .open_reader()
            .expect("a reader opens beside the writer");
        let pinned = store
            .pinned()
            .expect("a pinned reader opens beside the writer");
        backup::check(&file_of(&home), backup::Depth::Quick).expect("a check beside the writer");
        drop(store);
        let again = open(&home, 2);
        assert!(
            again.checked.is_some(),
            "the writer was dropped and not closed, so the file is checked"
        );
        reader
            .counts()
            .expect("the reader reads beside the new writer");
        drop((reader, pinned));
        again.store.close().expect("the store closes");
        open(&home, 3)
            .store
            .close()
            .expect("the store opens after a close");
    }

    /// The cause of two failures under Linux: the lock of the writer belongs to the open file, and
    /// a copy of its handle shares it, as a child that another thread forks does until it runs its
    /// program. A close and a drop let the lock go by name, so the store opens again at once while
    /// a copy of the handle of the lock that it held still lives, on every system.
    #[test]
    fn a_closed_or_dropped_writer_lets_its_lock_go_while_a_copy_of_its_handle_lives() {
        let home = home("store-lock-copy");
        let store = open(&home, 1).store;
        let closed = store
            .lock
            .0
            .try_clone()
            .expect("the handle of the lock is copied");
        store.close().expect("the store closes");
        let store = open(&home, 2).store;
        let dropped = store
            .lock
            .0
            .try_clone()
            .expect("the handle of the lock is copied");
        drop(store);
        let store = SqliteStore::open(
            home.folder(),
            made(3),
            &Roots::default(),
            moving::Pause::none(),
        )
        .unwrap_or_else(|error| {
            panic!("a copy of the handle of a dropped writer holds its lock: {error}")
        })
        .store;
        refused_as_busy(&home, "beside a writer that opened after a copy");
        drop((closed, dropped));
        store.close().expect("the store closes");
    }

    /// The reasoned case of finding 5: a second opening while the first writer writes the part of
    /// a body leaves that part, where it would sweep it as the leftover of a put that died, since
    /// the first writer's opening marked the stop unclean.
    #[test]
    fn a_second_opening_leaves_the_part_of_a_body_that_the_writer_writes() {
        let home = home("store-second-part");
        let store = open(&home, 1).store;
        let held = reference_of(b"a body that the first writer puts");
        let part = body_file(&home, &held).with_extension("1-0.part");
        std::fs::create_dir_all(part.parent().expect("a folder")).expect("the folder of a body");
        std::fs::write(&part, b"a body that the first").expect("the part is written");
        refused_as_busy(&home, "while the first writes a body");
        assert!(
            part.exists(),
            "the second opening swept the part of the first writer"
        );
        store.close().expect("the store closes");
    }

    /// Writes a record of a difference in one statement, with `size` bytes of text, as a job of
    /// a test writes.
    fn write(store: &SqliteStore, job: u8, size: usize) -> rusqlite::Result<()> {
        store
            .connection
            .execute(
                "INSERT INTO differences (id, count, parts, first) VALUES (?1, 1, 0, ?2)",
                params![[job; 16], "a".repeat(size)],
            )
            .map(|_| ())
    }

    /// The jobs whose records of a test the store holds.
    fn jobs(store: &SqliteStore) -> Vec<u8> {
        let mut ids = store
            .connection
            .prepare("SELECT id FROM differences ORDER BY id")
            .expect("the records are listed");
        ids.query_map([], |row| row.get::<_, [u8; 16]>(0).map(|id| id[0]))
            .expect("the records are listed")
            .collect::<rusqlite::Result<_>>()
            .expect("the records are listed")
    }

    #[test]
    fn a_group_keeps_the_jobs_that_it_keeps_and_no_other() {
        let home = home("store-group");
        let mut store = open(&home, 1).store;
        store
            .begin_group(Durability::Synced)
            .expect("a group begins");
        for (job, keep) in [(1, true), (2, false), (3, true)] {
            store.mark_job().expect("a job begins");
            write(&store, job, 16).expect("the job writes");
            match keep {
                true => store.keep_job().expect("the job is kept"),
                false => store.drop_job().expect("the job is dropped"),
            }
        }
        assert_eq!(
            jobs(&store),
            [1, 3],
            "a job reads what the jobs before it kept"
        );
        store.commit_group().expect("the group commits");
        assert_eq!(jobs(&store), [1, 3]);
        store.close().expect("the store closes");
    }

    #[test]
    fn a_job_after_a_group_that_sqlite_rolled_back_is_refused() {
        let home = home("store-full");
        let mut store = open(&home, 1).store;
        let pages = number(&store.connection, "PRAGMA page_count");
        number(
            &store.connection,
            &format!("PRAGMA max_page_count = {pages}"),
        );
        store
            .begin_group(Durability::Synced)
            .expect("a group begins");
        store.mark_job().expect("a job begins");
        write(&store, 1, 16).expect("a small record fits");
        store.keep_job().expect("the job is kept");
        store.mark_job().expect("a job begins");
        let full = write(&store, 2, 64 * 1024).expect_err("the file is full");
        assert_eq!(full.sqlite_error_code(), Some(ErrorCode::DiskFull));
        assert!(
            store.connection.is_autocommit(),
            "SQLite rolled the transaction of the group back"
        );
        assert!(
            store.drop_job().is_err(),
            "a job of a group that is gone is not dropped"
        );

        // A job after it, run as the writer thread runs one.
        let later = store.mark_job().and_then(|()| {
            write(&store, 3, 16).map_err(StoreError::new)?;
            store.keep_job()
        });
        assert!(
            later.is_err(),
            "a job after the group that SQLite rolled back is refused"
        );
        assert!(store.commit_group().is_err(), "the group is not committed");
        store.rollback_group();
        assert!(
            store.connection.is_autocommit(),
            "no transaction is left open"
        );
        assert_eq!(jobs(&store), [] as [u8; 0], "nothing of the group is kept");

        // The next group begins and commits.
        store
            .begin_group(Durability::Synced)
            .expect("a group begins");
        store.mark_job().expect("a job begins");
        write(&store, 4, 16).expect("a small record fits");
        store.keep_job().expect("the job is kept");
        store.commit_group().expect("the group commits");
        assert_eq!(jobs(&store), [4]);
    }

    #[test]
    fn a_group_whose_commit_fails_leaves_no_transaction_open() {
        let home = home("store-commit");
        let mut store = open(&home, 1).store;
        store
            .begin_group(Durability::Synced)
            .expect("a group begins");
        store.mark_job().expect("a job begins");
        // An event at a change that the store never made, refused by its foreign key at the
        // commit and not before.
        store
            .connection
            .execute_batch(
                "PRAGMA defer_foreign_keys = ON; INSERT INTO events (change, id, first, unread, text) VALUES (7, zeroblob(16), 7, 0, '{}')",
            )
            .expect("the event is written");
        store.keep_job().expect("the job is kept");
        assert!(store.commit_group().is_err(), "the commit fails");
        assert!(store.connection.is_autocommit(), "the group is rolled back");
        assert_eq!(number(&store.connection, "SELECT count(*) FROM events"), 0);
        store
            .begin_group(Durability::Synced)
            .expect("the next group begins");
        store.commit_group().expect("the next group commits");
        store.close().expect("the store closes");
    }

    /// The words of the refusal of a write inside a group whose transaction SQLite rolled back.
    const ROLLED_BACK: &str =
        "SQLite rolled the transaction of the group back, so nothing of the group is kept";

    /// The reference of a body, as the store makes it.
    fn reference_of(body: &[u8]) -> BodyRef {
        let digest: String = <sha2::Sha256 as sha2::Digest>::digest(body)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        BodyRef::try_from(format!("sha256:{digest}")).expect("a reference of the scheme sha256")
    }

    /// The file of a body in the blob store of a home.
    fn body_file(home: &Home, body: &BodyRef) -> PathBuf {
        let digest = body
            .as_str()
            .strip_prefix("sha256:")
            .expect("a reference of the scheme sha256");
        home.folder()
            .join(crate::blobs::FOLDER)
            .join("sha256")
            .join(&digest[..2])
            .join(&digest[2..])
    }

    /// Every file under a folder, at any depth, with its bytes, in the order of their paths.
    fn files_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        let mut folders = vec![folder.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let held = bytes(&path);
                    found.push((path, held));
                }
            }
        }
        found.sort();
        found
    }

    /// What the store of a home holds: every row of every table, each table's rows in order, and
    /// every file under the bodies.
    fn held_in(store: &SqliteStore, home: &Home) -> (Vec<String>, Vec<(PathBuf, Vec<u8>)>) {
        let mut rows = Vec::new();
        for table in tables(&store.connection) {
            let mut select = store
                .connection
                .prepare(&format!("SELECT * FROM \"{table}\""))
                .expect("the rows are listed");
            let columns = select.column_count();
            let mut of_table: Vec<String> = select
                .query_map([], |row| {
                    let values: Vec<String> = (0..columns)
                        .map(|column| row.get_ref(column).map(|value| format!("{value:?}")))
                        .collect::<rusqlite::Result<_>>()?;
                    Ok(format!("{table}: {}", values.join(", ")))
                })
                .expect("the rows are listed")
                .collect::<rusqlite::Result<_>>()
                .expect("the rows are listed");
            of_table.sort();
            rows.extend(of_table);
        }
        (rows, files_in(&home.folder().join(crate::blobs::FOLDER)))
    }

    /// Lets the file of a store grow by no page, so that the next write of a record of some size
    /// ends in `SQLITE_FULL`, and SQLite rolls the transaction that is open back.
    fn full(store: &SqliteStore) {
        let pages = number(&store.connection, "PRAGMA page_count");
        number(
            &store.connection,
            &format!("PRAGMA max_page_count = {pages}"),
        );
    }

    /// Lets the file of a store grow again.
    fn not_full(store: &SqliteStore) {
        number(&store.connection, "PRAGMA max_page_count = 1073741823");
    }

    /// Begins a group and a job in it, whose write ends in `SQLITE_FULL`: SQLite rolls the
    /// transaction of the group back, and the job goes on, as a job that logs an error and goes on
    /// does.
    fn rolled_back_in_a_group(store: &mut SqliteStore) {
        full(store);
        store
            .begin_group(Durability::Synced)
            .expect("a group begins");
        store.mark_job().expect("a job begins");
        let error = write(store, 9, 64 * 1024).expect_err("the file is full");
        assert_eq!(error.sqlite_error_code(), Some(ErrorCode::DiskFull));
        assert!(
            store.connection.is_autocommit(),
            "SQLite rolled the transaction of the group back"
        );
    }

    /// Finding 3 of the review: in a group whose transaction SQLite rolled back, a removal of a
    /// body that is held is refused, and the body and its file stay; a put is refused, and no row
    /// and no file of it is kept. Outside a group both work as before.
    #[test]
    fn no_body_is_put_or_removed_after_sqlite_rolled_the_group_back() {
        let home = home("store-full-bodies");
        let mut store = open(&home, 1).store;
        let held = store
            .put(crate::blobs::clean::passed(b"a body that is held"))
            .expect("a body is put");
        let before = held_in(&store, &home);
        rolled_back_in_a_group(&mut store);

        match store.remove_body(&held) {
            Err(BlobError::Store(error)) => assert!(
                error.to_string().contains(ROLLED_BACK),
                "the removal is refused for another reason: {error}"
            ),
            other => panic!("a removal after SQLite rolled the group back gives {other:?}"),
        }
        assert!(
            body_file(&home, &held).exists(),
            "the refused removal removed the file"
        );
        let later = b"a body put after SQLite rolled the group back";
        match store.put(crate::blobs::clean::passed(later)) {
            Err(BlobError::Store(error)) => assert!(
                error.to_string().contains(ROLLED_BACK),
                "the put is refused for another reason: {error}"
            ),
            other => panic!("a put after SQLite rolled the group back gives {other:?}"),
        }
        assert!(
            store.keep_job().is_err(),
            "the job is told that nothing of it is kept"
        );
        store.rollback_group();
        not_full(&store);
        assert!(
            held_in(&store, &home) == before,
            "the store and its bodies are not as they were before the group"
        );
        assert_eq!(
            Blobs::get(&store, &held).expect("the body is still there"),
            b"a body that is held"
        );
        assert!(matches!(
            Blobs::get(&store, &reference_of(later)),
            Err(BlobError::Unknown)
        ));

        // Outside a group, a put and a removal write at once.
        let put = store
            .put(crate::blobs::clean::passed(later))
            .expect("a put outside a group");
        assert_eq!(put, reference_of(later));
        assert!(body_file(&home, &put).exists());
        assert!(
            store.remove_body(&held).expect("a removal outside a group"),
            "the removal finds the body"
        );
        assert!(!body_file(&home, &held).exists());
        assert!(matches!(Blobs::get(&store, &held), Err(BlobError::Removed)));
        store.close().expect("the store closes");
    }

    /// A write of a method of the store that writes, drawn for the property below.
    #[derive(Clone, Debug)]
    enum Write {
        /// An append of the first texts of a list of new ones.
        Append(usize),
        /// A claim of a name.
        Claim(ProjectId, RunName, RunId),
        /// The roll-up of the store of the property.
        RollUp,
        /// A put of a body.
        Put(Vec<u8>),
        /// A removal of one of the two bodies that the store holds.
        Remove(usize),
    }

    /// Runs a write on a store, and gives its error as a text.
    fn written(
        store: &mut SqliteStore,
        write: &Write,
        texts: &[String],
        roll: &RollUp,
        bodies: &[BodyRef],
    ) -> Result<(), String> {
        match write {
            Write::Append(count) => store
                .append(texts[..*count].to_vec())
                .map(drop)
                .map_err(|error| error.to_string()),
            Write::Claim(project, name, run) => store
                .claim(*project, name, *run)
                .map(drop)
                .map_err(|error| error.to_string()),
            Write::RollUp => store
                .roll_up(roll.clone())
                .map(drop)
                .map_err(|error| error.to_string()),
            Write::Put(body) => store
                .put(crate::blobs::clean::passed(body))
                .map(drop)
                .map_err(|error| error.to_string()),
            Write::Remove(at) => store
                .remove_body(&bodies[*at])
                .map(drop)
                .map_err(|error| error.to_string()),
        }
    }

    /// Every method of the store that writes (an append, a claim, a roll-up, a put and the removal
    /// of a body) is refused inside a group whose transaction SQLite rolled back, and the store and
    /// its bodies hold what they held before the group. The same write in a group that is open
    /// runs, so that each refusal is the rule's and not one of its own.
    #[test]
    fn no_method_writes_after_sqlite_rolled_the_group_back() {
        let home = home("store-full-writes");
        let mut store = open(&home, 1).store;
        store.sync_off().expect("the sync is off");
        let (batches, roll) = kill::rolled();
        for batch in batches {
            store.append(batch).expect("a batch of ep-7 is appended");
        }
        let texts: Vec<String> = Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .skip(60)
            .take(8)
            .collect();
        let bodies = [b"a first body".as_slice(), b"a second body".as_slice()].map(|body| {
            store
                .put(crate::blobs::clean::passed(body))
                .expect("a body is put")
        });
        let writes = prop_oneof![
            (1..=texts.len()).prop_map(Write::Append),
            (
                hive_core::strategy::id(ProjectId::new),
                hive_core::strategy::name::<RunName>(),
                hive_core::strategy::id(RunId::new)
            )
                .prop_map(|(project, name, run)| Write::Claim(project, name, run)),
            Just(Write::RollUp),
            proptest::collection::vec(any::<u8>(), 1..64).prop_map(Write::Put),
            (0..bodies.len()).prop_map(Write::Remove),
        ];
        // The runner takes a closure that it may call again, which borrows the store anew each time.
        let store = std::cell::RefCell::new(store);
        let mut runner = TestRunner::new(config());
        let held = runner.run(&writes, |write| {
            let mut store = store.borrow_mut();
            let store = &mut *store;
            let before = held_in(store, &home);
            rolled_back_in_a_group(store);
            let refused = written(store, &write, &texts, &roll, &bodies);
            store.rollback_group();
            not_full(store);
            prop_assert!(
                refused
                    .as_ref()
                    .is_err_and(|error| error.contains(ROLLED_BACK)),
                "{write:?} after SQLite rolled the group back gives {refused:?}"
            );
            prop_assert!(
                held_in(store, &home) == before,
                "{write:?} after SQLite rolled the group back changed the store or its bodies"
            );

            // The same write in a group that is open runs, and is dropped with its job.
            store
                .begin_group(Durability::Synced)
                .expect("a group begins");
            store.mark_job().expect("a job begins");
            let ran = written(store, &write, &texts, &roll, &bodies);
            store.drop_job().expect("the job is dropped");
            store.rollback_group();
            prop_assert!(
                ran.is_ok(),
                "{write:?} in a group that is open gives {ran:?}"
            );
            Ok(())
        });
        if let Err(error) = held {
            panic!("a method wrote after SQLite rolled the group back: {error}");
        }
        store.into_inner().close().expect("the store closes");
    }

    /// The files under the folder of the bodies of a home, and the files of the references whose
    /// row the store holds as present, each in order: the two are the same once no transaction is
    /// open (D14).
    fn files_and_rows(store: &SqliteStore, home: &Home) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let files: Vec<PathBuf> = files_in(&home.folder().join(crate::blobs::FOLDER))
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        let mut present = store
            .connection
            .prepare("SELECT reference FROM bodies WHERE removed = 0")
            .expect("the rows are listed");
        let mut rows: Vec<PathBuf> = present
            .query_map([], |row| row.get::<_, String>(0))
            .expect("the rows are listed")
            .map(|reference| {
                let body = BodyRef::try_from(reference.expect("a row reads"))
                    .expect("a reference that the store gave");
                body_file(home, &body)
            })
            .collect();
        rows.sort();
        (files, rows)
    }

    /// D14: a body that was held before a group, put again inside a group that fails, keeps its
    /// file and its row, and the body that the group put first goes with the group.
    #[test]
    fn a_body_held_before_a_group_that_fails_keeps_its_file() {
        let home = home("store-held-before");
        let mut store = open(&home, 1).store;
        let held = store
            .put(crate::blobs::clean::passed(b"a body held before the group"))
            .expect("a body is put");
        store
            .begin_group(Durability::Synced)
            .expect("a group begins");
        store.mark_job().expect("a job begins");
        let again = store
            .put(crate::blobs::clean::passed(b"a body held before the group"))
            .expect("the body is put again");
        let new = store
            .put(crate::blobs::clean::passed(b"a body new in the group"))
            .expect("a body is put");
        assert_eq!(again, held);
        assert!(
            body_file(&home, &new).exists(),
            "a put writes its file at once"
        );
        store.keep_job().expect("the job is kept");
        store.rollback_group();
        assert_eq!(
            Blobs::get(&store, &held).expect("the body held before"),
            b"a body held before the group"
        );
        assert!(
            !body_file(&home, &new).exists(),
            "the put that did not last left its file"
        );
        assert!(matches!(Blobs::get(&store, &new), Err(BlobError::Unknown)));
        let (files, rows) = files_and_rows(&store, &home);
        assert_eq!(files, rows);
        store.close().expect("the store closes");
    }

    /// One write of a body, drawn for the property below.
    #[derive(Clone, Copy, Debug)]
    enum BodyWrite {
        /// A put of one of the bodies of the property.
        Put(usize),
        /// A removal of one of them.
        Remove(usize),
    }

    /// How the writes of a step of the property end.
    #[derive(Clone, Copy, Debug)]
    enum Ending {
        /// Outside a group, each in a transaction of its own.
        Alone,
        /// In a job that is kept, in a group that commits.
        Committed,
        /// In a job that is dropped, in a group that commits.
        Dropped,
        /// In a group that the writer rolls back.
        RolledBack,
        /// In a group whose next write ends in `SQLITE_FULL`, so that SQLite rolls it back.
        Full,
    }

    /// D14: after any run of puts and removals, alone or in groups that commit, drop their job,
    /// are rolled back or end in `SQLITE_FULL`, the files under the folder of the bodies are
    /// exactly those of the references whose row is there and is not marked removed.
    #[test]
    fn the_files_of_the_bodies_are_those_whose_rows_are_present() {
        const BODIES: [&[u8]; 3] = [b"a first body", b"a second body", b"a third body"];
        let writes = prop_oneof![
            (0..BODIES.len()).prop_map(BodyWrite::Put),
            (0..BODIES.len()).prop_map(BodyWrite::Remove),
        ];
        let endings = prop_oneof![
            Just(Ending::Alone),
            Just(Ending::Committed),
            Just(Ending::Dropped),
            Just(Ending::RolledBack),
            Just(Ending::Full),
        ];
        let runs =
            proptest::collection::vec((proptest::collection::vec(writes, 0..5), endings), 1..6);
        let mut runner = TestRunner::new(config());
        let held = runner.run(&runs, |run| {
            let home = home("store-bodies-rows");
            // The property holds the files against the rows, and neither the place nor the disk.
            let mut store = SqliteStore::open_for_a_test(home.folder(), made(1))
                .unwrap_or_else(|error| panic!("the store opens: {error}"))
                .store;
            for (writes, ending) in &run {
                let grouped = !matches!(ending, Ending::Alone);
                if grouped {
                    store
                        .begin_group(Durability::Synced)
                        .expect("a group begins");
                    store.mark_job().expect("a job begins");
                }
                for write in writes {
                    let done = match *write {
                        BodyWrite::Put(at) => {
                            store.put(crate::blobs::clean::passed(BODIES[at])).map(drop)
                        }
                        BodyWrite::Remove(at) => {
                            store.remove_body(&reference_of(BODIES[at])).map(drop)
                        }
                    };
                    prop_assert!(done.is_ok(), "{write:?} gives {done:?}");
                }
                match ending {
                    Ending::Alone => {}
                    Ending::Committed => {
                        store.keep_job().expect("the job is kept");
                        store.commit_group().expect("the group commits");
                    }
                    Ending::Dropped => {
                        store.drop_job().expect("the job is dropped");
                        store.commit_group().expect("the group commits");
                    }
                    Ending::RolledBack => store.rollback_group(),
                    Ending::Full => {
                        full(&store);
                        let error = write(&store, 9, 64 * 1024).expect_err("the file is full");
                        prop_assert_eq!(error.sqlite_error_code(), Some(ErrorCode::DiskFull));
                        prop_assert!(store.commit_group().is_err(), "the group is gone");
                        not_full(&store);
                    }
                }
                let (files, rows) = files_and_rows(&store, &home);
                prop_assert_eq!(files, rows, "after {:?} {:?}", writes, ending);
            }
            store.close().expect("the store closes");
            Ok(())
        });
        if let Err(error) = held {
            panic!("the files of the bodies are not those of the present rows: {error}");
        }
    }

    #[test]
    fn a_reader_sees_what_was_committed_and_a_pinned_one_what_stood_at_its_making() {
        let home = home("store-readers");
        let mut store = open(&home, 1).store;
        let texts: Vec<String> = Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .take(8)
            .collect();
        let held = |reader: &dyn Reader| reader.counts().expect("the counts read").held;
        let reader = store.reader();
        store
            .append(texts[..1].to_vec())
            .expect("the first text is held");
        let pinned = store.pinned().expect("a pinned reader");
        let before = held(&store);

        // A job of a group that is open: the writer's own view sees it, and no other reader.
        store
            .begin_group(Durability::Synced)
            .expect("a group begins");
        store.mark_job().expect("a job begins");
        store.append(texts[1..].to_vec()).expect("the job appends");
        store.keep_job().expect("the job is kept");
        let during = held(&store);
        assert!(during > before, "the writer sees the jobs of its group");
        assert_eq!(
            held(&reader),
            before,
            "a reader sees no group before its commit"
        );
        assert_eq!(held(&pinned), before);

        store.commit_group().expect("the group commits");
        assert_eq!(
            held(&reader),
            during,
            "a reader sees a group once it committed"
        );
        assert_eq!(
            held(&pinned),
            before,
            "a pinned reader sees the store as it stood at its making"
        );

        // A pinned reader whose transaction SQLite rolled back refuses to read, so that it never
        // gives a later state for the one that it holds.
        pinned
            .connection
            .lock()
            .expect("no panic held the lock")
            .execute_batch("ROLLBACK")
            .expect("the transaction is rolled back");
        assert!(
            pinned.counts().is_err(),
            "a pinned reader read without its transaction"
        );
        drop((reader, pinned));
        store.close().expect("the store closes");
    }

    #[test]
    fn two_readers_opened_apart_read_the_same_log_while_the_writer_appends() {
        let home = home("store-open-readers");
        let mut store = open(&home, 1).store;
        let texts: Vec<String> = Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .take(40)
            .collect();
        let (first, rest) = texts.split_at(10);
        store
            .append(first.to_vec())
            .expect("the first texts are held");
        let readers = [
            store.open_reader().expect("a reader opens"),
            store.open_reader().expect("a reader opens"),
        ];
        let ids = |page: &Page| -> Vec<Uuid> {
            page.entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Event(stored) => Some(stored.event.id()),
                    Entry::Left { .. } => None,
                })
                .collect()
        };
        // The readers take turns, each at a pace of its own, and the writer appends between the
        // turns. Each read is a snapshot of its own: it sees what was committed when it began,
        // whatever the other reader has read.
        let limits = [2, 5].map(|limit| NonZeroUsize::new(limit).expect("no limit is 0"));
        let mut cursors: [Option<Position>; 2] = [None, None];
        let mut logs: [Vec<Uuid>; 2] = [Vec::new(), Vec::new()];
        let mut batches = rest.chunks(5);
        loop {
            let mut more = false;
            let turns = readers
                .iter()
                .zip(limits)
                .zip(cursors.iter_mut().zip(logs.iter_mut()));
            for ((reader, limit), (cursor, log)) in turns {
                let page = reader
                    .read(&Scope::All, cursor.as_ref(), limit)
                    .unwrap_or_else(|error| panic!("a page reads: {error:?}"));
                log.extend(ids(&page));
                *cursor = page.until;
                more |= page.more;
            }
            match batches.next() {
                Some(batch) => {
                    store.append(batch.to_vec()).expect("a batch is held");
                }
                None if !more => break,
                None => {}
            }
        }
        let whole = store
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("the log reads");
        assert_eq!(logs[0], ids(&whole));
        assert_eq!(logs[1], ids(&whole));
        drop(readers);
        store.close().expect("the store closes");
    }

    /// The connections that a store keeps for its readers now.
    fn kept(store: &SqliteStore) -> usize {
        store.idle.lock().expect("no panic held the lock").len()
    }

    /// The first texts of ep-7.
    fn first_texts(count: usize) -> Vec<String> {
        Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .take(count)
            .collect()
    }

    /// The events that a reader sees held.
    fn held_by(reader: &dyn Reader) -> u64 {
        reader.counts().expect("the counts read").held
    }

    /// D21.4: the store keeps the connection that a reader lets go, of a reader of the store and
    /// of one opened apart, and the next reader takes it. A kept connection sees what the writer
    /// committed after it was kept.
    #[test]
    fn a_kept_connection_of_a_reader_sees_a_later_commit() {
        let home = home("store-kept");
        let mut store = open(&home, 1).store;
        let texts = first_texts(12);
        store.append(texts[..4].to_vec()).expect("texts are held");
        let first = store.reader();
        let before = held_by(&first);
        drop(first);
        assert_eq!(kept(&store), 1, "the store keeps what a reader let go");
        store.append(texts[4..8].to_vec()).expect("texts are held");
        let second = store.reader();
        let after = held_by(&second);
        assert_eq!(kept(&store), 0, "the next reader takes the kept connection");
        assert!(
            after > before,
            "the kept connection saw {after} events held, as it did before the commit"
        );
        assert_eq!(after, held_by(&store), "a reader sees what was committed");
        drop(second);
        let apart = store.open_reader().expect("a reader opens");
        drop(apart);
        assert_eq!(
            kept(&store),
            2,
            "the store keeps the connection of a reader opened apart too"
        );
        store.append(texts[8..].to_vec()).expect("texts are held");
        let third = store.reader();
        assert_eq!(
            held_by(&third),
            held_by(&store),
            "a kept connection sees a later commit"
        );
        assert!(held_by(&third) > after, "the last texts are held");
        drop(third);
        store.close().expect("the store closes");
    }

    /// D21.4: a store keeps four connections of its readers at the most: the others close.
    #[test]
    fn a_store_keeps_four_connections_of_its_readers_at_the_most() {
        let home = home("store-kept-four");
        let mut store = open(&home, 1).store;
        store.append(first_texts(4)).expect("texts are held");
        let readers: Vec<SqliteReader> = (0..6).map(|_| store.reader()).collect();
        for reader in &readers {
            held_by(reader);
        }
        drop(readers);
        assert_eq!(
            kept(&store),
            4,
            "the store keeps four connections of six readers"
        );
        store.close().expect("the store closes");
    }

    /// D21.4: a connection that a reader lets go inside a transaction is not kept, since it holds
    /// the state of the store that its transaction read: the next reader sees a later commit.
    #[test]
    fn a_connection_let_go_inside_a_transaction_is_not_kept() {
        let home = home("store-kept-transaction");
        let mut store = open(&home, 1).store;
        let texts = first_texts(8);
        store.append(texts[..4].to_vec()).expect("texts are held");
        let first = store.reader();
        let before = held_by(&first);
        first
            .connection
            .lock()
            .expect("no panic held the lock")
            .as_ref()
            .expect("the connection is open")
            .execute_batch("BEGIN; SELECT count(*) FROM events;")
            .expect("a transaction takes its state of the store");
        drop(first);
        let left = kept(&store);
        store.append(texts[4..].to_vec()).expect("texts are held");
        let second = store.reader();
        let after = held_by(&second);
        drop(second);
        store.close().expect("the store closes");
        assert_eq!(left, 0, "the store kept a connection inside a transaction");
        assert!(
            after > before,
            "the next reader saw {after} events held, as the transaction let go did"
        );
    }

    /// D21.5: a connection with a statement that was stepped and is not done may not wait for the
    /// next reader. With no transaction open, the statement holds the state of the store that it
    /// began to read, and every read on the connection sees that state until it is done.
    #[test]
    fn a_connection_with_a_statement_that_is_not_done_is_not_kept() {
        let home = home("store-kept-statement");
        let mut store = open(&home, 1).store;
        let texts = first_texts(8);
        store.append(texts[..4].to_vec()).expect("texts are held");
        let connection = reading(&store.file).expect("a connection reads");
        assert!(
            keepable(&connection),
            "a connection that read nothing waits"
        );
        let mut statement = connection
            .prepare("SELECT change FROM events")
            .expect("the statement is prepared");
        let mut rows = statement.query([]).expect("the statement runs");
        rows.next()
            .expect("a row reads")
            .expect("the log holds an event");
        store.append(texts[4..].to_vec()).expect("texts are held");
        let committed = number(&store.connection, "SELECT count(*) FROM events");
        let seen = number(&connection, "SELECT count(*) FROM events");
        assert!(
            seen < committed,
            "the connection saw {seen} events of {committed} with a statement that is not done"
        );
        assert!(
            connection.is_autocommit(),
            "no transaction is open on the connection"
        );
        assert!(
            !keepable(&connection),
            "a connection with a statement that is not done waits for the next reader"
        );
        drop(rows);
        drop(statement);
        assert!(
            keepable(&connection),
            "a connection whose statements are done waits for the next reader"
        );
        drop(connection);
        store.close().expect("the store closes");
    }

    /// D21.4: the connections that the store keeps close before the connection that writes, at a
    /// close and at a drop, so that it is the last to close and no `-wal` or `-shm` file is left.
    #[test]
    fn the_connection_that_writes_closes_last_and_leaves_no_journal() {
        for closes in [true, false] {
            let home = home(match closes {
                true => "store-kept-close",
                false => "store-kept-drop",
            });
            let mut store = open(&home, 1).store;
            store.append(first_texts(4)).expect("texts are held");
            let readers: Vec<SqliteReader> = (0..3).map(|_| store.reader()).collect();
            for reader in &readers {
                held_by(reader);
            }
            drop(readers);
            assert_eq!(kept(&store), 3, "the store keeps the connections");
            match closes {
                true => store.close().expect("the store closes"),
                false => drop(store),
            }
            let left: Vec<String> = ["-wal", "-shm"]
                .into_iter()
                .map(|ending| format!("{FILE}{ending}"))
                .filter(|name| home.folder().join(name).exists())
                .collect();
            let ending = match closes {
                true => "close",
                false => "drop",
            };
            assert!(
                left.is_empty(),
                "the {ending} of a store that kept connections left {left:?}"
            );
        }
    }

    /// Envelope parts that this build does not read, which `Stated` gives as `None`.
    fn unreadable() -> Vec<(&'static str, Value)> {
        vec![
            ("source", json!("API")),
            ("at", json!("yesterday")),
            ("version", json!("1")),
            ("node", json!(7)),
            ("run", json!("a run")),
            ("turn", json!(false)),
        ]
    }

    /// What the columns of an event's row hold, read back as the types of `Stated`.
    type Columns = (
        Uuid,
        Option<Timestamp>,
        Option<String>,
        Option<u32>,
        Option<String>,
        Option<NodeId>,
        Option<RunId>,
        Option<AgentId>,
        Option<SessionId>,
        Option<TurnId>,
        bool,
        String,
    );

    #[test]
    fn every_column_is_what_stated_reads_from_the_text() {
        let home = home("store-columns");
        let store = open(&home, 1).store;
        let connection = &store.connection;
        connection
            .execute(append::CHANGE, params![1, 0])
            .expect("the change is written");
        let texts = prop_oneof![
            3 => event_of(data()).prop_map(|event| serde_json::to_string(&event).expect("JSON")),
            1 => changed_text(data()),
            1 => unread_text().prop_map(|(text, _)| text),
            1 => (event_of(data()), select(unreadable())).prop_map(|(event, (name, value))| {
                let mut text = serde_json::to_value(&event).expect("JSON");
                text[name] = value;
                text.to_string()
            }),
        ];
        let mut runner = TestRunner::new(config());
        let held = runner.run(&texts, |text| {
            let Ok(raw) = RawValue::from_string(text.clone()) else {
                return Ok(());
            };
            let Ok((event, stated)) = ReadEvent::from_text_stated(raw) else {
                return Ok(());
            };
            let unread = matches!(event, ReadEvent::Unread(_));
            connection.execute_batch("SAVEPOINT drawn").expect("a savepoint");
            let mut event = connection.prepare(append::EVENT).expect("a statement");
            append::write_event(&mut event, 1, 1, &stated, unread, &text).expect("the row is written");
            drop(event);
            let columns: Columns = connection
                .query_row(
                    "SELECT id, at, kind, version, source, node, run, agent, session, turn, unread, text FROM events WHERE change = 1",
                    [],
                    |row| {
                        Ok((
                            Uuid::from_bytes(row.get(0)?),
                            row.get::<_, Option<i64>>(1)?
                                .map(|at| Timestamp::from_unix_millis(at).expect("a time")),
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get::<_, Option<[u8; 16]>>(5)?.and_then(id_of),
                            row.get::<_, Option<[u8; 16]>>(6)?.and_then(id_of),
                            row.get::<_, Option<[u8; 16]>>(7)?.and_then(id_of),
                            row.get::<_, Option<[u8; 16]>>(8)?.and_then(id_of),
                            row.get::<_, Option<[u8; 16]>>(9)?.and_then(id_of),
                            row.get(10)?,
                            row.get(11)?,
                        ))
                    },
                )
                .expect("the row reads");
            connection
                .execute_batch("ROLLBACK TO drawn; RELEASE drawn")
                .expect("the case is rolled back");
            let expected: Columns = (
                stated.id,
                stated.at,
                stated.kind.as_ref().map(|kind| kind.as_str().to_owned()),
                stated.version.map(Version::get),
                stated.source.as_ref().map(|source| source.as_str().to_owned()),
                stated.node,
                stated.run,
                stated.agent,
                stated.session,
                stated.turn,
                unread,
                text,
            );
            prop_assert_eq!(columns, expected);
            Ok(())
        });
        if let Err(error) = held {
            panic!("a column is not what Stated reads from the text: {error}");
        }
    }
}
