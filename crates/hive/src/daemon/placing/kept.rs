//! What each place of a budget has spent, kept from one ask to the next ([`Keeper`]). An ask reads the sums
//! of its own places and no line of cost, so what it costs does not grow with the log.
//!
//! - **By session.** The keeper holds what the lines of each session gave a run, a project on a day and
//!   an account on a day. Where the lines of a session change, what they gave is taken out and what they
//!   give now is put in.
//! - **Brought up to the log** ([`Keeper::bring_up`]) once the projections took a batch, for the sessions
//!   that the log speaks of since the last time ([`Moved`]). The hub does this on its own thread, so the
//!   job of a hook finds the sums made.
//! - **Where a session counts** may change by an event of another one, as where the session that it
//!   continues starts, or the agent of that one does. No event says for which ones, so the keeper holds
//!   what the lines of each session rest on in the tree ([`Rests`]), compares it after such an event and
//!   after something that folded came back, and reads the lines anew where it differs.
//! - **What only starts compares nothing**, since an ask waits for what the hub does under its lock, and
//!   workers and sessions start while others ask. An agent is taken into another one, or takes one in, by a
//!   session of it alone. So where the agents that a batch speaks of have no session, or only such as came
//!   with it and none before, nothing else counts elsewhere but the sessions whose events name one of
//!   these agents, and those of a run that started ([`Keeper::is_alone`]).
//! - **What comes of a session that stands compares that one alone**: a report on its start, a resume, or a
//!   placement, as one is written for each worker. Such an event may join its own session to another one,
//!   and no other to it. While the session stands under the agent that the keeper knows it under, nothing
//!   else counts elsewhere ([`Keeper::knows`]).
//! - **A later session of an agent compares those of that agent**, as after a rotation, and so does a start
//!   that is written again. An agent is taken into another one by the first of its sessions alone, by the
//!   order of their starts. While that one stays the first, only the new session, and one that continues
//!   it, may have moved, and these stand under the agent then.
//! - **A keeper that is behind answers nothing** ([`Keeper::at`]): behind the log, behind projections that
//!   were rebuilt, as for other prices, or behind the list of the person's accounts. Neither does one that
//!   lacks a part of what is asked ([`Keeper::spends`]). The caller sums the lines then, as [`Spends::of`]
//!   does, which is the measure of the keeper: both say the same of each place.
//! - **A request of unknown cost** is weighed at the prices of the ask. So a line that holds one is kept
//!   whole, and the others as an amount.
//!   What the lines of a model spent is kept at the rates of the last ask, and counted anew where these
//!   changed.
//! - **What folded stays.** The projections forget a run with its sessions a day after they ended, and what
//!   it spent counts on in a run above it that still stands.
//! - **No fold comes between the log and the keeper.** The hub brings the keeper up in the hold in which its
//!   projections take the log, and folds in a later one. Were a fold to come between the two, the sessions
//!   that the log speaks of and those of a run that starts would be read from their rows. One that counts
//!   elsewhere by the event of another one would stay as the keeper knew it.
//! - **What is let go.** With each new day the keeper forgets the sessions whose lines are all older than
//!   the day before it, unless a run that stands, or one above it, holds them.
//! - **A run that was let go of and is asked for again** is read alone, with the rows of what folded of it:
//!   as where an old session goes on, or a run starts below an old one. Where a run below it was let go of
//!   as well, all is read anew, since only the lines say which ones these are.
//! - **Reading anew takes every line**, of whatever day: a request may be older than the start of its run.
//!   So does a clock that was set back past the first day that the keeper holds.
//! - **What is remembered of a session for good** is its id, once or twice. What the keeper knew of its start
//!   goes with the first new day after it folded.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hive_api::contract::cost::CostLine;
use hive_api::contract::error::Problem;
use hive_api::server::read::{Projected, Views as _};
use hive_api::server::{rows, views};
use hive_core::account::Account;
use hive_core::event::{Data, EventId, KindName, ReadEvent};
use hive_core::id::{AccountId, AgentId, ProjectId, RunId, SessionId};
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::time::Timestamp;
use hive_router::budget::weigh::Rates;
use hive_router::budget::{Above, Place};
use hive_store::contract::{Position, Projection, Reads, Stored};
use hive_store::log::fold::{Key, Parted as _};
use hive_store::projections::cost::day::{Day, Zone};
use hive_store::projections::tree::Tree;

use super::line::Lines;
use super::prices::Prices;
use super::runs::Runs;
use super::spent::{Spends, Weight, name_of};

/// The kinds that change what a line of cost says of a session: those of the projection of cost, and those
/// by which the tree says where a session counts, on which account.
const KINDS: &[&str] = &[
    "model_request.completed",
    "model_request.failed",
    "model_request.retried",
    "model_request.refused",
    "model_request.fell_back",
    "model_request.reported",
    "session.compacted",
    "session.status_read",
    "run.started",
    "agent.started",
    "session.started",
    "session.met",
    "session.launched",
    "session.reported",
    "session.resumed",
    "placement.decided",
];

/// What the log said since the keeper was brought up to it last, a projection beside those that the
/// lines are read from. The hub reads its projections by reference, so the marks stand behind a cell.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Moved {
    marks: RefCell<Marks>,
    /// Each session whose status was read. The projection of cost names those with requests alone, and a
    /// session may have the harness's figure and no request.
    read: BTreeSet<SessionId>,
    /// Each session of which the log holds something by which it, or one that continues it, may be joined
    /// to another one.
    met: BTreeSet<SessionId>,
    starts: RefCell<Starts>,
    /// Each session of which a start or a placement was read since somebody asked for them.
    begun: RefCell<BTreeSet<SessionId>>,
}

/// The starts of the sessions that stand, or that folded since the last new day. Where one that folded comes
/// back, its start is not here: another session of its agent then compares every one, as after any start of
/// which nobody knows what it changes.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Starts {
    /// The start of each session.
    of: BTreeMap<SessionId, Opened>,
    /// The sessions of each agent in the order of their starts.
    by: BTreeMap<AgentId, BTreeSet<(Timestamp, SessionId)>>,
}

impl Starts {
    /// Forgets the start of a session.
    fn remove(&mut self, session: SessionId) {
        let Some(opened) = self.of.remove(&session) else {
            return;
        };
        if let Some(of) = self.by.get_mut(&opened.agent) {
            of.remove(&(opened.at, session));
            if of.is_empty() {
                self.by.remove(&opened.agent);
            }
        }
    }
}

/// The start of a session, by the order in which the tree lets one stand: a start before a meeting of the
/// session, whenever that was, and of two of either the earlier one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Opened {
    met: bool,
    at: Timestamp,
    id: EventId,
    agent: AgentId,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Marks {
    /// Whether any line may have changed. Nothing else is marked then.
    whole: bool,
    /// The sessions of which an event speaks.
    sessions: BTreeSet<SessionId>,
    /// Whether an event may have changed where sessions count. Which ones it does not say: where one
    /// starts, or its agent does, one that continues it may count elsewhere.
    places: bool,
    /// Whether something that folded stands in memory again.
    back: bool,
    /// The runs that started.
    started: BTreeSet<RunId>,
    /// The agents that a start or a report names.
    agents: BTreeSet<AgentId>,
    /// The sessions of which nothing came before by which they could be joined to another one.
    fresh: BTreeSet<SessionId>,
    /// The agents of which no session started before.
    owners: BTreeSet<AgentId>,
    /// The sessions that stood before, of which something came that says no other thing of their agent.
    again: BTreeSet<SessionId>,
}

impl Marks {
    /// Nothing changed.
    fn none() -> Self {
        Self {
            whole: false,
            sessions: BTreeSet::new(),
            places: false,
            back: false,
            started: BTreeSet::new(),
            agents: BTreeSet::new(),
            fresh: BTreeSet::new(),
            owners: BTreeSet::new(),
            again: BTreeSet::new(),
        }
    }
}

impl Default for Marks {
    /// The log was not read yet.
    fn default() -> Self {
        Self {
            whole: true,
            ..Self::none()
        }
    }
}

impl Moved {
    /// Whether nothing came since the keeper was brought up.
    fn is_settled(&self) -> bool {
        *self.marks.borrow() == Marks::none()
    }

    /// Something that folded stands in memory again, which no event says: whoever brings it back does. A
    /// keeper answers nothing until it is brought up to that.
    pub fn came_back(&self) {
        let mut marks = self.marks.borrow_mut();
        (marks.places, marks.back) = (true, true);
    }

    /// The sessions that the log speaks of since, among them each that may run elsewhere now or that is new,
    /// or `None` where it may be any.
    pub fn sessions(&self) -> Option<BTreeSet<SessionId>> {
        let marks = self.marks.borrow();
        (!marks.whole).then(|| marks.sessions.clone())
    }

    /// The sessions that started, were met or were placed since this was asked last, also where nobody keeps the
    /// sums.
    pub fn begun(&self) -> BTreeSet<SessionId> {
        self.begun.take()
    }

    /// Forgets what the log said, where nobody keeps the sums: whoever does next reads all anew.
    pub fn forget(&self) {
        self.marks.replace(Marks::default());
    }

    /// Forgets the starts of the sessions that folded.
    fn let_go(&self, tree: &Tree) {
        let mut starts = self.starts.borrow_mut();
        let is_gone = |session: &&SessionId| !tree.holds(&Key::Session(**session));
        let gone: Vec<SessionId> = starts.of.keys().filter(is_gone).copied().collect();
        for session in gone {
            starts.remove(session);
        }
    }

    /// Notes what an event says of its session.
    fn note(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let Some(session) = event.session else {
            return;
        };
        let marks = self.marks.get_mut();
        let stood = self.met.contains(&session) && !marks.fresh.contains(&session);
        let is_start = matches!(event.data, Data::SessionStarted(_));
        if is_start || matches!(event.data, Data::SessionMet(_) | Data::PlacementDecided(_)) {
            self.begun.get_mut().insert(session);
        }
        match event.data {
            Data::SessionStatusRead(_) => {
                self.read.insert(session);
            }
            Data::SessionReported(_)
            | Data::SessionResumed(_)
            | Data::SessionLaunched(_)
            | Data::PlacementDecided(_)
                if stood =>
            {
                marks.again.insert(session);
            }
            Data::SessionReported(_) | Data::SessionResumed(_) => {
                if self.met.insert(session) {
                    marks.fresh.insert(session);
                }
            }
            Data::SessionStarted(_) | Data::SessionMet(_) => {
                if let Some(agent) = event.agent {
                    let opened = Opened {
                        met: !is_start,
                        at: event.at,
                        id: event.id,
                        agent,
                    };
                    self.opens(session, opened);
                }
            }
            _ => {}
        }
    }

    /// Notes a start of a session, and marks where others may count elsewhere by it: where the session says
    /// another thing of itself than before, and where its agent has another first session.
    fn opens(&mut self, session: SessionId, opened: Opened) {
        let marks = self.marks.get_mut();
        let starts = self.starts.get_mut();
        let before = starts.of.get(&session).copied();
        if self.met.insert(session) {
            marks.fresh.insert(session);
        }
        if !marks.fresh.contains(&session) {
            // The id is derived from the one of the harness, so with it that one is the same.
            let is_same = before.is_some_and(|before| {
                before.id == opened.id && before.agent == opened.agent && opened.at <= before.at
            });
            if is_same {
                marks.again.insert(session);
            } else {
                marks.places = true;
            }
        }
        if before.is_some_and(|before| before.id != opened.id && before < opened) {
            return;
        }
        let first = |starts: &Starts| {
            let of = starts.by.get(&opened.agent);
            of.and_then(BTreeSet::first).map(|(_, first)| *first)
        };
        let known = first(starts);
        if known.is_none() {
            marks.owners.insert(opened.agent);
        }
        starts.remove(session);
        starts.of.insert(session, opened);
        let of = starts.by.entry(opened.agent).or_default();
        of.insert((opened.at, session));
        let stays = first(starts) == known;
        marks.places |= !stays && !marks.owners.contains(&opened.agent);
    }
}

impl Projection for Moved {
    fn name(&self) -> &'static str {
        "moved"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        self.note(stored);
        self.marks.get_mut().mark(stored);
    }

    /// The text that stood before gave something as well. The id of what a harness reported is derived from
    /// its session and its kind, and for the start of a worker, which names no session, the id of that worker
    /// is derived from the same. So that text was of the same kind and the same session or worker. With an
    /// id that was drawn, as the start of a run has, it may have been of any.
    fn replace(&mut self, stored: &Stored) -> bool {
        const DERIVED: usize = 8;
        let is_derived = stored.event.id().get_version_num() == DERIVED;
        let kind = stored.stated.kind.as_ref().map(KindName::as_str);
        if is_derived && kind.is_some_and(|kind| !KINDS.contains(&kind)) {
            return true;
        }
        self.note(stored);
        let is_of_worker = match &stored.event {
            ReadEvent::Read(event) => {
                matches!(&event.data, Data::AgentStarted(start) if start.worker.is_some())
            }
            ReadEvent::Unread(_) => false,
        };
        let marks = self.marks.get_mut();
        if is_derived && (stored.stated.session.is_some() || is_of_worker) {
            marks.mark(stored);
        } else {
            *marks = Marks::default();
        }
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Marks {
    /// Marks what an event may have changed.
    fn mark(&mut self, stored: &Stored) {
        let marks = self;
        if marks.whole {
            return;
        }
        let event = match &stored.event {
            ReadEvent::Read(event) => event,
            ReadEvent::Unread(unread) => {
                marks.sessions.extend(unread.session());
                return;
            }
        };
        marks.sessions.extend(event.session);
        match event.data {
            Data::ModelRequestCompleted(_)
            | Data::ModelRequestFailed(_)
            | Data::ModelRequestRetried(_)
            | Data::ModelRequestRefused(_)
            | Data::ModelRequestFellBack(_)
            | Data::ModelRequestReported(_)
            | Data::SessionCompacted(_)
            | Data::SessionStatusRead(_) => {}
            Data::RunStarted(_) => marks.started.extend(event.run),
            Data::SessionReported(_)
            | Data::SessionResumed(_)
            | Data::SessionLaunched(_)
            | Data::PlacementDecided(_)
                if event.session.is_some_and(|of| marks.again.contains(&of)) => {}
            _ => marks.agents.extend(event.agent),
        }
    }
}

/// What one line of cost gives the places of a budget.
#[derive(Clone, PartialEq, Debug)]
struct Gave {
    run: RunId,
    project: ProjectId,
    account: Option<AccountId>,
    day: Day,
    what: What,
}

/// What a line spent.
#[derive(Clone, PartialEq, Debug)]
enum What {
    /// The micro-dollars of a line whose every request has a price.
    Money(u64),
    /// A line with a request of unknown cost.
    Open(Arc<CostLine>),
}

impl Gave {
    fn of(line: CostLine, zone: &Zone) -> Self {
        let cost = &line.amounts.cost;
        let what = if cost.unpriced.get() == 0 {
            What::Money(cost.money.micros())
        } else {
            What::Open(Arc::new(line.clone()))
        };
        Self {
            run: line.run,
            project: line.project,
            account: match line.account {
                Some(AccountRef::Listed { account }) => Some(account),
                _ => None,
            },
            day: zone.day(line.last_at),
            what,
        }
    }
}

/// A line of a session, by its place among them.
type Of = (SessionId, usize);

/// What the lines of one place gave.
#[derive(Clone, PartialEq, Debug, Default)]
struct Group {
    money: u128,
    /// The lines with a request of unknown cost, by the name of their model.
    open: BTreeMap<Option<String>, Open>,
}

/// The lines of one model with a request of unknown cost.
#[derive(Clone, PartialEq, Debug, Default)]
struct Open {
    lines: BTreeMap<Of, Arc<CostLine>>,
    /// What they spent at the rates of the last ask.
    weight: RefCell<Option<Weight>>,
}

impl Open {
    /// What the lines spent at `rates`: as it was kept, or counted from each of them where the rates changed.
    fn at(&self, rates: &Rates) -> Weight {
        let mut weight = self.weight.borrow_mut();
        if let Some(known) = weight.as_ref().filter(|known| known.rates == *rates) {
            return known.clone();
        }
        let lines = self.lines.values().map(Arc::as_ref);
        let made = Weight::of(rates.clone(), lines);
        *weight = Some(made.clone());
        made
    }
}

impl Group {
    fn put(&mut self, of: Of, what: &What) {
        match what {
            What::Money(money) => self.money += u128::from(*money),
            What::Open(line) => {
                let open = self.open.entry(name_of(line.model.as_ref())).or_default();
                open.lines.insert(of, Arc::clone(line));
                if let Some(weight) = open.weight.get_mut() {
                    weight.put(line);
                }
            }
        }
    }

    fn take_out(&mut self, of: Of, what: &What) {
        match what {
            What::Money(money) => self.money = self.money.saturating_sub(u128::from(*money)),
            What::Open(line) => {
                let model = name_of(line.model.as_ref());
                let Some(open) = self.open.get_mut(&model) else {
                    return;
                };
                if open.lines.remove(&of).is_some()
                    && let Some(weight) = open.weight.get_mut()
                {
                    weight.take_out(line);
                }
                if open.lines.is_empty() {
                    self.open.remove(&model);
                }
            }
        }
    }
}

/// What the keeper holds of a run.
#[derive(Clone, PartialEq, Debug, Default)]
struct OfRun {
    /// Whether each line of the run since it began is here.
    whole: bool,
    /// The sessions that gave it something.
    sessions: BTreeSet<SessionId>,
    group: Group,
}

/// What the lines of one day gave.
#[derive(Clone, PartialEq, Debug, Default)]
struct OfDay {
    projects: BTreeMap<ProjectId, Group>,
    accounts: BTreeMap<AccountId, Group>,
    /// What each run gave its project, for a run whose work another project holds as well.
    runs: BTreeMap<RunId, BTreeMap<ProjectId, Group>>,
}

/// The places whose spend is asked for.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// The day of the spawn.
    pub day: Day,
    /// The runs of its line.
    pub runs: &'a [RunId],
    /// The projects that hold it.
    pub projects: &'a [ProjectId],
    /// Which projects hold the work of a run.
    pub held: &'a Lines,
}

/// How long the keeper waits before it reads a row again that did not read.
const TRY_AGAIN_MS: u64 = 600_000;

/// The sums that are kept (the module doc).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Keeper {
    /// When a row of what folded did not read last.
    failed: Option<Timestamp>,
    /// The position of the log that it stands at.
    at: Option<Position>,
    /// The person's accounts, by which a line has its account.
    accounts: Vec<Account>,
    /// The first day whose sums it holds.
    from: Option<Day>,
    /// What each session gave, where it gave something.
    of: BTreeMap<SessionId, Vec<Gave>>,
    runs: BTreeMap<RunId, OfRun>,
    days: BTreeMap<Day, OfDay>,
    /// The runs that a run started.
    below: BTreeMap<RunId, BTreeSet<RunId>>,
    /// The runs above one whose lines were let go of.
    past: BTreeSet<RunId>,
    /// The runs that another one took in and that started one of these, each with the one that it counts as
    /// ([`Keeper::is_joined`]).
    joined: BTreeMap<RunId, RunId>,
    /// What the lines of each session with something of cost rested on when they were read.
    rests: BTreeMap<SessionId, Rests>,
    /// The sessions whose events name an agent that is not their own.
    named_in: BTreeMap<AgentId, BTreeSet<SessionId>>,
}

/// Where the work of an agent counts: its run and the project of that.
type Counts = (RunId, ProjectId);

/// What the lines of a session rest on beside the events of that session: what the tree says of its agent,
/// and of each other agent that these events name, as of its workers. An event that changes this may name
/// none of these sessions, so the keeper compares it.
#[derive(Clone, PartialEq, Debug, Default)]
struct Rests {
    /// The agent of the session, and where it counts, or `None` where the session counts nowhere yet.
    own: Option<(AgentId, Counts)>,
    /// Each other agent, and where it counts. One that joined another, or that did not start, counts
    /// nowhere, and what it did is the work of the agent of the session.
    others: BTreeMap<AgentId, Option<Counts>>,
}

impl Rests {
    /// What the lines of a session rest on now.
    fn of(state: &Projected<'_>, session: SessionId) -> Self {
        let own = own_of(state.tree, session);
        let of_requests = (state.cost.chain(session).into_iter())
            .flat_map(|chain| chain.parts.keys().filter_map(|(agent, _, _)| *agent));
        let of_status = state.cost.status_cost(session);
        let of_status = of_status.and_then(|status| status.agent);
        let others = of_requests.chain(of_status);
        let others = others.filter(|agent| own.is_none_or(|(own, _)| own != *agent));
        Self {
            own,
            others: others
                .map(|agent| (agent, counts(state.tree, agent)))
                .collect(),
        }
    }

    /// Whether the tree says the same still.
    fn stands(&self, tree: &Tree, session: SessionId) -> bool {
        let mut others = self.others.iter();
        self.own == own_of(tree, session)
            && others.all(|(agent, known)| *known == counts(tree, *agent))
    }
}

/// The sums of a keeper that stands where the projections do ([`Keeper::at`]): only these answer.
#[derive(Clone, Copy, Debug)]
pub struct Kept<'a>(&'a Keeper);

impl Keeper {
    /// The sums, where the keeper stands at `reached`, the position of the projections of which `moved` is
    /// one, and at the list `accounts`, and `None` where it is behind one of them.
    pub fn at(
        &self,
        reached: Option<&Position>,
        moved: &Moved,
        accounts: &[Account],
    ) -> Option<Kept<'_>> {
        let stands = self.at.is_some() && self.at.as_ref() == reached;
        (stands && moved.is_settled() && self.accounts == accounts).then_some(Kept(self))
    }

    /// The sums, wherever the keeper stands.
    #[cfg(test)]
    pub fn as_it_is(&self) -> Kept<'_> {
        Kept(self)
    }

    /// A keeper of these lines alone, which holds the runs `whole` since they began.
    #[cfg(test)]
    pub fn holding(lines: Vec<CostLine>, whole: &[RunId], zone: &Zone, runs: Runs<'_>) -> Self {
        let mut keeper = Self {
            from: Some(zone.day(Timestamp::MIN)),
            ..Self::default()
        };
        for run in whole {
            keeper.link(*run, runs);
            keeper.runs.entry(*run).or_default().whole = true;
        }
        let mut of: BTreeMap<SessionId, Vec<CostLine>> = BTreeMap::new();
        for one in lines {
            of.entry(one.session).or_default().push(one);
        }
        for (session, lines) in of {
            keeper.put(session, lines, zone, runs);
        }
        keeper
    }

    /// Forgets all, where nobody asks for the sums.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// Brings the sums up to `reached`, the position of the projections of `state`, by what `moved` says
    /// since the last time.
    ///
    /// # Errors
    ///
    /// Where a row of what folded does not read. The keeper answers nothing then, and reads all anew after ten
    /// minutes: a row that stays so would else have all read anew with each batch.
    pub fn bring_up(
        &mut self,
        moved: &Moved,
        reached: Option<&Position>,
        state: &Projected<'_>,
        runs: Runs<'_>,
    ) -> Result<(), Problem> {
        let mut marks = moved.marks.replace(Marks::none());
        let now = state.at.unix_millis();
        let waits = |failed: Timestamp| now.abs_diff(failed.unix_millis()) < TRY_AGAIN_MS;
        if self.failed.is_some_and(waits) {
            return Ok(());
        }
        let brought = self.brought_up(&mut marks, moved, state, runs);
        self.failed = brought.is_err().then_some(state.at);
        brought?;
        self.at = reached.copied();
        Ok(())
    }

    /// Brings the sums up to `state` by `marks`. Where that fails the keeper stands nowhere.
    fn brought_up(
        &mut self,
        marks: &mut Marks,
        moved: &Moved,
        state: &Projected<'_>,
        runs: Runs<'_>,
    ) -> Result<(), Problem> {
        marks.places = marks.places || !self.is_joined(runs) || !self.is_alone(marks, runs);
        let is_behind = self.at.take().is_none() || self.accounts != state.world.accounts;
        let from = day_before(state);
        // A clock that was set back asks for days whose sums were let go of.
        let is_early = self.from.is_some_and(|known| from < known);
        let known = !(is_behind || marks.whole || is_early);
        match known.then(|| self.gone(marks, runs)).flatten() {
            Some(gone) => self.read_moved(marks, &gone, &moved.read, state, runs)?,
            None => self.read_anew(&moved.read, state, runs)?,
        }
        if self.from.is_none_or(|known| known < from) {
            self.let_go(from, state, runs);
            moved.let_go(state.tree);
        }
        Ok(())
    }

    /// Whether each run that another one took in counts as that one still, where a run stands below it. With a
    /// run that folds the tree forgets what it took in, and what stood below that one stands below the other
    /// one again.
    fn is_joined(&self, runs: Runs<'_>) -> bool {
        let mut joined = self.joined.iter();
        joined.all(|(run, into)| runs.counts_as(*run) == *into)
    }

    /// Whether no other session counts elsewhere by what came but those that `marks` leads to: what started
    /// did so by itself, and took nothing in, and what came of the rest left each session where it stood.
    fn is_alone(&self, marks: &Marks, runs: Runs<'_>) -> bool {
        let tree = runs.tree;
        let mut agents = marks.agents.clone();
        for session in &marks.fresh {
            let Some((_, agent)) = tree.run_and_agent(*session) else {
                return false;
            };
            agents.insert(agent);
        }
        let stands = |agent: &AgentId| {
            let is_new = marks.owners.contains(agent);
            let sessions = tree.sessions(*agent);
            let mut before = (sessions.iter()).filter(|one| !marks.fresh.contains(&one.id));
            if is_new {
                tree.joined(*agent) == *agent && before.next().is_none()
            } else {
                before.all(|one| self.knows(one.id, tree))
            }
        };
        // One that started before may have stood under another run.
        let is_own = |run: &RunId| {
            let is_known = self.runs.contains_key(run);
            !is_known && runs.counts_as(*run) == *run && runs.absorbed(*run).is_empty()
        };
        agents.iter().all(stands)
            && marks.started.iter().all(is_own)
            && marks.again.iter().all(|session| self.knows(*session, tree))
    }

    /// Whether the keeper knows a session under the agent under which it stands now.
    fn knows(&self, session: SessionId, tree: &Tree) -> bool {
        let known = self.rests.get(&session).and_then(|rests| rests.own);
        known.is_some() && known == own_of(tree, session)
    }

    /// The runs that the keeper let go of and that an ask may name again: the one of a session that an event
    /// speaks of, one that stands again, one that starts again, and each above one of these or above one that
    /// starts. `None` where the keeper let go of a run below one of them, or below one that starts: it no
    /// longer knows which one.
    fn gone(&self, marks: &Marks, runs: Runs<'_>) -> Option<BTreeSet<RunId>> {
        let of_sessions = (marks.sessions.iter())
            .filter_map(|session| runs.tree.run_and_agent(*session))
            .flat_map(|(run, _)| runs.line(run));
        let of_started = marks.started.iter().flat_map(|run| runs.line(*run));
        let standing = marks.places.then(|| needed(runs));
        let is_gone = |run: &RunId| {
            let is_whole = self.runs.get(run).is_some_and(|of| of.whole);
            // One that starts was not here before, but for one that folded and starts again.
            let is_new = marks.started.contains(run) && !marks.back;
            !is_whole && !is_new && runs.started(*run).is_some()
        };
        let asked = (of_sessions.chain(of_started)).chain(standing.into_iter().flatten());
        let gone: BTreeSet<RunId> = asked.filter(is_gone).collect();
        let is_past = |run: &RunId| self.past.contains(run);
        (!gone.iter().chain(&marks.started).any(is_past)).then_some(gone)
    }

    /// Reads every line, and lets go of what no ask can need. The start of a run is no bound: a request may
    /// be older than it, as where the run opened around a session that was there before.
    fn read_anew(
        &mut self,
        read: &BTreeSet<SessionId>,
        state: &Projected<'_>,
        runs: Runs<'_>,
    ) -> Result<(), Problem> {
        let (needed, zone) = (needed(runs), state.cost.zone());
        let from = day_before(state);
        let lines = state.cost_lines(None, None)?;
        *self = Self {
            from: Some(from),
            accounts: state.world.accounts.clone(),
            ..Self::default()
        };
        for run in needed {
            self.runs.entry(run).or_default().whole = true;
        }
        let mut of: BTreeMap<SessionId, Vec<CostLine>> = BTreeMap::new();
        for one in lines {
            of.entry(one.session).or_default().push(one);
        }
        for (session, lines) in of {
            self.put(session, lines, zone, runs);
        }
        let sessions = state.cost.chains().map(|(session, _)| session);
        for session in sessions.chain(read) {
            self.note(*session, state);
        }
        // Lines of runs that ended before came with those of the runs that stand.
        self.let_go(from, state, runs);
        Ok(())
    }

    /// Reads the lines of the sessions that `marks` names, of those that count elsewhere since, and of the
    /// runs `gone`, which the keeper let go of ([`Keeper::gone`]).
    fn read_moved(
        &mut self,
        marks: &mut Marks,
        gone: &BTreeSet<RunId>,
        read: &BTreeSet<SessionId>,
        state: &Projected<'_>,
        runs: Runs<'_>,
    ) -> Result<(), Problem> {
        let tree = state.tree;
        let mut sessions = std::mem::take(&mut marks.sessions);
        let mut agents = std::mem::take(&mut marks.agents);
        // What folded since the log spoke of it, and what folded of a run that is asked for again.
        let mut folded = sessions.clone();
        for run in gone {
            for run in [*run].into_iter().chain(runs.absorbed(*run)) {
                let of_run = rows::sessions_of_cost_in(state, run)?.into_iter();
                folded.extend(of_run.filter(|session| !self.of.contains_key(session)));
            }
        }
        for run in &marks.started {
            agents.extend(tree.agents(*run).into_iter().map(|node| node.agent.id));
            if !tree.holds(&Key::Run(*run)) {
                folded.extend(rows::sessions_of_cost_in(state, *run)?);
            }
        }
        for agent in agents {
            sessions.extend(self.named_in.get(&agent).into_iter().flatten());
            sessions.extend(tree.sessions(agent).into_iter().map(|session| session.id));
        }
        if marks.places {
            let moved =
                (self.rests.iter()).filter(|(session, rests)| !rests.stands(tree, **session));
            sessions.extend(moved.map(|(session, _)| *session));
        }
        if marks.back {
            // Of what folded nobody noted what it rests on, and what a session gave went with its runs.
            let of_cost = state.cost.chains().map(|(session, _)| session).chain(read);
            let is_here = |session: &SessionId| {
                self.rests.contains_key(session) && self.of.contains_key(session)
            };
            sessions.extend(of_cost.filter(|session| !is_here(session)));
        }
        for run in marks.started.iter().chain(gone) {
            self.runs.entry(*run).or_default().whole = true;
            self.link(*run, runs);
        }
        // What a session that folded gave stays as it was, where its rows say no other thing. The
        // projections hold nothing of it, and something of every other one that gave or gives a line.
        let stands =
            |session: &SessionId| gives(state, *session) || tree.run_and_agent(*session).is_some();
        sessions.retain(stands);
        for session in folded.into_iter().filter(|session| !stands(session)) {
            let lines = rows::cost_lines_of_session(state, session)?;
            if !lines.is_empty() {
                self.put(session, lines, state.cost.zone(), runs);
            }
        }
        let mut of: BTreeMap<SessionId, Vec<CostLine>> = BTreeMap::new();
        for one in views::cost_lines_of_sessions(state, &sessions) {
            of.entry(one.session).or_default().push(one);
        }
        for session in sessions {
            let lines = of.remove(&session).unwrap_or_default();
            self.put(session, lines, state.cost.zone(), runs);
            self.note(session, state);
        }
        if marks.places {
            self.link_all(runs);
        }
        Ok(())
    }

    /// Notes what the lines of a session rest on, where it stands somewhere or has something of cost.
    fn note(&mut self, session: SessionId, state: &Projected<'_>) {
        if gives(state, session) || own_of(state.tree, session).is_some() {
            let rests = Rests::of(state, session);
            for agent in rests.others.keys() {
                self.named_in.entry(*agent).or_default().insert(session);
            }
            self.rests.insert(session, rests);
        }
    }

    /// Notes what stands above a run.
    fn link(&mut self, run: RunId, runs: Runs<'_>) {
        let mut at = run;
        while let Above::Run(over) = runs.above(at) {
            let named = runs.started(at).and_then(|run| run.parent);
            if let Some(named) = named.filter(|named| *named != over) {
                self.joined.insert(named, over);
            }
            if !self.below.entry(over).or_default().insert(at) {
                break;
            }
            at = over;
        }
    }

    /// Notes anew what stands above each run that is here, since a run may stand elsewhere than before once
    /// a session of it, or of one above it, joins another one or no longer does.
    fn link_all(&mut self, runs: Runs<'_>) {
        self.below.clear();
        self.joined.clear();
        let here: Vec<RunId> = self.runs.keys().copied().collect();
        for run in here {
            self.link(run, runs);
        }
    }

    /// Puts what the lines of a session give in the place of what they gave.
    fn put(&mut self, session: SessionId, lines: Vec<CostLine>, zone: &Zone, runs: Runs<'_>) {
        self.take_out(session);
        let gave: Vec<Gave> = lines.into_iter().map(|line| Gave::of(line, zone)).collect();
        for (n, one) in gave.iter().enumerate() {
            self.link(one.run, runs);
            let of = (session, n);
            let run = self.runs.entry(one.run).or_default();
            run.sessions.insert(session);
            run.group.put(of, &one.what);
            if self.from.is_some_and(|from| one.day < from) {
                continue;
            }
            let day = self.days.entry(one.day).or_default();
            let of_run = day.runs.entry(one.run).or_default();
            of_run.entry(one.project).or_default().put(of, &one.what);
            let of_project = day.projects.entry(one.project).or_default();
            of_project.put(of, &one.what);
            if let Some(account) = one.account {
                let of_account = day.accounts.entry(account).or_default();
                of_account.put(of, &one.what);
            }
        }
        if !gave.is_empty() {
            self.of.insert(session, gave);
        }
    }

    /// Takes out what the lines of a session gave.
    fn take_out(&mut self, session: SessionId) {
        for (n, one) in (self.of.remove(&session).into_iter().flatten()).enumerate() {
            let of = (session, n);
            if let Some(run) = self.runs.get_mut(&one.run) {
                run.sessions.remove(&session);
                run.group.take_out(of, &one.what);
            }
            // A day that was let go of is not among them.
            let Some(day) = self.days.get_mut(&one.day) else {
                continue;
            };
            let of_run = day.runs.get_mut(&one.run);
            let of_run = of_run.and_then(|of| of.get_mut(&one.project));
            let of_project = day.projects.get_mut(&one.project);
            let of_account = one
                .account
                .and_then(|account| day.accounts.get_mut(&account));
            for group in [of_run, of_project, of_account].into_iter().flatten() {
                group.take_out(of, &one.what);
            }
        }
    }

    /// Forgets the days before `from`, and the sessions whose lines are all older and count in no run that
    /// is needed.
    fn let_go(&mut self, from: Day, state: &Projected<'_>, runs: Runs<'_>) {
        let needed = needed(runs);
        let is_needed = |run: RunId| runs.line(run).iter().any(|run| needed.contains(run));
        let is_old = |gave: &Gave| gave.day < from && !is_needed(gave.run);
        let old: Vec<SessionId> = (self.of.iter())
            .filter(|(_, gave)| gave.iter().all(is_old))
            .map(|(session, _)| *session)
            .collect();
        for session in old {
            for gave in self.of.get(&session).into_iter().flatten() {
                let above = runs.line(gave.run).into_iter();
                self.past.extend(above.filter(|run| *run != gave.run));
            }
            self.take_out(session);
        }
        self.from = Some(from);
        self.days.retain(|day, _| *day >= from);
        for (run, of) in &mut self.runs {
            of.whole &= is_needed(*run);
        }
        self.runs
            .retain(|_, of| of.whole || !of.sessions.is_empty());
        self.rests.retain(|session, _| gives(state, *session));
        let rests = &self.rests;
        self.named_in.retain(|_, sessions| {
            sessions.retain(|session| rests.contains_key(session));
            !sessions.is_empty()
        });
        self.link_all(runs);
    }

    /// A run, each that counts as it and each below one of them, each once.
    fn with_below(&self, run: RunId, runs: Runs<'_>) -> BTreeSet<RunId> {
        let mut found = BTreeSet::new();
        let mut next = vec![run];
        while let Some(run) = next.pop() {
            if found.insert(run) {
                next.extend(runs.absorbed(run));
                next.extend(self.below.get(&run).into_iter().flatten());
            }
        }
        found
    }
}

impl Kept<'_> {
    /// What the places that are asked for have spent, at the prices of the ask, or `None` where the keeper
    /// lacks a part of it: a day before those that it holds, or a run that it let go of or never knew. Nor
    /// does it answer from a fold that took a join with it until the next batch.
    pub fn spends(&self, asked: Asked<'_>, runs: Runs<'_>, prices: Prices<'_>) -> Option<Spends> {
        let keeper = self.0;
        keeper.from.filter(|from| asked.day >= *from)?;
        let is_whole = |run: &RunId| keeper.runs.get(run).is_some_and(|of| of.whole);
        if !asked.runs.iter().all(is_whole) || !keeper.is_joined(runs) {
            return None;
        }
        let mut spends = Spends::default();
        let mut rates: BTreeMap<Option<String>, (Option<DialSetting>, Rates)> = BTreeMap::new();
        let mut put = |place: Place, group: &Group| {
            let open = group.open.iter().map(|(name, open)| {
                let (model, rates) = rates.entry(name.clone()).or_insert_with(|| {
                    let line = open.lines.values().next();
                    let model = line.and_then(|line| line.model.clone());
                    let rates = prices.rates(model.as_ref());
                    (model, rates)
                });
                (model.clone(), open.at(rates))
            });
            spends.put((place, asked.day), group.money, open, prices);
        };
        for run in asked.runs {
            for one in keeper.with_below(*run, runs) {
                if let Some(of) = keeper.runs.get(&one) {
                    put(Place::Run(*run), &of.group);
                }
            }
        }
        let Some(day) = keeper.days.get(&asked.day) else {
            return Some(spends);
        };
        for (project, group) in &day.projects {
            let over = asked.held.over(*project);
            for asked in asked.projects.iter().filter(|asked| over.contains(asked)) {
                put(Place::Project(*asked), group);
            }
        }
        // The work of a few runs is held by more projects than the one of the run and those above it.
        for run in asked.held.runs_beside() {
            let of_run = [run].into_iter().chain(runs.absorbed(run));
            for (project, group) in of_run.filter_map(|run| day.runs.get(&run)).flatten() {
                let over = asked.held.over(*project);
                let held = asked.held.of(run, *project);
                let beside = |asked: &&ProjectId| held.contains(asked) && !over.contains(asked);
                for asked in asked.projects.iter().filter(beside) {
                    put(Place::Project(*asked), group);
                }
            }
        }
        for (account, group) in &day.accounts {
            put(Place::Account(*account), group);
        }
        Some(spends)
    }

    /// The projects whose work of a day spent something.
    pub fn projects_on(&self, day: Day) -> impl Iterator<Item = ProjectId> {
        let of_day = self.0.days.get(&day).into_iter();
        let spent = |group: &Group| group.money > 0 || !group.open.is_empty();
        let projects = of_day.flat_map(|of| &of.projects);
        projects.filter_map(move |(project, group)| spent(group).then_some(*project))
    }
}

/// Whether the projection of cost holds something of a session.
fn gives(state: &Projected<'_>, session: SessionId) -> bool {
    state.cost.chain(session).is_some() || state.cost.status_cost(session).is_some()
}

/// The agent that a session stands under, and where that one counts, or `None` where the session counts
/// nowhere: its own start, the one of the agent or the one of its run did not come.
fn own_of(tree: &Tree, session: SessionId) -> Option<(AgentId, Counts)> {
    let (_, agent) = tree.run_and_agent(session)?;
    Some((agent, counts(tree, agent)?))
}

/// Where the work of an agent counts by the lines of cost, or `None` where they know no such agent: it
/// joined another one, or its start or the one of its run did not come.
fn counts(tree: &Tree, agent: AgentId) -> Option<Counts> {
    let node = tree.agent(agent).filter(|node| node.agent.id == agent)?;
    let run = tree.run(node.agent.run)?;
    Some((run.id, run.project))
}

/// The runs that the tree holds, and each above one of them: a budget of one of these may hold new work.
fn needed(runs: Runs<'_>) -> BTreeSet<RunId> {
    let standing = runs.tree.runs().into_iter();
    standing.flat_map(|run| runs.line(run.id)).collect()
}

/// The day before the one of the reading.
fn day_before(state: &Projected<'_>) -> Day {
    const DAY: i64 = 86_400_000;
    let before = Timestamp::from_unix_millis(state.at.unix_millis() - DAY);
    state.cost.zone().day(before.unwrap_or(Timestamp::MIN))
}

#[cfg(test)]
mod tests;
