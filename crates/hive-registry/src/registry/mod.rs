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
//! 3. Each other file is read, up to a bound on the files of a checkout together (The files of a
//!    checkout together), versioned (`crate::version`), parsed in its format, and made into
//!    its definition by its kind. A problem keeps that file out, and the others load.
//! 4. The files that each kind ships are loaded as files of the origin [`Origin::Shipped`].
//! 5. Every kind's checks across files run on the snapshot, and add their problems: those of each root
//!    against the files near it ([`Near`]), and then those over all roots. What a check said of files that did
//!    not change is kept where the kind has a form of it that says what it goes by.
//!
//! The order of everything a snapshot gives is the order of its origin (shipped, then the home,
//! then kept projects and repositories by their folder) and then of the path, so that one set of
//! files gives one snapshot, whatever order a folder lists them in.
//!
//! # The files of a checkout together
//!
//! The files of a checkout are read in one order: those that a pattern names one by one, as
//! `project.toml`, by their paths, and then those that a folder holds, by theirs. Once those that were read
//! are [`CHECKOUT_FILES`], or reach [`CHECKOUT_BYTES`] or [`CHECKOUT_ENTRIES`], the rest are not read. Each
//! of the rest is a `too_large` error that names the bound, and counts as a file that does not load: what it
//! gave last holds on, and one that gave nothing gives nothing. So what a checkout forbids in a file is
//! never left out in silence, and the same files give the same snapshot whatever order a folder lists them in,
//! whether they are read at once or a scan at a time. Two files that change places in that order, or one that
//! is added before the others, may leave out another one at the next start: its error says so from the
//! scan on. The home and the projects kept there have no such bound.
//!
//! # Watching
//!
//! The daemon keeps a [`Registry`], asks it when to scan next ([`Registry::next_scan`]), waits for
//! that time on its runtime, and calls [`Registry::scan_shared`] with the time of its clock. A scan
//! takes the stamp of every file of every root, reads again the files whose stamp moved, those that
//! were read first by the scan before and, at every [`crate::version::VERIFY_EVERY`]th scan, every
//! file (A file that a scan passes over). Where the version of a file changed, appeared or went, or
//! where a problem did, it makes a new snapshot and says what changed ([`Changed`]). Nothing waits
//! here, and nothing reads a clock: a test moves its simulated clock and calls the scan.
//!
//! A file that loaded once and no longer loads keeps its last definition and version in every
//! later snapshot, and the snapshot holds its problems, until it loads again or goes. So a save
//! of half a file, or a typing mistake, leaves the daemon on what worked, and `hive check` says
//! what is wrong. A file that never loaded is left out.
//!
//! A file goes where a listing of its folder no longer has it, and where its root is taken out.
//! A folder that cannot be listed says nothing of its files, as after a change of rights or while a
//! drive is away: each file at or below it that loaded once keeps its last definition, its version
//! and its places, and the problem names the folder. That holds for the `.hive/` of a checkout, for
//! a checkout that cannot be read itself, and for the kept projects of the home at each depth, and
//! it holds for a link whose end is away or that leads out of its checkout since, and where the
//! listing stopped at the most files. A folder that is not there holds no file, so the files of a
//! checkout that was deleted go. A drive is away where the system no longer names it: one whose
//! mount point is left as an empty folder reads as a folder that was emptied.
//!
//! A project file under a wrong name makes no project and is an `unreadable` error that names it: a
//! folder named `project.toml`, and a file whose name differs from that one by its case alone.
//!
//! # A file that a scan passes over
//!
//! A file whose length, time and identity stand is taken as it was read. Two writes within the grain in
//! which a file system keeps the time of a write give one time, though: a scan that reads a file between
//! the two sees the stamp that stands after both, where the length and the identity stay. So a stamp is
//! believed only once a later scan, [`crate::version::SCAN_EVERY_MS`] after, read the file again and
//! found it and its text as they were: a write from then on has another time, on every file system whose
//! grain is no longer than that. Each write is read twice for it, and a file at rest not at all.
//!
//! What sets the time of a file back, as a tool that copies a file with its time, is found by the full
//! reading alone, about a minute later at the most. So is a second write where the file system keeps the
//! time to more than the time between the two readings, which is short where the first came late in a
//! long scan, or with a checkout that was added just before one.
//!
//! A file that is read again and holds the bytes that it held is not parsed again, at the full reading
//! neither: what a kind makes of a text rests on the text and on where the file stands.
//!
//! # Keeping a version
//!
//! A snapshot is never changed. A run takes [`Registry::current`] when it starts and keeps that
//! `Arc` until it ends, so that it reads the versions it started with, whatever changes on disk.
//! An unchanged file is shared between two snapshots.
//!
//! # A worktree
//!
//! A snapshot holds where each checkout lies in git (`crate::file`), so that the project file of a
//! worktree gives way to that of its main checkout (`crate::kinds::project`). It is read when the
//! checkout is first read, and again whenever every file is. What was known stays for as long as the
//! registry runs: a worktree is one still where its file `.git` goes or names another repository since,
//! as a session can write that file. A registry that starts anew remembers nothing of this, so a
//! worktree whose `.git` went before is none to it.
//!
//! # A checkout behind a link
//!
//! Another repository may hold the folder of a checkout, and a pull of it may put a link there, or
//! in the place of a folder above. Each scan walks the way to each checkout first, and asks nothing
//! of where such a link leads ([`Whose::checkout_at`], which says whose a link is). The checkout is
//! no root while the link is there, as one that was deleted is no longer read: its files go, and
//! [`Snapshot::roots`] and [`Registry::repositories`] leave it out. The registry goes on asking for
//! the way to it, so it is a root again with the first scan that finds a folder there, or where it
//! is added again before. What was known of where it lies in git (A worktree) stays meanwhile.
//! Where nobody knows what stands on the way, as on a drive that is away, the checkout stays a root
//! and its files keep what they gave last, and one that was behind such a link stays none.
//!
//! # A scan in two phases
//!
//! The daemon keeps its registry behind a lock, which a run takes to read the snapshot that stands
//! and a session takes to add the checkout that it starts in ([`Registry::add_repository_shared`]).
//! A scan holds that lock for no work on the file system, so that a listing that takes long, as on
//! a share that does not answer, holds none of them. Under the lock it takes what it reads
//! against: the roots, the snapshot that stands, and whether every file is read. The first phase,
//! outside the lock, lists the roots, takes the stamps, reads the files, makes the new snapshot and
//! compares it with the one that it read against. The second phase takes the lock again, checks
//! that the snapshot that it read against still stands and that no other scan was counted since it
//! began, and swaps in the new one. Where another snapshot stands by then, as when a checkout was
//! added between the two phases, the scan is dropped and is not counted: the next scan reads again
//! what it read, every file included where it was the full reading. Where another scan was counted
//! since it began, as when two scans of one registry run at once, it is dropped too, so that two
//! scans at once are counted once and leave the full reading its turn. So a change that lands on
//! disk between the two phases is seen at the next scan, or at the full reading where it kept its
//! stamp, as any change is, and a snapshot that a run holds never changes under it.
//! [`Registry::scan`] is the same two phases, for a caller that owns the registry.
//!
//! # A checkout added in two phases
//!
//! A checkout that a session starts in is added in two phases too
//! ([`Registry::add_repository_shared`]), and lists no root but its own. Under the lock it takes
//! the roots that the checkout may be, as a checkout is one root however it is spelt. Outside the
//! lock it lists and reads the `.hive/` folder of the checkout alone. Under the lock again it
//! checks the checkout against the roots that were added since, makes it a root, and swaps in the
//! snapshot that stands with the files of the checkout: the files of the other roots, and what was
//! said of them, are taken over from that snapshot as they are, and a change of theirs is the next
//! scan's. So a listing of the home that takes long holds no session that adds its checkout, and a
//! listing of the checkout holds no reader of the registry and no scan.
//!
//! What a scan or another add put in first stands. A scan that ended between the two phases stands
//! in the snapshot that the checkout is added to, and a scan that began before the checkout was
//! added and ends after it is dropped, as above. Where another add made the checkout a root first,
//! this one adds nothing and gives the snapshot that stands. [`Registry::add_repository`] is the
//! same two phases, for a caller that owns the registry.
//!
//! A daemon that starts adds the checkouts that it knew. It reads each by itself and adds those that were
//! read by then together ([`Registry::add_read`]), with one snapshot: to make one takes longer with each
//! root, so that one for each of a thousand would take seconds.
//!
//! What an add asks of the file system does not grow with the roots. Two spellings name one checkout
//! where their folders have one canonical path, and the registry keeps the canonical path of each
//! root beside it, as it was asked last: when the root was added, and at each scan since. So an add
//! asks for the path of its own checkout, and again for that of a root alone whose kept path is the
//! same under another spelling, since a link may lead elsewhere by now. A folder that was moved
//! behind a link, and a link that leads elsewhere, are seen at the next scan, which asks for every
//! path again and keeps it, also where the scan is dropped for a checkout that was added meanwhile.
//! A checkout that is added before that scan under the new path of a root is a root beside it until
//! the scan makes the two one.
//!
//! # A copy
//!
//! Whoever asks what the definitions would be with one more checkout asks a copy of the registry
//! (`Clone`), and adds the checkout to that. Neither of the two meets a checkout that is added to the other,
//! nor what a scan of the other finds. The copy has the definitions as they stand, also the last ones of a
//! file that does not load now, and no file is read for it. The snapshot, the kinds and what they ship are
//! shared and not copied, so a copy costs little more than the paths of the roots. With a snapshot the two
//! share which stamps are believed (A file that a scan passes over). That is so for both as long as a copy is
//! scanned no sooner than its [`Registry::next_scan`] says. An add to it has no stamp believed.

mod kept;
mod load;
mod near;
mod scan;
mod spent;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::plan::DefinitionVersion;
use hive_core::time::{Duration, Timestamp};

pub use self::near::Near;
pub use self::spent::{CHECKOUT_BYTES, CHECKOUT_ENTRIES, CHECKOUT_FILES};
use crate::version::{Digest, SCAN_EVERY_MS, VERIFY_EVERY};

use crate::file::{Asks, Checkout, FilePath, Files, Lies, Root, Stamp, Whose};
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
    /// Where each checkout lies in git.
    checkouts: BTreeMap<Root, Lies>,
    /// What was said of the files that no kind read, of the folders and of the shipped files whose
    /// path is none, which `problems` holds too: a checkout that is added takes it over for the
    /// other roots (A checkout added in two phases).
    said: Vec<load::Said>,
    /// What the checks near each root said, which `problems` holds too: the next snapshot takes it over for
    /// the roots that did not change (`near`).
    near: near::Said,
    /// How many of `problems` come first that were said of single files and of folders, before any check across
    /// files ran.
    of_files: usize,
    /// What the checks over all roots said that are kept, which `problems` holds too: the next snapshot takes it
    /// over where they would see the same (`kept`).
    kept: kept::Said,
}

/// One file of a snapshot that a kind read: what it made of it, or the problems that kept it out.
#[derive(Debug)]
struct FileState {
    /// The name of the kind that read it.
    kind: &'static str,
    origin: Origin,
    /// Where its origin stands in the order of a snapshot.
    rank: load::Rank,
    path: FilePath,
    /// The file as a problem names it.
    shown: String,
    /// What a scan saw of the file when it was read, or `None` for a shipped file.
    stamp: Option<Stamp>,
    /// Whether the file was read again at a later scan than the one that first saw its stamp, and held
    /// the same text (the module doc, A file that a scan passes over).
    settled: AtomicBool,
    /// The hash of the bytes that were read last, whether they loaded or not: `None` where the last
    /// read failed.
    bytes: Option<Digest>,
    /// The version of the file that the definition was made from, where it loaded.
    version: Option<DefinitionVersion>,
    /// The `Loaded` of the definition, where it loaded.
    loaded: Option<Arc<dyn core::any::Any + Send + Sync>>,
    /// The places of the values of the text that the definition was made from.
    places: Places,
    /// The problems of the file's last reading, in the order its reader and its kind found them.
    problems: Vec<Problem>,
    /// How much the file held at its last reading, whether it loaded or not (`spent`).
    weight: spent::Weight,
}

impl FileState {
    /// The definition of the file, where it is one of a kind and loaded.
    fn loaded_as<K: Kind>(&self) -> Option<&Loaded<K::Definition>> {
        self.loaded
            .as_ref()?
            .downcast_ref::<Loaded<K::Definition>>()
    }
}

impl Snapshot {
    /// Every definition of a kind, in the order of the snapshot (the module doc).
    pub fn all<K: Kind>(&self) -> Vec<&Loaded<K::Definition>> {
        self.files
            .iter()
            .filter(|file| file.kind == K::NAME)
            .filter_map(|file| file.loaded_as::<K>())
            .collect()
    }

    /// The definition of a kind in one file.
    pub fn find<K: Kind>(
        &self,
        origin: &Origin,
        path: &FilePath,
    ) -> Option<&Loaded<K::Definition>> {
        self.file(origin, path)
            .filter(|file| file.kind == K::NAME)?
            .loaded_as::<K>()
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

    /// Where the checkout of an origin lies in git: `None` where the origin is no checkout.
    pub(crate) fn lies(&self, origin: &Origin) -> Option<&Lies> {
        match origin {
            Origin::Root(root) => self.checkouts.get(root),
            Origin::Shipped => None,
        }
    }

    /// How many files a kind reads, shipped ones among them, and those of a checkout that a bound left out
    /// ([`CHECKOUT_FILES`]).
    pub fn files(&self) -> usize {
        self.files.len()
    }

    /// The file of a snapshot, looked for by its place in the order.
    fn file(&self, origin: &Origin, path: &FilePath) -> Option<&FileState> {
        let files = self.at_rank(origin);
        let start = files.partition_point(|file| file.path < *path);
        let mut met = files[start..].iter().take_while(|file| file.path == *path);
        met.find(|file| file.origin == *origin).map(AsRef::as_ref)
    }

    /// The files of an origin, in the order of their paths.
    fn of_origin(&self, origin: &Origin) -> impl Iterator<Item = &FileState> {
        let files = self.at_rank(origin).iter().map(AsRef::as_ref);
        files.filter(move |file: &&FileState| file.origin == *origin)
    }

    /// The files that stand where those of an origin do in the order of a snapshot, by their paths: those of
    /// the origin, and of a root of another sort whose files lie in the same folder.
    fn at_rank(&self, origin: &Origin) -> &[Arc<FileState>] {
        let rank = load::rank(origin);
        let start = self.files.partition_point(|file| file.rank < rank);
        let rest = &self.files[start..];
        let end = rest.partition_point(|file| file.rank <= rank);
        &rest[..end]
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

/// What adding a checkout gave ([`Registry::add_repository_shared`]).
#[derive(Debug)]
pub struct Added {
    /// The snapshot that stands once the checkout is a root.
    pub snapshot: Arc<Snapshot>,
    /// Whether this call made the checkout a root: `false` where it was one already, as where
    /// another call made it one first, and where it is none, since a link of a repository stands on
    /// its way (the module doc, A checkout behind a link).
    pub new: bool,
    /// The root that the checkout is: under the spelling that it was first given, by which the snapshot
    /// names it.
    pub root: Root,
}

/// A checkout after the first phase of its add ([`Registry::read_repository`]).
#[derive(Debug)]
pub enum ReadCheckout {
    /// It is a root already.
    Root(Added),
    /// It was read, and is a root once it is added ([`Registry::add_read`]).
    New(Box<CheckoutRead>),
}

/// A checkout that was read and is no root yet.
#[derive(Debug)]
pub struct CheckoutRead {
    new: Listed,
    /// Its files, or `None` where a link of a repository stands on its way.
    alone: Option<scan::Alone>,
    /// How many roots it was held against.
    checked: usize,
}

/// The definitions of a daemon, kept current by scans. A copy is a registry of its own (the module doc, A
/// copy).
#[derive(Clone, Debug)]
pub struct Registry {
    kinds: Kinds,
    /// The roots in the order in which they were added, which only grow.
    roots: Vec<Listed>,
    current: Arc<Snapshot>,
    scans: u64,
    next: Timestamp,
    /// The files that the kinds ship, read once: they change only with the binary.
    shipped: Arc<scan::Shipped>,
    /// Whose the links on the way to a checkout are.
    whose: Whose,
}

/// A root of a registry, with the canonical path of the folder that names it.
#[derive(Clone, Debug)]
struct Listed {
    root: Root,
    /// The path as it was asked last (the module doc, A checkout added in two phases), or the
    /// folder as it is spelt where it had none. `None` for a checkout that is no root while a link
    /// of a repository stands on its way (A checkout behind a link). A root of the snapshot that
    /// stands has a path, and no other checkout has one.
    place: Option<PathBuf>,
}

impl Listed {
    /// The repository `checkout`, with its path asked for now, and the checkout where it stands.
    fn asked(checkout: &Path, files: &dyn Files, asks: &Asks) -> (Self, Option<Checkout>) {
        let root = Root::Repository(checkout.to_owned());
        let (place, checkout) = root.stands(files, asks).unzip();
        (Self { root, place }, checkout.flatten())
    }

    /// Whether the two may be one: repositories of one spelling, or whose paths were one as they were asked
    /// last.
    fn may_be(&self, other: &Self) -> bool {
        let one_path =
            || self.root.in_repository() && other.root.in_repository() && self.place == other.place;
        self.root == other.root || one_path()
    }

    /// The first of `like` that is this root: by its spelling, or by its path, which is asked for now.
    fn first_of(&self, like: Vec<Root>, files: &dyn Files, asks: &Asks) -> Option<Root> {
        let is_it = |root: &Root| *root == self.root || root.place(files, asks) == self.place;
        like.into_iter().find(is_it)
    }
}

impl Registry {
    /// A registry of these kinds over the home, with nothing loaded yet.
    pub fn new(kinds: Kinds, home: &Path) -> Self {
        let shipped = Arc::new(scan::Shipped::of(&kinds));
        Self {
            kinds,
            // The load asks for its path.
            roots: vec![Listed {
                root: Root::Home(home.to_owned()),
                place: Some(home.to_owned()),
            }],
            current: Arc::new(Snapshot::default()),
            scans: 0,
            next: Timestamp::MIN,
            shipped,
            // The default home lies in the person's folder.
            whose: Whose::at_home(home, None),
        }
    }

    /// The registry for the person whose folder is `person`, where it is known. Without this, it is
    /// the folder above the home where that is named as the default one is. A link in that folder
    /// is the person's own, also where they keep it as a repository ([`Whose`]).
    #[must_use]
    pub fn of_the_person(mut self, person: Option<PathBuf>) -> Self {
        if person.is_some() {
            self.whose = Whose::of(person);
        }
        self
    }

    /// Whose the links on the way to a checkout of this registry are. Whoever asks for one by its
    /// path asks by this, without the lock of the registry, so that one checkout is judged by one
    /// rule.
    pub fn whose(&self) -> Whose {
        self.whose.clone()
    }

    fn asks(&self) -> Asks {
        Asks::ByItsWay(self.whose.clone())
    }

    /// Loads every root, and sets the first scan [`crate::version::SCAN_EVERY_MS`] after `at`.
    pub fn load(&mut self, files: &dyn Files, at: Timestamp) -> Arc<Snapshot> {
        let (snapshot, places) = scan::refresh(
            &self.kinds,
            &self.asked_for(),
            &self.shipped,
            &Snapshot::default(),
            (files, &self.asks()),
            true,
        );
        self.current = Arc::new(snapshot);
        self.keep(places);
        self.scans = 0;
        self.next = after_a_scan(at);
        self.current()
    }

    /// The roots, in the order in which they were added.
    fn asked_for(&self) -> Vec<load::Known> {
        let known = self.roots.iter();
        known
            .map(|known| (known.root.clone(), known.place.is_some()))
            .collect()
    }

    /// Keeps the canonical paths of the first roots, in their order, as a scan asked for them.
    fn keep(&mut self, places: Vec<Option<PathBuf>>) {
        for (known, place) in self.roots.iter_mut().zip(places) {
            known.place = place;
        }
    }

    /// The definitions as they stand: what a run that starts now takes and keeps.
    pub fn current(&self) -> Arc<Snapshot> {
        Arc::clone(&self.current)
    }

    /// Adds the `.hive/` folder of a repository as a root and loads it, where it is not a root
    /// already. The daemon calls this when a session starts in a folder below a checkout that
    /// `crate::file::repository_of` found, before the run is filed. Only the `.hive/` folder of the
    /// checkout is listed and read: the files of the other roots are taken over from the snapshot
    /// as it stands, and a change of theirs is the next scan's. A checkout is one root however it
    /// is spelt (the module doc, A checkout added in two phases), and keeps the spelling it was first
    /// given. The registry is loaded first ([`Registry::load`]): on a registry never loaded, the snapshot holds the checkout alone,
    /// and neither the home nor the shipped files until the next scan.
    pub fn add_repository(&mut self, checkout: &Path, files: &dyn Files) -> Arc<Snapshot> {
        let asks = self.asks();
        let (new, within) = Listed::asked(checkout, files, &asks);
        if (new.first_of(self.like(0, &new), files, &asks)).is_some() {
            return self.current();
        }
        let alone = within.map(|within| scan::alone(&self.kinds, &new.root, &within, files));
        self.end_add([(new, alone)].into_iter());
        self.current()
    }

    /// The roots past the first `checked` that have the spelling of the checkout `new`, or had its
    /// path when they were asked last, in the order of the roots. One of its spelling among the
    /// first `checked` is there only where it was no root as they were checked. Nothing here works
    /// on the file system.
    fn like(&self, checked: usize, new: &Listed) -> Vec<Root> {
        let known = self.roots.iter().enumerate();
        let known = known.filter(|(_, known)| known.place.is_some());
        known
            .filter(|(at, known)| match *at < checked {
                true => known.root == new.root,
                false => known.may_be(new),
            })
            .map(|(_, known)| known.root.clone())
            .collect()
    }

    /// Adds a checkout as [`Registry::add_repository`] does, to the registry behind the lock
    /// `registry`, in two phases (the module doc, A checkout added in two phases): the lock is held
    /// to check the roots, and to check the roots added since and swap in the snapshot, and for no
    /// work on the file system. What it asks of the file system does not grow with the roots.
    pub fn add_repository_shared(
        registry: &Mutex<Self>,
        checkout: &Path,
        files: &dyn Files,
    ) -> Added {
        match Self::read_repository(registry, checkout, files) {
            ReadCheckout::Root(added) => added,
            ReadCheckout::New(read) => Self::add_read(registry, vec![*read], files).remove(0),
        }
    }

    /// The first phase of [`Registry::add_repository_shared`]: the checkout, checked against the roots and
    /// read. A caller that adds many reads each by itself, so that one that does not answer holds up no
    /// other, and adds those that were read together ([`Registry::add_read`]).
    pub fn read_repository(
        registry: &Mutex<Self>,
        checkout: &Path,
        files: &dyn Files,
    ) -> ReadCheckout {
        let asks = locked(registry).asks();
        let (new, within) = Listed::asked(checkout, files, &asks);
        let (like, checked, kinds) = {
            let held = locked(registry);
            (held.like(0, &new), held.roots.len(), held.kinds.clone())
        };
        if let Some(root) = new.first_of(like, files, &asks) {
            return ReadCheckout::Root(Added {
                snapshot: locked(registry).current(),
                new: false,
                root,
            });
        }
        let alone = within.map(|within| scan::alone(&kinds, &new.root, &within, files));
        ReadCheckout::New(Box::new(CheckoutRead {
            new,
            alone,
            checked,
        }))
    }

    /// The second phase of [`Registry::add_repository_shared`], for all that were read: one snapshot is made
    /// with the files of all of them, however many they are. It says of each what became of it, in their
    /// order.
    pub fn add_read(
        registry: &Mutex<Self>,
        read: Vec<CheckoutRead>,
        files: &dyn Files,
    ) -> Vec<Added> {
        let mut added: BTreeMap<usize, Added> = BTreeMap::new();
        let asks = locked(registry).asks();
        let mut left: Vec<(usize, CheckoutRead)> = read.into_iter().enumerate().collect();
        while !left.is_empty() {
            let (mut new, mut like) = (Vec::new(), Vec::new());
            let mut held = locked(registry);
            for (at, mut one) in std::mem::take(&mut left) {
                // The roots of a registry only grow, so the ones added since are those past the ones that
                // were checked. Of two spellings among those that were read, the second is held against the
                // first once that is a root.
                let since = held.like(one.checked, &one.new);
                one.checked = held.roots.len();
                let twice = (new.iter())
                    .any(|(_, other): &(usize, CheckoutRead)| other.new.may_be(&one.new));
                if since.is_empty() && !twice {
                    new.push((at, one));
                } else {
                    like.push((at, one, since));
                }
            }
            let named: Vec<(usize, Root, bool)> = (new.iter())
                .map(|(at, one)| (*at, one.new.root.clone(), one.alone.is_some()))
                .collect();
            held.end_add(new.into_iter().map(|(_, one)| (one.new, one.alone)));
            let snapshot = held.current();
            drop(held);
            let is = |root: Root, new: bool| Added {
                snapshot: Arc::clone(&snapshot),
                new,
                root,
            };
            let named = named.into_iter();
            added.extend(named.map(|(at, root, stands)| (at, is(root, stands))));
            for (at, one, since) in like {
                if let Some(root) = one.new.first_of(since, files, &asks) {
                    added.insert(at, is(root, false));
                } else {
                    left.push((at, one));
                }
            }
        }
        added.into_values().collect()
    }

    /// The repositories that are roots. One in whose place a link of a repository stands is none
    /// (the module doc, A checkout behind a link).
    pub fn repositories(&self) -> Vec<PathBuf> {
        self.roots
            .iter()
            .filter(|known| known.place.is_some())
            .filter_map(|known| match &known.root {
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
        let scanned = self.begin_scan(at).read(files);
        self.end_scan(scanned)
    }

    /// Scans every root at `at` as [`Registry::scan`] does, of the registry behind the lock
    /// `registry`, in two phases (the module doc, A scan in two phases): the lock is held to take
    /// what the scan reads against, and to check and swap the snapshot, and for no work on the file
    /// system. `None` also where the scan was dropped, as another snapshot stood by its end or
    /// another scan was counted since it began.
    pub fn scan_shared(
        registry: &Mutex<Self>,
        files: &dyn Files,
        at: Timestamp,
    ) -> Option<Changed> {
        let scan = locked(registry).begin_scan(at);
        let scanned = scan.read(files);
        locked(registry).end_scan(scanned)
    }

    /// What a scan at `at` reads against, with the next scan set
    /// [`crate::version::SCAN_EVERY_MS`] after `at`. It reads every file where it is the
    /// [`crate::version::VERIFY_EVERY`]th scan that the registry took.
    fn begin_scan(&mut self, at: Timestamp) -> Scan {
        self.next = after_a_scan(at);
        Scan {
            kinds: self.kinds.clone(),
            roots: self.asked_for(),
            asks: self.asks(),
            shipped: Arc::clone(&self.shipped),
            before: self.current(),
            counted: self.scans,
            every: self.scans.saturating_add(1).is_multiple_of(VERIFY_EVERY),
        }
    }

    /// Takes a scan whose files were read: where the snapshot that it read against still stands
    /// and no other scan was counted since it began, the scan is counted and its snapshot swapped
    /// in as it found, and where another snapshot stands or another scan was counted, the scan is
    /// dropped and not counted (the module doc, A scan in two phases).
    fn end_scan(&mut self, scanned: Scanned) -> Option<Changed> {
        let Scanned {
            before,
            counted,
            after,
            places,
            found,
        } = scanned;
        if self.scans != counted {
            return None;
        }
        if !Arc::ptr_eq(&before, &self.current) {
            // A checkout that was added since changes nothing of where the roots before it lie.
            // Which of them are roots goes by the snapshot that stands.
            for (known, place) in self.roots.iter_mut().zip(places) {
                if known.place.is_some() && place.is_some() {
                    known.place = place;
                }
            }
            return None;
        }
        self.keep(places);
        self.scans = self.scans.saturating_add(1);
        match found {
            Found::Nothing => None,
            Found::Stamps => {
                self.current = Arc::new(after);
                None
            }
            Found::Changes(files) => {
                self.current = Arc::new(after);
                Some(Changed {
                    snapshot: self.current(),
                    files,
                })
            }
        }
    }

    /// Makes checkouts whose files were read, and which are none of the roots, roots, and swaps in
    /// the snapshot that stands with their files (the module doc, A checkout added in two phases).
    /// One without files stands behind a link of a repository: it is known from now on, and no root
    /// until that is gone.
    fn end_add(&mut self, new: impl Iterator<Item = (Listed, Option<scan::Alone>)>) {
        let mut roots = Vec::new();
        for (listed, alone) in new {
            roots.extend(alone.map(|alone| (listed.root.clone(), alone)));
            // One that was known and no root keeps its place in the order.
            let mut behind = (self.roots.iter_mut()).filter(|known| known.place.is_none());
            match behind.find(|known| known.root == listed.root) {
                Some(known) => *known = listed,
                None => self.roots.push(listed),
            }
        }
        if !roots.is_empty() {
            let snapshot = scan::with_roots(&self.kinds, &self.current, roots.into_iter());
            self.current = Arc::new(snapshot);
        }
    }
}

/// The registry behind its lock. A scan or a checkout that panicked leaves the registry as it
/// stood, which a snapshot never changes, so the lock is taken whatever happened then.
fn locked(registry: &Mutex<Registry>) -> MutexGuard<'_, Registry> {
    registry.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A scan between the lock and its first phase: what it reads the roots against, taken from the
/// registry, of which it borrows nothing, so that its files are read outside the lock.
struct Scan {
    kinds: Kinds,
    roots: Vec<load::Known>,
    asks: Asks,
    shipped: Arc<scan::Shipped>,
    /// The snapshot that stood when the scan began.
    before: Arc<Snapshot>,
    /// How many scans the registry had counted when the scan began.
    counted: u64,
    /// Whether every file is read, whatever its stamp says.
    every: bool,
}

/// A scan whose files were read: the snapshot that it read against, the count of scans that it
/// began at, the snapshot that it made, the canonical path of each root that it read, in their order,
/// and what it found between the two snapshots.
struct Scanned {
    before: Arc<Snapshot>,
    counted: u64,
    after: Snapshot,
    places: Vec<Option<PathBuf>>,
    found: Found,
}

/// What a scan found against the snapshot that it read against.
enum Found {
    /// Nothing: the snapshot stands as it is.
    Nothing,
    /// Nothing that a snapshot says, but stamps that moved, or a checkout that is a worktree since: the
    /// new snapshot keeps them, and nothing is said.
    Stamps,
    /// A version that changed, appeared or went, or a problem or a root that did, with each file
    /// whose version did.
    Changes(Vec<FileChange>),
}

impl Scan {
    /// The first phase of a scan: every root listed, each file stamped, the files that are due
    /// read, and the snapshot made and compared with the one that it read against.
    fn read(self, files: &dyn Files) -> Scanned {
        let (after, places) = scan::refresh(
            &self.kinds,
            &self.roots,
            &self.shipped,
            &self.before,
            (files, &self.asks),
            self.every,
        );
        let changed = scan::changes(&self.before, &after);
        let same = changed.is_empty()
            && after.problems == self.before.problems
            && after.roots == self.before.roots;
        let found = if !same {
            Found::Changes(changed)
        } else if after.files.len() != self.before.files.len()
            || after.checkouts != self.before.checkouts
            || after
                .files
                .iter()
                .zip(&self.before.files)
                .any(|(now, then)| !Arc::ptr_eq(now, then))
        {
            Found::Stamps
        } else {
            Found::Nothing
        };
        Scanned {
            before: self.before,
            counted: self.counted,
            after,
            places,
            found,
        }
    }
}

/// The time of the scan after one at `at`.
fn after_a_scan(at: Timestamp) -> Timestamp {
    Duration::from_millis(SCAN_EVERY_MS)
        .ok()
        .and_then(|every| at.checked_add(every))
        .unwrap_or(Timestamp::MAX)
}
