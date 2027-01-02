//! What the job of a hook does for the enforcement of the router: it lays the facts of a worker that
//! a session is about to spawn on the desk that the rule of the router asks, takes what is held for it
//! in the same job, and writes what the log says of it (`crate::daemon::placing`).
//!
//! - **Before the list is asked** the facts are read ([`Spawned::open`]): the tree and the budgets of
//!   the commands as the writer sees them, and what was spent from the projections of the hub, by
//!   which every view of cost answers. Where the list in force does not hold the rule of the router
//!   nothing of this is read.
//! - **What the worker starts on** is looked for where a rule of the file reads it, with the router and
//!   without it, and stands in the ask that the list is given ([`Ask::starts_on`]). Where nobody knows
//!   it, such a rule reads the call alone, and the daemon says so of a call that goes on.
//! - **The files of the place** were read before the hub took the hook (`placing/laid.rs`), and those of
//!   the place of every run that the daemon had not asked yet (`placing/learning.rs`). The job takes what
//!   they say, and reads none by itself: it is on the thread that writes the log.
//! - **What was spent** is kept as sums, which the hub brings up to its projections with each batch
//!   ([`Placing::keep_up`]). The job sums the lines of cost only where the sums lack a part.
//! - **While an event of the log is lost** that may have been a stop or a limit, the person is asked about the call
//!   after the list, where the session has no yes to that yet ([`Spawned::asks_the_person`], `placing/lost.rs`).
//! - **After the list answered** the desk is closed ([`Spawned::close`]), and a refusal of a budget is
//!   written in the batch of the input.
//! - **Where the list gave no answer in time** and is asked again (`ruled.rs`, A call that starts workers), the
//!   desk drops the facts, and the job of the next ask lays those of then ([`Spawned::leaves`]).
//! - **A call that no rule was asked about** may go on as well: no time was left for the list, or its shim
//!   had answered it, and it came from the spool. Its facts are laid once the answer stands, and the desk
//!   is closed on them, so that the next call finds what its worker is about to spend. A call that was
//!   refused so holds nothing, and neither does a hook of the spool that is older than a hold may be
//!   ([`step::holds_from`]). One that comes after the result of its call holds for the worker that the result named
//!   (`placing/desk.rs`).
//! - **What the shim did** stands, also where the daemon took the hook and its answer reached nobody. The
//!   hook that such a shim leaves in the spool lays the facts of a call that went on and has no hold, since the
//!   daemon refused it, and gives back what is held for one that the shim refused
//!   ([`Spawned::refused_by_its_shim`]). A `budget.refused` that the daemon wrote then stays in the log beside
//!   the decision that says that the call went on.
//! - **The result of the call** names the worker, and its decision is written in the batch of that
//!   result ([`Spawned::results`]). A call that ended with no worker gives back what is held for it. What is
//!   held for one that the end of its turn left open is laid aside until its hook or its result comes
//!   (`placing/desk.rs`).
//! - **A budget that is reached** raises an item of the inbox in the same job, be it that of a hook or of a launch,
//!   where the installation's setting steer is on ([`Spawned::items`], `inbox.rs`). The log says once of a budget and
//!   its day that it is reached, so whichever comes first raises the one item.
//! - **A job that is not kept** takes its steps back ([`Spawned::settle`]), so that its input finds the
//!   desk as it stood when it comes again.
//!
//! **A launch** is placed in the job of its command ([`Spawned::launch`]), over the same facts and the same desk,
//! at every level: nobody else says on which model it starts, so it is placed in shadow too. What is held for
//! it is given back where the job refuses the launch after all ([`Spawned::refuses`]). A session that was
//! launched and whose start no hook reported yet is not over, unless its launch wrote its end
//! ([`Spawned::is_over`]). Of a job that is not kept nobody knows whether the log has its launch, since a commit may
//! end in an error once it is written, and the session is started then. So what is held for it stays until the
//! next ask, which reads the log and lets it go where that has no such launch.
//!
//! An input that the hub took before writes none of this, since its first take did, and the desk keeps
//! what it held for it. The second of the two hooks of one firing writes what the first could not
//! (`twins.rs`): the first may come before the hub knows that Hive launched the session, and is then
//! asked nothing.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::sync::atomic::AtomicUsize;
use std::sync::{MutexGuard, PoisonError};

use hive_adapter::HarnessVersion;
use hive_api::contract::query::Day;
use hive_api::server::read::Unmade;
use hive_claude::adapter::harness;
use hive_claude::versions::worker;
use hive_core::account::Account;
use hive_core::event::ReadEvent;
use hive_core::event::budget::BoundPlace;
use hive_core::event::placement::{Decided as Placed, Level};
use hive_core::id::{AgentId, ExternalId, ProjectId, RunId, SessionId};
use hive_core::name::RuleName;
use hive_core::placement::{AccountRef, AccountSource};
use hive_orch::inbox::record::Inbox;
use hive_router::accounts::Item;
use hive_router::enforce::account_of;
use hive_rules::contract::{Ask, Go, Point, StartsOn};
use hive_rules::list::asker::Asked;
use hive_rules::list::record;
use hive_store::contract::{Blobs, Entry, Scope};
use hive_store::projections::cost::day::Zone;
use hive_store::projections::tree::places::Place;

use super::ordered::looked;
use super::turn::Apart;
use super::{
    Adapter, Arc, Clock, Cost, Data, Diagnostics, Entropy, Event, FoldedRead, Followers, Mark,
    Mutex, Named, NodeId, Project, Projected, Reader, Rows, Tested, Timestamp, Tree, Views, World,
    lock, one_of, projected, standing_tree,
};
use crate::accounts::known::Known;
use crate::accounts::launch::{OfOrder, Unread};
use crate::daemon::inbox::{self as items, Unwritten};
use crate::daemon::placing::budgets::Told;
use crate::daemon::placing::came::Came;
use crate::daemon::placing::desk::{Back, Desk, Ends, Went};
use crate::daemon::placing::files::{Grounds, Stands};
use crate::daemon::placing::item;
use crate::daemon::placing::kept::{Keeper, Moved};
use crate::daemon::placing::laid::{Laid, Said};
use crate::daemon::placing::launch::{
    self, Became, Kind, NOT_HELD, NOT_KNOWN, PASSED_OVER, ToPlace, unjudged, without_rules,
};
use crate::daemon::placing::learning::{Learning, Unlearned};
use crate::daemon::placing::line::Lines;
use crate::daemon::placing::lost::{Waits, allowed};
use crate::daemon::placing::runs::Runs;
use crate::daemon::placing::step::{self, EndedBy, Stood, Unplaced, Untested};
use crate::daemon::placing::types::Types;
use crate::daemon::placing::uncounted;
use crate::daemon::placing::worker::{Around, NoFacts, facts, of_agent, starts_on};
use crate::daemon::router::Routing;
use crate::daemon::ruled::NotReached;
#[cfg(test)]
use crate::daemon::sources::Hand;
use crate::daemon::through::JobDoor;
use crate::enforce::launch::{Left, NoLaunch, not_known};
use crate::enforce::worker::Record;
use crate::enforce::{Becomes, Spawn, lost, spawned};
use crate::rules::daemon::Rules;
use crate::rules::hook::{Decided, NotRecorded};

/// What became of a launch, by the order of the accounts as well: where no account of the list takes it, the refusal
/// says so of each account, in the place of that of the router, which knows no rule of the order. Behind it stand the files
/// that keep an account from the project, as the router names them. Beside it stands what the order asks the person. So it is where the budget of an account refuses the launch, since a budget is no yes to
/// another subscription: the words of that refusal stay, and behind them stands what the order holds back. A launch that
/// the budget of a run or a project refuses, or the files of its project, asks nothing.
fn by_the_order<T>(
    placed: Result<T, (Kind, NoLaunch)>,
    facts: Option<&launch::Facts>,
    order: &OfOrder,
    now: Timestamp,
) -> (Result<T, (Kind, NoLaunch)>, Option<Item>) {
    let is_of_another = |(kind, no): &(Kind, NoLaunch)| match kind {
        Kind::Router => false,
        Kind::Budget => !no
            .record
            .as_ref()
            .is_some_and(|refusal| matches!(refusal.bound.place, BoundPlace::Account { .. })),
        _ => true,
    };
    let Some(facts) = facts.filter(|_| !placed.as_ref().err().is_some_and(is_of_another)) else {
        return (placed, None);
    };
    let of_budget = matches!(&placed, Err((Kind::Budget, _)));
    let says = facts.by_the_accounts(|allowed| {
        let refuses = if of_budget {
            order.held_by_a_budget(now, allowed)
        } else {
            order.refuses(now, allowed)
        };
        (refuses, order.asks(now, allowed))
    });
    let Some((refuses, asks)) = says else {
        return (placed, None);
    };
    let placed = match (placed, refuses) {
        (Err((kind, no)), Some(held)) if of_budget => {
            let words = format!("{} {held}", no.words);
            Err((kind, NoLaunch { words, ..no }))
        }
        (Err((kind, no)), Some(words)) => {
            let words = format!("{words}{}", facts.of_the_lists());
            Err((kind, NoLaunch { words, ..no }))
        }
        (Err(no), None) => return (Err(no), None),
        (placed, _) => placed,
    };
    (
        placed,
        asks.map(|question| question.item(&|account| order.name(account))),
    )
}

/// What the hub keeps for the enforcement of the router.
#[derive(Clone)]
pub(super) struct Placing {
    /// The desk that the rule of the router asks.
    pub(super) desk: Arc<Desk>,
    /// The definition files of a place.
    pub(super) grounds: Arc<dyn Grounds>,
    /// What the daemon said of the workers that it placed nowhere, and when.
    pub(super) unplaced: Arc<Mutex<Unplaced>>,
    /// The sessions whose workers nothing holds, since Hive was not tested with their version.
    pub(super) untested: Arc<Mutex<Untested>>,
    /// Which projects hold the work of a run, as the daemon learned them since it started.
    pub(super) held: Arc<Mutex<Lines>>,
    /// The runs whose place the daemon has yet to ask for the projects that hold them.
    pub(super) unlearned: Arc<Mutex<Unlearned>>,
    /// The sums of what was spent. Its lock is taken under that of the projections.
    pub(super) sums: Arc<Mutex<Keeper>>,
    /// The folders that hold a value of the vault, as they came. It is asked where the writer waits.
    pub(super) came: Arc<Came>,
    /// How many readings ahead are under way.
    pub(super) under_way: Arc<AtomicUsize>,
    /// What ends the wait for a reading ahead of a test in the place of the time.
    #[cfg(test)]
    pub(super) hand: Option<Hand>,
}

impl Placing {
    /// Brings the sums up to `followers`, which `state` reads, or forgets them where that is `None`, as
    /// where the list in force does not hold the rule of the router. Says where they do not read. The places
    /// of the sessions that started since on the node `here` are told to the grounds in either case.
    pub(super) fn keep_up(
        &self,
        followers: &Followers,
        here: NodeId,
        state: Option<&Projected<'_>>,
    ) -> Option<String> {
        let moved = one_of::<Moved>(followers);
        let tree = one_of::<Tree>(followers);
        let begun = moved.begun().into_iter();
        for place in begun.filter_map(|session| place_of(tree, session, here)) {
            if let Some(stood) = self.came.place(&place) {
                self.grounds.met(&stood);
            }
        }
        lock(&self.unlearned).met(moved.sessions());
        let reached = followers.at();
        let Some(state) = state.filter(|_| reached.is_some()) else {
            lock(&self.sums).forget();
            moved.forget();
            return None;
        };
        let runs = Runs {
            tree: one_of(followers),
            told: one_of(followers),
        };
        let kept = lock(&self.sums).bring_up(moved, reached, state, runs);
        kept.err()
            .and_then(|_| lock(&self.unplaced).of_no_sums(state.at))
    }

    /// Which projects hold the work of a run by the trees and the files that the daemon holds now, which `stands` gives, as
    /// the judgement of a worker learns them. `world` holds the trees that it had so far, and `projects` is the hub's own.
    pub(super) fn lines(
        &self,
        world: &World,
        projects: &[Project],
        stands: &Stands,
    ) -> MutexGuard<'_, Lines> {
        // Not by [`lock`], whose guard is of the hub module alone: the judgement of a worker names this one by its type
        // (`placing/setting.rs`). So the check of the order does not see it (`order.rs`). Under it that waits for none of
        // the order.
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let trees = world.projects.iter().map(|(_, tree)| tree.as_slice());
        if trees.len() == 0 {
            held.learn(core::iter::once(projects), stands);
        } else {
            held.learn(trees, stands);
        }
        held
    }

    /// The runs above `run` by `followers` of whose projects no file was read, whose places the next reading asks
    /// once more (`placing/learning.rs`), so that what a file there says holds a launch into `run`.
    pub(super) fn unread_above(&self, run: RunId, followers: &Followers) -> BTreeSet<RunId> {
        let runs = Runs {
            tree: one_of(followers),
            told: one_of(followers),
        };
        let mut above: BTreeSet<RunId> = runs.line(run).into_iter().skip(1).collect();
        {
            let held = lock(&self.held);
            let is_unread = |run| runs.started(run).is_some_and(|of| !held.gives(of.project));
            above.retain(|run| is_unread(*run));
        }
        lock(&self.unlearned).again(&above, runs.tree);
        above
    }

    /// The places that are to be read before a budget is weighed, by `tree`, on the node `here`, by their folders
    /// as `through` knows them.
    pub(super) fn learning(&self, through: JobDoor, tree: &Tree, here: NodeId) -> Option<Learning> {
        let grounds = (&self.grounds, through);
        Learning::of(grounds, (&self.unlearned, &self.held), tree, here)
    }
}

/// The place that `session` runs in, by its last placement, where it is on the node `here`. Its folders are those
/// that the log shows, and the disk is asked by them as they came (`placing/came.rs`).
pub(super) fn place_of(tree: &Tree, session: SessionId, here: NodeId) -> Option<Place> {
    let (_, placement) = tree.placements(session).pop()?;
    let place = tree.place(placement.workspace())?;
    (place.node == here).then_some(place)
}

/// What brings the sums of what was spent up to the projections, taken from the hub. Whoever has the
/// projections take the log does it in the same hold of them, with the hub free or under its lock
/// (`hub/follow.rs`). Were they let go between the two, a fold could take a session out of them that the
/// sums have yet to place.
pub(super) struct Sums {
    pub(super) placing: Placing,
    /// Whether the list in force holds the rule of the router. Nobody keeps the sums where it does not.
    pub(super) asked: bool,
    /// The world of the hub.
    pub(super) world: Arc<World>,
    /// The node of the home.
    pub(super) here: NodeId,
    /// The rows of what folded, with their mark, where the hub reads any.
    pub(super) rows: Option<(Arc<dyn FoldedRead + Send + Sync>, Mark)>,
    /// The clock.
    pub(super) clock: Arc<dyn Clock>,
    /// The writer of diagnostics.
    pub(super) diagnostics: Diagnostics,
}

impl Sums {
    /// Brings them up to `followers`, the projections of the hub, by its log on `log`.
    pub(super) fn keep_up(&self, followers: &Followers, log: &dyn Reader) {
        let named = Named::default();
        let state = self.asked.then(|| Projected {
            rows: self.rows.as_ref().map(|(folds, mark)| Rows {
                folds: folds.as_ref(),
                mark: *mark,
                log,
                named: &named,
            }),
            // The lines of cost name the projects of the log and read no list of them.
            ..projected(
                followers,
                &[],
                &self.world,
                self.here,
                self.clock.now(),
                &Unmade,
            )
        });
        if let Some(line) = self.placing.keep_up(followers, self.here, state.as_ref()) {
            self.diagnostics.say(line);
        }
    }
}

/// What a job takes along from the hub.
pub(super) struct Taken {
    /// The projections of the hub.
    pub(super) followers: Apart,
    /// The world of the hub.
    pub(super) world: Arc<World>,
    /// The projects of a hub whose world has no tree.
    pub(super) projects: Vec<Project>,
    /// The adapters.
    pub(super) adapters: Vec<Arc<dyn Adapter>>,
    /// The node of the home.
    pub(super) here: NodeId,
    /// The rows of what folded, with their mark, where the hub reads any.
    pub(super) rows: Option<(Arc<dyn FoldedRead + Send + Sync>, Mark)>,
    /// A reader of the log apart of the hub.
    pub(super) log: Arc<dyn Reader + Send + Sync>,
    /// The clock.
    pub(super) clock: Arc<dyn Clock>,
    /// The writer of diagnostics.
    pub(super) diagnostics: Diagnostics,
    /// The door of the job. The rules are asked about the call as it came, so what is said of a worker passes it.
    pub(super) through: JobDoor,
    /// The person's rules for using their accounts, and what the accounts file says of a launch.
    pub(super) routing: Arc<Routing>,
}

impl Taken {
    /// The project tree that stands.
    fn projects(&self) -> &[Project] {
        standing_tree(&self.world, &self.projects)
    }
}

/// The enforcement of the router in the job of one hook (the module doc).
pub(super) struct Spawned {
    placing: Placing,
    taken: Taken,
    /// What takes the steps of this job back, in their order.
    steps: Arc<Mutex<Vec<Back>>>,
    /// Whether this job laid facts on the desk, so that it closes no ask of another.
    laid: Cell<bool>,
    /// Why the router is not asked of the call, which the daemon says once it knows what became of it.
    nowhere: Cell<Option<&'static str>>,
    /// The rules of the file that read what the worker starts on, where nobody knew it.
    unknown: Cell<Vec<RuleName>>,
    /// The events of this job that say that a budget was reached, each with what of it is an estimate.
    reached: RefCell<Vec<(Event, Option<item::Estimated>)>>,
    /// The call about which this job asks the person since these events of the log are lost, with its session.
    asks: Cell<Option<(SessionId, ExternalId, Waits)>>,
}

impl Spawned {
    pub(super) fn new(placing: Placing, taken: Taken) -> Self {
        Self {
            placing,
            taken,
            steps: Arc::default(),
            laid: Cell::new(false),
            nowhere: Cell::new(None),
            unknown: Cell::default(),
            reached: RefCell::default(),
            asks: Cell::default(),
        }
    }

    /// What the settling of the job of a hook does: where the job is not kept its steps are taken back. The job of
    /// a command, which may launch, settles nothing (the module doc).
    pub(super) fn settle(&self) -> impl FnOnce(bool) + Send + 'static {
        let (desk, steps) = (Arc::clone(&self.placing.desk), Arc::clone(&self.steps));
        move |kept| {
            let steps = std::mem::take(&mut *lock(&steps));
            if !kept {
                desk.take_back(steps);
            }
        }
    }

    fn say(&self, line: Option<String>) {
        if let Some(line) = line {
            self.taken.diagnostics.say(self.taken.through.line(line));
        }
    }

    /// Says of the session of `observed` that nothing holds its workers, where the list in force holds the
    /// router, since `version` of its harness is one that Hive was not tested with.
    pub(super) fn untested(
        &self,
        rules: &Rules,
        (harness, version): (&str, &HarnessVersion),
        observed: &[Event],
    ) {
        let mut untested = lock(&self.placing.untested);
        for event in observed {
            let Some(session) = event.session else {
                continue;
            };
            if matches!(event.data, Data::SessionEnded(_)) {
                untested.gone(session);
            } else if step::holds(&rules.asker().in_force()) {
                self.say(untested.met(session, harness, version));
            }
        }
    }

    /// The session of `observed` runs in a version that Hive was tested with, so its workers are held, also where
    /// it ran in another one before and no hook said the end of that.
    pub(super) fn tested(&self, observed: &[Event]) {
        let mut untested = lock(&self.placing.untested);
        for session in observed.iter().filter_map(|event| event.session) {
            untested.gone(session);
        }
    }

    /// The level at which the router asks about `ask` in the list in force, or `None` where it does not.
    pub(super) fn level_of(&self, ask: &Ask, rules: &Rules) -> Option<Level> {
        step::level_of(ask, &rules.asker().in_force(), &self.placing.desk)
    }

    /// The shim refused the call that `observed` holds, so it starts no worker, whatever the daemon answered.
    pub(super) fn refused_by_its_shim(&self, observed: &[Event]) {
        let session = observed.iter().find_map(|event| event.session);
        if let Some((session, call)) = session.zip(step::called(observed)) {
            lock(&self.steps).extend(self.placing.desk.refused(session, &call));
        }
    }

    /// The harness went on without the answer of the daemon to the hook of the call that `observed` holds. So where the
    /// daemon asked the person about it, they never saw that, and what becomes of the call is no word of theirs.
    pub(super) fn had_no_answer(&self, observed: &[Event]) {
        let session = observed.iter().find_map(|event| event.session);
        if let Some((session, call)) = session.zip(step::called(observed)) {
            self.placing.desk.not_asked(session, &call);
        }
    }

    /// Asks the person about the call of `decided`, which starts workers and which the hook of `observed` names,
    /// while events of the log are lost and its session has no yes to that yet (`crate::enforce::lost`,
    /// `placing/lost.rs`). It comes after the whole list, also where that gave no answer.
    pub(super) fn asks_the_person(&self, decided: &mut Decided, observed: &[Event]) {
        let desk = &self.placing.desk;
        let ask = &decided.ask;
        let Some((session, waits)) = ask.session.zip(desk.lost().waits()) else {
            return;
        };
        // The harness asks for the permission of the call after that, and gets no second question.
        if ask.point != Point::ToolAboutToRun {
            return;
        }
        let log = self.taken.log.as_ref();
        let before = desk.asked_of(session, waits);
        if before.iter().any(|call| allowed(log, session, call)) {
            return;
        }
        let (can, point) = (ask.can.and(ask.point.most()), ask.point);
        let (Asked::Answered(answer) | Asked::Unreached { answer, .. }) = &mut decided.asked;
        // That nothing holds the worker is said to the coordinator, and the person has to know it as well.
        let unheld = answer.context.iter();
        let unheld = unheld.filter(|words| step::names_nothing(words)).cloned();
        let more: Vec<String> = waits.apart().into_iter().chain(unheld).collect();
        let asked = lost::asks(answer, can, waits.told().into(), &more);
        if let Go::Held { .. } = &answer.go {
            let call = step::called(observed);
            self.asks.set(call.map(|call| (session, call, waits)));
        }
        if let (Some(asked), Go::Held { by, .. } | Go::Refused { by, .. }) = (asked, &answer.go) {
            let outcome = record::Outcome::Applied;
            decided.decisions.push(record::Decision {
                rule: by.clone(),
                point,
                asked,
                outcome,
                found: Vec::new(),
            });
        }
    }

    /// Lays the facts on the desk where the list in force asks the router at `ask`, an ask of an input of a
    /// session that Hive launched where `launched` says so, with a version that Hive was tested with where
    /// there is one, for which `laid` was read ahead. `observed` are the events of the input, and `tree` and
    /// `told` are those that the writer sees. It gives what the worker starts on, where a rule of the list
    /// reads that.
    pub(super) fn open(
        &self,
        ask: &Ask,
        rules: &Rules,
        (launched, tested, laid): (bool, Option<&Tested>, Option<&Laid>),
        observed: &[Event],
        (tree, told): (&Tree, &Told),
    ) -> Option<StartsOn> {
        let list = rules.asker().in_force();
        // The level is of no account here: the desk is asked with the one of the rule.
        let spawn = spawned(ask, Level::Shadow)?;
        let read: Vec<RuleName> = list.read_starts_on_of(ask).cloned().collect();
        let asked = step::is_asked(ask, &list);
        if read.is_empty() && !asked {
            return None;
        }
        let session = spawn.session;
        let taken = &self.taken;
        // Which day is weighed and which holds count goes by the clock of the daemon, and not by the time that
        // the hook names.
        let now = taken.clock.now();
        let place = place_of(tree, session, taken.here);
        // What was read for another place, or for none, was not late. Where nothing was read, as where the list held
        // no router when the hook came, nobody can say that the session moved.
        let laid = match laid {
            Some(laid) if laid.is_of(place.as_ref()) => laid.files(),
            Some(_) => Err(NoFacts::Moved),
            None => Err(NoFacts::Late),
        };
        let answered = ask.agent.and_then(|agent| {
            let followers = taken.followers.lock();
            step::answered(one_of::<Cost>(&followers), session, agent)
        });
        let on = (!read.is_empty()).then(|| {
            let Ok(Said { types, .. }) = laid else {
                return StartsOn::NotKnown;
            };
            let agent = ask.agent;
            let agent = agent.and_then(|agent| of_agent(tree, session, agent, answered.clone()));
            starts_on(&spawn, agent.as_ref(), types, tested)
        });
        if on == Some(StartsOn::NotKnown) {
            self.unknown.set(read);
        }
        if !asked {
            return on;
        }
        // Where nobody knows what they say, as where they came too late, the router is not asked. A worker that
        // starts all the same holds its price, by the files as they were read before, for which no disk is asked.
        // Nor is it asked where nobody knows whose call it is.
        let no_caller = || ask.agent.is_none().then_some(NoFacts::NoCaller);
        let unjudged = laid.as_ref().err().cloned().or_else(no_caller);
        let is_there = matches!(laid, Ok(files) if !files.stands.is_nowhere);
        let before;
        let Said {
            stands, types, all, ..
        } = match laid {
            Ok(files) => files,
            Err(_) => {
                before = Said {
                    stands: self.placing.grounds.stands(None),
                    types: Types::default(),
                    all: false,
                    late: true,
                    above: BTreeSet::new(),
                    looked: None,
                    tried: None,
                };
                &before
            }
        };
        let types = || types.clone();
        // Files that came too late say nothing of the run.
        let run = tree
            .run_and_agent(session)
            .and_then(|(run, _)| tree.run(run));
        let run = run.map(|run| (run.id, run.project));
        let found = (run.zip(place).filter(|_| is_there)).map(|((run, _), of)| (run, of.workspace));
        let of = (stands, *all, false);
        let laid: Result<(), NoFacts> = self.around((tree, told), of, run, now, |around, cost| {
            let around = Around {
                launched,
                agent: ask.agent,
                answered,
                tested,
                types: &types,
                ..around
            };
            let facts = facts(session, now, &around)?;
            self.says_of("worker", facts.left(), around.projects, now);
            if !facts.knows_its_runs() {
                self.say(lock(&self.placing.unplaced).of_unknown_run(now));
            }
            self.placing.desk.open(
                facts,
                (spawn.clone(), step::called(observed)),
                |session, agent| is_done((cost, tree), session, agent),
                |session| self.is_over(tree, session),
            );
            Ok(())
        });
        // Only now: whoever sees that the place is no longer missing finds what its files say in the lines.
        if let Some((run, place)) = found {
            lock(&self.placing.unlearned).found(run, place);
        }
        match laid {
            Ok(()) => {
                self.laid.set(true);
                if let Some(why) = unjudged {
                    self.knows_nothing(spawn, &why);
                }
            }
            Err(why) => self.knows_nothing(spawn, &why),
        }
        on
    }

    /// Gives `ask` what the daemon knows around a piece of work of the run `run` at `now`, whose files say
    /// `stands`, where the place of each run was asked for them if `all` says so, with the projection of
    /// cost. Of the worker or the launch itself it says nothing.
    ///
    /// What the files say is learned for the work that comes after this one, but for the files of a launch with a checkout that
    /// the daemon does not have (`Said::tried`): what they say above a project holds that launch alone, since it may be
    /// refused.
    fn around<T>(
        &self,
        (tree, told): (&Tree, &Told),
        (stands, all, is_tried): (&Stands, bool, bool),
        run: Option<(RunId, ProjectId)>,
        now: Timestamp,
        ask: impl FnOnce(Around<'_>, &Cost) -> T,
    ) -> T {
        let taken = &self.taken;
        let harnesses: Vec<_> = (taken.adapters.iter())
            .map(|adapter| adapter.declaration().clone())
            .collect();
        let followers = taken.followers.lock();
        let cost = one_of::<Cost>(&followers);
        let named = Named::default();
        let lines = |from: Option<Timestamp>| {
            #[cfg(test)]
            tests::SUMMED.with(|summed| summed.set(summed.get() + 1));
            let day = |from| cost.zone().day(from).to_string().parse().ok();
            let from: Option<Day> = from.and_then(day);
            let state = Projected {
                rows: taken.rows.as_ref().map(|(folds, mark)| Rows {
                    folds: folds.as_ref(),
                    mark: *mark,
                    log: taken.log.as_ref(),
                    named: &named,
                }),
                ..projected(
                    &followers,
                    &taken.projects,
                    &taken.world,
                    taken.here,
                    now,
                    &Unmade,
                )
            };
            state.cost_lines(from.as_ref(), None)
        };
        let trees = &taken.world.projects;
        let none = [(None, taken.projects.clone())];
        let trees = if trees.is_empty() {
            &none
        } else {
            trees.as_slice()
        };
        let projects = trees.last().map_or(&[][..], |(_, tree)| tree.as_slice());
        self.placing.desk.follow(Runs { tree, told });
        let unnamed = lock(&self.placing.unlearned).unnamed();
        let mut held = lock(&self.placing.held);
        let mut apart = is_tried.then(|| held.clone());
        let held = apart.as_mut().unwrap_or(&mut held);
        held.learn(trees.iter().map(|(_, tree)| tree.as_slice()), stands);
        if let Some((run, project)) = run {
            held.learn_run(run, project, stands);
        }
        let sums = lock(&self.placing.sums);
        let around = Around {
            launched: false,
            tree,
            told,
            gives: None,
            stands,
            projects,
            held,
            all,
            unnamed: &unnamed,
            accounts: &taken.world.accounts,
            prices: Some(cost.prices()),
            zone: cost.zone(),
            harnesses: &harnesses,
            agent: None,
            answered: None,
            tested: None,
            kept: sums.at(followers.at(), one_of(&followers), &taken.world.accounts),
            lines: &lines,
            types: &Types::default,
            uncounted: &|account, at| {
                let look = uncounted::Look {
                    tree,
                    log: taken.log.as_ref(),
                    zone: cost.zone(),
                    counted: &|session, agent| step::is_counted(cost, session, agent),
                };
                look.on(account, at)
            },
        };
        ask(around, cost)
    }

    /// Says of a piece of `work`, a worker or a launch, which of the projects that hold it no file names there
    /// now. `projects` gives the names.
    fn says_of(&self, work: &str, left: &[ProjectId], projects: &[Project], now: Timestamp) {
        let left: Vec<String> = left.iter().map(|of| name_of(*of, projects)).collect();
        self.say(lock(&self.placing.unplaced).of_left(work, &left, now));
    }

    /// The order of the person's accounts at `now` for a launch, with the questions of `inbox`, the writer's own
    /// copy: of two launches behind one another the second finds the question that the first raised.
    ///
    /// # Errors
    ///
    /// The accounts file does not load.
    fn order(&self, inbox: &Inbox, now: Timestamp) -> Result<OfOrder, Unread> {
        let taken = &self.taken;
        let known = looked(
            &taken.followers.lock(),
            (&taken.world, &taken.routing),
            now,
            |look| Known::at(look, inbox),
        );
        OfOrder::new(
            known,
            taken.routing.of_accounts.clone(),
            taken.here,
            harness(),
        )
    }

    /// Places the launch `asked` ([`Self::places`]). What the person reads of it names files and folders, so it
    /// passes the door of the job.
    pub(super) fn launch(
        &self,
        asked: &ToPlace,
        rules: Option<&Rules>,
        laid: Option<&Laid>,
        views: (&Tree, &Told, &Inbox),
        made: (&dyn Clock, &dyn Entropy),
    ) -> Result<Became, NotRecorded> {
        let mut became = self.places(asked, rules, laid, views, made)?;
        let pass = |words: &mut String, fixed: &str| {
            *words = self.taken.through.of_launch(std::mem::take(words), fixed);
        };
        if let Err(no) = &mut became.placed {
            pass(&mut no.words, became.kind.unwrap_or(Kind::Router).says());
        }
        if let Some(unasked) = &mut became.unasked {
            pass(unasked, NOT_HELD);
        }
        if let Some(passes) = &mut became.passes {
            pass(passes, PASSED_OVER);
        }
        // The answer of the API has no place for either, so the log of the daemon says both.
        let said: Vec<String> = (became.unasked.take().into_iter())
            .chain(became.passes.take())
            .collect();
        became.unasked = (!said.is_empty()).then(|| said.join(" "));
        if let Some(unasked) = &became.unasked {
            let now = self.taken.clock.now();
            self.say(lock(&self.placing.unplaced).of_launch(unasked, now));
        }
        if let Left::Unknown(why) = &mut became.left {
            pass(why, NOT_KNOWN);
        }
        Ok(became)
    }

    /// Places the launch `asked`, for which `laid` was read ahead, at the level of the router in the list of
    /// `rules`, and holds its price (the module doc). `tree` and `told` are those that the writer sees.
    fn places(
        &self,
        asked: &ToPlace,
        rules: Option<&Rules>,
        laid: Option<&Laid>,
        (tree, told, inbox): (&Tree, &Told, &Inbox),
        made: (&dyn Clock, &dyn Entropy),
    ) -> Result<Became, NotRecorded> {
        let taken = &self.taken;
        let now = taken.clock.now();
        // Before anything else is asked: no place, no file and no level of the router changes it.
        let lost = self.placing.desk.lost();
        if let Some(waits) = lost.waits()
            && asked.knows != lost.shown()
        {
            let mut no = not_known(waits.told().into());
            if let Some(apart) = waits.apart() {
                no.words = format!("{} {apart}", no.words);
            }
            return Ok(Became::refused_as(Kind::Lost, no));
        }
        let (folder, files) = match laid {
            Some(Laid::Read {
                place: Some(place),
                files,
            }) => (place, files),
            Some(Laid::Nowhere(no)) => return Ok(Became::refused_as(Kind::Folder, no.clone())),
            other => {
                let why = other.and_then(|laid| laid.files().err());
                let no = match why.unwrap_or(NoFacts::Late) {
                    NoFacts::Late => {
                        let trees = taken.world.projects.iter().flat_map(|(_, tree)| tree);
                        let projects: Vec<Project> =
                            trees.chain(&taken.projects).cloned().collect();
                        launch::late(&name_of(asked.project, &projects))
                    }
                    why => unjudged(&why),
                };
                return Ok(Became::refused_as(Kind::Unjudged, no));
            }
        };
        let instead = files
            .looked
            .as_ref()
            .and_then(|looked| looked.instead.clone());
        let order = match instead.map_or_else(|| self.order(inbox, now), |words| Err(Unread(words)))
        {
            Ok(order) => order,
            Err(Unread(words)) => {
                return Ok(Became::refused_as(Kind::Accounts, NoLaunch::saying(words)));
            }
        };
        let desk = &self.placing.desk;
        let list = rules.map(|rules| rules.asker().in_force());
        let level = list.map_or(Some(Level::Shadow), |list| {
            step::level_of_launch(asked, now, &list, desk)
        });
        let Some(level) = level else {
            return Ok(Became::refused_as(Kind::Rules, without_rules()));
        };
        let of = (&files.stands, files.all, files.tried.is_some());
        // Of a run that it joins the tree says the project, and no request does. One of another project is
        // refused, so nothing is learned of it from these files.
        let run = if asked.opens {
            Some((asked.run, asked.project))
        } else {
            let run = tree.run(asked.run);
            let run = run.filter(|run| run.project == asked.project);
            run.map(|run| (run.id, run.project))
        };
        let reads = lock(&self.placing.unlearned).reads();
        let cannot = files.looked.as_ref().map(|looked| looked.cannot.clone());
        let mut order = order.without(cannot.unwrap_or_default());
        let mut judged = None;
        let placed = self.around((tree, told), of, run, now, |around, cost| {
            let facts = launch::facts(asked, folder, (now, level), &around);
            let facts = facts.map_err(|why| (Kind::Unjudged, unjudged(&why)))?;
            let reads = reads.map(|(folder, of)| launch::Reads {
                folder,
                projects: of.iter().map(|of| name_of(*of, around.projects)).collect(),
            });
            let facts = facts.as_read(files, level, reads.as_ref());
            let facts = facts.map_err(|no| (Kind::Reads, no))?;
            if level != Level::Shadow {
                self.says_of("launch", facts.left(), around.projects, now);
            }
            let placed = desk.launch(
                (&facts, level),
                &mut order,
                |session, agent| is_done((cost, tree), session, agent),
                |session| self.is_over(tree, session),
            );
            judged = Some(facts);
            placed.map_err(|no| (Kind::of(&no), no))
        });
        let on = placed
            .as_ref()
            .ok()
            .and_then(|(launch, _)| match account_of(&launch.placement) {
                Some(AccountRef::Listed { account }) => Some(*account),
                _ => None,
            });
        let passes = on.zip(judged.as_ref());
        let passes = passes.and_then(|(on, facts)| {
            facts.by_the_accounts(|allowed| order.passes_over(on, now, allowed))
        });
        let (placed, asks) = by_the_order(placed, judged.as_ref(), &order, now);
        let placed = placed.map(|(mut launch, back)| {
            if let Some(decided) = &mut launch.decided
                && let Some(source @ AccountSource::Priority {}) =
                    &mut decided.placement.reason.account
            {
                *source = order.source();
            }
            lock(&self.steps).extend(back);
            launch
        });
        let zone: Zone = one_of::<Cost>(&taken.followers.lock()).zone().clone();
        let around = (Runs { tree, told }, &zone, &taken.world.accounts[..]);
        let of = placed.as_ref().map_err(|(_, no)| no);
        let events = launch::events(asked, now, of, around, made);
        if events.is_err() {
            self.refuses();
        }
        let events = events?;
        let reached = events.iter().filter_map(|event| {
            let Data::BudgetReached(reached) = &event.data else {
                return None;
            };
            let facts = judged.as_ref();
            let estimated = facts.and_then(|facts| facts.estimated(reached, event.run));
            Some((event.clone(), estimated))
        });
        self.reached.borrow_mut().extend(reached);
        Ok(match placed {
            Ok(launch) => Became {
                pays: (judged.as_ref())
                    .is_some_and(|facts| facts.payer(&launch.placement).is_some()),
                placed: Ok(launch.placement),
                kind: None,
                events,
                unasked: launch.unasked,
                left: launch.left,
                asks,
                passes: passes.flatten(),
            },
            Err((kind, no)) => Became {
                events,
                asks,
                ..Became::refused_as(kind, no)
            },
        })
    }

    /// The job refuses the launch that it had placed: what is held for it is given back.
    pub(super) fn refuses(&self) {
        let steps = std::mem::take(&mut *lock(&self.steps));
        self.placing.desk.take_back(steps);
    }

    /// Whether `session` ended or is lost, or the tree holds it no more. The tree holds nothing of the end of
    /// a session that was launched and did not start, so the log is asked for that.
    fn is_over(&self, tree: &Tree, session: SessionId) -> bool {
        if tree.run_and_agent(session).is_none() && tree.launched(session) {
            return ended_unstarted(self.taken.log.as_ref(), session);
        }
        is_over(tree, session)
    }

    /// Lays on the desk that the router is not asked of `spawn`, and `why`.
    fn knows_nothing(&self, spawn: Spawn, why: &NoFacts) {
        let why = step::why_none(why);
        self.placing.desk.knows_nothing(spawn, why);
        self.nowhere.set(Some(why));
        self.laid.set(true);
    }

    /// Has the words that the harness reads of the call pass the door of the job. While the vault is closed those
    /// that the router makes of the call are left out. What another rule says goes out, as at every other tool.
    pub(super) fn words(&self, decided: &mut Decided) {
        let through = &self.taken.through;
        let (Asked::Answered(answer) | Asked::Unreached { answer, .. }) = &mut decided.asked;
        if let Go::Refused { by, reason } | Go::Held { by, reason, .. } = &mut answer.go {
            let is_fixed = |words: &str| !step::is_of_router(by) || step::names_nothing(words);
            *reason = through.words(std::mem::take(reason), true, is_fixed);
        }
        let matched = &answer.matched;
        let is_fixed =
            |words: &str| step::is_of_another(matched, words) || step::names_nothing(words);
        for words in &mut answer.context {
            *words = through.words(std::mem::take(words), false, is_fixed);
        }
    }

    /// The list is asked again of the call: nothing became of it yet.
    pub(super) fn leaves(&self) {
        if self.laid.take() {
            self.placing.desk.leaves();
        }
    }

    /// Closes the desk with what became of the call, by what the list `decided` in time or by what became of
    /// a call for which it was not reached, and gives the events of a refusal.
    pub(super) fn close(
        &self,
        (decided, not_reached): (Option<&Decided>, Option<&NotReached>),
        runs: Runs<'_>,
        made: (&dyn Clock, &dyn Entropy),
    ) -> Result<Vec<Event>, NotRecorded> {
        let answer = decided.map(|decided| decided.asked.answer());
        let holds = answer.is_some_and(|answer| matches!(answer.go, Go::Held { .. }));
        if let Some((session, call, waits)) = self.asks.take().filter(|_| holds) {
            self.placing.desk.asked(session, call, waits);
        }
        let (laid, unknown) = (self.laid.take(), self.unknown.take());
        if !laid && unknown.is_empty() {
            return Ok(Vec::new());
        }
        let desk = &self.placing.desk;
        let went = step::went(decided.map(|decided| &decided.asked), not_reached);
        let now = self.taken.clock.now();
        if let Some(why) = self.nowhere.take() {
            self.say(lock(&self.placing.unplaced).nowhere(why, went, now));
        }
        let (weighed, unread) = desk.weighed();
        let estimated = desk.estimated();
        let (outcome, back) = if laid { desk.close(went) } else { (None, None) };
        lock(&self.steps).extend(back);
        // A rule after the one of the router reads the model that the router gave the call.
        let given = outcome.as_ref().is_some_and(|outcome| {
            matches!(outcome.becomes, Becomes::Dial { .. } | Becomes::Defined)
        });
        if went == Went::On && !given {
            self.say(lock(&self.placing.unplaced).of_no_model(&unknown, now));
        }
        let Some(outcome) = outcome else {
            return Ok(Vec::new());
        };
        let lines = {
            let mut unplaced = lock(&self.placing.unplaced);
            [
                unplaced.of_outcome(&outcome, went, now),
                weighed.and_then(|(model, by)| unplaced.weighed(&model, &by, now)),
                unplaced.unread(unread, now),
            ]
        };
        for line in lines {
            self.say(line);
        }
        let Some(ask) = decided.map(|decided| &decided.ask) else {
            return Ok(Vec::new());
        };
        let stood = Stood {
            node: ask.node,
            run: ask.run,
            agent: ask.agent,
            session: ask.session,
            turn: ask.turn,
        };
        let zone: Zone = one_of::<Cost>(&self.taken.followers.lock()).zone().clone();
        let accounts: &[Account] = &self.taken.world.accounts;
        let around = (runs, &zone, accounts);
        let events = if let Some(Record::Refused(refusal)) = &outcome.record {
            step::of_refusal(refusal, stood, around, made)?
        } else {
            let reached = outcome.reached.as_ref();
            let event = reached.map(|alone| step::of_reached(alone, stood.node, around, made));
            event.transpose()?.flatten().into_iter().collect()
        };
        let reached = events
            .iter()
            .filter(|event| matches!(event.data, Data::BudgetReached(_)));
        let reached = reached.map(|event| (event.clone(), estimated.clone()));
        self.reached.borrow_mut().extend(reached);
        Ok(events)
    }

    /// The job writes none of the events that [`Self::close`] gave, as where it takes an input again: no item
    /// is raised of them, since it would name an event that no log holds.
    pub(super) fn writes_nothing(&self) {
        self.reached.take();
    }

    /// The items of the inbox for the budgets that this job writes as reached, since `met` met them, by the runs of
    /// `tree`.
    pub(super) fn items(
        &self,
        met: item::Met,
        tree: &Tree,
        blobs: &mut dyn Blobs,
        around: &items::Around<'_>,
    ) -> Result<Vec<Event>, Unwritten> {
        let reached = self.reached.take();
        if reached.is_empty() {
            return Ok(Vec::new());
        }
        let world = &self.taken.world;
        let held = lock(&self.placing.held);
        let named = item::Named {
            tree,
            projects: self.taken.projects(),
            held: &held,
            accounts: &world.accounts,
        };
        let mut raised = Vec::new();
        for (event, estimated) in reached {
            let Data::BudgetReached(reached) = &event.data else {
                continue;
            };
            // No hook says the end of a session that is lost, or that was stopped from outside.
            let untested: Vec<_> = (lock(&self.placing.untested).sessions())
                .filter(|session| !is_over(tree, *session))
                .collect();
            let words = item::of(
                met,
                (reached, event.run),
                estimated.as_ref(),
                untested,
                named,
            );
            raised.extend(items::of_budget(&event, &words, blobs, around)?);
        }
        Ok(raised)
    }

    /// What the events `observed` of an input say of the calls that wait: the decision of a worker that
    /// the result of its call names, and what is given back of a call that ended with none.
    pub(super) fn results(
        &self,
        ask: Option<&Ask>,
        observed: &[Event],
        made: (&dyn Clock, &dyn Entropy),
    ) -> Result<Vec<Event>, NotRecorded> {
        let desk = &self.placing.desk;
        let mut steps = lock(&self.steps);
        let mut events = Vec::new();
        if let Some(ran) = ask.and_then(|ask| step::ran(ask, observed))
            && let Some((called, back)) = desk.ran(ran.session, ran.call, ran.agent)
        {
            steps.push(back);
            let of_call = |event: &&Event| match &event.data {
                Data::ToolFinished(finished) => finished.harness_id.as_ref() == Some(ran.call),
                _ => false,
            };
            if let (Some(decided), Some(finished)) = (called.decided, observed.iter().find(of_call))
            {
                self.moved(&decided, &ran.models);
                let of_worker = step::of_worker((called.at, decided), ran.agent, finished, made)?;
                events.push(of_worker);
            }
        }
        for event in observed {
            if let Some((session, call)) = step::failed(event) {
                steps.extend(match step::ended_by(observed) {
                    EndedBy::Result => desk.failed(session, call),
                    EndedBy::Turn => desk.closed(session, call),
                    // Its hook says that it went on, so what is held for it waits for its result.
                    EndedBy::Call => None,
                });
            }
            let ended = match &event.data {
                Data::TurnEnded(_) => event.session.zip(Some(Ends::Agent(event.agent))),
                // The end of a worker stands beside its session, which it names in its data alone.
                Data::AgentFinished(finished) => {
                    let worker = finished.worker.as_ref();
                    worker.map(|worker| (worker.session, Ends::Agent(event.agent)))
                }
                Data::SessionEnded(_) => event.session.map(|session| (session, Ends::Session)),
                _ => None,
            };
            if let Some((session, ends)) = ended {
                steps.extend(desk.ended(session, ends, event.at));
            }
        }
        Ok(events)
    }

    /// Says that a worker ran on another model than the one that its call was given.
    fn moved(&self, decided: &Placed, models: &[hive_core::placement::DialSetting]) {
        let now = self.taken.clock.now();
        let models: Vec<_> = models.iter().map(worker::without_window).collect();
        self.say(lock(&self.placing.unplaced).moved(decided, &models, now));
    }
}

/// The name of the project `of` by `projects`, or its id where they do not hold it.
fn name_of(of: ProjectId, projects: &[Project]) -> String {
    let named = projects.iter().find(|one| one.id == of);
    named.map_or_else(|| of.to_string(), |one| one.name.as_str().to_owned())
}

/// Whether `session` ended or is lost, or the tree holds it no more.
fn is_over(tree: &Tree, session: SessionId) -> bool {
    let agent = tree.run_and_agent(session).map(|(_, agent)| agent);
    let sessions = agent.map(|agent| tree.sessions(agent)).unwrap_or_default();
    !(sessions.iter()).any(|one| one.id == session && one.end.is_none())
}

/// Whether a request of `agent` in `session` is counted, or the agent ended.
fn is_done((cost, tree): (&Cost, &Tree), session: SessionId, agent: AgentId) -> bool {
    step::is_counted(cost, session, agent) || has_ended(tree, agent)
}

/// Whether the log holds an end of `session`, of which it holds no start. The few events of a launch stand
/// there and no more. Where they do not read, what is held for it stands until its time.
fn ended_unstarted(log: &dyn Reader, session: SessionId) -> bool {
    let read = log.read(&Scope::Session(session), None, UNSTARTED);
    read.is_ok_and(|page| {
        let mut events = page.entries.iter().filter_map(Entry::event);
        events.any(|stored| {
            matches!(&stored.event, ReadEvent::Read(event) if matches!(event.data, Data::SessionEnded(_)))
        })
    })
}

/// How many events of a session without a start are read for its end.
const UNSTARTED: NonZeroUsize = NonZeroUsize::new(64).expect("not zero");

/// Whether an agent ended, by the tree.
fn has_ended(tree: &Tree, agent: AgentId) -> bool {
    tree.agent(agent)
        .is_some_and(|node| node.agent.end.is_some())
}

#[cfg(test)]
mod tests;
