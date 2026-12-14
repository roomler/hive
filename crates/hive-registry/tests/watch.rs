//! Watching on disk (step 3, layer `integration`, on the three systems): a scan picks up a file
//! that an editor changed in place, and one that an editor saved by rename, and a file whose read
//! failed is read again at the next scan.
//!
//! The files are real, in a home of the test kit (`hive_testkit::runner::home::Home`), and the
//! time is the simulated clock's: the test writes, then calls `Registry::scan` with a later time,
//! and waits for nothing. A change that keeps the length and the time of a file is found by the
//! full reading of every `VERIFY_EVERY`th scan, which the test reaches by scanning that often.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use hive_core::clock::{Clock, SimulatedClock};
use hive_core::time::{Duration, Timestamp};
use hive_registry::file::{Disk, Files, Item, Memory, Scope, Stamp};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern};
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::{Changed, FileChange, Registry};
use hive_registry::version::{SCAN_EVERY_MS, VERIFY_EVERY, version_of};
use hive_testkit::runner::home::Home;
use schemars::JsonSchema;
use serde::Deserialize;

/// A stand-in kind: a note, `notes/*.toml` in the home, with a title.
struct NoteKind;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoteFields {
    title: String,
}

const NOTE_PATTERNS: &[Pattern] = &[Pattern {
    scope: Scope::Installation,
    glob: "notes/*.toml",
}];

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

    // A write in place of the same length, within the resolution of the time of the file system:
    // the time is set back to the one the file had.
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
    for scan in 1..VERIFY_EVERY {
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
