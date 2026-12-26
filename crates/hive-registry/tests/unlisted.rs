//! A folder that cannot be listed says nothing of its files (the module doc of
//! `hive_registry::registry`, Watching): each file below it that loaded once keeps its definition
//! and its version until a listing no longer has it, wherever the folder stands. And a project file
//! under a wrong name is told.
//!
//! The files are in memory, and the test takes the rights to them away and gives them back.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::time::Timestamp;
use hive_registry::file::{
    Files, Item, MOST_FILES, MOST_LINKS, MOST_STEPS, Memory, Scope, Stamp, Standing,
};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern};
use hive_registry::kinds::every;
use hive_registry::kinds::project::ProjectKind;
use hive_registry::problem::{Code, Problem, Severity};
use hive_registry::registry::{CHECKOUT_FILES, Registry, Snapshot};
use schemars::JsonSchema;
use serde::Deserialize;

/// A stand-in kind: a note, `notes/*.toml` in the home, in a kept project and in a checkout.
struct NoteKind;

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
        const PATTERNS: &[Pattern] = &[
            Pattern {
                scope: Scope::Installation,
                glob: "notes/*.toml",
            },
            Pattern {
                scope: Scope::Project,
                glob: "notes/*.toml",
            },
        ];
        Layout {
            format: Format::Toml,
            patterns: PATTERNS,
        }
    }

    fn make(&self, fields: NoteFields, _file: &FileOf<'_>) -> Result<String, Vec<Problem>> {
        Ok(fields.title)
    }
}

/// What the test took away.
#[derive(Default)]
struct Taken {
    /// Folders that stand and cannot be listed.
    unlisted: BTreeSet<PathBuf>,
    /// Folders below which no question is answered.
    closed: BTreeSet<PathBuf>,
    /// Files and folders that are a link out of their checkout since.
    links: BTreeSet<PathBuf>,
    /// Files and folders of which their folder has the name and the system says nothing more, as a
    /// link whose end is away.
    unknown: BTreeSet<PathBuf>,
    /// Links within a checkout, with their texts.
    within: BTreeMap<PathBuf, PathBuf>,
    /// Folders that are another one under a second name, with that other one.
    second: BTreeMap<PathBuf, PathBuf>,
}

/// Files in memory, with what the test took away of them.
#[derive(Default)]
struct Rights {
    memory: Memory,
    taken: Mutex<Taken>,
}

impl Rights {
    fn taken(&self) -> MutexGuard<'_, Taken> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, file: &str, text: &str) {
        self.memory.write(&path(file), text.as_bytes());
    }

    /// Whether a question about a path is answered.
    fn asked(&self, path: &Path) -> io::Result<()> {
        let taken = self.taken();
        let closed = |folder: &PathBuf| path != folder && path.starts_with(folder);
        let unknown = |folder: &PathBuf| path.starts_with(folder);
        if taken.closed.iter().any(closed) || taken.unknown.iter().any(unknown) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(())
    }
}

impl Files for Rights {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asked(folder)?;
        if self.taken().unlisted.contains(folder) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let mut items = self.memory.items(folder)?;
        for item in &mut items {
            if self.taken().unknown.contains(&folder.join(&item.name)) {
                (item.folder, item.stamp) = (false, None);
            }
        }
        Ok(items)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let mut items = self.items(folder)?;
        for item in &mut items {
            let at = folder.join(&item.name);
            let taken = self.taken();
            item.link = taken.links.contains(&at) || taken.within.contains_key(&at);
        }
        Ok(items)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.asked(file)?;
        self.memory.stamp(file)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.asked(path)?;
        if self.taken().links.contains(path) {
            return Ok(Standing::Link(PathBuf::from("../../elsewhere/file")));
        }
        if let Some(text) = self.taken().within.get(path) {
            return Ok(Standing::Link(text.clone()));
        }
        self.memory.standing(path)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asked(file)?;
        self.memory.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        if let Some(first) = self.taken().second.get(path) {
            return Ok(first.clone());
        }
        self.memory.canonical(path)
    }
}

/// A path of the test, with the separators of the system.
fn path(text: &str) -> PathBuf {
    text.split('/').collect()
}

/// A path as a test writes it.
fn plain(text: &str) -> String {
    text.replace('\\', "/")
}

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_767_225_600_000 + seconds * 1_000)
        .unwrap_or_else(|error| panic!("a time of the tests: {error:?}"))
}

/// The text of a project file, by the last digit of the id.
fn project(digit: u8, rest: &str) -> String {
    format!("id = \"019b0000-0000-7000-8000-00000000001{digit}\"\n{rest}")
}

const FILES: [&str; 7] = [
    "home/notes/a.toml",
    "home/projects/clients/project.toml",
    "home/projects/clients/acme/notes/b.toml",
    "home/projects/clients/acme/project.toml",
    "home/projects/own/project.toml",
    "work/app/.hive/notes/c.toml",
    "work/app/.hive/project.toml",
];

/// The files, as they are at first, or in a later writing.
fn text(file: &str, later: bool) -> String {
    let digit = FILES.iter().position(|one| *one == file);
    let digit = digit.and_then(|at| u8::try_from(at).ok()).unwrap_or(9);
    let title = if later { "later" } else { "first" };
    match file {
        _ if !file.ends_with("project.toml") => format!("title = \"{title}\"\n"),
        "work/app/.hive/project.toml" => {
            project(digit, &format!("name = \"app\"\ntags = [\"{title}\"]\n"))
        }
        _ => project(digit, &format!("tags = [\"{title}\"]\n")),
    }
}

/// A registry over the files, loaded.
fn registry(files: &Rights) -> Registry {
    let kinds = Kinds::new().with(ProjectKind).with(NoteKind);
    let mut registry = Registry::new(kinds, Path::new("home"));
    registry.load(files, at(0));
    registry.add_repository(&path("work/app"), files);
    registry
}

/// The files of a snapshot that have a definition, each of which has one.
fn loaded(snapshot: &Snapshot) -> BTreeSet<String> {
    let projects = snapshot.all::<ProjectKind>();
    let projects = projects.iter().map(|one| (&one.origin, &one.path));
    let notes = snapshot.all::<NoteKind>();
    let notes = notes.iter().map(|one| (&one.origin, &one.path));
    let mut once = BTreeSet::new();
    for (origin, path) in projects.chain(notes) {
        let file = plain(snapshot.shown(origin, path).unwrap_or_default());
        assert!(once.insert(file.clone()), "{file} has two definitions");
    }
    once
}

/// The problems of a snapshot, each by its file.
fn problems(snapshot: &Snapshot) -> Vec<(String, Code)> {
    let problems = snapshot.problems().iter();
    problems.map(|one| (plain(&one.file), one.code)).collect()
}

/// The files that a scan says changed, with whether each is there after it.
fn scan(registry: &mut Registry, files: &Rights, seconds: i64) -> Vec<(String, bool)> {
    let changed = registry.scan(files, at(seconds));
    let changed = changed.into_iter().flat_map(|changed| changed.files);
    changed
        .map(|one| (plain(&one.file), one.after.is_some()))
        .collect()
}

#[test]
fn what_loaded_below_a_folder_that_cannot_be_listed_holds_until_a_listing_has_it_no_more() {
    type Takes = fn(&mut Taken) -> &mut BTreeSet<PathBuf>;
    let (unlisted, closed, links, unknown): (Takes, Takes, Takes, Takes) = (
        |taken| &mut taken.unlisted,
        |taken| &mut taken.closed,
        |taken| &mut taken.links,
        |taken| &mut taken.unknown,
    );
    for (takes, folder, told, code) in [
        (unlisted, "home", "home", Code::Unreadable),
        (unlisted, "home/notes", "home/notes", Code::Unreadable),
        (unlisted, "home/projects", "home/projects", Code::Unreadable),
        (
            unlisted,
            "home/projects/clients",
            "home/projects/clients",
            Code::Unreadable,
        ),
        (
            unlisted,
            "home/projects/clients/acme",
            "home/projects/clients/acme",
            Code::Unreadable,
        ),
        (
            unlisted,
            "home/projects/clients/acme/notes",
            "home/projects/clients/acme/notes",
            Code::Unreadable,
        ),
        (
            unlisted,
            "work/app/.hive",
            "work/app/.hive",
            Code::Unreadable,
        ),
        (
            unlisted,
            "work/app/.hive/notes",
            "work/app/.hive/notes",
            Code::Unreadable,
        ),
        // The checkout itself cannot be read, so nobody knows whether its `.hive` is there.
        (closed, "work/app", "work/app/.hive", Code::Unreadable),
        // The folder above has the name, and nobody knows more, as of a link whose end is away.
        (unknown, "home/notes", "home/notes", Code::Unreadable),
        (
            unknown,
            "home/projects/clients",
            "home/projects/clients",
            Code::Unreadable,
        ),
        (
            unknown,
            "home/projects/own/project.toml",
            "home/projects/own/project.toml",
            Code::Unreadable,
        ),
        (
            unknown,
            "work/app/.hive/notes",
            "work/app/.hive/notes",
            Code::Unreadable,
        ),
        // What was a file or a folder leads out of the checkout since.
        (
            links,
            "work/app/.hive",
            "work/app/.hive",
            Code::LeavesCheckout,
        ),
        (
            links,
            "work/app/.hive/project.toml",
            "work/app/.hive/project.toml",
            Code::LeavesCheckout,
        ),
    ] {
        let files = Rights::default();
        for file in FILES {
            files.write(file, &text(file, false));
        }
        let mut registry = registry(&files);
        let all: BTreeSet<String> = FILES.iter().map(|file| (*file).to_owned()).collect();
        assert_eq!(problems(&registry.current()), []);
        assert_eq!(loaded(&registry.current()), all);
        let roots = registry.current().roots().to_vec();

        takes(&mut files.taken()).insert(path(folder));
        for seconds in [60, 120] {
            assert_eq!(scan(&mut registry, &files, seconds), [], "{folder}");
            assert_eq!(loaded(&registry.current()), all, "{folder}");
            assert_eq!(registry.current().roots(), roots, "{folder}");
            assert_eq!(
                problems(&registry.current()),
                [(told.to_owned(), code)],
                "{folder}"
            );
        }

        // It is given back, with nothing of it changed.
        takes(&mut files.taken()).clear();
        assert_eq!(scan(&mut registry, &files, 180), [], "{folder}");
        assert_eq!(problems(&registry.current()), []);
        // The same again, and by then the first file below it was removed and the last one written.
        // The last one is the only one in a folder of one.
        takes(&mut files.taken()).insert(path(folder));
        assert_eq!(scan(&mut registry, &files, 240), [], "{folder}");
        let below: Vec<&str> = FILES
            .into_iter()
            .filter(|file| path(file).starts_with(path(folder)))
            .collect();
        let (Some(first), Some(last)) = (below.first(), below.last()) else {
            panic!("a file at or below {folder}");
        };
        takes(&mut files.taken()).clear();
        files.write(last, &text(last, true));
        let mut changes = vec![((*last).to_owned(), true)];
        if first != last {
            files.memory.remove(&path(first));
            changes.push(((*first).to_owned(), false));
        }
        let mut got = scan(&mut registry, &files, 300);
        got.sort();
        changes.sort();
        assert_eq!(got, changes, "{folder}");
    }
}

#[test]
fn a_kept_project_that_is_gone_goes_though_the_folder_above_it_cannot_be_listed() {
    let acme = "home/projects/clients/acme";
    let [note, file] = ["notes/b.toml", "project.toml"].map(|name| format!("{acme}/{name}"));
    // The whole folder is gone, or its project file alone, without which it is no project, or a
    // folder has the name of that file.
    for (removed, folder) in [
        (&[&note, &file][..], false),
        (&[&file], false),
        (&[&file], true),
    ] {
        let files = Rights::default();
        for file in FILES {
            files.write(file, &text(file, false));
        }
        let mut registry = registry(&files);
        files.taken().unlisted.insert(path("home/projects/clients"));
        for file in removed {
            files.memory.remove(&path(file));
        }
        if folder {
            files.write(&format!("{file}/notes.txt"), "a folder of that name");
        }
        let gone = [(note.clone(), false), (file.clone(), false)];
        assert_eq!(scan(&mut registry, &files, 60), gone);
        let current = registry.current();
        let mut folders = current.roots().iter().map(|root| root.folder());
        assert!(!folders.any(|folder| folder == path(acme)));
    }
}

#[test]
fn a_checkout_that_was_deleted_keeps_nothing() {
    let files = Rights::default();
    for file in FILES {
        files.write(file, &text(file, false));
    }
    let mut registry = registry(&files);
    let of_checkout = FILES.iter().filter(|file| file.starts_with("work/"));
    let mut gone = Vec::new();
    for file in of_checkout {
        files.memory.remove(&path(file));
        gone.push(((*file).to_owned(), false));
    }
    assert_eq!(scan(&mut registry, &files, 60), gone);
    assert_eq!(problems(&registry.current()), []);
}

#[test]
fn what_stands_behind_a_link_of_a_checkout_holds_while_nobody_can_ask_about_its_end() {
    let files = Rights::default();
    let [link, shared] = ["work/app/.hive/notes", "work/app/shared"].map(path);
    files.write("work/app/.hive/notes", "a link");
    files.write("work/app/shared/notes/c.toml", "title = \"first\"\n");
    let text = PathBuf::from("../shared/notes");
    files.taken().within.insert(link, text);
    let mut registry = registry(&files);
    let note = "work/app/.hive/notes/c.toml".to_owned();
    assert_eq!(loaded(&registry.current()), BTreeSet::from([note.clone()]));

    files.taken().closed.insert(shared);
    assert_eq!(scan(&mut registry, &files, 60), []);
    let told = ("work/app/.hive/notes".to_owned(), Code::Unreadable);
    assert_eq!(problems(&registry.current()), [told]);
    // The checkout says that nothing stands at the end of the link: the note is gone.
    files.taken().closed.clear();
    files.memory.remove(&path("work/app/shared/notes/c.toml"));
    assert_eq!(scan(&mut registry, &files, 120), [(note, false)]);
}

#[test]
fn a_kept_project_that_the_walk_knows_by_another_name_is_not_two() {
    let files = Rights::default();
    for file in FILES {
        files.write(file, &text(file, false));
    }
    let mut registry = registry(&files);
    // The folder has a second name, which stands first, and the walk enters no folder twice.
    let [first, second] = ["home/projects/own", "home/projects/a"];
    let file = |folder: &str| format!("{folder}/project.toml");
    files.write(&file(second), &text(&file(first), false));
    files.taken().second.insert(path(second), path(first));
    let changed = [(file(second), true), (file(first), false)];
    assert_eq!(scan(&mut registry, &files, 60), changed);
    assert_eq!(problems(&registry.current()), []);
}

#[test]
fn a_file_that_never_loaded_is_not_taken_over_with_its_folder() {
    let files = Rights::default();
    for file in FILES {
        files.write(file, &text(file, false));
    }
    files.write("home/notes/b.toml", "title = \n");
    let mut registry = registry(&files);
    assert_eq!(problems(&registry.current()).len(), 1);
    files.taken().unlisted.insert(path("home/notes"));
    assert_eq!(scan(&mut registry, &files, 60), []);
    assert_eq!(
        problems(&registry.current()),
        [("home/notes".to_owned(), Code::Unreadable)]
    );
}

#[test]
fn more_files_than_are_read_push_no_file_out_that_loaded_before() {
    let files = Rights::default();
    for file in FILES {
        files.write(file, &text(file, false));
    }
    let mut registry = registry(&files);
    let all = loaded(&registry.current());
    // The new notes stand before the one that loaded: the walk ends before it, and the reading long before.
    for number in 0..MOST_FILES {
        let file = format!("work/app/.hive/notes/a{number:05}.toml");
        files.write(&file, "title = \"one of many\"\n");
    }
    scan(&mut registry, &files, 60);
    let now = loaded(&registry.current());
    assert!(all.is_subset(&now), "{:?}", all.difference(&now));
    let (left_out, others): (Vec<_>, Vec<_>) = problems(&registry.current())
        .into_iter()
        .partition(|(_, code)| *code == Code::TooLarge);
    assert_eq!(others, [("work/app/.hive".to_owned(), Code::Unreadable)]);
    assert_eq!(left_out.len(), MOST_FILES - CHECKOUT_FILES);
}

/// A link for which no step is left says nothing of its file: what loaded through it holds, and its error names
/// the number. A file that is no link is read beside it.
#[test]
fn a_link_past_the_steps_of_its_checkout_keeps_what_loaded_through_it() {
    let files = Rights::default();
    for file in FILES {
        files.write(file, &text(file, false));
    }
    let link = |at: &str, text: &str| {
        // The folder lists it by the file that stands for it.
        files.write(at, "title = \"the link\"\n");
        files.taken().within.insert(path(at), path(text));
    };
    files.write("work/app/shared/m.toml", "title = \"shared\"\n");
    link("work/app/.hive/notes/m.toml", "../../shared/m.toml");
    let mut registry = registry(&files);
    let all = loaded(&registry.current());
    assert!(all.contains("work/app/.hive/notes/m.toml"), "{all:?}");
    assert_eq!(problems(&registry.current()), []);

    files.write("work/app/w/f/x", "");
    for n in 1..MOST_LINKS {
        let text = format!("{}l{}", "f/../".repeat(600), n + 1);
        link(&format!("work/app/w/l{n}"), &text);
    }
    link("work/app/.hive/notes/d.toml", "../../w/l1");
    files.write("work/app/.hive/notes/z.toml", "title = \"last\"\n");
    scan(&mut registry, &files, 60);
    let now = registry.current();
    let mut wanted = all;
    wanted.insert("work/app/.hive/notes/z.toml".to_owned());
    assert_eq!(loaded(&now), wanted);
    let told: Vec<(String, Code)> = ["d", "m"]
        .map(|name| {
            (
                format!("work/app/.hive/notes/{name}.toml"),
                Code::Unreadable,
            )
        })
        .into();
    assert_eq!(problems(&now), told);
    for problem in now.problems() {
        assert_eq!(problem.severity, Severity::Error);
        let number = MOST_STEPS.to_string();
        assert!(problem.message.contains(&number), "{}", problem.message);
    }
}

#[test]
fn a_kept_project_past_the_files_that_are_read_is_asked_about_by_itself() {
    let files = Rights::default();
    for file in FILES {
        files.write(file, &text(file, false));
    }
    let mut registry = registry(&files);
    let all = loaded(&registry.current());
    // The walk for the kept projects stops before it meets any of them, and one of them cannot be
    // listed besides. The two are two causes.
    for number in 0..=MOST_FILES {
        files.write(&format!("home/projects/{number:05}.txt"), "");
    }
    let acme = "home/projects/clients/acme";
    files.taken().unlisted.insert(path(acme));
    assert_eq!(scan(&mut registry, &files, 60), []);
    assert_eq!(loaded(&registry.current()), all);
    let told = ["home/projects", acme].map(|folder| (folder.to_owned(), Code::Unreadable));
    assert_eq!(problems(&registry.current()), told);
    // So are two folders that cannot be listed, of which none stands below the other.
    let mut taken = files.taken();
    taken.unlisted.insert(path("home/projects/own"));
    taken.unlisted.insert(path("home/notes"));
    drop(taken);
    assert_eq!(scan(&mut registry, &files, 120), []);
    assert_eq!(loaded(&registry.current()), all);
    assert_eq!(problems(&registry.current()).len(), 4);
}

#[test]
fn a_project_file_under_a_wrong_name_is_told_and_declares_nothing() {
    let named = project(1, "name = \"app\"\n");
    let said = |files: &Rights| {
        let mut registry = Registry::new(every(), Path::new("home"));
        registry.load(files, at(0));
        let snapshot = registry.add_repository(&path("work/app"), files);
        let problems = snapshot.problems().iter();
        let problems: Vec<(String, Code, Severity)> = problems
            .map(|one| (plain(&one.file), one.code, one.severity))
            .collect();
        (problems, snapshot.all::<ProjectKind>().len())
    };
    for folder in ["home/projects/app", "work/app/.hive"] {
        // A name of another case, and a folder of the name, in either case.
        for (file, told) in [
            ("Project.toml", "Project.toml"),
            ("PROJECT.TOML", "PROJECT.TOML"),
            ("project.toml/notes.txt", "project.toml"),
            ("Project.toml/project.txt", "Project.toml"),
        ] {
            let files = Rights::default();
            files.write(&format!("{folder}/{file}"), &named);
            let told = format!("{folder}/{told}");
            let expected = vec![(told, Code::Unreadable, Severity::Error)];
            assert_eq!(said(&files), (expected, 0), "{folder}/{file}");
        }
        // Beside the project file a file of another case is one that no kind reads, as any other.
        let files = Rights::default();
        files.write(&format!("{folder}/project.toml"), &named);
        files.write(&format!("{folder}/Project.toml"), &named);
        let beside = format!("{folder}/Project.toml");
        let expected = vec![(beside, Code::UnknownFile, Severity::Warning)];
        assert_eq!(said(&files), (expected, 1), "{folder}");
    }
    // Where no project file is read no name is a wrong one: at the top of the home and of its
    // projects, and in a folder that a kind reads.
    let files = Rights::default();
    files.write("home/Project.toml", &named);
    files.write("home/projects/Project.toml", &named);
    let top = "home/Project.toml".to_owned();
    let expected = vec![(top, Code::UnknownFile, Severity::Warning)];
    assert_eq!(said(&files), (expected, 0));
    let files = Rights::default();
    files.write("work/app/.hive/notes/Project.toml", "title = \"a note\"\n");
    let current = registry(&files).current();
    assert_eq!(problems(&current), []);
    assert_eq!(current.all::<NoteKind>().len(), 1);
    // A kept project below another one is told as well.
    let files = Rights::default();
    files.write("home/projects/clients/project.toml", &project(2, ""));
    files.write("home/projects/clients/acme/Project.toml", &project(1, ""));
    let told = "home/projects/clients/acme/Project.toml".to_owned();
    let expected = vec![(told, Code::Unreadable, Severity::Error)];
    assert_eq!(said(&files), (expected, 1));
}
