//! The checks of a root against the files near it (layer `integration`; the module doc of
//! `hive_registry::registry`, `Near`): what a file may mean, and that a root is checked again only where a file
//! that its check sees changed. So a checkout that holds much takes the time of its checks once, and none of a
//! session that starts in another checkout later.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::time::Timestamp;
use hive_registry::file::{FilePath, Memory, Root, Scope};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern, Shipped};
use hive_registry::problem::{Code, MOST_PROBLEMS, Problem};
use hive_registry::registry::{CHECKOUT_FILES, Near, Origin, Registry, Snapshot, load};
use schemars::JsonSchema;
use serde::Deserialize;

/// The folders whose checks ran, as the check itself wrote them down.
#[derive(Clone, Default)]
struct Asked(Arc<Mutex<Vec<String>>>);

impl Asked {
    fn note(&self, origin: &Origin) {
        let name = match origin {
            Origin::Shipped => "shipped".to_owned(),
            Origin::Root(root) => root.folder().display().to_string().replace('\\', "/"),
        };
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(name);
    }

    /// Those that ran since the last question.
    fn since(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// A stand-in kind: a note, `notes/*.toml` in both scopes, with a title, which may name another note.
struct NoteKind(Asked);

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Note {
    title: String,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    text: String,
}

impl Kind for NoteKind {
    type Fields = Note;
    type Definition = Note;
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

    fn make(&self, fields: Note, _file: &FileOf<'_>) -> Result<Note, Vec<Problem>> {
        Ok(fields)
    }

    fn shipped(&self) -> &'static [Shipped] {
        &[Shipped {
            path: "notes/shipped.toml",
            text: "title = \"shipped\"\ntext = \"of hive\"\n",
        }]
    }

    fn check_near(&self, near: &Near<'_>, problems: &mut Vec<Problem>) {
        self.0.note(near.origin());
        for one in near.own::<Self>() {
            assert_eq!(&one.origin, near.origin(), "a file of another root");
            for name in &one.definition.names {
                let mut meant = near.outward::<Self>();
                let meant = meant.find(|other| other.definition.title == *name);
                let said = meant.map_or("nothing", |meant| &meant.definition.text);
                problems.push(near.warning(&one.path, "names", Code::WrongValue, said));
            }
        }
    }
}

fn kinds(asked: &Asked) -> Kinds {
    Kinds::new().with(NoteKind(asked.clone()))
}

/// Writes a note below a folder of the test.
fn write(files: &Memory, folder: &str, name: &str, text: &str) {
    let file = Path::new(folder).join("notes").join(format!("{name}.toml"));
    files.write(&file, text.as_bytes());
}

/// The text of a note.
fn note(title: &str, names: Option<&str>, text: &str) -> String {
    let names = names.map_or_else(String::new, |names| format!("names = [\"{names}\"]\n"));
    format!("title = \"{title}\"\n{names}text = \"{text}\"\n")
}

/// The problems of a snapshot as the folder of the file, its line and what is said.
fn said(snapshot: &Snapshot) -> Vec<(String, u32, String)> {
    let problems = snapshot.problems().iter();
    problems
        .map(|one| {
            let file = one.file.replace('\\', "/");
            let folder = file.split("/notes/").next().unwrap_or_default();
            (folder.to_owned(), one.line, one.message.clone())
        })
        .collect()
}

/// The problems that a note at `folder` gives, whose name stands on line 2.
fn one(folder: &str, what: &str) -> (String, u32, String) {
    (folder.to_owned(), 2, what.to_owned())
}

fn at(scan: i64) -> Timestamp {
    Timestamp::from_unix_millis(scan * 3_600_000).unwrap_or_else(|_| panic!("a time"))
}

/// Three roots, of which each names the title `x`, which stands in the files that are given.
fn over(asked: &Asked, files: &Memory) -> Registry {
    for folder in ["home", "app/.hive", "lib/.hive"] {
        write(files, folder, "names", &note(folder, Some("x"), "none"));
    }
    let mut registry = Registry::new(kinds(asked), Path::new("home"));
    registry.load(files, at(0));
    registry.add_repository(Path::new("app"), files);
    registry.add_repository(Path::new("lib"), files);
    registry
}

/// The snapshot that a start with the same files makes.
fn start(files: &Memory) -> Snapshot {
    let roots = [
        Root::Home(PathBuf::from("home")),
        Root::Repository(PathBuf::from("app")),
        Root::Repository(PathBuf::from("lib")),
    ];
    load(&kinds(&Asked::default()), &roots, files)
}

#[test]
fn a_file_means_the_nearest_of_its_own_root_the_home_and_what_ships() {
    let asked = Asked::default();
    let files = Memory::new();
    let shipped = "title = \"names\"\nnames = [\"shipped\"]\n";
    write(&files, "lib/.hive", "ships", shipped);
    write(&files, "app/.hive", "x", &note("x", None, "of the app"));
    let registry = over(&asked, &files);
    // What another root holds is not seen.
    let first = [
        one("home", "nothing"),
        one("app/.hive", "of the app"),
        one("lib/.hive", "nothing"),
        one("lib/.hive", "of hive"),
    ];
    assert_eq!(said(&registry.current()), first);
    assert_eq!(said(&start(&files)), first);

    write(&files, "home", "x", &note("x", None, "of the home"));
    let replaced = note("shipped", None, "of the home");
    write(&files, "home", "replaced", &replaced);
    let of_home = said(&start(&files));
    assert_eq!(of_home[0], one("home", "of the home"));
    assert_eq!(of_home[1], one("app/.hive", "of the app"));
    assert_eq!(of_home[2], one("lib/.hive", "of the home"));
    assert_eq!(of_home[3], one("lib/.hive", "of the home"));
}

#[test]
fn a_root_is_checked_again_only_where_a_file_that_its_check_sees_changed() {
    let asked = Asked::default();
    let files = Memory::new();
    let mut registry = over(&asked, &files);
    // Each root was checked once, as it came. A checkout that is added checks no other.
    let once = ["shipped", "home", "app/.hive", "lib/.hive"];
    assert_eq!(asked.since(), once);
    let snapshot = registry.add_repository(Path::new("web"), &files);
    assert_eq!(asked.since(), ["web/.hive"]);
    assert_eq!(snapshot.problems().len(), 3);

    // A scan that finds nothing new checks nothing.
    registry.scan(&files, at(1));
    registry.scan(&files, at(2));
    assert_eq!(asked.since(), Vec::<String>::new());

    // A change in a checkout checks that one, and one in the home checks every root.
    write(&files, "app/.hive", "x", &note("x", None, "of the app"));
    registry.scan(&files, at(3));
    assert_eq!(asked.since(), ["app/.hive"]);
    assert_eq!(said(&registry.current()), said(&start(&files)));
    write(&files, "home", "x", &note("x", None, "of the home"));
    registry.scan(&files, at(4));
    let every = ["shipped", "home", "app/.hive", "lib/.hive", "web/.hive"];
    assert_eq!(asked.since(), every);
    assert_eq!(said(&registry.current()), said(&start(&files)));

    // A file that goes is a change too.
    files.remove(&Path::new("app/.hive").join("notes").join("x.toml"));
    registry.scan(&files, at(5));
    assert_eq!(asked.since(), ["app/.hive"]);
    assert_eq!(said(&registry.current()), said(&start(&files)));
    assert_eq!(
        said(&registry.current())[1],
        one("app/.hive", "of the home")
    );
}

/// What a bound leaves out of a checkout is made once too, and not at each scan, so its root is not checked
/// again while nothing changes.
#[test]
fn a_checkout_past_its_bound_is_checked_once() {
    let asked = Asked::default();
    let files = Memory::new();
    for n in 0..CHECKOUT_FILES + 3 {
        write(&files, "app/.hive", &format!("n{n}"), &note("n", None, ""));
    }
    let mut registry = over(&asked, &files);
    // Three of them, the note of `over` after those and what the others name.
    assert_eq!(registry.current().problems().len(), 3 + 1 + 2);
    asked.since();
    for scan in 1..4 {
        registry.scan(&files, at(scan));
    }
    assert_eq!(asked.since(), Vec::<String>::new());
}

/// The checks near a root say no more of one file than are said of it by any other check.
#[test]
fn of_one_file_a_bounded_number_of_problems_is_said() {
    let files = Memory::new();
    let names = vec!["\"x\""; MOST_PROBLEMS + 50].join(",");
    let text = format!("title = \"a\"\nnames = [{names}]\n");
    write(&files, "app/.hive", "a", &text);
    let snapshot = start(&files);
    let codes = snapshot.problems().iter().map(|one| one.code);
    let codes: Vec<Code> = codes.collect();
    assert_eq!(codes.len(), MOST_PROBLEMS + 1);
    assert_eq!(codes.last(), Some(&Code::LeftOut));
}

/// A snapshot finds each file by its place in the order, also where the name of one folder begins with that
/// of another, or one checkout lies in another, or a checkout and a kept project have their files in one folder.
#[test]
fn a_snapshot_finds_each_of_its_files() {
    let files = Memory::new();
    let title = |root: &Root| root.folder().display().to_string().replace('\\', "/");
    let folders = ["a", "a-b", "a/b", "a b", "ab", "a/-", "B"];
    let mut roots = vec![Root::Home(PathBuf::from("home"))];
    roots.extend(folders.map(|folder| Root::Repository(PathBuf::from(folder))));
    roots.push(Root::Repository(PathBuf::from("home/projects")));
    roots.push(Root::Kept {
        home: PathBuf::from("home"),
        path: FilePath::new(".hive").unwrap_or_else(|| panic!("a path")),
    });
    for root in &roots {
        for name in ["a", "a-b", "b"] {
            let folder = root.folder().display().to_string();
            write(&files, &folder, name, &note(&title(root), None, name));
        }
    }
    let snapshot = load(&kinds(&Asked::default()), &roots, &files);
    assert_eq!(snapshot.problems(), []);
    for root in roots {
        let title = title(&root);
        let origin = Origin::Root(root);
        for name in ["a", "a-b", "b"] {
            let path = FilePath::new(&format!("notes/{name}.toml"));
            let path = path.unwrap_or_else(|| panic!("a path"));
            let found = snapshot.find::<NoteKind>(&origin, &path);
            assert_eq!(found.map(|one| &one.origin), Some(&origin));
            let found = found.map(|one| (&*one.definition.title, &*one.definition.text));
            assert_eq!(found, Some((&*title, name)));
            assert_eq!(snapshot.place(&origin, &path, "text").line, 2);
        }
        let none = FilePath::new("notes/c.toml").unwrap_or_else(|| panic!("a path"));
        assert!(snapshot.shown(&origin, &none).is_none());
    }
}
