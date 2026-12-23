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
//! What waits is indexed, so that the hook pairs a request and the tick looks for what falls due
//! over what stands, never over every item ever raised: the items that wait, by their numbers, and
//! the requests that no item is about and whose turn and session have not ended. Each index is a
//! function of the set of events, as the rest of the state is.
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

use std::collections::{BTreeMap, BTreeSet};

use hive_core::body::BodyRef;
use hive_core::event::permission::{PermissionVerdict, ReportOn};
use hive_core::event::tool::ToolClass;
use hive_core::event::{Data, Event, EventId, ReadEvent};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId, TurnId};
use hive_core::needs::{Answer, NeedsYouId, NeedsYouKind, RaisedItem};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::log::fold::{Group, Key as GroupKey, Parted};

use super::item::{Deferral, Entry, Given, Number, Outcome};

/// The kinds the inbox reads.
pub const READS: &[&str] = &[
    "needs_you.raised",
    "needs_you.answered",
    "needs_you.expired",
    "needs_you.withdrawn",
    "needs_you.deferred",
    "permission.requested",
    "permission.reported",
    "permission.decided",
    "tool.called",
    "turn.started",
    "turn.ended",
    "session.launched",
    "session.ended",
];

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
    /// The items raised at it.
    items: BTreeSet<NeedsYouId>,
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
    /// The requests that no item is about and whose turn and session have not ended, by time and
    /// then by id.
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
    reports: BTreeMap<EventId, BTreeMap<Key, Option<BodyRef>>>,
    calls: BTreeMap<TurnId, BTreeMap<Key, Call>>,
    decisions: BTreeMap<(SessionId, ExternalId), BTreeMap<Key, PermissionVerdict>>,
    asked_by: BTreeMap<EventId, BTreeSet<NeedsYouId>>,
    turns_started: BTreeMap<SessionId, BTreeSet<Key>>,
    turns_ended: BTreeMap<TurnId, BTreeSet<Key>>,
    sessions_ended: BTreeMap<SessionId, BTreeSet<Key>>,
    launched: BTreeSet<SessionId>,
}

impl Inbox {
    /// Its name among the projections of the daemon.
    pub const NAME: &'static str = "inbox";

    /// The version of what it computes.
    pub const VERSION: u32 = 2;

    /// An empty inbox.
    pub fn new() -> Self {
        Self::default()
    }

    /// The item of an id, once an event raised it.
    pub fn entry(&self, item: NeedsYouId) -> Option<Entry> {
        self.items.get(&item)?.entry()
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
    /// body.
    pub fn asked(&self, request: EventId) -> Option<BodyRef> {
        self.reports.get(&request)?.values().find_map(Clone::clone)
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
        let ended = self.requests.get(&request).is_some_and(|asked| {
            self.turn_ended(asked.turn).is_some() || self.session_ended(asked.session).is_some()
        });
        if ended {
            Outcome::Undecided
        } else {
            Outcome::Pending
        }
    }

    /// The earliest end of a turn.
    pub fn turn_ended(&self, turn: TurnId) -> Option<Key> {
        self.turns_ended.get(&turn)?.first().copied()
    }

    /// The earliest end of a session.
    pub fn session_ended(&self, session: SessionId) -> Option<Key> {
        self.sessions_ended.get(&session)?.first().copied()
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

    /// The requests that no item is about yet, that the harness has not decided, and whose turn
    /// and session have not ended, in the order of time and then of id: what
    /// [`super::source::permissions`] raises items for.
    pub fn unasked(&self) -> Vec<&Request> {
        self.open
            .iter()
            .filter_map(|(_, request)| self.requests.get(request))
            .filter(|request| self.decided(request.event).is_none())
            .collect()
    }

    /// Whether Hive launched the session, so that the adapter's steer commands reach it.
    pub fn launched(&self, session: SessionId) -> bool {
        self.launched.contains(&session)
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
                if let Ok(answer) = answered.answer(event) {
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
            Data::PermissionRequested(requested) => {
                if let (Some(session), Some(turn)) = (event.session, event.turn) {
                    let of = self.of_session.entry(session).or_default();
                    of.requests.insert(event.id);
                    of.turns.insert(turn);
                    let before = self.requests.insert(
                        event.id,
                        Request {
                            event: event.id,
                            at: event.at,
                            run: event.run,
                            agent: event.agent,
                            session,
                            turn,
                            harness_id: requested.harness_id.clone(),
                            tool: requested.tool.clone(),
                            class: requested.class.clone(),
                        },
                    );
                    if let Some(before) = before {
                        self.open.remove(&(before.at, before.event));
                    }
                    let ended =
                        self.turn_ended(turn).is_some() || self.session_ended(session).is_some();
                    if !ended && !self.asked_by.contains_key(&event.id) {
                        self.open.insert(key);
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
                    self.reports
                        .entry(reported.about)
                        .or_default()
                        .insert(key, asked.clone());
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
                    self.turns_ended.entry(turn).or_default().insert(key);
                    let requests = &self.requests;
                    self.open.retain(|(_, request)| {
                        requests.get(request).is_none_or(|asked| asked.turn != turn)
                    });
                }
            }
            Data::SessionLaunched(_) => {
                if let Some(session) = event.session {
                    self.of_session.entry(session).or_default();
                    self.launched.insert(session);
                }
            }
            Data::SessionEnded(_) => {
                if let Some(session) = event.session {
                    self.of_session.entry(session).or_default();
                    self.sessions_ended.entry(session).or_default().insert(key);
                    let requests = &self.requests;
                    self.open.retain(|(_, request)| {
                        requests
                            .get(request)
                            .is_none_or(|asked| asked.session != session)
                    });
                }
            }
            _ => {}
        }
    }

    /// Takes in a raise: the earliest raise of an item decides its number.
    fn raise(&mut self, key: Key, event: &Event, item: &RaisedItem) {
        if let NeedsYouKind::Permission { request } = &item.kind {
            self.asked_by.entry(*request).or_default().insert(item.id);
            if let Some(asked) = self.requests.get(request) {
                self.open.remove(&(asked.at, asked.event));
            }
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
            self.waits.remove(&(at, item.id));
        }
        if let Some(at) = after
            && let Err(place) = self.order.binary_search(&(at, item.id))
        {
            self.order.insert(place, (at, item.id));
        }
        self.rewait(item.id);
    }

    /// Puts an item in the index of what waits, or takes it out, as where it stands says.
    fn rewait(&mut self, item: NeedsYouId) {
        let Some(parts) = self.items.get(&item) else {
            return;
        };
        let Some((&(at, _), _)) = parts.raises.first_key_value() else {
            return;
        };
        if parts.entry().is_some_and(|entry| entry.state().waits()) {
            self.waits.insert((at, item));
        } else {
            self.waits.remove(&(at, item));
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
            self.waits.remove(&(at, item));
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
        for item in &of.items {
            self.forget_item(*item);
        }
        for request in &of.requests {
            if let Some(asked) = self.requests.remove(request) {
                self.open.remove(&(asked.at, asked.event));
            }
            self.reports.remove(request);
            self.asked_by.remove(request);
        }
        for call in of.decided {
            self.decisions.remove(&(session, call));
        }
        for turn in &of.turns {
            self.calls.remove(turn);
            self.turns_ended.remove(turn);
        }
        self.turns_started.remove(&session);
        self.sessions_ended.remove(&session);
        self.launched.remove(&session);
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
        if let ReadEvent::Read(event) = &event.event {
            self.take(event);
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}
