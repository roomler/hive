//! Where each project stood, and the word of the person that it moved or is gone
//! (`hive_api::contract::project_moves`).
//!
//! The pins of the projects above a project hold for its work, and which projects stand above it is what
//! project files say. A session can write the file of its own checkout. So the daemon keeps the place that
//! each project had: the first one on which the files agreed ([`stood`]). Work of a project that no file gives
//! that place waits, until the files say again what they said or the person confirms the new place.
//!
//! **Which file counts where two disagree** is what the tree of the projects goes by (`hive_registry::kinds::project`,
//! Files that disagree): the file of a worktree gives way to the one of its main checkout. So a project has the place
//! that the tree gives it ([`Says::place`]), and a place that a worktree alone gives any more is one that it had. A
//! home may keep such a place: the daemon read a worktree first and its main checkout later, which it does no more.
//! The project then waits, and the person is shown both places. Where the tree takes neither of two files, as those of
//! two clones, one that gives the kept place is enough.
//!
//! # What is kept
//!
//! - **The place of each project.** Before each scan, and before the policies of a snapshot are made, every
//!   project of the snapshot without a place is given the one on which its files agree ([`Moves::see`]). So a
//!   file that a session changes is held against what stood there before the change.
//! - **The project that each checkout declared.** Its file may name another id, and no other file says anything of
//!   that. So work in the checkout waits until the file names the kept project again or the person gives their word,
//!   also while a worktree, a clone or the main checkout still gives that project its place ([`Places::left`]). The
//!   person is shown the place of the project that the file names now, since the pins there are those that hold with
//!   their word. It is for the checkouts that name that project by then: one that takes the id later, as a clone that
//!   pulls it, asks again. A checkout that comes with that new project meanwhile, as a worktree that a harness makes of
//!   the changed checkout, is held as the other one is, and no longer than that one names the project ([`Places::came`]).
//! - **The last [`ANSWERS_MOST`] answers to confirmations**, by the ids of their commands, so that one that is
//!   sent again is answered alike.
//!
//! They stand in the file of the checkouts ([`super::kept`]), over a restart as well. While that file cannot be
//! read nobody knows them, so no place is kept anew and all work waits.
//!
//! # A confirmation
//!
//! The files are scanned first. The entry is made anew from them, and its hash is held against the one that the
//! person was shown. `moved` is taken where the files agree on one place, which is kept from then on. `gone` is
//! taken where no file declares the project: its place is kept no more, and a checkout that declared it and has
//! no project file is let go, so that work there is placed as in any folder without one. It is written before it
//! is answered, and the next scan has the hub decide again what waits.
//!
//! The registry drops a scan during which a checkout came. The files are then read again, up to [`TRIES`] times, and
//! after that nothing is confirmed: a word is never held against files that nobody read since it was sent. One scan
//! runs at a time ([`Moves::scan`]), so a scan is dropped for nothing else.
//!
//! A checkout that gives no answer, as one on a drive that is away, does not say that its project is gone. The entry
//! says so beside its file, for one that a start did not find and for one whose drive went since.
//!
//! It is the person's alone. A confirmation that a process of a session sends, or that may come from one, is
//! refused before it comes here, as one of the standing rules is (`inbox/sender.rs`).
//!
//! # What this does not hold
//!
//! - A copy of the files in another folder that has another id when Hive first reads it is another project, without
//!   the pins of the old one. So is work in a folder of the checkout that is given a project file of its own, and
//!   work that starts in a folder which a project file elsewhere names for its project (`workspace`).
//! - Two clones that disagreed since Hive first read them have no place. A session that has its file agree with the
//!   other one gives the project its first place.
//! - A project whose parent no file declares has no place yet, so none is kept, and a session that takes the
//!   parent out of its file ends the wait for it.
//! - A link in the place of a checkout leads to another one whose file does not load, and the registry has the first
//!   one's file still. The person may be asked by that, and once more when the file that does not load is mended.
//! - A link in the place of a checkout leads to a clone of it that takes a new id, and the person says that it moved.
//!   Their word is for that place too ([`Places::names`]). Where the checkout comes back there with the id that it always
//!   had, its work waits for their word once more.
//! - Once the person said that a project is gone whose checkout takes another id now, a session that was filed
//!   under the old project starts no worker any more: its launches wait until it ends. A new session there is
//!   one of the project that the file names.
//! - A session runs as the person's user. It can write the files of the home, and it can start a program that
//!   the system no longer shows as one of its own.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_api::contract::command::{COMMAND, command_id};
use hive_api::contract::cursor::AnyUuid;
use hive_api::contract::door::{Reached, no_body, read_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::project_moves::{
    ConfirmMove, MoveAccepted, MoveFile, MovePage, Now, PinMatches, PinView, ProjectAbove,
    ProjectMove, ProjectPlace, SaidOfMove,
};
use hive_api::contract::query::{FromPairs as _, NoQuery, split};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::Route;
use hive_api::server::{Answer, Asking, json, problem};
use hive_core::clock::Clock;
use hive_core::id::ProjectId;
use hive_core::place::{Folder, Spelling, System};
use hive_core::time::Timestamp;
use hive_registry::file::{self, Files, Root, Whose};
use hive_registry::kinds::project::{self, ProjectKind, ProjectPath, project_of};
use hive_registry::kinds::router::Rule;
use hive_registry::registry::{Changed, Origin, Registry, Snapshot};
use hive_router::rules::files;
use hive_router::rules::stood::{self, Standing, Stood};

use super::kept::{self, Contents};
use crate::daemon::parts::{Serve, Stands};
use crate::daemon::served::{Aside, Beside, Reply, Serving};

/// How often the files are read for one word of the person, and for a session in a checkout that is back.
const TRIES: usize = 8;

/// The most answers that are kept.
pub(super) const ANSWERS_MOST: usize = 100;

/// Where the projects stood.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Places {
    /// The place of each project that had one.
    pub(super) stood: BTreeMap<ProjectId, Stood>,
    /// The project that each checkout declared.
    pub(super) declared: BTreeMap<PathBuf, ProjectId>,
    /// Where a link of the person leads that is in the place of a checkout or on the way there, by the last answer of the
    /// file system ([`Moves::notes`]).
    pub(super) led: BTreeMap<PathBuf, PathBuf>,
    /// The checkouts without a project file whose project the person let go. The registry forgets no root, so
    /// they are left out here, and the file of the checkouts names them no more.
    let_go: BTreeSet<PathBuf>,
}

/// An answer to a confirmation, and what was sent.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Answered {
    pub(super) sent: ConfirmMove,
    pub(super) answer: MoveAccepted,
}

/// What the confirmations and the scans share.
#[derive(Default)]
pub(super) struct Held {
    pub(super) places: Arc<Places>,
    pub(super) answers: VecDeque<Answered>,
    /// The checkouts as the last scan kept them, or `None` where none kept them yet.
    pub(super) checkouts: Option<BTreeMap<PathBuf, kept::Times>>,
    /// The snapshot whose places were seen last.
    seen: Option<Arc<Snapshot>>,
    /// What came by a confirmation since the last scan, each a line for the person.
    news: Vec<String>,
}

/// The places of the projects, over the registry of the daemon.
#[derive(Clone)]
pub struct Moves {
    pub(super) registry: Arc<Mutex<Registry>>,
    pub(super) files: Arc<dyn Files>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) home: PathBuf,
    /// The folder of the person.
    pub(super) person: Option<PathBuf>,
    /// Whose a link is on the way to a checkout, as the registry says it.
    pub(super) whose: Whose,
    pub(super) unfiled: ProjectId,
    /// Whether the file that keeps them cannot be read.
    pub(super) unread: Arc<AtomicBool>,
    pub(super) held: Arc<Mutex<Held>>,
    /// Whether the home at the path is the daemon's still, which a confirmation asks before it writes ([`kept`]).
    pub(super) stands: Stands,
    /// The kept checkouts that gave no answer yet.
    pub(super) remembered: kept::Remembered,
    /// Since when each checkout is one, and when its folder went.
    pub(super) since: kept::Since,
    /// Held over a scan.
    pub(super) scanning: Arc<Mutex<()>>,
    /// Held over each write of the file that keeps them, which may take as long as the disk does. `held` is not.
    pub(super) writing: Arc<Mutex<()>>,
}

/// The word of the person on a project.
struct Word {
    project: ProjectId,
    /// Whether they say that it is gone, and not that it has another place.
    is_gone: bool,
    /// The project to which a checkout goes that declared this one, where another file keeps this one its place.
    names: Option<ProjectId>,
    /// The checkouts that are kept and are no roots, since a link stands in the place of each ([`kept::displaced`]).
    displaced: BTreeSet<PathBuf>,
}

impl Places {
    /// The places once the person said `word`, which was held against the files of `snapshot`.
    fn by_the_word(&self, snapshot: &Snapshot, says: &Says, word: &Word) -> Self {
        let (mut places, project) = (self.clone(), word.project);
        if word.is_gone {
            places.stood.remove(&project);
        } else {
            let now = says.place(project);
            places.stood.extend(now.map(|now| (project, now.clone())));
        }
        for (checkout, declares) in declaring(snapshot) {
            let declared_it = self.declared.get(&checkout) == Some(&project);
            match declares {
                // What was shown is the place of one project. A checkout that names a further one is the next entry.
                Some(declares)
                    if self.declared_by(&checkout) == Some(project)
                        && (word.is_gone || word.names == Some(declares)) =>
                {
                    let names = self.names(&checkout);
                    // Another name from whose place a link leads there goes with it where the project moved. Where that is
                    // gone, it is let go (below).
                    let is_its = |one: &Path| {
                        names.contains(&one) || !word.is_gone && self.are_one(one, &checkout)
                    };
                    for (one, declared) in &mut places.declared {
                        if *declared == project && is_its(one) {
                            *declared = declares;
                        }
                    }
                }
                // A project that moved is declared by another file, and the one of this checkout is lost.
                None if declared_it && word.is_gone => {
                    places.let_go.insert(checkout);
                }
                _ => {}
            }
        }
        if word.is_gone {
            let declared_it = places
                .declared
                .extract_if(.., |_, declared| *declared == project);
            let is_displaced = |checkout: &PathBuf| word.displaced.contains(checkout);
            let gone: Vec<_> = declared_it
                .map(|(checkout, _)| checkout)
                .filter(is_displaced)
                .collect();
            places.let_go.extend(gone);
        }
        places
    }

    /// The projects that have not the place that they had, by what the files of a snapshot say, and where each stands.
    pub(super) fn waiting(&self, says: &Says) -> BTreeMap<ProjectId, stood::Now> {
        (self.stood.iter())
            .filter(|(project, kept)| !says.gives(**project, kept))
            .map(|(project, _)| (*project, says.now(*project)))
            .collect()
    }

    /// Each checkout whose file names another project than the one to which it is held, with where that other one
    /// stands, while the one that holds it keeps its place by another file.
    pub(super) fn left(&self, snapshot: &Snapshot, says: &Says) -> BTreeMap<PathBuf, stood::Now> {
        let waiting = self.waiting(says);
        (self.held_over(snapshot).into_iter())
            .filter(|(_, declared, _)| !waiting.contains_key(declared))
            .map(|(checkout, _, names)| (checkout, says.now(names)))
            .collect()
    }

    /// Each checkout that came with a project which [`Self::taken`] gives, with the project to which it is held. That
    /// ends as soon as no checkout that declared the held one itself names the other one any more: a session that writes
    /// the id of a foreign repository into its file, and takes it out again, holds that repository no longer.
    pub(super) fn came(&self, snapshot: &Snapshot) -> BTreeMap<PathBuf, ProjectId> {
        let taken = self.taken(snapshot);
        declaring(snapshot)
            .filter(|(checkout, _)| !self.declared.contains_key(checkout))
            .filter_map(|(checkout, names)| Some((checkout, *taken.get(&names?)?)))
            .collect()
    }

    /// Those of [`Self::gone_over`] and those of [`Self::came`], each with the project to which it is held and the one
    /// that its file names.
    fn held_over(&self, snapshot: &Snapshot) -> Vec<(PathBuf, ProjectId, ProjectId)> {
        let came = self.came(snapshot);
        let came = declaring(snapshot).filter_map(|(checkout, names)| {
            let held = *came.get(&checkout)?;
            Some((checkout, held, names?))
        });
        self.gone_over(snapshot).chain(came).collect()
    }

    /// The names of the checkout whose files a snapshot has by the name `checkout`: that one, and then each to which a link
    /// of the person led from the one before. The snapshot has them all by the name that came first, and the files are those
    /// of the last one, by which the work in each of these places goes (`super::Held::holder`). So what the person is asked
    /// ([`Self::gone_over`]), the files that they are shown ([`entry`]) and what their word changes ([`Self::by_the_word`])
    /// all go by these names.
    fn names<'a>(&'a self, checkout: &'a Path) -> Vec<&'a Path> {
        let mut names = vec![checkout];
        while let Some(to) = names.last().and_then(|one| self.led.get(*one))
            && !names.contains(&to.as_path())
        {
            names.push(to);
        }
        names
    }

    /// Whether two names are those of one checkout, so that the files are the same.
    fn are_one(&self, one: &Path, other: &Path) -> bool {
        self.names(one).pop() == self.names(other).pop()
    }

    /// The project to which the checkout is held whose files a snapshot has by the name `checkout`: that of the last of its
    /// names that declared one ([`Self::names`], [`Moves::hands_over`]), whichever name came first.
    pub(super) fn declared_by(&self, checkout: &Path) -> Option<ProjectId> {
        let mut names = self.names(checkout).into_iter().rev();
        names.find_map(|one| self.declared.get(one)).copied()
    }

    /// Each checkout whose file names another project than the one that it declared and that is kept, with the two.
    fn gone_over<'a>(
        &'a self,
        snapshot: &'a Snapshot,
    ) -> impl Iterator<Item = (PathBuf, ProjectId, ProjectId)> + 'a {
        declaring(snapshot).filter_map(|(checkout, names)| {
            let declared = self.declared_by(&checkout)?;
            let names = names.filter(|names| *names != declared)?;
            (self.stood.contains_key(&declared)).then_some((checkout, declared, names))
        })
    }

    /// The projects that nobody knows but by a checkout that declared another one, with that other one. They have no
    /// place before the person gives their word, and a checkout that comes with one is held as the first one is
    /// ([`Self::came`]).
    fn taken(&self, snapshot: &Snapshot) -> BTreeMap<ProjectId, ProjectId> {
        let is_known = |project: &ProjectId| {
            self.stood.contains_key(project) || self.declared.values().any(|one| one == project)
        };
        (self.gone_over(snapshot))
            .filter(|(_, _, names)| !is_known(names))
            .map(|(_, declared, names)| (names, declared))
            .collect()
    }

    /// The projects that wait for the word of the person, with what the files say of each. Of one that keeps its place
    /// by another file it is where the project stands that a checkout of it names now, with that project. Of several
    /// such projects one that can be confirmed goes first, so that a file which is to be mended holds up no other.
    fn asked(
        &self,
        snapshot: &Snapshot,
        says: &Says,
    ) -> BTreeMap<ProjectId, (Now, Option<ProjectId>)> {
        let at = |project: ProjectId| match says.place(project) {
            Some(at) => Now::Moved {
                place: place(snapshot, says, at),
            },
            None if says.standings.contains_key(&project) => Now::Open,
            None => Now::Gone,
        };
        let waiting = self.waiting(says).into_keys();
        let mut asked: BTreeMap<_, _> = waiting.map(|one| (one, (at(one), None))).collect();
        let mut over = self.held_over(snapshot);
        over.sort_by_cached_key(|(checkout, _, names)| {
            (says.place(*names).is_none(), checkout.clone())
        });
        for (_, declared, names) in over {
            (asked.entry(declared)).or_insert_with(|| (at(names), Some(names)));
        }
        asked
    }

    /// Whether the person let the project of a checkout go that has no project file in `snapshot`.
    pub(super) fn let_go(&self, checkout: &Path) -> bool {
        self.let_go.contains(checkout)
    }

    /// The places once `snapshot` was seen, `unfiled` being the project for unfiled work. A note of a link may be older than
    /// the snapshot, as where a session or a call of a worker comes to a checkout that took the place of the link before a
    /// scan does. Two checkouts that are roots both are two, so neither learns from the file of the other.
    fn after(&self, snapshot: &Snapshot, unfiled: ProjectId) -> Self {
        let says = Says::of(snapshot);
        let taken = self.taken(snapshot);
        let mut after = self.clone();
        for (project, standing) in &says.standings {
            if let Some(kept) = after.stood.get_mut(project) {
                // The same place by another name.
                if let Some(same) = standing.places.iter().find(|at| at.above == kept.above) {
                    kept.path.clone_from(&same.path);
                }
            } else if let Some(first) = says.place(*project)
                && *project != unfiled
                && !taken.contains_key(project)
            {
                after.stood.insert(*project, first.clone());
            }
        }
        for (checkout, declares) in declaring(snapshot) {
            let Some(declares) = declares else { continue };
            let is_root = |one: &Path| {
                let one = Root::Repository(one.to_owned());
                snapshot.roots().contains(&one)
            };
            let mut names = self.names(&checkout);
            let others = names.iter().skip(1).position(|one| is_root(one));
            names.truncate(others.map_or(names.len(), |at| at + 1));
            for one in &names {
                after.let_go.remove(*one);
            }
            // It declares nothing while it is held to another project.
            if taken.contains_key(&declares) && !after.declared.contains_key(&checkout) {
                continue;
            }
            (after.declared.entry(checkout.clone())).or_insert(declares);
            for one in names {
                if let Some(declared) = after.declared.get_mut(one)
                    && !after.stood.contains_key(declared)
                {
                    *declared = declares;
                }
            }
        }
        after
    }
}

/// What the project files of a snapshot say of where the projects stand.
pub(super) struct Says {
    /// Every place that a file gives a project.
    standings: BTreeMap<ProjectId, Standing>,
    /// The projects above each one of the tree, the nearest first.
    tree: BTreeMap<ProjectId, Vec<ProjectId>>,
}

impl Says {
    pub(super) fn of(snapshot: &Snapshot) -> Self {
        let projects = project::tree(snapshot).projects;
        let parents: BTreeMap<ProjectId, Option<ProjectId>> =
            projects.iter().map(|one| (one.id, one.parent)).collect();
        let parent = |of: &ProjectId| parents.get(of).copied().flatten();
        let above = |of: &ProjectId| {
            let above = std::iter::successors(parent(of), parent);
            // A tree has no ring, and each project stands above another once.
            above.take(parents.len()).collect()
        };
        Self {
            standings: stood::standings(snapshot),
            tree: parents.keys().map(|one| (*one, above(one))).collect(),
        }
    }

    /// The place of a project: the one that the tree gives it, or the one on which the files agree where the tree
    /// leaves it out. `None` where the files do not agree on one, and where none declares it.
    pub(super) fn place(&self, project: ProjectId) -> Option<&Stood> {
        let standing = self.standings.get(&project)?;
        let above = self.tree.get(&project);
        let mut places = standing.places.iter();
        let of_the_tree = places.find(|place| Some(&place.above) == above);
        of_the_tree.or_else(|| standing.agreed())
    }

    /// Where a project stands, for one that has not the place that it had.
    fn now(&self, project: ProjectId) -> stood::Now {
        match self.place(project) {
            Some(place) => stood::Now::At(place.path.clone()),
            None if self.standings.contains_key(&project) => stood::Now::Open,
            None => stood::Now::Gone,
        }
    }

    /// Whether a project has the place `kept` still.
    fn gives(&self, project: ProjectId, kept: &Stood) -> bool {
        let given = |standing: &Standing| standing.gives(kept);
        match self.place(project) {
            Some(place) => place.above == kept.above,
            None => self.standings.get(&project).is_some_and(given),
        }
    }
}

/// Each checkout of a snapshot, with the project that its file declares.
fn declaring(snapshot: &Snapshot) -> impl Iterator<Item = (PathBuf, Option<ProjectId>)> + '_ {
    snapshot.roots().iter().filter_map(|root| match root {
        Root::Repository(checkout) => {
            let origin = Origin::Root(root.clone());
            Some((checkout.clone(), project_of(snapshot, &origin)))
        }
        _ => None,
    })
}

/// The text of a path of a project.
pub(super) fn text(path: &ProjectPath) -> String {
    let names: Vec<_> = path.names().iter().map(ToString::to_string).collect();
    names.join("/")
}

/// A pin as the person sees it.
fn shown(pin: Rule) -> PinView {
    PinView {
        rule: pin.name,
        tier: pin.tier,
        harness: pin.harness,
        matches: PinMatches {
            role: pin.role,
            kind: pin.kind.map(|kind| kind.as_str().to_owned()),
            paths: (pin.paths.iter())
                .map(|path| path.as_str().to_owned())
                .collect(),
        },
        ladder: pin.ladder,
    }
}

/// A place with the pins of the projects above, by a snapshot whose files say `says`.
fn place(snapshot: &Snapshot, says: &Says, stood: &Stood) -> ProjectPlace {
    let mut at = stood.path.parent();
    let above = stood.above.iter().map(|project| {
        let path = at.as_ref().map(text).unwrap_or_default();
        at = at.as_ref().and_then(ProjectPath::parent);
        let pins = files::pins(snapshot, *project).into_iter();
        ProjectAbove {
            project: *project,
            path,
            declared: says.standings.contains_key(project),
            pins: pins.map(shown).collect(),
        }
    });
    let above = above.collect();
    ProjectPlace {
        path: text(&stood.path),
        above,
    }
}

/// The entry of a project that waits, of which the files of a snapshot say `now`, and by `says` where the projects
/// above it stand. The checkouts of `silent` give no answer.
fn entry(
    snapshot: &Snapshot,
    says: &Says,
    places: &Places,
    silent: &BTreeSet<PathBuf>,
    (project, now): (ProjectId, Now),
) -> Option<ProjectMove> {
    let kept = places.stood.get(&project)?;
    let came = places.came(snapshot);
    let declared_it = |origin: &Origin| match origin {
        Origin::Root(Root::Repository(checkout)) => {
            let declared = places.declared_by(checkout);
            declared.or_else(|| came.get(checkout).copied()) == Some(project)
        }
        _ => false,
    };
    let all = snapshot.all::<ProjectKind>().into_iter();
    let shown: Vec<_> = all
        .filter(|file| file.definition.id == project || declared_it(&file.origin))
        .collect();
    let mut files: Vec<MoveFile> = (shown.iter())
        .filter_map(|file| {
            let Origin::Root(root) = &file.origin else {
                return None;
            };
            Some(MoveFile {
                file: file.path.under(&root.folder()).display().to_string(),
                project: Some(file.definition.id),
                path: Some(text(&file.definition.path)),
            })
        })
        .collect();
    // One that lost its file, and one that gives no answer, as on a drive that is away.
    let load: BTreeSet<PathBuf> = (declaring(snapshot))
        .filter(|(_, declares)| declares.is_some())
        .map(|(checkout, _)| checkout)
        .collect();
    // One whose file is shown by another of its names did not lose it.
    let is_shown = |checkout: &Path| {
        shown.iter().any(|file| match &file.origin {
            Origin::Root(Root::Repository(one)) => places.are_one(one, checkout),
            _ => false,
        })
    };
    let without = (places.declared.iter())
        .filter(|(checkout, declared)| **declared == project && !load.contains(*checkout))
        .filter(|(checkout, _)| silent.contains(*checkout) || !is_shown(checkout));
    files.extend(without.map(|(checkout, _)| {
        let file = kept::project_file(checkout).display().to_string();
        MoveFile {
            file: if silent.contains(checkout) {
                format!("{file} {NO_ANSWER}")
            } else {
                file
            },
            project: None,
            path: None,
        }
    }));
    files.sort_by(|one, other| one.file.cmp(&other.file));
    let kept = place(snapshot, says, kept);
    Some(ProjectMove::new(project, kept, now, files))
}

/// What stands beside the file of a checkout that is away, so that nobody confirms by mistake that its project is gone.
pub(super) const NO_ANSWER: &str = "(its folder gives no answer, as one on a drive that is away: the project is not gone where that comes back)";

/// Why a confirmation is not taken whose sender was shown something else.
const SHOWN_ANOTHER: &str = "The project files, the pins or the place of the project are others than those that this confirmation names, or the project waits no more: read them again.";

/// The answer to a command whose id came before with another body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// Why nothing is confirmed while the home does not give the places.
const NOT_KNOWN: &str =
    "The daemon does not know yet where the projects stood: send it again in a moment.";

/// Why nothing is confirmed where each reading of the files was overtaken.
const NOT_READ: &str = "The daemon could not read the project files to their end, since new checkouts came meanwhile, so nothing is confirmed: read them again.";

fn conflict(why: &str) -> Problem {
    Problem::new(ErrorCode::CommandConflict, why)
}

impl Moves {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the projects stood, as it was kept last.
    pub(super) fn places(&self) -> Arc<Places> {
        Arc::clone(&self.held().places)
    }

    /// Holds the checkout `to`, to which a link in the place of `from` leads, to the project that this one declared last,
    /// so that a question to the person goes on. One that declared a project itself is held to that.
    pub(super) fn hands_over(&self, from: &Path, to: &Path) {
        let mut held = self.held();
        let declared = held.places.declared.get(from).copied();
        let Some(declared) = declared.filter(|_| !held.places.declared.contains_key(to)) else {
            return;
        };
        let mut places = Places::clone(&held.places);
        places.declared.insert(to.to_owned(), declared);
        held.places = Arc::new(places);
    }

    /// Notes where the way to `checkout` ends now ([`kept::reached`]), by which the work of a project goes that ran there.
    /// Where nobody knows it, it leads where it led, and so it does where the folder above it is not there, as on a drive
    /// that is away. A link to another machine is one that nobody follows.
    pub(super) fn notes(&self, files: &dyn Files, checkout: &Path, reached: &file::Reached) {
        let leads = match reached {
            file::Reached::At(to) => Some(to).filter(|to| *to != checkout),
            file::Reached::Unknown(error) if !kept::NotAsked::is(error) => return,
            file::Reached::Nothing if !kept::is_gone(files, checkout) => return,
            _ => None,
        };
        let mut held = self.held();
        if held.places.led.get(checkout) == leads {
            return;
        }
        let mut places = Places::clone(&held.places);
        match leads {
            Some(to) => places.led.insert(checkout.to_owned(), to.clone()),
            None => places.led.remove(checkout),
        };
        held.places = Arc::new(places);
    }

    /// Whether the way to `folder`, which the log or a confirmation of the person named before, ends somewhere now, with no
    /// link of a repository on it ([`kept::reached`]). Whoever asks for the checkout there asks this first. It is asked
    /// beside the folder `beside` alone.
    pub(in crate::daemon) fn reaches(
        &self,
        system: System,
        folder: &Folder,
        beside: &Folder,
    ) -> bool {
        self.reaches_by(self.files.as_ref(), (system, beside), folder)
    }

    /// The same by what `files` say.
    pub(super) fn reaches_by(
        &self,
        files: &dyn Files,
        by: (System, &Folder),
        folder: &Folder,
    ) -> bool {
        let path = Spelling::of(by.0, folder);
        let reached = kept::reached(files, self, by, Path::new(path.text()));
        matches!(reached, file::Reached::At(_))
    }

    fn current(&self) -> Arc<Snapshot> {
        (self.registry.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .current()
    }

    /// Reads `files` of every root again, one scan at a time. What changed, and whether they were read to the end:
    /// the registry drops a scan during which another snapshot came.
    pub(super) fn scan(&self, files: &dyn Files) -> (Option<Changed>, bool) {
        let _alone = (self.scanning.lock()).unwrap_or_else(PoisonError::into_inner);
        let before = self.current();
        let changed = Registry::scan_shared(&self.registry, files, self.clock.now());
        // It also gives nothing where files were written with the text that they had. Then the next one says so.
        let is_counted = changed.is_some() || Arc::ptr_eq(&before, &self.current());
        (changed, is_counted)
    }

    /// Notes again where each link leads of which that is noted. A scan does so before it reads the files, and so does
    /// whoever reads them between two scans.
    fn notes_again(&self) {
        let files = self.files.as_ref();
        let Some(beside) = kept::beside(files, &self.home) else {
            return;
        };
        for one in self.places().led.keys() {
            let reached = kept::reached(files, self, (System::here(), &beside), one);
            self.notes(files, one, &reached);
        }
    }

    /// Reads the files of every root again now, and has the next scan give the hub what they define. Whether they were
    /// read to the end ([`Moves::scan`]), for which it tries a few times.
    pub(super) fn reads_again(&self) -> bool {
        self.notes_again();
        (0..TRIES).any(|_| {
            let (changed, is_counted) = self.scan(self.files.as_ref());
            if let Some(changed) = changed {
                self.held().news.push(format!(
                    "hive daemon: the definition files changed ({} of them), and each run that starts from now on takes them",
                    changed.files.len()
                ));
            }
            is_counted
        })
    }

    /// The checkouts that give no answer: those that a start asked for and does not have yet, and those of `snapshot`
    /// whose files went with their drive since. The disk is asked for the latter here, so no lock is held meanwhile.
    fn silent(&self, snapshot: &Snapshot) -> BTreeSet<PathBuf> {
        let mut silent: BTreeSet<_> = kept::away(&self.remembered).keys().cloned().collect();
        let lost = declaring(snapshot).filter(|(_, declares)| declares.is_none());
        let went = |checkout: &PathBuf| kept::is_silent(self.files.as_ref(), &self.since, checkout);
        silent.extend(lost.map(|(checkout, _)| checkout).filter(went));
        silent
    }

    /// The places as they stand now, for `registry`, a copy of the one of these, and for what is noted beside that copy. What
    /// is seen there changes nothing here.
    pub(super) fn apart(
        &self,
        registry: &Arc<Mutex<Registry>>,
        (remembered, since): (kept::Remembered, kept::Since),
    ) -> Self {
        let held = {
            let held = self.held();
            Held {
                places: Arc::clone(&held.places),
                seen: held.seen.clone(),
                ..Held::default()
            }
        };
        Self {
            registry: Arc::clone(registry),
            held: Arc::new(Mutex::new(held)),
            remembered,
            since,
            scanning: Arc::default(),
            writing: Arc::default(),
            ..self.clone()
        }
    }

    /// Keeps the first place of each project of `snapshot` that has none, and gives the places.
    pub(super) fn see(&self, snapshot: &Arc<Snapshot>) -> Arc<Places> {
        let mut held = self.held();
        let known = held
            .seen
            .as_ref()
            .is_some_and(|seen| Arc::ptr_eq(seen, snapshot));
        if !known && !self.unread.load(Ordering::SeqCst) {
            let after = held.places.after(snapshot, self.unfiled);
            if after != *held.places {
                held.places = Arc::new(after);
            }
            held.seen = Some(Arc::clone(snapshot));
        }
        Arc::clone(&held.places)
    }

    /// Takes what the file of the checkouts held.
    pub(super) fn take(&self, places: Places, answers: VecDeque<Answered>) {
        let mut held = self.held();
        held.places = Arc::new(places);
        held.answers = answers;
        held.seen = None;
    }

    /// What came by confirmations since it was asked last.
    pub(super) fn news(&self) -> Vec<String> {
        std::mem::take(&mut self.held().news)
    }

    /// The projects that wait for the word of the person, at `at`.
    pub fn page(&self, at: Timestamp) -> MovePage {
        let snapshot = self.current();
        let places = self.see(&snapshot);
        let says = Says::of(&snapshot);
        let asked = places.asked(&snapshot, &says);
        // Nobody waits for a disk where no project waits.
        let silent = if asked.is_empty() {
            BTreeSet::new()
        } else {
            self.silent(&snapshot)
        };
        let mut items: Vec<ProjectMove> = (asked.into_iter())
            .filter_map(|(project, (now, _))| {
                entry(&snapshot, &says, &places, &silent, (project, now))
            })
            .collect();
        items.sort_by(|one, other| {
            (&one.kept.path, one.project).cmp(&(&other.kept.path, other.project))
        });
        MovePage { at, items }
    }

    /// Takes the word of the person, which the command `command` brings.
    ///
    /// # Errors
    ///
    /// Why it is not taken.
    pub fn confirm(&self, command: AnyUuid, sent: ConfirmMove) -> Result<MoveAccepted, Problem> {
        // What stood before the scan is seen before it.
        self.see(&self.current());
        let is_read = self.reads_again();
        let _alone = (self.writing.lock()).unwrap_or_else(PoisonError::into_inner);
        let snapshot = self.current();
        let says = Says::of(&snapshot);
        let silent = self.silent(&snapshot);
        let held = self.held();
        if let Some(before) = held
            .answers
            .iter()
            .find(|one| one.answer.command == command)
        {
            return if before.sent == sent {
                Ok(before.answer.clone())
            } else {
                Err(conflict(CONFLICT))
            };
        }
        let checkouts = (held.checkouts.clone())
            .filter(|_| !self.unread.load(Ordering::SeqCst))
            .ok_or_else(|| Problem::new(ErrorCode::Internal, NOT_KNOWN))?;
        if !is_read {
            return Err(conflict(NOT_READ));
        }
        let project = sent.project;
        let asked = held.places.asked(&snapshot, &says).remove(&project);
        let shown = asked.and_then(|(now, names)| {
            let shown = entry(&snapshot, &says, &held.places, &silent, (project, now))?;
            Some((shown, names))
        });
        let shown = shown.filter(|(shown, _)| shown.shown == sent.shown);
        let Some((shown, names)) = shown else {
            return Err(conflict(SHOWN_ANOTHER));
        };
        let goes = match (sent.said, &shown.now) {
            (SaidOfMove::Moved, Now::Moved { place }) => Some(place.path.clone()),
            (SaidOfMove::Gone, Now::Gone) => None,
            (_, now) => return Err(Problem::new(ErrorCode::CommandRefused, unfit(now))),
        };
        let is_root = |one: &Path| {
            let one = Root::Repository(one.to_owned());
            snapshot.roots().contains(&one)
        };
        let displaced = kept::displaced(&self.since, &kept::away(&self.remembered), is_root);
        let word = Word {
            project,
            is_gone: goes.is_none(),
            names,
            displaced: displaced.into_iter().map(|(one, _)| one).collect(),
        };
        // The project that the person let a checkout go to has its first place from here on.
        let after = |places: &Places| {
            let places = places.by_the_word(&snapshot, &says, &word);
            Arc::new(places.after(&snapshot, self.unfiled))
        };
        let places = after(&held.places);
        // Where a checkout went over to another project, this one stands where it stood.
        let path = places.stood.get(&project).map(|at| text(&at.path));
        let answer = MoveAccepted {
            command,
            project,
            path,
        };
        let mut answers = held.answers.clone();
        answers.push_back(Answered {
            sent,
            answer: answer.clone(),
        });
        while answers.len() > ANSWERS_MOST {
            answers.pop_front();
        }
        let contents = Contents::of(checkouts, places, answers);
        // Whoever places work asks for the places meanwhile, and may keep the first one of a project.
        drop(held);
        kept::write(&self.home, &contents, self.stands.as_ref()).map_err(|error| {
            Problem::new(
                ErrorCode::Internal,
                format!(
                    "The home does not keep the confirmation, so nothing is confirmed: {error}."
                ),
            )
        })?;
        let mut held = self.held();
        held.news.push(match &goes {
            Some(path) if names.is_some() => format!(
                "hive daemon: the person confirmed that a checkout of the project {} is of the project {path} now",
                shown.kept.path
            ),
            Some(path) => format!(
                "hive daemon: the person confirmed that the project {} stands at {path} now",
                shown.kept.path
            ),
            None => format!(
                "hive daemon: the person confirmed that the project {} is gone",
                shown.kept.path
            ),
        });
        held.places = after(&held.places);
        held.seen = None;
        held.answers = contents.answers;
        Ok(answer)
    }
}

/// Why a word is not taken of a project of which the files say `now`.
fn unfit(now: &Now) -> &'static str {
    match now {
        Now::Moved { .. } => {
            "A file declares the project, so it is not gone: say that it moved, or take the file away first."
        }
        Now::Gone => {
            "No file declares the project, so it did not move: say that it is gone, or bring its file back."
        }
        Now::Open | Now::Other => {
            "The project files do not agree on where the project stands, so there is no place to confirm: mend them first."
        }
    }
}

/// The routes of the projects that moved or are gone. They stand with the setting steer, without which nothing
/// is launched and the socket asks of no confirmation whose it is (`Hub::asks_whose`).
pub struct MovesServe;

impl Serve for MovesServe {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::ProjectMoves]
    }

    fn stands(&self, steer: bool) -> bool {
        steer
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let route = match asking.passed.reach() {
            Reached::Credential { route, .. } | Reached::Code { route, .. } => route,
            Reached::Refused {
                problem: refused,
                allow,
            } => return Reply::Whole(problem(&refused, &allow)),
        };
        answered(route, asking.query, asking.headers, asking.body, serving)
            .unwrap_or_else(|refused| Reply::Whole(problem(&refused, &[])))
    }
}

/// The answer of a route: its query, its header and its body, and then the route itself, whose files are read
/// beside the lock of the hub.
fn answered(
    route: &'static Route,
    query: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    serving: &Serving<'_>,
) -> Result<Reply, Problem> {
    let pairs = split(query).map_err(|bad| bad.problem())?;
    let pairs: Vec<(&str, &str)> = (pairs.iter())
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    NoQuery::from_pairs(&pairs).map_err(|bad| bad.problem())?;
    let sent = if route.id == "project-moves.confirm" {
        let command = (headers.iter())
            .find(|(name, _)| name.eq_ignore_ascii_case(COMMAND))
            .and_then(|(_, value)| command_id(value))
            .ok_or_else(|| {
                Problem::new(
                    ErrorCode::BadParameter,
                    "A command carries the header Hive-Command: a UUID of version 7 that its client made for it.",
                )
            })?;
        Some((command, read_body(body)?))
    } else {
        no_body(body)?;
        None
    };
    let moves = (serving.moves.clone()).ok_or_else(|| {
        Problem::new(
            ErrorCode::Internal,
            "This daemon reads no project files, so it does not know where a project stands.",
        )
    })?;
    let at = serving.state.at;
    Ok(Reply::Aside(Aside::new(move || {
        Beside::Whole(match sent {
            None => json(200, &moves.page(at)),
            Some((command, sent)) => said(moves.confirm(command, sent)),
        })
    })))
}

/// The answer to a confirmation.
fn said(taken: Result<MoveAccepted, Problem>) -> Answer {
    match taken {
        Ok(accepted) => json(202, &accepted),
        Err(refused) => problem(&refused, &[]),
    }
}

#[cfg(test)]
mod tests;
