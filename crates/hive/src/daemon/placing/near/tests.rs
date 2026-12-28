//! The tests of [`super`].

use hive_core::place::System;
use hive_core::place::links::Stands;
use hive_registry::file::Memory;
use hive_store::ingest::places::Resolution;

use super::*;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/placing/near.rs";

/// Files that note each path that they are asked for, and in which nothing is read. What stands at a path is a folder,
/// but for the links of [`NODE`]. Each note says whether the question follows a link at the path itself.
#[derive(Default)]
struct Asked(Mutex<Vec<(PathBuf, bool)>>);

impl Asked {
    fn note(&self, at: &Path, follows: bool) -> Memory {
        self.0
            .lock()
            .expect("the notes")
            .push((at.to_owned(), follows));
        Memory::new()
    }
}

impl Files for Asked {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.note(folder, true).items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.note(file, true).stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.note(file, true).read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.note(path, true).canonical(path)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.note(folder, true).entries(folder)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.note(path, false);
        if path
            .file_name()
            .is_some_and(|name| MARKS.iter().any(|mark| name == *mark))
        {
            return Err(io::ErrorKind::NotFound.into());
        }
        let link = NODE.links.iter().find(|(at, _)| Path::new(at) == path);
        Ok(link.map_or(Standing::Folder, |(_, text)| Standing::Link(text.into())))
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.note(file, false).read_here(file)
    }
}

/// A node where every folder stands, but for these links.
struct Linked(&'static [(&'static str, &'static str)]);

impl Resolve for Linked {
    fn system(&self) -> System {
        if cfg!(windows) {
            System::Windows
        } else {
            System::Linux
        }
    }

    fn resolve(&self, _: &Folder) -> Resolution {
        Resolution::default()
    }

    fn stands(&self, path: &str) -> Stands {
        let link = self.0.iter().find(|(at, _)| *at == path);
        link.map_or(Stands::Folder, |(_, text)| Stands::Link((*text).to_owned()))
    }
}

/// The paths of a node: a folder of work, one of another machine, a link in the work that leads there and one
/// that leads elsewhere on this node.
struct Node {
    work: &'static str,
    cedar: &'static str,
    links: &'static [(&'static str, &'static str)],
}

const NODE: Node = if cfg!(windows) {
    Node {
        work: r"C:\work",
        cedar: r"\\cedar\work",
        links: &[
            (r"C:\work\away", r"\\cedar\work"),
            (r"C:\work\by", r"D:\by"),
        ],
    }
} else {
    Node {
        work: "/work",
        cedar: "/net/cedar/work",
        links: &[("/work/away", "/net/cedar/work"), ("/work/by", "/srv/by")],
    }
};

/// One way in which files are asked for a path, and whether it follows a link there.
type Asks = (bool, fn(&dyn Files, &Path) -> Option<io::Error>);

/// A path that is asked for: what it is, the place and the folder of the person beside which it is, the
/// path, the ways to ask, and whether the files are asked.
type Case<'a> = (
    &'a str,
    Option<&'a Place>,
    Option<&'a Path>,
    PathBuf,
    &'a [Asks],
    bool,
);

/// The ways that follow a link at the path itself, and those that read the link.
const FOLLOWS: [Asks; 5] = [
    (true, |files, at| files.canonical(at).err()),
    (true, |files, at| files.items(at).err()),
    (true, |files, at| files.entries(at).err()),
    (true, |files, at| files.stamp(at).err()),
    (true, |files, at| files.read(at).err()),
];
const READS: [Asks; 2] = [
    (false, |files, at| files.standing(at).err()),
    (false, |files, at| files.read_here(at).err()),
];

/// A link that a session puts in the way leads the daemon to no other machine, and what is not asked for is
/// told as not known and never as absent.
#[test]
fn a_path_that_leads_to_another_machine_is_not_asked_for() {
    let places = Linked(NODE.links);
    let at = |text: &str| Folder::new(text).expect("a folder of a test");
    let place = |folder: &str, resolved| Place {
        node: super::super::world::node(),
        key: folder.to_owned(),
        folder: at(folder),
        resolved,
        workspace: at(folder).workspace(super::super::world::node()),
        checkout: None,
        repository: None,
    };
    let (work, cedar) = (Path::new(NODE.work), Path::new(NODE.cedar));
    let here = place(NODE.work, true);
    let there = place(NODE.cedar, true);
    // A folder that did not resolve may be one that a file named on another machine.
    let named = place(NODE.cedar, false);
    let all: Vec<Asks> = FOLLOWS.into_iter().chain(READS).collect();
    let cases: Vec<Case<'_>> = vec![
        (
            "a folder of the work",
            Some(&here),
            None,
            work.join("a"),
            &all,
            true,
        ),
        (
            "below a link on this node",
            Some(&here),
            None,
            work.join("by/a"),
            &all,
            true,
        ),
        (
            "below a link away",
            Some(&here),
            None,
            work.join("away/a"),
            &all,
            false,
        ),
        (
            "where a link leads away",
            Some(&here),
            None,
            work.join("away"),
            &FOLLOWS,
            false,
        ),
        (
            "the link itself",
            Some(&here),
            None,
            work.join("away"),
            &READS,
            true,
        ),
        (
            "another machine",
            Some(&here),
            None,
            cedar.join("a"),
            &all,
            false,
        ),
        (
            "beside work there",
            Some(&there),
            None,
            cedar.join("a"),
            &all,
            true,
        ),
        (
            "a named folder there",
            Some(&named),
            None,
            cedar.join("a"),
            &all,
            false,
        ),
        ("no place", None, None, cedar.join("a"), &all, false),
        (
            "beside a folder of the person",
            None,
            Some(cedar),
            cedar.join("a"),
            &all,
            true,
        ),
        (
            "a path from nowhere",
            Some(&here),
            None,
            PathBuf::from("a"),
            &all,
            false,
        ),
    ];
    for (case, place, own, at, ways, wanted) in cases {
        for (n, (follows, asks)) in ways.iter().enumerate() {
            let files = Asked::default();
            let near = Near::new((&files, &places), place, (Whose::default(), own), []);
            let error = asks(&near, &at);
            let asked = (at.clone(), *follows);
            let asked = files.0.lock().expect("the notes").contains(&asked);
            assert_eq!(asked, wanted, "{case}, {n}: {RULES}");
            let kind = error.map(|error| error.kind());
            assert!(
                wanted || kind.is_some_and(|kind| kind != io::ErrorKind::NotFound),
                "{case}, {n}: {RULES}"
            );
        }
    }
}

mod played;
