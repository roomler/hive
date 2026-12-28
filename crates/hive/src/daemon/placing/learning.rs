//! The places that the daemon has yet to ask which projects hold the runs in them ([`Unlearned`]), and the
//! reading of them ([`Learning`]).
//!
//! What a run spends counts in each project that holds it (`super::line`). The file that says so lies in
//! the checkout of that run, or in the main checkout beside its worktree. So a budget of a project is
//! weighed right only where the daemon has asked the place of **each** run that may count in it, and not
//! the one of the worker alone. A daemon that starts has read its home and no checkout.
//!
//! - **What is to be asked** is each session that started, was met or was placed since the last time, as
//!   the marks of the sums name them (`super::kept`), and after a start each one that the tree holds. A
//!   run is asked once at each of its places. What its files say later is read by the scans, since the
//!   checkout is a root of the registry from then on.
//! - **When** is as the daemon begins to serve and after each scan of the files, where the list in force
//!   holds the rule of the router by then, and after the files of the place of a worker were read for its
//!   call (`super::laid`). Each is on a thread that may block, with nothing held.
//! - **One reading at a time.** A place that is asked first has its files loaded, which takes a while for
//!   some hundred of them. So a reading that finds another one at it asks none, and the call that it is for
//!   is judged by what is known until then, while a launch is refused until then (`super::launch`). Otherwise each
//!   call would begin all of them anew, and the disk would answer none. The place that it is at is known meanwhile
//!   ([`Unlearned::reads`]), so that whoever is refused again and again hears of which project it is. Where the
//!   disk has to say first where a folder leads that a hook named (`super::came`), it is asked for that in the same
//!   turn, each folder once. So a share that is away holds up one reading, and no lock of the daemon.
//! - **A command that sets a budget** waits for no place, and its answer says that one was not asked
//!   ([`Unlearned::every`]).
//! - **The runs above a launch** are asked once more at each launch into a run below them, where no file of their
//!   project was read ([`Unlearned::again`]): their folder may be there again by now, or have its file. It says
//!   whether one of them has a cap, and nobody else reads it, since a folder without a file is no root of the
//!   registry.
//! - **A place whose folder nobody knows** since the log leaves a value of the vault out of it (`super::came`) is
//!   not asked, and stays to be: the coordinator reads that the budgets may lack what was spent there. Which ones
//!   those are is known ([`Unlearned::unnamed`]), so that a launch is judged by the folder of a run above it alone.
//! - **What is left out** is a run that folded, whose place nobody knows any more. It ended a day before,
//!   so what it spent is of no day that is asked. A run on another node is left out as well: its files are
//!   there.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use hive_core::id::{NodeId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::place::Folder;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::places::Place;

use super::files::{Grounds, Stands};
use super::line::Lines;
use crate::daemon::through::JobDoor;

/// A folder that is being read, with the projects of the runs there.
type At = (Folder, BTreeSet<ProjectId>);

/// What the daemon has yet to ask (the module doc).
#[derive(Default, Debug)]
pub struct Unlearned {
    /// The sessions that may run in a place that nobody asked, or `None` for each that the tree holds.
    sessions: Option<BTreeSet<SessionId>>,
    /// The places of each run that were asked.
    asked: BTreeSet<(RunId, WorkspaceId)>,
    /// The places that a reading was to ask and whose folder nobody knew.
    unnamed: BTreeSet<WorkspaceId>,
    /// Held by the reading that asks them (the module doc).
    turn: Arc<Mutex<()>>,
    /// The folder of the place that this reading is at, with the projects of the runs there.
    at: Arc<Mutex<Option<At>>>,
}

impl Unlearned {
    /// The folder that is being read now, as the log shows it, with the projects of the runs there, or `None` where
    /// none is.
    pub fn reads(&self) -> Option<At> {
        lock(&self.at).clone()
    }

    /// The places that no reading could ask, since nobody knew their folder when the last one was at them.
    pub fn unnamed(&self) -> BTreeSet<WorkspaceId> {
        self.unnamed.clone()
    }

    /// These sessions started, were met or were placed, or `None` where it may be any.
    pub fn met(&mut self, sessions: Option<BTreeSet<SessionId>>) {
        match (sessions, &mut self.sessions) {
            (Some(more), Some(known)) => known.extend(more),
            (None, known) => *known = None,
            // Each of the tree is to be asked, and these are among them.
            (Some(_), None) => {}
        }
    }

    /// The places of `runs` are to be asked once more, whatever was asked of them before (the module doc).
    pub fn again(&mut self, runs: &BTreeSet<RunId>, tree: &Tree) {
        self.asked.retain(|(run, _)| !runs.contains(run));
        if let Some(sessions) = &mut self.sessions {
            sessions.extend(runs.iter().flat_map(|run| sessions_of(tree, *run)));
        }
    }

    /// Whether each place of `run` that is on the node `here` was asked, so that the lines know every project that
    /// holds its work. One of which the tree does not know the place yet was not.
    pub fn is_asked(&self, run: RunId, tree: &Tree, here: NodeId) -> bool {
        let mut each = sessions_of(tree, run).flat_map(|one| self.of_session(run, one, tree, here));
        each.all(|is_asked| is_asked)
    }

    /// Whether each place on the node `here` was asked in which the tree holds a run. Any other one may lie beside a
    /// file of any project.
    pub fn every(&self, tree: &Tree, here: NodeId) -> bool {
        let each = |run, session| {
            let mut each = self.of_session(run, session, tree, here);
            each.all(|is_asked| is_asked)
        };
        match &self.sessions {
            Some(sessions) => sessions.iter().all(|session| {
                let run = tree.run_and_agent(*session);
                run.is_none_or(|(run, _)| each(run, *session))
            }),
            None => {
                let mut runs = tree.runs().into_iter();
                runs.all(|run| sessions_of(tree, run.id).all(|session| each(run.id, session)))
            }
        }
    }

    /// Whether each place of `session`, one of `run`, was asked.
    fn of_session(
        &self,
        run: RunId,
        session: SessionId,
        tree: &Tree,
        here: NodeId,
    ) -> impl Iterator<Item = bool> {
        let placements = tree.placements(session).into_iter();
        placements.map(move |(_, placement)| {
            let place = tree.place(placement.workspace());
            place.is_some_and(|place| {
                place.node != here || self.asked.contains(&(run, place.workspace))
            })
        })
    }

    /// The places that are to be asked, with the runs in each, by the tree. A session whose run or
    /// whose place the tree does not know yet stays to be asked.
    fn places(&mut self, tree: &Tree, here: NodeId) -> Vec<(Place, BTreeSet<(RunId, ProjectId)>)> {
        let of_tree = || {
            let runs = tree.runs().into_iter();
            runs.flat_map(|run| sessions_of(tree, run.id)).collect()
        };
        let sessions = self.sessions.get_or_insert_with(of_tree);
        let mut places: BTreeMap<WorkspaceId, (Place, BTreeSet<(RunId, ProjectId)>)> =
            BTreeMap::new();
        let asked = &self.asked;
        sessions.retain(|session| {
            let Some((run, _)) = tree.run_and_agent(*session) else {
                return false;
            };
            let Some(run) = tree.run(run) else {
                return true;
            };
            let mut stays = false;
            for (_, placement) in tree.placements(*session) {
                let Some(place) = tree.place(placement.workspace()) else {
                    stays = true;
                    continue;
                };
                if place.node != here || asked.contains(&(run.id, place.workspace)) {
                    continue;
                }
                let of = places.entry(place.workspace);
                let (_, runs) = of.or_insert_with(|| (place, BTreeSet::new()));
                runs.insert((run.id, run.project));
                stays = true;
            }
            stays
        });
        places.into_values().collect()
    }
}

/// The sessions of the agents of a run.
fn sessions_of(tree: &Tree, run: RunId) -> impl Iterator<Item = SessionId> {
    let agents = tree.agents(run).into_iter();
    let sessions = agents.flat_map(move |node| tree.sessions(node.agent.id));
    sessions.map(|session| session.id)
}

/// The places that the sessions of a run work in or worked in, as the log shows them. One of them may stand there
/// several times.
pub fn places_of(tree: &Tree, run: RunId) -> impl Iterator<Item = Place> {
    let placements = sessions_of(tree, run).flat_map(move |session| tree.placements(session));
    placements.filter_map(move |(_, placement)| tree.place(placement.workspace()))
}

/// The places that are to be read, and where what they say goes.
pub struct Learning {
    grounds: Arc<dyn Grounds>,
    /// What knows the folders as they came.
    through: JobDoor,
    unlearned: Arc<Mutex<Unlearned>>,
    held: Arc<Mutex<Lines>>,
    turn: Arc<Mutex<()>>,
    at: Arc<Mutex<Option<At>>>,
    places: Vec<(Place, BTreeSet<(RunId, ProjectId)>)>,
}

impl Learning {
    /// What `unlearned` has yet to ask by `tree`, on the node `here`, or `None` where that is nothing. Each place
    /// is asked by its folders as `through` knows them.
    pub(crate) fn of(
        (grounds, through): (&Arc<dyn Grounds>, JobDoor),
        (unlearned, held): (&Arc<Mutex<Unlearned>>, &Arc<Mutex<Lines>>),
        tree: &Tree,
        here: NodeId,
    ) -> Option<Self> {
        let mut known = lock(unlearned);
        let places = known.places(tree, here);
        let (turn, at) = (Arc::clone(&known.turn), Arc::clone(&known.at));
        drop(known);
        (!places.is_empty()).then(|| Self {
            grounds: Arc::clone(grounds),
            through,
            unlearned: Arc::clone(unlearned),
            held: Arc::clone(held),
            turn,
            at,
            places,
        })
    }

    /// What is left to be asked once `stands` was read for `place`, which says what holds the runs there.
    /// `None` where that is nothing.
    pub fn but_for(mut self, place: Option<&Place>, stands: &Stands) -> Option<Self> {
        if let Some(at) = (self.places.iter()).position(|(of, _)| Some(of) == place) {
            let (place, runs) = self.places.remove(at);
            self.asked(&place, &runs, stands);
        }
        (!self.places.is_empty()).then_some(self)
    }

    /// Reads the files of each place, and learns which projects hold the runs there. Whether each was asked, now
    /// or before, or `None` where another reading does so now, so that whoever asks again in a while knows more.
    /// No lock of the daemon is held while a place is read.
    pub fn learns(self) -> Option<bool> {
        let _turn = match self.turn.try_lock() {
            Ok(turn) => turn,
            Err(TryLockError::Poisoned(turn)) => turn.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        let mut all = true;
        for (place, runs) in &self.places {
            // Another reading may have asked it since these were named.
            let is_asked = {
                let unlearned = lock(&self.unlearned);
                let mut runs = runs.iter();
                runs.all(|(run, _)| unlearned.asked.contains(&(*run, place.workspace)))
            };
            if is_asked {
                continue;
            }
            let projects = runs.iter().map(|(_, project)| *project).collect();
            *lock(&self.at) = Some((place.folder.clone(), projects));
            match self.through.stood(place, None) {
                Some(stood) => self.asked(place, runs, &self.grounds.stands(Some(&stood))),
                None => {
                    lock(&self.unlearned).unnamed.insert(place.workspace);
                    all = false;
                }
            }
        }
        *lock(&self.at) = None;
        Some(all)
    }

    /// Learns what `stands` for `place` says of the runs there.
    fn asked(&self, place: &Place, runs: &BTreeSet<(RunId, ProjectId)>, stands: &Stands) {
        let mut held = lock(&self.held);
        for (run, project) in runs {
            held.learn_run(*run, *project, stands);
        }
        drop(held);
        let asked = runs.iter().map(|(run, _)| (*run, place.workspace));
        let mut unlearned = lock(&self.unlearned);
        unlearned.asked.extend(asked);
        unlearned.unnamed.remove(&place.workspace);
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use hive_core::event::EventId;
    use hive_core::id::RANDOM_BYTES;

    use super::super::world::{World, at, node};
    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/learning.rs";

    /// A place was not asked before a reading asked it, also where nobody knows its folder or what it is.
    #[test]
    fn each_place_was_asked_once_a_reading_asked_it() {
        let mut world = World::new("learning-every");
        let here = node();
        let mut unlearned = Unlearned::default();
        // The log does not say yet what the place is.
        assert!(!unlearned.every(&world.tree(), here), "{RULES}");
        let recorded = serde_json::json!({
            "id": EventId::new(at(1), [78; RANDOM_BYTES]),
            "at": at(1),
            "node": here,
            "source": "hive",
            "run": null,
            "agent": null,
            "session": null,
            "turn": null,
            "actor": null,
            "kind": "workspace.recorded",
            "version": 1,
            "data": {
                "workspace": WorkspaceId::new(at(0), [7; RANDOM_BYTES]),
                "system": "linux",
                "folder": "/work/shop",
                "resolved": null,
                "source": null,
                "checkout": null,
                "repository": null,
            },
        });
        world.more.push(recorded.to_string());
        let tree = world.tree();
        assert!(!unlearned.every(&tree, here), "{RULES}");
        let elsewhere = NodeId::new(at(0), [77; RANDOM_BYTES]);
        assert!(unlearned.every(&tree, elsewhere), "{RULES}");
        let places = unlearned.places(&tree, here);
        assert!(!places.is_empty(), "a session runs somewhere");
        // The sessions that are left are known from here on, and say the same.
        assert!(!unlearned.every(&tree, here), "{RULES}");
        let folders = places.iter().map(|(place, _)| place.workspace);
        unlearned.unnamed = folders.collect();
        assert!(!unlearned.every(&tree, here), "{RULES}");
        for (place, runs) in &places {
            let runs = runs.iter().map(|(run, _)| (*run, place.workspace));
            unlearned.asked.extend(runs);
        }
        assert!(unlearned.every(&tree, here), "{RULES}");
        assert!(unlearned.places(&tree, here).is_empty(), "{RULES}");
        assert!(unlearned.every(&tree, here), "{RULES}");
    }
}
