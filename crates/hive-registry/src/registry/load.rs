//! The loading of roots into a snapshot, in parts that a scan and a checkout that is added use
//! again: the roots with the kept projects of the home ([`roots_of`]), the files of one root and
//! what is said of the rest ([`list`]), the reading of one file ([`read`]) and of every file of
//! one root ([`read_root`]), and the snapshot of what was read, with the checks across files
//! ([`assemble`]).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::spent::{Spent, Weight};
use super::{FileState, Origin, Snapshot, kept, near};
use crate::file::{
    self, Asks, Checkout, FilePath, Files, Lies, MOST_BYTES, MOST_DEPTH, MOST_FILES, MOST_LINKS,
    MOST_STEPS, Root, Stamp, Stop, Unheld, Ways,
};
use crate::kind::{Erased, Kinds, Shipped, Source};
use crate::place::{Place, Places};
use crate::problem::{Code, Problem, bounded};
use crate::version::{digest_of, version_of};

/// The file of a kept project that makes its folder a root.
const KEPT_FILE: &str = "project.toml";

/// The endings of files at the top of a root that are said to be unknown where no kind reads
/// them. The other files there, as the daemon's own, are passed over.
const DEFINITION_ENDINGS: [&str; 4] = ["toml", "yaml", "yml", "md"];

/// Loads roots once (the module doc of `crate::registry`), each as it is named.
pub(super) fn load(kinds: &Kinds, roots: &[Root], files: &dyn Files) -> Snapshot {
    let known: Vec<Known> = roots.iter().map(|root| (root.clone(), true)).collect();
    let Asked {
        roots,
        mut said,
        checkouts,
        ..
    } = roots_of(kinds, &known, &[], files, &Asks::AsNamed);
    let (mut read_files, refused) = shipped(kinds);
    said.extend(refused);
    for root in &roots {
        let (of_root, said_of_root) = read_root(kinds, root, checkouts.get(root), files);
        said.extend(said_of_root);
        read_files.extend(of_root);
    }
    let lying = checkouts.iter().filter_map(|(root, checkout)| {
        let lies = Lies::of(files, checkout)?;
        Some((root.clone(), lies))
    });
    let lying = lying.collect();
    assemble(kinds, roots, lying, read_files, said, None)
}

/// The files of one root that kinds read, each read, and what is said of the others and of the
/// walk. `within` is the checkout of a repository.
pub(crate) fn read_root(
    kinds: &Kinds,
    root: &Root,
    within: Option<&Checkout>,
    files: &dyn Files,
) -> (Vec<Arc<FileState>>, Vec<Said>) {
    let listing = list(kinds, root, within, &[], files);
    let mut read_files = Vec::new();
    let mut spent = Spent::of(root);
    for listed in listing.files {
        let Some(kind) = kinds.built().get(listed.kind) else {
            continue;
        };
        let kind = kind.as_ref();
        let origin = Origin::Root(root.clone());
        let state = if let Some(why) = spent.over() {
            left_out(kind, origin, listed.path, listed.stamp, why)
        } else {
            let bytes = read_listed(files, root, &listed);
            read(kind, origin, listed.path, listed.stamp, bytes)
        };
        spent.take(state.weight);
        read_files.push(Arc::new(state));
    }
    (read_files, listing.said)
}

/// A problem of a file that no kind read, or of a folder, with where it stands in the order of a
/// snapshot.
#[derive(Clone, Debug)]
pub(crate) struct Said {
    /// The root.
    pub(crate) origin: Origin,
    /// The path below the root, or `None` for the root itself.
    pub(crate) path: Option<FilePath>,
    /// The problem.
    pub(crate) problem: Problem,
}

/// A file of a root that a kind reads.
#[derive(Clone, Debug)]
pub(crate) struct Listed {
    /// The index of the kind in the list of built kinds.
    pub(crate) kind: usize,
    /// Its path below the root.
    pub(crate) path: FilePath,
    /// Its stamp, where the system gave one.
    pub(crate) stamp: Option<Stamp>,
    /// In a repository, the place that the walk worked out for it, with no link on the way.
    pub(crate) place: Option<PathBuf>,
}

/// The bytes of a listed file: in a repository read at the place that the walk worked out,
/// following no link, and elsewhere by its path below the folder of its root.
pub(crate) fn read_listed(files: &dyn Files, root: &Root, listed: &Listed) -> io::Result<Vec<u8>> {
    match &listed.place {
        Some(place) => files.read_here(place),
        None => files.read(&listed.path.under(&root.folder())),
    }
}

/// The files of one root that kinds read, and what is said of the others.
#[derive(Clone, Debug, Default)]
pub(crate) struct Listing {
    /// The files to read, in the order in which they are read: those that a pattern names one by one, and
    /// then the others, each by their paths.
    pub(crate) files: Vec<Listed>,
    /// The problems of the files that are not read, and of the walk.
    pub(crate) said: Vec<Said>,
    /// The files of `before` that the walk may have missed: a file that it did not see and of
    /// which it does not know that it is gone.
    pub(crate) missed: BTreeSet<FilePath>,
}

/// The file of a root as a problem names it: the path of the system, its names joined one at a
/// time to the folder of the root, or `<shipped>/<path>` for a file shipped with Hive.
pub(crate) fn shown(origin: &Origin, path: &FilePath) -> String {
    match origin {
        Origin::Shipped => format!("<shipped>/{}", path.as_str()),
        Origin::Root(root) => path.under(&root.folder()).display().to_string(),
    }
}

/// Where an origin stands in the order of a snapshot.
pub(super) type Rank = (u8, PathBuf);

/// Where an origin stands in the order of a snapshot: shipped, then the home, then the kept
/// projects and the repositories by their folder.
pub(super) fn rank(origin: &Origin) -> Rank {
    match origin {
        Origin::Shipped => (0, PathBuf::new()),
        Origin::Root(Root::Home(folder)) => (1, folder.clone()),
        Origin::Root(root) => (2, root.folder()),
    }
}

/// A root, and whether it was one before it is asked for its folder. One that was not is a checkout
/// behind a link of a repository.
pub(crate) type Known = (Root, bool);

/// Roots that were asked for their folders.
pub(crate) struct Asked {
    /// The roots, each once, in the order of a snapshot.
    pub(crate) roots: Vec<Root>,
    /// The canonical path of each root asked for, in the order in which they were given: `None`
    /// for a checkout that is no root, since a link of a repository stands on its way.
    pub(crate) places: Vec<Option<PathBuf>>,
    /// The checkout of each root that is a repository, as the way to it ended.
    pub(crate) checkouts: BTreeMap<Root, Checkout>,
    /// What is said of the folders of the kept projects that the walk left out.
    pub(crate) said: Vec<Said>,
}

/// The roots asked for, each once, with the kept projects of each home. A root is its folder,
/// whatever spelling named it: two roots of one scope whose folders have one canonical path are
/// one, under the spelling that came first ([`Root::place`]). A kept project of `before`, the roots
/// of the snapshot before, stays one where the walk may have missed it. A checkout that was behind
/// a link stays so while nobody knows what stands there.
pub(crate) fn roots_of(
    kinds: &Kinds,
    roots: &[Known],
    before: &[Root],
    files: &dyn Files,
    asks: &Asks,
) -> Asked {
    // Each root is asked for its folder once, and not once for each other root.
    let mut known = BTreeSet::new();
    let (mut places, mut checkouts) = (Vec::new(), BTreeMap::new());
    let mut once: Vec<&Root> = Vec::new();
    let ways = Ways::new(files);
    for (root, was_one) in roots {
        let is_known = |checkout: &Option<Checkout>| {
            (checkout.as_ref()).is_none_or(|checkout| checkout.is_there().is_some())
        };
        let stands = root.stands(&ways, asks);
        let stands = stands.filter(|(_, checkout)| *was_one || is_known(checkout));
        let Some((place, checkout)) = stands else {
            places.push(None);
            continue;
        };
        if known.insert((root.in_repository(), root.scope(), place.clone())) {
            once.push(root);
            checkouts.extend(checkout.map(|checkout| (root.clone(), checkout)));
        }
        places.push(Some(place));
    }
    let mut all: BTreeSet<Root> = once.iter().copied().cloned().collect();
    let mut said = Vec::new();
    for root in once {
        if let Root::Home(home) = root {
            let (kept, stops) = kept_projects(kinds, home, before, files);
            all.extend(kept);
            said.extend(stops);
        }
    }
    Asked {
        roots: in_order(all),
        places,
        checkouts,
        said,
    }
}

/// Roots in the order of a snapshot: the home, then the kept projects and the repositories by
/// their folder.
pub(crate) fn in_order(roots: BTreeSet<Root>) -> Vec<Root> {
    let mut all: Vec<Root> = roots.into_iter().collect();
    all.sort_by_cached_key(|root| rank(&Origin::Root(root.clone())));
    all
}

/// The folders of the projects that the person keeps in a home: each folder below
/// `<home>/projects/` that holds `project.toml`. The walk enters no folder that a pattern of a kind
/// names, as `roles`: those are no project's name. A folder of `before` that the walk may have
/// missed is one of them still, unless its own listing has no `project.toml`.
fn kept_projects(
    kinds: &Kinds,
    home: &Path,
    before: &[Root],
    files: &dyn Files,
) -> (Vec<Root>, Vec<Said>) {
    let folders: BTreeSet<&'static str> = kinds
        .patterns()
        .iter()
        .filter_map(|(_, pattern)| pattern.folder())
        .collect();
    let projects = home.join(file::PROJECTS);
    let walk = file::walk(
        files,
        &projects,
        &|folder: &FilePath| {
            let last = folder.as_str().rsplit('/').next().unwrap_or_default();
            last != KEPT_FILE && !folders.contains(last)
        },
        None,
    );
    let is_gone = |folder: &FilePath| {
        let items = files.items(&folder.under(&projects));
        let is = |item: &file::Item| item.name == KEPT_FILE && !item.folder;
        items.is_ok_and(|items| !items.iter().any(is))
    };
    let missed = before.iter().filter_map(|root| match root {
        Root::Kept { home: of, path } if of == home => {
            let file = FilePath::new(&format!("{}/{KEPT_FILE}", path.as_str()))?;
            (walk.may_miss(&file) && !is_gone(path)).then(|| path.clone())
        }
        _ => None,
    });
    let found = walk.files.iter().filter_map(|found| {
        let (folder, name) = found.path.as_str().rsplit_once('/')?;
        (name == KEPT_FILE).then(|| FilePath::new(folder)).flatten()
    });
    let once: BTreeSet<FilePath> = found.chain(missed).collect();
    let kept: Vec<Root> = once
        .into_iter()
        .map(|path| Root::Kept {
            home: home.to_owned(),
            path,
        })
        .collect();
    let home_origin = Origin::Root(Root::Home(home.to_owned()));
    let below = |path: Option<FilePath>| {
        let joined = path.map_or_else(
            || file::PROJECTS.to_owned(),
            |path| format!("{}/{}", file::PROJECTS, path.as_str()),
        );
        FilePath::new(&joined)
    };
    let wrong = misnamed(&walk);
    let mut said: Vec<Said> = walk
        .stops
        .into_iter()
        .map(|stop| said_of_stop(&home_origin, stop, below))
        .collect();
    // A folder whose name no path can hold may hold a kept project, which is never passed over
    // without a word. In the folder of a kept project, the list of that project's root says it.
    let kept_folders: BTreeSet<&FilePath> = kept
        .iter()
        .filter_map(|root| match root {
            Root::Kept { path, .. } => Some(path),
            Root::Home(_) | Root::Repository(_) => None,
        })
        .collect();
    // A project file under a wrong name makes no project, which is never passed over either.
    for (path, is_folder) in wrong {
        let folder = path.as_str().rsplit_once('/').map(|(folder, _)| folder);
        let holds = |kept: &&FilePath| Some(kept.as_str()) == folder;
        if folder.is_some() && !kept_folders.iter().any(holds) {
            said.extend(below(Some(path)).map(|path| said_of_name(&home_origin, path, is_folder)));
        }
    }
    for unheld in &walk.unheld {
        let in_kept = unheld
            .folder
            .as_ref()
            .is_some_and(|folder| kept_folders.contains(folder));
        if !unheld.is_folder || in_kept {
            continue;
        }
        let shown = unheld
            .folder
            .as_ref()
            .map_or_else(|| projects.clone(), |folder| folder.under(&projects))
            .join(&unheld.name)
            .display()
            .to_string();
        said.push(Said {
            origin: home_origin.clone(),
            path: below(unheld.folder.clone()),
            problem: Problem::warning(
                &shown,
                1,
                1,
                Code::UnknownFile,
                "no project is kept in a folder of this name, which is not UTF-8 or holds a `\\`, and nothing in it is read",
            ),
        });
    }
    (kept, said)
}

/// The files whose name is the one of a project file but for its case, and the folders of that name,
/// each with whether it is a folder.
fn misnamed(walk: &file::Walk) -> Vec<(FilePath, bool)> {
    let is = |path: &&FilePath| {
        let last = path.as_str().rsplit('/').next().unwrap_or_default();
        last.eq_ignore_ascii_case(KEPT_FILE)
    };
    let read = |path: &FilePath| path.as_str().rsplit('/').next() == Some(KEPT_FILE);
    let files = walk.files.iter().map(|found| &found.path);
    let files = files.filter(is).filter(|path| !read(path));
    let folders = walk.folders.iter().filter(is);
    files
        .map(|path| (path.clone(), false))
        .chain(folders.map(|path| (path.clone(), true)))
        .collect()
}

/// What is said of a file or a folder that stands where a project file would, under its name but
/// for the case or as a folder: an error, since the project that it is meant to declare is none.
fn said_of_name(origin: &Origin, path: FilePath, is_folder: bool) -> Said {
    let message = if is_folder {
        format!(
            "a folder has the name of the project file, `{KEPT_FILE}`, so no project is read here"
        )
    } else {
        format!("a project file is named `{KEPT_FILE}`, in lower case, so this one is not read")
    };
    said_of(origin, path, Code::Unreadable, message, true)
}

/// What is said of what a walk left out, with the path below the root of a path below the folder
/// walked.
fn said_of_stop(
    origin: &Origin,
    stop: Stop,
    below: impl Fn(Option<FilePath>) -> Option<FilePath>,
) -> Said {
    match stop {
        Stop::Unreadable(path) => stopped(origin, below(path), Stopped::Unreadable),
        Stop::TooDeep(path) => stopped(origin, below(Some(path)), Stopped::TooDeep),
        Stop::TooMany => stopped(origin, below(None), Stopped::TooMany),
        Stop::Leaves(path) => stopped(origin, below(path), Stopped::Leaves),
        Stop::TooManyLinks(path) => stopped(origin, below(path), Stopped::TooManyLinks),
        Stop::TooManySteps(path) => stopped(origin, below(path), Stopped::TooManySteps),
    }
}

/// Why a walk left something out, as a problem says it.
enum Stopped {
    Unreadable,
    TooDeep,
    TooMany,
    Leaves,
    TooManyLinks,
    TooManySteps,
}

/// The problem of a folder or a file that a walk left out: a warning, or an error where it leaves
/// its checkout.
fn stopped(origin: &Origin, path: Option<FilePath>, why: Stopped) -> Said {
    let shown = match (&path, origin) {
        (Some(path), _) => shown(origin, path),
        (None, Origin::Root(root)) => root.folder().display().to_string(),
        (None, Origin::Shipped) => "<shipped>".to_owned(),
    };
    let message = match why {
        Stopped::Unreadable => {
            "the folder could not be listed, and its files are not read".to_owned()
        }
        Stopped::TooDeep => {
            format!("the folder is more than {MOST_DEPTH} folders below its root, and is not read")
        }
        Stopped::TooMany => format!(
            "the folder holds more than {MOST_FILES} files and links, and the rest are not read"
        ),
        Stopped::Leaves => {
            "the link leads out of its checkout, and nothing is asked of where it leads: a link in `.hive/` points within its checkout alone".to_owned()
        }
        Stopped::TooManyLinks => format!(
            "the link leads through more than {MOST_LINKS} links, as round a loop, and is not read"
        ),
        Stopped::TooManySteps => format!(
            "the link is not read: with it the links of the checkout take more than {MOST_STEPS} steps together, the most that Hive takes along them"
        ),
    };
    let problem = match why {
        Stopped::Leaves => Problem::error(&shown, 1, 1, Code::LeavesCheckout, message),
        Stopped::TooManyLinks | Stopped::TooManySteps => {
            Problem::error(&shown, 1, 1, Code::Unreadable, message)
        }
        Stopped::Unreadable | Stopped::TooDeep | Stopped::TooMany => {
            Problem::warning(&shown, 1, 1, Code::Unreadable, message)
        }
    };
    Said {
        origin: origin.clone(),
        path,
        problem,
    }
}

/// The files of one root (the module doc of `crate::registry`, step 2): the files that a kind of
/// its scope reads, and a problem for each personal file inside a repository, each file of a later
/// kind, and each file that no kind reads in a folder that a pattern names, or at the top with the
/// ending of a definition. `before` has the files of the root that the snapshot before holds, of
/// which the listing says which it may have missed. `within` is the checkout of a repository, whose
/// files stay within it: it is known by its canonical path and by the spelling that named the root.
/// The home and a kept folder are the person's own, and their links lead wherever they lead.
pub(crate) fn list(
    kinds: &Kinds,
    root: &Root,
    within: Option<&Checkout>,
    before: &[&FilePath],
    files: &dyn Files,
) -> Listing {
    let scope = root.scope();
    let in_repository = root.in_repository();
    let built_personal = kinds
        .built()
        .iter()
        .filter(|kind| kind.personal() && in_repository)
        .flat_map(|kind| {
            let name = kind.name();
            kind.layout()
                .patterns
                .iter()
                .map(move |pattern| (name, *pattern))
        });
    let personal: Vec<(&'static str, crate::kind::Pattern)> = kinds
        .later_kinds()
        .iter()
        .filter(|later| later.personal && in_repository)
        .flat_map(|later| {
            later
                .patterns
                .iter()
                .map(move |pattern| (later.kind, *pattern))
        })
        .chain(built_personal)
        .collect();
    let named: BTreeSet<&'static str> = kinds
        .patterns()
        .iter()
        .filter(|(_, pattern)| pattern.scope == scope)
        .chain(personal.iter())
        .filter_map(|(_, pattern)| pattern.folder())
        .collect();
    let enter = |folder: &FilePath| {
        let folder = folder.as_str();
        named.iter().any(|named| {
            *named == folder
                || named
                    .strip_prefix(folder)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    // What a pattern names one by one is listed first, so that no number of other files hides it.
    let one_by_one: Vec<crate::kind::Pattern> = kinds
        .patterns()
        .iter()
        .map(|(_, pattern)| *pattern)
        .filter(|pattern| pattern.is_one())
        .collect();
    let first = |path: &FilePath| {
        let mut patterns = one_by_one.iter();
        patterns.any(|pattern| pattern.fits(scope, path))
    };
    let origin = Origin::Root(root.clone());
    let walk = file::walk_first(files, &root.folder(), &first, &enter, within);
    let mut listing = Listing::default();
    let seen: BTreeSet<&FilePath> = walk.files.iter().map(|found| &found.path).collect();
    let missed = before.iter().copied();
    let missed = missed.filter(|path| !seen.contains(path) && walk.may_miss(path));
    listing.missed = missed.cloned().collect();
    // A project file under a wrong name at the top of a root where one is read.
    let has_file = seen.iter().any(|path| path.as_str() == KEPT_FILE);
    let of_name: Vec<(FilePath, bool)> = if has_file || matches!(root, Root::Home(_)) {
        Vec::new()
    } else {
        let at_top = |(path, _): &(FilePath, bool)| !path.as_str().contains('/');
        misnamed(&walk).into_iter().filter(at_top).collect()
    };
    for (path, is_folder) in &of_name {
        let said = said_of_name(&origin, path.clone(), *is_folder);
        listing.said.push(said);
    }
    for found in walk.files {
        let path = found.path;
        if of_name.iter().any(|(of, _)| *of == path) {
            continue;
        }
        if let Some((kind, _)) = personal
            .iter()
            .find(|(_, pattern)| pattern.fits_path(&path))
        {
            let message = format!(
                "a file of {kind} is personal and is not read inside a repository: it belongs in the home, `~/.hive/`"
            );
            listing
                .said
                .push(said_of(&origin, path, Code::PersonalFile, message, true));
            continue;
        }
        let built = kinds.built().iter().position(|kind| {
            kind.layout()
                .patterns
                .iter()
                .any(|pattern| pattern.fits(scope, &path))
        });
        if let Some(kind) = built {
            listing.files.push(Listed {
                kind,
                path,
                stamp: found.stamp,
                place: found.place,
            });
            continue;
        }
        let later = kinds.later_kinds().iter().find(|later| {
            later
                .patterns
                .iter()
                .any(|pattern| pattern.fits(scope, &path))
        });
        if let Some(later) = later {
            let message = format!(
                "a file of the kind {}, which block {} builds: it is not read yet",
                later.kind, later.block
            );
            listing
                .said
                .push(said_of(&origin, path, Code::NotBuilt, message, false));
            continue;
        }
        let (folder, name) = path
            .as_str()
            .rsplit_once('/')
            .unwrap_or(("", path.as_str()));
        let ending = name.rsplit_once('.').map(|(_, ending)| ending);
        let named_folder = !folder.is_empty() && named.contains(folder);
        let definition_at_top =
            folder.is_empty() && ending.is_some_and(|ending| DEFINITION_ENDINGS.contains(&ending));
        if named_folder || definition_at_top {
            let message = if ending == Some("yml") {
                "no kind of definition reads a file of this name here: a YAML file ends in `.yaml`"
            } else {
                "no kind of definition reads a file of this name here"
            };
            listing.said.push(said_of(
                &origin,
                path,
                Code::UnknownFile,
                message.to_owned(),
                false,
            ));
        }
    }
    // A name that no path can hold is said where a file of its name would be: in a folder that a
    // pattern names, or at the top with the ending of a definition. A folder of such a name is
    // said at the top and in a folder that a pattern names, since nothing in it is read.
    let folder_of_root = root.folder();
    for Unheld {
        folder,
        name,
        is_folder,
    } in walk.unheld
    {
        let ending = name.rsplit_once('.').map(|(_, ending)| ending);
        let said = match &folder {
            Some(folder) => named.contains(folder.as_str()),
            None => is_folder || ending.is_some_and(|ending| DEFINITION_ENDINGS.contains(&ending)),
        };
        if !said {
            continue;
        }
        let shown = folder
            .as_ref()
            .map_or_else(
                || folder_of_root.clone(),
                |folder| folder.under(&folder_of_root),
            )
            .join(&name)
            .display()
            .to_string();
        let message = if is_folder {
            "no kind of definition reads a folder of this name, which is not UTF-8 or holds a `\\`, and nothing in it is read"
        } else {
            "no kind of definition reads a file of this name, which is not UTF-8 or holds a `\\`, and it is not read"
        };
        listing.said.push(Said {
            origin: origin.clone(),
            path: folder,
            problem: Problem::warning(&shown, 1, 1, Code::UnknownFile, message),
        });
    }
    for stop in walk.stops {
        listing.said.push(said_of_stop(&origin, stop, |path| path));
    }
    // A stable sort of what the walk gave by path.
    listing.files.sort_by_key(|listed| !first(&listed.path));
    listing
}

/// A problem about a file as a whole.
fn said_of(origin: &Origin, path: FilePath, code: Code, message: String, error: bool) -> Said {
    let shown = shown(origin, &path);
    let problem = if error {
        Problem::error(&shown, 1, 1, code, message)
    } else {
        Problem::warning(&shown, 1, 1, code, message)
    };
    Said {
        origin: origin.clone(),
        path: Some(path),
        problem,
    }
}

/// The files that the built kinds ship, read, and an error for a shipped file whose path is none.
pub(crate) fn shipped(kinds: &Kinds) -> (Vec<Arc<FileState>>, Vec<Said>) {
    let mut read_files = Vec::new();
    let mut refused = Vec::new();
    for kind in kinds.built() {
        for Shipped { path, text } in kind.shipped() {
            let Some(path) = FilePath::new(path) else {
                let message = format!(
                    "the kind {} ships a file at a path that is none",
                    kind.name()
                );
                refused.push(Said {
                    origin: Origin::Shipped,
                    path: None,
                    problem: Problem::error("<shipped>", 1, 1, Code::Unreadable, message),
                });
                continue;
            };
            read_files.push(Arc::new(read(
                kind.as_ref(),
                Origin::Shipped,
                path,
                None,
                Ok(text.as_bytes().to_vec()),
            )));
        }
    }
    (read_files, refused)
}

/// The state of a file of which nothing is known but where it stands.
fn unread(kind: &dyn Erased, origin: Origin, path: FilePath, stamp: Option<Stamp>) -> FileState {
    let shown = shown(&origin, &path);
    FileState {
        kind: kind.name(),
        rank: rank(&origin),
        origin,
        path,
        shown,
        stamp,
        settled: AtomicBool::new(false),
        bytes: None,
        version: None,
        loaded: None,
        places: Places::new(),
        problems: Vec::new(),
        weight: Weight::default(),
    }
}

/// A file that is not read, since those before it reached a bound of a checkout (`super::spent`): it does not
/// load, and its one problem says why.
pub(super) fn left_out(
    kind: &dyn Erased,
    origin: Origin,
    path: FilePath,
    stamp: Option<Stamp>,
    why: String,
) -> FileState {
    let mut state = unread(kind, origin, path, stamp);
    let at = Place::START;
    let problem = Problem::error(&state.shown, at.line, at.column, Code::TooLarge, why);
    state.problems.push(problem);
    state
}

/// Reads one file of a kind from its bytes (the module doc of `crate::registry`, step 3): its
/// text, its version, its fields in its format and the definition its kind makes. A problem keeps
/// it out, and the state says so, with no more problems than are said of one file ([`bounded`]).
pub(crate) fn read(
    kind: &dyn Erased,
    origin: Origin,
    path: FilePath,
    stamp: Option<Stamp>,
    bytes: io::Result<Vec<u8>>,
) -> FileState {
    let mut state = unread(kind, origin, path, stamp);
    state.bytes = bytes.as_deref().ok().map(digest_of);
    let length = bytes.as_deref().map_or(0, <[u8]>::len);
    state.weight = Weight::of(length, 0);
    let whole = |code: Code, at: Place, message: String| {
        Problem::error(&state.shown, at.line, at.column, code, message)
    };
    let text = match bytes {
        Err(error) if file::NotAFile::is(&error) => Err(whole(
            Code::Unreadable,
            Place::START,
            "the file is no regular file, as a pipe, a socket or a device, and is not read"
                .to_owned(),
        )),
        Err(error) => Err(whole(
            Code::Unreadable,
            Place::START,
            format!("the file could not be read: {}", error.kind()),
        )),
        Ok(bytes) if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MOST_BYTES => Err(whole(
            Code::TooLarge,
            Place::START,
            format!("the file is longer than {MOST_BYTES} bytes, the most a definition may be"),
        )),
        Ok(bytes) => file::text_of(&bytes).map_err(|not_text| {
            whole(
                Code::NotText,
                not_text.at,
                "the file is not UTF-8 text from here on".to_owned(),
            )
        }),
    };
    let text = match text {
        Ok(text) => text,
        Err(problem) => {
            state.problems.push(problem);
            return state;
        }
    };
    let version = version_of(&text);
    let source = Source {
        origin: &state.origin,
        path: &state.path,
        shown: &state.shown,
    };
    let tried = kind.load(&text, &source, &version);
    // The text has one kind of line end, so a checkout weighs the same whichever its files have.
    state.weight = Weight::of(text.len(), tried.entries);
    match tried.made {
        Ok(made) => {
            state.version = Some(version);
            state.loaded = Some(made.loaded);
            state.places = made.places;
        }
        Err(problems) => state.problems = bounded(problems),
    }
    state
}

/// The snapshot of the files that were read and what was said of the others (the module doc of
/// `crate::registry`, steps 4 and 5): the files and the problems in the order of a snapshot, then
/// the problems of the checks near each root, in the order of the roots, then those of every kind's checks
/// over all roots, in the order of the kinds, and those that are kept (`super::kept`) after the others, no more
/// of one file than are said ([`bounded`]). The snapshot
/// keeps what was said, for a checkout that is added later (`scan::with_roots`). `before` is the snapshot
/// that it follows, where there is one: what the checks near a root said there stands where they would see
/// the same files (`super::near`).
pub(super) fn assemble(
    kinds: &Kinds,
    roots: Vec<Root>,
    checkouts: BTreeMap<Root, Lies>,
    mut read_files: Vec<Arc<FileState>>,
    said: Vec<Said>,
    before: Option<&Snapshot>,
) -> Snapshot {
    read_files.sort_by(|one, other| (&one.rank, &one.path).cmp(&(&other.rank, &other.path)));
    let ranks: Vec<Rank> = said.iter().map(|said| rank(&said.origin)).collect();
    let of_files = read_files.iter().flat_map(|file| {
        let place = (&file.rank, file.path.as_str());
        file.problems.iter().map(move |problem| (place, problem))
    });
    let of_said = said.iter().zip(&ranks).map(|(said, rank)| {
        let path = said.path.as_ref().map_or("", FilePath::as_str);
        ((rank, path), &said.problem)
    });
    let mut problems: Vec<((&Rank, &str), &Problem)> = of_files.chain(of_said).collect();
    // A stable sort: the problems of one file stay in the order its reader found them.
    problems.sort_by_key(|(place, _)| *place);
    let problems = problems.into_iter().map(|(_, problem)| problem.clone());
    let mut snapshot = Snapshot {
        problems: problems.collect(),
        files: read_files,
        roots,
        checkouts,
        said,
        near: near::Said::new(),
        of_files: 0,
        kept: kept::Said::new(),
    };
    snapshot.of_files = snapshot.problems.len();
    let mut across = Vec::new();
    for kind in kinds.built() {
        kind.check(&snapshot, &mut across);
    }
    snapshot.near = near::said(kinds, &snapshot, before);
    snapshot.kept = kept::said(kinds, &snapshot, before);
    let roots = [Origin::Shipped].into_iter();
    let roots = roots.chain(snapshot.roots.iter().cloned().map(Origin::Root));
    let of_near = roots.filter_map(|origin| snapshot.near.get(&origin));
    let of_near: Vec<Problem> = of_near.flat_map(|said| said.iter().cloned()).collect();
    snapshot.problems.extend(of_near);
    snapshot.problems.extend(bounded(across));
    let of_kinds = kinds.built().iter();
    let of_kinds = of_kinds.filter_map(|kind| snapshot.kept.get(kind.name()));
    let of_kinds: Vec<Problem> = of_kinds.flat_map(|said| said.iter().cloned()).collect();
    snapshot.problems.extend(of_kinds);
    snapshot
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use schemars::JsonSchema;
    use serde::Deserialize;

    use super::*;
    use crate::file::{Item, Memory, Scope};
    use crate::format::Format;
    use crate::kind::{FileOf, Kind, Later, Layout, Loaded, Pattern};
    use crate::problem::Severity;

    /// A stand-in kind: a note, `notes/*.toml` in both scopes, with a title that is not empty and
    /// unique across files.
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

        fn make(&self, fields: NoteFields, file: &FileOf<'_>) -> Result<String, Vec<Problem>> {
            if fields.title.is_empty() {
                return Err(vec![file.problem(
                    "title",
                    Code::WrongValue,
                    "`title` is a text that is not empty",
                )]);
            }
            Ok(fields.title)
        }

        fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
            let all = snapshot.all::<Self>();
            for (index, later) in all.iter().enumerate() {
                if all[..index]
                    .iter()
                    .any(|earlier| earlier.definition == later.definition)
                {
                    problems.push(snapshot.problem(
                        &later.origin,
                        &later.path,
                        "title",
                        Code::DuplicateName,
                        "`title` is unique across the notes",
                    ));
                }
            }
        }
    }

    /// The kinds of the tests: the note, and a later kind of accounts that is personal.
    fn kinds() -> Kinds {
        Kinds::new().with(NoteKind).later(Later {
            kind: "accounts",
            block: "B31",
            patterns: &[Pattern {
                scope: Scope::Installation,
                glob: "accounts.toml",
            }],
            personal: true,
        })
    }

    /// The codes of the problems of a snapshot, by the end of their file's path and their line.
    fn codes(snapshot: &Snapshot) -> Vec<(String, u32, Code, Severity)> {
        snapshot
            .problems()
            .iter()
            .map(|problem| {
                let file = problem.file.replace('\\', "/");
                let tail = file.rsplit('/').take(2).collect::<Vec<_>>();
                (
                    format!("{}/{}", tail.get(1).unwrap_or(&""), tail[0]),
                    problem.line,
                    problem.code,
                    problem.severity,
                )
            })
            .collect()
    }

    /// Writes files below a folder.
    fn write_all(memory: &Memory, folder: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let file = path
                .split('/')
                .fold(folder.to_owned(), |file, name| file.join(name));
            memory.write(&file, text.as_bytes());
        }
    }

    #[test]
    fn a_file_no_pattern_fits_in_a_named_folder_is_unknown_file() {
        let memory = Memory::new();
        let home = Path::new("home");
        write_all(
            &memory,
            home,
            &[
                ("notes/a.toml", "title = \"a\"\n"),
                ("notes/b.md", "# b\n"),
                ("notes/c.yml", "title: c\n"),
                ("other/d.toml", "title = \"d\"\n"),
            ],
        );
        let snapshot = load(&kinds(), &[Root::Home(home.to_owned())], &memory);
        assert_eq!(
            codes(&snapshot),
            [
                (
                    "notes/b.md".to_owned(),
                    1,
                    Code::UnknownFile,
                    Severity::Warning
                ),
                (
                    "notes/c.yml".to_owned(),
                    1,
                    Code::UnknownFile,
                    Severity::Warning
                ),
            ]
        );
        assert!(snapshot.problems()[1].message.contains("`.yaml`"));
        assert_eq!(snapshot.files(), 1);
    }

    /// Files whose folders hold besides a name that is not UTF-8, as `lossy`.
    struct Lossy(Memory, Vec<(PathBuf, &'static str)>);

    impl Files for Lossy {
        fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
            let mut items = self.0.items(folder)?;
            for (at, name) in &self.1 {
                if at == folder {
                    items.push(Item {
                        name: (*name).to_owned(),
                        lossy: true,
                        link: false,
                        folder: false,
                        stamp: None,
                    });
                }
            }
            Ok(items)
        }

        fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
            self.0.stamp(file)
        }

        fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
            self.0.read(file)
        }

        fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
            self.0.canonical(path)
        }
    }

    #[test]
    fn a_name_that_no_path_can_hold_is_said_where_a_definition_could_stand() {
        let memory = Memory::new();
        let home = Path::new("home");
        write_all(
            &memory,
            home,
            &[
                ("notes/a.toml", "title = \"a\"\n"),
                ("other/b.toml", "title = \"b\"\n"),
            ],
        );
        let names = vec![
            (home.join("notes"), "\u{fffd}x.toml"),
            (home.join("other"), "\u{fffd}y.toml"),
            (home.to_owned(), "\u{fffd}z.toml"),
            (home.to_owned(), "\u{fffd}hive.db"),
        ];
        // And a name with a `\`, which a file of Unix may hold.
        memory.write(&home.join("notes").join("c\\d.toml"), b"title = \"c\"\n");
        let files = Lossy(memory, names);
        let snapshot = load(&kinds(), &[Root::Home(home.to_owned())], &files);
        let said: Vec<(String, Code, Severity)> = snapshot
            .problems()
            .iter()
            .map(|problem| (problem.file.clone(), problem.code, problem.severity))
            .collect();
        let shown = |path: &str| {
            path.split('/')
                .fold(PathBuf::new(), |file, name| file.join(name))
                .display()
                .to_string()
        };
        let mut wanted = vec![(
            shown("home/\u{fffd}z.toml"),
            Code::UnknownFile,
            Severity::Warning,
        )];
        if cfg!(unix) {
            // Windows reads a `\` as a separator, so the memory holds a folder `c` there.
            wanted.push((
                shown("home/notes/c\\d.toml"),
                Code::UnknownFile,
                Severity::Warning,
            ));
        }
        wanted.push((
            shown("home/notes/\u{fffd}x.toml"),
            Code::UnknownFile,
            Severity::Warning,
        ));
        assert_eq!(said, wanted);
        assert_eq!(snapshot.files(), 1);
    }

    #[test]
    fn the_daemons_own_files_at_the_top_are_passed_over() {
        let memory = Memory::new();
        let home = Path::new("home");
        write_all(
            &memory,
            home,
            &[
                ("api.json", "{}"),
                ("hive.db", "\u{0}"),
                ("hive.db-wal", ""),
                ("logs/daemon.log", ""),
                ("settings.toml", "a = 1\n"),
                ("notes.md", "# notes\n"),
            ],
        );
        let snapshot = load(&kinds(), &[Root::Home(home.to_owned())], &memory);
        assert_eq!(
            codes(&snapshot),
            [
                (
                    "home/notes.md".to_owned(),
                    1,
                    Code::UnknownFile,
                    Severity::Warning
                ),
                (
                    "home/settings.toml".to_owned(),
                    1,
                    Code::UnknownFile,
                    Severity::Warning
                ),
            ]
        );
        assert_eq!(snapshot.files(), 0);
    }

    /// Files that give no answer, as those of a drive that is away.
    struct Silent;

    impl Files for Silent {
        fn items(&self, _: &Path) -> io::Result<Vec<Item>> {
            Err(io::ErrorKind::TimedOut.into())
        }

        fn stamp(&self, _: &Path) -> io::Result<Option<Stamp>> {
            Err(io::ErrorKind::TimedOut.into())
        }

        fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
            Err(io::ErrorKind::TimedOut.into())
        }

        fn canonical(&self, _: &Path) -> io::Result<PathBuf> {
            Err(io::ErrorKind::TimedOut.into())
        }
    }

    /// A checkout that gives no answer is a root, so that the reason is said, unless it was none
    /// for a link.
    #[test]
    fn a_checkout_that_gives_no_answer_is_what_it_was() {
        let shop = Root::Repository(PathBuf::from("shop"));
        for asks in [Asks::AsNamed, Asks::ByItsWay(file::Whose::default())] {
            for was_one in [true, false] {
                let known = [(shop.clone(), was_one)];
                let Asked { roots, places, .. } = roots_of(&kinds(), &known, &[], &Silent, &asks);
                assert_eq!(!roots.is_empty(), was_one, "{asks:?}");
                assert_eq!(places[0].is_some(), was_one, "{asks:?}");
            }
        }
    }

    /// Files whose folders list their entries in the opposite order.
    struct Reversed(Memory);

    impl Files for Reversed {
        fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
            let mut items = self.0.items(folder)?;
            items.reverse();
            Ok(items)
        }

        fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
            self.0.stamp(file)
        }

        fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
            self.0.read(file)
        }

        fn canonical(&self, folder: &Path) -> io::Result<PathBuf> {
            self.0.canonical(folder)
        }
    }

    /// Each file of a snapshot by its origin, its path and its version.
    type Held = Vec<(Origin, String, Option<String>)>;

    /// What a snapshot holds, to compare two.
    fn held(snapshot: &Snapshot) -> (Held, Vec<Problem>, Vec<Root>) {
        let files = snapshot
            .files
            .iter()
            .map(|file| {
                (
                    file.origin.clone(),
                    file.path.as_str().to_owned(),
                    file.version
                        .as_ref()
                        .map(|version| version.as_str().to_owned()),
                )
            })
            .collect();
        (
            files,
            snapshot.problems().to_vec(),
            snapshot.roots().to_vec(),
        )
    }

    #[test]
    fn one_set_of_files_gives_one_snapshot_whatever_the_order() {
        let files: [(&str, &str); 7] = [
            ("home/notes/b.toml", "title = \"same\"\n"),
            ("home/notes/a.toml", "title = \"a\"\n"),
            ("home/projects/zeta/project.toml", ""),
            ("home/projects/zeta/notes/z.toml", "title = \"same\"\n"),
            ("home/projects/alpha/project.toml", ""),
            ("home/projects/alpha/notes/y.toml", "title = \"\"\n"),
            ("work/repo/.hive/notes/x.toml", "title = \"x\"\n"),
        ];
        let roots = [
            Root::Repository(Path::new("work").join("repo")),
            Root::Home(PathBuf::from("home")),
        ];
        let forwards = Memory::new();
        write_all(&forwards, Path::new(""), &files);
        let backwards = Memory::new();
        let mut reversed_files = files;
        reversed_files.reverse();
        write_all(&backwards, Path::new(""), &reversed_files);

        let one = load(&kinds(), &roots, &forwards);
        let mut other_roots = roots.clone();
        other_roots.reverse();
        let other = load(&kinds(), &other_roots, &Reversed(backwards));
        assert_eq!(held(&one), held(&other));

        // The order of a snapshot: the home, then the kept projects and the repository by folder.
        let paths: Vec<String> = one
            .all::<NoteKind>()
            .iter()
            .map(|loaded| {
                loaded
                    .path
                    .under(&folder_of(&loaded.origin))
                    .display()
                    .to_string()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(
            paths,
            [
                "home/notes/a.toml",
                "home/notes/b.toml",
                "home/projects/zeta/notes/z.toml",
                "work/repo/.hive/notes/x.toml",
            ]
        );
        assert_eq!(
            one.roots(),
            [
                Root::Home(PathBuf::from("home")),
                kept("home", "alpha"),
                kept("home", "zeta"),
                Root::Repository(Path::new("work").join("repo")),
            ]
        );
        // The problems of the files come in the order of the files, then the checks across files.
        assert_eq!(
            codes(&one),
            [
                (
                    "notes/y.toml".to_owned(),
                    1,
                    Code::WrongValue,
                    Severity::Error
                ),
                (
                    "alpha/project.toml".to_owned(),
                    1,
                    Code::UnknownFile,
                    Severity::Warning
                ),
                (
                    "zeta/project.toml".to_owned(),
                    1,
                    Code::UnknownFile,
                    Severity::Warning
                ),
                (
                    "notes/z.toml".to_owned(),
                    1,
                    Code::DuplicateName,
                    Severity::Error
                ),
            ]
        );
    }

    /// The root of a project kept in a home, by its path below the home's `projects` folder.
    fn kept(home: &str, path: &str) -> Root {
        Root::Kept {
            home: PathBuf::from(home),
            path: FilePath::new(path).unwrap_or_else(|| panic!("{path:?} is a path")),
        }
    }

    /// The folder of an origin.
    fn folder_of(origin: &Origin) -> PathBuf {
        match origin {
            Origin::Root(root) => root.folder(),
            Origin::Shipped => PathBuf::new(),
        }
    }

    #[test]
    fn a_file_in_error_stays_out_and_the_others_load() {
        let memory = Memory::new();
        let home = Path::new("home");
        let good = "title = \"good\"\n";
        write_all(
            &memory,
            home,
            &[
                ("notes/broken.toml", "title = \n"),
                ("notes/empty.toml", "\n\ntitle = \"\"\n"),
                ("notes/good.toml", good),
                ("notes/unknown.toml", "title = \"u\"\ncolour = 1\n"),
            ],
        );
        memory.write(
            &home.join("notes").join("binary.toml"),
            b"title = \"\xFF\"\n",
        );
        let big = format!("title = \"{}\"\n", "a".repeat(300_000));
        memory.write(&home.join("notes").join("big.toml"), big.as_bytes());

        let snapshot = load(&kinds(), &[Root::Home(home.to_owned())], &memory);
        let loaded: Vec<&Loaded<String>> = snapshot.all::<NoteKind>();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].definition, "good");
        assert_eq!(loaded[0].version, version_of(good));
        let origin = Origin::Root(Root::Home(home.to_owned()));
        let path = FilePath::new("notes/good.toml").unwrap_or_else(|| unreachable!());
        assert_eq!(snapshot.version(&origin, &path), Some(&version_of(good)));
        assert!(snapshot.find::<NoteKind>(&origin, &path).is_some());
        let broken = FilePath::new("notes/broken.toml").unwrap_or_else(|| unreachable!());
        assert_eq!(snapshot.version(&origin, &broken), None);
        assert_eq!(snapshot.files(), 6);
        assert_eq!(
            codes(&snapshot),
            [
                (
                    "notes/big.toml".to_owned(),
                    1,
                    Code::TooLarge,
                    Severity::Error
                ),
                (
                    "notes/binary.toml".to_owned(),
                    1,
                    Code::NotText,
                    Severity::Error
                ),
                (
                    "notes/broken.toml".to_owned(),
                    1,
                    Code::Syntax,
                    Severity::Error
                ),
                (
                    "notes/empty.toml".to_owned(),
                    3,
                    Code::WrongValue,
                    Severity::Error
                ),
                (
                    "notes/unknown.toml".to_owned(),
                    2,
                    Code::UnknownKey,
                    Severity::Error
                ),
            ]
        );
    }

    #[test]
    fn a_personal_file_in_a_repository_is_refused_and_in_the_home_waits_for_its_block() {
        let memory = Memory::new();
        write_all(
            &memory,
            Path::new(""),
            &[
                ("home/accounts.toml", "[x]\n"),
                ("repo/.hive/accounts.toml", "[x]\n"),
                ("repo/.hive/project.toml", ""),
            ],
        );
        let roots = [
            Root::Home(PathBuf::from("home")),
            Root::Repository(PathBuf::from("repo")),
        ];
        let snapshot = load(&kinds(), &roots, &memory);
        assert_eq!(
            codes(&snapshot),
            [
                (
                    "home/accounts.toml".to_owned(),
                    1,
                    Code::NotBuilt,
                    Severity::Warning
                ),
                (
                    ".hive/accounts.toml".to_owned(),
                    1,
                    Code::PersonalFile,
                    Severity::Error
                ),
                (
                    ".hive/project.toml".to_owned(),
                    1,
                    Code::UnknownFile,
                    Severity::Warning
                ),
            ]
        );
    }

    #[test]
    fn the_folders_of_the_kinds_are_no_kept_project() {
        let memory = Memory::new();
        write_all(
            &memory,
            Path::new("home"),
            &[
                ("projects/project.toml", ""),
                ("projects/notes/project.toml", ""),
                ("projects/clients/project.toml", ""),
                ("projects/clients/acme/project.toml", ""),
                ("projects/clients/notes/x/project.toml", ""),
                ("projects/loose/router.toml", ""),
            ],
        );
        let home = [(Root::Home(PathBuf::from("home")), true)];
        let Asked { roots, said, .. } = roots_of(&kinds(), &home, &[], &memory, &Asks::AsNamed);
        assert_eq!(
            roots,
            [
                Root::Home(PathBuf::from("home")),
                kept("home", "clients"),
                kept("home", "clients/acme"),
            ]
        );
        let projects = Path::new("home").join("projects");
        assert_eq!(roots[2].folder(), projects.join("clients").join("acme"));
        assert!(said.is_empty());
    }

    #[test]
    fn a_shipped_file_comes_first_and_is_versioned() {
        struct Shipping;
        impl Kind for Shipping {
            type Fields = NoteFields;
            type Definition = String;
            const NAME: &'static str = "note";
            fn layout(&self) -> Layout {
                NoteKind.layout()
            }
            fn make(&self, fields: NoteFields, file: &FileOf<'_>) -> Result<String, Vec<Problem>> {
                NoteKind.make(fields, file)
            }
            fn shipped(&self) -> &'static [Shipped] {
                &[Shipped {
                    path: "notes/shipped.toml",
                    text: "title = \"shipped\"\n",
                }]
            }
        }
        let memory = Memory::new();
        memory.write(
            &Path::new("home").join("notes").join("a.toml"),
            b"title = \"a\"\n",
        );
        let snapshot = load(
            &Kinds::new().with(Shipping),
            &[Root::Home(PathBuf::from("home"))],
            &memory,
        );
        let all = snapshot.all::<Shipping>();
        assert_eq!(
            all.iter()
                .map(|loaded| loaded.definition.as_str())
                .collect::<Vec<_>>(),
            ["shipped", "a"]
        );
        assert_eq!(all[0].origin, Origin::Shipped);
        assert_eq!(all[0].version, version_of("title = \"shipped\"\n"));
        let path = FilePath::new("notes/shipped.toml").unwrap_or_else(|| unreachable!());
        assert_eq!(
            snapshot.shown(&Origin::Shipped, &path),
            Some("<shipped>/notes/shipped.toml")
        );
        // The type that a kind's loader gives is the one that the snapshot finds.
        assert_eq!(
            kinds().built()[0].loaded_type(),
            core::any::TypeId::of::<Loaded<String>>()
        );
    }
}
