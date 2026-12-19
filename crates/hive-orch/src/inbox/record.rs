//! The projection of the inbox: every item, every answer, expiry, withdrawal and deferral, and the
//! requests for permissions and the turns and sessions that the cause of an item may end with.
//!
//! The daemon follows the log with it among the projections of the hub. Its state depends only on
//! the set of events it took: it keeps every event it reads by its time and its id, and each
//! question takes the earliest or the latest of them, as the question says. The suite
//! `hive_store::contract::suite::check_order_of_arrival` holds it to that.
//!
//! A decision of the harness is paired with its request by the harness's id of the call, within
//! the session, where both name one. Where neither does, the requests of one turn for one tool are
//! paired with the decisions of that turn for that tool one by one, in the order of time and then
//! of id, as a call is paired with its end.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::body::BodyRef;
use hive_core::event::permission::{PermissionVerdict, ReportOn};
use hive_core::event::tool::ToolClass;
use hive_core::event::{Data, Event, EventId, ReadEvent};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId, TurnId};
use hive_core::needs::{Answer, NeedsYouId, NeedsYouKind, RaisedItem};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};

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

/// A decision of the harness, as the inbox keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Decision {
    session: SessionId,
    turn: TurnId,
    harness_id: Option<ExternalId>,
    tool: ExternalId,
    verdict: PermissionVerdict,
}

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
}

impl Parts {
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

/// The projection of the inbox.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Inbox {
    items: BTreeMap<NeedsYouId, Parts>,
    order: BTreeSet<(Timestamp, NeedsYouId)>,
    requests: BTreeMap<EventId, Request>,
    reports: BTreeMap<EventId, BTreeMap<Key, Option<BodyRef>>>,
    decisions: BTreeMap<Key, Decision>,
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
    pub const VERSION: u32 = 1;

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
        let before = self.order.range(..(raised_at, item)).count();
        u32::try_from(before + 1).ok().map(Number)
    }

    /// The item of a number.
    pub fn by_number(&self, number: Number) -> Option<NeedsYouId> {
        let place = usize::try_from(number.0.checked_sub(1)?).ok()?;
        self.order.iter().nth(place).map(|&(_, item)| item)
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
        let mut entries = self.entries();
        entries.retain(|entry| entry.state().waits());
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
        let decisions = self.decisions.iter().filter(|(_, decision)| {
            decision.session == asked.session && decision.harness_id == asked.harness_id
        });
        if asked.harness_id.is_some() {
            return decisions
                .map(|(&key, decision)| (key, decision.verdict))
                .next();
        }
        let place = self
            .requests
            .values()
            .filter(|other| {
                other.turn == asked.turn && other.tool == asked.tool && other.harness_id.is_none()
            })
            .filter(|other| (other.at, other.event) < (asked.at, asked.event))
            .count();
        decisions
            .filter(|(_, decision)| decision.turn == asked.turn && decision.tool == asked.tool)
            .nth(place)
            .map(|(&key, decision)| (key, decision.verdict))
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
        let mut unasked: Vec<&Request> = self
            .requests
            .values()
            .filter(|request| !self.asked_by.contains_key(&request.event))
            .filter(|request| self.outcome(request.event) == Outcome::Pending)
            .collect();
        unasked.sort_by_key(|request| (request.at, request.event));
        unasked
    }

    /// Whether Hive launched the session, so that the adapter's steer commands reach it.
    pub fn launched(&self, session: SessionId) -> bool {
        self.launched.contains(&session)
    }

    /// Takes in one event that it reads.
    fn take(&mut self, event: &Event) {
        let key = (event.at, event.id);
        match &event.data {
            Data::NeedsYouRaised(item) => self.raise(key, event, item),
            Data::NeedsYouAnswered(answered) => {
                if let Ok(answer) = answered.answer(event) {
                    self.parts(answered.item).answers.insert(key, answer);
                }
            }
            Data::NeedsYouExpired(expired) => {
                self.parts(expired.item).expiries.insert(key);
            }
            Data::NeedsYouWithdrawn(withdrawn) => {
                self.parts(withdrawn.item)
                    .withdrawals
                    .insert(key, withdrawn.cause);
            }
            Data::NeedsYouDeferred(deferred) => {
                self.parts(deferred.item)
                    .deferrals
                    .insert(key, deferred.until);
            }
            Data::PermissionRequested(requested) => {
                if let (Some(session), Some(turn)) = (event.session, event.turn) {
                    self.requests.insert(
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
                }
            }
            Data::PermissionReported(reported) => {
                if let ReportOn::Requested { asked } = &reported.on {
                    self.reports
                        .entry(reported.about)
                        .or_default()
                        .insert(key, asked.clone());
                }
            }
            Data::PermissionDecided(decided) => {
                if let (Some(session), Some(turn)) = (event.session, event.turn) {
                    self.decisions.insert(
                        key,
                        Decision {
                            session,
                            turn,
                            harness_id: decided.harness_id.clone(),
                            tool: decided.tool.clone(),
                            verdict: decided.verdict,
                        },
                    );
                }
            }
            Data::TurnStarted(_) => {
                if let Some(session) = event.session {
                    self.turns_started.entry(session).or_default().insert(key);
                }
            }
            Data::TurnEnded(_) => {
                if let Some(turn) = event.turn {
                    self.turns_ended.entry(turn).or_default().insert(key);
                }
            }
            Data::SessionLaunched(_) => {
                if let Some(session) = event.session {
                    self.launched.insert(session);
                }
            }
            Data::SessionEnded(_) => {
                if let Some(session) = event.session {
                    self.sessions_ended.entry(session).or_default().insert(key);
                }
            }
            _ => {}
        }
    }

    /// Takes in a raise: the earliest raise of an item decides its number.
    fn raise(&mut self, key: Key, event: &Event, item: &RaisedItem) {
        if let NeedsYouKind::Permission { request } = &item.kind {
            self.asked_by.entry(*request).or_default().insert(item.id);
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
            self.order.remove(&(at, item.id));
        }
        if let Some(at) = after {
            self.order.insert((at, item.id));
        }
    }

    /// The parts of an item, made empty where none came yet.
    fn parts(&mut self, item: NeedsYouId) -> &mut Parts {
        self.items.entry(item).or_default()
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
