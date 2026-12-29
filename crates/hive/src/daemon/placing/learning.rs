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
//!   ([`Unlearned::not_asked`]). A place at which nothing stood as it was asked, as on a drive that is away, gave no
//!   file either ([`Stands::is_nowhere`]). It is asked no more, and the budget of its own run says so, and that of each
//!   run below it, until something stands there as its files are read for a worker of that run ([`Unlearned::found`]).
//!   So a place at which nothing stood is looked at once more in the same reading, and so is one whose own checkout is
//!   no root, as where the main checkout alone stands: one look that failed, as at a mark beside a link of the person
//!   (`super::near`), leaves nothing there. One that failed at a project below another one of the same checkout is not
//!   seen: the run counts in the outer project then, and in the inner one only where it is filed under that or a worker of
//!   it is placed later. A place that lies on another machine by its text is looked at once, since each look at one that is
//!   away may wait for that machine. The text does not tell a share that the person mounted, nor that a look asks the
//!   machine of the person's folder, where that is another one and a link stands on the way: each of these is asked twice.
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
use hive_core::place::{Folder, Spelling, System};
use hive_registry::registry::Origin;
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
    /// Those of them at which nothing stood that says which files hold the work ([`Stands::is_nowhere`]).
    nowhere: BTreeSet<(RunId, WorkspaceId)>,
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

    /// Something stood in `place` as its files were read for a worker of `run`, and what they say was learned of that
    /// run. Of another run there nothing was, so that one stays as it is.
    pub fn found(&mut self, run: RunId, place: WorkspaceId) {
        self.nowhere.remove(&(run, place));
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
        each.all(|(_, is_asked)| is_asked)
    }

    /// A run of the tree with a place on the node `here` that was not asked, or `None` where each was. Any such place
    /// may lie beside a file of any project. Of several runs it is the first of `line`, the run of a budget and those
    /// above it, else one whose folder nobody knows or is being read, and not one that waits behind it. One of `line` is
    /// named as well where nothing stood at a place of it. Any other run is not then, since the folder of a run may be
    /// gone for good.
    pub fn not_asked(&self, tree: &Tree, here: NodeId, line: &[RunId]) -> Option<RunId> {
        let mut left = Vec::new();
        let mut add = |run, session| {
            let each = self.of_session(run, session, tree, here);
            let each = each.filter(|(_, is_asked)| !is_asked);
            left.extend(each.map(|(place, _)| (run, place)));
        };
        match &self.sessions {
            Some(sessions) => {
                for session in sessions {
                    if let Some((run, _)) = tree.run_and_agent(*session) {
                        add(run, *session);
                    }
                }
            }
            None => {
                for run in tree.runs() {
                    sessions_of(tree, run.id).for_each(|session| add(run.id, session));
                }
            }
        }
        let read = self.reads().map(|(folder, _)| folder);
        let is_silent = |id: WorkspaceId| {
            let place = tree.place(id).filter(|_| !self.unnamed.contains(&id));
            place.is_none_or(|place| Some(place.folder) == read)
        };
        let is_left = |one: &RunId| {
            let mut runs = left.iter().chain(&self.nowhere).map(|(run, _)| run);
            tree.run(*one).is_some() && runs.any(|run| run == one)
        };
        line.iter().copied().find(is_left).or_else(|| {
            let named = left.iter().find(|(_, place)| is_silent(*place));
            named.or(left.first()).map(|(run, _)| *run)
        })
    }

    /// Whether each place of `session`, one of `run`, was asked.
    fn of_session(
        &self,
        run: RunId,
        session: SessionId,
        tree: &Tree,
        here: NodeId,
    ) -> impl Iterator<Item = (WorkspaceId, bool)> {
        let placements = tree.placements(session).into_iter();
        placements.map(move |(_, placement)| {
            let id = placement.workspace();
            let is_asked = tree.place(id).is_some_and(|place| {
                place.node != here || self.asked.contains(&(run, place.workspace))
            });
            (id, is_asked)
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
                Some(stood) => {
                    let mut stands = self.grounds.stands(Some(&stood));
                    if is_looked_at_again(&stood, &stands) {
                        stands = self.grounds.stands(Some(&stood));
                    }
                    self.asked(place, runs, &stands);
                }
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
        for one in asked {
            unlearned.asked.insert(one);
            if stands.is_nowhere {
                unlearned.nowhere.insert(one);
            } else {
                unlearned.nowhere.remove(&one);
            }
        }
        unlearned.unnamed.remove(&place.workspace);
    }
}

/// Whether `place` is looked at once more where the first look says `stands` (the module doc).
fn is_looked_at_again(place: &Place, stands: &Stands) -> bool {
    let is_root = |own: &Origin| match own {
        Origin::Root(own) => stands.snapshot.roots().contains(own),
        _ => true,
    };
    let is_missed = stands.is_nowhere || !stands.own.as_ref().is_none_or(is_root);
    let system = System::here();
    let here = Folder::new(".").map(|here| Spelling::of(system, &here));
    let is_here = |one: &Folder| {
        let one = Spelling::of(system, one);
        here.as_ref().is_ok_and(|here| !one.is_elsewhere(here))
    };
    let folders = [
        Some(&place.folder),
        place.checkout.as_ref(),
        place.repository.as_ref(),
    ];
    is_missed && folders.into_iter().flatten().all(is_here)
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use hive_core::event::{Data, Event, EventFields, EventId, Source, agent, session};
    use hive_core::id::RANDOM_BYTES;
    use hive_core::spine::Hosting;

    use hive_registry::file::Root;
    use hive_registry::registry::Snapshot;

    use super::super::door::testing::by_the_files;
    use super::super::world::{World, agent_id, at, node, run_id, session_id};
    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/learning.rs";

    fn workspace(n: u8) -> WorkspaceId {
        WorkspaceId::new(at(0), [n; RANDOM_BYTES])
    }

    /// The text by which the log says that the place `n` is `folder`.
    fn recorded(n: u8, folder: &str) -> String {
        let recorded = serde_json::json!({
            "id": EventId::new(at(1), [70 + n; RANDOM_BYTES]),
            "at": at(1),
            "node": node(),
            "source": "hive",
            "run": null,
            "agent": null,
            "session": null,
            "turn": null,
            "actor": null,
            "kind": "workspace.recorded",
            "version": 1,
            "data": {
                "workspace": workspace(n),
                "system": "linux",
                "folder": folder,
                "resolved": null,
                "source": null,
                "checkout": null,
                "repository": null,
            },
        });
        recorded.to_string()
    }

    /// The texts of a session of the run 13 in the place 8. The one of the run 12 is in the place 7.
    fn beside() -> Vec<String> {
        let fields = |n: u8, session, data: Data| EventFields {
            id: EventId::new(at(7), [n; RANDOM_BYTES]),
            at: at(7),
            node: node(),
            source: Source::Hook,
            run: Some(run_id(13)),
            agent: Some(agent_id(22)),
            session,
            turn: None,
            actor: None,
            data,
        };
        let of_agent = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: "beside".parse().expect("a name of an agent"),
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        let of_session = session::Started {
            harness: "claude-code".parse().expect("a harness"),
            workspace: workspace(8),
            harness_id: None,
        };
        let events = [
            fields(121, None, Data::AgentStarted(of_agent)),
            fields(122, Some(session_id(32)), Data::SessionStarted(of_session)),
        ];
        let texts = events.map(|fields| {
            let event = Event::new(fields).expect("an event of a test");
            serde_json::to_string(&event).expect("an event is JSON")
        });
        texts.into()
    }

    /// Each look at a place on a machine that is away may wait for it, so such a place is looked at once.
    #[test]
    fn a_place_is_looked_at_again_on_this_node_alone() {
        let (here, away) = if cfg!(windows) {
            (r"C:\work\shop", r"\\cedar\work\shop")
        } else {
            ("/work/shop", "/net/cedar/shop")
        };
        let of = |folder: &str| Folder::new(folder.to_owned()).expect("a folder");
        let snapshot = Arc::<Snapshot>::default();
        let no_root = Origin::Root(Root::Repository(here.into()));
        for (own, is_nowhere, is_missed) in [
            (None, false, false),
            (None, true, true),
            (Some(no_root), false, true),
        ] {
            let stands = Stands {
                door: by_the_files(&snapshot),
                snapshot: Arc::clone(&snapshot),
                own,
                roots: Vec::new(),
                mains: Vec::new(),
                alone: false,
                is_nowhere,
            };
            for (folder, checkout, repository, is_here) in [
                (here, here, here, true),
                (away, here, here, false),
                (here, away, here, false),
                (here, here, away, false),
            ] {
                let place = Place {
                    node: node(),
                    key: folder.to_owned(),
                    workspace: workspace(1),
                    folder: of(folder),
                    resolved: true,
                    checkout: Some(of(checkout)),
                    repository: Some(of(repository)),
                };
                let looks = is_looked_at_again(&place, &stands);
                assert_eq!(
                    looks,
                    is_missed && is_here,
                    "{place:?}, {is_nowhere}: {RULES}"
                );
            }
        }
    }

    /// Of two runs that were not asked the one is named whose folder nobody knows, by the log or as the last reading was
    /// at it, and not the one that only waits. The run of the budget goes before both.
    #[test]
    fn a_run_whose_folder_nobody_knows_is_named_before_one_that_waits() {
        for (silent, waits) in [((12, 7), (13, 8)), ((13, 8), (12, 7))] {
            let mut world = World::new("learning-silent");
            world.more = beside();
            world.more.push(recorded(waits.1, "/work/waits"));
            let mut unlearned = Unlearned::default();
            let named = |unlearned: &Unlearned, world: &World, own: Option<u8>| {
                let own: Vec<_> = own.map(run_id).into_iter().collect();
                unlearned.not_asked(&world.tree(), node(), &own)
            };
            let own = Some(run_id(waits.0));
            let first = Some(run_id(silent.0));
            assert_eq!(named(&unlearned, &world, None), first, "{RULES}");
            assert_eq!(named(&unlearned, &world, Some(waits.0)), own, "{RULES}");
            world.more.push(recorded(silent.1, "/work/silent"));
            unlearned.unnamed = BTreeSet::from([workspace(silent.1)]);
            assert_eq!(named(&unlearned, &world, None), first, "{RULES}");
            assert_eq!(named(&unlearned, &world, Some(waits.0)), own, "{RULES}");
        }
    }

    /// Where nothing stood at the folders of runs, the budget of a run names itself or the nearest one above it, and
    /// never one that the tree holds no more.
    #[test]
    fn the_nearest_run_above_at_whose_folder_nothing_stood_is_named() {
        let mut world = World::new("learning-above");
        world.more = beside();
        let tree = world.tree();
        let [top, lead, below, folded] = [11, 12, 13, 99].map(run_id);
        assert!(tree.run(folded).is_none(), "the tree does not hold it");
        let line = [below, lead, top];
        for (nowhere, named) in [
            (vec![top], Some(top)),
            (vec![top, lead], Some(lead)),
            (vec![top, lead, below], Some(below)),
            (vec![folded], None),
        ] {
            let unlearned = Unlearned {
                sessions: Some(BTreeSet::new()),
                nowhere: nowhere.iter().map(|run| (*run, workspace(6))).collect(),
                ..Unlearned::default()
            };
            assert_eq!(unlearned.not_asked(&tree, node(), &line), named, "{RULES}");
            let of_folded = unlearned.not_asked(&tree, node(), &[folded]);
            assert_eq!(of_folded, None, "{RULES}");
        }
    }

    /// A place was not asked before a reading asked it, also where nobody knows its folder or what it is.
    #[test]
    fn each_place_was_asked_once_a_reading_asked_it() {
        let mut world = World::new("learning-every");
        let here = node();
        let mut unlearned = Unlearned::default();
        // The log does not say yet what the place is.
        assert!(
            unlearned.not_asked(&world.tree(), here, &[]).is_some(),
            "{RULES}"
        );
        world.more.push(recorded(7, "/work/shop"));
        let tree = world.tree();
        assert!(unlearned.not_asked(&tree, here, &[]).is_some(), "{RULES}");
        let elsewhere = NodeId::new(at(0), [77; RANDOM_BYTES]);
        assert!(
            unlearned.not_asked(&tree, elsewhere, &[]).is_none(),
            "{RULES}"
        );
        let places = unlearned.places(&tree, here);
        assert!(!places.is_empty(), "a session runs somewhere");
        // The sessions that are left are known from here on, and say the same.
        assert!(unlearned.not_asked(&tree, here, &[]).is_some(), "{RULES}");
        let folders = places.iter().map(|(place, _)| place.workspace);
        unlearned.unnamed = folders.collect();
        assert!(unlearned.not_asked(&tree, here, &[]).is_some(), "{RULES}");
        for (place, runs) in &places {
            let runs = runs.iter().map(|(run, _)| (*run, place.workspace));
            unlearned.asked.extend(runs);
        }
        assert!(unlearned.not_asked(&tree, here, &[]).is_none(), "{RULES}");
        assert!(unlearned.places(&tree, here).is_empty(), "{RULES}");
        assert!(unlearned.not_asked(&tree, here, &[]).is_none(), "{RULES}");
    }
}
