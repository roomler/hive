//! The definition files that a piece of work is placed by and held to, for the place that it runs in
//! ([`stands`]).
//!
//! The limits of a project are what every loaded checkout of it says, and the file of a checkout
//! only tightens what the others say (`hive_router::enforce::files`). So before the work is weighed
//! the registry is given
//!
//! - **the checkout that the work runs in**, whose project file and routes are the work's own, and
//! - **the main checkout of its repository**, where the work runs in a worktree. A session writes in
//!   its own worktree, so where that one were the only checkout loaded, the session could write the
//!   limits that hold it. The files of the main checkout then stand beside it. They are read first, since the
//!   project file of a worktree gives way to them, and the first place that a project has is the one that is kept.
//!
//! The main checkout is the folder that holds the `.git` that the worktrees of the repository share.
//! A repository with no such folder, as a bare one, has none, and the file of the worktree stands
//! alone. It is asked at the folder that the work runs in and at each folder above it, up to its top
//! and never past that, whatever the worktree holds at any of them. So a project whose file a session
//! took out of its worktree, or whose id it changed there, is loaded all the same, and the project that
//! the main checkout has nearest to the work is named beside the own one ([`Stands::mains`]).
//!
//! **Which repository a folder is a worktree of** is what git said of it at any time since the daemon
//! started ([`Worktrees`]), since a session can make a `.git` of its own there. So a folder may have
//! several main checkouts, and each is asked. It can put a link in the place of its folder as well, or
//! name its folder by a link, or by a short name of Windows, where git names the worktree by its path. So
//! the worktree is looked for by the path that the tree recorded and by each one that a link in it leads
//! to, also where the folder is gone ([`ways`]). Where none of these leads into the worktree that git
//! named, as where that link itself is gone, its main checkout is asked at its top.
//! What git says is what the log recorded as a session started there. The hub tells it as the log takes the
//! start ([`Grounds::met`]), before a later session is recorded with another word, and the next reading looks
//! it up on the disk. After a restart the last word of git stands alone.
//!
//! **The projects above the work in its own checkout** hold it as well, so each of them is loaded too, up to
//! the top of the repository. In a worktree these are the ones at a folder where no main checkout has one, as
//! those that a branch brings. Where a main checkout has one its file stands, whatever the worktree says there.
//!
//! **What may be asked for.** The log names the folder, or says which one a hook named where the name holds a
//! value of the vault ([`super::came`]), and a session can put a link in its place, so the
//! daemon reads by the files of [`super::near`]: a path that leads to another machine is not asked for, and
//! is held by the main checkout, like a folder that is gone.
//!
//! **What stays open.** A session that gives a folder below the top of its worktree another name and
//! another id works in a place that the main checkout does not have, and nothing says which folder it
//! was. The projects above it hold the work then, and the one that was there does not. A worktree that is
//! gone whole, and that the session named in other cases of letters than git where a file system takes
//! both for one, is not known for the same: nothing can resolve it any more. In a folder of no repository
//! the nearest project alone holds the work, since nothing says where its folders end.
//!
//! **A checkout that lost its project file** is still a root of the registry, until its folder is gone, and a
//! session can take the file away as it can break it. Nobody knows then which project holds the work there, nor the
//! pins above it. So each root at the folder of the work and above it is named beside the own checkout, the nearest
//! first and with a project file or without one ([`Stands::roots`]), and the routes of the work are asked by these
//! (`super::worker`).
//!
//! The own checkout is named as the registry spells its root ([`Stands::own`]), since the limits know
//! a root by its spelling. Where the folder that the work runs in is gone, its checkout is the nearest one
//! above it that the registry holds, as it held it before the folder went, or that stands there still,
//! within the checkout that the tree recorded. Where there is none, that checkout is named as it was
//! recorded: it is no root then, and the limits say that nobody knows what its file says. The main checkout
//! is asked by the recorded place all the same. Where neither of the two stands, nothing says which files hold the
//! work ([`Stands::is_nowhere`]), which is not the same as a place without any. Paths are compared by one form alone, the one that the
//! system resolves them to ([`resolved`]), however the person, git or a session spelled them.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::id::{NodeId, ProjectId, WorkspaceId};
use hive_core::place::Folder;
use hive_core::time::Timestamp;
use hive_registry::file::{Files, Root, Standing, repository_of};
use hive_registry::kinds::project::ProjectKind;
use hive_registry::registry::{Origin, Registry, Snapshot};
use hive_router::rules::stood::Stood;
use hive_store::contract::Reader;
use hive_store::projections::tree::places::Place;

use super::types::Types;

/// The definition files that stand for a piece of work.
#[derive(Clone, Debug)]
pub struct Stands {
    /// The snapshot of the registry, with the checkouts of the work (the module doc).
    pub snapshot: Arc<Snapshot>,
    /// The checkout that the work runs in, as the registry spells its root, or `None` where no
    /// checkout with definition files holds the place.
    pub own: Option<Origin>,
    /// Each checkout that the registry holds at the place or above it, the nearest first.
    pub roots: Vec<Near>,
    /// Where the place is in a worktree, each main checkout of it, spelled as `own` is, at the folder with
    /// a project file that lies nearest to the place.
    pub mains: Vec<Origin>,
    /// The project for which the person lists in the home the checkout that git names for the place, where the registry
    /// holds no checkout in it. A checkout above it says nothing of the work then.
    pub listed: Option<ProjectId>,
    /// Whether no main checkout has a project file at the folder of `own`. The project that `own` declares
    /// holds the work then, also where the run is filed under another one.
    pub alone: bool,
    /// Whether nothing says which files hold the work: its folder does not stand, no root of the registry holds
    /// it, and neither its checkout nor a main checkout of it stands.
    pub is_nowhere: bool,
}

/// A checkout at a place or above it, with a project file or without one.
#[derive(Clone, Debug)]
pub struct Near {
    /// The checkout, as the registry spells its root.
    pub root: Origin,
    /// Since when the folder is a checkout, or `None` where it is one since ever.
    pub since: Option<Timestamp>,
}

/// The files that a session is placed by, for the place that it runs in, as the daemon of a home reads
/// them (`crate::daemon::defined`).
pub trait Grounds: Send + Sync {
    /// The definition files that stand for the place ([`stands`]). For no place they are those that were read
    /// before, and nothing is asked of the disk.
    fn stands(&self, place: Option<&Place>) -> Stands;

    /// The types of workers that a session there can call, whose configuration folder is `config`
    /// ([`super::types::of`]).
    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types;

    /// The folders on the node `here` that the files read so far declare for the project, each once and as the
    /// node resolves it. One that does not resolve is given as it is declared ([`Place::resolved`]): no session
    /// starts in it.
    fn folders(&self, _project: ProjectId, _here: NodeId) -> Vec<Place> {
        Vec::new()
    }

    /// The key ([`Place::key`]) of the folder to which the spelling whose id on the node `here` is `named` leads as the
    /// disk stands now: the spelling of a file read so far that declares it for the project, or else one that a
    /// session reported, of which `log` holds the record. `None` where nobody spelled a folder so, or where it does
    /// not resolve on the word of the log.
    fn spelled(
        &self,
        (_project, _here): (ProjectId, NodeId),
        _named: WorkspaceId,
        _log: Option<&dyn Reader>,
    ) -> Option<String> {
        None
    }

    /// The place that the project had, where the home keeps one (`hive_router::rules::stood`). A launch waits
    /// where no loaded file gives the project that place any more.
    fn stood(&self, _project: ProjectId) -> Option<Stood> {
        None
    }

    /// A session started in the place, or moved there, as the log has it now ([`Worktrees::hears`]). The writer
    /// of the log waits for this, so nothing is asked of the disk.
    fn met(&self, _place: &Place) {}
}

/// The home of the registry and the folder of the person, neither of which is a checkout.
#[derive(Clone, Copy, Debug)]
pub struct Not<'a> {
    /// The home.
    pub home: &'a Path,
    /// The person's folder, where it is known.
    pub person: Option<&'a Path>,
}

/// The definition files for work in `place`, once the checkout of the place and the main checkouts of
/// the worktree are roots of `registry`, each read through `files`. `known` are the worktrees that the
/// daemon met, and learns the place. `added` is told of each that this call made a root.
pub fn stands(
    registry: &Mutex<Registry>,
    files: &dyn Files,
    not: Not<'_>,
    (place, known): (Option<&Place>, &Worktrees),
    added: &mut dyn FnMut(),
) -> Stands {
    let current = || {
        let registry = registry.lock();
        let registry = registry.unwrap_or_else(PoisonError::into_inner);
        registry.current()
    };
    let mut add = |checkout: &Path| {
        if root(files, known, &current(), checkout).is_none()
            && Registry::add_repository_shared(registry, checkout, files).new
        {
            added();
        }
    };
    let Some(place) = place else {
        return Stands {
            snapshot: current(),
            own: None,
            roots: Vec::new(),
            mains: Vec::new(),
            listed: None,
            alone: true,
            is_nowhere: false,
        };
    };
    let stood = Path::new(place.folder.as_str());
    let folder = folder(files, stood);
    let recorded = place.checkout.as_ref().map(|one| Path::new(one.as_str()));
    let top = recorded.map(|top| resolved(files, top));
    known.learn(files, place.checkout.as_ref(), place.repository.as_ref());
    let mut mains: Vec<PathBuf> = Vec::new();
    let mut over = Vec::new();
    for one in ways(files, stood).iter().flat_map(|way| known.over(way)) {
        if !over.contains(&one) {
            over.push(one);
        }
    }
    // Where no way leads into the worktree that git named, its main checkouts hold the work all the same.
    let by_git = recorded.iter().flat_map(|top| ways(files, top));
    for one in by_git.flat_map(|top| known.over(&top)) {
        if !over.iter().any(|(main, _)| *main == one.0) {
            over.push(one);
        }
    }
    let is_there = |at: &Path| self::folder(files, at).is_some();
    let is_main_there = over.iter().any(|(main, _)| is_there(main));
    // How each project file of a main checkout lies above the work.
    let mut levels = BTreeSet::new();
    for (main, below) in over {
        let found = mains_of(files, not, &main, &below);
        let at = main.join(&below);
        for main in &found {
            add(main);
            levels.extend(at.strip_prefix(main).ok().map(Path::to_owned));
        }
        let nearest = found.into_iter().next();
        mains.extend(nearest.filter(|nearest| !mains.contains(nearest)));
    }
    // The file of a worktree gives way to the one of its main checkout, so its own comes after that one: a project
    // whose first place was read of the worktree alone would keep that one.
    let mut is_held = folder.is_some();
    let own = match &folder {
        Some(folder) => repository_of(files, folder, not.home, not.person),
        None => {
            let (above, way) = gone(files, stood);
            let is_within = |one: &PathBuf| top.as_ref().is_some_and(|top| one.starts_with(top));
            let standing = (above.filter(is_within))
                .and_then(|above| repository_of(files, &above, not.home, not.person))
                .filter(is_within);
            if let Some(standing) = &standing {
                add(standing);
            }
            // The one that stands is a root by now.
            let held = nearest((files, known), &current(), &way, top.as_deref());
            is_held = held.is_some();
            held.or_else(|| recorded.map(Path::to_owned))
        }
    };
    if let Some(own) = own.as_ref().filter(|_| folder.is_some()) {
        add(own);
    }
    let is_nowhere = !is_held && !top.as_deref().is_some_and(is_there) && !is_main_there;
    let at = resolved(files, stood);
    let is_of_main = |one: &Path| (at.strip_prefix(one)).is_ok_and(|level| levels.contains(level));
    if let Some(top) = &top {
        for one in above(files, not, Some(top), &at) {
            if !is_of_main(&one) {
                add(&one);
            }
        }
    }
    let alone = !(own.as_deref()).is_some_and(|own| is_of_main(&resolved(files, own)));
    let snapshot = current();
    let spelled = |checkout: PathBuf| {
        let held = root(files, known, &snapshot, &checkout);
        Origin::Root(held.unwrap_or(Root::Repository(checkout)))
    };
    let own = own.map(&spelled);
    let near = |root: PathBuf| Near {
        root: Origin::Root(Root::Repository(root)),
        since: None,
    };
    // Where the folder is gone, nothing outside the checkout of git counts.
    let within = top.as_deref().filter(|_| folder.is_none());
    let roots = nears((files, known), &snapshot, &at, within);
    let holds = |top: &&PathBuf| {
        (roots.first()).is_some_and(|one| known.stood(files, one).starts_with(top))
    };
    let bare = top.as_ref().filter(|top| !roots.is_empty() && !holds(top));
    let listed = bare.and_then(|top| listed_for(files, &snapshot, top));
    let roots = roots.into_iter().map(near).collect();
    let mains: Vec<Origin> = mains.into_iter().map(spelled).collect();
    Stands {
        snapshot,
        own,
        roots,
        mains,
        listed,
        alone,
        is_nowhere,
    }
}

/// The root of `snapshot` that a checkout is, as the registry spells it, or `None` where it is none yet.
/// `known` says where each of them stands, so that what a call of a worker waits for does not grow with their
/// number.
fn root(
    files: &dyn Files,
    known: &Worktrees,
    snapshot: &Snapshot,
    checkout: &Path,
) -> Option<Root> {
    let one = Root::Repository(checkout.to_owned());
    let roots = snapshot.roots();
    if roots.contains(&one) {
        return Some(one);
    }
    let at = resolved(files, checkout);
    let is_one =
        |root: &&Root| matches!(root, Root::Repository(of) if known.stood(files, of) == at);
    roots.iter().find(is_one).cloned()
}

/// The project for which a project file of the home lists the folder `at` on the node of the home.
fn listed_for(files: &dyn Files, snapshot: &Snapshot, at: &Path) -> Option<ProjectId> {
    let projects = snapshot.all::<ProjectKind>();
    let of_home = projects
        .iter()
        .filter(|one| matches!(one.origin, Origin::Root(Root::Kept { .. })));
    for one in of_home {
        let mut here = (one.definition.workspaces.iter()).filter(|listed| listed.node.is_none());
        if here.any(|listed| resolved(files, Path::new(listed.path.as_str())) == at) {
            return Some(one.definition.id);
        }
    }
    None
}

/// A folder by its canonical path, or `None` where it does not stand.
fn folder(files: &dyn Files, at: &Path) -> Option<PathBuf> {
    let canonical = files.canonical(at).ok()?;
    matches!(files.standing(&canonical), Ok(Standing::Folder)).then_some(canonical)
}

/// Of a folder that does not stand the nearest folder above it that does, by its canonical path, and the
/// path of the folder itself by that one.
fn gone(files: &dyn Files, at: &Path) -> (Option<PathBuf>, PathBuf) {
    let mut above = at.ancestors().skip(1);
    let found = above.find_map(|above| Some((folder(files, above)?, above)));
    match found.map(|(stands, above)| (stands, at.strip_prefix(above))) {
        Some((stands, Ok(below))) => {
            let way = stands.join(below);
            (Some(stands), way)
        }
        _ => (None, at.to_owned()),
    }
}

/// How many links of one path are followed. No system follows more of them.
const MOST_LINKS: usize = 64;

/// A folder that need not stand by each path that leads to it: as it is spelled, and as it lies behind each
/// link, or each other spelling, on the way there. The one with all of them followed comes first.
fn ways(files: &dyn Files, at: &Path) -> Vec<PathBuf> {
    let mut ways = Vec::new();
    let mut here = PathBuf::new();
    let mut rest = at.components();
    while let Some(next) = rest.next() {
        here.push(next);
        // The letter of a drive alone is the folder that a process has there.
        if matches!(next, Component::Prefix(_)) {
            continue;
        }
        let Some(stands) = folder(files, &here).filter(|_| ways.len() < MOST_LINKS) else {
            break;
        };
        if stands != here {
            let mut way = stands.clone();
            way.extend(rest.clone());
            ways.push(way);
        }
        here = stands;
    }
    ways.reverse();
    ways.push(at.to_owned());
    ways
}

/// A folder by the one form in which paths are compared: its canonical path, or, where it does not stand, the
/// way to it from the nearest folder above it that does.
pub(super) fn resolved(files: &dyn Files, at: &Path) -> PathBuf {
    folder(files, at).unwrap_or_else(|| {
        let first = ways(files, at).into_iter().next();
        first.unwrap_or_else(|| at.to_owned())
    })
}

/// How deep a path lies.
fn depth(path: &Path) -> usize {
    path.components().count()
}

/// The nearest one of [`nears`].
fn nearest(
    by: (&dyn Files, &Worktrees),
    snapshot: &Snapshot,
    at: &Path,
    top: Option<&Path>,
) -> Option<PathBuf> {
    nears(by, snapshot, at, top).into_iter().next()
}

/// The checkouts of a snapshot at `at` and above it, and within `top` where that is known, as the registry
/// spells them, the nearest first.
fn nears(
    (files, known): (&dyn Files, &Worktrees),
    snapshot: &Snapshot,
    at: &Path,
    top: Option<&Path>,
) -> Vec<PathBuf> {
    let is_near = |one: &PathBuf| at.starts_with(one) && top.is_none_or(|top| one.starts_with(top));
    let checkouts = snapshot.roots().iter().filter_map(|root| match root {
        Root::Repository(checkout) => {
            let stands = Some(known.stood(files, checkout)).filter(is_near)?;
            Some((depth(&stands), checkout))
        }
        _ => None,
    });
    let mut nears: Vec<(usize, &PathBuf)> = checkouts.collect();
    nears.sort_by_key(|(depth, _)| Reverse(*depth));
    (nears.into_iter())
        .map(|(_, checkout)| checkout.clone())
        .collect()
}

/// The folders with a project file in the main checkout `main`, at `below` its top and above that, the
/// nearest first (the module doc).
fn mains_of(files: &dyn Files, not: Not<'_>, main: &Path, below: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut next = Some(main.join(below));
    while let Some(asked) = next.filter(|asked| asked.starts_with(main)) {
        next = asked.parent().map(Path::to_owned);
        // The main checkout need not have each folder of the worktree.
        let Some(here) = folder(files, &asked) else {
            continue;
        };
        let nearest = repository_of(files, &here, not.home, not.person);
        if let Some(nearest) = nearest.filter(|nearest| nearest.starts_with(main)) {
            next = nearest.parent().map(Path::to_owned);
            found.push(nearest);
        }
    }
    found
}

/// The folders with a project file at `at` and above it, up to the top `top` of its checkout, the topmost
/// first. None where the checkout is not known, or `at` does not lie below it.
pub fn above(files: &dyn Files, not: Not<'_>, top: Option<&Path>, at: &Path) -> Vec<PathBuf> {
    let Some(top) = top.map(|top| resolved(files, top)) else {
        return Vec::new();
    };
    let below = at.strip_prefix(&top);
    let mut found = below.map_or_else(|_| Vec::new(), |below| mains_of(files, not, &top, below));
    found.reverse();
    found
}

/// The folders with a project file in the main checkouts of the worktree that holds `at`, a canonical folder, those of
/// each from its top down: `checkout` and `repository` are what git names for it now. The file of a worktree gives way
/// to these (`hive_registry::kinds::project`, Files that disagree), so whoever has the registry read its checkout has
/// it read them first.
pub fn mains_above(
    files: &dyn Files,
    not: Not<'_>,
    at: &Path,
    (checkout, repository): (Option<&Folder>, Option<&Folder>),
) -> Vec<PathBuf> {
    let met = Worktrees::default();
    met.learn(files, checkout, repository);
    let mut mains = Vec::new();
    for (main, below) in met.over(at) {
        let mut found = mains_of(files, not, &main, &below);
        found.reverse();
        mains.append(&mut found);
    }
    mains
}

/// The folders with a project file above `checkout`, a folder with one, up to the top of its repository, the
/// topmost first. That top is the nearest folder that holds a `.git`, and it is most often the checkout itself,
/// so that nothing more is looked at.
pub fn above_a_checkout(files: &dyn Files, not: Not<'_>, checkout: &Path) -> Vec<PathBuf> {
    let is_top = |one: &&Path| files.standing(&one.join(".git")).is_ok();
    let top = checkout.ancestors().find(is_top);
    match top.zip(checkout.parent()) {
        Some((top, parent)) if parent.starts_with(top) => above(files, not, Some(top), parent),
        _ => Vec::new(),
    }
}

/// How many main checkouts the daemon keeps for one worktree. The ones that it met first stand.
const MOST_MAINS: usize = 8;

/// The worktrees that the daemon met since it started, each by its top, with the main checkouts of the
/// repositories that git named for it (the module doc). There is an entry for each worktree that a session
/// started in, of which the log holds a record as well.
#[derive(Default, Debug)]
pub struct Worktrees {
    mains: Mutex<BTreeMap<PathBuf, Vec<PathBuf>>>,
    /// The roots of the registry that are spelled as the system resolves them ([`Worktrees::stood`]).
    straight: Mutex<BTreeSet<PathBuf>>,
    /// The places that the daemon heard of since the last reading, by the checkout and the repository that git
    /// named for each ([`Worktrees::hears`]).
    heard: Mutex<BTreeMap<(String, String), Place>>,
}

impl Worktrees {
    fn known(&self) -> MutexGuard<'_, BTreeMap<PathBuf, Vec<PathBuf>>> {
        self.mains.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn straight(&self) -> MutexGuard<'_, BTreeSet<PathBuf>> {
        self.straight.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the root `root` of the registry stands, by the form in which paths are compared ([`resolved`]).
    ///
    /// The registry has a root for each worktree that a session started in, and the hook of a call waits while
    /// its files are read. So of a root that is spelled in that form the system is asked once since the daemon
    /// started. A link that takes its place later changes nothing: the folder of the work is resolved anew at
    /// each reading, to where that link leads, and no root is there but one that was added since.
    fn stood(&self, files: &dyn Files, root: &Path) -> PathBuf {
        if self.straight().contains(root) {
            return root.to_owned();
        }
        // What may not be asked is no absent folder, and says nothing of another reading.
        let is_said = match files.canonical(root) {
            Ok(_) => true,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        };
        let stands = resolved(files, root);
        if is_said && stands == root {
            self.straight().insert(stands.clone());
        }
        stands
    }

    /// Keeps what git said of `place` as a session started there, by the record of the log, until the next reading
    /// learns it ([`Self::heard`]). A later session there may find another `.git`, and the log then names that one.
    pub fn hears(&self, place: &Place) {
        let (Some(checkout), Some(repository)) = (&place.checkout, &place.repository) else {
            return;
        };
        let by_git = (checkout.as_str().to_owned(), repository.as_str().to_owned());
        let mut heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        heard.entry(by_git).or_insert_with(|| place.clone());
    }

    /// The places that were kept since this was asked last, for whoever may ask the disk to learn them.
    pub fn heard(&self) -> Vec<Place> {
        let mut heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *heard).into_values().collect()
    }

    /// Learns what git says of a folder that a session works in: its checkout and the `.git` that the
    /// worktrees of the repository share. A main checkout itself is no worktree.
    pub fn learn(&self, files: &dyn Files, checkout: Option<&Folder>, repository: Option<&Folder>) {
        let (Some(checkout), Some(repository)) = (checkout, repository) else {
            return;
        };
        let common = Path::new(repository.as_str());
        let main = common.parent().filter(|_| common.ends_with(".git"));
        let Some(main) = main.and_then(|main| folder(files, main)) else {
            return;
        };
        let recorded = PathBuf::from(checkout.as_str());
        // A folder that goes is asked by the path that the tree recorded, and one that is gone by the way there.
        let tops: BTreeSet<PathBuf> = ways(files, &recorded).into_iter().collect();
        if tops.contains(&main) {
            return;
        }
        let mut known = self.known();
        for top in tops {
            let mains = known.entry(top).or_default();
            if !mains.contains(&main) && mains.len() < MOST_MAINS {
                mains.push(main.clone());
            }
        }
    }

    /// Each main checkout of the worktrees that hold `at`, with the way from the top of the worktree to
    /// `at`, the nearest worktree first.
    fn over(&self, at: &Path) -> Vec<(PathBuf, PathBuf)> {
        let known = self.known();
        let mut over = Vec::new();
        for top in at.ancestors() {
            let below = at.strip_prefix(top).unwrap_or(Path::new(""));
            for main in known.get(top).into_iter().flatten() {
                over.push((main.clone(), below.to_owned()));
            }
        }
        over
    }
}

#[cfg(test)]
pub mod tests {
    use hive_core::id::{NodeId, RANDOM_BYTES};
    use hive_core::place::{Folder, System, links};
    use hive_registry::file::{Disk, Item, Stamp};
    use hive_registry::kinds;
    use hive_registry::kinds::project::project_of;
    use hive_store::ingest::places::{self, Resolution, Resolve};
    use hive_testkit::runner::home::Home as TestHome;

    use super::super::near::Near;
    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/files.rs";

    /// The id of the project `N`.
    const ID: &str = "019af463-8f9b-700N-8203-040506070809";

    /// Writes the file `path`, its folders made, below `folder`.
    fn write(folder: &Path, path: &str, text: &str) {
        let file = folder.join(path);
        let above = file.parent().expect("a file stands in a folder");
        std::fs::create_dir_all(above).expect("the folders of a file of a test");
        std::fs::write(&file, text).expect("a file of a test");
    }

    /// The definition file of the project `n` in the checkout `checkout`.
    fn declares(checkout: &Path, n: u8) {
        let id = ID.replace('N', &n.to_string());
        let text = format!("id = \"{id}\"\nname = \"shop-{n}\"\n");
        write(checkout, ".hive/project.toml", &text);
    }

    /// The repository `main` with its worktree `tree`, as git lays the two out.
    fn worktree_of(main: &Path, tree: &Path) {
        let admin = main.join(".git/worktrees/tree");
        write(&admin, "commondir", "../..\n");
        write(tree, ".git", &format!("gitdir: {}\n", admin.display()));
    }

    /// The place of a session in `folder`, as the tree has it from what the file system says.
    fn place(folder: &Path) -> Place {
        let node = NodeId::new(
            Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"),
            [0x11; RANDOM_BYTES],
        );
        let folder = Folder::new(folder.display().to_string()).expect("a folder");
        let found = places::Disk.resolve(&folder);
        Place {
            node,
            key: folder.as_str().to_owned(),
            workspace: folder.workspace(node),
            folder,
            resolved: found.resolved.is_some(),
            checkout: found.checkout,
            repository: found.repository,
        }
    }

    /// A home of a test, with a registry loaded over it.
    struct Loaded {
        home: TestHome,
        registry: Mutex<Registry>,
        known: Worktrees,
    }

    impl Loaded {
        fn new(name: &str) -> Self {
            let home = TestHome::new(name).expect("a home of the test");
            let mut registry = Registry::new(kinds::every(), &home.folder().join("hive-home"));
            registry.load(
                &Disk,
                Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"),
            );
            Self {
                home,
                registry: Mutex::new(registry),
                known: Worktrees::default(),
            }
        }

        fn folder(&self, name: &str) -> PathBuf {
            let folder = self.home.folder().join(name);
            std::fs::create_dir_all(&folder).expect("a folder of a test");
            folder
        }

        /// What stands for work in `place`, and how many roots the call added.
        fn stands(&self, place: Option<&Place>) -> (Stands, usize) {
            self.stands_by(&Disk, place)
        }

        /// The same, by `files`.
        fn stands_by(&self, files: &dyn Files, place: Option<&Place>) -> (Stands, usize) {
            let home = self.home.folder().join("hive-home");
            let person = std::env::home_dir();
            let not = Not {
                home: &home,
                person: person.as_deref(),
            };
            let mut added = 0;
            let of = (place, &self.known);
            let stands = stands(&self.registry, files, not, of, &mut || added += 1);
            (stands, added)
        }

        /// The repositories that are roots, each by the canonical path of its folder.
        fn repositories(&self) -> Vec<PathBuf> {
            let registry = self.registry.lock().expect("the registry of a test");
            let of = registry.repositories();
            of.iter().map(|one| canonical(one)).collect()
        }
    }

    fn canonical(folder: &Path) -> PathBuf {
        Disk.canonical(folder).expect("a folder of a test resolves")
    }

    /// The canonical path of each main checkout that was named.
    fn mains(stands: &Stands) -> Vec<PathBuf> {
        let main = |main: &Origin| match main {
            Origin::Root(Root::Repository(main)) => canonical(main),
            other => panic!("the main checkout is a repository, and not {other:?}"),
        };
        stands.mains.iter().map(main).collect()
    }

    fn own_of(stands: &Stands) -> Option<PathBuf> {
        checkout_of(stands.own.as_ref())
    }

    fn checkout_of(origin: Option<&Origin>) -> Option<PathBuf> {
        match origin {
            Some(Origin::Root(Root::Repository(own))) => Some(own.clone()),
            Some(other) => panic!("the checkout is a repository, and not {other:?}"),
            None => None,
        }
    }

    /// The disk of this node, and how often each path was asked for. A file is asked for as often as it is read.
    #[derive(Default)]
    struct Counted(Mutex<BTreeMap<(&'static str, PathBuf), usize>>);

    impl Counted {
        fn asks(&self, of: &'static str, at: &Path) -> Disk {
            let mut asked = self.0.lock().expect("the counts of a test");
            *asked.entry((of, at.to_owned())).or_default() += 1;
            Disk
        }
    }

    impl Files for Counted {
        fn items(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
            self.asks("items", folder).items(folder)
        }

        fn stamp(&self, file: &Path) -> std::io::Result<Option<Stamp>> {
            Disk.stamp(file)
        }

        fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            Disk.read(file)
        }

        fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
            self.asks("canonical", path).canonical(path)
        }

        fn entries(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
            self.asks("entries", folder).entries(folder)
        }

        fn standing(&self, path: &Path) -> std::io::Result<Standing> {
            let stands = Disk.standing(path);
            if !matches!(stands, Ok(Standing::File(_))) {
                self.asks("standing", path);
            }
            stands
        }

        fn read_here(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            Disk.read_here(file)
        }
    }

    impl Resolve for Counted {
        fn system(&self) -> System {
            places::Disk.system()
        }

        fn resolve(&self, folder: &Folder) -> Resolution {
            places::Disk.resolve(folder)
        }

        fn stands(&self, path: &str) -> links::Stands {
            self.asks("link", Path::new(path));
            places::Disk.stands(path)
        }
    }

    /// The hook of a call waits while its files are read, and each worktree that a session started in is a
    /// root of the registry: what the disk is asked for grows with neither, and no path is asked for twice.
    #[test]
    fn what_a_call_asks_of_the_disk_does_not_grow_with_the_worktrees() {
        let asked = |trees: u8| {
            let loaded = Loaded::new("placing-asks");
            let main = loaded.folder("main");
            declares(&main, 1);
            let trees: Vec<_> = (0..trees)
                .map(|n| loaded.folder(&format!("tree-{n:02}/src")))
                .collect();
            for deep in &trees {
                let tree = deep.parent().expect("the top of the worktree");
                worktree_of(&main, tree);
                declares(tree, 1);
                loaded.stands(Some(&place(deep)));
            }
            assert_eq!(loaded.repositories().len(), trees.len() + 1, "{RULES}");
            let places = [&main, &trees[0], &trees[1]].map(|folder| place(folder));
            std::fs::remove_dir_all(trees[1].parent().expect("its top")).expect("it goes");
            // The first reading of a daemon asks once where each root stands.
            loaded.stands(Some(&places[2]));
            places.map(|place| {
                let disk = Counted::default();
                let home = loaded.home.folder().join("hive-home");
                let near = Near::new(&disk, &disk, Some(&place), [home.as_path()]);
                let (stands, added) = loaded.stands_by(&near, Some(&place));
                assert_eq!((added, stands.own.is_some()), (0, true), "{RULES}");
                let asked = disk.0.lock().expect("the counts of a test");
                let twice: Vec<_> = asked.iter().filter(|(_, times)| **times > 1).collect();
                assert!(twice.is_empty(), "{twice:?}: {RULES}");
                asked.len()
            })
        };
        let few = asked(3);
        assert_eq!(
            asked(12),
            few,
            "in the main checkout, in a worktree, and in one that is gone: {RULES}"
        );
    }

    #[test]
    fn work_in_a_worktree_loads_the_main_checkout_of_its_repository_beside_it() {
        let loaded = Loaded::new("placing-worktree");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&main, 1);
        declares(&tree, 1);
        let deep = tree.join("src");
        std::fs::create_dir_all(&deep).expect("a folder of a test");

        let (stands, added) = loaded.stands(Some(&place(&deep)));
        assert_eq!(added, 2, "{RULES}");
        assert_eq!(
            loaded.repositories(),
            [canonical(&main), canonical(&tree)],
            "the file of the main checkout goes before: {RULES}"
        );
        assert!(!stands.alone, "{RULES}");
        let own = own_of(&stands).expect("the worktree is the own checkout");
        assert_eq!(canonical(&own), canonical(&tree), "{RULES}");
        // Asked again, nothing is added, and the answer is the same.
        let (again, added) = loaded.stands(Some(&place(&deep)));
        assert_eq!((added, &again.own), (0, &stands.own), "{RULES}");
    }

    #[test]
    fn the_own_checkout_is_named_as_the_registry_spells_its_root() {
        let loaded = Loaded::new("placing-spelling");
        let main = loaded.folder("main");
        std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
        declares(&main, 1);
        // The registry was given the checkout by another spelling, as by a command of the person.
        let spelt = main.join("..").join("main");
        loaded
            .registry
            .lock()
            .expect("the registry of a test")
            .add_repository(&spelt, &Disk);

        let (stands, added) = loaded.stands(Some(&place(&main)));
        assert_eq!(added, 0, "{RULES}");
        assert_eq!(own_of(&stands), Some(spelt), "{RULES}");
        let own = stands.own.expect("an own checkout");
        assert!(
            stands
                .snapshot
                .roots()
                .iter()
                .any(|root| { matches!(&own, Origin::Root(of) if of == root) })
        );
        assert!(project_of(&stands.snapshot, &own).is_some(), "{RULES}");
    }

    #[test]
    fn a_project_below_the_top_is_asked_at_its_folder_of_the_main_checkout() {
        let loaded = Loaded::new("placing-below-the-top");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&main, 1);
        declares(&main.join("shop"), 2);
        declares(&tree.join("shop"), 2);
        let _ = loaded.stands(Some(&place(&tree.join("shop"))));
        assert_eq!(
            loaded.repositories(),
            [
                canonical(&main.join("shop")),
                canonical(&main),
                canonical(&tree.join("shop"))
            ],
            "{RULES}"
        );
        // Where the main checkout does not have the folder, the nearest above it stands for it.
        declares(&tree.join("new/deep"), 3);
        let (stands, _) = loaded.stands(Some(&place(&tree.join("new/deep"))));
        assert_eq!(
            loaded.repositories()[3..],
            [canonical(&tree.join("new/deep"))],
            "{RULES}"
        );
        assert_eq!(mains(&stands), [canonical(&main)], "{RULES}");
    }

    /// A session writes in its worktree, so what it takes out there is asked of the main checkout.
    #[test]
    fn a_project_whose_file_the_worktree_lacks_is_asked_of_the_main_checkout() {
        let loaded = Loaded::new("placing-file-gone");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&main, 1);
        declares(&main.join("shop"), 2);
        declares(&tree, 1);
        let deep = tree.join("shop/src");
        std::fs::create_dir_all(&deep).expect("a folder of a test");
        for with_its_top in [true, false] {
            if !with_its_top {
                std::fs::remove_dir_all(tree.join(".hive")).expect("a folder of a test goes");
            }
            let (stands, _) = loaded.stands(Some(&place(&deep)));
            assert_eq!(mains(&stands), [canonical(&main.join("shop"))], "{RULES}");
            let own = own_of(&stands).map(|own| canonical(&own));
            assert_eq!(own, with_its_top.then(|| canonical(&tree)), "{RULES}");
            assert_eq!(stands.alone, !with_its_top, "{RULES}");
            let project = project_of(&stands.snapshot, &stands.mains[0]).expect("its project");
            assert_eq!(project.to_string(), ID.replace('N', "2"), "{RULES}");
        }
    }

    /// A branch brings two projects, the one below the other, and the main checkout has the one above both.
    #[test]
    fn a_project_above_the_work_that_the_worktree_alone_has_is_loaded() {
        for is_gone in [false, true] {
            let loaded = Loaded::new("placing-of-a-branch");
            let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
            worktree_of(&main, &tree);
            for (project, n) in [("", 1), ("web", 2)] {
                declares(&main.join(project), n);
                declares(&tree.join(project), n);
            }
            declares(&tree.join("web/site"), 3);
            declares(&tree.join("web/site/app"), 4);
            let place = place(&loaded.folder("tree/web/site/app/src"));
            if is_gone {
                std::fs::remove_dir_all(tree.join("web/site/app/src")).expect("a folder goes");
            }
            let (stands, _) = loaded.stands(Some(&place));
            let mut wanted = [
                tree.join("web/site/app"),
                tree.join("web/site"),
                main.join("web"),
                main.clone(),
            ]
            .map(|one| canonical(&one));
            wanted.sort();
            let mut loaded = loaded.repositories();
            loaded.sort();
            assert_eq!(loaded, wanted, "gone {is_gone}: {RULES}");
            assert_eq!(mains(&stands), [canonical(&main.join("web"))], "{RULES}");
            assert!(stands.alone, "gone {is_gone}: {RULES}");
        }
    }

    #[test]
    fn no_folder_above_the_top_of_the_repository_is_taken_for_its_main_checkout() {
        let loaded = Loaded::new("placing-above-the-top");
        // The folder above the main checkout is a checkout of another project.
        let above = loaded.folder("above");
        declares(&above, 4);
        let (main, tree) = (loaded.folder("above/main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&tree, 1);
        let _ = loaded.stands(Some(&place(&tree)));
        assert_eq!(loaded.repositories(), [canonical(&tree)], "{RULES}");
    }

    #[test]
    fn work_in_no_checkout_has_none_of_its_own_and_adds_none() {
        let loaded = Loaded::new("placing-no-checkout");
        let plain = loaded.folder("plain");
        for place in [None, Some(place(&plain))] {
            let (stands, added) = loaded.stands(place.as_ref());
            assert_eq!((added, stands.own), (0, None), "{RULES}");
        }
    }

    #[test]
    fn a_checkout_that_does_not_stand_now_is_named_and_is_no_root() {
        let loaded = Loaded::new("placing-gone");
        let main = loaded.folder("main");
        std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
        declares(&main, 1);
        let place = place(&main);
        std::fs::remove_dir_all(&main).expect("the checkout of the test is gone");
        let (stands, added) = loaded.stands(Some(&place));
        assert_eq!(added, 0, "{RULES}");
        let own = own_of(&stands).expect("the checkout is named");
        assert_eq!(
            Some(own.display().to_string().as_str()),
            place.checkout.as_ref().map(Folder::as_str),
            "{RULES}"
        );
        assert!(loaded.repositories().is_empty(), "{RULES}");
    }

    /// The registry holds the root of a checkout whose project file went, so it is named for the work in it, also in a
    /// repository of its own below it, and as the nearest one. The own checkout is one that has a file.
    #[test]
    fn a_checkout_that_lost_its_project_file_is_named_for_the_work_in_it() {
        let loaded = Loaded::new("placing-lost-file");
        let main = loaded.folder("main");
        std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
        declares(&main, 1);
        declares(&main.join("shop"), 2);
        std::fs::create_dir_all(main.join("shop/trees/one/.git")).expect("a folder of git");
        let [main, shop] = [main.clone(), main.join("shop")].map(|one| canonical(&one));
        let within = ["shop", "shop/src", "shop/trees/one"]
            .map(|one| place(&loaded.folder(&format!("main/{one}"))));
        let _ = loaded.stands(Some(&within[0]));
        let both = vec![shop.clone(), main.clone()];
        let named = |place: &Place| {
            let (stands, added) = loaded.stands(Some(place));
            assert_eq!(added, 0, "{RULES}");
            let roots = stands
                .roots
                .iter()
                .map(|near| checkout_of(Some(&near.root)));
            (own_of(&stands), roots.flatten().collect::<Vec<_>>())
        };
        let goes = |of: &Path| {
            std::fs::remove_file(of.join(".hive/project.toml")).expect("a file of a test goes");
        };
        for one in &within {
            assert_eq!(named(one), (Some(shop.clone()), both.clone()), "{RULES}");
        }
        goes(&shop);
        for one in &within {
            let case = one.folder.as_str();
            let own = (Some(main.clone()), both.clone());
            assert_eq!(named(one), own, "{case}: {RULES}");
        }
        let of_main = place(&main);
        let alone = (Some(main.clone()), vec![main.clone()]);
        assert_eq!(named(&of_main), alone, "{RULES}");
        goes(&main);
        for one in &within {
            assert_eq!(named(one), (None, both.clone()), "{RULES}");
        }
        assert_eq!(named(&of_main), (None, vec![main]), "{RULES}");
    }

    /// A session can write the project file of a checkout, so only the home says which project a repository without one
    /// belongs to, and only by an entry of this node.
    #[test]
    fn a_repository_is_listed_by_the_home_alone_and_for_this_node() {
        for (by, node, is_listed) in [
            ("hive-home/projects/desk", "", true),
            ("hive-home/projects/desk", "node = \"laptop\"\n", false),
            ("clone/.hive", "", false),
        ] {
            let case = format!("by {by}, {node:?}: {RULES}");
            let loaded = Loaded::new("placing-listed");
            let [plain, clone, desk] =
                ["plain", "clone", "plain/desk"].map(|one| canonical(&loaded.folder(one)));
            for one in [&clone, &desk] {
                std::fs::create_dir_all(one.join(".git")).expect("a folder of git");
            }
            declares(&plain, 1);
            let id = ID.replace('N', "2");
            let entry = format!("[[workspace]]\n{node}path = '{}'\n", desk.display());
            let text = format!("id = \"{id}\"\nname = \"desk\"\n\n{entry}");
            write(&loaded.folder(by), "project.toml", &text);
            let now = Timestamp::from_unix_millis(1_893_456_060_000).expect("a time");
            let load = |mut registry: std::sync::MutexGuard<'_, Registry>| {
                registry.load(&Disk, now);
            };
            load(loaded.registry.lock().expect("the registry of a test"));
            for one in [&plain, &clone] {
                let _ = loaded.stands(Some(&place(one)));
            }
            let (stands, _) = loaded.stands(Some(&place(&desk)));
            let declared = stands.snapshot.all::<ProjectKind>();
            assert_eq!(declared.len(), 2, "both files are read: {case}");
            let listed = stands.listed.map(|project| project.to_string());
            assert_eq!(listed, is_listed.then_some(id), "{case}");
        }
    }

    /// Nothing says of a project file that stands that it does not read.
    #[test]
    fn work_whose_folder_is_gone_is_of_the_nearest_checkout_that_the_registry_held() {
        let loaded = Loaded::new("placing-folder-gone");
        let main = loaded.folder("main");
        std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
        for (project, n) in [("", 1), ("shop", 2), ("shop/web", 3)] {
            declares(&main.join(project), n);
        }
        let deep = loaded.folder("main/shop/web/src");
        let of_deep = place(&deep);
        let _ = loaded.stands(Some(&place(&main)));
        let _ = loaded.stands(Some(&place(&main.join("shop"))));
        let _ = loaded.stands(Some(&of_deep));
        let web = canonical(&main.join("shop/web"));
        for (gone, reads) in [("shop/web/src", true), ("shop/web", false)] {
            std::fs::remove_dir_all(main.join(gone)).expect("a folder of a test goes");
            let (stands, added) = loaded.stands(Some(&of_deep));
            assert_eq!((added, own_of(&stands)), (0, Some(web.clone())), "{RULES}");
            if reads {
                let own = stands.own.expect("an own checkout");
                let project = project_of(&stands.snapshot, &own).expect("its project");
                assert_eq!(project.to_string(), ID.replace('N', "3"), "{RULES}");
            }
        }
    }

    /// After a restart the registry holds nothing of the checkout.
    #[test]
    fn work_whose_folder_is_gone_is_of_the_nearest_checkout_that_stands_within_the_recorded_one() {
        let loaded = Loaded::new("placing-folder-gone-anew");
        let main = loaded.folder("outer/main");
        std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
        for (project, n) in [("..", 4), ("", 1), ("shop", 2)] {
            declares(&main.join(project), n);
        }
        let of_deep = place(&loaded.folder("outer/main/shop/web/src"));
        std::fs::remove_dir_all(main.join("shop/web")).expect("a folder of a test goes");
        let (stands, added) = loaded.stands(Some(&of_deep));
        let shop = canonical(&main.join("shop"));
        // The project above it in the checkout is loaded as well, and none above the checkout.
        assert_eq!((added, own_of(&stands)), (2, Some(shop.clone())), "{RULES}");
        assert_eq!(loaded.repositories().len(), 2, "{RULES}");
        // Nor does one above it count that another session brought.
        let _ = loaded.stands(Some(&place(&loaded.folder("outer"))));
        assert_eq!(loaded.repositories().len(), 3, "{RULES}");
        let (stands, _) = loaded.stands(Some(&of_deep));
        let roots = stands
            .roots
            .iter()
            .map(|near| checkout_of(Some(&near.root)));
        let within = [Some(shop), Some(canonical(&main))];
        assert!(roots.eq(within), "{RULES}: {:?}", stands.roots);
        let own = stands.own.expect("an own checkout");
        let project = project_of(&stands.snapshot, &own).expect("its project");
        assert_eq!(project.to_string(), ID.replace('N', "2"), "{RULES}");
        // No project above the recorded checkout is taken for the one of the work.
        let anew = Loaded::new("placing-checkout-gone-anew");
        let main = anew.folder("outer/main");
        std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
        declares(&anew.folder("outer"), 4);
        let of_main = place(&main);
        std::fs::remove_dir_all(&main).expect("a folder of a test goes");
        let (stands, added) = anew.stands(Some(&of_main));
        let recorded = of_main.checkout.expect("git names the checkout");
        let recorded = PathBuf::from(recorded.as_str());
        assert_eq!((added, own_of(&stands)), (0, Some(recorded)), "{RULES}");
    }

    /// The session took its folder away, or the whole worktree, as by a move of it.
    #[test]
    fn the_main_checkout_is_asked_where_the_folder_of_the_place_does_not_stand_now() {
        let loaded = Loaded::new("placing-worktree-gone");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&main, 1);
        declares(&main.join("shop"), 2);
        declares(&tree.join("shop"), 2);
        let place = place(&tree.join("shop"));
        for gone in ["shop", ""] {
            std::fs::remove_dir_all(tree.join(gone)).expect("a folder of a test goes");
            let (stands, _) = loaded.stands(Some(&place));
            let asked = [canonical(&main.join("shop"))];
            assert_eq!(mains(&stands), asked, "{gone:?}: {RULES}");
            assert!(own_of(&stands).is_some(), "it is named: {RULES}");
        }
    }

    /// The file of the lower project is read, and names no cap of the upper one.
    #[test]
    fn work_in_the_main_checkout_itself_loads_each_project_above_it_there() {
        for is_gone in [false, true] {
            let loaded = Loaded::new("placing-nested");
            let main = loaded.folder("outer/main");
            std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
            for (project, n) in [("..", 4), ("", 1), ("web/api", 2)] {
                declares(&main.join(project), n);
            }
            let place = place(&loaded.folder("outer/main/web/api/src"));
            if is_gone {
                std::fs::remove_dir_all(main.join("web/api/src")).expect("a folder goes");
            }
            let (stands, added) = loaded.stands(Some(&place));
            assert_eq!((added, mains(&stands)), (2, Vec::new()), "{RULES}");
            let api = canonical(&main.join("web/api"));
            let mut loaded = loaded.repositories();
            loaded.sort();
            assert_eq!(loaded, [canonical(&main), api], "gone {is_gone}: {RULES}");
        }
    }

    /// The checkout is gone, and one above it is loaded, or stands there and is not.
    #[test]
    fn a_checkout_that_is_gone_is_not_the_one_above_it() {
        for is_loaded in [true, false] {
            for has_main in [false, true] {
                let loaded = Loaded::new("placing-under-another");
                let (outer, main) = (loaded.folder("outer"), loaded.folder("outer/main"));
                std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
                declares(&outer, 4);
                let place = place(&loaded.folder("outer/main/src"));
                let roots = usize::from(is_loaded);
                if is_loaded {
                    let registry = loaded.registry.lock();
                    let _ = registry
                        .expect("the registry")
                        .add_repository(&outer, &Disk);
                }
                let gone = if has_main { main.join("src") } else { main };
                std::fs::remove_dir_all(gone).expect("a folder of a test goes");
                let (stands, added) = loaded.stands(Some(&place));
                let recorded = place.checkout.as_ref().expect("git names the checkout");
                let recorded = PathBuf::from(recorded.as_str());
                assert_eq!((added, own_of(&stands)), (0, Some(recorded)), "{RULES}");
                assert_eq!(stands.is_nowhere, !has_main, "{RULES}");
                assert_eq!(loaded.repositories().len(), roots, "{RULES}");
            }
        }
    }

    /// No checkout here has a project file, which is known as long as one of them stands.
    #[test]
    fn a_worktree_that_is_gone_is_nowhere_once_its_main_checkout_is_gone_too() {
        let loaded = Loaded::new("placing-nowhere");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        let place = place(&tree);
        for (gone, is_nowhere) in [(None, false), (Some(&tree), false), (Some(&main), true)] {
            if let Some(gone) = gone {
                std::fs::remove_dir_all(gone).expect("a folder of a test goes");
            }
            let (stands, _) = loaded.stands(Some(&place));
            assert_eq!(stands.is_nowhere, is_nowhere, "{gone:?}: {RULES}");
        }
        assert!(!loaded.stands(None).0.is_nowhere, "{RULES}");
    }

    /// The person gave the registry a checkout by another spelling than the system does.
    #[test]
    fn work_whose_folder_is_gone_is_of_a_checkout_however_the_person_spelled_that() {
        let loaded = Loaded::new("placing-root-spelled");
        let main = loaded.folder("main");
        std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
        declares(&main.join("shop"), 2);
        let spelled = main.join("../main/shop");
        let registry = loaded.registry.lock();
        let _ = registry
            .expect("the registry")
            .add_repository(&spelled, &Disk);
        let place = place(&loaded.folder("main/shop/src"));
        std::fs::remove_dir_all(main.join("shop/src")).expect("a folder of a test goes");
        let (stands, added) = loaded.stands(Some(&place));
        assert_eq!((added, own_of(&stands)), (0, Some(spelled)), "{RULES}");
    }

    /// Git names the worktree by its path, and the session names its folder by another one, as by a link above
    /// it or by a short name of Windows.
    #[test]
    fn a_folder_that_is_gone_is_of_its_worktree_however_the_session_spelled_it() {
        for (gone, was_met) in [("shop", false), ("shop", true), ("", false), ("", true)] {
            let loaded = Loaded::new("placing-spelled-and-gone");
            let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
            worktree_of(&main, &tree);
            declares(&main, 1);
            declares(&main.join("shop"), 2);
            declares(&tree.join("shop"), 2);
            let place = place(&main.join("../tree/shop"));
            let checkout = place.checkout.as_ref().expect("git names the worktree");
            assert!(!checkout.as_str().contains(".."), "git spells it itself");
            if was_met {
                let _ = loaded.stands(Some(&place));
            }
            std::fs::remove_dir_all(tree.join(gone)).expect("a folder of a test goes");
            let (stands, _) = loaded.stands(Some(&place));
            let asked = [canonical(&main.join("shop"))];
            assert_eq!(mains(&stands), asked, "{gone:?}, met {was_met}: {RULES}");
        }
    }

    /// The session makes a repository of its own out of its worktree, or of a folder in it, or a worktree
    /// of a repository that it made. A session that starts there then is asked of both.
    #[test]
    fn a_worktree_stays_one_whatever_a_session_makes_of_its_git() {
        for (case, within) in [("top", "shop"), ("below", "shop/src")] {
            for of_another in [false, true] {
                let loaded = Loaded::new("placing-own-git");
                let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
                worktree_of(&main, &tree);
                declares(&main, 1);
                declares(&main.join("shop"), 2);
                declares(&tree.join("shop"), 2);
                let deep = loaded.folder("tree/shop/src");
                let _ = loaded.stands(Some(&place(&deep)));

                let made = if case == "top" {
                    tree
                } else {
                    tree.join(within)
                };
                let _ = std::fs::remove_file(made.join(".git"));
                let mut wanted = vec![canonical(&main.join("shop"))];
                if of_another {
                    let other = loaded.folder("other");
                    worktree_of(&other, &made);
                    declares(&other, 3);
                    wanted.push(canonical(&other));
                } else {
                    std::fs::create_dir_all(made.join(".git")).expect("a folder of git");
                }
                let place = place(&deep);
                assert_ne!(place.repository, None, "git names one: {case}");
                let mut got = mains(&loaded.stands(Some(&place)).0);
                got.sort();
                assert_eq!(got, wanted, "{case}, of another {of_another}: {RULES}");
            }
        }
    }

    /// A link that leads out of the worktree makes no other work of it.
    #[cfg(unix)]
    #[test]
    fn a_link_in_the_place_of_a_folder_leaves_the_main_checkout_of_the_worktree() {
        let loaded = Loaded::new("placing-link-out");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&main.join("shop"), 2);
        let (shop, other) = (loaded.folder("tree/shop"), loaded.folder("other"));
        declares(&other, 3);
        let place = place(&shop);
        let wanted = [canonical(&main.join("shop"))];
        assert_eq!(mains(&loaded.stands(Some(&place)).0), wanted, "{RULES}");
        std::fs::remove_dir(&shop).expect("the folder goes");
        std::os::unix::fs::symlink(&other, &shop).expect("a link of a test");
        assert_eq!(mains(&loaded.stands(Some(&place)).0), wanted, "{RULES}");
    }

    /// The file system of this node, where a link to another machine stands in the place of each folder
    /// `led`. A disk of a test names no other machine.
    pub struct LedAway;

    impl Resolve for LedAway {
        fn system(&self) -> System {
            places::Disk.system()
        }

        fn resolve(&self, folder: &Folder) -> Resolution {
            places::Disk.resolve(folder)
        }

        fn stands(&self, path: &str) -> links::Stands {
            let away = if cfg!(windows) {
                r"\\cedar\work"
            } else {
                "/net/cedar/work"
            };
            if Path::new(path).ends_with("led") {
                links::Stands::Link(away.to_owned())
            } else if path.starts_with("/net") {
                // A computer of the tests need not have the folder of its network.
                links::Stands::Folder
            } else {
                places::Disk.stands(path)
            }
        }
    }

    /// The files of the disk, none of which may be asked for that lies behind a folder `led`.
    pub struct NoneLed;

    impl NoneLed {
        fn ask(at: &Path) -> Disk {
            let is_led = at.components().any(|one| one.as_os_str() == "led");
            assert!(!is_led, "{} is asked for: {RULES}", at.display());
            Disk
        }
    }

    impl Files for NoneLed {
        fn items(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
            Self::ask(folder).items(folder)
        }

        fn stamp(&self, file: &Path) -> std::io::Result<Option<Stamp>> {
            Self::ask(file).stamp(file)
        }

        fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            Self::ask(file).read(file)
        }

        fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
            Self::ask(path).canonical(path)
        }

        fn entries(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
            Self::ask(folder).entries(folder)
        }

        /// A link is asked for itself.
        fn standing(&self, path: &Path) -> std::io::Result<Standing> {
            path.parent().map_or(Disk, Self::ask).standing(path)
        }

        fn read_here(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            file.parent().map_or(Disk, Self::ask).read_here(file)
        }
    }

    /// A session puts a link to another machine in the place of its worktree. The daemon does not contact
    /// that one, and the main checkout holds the work as before, also after a restart, when the registry
    /// holds neither. What types the session can call nobody knows then.
    #[test]
    fn a_worktree_that_leads_to_another_machine_is_not_asked_for_and_keeps_its_main_checkout() {
        let loaded = Loaded::new("placing-led-away");
        let (main, tree) = (loaded.folder("main"), loaded.folder("led"));
        worktree_of(&main, &tree);
        declares(&main, 1);
        declares(&tree, 1);
        let deep = tree.join("src");
        std::fs::create_dir_all(&deep).expect("a folder of a test");
        let place = place(&deep);
        let (before, _) = loaded.stands(Some(&place));
        let near = Near::new(&NoneLed, &LedAway, Some(&place), []);

        let (stands, added) = loaded.stands_by(&near, Some(&place));
        assert_eq!((added, &stands.own), (0, &before.own), "{RULES}");
        assert_eq!(mains(&stands), [canonical(&main)], "{RULES}");

        let later = Loaded::new("placing-led-away-later");
        let (stands, added) = later.stands_by(&near, Some(&place));
        assert_eq!(mains(&stands), [canonical(&main)], "{RULES}");
        assert_eq!(added, 1, "the main checkout alone: {RULES}");
        let recorded = place
            .checkout
            .as_ref()
            .map(|one| PathBuf::from(one.as_str()));
        assert_eq!(own_of(&stands), recorded, "{RULES}");

        let config = later.folder("config");
        let types =
            |files: &dyn Files| super::super::types::of(files, Some(&place), Some(&config), &[]);
        assert_eq!(types(&Disk).unread(), 0, "{RULES}");
        assert!(types(&near).unread() > 0, "{RULES}");
    }

    /// A session that names its folder by a link takes that folder away, or puts a link in its place.
    #[cfg(unix)]
    #[test]
    fn a_folder_behind_a_link_is_of_its_worktree_whatever_a_session_puts_in_its_place() {
        let loaded = Loaded::new("placing-link-above");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&main.join("shop/web"), 2);
        let (web, other) = (loaded.folder("tree/shop/web"), loaded.folder("other"));
        declares(&other, 3);
        let link = loaded.home.folder().join("link");
        std::os::unix::fs::symlink(tree.join("shop"), &link).expect("a link of a test");
        let place = place(&link.join("web"));
        let wanted = [canonical(&main.join("shop/web"))];
        assert_eq!(mains(&loaded.stands(Some(&place)).0), wanted, "{RULES}");
        std::fs::remove_dir(&web).expect("the folder goes");
        assert_eq!(mains(&loaded.stands(Some(&place)).0), wanted, "{RULES}");
        std::os::unix::fs::symlink(&other, &web).expect("a link of a test");
        assert_eq!(mains(&loaded.stands(Some(&place)).0), wanted, "{RULES}");
    }

    /// The link by which a session names its folder leads elsewhere now, or nowhere.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_nothing_leads_to_now_is_held_by_the_main_checkout_of_the_recorded_worktree() {
        let loaded = Loaded::new("placing-link-turned");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&main, 1);
        declares(&main.join("shop"), 2);
        let (shop, other) = (loaded.folder("tree/shop"), loaded.folder("other/web"));
        declares(&other, 3);
        std::fs::create_dir_all(shop.join("web")).expect("a folder of a test");
        let link = loaded.home.folder().join("link");
        std::os::unix::fs::symlink(&shop, &link).expect("a link of a test");
        let place = place(&link.join("web"));
        let of_shop = [canonical(&main.join("shop"))];
        assert_eq!(mains(&loaded.stands(Some(&place)).0), of_shop, "{RULES}");
        for leads_elsewhere in [false, true] {
            std::fs::remove_file(&link).expect("a link of a test goes");
            if leads_elsewhere {
                let other = loaded.home.folder().join("other");
                std::os::unix::fs::symlink(other, &link).expect("a link of a test");
            }
            let (stands, _) = loaded.stands(Some(&place));
            assert_eq!(mains(&stands), [canonical(&main)], "{RULES}");
            if !leads_elsewhere {
                std::os::unix::fs::symlink(&shop, &link).expect("a link of a test");
            }
        }
    }

    /// One session names its folder by a link, and another one by the path that the link leads to.
    #[cfg(unix)]
    #[test]
    fn a_worktree_that_was_met_by_a_link_is_known_by_the_path_that_it_leads_to() {
        let loaded = Loaded::new("placing-by-link");
        let (main, tree) = (loaded.folder("main"), loaded.folder("tree"));
        worktree_of(&main, &tree);
        declares(&main, 1);
        let link = loaded.home.folder().join("link");
        std::os::unix::fs::symlink(&tree, &link).expect("a link of a test");
        let of_link = Folder::new(link.display().to_string()).expect("a folder");
        let by_link = Place {
            checkout: Some(of_link.clone()),
            folder: of_link,
            ..place(&tree)
        };
        let _ = loaded.stands(Some(&by_link));
        std::fs::remove_file(tree.join(".git")).expect("a file of a test goes");
        std::fs::create_dir_all(tree.join(".git")).expect("a folder of git");
        let (stands, _) = loaded.stands(Some(&place(&tree)));
        assert_eq!(mains(&stands), [canonical(&main)], "{RULES}");
    }

    /// A session can write another `.git` into its checkout before the next one starts there. So each repository
    /// that git named for a checkout is kept for the next reading, with the place of which it was said first,
    /// beside which the disk is asked. That reading takes them all.
    #[test]
    fn each_word_of_git_on_a_checkout_is_kept_until_the_next_reading() {
        let folder = |path: &str| Folder::new(path.to_owned()).expect("a folder");
        let said = |at: &str, repository: &str| Place {
            folder: folder(at),
            checkout: Some(folder("/work/tree")),
            repository: Some(folder(repository)),
            ..place(Path::new("/work/tree"))
        };
        let first = said("/work/tree/till", "/work/one/.git");
        let other = said("/work/tree", "/work/two/.git");
        let known = Worktrees::default();
        for place in [&first, &other, &said("/work/tree", "/work/one/.git")] {
            known.hears(place);
        }
        assert_eq!(known.heard(), [first, other], "{RULES}");
        assert!(known.heard().is_empty(), "each is learnt once: {RULES}");
    }

    /// Git names a repository of a worktree in a file that a session can write as often as it likes.
    #[test]
    fn a_worktree_keeps_the_main_checkouts_that_it_had_first() {
        let loaded = Loaded::new("placing-many-mains");
        let tree = loaded.folder("tree");
        for n in 0..=MOST_MAINS {
            let main = loaded.folder(&format!("main-{n}"));
            let _ = std::fs::remove_file(tree.join(".git"));
            worktree_of(&main, &tree);
            declares(&main, 1);
            let _ = loaded.stands(Some(&place(&tree)));
        }
        let got = mains(&loaded.stands(Some(&place(&tree))).0);
        assert_eq!(got.len(), MOST_MAINS, "{RULES}");
        let first = canonical(&loaded.folder("main-0"));
        assert_eq!(got.first(), Some(&first), "{RULES}");
    }
}
