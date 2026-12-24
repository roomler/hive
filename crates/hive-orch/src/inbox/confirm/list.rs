//! The list that a person confirms: the standing rules, and the projects in which they hold, each
//! with its folders.
//!
//! What a project is stands in files that a session can write, as the rules do. A session could write
//! the id of another project into its own file, leave out the project above its own, or name a folder
//! that is not its. So the list names each project with the ones above it and with its folders, and a
//! rule answers in those alone ([`super::place`]).
//!
//! It names each project with a folder in or below a folder of one of those as well, also where no rule
//! holds in it. Once a session takes the file of such a one away, the files put its folder to another
//! project that names it or to the one around it, and the list alone still says that it is none of that
//! one's. So a folder stands with the project whose file stands in it, whoever else names it, and with
//! none where the tree leaves that project out. A project that is made there after the confirmation, and
//! one that the tree leaves out, has no place in the list, so its folder is held apart only while its
//! file stands.
//!
//! The registry gives what the files say, and the daemon what stands at the folders that they name
//! ([`Found`]). A folder in a git worktree that stands with a folder of the list is not listed. It
//! stands with the same place in the checkout that holds its repository, where that is a folder of the
//! same project: then neither a new worktree nor one that is removed changes the list. Of a repository
//! whose own checkout is not listed, as a bare one has none, the first worktree by its path is the one
//! that is listed. There a worktree that sorts before it takes its place, and where it is removed its
//! project is stopped, so the person confirms the list again. A folder of the list names its repository
//! and the checkout in which it lies, where its own path does not say both.
//!
//! Two branches of one repository may each hold a project file of their own, so that a worktree is another
//! project than the checkout. Beside a project the list names each such folder with what its file says, also
//! where the tree leaves that other project out. The person was shown it then, and it is no move of the one
//! whose place it takes ([`super::place::moved`]).

use std::borrow::Cow;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use hive_core::id::ProjectId;
use hive_core::name::{LandscapeName, RuleName};
use hive_core::place::{Folder, Spelling, System};
use hive_registry::kinds::inbox::Claim;

use super::super::rules::{ProjectAt, Reach, Spelled, SpelledAt};
use super::says;

/// The standing rules with their projects, as a person confirms them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct List {
    /// Each project in which one of the rules holds, each with a folder in or below a folder of one of
    /// those, and each above any of these, in the order of their paths.
    pub projects: Vec<Project>,
    /// The rules, in the order in which they are asked.
    pub rules: Vec<Spelled>,
}

/// A project of the list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Project {
    /// The project, with its place in the tree.
    pub at: ProjectAt,
    /// Its folders, those of this node first, in the order of their paths. A folder stands with one
    /// project alone.
    pub folders: Vec<ListedFolder>,
    /// The folders of this node at the place of one of these in another checkout of its repository, whose
    /// own file says another project, in the order of their paths. One that is no folder of the list, that
    /// its repository names back and that says what the list has at that place already is not named: a
    /// worktree more of a branch that the person was shown is nothing new to them.
    pub others: Vec<Other>,
}

/// A folder at the place of a project, whose own file says another one.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Other {
    /// The folder. Its repository is one that names it back, as that of any listed folder: without one it
    /// counts for itself, and says nothing of another worktree.
    pub folder: ListedFolder,
    /// The id in its file.
    pub project: ProjectId,
    /// The path in its file.
    pub path: String,
}

impl Project {
    /// What was confirmed for each folder that the list names with it: the id and the path that its file
    /// said.
    pub(super) fn said(&self) -> impl Iterator<Item = (&ListedFolder, (ProjectId, &str))> {
        let own = (self.at.project, self.at.path.as_str());
        let folders = self.folders.iter().map(move |folder| (folder, own));
        folders
            .chain((self.others.iter()).map(|one| (&one.folder, (one.project, one.path.as_str()))))
    }
}

/// A folder of a project of the list.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct ListedFolder {
    /// The node that the file of the project names, or `None` for this one.
    pub node: Option<LandscapeName>,
    /// Its path as the system resolves it. Where no folder stands there, the part of it that stands is
    /// resolved and the rest is as the file gives it, and one of another node is as the file gives it.
    pub folder: String,
    /// Whether a folder of this node stands there.
    pub stands: bool,
    /// The git repository of which it lies in a checkout. `None` for a folder that holds its repository
    /// itself, as most do, and for one in none.
    pub repository: Option<Repository>,
}

impl ListedFolder {
    /// Whether it is one of this node and stood as the list was made.
    pub(super) fn is_one_that_stood(&self) -> bool {
        self.node.is_none() && self.stands
    }

    /// Whether it is the folder `path` of this node, and stands.
    pub(super) fn is_at(&self, path: &Path) -> bool {
        compared();
        self.is_one_that_stood() && Path::new(&self.folder) == path
    }

    /// Its place in its checkout, where that is another one of the repository of the worktree
    /// `worktree`.
    pub(super) fn beside(&self, worktree: &Repository) -> Option<&Path> {
        let own = self.repository.as_ref();
        let is_it = own.is_some_and(|own| own.checkout == worktree.checkout);
        if self.node.is_some() || !self.stands || is_it {
            return None;
        }
        self.place_in(&worktree.common)
    }

    /// Its place in its checkout, where that is one of the repository in `common`.
    pub(super) fn place_in(&self, common: &str) -> Option<&Path> {
        compared();
        let folder = Path::new(&self.folder);
        match &self.repository {
            Some(own) if own.common != common => None,
            Some(own) => folder.strip_prefix(&own.checkout).ok(),
            None => holds(folder, common).then_some(Path::new("")),
        }
    }

    /// Whether it still stands at its path and lies in the repository that the list gives for it, by
    /// what `found` says of it now.
    ///
    /// A worktree is covered by the folder with which it stands. A folder that left its repository since
    /// the confirmation, or that came into another one, says nothing of the worktrees of either.
    pub(super) fn lies_there(&self, found: &dyn Fn(&Path) -> Option<Found>) -> bool {
        let folder = Path::new(&self.folder);
        let Some(now) = found(folder).filter(|now| now.real == self.folder) else {
            return false;
        };
        let of = now.repository();
        match &self.repository {
            Some(own) => of == Some(own),
            None => {
                of.is_some_and(|of| Path::new(&of.checkout) == folder && holds(folder, &of.common))
            }
        }
    }
}

/// The path `path`, which a file names, as the rules of this system spell it ([`Spelling`]). The disk is asked
/// for that one and never for the text of the file. `None` where it is none that a file may hold.
pub fn spelled(path: &Path) -> Option<PathBuf> {
    let folder = Folder::new(path.to_str()?).ok()?;
    Some(PathBuf::from(Spelling::of(System::here(), &folder).text()))
}

/// The folder `path` as the system resolves it. Where none stands there, the nearest one above it that
/// stands is resolved, and the names below that one are as they are written.
///
/// A session can write a path of thousands of names into its project file, and each ask may be one of the
/// disk. What stands below a folder stands in it, so the nearest one is found by halving: at most 16 asks,
/// for the longest path that a file may hold. For that the path is spelled by the rules of the system first
/// ([`spelled`]): Windows takes away the name before a `..` without a look at the disk, so there a folder
/// may stand below a name that does not.
pub fn resolved(path: &Path, found: &dyn Fn(&Path) -> Option<Found>) -> PathBuf {
    looked_at(path, found).0
}

/// The same, with what stands at the folder itself.
fn looked_at(path: &Path, found: &dyn Fn(&Path) -> Option<Found>) -> (PathBuf, Option<Found>) {
    let Some(path) = spelled(path) else {
        return (path.to_owned(), None);
    };
    if let Some(whole) = found(&path) {
        return (PathBuf::from(&whole.real), Some(whole));
    }
    let above: Vec<&Path> = path.ancestors().skip(1).collect();
    let (mut none, mut stands) = (0, above.len());
    let mut nearest = None;
    while none < stands {
        let half = none.midpoint(stands);
        match found(above[half]) {
            Some(found) => {
                nearest = Some((above[half], found.real));
                stands = half;
            }
            None => none = half + 1,
        }
    }
    let on_it = nearest.and_then(|(above, real)| {
        let mut resolved = PathBuf::from(real);
        resolved.extend(path.strip_prefix(above).ok()?);
        Some(resolved)
    });
    (on_it.unwrap_or(path), None)
}

/// What stands at the folders of this node in one look, each asked for once.
pub(super) struct Once<'a> {
    found: &'a dyn Fn(&Path) -> Option<Found>,
    asked: RefCell<BTreeMap<PathBuf, Option<Found>>>,
}

impl<'a> Once<'a> {
    pub(super) fn new(found: &'a dyn Fn(&Path) -> Option<Found>) -> Self {
        let asked = RefCell::default();
        Self { found, asked }
    }

    /// What stands at `path`.
    pub(super) fn found(&self, path: &Path) -> Option<Found> {
        if let Some(known) = self.asked.borrow().get(path) {
            return known.clone();
        }
        let found = (self.found)(path);
        let mut asked = self.asked.borrow_mut();
        asked.insert(path.to_owned(), found.clone());
        found
    }
}

/// Whether `folder` is the checkout that holds the repository in `common`.
fn holds(folder: &Path, common: &str) -> bool {
    folder.join(".git") == Path::new(common)
}

/// What stands at a folder of this node, as the daemon finds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// The path of the folder, as the system resolves it.
    pub real: String,
    /// Each `.git` that stands in it or in a folder above it, the nearest first, also one that nobody can
    /// read.
    pub gits: Vec<Git>,
}

impl Found {
    /// The git repository of which it lies in a checkout, where the nearest `.git` says so by both sides.
    pub(super) fn repository(&self) -> Option<&Repository> {
        self.gits.first()?.by_both_sides()
    }

    /// What `places` hold at the place that it has in a checkout, by what the `.git` of that checkout says
    /// alone.
    pub(super) fn at_its_place<'p, T>(&self, places: &'p Places<T>) -> impl Iterator<Item = &'p T> {
        self.at_the_place(places, Git::by_its_own_side)
    }

    /// The same by a checkout that the repository names as well.
    fn at_its_place_by_both<'p, T>(&self, places: &'p Places<T>) -> impl Iterator<Item = &'p T> {
        self.at_the_place(places, Git::by_both_sides)
    }

    /// What `places` hold at its place in each checkout that `by` makes of a `.git` at or above it.
    fn at_the_place<'p, T>(
        &self,
        places: &'p Places<T>,
        by: fn(&Git) -> Option<&Repository>,
    ) -> impl Iterator<Item = &'p T> {
        let real = Path::new(&self.real);
        let checkouts = self.gits.iter().filter_map(by);
        checkouts.flat_map(move |of| places.at(of, real))
    }
}

/// A checkout of a git repository as the list names it, with the folder of the repository. Each path is
/// as the system resolved it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Repository {
    /// The folder in which git keeps the repository, which all its worktrees have in common.
    pub common: String,
    /// The checkout: the one that holds that folder, or a worktree.
    pub checkout: String,
}

/// A checkout of a git repository that stands on this node, as the files of git say it from both sides.
///
/// A session can write a file `.git` in a folder of its own that names any repository, and its folder
/// would then stand with the folders that the person confirmed in it. So a worktree is made only of what
/// the worktree and the repository each say of the other ([`Checkout::worktree`]), and nothing else
/// makes one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Checkout(Repository);

/// What the files of git say of a worktree. Each path is as the system resolves it.
#[derive(Clone, Copy, Debug)]
pub struct Links<'a> {
    /// The folder that the file `.git` of the worktree names: what git keeps of the worktree.
    pub names: &'a Path,
    /// The folder of the repository that the file `commondir` in that folder names.
    pub common: &'a Path,
    /// The file that the file `gitdir` in that folder names: the `.git` of the worktree.
    pub names_back: &'a Path,
}

impl Checkout {
    /// The checkout at `folder`, which holds its repository itself: a folder `.git` stands in it, which the
    /// system resolves to `git`. `None` where that is another folder, as where a link stands there.
    pub fn whole(folder: &Path, git: &Path) -> Option<Self> {
        (git == folder.join(".git")).then(|| Self::at(folder, git))?
    }

    /// The worktree at `folder`, whose `.git` is a file, by what the files of git say. `None` where one
    /// side does not name the other: where git keeps nothing of a worktree at the place that the file
    /// `.git` names, or where what it keeps there is of a worktree elsewhere, as of one that was moved
    /// or copied.
    pub fn worktree(folder: &Path, links: Links<'_>) -> Option<Self> {
        let kept = links.names.parent()? == links.common.join("worktrees");
        let named_back = links.names_back == folder.join(".git");
        (kept && named_back).then(|| Self::at(folder, links.common))?
    }

    fn at(folder: &Path, common: &Path) -> Option<Self> {
        Some(Self(Repository {
            common: common.to_str()?.to_owned(),
            checkout: folder.to_str()?.to_owned(),
        }))
    }

    /// The repository, with the checkout.
    pub fn of(&self) -> &Repository {
        &self.0
    }
}

/// What a `.git` says of the folder in which it stands.
///
/// To answer, both sides have to name each other. To ask, the side of the folder is enough: a worktree of
/// which the project file is gone is none of the project around it, whatever became of its repository
/// since, and what a session writes there takes an answer away and gives none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Git {
    /// A checkout, by both sides.
    Both(Checkout),
    /// The folder names this repository, and that one does not say the same back.
    Own(Repository),
    /// What stands at the `.git` of this folder names no repository, or does not read.
    None(PathBuf),
}

impl Git {
    /// The `.git` of `folder` by its own side: it names `names`, which is the folder that a repository keeps
    /// of a worktree, or the folder of a repository. The part of `names` that stands is as the system
    /// resolves it.
    pub fn own(folder: &Path, names: &Path) -> Self {
        let kept = names.parent();
        let kept = kept.filter(|kept| kept.file_name() == Some(OsStr::new("worktrees")));
        let common = kept.and_then(Path::parent).unwrap_or(names);
        match Checkout::at(folder, common) {
            Some(Checkout(of)) => Self::Own(of),
            None => Self::None(folder.to_owned()),
        }
    }

    /// The folder in which it stands.
    pub(super) fn folder(&self) -> &Path {
        match self {
            Self::Both(Checkout(of)) | Self::Own(of) => Path::new(&of.checkout),
            Self::None(folder) => folder,
        }
    }

    /// The repository that it names.
    pub(super) fn names(&self) -> Option<&str> {
        self.by_its_own_side().map(|of| of.common.as_str())
    }

    /// The checkout that it makes of its folder, where the repository says the same.
    fn by_both_sides(&self) -> Option<&Repository> {
        match self {
            Self::Both(checkout) => Some(checkout.of()),
            Self::Own(_) | Self::None(_) => None,
        }
    }

    /// The checkout that it makes of its folder, whatever the repository says back.
    fn by_its_own_side(&self) -> Option<&Repository> {
        match self {
            Self::Both(Checkout(of)) | Self::Own(of) => Some(of),
            Self::None(_) => None,
        }
    }
}

impl Repository {
    /// Whether the checkout is a worktree, and not the one that holds the repository.
    pub(super) fn is_worktree(&self) -> bool {
        !holds(Path::new(&self.checkout), &self.common)
    }
}

/// The list of what the files declare now, with where each rule stands.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Listing {
    /// The list.
    pub list: List,
    /// The line at which each of its rules stands in its file, from 1.
    pub lines: Vec<u32>,
}

impl List {
    /// The project of this id.
    pub fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects.iter().find(|one| one.at.project == id)
    }

    /// The project `id` and those above it to the top, or `None` where the list does not hold one of
    /// them.
    pub(super) fn upwards(&self, id: ProjectId) -> Option<Vec<&Project>> {
        let mut chain = vec![self.project(id)?];
        while let Some(above) = chain.last().and_then(|one| one.at.parent) {
            // A list whose projects stand in a circle is none that a build makes.
            if chain.len() > self.projects.len() {
                return None;
            }
            chain.push(self.project(above)?);
        }
        Some(chain)
    }
}

impl Listing {
    /// The list of the rules `rules` over the projects `projects` of the tree, where every project file
    /// that loads says `claims`. `found` says what stands at a folder of this node, and gives `None` where
    /// no folder does.
    ///
    /// A folder stands with the project whose file stands in it, and where none does, with the first one
    /// whose file names it, to which the daemon files a session there as well. The file of another one that
    /// names it claims it ([`super::place::stops`]). A rule of the file of a project that the tree leaves
    /// out holds in no project, so it is none of the list.
    pub fn new(
        rules: &[SpelledAt],
        projects: &[ProjectAt],
        claims: &[Claim],
        found: &dyn Fn(&Path) -> Option<Found>,
    ) -> Self {
        let once = Once::new(found);
        let found = &|path: &Path| once.found(path);
        let tree: BTreeSet<ProjectId> = projects.iter().map(|at| at.project).collect();
        let in_the_tree = |project: ProjectId| tree.contains(&project);
        let given: Vec<Given> = (claims.iter())
            .flat_map(|claim| Given::of(claim, found))
            .collect();
        let mut of: BTreeMap<&Key, ProjectId> = BTreeMap::new();
        for one in given.iter().filter(|one| one.stands_in) {
            of.entry(&one.key).or_insert(one.project);
        }
        for one in given.iter().filter(|one| in_the_tree(one.project)) {
            of.entry(&one.key).or_insert(one.project);
        }
        let mut own: BTreeMap<ProjectId, Vec<&Given>> = BTreeMap::new();
        for one in (given.iter()).filter(|one| of.get(&one.key) == Some(&one.project)) {
            own.entry(one.project).or_default().push(one);
        }
        let rules: Vec<&SpelledAt> = (rules.iter())
            .filter(|at| at.rule.project.is_none_or(in_the_tree))
            .collect();
        let held = held(&rules, projects, &given);
        // The folder with which each worktree stands, by the path that a file gives for the worktree.
        let mut stand_with: BTreeMap<PathBuf, String> = BTreeMap::new();
        let mut listed: Vec<Project> = Vec::new();
        for at in projects.iter().filter(|at| held.contains(&at.project)) {
            let mut folders: Vec<ListedFolder> = Vec::new();
            let mut beside: Vec<(PathBuf, Found)> = Vec::new();
            for one in own.get(&at.project).into_iter().flatten() {
                let (node, folder) = one.key.clone();
                let as_written = ListedFolder {
                    node,
                    folder,
                    stands: false,
                    repository: None,
                };
                let lies_in = |found: &Found| found.repository().cloned();
                match &one.found {
                    None => folders.push(as_written),
                    Some(found) if lies_in(found).is_some_and(|of| of.is_worktree()) => {
                        beside.push((PathBuf::from(&one.text), found.clone()));
                    }
                    Some(found) => folders.push(ListedFolder {
                        repository: lies_in(found)
                            .filter(|of| !holds(Path::new(&found.real), &of.common)),
                        stands: true,
                        ..as_written
                    }),
                }
            }
            beside.sort_by(|one, other| one.1.real.cmp(&other.1.real));
            let mut taken: Places<usize> = Places::default();
            for (n, folder) in folders.iter().enumerate() {
                taken.add(folder, n);
            }
            for (path, found) in beside {
                let of = found.repository();
                let real = Path::new(&found.real);
                let with = of.and_then(|of| taken.at(of, real).next());
                if let Some(with) = with.map(|n| &folders[*n]) {
                    // A file may name one worktree twice, and it stands with no other one for that.
                    if with.folder != found.real {
                        stand_with.insert(path, with.folder.clone());
                    }
                    continue;
                }
                let folder = ListedFolder {
                    node: None,
                    folder: found.real.clone(),
                    stands: true,
                    repository: of.cloned(),
                };
                taken.add(&folder, folders.len());
                folders.push(folder);
            }
            folders.sort_unstable();
            folders.dedup();
            listed.push(Project {
                at: at.clone(),
                folders,
                others: Vec::new(),
            });
        }
        name_others(&mut listed, claims, found);
        let mut listing = Self {
            list: List {
                projects: listed,
                rules: Vec::new(),
            },
            lines: Vec::new(),
        };
        listing.name_rules(&rules, &stand_with, found);
        listing
    }

    /// Names the rules, but for each one of a file in a worktree that says what the rule of this name says
    /// in the folder with which that one stands (`stand_with`).
    ///
    /// A session may write thousands of rules into two files, and thousands of folders beside them. So the
    /// folder of a file is found once for all its rules, and a rule is held against those of its name alone.
    fn name_rules(
        &mut self,
        rules: &[&SpelledAt],
        stand_with: &BTreeMap<PathBuf, String>,
        found: &dyn Fn(&Path) -> Option<Found>,
    ) {
        let checkout = |at: &&'_ SpelledAt| at.checkout.clone();
        let checkouts: BTreeSet<PathBuf> = rules.iter().filter_map(checkout).collect();
        let real = |checkout: PathBuf| Some((found(&checkout)?.real, checkout));
        let real: BTreeMap<PathBuf, String> = (checkouts.into_iter().filter_map(real))
            .map(|(real, checkout)| (checkout, real))
            .collect();
        let mut there: BTreeMap<(&str, &RuleName), Vec<&Spelled>> = BTreeMap::new();
        for at in rules {
            if let Some(real) = at.checkout.as_ref().and_then(|at| real.get(at)) {
                let of_the_name = there.entry((real, &at.rule.name)).or_default();
                of_the_name.push(&at.rule);
            }
        }
        for at in rules {
            let with = at.checkout.as_ref().and_then(|at| stand_with.get(at));
            let others = with.and_then(|with| there.get(&(with.as_str(), &at.rule.name)));
            let is_said = |other: &&Spelled| {
                compared();
                says(other, &at.rule)
            };
            if !others.into_iter().flatten().any(is_said) {
                self.list.rules.push(at.rule.clone());
                self.lines.push(at.line);
            }
        }
    }
}

/// How the list knows a folder: the node that a file names for it, and its path, as the system resolves
/// it on this node ([`resolved`]).
type Key = (Option<LandscapeName>, String);

/// A folder that a project file gives its project: the one in which it stands, or one that it names.
struct Given {
    key: Key,
    /// The path as the file gives it.
    text: String,
    project: ProjectId,
    /// Whether the file stands in it.
    stands_in: bool,
    /// What stands there, where it is a folder of this node.
    found: Option<Found>,
}

impl Given {
    /// The folders that the file of `claim` gives, the one in which it stands first. A path that is no
    /// Unicode is none of the list.
    fn of(claim: &Claim, found: &dyn Fn(&Path) -> Option<Found>) -> Vec<Self> {
        let one = |node: Option<LandscapeName>, text: &str, stands_in| {
            let (path, found) = match node {
                None => looked_at(Path::new(text), found),
                Some(_) => (text.into(), None),
            };
            let path = path.into_os_string().into_string();
            Self {
                found,
                key: (node, path.unwrap_or_else(|_| text.to_owned())),
                text: text.to_owned(),
                project: claim.project,
                stands_in,
            }
        };
        let own = claim.checkout.as_deref().and_then(Path::to_str);
        let named =
            (claim.folders.iter()).map(|(node, folder)| (node.clone(), folder.as_str(), false));
        (own.into_iter().map(|own| (None, own, true)))
            .chain(named)
            .map(|(node, text, stands_in)| one(node, text, stands_in))
            .collect()
    }
}

/// The names of a path in their order, by which many folders are held against many others. A file may name
/// thousands of folders, so nothing here holds each of them against each other one: they are sorted by their
/// names, and what lies below a folder comes right behind it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Names {
    node: Option<LandscapeName>,
    /// Each name with a zero behind it, which stands in no path. So one text begins with another where the
    /// folder is that one or lies below it, and nowhere else.
    text: String,
}

impl Names {
    /// The names of `folder`. One of another node is held against others of that node alone, by its text and
    /// with the sign before each name, since its system may write a path in another way than this one.
    fn of((node, folder): &Key) -> Self {
        let mut text = String::with_capacity(folder.len() + 8);
        if node.is_none() {
            for name in Path::new(folder).components() {
                text.push_str(&as_one_name(name.as_os_str()));
                text.push('\0');
            }
        } else {
            for sign in folder.chars() {
                if SIGNS.contains(&sign) {
                    text.push('\0');
                }
                text.push(sign);
            }
            text.push('\0');
        }
        Self {
            node: node.clone(),
            text,
        }
    }

    /// The names of a folder that others may lie in: one of another node without a sign at its end.
    fn around((node, folder): &Key) -> Self {
        match node {
            None => Self::of(&(None, folder.clone())),
            node => Self::of(&(node.clone(), folder.trim_end_matches(SIGNS).to_owned())),
        }
    }

    /// Whether it is the folder `around` or lies below it.
    fn is_in(&self, around: &Self) -> bool {
        compared();
        self.node == around.node && self.text.starts_with(&around.text)
    }
}

impl Ord for Names {
    fn cmp(&self, other: &Self) -> Ordering {
        compared();
        (self.node.cmp(&other.node)).then_with(|| self.text.cmp(&other.text))
    }
}

impl PartialOrd for Names {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// What parts the names of a path on one system or another.
const SIGNS: [char; 2] = ['/', '\\'];

/// The name as one text for every name that the file system of this node may take for it. Two paths that
/// stand are each in its true case, and of one that does not nobody can ask: on macOS and Windows two names
/// that differ in their case alone count as one, and the list may then name a project more than it needs.
fn as_one_name(name: &OsStr) -> Cow<'_, str> {
    let name = name.to_string_lossy();
    match cfg!(any(windows, target_os = "macos")) {
        true => name.to_lowercase().into(),
        false => name,
    }
}

/// What is known of folders, by the places that they take in the checkouts of their repositories: by the folder
/// of the repository, and by the place in the checkout. Both are held as paths, since one path may be written
/// with one sign or the other on Windows.
///
/// A worktree has each place of the other checkouts of its repository once more, so this finds what stands
/// at the same place there without a look at every folder.
pub(super) struct Places<T>(BTreeMap<PathBuf, BTreeMap<PathBuf, Vec<T>>>);

impl<T> Default for Places<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T> Places<T> {
    /// Adds `what` at the place of `folder` in its checkout, where the folder stands on this node.
    pub(super) fn add(&mut self, folder: &ListedFolder, what: T) {
        if folder.node.is_some() || !folder.stands {
            return;
        }
        let path = Path::new(&folder.folder);
        let (common, checkout) = match &folder.repository {
            Some(of) => (PathBuf::from(&of.common), Path::new(&of.checkout)),
            None => (path.join(".git"), path),
        };
        if let Ok(place) = path.strip_prefix(checkout) {
            let places = self.0.entry(common).or_default();
            places.entry(place.to_owned()).or_default().push(what);
        }
    }

    /// What stands at the place that `folder` has in the checkout `of`, in the order in which it was added.
    pub(super) fn at(&self, of: &Repository, folder: &Path) -> impl Iterator<Item = &T> {
        compared();
        let place = folder.strip_prefix(&of.checkout).ok();
        let places = self.0.get(Path::new(&of.common));
        let there = place.and_then(|place| places?.get(place));
        there.into_iter().flatten().inspect(|_| compared())
    }
}

/// Counts each time that a folder, a file or a rule is held against another one, for the tests of files that
/// hold thousands.
pub(super) fn compared() {
    #[cfg(test)]
    COMPARED.with(|count| count.set(count.get() + 1));
}

#[cfg(test)]
thread_local! {
    pub(super) static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The id and the path that a project file says.
type FileSays = (ProjectId, Rc<str>);

/// Names beside each project of the list the folders at its place whose own file, one of `claims`, says
/// another project ([`Project::others`]).
fn name_others(listed: &mut [Project], claims: &[Claim], found: &dyn Fn(&Path) -> Option<Found>) {
    let own = |claim: &Claim| Some((found(claim.checkout.as_deref()?)?, claim.clone()));
    let mut own: Vec<(Found, Claim)> = claims.iter().filter_map(own).collect();
    own.sort_by(|one, other| one.0.real.cmp(&other.0.real));
    own.dedup_by(|one, other| one.0.real == other.0.real);
    let mut stand: BTreeSet<PathBuf> = BTreeSet::new();
    // Each with the place of its project in the list, or with none where it is one of the others.
    let mut places: Places<(Option<usize>, FileSays)> = Places::default();
    for (n, project) in listed.iter().enumerate() {
        let says: FileSays = (project.at.project, project.at.path.as_str().into());
        for folder in &project.folders {
            places.add(folder, (Some(n), says.clone()));
        }
        let folders = project.folders.iter().filter(|one| one.is_one_that_stood());
        stand.extend(folders.map(|one| PathBuf::from(&one.folder)));
    }
    for (there, claim) in own {
        let says: FileSays = (claim.project, claim.path.as_str().into());
        let is_listed = stand.contains(Path::new(&there.real));
        let is_covered = (there.at_its_place_by_both(&places)).any(|(_, said)| *said == says);
        if is_covered && !is_listed {
            continue;
        }
        let of = there.repository();
        let other = Other {
            folder: ListedFolder {
                node: None,
                folder: there.real.clone(),
                stands: true,
                repository: of
                    .filter(|of| !holds(Path::new(&there.real), &of.common))
                    .cloned(),
            },
            project: claim.project,
            path: claim.path.clone(),
        };
        let at_its_place: BTreeSet<usize> = (there.at_its_place(&places))
            .filter_map(|(n, _)| *n)
            .collect();
        let mut is_named = false;
        for n in at_its_place {
            let project = &mut listed[n];
            if (project.at.project, project.at.path.as_str()) != (says.0, &*says.1) {
                project.others.push(other.clone());
                is_named = true;
            }
        }
        if is_named {
            places.add(&other.folder, (None, says));
        }
    }
}

/// The projects of the list of `rules`: those in which one of them holds, those with a folder in or below a
/// folder of one of these, and those above any of them. The folders of a project are all that its files
/// give (`given`), also one that is not listed with it.
fn held(rules: &[&SpelledAt], projects: &[ProjectAt], given: &[Given]) -> BTreeSet<ProjectId> {
    let mut held: BTreeSet<ProjectId> = BTreeSet::new();
    for at in rules {
        match &at.rule.holds_in {
            Reach::Everywhere => held.extend(projects.iter().map(|at| at.project)),
            Reach::Projects(named) => held.extend(named),
        }
    }
    // The outermost ones alone: what lies in another one of them lies in that one.
    let of_these = given.iter().filter(|one| held.contains(&one.project));
    let mut around: Vec<Names> = of_these.map(|one| Names::around(&one.key)).collect();
    around.sort_unstable();
    around.dedup_by(|one, outer| one.is_in(outer));
    // No other one of these comes between a folder and the one around it, so that is the last one before it.
    let is_inside = |one: &&Given| {
        let names = Names::of(&one.key);
        let before = around.partition_point(|around| *around <= names);
        let last = before.checked_sub(1).map(|last| &around[last]);
        last.is_some_and(|around| names.is_in(around))
    };
    let inside = given.iter().filter(is_inside).map(|one| one.project);
    let inside: Vec<ProjectId> = inside.collect();
    held.extend(inside);
    // Each stands after the one above it, so one way back takes in every one above.
    for at in projects.iter().rev() {
        if let Some(parent) = at.parent.filter(|_| held.contains(&at.project)) {
            held.insert(parent);
        }
    }
    held
}
