//! What a seal lets through: the handles and the landscapes that the work of a project may use, by the
//! lists of `[limits]` along its line, and the projects whose content it may find
//! (`docs/concepts/project.md`, Sealed projects).
//!
//! # The rule
//!
//! - Until the home keeps a project and each one above it its work is given nothing, by nobody's word
//!   ([`super::line`](mod@super::line), What a repository claims). Where it runs decides whose work it
//!   is (Whose work it is, there).
//! - Each list only tightens. What the work uses has to be on every list that reaches it: those of its
//!   own project, and those of the projects above it, up to and with the nearest one that the home
//!   seals.
//! - A file without a list restricts nothing, unless it seals its project. A sealed project is given
//!   what its files list and nothing else, so without a list it is given nothing.
//! - No list above a seal of the home reaches below it, in either direction: it grants nothing there,
//!   and it tightens nothing. A budget is no such list, and crosses every seal.
//! - Of a project with several files each loaded one counts, and one that says `sealed` seals it. The
//!   lists above it are left aside only where the file of the home says so. So a session that writes
//!   `sealed = true` into the file of its own checkout, with a list of its liking, is given no more
//!   than it had.
//!
//! An empty list of handles or of landscapes reads as no list, so in a project that is not sealed it
//! restricts nothing.
//!
//! # Who asks
//!
//! - **The vault** walks a line of its own over the scope of each handle
//!   (`hive_vault::scope::Line`). [`Grants::handle_line`] gives its steps. A handle has to pass both:
//!   the lists of the files, and the scope that the person gave the handle. Whoever has the handles in
//!   hand asks [`Grants::handle`].
//! - **The nodes** ask [`Grants::landscape`].
//! - **A search, and whoever compares the content of two projects**, asks [`content`].
//! - **The accounts** are not asked here. The router has the one answer for them
//!   (`hive_router::enforce::accounts::through` over `files::limited`), also for a project that the
//!   home does not keep, whose work has to run on some account.
//!
//! Where a line is not known nothing is given, and whoever asks hands out nothing
//! ([`super::line::NotKnown`]).

use std::collections::{BTreeSet, HashSet};

use hive_core::handle::Handle;
use hive_core::id::ProjectId;
use hive_core::name::LandscapeName;

use super::line::{Level, Lines, NotKnown, Work, reach};
use crate::kind::Loaded;
use crate::kinds::project::{HandlePattern, LimitsDefinition, ProjectDefinition};
use crate::registry::Snapshot;

/// What the lists of a line let the work of a project use.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Grants {
    /// The nearest project of the line that is sealed, or `None` where no seal stands above the work.
    pub sealed_by: Option<ProjectId>,
    /// The projects of the line whose lists reach the work, the nearest first.
    reach: Vec<OfProject>,
}

/// The lists of one project of the line.
#[derive(Clone, PartialEq, Eq, Debug)]
struct OfProject {
    project: ProjectId,
    sealed: bool,
    files: Vec<OfFile>,
}

/// The lists of one file.
#[derive(Clone, PartialEq, Eq, Debug)]
struct OfFile {
    /// The file, as a problem names it.
    file: String,
    sealed: bool,
    limits: LimitsDefinition,
}

/// One of the two lists.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum List {
    /// `landscapes`.
    Landscapes,
    /// `handles`.
    Handles,
}

impl List {
    /// Its key under `[limits]`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Landscapes => "landscapes",
            Self::Handles => "handles",
        }
    }
}

/// The file that refuses a use. It names no value: what was asked for is the caller's to say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refused<'a> {
    /// The project of the file.
    pub project: ProjectId,
    /// The file, as a problem names it.
    pub file: &'a str,
    /// Its list that does not hold what was asked for, or that it does not have though it seals the
    /// project.
    pub list: List,
}

/// One project of the line of a handle, as the vault walks it (`hive_vault::scope::Step`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HandleStep {
    /// The project.
    pub project: ProjectId,
    /// Whether it is sealed. It is the last step then.
    pub sealed: bool,
    /// The handles that the project lets through, or `None` where nothing restricts them.
    pub limit: Option<Vec<HandlePattern>>,
}

/// The seal that a line lies behind: its nearest project that is sealed.
fn seal_of(line: &[Level<'_>]) -> Option<ProjectId> {
    let sealed = line.iter().find(|one| one.is_sealed());
    sealed.map(|one| one.project)
}

/// What the work of `project` that runs there may use.
///
/// # Errors
///
/// Where the line of the project is not known, the home does not keep it whole, or the folder is not one
/// of the project. Then nothing is handed out.
pub fn grants(snapshot: &Snapshot, project: ProjectId, work: Work<'_>) -> Result<Grants, NotKnown> {
    let (line, reach) = Lines::of(snapshot)?.of_work(project, work)?;
    let of_file = |file: &&Loaded<ProjectDefinition>| OfFile {
        file: snapshot
            .shown(&file.origin, &file.path)
            .unwrap_or_default()
            .to_owned(),
        sealed: file.definition.sealed,
        limits: file.definition.limits.clone(),
    };
    let reach = line[..reach].iter().map(|level| OfProject {
        project: level.project,
        sealed: level.is_sealed(),
        files: level.files.iter().map(of_file).collect(),
    });
    Ok(Grants {
        sealed_by: seal_of(&line),
        reach: reach.collect(),
    })
}

impl Grants {
    /// Whether the files let the work use a handle. The scope of the handle is asked beside this, by
    /// the vault.
    ///
    /// # Errors
    ///
    /// The nearest file that does not let it through.
    pub fn handle(&self, handle: &Handle) -> Result<(), Refused<'_>> {
        self.pass(List::Handles, |limits| {
            let list = &limits.handles;
            on(list, || list.iter().any(|one| one.covers(handle)))
        })
    }

    /// Whether the work may run in a landscape.
    ///
    /// # Errors
    ///
    /// The nearest file that does not let it through.
    pub fn landscape(&self, landscape: &LandscapeName) -> Result<(), Refused<'_>> {
        self.pass(List::Landscapes, |limits| {
            on(&limits.landscapes, || limits.landscapes.contains(landscape))
        })
    }

    /// The steps of the vault's walk, the nearest project first, up to and with the nearest seal. A
    /// step lets through what every file of its project does. Where a project is sealed by one of its
    /// files and not by another, its step holds what the lists above it say as well, since the walk
    /// ends there and they still reach the work.
    pub fn handle_line(&self) -> Vec<HandleStep> {
        let mut steps: Vec<HandleStep> = Vec::new();
        for level in &self.reach {
            let limit = level.files.iter().filter_map(|file| {
                let handles = &file.limits.handles;
                (file.sealed || !handles.is_empty()).then(|| handles.clone())
            });
            let limit = limit.reduce(|one, other| both(&one, &other));
            match steps.last_mut().filter(|last| last.sealed) {
                Some(last) => {
                    let lists = last.limit.iter().chain(&limit).cloned();
                    last.limit = lists.reduce(|one, other| both(&one, &other));
                }
                None => steps.push(HandleStep {
                    project: level.project,
                    sealed: level.sealed,
                    limit,
                }),
            }
        }
        steps
    }

    /// Asks each file that reaches the work, the nearest first. `lets` says whether the list of a file
    /// holds what is asked for, or `None` where the file has no list.
    fn pass(
        &self,
        list: List,
        lets: impl Fn(&LimitsDefinition) -> Option<bool>,
    ) -> Result<(), Refused<'_>> {
        for of in &self.reach {
            for file in &of.files {
                if !lets(&file.limits).unwrap_or(!file.sealed) {
                    return Err(Refused {
                        project: of.project,
                        file: &file.file,
                        list,
                    });
                }
            }
        }
        Ok(())
    }
}

/// What a list says, or `None` where it is empty: a file without a list has an empty one.
fn on<T>(list: &[T], says: impl FnOnce() -> bool) -> Option<bool> {
    (!list.is_empty()).then(says)
}

/// The patterns that cover exactly the handles that both lists cover, each once: those of each list
/// that lie within one of the other. A repository may hold long lists, so each pattern is looked up
/// ([`Patterns`]), and not compared with every other.
fn both(one: &[HandlePattern], other: &[HandlePattern]) -> Vec<HandlePattern> {
    let (one_has, other_has) = (Patterns::of(one), Patterns::of(other));
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let of_one = one.iter().filter(|one| other_has.cover(one));
    let of_other = other.iter().filter(|one| one_has.cover(one));
    let both = of_one.chain(of_other);
    both.filter(|one| seen.insert(one.as_str()))
        .cloned()
        .collect()
}

/// A list of patterns in which a pattern is found by two look-ups, however many folders lie above it.
pub(super) struct Patterns<'a> {
    /// The patterns that are one handle.
    handles: HashSet<&'a str>,
    /// The folders of the others with the `/` at their end, in their order, without each that lies in
    /// another one of them.
    folders: Vec<&'a str>,
}

impl<'a> Patterns<'a> {
    pub(super) fn of(list: &'a [HandlePattern]) -> Self {
        let (mut handles, mut all) = (HashSet::new(), Vec::new());
        for one in list {
            match one.as_str().strip_suffix('*') {
                Some(folder) => all.push(folder),
                None => _ = handles.insert(one.as_str()),
            }
        }
        all.sort_unstable();
        // What lies in a folder comes right after it in this order.
        let mut folders: Vec<&str> = Vec::new();
        for one in all {
            if !folders.last().is_some_and(|last| one.starts_with(last)) {
                folders.push(one);
            }
        }
        Self { handles, folders }
    }

    /// Whether a pattern is within one of the list, as [`is_within`] says.
    pub(super) fn cover(&self, pattern: &HandlePattern) -> bool {
        let text = pattern.as_str();
        // A folder that holds the text comes before it, and what comes between the two lies in that folder
        // too. No folder of the list lies in another, so it is the last one before the text.
        let before = self.folders.partition_point(|folder| *folder <= text);
        let nearest = before.checked_sub(1).map(|last| self.folders[last]);
        nearest.is_some_and(|folder| text.starts_with(folder)) || self.handles.contains(text)
    }
}

/// Whether every handle that `inner` covers is covered by `outer`. Two patterns of which neither is
/// within the other cover no handle together, since each is one handle or all of one folder.
pub fn is_within(inner: &HandlePattern, outer: &HandlePattern) -> bool {
    let (inner, outer) = (inner.as_str(), outer.as_str());
    inner == outer
        || outer.strip_suffix('*').is_some_and(|folder| {
            // `folder` ends with `/`, as a pattern does before its `*`.
            inner
                .strip_suffix("/*")
                .unwrap_or(inner)
                .starts_with(folder)
        })
}

/// The projects whose content the work of `project` that runs there may find: the project itself, and
/// each other one that lies behind the same seal, or behind none as it does. A sealed project below a
/// sealed one is behind its own. One whose line is not known, or that the home does not keep, is never
/// among them.
///
/// Content is judged by the tree of now, so the snapshot is the present one: by the tree of the time at
/// which something was written, what was written before a project was sealed would pass its seal.
///
/// # Errors
///
/// As [`grants`] says. Then nothing is found, not even what the project holds itself.
pub fn content(
    snapshot: &Snapshot,
    project: ProjectId,
    work: Work<'_>,
) -> Result<BTreeSet<ProjectId>, NotKnown> {
    let lines = Lines::of(snapshot)?;
    let (own, _) = lines.of_work(project, work)?;
    let own = seal_of(&own);
    let is_beside = |other: &ProjectId| {
        let line = lines.line(*other);
        line.is_ok_and(|line| reach(&line).is_ok() && seal_of(&line) == own)
    };
    let projects = lines.tree.projects.iter().map(|one| one.id);
    Ok(projects.filter(is_beside).collect())
}
