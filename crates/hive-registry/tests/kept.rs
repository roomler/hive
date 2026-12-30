//! The checks over all roots that are kept (layer `integration`; the module doc of
//! `hive_registry::registry::kept`): they run again only where something changed that they go by. So the scans
//! of a daemon take no time for them while nobody writes a file.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hive_core::time::Timestamp;
use hive_registry::file::{Disk, Memory, Scope};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern};
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::{Registry, Snapshot, load};
use hive_registry::version::VERIFY_EVERY;
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Titled {
    title: String,
}

/// A stand-in kind, `notes/*.toml` in both scopes, which counts how often its kept check runs. That one says of
/// each note how many there are.
struct NoteKind(Arc<AtomicUsize>);

/// Another kind, `lists/*.toml` in both scopes, without a check.
struct ListKind;

const fn patterns(glob: &'static str) -> [Pattern; 2] {
    [
        Pattern {
            scope: Scope::Installation,
            glob,
        },
        Pattern {
            scope: Scope::Project,
            glob,
        },
    ]
}

impl Kind for NoteKind {
    type Fields = Titled;
    type Definition = Titled;
    const NAME: &'static str = "note";

    fn layout(&self) -> Layout {
        const PATTERNS: &[Pattern] = &patterns("notes/*.toml");
        Layout {
            format: Format::Toml,
            patterns: PATTERNS,
        }
    }

    fn make(&self, fields: Titled, _file: &FileOf<'_>) -> Result<Titled, Vec<Problem>> {
        Ok(fields)
    }

    fn check_kept(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        self.0.fetch_add(1, Ordering::SeqCst);
        let notes = snapshot.all::<Self>();
        for one in &notes {
            let says = format!("one of {}, {}", notes.len(), one.definition.title);
            problems.push(snapshot.problem(
                &one.origin,
                &one.path,
                "title",
                Code::WrongValue,
                says,
            ));
        }
    }
}

impl Kind for ListKind {
    type Fields = Titled;
    type Definition = Titled;
    const NAME: &'static str = "list";

    fn layout(&self) -> Layout {
        const PATTERNS: &[Pattern] = &patterns("lists/*.toml");
        Layout {
            format: Format::Toml,
            patterns: PATTERNS,
        }
    }

    fn make(&self, fields: Titled, _file: &FileOf<'_>) -> Result<Titled, Vec<Problem>> {
        Ok(fields)
    }
}

fn at(scan: i64) -> Timestamp {
    Timestamp::from_unix_millis(scan * 3_600_000).unwrap_or_else(|_| panic!("a time"))
}

/// A registry of a home and a checkout, the files that it reads, and how often the check ran.
struct Watched {
    files: Memory,
    registry: Registry,
    ran: Arc<AtomicUsize>,
    scans: i64,
}

impl Watched {
    fn new() -> Self {
        let files = Memory::new();
        let ran = Arc::new(AtomicUsize::new(0));
        let kinds = Kinds::new().with(NoteKind(Arc::clone(&ran))).with(ListKind);
        let mut watched = Self {
            registry: Registry::new(kinds, Path::new("home")),
            files,
            ran,
            scans: 0,
        };
        watched.write("home/notes/a.toml", "a");
        watched.write("app/.hive/notes/b.toml", "b");
        watched.write("app/.hive/lists/c.toml", "c");
        watched.registry.load(&watched.files, at(0));
        watched
            .registry
            .add_repository(Path::new("app"), &watched.files);
        // A file that was read soon after it was written is read once more.
        watched.scan();
        watched.scan();
        watched.since();
        watched
    }

    fn write(&self, file: &str, title: &str) {
        let text = format!("title = \"{title}\"\n");
        self.files.write(Path::new(file), text.as_bytes());
    }

    fn scan(&mut self) {
        self.scans += 1;
        self.registry.scan(&self.files, at(self.scans));
    }

    /// How often the check ran since the last question. What the snapshot says is what a start with the same
    /// files says.
    fn since(&self) -> usize {
        let ran = self.ran.swap(0, Ordering::SeqCst);
        let now = self.registry.current();
        let kinds = Kinds::new().with(NoteKind(Arc::default())).with(ListKind);
        let start = load(&kinds, now.roots(), &self.files);
        assert_eq!(now.problems(), start.problems());
        ran
    }
}

#[test]
fn a_scan_that_finds_no_change_runs_no_kept_check() {
    let mut watched = Watched::new();
    assert_eq!(watched.registry.current().problems().len(), 2);
    for _ in 0..5 {
        watched.scan();
    }
    assert_eq!(watched.since(), 0);
}

#[test]
fn a_kept_check_runs_again_where_something_changed_that_it_goes_by() {
    let mut watched = Watched::new();
    // A file of another kind in a checkout is none of it, and one in the home is.
    watched.write("app/.hive/lists/c.toml", "other");
    watched.scan();
    assert_eq!(watched.since(), 0);
    watched.write("home/lists/d.toml", "d");
    watched.scan();
    assert_eq!(watched.since(), 1);
    // A file of the kind is written, comes and goes.
    watched.write("app/.hive/notes/b.toml", "other");
    watched.scan();
    assert_eq!(watched.since(), 1);
    watched.write("app/.hive/notes/e.toml", "e");
    watched.scan();
    assert_eq!(watched.since(), 1);
    watched.files.remove(Path::new("app/.hive/notes/e.toml"));
    watched.scan();
    assert_eq!(watched.since(), 1);
    // A checkout comes, also one without a file of the kind.
    watched
        .registry
        .add_repository(Path::new("lib"), &watched.files);
    assert_eq!(watched.since(), 1);
    // A file of another kind in a checkout says otherwise why it does not load.
    let file = Path::new("app/.hive/lists/c.toml");
    watched.files.write(file, b"title = 1\n");
    watched.scan();
    let first = watched.since();
    watched.scan();
    watched.scan();
    assert_eq!((first, watched.since()), (1, 0));
}

/// Where a checkout lies is read again with every file, and a line of projects may go by it.
#[test]
fn a_kept_check_runs_again_where_a_checkout_lies_elsewhere_in_git() {
    let mut watched = Watched::new();
    let of = "gitdir: main/.git/worktrees/app\n";
    watched.files.write(Path::new("app/.git"), of.as_bytes());
    for _ in 0..VERIFY_EVERY {
        watched.scan();
    }
    assert_eq!(watched.since(), 1);
}

/// Nothing is known of a checkout that is not there but that it is one of the roots.
#[test]
fn a_kept_check_runs_again_where_a_checkout_comes_that_is_not_there() {
    let ran = Arc::new(AtomicUsize::new(0));
    let kinds = Kinds::new().with(NoteKind(Arc::clone(&ran)));
    let nowhere = std::env::temp_dir().join("hive-kept-that-nobody-makes");
    let mut registry = Registry::new(kinds, &nowhere.join("home"));
    registry.load(&Disk, at(0));
    ran.store(0, Ordering::SeqCst);
    registry.add_repository(&nowhere.join("app"), &Disk);
    assert_eq!(ran.load(Ordering::SeqCst), 1);
}
