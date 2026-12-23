//! A probe of the threads of the store and of the lock of the hub: never merged.
#![allow(missing_docs, clippy::all, clippy::pedantic, clippy::disallowed_methods, clippy::disallowed_types)]
use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
struct Stat {
    n: u64,
    sum: u64,
    max: u64,
}
static STATS: Mutex<BTreeMap<String, Stat>> = Mutex::new(BTreeMap::new());
static DOING: Mutex<BTreeMap<u64, (String, String, Instant)>> = Mutex::new(BTreeMap::new());
static NEXT: AtomicU64 = AtomicU64::new(0);
pub static QUEUED: AtomicI64 = AtomicI64::new(0);
static BEGAN: OnceLock<Option<Instant>> = OnceLock::new();

fn on() -> bool {
    BEGAN
        .get_or_init(|| {
            let path = std::env::var_os("HIVE_PROBE_LOG")?;
            let file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok()?;
            let began = Instant::now();
            std::thread::spawn(move || report(file, began));
            Some(began)
        })
        .is_some()
}

fn report(mut file: std::fs::File, began: Instant) {
    let mut turn = 0u64;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        turn += 1;
        let at = began.elapsed().as_secs();
        let queued = QUEUED.load(Ordering::Relaxed);
        let held: Vec<String> = DOING
            .lock()
            .unwrap()
            .values()
            .filter(|(kind, _, since)| kind != "w.idle" && since.elapsed() > Duration::from_secs(2))
            .map(|(kind, what, since)| format!("{kind} {what} {:.1}s", since.elapsed().as_secs_f64()))
            .collect();
        if !held.is_empty() {
            let _ = writeln!(file, "HELD {at} queued={queued} | {}", held.join(" | "));
        }
        for said in std::mem::take(&mut *LINES.lock().unwrap()) {
            let _ = writeln!(file, "{said}");
        }
        if turn % 10 == 0 {
            let mut stats = std::mem::take(&mut *STATS.lock().unwrap());
            layer::taken(&mut stats);
            let (heap, sqlite) = bytes();
            stats.insert("m.heap".to_owned(), Stat { n: 1, sum: heap as u64, max: heap as u64 });
            stats.insert("m.sqlite".to_owned(), Stat { n: 1, sum: sqlite as u64, max: sqlite as u64 });
            let said: Vec<String> = stats
                .iter()
                .map(|(k, s)| format!("\"{k}\":[{},{},{}]", s.n, s.sum, s.max))
                .collect();
            let _ = writeln!(file, "STAT {{\"at\":{at},\"queued\":{queued},{}}}", said.join(","));
        }
    }
}

/// Adds a value: a time in microseconds, or a count.
pub fn value(kind: &str, value: u64) {
    if !on() {
        return;
    }
    let mut stats = STATS.lock().unwrap();
    if !stats.contains_key(kind) {
        stats.insert(kind.to_owned(), Stat::default());
    }
    let stat = stats.get_mut(kind).unwrap();
    stat.n += 1;
    stat.sum += value;
    stat.max = stat.max.max(value);
}

pub struct Doing(Option<(u64, String, Instant)>);

/// Whether a thing is a pass or a sync beside the writer.
fn beside(kind: &str) -> bool {
    kind.starts_with("c.") || kind.starts_with("s.")
}

/// Does a thing until the guard is dropped.
pub fn doing(kind: &str, what: &str) -> Doing {
    if !on() {
        return Doing(None);
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    if beside(kind) {
        layer::SLOWS.fetch_add(1, Ordering::Relaxed);
        layer::role(if kind.starts_with("c.") { 1 } else { 3 });
    }
    let now = Instant::now();
    DOING.lock().unwrap().insert(id, (kind.to_owned(), what.to_owned(), now));
    let name = if what.is_empty() { kind.to_owned() } else { format!("{kind}:{what}") };
    Doing(Some((id, name, now)))
}

impl Drop for Doing {
    fn drop(&mut self) {
        if let Some((id, name, since)) = self.0.take() {
            let took = since.elapsed();
            if beside(&name) {
                layer::SLOWS.fetch_sub(1, Ordering::Relaxed);
            }
            DOING.lock().unwrap().remove(&id);
            value(&name, took.as_micros() as u64);
            if took > Duration::from_secs(2) && name != "w.idle" {
                value(&format!("long {name}"), took.as_micros() as u64);
            }
        }
    }
}

/// The last parts of a path of a source or a type.
pub fn short(of: &str) -> String {
    let of = of.split('<').next().unwrap_or("").replace('\\', "/").replace("::{{closure}}", "");
    let of = of.rsplit('/').next().unwrap_or("").to_owned();
    let parts: Vec<&str> = of.rsplit("::").take(2).collect();
    parts.into_iter().rev().collect::<Vec<_>>().join("::")
}

/// Pages that the connection read from the file, wrote and spilled since the last call, and its hits.
#[allow(unsafe_code)]
pub fn pages(kind: &str, connection: &rusqlite::Connection) {
    if !on() {
        return;
    }
    for (name, op) in [("hit", 7), ("miss", 8), ("write", 9), ("spill", 12)] {
        let (mut now, mut high) = (0, 0);
        // SAFETY: a probe; the handle is that of an open connection.
        let said = unsafe {
            rusqlite::ffi::sqlite3_db_status(connection.handle(), op, &mut now, &mut high, 1)
        };
        if said == 0 {
            value(&format!("{kind}.{name}"), now.max(0) as u64);
        }
    }
}

/// Whether a switch of the probe is set, and to what.
pub fn switch(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.trim().parse().ok()
}

/// A layer of files of SQLite that times each call of each file, by the thread that makes it.
#[allow(unsafe_code)]
pub mod layer {
    use super::*;
    use core::ffi::{c_int, c_void};
    use rusqlite::ffi;
    use std::cell::{Cell, RefCell};
    use std::sync::{Once, PoisonError, RwLock};

    /// The files: 0 the database, 1 its journal of write-ahead, 2 every other one.
    const FILES: [&str; 3] = ["db", "wal", "other"];
    const OPS: [&str; 12] = [
        "read", "write", "sync", "trunc", "size", "lock", "hint", "shm", "shmmap", "body", "fetch",
        "unfetch",
    ];
    /// The threads: 0 a reader or any other, 1 the checkpointer, 2 the writer, 3 the syncer.
    const WHO: [&str; 4] = ["r", "c", "w", "s"];
    thread_local! {
        static ROLE: Cell<usize> = const { Cell::new(0) };
        static HERE: RefCell<Here> = RefCell::new(Here::default());
    }
    #[derive(Default)]
    struct Here {
        /// Calls, their sum and their longest, in microseconds, since the group began.
        calls: [[(u64, u64, u64); 12]; 3],
        slow: Vec<String>,
        db: usize,
    }
    static ALL: [[[[AtomicU64; 3]; 4]; 12]; 3] =
        [const { [const { [const { [const { AtomicU64::new(0) }; 3] }; 4] }; 12] }; 3];
    static METHODS: [OnceLock<(usize, ffi::sqlite3_io_methods, ffi::sqlite3_io_methods)>; 3] =
        [const { OnceLock::new() }; 3];
    static SYSTEM: AtomicU64 = AtomicU64::new(0);
    /// The model of a slow disk: the pages of 4 KiB that no sync wrote yet, by file.
    static DIRTY: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
    static HELD: [RwLock<()>; 3] = [const { RwLock::new(()) }; 3];
    static RATE: OnceLock<(u64, bool)> = OnceLock::new();

    /// The writes a second of the disk of the model, 0 with no model, and whether a sync of a file
    /// holds the reads and the writes of that file, as NTFS does.
    fn rate() -> (u64, bool) {
        *RATE.get_or_init(|| {
            (
                switch("HIVE_PROBE_DISK").unwrap_or(0),
                switch("HIVE_PROBE_DISK_HOLDS") == Some(1),
            )
        })
    }

    /// The pages that the checkpointer wrote to the database file since its last sync began.
    static COPIED: AtomicU64 = AtomicU64::new(0);
    static EVERY: OnceLock<u64> = OnceLock::new();
    /// After how many copied pages a pass syncs the file, 0 for only at its end.
    fn every() -> u64 {
        let every = *EVERY.get_or_init(|| switch("HIVE_PROBE_SYNC_EVERY").unwrap_or(0));
        if super::as_it_is() { 0 } else { every }
    }

    pub fn role(of: usize) {
        ROLE.with(|role| role.set(of));
    }

    /// The statements that run on the connection of the writer.
    fn statements(db: usize) -> String {
        let db = db as *mut ffi::sqlite3;
        if db.is_null() {
            return String::new();
        }
        let mut said = String::new();
        // SAFETY: a probe; the connection is that of the thread that asks.
        unsafe {
            let mut at = ffi::sqlite3_next_stmt(db, core::ptr::null_mut());
            while !at.is_null() {
                if ffi::sqlite3_stmt_busy(at) != 0 {
                    let sql = ffi::sqlite3_sql(at);
                    if !sql.is_null() {
                        let sql = core::ffi::CStr::from_ptr(sql).to_string_lossy();
                        let sql: Vec<&str> = sql.split_whitespace().collect();
                        said.push_str(&sql.join(" ").chars().take(150).collect::<String>());
                        said.push_str(" ;; ");
                    }
                }
                at = ffi::sqlite3_next_stmt(db, at);
            }
        }
        said
    }

    /// What the threads of the store do now, but for the writer.
    fn beside() -> String {
        let doing = DOING.lock().unwrap();
        let said: Vec<String> = (doing.values())
            .filter(|(kind, ..)| kind.starts_with("c.") || kind.starts_with("s."))
            .map(|(kind, _, since)| format!("{kind}@{}", since.elapsed().as_millis()))
            .collect();
        said.join("+")
    }

    fn noted(file: usize, op: usize, off: i64, since: Instant, before: &str) {
        let took = since.elapsed();
        let us = took.as_micros() as u64;
        let who = ROLE.with(Cell::get);
        let all = &ALL[file][op][who];
        all[0].fetch_add(1, Ordering::Relaxed);
        all[1].fetch_add(us, Ordering::Relaxed);
        all[2].fetch_max(us, Ordering::Relaxed);
        if who != 2 {
            return;
        }
        HERE.with(|here| {
            let mut here = here.borrow_mut();
            let calls = &mut here.calls[file][op];
            *calls = (calls.0 + 1, calls.1 + us, calls.2.max(us));
            if us > 300_000 && here.slow.len() < 12 {
                let said = format!(
                    "{}.{} {}ms at {off} beside [{before}]..[{}] in {}",
                    FILES[file],
                    OPS[op],
                    us / 1000,
                    beside(),
                    statements(here.db)
                );
                here.slow.push(said);
            }
        });
    }

    /// Times a call on a file that is none of SQLite's: the sync of the file of a body.
    pub fn body<T>(call: impl FnOnce() -> T) -> T {
        if !on() {
            return call();
        }
        let before = if ROLE.with(Cell::get) == 2 { beside() } else { String::new() };
        let since = Instant::now();
        let gave = call();
        noted(2, 9, 0, since, &before);
        gave
    }

    /// The journal of the syncer's own handle goes to the disk of the model.
    pub fn journal_synced<T>(call: impl FnOnce() -> T) -> T {
        role(3);
        disk(1, call)
    }

    fn disk<T>(file: usize, call: impl FnOnce() -> T) -> T {
        let (rate, holds) = rate();
        if rate == 0 {
            return call();
        }
        let _held = holds.then(|| HELD[file].write().unwrap_or_else(PoisonError::into_inner));
        let dirty = DIRTY[file].swap(0, Ordering::Relaxed);
        let gave = call();
        std::thread::sleep(Duration::from_micros(dirty * 1_000_000 / rate));
        gave
    }

    fn waits(file: usize) {
        if rate().1 {
            drop(HELD[file].read().unwrap_or_else(PoisonError::into_inner));
        }
    }

    /// A group of the writer begins on the connection.
    pub fn group_begins(connection: &rusqlite::Connection) {
        if !on() {
            return;
        }
        role(2);
        // SAFETY: a probe; the handle is only kept for `statements` on this thread.
        let db = unsafe { connection.handle() } as usize;
        HERE.with(|here| *here.borrow_mut() = Here { db, ..Here::default() });
        remapped(connection);
    }

    /// Maps the file again at its present size, every 500 groups: SQLite maps it at the size that it
    /// had, and again only where another connection committed, which none does beside the writer. A
    /// limit that differs from the last makes it do so.
    fn remapped(connection: &rusqlite::Connection) {
        thread_local! { static TURN: Cell<u64> = const { Cell::new(0) }; }
        let Some(mib) = switch("HIVE_PROBE_MMAP_MIB") else { return };
        let turn = TURN.with(|turn| { turn.set(turn.get() + 1); turn.get() });
        if turn % 500 == 0 {
            let limit = (mib << 20) - (turn / 500 % 2) * 65_536;
            let since = Instant::now();
            let kept = connection
                .query_row(&format!("PRAGMA mmap_size = {limit}"), [], |row| row.get::<_, i64>(0));
            value("w.remap", since.elapsed().as_micros() as u64);
            if turn == 500 {
                line(&format!("MMAP again {kept:?}"));
            }
        }
    }

    /// A group of the writer ended: a line where it was long.
    pub fn group_ended(since: Instant) {
        if !on() || since.elapsed() < Duration::from_millis(1000) {
            return;
        }
        HERE.with(|here| {
            let here = here.borrow();
            let mut said = Vec::new();
            let mut sum = 0;
            for (file, ops) in here.calls.iter().enumerate() {
                for (op, (n, us, max)) in ops.iter().enumerate() {
                    if *n > 0 {
                        sum += us;
                        said.push(format!(
                            "{}.{} n{n} {}ms max {}ms",
                            FILES[file],
                            OPS[op],
                            us / 1000,
                            max / 1000
                        ));
                    }
                }
            }
            line(&format!(
                "LONG group {}ms files {}ms | {} | {}",
                since.elapsed().as_millis(),
                sum / 1000,
                said.join(", "),
                here.slow.join(" | ")
            ));
        });
    }

    /// The calls since the last report, as entries of a line of the numbers.
    pub(super) fn taken(into: &mut BTreeMap<String, Stat>) {
        for (file, ops) in ALL.iter().enumerate() {
            for (op, whos) in ops.iter().enumerate() {
                for (who, all) in whos.iter().enumerate() {
                    let n = all[0].swap(0, Ordering::Relaxed);
                    if n > 0 {
                        let stat = Stat {
                            n,
                            sum: all[1].swap(0, Ordering::Relaxed),
                            max: all[2].swap(0, Ordering::Relaxed),
                        };
                        into.insert(format!("v.{}.{}.{}", WHO[who], FILES[file], OPS[op]), stat);
                    }
                }
            }
        }
    }

    macro_rules! timed {
        ($file:expr, $op:expr, $off:expr, $call:expr) => {{
            let before = if ROLE.with(Cell::get) == 2 && ($op < 3 || $op > 9) && SLOWS.load(Ordering::Relaxed) > 0 {
                beside()
            } else {
                String::new()
            };
            let since = Instant::now();
            let gave = $call;
            noted($file, $op, $off, since, &before);
            gave
        }};
    }
    /// Set while a sync or a pass runs, so that a call of the writer reads what stands before it.
    pub(super) static SLOWS: AtomicI64 = AtomicI64::new(0);

    fn system<const F: usize>() -> &'static ffi::sqlite3_io_methods {
        &METHODS[F].get().expect("the methods of the system").1
    }
    type File = *mut ffi::sqlite3_file;
    unsafe extern "C" fn read<const F: usize>(f: File, b: *mut c_void, n: c_int, at: i64) -> c_int {
        timed!(F, 0, at, {
            waits(F);
            unsafe { system::<F>().xRead.unwrap()(f, b, n, at) }
        })
    }
    unsafe extern "C" fn write<const F: usize>(
        f: File,
        b: *const c_void,
        n: c_int,
        at: i64,
    ) -> c_int {
        let gave = timed!(F, 1, at, {
            waits(F);
            if n >= 4096 {
                DIRTY[F].fetch_add(1, Ordering::Relaxed);
            }
            unsafe { system::<F>().xWrite.unwrap()(f, b, n, at) }
        });
        // A pass syncs the file after every so many pages that it copied, so that no sync is long.
        // It only adds syncs: SQLite still syncs the file before the journal starts again.
        if F == 0 && gave == ffi::SQLITE_OK && ROLE.with(Cell::get) == 1 {
            let copied = COPIED.fetch_add(1, Ordering::Relaxed) + 1;
            if every() > 0 && copied >= every() {
                return carried(|| {
                    timed!(F, 2, 0, unsafe {
                        system::<F>().xSync.unwrap()(f, ffi::SQLITE_SYNC_NORMAL)
                    })
                });
            }
        }
        gave
    }
    unsafe extern "C" fn sync<const F: usize>(f: File, flags: c_int) -> c_int {
        let run = || {
            timed!(F, 2, 0, {
                disk(F, || match switch("HIVE_PROBE_FLUSH") {
                    #[cfg(windows)]
                    Some(how) if F == 0 => flushed(f, how as u32),
                    _ => unsafe { system::<F>().xSync.unwrap()(f, flags) },
                })
            })
        };
        if F == 0 && ROLE.with(Cell::get) == 1 {
            carried(run)
        } else {
            run()
        }
    }
    /// Runs a sync of the database file on the checkpointer, and says how many pages it carried:
    /// those written since the last one began.
    fn carried(run: impl FnOnce() -> c_int) -> c_int {
        let pages = COPIED.swap(0, Ordering::Relaxed);
        let since = Instant::now();
        let gave = run();
        line(&format!("SYNC {pages} pages {} ms", since.elapsed().as_millis()));
        gave
    }
    unsafe extern "C" fn trunc<const F: usize>(f: File, to: i64) -> c_int {
        timed!(F, 3, to, unsafe { system::<F>().xTruncate.unwrap()(f, to) })
    }
    unsafe extern "C" fn size<const F: usize>(f: File, to: *mut i64) -> c_int {
        timed!(F, 4, 0, unsafe { system::<F>().xFileSize.unwrap()(f, to) })
    }
    unsafe extern "C" fn lock<const F: usize>(f: File, to: c_int) -> c_int {
        timed!(F, 5, i64::from(to), unsafe { system::<F>().xLock.unwrap()(f, to) })
    }
    unsafe extern "C" fn hint<const F: usize>(f: File, op: c_int, with: *mut c_void) -> c_int {
        timed!(F, 6, i64::from(op), unsafe {
            system::<F>().xFileControl.unwrap()(f, op, with)
        })
    }
    unsafe extern "C" fn shm<const F: usize>(f: File, at: c_int, n: c_int, how: c_int) -> c_int {
        timed!(F, 7, i64::from(at), unsafe {
            system::<F>().xShmLock.unwrap()(f, at, n, how)
        })
    }
    unsafe extern "C" fn shmmap<const F: usize>(
        f: File,
        at: c_int,
        n: c_int,
        grow: c_int,
        to: *mut *mut c_void,
    ) -> c_int {
        timed!(F, 8, i64::from(at), unsafe {
            system::<F>().xShmMap.unwrap()(f, at, n, grow, to)
        })
    }

    unsafe extern "C" fn fetch<const F: usize>(
        f: File,
        at: i64,
        n: c_int,
        to: *mut *mut c_void,
    ) -> c_int {
        timed!(F, 10, at, unsafe { system::<F>().xFetch.unwrap()(f, at, n, to) })
    }
    unsafe extern "C" fn unfetch<const F: usize>(f: File, at: i64, of: *mut c_void) -> c_int {
        timed!(F, 11, at, unsafe { system::<F>().xUnfetch.unwrap()(f, at, of) })
    }

    /// A flush of the database file by its flags: 4 syncs the data alone and the drive.
    #[cfg(windows)]
    fn flushed(f: File, how: u32) -> c_int {
        #[link(name = "ntdll")]
        unsafe extern "system" {
            fn NtFlushBuffersFileEx(
                file: *mut c_void,
                flags: u32,
                with: *mut c_void,
                bytes: u32,
                said: *mut [usize; 2],
            ) -> i32;
        }
        let mut handle: *mut c_void = core::ptr::null_mut();
        let mut said = [0usize; 2];
        // SAFETY: a probe; SQLITE_FCNTL_WIN32_GET_HANDLE gives the handle of the open file.
        let gave = unsafe {
            system::<0>().xFileControl.unwrap()(
                f,
                ffi::SQLITE_FCNTL_WIN32_GET_HANDLE,
                (&raw mut handle).cast(),
            );
            NtFlushBuffersFileEx(handle, how, core::ptr::null_mut(), 0, &mut said)
        };
        if gave == 0 { ffi::SQLITE_OK } else { ffi::SQLITE_IOERR_FSYNC }
    }

    fn methods<const F: usize>(system: &ffi::sqlite3_io_methods) -> ffi::sqlite3_io_methods {
        let mut own = *system;
        own.xRead = Some(read::<F>);
        own.xWrite = Some(write::<F>);
        own.xSync = Some(sync::<F>);
        own.xTruncate = Some(trunc::<F>);
        own.xFileSize = Some(size::<F>);
        own.xLock = Some(lock::<F>);
        own.xFileControl = Some(hint::<F>);
        own.xShmLock = own.xShmLock.map(|_| shm::<F> as _);
        own.xShmMap = own.xShmMap.map(|_| shmmap::<F> as _);
        // The pager asks these for each page once a file is mapped, and never where none is.
        own.xFetch = own.xFetch.map(|_| fetch::<F> as _);
        own.xUnfetch = own.xUnfetch.map(|_| unfetch::<F> as _);
        own
    }

    unsafe extern "C" fn open(
        _: *mut ffi::sqlite3_vfs,
        name: ffi::sqlite3_filename,
        file: File,
        flags: c_int,
        out: *mut c_int,
    ) -> c_int {
        let system = SYSTEM.load(Ordering::SeqCst) as usize as *mut ffi::sqlite3_vfs;
        // SAFETY: a probe; as the layer of the tests in `unsynced.rs` does it.
        unsafe {
            let gave = (*system).xOpen.unwrap()(system, name, file, flags, out);
            let methods_of = (*file).pMethods;
            if gave != ffi::SQLITE_OK || methods_of.is_null() {
                return gave;
            }
            let (at, make): (usize, fn(&ffi::sqlite3_io_methods) -> ffi::sqlite3_io_methods) =
                if flags & ffi::SQLITE_OPEN_MAIN_DB != 0 {
                    (0, methods::<0>)
                } else if flags & ffi::SQLITE_OPEN_WAL != 0 {
                    (1, methods::<1>)
                } else {
                    (2, methods::<2>)
                };
            let kept = METHODS[at]
                .get_or_init(|| (methods_of.addr(), *methods_of, make(&*methods_of)));
            if kept.0 == methods_of.addr() {
                (*file).pMethods = &raw const kept.2;
            }
            gave
        }
    }

    /// Makes the layer the default one of the process, once.
    pub fn install() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            if !on() {
                return;
            }
            // SAFETY: a probe; as the layer of the tests in `unsynced.rs` does it.
            unsafe {
                ffi::sqlite3_initialize();
                let system = ffi::sqlite3_vfs_find(core::ptr::null());
                SYSTEM.store(system as usize as u64, Ordering::SeqCst);
                let mut layer = *system;
                layer.zName = c"hive-timed".as_ptr();
                layer.pNext = core::ptr::null_mut();
                layer.xOpen = Some(open);
                let layer = Box::leak(Box::new(layer));
                let gave = ffi::sqlite3_vfs_register(layer, 1);
                line(&format!("LAYER {gave} rate {:?}", rate()));
                line(&format!("WALL {}", super::wall()));
            }
        });
    }
}

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Says a line of its own in the log of the probe, with the time.
/// Whether the store runs as it is in this turn. With `HIVE_PROBE_TURNS` it changes between that and
/// the way of the switches, on one machine, by the clock of the wall, which the test reads as well.
pub fn as_it_is() -> bool {
    // The way that the test wrote into a file of its own, read at most five times a second.
    static FILE: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    static SAID: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    if let Some(file) = FILE.get_or_init(|| std::env::var_os("HIVE_PROBE_WAY").map(Into::into)) {
        let mut said = SAID.lock().unwrap();
        if let Some((_, way)) = said.filter(|(at, _)| at.elapsed() < Duration::from_millis(200)) {
            return way;
        }
        let way = std::fs::read_to_string(file).map_or(true, |text| text.trim() != "parts");
        *said = Some((Instant::now(), way));
        return way;
    }
    static TURNS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let turns = *TURNS.get_or_init(|| switch("HIVE_PROBE_TURNS").unwrap_or(0));
    turns > 0 && (wall() / 60 / turns) % 2 == 0
}

/// Says a read of the whole log for a projection, once it ends: whose, which, and how long.
pub struct Rebuilding(&'static str, String, Instant);
pub fn rebuilding(whose: &'static str, name: &str) -> Rebuilding {
    Rebuilding(whose, name.to_owned(), Instant::now())
}
impl Drop for Rebuilding {
    fn drop(&mut self) {
        line(&format!("REBUILD {} {} {} ms", self.0, self.1, self.2.elapsed().as_millis()));
    }
}
/// Says the kind of an event that came again and that a projection does not take in place.
pub fn again(name: &str, text: &str) {
    let kind = text.split("\"kind\":\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or("?");
    let part = |name: &str| text.split(&format!("\"{name}\":\"")).nth(1).and_then(|rest| rest.split('"').next()).unwrap_or("?").to_owned();
    line(&format!("AGAIN {name} takes no {kind} from {} id {}", part("source"), part("id")));
}

/// The seconds of the clock of the wall.
pub fn wall() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

pub fn line(said: &str) {
    if on() {
        let at = BEGAN.get().and_then(|began| *began).map_or(0.0, |began| began.elapsed().as_secs_f64());
        LINES.lock().unwrap().push(format!("AT {at:.1} {said}"));
    }
}

/// Counts the bytes that the process holds of its heap.
struct Counting;
static LIVE: AtomicI64 = AtomicI64::new(0);
#[allow(unsafe_code)]
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, of: std::alloc::Layout) -> *mut u8 {
        LIVE.fetch_add(of.size() as i64, Ordering::Relaxed);
        unsafe { std::alloc::System.alloc(of) }
    }
    unsafe fn dealloc(&self, at: *mut u8, of: std::alloc::Layout) {
        LIVE.fetch_sub(of.size() as i64, Ordering::Relaxed);
        unsafe { std::alloc::System.dealloc(at, of) }
    }
    unsafe fn realloc(&self, at: *mut u8, of: std::alloc::Layout, to: usize) -> *mut u8 {
        LIVE.fetch_add(to as i64 - of.size() as i64, Ordering::Relaxed);
        unsafe { std::alloc::System.realloc(at, of, to) }
    }
}
#[global_allocator]
static COUNTING: Counting = Counting;

/// The bytes of the heap of Rust, and those of SQLite.
#[allow(unsafe_code)]
fn bytes() -> (i64, i64) {
    (LIVE.load(Ordering::Relaxed), unsafe { rusqlite::ffi::sqlite3_memory_used() })
}
