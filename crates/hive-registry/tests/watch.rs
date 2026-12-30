//! Watching on disk (step 3, layer `integration`, on the three systems): a scan picks up a file
//! that an editor changed in place, and one that an editor saved by rename, and a file whose read
//! failed is read again at the next scan.
//!
//! The files are real, in a home of the test kit (`hive_testkit::runner::home::Home`), and the
//! time is the simulated clock's: the test writes, then calls `Registry::scan` with a later time,
//! and waits for nothing. A change that keeps the length and the time of a file is found by the
//! full reading of every `VERIFY_EVERY`th scan, which the test reaches by scanning that often.
//!
//! A scan of a registry behind a lock, as the daemon keeps it (`Registry::scan_shared`), whose
//! listing is held, as on a share that does not answer, holds no reader of the registry and no
//! checkout that a session adds, and two scans at once are counted once. A checkout that is added
//! to it (`Registry::add_repository_shared`) lists no folder of the home, and while its own
//! listing is held, it holds no reader and no scan, and a second add of it adds nothing. Those
//! files are in memory: their listing waits until the test lets it go, and the test waits for each
//! other thread within [`WAIT`], on a channel.
//!
//! A copy of a registry starts with what the first one holds, reads no file for it, and goes its own way.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};

use hive_core::clock::{Clock, SimulatedClock};
use hive_core::time::{Duration, Timestamp};
use hive_registry::file::{Disk, Files, Item, Memory, Scope, Stamp};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern};
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::{Changed, FileChange, Registry, Snapshot};
use hive_registry::version::{SCAN_EVERY_MS, VERIFY_EVERY, version_of};
use hive_testkit::runner::home::Home;
use schemars::JsonSchema;
use serde::Deserialize;

/// A stand-in kind: a note, `notes/*.toml` in the home and in the `.hive/` of a checkout, with a
/// title.
struct NoteKind;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoteFields {
    title: String,
}

const NOTE_PATTERNS: &[Pattern] = &[
    Pattern {
        scope: Scope::Installation,
        glob: "notes/*.toml",
    },
    Pattern {
        scope: Scope::Project,
        glob: "notes/*.toml",
    },
];

impl Kind for NoteKind {
    type Fields = NoteFields;
    type Definition = String;
    const NAME: &'static str = "note";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: NOTE_PATTERNS,
        }
    }

    fn make(&self, fields: NoteFields, _file: &FileOf<'_>) -> Result<String, Vec<Problem>> {
        Ok(fields.title)
    }
}

/// A home of the test kit with its folder of notes, a registry over it, and the clock.
struct Watched {
    home: Home,
    registry: Registry,
    clock: SimulatedClock,
}

impl Watched {
    /// A home that holds these notes, by name and text, loaded.
    fn new(word: &str, notes: &[(&str, &str)]) -> Self {
        let home = Home::new(word).unwrap_or_else(|error| panic!("a home of the test: {error}"));
        std::fs::create_dir_all(home.folder().join("notes"))
            .unwrap_or_else(|error| panic!("the folder of the notes: {error}"));
        for (name, text) in notes {
            write(&note(home.folder(), name), text);
        }
        let start = Timestamp::from_unix_millis(1_767_225_600_000)
            .unwrap_or_else(|error| panic!("a time of the tests: {error:?}"));
        let clock = SimulatedClock::new(start);
        let mut registry = Registry::new(Kinds::new().with(NoteKind), home.folder());
        let snapshot = registry.load(&Disk, clock.now());
        assert_eq!(snapshot.problems(), []);
        Self {
            home,
            registry,
            clock,
        }
    }

    /// The file of a note.
    fn note(&self, name: &str) -> PathBuf {
        note(self.home.folder(), name)
    }

    /// A scan at the time of the next scan.
    fn scan(&mut self) -> Option<Changed> {
        let every =
            Duration::from_millis(SCAN_EVERY_MS).unwrap_or_else(|error| panic!("{error:?}"));
        let at = self.clock.advance(every);
        assert_eq!(self.registry.next_scan(), at);
        self.registry.scan(&Disk, at)
    }

    /// The titles of the notes as the registry holds them.
    fn titles(&self) -> Vec<String> {
        self.registry
            .current()
            .all::<NoteKind>()
            .iter()
            .map(|loaded| loaded.definition.clone())
            .collect()
    }
}

/// The file of a note in a home.
fn note(home: &Path, name: &str) -> PathBuf {
    home.join("notes").join(format!("{name}.toml"))
}

/// Writes a file in place.
fn write(file: &Path, text: &str) {
    std::fs::write(file, text).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
}

/// The changes of a scan as the name of each file and its versions.
fn changes(changed: &Changed) -> Vec<(String, FileChange)> {
    changed
        .files
        .iter()
        .map(|change| {
            let file = change.file.replace('\\', "/");
            let name = file.rsplit('/').next().unwrap_or_default().to_owned();
            (name, change.clone())
        })
        .collect()
}

#[test]
fn a_change_in_place_is_picked_up() {
    let before = "title = \"plan\"\n";
    let mut watched = Watched::new("registry-in-place", &[("plan", before)]);
    assert!(watched.scan().is_none());

    let after = "title = \"the plan\"\n";
    write(&watched.note("plan"), after);
    let changed = watched
        .scan()
        .unwrap_or_else(|| panic!("a change in place is picked up at the next scan"));
    let file = watched.note("plan").display().to_string();
    assert_eq!(
        changed.files,
        [FileChange {
            file,
            before: Some(version_of(before)),
            after: Some(version_of(after)),
        }]
    );
    assert_eq!(watched.titles(), ["the plan"]);
    assert!(watched.scan().is_none());
}

#[test]
fn a_save_by_rename_is_picked_up() {
    let before = "title = \"plan\"\n";
    let mut watched = Watched::new("registry-rename", &[("plan", before)]);

    // The editor writes the new text beside, at the top of the home where no kind reads, and
    // renames it over the file. The registry holds no file open, so the rename is not refused.
    let after = "title = \"the plan\"\n";
    let beside = watched.home.folder().join("plan.toml.swap");
    write(&beside, after);
    std::fs::rename(&beside, watched.note("plan"))
        .unwrap_or_else(|error| panic!("a save by rename: {error}"));
    let changed = watched
        .scan()
        .unwrap_or_else(|| panic!("a save by rename is picked up at the next scan"));
    assert_eq!(
        changes(&changed)
            .into_iter()
            .map(|(name, change)| (name, change.before, change.after))
            .collect::<Vec<_>>(),
        [(
            "plan.toml".to_owned(),
            Some(version_of(before)),
            Some(version_of(after))
        )]
    );
    assert_eq!(watched.titles(), ["the plan"]);
    assert!(watched.scan().is_none());
}

#[test]
fn a_change_that_keeps_length_and_time_is_found_by_the_full_reading() {
    let before = "title = \"plan\"\n";
    let mut watched = Watched::new("registry-same-stamp", &[("plan", before)]);
    let file = watched.note("plan");
    let stamp = Disk
        .stamp(&file)
        .unwrap_or_else(|error| panic!("{error}"))
        .unwrap_or_else(|| panic!("the stamp of a file that is there"));
    let modified = stamp
        .modified
        .unwrap_or_else(|| panic!("each of the three systems keeps the time of a write"));
    // The scan after the load reads the file once more, and believes its stamp from then on.
    assert!(watched.scan().is_none());

    // A write in place of the same length, whose time is set back to the one the file had.
    let after = "title = \"PLAN\"\n";
    assert_eq!(before.len(), after.len());
    write(&file, after);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .and_then(|opened| opened.set_modified(modified))
        .unwrap_or_else(|error| panic!("the time of the file set back: {error}"));
    assert_eq!(
        Disk.stamp(&file).unwrap_or_else(|error| panic!("{error}")),
        Some(stamp),
        "the stamp is the one the file had"
    );

    // The scans before the full reading see no change; the full reading finds it.
    for scan in 2..VERIFY_EVERY {
        assert!(
            watched.scan().is_none(),
            "scan {scan} of {VERIFY_EVERY} read a file whose stamp did not move"
        );
    }
    assert_eq!(watched.titles(), ["plan"]);
    let changed = watched
        .scan()
        .unwrap_or_else(|| panic!("the full reading finds the change"));
    assert_eq!(changed.files.len(), 1);
    assert_eq!(changed.files[0].before, Some(version_of(before)));
    assert_eq!(changed.files[0].after, Some(version_of(after)));
    assert_eq!(watched.titles(), ["PLAN"]);
}

#[test]
fn a_file_removed_and_a_file_added_are_picked_up() {
    let plan = "title = \"plan\"\n";
    let mut watched = Watched::new(
        "registry-remove-add",
        &[("plan", plan), ("risks", "title = \"risks\"\n")],
    );
    assert_eq!(watched.titles(), ["plan", "risks"]);

    let notes = "title = \"notes\"\n";
    std::fs::remove_file(watched.note("plan"))
        .unwrap_or_else(|error| panic!("the file removed: {error}"));
    write(&watched.note("notes"), notes);
    let changed = watched
        .scan()
        .unwrap_or_else(|| panic!("a file removed and a file added are picked up"));
    // In the order of the snapshot, by path.
    assert_eq!(
        changes(&changed)
            .into_iter()
            .map(|(name, change)| (name, change.before, change.after))
            .collect::<Vec<_>>(),
        [
            ("notes.toml".to_owned(), None, Some(version_of(notes))),
            ("plan.toml".to_owned(), Some(version_of(plan)), None),
        ]
    );
    assert_eq!(watched.titles(), ["notes", "risks"]);
    assert!(watched.scan().is_none());
}

/// Files whose next read of one file fails once, as a sharing violation does on Windows while an
/// editor or a scanner holds the file.
struct FailOnce {
    memory: Memory,
    file: PathBuf,
    fail: Mutex<bool>,
}

impl FailOnce {
    /// Whether the next read of the file fails.
    fn fail(&self) -> std::sync::MutexGuard<'_, bool> {
        self.fail
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Files for FailOnce {
    fn items(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
        self.memory.items(folder)
    }

    fn stamp(&self, file: &Path) -> std::io::Result<Option<Stamp>> {
        self.memory.stamp(file)
    }

    fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        let mut fail = self.fail();
        if file == self.file && *fail {
            *fail = false;
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        }
        drop(fail);
        self.memory.read(file)
    }

    fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.memory.canonical(path)
    }
}

#[test]
fn a_read_that_failed_is_tried_again_at_the_next_scan() {
    let home = PathBuf::from("home");
    let files = FailOnce {
        memory: Memory::new(),
        file: note(&home, "a"),
        fail: Mutex::new(false),
    };
    files
        .memory
        .write(&note(&home, "a"), b"title = \"first\"\n");
    let clock = SimulatedClock::new(
        Timestamp::from_unix_millis(1_767_225_600_000).unwrap_or_else(|error| panic!("{error:?}")),
    );
    let every = Duration::from_millis(SCAN_EVERY_MS).unwrap_or_else(|error| panic!("{error:?}"));
    let mut registry = Registry::new(Kinds::new().with(NoteKind), &home);
    assert_eq!(registry.load(&files, clock.now()).problems(), []);
    let unread = |registry: &Registry| {
        registry
            .current()
            .problems()
            .iter()
            .any(|problem| problem.code == Code::Unreadable)
    };
    // The note is saved, and its first read fails: it keeps what it held, and says so.
    files
        .memory
        .write(&note(&home, "a"), b"title = \"second\"\n");
    // A new note whose first read fails is not there yet.
    files.memory.write(&note(&home, "b"), b"title = \"new\"\n");
    *files.fail() = true;
    registry.scan(&files, clock.advance(every));
    assert!(unread(&registry));
    let titles = |registry: &Registry| -> Vec<String> {
        registry
            .current()
            .all::<NoteKind>()
            .iter()
            .map(|loaded| loaded.definition.clone())
            .collect()
    };
    assert_eq!(titles(&registry), ["first", "new"]);
    // The next scan reads it again, though its stamp did not move.
    let changed = registry.scan(&files, clock.advance(every));
    assert!(!unread(&registry));
    assert_eq!(titles(&registry), ["second", "new"]);
    assert!(changed.is_some());

    // A new file whose first read fails is read at the next scan too.
    let files = FailOnce {
        memory: Memory::new(),
        file: note(&home, "c"),
        fail: Mutex::new(false),
    };
    let mut registry = Registry::new(Kinds::new().with(NoteKind), &home);
    registry.load(&files, clock.now());
    files.memory.write(&note(&home, "c"), b"title = \"late\"\n");
    *files.fail() = true;
    registry.scan(&files, clock.advance(every));
    assert_eq!(titles(&registry), Vec::<String>::new());
    registry.scan(&files, clock.advance(every));
    assert_eq!(titles(&registry), ["late"]);
}

/// The most that a test waits for another thread of its own: far past what a step takes, which
/// only a failure reaches.
const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Files in memory whose next listing, or the next listing of a folder at or below a folder, once
/// the test holds it, waits until the test lets it go, as a listing of a share that does not
/// answer: it says that it is held, and goes on once the test sends on its channel or drops it.
/// Every other listing goes on at once.
#[derive(Default)]
struct Slow {
    memory: Memory,
    hold: Mutex<Option<Hold>>,
}

/// A listing that is held: the folder at or below which it is, where it is not the next one, the
/// channel on which it says so, and the one that lets it go.
struct Hold {
    below: Option<PathBuf>,
    held: mpsc::Sender<()>,
    go: mpsc::Receiver<()>,
}

impl Slow {
    /// Holds the next listing, and gives the channel on which it says that it is held and the one
    /// that lets it go.
    fn hold_next(&self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        self.hold(None)
    }

    /// Holds the next listing of a folder at or below `folder`, as [`Slow::hold_next`] does.
    fn hold_below(&self, folder: &Path) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        self.hold(Some(folder.to_owned()))
    }

    fn hold(&self, below: Option<PathBuf>) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (held, is_held) = mpsc::channel();
        let (go, goes) = mpsc::channel();
        *locked(&self.hold) = Some(Hold {
            below,
            held,
            go: goes,
        });
        (is_held, go)
    }
}

impl Files for Slow {
    fn items(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
        let hold = {
            let mut hold = locked(&self.hold);
            let holds = hold.as_ref().is_some_and(|hold| {
                hold.below
                    .as_ref()
                    .is_none_or(|below| folder.starts_with(below))
            });
            if holds { hold.take() } else { None }
        };
        if let Some(hold) = hold {
            let _ = hold.held.send(());
            let _ = hold.go.recv();
        }
        self.memory.items(folder)
    }

    fn stamp(&self, file: &Path) -> std::io::Result<Option<Stamp>> {
        self.memory.stamp(file)
    }

    fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        self.memory.read(file)
    }

    fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.memory.canonical(path)
    }
}

/// What a lock holds. A thread of a test that panicked leaves nothing half done, so the lock is
/// taken whatever happened then.
fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The titles of the notes of a snapshot, in its order.
fn titles_of(snapshot: &hive_registry::registry::Snapshot) -> Vec<String> {
    snapshot
        .all::<NoteKind>()
        .iter()
        .map(|loaded| loaded.definition.clone())
        .collect()
}

/// A scan whose listing is held holds no reader of the registry behind its lock: while it waits, a
/// run takes the snapshot that stands, and the daemon asks when the next scan is due. Once the
/// listing goes on, the scan gives what changed, and the snapshot that a run took before it is the
/// one it was.
#[test]
fn a_scan_whose_listing_is_held_holds_no_reader_of_the_snapshot() {
    let home = PathBuf::from("home");
    let files = Slow::default();
    files
        .memory
        .write(&note(&home, "plan"), b"title = \"plan\"\n");
    let clock = SimulatedClock::new(
        Timestamp::from_unix_millis(1_767_225_600_000).unwrap_or_else(|error| panic!("{error:?}")),
    );
    let every = Duration::from_millis(SCAN_EVERY_MS).unwrap_or_else(|error| panic!("{error:?}"));
    let registry = Mutex::new(Registry::new(Kinds::new().with(NoteKind), &home));
    let run = locked(&registry).load(&files, clock.now());
    files
        .memory
        .write(&note(&home, "plan"), b"title = \"the plan\"\n");
    let at = clock.advance(every);
    let (held, go) = files.hold_next();
    let (registry, files) = (&registry, &files);
    let changed = std::thread::scope(|scope| {
        let scanning = scope.spawn(move || Registry::scan_shared(registry, files, at));
        let listed = held.recv_timeout(WAIT);
        let (said, read) = mpsc::channel();
        if listed.is_ok() {
            scope.spawn(move || {
                let current = locked(registry).current();
                let next = locked(registry).next_scan();
                let _ = said.send((current, next));
            });
        }
        let read = read.recv_timeout(WAIT);
        drop(go);
        listed.unwrap_or_else(|_| panic!("the scan lists the home within {WAIT:?}"));
        let (current, next) = read.unwrap_or_else(|_| {
            panic!("a reader of the registry waited for a scan whose listing was held")
        });
        assert!(
            Arc::ptr_eq(&current, &run),
            "a run that starts while the scan waits takes the snapshot that stands"
        );
        assert_eq!(
            Some(next),
            at.checked_add(every),
            "the next scan is due one interval after this one began"
        );
        scanning
            .join()
            .unwrap_or_else(|_| panic!("the scan ends once its listing goes on"))
    });
    let changed = changed.unwrap_or_else(|| panic!("the scan finds the note that changed"));
    assert_eq!(changed.files.len(), 1);
    assert_eq!(titles_of(&changed.snapshot), ["the plan"]);
    assert!(Arc::ptr_eq(&locked(registry).current(), &changed.snapshot));
    assert_eq!(
        titles_of(&run),
        ["plan"],
        "the snapshot that a run took never changes under it"
    );
}

/// A session that starts in a checkout while a scan is held in its listing has the checkout added
/// at once, as the daemon adds it before it files the run of the session. The scan read against the
/// snapshot before the checkout, so it is dropped where it ends, and the checkout stays, with its
/// notes. The dropped scan is not counted: it was the full reading, and the next scan is, and finds
/// the change that kept its stamp.
#[test]
fn a_checkout_added_while_a_scan_is_held_stays_and_the_scan_is_not_counted() {
    let home = PathBuf::from("home");
    let checkout = Path::new("work").join("app");
    let files = Slow::default();
    files
        .memory
        .write(&note(&home, "plan"), b"title = \"plan\"\n");
    files.memory.write(
        &checkout.join(".hive").join("notes").join("app.toml"),
        b"title = \"app\"\n",
    );
    let clock = SimulatedClock::new(
        Timestamp::from_unix_millis(1_767_225_600_000).unwrap_or_else(|error| panic!("{error:?}")),
    );
    let every = Duration::from_millis(SCAN_EVERY_MS).unwrap_or_else(|error| panic!("{error:?}"));
    let registry = Mutex::new(Registry::new(Kinds::new().with(NoteKind), &home));
    locked(&registry).load(&files, clock.now());
    // The first scan reads the note once more, and believes its stamp from then on. A change of the same
    // length that keeps the time is found by the full reading alone.
    assert!(Registry::scan_shared(&registry, &files, clock.advance(every)).is_none());
    files
        .memory
        .write_keeping_stamp(&note(&home, "plan"), b"title = \"PLAN\"\n");
    for scan in 2..VERIFY_EVERY {
        assert!(
            Registry::scan_shared(&registry, &files, clock.advance(every)).is_none(),
            "scan {scan} of {VERIFY_EVERY} read a file whose stamp did not move"
        );
    }
    let at = clock.advance(every);
    let (held, go) = files.hold_next();
    let (registry, files, added_at) = (&registry, &files, &checkout);
    let dropped = std::thread::scope(|scope| {
        let scanning = scope.spawn(move || Registry::scan_shared(registry, files, at));
        let listed = held.recv_timeout(WAIT);
        let (said, added) = mpsc::channel();
        if listed.is_ok() {
            scope.spawn(move || {
                let snapshot = locked(registry).add_repository(added_at, files);
                let _ = said.send(snapshot);
            });
        }
        let added = added.recv_timeout(WAIT);
        drop(go);
        listed.unwrap_or_else(|_| panic!("the scan lists the home within {WAIT:?}"));
        let added = added.unwrap_or_else(|_| {
            panic!("a checkout waited to be added for a scan whose listing was held")
        });
        assert_eq!(
            titles_of(&added),
            ["plan", "app"],
            "the checkout is added at once, and the change that kept its stamp waits for the full reading"
        );
        scanning
            .join()
            .unwrap_or_else(|_| panic!("the scan ends once its listing goes on"))
    });
    assert!(
        dropped.is_none(),
        "the scan read against the snapshot before the checkout, and is dropped: {dropped:?}"
    );
    assert_eq!(
        titles_of(&locked(registry).current()),
        ["plan", "app"],
        "the checkout stays, with its notes"
    );
    assert_eq!(locked(registry).repositories(), [checkout]);
    let changed = Registry::scan_shared(registry, files, clock.advance(every))
        .unwrap_or_else(|| panic!("the next scan is the full reading, and finds the change"));
    assert_eq!(changed.files.len(), 1);
    assert_eq!(titles_of(&changed.snapshot), ["PLAN", "app"]);
}

/// Two scans of one registry at once, one of them held in its listing and the other beside it,
/// are counted once. Both began at one count, before the full reading, and both read by stamps:
/// the one beside ends first and is counted, and the held one is dropped where it ends, though
/// the snapshot that it read against still stands. So the full reading keeps its turn, and the
/// next scan is that reading, and finds the change that kept its stamp.
#[test]
fn two_scans_at_once_are_counted_once_and_leave_the_full_reading_its_turn() {
    let home = PathBuf::from("home");
    let files = Slow::default();
    files
        .memory
        .write(&note(&home, "plan"), b"title = \"plan\"\n");
    let clock = SimulatedClock::new(
        Timestamp::from_unix_millis(1_767_225_600_000).unwrap_or_else(|error| panic!("{error:?}")),
    );
    let every = Duration::from_millis(SCAN_EVERY_MS).unwrap_or_else(|error| panic!("{error:?}"));
    let registry = Mutex::new(Registry::new(Kinds::new().with(NoteKind), &home));
    locked(&registry).load(&files, clock.now());
    // The first scan reads the note once more, and believes its stamp from then on. A change of the same
    // length that keeps the time is found by the full reading alone.
    assert!(Registry::scan_shared(&registry, &files, clock.advance(every)).is_none());
    files
        .memory
        .write_keeping_stamp(&note(&home, "plan"), b"title = \"PLAN\"\n");
    // The scans before the two leave them the last two counts before the full reading.
    for scan in 2..VERIFY_EVERY - 1 {
        assert!(
            Registry::scan_shared(&registry, &files, clock.advance(every)).is_none(),
            "scan {scan} of {VERIFY_EVERY} read a file whose stamp did not move"
        );
    }
    let at = clock.advance(every);
    let (held, go) = files.hold_next();
    let (registry, files) = (&registry, &files);
    let (held_scan, beside) = std::thread::scope(|scope| {
        let scanning = scope.spawn(move || Registry::scan_shared(registry, files, at));
        let listed = held.recv_timeout(WAIT);
        let (said, scanned) = mpsc::channel();
        if listed.is_ok() {
            scope.spawn(move || {
                let _ = said.send(Registry::scan_shared(registry, files, at));
            });
        }
        let beside = scanned.recv_timeout(WAIT);
        drop(go);
        listed.unwrap_or_else(|_| panic!("the scan lists the home within {WAIT:?}"));
        let beside = beside
            .unwrap_or_else(|_| panic!("a scan beside one whose listing was held waited for it"));
        let held_scan = scanning
            .join()
            .unwrap_or_else(|_| panic!("the scan ends once its listing goes on"));
        (held_scan, beside)
    });
    assert!(
        beside.is_none(),
        "the scan beside reads by stamps and finds nothing: {beside:?}"
    );
    assert!(
        held_scan.is_none(),
        "the held scan reads by stamps and finds nothing: {held_scan:?}"
    );
    assert_eq!(titles_of(&locked(registry).current()), ["plan"]);
    let changed = Registry::scan_shared(registry, files, clock.advance(every)).unwrap_or_else(|| {
        panic!("the two scans at once are counted once, so the next scan is the full reading, and finds the change")
    });
    assert_eq!(changed.files.len(), 1);
    assert_eq!(titles_of(&changed.snapshot), ["PLAN"]);
}

/// A home with a note, `plan`, beside a checkout that no root names yet, `work/app`, with a note,
/// `app`, in its `.hive/`: the files in memory, the checkout, the clock, and a registry over the
/// home behind a lock, loaded, with the snapshot that the load gave. The home holds a file that no
/// kind reads, `notes/stray.txt`, so that what was said of it is said again by every snapshot:
/// a checkout that is added takes it over, and the next scan, which says it too, finds it unchanged.
fn a_home_beside_a_checkout() -> (
    Slow,
    PathBuf,
    SimulatedClock,
    Mutex<Registry>,
    Arc<Snapshot>,
) {
    let home = PathBuf::from("home");
    let checkout = Path::new("work").join("app");
    let files = Slow::default();
    files
        .memory
        .write(&note(&home, "plan"), b"title = \"plan\"\n");
    files
        .memory
        .write(&home.join("notes").join("stray.txt"), b"");
    files.memory.write(
        &checkout.join(".hive").join("notes").join("app.toml"),
        b"title = \"app\"\n",
    );
    let clock = SimulatedClock::new(
        Timestamp::from_unix_millis(1_767_225_600_000).unwrap_or_else(|error| panic!("{error:?}")),
    );
    let registry = Mutex::new(Registry::new(Kinds::new().with(NoteKind), &home));
    let loaded = locked(&registry).load(&files, clock.now());
    (files, checkout, clock, registry, loaded)
}

/// A checkout that a session starts in is added with no listing of the home: while the next
/// listing of a folder of the home is held, as on a share that does not answer, the checkout is
/// added at once, with its notes and the home's, and the home is never listed.
#[test]
fn a_checkout_is_added_with_no_listing_of_the_home() {
    let (files, checkout, _clock, registry, _loaded) = a_home_beside_a_checkout();
    let (held, go) = files.hold_below(Path::new("home"));
    let (registry, files, added_at) = (&registry, &files, &checkout);
    let added = std::thread::scope(|scope| {
        let (said, added) = mpsc::channel();
        scope.spawn(move || {
            let _ = said.send(Registry::add_repository_shared(registry, added_at, files));
        });
        let added = added.recv_timeout(WAIT);
        drop(go);
        added.unwrap_or_else(|_| {
            panic!("a checkout waited to be added for a listing of the home that was held")
        })
    });
    assert!(
        held.try_recv().is_err(),
        "adding a checkout lists no folder of the home"
    );
    assert!(added.new, "the checkout is made a root");
    assert_eq!(titles_of(&added.snapshot), ["plan", "app"]);
    assert!(Arc::ptr_eq(&locked(registry).current(), &added.snapshot));
    assert_eq!(locked(registry).repositories(), [checkout]);
}

/// A checkout whose own listing is held, as on a share that does not answer, holds no reader of
/// the registry and no scan: while it waits, a run takes the snapshot that stands, and a scan
/// finds a note of the home that changed and swaps it in. The scan put it in first, so it stands:
/// once the listing goes on, the checkout is added to the snapshot of the scan, and the next scan,
/// which reads the checkout too, finds nothing new.
#[test]
fn a_checkout_held_in_its_listing_holds_no_reader_and_no_scan() {
    let (files, checkout, clock, registry, loaded) = a_home_beside_a_checkout();
    let every = Duration::from_millis(SCAN_EVERY_MS).unwrap_or_else(|error| panic!("{error:?}"));
    files
        .memory
        .write(&note(Path::new("home"), "plan"), b"title = \"the plan\"\n");
    let at = clock.advance(every);
    let (held, go) = files.hold_below(&checkout);
    let (registry, files, added_at) = (&registry, &files, &checkout);
    let (added, scanned) = std::thread::scope(|scope| {
        let adding =
            scope.spawn(move || Registry::add_repository_shared(registry, added_at, files));
        let listed = held.recv_timeout(WAIT);
        let (said, read) = mpsc::channel();
        if listed.is_ok() {
            scope.spawn(move || {
                let current = locked(registry).current();
                let scanned = Registry::scan_shared(registry, files, at);
                let _ = said.send((current, scanned));
            });
        }
        let read = read.recv_timeout(WAIT);
        drop(go);
        listed.unwrap_or_else(|_| panic!("the checkout is listed within {WAIT:?}"));
        let (current, scanned) = read.unwrap_or_else(|_| {
            panic!(
                "a reader of the registry, or a scan, waited for a checkout whose listing was held"
            )
        });
        assert!(
            Arc::ptr_eq(&current, &loaded),
            "a run that starts while the checkout waits takes the snapshot that stands"
        );
        let added = adding
            .join()
            .unwrap_or_else(|_| panic!("the checkout is added once its listing goes on"));
        (added, scanned)
    });
    let scanned = scanned.unwrap_or_else(|| panic!("the scan finds the note that changed"));
    assert_eq!(
        titles_of(&scanned.snapshot),
        ["the plan"],
        "the scan read the roots before the checkout"
    );
    assert!(added.new, "the checkout is made a root");
    assert_eq!(
        titles_of(&added.snapshot),
        ["the plan", "app"],
        "what the scan put in first stands, and the checkout is added to it"
    );
    assert!(Arc::ptr_eq(&locked(registry).current(), &added.snapshot));
    assert_eq!(locked(registry).repositories(), [checkout]);
    assert_eq!(
        titles_of(&loaded),
        ["plan"],
        "the snapshot that a run took never changes under it"
    );
    let next = Registry::scan_shared(registry, files, clock.advance(every));
    assert!(
        next.is_none(),
        "the snapshot with the checkout is the one that a scan of every root makes: {next:?}"
    );
}

/// Two sessions that start in one checkout at once add it once: the first is held in the listing
/// of the checkout, the second adds it meanwhile, and the first then finds it a root, adds
/// nothing, and gives the snapshot that the second put in first, which stands.
#[test]
fn a_checkout_that_another_add_made_a_root_first_is_added_once() {
    let (files, checkout, _clock, registry, _loaded) = a_home_beside_a_checkout();
    let (held, go) = files.hold_below(&checkout);
    let (registry, files, added_at) = (&registry, &files, &checkout);
    let (first, second) = std::thread::scope(|scope| {
        let adding =
            scope.spawn(move || Registry::add_repository_shared(registry, added_at, files));
        let listed = held.recv_timeout(WAIT);
        let (said, added) = mpsc::channel();
        if listed.is_ok() {
            scope.spawn(move || {
                let _ = said.send(Registry::add_repository_shared(registry, added_at, files));
            });
        }
        let second = added.recv_timeout(WAIT);
        drop(go);
        listed.unwrap_or_else(|_| panic!("the checkout is listed within {WAIT:?}"));
        let second = second.unwrap_or_else(|_| {
            panic!("a second session waited to add a checkout whose listing was held for the first")
        });
        let first = adding
            .join()
            .unwrap_or_else(|_| panic!("the first add ends once its listing goes on"));
        (first, second)
    });
    assert!(second.new, "the second session made the checkout a root");
    assert!(
        !first.new,
        "the first found the checkout a root by its end, and added nothing"
    );
    assert!(
        Arc::ptr_eq(&first.snapshot, &second.snapshot),
        "what the second put in first stands"
    );
    assert!(Arc::ptr_eq(&locked(registry).current(), &second.snapshot));
    assert_eq!(locked(registry).repositories(), [checkout]);
    assert_eq!(titles_of(&first.snapshot), ["plan", "app"]);
}

/// A copy of a registry has all that the first one holds: its checkouts, and also the last text of a file that
/// does not load now. A checkout that is added to one of the two is none of the other, and so is what a scan
/// finds.
#[test]
fn a_copy_of_a_registry_and_the_first_one_go_their_own_ways() {
    let (files, checkout, clock, registry, _) = a_home_beside_a_checkout();
    let every = Duration::from_millis(SCAN_EVERY_MS).unwrap_or_else(|error| panic!("{error:?}"));
    let plan = note(Path::new("home"), "plan");
    let [site, till] = ["site", "till"].map(|name| {
        let at = Path::new("work").join(name);
        let own = at.join(".hive").join("notes").join(format!("{name}.toml"));
        let text = format!("title = \"{name}\"\n");
        files.memory.write(&own, text.as_bytes());
        at
    });
    assert!(Registry::add_repository_shared(&registry, &site, &files).new);
    files.memory.write(&plan, b"title = ");
    let scanned = Registry::scan_shared(&registry, &files, clock.advance(every));
    let broken = scanned.unwrap_or_else(|| panic!("the scan finds a file that does not load"));
    let titles = titles_of(&broken.snapshot);
    assert_eq!(titles, ["plan", "site"], "its last text holds");

    // It is asked for no files, so what it holds is what the first one held.
    let copy = Mutex::new(locked(&registry).clone());
    assert!(Arc::ptr_eq(&locked(&copy).current(), &broken.snapshot));

    let known = Registry::add_repository_shared(&copy, &site, &files);
    assert!(!known.new, "a checkout of the first one is one of the copy");
    assert!(Arc::ptr_eq(&known.snapshot, &broken.snapshot));

    let added = Registry::add_repository_shared(&copy, &checkout, &files);
    assert!(added.new, "the copy has no root of its own yet");
    assert_eq!(titles_of(&added.snapshot), ["plan", "app", "site"]);
    let of_the_copy = [site.as_path(), checkout.as_path()];
    assert_eq!(locked(&copy).repositories(), of_the_copy);
    assert!(
        Arc::ptr_eq(&locked(&registry).current(), &broken.snapshot),
        "the first one holds what it held"
    );
    assert_eq!(locked(&registry).repositories(), [site.as_path()]);
    let problems = |of: &Snapshot| of.problems().len();
    assert_eq!(problems(&added.snapshot), problems(&broken.snapshot));

    // A scan of the first one finds nothing of the checkout, and what it finds is none of the copy.
    files.memory.write(&plan, b"title = \"PLAN\"\n");
    let scanned = Registry::scan_shared(&registry, &files, clock.advance(every));
    let mended = scanned.unwrap_or_else(|| panic!("the scan finds the file that loads again"));
    assert_eq!(titles_of(&mended.snapshot), ["PLAN", "site"]);
    assert_eq!(titles_of(&locked(&copy).current()), ["plan", "app", "site"]);
    let added = Registry::add_repository_shared(&registry, &till, &files);
    assert_eq!(titles_of(&added.snapshot), ["PLAN", "site", "till"]);
    assert_eq!(locked(&copy).repositories(), of_the_copy);
}
