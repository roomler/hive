//! Where each project stood, and the word of the person that it moved or is gone
//! (`hive_api::contract::project_moves`).
//!
//! The pins of the projects above a project hold for its work, and which projects stand above it is what
//! project files say. A session can write the file of its own checkout. So the daemon keeps the place that
//! each project had: the first one on which the files agreed ([`stood`]). Work of a project that no file gives
//! that place waits, until the files say again what they said or the person confirms the new place.
//!
//! # What is kept
//!
//! - **The place of each project.** Before each scan, and before the policies of a snapshot are made, every
//!   project of the snapshot without a place is given the one on which its files agree ([`Moves::see`]). So a
//!   file that a session changes is held against what stood there before the change.
//! - **The project that each checkout declared.** Its file may name another id. While no file gives the project
//!   that it declared the place that it had, all work in the checkout waits for that project, whatever project
//!   it is filed under.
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
//! It is the person's alone. A confirmation that a process of a session sends, or that may come from one, is
//! refused before it comes here, as one of the standing rules is (`inbox/sender.rs`).
//!
//! # What this does not hold
//!
//! - A checkout whose file takes another id, while another checkout still declares the old project at its place,
//!   is filed under the new id without the pins of the old one. So is a copy of the files in another folder.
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
use hive_core::time::Timestamp;
use hive_registry::file::{Files, Root};
use hive_registry::kinds::project::{ProjectKind, ProjectPath, project_of};
use hive_registry::kinds::router::Rule;
use hive_registry::registry::{Origin, Registry, Snapshot};
use hive_router::rules::files;
use hive_router::rules::stood::{self, Standing, Stood};

use super::kept::{self, Contents};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Aside, Beside, Reply, Serving};

/// The most answers that are kept.
pub(super) const ANSWERS_MOST: usize = 100;

/// Where the projects stood.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Places {
    /// The place of each project that had one.
    pub(super) stood: BTreeMap<ProjectId, Stood>,
    /// The project that each checkout declared.
    pub(super) declared: BTreeMap<PathBuf, ProjectId>,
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
    pub(super) checkouts: Option<BTreeMap<PathBuf, Timestamp>>,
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
    pub(super) unfiled: ProjectId,
    /// Whether the file that keeps them cannot be read.
    pub(super) unread: Arc<AtomicBool>,
    pub(super) held: Arc<Mutex<Held>>,
}

impl Places {
    /// The projects of which no file of a snapshot, which says `standings`, gives the place that they had.
    pub(super) fn waiting(&self, standings: &BTreeMap<ProjectId, Standing>) -> BTreeSet<ProjectId> {
        let given = |project, kept| {
            (standings.get(project)).is_some_and(|standing: &Standing| standing.gives(kept))
        };
        (self.stood.iter())
            .filter(|(project, kept)| !given(project, kept))
            .map(|(project, _)| *project)
            .collect()
    }

    /// Whether the person let the project of a checkout go that has no project file in `snapshot`.
    pub(super) fn let_go(&self, checkout: &Path) -> bool {
        self.let_go.contains(checkout)
    }

    /// The places once `snapshot` was seen, `unfiled` being the project for unfiled work.
    fn after(&self, snapshot: &Snapshot, unfiled: ProjectId) -> Self {
        let standings = stood::standings(snapshot);
        let mut after = self.clone();
        for (project, standing) in &standings {
            if let Some(kept) = after.stood.get_mut(project) {
                // The same place by another name.
                if let Some(same) = standing.places.iter().find(|at| at.above == kept.above) {
                    kept.path.clone_from(&same.path);
                }
            } else if let Some(first) = standing.agreed().filter(|_| *project != unfiled) {
                after.stood.insert(*project, first.clone());
            }
        }
        let waiting = after.waiting(&standings);
        for (checkout, declares) in declaring(snapshot) {
            let Some(declares) = declares else { continue };
            after.let_go.remove(&checkout);
            let declared = after.declared.entry(checkout).or_insert(declares);
            if !waiting.contains(declared) {
                *declared = declares;
            }
        }
        after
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

/// A place with the pins of the projects above, by a snapshot whose files say `standings`.
fn place(
    snapshot: &Snapshot,
    standings: &BTreeMap<ProjectId, Standing>,
    stood: &Stood,
) -> ProjectPlace {
    let mut at = stood.path.parent();
    let above = stood.above.iter().map(|project| {
        let path = at.as_ref().map(text).unwrap_or_default();
        at = at.as_ref().and_then(ProjectPath::parent);
        let pins = files::pins(snapshot, *project).into_iter();
        ProjectAbove {
            project: *project,
            path,
            declared: standings.contains_key(project),
            pins: pins.map(shown).collect(),
        }
    });
    let above = above.collect();
    ProjectPlace {
        path: text(&stood.path),
        above,
    }
}

/// The entry of a project that waits, by a snapshot whose files say `standings`.
fn entry(
    snapshot: &Snapshot,
    standings: &BTreeMap<ProjectId, Standing>,
    places: &Places,
    project: ProjectId,
    kept: &Stood,
) -> ProjectMove {
    let now = match standings.get(&project) {
        None => Now::Gone,
        Some(standing) => standing.agreed().map_or(Now::Open, |agreed| Now::Moved {
            place: place(snapshot, standings, agreed),
        }),
    };
    let declared_it = |origin: &Origin| match origin {
        Origin::Root(Root::Repository(checkout)) => places.declared.get(checkout) == Some(&project),
        _ => false,
    };
    let mut files: Vec<MoveFile> = (snapshot.all::<ProjectKind>().into_iter())
        .filter(|file| file.definition.id == project || declared_it(&file.origin))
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
    // One that lost its file, and one that did not answer yet, as on a drive that is away.
    let load: BTreeSet<PathBuf> = (declaring(snapshot))
        .filter(|(_, declares)| declares.is_some())
        .map(|(checkout, _)| checkout)
        .collect();
    let without = (places.declared.iter())
        .filter(|(checkout, declared)| **declared == project && !load.contains(*checkout));
    files.extend(without.map(|(checkout, _)| MoveFile {
        file: kept::project_file(checkout).display().to_string(),
        project: None,
        path: None,
    }));
    files.sort_by(|one, other| one.file.cmp(&other.file));
    ProjectMove::new(project, place(snapshot, standings, kept), now, files)
}

/// Why a confirmation is not taken whose sender was shown something else.
const SHOWN_ANOTHER: &str = "The project files, the pins or the place of the project are others than those that this confirmation names, or the project waits no more: read them again.";

/// The answer to a command whose id came before with another body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// Why nothing is confirmed while the home does not give the places.
const NOT_KNOWN: &str =
    "The daemon does not know yet where the projects stood: send it again in a moment.";

fn conflict(why: &str) -> Problem {
    Problem::new(ErrorCode::CommandConflict, why)
}

impl Moves {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn current(&self) -> Arc<Snapshot> {
        (self.registry.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .current()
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
        let standings = stood::standings(&snapshot);
        let mut items: Vec<ProjectMove> = (places.waiting(&standings).iter())
            .filter_map(|project| {
                let kept = places.stood.get(project)?;
                Some(entry(&snapshot, &standings, &places, *project, kept))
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
        let changed = Registry::scan_shared(&self.registry, self.files.as_ref(), self.clock.now());
        let mut held = self.held();
        if let Some(changed) = changed {
            held.news.push(format!(
                "hive daemon: the definition files changed ({} of them), and each run that starts from now on takes them",
                changed.files.len()
            ));
        }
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
        let snapshot = self.current();
        let standings = stood::standings(&snapshot);
        let project = sent.project;
        let shown = (held.places.stood.get(&project))
            .filter(|_| held.places.waiting(&standings).contains(&project))
            .map(|kept| entry(&snapshot, &standings, &held.places, project, kept));
        let shown = shown.filter(|shown| shown.shown == sent.shown);
        let Some(shown) = shown else {
            return Err(conflict(SHOWN_ANOTHER));
        };
        let mut places = Places::clone(&held.places);
        let path = match (sent.said, &shown.now) {
            (SaidOfMove::Moved, Now::Moved { place }) => {
                let agreed = standings.get(&project).and_then(Standing::agreed);
                places
                    .stood
                    .extend(agreed.map(|agreed| (project, agreed.clone())));
                Some(place.path.clone())
            }
            (SaidOfMove::Gone, Now::Gone) => {
                places.stood.remove(&project);
                None
            }
            (_, now) => return Err(Problem::new(ErrorCode::CommandRefused, unfit(now))),
        };
        for (checkout, declares) in declaring(&snapshot) {
            let declared_it = places.declared.get(&checkout) == Some(&project);
            match declares {
                Some(declares) if declared_it => {
                    places.declared.insert(checkout, declares);
                }
                // A project that moved is declared by another file, and the one of this checkout is lost.
                None if declared_it && path.is_none() => {
                    places.let_go.insert(checkout);
                }
                _ => {}
            }
        }
        if path.is_none() {
            places.declared.retain(|_, declared| *declared != project);
        }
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
        let contents = Contents::of(checkouts, Arc::new(places), answers);
        kept::write(&self.home, &contents).map_err(|error| {
            Problem::new(
                ErrorCode::Internal,
                format!(
                    "The home does not keep the confirmation, so nothing is confirmed: {error}."
                ),
            )
        })?;
        held.news.push(match &answer.path {
            Some(path) => format!(
                "hive daemon: the person confirmed that the project {} stands at {path} now",
                shown.kept.path
            ),
            None => format!(
                "hive daemon: the person confirmed that the project {} is gone",
                shown.kept.path
            ),
        });
        held.checkouts = Some(contents.checkouts);
        held.places = contents.places;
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
