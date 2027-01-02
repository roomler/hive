//! The projection of the inbox: every item, every answer, expiry, withdrawal and deferral, and the
//! requests for permissions and the turns and sessions that the cause of an item may end with.
//!
//! The daemon follows the log with it among the projections of the hub. Its state depends only on
//! the set of events it took: it keeps every event it reads by its time and its id, and each
//! question takes the earliest or the latest of them, as the question says. The suite
//! `hive_store::contract::suite::check_order_of_arrival` holds it to that.
//!
//! A decision of the harness is paired with its request by the call: the harness's id of the call,
//! within the session. A request that names the id is the request of that call. A request that
//! names none (the PermissionRequest hook of Claude Code never names one) is the request of a call
//! only where exactly one call stands for it: a call of its tool in its turn, called before it (a
//! call stamped in the same millisecond counts as before), that had no decision before it. It then
//! pairs with that call's decision alone, by that call's id. Where no call or more than one stands,
//! or the one that stands names no id, it pairs with nothing and waits. So a decision of another
//! call never answers it: not the `allow` that an adapter writes for a call that ran without
//! asking, and not the decision of a call made beside it. A doubt leaves the person asked.
//!
//! In a session whose process Hive holds ([`Inbox::launched`]) the harness asks twice for one permission: on the
//! stream of the session, by the id of the call, and through its hook, which names none and which the adapter may key
//! by another call of the same tool. The answer goes to the request of the stream alone. So there only a request of
//! the stream asks for an item, and only what the stream says of it is what it asks: an item never shows one call and
//! answers another. Where the hook keyed its request by the call that the stream asks for, the two are one event, and
//! the store holds the stream's. The launch is in the log before the harness of the session starts, so no request of
//! it is read as one of a session that the person started.
//!
//! What the sanitizer found is kept for as long as the session that it was found in, and an item about it
//! is raised once ([`super::exposed`]).
//!
//! The confirmations of the standing rules sit at the installation and in no group, so the fold leaves
//! them ([`Confirmations`]).
//!
//! A request that nobody decided ends with the first of these at its time or after it ([`Inbox::ended`]): an end of
//! its turn, where the agent that asks is the one whose turn it is; the end of that agent, where it is a worker
//! inside the session; and an end of its session. The record of Hive that it goes on with a session is such an end
//! too: nothing ran the session then, so whoever asked before it is gone, also where the log holds no end, as of a
//! terminal that was closed while the question stood. An end of the session ends nothing of what the stream of Hive's
//! process asked, once Hive recorded that this process runs on: the end was that of another process, or of a stop
//! that was not carried out, and the harness waits for its answer. Where the item went with that end, another one is
//! raised about the same request. A worker names the turn that launched it and goes on after that turn, so the end of
//! the turn says nothing of what the worker asks. A turn can end more than once, where a hook of the person keeps the
//! agent going, and so can a session, which goes on under its id. So an end before the request ends nothing of it.
//! Where the harness reports no end of a worker, its request waits until the session ends.
//!
//! What waits is indexed, so that the hook pairs a request and the tick looks for what falls due
//! over what stands, never over every item ever raised: the items that wait, by their numbers, the
//! permissions that were answered and whose request has not ended, which the daemon gives to the
//! sessions that asked ([`super::give`]), and the requests that no item is about and that have not
//! ended. The items about a limit are indexed as well, whether they wait or not, since each launch asks for
//! them by the order of the person's accounts. Each index is a function of the set of events, as the rest of the state is.
//!
//! The inbox parts its state by group ([`Parted`]): as a group folds, it forgets the items of the
//! group that no longer wait and what it holds of the sessions of the group, the requests, the
//! calls, the decisions, the turns and the ends. An item that still waits is kept apart, with all
//! that it holds of its session, since its cause may be the end of that session or of a turn of
//! it, and the inbox does not say that it holds that session, so that a later event that names it
//! brings its group back. A session with a request that an item which waits is about is kept apart
//! the same way, wherever that item was raised. At the end of each fold, what it kept apart and no
//! longer waits goes. The order of the numbers is kept for every item, so that a number never moves
//! when a group folds: one place for each item raised, and nothing else of it.
//!
//! A group comes back from the log with the events of its runs and sessions, so the answers,
//! expiries, withdrawals and deferrals of an item are written at the place of its raise, as Hive
//! writes them. Where one of them stands at another place (the installation, or a run above the
//! session of the raise), the fold keeps that event as it forgets the item, so that the group
//! coming back never raises again what was closed: the raise comes back to the event. Such an
//! event alone, as an event at another place about an item already forgotten also is, is shown by
//! no read until its group comes back, and a restart over the log keeps the same.
//! This keeps a little only where an event stands away from its raise, which Hive does not write;
//! an item closed at its own place is forgotten whole.
//!
//! An event that comes again with another text, as the call of a tool that a hook and then the
//! stream of a launch give, takes the place of the earlier one, which the inbox finds by its id
//! where it kept it: the calls of a turn, the decisions of a session, the reports on its requests,
//! its turns and its ends. What waits is read from those as before. So does a confirmation of the standing
//! rules or a lapse, by its id alone where all its texts are of one kind, since each leans on no other event
//! ([`Confirmations::take_again`]). An event of an item or of a secret, which Hive writes, a report that turns from a
//! request to a decision or back, and any other one that this build no longer reads, have the group of the
//! event taken from the log again
//! ([`Parted::step_back`]): the inbox forgets every event of the group, those of items that wait
//! too, and keeps what the events of other groups say of the same items, and what it keeps apart of
//! a session that folded from the group as a part, whose events do not come again. Three cases are
//! left to a rebuild: a request or a turn of the group that a session outside it names too, or the
//! end of a worker that names a session of another group than that of its own run, since
//! each then holds what the other's events say; an answer, an expiry, a withdrawal or a
//! deferral that comes again about an item of which the inbox holds no raise, since that item may
//! have folded as closed by it; and a raise that comes again, or an event that may have been one,
//! where the inbox does not hold it: its item may have folded, and left its place in the order.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::body::BodyRef;
use hive_core::event::permission::{PermissionVerdict, ReportOn};
use hive_core::event::tool::ToolClass;
use hive_core::event::{Data, Event, EventId, ReadEvent, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, RunId, SessionId, TurnId};
use hive_core::needs::{Answer, NeedsYouId, NeedsYouKind, RaisedItem};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::log::fold::{Before, Group, Key as GroupKey, Parted};
use hive_store::projections::tree::last::{Last, Mark};
use uuid::Uuid;

use super::confirm::given::{Confirmation, Confirmations, Counts};
use super::exposed::{Exposure, Exposures};
use super::item::{Deferral, Entry, Given, Number, Outcome, State};

/// The kinds the inbox reads.
pub const READS: &[&str] = &[
    "needs_you.raised",
    "needs_you.answered",
    "needs_you.expired",
    "needs_you.withdrawn",
    "needs_you.deferred",
    "needs_you.rules_confirmed",
    "needs_you.rules_lapsed",
    "permission.requested",
    "permission.reported",
    "permission.decided",
    "tool.called",
    "turn.started",
    "turn.ended",
    "agent.finished",
    "session.launched",
    "session.resumed",
    "session.ended",
    "secret.caught",
    "secret.exposed",
    "secret.passed",
];

/// The kind of a raise.
const RAISED: &str = "needs_you.raised";

#[cfg(test)]
thread_local! {
    /// How many items were looked at anew on this thread, for the tests of what an end looks at.
    pub(super) static REWAITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The place of an event in the order of the inbox: its time, and then its id.
pub type Key = (Timestamp, EventId);

/// A request for a permission, as the inbox keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request {
    /// The event `permission.requested`.
    pub event: EventId,
    /// Its time.
    pub at: Timestamp,
    /// Its run, where the envelope names one.
    pub run: Option<RunId>,
    /// The agent whose session asks.
    pub agent: Option<AgentId>,
    /// The session that asks.
    pub session: SessionId,
    /// The turn that waits on it.
    pub turn: TurnId,
    /// The harness's id of the call, which a steer command names. `None` where the harness gave
    /// none.
    pub harness_id: Option<ExternalId>,
    /// The tool, as the harness names it.
    pub tool: ExternalId,
    /// Its class, or `None` where the adapter does not know the tool.
    pub class: Option<ToolClass>,
}

/// What a report says that a request asks.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Report {
    asked: Option<BodyRef>,
    /// Whether the stream of the session says it.
    on_stream: bool,
}

/// A call of a tool, as the inbox keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Call {
    harness_id: Option<ExternalId>,
    tool: ExternalId,
}

/// The place of an event in the tree: its run and its session, where it names them.
type Place = (Option<RunId>, Option<SessionId>);

/// An item as one event raised it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Raise {
    item: RaisedItem,
    run: Option<RunId>,
    agent: Option<AgentId>,
    session: Option<SessionId>,
    turn: Option<TurnId>,
}

/// Every event of one item, by its key.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Parts {
    raises: BTreeMap<Key, Raise>,
    answers: BTreeMap<Key, Answer>,
    expiries: BTreeSet<Key>,
    withdrawals: BTreeMap<Key, EventId>,
    deferrals: BTreeMap<Key, Timestamp>,
    /// The places of its answers, expiries, withdrawals and deferrals, by their keys.
    closed_at: BTreeMap<Key, Place>,
}

impl Parts {
    /// What a fold keeps of the item: its answers, expiries, withdrawals and deferrals at a place
    /// other than that of a raise of it, which a group that came back would not bring back with
    /// the raise. `None` where there are none.
    fn kept(&self) -> Option<Self> {
        let elsewhere: BTreeMap<Key, Place> = self
            .closed_at
            .iter()
            .filter(|(_, place)| {
                self.raises
                    .values()
                    .any(|raise| (raise.run, raise.session) != **place)
            })
            .map(|(&key, &place)| (key, place))
            .collect();
        if elsewhere.is_empty() {
            return None;
        }
        let of = |key: &Key| elsewhere.contains_key(key);
        Some(Self {
            raises: BTreeMap::new(),
            answers: self
                .answers
                .iter()
                .filter(|(key, _)| of(key))
                .map(|(&key, answer)| (key, answer.clone()))
                .collect(),
            expiries: self.expiries.iter().copied().filter(of).collect(),
            withdrawals: self
                .withdrawals
                .iter()
                .filter(|(key, _)| of(key))
                .map(|(&key, &cause)| (key, cause))
                .collect(),
            deferrals: self
                .deferrals
                .iter()
                .filter(|(key, _)| of(key))
                .map(|(&key, &until)| (key, until))
                .collect(),
            closed_at: elsewhere,
        })
    }

    /// The item as the inbox holds it, once an event raised it.
    fn entry(&self) -> Option<Entry> {
        let (&(raised_at, raised_by), raise) = self.raises.first_key_value()?;
        Some(Entry {
            raised: raise.item.clone(),
            raised_by,
            raised_at,
            run: raise.run,
            agent: raise.agent,
            session: raise.session,
            turn: raise.turn,
            answers: self
                .answers
                .iter()
                .map(|(&(_, event), answer)| Given {
                    event,
                    answer: answer.clone(),
                })
                .collect(),
            expired: self.expiries.first().map(|&(at, event)| (event, at)),
            withdrawn: self
                .withdrawals
                .first_key_value()
                .map(|(&(at, event), &cause)| (event, cause, at)),
            deferred: self
                .deferrals
                .last_key_value()
                .map(|(&(at, event), &until)| Deferral { event, at, until }),
            found: 0,
        })
    }
}

/// What the inbox holds of one session, so that it forgets the session whole as its group folds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct OfSession {
    /// The requests that it asks, that a report of it is about or that an item at it is about.
    requests: BTreeSet<EventId>,
    /// The harness's ids of its calls that a decision names.
    decided: BTreeSet<ExternalId>,
    /// Its turns.
    turns: BTreeSet<TurnId>,
    /// The workers inside it that ended.
    workers: BTreeSet<AgentId>,
    /// The items raised at it.
    items: BTreeSet<NeedsYouId>,
    /// The items about the secrets that were found in it, raised or not.
    secrets: BTreeSet<NeedsYouId>,
}

/// The projection of the inbox.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Inbox {
    items: BTreeMap<NeedsYouId, Parts>,
    /// The place of every item raised, by the time of its earliest raise and then by its id: the
    /// order of the numbers, which the fold keeps. The number of an item is its place here, so a list
    /// of many items counts through them for none.
    order: Vec<(Timestamp, NeedsYouId)>,
    /// The items that wait, in the order of their numbers.
    waits: BTreeSet<(Timestamp, NeedsYouId)>,
    /// The items about a permission that have an answer in force and whose request has not ended, in
    /// the order of their numbers.
    answered: BTreeSet<(Timestamp, NeedsYouId)>,
    /// The items about a limit, in the order of their numbers.
    limits: BTreeSet<(Timestamp, NeedsYouId)>,
    /// The requests that no item is about, but one that went with an end of the session, and that have not ended, by
    /// time and then by id.
    open: BTreeSet<(Timestamp, EventId)>,
    /// What it holds of each session.
    of_session: BTreeMap<SessionId, OfSession>,
    /// The items raised at a run and at no session.
    of_run: BTreeMap<RunId, BTreeSet<NeedsYouId>>,
    /// The sessions of folded groups that it keeps apart for an item that waits.
    kept: BTreeSet<SessionId>,
    /// The runs of folded groups whose items at no session it keeps apart, for one that waits.
    kept_runs: BTreeSet<RunId>,
    requests: BTreeMap<EventId, Request>,
    /// The requests that the stream of a session asked.
    streamed: BTreeSet<EventId>,
    reports: BTreeMap<EventId, BTreeMap<Key, Report>>,
    calls: BTreeMap<TurnId, BTreeMap<Key, Call>>,
    decisions: BTreeMap<(SessionId, ExternalId), BTreeMap<Key, PermissionVerdict>>,
    asked_by: BTreeMap<EventId, BTreeSet<NeedsYouId>>,
    turns_started: BTreeMap<SessionId, BTreeSet<Key>>,
    /// The ends of each turn, each with the agent whose turn it is.
    turns_ended: BTreeMap<TurnId, BTreeMap<Key, Option<AgentId>>>,
    /// The ends of each worker inside a session, each with the run at which it stands: with that run it comes
    /// again from the log.
    workers_ended: BTreeMap<AgentId, BTreeMap<Key, Option<RunId>>>,
    /// The resumes of each session, each with what it says of whose process took the session up.
    sessions_resumed: BTreeMap<SessionId, BTreeMap<Key, Option<Mark>>>,
    sessions_ended: BTreeMap<SessionId, BTreeSet<Key>>,
    launched: BTreeSet<SessionId>,
    confirmations: Confirmations,
    /// The secrets that were found in the sessions.
    exposures: Exposures,
    /// Whether a raise may have come again that it does not hold, until the rebuild that follows.
    unplaced: bool,
}

impl Inbox {
    /// Its name among the projections of the daemon.
    pub const NAME: &'static str = "inbox";

    /// The version of what it computes.
    pub const VERSION: u32 = 11;

    /// An empty inbox.
    pub fn new() -> Self {
        Self::default()
    }

    /// The item of an id, once an event raised it.
    pub fn entry(&self, item: NeedsYouId) -> Option<Entry> {
        let entry = self.items.get(&item)?.entry()?;
        let found = self.exposures.times(item);
        Some(Entry { found, ..entry })
    }

    /// The first time of each secret in each session that no item is about yet, with the id of the item to
    /// raise, in the order of those times: what [`super::source::secrets`] raises items for.
    pub fn exposed(&self) -> Vec<(NeedsYouId, &Exposure)> {
        self.exposures.unraised()
    }

    /// Every raise of an item, in the order of time and then of id: one, as Hive writes them.
    pub(super) fn raises(&self, item: NeedsYouId) -> impl Iterator<Item = &RaisedItem> {
        let raises = self.items.get(&item).map(|parts| parts.raises.values());
        raises.into_iter().flatten().map(|raise| &raise.item)
    }

    /// The last confirmation of the standing rules of `node` by the person, with what lapsed from
    /// it.
    pub fn confirmed(&self, node: NodeId) -> Option<Confirmation> {
        self.confirmations.last(node)
    }

    /// From when on a new confirmation of the standing rules of `node` is the last one and counts.
    pub fn confirmation_counts(&self, node: NodeId) -> Counts {
        self.confirmations.counts(node)
    }

    /// The number of an item.
    pub fn number(&self, item: NeedsYouId) -> Option<Number> {
        let (&(raised_at, _), _) = self.items.get(&item)?.raises.first_key_value()?;
        let before = self.order.binary_search(&(raised_at, item)).ok()?;
        u32::try_from(before + 1).ok().map(Number)
    }

    /// The item of a number.
    pub fn by_number(&self, number: Number) -> Option<NeedsYouId> {
        let place = usize::try_from(number.0.checked_sub(1)?).ok()?;
        self.order.get(place).map(|&(_, item)| item)
    }

    /// Every item, in the order of their numbers.
    pub fn entries(&self) -> Vec<Entry> {
        self.order
            .iter()
            .filter_map(|(_, item)| self.entry(*item))
            .collect()
    }

    /// The items that wait for the person, in the order of their numbers.
    pub fn waiting(&self) -> Vec<Entry> {
        self.waits
            .iter()
            .filter_map(|(_, item)| self.entry(*item))
            .collect()
    }

    /// The items about a limit, whether they wait or not, in the order of their numbers.
    pub fn limits(&self) -> Vec<Entry> {
        (self.limits.iter())
            .filter_map(|(_, item)| self.entry(*item))
            .collect()
    }

    /// How many items [`Inbox::answered`] looks at.
    #[cfg(test)]
    pub(super) fn answered_held(&self) -> usize {
        self.answered.len()
    }

    /// The items about a permission that have an answer in force and whose request waits still, in the
    /// order of their numbers: the harness has not decided it and it has not ended. A long turn may
    /// hold many that were decided, and none of those is made an entry.
    pub fn answered(&self) -> Vec<Entry> {
        let waits = |item: &NeedsYouId| {
            let raise = self.items.get(item)?.raises.values().next()?;
            let NeedsYouKind::Permission { request } = &raise.item.kind else {
                return None;
            };
            (self.outcome(*request) == Outcome::Pending).then_some(())
        };
        (self.answered.iter())
            .filter(|(_, item)| waits(item).is_some())
            .filter_map(|(_, item)| self.entry(*item))
            .collect()
    }

    /// The items raised at a session, in the order of their numbers.
    pub fn entries_at(&self, session: SessionId) -> Vec<Entry> {
        let Some(of) = self.of_session.get(&session) else {
            return Vec::new();
        };
        let mut entries: Vec<Entry> = of
            .items
            .iter()
            .filter_map(|item| self.entry(*item))
            .collect();
        entries.sort_by_key(|entry| (entry.raised_at, entry.raised.id));
        entries
    }

    /// The request of an event `permission.requested`.
    pub fn request(&self, event: EventId) -> Option<&Request> {
        self.requests.get(&event)
    }

    /// What a request asks, as the earliest report of it gives it: the command or the path, as a
    /// body. In a session that Hive launched only the stream says it, as the module says.
    pub fn asked(&self, request: EventId) -> Option<BodyRef> {
        let launched = (self.requests.get(&request)).is_some_and(|of| self.launched(of.session));
        (self.reports.get(&request)?.values())
            .filter(|report| report.on_stream || !launched)
            .find_map(|report| report.asked.clone())
    }

    /// The decision of the harness that is paired with a request, as the module says.
    pub fn decided(&self, request: EventId) -> Option<(Key, PermissionVerdict)> {
        let asked = self.requests.get(&request)?;
        let call = match &asked.harness_id {
            Some(call) => call,
            None => self.call_of(asked)?,
        };
        self.decisions
            .get(&(asked.session, call.clone()))?
            .first_key_value()
            .map(|(&key, &verdict)| (key, verdict))
    }

    /// The harness's id of the call that a request without one asks for, as the module says.
    fn call_of(&self, asked: &Request) -> Option<&ExternalId> {
        let before = (asked.at, asked.event);
        let mut standing = self
            .calls
            .get(&asked.turn)?
            .iter()
            .take_while(|((at, _), _)| *at <= asked.at)
            .filter(|(_, call)| call.tool == asked.tool)
            .filter(|(_, call)| {
                call.harness_id.as_ref().is_none_or(|id| {
                    self.decisions
                        .get(&(asked.session, id.clone()))
                        .is_none_or(|decisions| decisions.range(..before).next().is_none())
                })
            });
        let (_, call) = standing.next()?;
        if standing.next().is_some() {
            return None;
        }
        call.harness_id.as_ref()
    }

    /// What became of a request.
    pub fn outcome(&self, request: EventId) -> Outcome {
        if let Some((_, verdict)) = self.decided(request) {
            return Outcome::Decided(verdict);
        }
        let asked = self.requests.get(&request);
        if asked.is_some_and(|asked| self.ended(asked).is_some()) {
            Outcome::Undecided
        } else {
            Outcome::Pending
        }
    }

    /// The event that ended the wait of a request which nobody decided, the earliest by time and then
    /// by id, as the module says.
    pub fn ended(&self, asked: &Request) -> Option<Key> {
        let turn = self.turns_ended.get(&asked.turn).and_then(|ends| {
            let mut ends = ends.iter();
            let of_it = |(key, agent): &(&Key, &Option<AgentId>)| {
                key.0 >= asked.at && **agent == asked.agent
            };
            ends.find(of_it).map(|(&key, _)| key)
        });
        let worker = asked.agent.and_then(|agent| {
            let mut ends = self.workers_ended.get(&agent)?.keys();
            ends.find(|(at, _)| *at >= asked.at).copied()
        });
        let gone = self.gone(asked.session).filter(|(at, _)| *at >= asked.at);
        let session = if self.on_stream(asked.event) {
            self.stands(asked.session, gone)
        } else {
            { gone }.next()
        };
        turn.into_iter().chain(worker).chain(session).min()
    }

    /// The first of `gone`, what says that whoever asked in the session is gone, in the order of time, that Hive did
    /// not take back: it recorded after none of them that the process which it holds runs on. Once it started another
    /// process, the one before that stays gone.
    fn stands(&self, session: SessionId, gone: impl Iterator<Item = Key>) -> Option<Key> {
        let resumed = self.sessions_resumed.get(&session);
        let marks = || resumed.into_iter().flatten();
        let mut first = None;
        for key in gone {
            first.get_or_insert(key);
            if marks().any(|(at, mark)| *at == key && *mark == Some(Mark::Hive)) {
                break;
            }
            let until_hives = marks()
                .filter(|(at, _)| **at > key)
                .take_while(|(_, mark)| **mark != Some(Mark::Hive));
            if { until_hives }.any(|(_, mark)| *mark == Some(Mark::RanOn)) {
                first = None;
            }
        }
        first
    }

    /// What says that whoever asked in the session before it is gone, in the order of time: each end of the session, and
    /// each record of Hive that it goes on with it.
    fn gone(&self, session: SessionId) -> impl Iterator<Item = Key> {
        let ends = self.sessions_ended.get(&session).into_iter().flatten();
        let resumed = self.sessions_resumed.get(&session).into_iter().flatten();
        let goes_on = resumed.filter(|(_, mark)| **mark == Some(Mark::Hive));
        let gone: BTreeSet<Key> = ends.chain(goes_on.map(|(key, _)| key)).copied().collect();
        gone.into_iter()
    }

    /// The end of a session for what was raised at it at `raised`: the earliest of its ends and of the records of
    /// Hive that it goes on with it, that the session did not go on after until then. It went on where it was resumed
    /// or started a turn: a harness may report no resume of a session that it goes on in, as after an end that
    /// another harness of it reported.
    pub fn session_ended(&self, session: SessionId, raised: Timestamp) -> Option<Key> {
        let until = |key: &&Key| key.0 <= raised;
        let resumed = self.sessions_resumed.get(&session);
        let resumed = resumed.and_then(|of| of.keys().rfind(until));
        let turned = self.turns_started.get(&session);
        let last = resumed.max(turned.and_then(|of| of.iter().rfind(until)));
        (self.gone(session)).find(|end| last.is_none_or(|last| end > last))
    }

    /// The earliest start of a turn of a session after a time.
    pub fn prompted(&self, session: SessionId, after: Timestamp) -> Option<Key> {
        self.turns_started
            .get(&session)?
            .iter()
            .find(|(at, _)| *at > after)
            .copied()
    }

    /// The items about a request.
    pub fn items_about(&self, request: EventId) -> Vec<NeedsYouId> {
        self.asked_by
            .get(&request)
            .map(|items| items.iter().copied().collect())
            .unwrap_or_default()
    }

    /// The requests that no item is about yet, or one that went with an end that Hive took back, that the harness has
    /// not decided and that have not ended, in the order of time and then of id: what [`super::source::permissions`]
    /// raises items for. In a session that Hive launched, those of its stream alone, as the module says.
    pub fn unasked(&self) -> Vec<&Request> {
        self.open
            .iter()
            .filter_map(|(_, request)| self.requests.get(request))
            .filter(|request| self.on_stream(request.event) || !self.launched(request.session))
            .filter(|request| self.decided(request.event).is_none())
            .collect()
    }

    /// Whether the stream of its session asked a request, which only a session has that Hive launched.
    pub(super) fn on_stream(&self, request: EventId) -> bool {
        self.streamed.contains(&request)
    }

    /// Whether the adapter's steer commands reach the session: Hive launched it, or goes on with it at somebody's word
    /// and its process is the last one on it, by the one rule that the run tree asks as well
    /// ([`Last::is_hives`]).
    pub fn launched(&self, session: SessionId) -> bool {
        self.launched.contains(&session) || self.is_gone_on_with(session)
    }

    /// Whether the last process on a session that the person started is one of Hive.
    fn is_gone_on_with(&self, session: SessionId) -> bool {
        let Some(resumed) = self.sessions_resumed.get(&session) else {
            return false;
        };
        let mut last = Last::default();
        for ((at, id), mark) in resumed {
            (mark.iter()).for_each(|mark| last.take(*mark, *at, *id));
        }
        for (at, id) in self.sessions_ended.get(&session).into_iter().flatten() {
            last.take(Mark::End, *at, *id);
        }
        last.is_hives()
    }

    /// Takes in one event that it reads.
    fn take(&mut self, event: &Event) {
        let key = (event.at, event.id);
        // An event that names a session or a run kept apart comes with its group, which the fold
        // brought back: the group stands again.
        if let Some(session) = event.session {
            self.kept.remove(&session);
        }
        if let Some(run) = event.run {
            self.kept_runs.remove(&run);
        }
        match &event.data {
            Data::NeedsYouRaised(item) => self.raise(key, event, item),
            Data::NeedsYouAnswered(answered) => {
                // The daemon alone writes an answer: what a hook, an import or telemetry says is none.
                if event.source == Source::Hive
                    && let Ok(answer) = answered.answer(event)
                {
                    let parts = self.parts(answered.item);
                    parts.answers.insert(key, answer);
                    parts.closed_at.insert(key, (event.run, event.session));
                    self.rewait(answered.item);
                }
            }
            Data::NeedsYouExpired(expired) => {
                let parts = self.parts(expired.item);
                parts.expiries.insert(key);
                parts.closed_at.insert(key, (event.run, event.session));
                self.rewait(expired.item);
            }
            Data::NeedsYouWithdrawn(withdrawn) => {
                let parts = self.parts(withdrawn.item);
                parts.withdrawals.insert(key, withdrawn.cause);
                parts.closed_at.insert(key, (event.run, event.session));
                self.rewait(withdrawn.item);
            }
            Data::NeedsYouDeferred(deferred) => {
                let parts = self.parts(deferred.item);
                parts.deferrals.insert(key, deferred.until);
                parts.closed_at.insert(key, (event.run, event.session));
            }
            Data::NeedsYouRulesConfirmed(_) | Data::NeedsYouRulesLapsed(_) => {
                self.confirmations.take(event);
            }
            Data::SecretCaught(_) | Data::SecretExposed(_) | Data::SecretPassed(_) => {
                if let Some((session, about)) = self.exposures.take(event) {
                    self.of_session
                        .entry(session)
                        .or_default()
                        .secrets
                        .insert(about);
                    self.reexposed(about);
                }
            }
            Data::PermissionRequested(requested) => {
                if let (Some(session), Some(turn)) = (event.session, event.turn) {
                    let of = self.of_session.entry(session).or_default();
                    of.requests.insert(event.id);
                    of.turns.insert(turn);
                    let asked = Request {
                        event: event.id,
                        at: event.at,
                        run: event.run,
                        agent: event.agent,
                        session,
                        turn,
                        harness_id: requested.harness_id.clone(),
                        tool: requested.tool.clone(),
                        class: requested.class.clone(),
                    };
                    if event.source == Source::LaunchStream {
                        self.streamed.insert(event.id);
                    } else {
                        self.streamed.remove(&event.id);
                    }
                    let ended = self.ended(&asked).is_some();
                    if let Some(before) = self.requests.insert(event.id, asked) {
                        self.open.remove(&(before.at, before.event));
                    }
                    if !ended && !self.is_asked_about(event.id, session) {
                        self.open.insert(key);
                    }
                    for item in self.items_about(event.id) {
                        self.rewait(item);
                    }
                }
            }
            Data::PermissionReported(reported) => {
                if let ReportOn::Requested { asked } = &reported.on {
                    if let Some(session) = event.session {
                        self.of_session
                            .entry(session)
                            .or_default()
                            .requests
                            .insert(reported.about);
                    }
                    let report = Report {
                        asked: asked.clone(),
                        on_stream: event.source == Source::LaunchStream,
                    };
                    let reports = self.reports.entry(reported.about).or_default();
                    reports.insert(key, report);
                }
            }
            Data::PermissionDecided(decided) => {
                if let (Some(session), Some(call)) = (event.session, &decided.harness_id) {
                    self.of_session
                        .entry(session)
                        .or_default()
                        .decided
                        .insert(call.clone());
                    self.decisions
                        .entry((session, call.clone()))
                        .or_default()
                        .insert(key, decided.verdict);
                }
            }
            Data::ToolCalled(called) => {
                if let Some(turn) = event.turn {
                    self.turn_of(event.session, turn);
                    self.calls.entry(turn).or_default().insert(
                        key,
                        Call {
                            harness_id: called.harness_id.clone(),
                            tool: called.tool.clone(),
                        },
                    );
                }
            }
            Data::TurnStarted(_) => {
                if let Some(session) = event.session {
                    self.of_session.entry(session).or_default();
                    self.turns_started.entry(session).or_default().insert(key);
                }
            }
            Data::TurnEnded(_) => {
                if let Some(turn) = event.turn {
                    self.turn_of(event.session, turn);
                    let ends = self.turns_ended.entry(turn).or_default();
                    ends.insert(key, event.agent);
                    self.close(|asked| asked.turn == turn);
                }
            }
            Data::AgentFinished(finished) => {
                if let (Some(agent), Some(worker)) = (event.agent, &finished.worker) {
                    let of = self.of_session.entry(worker.session).or_default();
                    of.workers.insert(agent);
                    let ends = self.workers_ended.entry(agent).or_default();
                    ends.insert(key, event.run);
                    self.close(|asked| asked.agent == Some(agent));
                }
            }
            Data::SessionLaunched(_) => {
                if let Some(session) = event.session {
                    self.of_session.entry(session).or_default();
                    self.launched.insert(session);
                }
            }
            Data::SessionResumed(_) => {
                if let Some(session) = event.session {
                    self.of_session.entry(session).or_default();
                    let mark = Mark::of(event);
                    let resumed = self.sessions_resumed.entry(session).or_default();
                    resumed.insert(key, mark);
                    match mark {
                        Some(Mark::Hive) => self.close(|asked| asked.session == session),
                        Some(Mark::RanOn) => self.reopen(|asked| asked.session == session),
                        _ => {}
                    }
                }
            }
            Data::SessionEnded(_) => {
                if let Some(session) = event.session {
                    self.of_session.entry(session).or_default();
                    self.sessions_ended.entry(session).or_default().insert(key);
                    self.close(|asked| asked.session == session);
                }
            }
            _ => {}
        }
    }

    /// Takes the requests of which `of` that ended out of those that stand open.
    fn close(&mut self, of: impl Fn(&Request) -> bool) {
        let ended = |(_, request): &&(Timestamp, EventId)| {
            let asked = self.requests.get(request).filter(|asked| of(asked));
            asked.is_some_and(|asked| self.ended(asked).is_some())
        };
        let ended: Vec<_> = self.open.iter().filter(ended).copied().collect();
        for one in ended {
            self.open.remove(&one);
        }
        self.reanswered(of);
    }

    /// Puts the requests of which `of` that have not ended among those that stand open, where no item is
    /// about them, and the items about them among those that were answered, where an answer stands.
    fn reopen(&mut self, of: impl Fn(&Request) -> bool) {
        let stands = |asked: &&Request| {
            of(asked)
                && !self.is_asked_about(asked.event, asked.session)
                && self.ended(asked).is_none()
        };
        let stand: Vec<_> = (self.requests.values().filter(stands))
            .map(|asked| (asked.at, asked.event))
            .collect();
        self.open.extend(stand);
        let about: Vec<_> = (self.requests.values().filter(|asked| of(asked)))
            .flat_map(|asked| self.items_about(asked.event))
            .collect();
        for item in about {
            self.rewait(item);
        }
    }

    /// Whether an item is about the request `request` of the session `session`, other than one that went with an end
    /// of that session. One that is forgotten counts, since nothing says any more what became of it.
    fn is_asked_about(&self, request: EventId, session: SessionId) -> bool {
        let Some(items) = self.asked_by.get(&request) else {
            return false;
        };
        let went = |item: &NeedsYouId| {
            let entry = self.items.get(item).and_then(Parts::entry);
            let ends = || self.sessions_ended.get(&session).into_iter().flatten();
            entry.is_some_and(|entry| match entry.state() {
                State::Withdrawn { cause, .. } => ends().any(|(_, end)| *end == cause),
                _ => false,
            })
        };
        items.is_empty() || !items.iter().all(went)
    }

    /// Puts each request that the item `item` is about among those that stand open, or takes it out, as the items
    /// about it and its end say.
    fn reask(&mut self, item: NeedsYouId) {
        let raises = self.items.get(&item).into_iter();
        let raises = raises.flat_map(|parts| parts.raises.values());
        let about: BTreeSet<EventId> = raises
            .filter_map(|raise| match raise.item.kind {
                NeedsYouKind::Permission { request } => Some(request),
                _ => None,
            })
            .collect();
        for asked in about
            .iter()
            .filter_map(|request| self.requests.get(request))
        {
            let key = (asked.at, asked.event);
            if self.is_asked_about(asked.event, asked.session) || self.ended(asked).is_some() {
                self.open.remove(&key);
            } else {
                self.open.insert(key);
            }
        }
    }

    /// Takes in a raise: the earliest raise of an item decides its number.
    fn raise(&mut self, key: Key, event: &Event, item: &RaisedItem) {
        if let NeedsYouKind::Permission { request } = &item.kind {
            self.asked_by.entry(*request).or_default().insert(item.id);
            if let Some(session) = event.session {
                self.of_session
                    .entry(session)
                    .or_default()
                    .requests
                    .insert(*request);
            }
        }
        match (event.session, event.run) {
            (Some(session), _) => {
                self.of_session
                    .entry(session)
                    .or_default()
                    .items
                    .insert(item.id);
            }
            (None, Some(run)) => {
                self.of_run.entry(run).or_default().insert(item.id);
            }
            (None, None) => {}
        }
        let parts = self.items.entry(item.id).or_default();
        let before = parts.raises.first_key_value().map(|(&(at, _), _)| at);
        parts.raises.insert(
            key,
            Raise {
                item: item.clone(),
                run: event.run,
                agent: event.agent,
                session: event.session,
                turn: event.turn,
            },
        );
        let after = parts.raises.first_key_value().map(|(&(at, _), _)| at);
        if let Some(at) = before {
            if let Ok(place) = self.order.binary_search(&(at, item.id)) {
                self.order.remove(place);
            }
            self.unindexed(at, item.id);
        }
        if let Some(at) = after
            && let Err(place) = self.order.binary_search(&(at, item.id))
        {
            self.order.insert(place, (at, item.id));
        }
        self.rewait(item.id);
    }

    /// Takes an event that comes again in place of the earlier text of its id, which was of the
    /// same kind, session and turn, and says whether what it then holds is known: it is not for an
    /// event of an item, nor where the new text no longer names what the earlier one was kept
    /// under.
    fn take_again(&mut self, event: &Event) -> bool {
        let mut keys = None;
        match &event.data {
            // A request is kept by its id, and a launch says nothing but that it was.
            Data::PermissionRequested(_) | Data::SessionLaunched(_) => {}
            Data::ToolCalled(_) => {
                if let Some(calls) = event.turn.and_then(|turn| self.calls.get_mut(&turn)) {
                    calls.retain(|(_, held), _| *held != event.id);
                }
            }
            Data::TurnStarted(_) => {
                keys = (event.session).and_then(|session| self.turns_started.get_mut(&session));
            }
            Data::TurnEnded(_) => {
                if let Some(ends) = event.turn.and_then(|turn| self.turns_ended.get_mut(&turn)) {
                    ends.retain(|(_, held), _| *held != event.id);
                }
            }
            // The id of such an end names the worker and its session, so every text of it names them.
            Data::AgentFinished(_) => {
                if let Some(ends) = (event.agent).and_then(|of| self.workers_ended.get_mut(&of)) {
                    ends.retain(|(_, held), _| *held != event.id);
                }
            }
            Data::SessionResumed(_) => {
                let of =
                    (event.session).and_then(|session| self.sessions_resumed.get_mut(&session));
                if let Some(resumed) = of {
                    resumed.retain(|(_, held), _| *held != event.id);
                }
            }
            Data::SessionEnded(_) => {
                keys = (event.session).and_then(|session| self.sessions_ended.get_mut(&session));
            }
            Data::PermissionDecided(decided) => {
                let (Some(session), Some(call)) = (event.session, &decided.harness_id) else {
                    return false;
                };
                self.undecide(session, call, event.id);
            }
            Data::PermissionReported(reported) => {
                let of_request = matches!(reported.on, ReportOn::Requested { .. });
                if !self.unreport(event, reported.about, of_request) {
                    return false;
                }
            }
            _ => return false,
        }
        if let Some(keys) = keys {
            keys.retain(|(_, held)| *held != event.id);
        }
        self.take(event);
        // An end that comes again at another time may end no more what it ended.
        match &event.data {
            Data::TurnEnded(_) => self.reopen(|asked| event.turn == Some(asked.turn)),
            Data::AgentFinished(_) => self.reopen(|asked| event.agent == asked.agent),
            Data::SessionEnded(_) | Data::SessionResumed(_) => {
                let of = |asked: &Request| event.session == Some(asked.session);
                // An end that was taken back before stands again, where the record of that says something else now.
                self.close(of);
                self.reopen(of);
            }
            _ => {}
        }
        true
    }

    /// Whether it holds a raise by the id of its event.
    fn holds_raise(&self, id: Uuid) -> bool {
        let mut raises = self.items.values().flat_map(|parts| parts.raises.keys());
        raises.any(|(_, event)| event.as_bytes() == id.as_bytes())
    }

    /// Takes back what a report said of the request `about`, where its new text says something of a
    /// request too, and says whether nothing else is held of the report. It is about the same
    /// event in every text, since its id is made from that event; the reports on every request of
    /// the session are looked through only where the inbox holds none of it, as it does of a report
    /// on a decision.
    fn unreport(&mut self, event: &Event, about: EventId, of_request: bool) -> bool {
        let of_it = |(_, held): &Key| *held == event.id;
        if let Some(held) = self.reports.get_mut(&about)
            && held.keys().any(of_it)
        {
            if of_request {
                held.retain(|key, _| !of_it(key));
            }
            return of_request;
        }
        let requests = event
            .session
            .and_then(|session| self.of_session.get(&session));
        let mut held = (requests.into_iter().flat_map(|of| &of.requests))
            .filter_map(|about| self.reports.get(about))
            .flat_map(BTreeMap::keys);
        !held.any(of_it)
    }

    /// Takes back a decision of a session, whichever call it named. It is most often of the call
    /// that its new text names, since its id is made from the call, and then the other calls of
    /// the session, as many as it is long, are not looked at.
    fn undecide(&mut self, session: SessionId, call: &ExternalId, event: EventId) {
        let of_call = self.decisions.get_mut(&(session, call.clone()));
        if let Some(held) = of_call.filter(|held| held.keys().any(|(_, held)| *held == event)) {
            // The new text comes under the same call, so the call stays among those decided.
            held.retain(|(_, held), _| *held != event);
            return;
        }
        let Some(of) = self.of_session.get_mut(&session) else {
            return;
        };
        let decisions = &mut self.decisions;
        of.decided.retain(|call| {
            let key = (session, call.clone());
            let Some(held) = decisions.get_mut(&key) else {
                return false;
            };
            held.retain(|(_, held), _| *held != event);
            let left = !held.is_empty();
            if !left {
                decisions.remove(&key);
            }
            left
        });
    }

    /// Takes back every event of an item for which `gone` says so, by its id and its place, and
    /// the item where none is left.
    fn part_with(&mut self, item: NeedsYouId, gone: &dyn Fn(EventId, &Place) -> bool) {
        let Some(parts) = self.items.get_mut(&item) else {
            return;
        };
        // By name, so that what an item comes to hold does not compile until it is taken back here.
        let Parts {
            raises,
            answers,
            expiries,
            withdrawals,
            deferrals,
            closed_at,
        } = &mut *parts;
        let before = raises.first_key_value().map(|(&(at, _), _)| at);
        raises.retain(|(_, event), raise| !gone(*event, &(raise.run, raise.session)));
        let after = raises.first_key_value().map(|(&(at, _), _)| at);
        closed_at.retain(|(_, event), place| !gone(*event, place));
        answers.retain(|key, _| closed_at.contains_key(key));
        expiries.retain(|key| closed_at.contains_key(key));
        withdrawals.retain(|key, _| closed_at.contains_key(key));
        deferrals.retain(|key, _| closed_at.contains_key(key));
        if *parts == Parts::default() {
            self.items.remove(&item);
        }
        if let Some(at) = before {
            self.unindexed(at, item);
        }
        // An item whose place stays is not moved: that would shift the rest of the list for each item.
        if before != after {
            if let Some(at) = before
                && let Ok(place) = self.order.binary_search(&(at, item))
            {
                self.order.remove(place);
            }
            if let Some(at) = after
                && let Err(place) = self.order.binary_search(&(at, item))
            {
                self.order.insert(place, (at, item));
            }
        }
        self.rewait(item);
    }

    /// Takes an item that was raised at `at` out of each index of items.
    fn unindexed(&mut self, at: Timestamp, item: NeedsYouId) {
        self.waits.remove(&(at, item));
        self.answered.remove(&(at, item));
        self.limits.remove(&(at, item));
    }

    /// Puts an item in each index of items or takes it out of it, as what it is about and where it stands
    /// say.
    fn rewait(&mut self, item: NeedsYouId) {
        #[cfg(test)]
        REWAITED.with(|count| count.set(count.get() + 1));
        self.reexposed(item);
        let Some(parts) = self.items.get(&item) else {
            return;
        };
        let Some((&(at, _), _)) = parts.raises.first_key_value() else {
            return;
        };
        let entry = parts.entry();
        let answered = entry.as_ref().is_some_and(|entry| self.goes_on(entry));
        let of_a_limit = (entry.as_ref())
            .is_some_and(|entry| matches!(entry.raised.kind, NeedsYouKind::Limit { .. }));
        if entry.is_some_and(|entry| entry.state().waits()) {
            self.waits.insert((at, item));
        } else {
            self.waits.remove(&(at, item));
        }
        if answered {
            self.answered.insert((at, item));
        } else {
            self.answered.remove(&(at, item));
        }
        if of_a_limit {
            self.limits.insert((at, item));
        } else {
            self.limits.remove(&(at, item));
        }
        self.reask(item);
    }

    /// Says to the secrets that were found whether an event raised the item that is about one.
    fn reexposed(&mut self, item: NeedsYouId) {
        let raised = (self.items.get(&item)).is_some_and(|parts| !parts.raises.is_empty());
        self.exposures.is_raised(item, raised);
    }

    /// Whether an item is a permission with an answer in force, whose request has not ended.
    fn goes_on(&self, entry: &Entry) -> bool {
        let NeedsYouKind::Permission { request } = &entry.raised.kind else {
            return false;
        };
        matches!(entry.state(), State::Taken(_) | State::Answered(_))
            && (self.requests.get(request)).is_some_and(|asked| self.ended(asked).is_none())
    }

    /// Takes the items about the requests of which `of` out of the index of what was answered, where the
    /// request ended, and those whose request is forgotten. The others are not looked at any closer, since each
    /// end of a turn comes by here.
    fn reanswered(&mut self, of: impl Fn(&Request) -> bool) {
        let about = |item: &NeedsYouId| {
            let raised = self.items.get(item)?.raises.first_key_value()?.1;
            match &raised.item.kind {
                NeedsYouKind::Permission { request } => self.requests.get(request),
                _ => None,
            }
        };
        let ended: Vec<_> = (self.answered.iter().map(|(_, item)| *item))
            .filter(|item| about(item).is_none_or(&of))
            .collect();
        for item in ended {
            self.rewait(item);
        }
    }

    /// Whether an item waits, as the index says.
    fn waits(&self, item: NeedsYouId) -> bool {
        self.items
            .get(&item)
            .and_then(|parts| parts.raises.first_key_value())
            .is_some_and(|(&(at, _), _)| self.waits.contains(&(at, item)))
    }

    /// Notes a turn of a session, where the event names the session.
    fn turn_of(&mut self, session: Option<SessionId>, turn: TurnId) {
        if let Some(session) = session {
            self.of_session
                .entry(session)
                .or_default()
                .turns
                .insert(turn);
        }
    }

    /// Forgets an item: everything of it but its place in the order of the numbers, and the
    /// events that close it at another place than its raise, as the module says.
    fn forget_item(&mut self, item: NeedsYouId) {
        let Some(parts) = self.items.remove(&item) else {
            return;
        };
        if let Some(kept) = parts.kept() {
            self.items.insert(item, kept);
        }
        if let Some((&(at, _), _)) = parts.raises.first_key_value() {
            self.unindexed(at, item);
        }
        for raise in parts.raises.values() {
            if let Some(of) = raise
                .session
                .and_then(|session| self.of_session.get_mut(&session))
            {
                of.items.remove(&item);
            }
            if let Some(items) = raise.run.and_then(|run| self.of_run.get_mut(&run)) {
                items.remove(&item);
            }
            if let NeedsYouKind::Permission { request } = &raise.item.kind
                && let Some(items) = self.asked_by.get_mut(request)
            {
                items.remove(&item);
            }
        }
    }

    /// Forgets a session: its requests with their reports and the items about them, its calls,
    /// its decisions, its turns, its ends and the items raised at it.
    fn forget_session(&mut self, session: SessionId) {
        self.kept.remove(&session);
        let Some(of) = self.of_session.remove(&session) else {
            return;
        };
        let OfSession {
            requests: of_requests,
            decided,
            turns,
            workers,
            items: of_items,
            secrets,
        } = of;
        for item in &of_items {
            self.forget_item(*item);
        }
        for about in &secrets {
            self.exposures.forget(*about);
        }
        // By name, as in `step_back`, so that a new table does not compile until it is said here
        // what a session leaves of it.
        let Self {
            requests,
            streamed,
            open,
            reports,
            asked_by,
            decisions,
            calls,
            turns_ended,
            workers_ended,
            turns_started,
            sessions_resumed,
            sessions_ended,
            launched,
            // Went above.
            exposures: _,
            // Of the items, which went above. The order of the numbers is kept.
            items: _,
            order: _,
            waits: _,
            answered: _,
            limits: _,
            // Where the session itself went from.
            of_session: _,
            kept: _,
            // Of a run and no session.
            of_run: _,
            kept_runs: _,
            // Of no group.
            confirmations: _,
            unplaced: _,
        } = self;
        for request in &of_requests {
            if let Some(asked) = requests.remove(request) {
                open.remove(&(asked.at, asked.event));
            }
            streamed.remove(request);
            reports.remove(request);
            asked_by.remove(request);
        }
        for call in decided {
            decisions.remove(&(session, call));
        }
        for turn in &turns {
            calls.remove(turn);
            turns_ended.remove(turn);
        }
        for worker in &workers {
            workers_ended.remove(worker);
        }
        turns_started.remove(&session);
        sessions_resumed.remove(&session);
        sessions_ended.remove(&session);
        launched.remove(&session);
        // The requests of the session are gone, so no other item is looked at.
        self.reanswered(|_| false);
    }

    /// The fold of a session of a folded group: forgotten whole where none of its items waits and
    /// no item that waits is about one of its requests, wherever that item was raised, and
    /// otherwise kept apart without the items that no longer wait.
    fn part_session(&mut self, session: SessionId) {
        let Some(of) = self.of_session.get(&session) else {
            self.kept.remove(&session);
            return;
        };
        let (waiting, closed): (Vec<NeedsYouId>, Vec<NeedsYouId>) =
            of.items.iter().partition(|item| self.waits(**item));
        let asked = of
            .requests
            .iter()
            .filter_map(|request| self.asked_by.get(request))
            .flatten()
            .any(|item| self.waits(*item));
        if waiting.is_empty() && !asked {
            self.forget_session(session);
            return;
        }
        for item in closed {
            self.forget_item(item);
            self.exposures.forget(item);
        }
        self.kept.insert(session);
    }

    /// The fold of the items at a run of a folded group and at no session: those that no longer
    /// wait go, and those that wait are kept apart.
    fn part_run(&mut self, run: RunId) {
        let Some(items) = self.of_run.get(&run) else {
            self.kept_runs.remove(&run);
            return;
        };
        let (waiting, closed): (Vec<NeedsYouId>, Vec<NeedsYouId>) =
            items.iter().partition(|item| self.waits(**item));
        for item in closed {
            self.forget_item(item);
        }
        if waiting.is_empty() {
            self.of_run.remove(&run);
            self.kept_runs.remove(&run);
        } else {
            self.kept_runs.insert(run);
        }
    }

    /// The parts of an item, made empty where none came yet.
    fn parts(&mut self, item: NeedsYouId) -> &mut Parts {
        self.items.entry(item).or_default()
    }
}

/// The inbox parts its state by the sessions and the runs of a group, as the module says. It
/// names no group.
impl Parted for Inbox {
    /// Forgets the items of the group that no longer wait and what it holds of its sessions, and
    /// keeps apart each session and run with an item that waits.
    fn forget(&mut self, group: &Group) {
        for session in &group.sessions {
            self.part_session(*session);
        }
        for run in &group.runs {
            self.part_run(*run);
        }
    }

    /// Forgets what it kept apart and no longer waits.
    fn folded(&mut self) {
        let kept: Vec<SessionId> = self.kept.iter().copied().collect();
        for session in kept {
            self.part_session(session);
        }
        let kept: Vec<RunId> = self.kept_runs.iter().copied().collect();
        for run in kept {
            self.part_run(run);
        }
    }

    /// In place, an event of a call, a request, a decision, a turn or the life of a session, of one
    /// kind, one session and one turn in every text of its id, where this build reads the new one, and
    /// a confirmation of the standing rules or a lapse, of one kind in every text.
    fn takes_again(&mut self, event: &Stored, before: &Before) -> bool {
        let id = event.event.id();
        let may_be_raise = !before.same_kind()
            || (event.stated.kind.as_ref()).is_some_and(|kind| kind.as_str() == RAISED);
        if may_be_raise && !self.holds_raise(id) {
            self.unplaced = true;
        }
        if before.same_kind() && (event.stated.kind.as_ref()).is_some_and(Confirmations::are_of) {
            self.confirmations.take_again(&event.event);
            return true;
        }
        let ReadEvent::Read(event) = &event.event else {
            return false;
        };
        before.same_kind() && before.same_tree() && self.take_again(event)
    }

    /// Takes back every event of the group, those of the items that wait too, and keeps what events
    /// of other groups say of the same items and what it keeps apart of a part of the group. It
    /// says `false` in the three cases that the module leaves to a rebuild.
    fn step_back(&mut self, group: &Group, again: &BTreeSet<Uuid>) -> bool {
        let sessions = &group.sessions;
        let came = |event: EventId| again.contains(&Uuid::from_bytes(*event.as_bytes()));
        let gone = |event: EventId, (run, session): &Place| {
            came(event)
                || match session {
                    Some(session) => sessions.contains(session),
                    None => run.is_some_and(|run| group.runs.contains(&run)),
                }
        };
        let closes_unraised = (self.items.values()).any(|parts| {
            parts.raises.is_empty() && parts.closed_at.keys().any(|(_, event)| came(*event))
        });
        let (mut requests, mut turns) = (BTreeSet::new(), BTreeSet::new());
        for of in sessions
            .iter()
            .filter_map(|session| self.of_session.get(session))
        {
            requests.extend(&of.requests);
            turns.extend(&of.turns);
        }
        // A raise at no session is of the group too, and so is the request that it is about.
        for ((_, event), raise) in self.items.values().flat_map(|parts| &parts.raises) {
            if let NeedsYouKind::Permission { request } = &raise.item.kind
                && gone(*event, &(raise.run, raise.session))
            {
                requests.insert(*request);
            }
        }
        // The end of a worker says in what it holds alone which session the worker is in, and comes again with
        // the group of its run. That is the group of the session, or the one is left without the other.
        let comes_again = |((_, event), run): (&Key, &Option<RunId>)| {
            came(*event) || run.is_some_and(|run| group.runs.contains(&run))
        };
        let elsewhere = (self.of_session.iter()).any(|(session, of)| {
            let is_of_it = sessions.contains(session);
            let mut ends = (of.workers.iter())
                .filter_map(|worker| self.workers_ended.get(worker))
                .flatten();
            ends.any(|end| comes_again(end) != is_of_it)
                || !is_of_it
                    && !(of.requests.is_disjoint(&requests) && of.turns.is_disjoint(&turns))
        });
        if self.unplaced || closes_unraised || elsewhere {
            return false;
        }
        let items: Vec<NeedsYouId> = self.items.keys().copied().collect();
        for item in items {
            self.part_with(item, &gone);
        }
        for session in sessions {
            if let Some(of) = self.of_session.get_mut(session) {
                of.items.clear();
            }
            self.forget_session(*session);
        }
        // By name, so that a new table does not compile until it is said here how the group is taken
        // out of it.
        let Self {
            items,
            of_run,
            kept_runs,
            asked_by,
            // With each item, in `part_with`.
            order: _,
            waits: _,
            answered: _,
            limits: _,
            // With each session, in `forget_session`.
            open: _,
            of_session: _,
            kept: _,
            requests: _,
            streamed: _,
            reports: _,
            calls: _,
            decisions: _,
            turns_started: _,
            turns_ended: _,
            workers_ended: _,
            sessions_resumed: _,
            sessions_ended: _,
            launched: _,
            exposures: _,
            // Of no group: each that comes again is taken in place.
            confirmations: _,
            // Asked above: a rebuild clears it.
            unplaced: _,
        } = self;
        for run in &group.runs {
            of_run.remove(run);
            kept_runs.remove(run);
        }
        // An item raised at no session of the group may be about one of its requests.
        for request in &requests {
            asked_by.remove(request);
        }
        for (item, parts) in &*items {
            for raise in parts.raises.values() {
                if let NeedsYouKind::Permission { request } = &raise.item.kind
                    && requests.contains(request)
                {
                    asked_by.entry(*request).or_default().insert(*item);
                }
            }
        }
        true
    }

    /// Whether it holds a session or a run for a group that stands: what it keeps apart for an
    /// item that waits is of a folded group, so that a later event that names it brings the group
    /// back.
    fn holds(&self, key: &GroupKey) -> bool {
        match key {
            GroupKey::Session(session) => {
                self.of_session.contains_key(session) && !self.kept.contains(session)
            }
            GroupKey::Run(run) => self.of_run.contains_key(run) && !self.kept_runs.contains(run),
            _ => false,
        }
    }
}

impl Projection for Inbox {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn version(&self) -> u32 {
        Self::VERSION
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(READS)
    }

    fn apply(&mut self, event: &Stored) {
        match &event.event {
            ReadEvent::Read(event) => self.take(event),
            ReadEvent::Unread(unread) => self.confirmations.take_unread(unread),
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}
