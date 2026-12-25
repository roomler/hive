//! A commit whose sync of the journal fails (D22 on #8). A layer of files of SQLite (a VFS) of
//! these tests passes every call to the layer of the system, and fails the sync of a journal of
//! write-ahead where a test asks it to ([`layer::with_a_failing_sync`]). A commit that runs then
//! has written its frames to the journal, and returns `SQLITE_IOERR_FSYNC`, as on a drive that
//! fails. SQLite rolls the group back in the store as it stands, and the journal holds the commit
//! all the same: the opening after a stop of the process recovers it.
//!
//! The layer is registered once in the process, under a name of its own and never as the default,
//! so only a connection that a test opens through it by name goes through it: a test opens the
//! connection of the writer of a store again through it ([`opened`]). The tests of this module
//! take one lock ([`one_at_a_time`]), so that the sync that fails is the one of the test that
//! asked.
//!
//! A stop of the process is a copy of what it leaves on the disk ([`stopped`]): the database, its
//! journal and the files of the bodies, copied while the writer is open. The index of the journal
//! (`-shm`) is not copied: the first opening after the last process stopped makes it again from
//! the journal.
//!
//! The layer shows a test what a connection opened through it does on the index of the journal
//! (`-shm`) as well: each barrier and each lock of it, on the thread of the test that asks
//! ([`layer::on_the_index`]), which may hold the connection there. So a test of the writer
//! (`checkpoint`) makes a connection read the head of the index while a commit writes it.
//!
//! The layer counts the syncs of each file that it opened, by its path ([`layer::syncs_of`]), and
//! keeps a model of the disk where a test asks ([`Disk`]): the database file and its journal, each
//! as it stood at the start of its last sync, through the layer or through the syncer of the store.
//! What a loss of power leaves of a store is that, or that with any part of what was written since
//! ([`torn`]). The rows of folded groups that are written outside a job, which no commit syncs, are
//! held against it: none is ever ahead of the log.
//!
//! The layer fails the sync of a folder of the bodies as well (D22.6), which a put on Linux and
//! macOS runs after the move of its file onto its name. The blob store asks the layer before it
//! syncs a folder, in a test build alone ([`folder_synced`]), and the layer fails the sync where
//! a test on the same thread asks it to ([`with_a_failing_sync_of_a_folder`]), so that no other
//! test that runs beside it meets the failure.

use core::cell::Cell;
use core::num::NonZeroUsize;
use core::time::Duration;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use hive_core::body::BodyRef;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use rusqlite::{Connection, ErrorCode, OpenFlags};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::checkpoint::{After, Awaits, Bounds};
use super::local::Roots;
use super::{Durability, FILE, Opened, SqliteStore, Syncs, Temporary, moving, set_up};
use crate::blobs::{FOLDER, clean};
use crate::contract::{
    BlobError, Blobs, Position, Reader as _, Scope, Store as _, StoreError, Writer as _,
};
use crate::log::fold::tests::{group, mark, run_row};
use crate::log::fold::{Folded, FoldedRead as _, FoldedWrite as _, Key};
use crate::log::writer::{Log, Running};

/// The layer of files, the one place of the tests of the crate that calls SQLite through its
/// interface of C.
#[allow(
    unsafe_code,
    reason = "a layer of files of SQLite is a table of functions of C that SQLite calls, and each passes the pointers that SQLite gives on to the layer of the system"
)]
pub(super) mod layer {
    use core::cell::RefCell;
    use core::ffi::{CStr, c_int};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, Once, OnceLock, PoisonError};

    use rusqlite::ffi;

    /// The name under which the layer is registered.
    pub(in crate::sqlite) const NAME: &CStr = c"hive-unsynced";

    /// A sync of a file, as a layer of files of SQLite gives it.
    type Synced = unsafe extern "C" fn(*mut ffi::sqlite3_file, c_int) -> c_int;

    /// The methods of a journal opened through the layer: those that the layer of the system
    /// gives it, with the sync of this layer, and the sync of the layer of the system.
    struct Journal {
        methods: ffi::sqlite3_io_methods,
        synced: Option<Synced>,
    }

    /// A lock or an unlock of slots of the index of the journal, as a layer of files of SQLite
    /// gives it.
    type Locks = unsafe extern "C" fn(*mut ffi::sqlite3_file, c_int, c_int, c_int) -> c_int;

    /// A barrier of memory of the index of the journal, as a layer of files of SQLite gives it.
    type Barrier = unsafe extern "C" fn(*mut ffi::sqlite3_file);

    /// The methods of a database file opened through the layer: those that the layer of the
    /// system gives it, with the lock and the barrier of the index of this layer, and the lock and
    /// the barrier of the layer of the system.
    struct Database {
        /// Where the methods of the layer of the system stand, which those of a file must be for
        /// the layer to replace them.
        system: usize,
        methods: ffi::sqlite3_io_methods,
        locks: Option<Locks>,
        barrier: Option<Barrier>,
        synced: Option<Synced>,
    }

    /// The files opened through the layer whose methods it replaced, each by the address of its
    /// `sqlite3_file` and its canonical path.
    static NAMES: Mutex<Vec<(usize, PathBuf)>> = Mutex::new(Vec::new());

    /// The syncs through the layer of each file, by its canonical path, that did not fail.
    static SYNCS: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());

    /// The model of the disk that a test keeps, where one does.
    static DISK: Mutex<Option<Arc<super::Disk>>> = Mutex::new(None);

    /// Notes the canonical path of a file opened through the layer.
    fn named(file: *mut ffi::sqlite3_file, name: ffi::sqlite3_filename) {
        if name.is_null() {
            return;
        }
        // SAFETY: SQLite gives the name of the file that it opens, a string of C that lives for as
        // long as the file is open.
        let Ok(text) = unsafe { CStr::from_ptr(name) }.to_str() else {
            return;
        };
        let Ok(path) = std::fs::canonicalize(text) else {
            return;
        };
        let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
        names.retain(|(at, _)| *at != file.addr());
        names.push((file.addr(), path));
    }

    /// Counts a sync of a file opened through the layer, and has the model of the disk take the
    /// file as it stands, where the test keeps one: what the sync puts on the disk.
    fn noted(file: *mut ffi::sqlite3_file) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let path = NAMES
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .find(|(at, _)| *at == file.addr())
                .map(|(_, path)| path.clone());
            let Some(path) = path else {
                return;
            };
            {
                let mut syncs = SYNCS.lock().unwrap_or_else(PoisonError::into_inner);
                match syncs.iter_mut().find(|(each, _)| *each == path) {
                    Some((_, count)) => *count += 1,
                    None => syncs.push((path.clone(), 1)),
                }
            }
            let disk = DISK.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(disk) = disk {
                disk.synced(&path);
            }
        }));
    }

    /// The syncs through the layer of a file, by its path, that did not fail.
    pub(in crate::sqlite) fn syncs_of(path: &Path) -> u64 {
        let Ok(path) = std::fs::canonicalize(path) else {
            return 0;
        };
        SYNCS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(each, _)| *each == path)
            .map_or(0, |(_, count)| *count)
    }

    /// Has the layer keep `disk` as the model of the disk, until the guard that this gives is
    /// dropped.
    pub(in crate::sqlite) fn keep(disk: Arc<super::Disk>) -> Kept {
        *DISK.lock().unwrap_or_else(PoisonError::into_inner) = Some(disk);
        Kept
    }

    /// What [`keep`] gives: its drop ends the model of the disk.
    pub(in crate::sqlite) struct Kept;

    impl Drop for Kept {
        fn drop(&mut self) {
            *DISK.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }

    /// What a connection opened through the layer does on the index of the journal, which a test
    /// on the thread of the connection sees ([`on_the_index`]).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(in crate::sqlite) enum Index {
        /// A barrier of memory, before it is passed: a connection that reads the head of the index
        /// reads its first copy, passes a barrier, and reads its second copy.
        Barrier,
        /// A lock or an unlock of `n` slots from `offset`, with the flags `SQLITE_SHM_*`, once
        /// the layer of the system gave the code `gave`.
        Locks {
            offset: c_int,
            n: c_int,
            flags: c_int,
            gave: c_int,
        },
    }

    /// What a test runs at each step of a connection on the index of the journal.
    type Watch = Box<dyn FnMut(Index)>;

    thread_local! {
        /// What a test runs on this thread at each step of a connection on the index of the
        /// journal ([`on_the_index`]).
        static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
    }

    /// Runs `watch` at each step on the index of the journal of a connection that was opened
    /// through the layer and runs on this thread, until the guard that this gives is dropped. What
    /// `watch` does holds the connection: a wait in it is a wait of the connection there.
    pub(in crate::sqlite) fn on_the_index(watch: impl FnMut(Index) + 'static) -> Watching {
        WATCH.with(|slot| *slot.borrow_mut() = Some(Box::new(watch)));
        Watching
    }

    /// What [`on_the_index`] gives: its drop ends what the test set to run.
    pub(in crate::sqlite) struct Watching;

    impl Drop for Watching {
        fn drop(&mut self) {
            let _ = WATCH.try_with(|slot| *slot.borrow_mut() = None);
        }
    }

    /// Runs what the test of this thread set to run at a step on the index, where it set one. A
    /// panic stops at this function, since SQLite, which called the layer, cannot unwind.
    fn seen(index: Index) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let _ = WATCH.try_with(|slot| {
                if let Ok(mut watch) = slot.try_borrow_mut()
                    && let Some(watch) = watch.as_mut()
                {
                    watch(index);
                }
            });
        }));
    }

    /// The methods of every database file opened through the layer.
    static DATABASE: OnceLock<Database> = OnceLock::new();

    /// The layer of the system, which SQLite takes by default.
    static SYSTEM: AtomicPtr<ffi::sqlite3_vfs> = AtomicPtr::new(core::ptr::null_mut());

    /// The methods of every journal opened through the layer.
    static JOURNAL: OnceLock<Journal> = OnceLock::new();

    /// Whether the next sync of a journal through the layer fails.
    static FAIL_NEXT: AtomicBool = AtomicBool::new(false);

    /// The syncs of a journal that the layer failed.
    static FAILED: AtomicU64 = AtomicU64::new(0);

    /// Registers the layer, once in the process, and not as the default.
    pub(in crate::sqlite) fn register() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            // SAFETY: SQLite is started before its default layer is looked up, as its interface
            // asks. The layer is a copy of that one, with a name and an opening of its own, and it
            // is leaked, since SQLite keeps it for the life of the process.
            unsafe {
                assert_eq!(ffi::sqlite3_initialize(), ffi::SQLITE_OK, "SQLite starts");
                let system = ffi::sqlite3_vfs_find(core::ptr::null());
                assert!(!system.is_null(), "SQLite has a layer of the system");
                SYSTEM.store(system, Ordering::SeqCst);
                let mut layer = *system;
                layer.zName = NAME.as_ptr();
                layer.pNext = core::ptr::null_mut();
                layer.xOpen = Some(open);
                let layer = Box::leak(Box::new(layer));
                assert_eq!(
                    ffi::sqlite3_vfs_register(layer, 0),
                    ffi::SQLITE_OK,
                    "the layer is registered"
                );
            }
        });
    }

    /// Runs `work` with the next sync of a journal through the layer failing, and gives what it
    /// gave and how many syncs failed while it ran. A sync that did not come by its end does not
    /// fail later.
    pub(super) fn with_a_failing_sync<T>(work: impl FnOnce() -> T) -> (T, u64) {
        let before = FAILED.load(Ordering::SeqCst);
        FAIL_NEXT.store(true, Ordering::SeqCst);
        let done = work();
        FAIL_NEXT.store(false, Ordering::SeqCst);
        (done, FAILED.load(Ordering::SeqCst) - before)
    }

    /// Opens a file through the layer of the system, and gives a journal of write-ahead the sync
    /// of this layer.
    unsafe extern "C" fn open(
        _layer: *mut ffi::sqlite3_vfs,
        name: ffi::sqlite3_filename,
        file: *mut ffi::sqlite3_file,
        flags: c_int,
        out: *mut c_int,
    ) -> c_int {
        let system = SYSTEM.load(Ordering::SeqCst);
        // SAFETY: the layer is a copy of the layer of the system, so SQLite gives the name, a file
        // of the size that that layer asks for, the flags and the place of the flags that it
        // opened with, as it would give them to that layer.
        let opened = match unsafe { (*system).xOpen } {
            Some(open) => unsafe { open(system, name, file, flags, out) },
            None => return ffi::SQLITE_CANTOPEN,
        };
        if opened != ffi::SQLITE_OK {
            return opened;
        }
        // SAFETY: the layer of the system opened the file and set its methods, which live as long
        // as the process.
        let methods = unsafe { (*file).pMethods };
        if methods.is_null() {
            return opened;
        }
        if flags & ffi::SQLITE_OPEN_MAIN_DB != 0 {
            let database = DATABASE.get_or_init(|| {
                // SAFETY: as above: the methods that the layer of the system set.
                let mut copy = unsafe { *methods };
                let locks = copy.xShmLock;
                let barrier = copy.xShmBarrier;
                let synced = copy.xSync;
                copy.xShmLock = locks.map(|_| -> Locks { lock });
                copy.xShmBarrier = barrier.map(|_| -> Barrier { pass });
                copy.xSync = synced.map(|_| -> Synced { flush });
                Database {
                    system: methods.addr(),
                    methods: copy,
                    locks,
                    barrier,
                    synced,
                }
            });
            if database.system == methods.addr() {
                // SAFETY: the methods are those of the layer of the system but for the lock and the
                // barrier of the index and the sync, and live as long as the process.
                unsafe { (*file).pMethods = &raw const database.methods };
                named(file, name);
            }
            return opened;
        }
        if flags & ffi::SQLITE_OPEN_WAL == 0 {
            return opened;
        }
        let journal = JOURNAL.get_or_init(|| {
            // SAFETY: as above: the methods that the layer of the system set.
            let mut methods = unsafe { *methods };
            let synced = methods.xSync;
            methods.xSync = Some(sync);
            Journal { methods, synced }
        });
        // SAFETY: the methods are those of the layer of the system but for the sync, and live as
        // long as the process.
        unsafe { (*file).pMethods = &raw const journal.methods };
        named(file, name);
        opened
    }

    /// Syncs a database file through the layer of the system, once the model of the disk took it.
    /// On the thread of a checkpointer, it runs first what a test set to run there.
    unsafe extern "C" fn flush(file: *mut ffi::sqlite3_file, flags: c_int) -> c_int {
        held_in_a_pass(Held::Database);
        noted(file);
        match DATABASE.get().and_then(|database| database.synced) {
            // SAFETY: the file is a database file that the layer of the system opened, whose sync
            // this is.
            Some(synced) => unsafe { synced(file, flags) },
            None => ffi::SQLITE_IOERR_FSYNC,
        }
    }

    /// Takes or lets go slots of the index of the journal through the layer of the system, and
    /// shows the test of this thread what it gave.
    unsafe extern "C" fn lock(
        file: *mut ffi::sqlite3_file,
        offset: c_int,
        n: c_int,
        flags: c_int,
    ) -> c_int {
        let gave = match DATABASE.get().and_then(|database| database.locks) {
            // SAFETY: the file is a database file that the layer of the system opened, whose lock of
            // the index this is.
            Some(locks) => unsafe { locks(file, offset, n, flags) },
            None => ffi::SQLITE_IOERR_SHMLOCK,
        };
        seen(Index::Locks {
            offset,
            n,
            flags,
            gave,
        });
        gave
    }

    /// Shows the test of this thread a barrier of the index of the journal, and passes it through
    /// the layer of the system.
    unsafe extern "C" fn pass(file: *mut ffi::sqlite3_file) {
        seen(Index::Barrier);
        if let Some(barrier) = DATABASE.get().and_then(|database| database.barrier) {
            // SAFETY: the file is a database file that the layer of the system opened, whose
            // barrier of the index this is.
            unsafe { barrier(file) }
        }
    }

    /// The file of a sync through the layer, at which a test holds a checkpointer.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(in crate::sqlite) enum Held {
        /// The journal of write-ahead.
        Journal,
        /// The database file.
        Database,
    }

    /// What a test runs at each sync through the layer on the thread of a checkpointer, where it
    /// set something ([`in_a_pass`]).
    static IN_A_PASS: Mutex<Option<Hold>> = Mutex::new(None);

    /// What a test runs at a sync on the thread of a checkpointer.
    type Hold = Arc<dyn Fn(Held) + Send + Sync>;

    /// Runs `hold` at each sync through the layer on the thread of a checkpointer, with the file
    /// that it syncs, until the guard that this gives is dropped. A checkpoint syncs the journal
    /// before it copies it, and holds the lock of the checkpoint meanwhile: a wait in `hold` at the
    /// journal is a copy of the journal that takes long, and one at the database file a sync of the
    /// file that takes long.
    pub(in crate::sqlite) fn in_a_pass(hold: impl Fn(Held) + Send + Sync + 'static) -> InAPass {
        *IN_A_PASS.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(hold));
        InAPass
    }

    /// Runs what a test set to run at a sync of `synced`, where this is the thread of a
    /// checkpointer.
    fn held_in_a_pass(synced: Held) {
        if std::thread::current().name() != Some("hive-store-checkpoint") {
            return;
        }
        let hold = IN_A_PASS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(hold) = hold {
            // A panic stops here, since SQLite, which called the layer, cannot unwind.
            let _ = catch_unwind(AssertUnwindSafe(|| hold(synced)));
        }
    }

    /// What [`in_a_pass`] gives: its drop ends what the test set to run.
    pub(in crate::sqlite) struct InAPass;

    impl Drop for InAPass {
        fn drop(&mut self) {
            *IN_A_PASS.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }

    /// Fails the sync where a test asked for it, and gives it to the layer of the system
    /// otherwise. On the thread of a checkpointer, it runs first what a test set to run there.
    unsafe extern "C" fn sync(file: *mut ffi::sqlite3_file, flags: c_int) -> c_int {
        held_in_a_pass(Held::Journal);
        if FAIL_NEXT.swap(false, Ordering::SeqCst) {
            FAILED.fetch_add(1, Ordering::SeqCst);
            return ffi::SQLITE_IOERR_FSYNC;
        }
        noted(file);
        match JOURNAL.get().and_then(|journal| journal.synced) {
            // SAFETY: the file is a journal that the layer of the system opened, whose sync this
            // is.
            Some(synced) => unsafe { synced(file, flags) },
            None => ffi::SQLITE_IOERR_FSYNC,
        }
    }
}

thread_local! {
    /// Whether the next sync of a folder of the bodies on this thread fails.
    static FOLDER_FAILS_NEXT: Cell<bool> = const { Cell::new(false) };
    /// The syncs of a folder of the bodies that the layer failed on this thread.
    static FOLDERS_FAILED: Cell<u64> = const { Cell::new(0) };
}

/// The sync of a folder of the bodies through the layer, which the blob store asks for before it
/// syncs a folder on Linux and macOS, in a test build alone: an error where a test on this thread
/// asked for one ([`with_a_failing_sync_of_a_folder`]), and nothing otherwise.
pub(crate) fn folder_synced() -> std::io::Result<()> {
    if FOLDER_FAILS_NEXT.replace(false) {
        FOLDERS_FAILED.set(FOLDERS_FAILED.get() + 1);
        return Err(std::io::Error::other(
            "the test layer of files failed the sync of a folder of the bodies",
        ));
    }
    Ok(())
}

/// What the blob store does with the file of a body, as it tells the layer in a test build alone
/// ([`of_a_body`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OfABody {
    /// A put wrote the file under a name beside its place.
    Written,
    /// A put moved the file onto its name, and `synced` it before.
    Moved { synced: bool },
    /// The file on its name is about to be read and held to its hash.
    Held,
    /// The file on its name is about to be opened again for its sync.
    Opens,
    /// The file on its name is about to be synced.
    Syncs,
    /// The names in a folder are about to be synced, on Linux and macOS.
    Names,
    /// The sync of a file or of a folder failed, and nobody was told yet.
    Failed,
}

/// What a test runs at each step of the bodies of a store. An error fails the step.
type OnABody = Arc<dyn Fn(OfABody, &Path) -> std::io::Result<()> + Send + Sync>;

/// What the tests run at the steps of the bodies, each by the home of its store.
static ON_THE_BODIES: Mutex<Vec<(PathBuf, OnABody)>> = Mutex::new(Vec::new());

/// A step of the file of a body, or of a folder of the bodies, on whichever thread takes it: it runs
/// what a test set for the store of the home that the path stands in.
pub(crate) fn of_a_body(step: OfABody, path: &Path) -> std::io::Result<()> {
    let on = ON_THE_BODIES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(home, _)| path.starts_with(home))
        .map(|(_, on)| Arc::clone(on));
    on.map_or(Ok(()), |on| on(step, path))
}

/// Runs `on` at each step of the bodies of the store of a home, until the guard that this gives is
/// dropped. It runs on the thread that takes the step, and a wait in it holds the step.
pub(super) fn on_the_bodies(
    home: &Home,
    on: impl Fn(OfABody, &Path) -> std::io::Result<()> + Send + Sync + 'static,
) -> OnTheBodies {
    let mut set = ON_THE_BODIES.lock().unwrap_or_else(PoisonError::into_inner);
    set.push((home.folder().to_owned(), Arc::new(on)));
    OnTheBodies(home.folder().to_owned())
}

/// What [`on_the_bodies`] gives: its drop ends what the test set to run.
pub(super) struct OnTheBodies(PathBuf);

impl Drop for OnTheBodies {
    fn drop(&mut self) {
        let mut set = ON_THE_BODIES.lock().unwrap_or_else(PoisonError::into_inner);
        set.retain(|(home, _)| *home != self.0);
    }
}

/// The model of the disk for the files of the bodies of a store: which of them are synced, and which
/// names, of a file and of a folder. On Windows no folder is synced, since the file system logs a move
/// of a file and writes its log with a sync of the file.
#[derive(Default)]
pub(super) struct Bodies {
    /// The home of the store.
    home: PathBuf,
    /// The files that were synced, and the names, by their paths.
    synced: Mutex<(BTreeSet<PathBuf>, BTreeSet<PathBuf>)>,
}

/// What a loss of power leaves of the file of a body that was not synced.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Loss {
    /// No file under the name.
    Gone,
    /// A file that holds nothing.
    Empty,
    /// A file of the length of the body that holds zeros.
    Zeros,
    /// The first half of the body.
    Half,
    /// The body.
    Whole,
}

impl Loss {
    /// Every one.
    pub(super) const ALL: [Self; 5] = [
        Self::Gone,
        Self::Empty,
        Self::Zeros,
        Self::Half,
        Self::Whole,
    ];
}

impl Bodies {
    /// The model of the bodies of the store of a home, before the first put.
    pub(super) fn of(home: &Home) -> Arc<Self> {
        Arc::new(Self {
            home: home.folder().to_owned(),
            synced: Mutex::default(),
        })
    }

    /// Takes a step of the bodies.
    pub(super) fn told(&self, step: OfABody, path: &Path) {
        let mut state = self.synced.lock().unwrap_or_else(PoisonError::into_inner);
        let (files, names) = &mut *state;
        match step {
            OfABody::Written | OfABody::Held | OfABody::Opens | OfABody::Failed => {}
            OfABody::Moved { synced } => {
                names.remove(path);
                files.remove(path);
                if synced {
                    files.insert(path.to_owned());
                }
            }
            OfABody::Syncs => {
                files.insert(path.to_owned());
            }
            OfABody::Names => {
                let entries = std::fs::read_dir(path).expect("a folder of the bodies is listed");
                names.extend(entries.map(|entry| entry.expect("an entry reads").path()));
            }
        }
    }

    /// Whether a file stays whole under its name through a loss of power.
    pub(super) fn lasts(&self, file: &Path) -> bool {
        let state = self.synced.lock().unwrap_or_else(PoisonError::into_inner);
        let mut above = file.ancestors().take_while(|above| *above != self.home);
        state.0.contains(file) && (cfg!(windows) || above.all(|above| state.1.contains(above)))
    }

    /// The files under the folder of the bodies as they stand, each by its path below the home, with
    /// its bytes and whether it lasts.
    pub(super) fn files(&self) -> Vec<(PathBuf, Vec<u8>, bool)> {
        let mut folders = vec![self.home.join(FOLDER)];
        let mut files = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten() {
                let path = entry.expect("an entry reads").path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let below = path.strip_prefix(&self.home).expect("below the home");
                    files.push((below.to_owned(), bytes_of(&path), self.lasts(&path)));
                }
            }
        }
        files.sort();
        files
    }
}

/// Writes the files of [`Bodies::files`] into a home, as a loss of power leaves them: one that lasts
/// is whole, and of any other one what `loss` says.
pub(super) fn bodies_left(
    files: &[(PathBuf, Vec<u8>, bool)],
    into: &Home,
    mut loss: impl FnMut() -> Loss,
) {
    for (below, bytes, lasts) in files {
        let left = match if *lasts { Loss::Whole } else { loss() } {
            Loss::Gone => continue,
            Loss::Empty => Vec::new(),
            Loss::Zeros => vec![0; bytes.len()],
            Loss::Half => bytes[..bytes.len() / 2].to_vec(),
            Loss::Whole => bytes.clone(),
        };
        let file = into.folder().join(below);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(&file, left).expect("the file is written");
    }
}

/// Runs `work` with the next sync of a folder of the bodies on this thread failing, and gives
/// what it gave and how many such syncs failed while it ran. A sync that did not come by its end
/// does not fail later.
#[cfg(unix)]
fn with_a_failing_sync_of_a_folder<T>(work: impl FnOnce() -> T) -> (T, u64) {
    let before = FOLDERS_FAILED.get();
    FOLDER_FAILS_NEXT.set(true);
    let done = work();
    FOLDER_FAILS_NEXT.set(false);
    (done, FOLDERS_FAILED.get() - before)
}

/// The body that a group puts, whose commit fails.
const BODY: &[u8] = b"a body of a group whose commit failed at the sync of the journal";

/// A body that the store held before the group, which the group removes.
const HELD: &[u8] = b"a body held before the group, which the group removes";

/// Takes the lock of the tests of this module, so that the sync that fails is the one of the test
/// that asked. A test that failed while it held the lock leaves nothing that the next one needs.
pub(super) fn one_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The draw that makes the id of a store of these tests.
fn made() -> Draw {
    draw(
        &SimulatedClock::new(Timestamp::MIN),
        &SeededEntropy::new(22),
    )
    .expect("a seeded source never fails")
}

/// Opens the store of a home as the daemon opens it.
pub(super) fn open(home: &Home) -> Opened {
    SqliteStore::open(
        home.folder(),
        made(),
        &Roots::default(),
        moving::Pause::none(),
    )
    .unwrap_or_else(|error| panic!("the store of {} opens: {error}", home.folder().display()))
}

/// Opens the store of a home as the daemon opens it, and the connection of its writer again
/// through the layer, set up as the opening sets it up: the journal of write-ahead, and a commit
/// that returns once the journal is synced.
pub(super) fn opened(home: &Home) -> SqliteStore {
    layer::register();
    let mut store = open(home).store;
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut through = Connection::open_with_flags_and_vfs(&store.file, flags, layer::NAME)
        .expect("the file opens through the layer");
    super::checkpoint::tries_again(&mut through).expect("the writer takes a lock again");
    set_up(&through, &store.file, true)
        .unwrap_or_else(|error| panic!("the connection is set up: {error}"));
    Temporary::Memory.set(&through).unwrap_or_else(|error| {
        panic!("the connection keeps its temporary storage in memory: {error}")
    });
    drop(core::mem::replace(&mut store.connection, through));
    store
}

/// A connection of a test to a database file, opened through the layer with `flags`, which waits
/// for no lock: the test of the thread that runs it sees what it does on the index of the journal
/// ([`layer::on_the_index`]).
pub(super) fn through_the_layer(file: &Path, flags: OpenFlags) -> Connection {
    layer::register();
    let connection = Connection::open_with_flags_and_vfs(file, flags, layer::NAME)
        .expect("the file opens through the layer");
    connection
        .busy_timeout(core::time::Duration::ZERO)
        .expect("no wait");
    connection
}

/// Commits the group that is open, with the sync of the journal failing, and holds that the
/// commit gave an error after the layer failed its sync.
fn commit_unsynced(store: &mut SqliteStore) {
    let (committed, failed) = layer::with_a_failing_sync(|| store.commit_group());
    assert_eq!(failed, 1, "the commit synced the journal through the layer");
    assert!(
        committed.is_err(),
        "a commit whose sync failed gives an error"
    );
}

/// The first text of the sample `ep-7`, and the id that it states.
fn first_text() -> (String, Uuid) {
    let text = Sample::Ep7
        .read()
        .expect("the sample reads")
        .texts
        .into_iter()
        .next()
        .expect("the sample holds a text");
    let stated: serde_json::Value = serde_json::from_str(&text).expect("the text is JSON");
    let id = stated["id"]
        .as_str()
        .and_then(|id| Uuid::parse_str(id).ok())
        .expect("the text states its id");
    (text, id)
}

/// The reference of a body, as the store makes it.
pub(super) fn reference_of(body: &[u8]) -> BodyRef {
    let digest: String = Sha256::digest(body)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    BodyRef::try_from(format!("sha256:{digest}")).expect("a reference of the scheme sha256")
}

/// The file of a reference in the blob store of a home.
pub(super) fn file_of(home: &Home, body: &BodyRef) -> PathBuf {
    let digest = body
        .as_str()
        .strip_prefix("sha256:")
        .expect("a reference of the scheme sha256");
    home.folder()
        .join(FOLDER)
        .join("sha256")
        .join(&digest[..2])
        .join(&digest[2..])
}

/// Copies every file under a folder, at any depth, into another.
fn copied(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap_or_else(|error| panic!("{} is made: {error}", to.display()));
    let entries = std::fs::read_dir(from)
        .unwrap_or_else(|error| panic!("{} is listed: {error}", from.display()));
    for entry in entries {
        let path = entry.expect("an entry reads").path();
        let target = to.join(path.file_name().expect("an entry has a name"));
        if path.is_dir() {
            copied(&path, &target);
        } else {
            let bytes = std::fs::read(&path)
                .unwrap_or_else(|error| panic!("{} reads: {error}", path.display()));
            std::fs::write(&target, bytes)
                .unwrap_or_else(|error| panic!("{} is written: {error}", target.display()));
        }
    }
}

/// What a stop of the process leaves of the store of `from`, made in the home `to`: the database,
/// its journal and the files of the bodies, copied while the writer of `from` is open.
pub(super) fn stopped(from: &Home, to: &Home) {
    for name in [FILE.to_owned(), format!("{FILE}-wal")] {
        let source = from.folder().join(&name);
        let bytes = std::fs::read(&source)
            .unwrap_or_else(|error| panic!("{} reads: {error}", source.display()));
        std::fs::write(to.folder().join(&name), bytes)
            .unwrap_or_else(|error| panic!("{name} is written: {error}"));
    }
    copied(&from.folder().join(FOLDER), &to.folder().join(FOLDER));
}

/// A group that removes a body held before it, puts another, and appends an event, and whose
/// commit fails at the sync of the journal. It gives the body held before, the body put and the
/// id of the event, and holds what the store as it stands holds after it: nothing of the group,
/// and both files.
fn a_group_whose_commit_failed(home: &Home, store: &mut SqliteStore) -> (BodyRef, BodyRef, Uuid) {
    let held = store.put(clean::passed(HELD)).expect("a body is put");
    let (text, id) = first_text();
    store
        .begin_group(crate::sqlite::Durability::Synced)
        .expect("a group begins");
    store.mark_job().expect("a job begins");
    assert!(
        store.remove_body(&held).expect("a removal"),
        "the removal finds the body held before"
    );
    let body = store.put(clean::passed(BODY)).expect("a body is put");
    store.append(vec![text]).expect("the event is appended");
    store.keep_job().expect("the job is kept");
    commit_unsynced(store);

    assert!(
        store.reader().get(id).expect("a read").is_none(),
        "the store as it stands holds no event of a group whose commit failed"
    );
    assert!(
        matches!(Blobs::get(&*store, &body), Err(BlobError::Unknown)),
        "the store as it stands holds no body that the group put"
    );
    assert_eq!(
        Blobs::get(&*store, &held).expect("the body held before"),
        HELD,
        "the store as it stands holds no removal of the group"
    );
    assert!(
        file_of(home, &body).exists(),
        "the commit that failed removed the file of its put"
    );
    assert!(file_of(home, &held).exists());
    (held, body, id)
}

/// D22.1 and D22.2: a group removes a body held before, puts another and appends an event, and
/// its commit fails at the sync of the journal, after the journal was written. The rollback
/// removes no file. The process stops, and the opening after it recovers the commit from the
/// journal: the event, the row of the body and its file are all there, and the body reads; the
/// removal of the group came back too, and the sweep of the opening removes its file.
#[test]
fn a_group_whose_commit_failed_at_the_sync_comes_back_whole_after_a_stop() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-back").expect("a home of the kit");
    let mut store = opened(&home);
    let (held, body, id) = a_group_whose_commit_failed(&home, &mut store);

    let after = Home::new("unsynced-back-after").expect("a home of the kit");
    stopped(&home, &after);
    drop(store);
    let again = open(&after);
    assert!(
        again.checked.is_some(),
        "the opening after a stop checks the file and sweeps the bodies"
    );
    assert!(
        again.store.reader().get(id).expect("a read").is_some(),
        "the opening after the stop recovered the event of the commit that failed"
    );
    assert_eq!(
        Blobs::get(&again.store, &body).expect("the body of the recovered commit reads"),
        BODY
    );
    assert!(file_of(&after, &body).exists());
    assert!(
        matches!(Blobs::get(&again.store, &held), Err(BlobError::Removed)),
        "the opening after the stop recovered the removal of the commit that failed"
    );
    assert!(
        !file_of(&after, &held).exists(),
        "the sweep left the file of a body whose recovered row is marked removed"
    );
    again.store.close().expect("the store closes");
}

/// D22.1 and D22.2: where the journal does not hold the commit that failed, the next opening
/// removes the file of its put. The store goes on after the commit that failed, and closes: the
/// close empties the journal of what its index does not hold, and leaves the store marked as not
/// stopped cleanly, since the sweep is owed. The next opening sweeps: the event and the row are not
/// there and the file goes, and the body that the group removed is held with its file.
#[test]
fn a_group_whose_commit_failed_and_did_not_last_leaves_no_file_after_the_next_opening() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-lost").expect("a home of the kit");
    let mut store = opened(&home);
    let (held, body, id) = a_group_whose_commit_failed(&home, &mut store);
    store.close().expect("the store closes");

    let again = open(&home);
    assert!(
        again.checked.is_some(),
        "the close after a commit that failed wrote the store clean"
    );
    assert!(again.store.reader().get(id).expect("a read").is_none());
    assert!(matches!(
        Blobs::get(&again.store, &body),
        Err(BlobError::Unknown)
    ));
    assert!(
        !file_of(&home, &body).exists(),
        "the opening left the file of a body whose row is not there"
    );
    assert_eq!(
        Blobs::get(&again.store, &held).expect("the body held before"),
        HELD
    );
    again.store.close().expect("the store closes");
}

/// D22.1 for a put outside a group, which runs in a group of its own: its commit fails at the
/// sync of the journal, and the put gives an error and leaves its file. The opening after a stop
/// recovers the row, and the body reads with its file.
#[test]
fn a_put_outside_a_group_whose_commit_failed_at_the_sync_comes_back_whole_after_a_stop() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-alone").expect("a home of the kit");
    let mut store = opened(&home);
    let (put, failed) = layer::with_a_failing_sync(|| store.put(clean::passed(BODY)));
    assert_eq!(failed, 1, "the put synced the journal through the layer");
    assert!(
        matches!(put, Err(BlobError::Store(_))),
        "a put whose commit failed gives {put:?}"
    );
    let body = reference_of(BODY);
    assert!(matches!(Blobs::get(&store, &body), Err(BlobError::Unknown)));
    assert!(
        file_of(&home, &body).exists(),
        "the commit that failed removed the file of its put"
    );

    let after = Home::new("unsynced-alone-after").expect("a home of the kit");
    stopped(&home, &after);
    drop(store);
    let again = open(&after);
    assert_eq!(
        Blobs::get(&again.store, &body).expect("the body of the recovered commit reads"),
        BODY
    );
    again.store.close().expect("the store closes");
}

/// D22.1: the files of a group whose commit failed stay for the life of the store, whatever a
/// later group does. A later group puts the same body again, and SQLite rolls it back before its
/// commit, as on a full disk, which writes nothing to the journal. Its rollback removes no file of
/// the body, so the opening after a stop, which recovers the commit that failed, finds the body
/// whole.
#[test]
fn a_later_group_that_sqlite_rolled_back_leaves_the_file_of_a_commit_that_failed() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-later").expect("a home of the kit");
    let mut store = opened(&home);
    store
        .begin_group(crate::sqlite::Durability::Synced)
        .expect("a group begins");
    store.mark_job().expect("a job begins");
    let body = store.put(clean::passed(BODY)).expect("a body is put");
    store.keep_job().expect("the job is kept");
    commit_unsynced(&mut store);

    let pages: i64 = store
        .connection
        .query_row("PRAGMA page_count", [], |row| row.get(0))
        .expect("the pages are counted");
    let _: i64 = store
        .connection
        .query_row(&format!("PRAGMA max_page_count = {pages}"), [], |row| {
            row.get(0)
        })
        .expect("the file grows by no page");
    store
        .begin_group(crate::sqlite::Durability::Synced)
        .expect("a group begins");
    store.mark_job().expect("a job begins");
    assert_eq!(
        store
            .put(clean::passed(BODY))
            .expect("the body is put again"),
        body
    );
    let full = store
        .connection
        .execute(
            "INSERT INTO differences (id, count, parts, first) VALUES (?1, 1, 0, ?2)",
            rusqlite::params![[9_u8; 16], "a".repeat(64 * 1024)],
        )
        .expect_err("the file is full");
    assert_eq!(full.sqlite_error_code(), Some(ErrorCode::DiskFull));
    assert!(
        store.keep_job().is_err(),
        "SQLite rolled the transaction of the group back"
    );
    store.rollback_group();
    assert!(
        file_of(&home, &body).exists(),
        "a later group that was rolled back removed the file of a commit that failed"
    );

    let after = Home::new("unsynced-later-after").expect("a home of the kit");
    stopped(&home, &after);
    drop(store);
    let again = open(&after);
    assert_eq!(
        Blobs::get(&again.store, &body).expect("the body of the recovered commit reads"),
        BODY
    );
    again.store.close().expect("the store closes");
}

/// D22.3: in the life of the store, a body of a group whose commit failed reads as unknown, a
/// removal finds no body, and a put of it again writes its row and its file, whatever the file
/// left before: here one body whose file the group left, put again alone, and one whose file is
/// gone, put again in a group. Both last through the close and the sweep of the next opening,
/// which keeps the file of a row that is present.
#[test]
fn a_body_of_a_commit_that_failed_reads_as_unknown_and_a_put_again_holds_it() {
    const GONE: &[u8] = b"a body of a group whose commit failed, whose file is gone";
    let _one = one_at_a_time();
    let home = Home::new("unsynced-again").expect("a home of the kit");
    let mut store = opened(&home);
    store
        .begin_group(crate::sqlite::Durability::Synced)
        .expect("a group begins");
    store.mark_job().expect("a job begins");
    let left = store.put(clean::passed(BODY)).expect("a body is put");
    let gone = store.put(clean::passed(GONE)).expect("a body is put");
    store.keep_job().expect("the job is kept");
    commit_unsynced(&mut store);

    for body in [&left, &gone] {
        assert!(
            matches!(Blobs::get(&store, body), Err(BlobError::Unknown)),
            "a body of a commit that failed reads as known"
        );
        assert!(
            !store.remove_body(body).expect("a removal"),
            "a removal finds a body of a commit that failed"
        );
    }
    std::fs::remove_file(file_of(&home, &gone)).expect("the file is removed by hand");

    assert_eq!(
        store
            .put(clean::passed(BODY))
            .expect("the body is put again"),
        left
    );
    assert_eq!(
        Blobs::get(&store, &left).expect("the body put again reads"),
        BODY
    );
    store
        .begin_group(crate::sqlite::Durability::Synced)
        .expect("a group begins");
    store.mark_job().expect("a job begins");
    assert_eq!(
        store
            .put(clean::passed(GONE))
            .expect("the body is put again"),
        gone
    );
    store.keep_job().expect("the job is kept");
    store.commit_group().expect("the group commits");
    assert_eq!(
        Blobs::get(&store, &gone).expect("the body put again reads"),
        GONE,
        "a put again did not write the file that was gone"
    );
    store.close().expect("the store closes");

    let again = open(&home);
    assert!(again.checked.is_some(), "the next opening sweeps");
    assert_eq!(
        Blobs::get(&again.store, &left).expect("the body put again reads"),
        BODY
    );
    assert_eq!(
        Blobs::get(&again.store, &gone).expect("the body put again reads"),
        GONE
    );
    again.store.close().expect("the store closes");
}

/// D22.5: a commit that fails leaves to the sweep only the bodies of its own group. A removal
/// outside a group is done while its file cannot go: a folder takes the name of the body, as in
/// the test of D15 on every system, and stands for a file that the system holds. The body waits on
/// the list. The folder goes and the file is there again, as a held file is once the system lets
/// it go. The next group puts a body, and its commit fails at the sync of the journal: its end
/// tries the file of the earlier removal again and removes it, and leaves the file of its own put
/// to the sweep of the next opening.
#[test]
fn a_commit_that_failed_leaves_to_the_sweep_only_the_bodies_of_its_own_group() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-own").expect("a home of the kit");
    let mut store = opened(&home);
    let earlier = store.put(clean::passed(HELD)).expect("a body is put");
    let file = file_of(&home, &earlier);
    std::fs::remove_file(&file).expect("the file is removed by hand");
    std::fs::create_dir_all(file.join("inside")).expect("a folder takes the name of the body");
    assert!(
        store.remove_body(&earlier).expect("the removal is done"),
        "the removal finds the body"
    );
    assert!(file.is_dir(), "the folder under the name of the body stays");
    std::fs::remove_dir_all(&file).expect("the folder goes");
    std::fs::write(&file, HELD).expect("the file is there again");

    store
        .begin_group(crate::sqlite::Durability::Synced)
        .expect("a group begins");
    store.mark_job().expect("a job begins");
    let body = store.put(clean::passed(BODY)).expect("a body is put");
    store.keep_job().expect("the job is kept");
    commit_unsynced(&mut store);
    assert!(
        !file.exists(),
        "the commit that failed left to the sweep the file of a removal of an earlier group: {}",
        file.display()
    );
    assert!(matches!(
        Blobs::get(&store, &earlier),
        Err(BlobError::Removed)
    ));
    assert!(
        file_of(&home, &body).exists(),
        "the commit that failed removed the file of its put"
    );
    store.close().expect("the store closes");
}

/// D22.6 on Linux and macOS, where a put syncs the folder of its body after the move of its file
/// onto its name. The layer fails that sync, for a put outside a group and for a put in a job of a
/// group. Each put gives an error and writes no row, while its file is on its name. Its reference
/// waits on the list of the bodies, so the end of its group removes the file: no file stays with
/// no row, and no sweep is owed, so the close is clean.
#[cfg(unix)]
#[test]
fn a_put_whose_folder_was_not_synced_leaves_no_file_without_its_row() {
    const IN_A_JOB: &[u8] = b"a body of a job, whose folder was not synced after the move";
    let _one = one_at_a_time();
    let home = Home::new("unsynced-folder").expect("a home of the kit");
    let mut store = open(&home).store;
    let (put, failed) = with_a_failing_sync_of_a_folder(|| store.put(clean::passed(BODY)));
    assert_eq!(failed, 1, "the put synced its folder through the layer");
    assert!(
        matches!(put, Err(BlobError::Store(_))),
        "a put whose folder was not synced gives {put:?}"
    );
    let alone = reference_of(BODY);
    assert!(matches!(
        Blobs::get(&store, &alone),
        Err(BlobError::Unknown)
    ));
    assert!(
        !file_of(&home, &alone).exists(),
        "a put outside a group whose folder was not synced left its file with no row"
    );

    store
        .begin_group(crate::sqlite::Durability::Synced)
        .expect("a group begins");
    store.mark_job().expect("a job begins");
    let (put, failed) = with_a_failing_sync_of_a_folder(|| store.put(clean::passed(IN_A_JOB)));
    assert_eq!(failed, 1, "the put synced its folder through the layer");
    assert!(
        matches!(put, Err(BlobError::Store(_))),
        "a put whose folder was not synced gives {put:?}"
    );
    let grouped = reference_of(IN_A_JOB);
    assert!(
        file_of(&home, &grouped).exists(),
        "the file of the put is on its name until the end of its group"
    );
    store.drop_job().expect("the job is dropped");
    store.commit_group().expect("the group commits");
    assert!(matches!(
        Blobs::get(&store, &grouped),
        Err(BlobError::Unknown)
    ));
    assert!(
        !file_of(&home, &grouped).exists(),
        "a put in a group whose folder was not synced left its file with no row"
    );
    store.close().expect("the store closes");

    let again = open(&home);
    assert!(
        again.checked.is_none(),
        "the close after a put whose folder was not synced left the store to be swept"
    );
    again.store.close().expect("the store closes");
}

/// The position of the last event of a store.
fn last_of(store: &SqliteStore) -> Position {
    let limit = NonZeroUsize::new(1_000).expect("a limit");
    let page = store.reader().read(&Scope::All, None, limit);
    let page = page.expect("the log reads");
    assert!(!page.more, "the log of the test is short");
    page.until.expect("the log holds an event")
}

/// Two groups of rows made at `at`, the page `n` of a test.
fn page_of_rows(n: u32, at: Position) -> [Folded; 2] {
    [2 * n, 2 * n + 1].map(|run| Folded {
        group: group(u64::from(run)),
        mark: mark("a build"),
        at,
        rows: vec![run_row(u64::from(run), 1, 1, true, "a row")],
    })
}

/// A page of rows outside a job is one commit, which syncs nothing, and so is the removal of rows
/// there, while an append outside a job syncs the journal as before.
#[test]
fn a_page_of_rows_outside_a_job_is_one_commit_without_a_sync() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-rows").expect("a home of the kit");
    let mut store = opened(&home);
    let journal = journal_of(&home);
    let counts = |store: &SqliteStore| (store.syncs().committed(), layer::syncs_of(&journal));
    let (commits, syncs) = counts(&store);
    store.append(vec![ended(1).1]).expect("the store appends");
    let after = counts(&store);
    assert_eq!(after.0, commits + 1, "an append is one commit");
    assert!(after.1 > syncs, "an append outside a job is synced");
    let page = page_of_rows(1, last_of(&store));
    store.fold(&page).expect("the rows are written");
    assert_eq!(counts(&store), (after.0 + 1, after.1), "a page of rows");
    let runs = page.map(|folded| folded.group.run);
    store.unfold(&runs).expect("the rows go");
    assert_eq!(counts(&store), (after.0 + 2, after.1), "a removal");
    store.append(vec![ended(2).1]).expect("the store appends");
    assert!(
        counts(&store).1 > after.1,
        "the append after the rows is synced again"
    );
    store.close().expect("the store closes");
}

/// A loss of power after rows that were written and not synced leaves them behind the log and never
/// ahead of it: each copy that the model of the disk leaves holds the pages of rows up to one of
/// them, each whole, and each page at a position that the log of that copy knows. Every other append
/// is written and not synced as well, so a loss may take events, and it takes the rows after them
/// too. The journal is copied into the file between pages, which syncs it first.
#[test]
fn a_loss_of_power_leaves_no_row_ahead_of_the_log() {
    let _one = one_at_a_time();
    let (mut behind, mut shorter, mut copied) = (0, 0, 0);
    for seed in 1..=3_u64 {
        let home = Home::new(&format!("unsynced-rows-{seed}")).expect("a home of the kit");
        let mut store = opened(&home);
        store.checkpoints.alone();
        store.checkpoints.bound(Bounds {
            after: u32::MAX,
            most: 60,
        });
        let disk = Disk::of(&home);
        let _kept = layer::keep(Arc::clone(&disk));
        let mut tearing = Draws(seed);
        let mut pages: Vec<(Uuid, [Folded; 2])> = Vec::new();
        // The file of the database changes by a copy of the journal alone.
        let mut file = disk.now()[0].clone();
        for n in 1..=16_u32 {
            let (id, text) = ended(n);
            if n % 2 == 0 {
                store.begin_group(Durability::Written).expect("a group");
                store.mark_job().expect("a job");
                store.append(vec![text]).expect("the store appends");
                store.keep_job().expect("the job is kept");
                store.commit_group().expect("the group commits");
                store.after_group();
            } else {
                store.append(vec![text]).expect("the store appends");
            }
            let page = page_of_rows(n, last_of(&store));
            store.fold(&page).expect("the rows are written");
            pages.push((id, page));
            let [now, _] = disk.now();
            copied += u32::from(now != file);
            file = now;
            for variant in 0..5 {
                let left = match variant {
                    0 => disk.left(None),
                    4 => disk.now(),
                    _ => disk.left(Some(&mut tearing)),
                };
                let after = Home::new(&format!("unsynced-rows-lost-{seed}-{n}-{variant}"))
                    .expect("a home of the kit");
                std::fs::write(after.folder().join(FILE), &left[0]).expect("the file is written");
                if !left[1].is_empty() {
                    std::fs::write(journal_of(&after), &left[1]).expect("the journal is written");
                }
                let copy = open(&after).store;
                let reader = copy.reader();
                let why = format!("the round {seed}, page {n}, variant {variant}");
                let there = |id: &Uuid| reader.get(*id).expect("a read").is_some();
                let events = pages.iter().take_while(|(id, _)| there(id)).count();
                let rows = reader.folded().expect("the rows read");
                assert_eq!(
                    rows.len() % 2,
                    0,
                    "{why}: a page is there in part: {rows:?}"
                );
                let whole = rows.len() / 2;
                assert!(
                    whole <= events,
                    "{why}: {whole} pages of rows over {events} events"
                );
                for (_, page) in &pages[..whole] {
                    for folded in page {
                        let run = folded.group.run;
                        let at = rows.iter().find(|at| at.group == run);
                        let at = at.unwrap_or_else(|| panic!("{why}: the rows of {run} are gone"));
                        let made = (folded.at.change(), folded.at.check());
                        assert_eq!((at.change, at.check), made, "{why}: {run}");
                        let key = Key::Run(run).text();
                        let row = reader.row(&folded.mark, "runs", &key).expect("a read");
                        assert_eq!(row.as_ref(), folded.rows.first(), "{why}: {run}");
                        let known = reader.read(&Scope::All, Some(&folded.at), NonZeroUsize::MIN);
                        assert!(
                            known.is_ok(),
                            "{why}: the log does not know {run}: {known:?}"
                        );
                    }
                }
                behind += u32::from(whole < events);
                shorter += u32::from(events < pages.len());
                drop(reader);
                copy.close().expect("the copy closes");
            }
        }
        store.close().expect("the store closes");
    }
    assert!(
        behind > 0 && shorter > 0 && copied > 3,
        "the rounds saw too little: {behind} copies whose rows are behind, {shorter} whose log is, \
         and {copied} pages after which the journal was copied"
    );
}

/// How long a test waits for what a thread of the store sends or does, by the timeout of a channel
/// or a condition: far past what it takes.
const WAIT: Duration = Duration::from_secs(30);

/// The model of the disk of a store, which a test keeps through the layer ([`layer::keep`]): the
/// database file and its journal, each as it stood at the start of its last sync. A sync through
/// the layer takes the file that it syncs, and the syncer of the store takes the journal through
/// its seam ([`watched`]).
pub(super) struct Disk {
    /// The canonical path of the database file and of its journal, each with its bytes at its last
    /// sync.
    files: [(PathBuf, Mutex<Vec<u8>>); 2],
}

impl Disk {
    /// The model of the disk of the store of a home that was opened as the daemon opens it, whose
    /// opening synced what it wrote: each file as it stands.
    pub(super) fn of(home: &Home) -> Arc<Self> {
        let at = |name: String| {
            let path = home.folder().join(name);
            let path = std::fs::canonicalize(&path)
                .unwrap_or_else(|error| panic!("{} is there: {error}", path.display()));
            let bytes = Mutex::new(bytes_of(&path));
            (path, bytes)
        };
        Arc::new(Self {
            files: [at(FILE.to_owned()), at(format!("{FILE}-wal"))],
        })
    }

    /// Takes a file of the model as it stands: what a sync that begins now puts on the disk.
    pub(super) fn synced(&self, path: &Path) {
        self.synced_as(path, bytes_of);
    }

    /// Takes a file of the model as `read` gives it, which runs under the lock of its bytes.
    fn synced_as(&self, path: &Path, read: impl Fn(&Path) -> Vec<u8>) {
        for (each, bytes) in &self.files {
            if each == path {
                // The lock comes before the read. An assignment evaluates its right side first, so
                // in one line the file would be read before the lock is held, and a thread that read
                // it earlier could put its older copy over the newer one of another sync.
                let mut bytes = bytes.lock().unwrap_or_else(PoisonError::into_inner);
                *bytes = read(each);
            }
        }
    }

    /// The database file and its journal as they stand: what a loss of power leaves where the system wrote
    /// all of both before it.
    pub(super) fn now(&self) -> [Vec<u8>; 2] {
        [bytes_of(&self.files[0].0), bytes_of(&self.files[1].0)]
    }

    /// What a loss of power now leaves of the database file and of its journal: each as it stood
    /// at its last sync, and where `draws` are given, with any part of what was written to it
    /// since ([`torn`]).
    pub(super) fn left(&self, draws: Option<&mut Draws>) -> [Vec<u8>; 2] {
        let synced = |at: usize| {
            self.files[at]
                .1
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        };
        match draws {
            None => [synced(0), synced(1)],
            Some(draws) => [
                torn(&synced(0), &bytes_of(&self.files[0].0), draws),
                torn(&synced(1), &bytes_of(&self.files[1].0), draws),
            ],
        }
    }
}

/// The model of the disk reads a file under the lock of its bytes, so of two syncs of one file the
/// later read is the one that stays. Read before the lock, an older copy of the journal could go
/// over a newer one, and a loss of power would seem to take commits that were synced.
#[test]
fn the_model_of_the_disk_reads_a_file_under_the_lock_of_its_bytes() {
    let at = |name: &str| (PathBuf::from(name), Mutex::new(b"before".to_vec()));
    let disk = Disk {
        files: [at("file"), at("journal")],
    };
    let reads = Cell::new(0);
    disk.synced_as(Path::new("journal"), |path| {
        assert_eq!(path, Path::new("journal"));
        assert!(
            disk.files[1].1.try_lock().is_err(),
            "the journal is read while another sync may put its bytes"
        );
        reads.set(reads.get() + 1);
        b"after".to_vec()
    });
    assert_eq!(reads.get(), 1, "a sync reads its file once");
    assert_eq!(
        disk.left(None),
        [b"before".to_vec(), b"after".to_vec()],
        "a sync takes its own file and no other"
    );
}

/// The bytes of a file, none where it is not there.
pub(super) fn bytes_of(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

/// A seeded source of numbers for the parts of a file that a loss of power keeps (splitmix64).
pub(super) struct Draws(u64);

impl Draws {
    /// The next number.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// A file as a loss of power may leave it: the bytes `synced` at its last sync, and of each sector
/// of 512 bytes that was written since, the sector as it stands `now` or as it was synced, as the
/// draws say, with the length of either.
fn torn(synced: &[u8], now: &[u8], draws: &mut Draws) -> Vec<u8> {
    const SECTOR: usize = 512;
    let length = match draws.next() % 2 {
        0 => synced.len(),
        _ => now.len(),
    };
    let padded = |bytes: &[u8]| {
        let mut padded = bytes.to_vec();
        padded.resize(length, 0);
        padded
    };
    let (old, new) = (padded(synced), padded(now));
    let mut file = old.clone();
    for start in (0..length).step_by(SECTOR) {
        let end = (start + SECTOR).min(length);
        if old[start..end] != new[start..end] && draws.next() % 2 == 1 {
            file[start..end].copy_from_slice(&new[start..end]);
        }
    }
    file
}

/// A gate that holds each pass of the syncer, or of the checkpointer, of a store while it is shut,
/// within [`WAIT`].
#[derive(Default)]
struct Gate {
    /// Whether the gate is open, the passes that it holds, and the passes that came to it.
    state: Mutex<(bool, u32, u32)>,
    changed: Condvar,
}

impl Gate {
    /// Opens or shuts the gate.
    fn set(&self, open: bool) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).0 = open;
        self.changed.notify_all();
    }

    /// Waits while the gate is shut, within [`WAIT`].
    fn pass(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.1 += 1;
        state.2 += 1;
        self.changed.notify_all();
        let (mut state, _) = self
            .changed
            .wait_timeout_while(state, WAIT, |state| !state.0)
            .unwrap_or_else(PoisonError::into_inner);
        state.1 -= 1;
    }

    /// The passes that the gate holds now.
    fn held(&self) -> u32 {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).1
    }

    /// Waits until the gate holds a pass, within [`WAIT`], and fails the test past it.
    fn holding(&self) {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let (_state, waited) = self
            .changed
            .wait_timeout_while(state, WAIT, |state| state.1 == 0)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(!waited.timed_out(), "the gate holds a pass within {WAIT:?}");
    }

    /// The passes that came to the gate, held or let through.
    fn came(&self) -> u32 {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).2
    }

    /// Waits until `passes` passes came to the gate, within [`WAIT`], and fails the test past it.
    fn come(&self, passes: u32) {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let (_state, waited) = self
            .changed
            .wait_timeout_while(state, WAIT, |state| state.2 < passes)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(
            !waited.timed_out(),
            "{passes} passes come to the gate within {WAIT:?}"
        );
    }
}

/// Has each pass of the syncer of a store take the journal into the model of the disk, where one is
/// given, as the sync of the pass begins, and then wait at `gate`: a pass held there is a sync that
/// takes long, and what the writer commits meanwhile came after the sync began.
fn watched(store: &SqliteStore, gate: &Arc<Gate>, disk: Option<&Arc<Disk>>) {
    let (gate, disk) = (Arc::clone(gate), disk.map(Arc::clone));
    store.syncer.seam(move || {
        if let Some(disk) = &disk {
            disk.synced(&disk.files[1].0);
        }
        gate.pass();
        Ok(())
    });
}

/// The id and the text of the end of the run `n`, an event of its own.
pub(super) fn ended(n: u32) -> (Uuid, String) {
    let id = format!("019af81b-6c00-7707-8707-0707{n:08x}");
    let text = format!(
        r#"{{"id":"{id}","at":"2026-12-07T10:00:00.000Z","node":"019af81b-6c00-7707-8707-070707070700","source":"hook","run":"{id}","kind":"run.ended","version":1,"data":{{"outcome":"closed"}}}}"#
    );
    (Uuid::parse_str(&id).expect("the id is a UUID"), text)
}

/// The journal of the store of a home.
pub(super) fn journal_of(home: &Home) -> PathBuf {
    home.folder().join(format!("{FILE}-wal"))
}

/// What a job of these tests saw, from its job and from its answer.
#[derive(Debug)]
struct Seen {
    /// The commit of its group, as the job read it.
    commit: Option<u64>,
    /// `PRAGMA synchronous` of the writer, as the job read it: 1 is NORMAL and 2 FULL.
    level: i64,
    /// The syncs of the journal through the layer at its answer.
    journal: u64,
    /// The passes of the syncer that ended at its answer.
    passes: u64,
    /// What the store was synced through at its answer.
    through: u64,
}

/// Runs a job that appends the end of the run `n` and is answered once it is as `durable` as it
/// asks, and gives what it saw.
fn seen(log: &Log, home: &Home, n: u32, durable: Durability) -> Seen {
    let (journal, syncs) = (journal_of(home), log.syncs().clone());
    let (answer, answered) = channel();
    log.run_as(
        durable,
        move |store: &mut SqliteStore| {
            let commit = store.group_commit();
            let level: i64 = store
                .connection
                .query_row("PRAGMA synchronous", [], |row| row.get(0))
                .map_err(crate::contract::StoreError::new)?;
            store.append(vec![ended(n).1])?;
            Ok((commit, level))
        },
        move |done| {
            let _ = answer.send(done.map(|(commit, level)| Seen {
                commit,
                level,
                journal: layer::syncs_of(&journal),
                passes: syncs.passes(),
                through: syncs.synced_through(),
            }));
        },
    )
    .expect("the writer thread runs");
    answered
        .recv_timeout(WAIT)
        .expect("the job is answered")
        .unwrap_or_else(|error| panic!("the job of the run {n} failed: {error}"))
}

/// Waits until the syncer of a store ended `passes` passes, within [`WAIT`].
fn passed(syncs: &Syncs, passes: u64) {
    syncs.passed(passes, WAIT);
}

/// A job handed as written is answered with no sync between its commit and its answer: its commit
/// syncs nothing, under `synchronous=NORMAL`, and the syncer, held at its gate, ended no pass. Once
/// the gate opens, the syncer syncs the journal behind the answer, and the store is synced through
/// the commit.
#[test]
fn a_job_handed_as_written_is_answered_with_no_sync_between_its_commit_and_its_answer() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-written").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    watched(&store, &gate, None);
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let before = layer::syncs_of(&journal_of(&home));
    let job = seen(&log, &home, 1, Durability::Written);
    assert_eq!(job.commit, Some(1), "the job is of the first commit");
    assert_eq!(job.level, 1, "the group commits under NORMAL");
    assert_eq!(
        job.journal, before,
        "the commit of a job handed as written syncs no journal"
    );
    assert_eq!(
        (job.passes, job.through),
        (0, 0),
        "the answer waits for no pass of the syncer, and the store is not synced through it yet"
    );
    gate.set(true);
    passed(log.syncs(), 1);
    assert_eq!(
        log.syncs().synced_through(),
        1,
        "the syncer syncs the journal behind the answer"
    );
    running
        .stop()
        .expect("the writer thread stops")
        .close()
        .expect("the store closes");
}

/// A job handed as synced is answered after the sync of its commit: its group commits under
/// `synchronous=FULL`, which synced the journal once before the answer, and the store is synced
/// through it at its answer, with no pass of the syncer.
#[test]
fn a_job_handed_as_synced_is_answered_after_the_sync_of_its_commit() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-synced").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    watched(&store, &gate, None);
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let written = seen(&log, &home, 1, Durability::Written);
    let synced = seen(&log, &home, 2, Durability::Synced);
    assert_eq!((written.level, synced.level), (1, 2));
    assert_eq!(
        synced.journal,
        written.journal + 1,
        "the commit of the job synced the journal once before its answer"
    );
    assert_eq!(
        (synced.commit, synced.through, synced.passes),
        (Some(2), 2, 0),
        "the store is synced through the commit at its answer, with no pass of the syncer"
    );
    gate.set(true);
    running
        .stop()
        .expect("the writer thread stops")
        .close()
        .expect("the store closes");
}

/// What a job handed as synced that reads and changes no row read, and what it saw at its
/// answer: the commit of its group, `PRAGMA synchronous` of the writer, what the store was synced
/// through, and the passes of the syncer that had ended.
type Read = Result<(Option<u64>, i64, u64, u64), String>;

/// Hands a job as synced that reads and changes no row, and gives the wait for its answer.
fn read_as_synced(log: &Log) -> Receiver<Read> {
    read_then(log, |read| read)
}

/// Hands a job as synced that reads and changes no row, and gives the wait for what `then` makes
/// of its answer on the thread that answers it, at the answer.
fn read_then<T: Send + 'static>(
    log: &Log,
    then: impl FnOnce(Read) -> T + Send + 'static,
) -> Receiver<T> {
    let (answer, answered) = channel();
    let syncs = log.syncs().clone();
    log.run(
        |store: &mut SqliteStore| {
            let level: i64 = store
                .connection
                .query_row("PRAGMA synchronous", [], |row| row.get(0))
                .map_err(crate::contract::StoreError::new)?;
            Ok((store.group_commit(), level))
        },
        move |done| {
            let read = done
                .map(|(commit, level)| (commit, level, syncs.synced_through(), syncs.passes()))
                .map_err(|error| error.to_string());
            let _ = answer.send(then(read));
        },
    )
    .expect("the writer thread runs");
    answered
}

/// Stops the writer thread and closes the store, within [`WAIT`], and fails the test past it: a
/// close that never ends fails the test that waits for it, and does not hang the run.
fn closed_in_time(running: Running) {
    let (closed, closes) = channel();
    std::thread::spawn(move || {
        let _ = closed.send(
            running
                .stop()
                .and_then(SqliteStore::close)
                .map_err(|error| error.to_string()),
        );
    });
    closes
        .recv_timeout(WAIT)
        .expect("the store closes within the bound")
        .expect("the store closes");
}

/// A job handed as synced whose group changes no row, after a job handed as written whose commit
/// the syncer did not sync yet, is answered once the store is synced through its commit: SQLite's
/// commit of a group that changed nothing writes no frame and syncs nothing, under `FULL` too, so
/// the writer wakes the syncer at once and goes on, and the syncer answers the job once its pass
/// covered the commit. A loss of power at the answer leaves the commit before it, so an answer
/// that decides never rests on what a loss of power may still take. The model of the disk takes
/// the journal as a held pass is let go, so that a pass held at the gate has synced nothing yet.
#[test]
fn a_job_handed_as_synced_that_changes_no_row_is_answered_once_the_commits_before_it_are_synced() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-empty").expect("a home of the kit");
    let store = opened(&home);
    let disk = Disk::of(&home);
    let _kept = layer::keep(Arc::clone(&disk));
    let gate = Arc::new(Gate::default());
    {
        let (gate, disk) = (Arc::clone(&gate), Arc::clone(&disk));
        store.syncer.seam(move || {
            gate.pass();
            disk.synced(&disk.files[1].0);
            Ok(())
        });
    }
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let first = seen(&log, &home, 1, Durability::Written);
    assert_eq!((first.commit, first.through), (Some(1), 0));
    let at_the_answer = Arc::clone(&disk);
    let answered = read_then(&log, move |read| (read, at_the_answer.left(None)));
    log.syncs().reached(2, WAIT);
    let third = seen(&log, &home, 3, Durability::Written);
    assert_eq!(
        (third.commit, third.journal),
        (Some(3), first.journal),
        "the writer goes on with the next group meanwhile, and no commit synced the journal"
    );
    assert!(
        matches!(answered.try_recv(), Err(TryRecvError::Empty)),
        "the writer is done with the group of the job, which waits for the sync of the commit \
         before it while the syncer is held"
    );
    gate.set(true);
    let (read, left) = answered.recv_timeout(WAIT).expect("the job is answered");
    let (commit, level, through, passes) = read.expect("the job is answered as synced");
    assert_eq!(
        (commit, level),
        (Some(2), 2),
        "the job is of the second commit, under FULL"
    );
    assert!(
        through >= 2 && passes >= 1,
        "the syncer answers it once its pass covered the commit: through {through}, {passes} passes"
    );
    let after = Home::new("unsynced-empty-after").expect("a home of the kit");
    std::fs::write(after.folder().join(FILE), &left[0]).expect("the file is written");
    if !left[1].is_empty() {
        std::fs::write(journal_of(&after), &left[1]).expect("the journal is written");
    }
    let copy = SqliteStore::open(
        after.folder(),
        made(),
        &Roots::default(),
        moving::Pause::none(),
    )
    .expect("the copy opens");
    let held = copy
        .store
        .reader()
        .get(ended(1).0)
        .expect("a read")
        .is_some();
    copy.store.close().expect("the copy closes");
    assert!(
        held,
        "a loss of power at the answer leaves the commit before it"
    );
    closed_in_time(running);
}

/// A job handed as synced whose group changes no row, where every commit before it is synced, is
/// answered at once: its answer rests on nothing that a loss of power may take, and waits for no
/// pass of the syncer. Its commit, under `FULL`, moves what the store is synced through to itself,
/// so a job after it that changes no row is answered at once too, and the syncer is never woken.
#[test]
fn a_job_handed_as_synced_that_changes_no_row_after_synced_commits_is_answered_at_once() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-empty-synced").expect("a home of the kit");
    let store = opened(&home);
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let first = seen(&log, &home, 1, Durability::Synced);
    assert_eq!((first.commit, first.through), (Some(1), 1));
    assert_eq!(
        read_as_synced(&log).recv_timeout(WAIT),
        Ok(Ok((Some(2), 2, 2, 0))),
        "the job is answered at its commit, which synced nothing and is synced with the one before"
    );
    assert_eq!(
        read_as_synced(&log).recv_timeout(WAIT),
        Ok(Ok((Some(3), 2, 3, 0))),
        "a job after it that changes no row is answered at its commit as well"
    );
    assert_eq!(log.syncs().wakes(), 0, "the syncer is never woken");
    assert_eq!(layer::syncs_of(&journal_of(&home)), first.journal);
    closed_in_time(running);
}

/// A syncer that begins late covers what the writer committed meanwhile, and the writer does not
/// wake it for that again. The pass that the first group asked for is held before it takes the
/// last commit, until the second group ended, and the writer goes on once that pass covered both:
/// so a test that waits for what the writer does after a group waits for the wake or for the sync.
#[test]
fn a_syncer_that_begins_late_covers_the_next_group_and_is_not_woken_for_it() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-late").expect("a home of the kit");
    let store = opened(&home);
    let late = Arc::new(Gate::default());
    let held = Arc::clone(&late);
    store.syncer.begins(move || held.pass());
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let syncs = log.syncs().clone();
    hooked(&log, &home, 1);
    syncs.woken_or_synced(1, WAIT);
    late.holding();
    assert_eq!(syncs.synced_through(), 0, "no pass took a commit");
    let (answer, answered) = channel();
    let (_, text) = ended(2);
    let after = syncs.clone();
    log.run_as(
        Durability::Written,
        move |store: &mut SqliteStore| store.append(vec![text]).map(drop),
        move |done| {
            // The writer answers after the commit and before it looks at what is not synced.
            late.set(true);
            after.synced(2, WAIT);
            let _ = answer.send(done.is_ok());
        },
    )
    .expect("the writer thread runs");
    assert_eq!(
        answered.recv_timeout(WAIT),
        Ok(true),
        "the second group is kept"
    );
    syncs.woken_or_synced(2, WAIT);
    // The writer runs the next job once it did what it does after the second group.
    let (reads, read) = channel();
    let wakes = syncs.clone();
    log.run_as(
        Durability::Written,
        move |_: &mut SqliteStore| Ok(wakes.wakes()),
        move |done| {
            let _ = reads.send(done.ok());
        },
    )
    .expect("the writer thread runs");
    assert_eq!(
        read.recv_timeout(WAIT),
        Ok(Some(1)),
        "the pass that the first group asked for covered the second too, and none was asked for it"
    );
    closed_in_time(running);
}

/// A change of the schema writes frames that `total_changes` does not count. Where a group of jobs
/// handed as written makes one and changes no row, under `NORMAL`, which syncs nothing, a job
/// handed as synced that changes no row after it waits for the syncer all the same, though the
/// store is synced through every commit before that group.
#[test]
fn a_job_handed_as_synced_after_a_written_change_of_the_schema_waits_for_the_syncer() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-schema").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    watched(&store, &gate, None);
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let first = seen(&log, &home, 1, Durability::Synced);
    assert_eq!(first.through, 1);
    let (made, making) = channel();
    log.run_as(
        Durability::Written,
        |store: &mut SqliteStore| {
            store
                .connection
                .execute_batch("CREATE TABLE made_by_the_test (n INTEGER)")
                .map_err(crate::contract::StoreError::new)
        },
        move |done| {
            let _ = made.send(done.map_err(|error| error.to_string()));
        },
    )
    .expect("the writer thread runs");
    making
        .recv_timeout(WAIT)
        .expect("the job is answered")
        .expect("the table is made");
    let answered = read_as_synced(&log);
    log.syncs().reached(3, WAIT);
    seen(&log, &home, 4, Durability::Written);
    assert!(
        matches!(answered.try_recv(), Err(TryRecvError::Empty)),
        "the job waits for a pass of the syncer, which its gate holds"
    );
    gate.set(true);
    let (commit, _, through, passes) = answered
        .recv_timeout(WAIT)
        .expect("the job is answered")
        .expect("the job is answered as synced");
    assert_eq!(commit, Some(3));
    assert!(
        through >= 3 && passes >= 1,
        "a pass of the syncer covered the commit: through {through}, {passes} passes"
    );
    closed_in_time(running);
}

/// The writer wakes the syncer at once for a group whose jobs wait for it, and does not wait for
/// its queue to empty: in a stream of groups, a group of jobs handed as synced that change no row,
/// after a group of written appends, is answered while the writer runs a later group that holds it.
#[test]
fn the_writer_wakes_the_syncer_at_once_for_a_group_that_waits_for_it() {
    use crate::log::writer::GROUP_MOST;
    let _one = one_at_a_time();
    let home = Home::new("unsynced-empty-stream").expect("a home of the kit");
    let store = opened(&home);
    let queue = NonZeroUsize::new(3 * GROUP_MOST).expect("a queue");
    let (log, running) = Log::start(store, queue).expect("the writer thread starts");
    let hold = |log: &Log| {
        let (go, gone) = channel::<()>();
        let (runs, running) = channel::<()>();
        log.run_as(
            Durability::Written,
            move |_: &mut SqliteStore| {
                let _ = runs.send(());
                let _ = gone.recv_timeout(WAIT);
                Ok(())
            },
            |_| {},
        )
        .expect("the writer thread runs");
        (go, running)
    };
    let (first, held) = hold(&log);
    held.recv_timeout(WAIT).expect("the first holding job runs");
    for n in 1..=u32::try_from(GROUP_MOST).expect("a count") {
        let (_, text) = ended(n);
        log.run_as(
            Durability::Written,
            move |store: &mut SqliteStore| store.append(vec![text]).map(|_| ()),
            |_| {},
        )
        .expect("the writer thread runs");
    }
    let reads: Vec<Receiver<Read>> = (0..GROUP_MOST).map(|_| read_as_synced(&log)).collect();
    let (last, holds) = hold(&log);
    drop(first);
    holds.recv_timeout(WAIT).expect("the last holding job runs");
    for read in &reads {
        let (commit, _, through, _) = read
            .recv_timeout(WAIT)
            .expect("the job is answered while the writer holds a later group")
            .expect("the job is answered as synced");
        assert_eq!(commit, Some(3));
        assert!(through >= 3, "the store is synced through {through}");
    }
    drop(last);
    running
        .stop()
        .expect("the writer thread stops")
        .close()
        .expect("the store closes");
}

/// A job handed as synced that waits for the syncer, as one whose group changed no row after a
/// commit not synced yet, is answered with an error where the sync of the syncer fails, and is
/// answered by a pass of the syncer as the store closes, where the store closes first: the pass
/// that ran as the close came covers only the commit before the job, and the syncer passes again.
#[test]
fn a_job_that_waits_for_the_syncer_is_answered_where_its_sync_fails_or_the_store_closes() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-empty-fails").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    let shut = Arc::clone(&gate);
    store.syncer.seam(move || {
        shut.pass();
        Err(std::io::Error::other(
            "the test fails the sync of the syncer",
        ))
    });
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    seen(&log, &home, 1, Durability::Written);
    // The pass for the first commit is held, so it is the one that fails, after the job's commit.
    gate.holding();
    let answered = read_as_synced(&log);
    log.syncs().reached(2, WAIT);
    gate.set(true);
    let answer = answered.recv_timeout(WAIT).expect("the job is answered");
    assert!(
        answer
            .as_ref()
            .is_err_and(|error| error.contains("a sync of the store failed")),
        "{answer:?}"
    );
    closed_in_time(running);
    let home = Home::new("unsynced-empty-closes").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    let shut = Arc::clone(&gate);
    let (began, begins) = channel::<()>();
    let began = Mutex::new(began);
    store.syncer.seam(move || {
        let _ = began
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(());
        shut.pass();
        Ok(())
    });
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let syncs = log.syncs().clone();
    seen(&log, &home, 1, Durability::Written);
    begins
        .recv_timeout(WAIT)
        .expect("a pass for the first commit begins");
    let answered = read_as_synced(&log);
    syncs.reached(2, WAIT);
    let store = running.stop().expect("the writer thread stops");
    let (closed, closes) = channel();
    std::thread::spawn(move || {
        let _ = closed.send(store.close().map_err(|error| error.to_string()));
    });
    syncs.stopping(WAIT);
    assert_eq!(
        answered.try_recv(),
        Err(TryRecvError::Empty),
        "the job waits for the passes of the close, which the test holds"
    );
    gate.set(true);
    closes
        .recv_timeout(WAIT)
        .expect("the close ends within the bound")
        .expect("the store closes");
    let (commit, _, through, passes) = answered
        .recv_timeout(WAIT)
        .expect("the job is answered")
        .expect("a pass of the close answers the job as synced");
    assert_eq!((commit, through, passes), (Some(2), 2, 2));
}

/// After a sync failed, a job handed as synced whose group changes no row is answered with an
/// error: its commit synced nothing, and no pass of the syncer covers it any more. Once a group that
/// changed a row synced its commit under `FULL`, a job after it whose group changes no row is
/// answered at its commit again, as one whose commit before it is synced.
#[test]
fn after_a_failed_sync_a_job_handed_as_synced_that_changes_no_row_waits_for_a_sync_of_its_own() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-empty-failed").expect("a home of the kit");
    let store = opened(&home);
    store.syncer.seam(|| {
        Err(std::io::Error::other(
            "the test fails the sync of the syncer",
        ))
    });
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    seen(&log, &home, 1, Durability::Written);
    passed(log.syncs(), 1);
    assert!(
        log.syncs().failure().is_some(),
        "the sync of the syncer failed"
    );
    let answer = read_as_synced(&log)
        .recv_timeout(WAIT)
        .expect("the job is answered");
    assert!(
        answer
            .as_ref()
            .is_err_and(|error| error.contains("a sync of the store failed")),
        "a job whose commit no sync covered is answered with an error: {answer:?}"
    );
    let third = seen(&log, &home, 3, Durability::Synced);
    assert_eq!((third.level, third.through), (2, 0));
    assert_eq!(
        read_as_synced(&log).recv_timeout(WAIT),
        Ok(Ok((Some(4), 2, 0, 1))),
        "a job after a commit that synced the journal is answered at its commit, with no pass"
    );
    closed_in_time(running);
}

/// A job handed as synced that waits for the syncer is answered by its pass while the checkpointer
/// is held in a pass of its own: the two threads share no lock, and the answer waits for no
/// checkpoint.
#[test]
fn a_job_that_waits_for_the_syncer_is_answered_while_the_checkpointer_is_held_in_its_pass() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-empty-copying").expect("a home of the kit");
    let mut store = opened(&home);
    store.checkpoints.bound(Bounds {
        after: 1,
        most: u32::MAX,
    });
    let copying = Arc::new(Gate::default());
    let held = Arc::clone(&copying);
    store.checkpoints.hold(move || held.pass());
    let gate = Arc::new(Gate::default());
    watched(&store, &gate, None);
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    seen(&log, &home, 1, Durability::Written);
    copying.holding();
    let answered = read_as_synced(&log);
    log.syncs().reached(2, WAIT);
    seen(&log, &home, 3, Durability::Written);
    assert!(
        matches!(answered.try_recv(), Err(TryRecvError::Empty)),
        "the job waits for a pass of the syncer, which its gate holds"
    );
    gate.set(true);
    let (commit, _, through, _) = answered
        .recv_timeout(WAIT)
        .expect("the job is answered while the checkpointer is held")
        .expect("the job is answered as synced");
    assert_eq!(commit, Some(2));
    assert!(through >= 2, "the store is synced through {through}");
    assert!(
        copying.held() > 0,
        "the checkpointer is still held in its pass at the answer"
    );
    copying.set(true);
    closed_in_time(running);
}

/// A syncer whose thread panics fails as a sync that failed: the job that waits for its pass is
/// answered with an error at once, not at the close, and the writer commits every later group
/// under `FULL`.
#[test]
fn a_syncer_that_panics_answers_the_job_that_waits_for_it_with_an_error() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-syncer-panics").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    let shut = Arc::clone(&gate);
    store.syncer.seam(move || {
        shut.pass();
        panic!("the test panics in a pass of the syncer")
    });
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    seen(&log, &home, 1, Durability::Written);
    gate.holding();
    let answered = read_as_synced(&log);
    log.syncs().reached(2, WAIT);
    gate.set(true);
    let answer = answered
        .recv_timeout(WAIT)
        .expect("the job is answered before the close");
    assert!(
        answer
            .as_ref()
            .is_err_and(|error| error.contains("a sync of the store failed")),
        "{answer:?}"
    );
    let failure = log.syncs().failure();
    assert!(
        failure
            .as_ref()
            .is_some_and(|why| why.contains("the syncer of the journal panicked")),
        "{failure:?}"
    );
    assert_eq!(
        seen(&log, &home, 3, Durability::Written).level,
        2,
        "the writer commits under FULL from then on"
    );
    closed_in_time(running);
}

/// What waits for a sync and panics as it is dropped, where the sync fails, stops no other answer
/// and no thread of the store: the job that waits beside it is answered with an error, and what
/// asked to be told of the failure is told.
#[test]
fn what_waits_for_a_sync_and_panics_as_it_is_dropped_stops_no_other_answer() {
    /// What panics as it is dropped.
    struct Panics;
    impl Drop for Panics {
        fn drop(&mut self) {
            panic!("the test panics as what waits for a sync is dropped");
        }
    }
    let _one = one_at_a_time();
    let home = Home::new("unsynced-drop-panics").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    let shut = Arc::clone(&gate);
    store.syncer.seam(move || {
        shut.pass();
        Err(std::io::Error::other(
            "the test fails the sync of the syncer",
        ))
    });
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    seen(&log, &home, 1, Durability::Written);
    gate.holding();
    let panics = Panics;
    log.syncs().once_synced(move || drop(panics));
    let (tell, told) = channel::<String>();
    log.syncs().once_failed(move |why| {
        let _ = tell.send(why.to_owned());
    });
    let answered = read_as_synced(&log);
    log.syncs().reached(2, WAIT);
    gate.set(true);
    let answer = answered.recv_timeout(WAIT).expect("the job is answered");
    assert!(
        answer
            .as_ref()
            .is_err_and(|error| error.contains("a sync of the store failed")),
        "{answer:?}"
    );
    let why = told.recv_timeout(WAIT);
    assert!(
        why.as_ref()
            .is_ok_and(|why| why.contains("the test fails the sync of the syncer")),
        "what asked to be told of the failure is told: {why:?}"
    );
    assert_eq!(
        seen(&log, &home, 3, Durability::Written).level,
        2,
        "the writer commits under FULL from then on"
    );
    closed_in_time(running);
}

/// The syncer's handle of the journal stays the file of the name of the journal while the journal
/// starts again many times and is cut back to nothing at each start: SQLite starts the journal
/// again in the same file and cuts that file, and removes it only as the last connection closes.
/// A handle of a file that the name no longer named would sync nothing of the journal.
#[cfg(unix)]
#[test]
fn on_unix_the_syncers_handle_stays_the_journal_as_it_starts_again_and_is_cut() {
    use std::os::unix::fs::MetadataExt as _;
    let _one = one_at_a_time();
    let home = Home::new("unsynced-handle").expect("a home of the kit");
    let mut store = opened(&home);
    store.checkpoints.bound(Bounds {
        after: u32::MAX,
        most: 4,
    });
    store.checkpoints.holds(WAIT);
    store
        .connection
        .execute_batch("PRAGMA journal_size_limit = 0")
        .expect("the journal is cut back to nothing at each start");
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let journal = journal_of(&home);
    let mut each = Vec::new();
    for n in 1..=40 {
        let job = seen(&log, &home, n, Durability::Written);
        log.syncs().synced(job.commit.expect("a commit"), WAIT);
        let named = std::fs::metadata(&journal).expect("the journal is there");
        each.push((log.syncs().handle(), Some((named.dev(), named.ino()))));
    }
    let restarts = bytes_of(&journal).get(12..16).map_or(0, |count| {
        u32::from_be_bytes([count[0], count[1], count[2], count[3]])
    });
    assert!(restarts >= 5, "the journal started again {restarts} times");
    assert!(
        each.iter().all(|(handle, named)| handle == named),
        "the syncer synced the file of the name of the journal at each pass: {each:?}"
    );
    running
        .stop()
        .expect("the writer thread stops")
        .close()
        .expect("the store closes");
}

/// A sync of the syncer that fails leaves what the store is synced through, then and later, and
/// turns the writer to `synchronous=FULL`: every later group syncs its commit, also of a job
/// handed as written. What waited for a sync, and what asks for one after the failure, is dropped
/// without a call. The store keeps the failure, and tells it once to what asked before it, and at
/// once to what asks after it.
#[test]
fn a_sync_of_the_syncer_that_fails_leaves_synced_through_and_turns_the_writer_to_full() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-syncer-fails").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    let shut = Arc::clone(&gate);
    store.syncer.seam(move || {
        shut.pass();
        Err(std::io::Error::other(
            "the test fails the sync of the syncer",
        ))
    });
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let first = seen(&log, &home, 1, Durability::Written);
    assert_eq!((first.level, first.through), (1, 0));
    let (waited, waits) = channel::<()>();
    log.syncs().once_synced(move || {
        let _ = waited.send(());
    });
    let (tell, told) = channel::<String>();
    let early = tell.clone();
    log.syncs().once_failed(move |why| {
        let _ = early.send(why.to_owned());
    });
    gate.set(true);
    passed(log.syncs(), 1);
    let failure = log.syncs().failure().expect("the store keeps the failure");
    assert!(
        failure.contains("the test fails the sync of the syncer"),
        "{failure}"
    );
    // The syncer tells the failure on its thread once the pass ended.
    assert_eq!(
        told.recv_timeout(WAIT),
        Ok(failure.clone()),
        "what asked before the failure is told why"
    );
    log.syncs().once_failed(move |why| {
        let _ = tell.send(why.to_owned());
    });
    assert_eq!(
        told.try_recv(),
        Ok(failure.clone()),
        "what asks after the failure is told at once"
    );
    assert_eq!(
        waits.recv_timeout(WAIT),
        Err(RecvTimeoutError::Disconnected),
        "what waited for the sync is dropped without a call"
    );
    let second = seen(&log, &home, 2, Durability::Written);
    assert_eq!(
        second.level, 2,
        "after a failed sync a group of jobs handed as written commits under FULL"
    );
    assert_eq!(
        second.journal,
        first.journal + 1,
        "its commit syncs the journal before its answer"
    );
    assert_eq!(
        log.syncs().synced_through(),
        0,
        "a sync that passes after the failure does not move what the store is synced through"
    );
    assert_eq!(
        told.recv_timeout(WAIT),
        Err(RecvTimeoutError::Disconnected),
        "the failure is told once to each that asked"
    );
    let (asked, asks) = channel::<()>();
    log.syncs().once_synced(move || {
        let _ = asked.send(());
    });
    assert_eq!(
        asks.recv_timeout(WAIT),
        Err(RecvTimeoutError::Disconnected),
        "what asks for a sync after the failure is dropped without a call"
    );
    closed_in_time(running);
}

/// A commit under `synchronous=FULL` whose sync of the journal fails, through the layer, is
/// answered with its error, leaves what the store is synced through, and turns the writer to
/// `FULL` for every later group, as a sync of the syncer that fails does.
#[test]
fn a_commit_whose_sync_failed_leaves_synced_through_and_turns_the_writer_to_full() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-commit-fails").expect("a home of the kit");
    let store = opened(&home);
    let gate = Arc::new(Gate::default());
    gate.set(true);
    watched(&store, &gate, None);
    let (log, running) = Log::start(store, NonZeroUsize::MIN).expect("the writer thread starts");
    let first = seen(&log, &home, 1, Durability::Written);
    assert_eq!(first.level, 1);
    passed(log.syncs(), 1);
    assert_eq!(log.syncs().synced_through(), 1);
    let (failed, syncs) = layer::with_a_failing_sync(|| {
        let (answer, answered) = channel();
        log.run(
            |store: &mut SqliteStore| store.append(vec![ended(2).1]),
            move |done| {
                let _ = answer.send(done.map(drop).map_err(|error| error.to_string()));
            },
        )
        .expect("the writer thread runs");
        answered.recv_timeout(WAIT).expect("the job is answered")
    });
    assert_eq!(syncs, 1, "the commit synced the journal through the layer");
    assert!(
        failed.is_err(),
        "the job of a commit whose sync failed is answered with the error"
    );
    assert!(
        log.syncs().failure().is_some(),
        "the store keeps the failure"
    );
    let third = seen(&log, &home, 3, Durability::Written);
    assert_eq!(
        third.level, 2,
        "after a failed sync a group of jobs handed as written commits under FULL"
    );
    assert_eq!(
        log.syncs().synced_through(),
        1,
        "the store is synced through what it was before the failure, and no further"
    );
    closed_in_time(running);
}

/// Who copies the journal into the database file in a round of a loss of power.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Copier {
    /// The writer, after a group, once the journal holds a few frames.
    Writer,
    /// The checkpointer, woken after nearly every group, on a connection through the layer.
    Checkpointer,
}

/// What the rounds of a loss of power saw.
#[derive(Default, Debug)]
struct Losses {
    /// The copies that a loss of power left, each opened and read.
    copies: u64,
    /// Those that lacked a tail of the commits.
    short: u64,
    /// The times that the journal started again.
    restarts: u32,
    /// The bodies that a commit of a copy put and that are unknown in it.
    unknown: u32,
}

/// What a job of a round does with one of the bodies of the round.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OnABodyOfTheRound {
    Put,
    Remove,
}

/// The bodies of a round, by their numbers: of any length up to a few sectors.
fn body_of_the_round(at: usize) -> Vec<u8> {
    format!("the body {at} of the round. ")
        .repeat(1 + at % 8 * 9)
        .into_bytes()
}

/// What the jobs of a round did with its bodies, in the order in which they ran: the commit, the number
/// of the body and what the job did.
type DoneToBodies = Arc<Mutex<Vec<(u64, usize, OnABodyOfTheRound)>>>;

/// Holds the bodies of a round in a copy that ends with the commit `last`, and gives how many of those
/// that a commit put are unknown in it. A body that the last act on it removed reads as removed, one
/// that no commit put as unknown, and neither has a file. A body that a commit put reads as it was put.
/// It may be unknown only where the store was not synced through that commit, and then a put holds it
/// again. No mark is left by the opening.
fn bodies_of_a_copy(
    home: &Home,
    store: &mut SqliteStore,
    done: &DoneToBodies,
    (last, through): (u64, u64),
    why: &str,
) -> u32 {
    let marks: u32 = store
        .connection
        .query_row("SELECT count(*) FROM bodies_owed", [], |row| row.get(0))
        .expect("the marks are counted");
    assert_eq!(marks, 0, "{why}: the opening leaves a mark");
    let done = done.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let mut unknown = 0;
    let of_a_round: BTreeSet<usize> = done.iter().map(|(_, at, _)| *at).collect();
    for at in of_a_round {
        let (body, mut state) = (body_of_the_round(at), None);
        for (commit, of, act) in &done {
            if *of == at && *commit <= last {
                state = match (*act, state) {
                    (OnABodyOfTheRound::Put, Some(Some(since))) => Some(Some(since)),
                    (OnABodyOfTheRound::Put, _) => Some(Some(*commit)),
                    (OnABodyOfTheRound::Remove, None) => None,
                    (OnABodyOfTheRound::Remove, Some(_)) => Some(None),
                };
            }
        }
        let reference = reference_of(&body);
        let read = Blobs::get(&*store, &reference);
        let there = file_of(home, &reference).exists();
        match (state, read) {
            (None, Err(BlobError::Unknown)) | (Some(None), Err(BlobError::Removed)) => {
                assert!(!there, "{why}: the body {at} left its file");
            }
            (Some(Some(_)), Ok(read)) => assert!(read == body, "{why}: the body {at} is another"),
            (Some(Some(since)), Err(BlobError::Unknown)) => {
                assert!(
                    since > through,
                    "{why}: the body {at} of the commit {since} is gone"
                );
                assert!(!there, "{why}: the body {at} left its file");
                unknown += 1;
                store.put(clean::passed(&body)).expect("it is put again");
                let read = Blobs::get(&*store, &reference).expect("it is there again");
                assert!(read == body, "{why}: the body {at} is another");
            }
            (state, read) => panic!("{why}: the body {at}, {state:?}, reads as {read:?}"),
        }
    }
    unknown
}

/// One round of losses of power. The store, opened as the daemon opens it, commits groups of one
/// to three jobs, five in six handed as written and the others as synced, each after a group of
/// one written job that holds the writer while they are queued, while the syncer passes
/// where its gate is open and waits where it is shut, as the draws of the round say, and the
/// journal is copied into the file and starts again after every few groups. The checkpointer, which
/// syncs the journal before it copies it, copies where a gate of its own is open and waits before
/// its copy where it is shut, as the draws say too. Before a loss, the draws may darken the group
/// and the one before it: both gates are shut through the two, and the jobs of the first are
/// handed as written, so that the pass of the syncer that the first woke is held. At the loss, that
/// pass ends, and the next is held before its sync begins: the store is synced through the first
/// group, and a loss finds the second's commits unsynced. After each group, the round waits until the writer is done
/// with it: until it woke the syncer, where the group was not synced at its commit, and until the
/// next group's holding job runs. Then it waits until the syncer synced the group where its gate is
/// open, or holds a pass where it is shut, and until the checkpointer settles where its gate is
/// open, so that what a loss of power finds comes from the draws and not from how soon a thread
/// runs. Every fourth group, a
/// loss of power: the copy that the model of the disk leaves, three copies with any part of
/// what was written since the last sync of each file, as draws of their own say, and two with all of
/// it, are each opened as the daemon opens a store.
/// Most jobs put a body besides, one of their own or one of eight, so that the same is put again, and some
/// of the jobs handed as synced remove one. A copy holds each file of a body that was synced, and of any other one nothing,
/// a part, zeros or all of it, as draws say, and nothing in one of the copies with the whole journal
/// ([`bodies_of_a_copy`]).
/// Each holds every commit up to some commit, whole, and none after it, and holds every commit
/// that the store was synced through before the loss. Every commit appends an event of its own,
/// the holding group's too, so that a store that says it is synced through one commit more than
/// it is fails the round.
fn losses_of_power(copier: Copier, seed: u64) -> Losses {
    const GROUPS: u32 = 48;
    let home = Home::new(&format!("unsynced-power-{seed}")).expect("a home of the kit");
    let mut store = opened(&home);
    match copier {
        Copier::Writer => {
            store.checkpoints.alone();
            store.checkpoints.bound(Bounds {
                after: u32::MAX,
                most: 40,
            });
        }
        Copier::Checkpointer => {
            store.checkpoints.through(layer::NAME);
            store.checkpoints.bound(Bounds {
                after: 8,
                most: u32::MAX,
            });
        }
    }
    let disk = Disk::of(&home);
    let _kept = layer::keep(Arc::clone(&disk));
    let gate = Arc::new(Gate::default());
    let late = Arc::new(Gate::default());
    late.set(true);
    let bodies = Bodies::of(&home);
    let _told = {
        let (late, bodies) = (Arc::clone(&late), Arc::clone(&bodies));
        on_the_bodies(&home, move |step, path| {
            // A pass that is late has not synced a body either.
            let syncer = std::thread::current().name() == Some("hive-store-syncer");
            if syncer && step == OfABody::Syncs {
                late.pass();
            }
            bodies.told(step, path);
            Ok(())
        })
    };
    let done: DoneToBodies = Arc::default();
    let mut on_bodies = Draws(seed.rotate_left(32));
    {
        let (gate, late, disk) = (Arc::clone(&gate), Arc::clone(&late), Arc::clone(&disk));
        store.syncer.seam(move || {
            late.pass();
            disk.synced(&disk.files[1].0);
            gate.pass();
            Ok(())
        });
    }
    let copying = Arc::new(Gate::default());
    let held = Arc::clone(&copying);
    store.checkpoints.hold(move || held.pass());
    let copies_settle = store.checkpoints.settles();
    let (log, running) = Log::start(store, NonZeroUsize::new(8).expect("a queue"))
        .expect("the writer thread starts");
    let syncs = log.syncs().clone();
    let mut draws = Draws(seed);
    let mut tearing = Draws(!seed);
    let mut commits: BTreeMap<u64, Vec<Uuid>> = BTreeMap::new();
    let mut losses = Losses::default();
    let mut n = 0;
    let mut dark = false;
    let mut copied = true;
    for group in 1..=GROUPS {
        if group % 4 == 3 {
            dark = draws.next().is_multiple_of(3);
        }
        let dark = dark && group % 4 != 1 && group % 4 != 2;
        let open = !dark && !draws.next().is_multiple_of(3);
        gate.set(open);
        let copies = !dark
            && match copier {
                Copier::Writer => true,
                Copier::Checkpointer => !draws.next().is_multiple_of(3),
            };
        let jobs = 1 + draws.next() % 3;
        let wakes = syncs.wakes();
        let (go, gone) = channel::<()>();
        let (running_hold, runs) = channel::<()>();
        let (answer, answers): (_, Receiver<(Uuid, Option<u64>)>) = channel();
        n += 1;
        let (held_id, held_text) = ended(n);
        let held_answer = answer.clone();
        log.run_as(
            Durability::Written,
            move |store: &mut SqliteStore| {
                let _ = running_hold.send(());
                let _ = gone.recv_timeout(WAIT);
                let commit = store.group_commit();
                store.append(vec![held_text])?;
                Ok(commit)
            },
            move |done| {
                if let Ok(commit) = done {
                    let _ = held_answer.send((held_id, commit));
                }
            },
        )
        .expect("the writer thread runs");
        runs.recv_timeout(WAIT).expect("the holding job runs");
        if copied {
            copies_settle(WAIT);
        }
        copying.set(copies);
        copied = copies;
        let mut synced = false;
        for _ in 0..jobs {
            n += 1;
            let (id, text) = ended(n);
            let durable = match draws.next() % 6 {
                0 if !dark => Durability::Synced,
                _ => Durability::Written,
            };
            synced |= durable == Durability::Synced;
            let answer = answer.clone();
            // One of eight, which other jobs put as well, or one of its own.
            let place = match on_bodies.next() % 16 {
                shared @ 0..8 => shared,
                _ => u64::from(n) + 8,
            };
            let place = usize::try_from(place).expect("a number");
            let act = match (on_bodies.next() % 4, durable) {
                (0, Durability::Written) => None,
                (0 | 1, Durability::Synced) => Some(OnABodyOfTheRound::Remove),
                _ => Some(OnABodyOfTheRound::Put),
            };
            let done = Arc::clone(&done);
            log.run_as(
                durable,
                move |store: &mut SqliteStore| {
                    let commit = store.group_commit();
                    store.append(vec![text])?;
                    let body = body_of_the_round(place);
                    match act {
                        None => {}
                        Some(OnABodyOfTheRound::Put) => {
                            store.put(clean::passed(&body)).map_err(StoreError::new)?;
                        }
                        Some(OnABodyOfTheRound::Remove) => {
                            match store.remove_body(&reference_of(&body)) {
                                Ok(_) | Err(BlobError::Unknown) => {}
                                Err(error) => return Err(StoreError::new(error)),
                            }
                        }
                    }
                    if let (Some(commit), Some(act)) = (commit, act) {
                        let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
                        done.push((commit, place, act));
                    }
                    Ok(commit)
                },
                move |done| {
                    if let Ok(commit) = done {
                        let _ = answer.send((id, commit));
                    }
                },
            )
            .expect("the writer thread runs");
        }
        drop(go);
        for _ in 0..=jobs {
            let (id, commit) = answers.recv_timeout(WAIT).expect("every job is answered");
            commits
                .entry(commit.expect("a job runs in a group"))
                .or_default()
                .push(id);
        }
        if !synced {
            syncs.woken_or_synced(wakes + 1, WAIT);
        }
        if open {
            syncs.synced(syncs.committed(), WAIT);
        } else if !synced {
            gate.holding();
        }
        if copies {
            copies_settle(WAIT);
        }
        if !group.is_multiple_of(4) {
            continue;
        }
        if dark {
            late.set(false);
            let passes = syncs.passes();
            gate.set(true);
            syncs.passed(passes + 1, WAIT);
        }
        let through = syncs.synced_through();
        let files = bodies.files();
        for variant in 0..6 {
            let left = match variant {
                0 => disk.left(None),
                1..=3 => disk.left(Some(&mut tearing)),
                _ => disk.now(),
            };
            let after = Home::new(&format!("unsynced-lost-{seed}-{group}-{variant}"))
                .expect("a home of the kit");
            std::fs::write(after.folder().join(FILE), &left[0]).expect("the file is written");
            if !left[1].is_empty() {
                std::fs::write(journal_of(&after), &left[1]).expect("the journal is written");
            }
            bodies_left(&files, &after, || match variant {
                4 => Loss::Gone,
                _ => Loss::ALL[usize::try_from(tearing.next() % 5).expect("a loss")],
            });
            let mut opened = SqliteStore::open(
                after.folder(),
                made(),
                &Roots::default(),
                moving::Pause::none(),
            )
            .unwrap_or_else(|error| {
                panic!(
                    "the copy of {copier:?} {seed} after the group {group}, variant {variant}, opens: {error}"
                )
            });
            let reader = opened.store.reader();
            let mut ended_at = None;
            for (commit, ids) in &commits {
                let held = ids
                    .iter()
                    .filter(|id| reader.get(**id).expect("a read").is_some())
                    .count();
                assert!(
                    held == 0 || held == ids.len(),
                    "{copier:?} {seed}, group {group}, variant {variant}: the commit {commit} is there in part, {held} of {}",
                    ids.len()
                );
                match (held > 0, ended_at) {
                    (true, None) => {}
                    (true, Some(gap)) => panic!(
                        "{copier:?} {seed}, group {group}, variant {variant}: the commit {commit} is there after the commit {gap}, which is not"
                    ),
                    (false, None) => ended_at = Some(*commit),
                    (false, Some(_)) => {}
                }
            }
            assert!(
                ended_at.is_none_or(|gap| gap > through),
                "{copier:?} {seed}, group {group}, variant {variant}: the store was synced through {through}, and the copy ends before the commit {ended_at:?}"
            );
            losses.copies += 1;
            if ended_at.is_some() {
                losses.short += 1;
            }
            drop(reader);
            let last = ended_at.map_or(u64::MAX, |gap| gap - 1);
            let why = format!("{copier:?} {seed}, group {group}, variant {variant}");
            let of_a_copy =
                bodies_of_a_copy(&after, &mut opened.store, &done, (last, through), &why);
            losses.unknown += of_a_copy;
            opened.store.close().expect("the copy closes");
        }
        if dark {
            late.set(true);
            syncs.synced(syncs.committed(), WAIT);
        }
    }
    gate.set(true);
    copying.set(true);
    let journal = bytes_of(&journal_of(&home));
    losses.restarts = journal.get(12..16).map_or(0, |count| {
        u32::from_be_bytes([count[0], count[1], count[2], count[3]])
    });
    running
        .stop()
        .expect("the writer thread stops")
        .close()
        .expect("the store closes");
    losses
}

/// A copy of a store that drops what was written after the last sync of each file, whole or in
/// part, opens to every commit up to some commit and none after it, never with a gap, and to at
/// least every commit that the store was synced through. The writer copies the journal into the
/// file, and the journal starts again over it.
#[test]
fn a_loss_of_power_leaves_the_commits_up_to_some_commit_where_the_writer_copies_the_journal() {
    let _one = one_at_a_time();
    for seed in [1, 2] {
        let losses = losses_of_power(Copier::Writer, seed);
        assert!(
            losses.restarts >= 3 && losses.short >= 1 && losses.copies == 72 && losses.unknown >= 1,
            "the round {seed} saw too little: {losses:?}"
        );
    }
}

/// As [`a_loss_of_power_leaves_the_commits_up_to_some_commit_where_the_writer_copies_the_journal`],
/// where the checkpointer copies the journal beside the writer.
#[test]
fn a_loss_of_power_leaves_the_commits_up_to_some_commit_where_the_checkpointer_copies_it() {
    let _one = one_at_a_time();
    for seed in [5, 6] {
        let losses = losses_of_power(Copier::Checkpointer, seed);
        assert!(
            losses.restarts >= 3 && losses.short >= 1 && losses.copies == 72 && losses.unknown >= 1,
            "the round {seed} saw too little: {losses:?}"
        );
    }
}

/// A hook is answered while the checkpointer copies a journal past its bound, however long the copy
/// takes. The pass is held inside its checkpoint, at the sync of the journal before it copies, with
/// the lock of the checkpoint taken: a copy that takes long. The writer waits for no pass while that
/// one runs. So every hook is answered while the copy is held, until the journal holds more than
/// `most` frames, and once the copy is let go the journal is copied whole and starts again.
#[test]
fn a_hook_is_answered_while_a_copy_of_a_journal_past_its_bound_takes_long() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-copy-held").expect("a home of the kit");
    let mut store = opened(&home);
    let bounds = Bounds { after: 4, most: 64 };
    store.checkpoints.through(layer::NAME);
    store.checkpoints.bound(bounds);
    store.checkpoints.holds(WAIT);
    let copying = Arc::new(Gate::default());
    let held = Arc::clone(&copying);
    let in_a_pass = layer::in_a_pass(move |synced| {
        if synced == layer::Held::Journal {
            held.pass();
        }
    });
    let settles = store.checkpoints.settles();
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    let mut n = 0;
    let hook = |n: u32| {
        assert!(
            seen(&log, &home, n, Durability::Written).commit.is_some(),
            "the hook {n} is answered within {WAIT:?}"
        );
    };
    while copying.held() == 0 {
        n += 1;
        assert!(
            n < 2_000,
            "a pass of the checkpointer is held inside its copy"
        );
        hook(n);
    }
    for _ in 0..BESIDE {
        n += 1;
        hook(n);
    }
    assert_eq!(
        copying.held(),
        1,
        "the pass is held inside its copy while the hooks are answered"
    );
    copying.set(true);
    drop(in_a_pass);
    let more = started_again(&log, &home, n, bounds.most, &settles);
    let store = running.stop().expect("the writer thread stops");
    let afters = store.checkpoints.afters();
    let beside: Vec<u32> = afters[afters.len() - BESIDE - more..afters.len() - more]
        .iter()
        .map(|after| after.frames)
        .collect();
    assert!(
        beside.windows(2).all(|two| two[0] < two[1]) && beside[BESIDE - 1] > bounds.most,
        "beside the held copy the journal only grew, past its bound of {} frames: {beside:?}",
        bounds.most
    );
    store.close().expect("the store closes");
}

/// Waits until the checkpointer, whose hold the test let go, runs no pass and none is wanted, as
/// `settles` does, however long the system takes for the syncs of its passes: they copied the
/// journal whole then. Then hands hooks after the hook `n` until the journal holds less than `most`
/// frames, as it does once it started again, and gives the hooks that this took. It reads the
/// journal from a connection of its own, which reads nothing and so holds nothing of the journal,
/// and fails the test where the journal did not start again within 10 hooks.
fn started_again(log: &Log, home: &Home, n: u32, most: u32, settles: &impl Fn(Duration)) -> usize {
    settles(WAIT);
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let looks = Connection::open_with_flags(home.folder().join(FILE), flags)
        .expect("a connection that looks at the journal opens");
    for more in 1..=10 {
        let _ = seen(log, home, n + more, Durability::Written);
        let journal = super::checkpoint::Journal::of(&looks).expect("the journal reads");
        if journal.is_some_and(|journal| journal.frames < most) {
            return usize::try_from(more).unwrap_or_default();
        }
    }
    panic!("once the hold is let go, the journal is copied whole and starts again");
}

/// Hands the hook `n`, a job that appends the end of the run `n` and is answered once it is
/// written, and fails the test where it is not answered within [`WAIT`].
fn hooked(log: &Log, home: &Home, n: u32) {
    assert!(
        seen(log, home, n, Durability::Written).commit.is_some(),
        "the hook {n} is answered within {WAIT:?}"
    );
}

/// What the writer did after each group so far, as a job of the writer reads it: a job that writes
/// nothing, which the writer runs once it did what it does after every group before it.
fn afters_so_far(log: &Log) -> Vec<After> {
    let (answer, answered) = channel();
    log.run_as(
        Durability::Written,
        |store: &mut SqliteStore| Ok(store.checkpoints.afters().to_vec()),
        move |done| {
            let _ = answer.send(done);
        },
    )
    .expect("the writer thread runs");
    answered
        .recv_timeout(WAIT)
        .expect("the job is answered")
        .unwrap_or_else(|error| panic!("the job that reads what the writer did failed: {error}"))
}

/// The times that the journal started again among `afters`: a group after which it held fewer
/// frames than after the group before.
fn starts(afters: &[After]) -> usize {
    afters
        .windows(2)
        .filter(|two| two[1].frames < two[0].frames)
        .count()
}

/// The hooks that a test hands beside a held pass, which take the journal past the bound `most` of
/// 64 frames. A new store holds more than 32 with its first hook, and a pass is held below `most`.
const BESIDE: usize = 60;

/// What holds a pass of the checkpointer of a store at its sync of `at`, while the journal holds a
/// few frames ([`Holder::hold`]).
/// - Each pass waits at its start, before its checkpoint, while `start` is shut.
/// - The sync of the journal is the first step of a copy. A pass held at the journal waits there
///   at `holding`. A pass held at the database file comes to `journal` there, which stands open,
///   and waits for the next commit, so that a commit overtakes it and the checkpointer syncs the
///   file itself after the copy, and that sync waits at `holding`.
struct Holder {
    /// The file of the sync at which the pass is held.
    at: layer::Held,
    /// Where each pass waits at its start.
    start: Arc<Gate>,
    /// Where a pass held at the database file comes to its sync of the journal.
    journal: Arc<Gate>,
    /// Where the pass is held.
    holding: Arc<Gate>,
}

impl Holder {
    /// Sets the holds on a store whose writer has not started, and gives the guard of the hold in the layer, whose
    /// drop ends the hold for every pass that comes to a sync after it.
    fn set(store: &SqliteStore, at: layer::Held) -> (Self, layer::InAPass) {
        let holder = Self {
            at,
            start: Arc::default(),
            journal: Arc::default(),
            holding: Arc::default(),
        };
        holder.journal.set(true);
        let start = Arc::clone(&holder.start);
        store.checkpoints.hold(move || start.pass());
        let (journal, holding, syncs) = (
            Arc::clone(&holder.journal),
            Arc::clone(&holder.holding),
            store.syncs(),
        );
        let in_a_pass = layer::in_a_pass(move |synced| {
            if synced == at {
                holding.pass();
            } else if synced == layer::Held::Journal {
                // The commit after every one that ended as the pass came here, which the test
                // hands once it saw the pass come.
                let next = syncs.committed() + 1;
                journal.pass();
                syncs.reached(next, WAIT);
            }
        });
        (holder, in_a_pass)
    }

    /// Lets a pass go through its start by the hooks after the hook `n`, and gives the hooks that
    /// this took. It hands hooks, each followed by a job that reads what the writer did after it,
    /// until the writer woke the checkpointer, and waits until its pass waits at its start: the
    /// journal holds a few frames then, which no copy took. The writer is idle. So the pass that it
    /// lets through its start finds frames to copy and the lock of the checkpoint free, and comes to
    /// its sync of the journal. Held at the database file, it waits there for one more hook. Every
    /// later pass goes through the start as it comes.
    fn begin(&self, log: &Log, home: &Home, n: u32) -> u32 {
        let mut more = 0;
        while (afters_so_far(log).last()).is_none_or(|last| last.wakes == 0) {
            more += 1;
            assert!(more < 100, "the writer wakes the checkpointer");
            hooked(log, home, n + more);
        }
        self.start.holding();
        self.start.set(true);
        if self.at == layer::Held::Database {
            self.journal.come(1);
            more += 1;
            hooked(log, home, n + more);
        }
        more
    }

    /// Holds a pass at its sync of `at` by the hooks after the hook `n`, and gives the hooks that
    /// this took ([`Self::begin`]).
    fn hold(&self, log: &Log, home: &Home, n: u32) -> u32 {
        let more = self.begin(log, home, n);
        self.holding.holding();
        more
    }

    /// Lets the pass that it holds at the database file go and holds the next one there, by the hook
    /// after the hook `n`, and gives the hooks that this took. The groups up to `most` asked for that
    /// next pass while the first was held, and the groups past `most` ask for none while a pass runs:
    /// so where the first pass was held past `most`, no group asks for a pass after the next one.
    fn hold_the_next(&self, log: &Log, home: &Home, n: u32) -> u32 {
        self.holding.set(true);
        self.journal.come(2);
        self.holding.set(false);
        hooked(log, home, n + 1);
        self.holding.holding();
        1
    }
}

/// A hook is answered while the checkpointer's sync of the database file takes long, and the writer
/// copies nothing meanwhile. The sync of the file of a pass is held while the journal holds a few
/// frames ([`Holder`]). A copy of the writer's own past `most` would sync the file beside the held
/// sync and wait for it, so it copies nothing, as a job of the writer reads before the sync is let
/// go. The writer waits for no pass while the held one runs, every hook is answered,
/// and once the sync is let go the journal is copied whole and starts again.
#[test]
fn a_hook_is_answered_while_the_checkpointer_syncs_the_file_for_long() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-file-sync-held").expect("a home of the kit");
    let mut store = opened(&home);
    let bounds = Bounds { after: 4, most: 64 };
    store.checkpoints.through(layer::NAME);
    store.checkpoints.bound(bounds);
    store.checkpoints.holds(WAIT);
    let (holder, in_a_pass) = Holder::set(&store, layer::Held::Database);
    let settles = store.checkpoints.settles();
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    let mut n = holder.hold(&log, &home, 0);
    let from = afters_so_far(&log).len();
    for _ in 0..BESIDE {
        n += 1;
        hooked(&log, &home, n);
    }
    let afters = afters_so_far(&log);
    assert_eq!(
        holder.holding.held(),
        1,
        "the sync of the file is held while the hooks are answered"
    );
    drop(in_a_pass);
    holder.holding.set(true);
    started_again(&log, &home, n, bounds.most, &settles);
    let store = running.stop().expect("the writer thread stops");
    let beside = &afters[from..];
    assert!(
        beside.iter().all(|after| !after.copied)
            && beside
                .last()
                .is_some_and(|after| after.frames > bounds.most),
        "beside the held sync the writer copied nothing, and the journal grew past its bound of {} \
         frames: {beside:?}",
        bounds.most
    );
    store.close().expect("the store closes");
}

/// The syncer's sync of the journal never runs beside the checkpointer's sync of the database file,
/// and no commit waits for either. The sync of the file of a pass is held while the journal holds a
/// few frames ([`Holder`]). The writer wakes the syncer once its queue is empty after a hook, and a
/// pass of the syncer comes to the lock of the syncs, which the sync of the file holds, and waits
/// there: it came to the lock, and took it no more. The hooks are answered all the while, and the
/// store is synced no further, until the sync of the file is let go and the syncer syncs every
/// commit before it.
#[test]
fn a_sync_of_the_journal_waits_for_the_checkpointers_sync_of_the_file_and_no_commit_waits() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-syncs-apart").expect("a home of the kit");
    let mut store = opened(&home);
    let bounds = Bounds {
        after: 4,
        most: u32::MAX,
    };
    store.checkpoints.through(layer::NAME);
    store.checkpoints.bound(bounds);
    let (holder, in_a_pass) = Holder::set(&store, layer::Held::Database);
    // The passes of the syncer that came to the lock of the syncs, and those that took it: gates
    // that stand open, and count.
    let (came, took) = (Arc::new(Gate::default()), Arc::new(Gate::default()));
    came.set(true);
    took.set(true);
    let (at_lock, in_lock) = (Arc::clone(&came), Arc::clone(&took));
    store.syncer.at_lock(move |_| at_lock.pass());
    store.syncer.in_lock(move || in_lock.pass());
    let syncs = store.syncs();
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    let mut n = holder.hold(&log, &home, 0);
    // While the sync of the file holds the lock, no pass of the syncer takes it. The hook after the
    // hold wakes the syncer, where no pass of it waits at the lock yet, and that pass comes to it.
    let taken = took.came();
    n += 1;
    hooked(&log, &home, n);
    came.come(taken + 1);
    let through = syncs.synced_through();
    for _ in 0..8 {
        n += 1;
        hooked(&log, &home, n);
    }
    let last = syncs.committed();
    assert!(
        holder.holding.held() == 1
            && took.came() == taken
            && syncs.synced_through() == through
            && through < last,
        "while the sync of the file is held the hooks are answered, and the syncer waits at the \
         lock of the syncs and syncs nothing: synced through {} of {last}, and its passes took the \
         lock {} times, where they had {taken} times before",
        syncs.synced_through(),
        took.came()
    );
    drop(in_a_pass);
    holder.holding.set(true);
    syncs.synced(last, WAIT);
    let store = running.stop().expect("the writer thread stops");
    store.close().expect("the store closes");
}

/// What the test of the bounds of the journal hears: a step of a wait of the writer for a pass, or
/// the answer of the hook `n`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Heard {
    Wait(Awaits),
    Answered(u32, bool),
}

/// However long a pass of the checkpointer takes, in its copy or in its sync of the file, the writer
/// waits for it for a bounded time, and the hooks go on. The pass is held while the journal holds a
/// few frames ([`Holder`]), and the bound of a wait is no time at all, so that the test waits for
/// none. The hooks are handed one after another:
/// - below the cap the writer waits for no pass, as one runs, and every hook is answered;
/// - from the cap on it waits after every group, each wait ends by its bound, and every hook is
///   answered;
/// - at the last bound it waits without a bound, and the next hook is not answered until the test
///   lets the pass go. Then that wait ends with a pass that copied the journal whole, the journal
///   starts again, and it never held more than the last bound and a group.
///
/// The writer copies nothing itself all the while.
#[test]
fn a_pass_that_takes_long_holds_the_hooks_for_the_bound_of_a_wait_until_the_last_bound() {
    for held in [layer::Held::Database, layer::Held::Journal] {
        held_for_the_bound_of_a_wait(held);
    }
}

/// The test of the bounds of the journal, with the pass of the checkpointer held at its sync of
/// `at`.
fn held_for_the_bound_of_a_wait(at: layer::Held) {
    const CAP: u32 = 128;
    const LAST: u32 = 256;
    let _one = one_at_a_time();
    let home = Home::new("unsynced-bounded").expect("a home of the kit");
    let mut store = opened(&home);
    let bounds = Bounds { after: 4, most: 64 };
    store.checkpoints.through(layer::NAME);
    store.checkpoints.bound(bounds);
    store.checkpoints.cap(CAP, LAST);
    store.checkpoints.holds(Duration::ZERO);
    let (heard, hears) = channel();
    let waits = heard.clone();
    store.checkpoints.awaits(move |step| {
        let _ = waits.send(Heard::Wait(step));
    });
    let (holder, in_a_pass) = Holder::set(&store, at);
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    let hand = |n: u32| {
        let heard = heard.clone();
        log.run_as(
            Durability::Written,
            move |store: &mut SqliteStore| store.append(vec![ended(n).1]).map(|_| ()),
            move |done| {
                let _ = heard.send(Heard::Answered(n, done.is_ok()));
            },
        )
        .expect("the writer thread runs");
    };
    let mut n = holder.hold(&log, &home, 0);
    let unbounded = Heard::Wait(Awaits::Begins { unbounded: true });
    // Each hook after the answer of the one before it, until the writer waits without a bound.
    let mut steps = Vec::new();
    'hooks: loop {
        n += 1;
        assert!(n < 2_000, "the journal reaches its last bound: {steps:?}");
        hand(n);
        loop {
            let step = (hears.recv_timeout(WAIT))
                .unwrap_or_else(|_| panic!("the hook {n} is answered beside the held pass"));
            steps.push(step);
            if step == unbounded {
                break 'hooks;
            }
            if step == Heard::Answered(n, true) {
                break;
            }
        }
    }
    let waiting = !steps.contains(&Heard::Answered(n, true));
    if !waiting {
        n += 1;
        hand(n);
    }
    assert_eq!(
        (holder.holding.held(), hears.try_recv().ok()),
        (1, None),
        "the pass is held, and the hook behind the last bound waits for it"
    );
    drop(in_a_pass);
    holder.holding.set(true);
    for step in [
        Heard::Wait(Awaits::Ends { passed: true }),
        Heard::Answered(n, true),
    ] {
        assert_eq!(hears.recv_timeout(WAIT), Ok(step), "held at {at:?}");
    }
    let store = running.stop().expect("the writer thread stops");
    let afters = store.checkpoints.afters();
    let last = (afters.iter())
        .position(|after| after.frames >= LAST)
        .expect("the journal reached its last bound");
    let from = afters[..last]
        .iter()
        .rposition(|after| after.frames < bounds.most)
        .map_or(0, |at| at + 1);
    let group = afters[..=last]
        .windows(2)
        .map(|two| two[1].frames.saturating_sub(two[0].frames))
        .max()
        .unwrap_or_default();
    assert!(
        afters[from..last]
            .iter()
            .all(|after| after.waited == (after.frames >= CAP).then_some(false)),
        "held at {at:?}: below the cap of {CAP} frames the writer waited for no pass, and from it \
         on after every group, by the bound of the wait: {:?}",
        &afters[from..last]
    );
    assert!(
        afters[last].waited == Some(true)
            && afters[last].frames < LAST + group
            && afters[last + 1].frames < bounds.most
            && afters.iter().all(|after| !after.copied),
        "held at {at:?}: at the last bound of {LAST} frames the writer waited for the pass, and the \
         journal started again after it: {:?}",
        &afters[last..]
    );
    store.close().expect("the store closes");
}

/// From `most` frames on, the writer waits once for a pass where none runs, which copies the
/// journal whole beside no commit, so that a stream of hooks that never pauses keeps the journal
/// within `most` frames and a group, and the writer copies nothing itself.
#[test]
fn a_stream_that_never_pauses_waits_for_a_pass_that_copies_the_journal_whole() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-stream").expect("a home of the kit");
    let mut store = opened(&home);
    let most = 32;
    store.checkpoints.bound(Bounds {
        after: u32::MAX,
        most,
    });
    store.checkpoints.holds(WAIT);
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    for n in 1..=200 {
        hooked(&log, &home, n);
    }
    let store = running.stop().expect("the writer thread stops");
    let afters = store.checkpoints.afters();
    let past: Vec<usize> = (0..afters.len())
        .filter(|at| afters[*at].frames >= most)
        .collect();
    assert!(
        past.len() >= 5
            && past.iter().all(|at| {
                afters[*at].waited == Some(true)
                    && afters.get(at + 1).is_none_or(|next| next.frames < most)
            })
            && afters.iter().all(|after| !after.copied),
        "the writer waited for a pass each time that the journal passed {most} frames, and the \
         journal started again: {afters:?}"
    );
    store.close().expect("the store closes");
}

/// A journal that a pass left long and not copied whole is copied by the passes that follow it, with
/// no group that asks for them, and the depth of the store says it: the writer keeps in it how long
/// the journal is while the pass is held, and the last pass keeps that nothing is left. The pass that
/// a group asked for last is held at its sync of the file while the hooks come
/// ([`Holder::hold_the_next`]), and none comes after it.
#[test]
fn a_long_journal_is_copied_whole_where_no_group_comes_any_more() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-quiet").expect("a home of the kit");
    let mut store = opened(&home);
    let bounds = Bounds { after: 4, most: 64 };
    store.checkpoints.through(layer::NAME);
    store.checkpoints.bound(bounds);
    store.checkpoints.holds(WAIT);
    let (holder, in_a_pass) = Holder::set(&store, layer::Held::Database);
    let (settles, depth) = (store.checkpoints.settles(), store.depth());
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    let mut n = holder.hold(&log, &home, 0);
    for _ in 0..BESIDE {
        n += 1;
        hooked(&log, &home, n);
    }
    n += holder.hold_the_next(&log, &home, n);
    hooked(&log, &home, n + 1);
    let last = (afters_so_far(&log).last().copied()).expect("the writer ran groups");
    assert!(
        last.frames >= bounds.most && last.passes == 1 && depth.frames() == last.frames,
        "the second pass is held, and the depth is that of the last group: {} frames of {last:?}",
        depth.frames()
    );
    drop(in_a_pass);
    holder.holding.set(true);
    settles(WAIT);
    assert_eq!(depth.frames(), 0, "the passes copied the journal whole");
    let store = running.stop().expect("the writer thread stops");
    let left = super::checkpoint::Journal::of(&store.connection).expect("the journal reads");
    assert!(
        left.is_some_and(|left| left.frames == last.frames && left.copied == left.frames)
            && store.checkpoints.wakes() == last.wakes,
        "the journal of {} frames is copied whole, and no group asked for a pass more: {left:?}",
        last.frames
    );
    store.close().expect("the store closes");
}

/// A group past `most` waits for a pass of its own while one runs that follows another by itself: that
/// one may have begun before the group, and a writer that went on beside every such pass would never
/// pause. The pass that a group asked for last is held at its sync of the file while the hooks come
/// ([`Holder::hold_the_next`]), and the one that follows it at its start.
#[test]
fn a_group_waits_for_the_pass_after_one_that_follows_by_itself() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-follows").expect("a home of the kit");
    let mut store = opened(&home);
    let bounds = Bounds { after: 4, most: 64 };
    store.checkpoints.through(layer::NAME);
    store.checkpoints.bound(bounds);
    store.checkpoints.holds(WAIT);
    let (heard, hears) = channel();
    store.checkpoints.awaits(move |step| {
        let _ = heard.send(step);
    });
    let (holder, in_a_pass) = Holder::set(&store, layer::Held::Database);
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    let mut n = holder.hold(&log, &home, 0);
    for _ in 0..BESIDE {
        n += 1;
        hooked(&log, &home, n);
    }
    n += holder.hold_the_next(&log, &home, n);
    n += 1;
    hooked(&log, &home, n);
    let before = (afters_so_far(&log).last().copied()).expect("the writer ran groups");
    assert!(
        before.frames >= bounds.most,
        "the journal is long: {before:?}"
    );
    holder.start.set(false);
    drop(in_a_pass);
    holder.holding.set(true);
    holder.start.holding();
    assert_eq!(hears.try_recv().ok(), None, "the writer waited for no pass");
    hooked(&log, &home, n + 1);
    assert_eq!(
        hears.recv_timeout(WAIT),
        Ok(Awaits::Begins { unbounded: false }),
        "the group waits, though a pass runs"
    );
    holder.start.set(true);
    assert_eq!(
        hears.recv_timeout(WAIT),
        Ok(Awaits::Ends { passed: true }),
        "the pass after that one ended"
    );
    let store = running.stop().expect("the writer thread stops");
    let last = store.checkpoints.afters().last().copied();
    assert!(
        store.checkpoints.wakes() == before.wakes + 1,
        "the group asked for a pass of its own: {last:?}"
    );
    store.close().expect("the store closes");
}

/// A pass that can copy nothing more, here beside a read held open, is followed by no other one:
/// the checkpointer waits for the next group, and the depth says that nothing waits for a copy.
#[test]
fn a_pass_that_can_copy_nothing_more_is_followed_by_none() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-read-held").expect("a home of the kit");
    let mut store = opened(&home);
    store.checkpoints.bound(Bounds { after: 4, most: 32 });
    store.checkpoints.holds(WAIT);
    let (settles, depth) = (store.checkpoints.settles(), store.depth());
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    hooked(&log, &home, 1);
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let reads = Connection::open_with_flags(home.folder().join(FILE), flags)
        .expect("a connection that reads opens");
    reads
        .execute_batch("BEGIN; SELECT count(*) FROM sqlite_schema;")
        .expect("the read begins");
    for n in 2..=60 {
        hooked(&log, &home, n);
    }
    settles(WAIT);
    let left = super::checkpoint::Journal::of(&reads).ok().flatten();
    let last = (afters_so_far(&log).last().copied()).expect("the writer ran groups");
    // That job is a group too, which is answered before the writer reads the journal after it and says its
    // length. Once the thread stopped, it did, and the pass that it waited for ended.
    let store = running.stop().expect("the writer thread stops");
    settles(WAIT);
    assert!(
        last.frames >= 32 && last.waited == Some(true) && depth.frames() == 0,
        "the read holds the journal at {last:?} frames, {left:?}, and the depth says that nothing \
         waits for a copy: {}",
        depth.frames()
    );
    drop(reads);
    store.close().expect("the store closes");
}

/// The writer wakes the syncer before it waits for a pass, so that what it answered is synced while
/// it waits. The pass is held at its start, and the bound of the wait is far past the test.
#[test]
fn what_was_answered_is_synced_while_the_writer_waits_for_a_pass() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-waits-synced").expect("a home of the kit");
    let mut store = opened(&home);
    store.checkpoints.bound(Bounds {
        after: u32::MAX,
        most: 16,
    });
    store.checkpoints.holds(WAIT * 20);
    let start = Arc::new(Gate::default());
    let held = Arc::clone(&start);
    store.checkpoints.hold(move || held.pass());
    let (heard, hears) = channel();
    store.checkpoints.awaits(move |step| {
        let _ = heard.send(step);
    });
    let syncs = store.syncs();
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    let mut n = 0;
    while start.held() == 0 {
        n += 1;
        assert!(n < 100, "the writer waits for a pass");
        hooked(&log, &home, n);
        // Each hook comes once the writer did what it does after the one before it, or waits.
        let (did, does) = channel();
        log.run_as(
            Durability::Written,
            |_: &mut SqliteStore| Ok(()),
            move |_| {
                let _ = did.send(());
            },
        )
        .expect("the writer thread runs");
        while does.try_recv().is_err() && start.held() == 0 {
            std::thread::yield_now();
        }
    }
    let committed = syncs.committed();
    syncs.synced(committed, WAIT);
    assert_eq!(
        (hears.recv_timeout(WAIT), hears.try_recv().ok()),
        (Ok(Awaits::Begins { unbounded: false }), None),
        "the writer waits still, and what it answered is synced"
    );
    start.set(true);
    let store = running.stop().expect("the writer thread stops");
    store.close().expect("the store closes");
}

/// A writer whose checkpointer ended, here by a panic inside its pass, waits for no pass and copies
/// the journal itself from `most` frames on.
#[test]
fn a_writer_whose_checkpointer_ended_copies_the_journal_itself() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-no-checkpointer").expect("a home of the kit");
    let mut store = opened(&home);
    let most = 32;
    store.checkpoints.bound(Bounds {
        after: u32::MAX,
        most,
    });
    store.checkpoints.holds(WAIT);
    store
        .checkpoints
        .hold(|| panic!("the test panics in a pass of the checkpointer"));
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    for n in 1..=100 {
        hooked(&log, &home, n);
    }
    let store = running.stop().expect("the writer thread stops");
    let afters = store.checkpoints.afters();
    assert!(
        starts(afters) >= 2 && (afters.iter()).all(|after| after.copied == (after.frames >= most)),
        "the writer copied the journal itself each time that it passed {most} frames: {afters:?}"
    );
    store.close().expect("the store closes");
}

/// A writer whose pass ran no checkpoint copies the journal itself, since nothing else would bound
/// its length: here the connection of the checkpointer opens at no pass, as it asks for a layer of
/// files that nobody made. Each group past `most` waits for its pass, which ends all the same.
#[test]
fn a_writer_whose_pass_ran_no_checkpoint_copies_the_journal_itself() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-no-checkpoint").expect("a home of the kit");
    let mut store = opened(&home);
    let most = 32;
    store.checkpoints.through(c"hive-a-layer-that-nobody-made");
    store.checkpoints.bound(Bounds {
        after: u32::MAX,
        most,
    });
    store.checkpoints.holds(WAIT);
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    for n in 1..=100 {
        hooked(&log, &home, n);
    }
    let store = running.stop().expect("the writer thread stops");
    let afters = store.checkpoints.afters();
    assert!(
        starts(afters) >= 2
            && (afters.iter()).all(|after| {
                let past = after.frames >= most;
                after.copied == past && after.waited == past.then_some(true)
            }),
        "the writer waited for a pass and copied the journal itself each time that it passed {most} frames: {afters:?}"
    );
    store.close().expect("the store closes");
}

/// While the syncer's sync of the journal takes long, a pass of the checkpointer waits for it before
/// its sync of the file, and the hooks are answered all the same: the writer waits for that pass no
/// longer than the bound of a wait, which is no time here. The syncer is held inside its first sync,
/// with the lock of the syncs taken, and a commit overtakes the pass ([`Holder`]), so that it comes
/// to that lock.
#[test]
fn a_hook_is_answered_while_the_checkpointer_waits_for_a_sync_of_the_syncer() {
    let _one = one_at_a_time();
    let home = Home::new("unsynced-syncer-held").expect("a home of the kit");
    let mut store = opened(&home);
    let bounds = Bounds { after: 4, most: 32 };
    store.checkpoints.through(layer::NAME);
    store.checkpoints.bound(bounds);
    store.checkpoints.cap(64, u32::MAX);
    store.checkpoints.holds(Duration::ZERO);
    let syncing = Arc::new(Gate::default());
    let held = Arc::clone(&syncing);
    store.syncer.in_lock(move || held.pass());
    let (holder, in_a_pass) = Holder::set(&store, layer::Held::Database);
    let (log, running) =
        Log::start(store, NonZeroUsize::new(8).expect("8 is not 0")).expect("the writer starts");
    // The writer wakes the syncer once its queue is empty after the hook.
    let mut n = 1;
    hooked(&log, &home, n);
    syncing.holding();
    n += holder.begin(&log, &home, n);
    for _ in 0..80 {
        n += 1;
        hooked(&log, &home, n);
    }
    let last = afters_so_far(&log).last().copied();
    assert!(
        syncing.held() == 1
            && last.is_some_and(|after| after.frames > 64 && after.waited == Some(false)),
        "the syncer is held inside its sync while the hooks are answered past the cap: {last:?}"
    );
    drop(in_a_pass);
    holder.holding.set(true);
    syncing.set(true);
    let store = running.stop().expect("the writer thread stops");
    store.close().expect("the store closes");
}
