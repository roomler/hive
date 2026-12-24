//! Whether a confirmed rule may answer where a session asks, and what stops the rules in a confirmed
//! project.
//!
//! A run is filed under a project once, by the files as they were then, and a file may say something
//! else since. So [`of`] gives a project only where three agree at the answer: the project of the
//! run, the one to which the files put the folder of the session now, and the one that the person
//! confirmed for that folder. That one and each above it has to stand at its place, with its id, its
//! name, its path and the project above it. A rule that asks names a project by its path, so one that
//! took another name would be answered by a rule that holds everywhere and not be reached by one that
//! the person writes for it. A folder that the files of two projects give is answered by no rule: a
//! session could take the file of the one away, and the other one's rules would answer there. Everywhere
//! else, and where the daemon cannot tell, no rule answers and the person is asked. The daemon asks it
//! by [`super::in_force::InForce`] alone.
//!
//! [`stops`] says where nothing answers for now, and [`moved`] which projects left the place that the
//! person confirmed, so that their rules wait for the next confirmation. Everywhere here a worktree of git
//! is judged by one principle: to answer, both sides have to name each other. To ask, and to lapse, the
//! `.git` of the worktree itself is enough.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hive_core::id::ProjectId;
use hive_registry::kinds::inbox::{Claim, LiesIn, NotRead};

use super::super::rules::ProjectAt;
use super::list::{Found, Git, List, ListedFolder, Once, Places, Project, compared, resolved};

/// Where a session asks, as the daemon finds it at the answer. Each path is as the system resolves
/// it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Where {
    /// The folder in which it works.
    pub folder: PathBuf,
    /// The nearest folder at or above that one in which a project file stands or that one names, and
    /// the project to which all files together put it: `None` where there is none, where its project
    /// file does not load and where the tree leaves its project out.
    pub declares: Option<(PathBuf, ProjectId)>,
    /// Each `.git` that stands in the folder or in one above it, the nearest first, also one that nobody
    /// can read. A session can make a repository in any folder of a worktree, so the nearest one alone
    /// does not say in which others the folder lies.
    pub gits: Vec<Git>,
}

/// The project in which the rules of the confirmed list answer a session that asks at `at` and whose
/// run is filed to `run`, or `None` where none answers. `stopped` are the projects in which something
/// stops them ([`stops`]), `projects` those of the tree now, `given` what the look found of the folders that
/// the project files give, and `found` says what stands now at a confirmed folder, with the repository in
/// which it lies.
pub(super) fn of(
    confirmed: &List,
    stopped: &BTreeMap<ProjectId, Stop>,
    (projects, given): (&[ProjectAt], &Given),
    (run, at): (ProjectId, &Where),
    found: &dyn Fn(&Path) -> Option<Found>,
) -> Option<ProjectId> {
    let (declares, filed) = at.declares.as_ref()?;
    let (one, folder) = listed(confirmed, at, (declares, *filed), given, found)?;
    let project = one.at.project;
    if *filed != project || run != project {
        return None;
    }
    let same = (confirmed.upwards(project)?.into_iter())
        .all(|one| !stopped.contains_key(&one.at.project) && projects.contains(&one.at));
    if !same {
        return None;
    }
    let is_open = |folder: &Path| given.of_two.contains(folder);
    (!is_open(declares) && !is_open(folder)).then_some(project)
}

/// A project file, with the folders of this node that it gives.
struct File<'a> {
    claim: &'a Claim,
    /// What stands at the folder in which the file stands.
    own: Option<Found>,
    /// The folder in which it stands, where that is a checkout, as the system resolves it.
    stands_in: Option<PathBuf>,
}

/// The project files of a look, found by what they say and by the folders that they give.
///
/// A session may write a file with as many folders and as long a path as a file holds, and thousands of files
/// into the home. So each folder is resolved once a look, and no file is held against each other one, against
/// each folder of another one or against each project of the list.
struct Files<'a> {
    /// The files, in the order of the look. The others name each by its place here.
    all: Vec<File<'a>>,
    of_project: BTreeMap<ProjectId, Vec<usize>>,
    of_path: BTreeMap<&'a str, Vec<usize>>,
    of_both: BTreeMap<(ProjectId, &'a str), Vec<usize>>,
    /// The files that give a folder of this node, by that folder as the system resolves it: each with whether
    /// it names the folder, and does not stand in it.
    give: BTreeMap<PathBuf, Vec<(usize, bool)>>,
}

impl<'a> Files<'a> {
    fn new(claims: &'a [Claim], found: &dyn Fn(&Path) -> Option<Found>) -> Self {
        let mut files = Self {
            all: Vec::new(),
            of_project: BTreeMap::new(),
            of_path: BTreeMap::new(),
            of_both: BTreeMap::new(),
            give: BTreeMap::new(),
        };
        for (at, claim) in claims.iter().enumerate() {
            let own = claim.checkout.as_deref();
            let stands_in = own.map(|own| resolved(own, found));
            let named = claim.folders.iter().filter(|(node, _)| node.is_none());
            let named = named.map(|(_, folder)| resolved(Path::new(folder.as_str()), found));
            let gives = (stands_in.iter().cloned().map(|folder| (folder, false)))
                .chain(named.map(|folder| (folder, true)));
            for (folder, is_named) in gives {
                files.give.entry(folder).or_default().push((at, is_named));
            }
            files.of_project.entry(claim.project).or_default().push(at);
            files.of_path.entry(&claim.path).or_default().push(at);
            let both = (claim.project, claim.path.as_str());
            files.of_both.entry(both).or_default().push(at);
            files.all.push(File {
                claim,
                own: own.and_then(found),
                stands_in,
            });
        }
        files
    }

    /// The files that give the folder `folder` of this node, each with whether it names it.
    fn give(&self, folder: &Path) -> impl Iterator<Item = (usize, bool)> + '_ {
        let give = self.give.get(folder).into_iter().flatten().copied();
        give.inspect(|_| compared())
    }

    /// The files that say the id of `project`, and then those that say its path.
    fn name(&self, project: &Project) -> impl Iterator<Item = usize> + '_ {
        let of_project = self.of_project.get(&project.at.project);
        let of_path = self.of_path.get(project.at.path.as_str());
        let of_either = of_project.into_iter().chain(of_path).flatten().copied();
        of_either.inspect(|_| compared())
    }

    /// The files that say of `project` what was confirmed.
    fn as_confirmed<'s>(&'s self, project: &'s Project) -> impl Iterator<Item = usize> + 's {
        let both = (project.at.project, project.at.path.as_str());
        let of_both = self.of_both.get(&both).into_iter().flatten().copied();
        of_both.inspect(|_| compared())
    }
}

/// The folders that the confirmed list names on this node and that stood then, also those beside a project
/// ([`Project::others`]), found by their paths and by their places in the checkouts of their repositories.
struct Stood<'a> {
    at: BTreeMap<&'a Path, Vec<Confirmed<'a>>>,
    places: Places<Confirmed<'a>>,
}

/// A folder of the confirmed list, with what was confirmed for it.
#[derive(Clone, Copy)]
struct Confirmed<'a> {
    folder: &'a ListedFolder,
    /// The place in the list of the project whose folder it is, or `None` for one beside a project.
    of: Option<usize>,
    /// The id and the path that its file said.
    said: (ProjectId, &'a str),
}

impl<'a> Stood<'a> {
    fn new(confirmed: &'a List) -> Self {
        let mut stood = Self {
            at: BTreeMap::new(),
            places: Places::default(),
        };
        for (n, project) in confirmed.projects.iter().enumerate() {
            for (at, (folder, said)) in project.said().enumerate() {
                let of = (at < project.folders.len()).then_some(n);
                let one = Confirmed { folder, of, said };
                if folder.is_one_that_stood() {
                    let path = Path::new(&folder.folder);
                    stood.at.entry(path).or_default().push(one);
                }
                stood.places.add(folder, one);
            }
        }
        stood
    }

    /// The folders of the list that the folder `own` is.
    fn at(&self, own: &Found) -> impl Iterator<Item = &Confirmed<'a>> {
        let at = self.at.get(Path::new(&own.real));
        at.into_iter().flatten().inspect(|_| compared())
    }

    /// The projects in a checkout of which the folder `own` lies, by their places in the list: it was
    /// confirmed for them, or it is a worktree at the place of one of their folders that still lies in the
    /// repository of the list.
    fn lies_in(
        &self,
        own: Option<&Found>,
        found: &dyn Fn(&Path) -> Option<Found>,
    ) -> BTreeSet<usize> {
        let Some(own) = own else {
            return BTreeSet::new();
        };
        let mut lies_in: BTreeSet<usize> = self.at(own).filter_map(|one| one.of).collect();
        let Some(worktree) = own.repository().filter(|of| of.is_worktree()) else {
            return lies_in;
        };
        let mut stands_with = BTreeSet::new();
        for one in self.places.at(worktree, Path::new(&own.real)) {
            let Some(project) = one.of else {
                continue;
            };
            // It stands with the first folder of a project there, whatever became of that one.
            if stands_with.insert(project) && one.folder.lies_there(found) {
                lies_in.insert(project);
            }
        }
        lies_in
    }
}

/// What a look found of the folders of this node that the project files give, for the questions of the
/// sessions until the next look. A session may write thousands of folders into a file, each with a path of
/// thousands of names, so the answer to a question waits for none of them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Given {
    /// Each folder that the files of two projects give, also where the tree leaves one of them out.
    of_two: BTreeSet<PathBuf>,
    /// Where each folder of the confirmed list is that did not stand at the confirmation, by its path there.
    /// The file may name it through a link, or in another case where the system tells no case apart.
    to_come: BTreeMap<PathBuf, PathBuf>,
}

impl Given {
    /// What `claims`, which every project file says that loads, give beside the list `confirmed`. `found` says
    /// what stands at a folder of this node.
    pub fn new(confirmed: &List, claims: &[Claim], found: &dyn Fn(&Path) -> Option<Found>) -> Self {
        let once = Once::new(found);
        let found = &|path: &Path| once.found(path);
        let mut of_two = BTreeSet::new();
        let files = Files::new(claims, found);
        for (folder, give) in files.give {
            let mut projects = give.iter().map(|(at, _)| files.all[*at].claim.project);
            let first = projects.next();
            if projects.any(|project| Some(project) != first) {
                of_two.insert(folder);
            }
        }
        let to_come = folders(confirmed).filter(|(_, folder)| !folder.stands);
        let to_come = to_come.map(|(_, folder)| PathBuf::from(&folder.folder));
        Self {
            of_two,
            to_come: to_come
                .map(|at| (at.clone(), resolved(&at, found)))
                .collect(),
        }
    }

    /// Where each folder of the list on this node stands now. One that stood at the confirmation is known by
    /// its path.
    fn stand_now<'a>(&self, confirmed: &'a List) -> Vec<Stands<'a>> {
        let stands = |(project, folder): (&'a Project, &'a ListedFolder)| {
            let path = Path::new(&folder.folder);
            let at = (!folder.stands).then(|| self.to_come.get(path)).flatten();
            (
                project,
                folder,
                at.map_or_else(|| path.to_owned(), Clone::clone),
            )
        };
        folders(confirmed).map(stands).collect()
    }
}

/// The project that was confirmed for the folder of the session, with the folder of the list that says
/// so, where the nearest folder of the list at or above it is the one that declares its project now, which
/// the files put to `filed`.
///
/// A worktree holds each place of the other checkouts of its repository once more. So a folder of the
/// list there counts here as well: a project whose file is gone in the worktree alone is missed
/// ([`hides`]), and a folder that was not confirmed itself stands with the same place there, where the
/// confirmed folder lies in that repository to this moment. The folder may lie in several checkouts, one in
/// the other: a project is missed in each of them, and the folder that declares its project stands with
/// others by the nearest `.git` at or above it alone.
fn listed<'a>(
    confirmed: &'a List,
    at: &Where,
    (declares, filed): (&Path, ProjectId),
    given: &Given,
    found: &dyn Fn(&Path) -> Option<Found>,
) -> Option<(&'a Project, &'a Path)> {
    let list = given.stand_now(confirmed);
    let own = nearest(&list, &at.folder).filter(|own| own.starts_with(declares));
    if own.is_some_and(|own| own != declares) {
        return None;
    }
    if (at.gits.iter()).any(|git| hides(confirmed, git, &at.folder, declares)) {
        return None;
    }
    if let Some(own) = own {
        return only(&list, own);
    }
    let git = (at.gits.iter()).find(|git| declares.starts_with(git.folder()))?;
    let Git::Both(of) = git else {
        return None;
    };
    let of = of.of();
    let place = declares.strip_prefix(&of.checkout).ok()?;
    let mut same = folders(confirmed).filter(|(project, there)| {
        of.is_worktree()
            && there.beside(of) == Some(place)
            && project.at.project == filed
            && there.lies_there(found)
    });
    same.find_map(|(_, there)| only(&list, Path::new(&there.folder)))
}

/// Whether `folder` lies, in the checkout of `git`, at the place of a folder of the list that is nearer to
/// it than `declares`: the file of that one's project is gone in the checkout.
///
/// The side of the checkout is enough here, whatever its repository says back and wherever the confirmed
/// folder lies by now. A session can spoil either, and the folder would fall to the project around the
/// checkout.
fn hides(confirmed: &List, git: &Git, folder: &Path, declares: &Path) -> bool {
    let Some(common) = git.names() else {
        return false;
    };
    let mut places = folders(confirmed).filter_map(|(_, one)| one.place_in(common));
    places.any(|place| {
        let there = git.folder().join(place);
        folder.starts_with(&there) && there.starts_with(declares) && there != declares
    })
}

/// Every folder of the list on this node, with its project, also one that did not stand at the
/// confirmation.
pub(super) fn folders(confirmed: &List) -> impl Iterator<Item = (&Project, &ListedFolder)> {
    (confirmed.projects.iter())
        .flat_map(|one| one.folders.iter().map(move |folder| (one, folder)))
        .filter(|(_, folder)| folder.node.is_none())
}

/// A folder of the list on this node, with its project and where it stands now.
type Stands<'a> = (&'a Project, &'a ListedFolder, PathBuf);

/// The nearest folder of the list at or above `path`.
fn nearest<'s>(list: &'s [Stands<'_>], path: &Path) -> Option<&'s Path> {
    let paths = list.iter().map(|(_, _, at)| at.as_path());
    let above = paths.filter(|at| path.starts_with(at));
    above.max_by_key(|at| at.components().count())
}

/// The one project of the list that was confirmed for `path`, where a folder stood there. A list that
/// names two for it leaves open whose it is.
fn only<'a>(list: &[Stands<'a>], path: &Path) -> Option<(&'a Project, &'a Path)> {
    let mut of = list.iter().filter(|(_, _, at)| at == path);
    match (of.next(), of.next()) {
        (Some((project, folder, _)), None) => {
            (folder.stands).then_some((*project, Path::new(&folder.folder)))
        }
        _ => None,
    }
}

/// What stops every answer of a rule in a confirmed project, and in those under it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Stop {
    /// A file from elsewhere that claims the id, the path or a folder of the project.
    pub claimed_by: Option<String>,
    /// A folder of the project that stood at the confirmation and that does not load now, or a file of
    /// the project that does not read.
    pub not_loaded: Option<String>,
}

/// What the files of the projects say now, as [`stops`] asks it.
#[derive(Clone, Copy, Debug)]
pub struct Said<'a> {
    /// Every project file that loads, with what it claims.
    pub claims: &'a [Claim],
    /// Every file that may declare a rule or a project and that does not load, with every folder that
    /// may hold one and that cannot be listed.
    pub not_read: &'a [NotRead],
}

/// What stops the rules in the projects of the confirmed list, by project: a folder of one that
/// `loads` does not give, a file of one that does not read, and a claim that is none of its own. `found`
/// gives the path of a folder of this node as the system resolves it, and the worktree that it is.
///
/// `loads` says of a folder of this node whether it stands at that very path, with no link in its place,
/// and whether a project file that reads stands in it or names it, also one whose project the tree leaves
/// out: a project that moved is no longer the confirmed one, and nothing stops it. A folder that is gone
/// counts as one that does not load. A disk that is not there leaves the same behind, and a rule that asks
/// may stand in what nobody can read.
///
/// A file that does not read belongs to a project by where it lies: beside a project file that gives the
/// project now, in a folder that was confirmed for it, in a worktree that stands with one, or in the folder
/// that the home keeps for its path. A project may have no folder in the list at all.
pub fn stops(
    confirmed: &List,
    said: Said<'_>,
    loads: &dyn Fn(&Path) -> bool,
    found: &dyn Fn(&Path) -> Option<Found>,
) -> BTreeMap<ProjectId, Stop> {
    let mut stops = BTreeMap::new();
    let once = Once::new(found);
    let found = &|path: &Path| once.found(path);
    let files = Files::new(said.claims, found);
    let stood = Stood::new(confirmed);
    let not_read = Unread::new(said, &stood, found);
    let lies_in = |file: &File<'_>| stood.lies_in(file.own.as_ref(), found);
    let lies_in: Vec<BTreeSet<usize>> = files.all.iter().map(lies_in).collect();
    let in_a_checkout: BTreeSet<usize> = lies_in.iter().flatten().copied().collect();
    for (n, project) in confirmed.projects.iter().enumerate() {
        let stood = |folder: &&ListedFolder| folder.is_one_that_stood();
        let gone = || {
            let mut folders = project.folders.iter().filter(stood);
            let gone = folders.find(|folder| !loads(Path::new(&folder.folder)))?;
            Some(gone.folder.clone())
        };
        // The folder of a file that does not read may stand as it stood, so the file is what the person mends.
        let not_loaded = not_read.of(n, project).or_else(gone);
        let here = project.folders.iter().filter(|one| one.node.is_none());
        let give = here.flat_map(|one| files.give(Path::new(&one.folder)));
        let give: BTreeSet<usize> = give.map(|(at, _)| at).collect();
        let lies_with = |at: usize| match &files.all[at].claim.checkout {
            Some(_) => lies_in[at].contains(&n),
            None => {
                let is_kept_there = files.all[at].claim.path == project.at.path;
                is_kept_there && !in_a_checkout.contains(&n)
            }
        };
        let of_another = |at: &usize| {
            takes(*at, &files, project, give.contains(at))
                && !is_own(*at, &files, project, lies_with(*at))
        };
        let of_it: BTreeSet<usize> = files.name(project).chain(give.iter().copied()).collect();
        let claimed = of_it.into_iter().find(of_another);
        let claimed = claimed.map(|at| files.all[at].claim.file.clone());
        if not_loaded.is_some() || claimed.is_some() {
            let stop = Stop {
                claimed_by: claimed,
                not_loaded,
            };
            stops.insert(project.at.project, stop);
        }
    }
    stops
}

/// The first file that does not read, for each project of the list that it stops: by the place of the project
/// in the list, by its id, and by a path at or above its own.
struct Unread<'a> {
    not_read: &'a [NotRead],
    by_place: BTreeMap<usize, usize>,
    by_project: BTreeMap<ProjectId, usize>,
    by_path: BTreeMap<&'a str, usize>,
}

impl<'a> Unread<'a> {
    fn new(said: Said<'a>, stood: &Stood<'_>, found: &dyn Fn(&Path) -> Option<Found>) -> Self {
        let mut unread = Self {
            not_read: said.not_read,
            by_place: BTreeMap::new(),
            by_project: BTreeMap::new(),
            by_path: BTreeMap::new(),
        };
        let mut give: BTreeMap<&Path, Vec<ProjectId>> = BTreeMap::new();
        for claim in said.claims {
            if let Some(own) = claim.checkout.as_deref() {
                give.entry(own).or_default().push(claim.project);
            }
        }
        for (at, one) in said.not_read.iter().enumerate() {
            match &one.lies_in {
                LiesIn::Home => {}
                LiesIn::Kept(path) => {
                    unread.by_path.entry(path).or_insert(at);
                }
                LiesIn::Checkout(checkout) => {
                    for project in stood.lies_in(found(checkout).as_ref(), found) {
                        unread.by_place.entry(project).or_insert(at);
                    }
                    for project in give.get(checkout.as_path()).into_iter().flatten() {
                        unread.by_project.entry(*project).or_insert(at);
                    }
                }
            }
        }
        unread
    }

    /// The first file that stops `project`, which stands at the place `n` of the list.
    fn of(&self, n: usize, project: &Project) -> Option<String> {
        let path = project.at.path.as_str();
        let above = path.match_indices('/').map(|(end, _)| &path[..end]);
        let above = above.chain(["", path]);
        let by_path = above.filter_map(|path| self.by_path.get(path));
        let first = (self.by_place.get(&n).into_iter())
            .chain(self.by_project.get(&project.at.project))
            .chain(by_path)
            .min()?;
        Some(self.not_read[*first].file.clone())
    }
}

/// The projects of the confirmed list that left the place that was confirmed for them, by what the project
/// files say now. A rule that leans on one, or on one under it, lapses ([`super::compare`]): the person may
/// have moved the project, and a session could put the old file back.
///
/// A project left its place where one of these says so:
///
/// - **a file that lies with it**, by another id, another path or both: one in a folder that was confirmed
///   for it, or in a checkout whose own `.git` names the repository with which one of those was confirmed,
///   at the same place in it. That side is enough, whatever the repository says back and wherever the
///   confirmed folder lies by now. A file that says of its folder what was confirmed there moves nothing
///   ([`says_as_confirmed`]);
/// - **any file**, by the id of the project with another path, or by its path with another id, while nothing
///   vouches for the confirmed place ([`is_vouched_for`]).
///
/// Whatever stops the project beside that changes nothing of it. So two checkouts that say two places are
/// a move: the person may have written the one. A project of which the files or the folders only went is
/// none, and neither is one that a file from elsewhere claims while its own still say what was confirmed.
pub fn moved(
    confirmed: &List,
    claims: &[Claim],
    found: &dyn Fn(&Path) -> Option<Found>,
) -> BTreeSet<ProjectId> {
    let once = Once::new(found);
    let found = &|path: &Path| once.found(path);
    let files = Files::new(claims, found);
    let stood = Stood::new(confirmed);
    // The projects with which a file lies that says something else of its folder than was confirmed.
    let mut by_a_file: BTreeSet<usize> = BTreeSet::new();
    for file in &files.all {
        let Some(own) = &file.own else {
            continue;
        };
        if says_as_confirmed(file.claim, own, &stood) {
            continue;
        }
        let with = stood.at(own).chain(own.at_its_place(&stood.places));
        let with = with.filter_map(|one| one.of);
        by_a_file
            .extend(with.filter(|n| same(file.claim, &confirmed.projects[*n]) != (true, true)));
    }
    let left = |(n, project): &(usize, &Project)| {
        let is_another = |at: usize| same(files.all[at].claim, project) != (true, true);
        by_a_file.contains(n)
            || files.name(project).any(is_another) && !is_vouched_for(project, &files, found)
    };
    let left = confirmed.projects.iter().enumerate().filter(left);
    left.map(|(_, project)| project.at.project).collect()
}

/// Whether the file `claim`, which stands in the folder `own`, says of that folder exactly what the list
/// says of it. For a folder that the list names, with a project or beside one ([`Project::others`]), that is
/// what it says of that one and of no other: a person who writes into it the project of another branch
/// moved it. For any other one it is what the list says of a folder at the same place of the same
/// repository.
///
/// Two branches may each hold a project file of their own, and the person was shown both. Without this the
/// one would be a move of the other, and what was just confirmed would lapse.
fn says_as_confirmed(claim: &Claim, own: &Found, stood: &Stood<'_>) -> bool {
    let is_said = |one: &Confirmed<'_>| one.said == (claim.project, claim.path.as_str());
    match stood.at(own).next() {
        Some(_) => stood.at(own).any(is_said),
        None => own.at_its_place(&stood.places).any(is_said),
    }
}

/// Whether something vouches for the confirmed place of `project`: a file says of it what was confirmed, and
/// each folder of it that stood stands there still and is given to it by such a file.
fn is_vouched_for(
    project: &Project,
    files: &Files<'_>,
    found: &dyn Fn(&Path) -> Option<Found>,
) -> bool {
    let is_given = |folder: &Path| {
        let mut give = files.give(folder);
        give.any(|(at, _)| same(files.all[at].claim, project) == (true, true))
    };
    let mut folders = (project.folders.iter()).filter(|one| one.is_one_that_stood());
    files.as_confirmed(project).next().is_some()
        && folders.all(|one| {
            let folder = Path::new(&one.folder);
            found(folder).is_some_and(|now| one.is_at(Path::new(&now.real))) && is_given(folder)
        })
}

/// Whether the file `at` claims what was confirmed for `project`: its id or its path, while another
/// one of `files` still says what was confirmed, or one of its folders, by its name or by standing in it
/// (`gives_a_folder`). Where no other file does, the project itself changed.
fn takes(at: usize, files: &Files<'_>, project: &Project, gives_a_folder: bool) -> bool {
    let claim = files.all[at].claim;
    let another = || {
        let mut others = files.as_confirmed(project);
        others.any(|other| files.all[other].claim.file != claim.file)
    };
    match same(claim, project) {
        (true, true) => false,
        (true, false) => another(),
        (false, true) => another() || gives_a_folder,
        (false, false) => gives_a_folder,
    }
}

/// Whether `claim` gives the id of `project`, and whether it gives its path.
fn same(claim: &Claim, project: &Project) -> (bool, bool) {
    let id = claim.project == project.at.project;
    (id, claim.path == project.at.path)
}

/// Whether the file `at` is one of `project` itself, which then changed, so that nobody else claims it: one that
/// lies with the project (`lies_with`), in a checkout that no other file of the project names, since a file in a
/// folder that is only named for it may be anyone's.
///
/// It lies with the project in a checkout of it ([`Stood::lies_in`]), or in the folder that the home keeps for
/// its path, where no checkout of it holds a file. A project is kept in one folder of the home or in its
/// repositories, never in both.
fn is_own(at: usize, files: &Files<'_>, project: &Project, lies_with: bool) -> bool {
    let file = &files.all[at];
    let is_named = |own: &PathBuf| {
        files.give(own).any(|(other, is_named)| {
            let other = files.all[other].claim;
            is_named && other.file != file.claim.file && other.project == project.at.project
        })
    };
    lies_with && !file.stands_in.as_ref().is_some_and(is_named)
}
