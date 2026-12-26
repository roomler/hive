//! The values of the environment of a launched session, and the key under which the fingerprints of the
//! vault are made, on their way through the daemon and its keeper: no block of memory that either gives
//! back to the allocator still holds one, as itself or as the digits in which it travels.
//!
//! The binary of this test runs under an allocator that, while it watches, searches every block
//! given back for the bytes of one text. The value holds a quote, a backslash and a control
//! character around that text, since a text in JSON with one of these is read through memory of the
//! reader. What it does not see: a copy on the stack, one of the system, and one that is still held.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::launched::keeper::{self, Ask, KeepSpec, REACH, Reach, Tell, read_tell};
use hive::daemon::launched::spawn::KeeperSpawn;
use hive::daemon::launched::tree::Bounds;
use hive::daemon::sources::SystemClock;
use hive::sanitizer::allowed::AllowKey;
use hive::sanitizer::{Closed, Guarded, HomeSanitizer, Mark};
use hive_claude::launch::env::{KeyValue, Login, plan as env_plan};
use hive_claude::launch::spawn::{Lines, Plan, Spawn as _};
use hive_core::handle::Handle;
use hive_core::id::ExternalId;
use hive_core::time::Duration;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_vault::matcher::{Known, MatchKey, Matcher};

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

    /// The allocator of the system, which searches each block given back while it watches. It overwrites each
    /// one, also while it does not watch: a block that is given out again and not written to its end would
    /// hold what a test wrote before, and count as one that the watched code gave back.
    pub struct Watching;

    // SAFETY: each call is passed to the allocator of the system as it came. A block given back is
    // read and overwritten, as the bytes of its layout, before it is given to the system, while it is
    // still the caller's to give.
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
            // SAFETY: the block was allocated with this layout, and nobody reads it any more.
            unsafe { block.write_bytes(0, layout.size()) };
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

/// The variable by which [`the_harness`] knows that a test started it.
const HARNESS: &str = "HIVE_LAUNCHED_WIPE_HARNESS";

/// The bound of a wait for the keeper.
const WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The text of a value that is searched for, invented.
const PLAIN: &str = "orchard-0123456789-abcdefghijklmnopqrstuvwxyz-plum-quince-9876543210";

/// The value: what is searched for, between characters that a text in JSON writes in another way.
/// It stands behind more bytes than a path has: the reader takes the paths that follow the value,
/// which hold a backslash on Windows, through the same memory, and would write over its beginning.
fn value() -> String {
    let before = "p".repeat(4_000);
    format!("{{\"key\": \"{before}{PLAIN}\\\u{1}\"}}\n")
}

/// The key of the fingerprints of a vault, invented, and of letters, so that it is searched for as a text is.
const KEY: &str = "orchard-match-key-of-32-letters!";

/// The value and the key, and the digits in which each travels, each with its name.
fn ways() -> [(&'static str, String); 4] {
    let digits = |of: &str| of.bytes().map(|byte| format!("{byte:02x}")).collect();
    [
        ("the value", PLAIN.to_owned()),
        ("its digits", digits(PLAIN)),
        ("the key of the vault's fingerprints", KEY.to_owned()),
        ("the digits of that key", digits(KEY)),
    ]
}

/// A vault that guards one value under [`KEY`].
struct Vault;

impl Guarded for Vault {
    fn mark(&self) -> Mark {
        Mark::default()
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        let key = MatchKey::from_bytes(KEY.as_bytes().try_into().expect("32 letters"));
        let handle = Handle::try_from("vault:shop/planted".to_owned()).expect("a handle");
        let prints = Known::prints_of(&key, &handle, b"planted-value-of-the-vault");
        let mut known = Known::under(key.id());
        known.put(&handle, prints.expect("a long value"));
        Ok(Matcher::of(key, known))
    }

    fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        Ok(false)
    }

    fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
        Ok(None)
    }
}

/// The sanitizer over [`Vault`], which it read.
fn sanitizer() -> HomeSanitizer {
    let sanitizer = HomeSanitizer::over(Box::new(Vault), Arc::new(SystemClock));
    drop(sanitizer.sought().expect("the vault is read"));
    sanitizer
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
        sought: sanitizer().sought().expect("the vault is read"),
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
                "{case}: blocks were given back with {what}: look at Wiped and KeepSpec in crates/hive/src/daemon/launched/keeper.rs, and at Sought in crates/hive/src/sanitizer/keeping.rs"
            );
        }
    }
}

/// A harness that waits for the end of its input.
#[test]
#[ignore = "a helper program that a test of this file starts; it does nothing without its variable"]
fn the_harness() {
    if std::env::var_os(HARNESS).is_some() {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
    }
}

/// A keeper that runs is asked to search by what the vault holds now, and then to end. Neither the daemon's
/// side of that connection nor the keeper gives a block back that holds the key, to the end of the keeper.
#[test]
fn no_block_is_given_back_with_the_key_that_a_running_keeper_takes() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let home = Home::new("launched-wipe-seek").expect("a folder");
    let sanitizer = sanitizer();
    for (at, (what, text)) in ways().into_iter().enumerate() {
        let mut spec = spec(&home, &at.to_string());
        spec.args = ["the_harness", "--exact", "--ignored"]
            .map(str::to_owned)
            .to_vec();
        spec.set.push((HARNESS.into(), "1".into()));
        // Never given back: it is the test's own.
        let given: &'static [u8] = serde_json::to_vec(&spec).expect("the spec").leak();
        let reach = spec.folder.join(REACH);
        let sought = sanitizer.sought().expect("the vault is read");
        let (told, found) = watch::over(&text, || {
            let keeper = std::thread::spawn(move || {
                keeper::run(given, Arc::new(SystemClock), bounds(), keeper::HELLO_WAIT)
            });
            let deadline = Deadline::after(WAIT);
            let (_open, pause) = std::sync::mpsc::channel::<()>();
            let reach: Reach = loop {
                let read = std::fs::read(&reach).ok();
                if let Some(reach) = read.and_then(|read| serde_json::from_slice(&read).ok()) {
                    break reach;
                }
                assert!(!deadline.passed(), "the keeper tells no reach");
                let _ = pause.recv_timeout(std::time::Duration::from_millis(20));
            };
            let told = [Ask::Seek { sought }, Ask::End].map(|ask| {
                let mut connection = keeper::ask(&reach, &ask).expect("the keeper is asked");
                let (tell, _) = read_tell(&mut connection)
                    .expect("it reads")
                    .expect("the keeper tells what became of it");
                tell
            });
            let _ = keeper.join().expect("the keeper ends");
            told
        });
        assert!(
            matches!(told, [Tell::Seeks { .. }, Tell::Ended { .. }]),
            "{told:?}"
        );
        assert_eq!(
            found, 0,
            "blocks were given back with {what}: look at Through in crates/hive/src/daemon/launched/keeper.rs, and at Sought in crates/hive/src/sanitizer/keeping.rs"
        );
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
    // It waits for its end: the keeper of one that ends at once may be gone before the daemon follows it.
    let args = ["the_harness", "--exact", "--ignored"].map(str::to_owned);
    let program = std::env::current_exe().expect("the path of the test executable");
    let spawn = KeeperSpawn::new(
        program.clone(),
        helper.map(OsString::from).to_vec(),
        Arc::new(SystemClock),
        Diagnostics::new().0,
    )
    .with_sanitizer(sanitizer())
    .with_var(KEEPER, "1")
    .with_var(HARNESS, "1");
    for (at, (what, text)) in ways().into_iter().enumerate() {
        let folder = home.folder().join("sessions").join(at.to_string());
        // Made before the watch begins, since a text that is put together grows as it is.
        let key = KeyValue::new(value());
        let (started, found) = watch::over(&text, || {
            let login = Login::Key(key);
            let profile = home.folder().join("profile");
            let plan = Plan {
                program: program.clone(),
                args: args.to_vec(),
                env: env_plan(Some(&profile), &home.folder().join("anthropic"), &login),
                dir: home.folder().to_owned(),
                folder: folder.clone(),
                session: ExternalId::from_reported("orchard-1").expect("an id"),
            };
            drop(login);
            spawn.start(&plan, Arc::new(Unheard))
        });
        let process = started.unwrap_or_else(|error| panic!("no session started: {error}"));
        spawn.end(&process).expect("the session ends");
        assert_eq!(
            found, 0,
            "blocks were given back with {what}: look at start in crates/hive/src/daemon/launched/spawn.rs"
        );
    }
}
