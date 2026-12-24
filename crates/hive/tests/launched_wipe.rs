//! The values of the environment of a launched session on their way through the daemon and its
//! keeper: no block of memory that either gives back to the allocator still holds one, as itself or
//! as the digits in which it travels.
//!
//! The binary of this test runs under an allocator that, while it watches, searches every block
//! given back for the bytes of one text. The value holds a quote, a backslash and a control
//! character around that text, since a text in JSON with one of these is read through memory of the
//! reader. What it does not see: a copy on the stack, one of the system, and one that is still held.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::launched::keeper::{self, KeepSpec};
use hive::daemon::launched::spawn::KeeperSpawn;
use hive::daemon::launched::tree::Bounds;
use hive::daemon::sources::SystemClock;
use hive_claude::launch::env::{KeyValue, Login, plan as env_plan};
use hive_claude::launch::spawn::{Lines, Plan, Spawn as _};
use hive_core::id::ExternalId;
use hive_core::time::Duration;
use hive_testkit::runner::home::Home;

#[allow(
    unsafe_code,
    reason = "an allocator that reads each block given back, which only an unsafe trait can be"
)]
mod watch {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

    /// The most bytes of a text searched for.
    const MOST: usize = 256;
    static NEEDLE: [AtomicU8; MOST] = [const { AtomicU8::new(0) }; MOST];
    static LEN: AtomicUsize = AtomicUsize::new(0);
    static WATCHING: AtomicBool = AtomicBool::new(false);
    static FOUND: AtomicUsize = AtomicUsize::new(0);

    /// The allocator of the system, which searches each block given back while it watches.
    pub struct Watching;

    // SAFETY: each call is passed to the allocator of the system as it came. A block given back is
    // read, as the bytes of its layout, before it is given to the system, while it is still the
    // caller's to give.
    unsafe impl GlobalAlloc for Watching {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: the layout is the caller's, as `GlobalAlloc::alloc` asks.
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
            if WATCHING.load(Ordering::SeqCst) {
                // SAFETY: the block was allocated with this layout and is not yet given back, so
                // its bytes are readable.
                let bytes = unsafe { core::slice::from_raw_parts(block, layout.size()) };
                if holds(bytes) {
                    FOUND.fetch_add(1, Ordering::SeqCst);
                }
            }
            // SAFETY: the block and its layout are the caller's, as `GlobalAlloc::dealloc` asks.
            unsafe { System.dealloc(block, layout) }
        }
    }

    /// Whether `bytes` hold the text searched for, of which it makes no copy.
    fn holds(bytes: &[u8]) -> bool {
        let len = LEN.load(Ordering::SeqCst);
        len > 0
            && bytes.windows(len).any(|window| {
                window
                    .iter()
                    .zip(&NEEDLE)
                    .all(|(byte, needle)| *byte == needle.load(Ordering::Relaxed))
            })
    }

    /// Runs `what`, and gives what it gave and how many blocks given back meanwhile held `text`.
    pub fn over<T>(text: &str, what: impl FnOnce() -> T) -> (T, usize) {
        assert!(text.len() <= MOST);
        for (to, from) in NEEDLE.iter().zip(text.as_bytes()) {
            to.store(*from, Ordering::SeqCst);
        }
        LEN.store(text.len(), Ordering::SeqCst);
        FOUND.store(0, Ordering::SeqCst);
        WATCHING.store(true, Ordering::SeqCst);
        let gave = what();
        WATCHING.store(false, Ordering::SeqCst);
        (gave, FOUND.load(Ordering::SeqCst))
    }
}

#[global_allocator]
static ALLOCATOR: watch::Watching = watch::Watching;

/// One test at a time watches.
static ALONE: Mutex<()> = Mutex::new(());

/// The variable by which [`the_keeper`] knows that a test started it.
const KEEPER: &str = "HIVE_LAUNCHED_WIPE_KEEPER";

/// The text of a value that is searched for, invented.
const PLAIN: &str = "orchard-0123456789-abcdefghijklmnopqrstuvwxyz-plum-quince-9876543210";

/// The value: what is searched for, between characters that a text in JSON writes in another way.
/// It stands behind more bytes than a path has: the reader takes the paths that follow the value,
/// which hold a backslash on Windows, through the same memory, and would write over its beginning.
fn value() -> String {
    let before = "p".repeat(4_000);
    format!("{{\"key\": \"{before}{PLAIN}\\\u{1}\"}}\n")
}

/// The text and the digits in which it travels, each with its name.
fn ways() -> [(&'static str, String); 2] {
    let digits = PLAIN.bytes().map(|byte| format!("{byte:02x}")).collect();
    [("the value", PLAIN.to_owned()), ("its digits", digits)]
}

/// The bounds of the end of a tree, as the keeper of the daemon has them.
fn bounds() -> Bounds {
    let millis = |millis| Duration::from_millis(millis).expect("a duration");
    Bounds {
        grace: millis(2_000),
        hard: millis(20_000),
    }
}

/// A program that ends at once: this one, with no test to run.
fn quick() -> (PathBuf, Vec<String>) {
    let program = std::env::current_exe().expect("the path of the test executable");
    (
        program,
        vec!["no test has this name".into(), "--exact".into()],
    )
}

/// The spec of a session whose environment holds the value.
fn spec(home: &Home, folder: &str) -> KeepSpec {
    let (program, args) = quick();
    KeepSpec {
        program,
        args,
        remove: vec![KEEPER.into()],
        set: vec![("ORCHARD_KEY".into(), value())],
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join(folder),
    }
}

/// The keeper that the test of the daemon's side starts.
#[test]
#[ignore = "a helper program that a test of this file starts; it does nothing without its variable"]
fn the_keeper() {
    if std::env::var_os(KEEPER).is_none() {
        return;
    }
    // The line of the harness of the tests ends before the first line of the keeper.
    println!();
    let input = keeper::standard_input().expect("the spec comes on the standard input");
    let _ = keeper::run(input, Arc::new(SystemClock), bounds(), keeper::HELLO_WAIT);
    std::process::exit(0);
}

/// The watch finds a block that is given back with the value, so that what the other tests do not
/// find is not there.
#[test]
fn the_watch_finds_a_value_that_is_given_back() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let ((), found) = watch::over(PLAIN, || drop(value()));
    assert!(found > 0, "the watch finds nothing");
}

/// The keeper reads the spec, starts the harness and ends with it. Neither the reader of the spec
/// nor what the start made of it gives a block back that holds the value, also where the spec is
/// longer than the room in which it is read first, and where the harness does not start.
#[test]
fn no_block_of_the_keeper_is_given_back_with_a_value() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let home = Home::new("launched-wipe-keeper").expect("a folder");
    let mut long = spec(&home, "long");
    // One variable of Windows holds 32,767 characters at the most.
    long.set
        .extend((0..5).map(|at| (format!("ORCHARD_LONG_{at}"), "p\"".repeat(10_000))));
    let mut missing = spec(&home, "missing");
    missing.program = home.folder().join("no-such-program");
    for (case, spec) in [
        ("short", spec(&home, "short")),
        ("long", long),
        ("missing", missing),
    ] {
        for (what, text) in ways() {
            let given = serde_json::to_vec(&spec).expect("the spec");
            let (_, found) = watch::over(&text, || {
                keeper::run(
                    &given[..],
                    Arc::new(SystemClock),
                    bounds(),
                    keeper::HELLO_WAIT,
                )
            });
            assert_eq!(
                found, 0,
                "{case}: blocks were given back with {what}: look at Wiped and KeepSpec in crates/hive/src/daemon/launched/keeper.rs"
            );
        }
    }
}

/// The lines of a session that nobody hears.
struct Unheard;

impl Lines for Unheard {
    fn line(&self, _: u64, _: &[u8]) {}
}

/// The daemon makes the environment of a session with the key of its login and hands it to the
/// keeper, and gives no block back that holds the key.
#[test]
fn no_block_of_the_daemon_is_given_back_with_a_key() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let home = Home::new("launched-wipe-daemon").expect("a folder");
    let helper = [
        "the_keeper",
        "--exact",
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ];
    let (program, args) = quick();
    let spawn = KeeperSpawn::new(
        program.clone(),
        helper.map(OsString::from).to_vec(),
        Arc::new(SystemClock),
        Diagnostics::new().0,
    )
    .with_var(KEEPER, "1");
    for (at, (what, text)) in ways().into_iter().enumerate() {
        let folder = home.folder().join("sessions").join(at.to_string());
        // Made before the watch begins, since a text that is put together grows as it is.
        let key = KeyValue::new(value());
        let (started, found) = watch::over(&text, || {
            let login = Login::Key(key);
            let profile = home.folder().join("profile");
            let plan = Plan {
                program: program.clone(),
                args: args.clone(),
                env: env_plan(Some(&profile), &home.folder().join("anthropic"), &login),
                dir: home.folder().to_owned(),
                folder: folder.clone(),
                session: ExternalId::from_reported("orchard-1").expect("an id"),
            };
            drop(login);
            spawn.start(&plan, Arc::new(Unheard))
        });
        started.unwrap_or_else(|error| panic!("no session started: {error}"));
        assert_eq!(
            found, 0,
            "blocks were given back with {what}: look at start in crates/hive/src/daemon/launched/spawn.rs"
        );
    }
}
