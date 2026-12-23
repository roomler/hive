//! Which project files stand where the ones that are loaded disagree (the module doc of `super`,
//! # Files that disagree).

use std::collections::BTreeMap;

use hive_core::id::ProjectId;

use super::{ProjectKind, ProjectPath};
use crate::file::{Lies, Root, key_of};
use crate::registry::{Origin, Snapshot};

/// A project file that loads, as the choice between files sees it.
pub(super) struct Claim<'a> {
    /// The id that it gives its project.
    pub(super) id: ProjectId,
    /// The path that it gives it.
    pub(super) path: &'a ProjectPath,
    /// Whether the home keeps it.
    pub(super) kept: bool,
    /// Whether the person listed its folder for the project that it gives, or for one above that.
    listed: bool,
    /// Where its checkout lies in git, for a file of a repository.
    lies: Option<&'a Lies>,
}

impl Claim<'_> {
    /// Whether the two cannot both stand: they give one id two paths, or one path two ids, or they
    /// declare one project that the home keeps.
    fn disagrees(&self, other: &Self) -> bool {
        let (id, path) = (self.id == other.id, self.path == other.path);
        id != path || id && (self.kept || other.kept)
    }

    /// Whether it is a file of a worktree, and `main` one of the main checkout of that worktree.
    pub(super) fn gives_way_to(&self, main: &Self) -> bool {
        let both = self.lies.zip(main.lies);
        both.is_some_and(|(own, main)| own.gives_way_to(main))
    }
}

/// Every project file of a snapshot that loads, in its order: a file is named by its place there. The
/// files that can disagree with one are found by what they share with it, so that a snapshot of many
/// projects is not gone through for each.
pub(super) struct Claims<'a> {
    pub(super) files: Vec<Claim<'a>>,
    of_id: BTreeMap<ProjectId, Vec<usize>>,
    at_path: BTreeMap<&'a ProjectPath, Vec<usize>>,
    /// The files of each checkout, by the key of its folder ([`Lies::top`]).
    in_checkout: BTreeMap<&'a str, Vec<usize>>,
    /// The files of the home that list each folder on the node of the home, by its key.
    listed: BTreeMap<String, Vec<usize>>,
}

impl<'a> Claims<'a> {
    pub(super) fn of(snapshot: &'a Snapshot) -> Self {
        let loaded = snapshot.all::<ProjectKind>();
        let is_kept = |origin: &Origin| matches!(origin, Origin::Root(Root::Kept { .. }));
        // The person lists a folder in a file that the home keeps, on the node of the home. A session
        // writes the files of its own checkout, so what those name is not the word of the person.
        let mut listed: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let kept = loaded.iter().enumerate();
        for (file, one) in kept.filter(|(_, one)| is_kept(&one.origin)) {
            let here = (one.definition.workspaces.iter()).filter(|named| named.node.is_none());
            for named in here {
                listed.entry(key_of(&named.path)).or_default().push(file);
            }
        }
        let paths: Vec<&ProjectPath> = loaded.iter().map(|one| &one.definition.path).collect();
        let mut claims = Self {
            files: Vec::new(),
            of_id: BTreeMap::new(),
            at_path: BTreeMap::new(),
            in_checkout: BTreeMap::new(),
            listed,
        };
        for (file, one) in loaded.into_iter().enumerate() {
            let (id, path) = (one.definition.id, &one.definition.path);
            let lies = snapshot.lies(&one.origin);
            let is_of = |by: &usize| path.names().starts_with(paths[*by].names());
            let listed = claims.listing(lies).iter().any(is_of);
            claims.files.push(Claim {
                id,
                path,
                kept: is_kept(&one.origin),
                listed,
                lies,
            });
            claims.of_id.entry(id).or_default().push(file);
            claims.at_path.entry(path).or_default().push(file);
            if let Some(top) = lies.and_then(Lies::top) {
                claims.in_checkout.entry(top).or_default().push(file);
            }
        }
        claims
    }

    /// Whether a file disagrees with `file`.
    pub(super) fn is_disputed(&self, file: usize) -> bool {
        let own = &self.files[file];
        let near = self.of_id.get(&own.id).into_iter();
        let mut near = near.chain(self.at_path.get(own.path)).flatten();
        near.any(|other| *other != file && own.disagrees(&self.files[*other]))
    }

    /// The files of the home that list the folder of `file`, in their order.
    pub(super) fn listings(&self, file: usize) -> &[usize] {
        self.listing(self.files[file].lies)
    }

    fn listing(&self, lies: Option<&Lies>) -> &[usize] {
        let by = lies.and_then(|lies| self.listed.get(lies.key()));
        by.map_or(&[], Vec::as_slice)
    }

    /// The files that give a path.
    pub(super) fn at_path(&self, path: &ProjectPath) -> &[usize] {
        self.at_path.get(path).map_or(&[], Vec::as_slice)
    }

    /// The file of the main checkout of the worktree in which `file` lies that disagrees with it: one
    /// of the same project before one that has its path alone.
    fn main_of(&self, file: usize) -> Option<usize> {
        let own = &self.files[file];
        let mains = own.lies.into_iter().flat_map(Lies::mains);
        mains
            .filter_map(|main| self.in_checkout.get(main))
            .flatten()
            .copied()
            .filter(|main| own.disagrees(&self.files[*main]))
            .min_by_key(|main| (self.files[*main].id != own.id, *main))
    }

    /// Whether no two of `files`, which give one id, disagree.
    fn of_one_mind(&self, files: &[usize]) -> bool {
        let mut two = files.iter().zip(files.iter().skip(1));
        !two.any(|(one, other)| self.files[*one].disagrees(&self.files[*other]))
    }
}

/// What came of each file.
pub(super) struct Stands {
    /// The files of each project that stands, in the order of the first of them. They give it one id
    /// and one path.
    pub(super) projects: Vec<Vec<usize>>,
    /// For each file the one that goes before it, where one does. That one may give way itself.
    pub(super) under: Vec<Option<usize>>,
    /// For each file the first one with which it disagrees, where nothing decides between the two and
    /// both are left out.
    pub(super) beside: Vec<Option<usize>>,
}

impl Stands {
    /// The file that stands for `file`: itself, or the one at the end of those that go before it.
    /// `None` where these lead round, as two worktrees do that each name the other as the main checkout.
    pub(super) fn over(&self, file: usize) -> Option<usize> {
        core::iter::successors(Some(file), |file| self.under[*file])
            .take(self.under.len())
            .find(|file| self.under[*file].is_none())
    }
}

/// Chooses between the files: those of each id first, and then the projects of each path.
pub(super) fn of(claims: &Claims<'_>) -> Stands {
    let mains = (0..claims.files.len()).map(|file| claims.main_of(file));
    let mut stands = Stands {
        projects: Vec::new(),
        under: mains.collect(),
        beside: vec![None; claims.files.len()],
    };
    let ids = claims.of_id.values();
    let mut projects: Vec<Vec<usize>> = ids
        .filter_map(|files| of_id(claims, files, &mut stands))
        .collect();
    projects.sort_unstable();
    of_paths(claims, projects, &mut stands);
    stands
}

/// Those of the files of an id that stand for it, or `None` where none does.
fn of_id(claims: &Claims<'_>, files: &[usize], stands: &mut Stands) -> Option<Vec<usize>> {
    let with = |has: fn(&Claim<'_>) -> bool, files: &[usize]| -> Vec<usize> {
        let files = files.iter().copied();
        files.filter(|file| has(&claims.files[*file])).collect()
    };
    let kept = with(|one| one.kept, files);
    // The one file of the home goes before every other, also before one of a worktree.
    let is_open = |file: &usize| kept.len() == 1 || stands.under[*file].is_none();
    let mut open: Vec<usize> = files.iter().copied().filter(is_open).collect();
    // The files that have the say.
    let say = if !kept.is_empty() {
        kept
    } else if claims.of_one_mind(&open) {
        open.clone()
    } else {
        with(|one| one.listed, &open)
    };
    let first = *open.first()?;
    let over = (say.first().copied()).filter(|_| claims.of_one_mind(&say));
    let against = over.unwrap_or(first);
    let own = &claims.files[against];
    let disagrees = |file: &usize| *file != against && own.disagrees(&claims.files[*file]);
    for file in open.iter().copied().filter(disagrees) {
        let why = if over.is_some() {
            &mut stands.under
        } else {
            &mut stands.beside
        };
        why[file] = Some(against);
    }
    open.retain(|file| stands.under[*file].is_none());
    over.is_some().then_some(open)
}

/// Leaves of `projects`, each the files that stand for one id, those that stand at their path too.
fn of_paths(claims: &Claims<'_>, projects: Vec<Vec<usize>>, stands: &mut Stands) {
    let mut at_path: BTreeMap<&ProjectPath, Vec<&Vec<usize>>> = BTreeMap::new();
    for project in &projects {
        let path = claims.files[project[0]].path;
        at_path.entry(path).or_default().push(project);
    }
    for rivals in at_path.values() {
        // The files that have the say, one of each rival that has such a file.
        let one_of_each = |has: fn(&Claim<'_>) -> bool| -> Vec<usize> {
            let is = |file: &usize| has(&claims.files[*file]);
            let of = |files: &&Vec<usize>| files.iter().copied().find(is);
            rivals.iter().filter_map(of).collect()
        };
        let kept = one_of_each(|one| one.kept);
        let say = if kept.is_empty() {
            one_of_each(|one| one.listed)
        } else {
            kept
        };
        let first = rivals[0][0];
        for project in rivals.iter().copied() {
            match say[..] {
                _ if rivals.len() == 1 => stands.projects.push(project.clone()),
                [over] if project.contains(&over) => stands.projects.push(project.clone()),
                [over] => {
                    for file in project {
                        stands.under[*file] = Some(over);
                    }
                }
                _ => stands.beside[project[0]] = (project[0] != first).then_some(first),
            }
        }
    }
    stands.projects.sort_unstable();
}
