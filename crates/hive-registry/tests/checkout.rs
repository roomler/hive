//! What the files of one checkout may hold together (layer `integration`; the module doc of
//! `hive_registry::registry`, The files of a checkout together).
//!
//! A hook waits while a checkout is read, and whoever wrote the repository decides how many files it has. So
//! the reading stops at a bound, and each file after it is said by an error that names the bound: it counts as
//! a file that does not load. The files that a pattern names one by one, which hold what a checkout forbids,
//! are read before every other. Which files are left out hangs on their paths alone.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use hive_core::time::Timestamp;
use hive_registry::file::{self, FilePath, Files, Item, MOST_BYTES, Memory, Root, Scope, Stamp};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern};
use hive_registry::kinds::every;
use hive_registry::kinds::project::ProjectKind;
use hive_registry::kinds::role::RoleKind;
use hive_registry::place::MOST_ENTRIES;
use hive_registry::problem::{Code, Problem, Severity};
use hive_registry::registry::{
    CHECKOUT_BYTES, CHECKOUT_ENTRIES, CHECKOUT_FILES, Origin, Registry, Snapshot, load,
};
use schemars::JsonSchema;
use serde::Deserialize;

/// The project file of the checkout of the tests.
const PROJECT: &str = "id = \"019af463-8f9b-7001-8203-040506070809\"\nname = \"app\"\n";

/// Files in memory that count their reads, and list a folder from its last name to its first where the test
/// says so.
#[derive(Default)]
struct Counted {
    memory: Memory,
    reads: AtomicUsize,
    is_reversed: AtomicBool,
}

impl Counted {
    fn write(&self, root: &Root, path: &str, text: &str) {
        let file = below(path).under(&root.folder());
        self.memory.write(&file, text.as_bytes());
    }

    fn remove(&self, root: &Root, path: &str) {
        self.memory.remove(&below(path).under(&root.folder()));
    }

    /// How many files were read since the last question.
    fn read_since(&self) -> usize {
        self.reads.swap(0, Ordering::Relaxed)
    }
}

impl Files for Counted {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let mut items = self.memory.items(folder)?;
        if self.is_reversed.load(Ordering::Relaxed) {
            items.reverse();
        }
        Ok(items)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.memory.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.memory.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.memory.canonical(path)
    }
}

/// The checkout of the tests.
fn app() -> Root {
    Root::Repository(PathBuf::from("app"))
}

/// The home of the tests.
fn home() -> Root {
    Root::Home(PathBuf::from("home"))
}

/// The path of a file below its root, from the text of a path.
fn below(path: &str) -> FilePath {
    FilePath::new(path).unwrap_or_else(|| panic!("a path: {path}"))
}

/// The path of the nth role of a root, in the order of the paths.
fn role(n: usize) -> String {
    format!("roles/r{n:04}.md")
}

/// A role that needs so many skills, with a body of so many bytes.
fn text(skills: usize, body: usize) -> String {
    let skills: Vec<String> = (0..skills).map(|n| format!("s{n}")).collect();
    format!(
        "---\nskills: [{}]\n---\n{}\n",
        skills.join(","),
        "b".repeat(body)
    )
}

/// The files that a snapshot has a definition of, of the kind of the roles.
fn roles(snapshot: &Snapshot) -> Vec<String> {
    let all = snapshot.all::<RoleKind>();
    all.iter()
        .map(|role| role.path.as_str().to_owned())
        .collect()
}

/// The problems of one file of a root.
fn of_file(snapshot: &Snapshot, root: &Root, path: &str) -> Vec<Problem> {
    let shown = below(path).under(&root.folder()).display().to_string();
    let problems = snapshot.problems().iter();
    problems.filter(|one| one.file == shown).cloned().collect()
}

/// Whether the problems of a file are the one of a file that a bound left out: an error of the file as a
/// whole that names the number.
fn is_left_out(problems: &[Problem], number: usize) -> bool {
    matches!(problems, [one] if one.code == Code::TooLarge
        && one.severity == Severity::Error
        && (one.line, one.column) == (1, 1)
        && one.message.contains("is not read")
        && one.message.contains(&number.to_string()))
}

/// The time of a scan, an hour after the one before.
fn at(scan: i64) -> Timestamp {
    Timestamp::from_unix_millis(scan * 3_600_000).unwrap_or_else(|_| panic!("a time"))
}

/// The texts of roles by the bound that they reach, with how many are read behind a project file, and the
/// number that the bound says.
fn bounds() -> [(String, usize, usize); 6] {
    let long = text(1, 250_000);
    let of_bytes = CHECKOUT_BYTES.div_ceil(long.len());
    // A role holds its skills and the key of them. The entries of the project file make up for what the last
    // one lacks.
    let of_entries = CHECKOUT_ENTRIES / MOST_ENTRIES;
    let full = text(MOST_ENTRIES - 1, 1);
    // One that does not load took as long, whatever it is refused for.
    let refused = full.replace("skills", "nothing");
    let broken = full.replace("[s0,", "[nothing,").replace(']', "");
    let most = usize::try_from(MOST_BYTES).unwrap_or_else(|_| panic!("a length"));
    let too_long = "nothing ".repeat(most / 8 + 1);
    let of_too_long = CHECKOUT_BYTES / most;
    [
        (text(1, 1), CHECKOUT_FILES - 1, CHECKOUT_FILES),
        (long, of_bytes, CHECKOUT_BYTES),
        (full, of_entries, CHECKOUT_ENTRIES),
        (refused, of_entries, CHECKOUT_ENTRIES),
        // Its reader stops before it met the last items, so that one more is read.
        (broken, of_entries + 1, CHECKOUT_ENTRIES),
        (too_long, of_too_long, CHECKOUT_BYTES),
    ]
}

/// The files of a checkout are read up to each of the three bounds, and no more of them is asked of the file
/// system. Each file after that has its error.
#[test]
fn a_checkout_is_read_up_to_a_bound_and_each_file_after_it_is_named() {
    for (text, read, number) in bounds() {
        let files = Counted::default();
        files.write(&app(), "project.toml", PROJECT);
        let written = read + 40;
        for n in 0..written {
            files.write(&app(), &role(n), &text);
        }
        let snapshot = load(&every(), &[app()], &files);
        assert_eq!(files.read_since(), read + 1, "{number}");
        assert_eq!(snapshot.all::<ProjectKind>().len(), 1, "{number}");
        let loads = !text.contains("nothing");
        let expected: Vec<String> = (0..read).filter(|_| loads).map(role).collect();
        assert_eq!(roles(&snapshot), expected, "{number}");
        for n in 0..written {
            let problems = of_file(&snapshot, &app(), &role(n));
            assert_eq!(
                is_left_out(&problems, number),
                n >= read,
                "{n}: {problems:?}"
            );
        }
    }
}

/// The same files are left out of a checkout whose lines end in CR LF as of one whose lines end in LF.
#[test]
fn the_end_of_a_line_has_no_say_in_what_is_left_out() {
    let body = "b\n".repeat(60_000);
    let left_out = |text: &str| {
        let files = Counted::default();
        files.write(&app(), "project.toml", PROJECT);
        for n in 0..50 {
            files.write(&app(), &role(n), text);
        }
        let snapshot = load(&every(), &[app()], &files);
        let is_out = |n: &usize| {
            let problems = of_file(&snapshot, &app(), &role(*n));
            is_left_out(&problems, CHECKOUT_BYTES)
        };
        (0..50).filter(is_out).collect::<Vec<usize>>()
    };
    let text = format!("---\ndescription: one\n---\n{body}");
    let first = CHECKOUT_BYTES.div_ceil(text.len());
    assert_eq!(left_out(&text), Vec::from_iter(first..50));
    assert_eq!(left_out(&text.replace('\n', "\r\n")), left_out(&text));
}

/// The home is the person's own, and no hook waits for it: as many files as a checkout may not hold are read
/// there, also of a project that is kept there.
#[test]
fn the_home_and_its_kept_projects_are_read_whole() {
    let files = Counted::default();
    files.write(&home(), "projects/app/project.toml", PROJECT);
    let most = CHECKOUT_FILES + 10;
    for n in 0..most {
        files.write(&home(), &role(n), &text(1, 1));
        files.write(&home(), &format!("projects/app/{}", role(n)), &text(1, 1));
    }
    let snapshot = load(&every(), &[home()], &files);
    assert_eq!(roles(&snapshot).len(), 2 * most);
    assert_eq!(snapshot.problems(), []);
}

/// Which files are left out does not hang on the order in which the system lists a folder, neither past the
/// bound of a checkout nor past that of the walk.
#[test]
fn the_same_files_are_left_out_whatever_order_a_folder_is_listed_in() {
    let of = |is_reversed: bool, written: usize| {
        let files = Counted::default();
        files.is_reversed.store(is_reversed, Ordering::Relaxed);
        files.write(&app(), "project.toml", PROJECT);
        files.write(&app(), "router.toml", "");
        for n in 0..written {
            files.write(&app(), &role(n), &text(1, 1));
        }
        let snapshot = load(&every(), &[app()], &files);
        (roles(&snapshot), snapshot.problems().to_vec())
    };
    for written in [CHECKOUT_FILES + 40, file::MOST_FILES + 40] {
        let (read, problems) = of(false, written);
        let expected: Vec<String> = (0..CHECKOUT_FILES - 2).map(role).collect();
        assert_eq!(read, expected, "{written}");
        assert_eq!(of(true, written), (read, problems), "{written}");
    }
}

/// A file that a pattern names one by one is read however many files stand beside it, at the top and in a
/// folder whose name comes first.
#[test]
fn a_file_of_a_name_of_its_own_is_never_hidden_by_the_number_of_the_others() {
    let kinds = every();
    let built = kinds.names();
    let patterns = kinds.patterns();
    let of_checkout = patterns.iter().filter(|(kind, pattern)| {
        pattern.scope == Scope::Project && !pattern.glob.contains('*') && built.contains(kind)
    });
    let names: BTreeSet<&str> = of_checkout.map(|(_, pattern)| pattern.glob).collect();
    assert!(names.contains("project.toml") && names.contains("router.toml"));
    let files = Counted::default();
    for name in &names {
        files.write(&app(), name, "nothing = 1\n");
    }
    for n in 0..file::MOST_FILES + 10 {
        files.write(&app(), &format!("a{n}.toml"), "");
        files.write(&app(), &role(n), &text(1, 1));
    }
    let snapshot = load(&every(), &[app()], &files);
    for name in names {
        let problems = of_file(&snapshot, &app(), name);
        let was_read = matches!(problems[..], [ref one] if one.code == Code::UnknownKey);
        assert!(was_read, "{name}: {problems:?}");
    }
}

/// The files that patterns name one by one fit into the bound of a checkout together, so that it never leaves
/// one of them out: what forbids stands in such a file. A kind that is added is held here by its patterns.
#[test]
fn the_files_of_a_name_of_their_own_fit_into_the_bound_together() {
    let patterns = every().patterns();
    let mut names = BTreeSet::new();
    for (kind, pattern) in patterns {
        if pattern.scope != Scope::Project || pattern.glob.contains('*') {
            continue;
        }
        assert!(
            !pattern.glob.contains('/'),
            "{kind}: at the top, where it is read first"
        );
        names.insert(pattern.glob);
    }
    assert!(names.contains("sanitizer.toml"), "{names:?}");
    let longest = usize::try_from(MOST_BYTES).unwrap_or(usize::MAX);
    assert!(names.len() <= CHECKOUT_FILES);
    assert!(
        names.len() * longest <= CHECKOUT_BYTES,
        "{} files",
        names.len()
    );
    assert!(
        names.len() * MOST_ENTRIES <= CHECKOUT_ENTRIES,
        "{} files",
        names.len()
    );
}

/// A stand-in kind whose every file is named one by one and forbids: ten of them, more than the bound of a
/// checkout holds where each is full.
struct ForbidsKind;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ForbidsFields {
    never: Vec<String>,
}

/// What the stand-in kind refuses in a file.
const REFUSED: &str = "refused";

/// The names of the files that forbid, in the order in which they are read.
const FORBIDS: [&str; 10] = [
    "f0.toml", "f1.toml", "f2.toml", "f3.toml", "f4.toml", "f5.toml", "f6.toml", "f7.toml",
    "f8.toml", "f9.toml",
];

impl Kind for ForbidsKind {
    type Fields = ForbidsFields;
    type Definition = Vec<String>;
    const NAME: &'static str = "forbids";

    fn layout(&self) -> Layout {
        const fn named(glob: &'static str) -> Pattern {
            Pattern {
                scope: Scope::Project,
                glob,
            }
        }
        const PATTERNS: &[Pattern] = &[
            named(FORBIDS[0]),
            named(FORBIDS[1]),
            named(FORBIDS[2]),
            named(FORBIDS[3]),
            named(FORBIDS[4]),
            named(FORBIDS[5]),
            named(FORBIDS[6]),
            named(FORBIDS[7]),
            named(FORBIDS[8]),
            named(FORBIDS[9]),
        ];
        Layout {
            format: Format::Toml,
            patterns: PATTERNS,
        }
    }

    fn make(&self, fields: ForbidsFields, file: &FileOf<'_>) -> Result<Vec<String>, Vec<Problem>> {
        if fields.never.iter().any(|one| one == REFUSED) {
            let why = "the kind refuses the file";
            return Err(vec![file.problem("never", Code::WrongValue, why)]);
        }
        Ok(fields.never)
    }
}

/// A file that is refused counts with what its reader met, whatever it is refused for, and with no more than a
/// file may hold. So as many are read as of full files that load, and one leaves room for the others.
#[test]
fn a_file_that_is_refused_counts_as_a_full_one_does() {
    let items = |count: usize| {
        let items: Vec<String> = (0..count).map(|n| format!("\"a{n}\"")).collect();
        items.join(",")
    };
    let full = CHECKOUT_ENTRIES / MOST_ENTRIES;
    let refused = format!("\"{REFUSED}\",{}", items(MOST_ENTRIES - 2));
    for (why, code, text) in [
        ("no TOML", Code::Syntax, "a\n".repeat(100_000)),
        (
            "a key",
            Code::UnknownKey,
            format!("nothing = [{}]\n", items(MOST_ENTRIES - 1)),
        ),
        (
            "too many",
            Code::TooLarge,
            format!("never = [{}]\n", items(MOST_ENTRIES + 9)),
        ),
        (
            "its kind",
            Code::WrongValue,
            format!("never = [{refused}]\n"),
        ),
    ] {
        for count in [full - 1, full] {
            let files = Counted::default();
            for name in &FORBIDS[..count] {
                files.write(&app(), name, &text);
            }
            files.write(&app(), FORBIDS[count], "never = []\n");
            let snapshot = load(&Kinds::new().with(ForbidsKind), &[app()], &files);
            let first = of_file(&snapshot, &app(), FORBIDS[0]);
            let codes: Vec<Code> = first.iter().map(|one| one.code).collect();
            assert_eq!(codes, [code], "{why}");
            let last = of_file(&snapshot, &app(), FORBIDS[count]);
            assert_eq!(
                is_left_out(&last, CHECKOUT_ENTRIES),
                count == full,
                "{why}: {last:?}"
            );
            assert_eq!(snapshot.all::<ForbidsKind>().len(), full - count, "{why}");
        }
    }
}

/// Where a file that forbids falls past the bound all the same, it is no file that is not there: it counts as
/// one that does not load, by which a reader holds what the file would decide, and its error names it and the
/// number. While Hive runs, what it said last holds on.
#[test]
fn a_file_that_forbids_past_the_bound_counts_as_one_that_does_not_load() {
    let kinds = || Kinds::new().with(ForbidsKind);
    let full = |word: &str| {
        let never: Vec<String> = (1..MOST_ENTRIES)
            .map(|n| format!("\"{word}{n}\""))
            .collect();
        format!("never = [{}]\n", never.join(","))
    };
    let read = CHECKOUT_ENTRIES / MOST_ENTRIES;
    let found = |snapshot: &Snapshot, name: &str| {
        let found = snapshot.find::<ForbidsKind>(&Origin::Root(app()), &below(name));
        found.map(|one| one.definition.clone())
    };

    // At the first reading.
    let files = Counted::default();
    for name in FORBIDS {
        files.write(&app(), name, &full("a"));
    }
    let first = load(&kinds(), &[app()], &files);
    for (n, name) in FORBIDS.into_iter().enumerate() {
        let problems = of_file(&first, &app(), name);
        assert_eq!(found(&first, name).is_some(), n < read, "{name}");
        assert_eq!(
            is_left_out(&problems, CHECKOUT_ENTRIES),
            n >= read,
            "{name}: {problems:?}"
        );
        // The snapshot knows the file, as it knows each one that does not load.
        let shown = first.shown(&Origin::Root(app()), &below(name));
        assert!(shown.is_some_and(|shown| shown.ends_with(name)), "{name}");
    }

    // While Hive runs: the last file forbids one thing, and the others grow up to the bound.
    let files = Counted::default();
    let last = FORBIDS[FORBIDS.len() - 1];
    files.write(&app(), last, "never = [\"b\"]\n");
    let mut registry = Registry::new(kinds(), Path::new("home"));
    registry.load(&files, at(0));
    let before = registry.add_repository(Path::new("app"), &files);
    assert_eq!(found(&before, last), Some(vec!["b".to_owned()]));
    for name in &FORBIDS[..read] {
        files.write(&app(), name, &full("a"));
    }
    files.write(&app(), last, "never = [\"c\"]\n");
    registry.scan(&files, at(1));
    let after = registry.current();
    assert_eq!(found(&after, last), Some(vec!["b".to_owned()]));
    let problems = of_file(&after, &app(), last);
    assert!(is_left_out(&problems, CHECKOUT_ENTRIES), "{problems:?}");
}

/// A checkout that grows past the bound while Hive runs keeps what each file said last, and says of each that
/// is left out why. The files that a scan passes over count as the others do, so that a scan leaves out what a
/// start would, and one that has room again is read again.
#[test]
fn a_checkout_that_grows_past_the_bound_keeps_its_last_definitions() {
    let files = Counted::default();
    files.write(&app(), "project.toml", PROJECT);
    let read = CHECKOUT_FILES - 1;
    for n in 1..=read {
        files.write(&app(), &role(n), &text(1, 1));
    }
    let mut registry = Registry::new(every(), Path::new("home"));
    registry.load(&files, at(0));
    registry.add_repository(Path::new("app"), &files);
    // Two scans, after which the files at rest are passed over.
    registry.scan(&files, at(1));
    registry.scan(&files, at(2));
    let all: Vec<String> = (1..=read).map(role).collect();
    assert_eq!(roles(&registry.current()), all);
    assert_eq!(registry.current().problems(), []);
    files.read_since();

    // A role that comes before the others leaves out the last one, which says what it said.
    files.write(&app(), &role(0), &text(1, 1));
    let changed = registry.scan(&files, at(3));
    let after = changed.map(|changed| changed.snapshot);
    let after = after.unwrap_or_else(|| panic!("the new role is seen"));
    assert_eq!(files.read_since(), 1, "the new role alone is read");
    assert_eq!(roles(&after).len(), read + 1);
    let last = of_file(&after, &app(), &role(read));
    assert!(is_left_out(&last, CHECKOUT_FILES), "{last:?}");
    assert_eq!(after.problems(), last);
    // A start with the same files leaves out the same one, and has nothing of it.
    let start = load(&every(), &[app()], &files);
    assert_eq!(start.problems(), last);
    assert_eq!(roles(&start), (0..read).map(role).collect::<Vec<_>>());

    // The last one is written, and is not read. The next scan finds nothing new and shares what it had.
    files.read_since();
    files.write(&app(), &role(read), &text(2, 1));
    registry.scan(&files, at(4));
    files.read_since();
    assert!(registry.scan(&files, at(5)).is_none());
    assert_eq!(files.read_since(), 0);
    let skills = |snapshot: &Arc<Snapshot>| {
        let found = snapshot.find::<RoleKind>(&Origin::Root(app()), &below(&role(read)));
        found.map(|role| role.definition.skills.len())
    };
    assert_eq!(skills(&registry.current()), Some(1));

    // Once there is room it is read as it stands.
    files.remove(&app(), &role(0));
    registry.scan(&files, at(6));
    assert_eq!(skills(&registry.current()), Some(2));
    assert_eq!(registry.current().problems(), []);
}

/// The bytes and the entries of a file that a scan passes over count as they did when it was read, whether it
/// loads or not.
#[test]
fn a_file_that_a_scan_passes_over_counts_with_what_it_held() {
    for (text, read, number) in bounds() {
        let files = Counted::default();
        files.write(&app(), "project.toml", PROJECT);
        for n in 0..=read {
            files.write(&app(), &role(n), &text);
        }
        let mut registry = Registry::new(every(), Path::new("home"));
        registry.load(&files, at(0));
        registry.add_repository(Path::new("app"), &files);
        for scan in 1..4 {
            registry.scan(&files, at(scan));
        }
        // Each file is saved again with the text that it had.
        for n in 0..=read {
            files.write(&app(), &role(n), &text);
        }
        for scan in 4..7 {
            registry.scan(&files, at(scan));
            let last = of_file(&registry.current(), &app(), &role(read));
            assert!(is_left_out(&last, number), "{last:?}");
        }
        // A role that is touched last of all is read alone, and changes nothing of what is left out.
        files.read_since();
        files.write(&app(), &role(read - 1), &format!("{text}more\n"));
        registry.scan(&files, at(7));
        assert_eq!(files.read_since(), 1, "{number}");
        let start = load(&every(), &[app()], &files);
        assert_eq!(registry.current().problems(), start.problems(), "{number}");
        let last = of_file(&start, &app(), &role(read));
        assert!(is_left_out(&last, number), "{last:?}");
    }
}
