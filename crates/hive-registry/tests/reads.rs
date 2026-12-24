//! What a scan reads and parses (`hive_registry::registry`, A file that a scan passes over), by count
//! and by no time: nothing of a file at rest, each write twice and parsed once, and no write lost that
//! came within the grain of the clock of the file system. The files lie in memory, and the kind of the
//! tests counts what it makes a definition of.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::time::Timestamp;
use hive_registry::file::{Files, Item, MOST_BYTES, Memory, Root, Scope, Stamp};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern};
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::{ReadCheckout, Registry, Snapshot};
use hive_registry::version::VERIFY_EVERY;
use schemars::JsonSchema;
use serde::Deserialize;

/// Where the rule is stated.
const RULE: &str = "A file that a scan passes over, in crates/hive-registry/src/registry/mod.rs";

/// How many files a test holds at rest.
const MANY: usize = 40;

/// A note, `notes/*.toml` in the home, which counts how many it makes.
struct NoteKind(Arc<AtomicUsize>);

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoteFields {
    title: String,
}

impl Kind for NoteKind {
    type Fields = NoteFields;
    type Definition = String;
    const NAME: &'static str = "note";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: &[Pattern {
                scope: Scope::Installation,
                glob: "notes/*.toml",
            }],
        }
    }

    fn make(&self, fields: NoteFields, _: &FileOf<'_>) -> Result<String, Vec<Problem>> {
        self.0.fetch_add(1, Relaxed);
        Ok(fields.title)
    }
}

/// A kind of which no file stands, which counts the snapshots that are made: each runs its checks across
/// files once.
struct SnapshotKind(Arc<AtomicUsize>);

impl Kind for SnapshotKind {
    type Fields = NoteFields;
    type Definition = ();
    const NAME: &'static str = "snapshot";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: &[Pattern {
                scope: Scope::Installation,
                glob: "snapshots/*.toml",
            }],
        }
    }

    fn make(&self, _: NoteFields, _: &FileOf<'_>) -> Result<(), Vec<Problem>> {
        Ok(())
    }

    fn check(&self, _: &Snapshot, _: &mut Vec<Problem>) {
        self.0.fetch_add(1, Relaxed);
    }
}

/// Files in memory that count what is read, with links between their folders.
#[derive(Default)]
struct Counted {
    memory: Memory,
    /// The folder that each link leads to.
    links: Mutex<BTreeMap<PathBuf, PathBuf>>,
    read: AtomicUsize,
    canonical: AtomicUsize,
}

impl Counted {
    /// Makes a link, or lets one that is there lead elsewhere.
    fn link(&self, link: &Path, to: &Path) {
        let mut links = self.links.lock().unwrap_or_else(PoisonError::into_inner);
        links.insert(link.to_owned(), to.to_owned());
    }

    /// The path behind the link that it goes through.
    fn behind(&self, path: &Path) -> PathBuf {
        let links = self.links.lock().unwrap_or_else(PoisonError::into_inner);
        let mut through = links.iter().filter_map(|(link, to)| {
            let below = path.strip_prefix(link).ok()?;
            Some(below.iter().fold(to.clone(), |path, name| path.join(name)))
        });
        through.next().unwrap_or_else(|| path.to_owned())
    }

    /// How often a canonical path was asked for since this was asked last.
    fn asked(&self) -> usize {
        self.canonical.swap(0, Relaxed)
    }
}

impl Files for Counted {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.memory.items(&self.behind(folder))
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.memory.stamp(&self.behind(file))
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.read.fetch_add(1, Relaxed);
        self.memory.read(&self.behind(file))
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.canonical.fetch_add(1, Relaxed);
        self.memory.canonical(&self.behind(path))
    }
}

/// A registry over a home of notes, with what it read and parsed.
struct Watched {
    files: Counted,
    made: Arc<AtomicUsize>,
    registry: Registry,
}

impl Watched {
    /// A registry that loaded `count` notes, `plan-0` and so on, and nothing counted yet.
    fn new(count: usize) -> Self {
        let made = Arc::new(AtomicUsize::new(0));
        let kinds = Kinds::new().with(NoteKind(Arc::clone(&made)));
        let mut watched = Self {
            files: Counted::default(),
            made,
            registry: Registry::new(kinds, Path::new("home")),
        };
        for note in 0..count {
            watched.write(note, "title = \"one\"\n");
        }
        watched.registry.load(&watched.files, Timestamp::MIN);
        assert_eq!(
            watched.counted(),
            (count, count),
            "a load reads each file once"
        );
        watched
    }

    fn note(number: usize) -> PathBuf {
        Path::new("home")
            .join("notes")
            .join(format!("plan-{number}.toml"))
    }

    fn write(&self, number: usize, text: &str) {
        self.files
            .memory
            .write(&Self::note(number), text.as_bytes());
    }

    /// Writes a note of the length that it has within the grain of the clock.
    fn write_within_the_grain(&self, number: usize, text: &str) {
        let (file, files) = (Self::note(number), &self.files.memory);
        let stamp = files.stamp(&file).unwrap_or_else(|error| panic!("{error}"));
        files.write_keeping_stamp(&file, text.as_bytes());
        let after = files.stamp(&file).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(stamp, after, "the stamp shows nothing of the write");
    }

    /// How many files were read, and how many texts parsed, since this was asked last.
    fn counted(&self) -> (usize, usize) {
        (self.files.read.swap(0, Relaxed), self.made.swap(0, Relaxed))
    }

    /// Scans once: whether anything changed, with how many files were read and parsed.
    fn scan(&mut self) -> (bool, (usize, usize)) {
        let changed = self.registry.scan(&self.files, Timestamp::MIN);
        (changed.is_some(), self.counted())
    }

    fn title(&self, number: usize) -> String {
        let snapshot = self.registry.current();
        let all = snapshot.all::<NoteKind>();
        let path = format!("notes/plan-{number}.toml");
        let mut of_it = all.iter().filter(|one| one.path.as_str() == path);
        let one = of_it.next().map(|one| one.definition.clone());
        one.unwrap_or_else(|| panic!("the note {number}"))
    }
}

#[test]
fn a_scan_at_rest_reads_nothing_and_the_full_reading_parses_nothing() {
    let mut watched = Watched::new(MANY);
    let loaded = watched.registry.current();
    for scan in 1..=2 * VERIFY_EVERY {
        // The first scan reads each file once more, and every thirtieth is the full reading.
        let reads = if scan == 1 || scan % VERIFY_EVERY == 0 {
            MANY
        } else {
            0
        };
        assert_eq!(watched.scan(), (false, (reads, 0)), "scan {scan}: {RULE}");
    }
    assert!(Arc::ptr_eq(&loaded, &watched.registry.current()));
}

/// What a scan asks of the folders of its roots grows with their number, and not with its square.
#[test]
fn a_scan_asks_each_checkout_for_its_folder_a_few_times() {
    let mut watched = Watched::new(0);
    for number in 0..MANY {
        let checkout = Path::new("work").join(format!("shop-{number}"));
        let file = checkout.join(".hive").join("project.toml");
        watched.files.memory.write(&file, b"");
        watched.registry.add_repository(&checkout, &watched.files);
    }
    assert_eq!(watched.registry.repositories().len(), MANY);
    watched.files.canonical.swap(0, Relaxed);
    watched.scan();
    let asked = watched.files.canonical.swap(0, Relaxed);
    assert!(
        (MANY..=4 * MANY).contains(&asked),
        "{asked} questions for {MANY} checkouts"
    );
}

/// Where the rule of the checkouts that are added is stated.
const ADDED: &str = "A checkout added in two phases, in crates/hive-registry/src/registry/mod.rs";

/// The folder of a checkout.
fn checkout(name: &str) -> PathBuf {
    Path::new("work").join(name)
}

/// Writes the files of a checkout.
fn write_checkout(files: &Counted, folder: &Path) {
    let file = folder.join(".hive").join("project.toml");
    files.memory.write(&file, b"");
}

/// A registry with so many checkouts for its roots, each asked for by the load or by its add.
fn with_checkouts(count: usize) -> (Counted, Mutex<Registry>) {
    with_checkouts_and(Kinds::new(), count)
}

/// The same with files of these kinds.
fn with_checkouts_and(kinds: Kinds, count: usize) -> (Counted, Mutex<Registry>) {
    let files = Counted::default();
    let mut registry = Registry::new(kinds, Path::new("home"));
    registry.load(&files, Timestamp::MIN);
    for number in 0..count {
        let folder = checkout(&format!("shop-{number}"));
        write_checkout(&files, &folder);
        registry.add_repository(&folder, &files);
    }
    files.asked();
    (files, Mutex::new(registry))
}

/// Whether an add makes a root of the folder.
fn is_new(registry: &Mutex<Registry>, files: &dyn Files, folder: &Path) -> bool {
    Registry::add_repository_shared(registry, folder, files).new
}

/// The checkouts of a registry.
fn checkouts(registry: &Mutex<Registry>) -> Vec<PathBuf> {
    let registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
    registry.repositories()
}

/// A session waits for the add of its checkout, and every hook of the daemon behind it. So the add
/// asks the file system for its own checkout, and for no other root.
#[test]
fn an_added_checkout_asks_as_much_among_many_roots_as_alone() {
    let asks = |count: usize| {
        let (files, registry) = with_checkouts(count);
        let (one, two) = (checkout("new"), checkout("newer"));
        write_checkout(&files, &one);
        write_checkout(&files, &two);
        assert!(is_new(&registry, &files, &one), "{ADDED}");
        let shared = files.asked();
        assert!(!is_new(&registry, &files, &one), "{ADDED}");
        let again = files.asked();
        // A root under another spelling is asked for once more, and no other root is.
        let link = checkout("link");
        files.link(&link, &one);
        assert!(!is_new(&registry, &files, &link), "{ADDED}");
        let respelt = files.asked();
        let mut registry = registry
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        registry.add_repository(&two, &files);
        let owned = files.asked();
        registry.add_repository(&link, &files);
        assert_eq!(registry.repositories().len(), count + 2, "{ADDED}");
        [shared, again, respelt, owned, files.asked()]
    };
    let alone = asks(0);
    assert_eq!(alone[1..3], [1, 2], "{ADDED}");
    assert_eq!(alone[0], alone[3], "both forms ask the same: {ADDED}");
    assert_eq!(alone[2], alone[4], "both forms ask the same: {ADDED}");
    for count in [3, 40, 300] {
        assert_eq!(asks(count), alone, "{count} checkouts: {ADDED}");
    }
}

/// A folder that was moved, with a link in its old place: from the next scan on, the checkout in the
/// new place is the root that it was in the old one.
#[test]
fn a_checkout_that_was_moved_behind_a_link_is_one_root_from_the_next_scan_on() {
    let (files, registry) = with_checkouts(3);
    let (old, new) = (checkout("shop-1"), checkout("moved"));
    let roots = checkouts(&registry);
    write_checkout(&files, &new);
    files.link(&old, &new);
    Registry::scan_shared(&registry, &files, Timestamp::MIN);
    assert!(!is_new(&registry, &files, &new), "{ADDED}");
    assert_eq!(checkouts(&registry), roots, "{ADDED}");
}

/// A link that leads elsewhere, as a junction that was made again: the checkout that it led to is a root
/// of its own at once, and the one that it leads to is the root of the link from the next scan on.
#[test]
fn a_link_that_leads_elsewhere_is_the_root_of_the_checkout_that_it_leads_to() {
    for (scanned, shared) in [(false, true), (true, true), (false, false), (true, false)] {
        let (files, registry) = with_checkouts(0);
        let (one, two, link) = (checkout("one"), checkout("two"), checkout("link"));
        write_checkout(&files, &one);
        write_checkout(&files, &two);
        files.link(&link, &one);
        assert!(is_new(&registry, &files, &link));
        assert!(!is_new(&registry, &files, &one), "{ADDED}");
        files.link(&link, &two);
        if scanned {
            Registry::scan_shared(&registry, &files, Timestamp::MIN);
            assert!(!is_new(&registry, &files, &two), "{ADDED}");
        }
        if shared {
            assert!(is_new(&registry, &files, &one), "{scanned}: {ADDED}");
        } else {
            let mut registry = registry.lock().unwrap_or_else(PoisonError::into_inner);
            registry.add_repository(&one, &files);
        }
        let of_both = [link, one];
        assert_eq!(
            checkouts(&registry),
            of_both,
            "{scanned}, {shared}: {ADDED}"
        );
    }
}

/// An add says under which spelling the checkout is a root, which is the one that the snapshot names, also
/// where two roots became one since.
#[test]
fn an_add_says_under_which_spelling_the_checkout_is_a_root() {
    let (files, registry) = with_checkouts(2);
    let (one, two, link) = (checkout("one"), checkout("two"), checkout("link"));
    write_checkout(&files, &one);
    write_checkout(&files, &two);
    files.link(&link, &one);
    let named = |folder: &Path, is: &Path| {
        let added = Registry::add_repository_shared(&registry, folder, &files);
        assert_eq!(added.root, Root::Repository(is.to_owned()), "{ADDED}");
        assert!(added.snapshot.roots().contains(&added.root), "{ADDED}");
    };
    named(&link, &link);
    named(&one, &link);
    named(&two, &two);
    files.link(&link, &two);
    named(&two, &two);
    Registry::scan_shared(&registry, &files, Timestamp::MIN);
    named(&two, &link);
    named(&link, &link);
}

/// Checkouts that were read one by one are added together with one snapshot, which holds the files of all.
/// One that became a root meanwhile, and a second spelling among them, are no root of their own.
#[test]
fn checkouts_that_were_read_are_added_with_one_snapshot() {
    let made = Arc::new(AtomicUsize::new(0));
    let kinds = Kinds::new().with(SnapshotKind(Arc::clone(&made)));
    let (files, registry) = with_checkouts_and(kinds, 2);
    let folders: Vec<PathBuf> = (0..4)
        .map(|number| checkout(&format!("new-{number}")))
        .collect();
    for folder in &folders {
        write_checkout(&files, folder);
    }
    let (link, other) = (checkout("link"), checkout("other"));
    files.link(&link, &folders[0]);
    files.link(&other, &folders[3]);
    let read = |folder: &PathBuf| match Registry::read_repository(&registry, folder, &files) {
        ReadCheckout::New(read) => *read,
        ReadCheckout::Root(added) => panic!("{added:?}: {ADDED}"),
    };
    let all: Vec<&PathBuf> = folders.iter().chain([&link]).collect();
    let all_read = all.into_iter().map(read).collect();
    assert!(is_new(&registry, &files, &other), "{ADDED}");
    let before = checkouts(&registry);
    made.store(0, Relaxed);
    let added = Registry::add_read(&registry, all_read, &files);
    assert_eq!(made.load(Relaxed), 1, "one snapshot for all: {ADDED}");
    let is: Vec<(Root, bool)> = (added.iter())
        .map(|one| (one.root.clone(), one.new))
        .collect();
    let root = |folder: &PathBuf| Root::Repository(folder.clone());
    let expected = [
        (root(&folders[0]), true),
        (root(&folders[1]), true),
        (root(&folders[2]), true),
        (root(&other), false),
        (root(&folders[0]), false),
    ];
    assert_eq!(is, expected, "{ADDED}");
    assert_eq!(checkouts(&registry), [&before[..], &folders[..3]].concat());
    let stands = registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .current();
    for one in &added {
        assert!(Arc::ptr_eq(&one.snapshot, &stands), "one snapshot: {ADDED}");
    }
    // It is the one that a scan of every root makes.
    let scanned = Registry::scan_shared(&registry, &files, Timestamp::MIN);
    assert!(scanned.is_none(), "{scanned:?}: {ADDED}");
    assert!(matches!(
        Registry::read_repository(&registry, &link, &files),
        ReadCheckout::Root(added) if added.root == root(&folders[0])
    ));
    assert!(Registry::add_read(&registry, Vec::new(), &files).is_empty());
}

/// A load asks for the path of each root that was added before it.
#[test]
fn a_load_asks_for_the_checkouts_that_were_added_before_it() {
    let files = Counted::default();
    let (one, two, link) = (checkout("one"), checkout("two"), checkout("link"));
    write_checkout(&files, &one);
    write_checkout(&files, &two);
    files.link(&link, &one);
    let mut registry = Registry::new(Kinds::new(), Path::new("home"));
    registry.add_repository(&link, &files);
    files.link(&link, &two);
    registry.load(&files, Timestamp::MIN);
    registry.add_repository(&two, &files);
    assert_eq!(registry.repositories(), [link], "{ADDED}");
}

/// Files of which the first listing adds a checkout to the registry, as a session that starts while a
/// scan reads.
struct Meanwhile<'a> {
    files: &'a Counted,
    registry: &'a Mutex<Registry>,
    checkout: PathBuf,
    added: AtomicBool,
}

impl Files for Meanwhile<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        if !self.added.swap(true, Relaxed) {
            assert!(is_new(self.registry, self.files, &self.checkout));
        }
        self.files.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.files.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.files.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.files.canonical(path)
    }
}

/// A scan is dropped where a checkout was added while it read. What it asked of the roots is kept all
/// the same, so that sessions which start one after the other leave no path as it was long ago.
#[test]
fn a_scan_that_is_dropped_for_an_added_checkout_keeps_the_paths_that_it_asked_for() {
    let (files, registry) = with_checkouts(3);
    let (old, new, added) = (checkout("shop-1"), checkout("moved"), checkout("new"));
    for folder in [&new, &added] {
        write_checkout(&files, folder);
    }
    files.link(&old, &new);
    let meanwhile = Meanwhile {
        files: &files,
        registry: &registry,
        checkout: added.clone(),
        added: AtomicBool::new(false),
    };
    let scanned = Registry::scan_shared(&registry, &meanwhile, Timestamp::MIN);
    assert!(scanned.is_none(), "the scan is dropped");
    assert!(checkouts(&registry).contains(&added));
    assert!(!is_new(&registry, &files, &new), "{ADDED}");
}

#[test]
fn a_write_is_read_twice_and_parsed_once() {
    let mut watched = Watched::new(MANY);
    watched.scan();
    watched.write(3, "title = \"two\"\n");
    assert_eq!(watched.scan(), (true, (1, 1)), "{RULE}");
    assert_eq!(watched.title(3), "two");
    assert_eq!(watched.scan(), (false, (1, 0)), "{RULE}");
    assert_eq!(watched.scan(), (false, (0, 0)), "{RULE}");

    // The same text with a new time is read twice too, and never parsed.
    watched.write(3, "title = \"two\"\n");
    assert_eq!(watched.scan(), (false, (1, 0)), "{RULE}");
    assert_eq!(watched.scan(), (false, (1, 0)), "{RULE}");
    assert_eq!(watched.scan(), (false, (0, 0)), "{RULE}");
}

#[test]
fn a_write_within_the_grain_of_the_clock_is_found_by_the_next_scan() {
    let mut watched = Watched::new(2);
    // After the load, and after a scan that saw a write.
    watched.write_within_the_grain(0, "title = \"two\"\n");
    assert_eq!(watched.scan(), (true, (2, 1)), "{RULE}");
    assert_eq!(watched.title(0), "two");
    watched.write(1, "title = \"two\"\n");
    assert_eq!(watched.scan(), (true, (2, 1)), "{RULE}");
    watched.write_within_the_grain(1, "title = \"six\"\n");
    assert_eq!(watched.scan(), (true, (1, 1)), "{RULE}");
    assert_eq!(watched.title(1), "six");
}

/// A text that does not load has its stamp believed as any other: it is not read at each scan.
#[test]
fn a_file_that_does_not_load_is_not_read_at_each_scan() {
    let too_long = usize::try_from(MOST_BYTES).unwrap_or(usize::MAX) + 1;
    for (bytes, code) in [
        (b"title = \n".to_vec(), Code::Syntax),
        (b"title = \"\xff\"\n".to_vec(), Code::NotText),
        (vec![b' '; too_long], Code::TooLarge),
    ] {
        let mut watched = Watched::new(1);
        watched.files.memory.write(&Watched::note(0), &bytes);
        assert_eq!(watched.scan(), (true, (1, 0)), "{code:?}: {RULE}");
        let snapshot = watched.registry.current();
        let codes: Vec<Code> = snapshot.problems().iter().map(|one| one.code).collect();
        assert_eq!(codes, [code]);
        assert_eq!(watched.title(0), "one", "the last good definition");
        assert_eq!(watched.scan(), (false, (1, 0)), "{code:?}: {RULE}");
        assert_eq!(watched.scan(), (false, (0, 0)), "{code:?}: {RULE}");
    }
}

/// A file that broke and was put right within the grain has no problem any more, though its version is
/// the one that it had.
#[test]
fn a_file_put_right_within_the_grain_has_no_problem() {
    let mut watched = Watched::new(1);
    watched.scan();
    watched.write(0, "title = 'one\"\n");
    assert_eq!(watched.scan(), (true, (1, 0)));
    assert_eq!(watched.registry.current().problems().len(), 1);
    watched.write_within_the_grain(0, "title = \"one\"\n");
    assert_eq!(watched.scan(), (true, (1, 1)), "{RULE}");
    assert_eq!(watched.registry.current().problems(), &[]);
}
