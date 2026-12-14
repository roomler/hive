//! The registry: every root loaded into a snapshot, and a new snapshot when a file changes.
//!
//! # Loading
//!
//! [`load`] reads every root once, through the [`Files`] it is given:
//!
//! 1. It lists the files of each root by the patterns of the kinds of its scope, the built ones
//!    and the later ones, and walks `~/.hive/projects/` for the folders of kept projects.
//! 2. A file that no pattern fits, below a folder that a pattern names (`roles/`), is an
//!    `unknown_file` warning, and so is a file at the top of a root that ends in `.toml`, `.yaml`,
//!    `.yml` or `.md`. The other files at the top, such as the daemon's own `api.json` and its
//!    database in the home, are passed over. A file of a later kind is a `not_built` warning, and
//!    is not read. A file of a personal kind inside a repository is a `personal_file` error, and
//!    is not read. A file whose name is not UTF-8, or holds a `\`, is an `unknown_file` warning
//!    where a file of a definition could stand, with its name made printable, and is not read.
//! 3. Each other file is read, versioned (`crate::version`), parsed in its format, and made into
//!    its definition by its kind. A problem keeps that file out, and the others load.
//! 4. The files that each kind ships are loaded as files of the origin [`Origin::Shipped`].
//! 5. Every kind's checks across files run on the snapshot, and add their problems.
//!
//! The order of everything a snapshot gives is the order of its origin (shipped, then the home,
//! then kept projects and repositories by their folder) and then of the path, so that one set of
//! files gives one snapshot, whatever order a folder lists them in.
//!
//! # Watching
//!
//! The daemon keeps a [`Registry`], asks it when to scan next ([`Registry::next_scan`]), waits for
//! that time on its runtime, and calls [`Registry::scan`] with the time of its clock. A scan takes
//! the stamp of every file of every root, reads again the files whose stamp moved and, at every
//! [`crate::version::VERIFY_EVERY`]th scan, every file. Where the version of a file changed,
//! appeared or went, or where a problem did, it makes a new snapshot and says what changed
//! ([`Changed`]). Nothing waits here, and nothing reads a clock: a test moves its simulated clock
//! and calls the scan.
//!
//! A file that loaded once and no longer loads keeps its last definition and version in every
//! later snapshot, and the snapshot holds its problems, until it loads again or goes. So a save
//! of half a file, or a typing mistake, leaves the daemon on what worked, and `hive check` says
//! what is wrong. A file that never loaded is left out.
//!
//! # Keeping a version
//!
//! A snapshot is never changed. A run takes [`Registry::current`] when it starts and keeps that
//! `Arc` until it ends, so that it reads the versions it started with, whatever changes on disk.
//! An unchanged file is shared between two snapshots.

mod load;
mod scan;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_core::plan::DefinitionVersion;
use hive_core::time::{Duration, Timestamp};

use crate::version::{SCAN_EVERY_MS, VERIFY_EVERY};

use crate::file::{FilePath, Files, Root, Stamp};
use crate::kind::{Kind, Kinds, Loaded};
use crate::place::{Place, Places};
use crate::problem::{Code, Problem};

/// Where a loaded file comes from.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Origin {
    /// Shipped with Hive, built into the binary.
    Shipped,
    /// A root.
    Root(Root),
}

/// Every definition of every root at one time, immutable.
#[derive(Debug, Default)]
pub struct Snapshot {
    files: Vec<Arc<FileState>>,
    problems: Vec<Problem>,
    roots: Vec<Root>,
}

/// One file of a snapshot that a kind read: what it made of it, or the problems that kept it out.
#[derive(Debug)]
struct FileState {
    /// The name of the kind that read it.
    kind: &'static str,
    origin: Origin,
    path: FilePath,
    /// The file as a problem names it.
    shown: String,
    /// What a scan saw of the file when it was read, or `None` for a shipped file.
    stamp: Option<Stamp>,
    /// The version of the file that the definition was made from, where it loaded.
    version: Option<DefinitionVersion>,
    /// The `Loaded` of the definition, where it loaded.
    loaded: Option<Arc<dyn core::any::Any + Send + Sync>>,
    /// The places of the values of the text that the definition was made from.
    places: Places,
    /// The problems of the file's last reading, in the order its reader and its kind found them.
    problems: Vec<Problem>,
}

impl Snapshot {
    /// Every definition of a kind, in the order of the snapshot (the module doc).
    pub fn all<K: Kind>(&self) -> Vec<&Loaded<K::Definition>> {
        self.files
            .iter()
            .filter(|file| file.kind == K::NAME)
            .filter_map(|file| {
                file.loaded
                    .as_ref()?
                    .downcast_ref::<Loaded<K::Definition>>()
            })
            .collect()
    }

    /// The definition of a kind in one file.
    pub fn find<K: Kind>(
        &self,
        origin: &Origin,
        path: &FilePath,
    ) -> Option<&Loaded<K::Definition>> {
        self.all::<K>()
            .into_iter()
            .find(|loaded| &loaded.origin == origin && &loaded.path == path)
    }

    /// The version of a file, where it loaded once.
    pub fn version(&self, origin: &Origin, path: &FilePath) -> Option<&DefinitionVersion> {
        self.file(origin, path)
            .and_then(|file| file.version.as_ref())
    }

    /// The file as a problem names it: the path of the system, or `<shipped>/<path>`.
    pub fn shown(&self, origin: &Origin, path: &FilePath) -> Option<&str> {
        self.file(origin, path).map(|file| file.shown.as_str())
    }

    /// The place of a path of the values of a file (the module doc of `crate::place`), or the
    /// start of the file where the snapshot does not hold it.
    pub fn place(&self, origin: &Origin, path: &FilePath, at: &str) -> Place {
        self.file(origin, path)
            .map_or(Place::START, |file| file.places.at(at))
    }

    /// An error of a check across files at the place of a path of the values of a file, as
    /// `crate::kind::FileOf::problem` makes one of one file. The message names the path and what
    /// was expected there, and never a value of the file.
    pub fn problem(
        &self,
        origin: &Origin,
        path: &FilePath,
        at: &str,
        code: Code,
        message: impl Into<String>,
    ) -> Problem {
        let place = self.place(origin, path, at);
        let shown = self
            .shown(origin, path)
            .map_or_else(|| load::shown(origin, path), str::to_owned);
        Problem::error(&shown, place.line, place.column, code, message)
    }

    /// Every problem, of every file and of the checks across files, in the order of the files.
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// The roots that were loaded: the ones asked for, with the kept projects of the home.
    pub fn roots(&self) -> &[Root] {
        &self.roots
    }

    /// How many files were read, shipped ones among them.
    pub fn files(&self) -> usize {
        self.files.len()
    }

    /// The file of a snapshot.
    fn file(&self, origin: &Origin, path: &FilePath) -> Option<&FileState> {
        self.files
            .iter()
            .find(|file| &file.origin == origin && &file.path == path)
            .map(AsRef::as_ref)
    }
}

/// Loads roots once, as the module doc says, without keeping anything: what `hive check` and the
/// docs check use. The home of a root `Home` gives its kept projects as roots of their own.
pub fn load(kinds: &Kinds, roots: &[Root], files: &dyn Files) -> Snapshot {
    load::load(kinds, roots, files)
}

/// What a scan found changed.
#[derive(Debug)]
pub struct Changed {
    /// The snapshot after the change.
    pub snapshot: Arc<Snapshot>,
    /// Each file whose version changed, appeared or went, in the order of the snapshot. It is
    /// empty where only problems changed: a file that stopped loading keeps its version, and a
    /// file that never loaded has none.
    pub files: Vec<FileChange>,
}

/// One file that changed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileChange {
    /// The file, as a problem names it.
    pub file: String,
    /// Its version before, or `None` where it is new or never loaded.
    pub before: Option<DefinitionVersion>,
    /// Its version after, or `None` where it went.
    pub after: Option<DefinitionVersion>,
}

/// The definitions of a daemon, kept current by scans.
#[derive(Debug)]
pub struct Registry {
    kinds: Kinds,
    roots: Vec<Root>,
    current: Arc<Snapshot>,
    scans: u64,
    next: Timestamp,
    /// The files that the kinds ship, read once: they change only with the binary.
    shipped: scan::Shipped,
}

impl Registry {
    /// A registry of these kinds over the home, with nothing loaded yet.
    pub fn new(kinds: Kinds, home: &Path) -> Self {
        let shipped = scan::Shipped::of(&kinds);
        Self {
            kinds,
            roots: vec![Root::Home(home.to_owned())],
            current: Arc::new(Snapshot::default()),
            scans: 0,
            next: Timestamp::MIN,
            shipped,
        }
    }

    /// Loads every root, and sets the first scan [`crate::version::SCAN_EVERY_MS`] after `at`.
    pub fn load(&mut self, files: &dyn Files, at: Timestamp) -> Arc<Snapshot> {
        let snapshot = scan::refresh(
            &self.kinds,
            &self.roots,
            &self.shipped,
            &Snapshot::default(),
            files,
            true,
        );
        self.current = Arc::new(snapshot);
        self.scans = 0;
        self.next = after_a_scan(at);
        self.current()
    }

    /// The definitions as they stand: what a run that starts now takes and keeps.
    pub fn current(&self) -> Arc<Snapshot> {
        Arc::clone(&self.current)
    }

    /// Adds the `.hive/` folder of a repository as a root and loads it, where it is not a root
    /// already. The daemon calls this when a session starts in a folder below a checkout that
    /// `crate::file::repository_of` found, before the run is filed. The files of the other roots
    /// are taken over from the snapshot as it stands where their stamps did not move. A checkout is
    /// one root however it is spelt ([`Root::is`]), and keeps the spelling it was first given.
    pub fn add_repository(&mut self, checkout: &Path, files: &dyn Files) -> Arc<Snapshot> {
        let root = Root::Repository(checkout.to_owned());
        if !self.roots.iter().any(|known| known.is(&root, files)) {
            self.roots.push(root);
            let snapshot = scan::refresh(
                &self.kinds,
                &self.roots,
                &self.shipped,
                &self.current,
                files,
                false,
            );
            self.current = Arc::new(snapshot);
        }
        self.current()
    }

    /// The repositories that are roots.
    pub fn repositories(&self) -> Vec<PathBuf> {
        self.roots
            .iter()
            .filter_map(|root| match root {
                Root::Repository(checkout) => Some(checkout.clone()),
                _ => None,
            })
            .collect()
    }

    /// When the next scan is due.
    pub fn next_scan(&self) -> Timestamp {
        self.next
    }

    /// Scans every root at `at` (the module doc), and sets the next scan
    /// [`crate::version::SCAN_EVERY_MS`] after `at`. A new snapshot where a version changed,
    /// appeared or went, or a problem did, and `None` where nothing did. The snapshot as it stood
    /// is not touched: a run that holds it keeps it whole.
    ///
    /// Where a file was read again and nothing of what a snapshot says changed, as when a file was
    /// written with the text it had, the registry keeps the stamps it saw in a snapshot of the same
    /// definitions, versions and problems, and says nothing, so that the next scan does not read
    /// the file again.
    pub fn scan(&mut self, files: &dyn Files, at: Timestamp) -> Option<Changed> {
        self.scans = self.scans.saturating_add(1);
        self.next = after_a_scan(at);
        let every = self.scans.is_multiple_of(VERIFY_EVERY);
        let snapshot = scan::refresh(
            &self.kinds,
            &self.roots,
            &self.shipped,
            &self.current,
            files,
            every,
        );
        let changed = scan::changes(&self.current, &snapshot);
        let same = changed.is_empty()
            && snapshot.problems == self.current.problems
            && snapshot.roots == self.current.roots;
        if same {
            let restamped = snapshot.files.len() != self.current.files.len()
                || snapshot
                    .files
                    .iter()
                    .zip(&self.current.files)
                    .any(|(now, then)| !Arc::ptr_eq(now, then));
            if restamped {
                self.current = Arc::new(snapshot);
            }
            return None;
        }
        self.current = Arc::new(snapshot);
        Some(Changed {
            snapshot: self.current(),
            files: changed,
        })
    }
}

/// The time of the scan after one at `at`.
fn after_a_scan(at: Timestamp) -> Timestamp {
    Duration::from_millis(SCAN_EVERY_MS)
        .ok()
        .and_then(|every| at.checked_add(every))
        .unwrap_or(Timestamp::MAX)
}
