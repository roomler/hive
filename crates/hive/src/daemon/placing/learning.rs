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
//!   is judged by what is known until then. Otherwise each call would begin all of them anew, and the disk
//!   would answer none.
//! - **A place whose folder nobody knows** since the log leaves a value of the vault out of it (`super::came`) is
//!   not asked, and stays to be: the coordinator reads that the budgets may lack what was spent there.
//! - **What is left out** is a run that folded, whose place nobody knows any more. It ended a day before,
//!   so what it spent is of no day that is asked. A run on another node is left out as well: its files are
//!   there.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use hive_core::id::{NodeId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::places::Place;

use super::files::{Grounds, Stands};
use super::line::Lines;
use crate::daemon::through::JobDoor;

/// What the daemon has yet to ask (the module doc).
#[derive(Default, Debug)]
pub struct Unlearned {
    /// The sessions that may run in a place that nobody asked, or `None` for each that the tree holds.
    sessions: Option<BTreeSet<SessionId>>,
    /// The places of each run that were asked.
    asked: BTreeSet<(RunId, WorkspaceId)>,
    /// Held by the reading that asks them (the module doc).
    turn: Arc<Mutex<()>>,
}

impl Unlearned {
    /// These sessions started, were met or were placed, or `None` where it may be any.
    pub fn met(&mut self, sessions: Option<BTreeSet<SessionId>>) {
        match (sessions, &mut self.sessions) {
            (Some(more), Some(known)) => known.extend(more),
            (None, known) => *known = None,
            // Each of the tree is to be asked, and these are among them.
            (Some(_), None) => {}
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
        let places = lock(unlearned).places(tree, here);
        (!places.is_empty()).then(|| Self {
            grounds: Arc::clone(grounds),
            through,
            unlearned: Arc::clone(unlearned),
            held: Arc::clone(held),
            turn: Arc::clone(&lock(unlearned).turn),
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

    /// Reads the files of each place, and learns which projects hold the runs there, unless another reading
    /// does so now. Whether each was asked, now or before. No lock of the daemon is held while a place is read.
    pub fn learns(self) -> bool {
        let _turn = match self.turn.try_lock() {
            Ok(turn) => turn,
            Err(TryLockError::Poisoned(turn)) => turn.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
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
            match self.through.stood(place, None) {
                Some(stood) => self.asked(place, runs, &self.grounds.stands(Some(&stood))),
                None => all = false,
            }
        }
        all
    }

    /// Learns what `stands` for `place` says of the runs there.
    fn asked(&self, place: &Place, runs: &BTreeSet<(RunId, ProjectId)>, stands: &Stands) {
        let mut held = lock(&self.held);
        for (run, project) in runs {
            held.learn_run(*run, *project, stands);
        }
        drop(held);
        let asked = runs.iter().map(|(run, _)| (*run, place.workspace));
        lock(&self.unlearned).asked.extend(asked);
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}
