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
//! - **A place that gives no answer** holds up its reading for two seconds, and the ones behind it are asked then
//!   ([`InTime`]). It is being read until it answers, on a thread of its own, and no other reading asks it meanwhile.
//!   So a launch that waits for the places waits for it, and hears whose it is, and nothing else does.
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
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use hive_core::id::{NodeId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::place::Folder;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::places::Place;

use super::files::{Grounds, Stands};
use super::line::Lines;
use crate::daemon::in_time::InTime;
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
    /// The folders that gave no answer in time, each with the projects of the runs there.
    silent: Vec<At>,
    /// How a place is asked, so that one without an answer holds up no other.
    asks: InTime,
    /// Held by the reading that asks them (the module doc).
    turn: Arc<Mutex<()>>,
    /// The folder of the place that this reading is at, with the projects of the runs there.
    at: Arc<Mutex<Option<At>>>,
}

impl Unlearned {
    /// The folder that is being read now, as the log shows it, with the projects of the runs there, or `None` where
    /// none is. One that gave no answer in time is being read until it gives one.
    pub fn reads(&self) -> Option<At> {
        let mut silent = self.silent.iter();
        let silent = silent.find(|(folder, _)| self.asks.is_silent(path_of(folder)));
        lock(&self.at).clone().or_else(|| silent.cloned())
    }

    /// Asks each place by `asks`.
    #[cfg(test)]
    pub fn asking(&mut self, asks: InTime) {
        self.asks = asks;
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
    asks: InTime,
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
        let asks = known.asks.clone();
        drop(known);
        (!places.is_empty()).then(|| Self {
            grounds: Arc::clone(grounds),
            through,
            unlearned: Arc::clone(unlearned),
            held: Arc::clone(held),
            turn,
            at,
            asks,
            places,
        })
    }

    /// What is left to be asked once `stands` was read for `place`, which says what holds the runs there.
    /// `None` where that is nothing.
    pub fn but_for(mut self, place: Option<&Place>, stands: &Stands) -> Option<Self> {
        if let Some(at) = (self.places.iter()).position(|(of, _)| Some(of) == place) {
            let (place, runs) = self.places.remove(at);
            self.learns_into().asked(&place, &runs, stands);
        }
        (!self.places.is_empty()).then_some(self)
    }

    /// Reads the files of each place, and learns which projects hold the runs there. Whether each was asked, now
    /// or before, or `None` where one is still being read, by another reading or since it gave no answer in time, so
    /// that whoever asks again in a while knows more. No lock of the daemon is held while a place is read.
    pub fn learns(self) -> Option<bool> {
        let _turn = match self.turn.try_lock() {
            Ok(turn) => turn,
            Err(TryLockError::Poisoned(turn)) => turn.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        let (mut all, mut is_read) = (true, true);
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
            let path = path_of(&place.folder);
            if self.asks.is_silent(path) {
                is_read = false;
                continue;
            }
            let projects = runs.iter().map(|(_, project)| *project).collect();
            let at = (place.folder.clone(), projects);
            *lock(&self.at) = Some(at.clone());
            let one = One {
                grounds: Arc::clone(&self.grounds),
                through: self.through.clone(),
                learns: self.learns_into(),
                place: place.clone(),
                runs: runs.clone(),
            };
            match self.asks.ask((path, path), |_| true, move || one.reads()) {
                Some(is_named) => all &= is_named,
                None => {
                    is_read = false;
                    let silent = &mut lock(&self.unlearned).silent;
                    silent.retain(|(folder, _)| *folder != at.0);
                    silent.push(at);
                }
            }
        }
        *lock(&self.at) = None;
        is_read.then_some(all)
    }

    fn learns_into(&self) -> Learns {
        Learns {
            unlearned: Arc::clone(&self.unlearned),
            held: Arc::clone(&self.held),
        }
    }
}

/// A place that is read on a thread of its own, which goes on where nobody waits for it any more.
struct One {
    grounds: Arc<dyn Grounds>,
    through: JobDoor,
    learns: Learns,
    place: Place,
    runs: BTreeSet<(RunId, ProjectId)>,
}

impl One {
    /// Reads the files of the place and learns what they say. Whether anybody knew its folder.
    fn reads(self) -> bool {
        let stood = self.through.stood(&self.place, None);
        match &stood {
            Some(stood) => {
                let stands = self.grounds.stands(Some(stood));
                self.learns.asked(&self.place, &self.runs, &stands);
            }
            None => {
                let mut unlearned = lock(&self.learns.unlearned);
                unlearned.unnamed.insert(self.place.workspace);
            }
        }
        stood.is_some()
    }
}

/// Where what the places say goes.
struct Learns {
    unlearned: Arc<Mutex<Unlearned>>,
    held: Arc<Mutex<Lines>>,
}

impl Learns {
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

/// The path of a folder as the log shows it, by which a place that gives no answer is known.
fn path_of(folder: &Folder) -> &Path {
    Path::new(folder.as_str())
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}
