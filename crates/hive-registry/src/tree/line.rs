//! The line of a project: the project and each project above it, the nearest first.
//!
//! A project may have several checkouts, and each loaded file of it counts, as
//! `docs/concepts/project.md` says of limits: the file of one checkout tightens what the others say
//! and never loosens it. So a [`Level`] holds every one of them, and the file that the home keeps
//! beside them.
//!
//! **What a repository claims.** Whoever writes a repository writes its project file, and may name any
//! project as its parent, or copy an id and a path. So what such a file says may take away and never
//! add. Until the home keeps a project and each one above it, by files under `projects/` of the home,
//! its work is given nothing ([`NotKnown::NotKept`]), whoever says otherwise.
//!
//! **Whose work it is** the folder says in which it runs ([`Work`]). Of all folders that the home
//! lists, by a `[[workspace]]` on its own node in a kept file and for whatever project, the deepest one
//! at or above that folder decides, and no other: work of its project runs there, and of no other
//! project. One below it needs a folder of its own, since a handle may be scoped to it alone, and
//! whoever works in the folder of the one above could write its id into a file there. No project file
//! of a repository has a word in this. A folder that two projects list is nobody's, and while a project
//! file of the home never loaded no folder is anybody's, since that file may list a deeper one.
//!
//! Two things are not seen here. A listing is compared by its text, so one by a link, with `~`, by a
//! relative path or with a `node` counts for nothing, and a shallower one decides about its place. And
//! the walk through the projects of the home passes over some folders by their names, as `roles`,
//! without a problem: a project kept in one of these has no listing. `hive check` is to say both
//! before the first caller.
//!
//! **What is not known is refused.** A line is what values are handed out by, so it is given only
//! where the files say it without a doubt, and [`NotKnown`] says what is in doubt otherwise. A
//! project that no file declares is so refused, the one that Hive keeps for the work of folders that
//! no project declares among them: a line of no project would read as the installation's own, which
//! is given more than any project is.
//!
//! **A file that did not load** may seal its project or tighten a list. So the line is not known
//! where such a file belongs to a project of it: the one of the checkout that the work runs in, one
//! that the home keeps for a path of the line, or one of a checkout that is known to be of the
//! project, since git has it beside a checkout that declares the project, or since the home lists its
//! very folder. An unread file of a folder that nothing ties to the project is not known to be of it.
//!
//! **Every loaded file with the id counts**, also one in a folder that the home does not list. It may
//! seal the project, tighten its lists or, with another path, bring the line in doubt, for the
//! projects below it too. It never adds anything.
//!
//! **What the caller sees to** is that the checkout that the work runs in is a root of the snapshot,
//! and every other checkout of the project that it knows.

use core::fmt;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hive_core::id::ProjectId;
use hive_core::place::{Folder, Spelling, System};

use crate::file::{self, FilePath, Lies, Root, key_of};
use crate::kind::Loaded;
use crate::kinds::project::{ProjectDefinition, ProjectKind, ProjectPath, Tree, kept_folder, tree};
use crate::problem::Code;
use crate::registry::{Origin, Snapshot};

/// The name of the project file below its root.
const PROJECT_FILE: &str = "project.toml";

/// One project of a line.
#[derive(Clone, PartialEq, Debug)]
pub struct Level<'a> {
    /// The project.
    pub project: ProjectId,
    /// Its path in the tree.
    pub path: &'a ProjectPath,
    /// Each loaded file that declares it, in the order of the snapshot. There is one at least, and
    /// all of them give this path.
    pub files: Vec<&'a Loaded<ProjectDefinition>>,
}

impl Level<'_> {
    /// Whether the home keeps the project.
    pub fn is_kept(&self) -> bool {
        self.files.iter().any(|file| is_kept(&file.origin))
    }

    /// Whether the project is sealed: where any of its files says so, as in the tree.
    pub fn is_sealed(&self) -> bool {
        self.files.iter().any(|file| file.definition.sealed)
    }

    /// Whether nothing is taken from above it as a default: the home does not keep it, or a file seals it.
    pub(super) fn is_edge(&self) -> bool {
        !self.is_kept() || self.is_sealed()
    }

    /// Whether the file that the home keeps seals it, so that the lists above it are left aside. The
    /// seal of a repository alone takes away and frees of nothing.
    pub fn is_sealed_by_the_home(&self) -> bool {
        let mut kept = self.files.iter().filter(|file| is_kept(&file.origin));
        kept.any(|file| file.definition.sealed)
    }

    /// Whether every loaded file seals it, so that the lists of accounts above it are left aside. The
    /// router holds the work by this rule (`hive_router::enforce::files`), whether the home keeps the
    /// project or not.
    pub fn is_sealed_by_every_file(&self) -> bool {
        self.files.iter().all(|file| file.definition.sealed)
    }
}

/// Where the work runs for which something is asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Work<'a> {
    /// The folder, by its canonical path. It decides whose work it is.
    pub folder: &'a Folder,
    /// The checkout in which the folder lies, as the snapshot spells the root whose `.hive` holds a
    /// project file, where there is one. Nothing is given while that file did not load.
    pub checkout: Option<&'a Origin>,
}

/// Whether a file is one that the home keeps.
pub(super) fn is_kept(origin: &Origin) -> bool {
    matches!(origin, Origin::Root(Root::Kept { .. }))
}

/// Why the line of a project is not known.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotKnown {
    /// The registry holds no home, so it was not loaded.
    NotLoaded,
    /// The checkout that the work runs in is not loaded, or its project file did not load.
    OwnFile,
    /// No loaded file declares the project.
    Undeclared,
    /// Files declare the project, and the tree leaves it out.
    LeftOut,
    /// A loaded file disagrees about the project or about one above it.
    Disagree,
    /// This file or folder of the projects of the home never loaded: it is that of the project or of one
    /// above it, or it may list the folder that the work runs in.
    KeptFile(String),
    /// The file of another checkout of the project or of one above it did not load.
    OtherFile,
    /// The deepest folder over that of the work that the home lists is one of a project whose folders are
    /// not this one's, or it lists none.
    NotListed,
    /// Two projects list the deepest folder over that of the work, in these files.
    ListedTwice(String, String),
    /// The home does not keep the project, or one above it.
    NotKept,
}

impl fmt::Display for NotKnown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words = match self {
            Self::NotLoaded => "the project files were not loaded yet",
            Self::OwnFile => "the project file of the checkout that the work runs in did not load",
            Self::Undeclared => "no project file that loads declares the project",
            Self::LeftOut => {
                "the project is left out of the tree: `hive check` names the file and says why"
            }
            Self::Disagree => {
                "project files disagree about the project or about one above it: `hive check` names them"
            }
            Self::KeptFile(file) => {
                return write!(
                    f,
                    "{file} of the projects that the home keeps did not load, so it is not known which folder is whose: `hive check` says why"
                );
            }
            Self::OtherFile => {
                "the project file of another checkout of the project or of one above it did not load: `hive check` names it"
            }
            Self::NotListed => {
                "the home does not list the folder that the work runs in for the project: the deepest folder at or above it that a `[[workspace]]` of the home names decides, by the path to which its links lead"
            }
            Self::ListedTwice(one, other) => {
                return write!(
                    f,
                    "the home lists the folder that the work runs in for two projects, in {one} and in {other}"
                );
            }
            Self::NotKept => {
                "the home does not keep the project, or one above it: a file under `projects/` of the home with its id does"
            }
        };
        f.write_str(words)
    }
}

impl core::error::Error for NotKnown {}

/// The line of `project`, itself first and the root of its tree last, also of one that the home does
/// not keep: what is shown is read of it. Whoever hands something out asks [`super::seal`].
///
/// # Errors
///
/// Where the files do not say it without a doubt (the module doc).
pub fn line(snapshot: &Snapshot, project: ProjectId) -> Result<Vec<Level<'_>>, NotKnown> {
    Lines::of(snapshot)?.line(project)
}

/// How many projects of a line, from its start, say what the work is given: up to and with the nearest
/// that the home seals.
///
/// # Errors
///
/// Where the home does not keep one of the whole line. A kept project below one that a repository alone
/// declares would else be given something by the word of that repository.
pub(super) fn reach(line: &[Level<'_>]) -> Result<usize, NotKnown> {
    if !line.iter().all(Level::is_kept) {
        return Err(NotKnown::NotKept);
    }
    let edge = line.iter().position(Level::is_sealed_by_the_home);
    Ok(edge.map_or(line.len(), |edge| edge + 1))
}

/// The lines of a snapshot, for whoever asks for more than one.
pub(super) struct Lines<'a> {
    snapshot: &'a Snapshot,
    loaded: Vec<&'a Loaded<ProjectDefinition>>,
    pub(super) tree: Tree,
    /// The checkouts whose project file did not load.
    unread: Vec<Origin>,
    /// The projects for which the home lists a folder of its node, each with the file that does, by the
    /// key of the folder.
    listed: BTreeMap<String, BTreeMap<ProjectId, &'a str>>,
}

impl<'a> Lines<'a> {
    /// The lines of a snapshot that holds a home.
    pub(super) fn of(snapshot: &'a Snapshot) -> Result<Self, NotKnown> {
        let roots = snapshot.roots();
        if !roots.iter().any(|root| matches!(root, Root::Home(_))) {
            return Err(NotKnown::NotLoaded);
        }
        let mut lines = Self {
            snapshot,
            loaded: snapshot.all::<ProjectKind>(),
            tree: tree(snapshot),
            unread: Vec::new(),
            listed: BTreeMap::new(),
        };
        for one in lines.loaded.iter().filter(|one| is_kept(&one.origin)) {
            let here = one.definition.workspaces.iter();
            for named in here.filter(|named| named.node.is_none()) {
                let key = key_of(&named.path);
                let projects = lines.listed.entry(key).or_default();
                let file = snapshot.shown(&one.origin, &one.path);
                projects.insert(one.definition.id, file.unwrap_or_default());
            }
        }
        let checkouts = roots.iter().filter(|root| root.in_repository());
        let unread = checkouts.filter(|root| lines.unread(&root.folder()).is_some());
        lines.unread = unread.cloned().map(Origin::Root).collect();
        Ok(lines)
    }

    /// The line of a project for work that runs there, and its [`reach`].
    pub(super) fn of_work(
        &self,
        project: ProjectId,
        work: Work<'_>,
    ) -> Result<(Vec<Level<'a>>, usize), NotKnown> {
        if let Some(file) = self.unread_of_the_home() {
            return Err(NotKnown::KeptFile(file.to_owned()));
        }
        if work.checkout.is_some_and(|own| !self.is_loaded(own)) {
            return Err(NotKnown::OwnFile);
        }
        let line = self.line(project)?;
        let reach = reach(&line)?;
        if self.home_of(work.folder)? != project {
            return Err(NotKnown::NotListed);
        }
        Ok((line, reach))
    }

    /// The line of a project, as [`line`] gives it.
    pub(super) fn line(&self, project: ProjectId) -> Result<Vec<Level<'a>>, NotKnown> {
        if self.files(project).is_empty() {
            return Err(NotKnown::Undeclared);
        }
        let mut line = Vec::new();
        let mut next = Some(project);
        // The tree has no circle, since a parent is named by its whole path.
        while let Some(id) = next {
            let mut projects = self.tree.projects.iter();
            let record = projects.find(|one| one.id == id);
            let record = record.ok_or(NotKnown::LeftOut)?;
            line.push(self.level(id)?);
            next = record.parent;
        }
        Ok(line)
    }

    /// One project with its files, where these agree and none is known to be missing.
    fn level(&self, project: ProjectId) -> Result<Level<'a>, NotKnown> {
        let files = self.files(project);
        // Each project of the tree has a file.
        let path = &files.first().ok_or(NotKnown::LeftOut)?.definition.path;
        // One id has one path, and one path has one id. A file of the home and one of a repository that
        // say the same do not disagree here.
        let disagrees = |one: &&Loaded<ProjectDefinition>| {
            (one.definition.id == project) != (one.definition.path == *path)
        };
        if self.loaded.iter().copied().any(|one| disagrees(&one)) {
            return Err(NotKnown::Disagree);
        }
        let mut homes = self.snapshot.roots().iter().filter_map(|root| match root {
            Root::Home(home) => Some(home),
            Root::Repository(_) | Root::Kept { .. } => None,
        });
        if let Some(file) = homes.find_map(|home| self.unread(&kept_folder(home, path))) {
            return Err(NotKnown::KeptFile(file.to_owned()));
        }
        let level = Level {
            project,
            path,
            files,
        };
        let is_of = |unread: &Origin| {
            let mut files = level.files.iter();
            self.is_listed(unread, project) || files.any(|one| self.are_beside(unread, &one.origin))
        };
        if self.unread.iter().any(is_of) {
            return Err(NotKnown::OtherFile);
        }
        Ok(level)
    }

    /// The loaded files that give an id.
    fn files(&self, id: ProjectId) -> Vec<&'a Loaded<ProjectDefinition>> {
        let files = self.loaded.iter().copied();
        files.filter(|one| one.definition.id == id).collect()
    }

    /// Whether the snapshot knows what the project file of a root says, or that there is none.
    fn is_loaded(&self, own: &Origin) -> bool {
        match own {
            Origin::Root(root) => {
                self.snapshot.roots().contains(root) && self.unread(&root.folder()).is_none()
            }
            Origin::Shipped => false,
        }
    }

    /// What the project file in a folder is named by where it did not load: it never read, and a problem
    /// stands at it, under its name in any case, or at a folder that holds it.
    fn unread(&self, folder: &Path) -> Option<&'a str> {
        let is_here = |origin: &Origin| match origin {
            Origin::Root(root) => root.folder() == folder,
            Origin::Shipped => false,
        };
        if self.loaded.iter().any(|one| is_here(&one.origin)) {
            return None;
        }
        let mut files = self.snapshot.problems().iter().map(|one| &*one.file);
        files.find(|file| {
            let at = Path::new(file);
            folder.starts_with(at) || at.parent() == Some(folder) && is_project_file(at)
        })
    }

    /// What of the projects that the home keeps never loaded, a project file or a folder that may hold one:
    /// the listings in it are not known. A file of another kind, as a role, lists nothing.
    fn unread_of_the_home(&self) -> Option<&'a str> {
        let snapshot = self.snapshot;
        let homes = snapshot.roots().iter().filter_map(|root| match root {
            Root::Home(home) => Some(home.join(file::PROJECTS)),
            Root::Repository(_) | Root::Kept { .. } => None,
        });
        let homes: Vec<_> = homes.collect();
        let is_loaded = |file: &str| {
            let mut loaded = self.loaded.iter();
            loaded.any(|one| snapshot.shown(&one.origin, &one.path) == Some(file))
        };
        // A folder is no file that the snapshot holds.
        let is_file = |at: &Path| {
            snapshot.roots().iter().any(|root| {
                let below = at.strip_prefix(root.folder()).ok();
                let below = below
                    .and_then(Path::to_str)
                    .map(|path| path.replace('\\', "/"));
                let path = below.and_then(|path| FilePath::new(&path));
                path.is_some_and(|path| {
                    let origin = Origin::Root(root.clone());
                    snapshot.shown(&origin, &path).is_some()
                })
            })
        };
        let mut problems = snapshot.problems().iter();
        let problem = problems.find(|one| {
            let at = Path::new(&one.file);
            let is_of = |home: &PathBuf| at.starts_with(home) || home.starts_with(at);
            let may_list = match is_project_file(at) {
                true => !is_loaded(&one.file),
                false => one.code == Code::Unreadable && !is_file(at),
            };
            homes.iter().any(is_of) && may_list
        });
        problem.map(|one| &*one.file)
    }

    /// The project whose folder it is by the home (the module doc): that of the deepest listed folder
    /// which is this one or lies above it. This is the one place that says so.
    fn home_of(&self, folder: &Folder) -> Result<ProjectId, NotKnown> {
        let above = Spelling::of(System::here(), folder).ancestors();
        let deepest = above.iter().find_map(|one| self.listed.get(one.key()));
        let mut projects = deepest.ok_or(NotKnown::NotListed)?.iter();
        match (projects.next(), projects.next()) {
            (Some((project, _)), None) => Ok(*project),
            (Some((_, one)), Some((_, other))) => Err(NotKnown::ListedTwice(
                (*one).to_owned(),
                (*other).to_owned(),
            )),
            (None, _) => Err(NotKnown::NotListed),
        }
    }

    /// Whether the home lists the very folder of a checkout for a project.
    fn is_listed(&self, checkout: &Origin, project: ProjectId) -> bool {
        let lies = self.snapshot.lies(checkout);
        let projects = lies.and_then(|lies| self.listed.get(lies.key()));
        projects.is_some_and(|projects| projects.contains_key(&project))
    }

    /// Whether git has two checkouts beside each other: one is a worktree of the other, or both are of
    /// one main checkout, and both lie at one place below its top. Two folders of a repository are two
    /// projects of it.
    fn are_beside(&self, one: &Origin, other: &Origin) -> bool {
        let both = self.snapshot.lies(one).zip(self.snapshot.lies(other));
        both.is_some_and(|(one, other)| {
            let below = |of: &Lies| Some(of.key().strip_prefix(of.top()?)?.to_owned());
            let mains = |of: &Lies| -> Vec<String> {
                of.mains().chain(of.top()).map(str::to_owned).collect()
            };
            let other_mains = mains(other);
            below(one) == below(other) && mains(one).iter().any(|main| other_mains.contains(main))
        })
    }
}

/// Whether a file has the name of the project file, in any case.
fn is_project_file(file: &Path) -> bool {
    let name = file.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.eq_ignore_ascii_case(PROJECT_FILE))
}
