//! Which projects hold a piece of work ([`Lines`]): its limits are found by them, and what the work
//! spends counts against them. One answer gives both, since a budget that holds work whose spend it does
//! not count is never reached by it.
//!
//! The project of a run is the one that its checkout declared as the run began, and the files say what
//! stands above a project. A session can write in its own checkout, and what it writes there never takes
//! a limit off. So the widest reading holds. A project stands below
//!
//! - its parent in each project tree that the daemon had since it started,
//! - each project whose path one of its files names as the one above it, also where the files of the
//!   project disagree and the tree leaves it out, and where one named it before and does so no more. Where
//!   no file declares that path the nearest above it counts, as it does for the limits
//!   (`hive_router::enforce::files`), and
//! - each project above it in the place that the home keeps of it (`hive_router::rules::stood`).
//!
//! **The work of a run** is held as well by the project that the main checkout of its repository
//! declares nearest to its place ([`super::files`]), where that is another than the one of the run: its
//! worktree may lack the file of the project, or declare another id. Work in the main checkout itself is
//! held by the project that this one declares, also where the run is of none: a file of a worktree that
//! disagrees leaves the project out of the tree, and a run that begins then is filed under no project. So is
//! work in a project that its worktree alone has, as one that a branch brings: no main checkout says there
//! what holds it. Either is known once the daemon asked the place of the run ([`Lines::learn_run`]).
//!
//! **Whoever weighs a budget by this asks the place of each run first** that may count in it, and not the
//! one of the worker alone: another run may have spent the day of a project that only the files of its own
//! checkout name. A daemon that starts holds the files of its home and of no checkout, so it asks them of
//! each run that the log holds.
//!
//! **A project that nothing gives** ([`Lines::gives`]), neither a tree nor a file that was loaded, has no
//! place yet, so nobody knows which budget its work counts in. The facts of a worker name each whose work
//! of the day may be missing in one (`super::worker`).
//!
//! **What is learned is in memory**, but for the kept places. After a restart a project stands where the files,
//! the tree and the kept place of then say. A project that a file moved keeps its kept place until the person
//! says that it moved, so the one that it left holds it over a restart too. Once the person said so, that one
//! holds it until the daemon starts again. The daemon says so where that holds a worker or a launch
//! ([`Lines::left`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hive_core::id::{ProjectId, RunId};
use hive_core::spine::Project;
use hive_registry::kinds::project::{ProjectKind, project_of};
use hive_registry::registry::Snapshot;
use hive_router::rules::stood::Stood;

use super::files::Stands;

/// The projects above each project and beside each run, as the daemon learned them (the module doc).
#[derive(Clone, Default, Debug)]
pub struct Lines {
    /// Each project that stands, or stood, right above a project.
    above: BTreeMap<ProjectId, BTreeSet<ProjectId>>,
    /// Each project that holds the work of a run beside the one of the run.
    beside: BTreeMap<RunId, BTreeSet<ProjectId>>,
    /// The projects right above each, as the last tree and the last files have it.
    now: BTreeMap<ProjectId, BTreeSet<ProjectId>>,
    /// Each project that a tree or a file gave.
    given: BTreeSet<ProjectId>,
    /// The files that were read last.
    snapshot: Option<Arc<Snapshot>>,
    /// The places that the home kept, as they were read last.
    stood: BTreeMap<ProjectId, Stood>,
    /// How many trees were read.
    trees: usize,
}

impl Lines {
    /// Learns what the project trees that the daemon had so far say, the last one last, and the files
    /// that stand for a piece of work.
    pub fn learn<'a>(
        &mut self,
        trees: impl ExactSizeIterator<Item = &'a [Project]>,
        stands: &Stands,
    ) {
        let stood = stands.door.stood();
        let same = |known: &Arc<Snapshot>| Arc::ptr_eq(known, &stands.snapshot);
        let same = self.snapshot.as_ref().is_some_and(same) && self.stood == *stood;
        if self.trees == trees.len() && same {
            return;
        }
        self.trees = trees.len();
        self.snapshot = Some(Arc::clone(&stands.snapshot));
        self.now = by_the_files(&stands.snapshot);
        for tree in trees {
            for one in tree {
                self.given.insert(one.id);
                if let Some(parent) = one.parent {
                    self.above.entry(one.id).or_default().insert(parent);
                }
            }
        }
        for (project, above) in &self.now {
            let known = self.above.entry(*project).or_default();
            known.extend(above);
        }
        if self.stood != *stood {
            self.stood.clone_from(stood);
        }
        for (below, over) in right_above(stood) {
            self.above.entry(below).or_default().insert(over);
        }
        let files = stands.snapshot.all::<ProjectKind>();
        self.given.extend(files.iter().map(|one| one.definition.id));
    }

    /// Whether a tree or a file that the daemon had since it started gives the project. Of any other one
    /// nobody knows what stands above it.
    pub fn gives(&self, project: ProjectId) -> bool {
        self.given.contains(&project)
    }

    /// Learns that a main checkout which `stands` for work of the run `run`, or the own one where no main
    /// checkout has a project file at its folder, declares another project than `project`, the one of the run.
    pub fn learn_run(&mut self, run: RunId, project: ProjectId, stands: &Stands) {
        let own = stands.own.iter().filter(|_| stands.alone);
        let declared = own
            .chain(&stands.mains)
            .filter_map(|one| project_of(&stands.snapshot, one));
        for declared in declared.filter(|declared| *declared != project) {
            self.beside.entry(run).or_default().insert(declared);
        }
    }

    /// The project `project` holds the work of the run `run` as well.
    #[cfg(test)]
    pub fn beside(&mut self, run: RunId, project: ProjectId) {
        self.beside.entry(run).or_default().insert(project);
    }

    /// The projects that hold the work of the run `run` of `project`: that one first, then each that
    /// stands beside the run, and each above one of them, the nearer first, each once.
    pub fn of(&self, run: RunId, project: ProjectId) -> Vec<ProjectId> {
        let mut line = vec![project];
        let beside = self.beside.get(&run).into_iter().flatten();
        line.extend(beside.filter(|beside| **beside != project));
        walk(line, &self.above)
    }

    /// A project and those above it, which hold the work of each of its runs.
    pub fn over(&self, project: ProjectId) -> Vec<ProjectId> {
        walk(vec![project], &self.above)
    }

    /// Learns these project trees and no file.
    #[cfg(test)]
    pub fn knows(&mut self, trees: &[Vec<Project>]) {
        let stands = Stands {
            snapshot: Arc::default(),
            own: None,
            roots: Vec::new(),
            mains: Vec::new(),
            alone: true,
            is_nowhere: false,
            door: super::door::testing::by_the_files(&Arc::default()),
        };
        self.learn(trees.iter().map(Vec::as_slice), &stands);
    }

    /// The runs whose work another project holds beside the one of the run and those above it.
    pub fn runs_beside(&self) -> impl Iterator<Item = RunId> {
        self.beside.keys().copied()
    }

    /// Of [`Self::of`], each that no file and no tree of now gives, so that the work is held by it for the place
    /// that its project had alone.
    pub fn left(&self, run: RunId, project: ProjectId, tree: &[Project]) -> Vec<ProjectId> {
        let mut now = self.now.clone();
        for one in tree {
            now.entry(one.id).or_default().extend(one.parent);
        }
        let mut line = vec![project];
        line.extend(self.beside.get(&run).into_iter().flatten());
        let now = walk(line, &now);
        let mut left = self.of(run, project);
        left.retain(|one| !now.contains(one));
        left
    }
}

/// The projects of `line`, then those above them by `above`, the nearer first, each once.
fn walk(
    mut line: Vec<ProjectId>,
    above: &BTreeMap<ProjectId, BTreeSet<ProjectId>>,
) -> Vec<ProjectId> {
    let mut at = 0;
    while let Some(project) = line.get(at).copied() {
        at += 1;
        for one in above.get(&project).into_iter().flatten() {
            if !line.contains(one) {
                line.push(*one);
            }
        }
    }
    line
}

/// Each project that stood below another, with that one, by the kept places `stood`. One above a project may have
/// moved since with the word of the person: then its own place says what stands above it.
fn right_above(stood: &BTreeMap<ProjectId, Stood>) -> Vec<(ProjectId, ProjectId)> {
    let mut right_above = Vec::new();
    for (project, place) in stood {
        let mut below = *project;
        for over in &place.above {
            right_above.push((below, *over));
            if stood.contains_key(over) {
                break;
            }
            below = *over;
        }
    }
    right_above
}

/// Each project that a file of a project names right above it: those declared at the path above, or at the
/// nearest path above that one that a file declares.
fn by_the_files(snapshot: &Snapshot) -> BTreeMap<ProjectId, BTreeSet<ProjectId>> {
    let files = snapshot.all::<ProjectKind>();
    let mut at: BTreeMap<_, BTreeSet<ProjectId>> = BTreeMap::new();
    for one in &files {
        let declared = at.entry(one.definition.path.names()).or_default();
        declared.insert(one.definition.id);
    }
    let mut above: BTreeMap<ProjectId, BTreeSet<ProjectId>> = BTreeMap::new();
    for one in &files {
        let mut path = one.definition.path.names();
        while let Some((_, over)) = path.split_last() {
            path = over;
            if let Some(declared) = at.get(path) {
                above.entry(one.definition.id).or_default().extend(declared);
                break;
            }
        }
    }
    above
}

#[cfg(test)]
mod tests {
    use hive_core::id::RANDOM_BYTES;
    use hive_core::spine::ProjectFields;
    use hive_core::time::Timestamp;
    use hive_registry::kinds::project::ProjectPath;

    use super::super::door::testing::{by_the_files, by_the_places};
    use super::super::world::{World, declares, project_id};
    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/line.rs";

    fn at() -> Timestamp {
        Timestamp::from_unix_millis(1_893_456_000_000).expect("a time")
    }

    fn id(n: u8) -> ProjectId {
        ProjectId::new(at(), [n; RANDOM_BYTES])
    }

    fn run() -> RunId {
        RunId::new(at(), [9; RANDOM_BYTES])
    }

    fn project(n: u8, parent: Option<u8>) -> Project {
        let project = Project::new(ProjectFields {
            id: id(n),
            name: format!("project-{n}").parse().expect("a name of a test"),
            parent: parent.map(id),
            sealed: false,
        });
        project.expect("a project of a test")
    }

    /// The lines of trees that came one after the other, with no file.
    fn lines(trees: &[Vec<Project>]) -> Lines {
        let mut lines = Lines::default();
        let stands = Stands {
            snapshot: Arc::default(),
            own: None,
            roots: Vec::new(),
            mains: Vec::new(),
            alone: true,
            is_nowhere: false,
            door: by_the_files(&Arc::default()),
        };
        lines.learn(trees.iter().map(Vec::as_slice), &stands);
        lines
    }

    #[test]
    fn a_project_is_held_by_itself_and_each_above_it_once() {
        let tree = vec![project(3, Some(2)), project(2, Some(1)), project(1, None)];
        let held = lines(&[tree]);
        assert_eq!(held.of(run(), id(3)), [id(3), id(2), id(1)], "{RULES}");
        assert_eq!(held.of(run(), id(8)), [id(8)], "one that no tree holds");
        let ring = vec![project(2, Some(1)), project(1, Some(2))];
        let held = lines(&[ring]);
        assert_eq!(held.of(run(), id(1)), [id(1), id(2)], "a ring: {RULES}");
    }

    #[test]
    fn a_project_that_moved_is_held_by_the_one_that_it_left_and_those_above_that_one() {
        let was = vec![project(3, Some(2)), project(2, None), project(1, None)];
        let now = vec![project(3, None), project(2, Some(1)), project(1, None)];
        let held = lines(&[was.clone(), now.clone()]);
        assert_eq!(held.of(run(), id(3)), [id(3), id(2), id(1)], "{RULES}");
        assert_eq!(held.left(run(), id(3), &now), [id(2), id(1)], "{RULES}");
        assert_eq!(held.left(run(), id(2), &now), [], "{RULES}");
        // Another project under the first is held by neither.
        assert_eq!(held.of(run(), id(1)), [id(1)], "{RULES}");
    }

    /// The home keeps that the project 3 stood below the project 2 and that one below the project 1. No tree and no
    /// file says it, as after a restart.
    #[test]
    fn a_project_is_held_by_those_above_it_in_the_place_that_is_kept() {
        let stood = |n: u8, above: &[u8]| {
            let place = Stood {
                path: ProjectPath::new(&format!("project-{n}")).expect("a path"),
                above: above.iter().copied().map(id).collect(),
            };
            (id(n), place)
        };
        let (mut held, snapshot) = (lines(&[]), Arc::default());
        let mut learns = |places: Vec<(ProjectId, Stood)>| {
            let stands = Stands {
                door: by_the_places(&snapshot, id(9), places.into_iter().collect()),
                snapshot: Arc::clone(&snapshot),
                own: None,
                roots: Vec::new(),
                mains: Vec::new(),
                alone: true,
                is_nowhere: false,
            };
            held.learn(core::iter::empty(), &stands);
            (held.of(run(), id(3)), held.left(run(), id(3), &[]))
        };
        let (own, all) = ([id(3)], [id(3), id(2), id(1)]);
        assert_eq!(learns(Vec::new()), (own.to_vec(), Vec::new()), "{RULES}");
        // The project 2 moved to the top with the word of the person.
        let both = learns(vec![stood(3, &[2, 1]), stood(2, &[])]);
        assert_eq!(both, (all[..2].to_vec(), vec![id(2)]), "{RULES}");
        let alone = learns(vec![stood(3, &[2, 1])]);
        assert_eq!(alone, (all.to_vec(), all[1..].to_vec()), "{RULES}");
    }

    /// The daemon has no tree yet.
    #[test]
    fn a_file_alone_gives_a_project_a_place() {
        let world = World::new("line-given");
        let mut held = lines(&[]);
        assert!(!held.gives(project_id(2)), "{RULES}");
        let stands = Stands {
            snapshot: world.registry().current(),
            own: None,
            roots: Vec::new(),
            mains: Vec::new(),
            alone: true,
            is_nowhere: false,
            door: by_the_files(&world.registry().current()),
        };
        held.learn([].into_iter(), &stands);
        assert!(held.gives(project_id(2)), "{RULES}");
        assert!(!held.gives(project_id(3)), "{RULES}");
    }

    /// The home declares the project 2 at `shop/web` and the project 1 at `shop`, and here the project 3
    /// at a path below a folder that declares none.
    #[test]
    fn what_a_file_names_above_its_project_is_learned_with_no_new_tree() {
        let world = World::new("line-files");
        world.writes("projects/shop/left/out/project.toml", &declares(3, ""));
        let [shop, web, out] = [1, 2, 3].map(project_id);
        let mut held = lines(&[]);
        assert_eq!(held.of(run(), web), [web], "nothing is read: {RULES}");
        let stands = Stands {
            snapshot: world.registry().current(),
            own: None,
            roots: Vec::new(),
            mains: Vec::new(),
            alone: true,
            is_nowhere: false,
            door: by_the_files(&world.registry().current()),
        };
        held.learn(core::iter::empty(), &stands);
        assert_eq!(held.of(run(), web), [web, shop], "{RULES}");
        assert_eq!(held.of(run(), out), [out, shop], "the nearest: {RULES}");
    }

    #[test]
    fn a_run_in_a_worktree_is_held_by_its_own_file_where_no_main_checkout_has_one_there() {
        let world = World::new("line-mains");
        world.writes("projects/other/project.toml", &declares(3, ""));
        let [shop, web, other] = [1, 2, 3].map(project_id);
        let snapshot = world.registry().current();
        let origin = |project: ProjectId| {
            let files = snapshot.all::<ProjectKind>();
            let mut of = files.iter().filter(|one| one.definition.id == project);
            of.next().expect("a file of the test").origin.clone()
        };
        let run_of = |own: Option<ProjectId>, mains: &[ProjectId], alone: bool| {
            let mut held = lines(&[]);
            let stands = Stands {
                snapshot: Arc::clone(&snapshot),
                own: own.map(origin),
                roots: Vec::new(),
                mains: mains.iter().copied().map(origin).collect(),
                alone,
                is_nowhere: false,
                door: by_the_files(&snapshot),
            };
            held.learn_run(run(), id(8), &stands);
            held.of(run(), id(8))
        };
        let both = run_of(Some(other), &[shop, web], false);
        assert_eq!(both, [id(8), shop, web], "{RULES}");
        let alone = run_of(Some(other), &[shop], true);
        assert_eq!(alone, [id(8), shop, other], "the worktree alone: {RULES}");
        assert_eq!(run_of(Some(other), &[], true), [id(8), other], "{RULES}");
    }
}
