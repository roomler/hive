//! The activity of the sessions: the state of each, as its events say it, the last report of each
//! node, and the sessions that events name without a start.
//!
//! # The state of a session
//!
//! The state follows the events of the session, read in the order of their time, and of two
//! events at one time in the order of their kinds ([`rank`]), and then of their ids. So it depends
//! on the set of events and never on the order in which they came. The rules are those that the
//! reference reading of the test kit makes (`hive_testkit::golden::standing`), which the golden
//! logs hold:
//!
//! | Event | The state from its time |
//! |---|---|
//! | `session.started` | `starting`, where no event of the session came before it |
//! | `turn.started` | `running` |
//! | `permission.requested` | `waiting`, but not where the request is over before it or a rule refused it |
//! | `permission.decided` | `running`, where the session waits and nothing else in it is open |
//! | `needs_you.raised` of a question in the session | `waiting` |
//! | `needs_you.answered` or `needs_you.expired` of that question | `running`, where the session waits and nothing else in it is open |
//! | `turn.ended` | `idle`, for the person where the turn finished and for nothing known otherwise |
//! | `session.compacted` | the state before it, since the compaction |
//! | `session.ended` | `ended` |
//! | `session.resumed` | `idle` for nothing known: the end is taken back |
//!
//! # What else is open
//!
//! Two calls of a session can wait for the person at once, as those of its agent and of a worker in it.
//! So a decision or an answer moves the state only where no request of another call and no question is
//! open. Where one is, the move is held back until the last of them closes, and the state is `running`
//! from then. What is open counts from the last event that moved the state to another one than `waiting`:
//! the start and the end of a turn close all of it.
//!
//! A request is open only where it names its call, since nothing pairs another one with its decision. It
//! closes by the first of these, whatever order their times have:
//!
//! - the decision or the end of its call. A decision that names no call closes every request;
//! - an answer to the item that asks it, an expiry or a withdrawal of that item. The person refuses a call
//!   through Hive, and no source writes a decision of that where the harness sends no telemetry;
//! - the end of the agent that asked, as of a worker in the session.
//!
//! A request whose call or item was over at an earlier time moves nothing, and neither does one that a rule of
//! Hive refused: the harness has its answer and asks nobody. That refusal is a `rule.decided` at the point of a
//! permission. It names no call, and has the time and the agent of its request, by which the two are paired. It
//! does not count where the shim took it back, by a decision of the same rule that was not applied, nor for a
//! request whose item was raised, since the person is asked then.
//!
//! A session never waits longer by this than to the end of its turn. Where the last open request closes with
//! no decision, since its call or its agent ended or its item was withdrawn, the state is `running` as well,
//! but not where a request that names no call came beside it.
//!
//! # Two events at one time
//!
//! Of a request of a permission and a decision of the harness id of that request at one time, the
//! decision moves the state after the request, whatever the order of the kinds says: the harness
//! asked and was answered within one millisecond. Where several requests of that harness id have
//! that time, the decision follows the last of them, by its place in the order. A decision that
//! names no harness id, or none that a request at its time names, keeps the order of its kind, so
//! a decision and a request of another id at one time leave the session waiting.
//!
//! An answer moves the session of its question, whatever session its own event names, and is kept
//! by its item until the question comes. Where two events raise one item as a question, the
//! earlier, by time and then by id, says its session.
//!
//! The tree then adds what needs more than the events of one session ([`super::Tree::state`] and
//! [`super::Tree::states`]):
//!
//! - **The ends as the tree has them.** An end that says how the session ended moves the state to
//!   `ended`, and the end `lost` that Hive presumed does so only where it is the end that stands,
//!   since an end that the harness reported stands over it whenever that came. Nothing moves the
//!   state after the end that stands. Where no end stands, since the session went on after the
//!   last one by an event that moves no state, such as a call of a tool, the session is `idle`
//!   for nothing known from that event, as after a resume.
//! - **Workers.** A turn of a worker that finished waits for nothing known, since its agent hands
//!   its work to the agent that started it.
//! - **Lost.** A session that has not ended is `lost` where its node no longer reports: since the
//!   last report of the node and the time that a node counts as online after it, or since the
//!   start of the session where the node never reported.
//!
//! # The state that is kept
//!
//! An answer asks for the last state of a session and for none before it, again and again, and the
//! fold of its moves takes as long as the session is. So the last state that they gave is kept beside
//! them for each session that was asked for ([`Activity::last_step`]). It is dropped as soon as what
//! it is made of changes: a move of the session that comes or goes, whatever its time, and any
//! question or answer, which can move a session that its own event does not name. The ends as the tree
//! has them are no part of the activity, so the state is kept with the ends that it was made by, and
//! made again by others.
//!
//! One move leaves it as it is: a decision, or what ends a call, an agent or an item, that is later than
//! every move before it, where the session does not wait. Such a move closes what is open and starts
//! nothing, and no request that came before it reads it. A session at work ends a call every few
//! seconds, and its state would else be made anew each time.
//!
//! `compacting` comes from no event, since no kind says that a compaction began, and no session
//! is idle for its workers, since no event says that an agent waits for them.
//!
//! # The last report of a node
//!
//! The newest time of an event at the node from a source other than `hive` that names a session
//! or names no run. An event of a run or an agent without a session, such as `agent.finished`, is
//! the record of the tree and no report of the node.
//!
//! # Lost and idle
//!
//! A session that has not ended is lost where its node is not online, and idle or in a turn as its
//! events say where it is ([`Online`]). A node is online for a time after its last report, a
//! setting of the daemon, and the node of the daemon that asks is online for as long as it
//! answers: an idle session there sends nothing, and its node still reports it. A session of that
//! node that the daemon finds gone ends by the end `lost` that the daemon writes, at the last time
//! that the session showed life (`crate::ingest::ends`), and shows as ended, with that end. No clock is read: the time of the
//! answer is given.

use core::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use hive_core::event::rule::{Asked, By, Done};
use hive_core::event::{Data, Event, ReadEvent, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::RuleName;
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::spine::{EndCause, TurnEndCause};
use hive_core::time::{Duration, Timestamp};
use uuid::Uuid;

use super::drop_from;
use super::top::Top;
use crate::contract::{Projection, Reads, Stored};
use crate::log::fold::Group;

/// The stored name of the point at which a rule decides on the request of a permission, as `hive_rules::points`
/// has it.
const BEFORE_ASK: &str = "permission.before_ask";

/// When a node counts as online, which tells a session that is lost from one that is idle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Online {
    /// How long a node counts as online after its last report: a setting of the daemon, and the
    /// hour that the bench of the kit states in a replay.
    pub after_report: Duration,
    /// The node of the daemon that asks, online for as long as it answers. `None` reads every node
    /// by its reports alone, as the reference reading of the kit does.
    pub here: Option<NodeId>,
}

/// What a session waits for, where it is idle.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Idle {
    /// The person: its turn finished, and the next prompt is the person's.
    Person,
    /// Nothing that an event says.
    Unknown,
}

/// The state of a session (`docs/concepts/session.md`, states). The API shows it as
/// `SessionState`, with `Idle` and what it waits for as its `idle_for`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum State {
    /// Started, before its first prompt.
    Starting,
    /// In a turn.
    Running,
    /// Between turns.
    Idle(Idle),
    /// In a turn, waiting for a permission or for the answer to a question.
    Waiting,
    /// Compacting its context: no event says it yet.
    Compacting,
    /// Ended.
    Ended,
    /// Its node no longer reports it, and nothing says how it ended.
    Lost,
}

/// A state and since when the session is in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StateAt {
    /// The state.
    pub state: State,
    /// Since when.
    pub since: Timestamp,
}

/// One event that moves the state of a session, where it stands in the order of the session.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Move {
    at: Timestamp,
    rank: u8,
    id: Uuid,
    what: What,
    /// What it is about, where what is open in the session depends on that.
    about: Option<About>,
}

/// What an event is about that opens or closes something in its session.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum About {
    /// The call of this harness id, with the agent that asked, for a request.
    Call(ExternalId, Option<AgentId>),
    /// The agent that ended.
    Agent(AgentId),
    /// The item that was raised, answered, or is over.
    Item(NeedsYouId),
    /// The agent that asked for a permission and named no call.
    Asker(AgentId),
    /// The rule that refused a permission, with its project and the agent that asked.
    Rule(Box<(RuleName, Option<ProjectId>, Option<AgentId>)>),
}

impl About {
    /// The harness id of the call.
    fn call(&self) -> Option<&ExternalId> {
        match self {
            Self::Call(call, _) => Some(call),
            Self::Agent(_) | Self::Item(_) | Self::Asker(_) | Self::Rule(_) => None,
        }
    }

    /// The agent that asked for a permission.
    fn asker(&self) -> Option<AgentId> {
        match self {
            Self::Call(_, agent) => *agent,
            Self::Asker(agent) => Some(*agent),
            Self::Rule(rule) => rule.2,
            Self::Agent(_) | Self::Item(_) => None,
        }
    }

    /// What the data of an event is about.
    fn of(event: &Event) -> Option<Self> {
        let call = |call: &Option<ExternalId>, agent| Some(Self::Call(call.clone()?, agent));
        match &event.data {
            Data::PermissionRequested(requested) => {
                call(&requested.harness_id, event.agent).or_else(|| event.agent.map(Self::Asker))
            }
            Data::RuleDecided(decided) => {
                let rule = (decided.rule.clone(), decided.project, event.agent);
                Some(Self::Rule(Box::new(rule)))
            }
            Data::PermissionDecided(decided) => call(&decided.harness_id, None),
            Data::ToolFinished(finished) => call(&finished.harness_id, None),
            Data::AgentFinished(_) => event.agent.map(Self::Agent),
            Data::NeedsYouRaised(item) => Some(Self::Item(item.id)),
            Data::NeedsYouAnswered(answered) => Some(Self::Item(answered.item)),
            Data::NeedsYouExpired(expired) => Some(Self::Item(expired.item)),
            Data::NeedsYouWithdrawn(withdrawn) => Some(Self::Item(withdrawn.item)),
            _ => None,
        }
    }
}

/// What an event says of the state of its session.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum What {
    Started,
    TurnStarted,
    TurnEnded {
        finished: bool,
    },
    Requested,
    Decided,
    Raised,
    Answered,
    Compacted,
    Ended {
        lost: bool,
    },
    Resumed,
    /// The call, the agent or the cause of the item that it is about is over. It moves a session only where
    /// it closes what is open there.
    Over,
    /// A rule refused the request of its time and its agent, by the daemon or by the shim.
    Refused {
        by_shim: bool,
    },
    /// The shim took back what the daemon refused by that rule.
    TakenBack,
}

/// Which ends of a session move its state, in a fold of its moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Ends {
    /// Every end, as the table of the module doc says.
    All,
    /// The ends as the tree has them: every end that says how the session ended, and the end
    /// `lost` only where it is the end that stands, at this point (its time and its id), where one
    /// stands. Nothing moves the state after the end that stands.
    Tree(Option<(Timestamp, Uuid)>),
}

/// What an event says of the state of its session, where it says something: the kinds of the
/// table of the module doc. A needs-you item moves a state only where it is a question.
fn what(data: &Data) -> Option<What> {
    Some(match data {
        Data::SessionStarted(_) => What::Started,
        Data::TurnStarted(_) => What::TurnStarted,
        Data::TurnEnded(data) => What::TurnEnded {
            finished: matches!(data.cause, TurnEndCause::Finished {}),
        },
        Data::PermissionRequested(_) => What::Requested,
        Data::PermissionDecided(_) => What::Decided,
        Data::NeedsYouRaised(item) if matches!(item.kind, NeedsYouKind::Question {}) => {
            What::Raised
        }
        Data::NeedsYouAnswered(_) | Data::NeedsYouExpired(_) => What::Answered,
        Data::SessionCompacted(_) => What::Compacted,
        Data::SessionEnded(data) => What::Ended {
            lost: matches!(data.cause, EndCause::Lost {}),
        },
        Data::SessionResumed(_) => What::Resumed,
        Data::ToolFinished(finished) if finished.harness_id.is_some() => What::Over,
        Data::AgentFinished(_) | Data::NeedsYouWithdrawn(_) => What::Over,
        Data::RuleDecided(decided)
            if decided.point.as_str() == BEFORE_ASK && decided.asked == Asked::Deny =>
        {
            let by_shim = decided.by == Some(By::Shim);
            match decided.done {
                Done::Applied | Done::Unreached => What::Refused { by_shim },
                Done::Unable if by_shim => What::TakenBack,
                Done::Unable => return None,
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
thread_local! {
    /// How often a last state was made of all the moves of a session on this thread
    /// ([`Activity::last_step`]), which a test counts.
    pub(super) static MADE: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// How many of the last reports of a node are kept. The end of a turn that the transcript gives
/// again moves its last events back by some seconds, all at once, and where every report that is
/// kept went so, only the whole log says which was the last.
const REPORTS: usize = 64;

/// The activity of every session and node that the log holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Activity {
    /// The events of each session that move its state, in their order.
    moves: BTreeMap<SessionId, BTreeSet<Move>>,
    /// What each needs-you item asks in a session, a question or a permission: the earliest event that raised
    /// it so, by its time and its id, and its session, with the few after it.
    questions: BTreeMap<NeedsYouId, Top<Reverse<Raised>>>,
    /// The items of [`Activity::questions`] by the session that each asks in.
    asked: BTreeMap<SessionId, BTreeSet<NeedsYouId>>,
    /// The answers to each needs-you item, kept by the item whether or not its question came, so
    /// that an answer that came first moves its session once the question comes.
    answers: BTreeMap<NeedsYouId, BTreeSet<Move>>,
    /// The answers of [`Activity::answers`] by the session that the envelope of each names, or
    /// else its run, so that each folds with its group (`super::fold`).
    answered: BTreeMap<Part, BTreeSet<(NeedsYouId, Move)>>,
    /// The answers of [`Activity::answers`] whose envelope names neither a session nor a run, by
    /// their item. No group holds them, so the end of every fold forgets each whose item no
    /// question in memory asks ([`Activity::forget_loose`]), whether or not a group folds.
    loose: BTreeMap<NeedsYouId, BTreeSet<Move>>,
    /// The last reports of each node, the latest first.
    reports: BTreeMap<NodeId, Top<Timestamp, REPORTS>>,
    /// The sessions that an event names.
    named: BTreeSet<SessionId>,
    /// The sessions whose start the log holds.
    started: BTreeSet<SessionId>,
    /// The last states that the moves gave (the module doc, The state that is kept).
    kept: Kept,
}

/// The last state that the moves of a session gave.
#[derive(Clone, Copy)]
struct Last {
    /// The ends that it was made by.
    ends: Ends,
    /// The state, or `None` where no move gave one.
    step: Option<StateAt>,
    /// The time of the latest move that it was made of.
    to: Option<Timestamp>,
}

/// The last state of each session that was asked for since its moves last changed. It says nothing
/// that the moves do not say, so it is no part of what the activity is: two that hold the same moves
/// are equal, and a copy begins with none.
#[derive(Default)]
struct Kept(Mutex<BTreeMap<SessionId, Last>>);

impl Clone for Kept {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for Kept {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Kept {}

impl core::fmt::Debug for Kept {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("Kept")
    }
}

impl Kept {
    /// What is kept of a session, where it was made by `ends`.
    fn get(&self, session: SessionId, ends: Ends) -> Option<Last> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(&session).copied().filter(|last| last.ends == ends)
    }

    fn put(&self, session: SessionId, last: Last) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.insert(session, last);
    }

    fn all(&mut self) -> &mut BTreeMap<SessionId, Last> {
        self.0.get_mut().unwrap_or_else(PoisonError::into_inner)
    }

    /// Drops what is kept of a session that `moved` comes to, but where that leaves its state as it is.
    fn comes(&mut self, session: SessionId, moved: &Move) {
        let kept = self.all();
        let Some(last) = kept.get_mut(&session) else {
            return;
        };
        let closes = matches!(moved.what, What::Decided | What::Over);
        let waits = last.step.is_some_and(|step| step.state == State::Waiting);
        if closes && !waits && last.to.is_some_and(|to| to < moved.at) {
            last.to = Some(moved.at);
        } else {
            kept.remove(&session);
        }
    }

    /// Drops what is kept of a session.
    fn drop_of(&mut self, session: SessionId) {
        self.all().remove(&session);
    }

    /// Drops all of it, as a question or an answer changed: which sessions it moves is what those say.
    fn drop_all(&mut self) {
        self.all().clear();
    }
}

/// An event that raised an item as a question or for a permission: its time, its id, its session, and the
/// request of the permission.
type Raised = (Timestamp, Uuid, SessionId, Option<Uuid>);

/// What events outside a group say of the questions of the group ([`Activity::others_of`]).
#[derive(Default)]
pub(super) struct Others {
    /// The events of other groups that raised one of its items as a question.
    raised: Vec<(NeedsYouId, Raised)>,
    /// The answers to its items whose envelope names no run and no session of the group.
    answers: Vec<(NeedsYouId, Move)>,
    /// Those of them whose envelope names neither.
    loose: Vec<(NeedsYouId, BTreeSet<Move>)>,
}

/// What the envelope of an answer names, by which the answer folds: its session, or else its run.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Part {
    Session(SessionId),
    Run(RunId),
}

/// The session that an event moves: the one of its envelope, or the one that a worker ended in, which the end of
/// an agent names in its data.
fn moves_in(event: &Event) -> Option<SessionId> {
    let worker = || match &event.data {
        Data::AgentFinished(finished) => finished.worker.as_ref().map(|worker| worker.session),
        _ => None,
    };
    event.session.or_else(worker)
}

/// The place of a kind among the events of one session at one time: a start before what happens
/// in it, an answer before the decision that it brings, a request before the item that it raises,
/// a compaction before the end of its turn, the end of a turn before the end of the session, and
/// a resume after an end. It is the order in which every golden log holds two events of one
/// session at one time. A kind that moves no state has the last place.
pub fn rank(kind: &str) -> u8 {
    match kind {
        "session.started" => 0,
        "needs_you.answered" | "needs_you.expired" => 1,
        "permission.decided" => 2,
        "turn.started" => 3,
        "permission.requested" => 4,
        "needs_you.raised" => 5,
        "session.compacted" => 6,
        "turn.ended" => 7,
        "session.ended" => 8,
        "session.resumed" => 9,
        _ => u8::MAX,
    }
}

/// Takes out the move that an event gave, whose new text states the time `near`. The two texts of an
/// event state times close to each other, so it is looked for from there on to both sides, past a
/// few moves and not through all of a long session. Only where the earlier text moved nothing are
/// all of them looked at. Says whether one was there.
fn move_back(moves: &mut BTreeSet<Move>, near: Timestamp, id: Uuid) -> bool {
    let from = Move {
        at: near,
        rank: 0,
        id: Uuid::nil(),
        what: What::Started,
        about: None,
    };
    let mut before = moves.range(..&from).rev();
    let mut after = moves.range(&from..);
    let found = loop {
        let next = [before.next(), after.next()];
        if next == [None, None] {
            break None;
        }
        if let Some(moved) = (next.into_iter().flatten()).find(|moved| moved.id == id) {
            break Some(moved.clone());
        }
    };
    found.is_some_and(|moved| moves.remove(&moved))
}

/// The moves of a session in the order of the module doc: by time, then by the rank of the kind and
/// the id, with a decision of a permission moved to just after the last request of its harness id
/// at its time.
fn in_order(mut moves: Vec<&Move>) -> Vec<&Move> {
    moves.sort_unstable();
    let mut asked: BTreeMap<(Timestamp, &ExternalId), (u8, Uuid)> = BTreeMap::new();
    for moved in &moves {
        let call = moved.about.as_ref().and_then(About::call);
        if let (What::Requested, Some(call)) = (moved.what, call) {
            // In sorted order, so the last request of a call at a time is kept.
            asked.insert((moved.at, call), (moved.rank, moved.id));
        }
    }
    if asked.is_empty() {
        return moves;
    }
    let place = |moved: &Move| {
        let request = (moved.what == What::Decided)
            .then_some(moved.about.as_ref())
            .flatten()
            .and_then(About::call)
            .and_then(|call| asked.get(&(moved.at, call)));
        match request {
            Some((rank, id)) => (moved.at, *rank, *id, true),
            None => (moved.at, moved.rank, moved.id, false),
        }
    };
    moves.sort_by_cached_key(|moved| place(moved));
    moves
}

/// The time and the agent of each request that a rule refused, where no shim took the refusal back.
fn refused(moves: &[&Move]) -> BTreeSet<(Timestamp, Option<AgentId>)> {
    let back: BTreeSet<_> = (moves.iter())
        .filter(|moved| moved.what == What::TakenBack)
        .map(|moved| (moved.at, &moved.about))
        .collect();
    (moves.iter())
        .filter(|moved| match moved.what {
            What::Refused { by_shim } => by_shim || !back.contains(&(moved.at, &moved.about)),
            _ => false,
        })
        .map(|moved| (moved.at, moved.about.as_ref().and_then(About::asker)))
        .collect()
}

/// What is open in a session as its moves are read in their order (the module doc, What else is open).
#[derive(Default)]
struct Open<'a> {
    /// The open requests that name their call, by the id of the event of each, with its call and its agent.
    requests: BTreeMap<Uuid, (&'a ExternalId, Option<AgentId>)>,
    /// Whether a request that names no call came since the last state that was not `waiting`.
    unnamed: bool,
    questions: BTreeSet<NeedsYouId>,
    /// Whether a decision or an answer came while something else was open.
    held: bool,
    /// The calls that the session asks for at any time, each with whether it was decided or ended so far, so
    /// that a request which comes after that by its time does not open.
    calls: BTreeMap<&'a ExternalId, bool>,
    /// The requests whose item is over, which do not open either.
    requests_over: BTreeSet<Uuid>,
}

impl<'a> Open<'a> {
    /// Nothing is open yet of a session with these moves.
    fn of(moves: &[&'a Move]) -> Self {
        let asked = moves.iter().filter(|moved| moved.what == What::Requested);
        let calls = asked.filter_map(|moved| Some((moved.about.as_ref()?.call()?, false)));
        Self {
            calls: calls.collect(),
            ..Self::default()
        }
    }

    /// Takes a request, and says whether the session waits for it.
    fn ask(&mut self, moved: &'a Move) -> bool {
        match &moved.about {
            Some(About::Call(call, agent)) => {
                if self.calls.get(call) == Some(&true) || self.requests_over.contains(&moved.id) {
                    return false;
                }
                self.requests.insert(moved.id, (call, *agent));
            }
            _ => self.unnamed = true,
        }
        true
    }

    /// Takes a decision, an answer or an end, `request` being the one that its item asks, and says whether the
    /// session goes on by it, where it waits.
    fn close(&mut self, moved: &'a Move, request: Option<Uuid>) -> bool {
        let before = self.requests.len() + self.questions.len();
        match (&moved.about, request) {
            (Some(About::Call(call, _)), _) => {
                if let Some(is_over) = self.calls.get_mut(call) {
                    *is_over = true;
                    self.requests.retain(|_, (open, _)| *open != call);
                }
            }
            (Some(About::Agent(ended)), _) => {
                self.requests.retain(|_, (_, agent)| *agent != Some(*ended));
            }
            (Some(About::Item(_)), Some(request)) => {
                self.requests.remove(&request);
                self.requests_over.insert(request);
            }
            (Some(About::Item(item)), None) => {
                self.questions.remove(item);
            }
            // A decision that names no call. No request and no decision of a rule comes here.
            (None | Some(About::Asker(_) | About::Rule(_)), _) => self.requests.clear(),
        }
        let left = self.requests.len() + self.questions.len();
        let goes_on = match (moved.what, request) {
            // An answer to a permission that the session may not have yet.
            (What::Answered, Some(_)) => false,
            (What::Over, _) => left < before && !self.unnamed,
            _ => true,
        };
        if left > 0 {
            self.held |= goes_on;
            return false;
        }
        goes_on || self.held
    }

    /// Closes all of it, as the session is in another state than `waiting`.
    fn clear(&mut self) {
        self.requests.clear();
        self.questions.clear();
        (self.unnamed, self.held) = (false, false);
    }
}

impl Activity {
    /// The state that the events of a session leave it in, by the rules of the module doc, before
    /// what the tree adds: every end moves it to `ended`. `None` where the log holds no event of
    /// the session that moves it.
    pub fn moved(&self, session: SessionId) -> Option<StateAt> {
        self.steps(session, Ends::All).last().copied()
    }

    /// Whether anything but its start and its end moved a session, whether or not it changed the
    /// state: a turn, a request or a decision of a permission, a question that was asked in it, an
    /// answer or an expiry that names it, a compaction, or a return after an end. A decision moves
    /// a state only where the session waits, so one whose request the log does not hold shows here
    /// and in no state. The end of a call or of an agent and the decision of a rule are none of them.
    pub fn moved_beyond_its_ends(&self, session: SessionId) -> bool {
        (self.moves.get(&session).into_iter().flatten()).any(|moved| {
            !matches!(
                moved.what,
                What::Started
                    | What::Ended { .. }
                    | What::Over
                    | What::Refused { .. }
                    | What::TakenBack
            )
        }) || self.answered.contains_key(&Part::Session(session))
    }

    /// The last of the states that the moves of a session give ([`Activity::steps`]), with the ends as
    /// `ends` says: the one that is kept where nothing changed that it is made of, and made of all
    /// its moves otherwise.
    pub(super) fn last_step(&self, session: SessionId, ends: Ends) -> Option<StateAt> {
        if let Some(last) = self.kept.get(session, ends) {
            debug_assert_eq!(
                last.step,
                self.steps(session, ends).last().copied(),
                "the state that is kept of a session is the one that its moves give"
            );
            return last.step;
        }
        #[cfg(test)]
        MADE.with(|made| made.set(made.get() + 1));
        let step = self.steps(session, ends).last().copied();
        let to = self.moves_of(session).map(|moved| moved.at).max();
        self.kept.put(session, Last { ends, step, to });
        step
    }

    /// What moves a session: its moves, and the answers to the questions that were asked in it.
    fn moves_of(&self, session: SessionId) -> impl Iterator<Item = &Move> {
        let answers = (self.asked.get(&session).into_iter().flatten())
            .filter_map(|item| self.answers.get(item))
            .flatten();
        (self.moves.get(&session).into_iter().flatten()).chain(answers)
    }

    /// The states that the moves of a session give, one after another, in the order of the module
    /// doc: each move that changes the state, or since when it holds, gives the next, with the
    /// ends as `ends` says.
    pub(super) fn steps(&self, session: SessionId, ends: Ends) -> Vec<StateAt> {
        let moves: Vec<&Move> = self.moves_of(session).collect();
        let mut steps: Vec<StateAt> = Vec::new();
        let mut open = Open::of(&moves);
        let refused = refused(&moves);
        let is_refused = |moved: &Move| {
            let asker = moved.about.as_ref().and_then(About::asker);
            refused.contains(&(moved.at, asker)) && !self.is_raised(session, moved.id)
        };
        for moved in in_order(moves) {
            let now = steps.last().map(|step| step.state);
            let point = (moved.at, moved.id);
            let state = match moved.what {
                What::Started => now.is_none().then_some(State::Starting),
                What::TurnStarted => Some(State::Running),
                What::TurnEnded { finished: true } => Some(State::Idle(Idle::Person)),
                What::TurnEnded { finished: false } | What::Resumed => {
                    Some(State::Idle(Idle::Unknown))
                }
                What::Requested => {
                    (!is_refused(moved) && open.ask(moved)).then_some(State::Waiting)
                }
                What::Refused { .. } | What::TakenBack => None,
                What::Raised => {
                    if let Some(About::Item(item)) = moved.about {
                        open.questions.insert(item);
                    }
                    Some(State::Waiting)
                }
                What::Decided | What::Answered | What::Over => {
                    let goes_on = open.close(moved, self.request_of(moved));
                    (goes_on && now == Some(State::Waiting)).then_some(State::Running)
                }
                What::Compacted => now,
                What::Ended { lost } => match ends {
                    Ends::All => Some(State::Ended),
                    Ends::Tree(stands) => (!lost || stands == Some(point)).then_some(State::Ended),
                },
            };
            if state.is_some_and(|state| state != State::Waiting) {
                open.clear();
            }
            if let Some(state) = state {
                let step = StateAt {
                    state,
                    since: moved.at,
                };
                if steps.last() != Some(&step) {
                    steps.push(step);
                }
            }
            if ends == Ends::Tree(Some(point)) {
                break;
            }
        }
        steps
    }

    /// The last report of a node: the newest time of an event at it from a source other than
    /// `hive` that names a session or no run.
    pub fn last_report(&self, node: NodeId) -> Option<Timestamp> {
        self.reports.get(&node)?.first()
    }

    /// The sessions that an event names and whose start the log does not hold, in the order of
    /// their ids: the sessions whose start a hook missed, which the importer is asked for. A
    /// session of a group that folded is not among them (`super::fold`).
    pub fn unstarted(&self) -> Vec<SessionId> {
        self.named.difference(&self.started).copied().collect()
    }

    /// How many entries it holds: each move, question, answer by its item and by what its envelope
    /// names or by its item where it names neither a session nor a run, report of a node and
    /// session named or started.
    pub fn held(&self) -> usize {
        let moves: usize = self.moves.values().map(BTreeSet::len).sum();
        let asked: usize = self.asked.values().map(BTreeSet::len).sum();
        let answers: usize = self.answers.values().map(BTreeSet::len).sum();
        let answered: usize = self.answered.values().map(BTreeSet::len).sum();
        let loose: usize = self.loose.values().map(BTreeSet::len).sum();
        moves
            + answered
            + loose
            + self.questions.len()
            + asked
            + answers
            + self.reports.len()
            + self.named.len()
            + self.started.len()
    }

    /// Forgets a session of a group that folds (`super::fold`): its moves, the questions asked in
    /// it with their answers, and that an event named it and its start came. The last report of
    /// each node is the world, and stays.
    pub(super) fn forget_session(&mut self, session: SessionId) {
        self.moves.remove(&session);
        self.kept.drop_of(session);
        for item in self.asked.remove(&session).into_iter().flatten() {
            if self.asked_in(item) == Some(session) {
                self.questions.remove(&item);
            }
            self.answers.remove(&item);
            self.loose.remove(&item);
        }
        self.named.remove(&session);
        self.started.remove(&session);
    }

    /// Forgets the answers whose envelope names a session or a run of a group that folds.
    pub(super) fn forget_answers(&mut self, part: Part) {
        for (item, moved) in self.answered.remove(&part).into_iter().flatten() {
            self.answer_goes(item, &moved);
        }
    }

    /// Forgets each answer whose envelope names neither a session nor a run and whose item no
    /// question in memory asks: an answer to an item of no run, such as a limit, or to a question
    /// whose session folded. It moves nothing that stands, and no group holds it (`super::fold`).
    /// The activity calls it at the end of every fold, so these answers go also where nothing runs
    /// and no group folds.
    pub(super) fn forget_loose(&mut self) {
        let (questions, answers) = (&self.questions, &mut self.answers);
        self.loose.retain(|item, moves| {
            if questions.contains_key(item) {
                return true;
            }
            for moved in moves.iter() {
                drop_from(answers, *item, moved);
            }
            false
        });
    }

    /// Whether it holds anything of a session.
    pub(super) fn holds_session(&self, session: SessionId) -> bool {
        self.moves.contains_key(&session)
            || self.asked.contains_key(&session)
            || self.named.contains(&session)
            || self.answered.contains_key(&Part::Session(session))
    }

    /// Whether it holds an answer whose envelope names a run and no session.
    pub(super) fn holds_run(&self, run: RunId) -> bool {
        self.answered.contains_key(&Part::Run(run))
    }

    /// Takes a move of a session.
    fn moved_by(&mut self, session: SessionId, moved: Move) {
        self.kept.comes(session, &moved);
        self.moves.entry(session).or_default().insert(moved);
    }

    /// Takes an answer or an expiry of an item, by the item and by what its envelope names.
    fn answer(&mut self, item: NeedsYouId, moved: Move, event: &Event) {
        let part = (event.session.map(Part::Session)).or(event.run.map(Part::Run));
        if let Some(part) = part {
            let answered = self.answered.entry(part).or_default();
            answered.insert((item, moved.clone()));
        } else {
            self.loose.entry(item).or_default().insert(moved.clone());
        }
        self.answer_comes(item, moved);
    }

    /// Adds an answer to those of an item, which moves the session that the item asks in.
    fn answer_comes(&mut self, item: NeedsYouId, moved: Move) {
        self.kept.drop_all();
        self.answers.entry(item).or_default().insert(moved);
    }

    /// Takes an answer out of those of an item, which then moves no session.
    fn answer_goes(&mut self, item: NeedsYouId, moved: &Move) {
        self.kept.drop_all();
        drop_from(&mut self.answers, item, moved);
    }

    /// Takes the report of a node by one event: the newest time stands. An event from `hive`, and
    /// one that names a run and no session, reports nothing (`counts` is false).
    fn report(&mut self, event: &Event, id: Uuid) {
        let counts = event.session.is_some() || event.run.is_none();
        if !counts || event.source == Source::Hive {
            return;
        }
        self.reports
            .entry(event.node)
            .or_default()
            .take(event.at, id);
    }

    /// The session that an item asks in.
    fn asked_in(&self, item: NeedsYouId) -> Option<SessionId> {
        let Reverse((_, _, session, _)) = self.questions.get(&item)?.first()?;
        Some(session)
    }

    /// Whether an item in the session asks the person for this request.
    fn is_raised(&self, session: SessionId, request: Uuid) -> bool {
        let items = self.asked.get(&session).into_iter().flatten();
        (items.filter_map(|item| self.questions.get(item)?.first()))
            .any(|Reverse((_, _, _, asks))| asks == Some(request))
    }

    /// The request that the item of a move asks, where it is one of a permission.
    fn request_of(&self, moved: &Move) -> Option<Uuid> {
        let Some(About::Item(item)) = &moved.about else {
            return None;
        };
        let Reverse((_, _, _, request)) = self.questions.get(item)?.first()?;
        request
    }

    /// Takes an event that raised an item in a session: the earliest stands.
    fn ask(&mut self, item: NeedsYouId, raised: Raised) {
        self.kept.drop_all();
        let before = self.asked_in(item);
        let asks = self.questions.entry(item).or_default();
        asks.take(Reverse(raised), raised.1);
        self.asks_in(item, before);
    }

    /// Keeps an item by the session that it asks in now, in place of the one before.
    fn asks_in(&mut self, item: NeedsYouId, before: Option<SessionId>) {
        let now = self.asked_in(item);
        if now == before {
            return;
        }
        if let Some(before) = before {
            drop_from(&mut self.asked, before, &item);
        }
        if let Some(now) = now {
            self.asked.entry(now).or_default().insert(item);
        }
    }

    /// Takes an event that comes again in place of the earlier text of its id, which was of the
    /// same kind, the same run and the same session, and says whether what it then holds is
    /// known. It is not where the new text is one that this build does not read, since another
    /// event may name the session or not, nor where the events kept of a node or a question ran
    /// out. It looks for the earlier move of the session near the time of the new one, and walks the
    /// questions and the loose answers in memory.
    pub(super) fn take_again(&mut self, stored: &Stored) -> bool {
        let ReadEvent::Read(event) = &stored.event else {
            return false;
        };
        let id = stored.event.id();
        self.reports_back(&BTreeSet::from([id]));
        match &event.data {
            Data::NeedsYouRaised(_) => self.question_back(id),
            Data::NeedsYouAnswered(_) | Data::NeedsYouExpired(_) | Data::NeedsYouWithdrawn(_) => {
                self.answer_back(event, id);
            }
            _ => {}
        }
        // A needs-you item moves the session where its text says a question, the end of a call where its text
        // names the call, and the decision of a rule where it refuses a permission, so the text before may
        // have moved it where this one does not.
        let moves = what(&event.data).is_some()
            || matches!(
                event.data,
                Data::NeedsYouRaised(_) | Data::ToolFinished(_) | Data::RuleDecided(_)
            );
        let session = moves_in(event).filter(|_| moves);
        let is_back = session.is_some_and(|session| self.move_back_in(session, event.at, id));
        // The end of a worker names its session in its data, so the text before may have named another one.
        if !is_back && matches!(event.data, Data::AgentFinished(_)) {
            let sessions: Vec<SessionId> = self.moves.keys().copied().collect();
            for session in sessions {
                if self.move_back_in(session, event.at, id) {
                    break;
                }
            }
        }
        self.apply(stored);
        self.known()
    }

    /// Takes the move of an event out of those of a session, and says whether it was among them.
    fn move_back_in(&mut self, session: SessionId, near: Timestamp, id: Uuid) -> bool {
        let Some(moves) = self.moves.get_mut(&session) else {
            return false;
        };
        let is_back = move_back(moves, near, id);
        self.kept.drop_of(session);
        if moves.is_empty() {
            self.moves.remove(&session);
        }
        is_back
    }

    /// Whether the last report of each node and the first raise of each question are known.
    pub(super) fn known(&self) -> bool {
        self.reports.values().all(Top::known) && self.questions.values().all(Top::known)
    }

    /// Takes back the reports that some events made.
    pub(super) fn reports_back(&mut self, ids: &BTreeSet<Uuid>) {
        for reports in self.reports.values_mut() {
            ids.iter().for_each(|id| reports.take_back(*id));
        }
        self.reports.retain(|_, reports| !reports.is_empty());
    }

    /// Takes back the raise of an item that an event made.
    pub(super) fn question_back(&mut self, id: Uuid) {
        let raised: Vec<NeedsYouId> = (self.questions.iter())
            .filter(|(_, asks)| asks.holds(id))
            .map(|(item, _)| *item)
            .collect();
        for item in raised {
            self.kept.drop_all();
            let before = self.asked_in(item);
            if let Some(asks) = self.questions.get_mut(&item) {
                asks.take_back(id);
                if asks.is_empty() {
                    self.questions.remove(&item);
                }
            }
            self.asks_in(item, before);
        }
    }

    /// Takes back the answer of an event whose envelope names what that of `event` does.
    fn answer_back(&mut self, event: &Event, id: Uuid) {
        let part = (event.session.map(Part::Session)).or(event.run.map(Part::Run));
        let mut back: Vec<(NeedsYouId, Move)> = Vec::new();
        if let Some(part) = part {
            let answered = self.answered.get(&part).into_iter().flatten();
            back.extend(answered.filter(|(_, moved)| moved.id == id).cloned());
            for answer in &back {
                drop_from(&mut self.answered, part, answer);
            }
        } else {
            for (item, moves) in &self.loose {
                let of = moves.iter().filter(|moved| moved.id == id);
                back.extend(of.map(|moved| (*item, moved.clone())));
            }
            for (item, moved) in &back {
                drop_from(&mut self.loose, *item, moved);
            }
        }
        for (item, moved) in back {
            self.answer_goes(item, &moved);
        }
    }

    /// What events outside a group say of the items that the group asks as questions: other
    /// raises of them, and answers whose envelope names no run and no session of the group. A
    /// forgotten session takes them with it ([`Activity::forget_session`]).
    pub(super) fn others_of(&self, group: &Group) -> Others {
        let sessions = group.sessions.iter().copied().map(Part::Session);
        let own: BTreeSet<Uuid> = (sessions.chain(group.runs.iter().copied().map(Part::Run)))
            .filter_map(|part| self.answered.get(&part))
            .flatten()
            .map(|(_, moved)| moved.id)
            .collect();
        let items = (group.sessions.iter())
            .filter_map(|session| self.asked.get(session))
            .flatten();
        let mut others = Others::default();
        for item in items {
            let raised = self.questions.get(item).into_iter().flat_map(Top::held);
            others.raised.extend(
                raised
                    .map(|(Reverse(raised), _)| (*item, raised))
                    .filter(|(_, (_, _, session, _))| !group.sessions.contains(session)),
            );
            let answers = self.answers.get(item).into_iter().flatten();
            others.answers.extend(
                answers
                    .filter(|moved| !own.contains(&moved.id))
                    .map(|moved| (*item, moved.clone())),
            );
            let loose = self.loose.get(item).cloned();
            others.loose.extend(loose.map(|loose| (*item, loose)));
        }
        others
    }

    /// Keeps what [`Activity::others_of`] gave again, once the group is forgotten.
    pub(super) fn give_back(&mut self, others: Others) {
        for (item, raised) in others.raised {
            self.ask(item, raised);
        }
        for (item, moved) in others.answers {
            self.answer_comes(item, moved);
        }
        self.loose.extend(others.loose);
    }
}

impl Projection for Activity {
    fn name(&self) -> &'static str {
        "activity"
    }

    fn version(&self) -> u32 {
        2
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        self.report(event, stored.event.id());
        if let Some(session) = event.session {
            self.named.insert(session);
            if matches!(event.data, Data::SessionStarted(_)) {
                self.started.insert(session);
            }
        }
        let id = stored.event.id();
        if let (Data::NeedsYouRaised(item), Some(session)) = (&event.data, event.session)
            && let NeedsYouKind::Permission { request } = &item.kind
        {
            let request = Uuid::from_bytes(*request.as_bytes());
            self.ask(item.id, (event.at, id, session, Some(request)));
        }
        let Some(what) = what(&event.data) else {
            return;
        };
        let moved = Move {
            at: event.at,
            rank: rank(event.data.name()),
            id,
            what,
            about: About::of(event),
        };
        match (&event.data, event.session) {
            (Data::NeedsYouAnswered(answered), _) => self.answer(answered.item, moved, event),
            (Data::NeedsYouExpired(expired), _) => self.answer(expired.item, moved, event),
            (Data::NeedsYouWithdrawn(withdrawn), _) => {
                self.answer(withdrawn.item, moved, event);
            }
            (Data::NeedsYouRaised(item), Some(session)) => {
                self.ask(item.id, (event.at, id, session, None));
                self.moved_by(session, moved);
            }
            _ => {
                if let Some(session) = moves_in(event) {
                    self.moved_by(session, moved);
                }
            }
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use hive_core::actor::Actor;
    use hive_core::body::BodyRef;
    use hive_core::clock::Draw;
    use hive_core::event::permission::PermissionVerdict;
    use hive_core::event::template::Point;
    use hive_core::event::{
        Event, EventFields, EventId, EventKey, KindName, agent, needs, permission, rule, session,
        tool, turn,
    };
    use hive_core::id::{AgentId, ExternalId, PersonId, RANDOM_BYTES, RunId, TurnId, WorkspaceId};
    use hive_core::needs::{RaisedItem, RaisedItemFields};

    use super::*;
    use crate::contract::suite::check_order_of_arrival;
    use crate::contract::{MemoryStore, Position, Store, StoreId, Writer, catch_up};

    /// Where the fold of a session's moves is made.
    const FOLD: &str = "Activity::steps in crates/hive-store/src/projections/tree/activity.rs";

    fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let since = Duration::from_millis(second * 1000).expect("a duration");
        start.checked_add(since).expect("a time")
    }

    fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1] = number;
        random
    }

    fn store() -> MemoryStore {
        MemoryStore::new(StoreId::new(Draw::given(time(0), [7; RANDOM_BYTES])))
    }

    fn session_id(number: u8) -> SessionId {
        SessionId::new(time(0), random(4, number))
    }

    fn node(number: u8) -> NodeId {
        NodeId::new(time(0), random(1, number))
    }

    fn at(second: u64, state: State) -> Option<StateAt> {
        Some(StateAt {
            state,
            since: time(second),
        })
    }

    /// The texts of events of sessions, as `hive-core` writes them.
    struct Log {
        made: u8,
        texts: Vec<String>,
    }

    impl Log {
        fn new() -> Self {
            Self {
                made: 0,
                texts: Vec::new(),
            }
        }

        /// An event at a second after the start of the tests, from a source on a node, in the
        /// session given, with its run and its agent, and in a turn of its own where its kind is
        /// in one; at the level of the installation where no session is given.
        fn push(
            &mut self,
            second: u64,
            (session, source, node): (Option<SessionId>, Source, NodeId),
            actor: Option<Actor>,
            data: Data,
        ) {
            self.made += 1;
            let at = time(second);
            let in_turn = matches!(
                data,
                Data::TurnStarted(_)
                    | Data::TurnEnded(_)
                    | Data::PermissionRequested(_)
                    | Data::PermissionDecided(_)
                    | Data::ToolCalled(_)
                    | Data::ToolFinished(_)
            );
            let number = session.map_or(0, |session| session.as_bytes()[7]);
            // A request or a decision of a harness id has the id derived from its key.
            let key = match (&data, session) {
                (Data::PermissionRequested(data), Some(session)) => data
                    .harness_id
                    .clone()
                    .map(|call| (session, KindName::of::<permission::Requested>(), call)),
                (Data::PermissionDecided(data), Some(session)) => data
                    .harness_id
                    .clone()
                    .map(|call| (session, KindName::of::<permission::Decided>(), call)),
                _ => None,
            };
            let key = key.or_else(|| match (&data, session) {
                (Data::ToolFinished(data), Some(session)) => (data.harness_id.clone())
                    .map(|call| (session, KindName::of::<tool::Finished>(), call)),
                _ => None,
            });
            let id = key.map_or_else(
                || EventId::new(at, random(7, self.made)),
                |(session, kind, harness_id)| {
                    EventId::derived(&EventKey {
                        session,
                        kind,
                        harness_id,
                    })
                },
            );
            let fields = EventFields {
                id,
                at,
                node,
                source,
                run: session.map(|_| RunId::new(time(0), random(2, number))),
                agent: session.map(|_| AgentId::new(time(0), random(3, number))),
                session,
                turn: (in_turn && session.is_some()).then(|| TurnId::new(at, random(9, self.made))),
                actor,
                data,
            };
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        }

        /// An event of a session from the hook on the first node.
        fn hook(&mut self, second: u64, session: SessionId, data: Data) {
            self.push(second, (Some(session), Source::Hook, node(1)), None, data);
        }
    }

    fn started() -> Data {
        session::Started {
            harness: "claude-code".parse().expect("a name"),
            workspace: WorkspaceId::new(time(0), random(8, 1)),
            harness_id: None,
        }
        .into()
    }

    fn turn_ended(cause: TurnEndCause) -> Data {
        turn::Ended::of(cause).into()
    }

    fn requested() -> Data {
        permission::Requested {
            harness_id: None,
            tool: ExternalId::from_reported("Bash").expect("an id"),
            class: None,
        }
        .into()
    }

    fn decided() -> Data {
        permission::Decided {
            harness_id: None,
            tool: ExternalId::from_reported("Bash").expect("an id"),
            verdict: PermissionVerdict::Allow,
        }
        .into()
    }

    fn item(number: u8) -> NeedsYouId {
        NeedsYouId::new(time(0), random(5, number))
    }

    fn raised(number: u8, kind: NeedsYouKind) -> Data {
        RaisedItem::new(RaisedItemFields {
            id: item(number),
            kind,
            question: body(),
            options: Vec::new(),
            recommended: None,
            deadline: None,
        })
        .expect("an item of the test")
        .into()
    }

    fn body() -> BodyRef {
        BodyRef::try_from(format!("sha256:{}", "cd".repeat(32))).expect("a body")
    }

    /// The answer of the person to an item, written by Hive at the level of the installation.
    fn answered(log: &mut Log, second: u64, number: u8) {
        let data = needs::Answered::new(item(number), None, Some(body()));
        let person = Actor::Person {
            person: PersonId::new(time(0), random(6, 1)),
        };
        log.push(
            second,
            (None, Source::Hive, node(1)),
            Some(person),
            data.into(),
        );
    }

    fn ended(cause: EndCause) -> Data {
        session::Ended {
            cause,
            harness_id: None,
        }
        .into()
    }

    fn resumed() -> Data {
        session::Resumed {
            rotation: None,
            placement: None,
        }
        .into()
    }

    fn called() -> Data {
        tool::Called {
            harness_id: None,
            tool: ExternalId::from_reported("Bash").expect("an id"),
            class: None,
        }
        .into()
    }

    /// The activity that follows a store, caught up after each batch.
    struct Follower {
        store: MemoryStore,
        activity: Activity,
        reached: Option<Position>,
    }

    impl Follower {
        fn new() -> Self {
            Self {
                store: store(),
                activity: Activity::default(),
                reached: None,
            }
        }

        fn take(&mut self, texts: &[String]) {
            self.store
                .append(texts.to_vec())
                .expect("the store in memory appends");
            self.reached = catch_up(
                &mut self.activity,
                &self.store.reader(),
                self.reached.as_ref(),
            )
            .expect("the store in memory reads");
        }
    }

    /// Each kind that moves a state but a start and an end says by itself that something happened in
    /// its session, a decision with no request before it among them.
    #[test]
    fn each_move_but_a_start_and_an_end_is_beyond_the_ends_of_its_session() {
        let one = session_id(1);
        let compacted = session::Compacted {
            context_before: None,
            context_after: None,
        };
        let answer = needs::Answered::new(item(1), None, Some(body()));
        let cases: Vec<(&str, Option<Data>, bool)> = vec![
            ("nothing else", None, false),
            ("a call", Some(called()), false),
            ("the end of a call", Some(finished_call("a")), false),
            (
                "a turn",
                Some(turn::Started { harness_id: None }.into()),
                true,
            ),
            (
                "the end of a turn",
                Some(turn_ended(TurnEndCause::Finished {})),
                true,
            ),
            ("a request of a permission", Some(requested()), true),
            (
                "a rule's refusal",
                Some(ruled(Asked::Deny, Done::Applied, false)),
                false,
            ),
            ("a decision", Some(decided()), true),
            (
                "a question",
                Some(raised(1, NeedsYouKind::Question {})),
                true,
            ),
            (
                "an item that is no question",
                Some(raised(1, NeedsYouKind::Plan {})),
                false,
            ),
            ("an answer", Some(answer.into()), true),
            ("a compaction", Some(compacted.into()), true),
            ("a return", Some(resumed()), true),
        ];
        for (what, data, beyond) in cases {
            let mut log = Log::new();
            log.hook(0, one, started());
            if let Some(data) = data {
                let person = matches!(data, Data::NeedsYouAnswered(_)).then(|| Actor::Person {
                    person: PersonId::new(time(0), random(6, 1)),
                });
                log.push(1, (Some(one), Source::Hook, node(1)), person, data);
            }
            log.hook(2, one, ended(EndCause::Closed {}));
            let mut follower = Follower::new();
            follower.take(&log.texts);
            assert_eq!(
                follower.activity.moved_beyond_its_ends(one),
                beyond,
                "{what}: Activity::moved_beyond_its_ends"
            );
            assert!(!follower.activity.moved_beyond_its_ends(session_id(2)));
            follower.activity.forget_session(one);
            follower.activity.forget_answers(Part::Session(one));
            assert!(
                !follower.activity.moved_beyond_its_ends(one),
                "{what}: the session folded"
            );
        }
    }

    #[test]
    fn the_state_follows_the_table_of_the_module_doc() {
        let (one, two) = (session_id(1), session_id(2));
        let mut log = Log::new();
        // The state after each event, in the order of the log.
        let mut steps: Vec<Option<StateAt>> = Vec::new();
        log.hook(0, one, started());
        steps.push(at(0, State::Starting));
        log.hook(1, one, turn::Started { harness_id: None }.into());
        steps.push(at(1, State::Running));
        log.hook(2, one, requested());
        steps.push(at(2, State::Waiting));
        log.hook(3, one, decided());
        steps.push(at(3, State::Running));
        log.hook(4, one, raised(1, NeedsYouKind::Question {}));
        steps.push(at(4, State::Waiting));
        answered(&mut log, 5, 1);
        steps.push(at(5, State::Running));
        // An item that is no question, and a decision where the session does not wait, move
        // nothing.
        log.hook(6, one, raised(2, NeedsYouKind::Plan {}));
        steps.push(at(5, State::Running));
        log.hook(7, one, decided());
        steps.push(at(5, State::Running));
        let compacted = session::Compacted {
            context_before: None,
            context_after: None,
        };
        log.hook(8, one, compacted.into());
        steps.push(at(8, State::Running));
        log.hook(9, one, turn_ended(TurnEndCause::Finished {}));
        steps.push(at(9, State::Idle(Idle::Person)));
        // An event that moves no state.
        log.hook(10, one, called());
        steps.push(at(9, State::Idle(Idle::Person)));
        log.hook(11, one, turn::Started { harness_id: None }.into());
        steps.push(at(11, State::Running));
        log.hook(12, one, raised(3, NeedsYouKind::Question {}));
        steps.push(at(12, State::Waiting));
        let expired = needs::Expired { item: item(3) };
        log.push(13, (None, Source::Hive, node(1)), None, expired.into());
        steps.push(at(13, State::Running));
        log.hook(14, one, turn_ended(TurnEndCause::Interrupted {}));
        steps.push(at(14, State::Idle(Idle::Unknown)));
        log.hook(15, one, ended(EndCause::Closed {}));
        steps.push(at(15, State::Ended));
        log.hook(16, one, resumed());
        steps.push(at(16, State::Idle(Idle::Unknown)));
        // A start that comes after a move of its session moves nothing.
        log.hook(20, two, turn::Started { harness_id: None }.into());
        log.hook(21, two, started());

        let mut follower = Follower::new();
        for (text, expected) in log.texts.iter().zip(&steps) {
            follower.take(core::slice::from_ref(text));
            assert_eq!(
                follower.activity.moved(one),
                *expected,
                "after {text}: {FOLD}"
            );
        }
        follower.take(&log.texts[steps.len()..]);
        assert_eq!(
            follower.activity.moved(two),
            at(20, State::Running),
            "{FOLD}"
        );
        assert_eq!(
            follower.activity.moved(session_id(3)),
            None,
            "a session with no event"
        );
    }

    #[test]
    fn an_answer_before_its_question_moves_the_session_once_the_question_comes() {
        let (one, other) = (session_id(1), session_id(2));
        let mut log = Log::new();
        log.hook(0, one, started());
        log.hook(1, one, turn::Started { harness_id: None }.into());
        log.hook(2, one, raised(1, NeedsYouKind::Question {}));
        // The answer names another session: the question says which session it moves.
        let data = needs::Answered::new(item(1), None, Some(body()));
        let person = Actor::Person {
            person: PersonId::new(time(0), random(6, 1)),
        };
        let from = (Some(other), Source::Hive, node(1));
        log.push(3, from, Some(person), data.into());
        log.hook(4, other, started());

        let mut follower = Follower::new();
        let answer = log.texts[3].clone();
        follower.take(core::slice::from_ref(&answer));
        assert_eq!(
            follower.activity.moved(one),
            None,
            "the answer alone moves nothing"
        );
        follower.take(&log.texts[..2]);
        assert_eq!(follower.activity.moved(one), at(1, State::Running));
        follower.take(&log.texts[2..3]);
        assert_eq!(
            follower.activity.moved(one),
            at(3, State::Running),
            "the answer that came first moves its session once the question comes: {FOLD}"
        );
        follower.take(&log.texts[4..]);
        assert_eq!(
            follower.activity.moved(other),
            at(4, State::Starting),
            "the answer does not move the session that its event names"
        );
    }

    /// Where two events raise one item as a question, the earlier, by its time and then by its
    /// id, says the session that an answer moves, whichever came first.
    #[test]
    fn the_earlier_of_two_raises_of_an_item_says_the_session_of_its_question() {
        let sessions = [session_id(1), session_id(2), session_id(3), session_id(4)];
        let mut log = Log::new();
        for session in sessions {
            log.hook(0, session, started());
            log.hook(1, session, turn::Started { harness_id: None }.into());
        }
        // The item 1 is raised in the second session later than in the first. The item 2 is
        // raised at one time in the third and the fourth, and the event of the third has the
        // smaller id.
        log.hook(3, sessions[1], raised(1, NeedsYouKind::Question {}));
        log.hook(2, sessions[0], raised(1, NeedsYouKind::Question {}));
        log.hook(2, sessions[2], raised(2, NeedsYouKind::Question {}));
        log.hook(2, sessions[3], raised(2, NeedsYouKind::Question {}));
        answered(&mut log, 5, 1);
        answered(&mut log, 5, 2);
        let mut reversed = log.texts.clone();
        reversed.reverse();
        for texts in [&log.texts, &reversed] {
            let mut follower = Follower::new();
            follower.take(texts);
            assert_eq!(
                sessions.map(|session| follower.activity.moved(session)),
                [
                    at(5, State::Running),
                    at(3, State::Waiting),
                    at(5, State::Running),
                    at(2, State::Waiting),
                ],
                "the earlier raise says the session of the question: Activity::ask in crates/hive-store/src/projections/tree/activity.rs"
            );
        }
    }

    /// The activity of sessions on two nodes, with events of one time of several kinds, an answer
    /// and the two questions of one item in two sessions, ends of both sorts and a resume, depends
    /// on the set of events and not on their order.
    #[test]
    fn the_activity_does_not_depend_on_the_order_of_arrival() {
        let (one, two, three) = (session_id(1), session_id(2), session_id(3));
        let mut log = Log::new();
        log.hook(0, one, started());
        log.hook(1, one, turn::Started { harness_id: None }.into());
        log.hook(1, one, requested());
        log.hook(2, one, decided());
        log.hook(2, one, raised(1, NeedsYouKind::Question {}));
        answered(&mut log, 3, 1);
        log.hook(4, one, turn_ended(TurnEndCause::Finished {}));
        log.hook(4, one, ended(EndCause::Closed {}));
        log.hook(4, one, resumed());
        log.push(5, (Some(two), Source::Telemetry, node(2)), None, started());
        log.push(
            6,
            (Some(two), Source::Telemetry, node(2)),
            None,
            raised(1, NeedsYouKind::Question {}),
        );
        log.push(
            7,
            (Some(two), Source::Hive, node(2)),
            None,
            ended(EndCause::Lost {}),
        );
        log.push(8, (Some(three), Source::Hook, node(2)), None, called());
        let finished = agent::Finished::of(hive_core::spine::AgentOutcome::Done, None);
        let fields = EventFields {
            id: EventId::new(time(9), random(7, 99)),
            at: time(9),
            node: node(3),
            source: Source::Hook,
            run: Some(RunId::new(time(0), random(2, 1))),
            agent: Some(AgentId::new(time(0), random(3, 1))),
            session: None,
            turn: None,
            actor: None,
            data: finished.into(),
        };
        let event = Event::new(fields).expect("the event keeps the rules of its kind");
        log.texts
            .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        check_order_of_arrival(store, Activity::default, Activity::clone, &log.texts);

        let mut follower = Follower::new();
        follower.take(&log.texts);
        let activity = &follower.activity;
        assert_eq!(activity.moved(one), at(4, State::Idle(Idle::Unknown)));
        assert_eq!(activity.moved(two), at(7, State::Ended));
        assert_eq!(activity.last_report(node(1)), Some(time(4)));
        assert_eq!(
            activity.last_report(node(2)),
            Some(time(8)),
            "an event from hive reports nothing of its node"
        );
        assert_eq!(
            activity.last_report(node(3)),
            None,
            "an event of an agent without a session reports nothing of its node"
        );
        assert_eq!(activity.unstarted(), [three]);
    }

    /// A request of a permission of a harness id that may be none.
    fn requested_call(call: Option<&str>) -> Data {
        permission::Requested {
            harness_id: call.map(|call| ExternalId::from_reported(call).expect("an id")),
            tool: ExternalId::from_reported("Bash").expect("an id"),
            class: None,
        }
        .into()
    }

    /// A decision of a permission of a harness id that may be none.
    fn decided_call(call: Option<&str>) -> Data {
        permission::Decided {
            harness_id: call.map(|call| ExternalId::from_reported(call).expect("an id")),
            tool: ExternalId::from_reported("Bash").expect("an id"),
            verdict: PermissionVerdict::Allow,
        }
        .into()
    }

    /// A decision of a permission at the time of the request of its harness id moves the state
    /// after it, in both orders of arrival, and leaves the session running. A decision and a
    /// request of another harness id, or of none, at one time leave it waiting, as the order of
    /// the kinds says.
    #[test]
    fn a_decision_at_the_time_of_its_request_moves_the_state_after_it() {
        let session = session_id(1);
        let cases = [
            (Some("toolu_a"), Some("toolu_a"), State::Running),
            (Some("toolu_b"), Some("toolu_a"), State::Waiting),
            (None, None, State::Waiting),
        ];
        for (request, decision, state) in cases {
            let mut log = Log::new();
            log.hook(0, session, started());
            log.hook(1, session, turn::Started { harness_id: None }.into());
            log.hook(2, session, requested_call(request));
            log.hook(2, session, decided_call(decision));
            check_order_of_arrival(store, Activity::default, Activity::clone, &log.texts);
            let (two, one) = log.texts.split_at(3);
            for order in [log.texts.clone(), [two, one].concat()] {
                let mut follower = Follower::new();
                for text in &order {
                    follower.take(core::slice::from_ref(text));
                }
                assert_eq!(
                    follower.activity.moved(session),
                    at(2, state),
                    "a request {request:?} and a decision {decision:?} at one time: {FOLD}"
                );
            }
        }
    }

    /// The end of the call `call`, with no decision.
    fn finished_call(call: &str) -> Data {
        tool::Finished {
            harness_id: Some(ExternalId::from_reported(call).expect("an id")),
            tool: ExternalId::from_reported("Bash").expect("an id"),
            outcome: tool::ToolOutcome::Refused,
        }
        .into()
    }

    /// An item that asks the permission of the call `call` of `session`.
    fn raised_for(number: u8, session: SessionId, call: &str) -> Data {
        let request = EventId::derived(&EventKey {
            session,
            kind: KindName::of::<permission::Requested>(),
            harness_id: ExternalId::from_reported(call).expect("an id"),
        });
        raised(number, NeedsYouKind::Permission { request })
    }

    /// The item is over, since what `cause` says took its cause away.
    fn withdrawn(number: u8) -> Data {
        needs::Withdrawn {
            item: item(number),
            cause: EventId::new(time(0), random(7, 200)),
        }
        .into()
    }

    /// The harness's id of a worker.
    fn worker(name: &str) -> ExternalId {
        ExternalId::from_reported(name).expect("an id")
    }

    impl Log {
        /// Puts the last event under the worker `one` of `session`.
        fn of_a_worker(&mut self, session: SessionId) {
            let text = self.texts.pop().expect("an event");
            let mut event: serde_json::Value = serde_json::from_str(&text).expect("JSON");
            let worker = AgentId::worker(session, &worker("one"));
            event["agent"] = worker.to_string().into();
            self.texts.push(event.to_string());
        }

        /// The end of the worker `name` of `session`, which its data names and its envelope does not.
        fn worker_ends(&mut self, second: u64, session: SessionId, name: &str) {
            let harness_id = worker(name);
            let ended = agent::Worker {
                session,
                harness_id: harness_id.clone(),
            };
            let data = agent::Finished::of(hive_core::spine::AgentOutcome::Done, Some(ended));
            let mut fields = EventFields {
                id: EventId::new(time(second), random(7, 250)),
                at: time(second),
                node: node(1),
                source: Source::Hook,
                run: Some(RunId::new(time(0), random(2, session.as_bytes()[7]))),
                agent: Some(AgentId::worker(session, &harness_id)),
                session: None,
                turn: None,
                actor: None,
                data: data.into(),
            };
            fields.id = EventId::derived(&fields.key().expect("the end of a worker has a key"));
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("JSON"));
        }

        /// An event of Hive in a session.
        fn hive(&mut self, second: u64, session: SessionId, data: Data) {
            self.push(second, (Some(session), Source::Hive, node(1)), None, data);
        }

        /// The state of `session` after all of it, which is the same in every order of arrival.
        fn leaves(&self, session: SessionId) -> Option<StateAt> {
            check_order_of_arrival(store, Activity::default, Activity::clone, &self.texts);
            let mut follower = Follower::new();
            follower.take(&self.texts);
            follower.activity.moved(session)
        }
    }

    /// Two calls wait at once, the second one asked by a worker of the session. The decision of the first leaves
    /// the session waiting since the second asked, and whatever closes the second lets it go on. A session is left
    /// waiting by no request that ended without a decision: a later request alone says then whether it waits.
    #[test]
    fn a_session_waits_until_the_last_of_its_requests_closes() {
        type Closes = fn(&mut Log, SessionId);
        let one = session_id(1);
        let idle = State::Idle(Idle::Unknown);
        let cases: [(&str, Closes, State); 14] = [
            (
                "its decision",
                |log, one| log.hook(5, one, decided_call(Some("b"))),
                State::Running,
            ),
            (
                "the end of its call",
                |log, one| log.hook(5, one, finished_call("b")),
                State::Running,
            ),
            (
                "a decision that names no call",
                |log, one| log.hook(5, one, decided()),
                State::Running,
            ),
            (
                "the end of the worker",
                |log, one| log.worker_ends(5, one, "one"),
                State::Running,
            ),
            (
                "the answer to its item",
                |log, _| answered(log, 5, 1),
                State::Running,
            ),
            (
                "the expiry of its item",
                |log, _| {
                    let expired = needs::Expired { item: item(1) };
                    log.push(5, (None, Source::Hive, node(1)), None, expired.into());
                },
                State::Running,
            ),
            (
                "the withdrawal of its item",
                |log, one| log.hive(5, one, withdrawn(1)),
                State::Running,
            ),
            (
                "the end of the turn",
                |log, one| {
                    log.hook(5, one, turn_ended(TurnEndCause::Finished {}));
                },
                State::Idle(Idle::Person),
            ),
            (
                "an interrupt",
                |log, one| {
                    log.hook(5, one, turn_ended(TurnEndCause::Interrupted {}));
                },
                State::Idle(Idle::Unknown),
            ),
            (
                "the start of a turn",
                |log, one| {
                    log.hook(5, one, turn::Started { harness_id: None }.into());
                },
                State::Running,
            ),
            (
                "the end of the session",
                |log, one| {
                    log.hook(5, one, ended(EndCause::Closed {}));
                },
                State::Ended,
            ),
            (
                "another worker ends",
                |log, one| log.worker_ends(5, one, "two"),
                State::Waiting,
            ),
            (
                "another call ends",
                |log, one| {
                    log.hook(5, one, decided_call(Some("c")));
                    log.hook(5, one, finished_call("c"));
                },
                State::Waiting,
            ),
            (
                "the answer to another item",
                |log, one| {
                    log.hive(4, one, raised_for(2, one, "a"));
                    answered(log, 5, 2);
                },
                State::Waiting,
            ),
        ];
        for (what, closes, state) in cases {
            let mut log = Log::new();
            log.hook(0, one, started());
            log.hook(1, one, turn::Started { harness_id: None }.into());
            log.hook(2, one, requested_call(Some("a")));
            log.hook(3, one, requested_call(Some("b")));
            log.of_a_worker(one);
            log.hive(3, one, raised_for(1, one, "b"));
            log.hook(4, one, decided_call(Some("a")));
            assert_eq!(
                log.leaves(one),
                at(3, State::Waiting),
                "before {what}: {FOLD}"
            );
            closes(&mut log, one);
            let since = if state == State::Waiting { 3 } else { 5 };
            assert_eq!(log.leaves(one), at(since, state), "{what}: {FOLD}");
            if state == State::Waiting {
                continue;
            }
            // Nothing of it is left for the next turn, in which one call asks and is let go.
            if state == State::Ended {
                log.hook(6, one, resumed());
                assert_eq!(log.leaves(one), at(6, idle), "{what}: {FOLD}");
            }
            log.hook(7, one, requested_call(Some("d")));
            assert_eq!(
                log.leaves(one),
                at(7, State::Waiting),
                "after {what}: {FOLD}"
            );
            log.hook(8, one, decided_call(Some("d")));
            assert_eq!(
                log.leaves(one),
                at(8, State::Running),
                "after {what}: {FOLD}"
            );
        }
    }

    /// Two calls of one agent wait and are decided one after the other, whichever comes first. Read anew from an
    /// earlier log, whose states the projection before showed otherwise, they leave the same: the states are made
    /// from the events alone, and the version of the projection says that they are made otherwise now.
    #[test]
    fn two_calls_are_decided_in_either_order() {
        let one = session_id(1);
        for [first, second] in [["a", "b"], ["b", "a"]] {
            let mut log = Log::new();
            log.hook(0, one, started());
            log.hook(1, one, turn::Started { harness_id: None }.into());
            log.hook(2, one, requested_call(Some("a")));
            log.hook(3, one, requested_call(Some("b")));
            log.hook(4, one, decided_call(Some(first)));
            assert_eq!(log.leaves(one), at(3, State::Waiting), "{first}: {FOLD}");
            log.hook(5, one, decided_call(Some(second)));
            assert_eq!(log.leaves(one), at(5, State::Running), "{second}: {FOLD}");
        }
        assert_eq!(Activity::default().version(), 2);
    }

    /// The person refuses a call through Hive and the harness writes no decision of it. The session shows as
    /// waiting until the next sign of it, as the decision of a later call, and no longer.
    #[test]
    fn a_refusal_that_no_source_decides_holds_a_session_no_longer_than_its_next_call() {
        let one = session_id(1);
        let mut log = Log::new();
        log.hook(0, one, started());
        log.hook(1, one, turn::Started { harness_id: None }.into());
        log.hook(2, one, requested_call(Some("a")));
        log.hive(2, one, raised_for(1, one, "a"));
        answered(&mut log, 3, 1);
        // The answer alone does not say that the session has it.
        assert_eq!(log.leaves(one), at(2, State::Waiting), "{FOLD}");
        log.hook(4, one, decided_call(Some("b")));
        assert_eq!(log.leaves(one), at(4, State::Running), "{FOLD}");
    }

    /// An open question holds the session as a request does, and an open request holds it past the answer to a
    /// question. The question that is withdrawn holds it no more.
    #[test]
    fn a_session_waits_for_its_question_and_for_its_request() {
        let one = session_id(1);
        let base = || {
            let mut log = Log::new();
            log.hook(0, one, started());
            log.hook(1, one, turn::Started { harness_id: None }.into());
            log.hook(2, one, requested_call(Some("a")));
            log.hook(3, one, raised(1, NeedsYouKind::Question {}));
            log
        };
        let mut log = base();
        log.hook(4, one, decided_call(Some("a")));
        assert_eq!(log.leaves(one), at(3, State::Waiting), "{FOLD}");
        let mut withdraws = base();
        withdraws.hook(4, one, decided_call(Some("a")));
        withdraws.hive(5, one, withdrawn(1));
        assert_eq!(withdraws.leaves(one), at(5, State::Running), "{FOLD}");
        answered(&mut log, 5, 1);
        assert_eq!(log.leaves(one), at(5, State::Running), "{FOLD}");
        let mut log = base();
        answered(&mut log, 4, 1);
        assert_eq!(log.leaves(one), at(3, State::Waiting), "{FOLD}");
        log.hook(5, one, decided_call(Some("a")));
        assert_eq!(log.leaves(one), at(5, State::Running), "{FOLD}");
    }

    /// A request that names no call is paired with nothing, so any decision ends its wait and nothing else does. A
    /// request whose decision or answer has an earlier time holds nothing either.
    #[test]
    fn a_request_that_cannot_be_paired_or_is_over_holds_nothing() {
        let one = session_id(1);
        let base = |first: Option<&str>| {
            let mut log = Log::new();
            log.hook(0, one, started());
            log.hook(1, one, turn::Started { harness_id: None }.into());
            if let Some(call) = first {
                log.hook(2, one, decided_call(Some(call)));
            }
            log.hook(3, one, requested_call(first));
            log.hook(4, one, requested_call(Some("a")));
            log
        };
        for first in [None, Some("b")] {
            let mut log = base(first);
            log.hook(5, one, decided_call(Some("a")));
            assert_eq!(log.leaves(one), at(5, State::Running), "{first:?}: {FOLD}");
        }
        let mut log = base(None);
        log.hook(5, one, finished_call("a"));
        assert_eq!(log.leaves(one), at(4, State::Waiting), "{FOLD}");
        let mut log = base(None);
        log.hive(3, one, raised_for(1, one, "a"));
        answered(&mut log, 3, 1);
        log.hook(5, one, requested_call(Some("c")));
        log.hook(6, one, decided_call(Some("c")));
        assert_eq!(log.leaves(one), at(6, State::Running), "{FOLD}");
    }

    /// What a rule decided at the point of a permission.
    fn ruled(asked: Asked, done: Done, by_shim: bool) -> Data {
        let point = Point::try_from(BEFORE_ASK.to_owned()).expect("a point");
        let took = Duration::from_millis(3).expect("a duration");
        let rule = "made-up".parse().expect("a name");
        let decided = rule::Decided::by_the_daemon(rule, None, point, None, asked, done, took);
        if by_shim {
            decided.made_by_the_shim().into()
        } else {
            decided.into()
        }
    }

    /// A rule refuses the request of a call, so the harness asks nobody and the session goes on, whether the
    /// request names its call or not. It waits where the rule refused nothing, where another request was refused,
    /// where the shim took the refusal back, and where an item asks the person for all that.
    #[test]
    fn a_request_that_a_rule_refused_does_not_make_the_session_wait() {
        let one = session_id(1);
        let deny = |done, by_shim| ruled(Asked::Deny, done, by_shim);
        let (applied, unreached) = (Done::Applied, Done::Unreached);
        let cases: Vec<(&str, u64, Vec<Data>, bool)> = vec![
            ("applied", 2, vec![deny(applied, false)], false),
            (
                "the list was not reached",
                2,
                vec![deny(unreached, false)],
                false,
            ),
            ("unable", 2, vec![deny(Done::Unable, false)], true),
            ("held", 2, vec![ruled(Asked::Hold, applied, false)], true),
            ("at another time", 3, vec![deny(applied, false)], true),
            (
                "taken back",
                2,
                vec![deny(applied, false), deny(Done::Unable, true)],
                true,
            ),
            (
                "taken back and refused by the shim",
                2,
                vec![
                    deny(applied, false),
                    deny(Done::Unable, true),
                    deny(unreached, true),
                ],
                false,
            ),
        ];
        for (what, second, decides, waits) in cases {
            for call in [Some("a"), None] {
                let mut log = Log::new();
                log.hook(0, one, started());
                log.hook(1, one, turn::Started { harness_id: None }.into());
                log.hook(2, one, requested_call(call));
                for data in decides.clone() {
                    log.hive(second, one, data);
                }
                let state = if waits {
                    at(2, State::Waiting)
                } else {
                    at(1, State::Running)
                };
                assert_eq!(log.leaves(one), state, "{what}, {call:?}: {FOLD}");
                if call.is_some() {
                    log.hive(3, one, raised_for(1, one, "a"));
                    assert_eq!(log.leaves(one), at(2, State::Waiting), "{what}: {FOLD}");
                }
            }
        }
        // Two calls of one agent ask within one millisecond. A rule refuses the first, and the person is asked for
        // the other, whose decision alone ends the wait.
        let mut log = Log::new();
        log.hook(1, one, turn::Started { harness_id: None }.into());
        log.hook(2, one, requested_call(Some("a")));
        log.hive(2, one, deny(applied, false));
        log.hook(2, one, requested_call(Some("b")));
        log.hive(3, one, raised_for(1, one, "b"));
        assert_eq!(log.leaves(one), at(2, State::Waiting), "{FOLD}");
        log.hook(4, one, decided_call(Some("c")));
        assert_eq!(log.leaves(one), at(2, State::Waiting), "{FOLD}");
        log.hook(5, one, decided_call(Some("b")));
        assert_eq!(log.leaves(one), at(5, State::Running), "{FOLD}");
        // A worker that asks at the same time is refused nothing.
        let mut log = Log::new();
        log.hook(1, one, turn::Started { harness_id: None }.into());
        log.hook(2, one, requested_call(Some("a")));
        log.of_a_worker(one);
        log.hive(2, one, deny(applied, false));
        assert_eq!(log.leaves(one), at(2, State::Waiting), "{FOLD}");
    }

    /// A request that is told after the decision or the end of its call, by its time, makes no session wait.
    #[test]
    fn a_request_whose_call_was_over_before_it_moves_nothing() {
        let one = session_id(1);
        for over in [decided_call(Some("a")), finished_call("a")] {
            let mut log = Log::new();
            log.hook(0, one, started());
            log.hook(1, one, turn::Started { harness_id: None }.into());
            log.hook(2, one, over);
            log.hook(3, one, requested_call(Some("a")));
            assert_eq!(log.leaves(one), at(1, State::Running), "{FOLD}");
            log.hook(4, one, requested_call(Some("b")));
            assert_eq!(log.leaves(one), at(4, State::Waiting), "{FOLD}");
        }
    }

    /// The last state of a session is made of all its moves once, and again only where a move can
    /// change it: the ends of calls in a turn leave it, one that comes late does not, nor does the end
    /// of the turn. A session that is forgotten leaves nothing.
    #[test]
    fn the_ends_of_calls_in_a_turn_leave_the_state_that_is_kept() {
        let one = session_id(1);
        let mut log = Log::new();
        let mut follower = Follower::new();
        log.hook(0, one, started());
        log.hook(1, one, turn::Started { harness_id: None }.into());
        let mut taken = 0;
        let mut asked = |log: &Log, follower: &mut Follower| {
            follower.take(&log.texts[taken..]);
            taken = log.texts.len();
            let before = MADE.with(core::cell::Cell::get);
            let state = follower.activity.last_step(one, Ends::All);
            let again = follower.activity.last_step(one, Ends::All);
            assert_eq!(state, again, "asked twice");
            (state, MADE.with(core::cell::Cell::get) - before)
        };
        assert_eq!(asked(&log, &mut follower), (at(1, State::Running), 1));
        for call in 0..50 {
            log.hook(10 + call, one, finished_call(&format!("call-{call}")));
            assert_eq!(
                asked(&log, &mut follower),
                (at(1, State::Running), 0),
                "the end of the call {call}"
            );
        }
        log.hook(5, one, finished_call("late"));
        assert_eq!(asked(&log, &mut follower), (at(1, State::Running), 1));
        log.hook(70, one, turn_ended(TurnEndCause::Finished {}));
        let idle = at(70, State::Idle(Idle::Person));
        assert_eq!(asked(&log, &mut follower), (idle, 1));
        let mut activity = follower.activity;
        activity.forget_session(one);
        assert!(activity.kept.all().is_empty(), "nothing is kept of it");
    }
}
