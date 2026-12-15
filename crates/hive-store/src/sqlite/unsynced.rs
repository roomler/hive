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
//! The layer fails the sync of a folder of the bodies as well (D22.6), which a put on Linux and
//! macOS runs after the move of its file onto its name. The blob store asks the layer before it
//! syncs a folder, in a test build alone ([`folder_synced`]), and the layer fails the sync where
//! a test on the same thread asks it to ([`with_a_failing_sync_of_a_folder`]), so that no other
//! test that runs beside it meets the failure.

use core::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::body::BodyRef;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use rusqlite::{Connection, ErrorCode, OpenFlags};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::local::Roots;
use super::{FILE, Opened, SqliteStore, moving, set_up};
use crate::blobs::{FOLDER, clean};
use crate::contract::{BlobError, Blobs, Reader as _, Store as _, Writer as _};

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
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
    use std::sync::{Once, OnceLock};

    use rusqlite::ffi;

    /// The name under which the layer is registered.
    pub(super) const NAME: &CStr = c"hive-unsynced";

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
    pub(super) fn register() {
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
                copy.xShmLock = locks.map(|_| -> Locks { lock });
                copy.xShmBarrier = barrier.map(|_| -> Barrier { pass });
                Database {
                    system: methods.addr(),
                    methods: copy,
                    locks,
                    barrier,
                }
            });
            if database.system == methods.addr() {
                // SAFETY: the methods are those of the layer of the system but for the lock and the
                // barrier of the index, and live as long as the process.
                unsafe { (*file).pMethods = &raw const database.methods };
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
        opened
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

    /// Fails the sync where a test asked for it, and gives it to the layer of the system
    /// otherwise.
    unsafe extern "C" fn sync(file: *mut ffi::sqlite3_file, flags: c_int) -> c_int {
        if FAIL_NEXT.swap(false, Ordering::SeqCst) {
            FAILED.fetch_add(1, Ordering::SeqCst);
            return ffi::SQLITE_IOERR_FSYNC;
        }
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
fn one_at_a_time() -> MutexGuard<'static, ()> {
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
fn open(home: &Home) -> Opened {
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
fn opened(home: &Home) -> SqliteStore {
    layer::register();
    let mut store = open(home).store;
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut through = Connection::open_with_flags_and_vfs(&store.file, flags, layer::NAME)
        .expect("the file opens through the layer");
    super::checkpoint::tries_again(&mut through).expect("the writer takes a lock again");
    set_up(&through, &store.file, true)
        .unwrap_or_else(|error| panic!("the connection is set up: {error}"));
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
fn reference_of(body: &[u8]) -> BodyRef {
    let digest: String = Sha256::digest(body)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    BodyRef::try_from(format!("sha256:{digest}")).expect("a reference of the scheme sha256")
}

/// The file of a reference in the blob store of a home.
fn file_of(home: &Home, body: &BodyRef) -> PathBuf {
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
fn stopped(from: &Home, to: &Home) {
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
    store.begin_group().expect("a group begins");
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
    store.begin_group().expect("a group begins");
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
    store.begin_group().expect("a group begins");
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
    store.begin_group().expect("a group begins");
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
    store.begin_group().expect("a group begins");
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

    store.begin_group().expect("a group begins");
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

    store.begin_group().expect("a group begins");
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
