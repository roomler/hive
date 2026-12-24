//! The projection of cost: every model request priced once, summed along the tree, with the
//! clock of the prompt cache that each request finds (`docs/concepts/cost.md`, `cache.md`).
//!
//! # What it keeps
//!
//! Every `model_request.completed`, by session, in the order of its time and then of its id: so
//! the projection depends on the set of events and never on the order in which they came. Each
//! request is priced when it is taken, at its own time, by `PriceTable::cost` of `hive-core`, the
//! one function that prices: the row in force at the time of the request prices it, a request
//! whose cost is unknown is counted apart and never as nothing, and the cost of a request is
//! rounded once. The projection never prices again what it summed: a corrected table is a new
//! projection, made with it and rebuilt from the log, so the same events are priced again.
//!
//! A `model_request.completed` whose text this build does not read, a later version of the kind or
//! data that breaks a rule of the kind, is a request of unknown cost all the same: it is taken
//! from what its envelope states, its time, its session, its agent and its turn, with no model
//! and no tokens ([`Unpriced::Unread`]). It counts as one request in every sum that counts
//! requests and as one without a known cost in every sum of money, it waits as any request waits,
//! and it moves no clock of the cache and no context. Where its text is replaced by one that this
//! build reads, it is priced as any request, and the other way round.
//!
//! Beside the requests it keeps the compactions of each session (`session.compacted`), which the
//! context of a session and the price of a cold start read; the harness's own figure of the cost
//! of each request and the model it asked for (`model_request.reported` on `completed`, by the
//! precedence of [`report`]), whether or not the request came; the model that a request fell back
//! from (`model_request.fell_back`, by its session and the harness's id of the request); and the
//! kind of every other event of the family, so that a report whose `on` differs from the kind of
//! its event is counted as a difference. A `refused` is a marker beside its `completed`, and counts
//! nothing.
//!
//! What it keeps is parted by session ([`Parted`]): what each event gave is kept under the
//! session of the event, so a group of runs that folds takes its sessions with every request,
//! report and fallback of theirs (`docs/concepts/storage.md`, retention).
//!
//! It keeps besides every reading of the status of a session (`session.status_read`), by session
//! and point ([`status`]). A session that has requests of its own takes its cost, its cache and its
//! context from them alone. A session that has none, as one started by hand that no source reports
//! a request of, takes them from its readings: its cost is the harness's own figure of the latest
//! reading that states one, an estimate as every cost is, in one line beside no request.
//!
//! # The cache clock
//!
//! Each request moves the clock of the prompt cache of its model in its session ([`crate::
//! projections::cache`]), and a request that writes to the cache when the clock says cold, or
//! before any clock, is a cold start. The clocks follow the requests in the order of their time,
//! so a request that comes late moves the clocks of the requests after it, and the projection
//! works them out again from that request on, until a clock is as it was.
//!
//! # The sums
//!
//! Each session sums its requests into parts, one for each agent of the envelope, day and model:
//! the requests of a part are counted under one agent, on one day, by one model. A reading makes
//! lines of the parts ([`lines`]): it asks the tree where each session counts and with which
//! placements it ran, and a session that ran with more than one splits its parts at the points
//! where its placement changed. A part whose session does not count yet waits, and its amounts
//! are the figure of what waits ([`lines::Lines::waiting`]).
//!
//! # Taking an event in place of another
//!
//! An event that comes again replaces the earlier event of its id. The projection keeps what each
//! event that it took gave, by the id of the event: it takes that back and takes the new one, so
//! that a replacement never rebuilds a year of sums. Where the id is new, it takes the event as it
//! would apply it.

pub mod amounts;
pub mod day;
pub mod lines;
pub mod measures;
pub mod report;
pub mod spine;
pub mod status;

use core::ops::Bound;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::cost::{Billing, CostError, Money, PriceTable, TokenCounts};
use hive_core::event::model_request::{self, ReportOn};
use hive_core::event::{Data, KindName, ReadEvent, Unread, session};
use hive_core::id::{AgentId, ExternalId, SessionId, TurnId};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use uuid::Uuid;

use self::amounts::{Amounts, Beside};
use self::day::{Day, Zone};
use self::report::Precedence;
use crate::contract::{Projection, Reads, Stored};
use crate::log::fold::{Group, Key, Parted};
use crate::projections::cache::clock::{Clock, step};

/// Where an event stands among the events of its session: its time, and then its id.
pub type Point = (Timestamp, Uuid);

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    "model_request.completed",
    "model_request.failed",
    "model_request.retried",
    "model_request.refused",
    "model_request.fell_back",
    "model_request.reported",
    "session.compacted",
    "session.status_read",
];

/// Why the cost of a request is unknown.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unpriced {
    /// The text of the request is one that this build does not read: a later version of the kind,
    /// or data that breaks a rule of the kind.
    Unread,
    /// The price table does not price it.
    Price(CostError),
}

/// One request, as the projection keeps it.
///
/// A request whose text this build does not read is kept from what its envelope states, its
/// time, its session, its agent and its turn, as a request of unknown cost with no model, no
/// tokens and no harness id. It counts as one request in every sum that counts requests and as one
/// without a known cost in every sum of money, and it moves no clock of the cache and no context.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request {
    /// The id that the harness gave it, by which a `fell_back` of it is joined.
    pub harness_id: Option<ExternalId>,
    /// The agent of its envelope, which may be an agent hosted in the session of another.
    pub agent: Option<AgentId>,
    /// The turn of its envelope.
    pub turn: Option<TurnId>,
    /// The model that answered, as the harness wrote it; `None` for a request that this build
    /// does not read.
    pub model: Option<DialSetting>,
    /// Its tokens by class: none for a request that this build does not read.
    pub tokens: TokenCounts,
    /// What it was billed under.
    pub billing: Billing,
    /// The day of its time in the zone of the projection.
    pub day: Day,
    /// Its cost, priced at its time, or why it is unknown.
    pub cost: Result<Money, Unpriced>,
    /// The clock of the cache of its model in its session after it, `None` before any write and
    /// for a request that this build does not read.
    pub clock: Option<Clock>,
    /// Whether it wrote to the cache of its model and found it cold.
    pub cold: bool,
}

impl Request {
    /// A request that this build does not read, at a time, from the agent and the turn that its
    /// envelope states.
    fn unread(at: Timestamp, agent: Option<AgentId>, turn: Option<TurnId>, zone: &Zone) -> Self {
        Self {
            harness_id: None,
            agent,
            turn,
            model: None,
            tokens: TokenCounts::ZERO,
            billing: Billing::NONE,
            day: zone.day(at),
            cost: Err(Unpriced::Unread),
            clock: None,
            cold: false,
        }
    }
}

/// The part of a session that a request is summed into: the agent of its envelope, its day and
/// its model, as the model's stored text, `None` for the requests that this build does not read.
pub type Part = (Option<AgentId>, Day, Option<String>);

/// The model of a request as its stored text.
fn model_text(request: &Request) -> Option<String> {
    request
        .model
        .as_ref()
        .map(|model| model.as_str().to_owned())
}

/// The part of a request.
fn part_of(request: &Request) -> Part {
    (request.agent, request.day, model_text(request))
}

/// Whether a request is of a part.
fn in_part(request: &Request, part: &Part) -> bool {
    request.agent == part.0
        && request.day == part.1
        && request.model.as_ref().map(DialSetting::as_str) == part.2.as_deref()
}

/// What the cold start of a request adds to the amounts of its part: one cold start, with the
/// cost of the request, or one cold start whose cost is unknown.
fn cold_start(cost: &Result<Money, Unpriced>) -> Amounts {
    let (money, unpriced) = match cost {
        Ok(money) => (u128::from(money.micros()), 0),
        Err(_) => (0, 1),
    };
    Amounts {
        cold_starts: 1,
        cold_money: money,
        cold_unpriced: unpriced,
        ..Amounts::default()
    }
}

/// The sums of one part.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Sums {
    /// What its requests consumed.
    pub amounts: Amounts,
    /// Hive's price beside the harness's figure.
    pub beside: Beside,
    /// The time of its last request.
    pub last_at: Option<Timestamp>,
}

/// What the projection keeps of one session.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Chain {
    /// Its requests, by their point.
    pub requests: BTreeMap<Point, Request>,
    /// Its compactions, by their point.
    pub compactions: BTreeMap<Point, session::Compacted>,
    /// The sums of its parts.
    pub parts: BTreeMap<Part, Sums>,
}

impl Chain {
    /// The clock of a model after its last request before a point.
    fn clock_before(&self, model: &DialSetting, point: Point) -> Option<Clock> {
        self.requests
            .range(..point)
            .rev()
            .find(|(_, request)| request.model.as_ref() == Some(model))
            .and_then(|(_, request)| request.clock)
    }

    /// Adds a request to the sums of its part, with the harness's figure of it that stands.
    fn add_to_part(&mut self, at: Timestamp, request: &Request, figure: Option<Money>) {
        let sums = self.parts.entry(part_of(request)).or_default();
        sums.amounts
            .add(&Amounts::of(&request.cost, &request.tokens, request.cold));
        sums.beside.add(&Beside::of(&request.cost, figure));
        sums.last_at = sums.last_at.max(Some(at));
    }

    /// Takes the request at a point out of the chain and out of the sums of its part, with the
    /// harness's figure of it that stands, and works out the clocks of its model after it again.
    fn take_out(&mut self, point: Point, figure: Option<Money>) {
        let Some(request) = self.requests.remove(&point) else {
            return;
        };
        let part = part_of(&request);
        if let Some(sums) = self.parts.get_mut(&part) {
            sums.amounts
                .take(&Amounts::of(&request.cost, &request.tokens, request.cold));
            sums.beside.take(&Beside::of(&request.cost, figure));
            if sums.amounts.requests == 0 {
                self.parts.remove(&part);
            } else if sums.last_at == Some(point.0) {
                sums.last_at = self
                    .requests
                    .iter()
                    .filter(|(_, other)| in_part(other, &part))
                    .map(|((at, _), _)| *at)
                    .max();
            }
        }
        // A request that this build does not read moved no clock.
        if let Some(model) = &request.model {
            let before = self.clock_before(model, point);
            self.clocks_after(model, point, before);
        }
    }

    /// Works out the clocks of a model again after a point, from the clock that it had at the
    /// point, until a request's clock is as it was, and moves each cold start that changed
    /// between the sums of the parts.
    fn clocks_after(&mut self, model: &DialSetting, from: Point, mut running: Option<Clock>) {
        let mut moved: Vec<(Part, Amounts, bool)> = Vec::new();
        for (point, request) in self
            .requests
            .range_mut((Bound::Excluded(from), Bound::Unbounded))
        {
            if request.model.as_ref() != Some(model) {
                continue;
            }
            let after = step(running, point.0, &request.tokens);
            if after.cold != request.cold {
                moved.push((part_of(request), cold_start(&request.cost), after.cold));
                request.cold = after.cold;
            }
            if after.clock == request.clock {
                break;
            }
            request.clock = after.clock;
            running = after.clock;
        }
        for (part, cold, now) in moved {
            if let Some(sums) = self.parts.get_mut(&part) {
                if now {
                    sums.amounts.add(&cold);
                } else {
                    sums.amounts.take(&cold);
                }
            }
        }
    }
}

/// The kind of an event of the model request family, by the second word of its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    /// `completed`.
    Completed,
    /// `failed`.
    Failed,
    /// `retried`.
    Retried,
    /// `refused`.
    Refused,
    /// `fell_back`.
    FellBack,
}

impl Family {
    /// The kind that a report is on.
    fn on(on: &ReportOn) -> Self {
        match on {
            ReportOn::Completed { .. } => Self::Completed,
            ReportOn::Failed { .. } => Self::Failed,
            ReportOn::Retried { .. } => Self::Retried,
            ReportOn::FellBack { .. } => Self::FellBack,
        }
    }
}

/// How much a projection holds, as counts and not bytes, so that no bound depends on an allocator.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Kept {
    /// The sessions.
    pub sessions: usize,
    /// The events, by their id.
    pub events: usize,
    /// The events that a report is about, and the other facts kept by an event or a key.
    pub reports: usize,
}

/// What the projection took of one event, kept by the id of the event, so that it can take it
/// back where the event comes again.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Held {
    /// A `completed`: the request, in its session at its point.
    Request(SessionId, Point),
    /// A `session.compacted`, in its session at its point.
    Compaction(SessionId, Point),
    /// A `session.status_read`, in its session at its point.
    Status(SessionId, Point),
    /// A `failed`, a `retried` or a `refused` in its session, of which the projection keeps the
    /// kind alone.
    Kind(SessionId, Family),
    /// A `fell_back` in its session at its point, with the harness's id of the request where it
    /// names one.
    FellBack(SessionId, Option<ExternalId>, Point),
    /// A report in its session: the event it is about, the kind it is on, and where it stands
    /// among the reports of that event.
    Report {
        session: SessionId,
        about: Uuid,
        on: Family,
        precedence: Precedence,
    },
}

impl Held {
    /// The kind of the event of the family, where it is one.
    fn family(&self) -> Option<Family> {
        match self {
            Self::Request(..) => Some(Family::Completed),
            Self::Kind(_, family) => Some(*family),
            Self::FellBack(..) => Some(Family::FellBack),
            Self::Compaction(..) | Self::Status(..) | Self::Report { .. } => None,
        }
    }

    /// The session of the event: every kind that the projection reads sits in a session.
    fn session(&self) -> SessionId {
        match self {
            Self::Request(session, _)
            | Self::Compaction(session, _)
            | Self::Status(session, _)
            | Self::Kind(session, _)
            | Self::FellBack(session, ..)
            | Self::Report { session, .. } => *session,
        }
    }
}

/// Takes the fact of one report out of a map of facts by the event they are about, and the map of
/// that event where it is left empty.
fn take_fact<T>(
    facts: &mut BTreeMap<Uuid, BTreeMap<Precedence, T>>,
    about: Uuid,
    precedence: &Precedence,
) {
    if let Some(of) = facts.get_mut(&about) {
        of.remove(precedence);
        if of.is_empty() {
            facts.remove(&about);
        }
    }
}

/// The projection of cost.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cost {
    /// The prices it was made with.
    prices: PriceTable,
    /// The zone of its days.
    zone: Zone,
    /// Each session that a request or a compaction names.
    sessions: BTreeMap<SessionId, Chain>,
    /// The readings of the status of each session that one names, by their point.
    readings: BTreeMap<SessionId, BTreeMap<Point, status::Status>>,
    /// What each event that it took gave, by the id of the event.
    held: BTreeMap<Uuid, Held>,
    /// The ids of the events that `held` keeps, by the session of each: what goes with a session
    /// when its group folds.
    of_session: BTreeMap<SessionId, BTreeSet<Uuid>>,
    /// The harness's figure of the cost of each request, by the id of the request's event, from
    /// every report that states one, kept whether or not the request came.
    figures: BTreeMap<Uuid, BTreeMap<Precedence, Money>>,
    /// The model that each request asked for, by the id of the request, from every report that
    /// states one.
    asked: BTreeMap<Uuid, BTreeMap<Precedence, DialSetting>>,
    /// The model that a request fell back from, by its session and the harness id of the request.
    fell_back: BTreeMap<(SessionId, ExternalId), BTreeMap<Point, DialSetting>>,
}

impl Cost {
    /// The projection, before the first event, that prices with `prices` and counts days in
    /// `zone`.
    pub fn new(prices: PriceTable, zone: Zone) -> Self {
        Self {
            prices,
            zone,
            sessions: BTreeMap::new(),
            readings: BTreeMap::new(),
            held: BTreeMap::new(),
            of_session: BTreeMap::new(),
            figures: BTreeMap::new(),
            asked: BTreeMap::new(),
            fell_back: BTreeMap::new(),
        }
    }

    /// The prices it was made with.
    pub fn prices(&self) -> &PriceTable {
        &self.prices
    }

    /// The zone of its days.
    pub fn zone(&self) -> &Zone {
        &self.zone
    }

    /// What it keeps of a session.
    pub fn chain(&self, session: SessionId) -> Option<&Chain> {
        self.sessions.get(&session)
    }

    /// The sessions that a request or a compaction names, by id.
    pub fn chains(&self) -> impl Iterator<Item = (&SessionId, &Chain)> {
        self.sessions.iter()
    }

    /// The harness's figure of the cost of a request that stands, by the precedence of the
    /// reports.
    pub fn figure(&self, request: Uuid) -> Option<Money> {
        self.figures
            .get(&request)
            .and_then(|figures| figures.values().next().copied())
    }

    /// The model that a request asked for (B03, the rules a projection holds): `from` of a
    /// `fell_back` of the same request, joined by the harness id in its session, else `asked` of
    /// the report that stands, else unknown.
    pub fn asked(&self, request: Uuid) -> Option<&DialSetting> {
        self.fallen_from(request)
            .or_else(|| self.reported_asked(request))
    }

    /// The requests whose `fell_back` and report name two different models asked for: a
    /// difference that the projection counts.
    pub fn asked_differs(&self) -> u64 {
        let differ = self
            .held
            .iter()
            .filter(|(id, held)| {
                matches!(held, Held::Request(..))
                    && match (self.fallen_from(**id), self.reported_asked(**id)) {
                        (Some(from), Some(asked)) => from != asked,
                        _ => false,
                    }
            })
            .count();
        u64::try_from(differ).unwrap_or(u64::MAX)
    }

    /// The reports whose `on` differs from the kind of the event of the family that they are
    /// about: the differences that the projection counts (`docs/concepts/event.md`, reports). A
    /// report whose event has not come is none.
    pub fn differences(&self) -> u64 {
        let differ = self
            .held
            .values()
            .filter(|held| match held {
                Held::Report { about, on, .. } => self
                    .held
                    .get(about)
                    .and_then(Held::family)
                    .is_some_and(|kind| kind != *on),
                _ => false,
            })
            .count();
        u64::try_from(differ).unwrap_or(u64::MAX)
    }

    /// `from` of the first `fell_back` of a request that the projection holds, joined by the
    /// harness's id of the request in its session.
    fn fallen_from(&self, request: Uuid) -> Option<&DialSetting> {
        let Some(Held::Request(session, point)) = self.held.get(&request) else {
            return None;
        };
        let harness_id = self
            .sessions
            .get(session)?
            .requests
            .get(point)?
            .harness_id
            .clone()?;
        self.fell_back.get(&(*session, harness_id))?.values().next()
    }

    /// `asked` of the report on a request that stands.
    fn reported_asked(&self, request: Uuid) -> Option<&DialSetting> {
        self.asked.get(&request)?.values().next()
    }

    /// Takes a request: works out its clock from the requests of its model before it, puts it in
    /// its chain and adds it to its part, and works out the clocks of the requests after it.
    ///
    /// A request that this build does not read has no model, so it finds no clock and moves none.
    fn take_request(&mut self, point: Point, session: SessionId, mut request: Request) {
        let figure = self.figure(point.1);
        let chain = self.sessions.entry(session).or_default();
        let model = request.model.clone();
        let after = model
            .as_ref()
            .map(|model| step(chain.clock_before(model, point), point.0, &request.tokens));
        request.clock = after.and_then(|after| after.clock);
        request.cold = after.is_some_and(|after| after.cold);
        chain.add_to_part(point.0, &request, figure);
        let clock = request.clock;
        chain.requests.insert(point, request);
        if let Some(model) = &model {
            chain.clocks_after(model, point, clock);
        }
    }

    /// Takes an event that this build does not read. Where its text states the kind of a completed
    /// request, a time and a session, it is a request of unknown cost: it counts as a request,
    /// without a known cost, with no model and no tokens. Every other unread event gives nothing.
    fn take_unread(&mut self, unread: &Unread) {
        let completed = unread
            .kind()
            .is_some_and(|kind| *kind == KindName::of::<model_request::Completed>());
        let (true, Some(at), Some(session)) = (completed, unread.at(), unread.session()) else {
            return;
        };
        let point = (at, unread.id());
        let request = Request::unread(at, unread.agent(), unread.turn(), &self.zone);
        self.take_request(point, session, request);
        self.hold(unread.id(), Held::Request(session, point));
    }

    /// Keeps what an event gave, by its id and under its session.
    fn hold(&mut self, id: Uuid, held: Held) {
        self.of_session
            .entry(held.session())
            .or_default()
            .insert(id);
        self.held.insert(id, held);
    }

    /// Moves a held request between the sums of `Beside`, where the harness's figure of it that
    /// stands changed from `before`.
    fn refigure(&mut self, request: Uuid, before: Option<Money>) {
        let after = self.figure(request);
        if after == before {
            return;
        }
        let Some(Held::Request(session, point)) = self.held.get(&request) else {
            return;
        };
        let Some(chain) = self.sessions.get_mut(session) else {
            return;
        };
        let Some(taken) = chain.requests.get(point) else {
            return;
        };
        let (old, new) = (
            Beside::of(&taken.cost, before),
            Beside::of(&taken.cost, after),
        );
        if let Some(sums) = chain.parts.get_mut(&part_of(taken)) {
            sums.beside.take(&old);
            sums.beside.add(&new);
        }
    }

    /// Leaves out a session that holds nothing any more.
    fn leave_if_empty(&mut self, session: SessionId) {
        if self
            .sessions
            .get(&session)
            .is_some_and(|chain| chain.requests.is_empty() && chain.compactions.is_empty())
        {
            self.sessions.remove(&session);
        }
    }

    /// Takes back what the event of an id gave, where the projection holds it: a request, a
    /// compaction, a reading of a status, a report, a fallback or the kind of an event. Says
    /// whether it held it.
    fn take_back(&mut self, id: Uuid) -> bool {
        let Some(held) = self.held.remove(&id) else {
            return false;
        };
        let session = held.session();
        if let Some(ids) = self.of_session.get_mut(&session) {
            ids.remove(&id);
            if ids.is_empty() {
                self.of_session.remove(&session);
            }
        }
        match held {
            Held::Request(session, point) => {
                let figure = self.figure(id);
                if let Some(chain) = self.sessions.get_mut(&session) {
                    chain.take_out(point, figure);
                }
                self.leave_if_empty(session);
            }
            Held::Compaction(session, point) => {
                if let Some(chain) = self.sessions.get_mut(&session) {
                    chain.compactions.remove(&point);
                }
                self.leave_if_empty(session);
            }
            Held::Status(session, point) => {
                if let Some(readings) = self.readings.get_mut(&session) {
                    readings.remove(&point);
                    if readings.is_empty() {
                        self.readings.remove(&session);
                    }
                }
            }
            Held::Kind(..) => {}
            Held::FellBack(session, harness_id, point) => {
                if let Some(key) = harness_id.map(|harness_id| (session, harness_id))
                    && let Some(from) = self.fell_back.get_mut(&key)
                {
                    from.remove(&point);
                    if from.is_empty() {
                        self.fell_back.remove(&key);
                    }
                }
            }
            Held::Report {
                about, precedence, ..
            } => {
                let before = self.figure(about);
                take_fact(&mut self.figures, about, &precedence);
                take_fact(&mut self.asked, about, &precedence);
                self.refigure(about, before);
            }
        }
        true
    }
}

impl Cost {
    /// Whether anything that the projection keeps of a session says that the model was asked in it:
    /// a request that completed, failed, was refused, was retried or fell back, a report on a
    /// request, whether or not the request itself came, a compaction, or a reading of the status
    /// that states a cost or a context above nothing. A session of which it keeps nothing, and one
    /// of which it keeps only readings that state neither, says nothing of it.
    pub fn asked_in(&self, session: SessionId) -> bool {
        (self.of_session.get(&session).into_iter().flatten())
            .filter_map(|id| self.held.get(id))
            .any(|held| match held {
                Held::Request(..)
                | Held::Compaction(..)
                | Held::Kind(..)
                | Held::FellBack(..)
                | Held::Report { .. } => true,
                Held::Status(session, point) => (self.readings.get(session))
                    .and_then(|readings| readings.get(point))
                    .is_some_and(|status| {
                        status
                            .read
                            .harness_cost
                            .is_some_and(|cost| cost > Money::ZERO)
                            || status.read.context.is_some_and(|context| context.get() > 0)
                    }),
            })
    }

    /// Forgets the sessions of a group that folded: their chains, their readings, what each of
    /// their events gave, the reports in them and the fallbacks of their requests. A report of a
    /// forgotten session about a request of a session that stands is taken back from it as the
    /// report would be.
    fn forget_sessions(&mut self, sessions: &BTreeSet<SessionId>) {
        let mut reports = Vec::new();
        for session in sessions {
            self.sessions.remove(session);
            self.readings.remove(session);
            for id in self.of_session.remove(session).unwrap_or_default() {
                match self.held.remove(&id) {
                    Some(Held::FellBack(session, Some(harness_id), _)) => {
                        self.fell_back.remove(&(session, harness_id));
                    }
                    Some(Held::Report {
                        about, precedence, ..
                    }) => reports.push((about, precedence)),
                    _ => {}
                }
            }
        }
        for (about, precedence) in reports {
            let before = self.figure(about);
            take_fact(&mut self.figures, about, &precedence);
            take_fact(&mut self.asked, about, &precedence);
            self.refigure(about, before);
        }
    }

    /// How much the projection holds: the sessions, their readings of a status, the events by
    /// their id, and the requests that a report gives a figure or a model asked for.
    pub fn kept(&self) -> Kept {
        Kept {
            sessions: self.of_session.len(),
            events: self.held.len(),
            reports: self.figures.len() + self.asked.len() + self.fell_back.len(),
        }
    }
}

impl Parted for Cost {
    /// Forgets the sessions of the group, with what each of their events gave.
    fn forget(&mut self, group: &Group) {
        self.forget_sessions(&group.sessions);
    }

    /// Whether it holds a session. It keeps nothing by a run, an agent or a harness id of its own.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Session(session) => self.of_session.contains_key(session),
            _ => false,
        }
    }
}

impl Projection for Cost {
    fn name(&self) -> &'static str {
        "cost"
    }

    fn version(&self) -> u32 {
        2
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        let id = stored.event.id();
        // An id is given once; one that came before is taken in place of the earlier event.
        self.take_back(id);
        let event = match &stored.event {
            ReadEvent::Read(event) => event,
            ReadEvent::Unread(unread) => {
                self.take_unread(unread);
                return;
            }
        };
        // Every kind that the projection reads sits in a session, and reading holds an event to
        // the depth of its kind.
        let Some(session) = event.session else {
            return;
        };
        let point = (event.at, id);
        let held = match &event.data {
            Data::ModelRequestCompleted(data) => {
                let request = Request {
                    harness_id: data.harness_id.clone(),
                    agent: event.agent,
                    turn: event.turn,
                    model: Some(data.model.clone()),
                    tokens: data.tokens.clone(),
                    billing: data.billing.clone(),
                    day: self.zone.day(event.at),
                    cost: self
                        .prices
                        .cost(&data.model, event.at, &data.tokens, &data.billing)
                        .map_err(Unpriced::Price),
                    clock: None,
                    cold: false,
                };
                self.take_request(point, session, request);
                Held::Request(session, point)
            }
            Data::ModelRequestFailed(_) => Held::Kind(session, Family::Failed),
            Data::ModelRequestRetried(_) => Held::Kind(session, Family::Retried),
            Data::ModelRequestRefused(_) => Held::Kind(session, Family::Refused),
            Data::ModelRequestFellBack(data) => {
                if let Some(harness_id) = &data.harness_id {
                    self.fell_back
                        .entry((session, harness_id.clone()))
                        .or_default()
                        .insert(point, data.from.clone());
                }
                Held::FellBack(session, data.harness_id.clone(), point)
            }
            Data::ModelRequestReported(data) => {
                let about = Uuid::from_bytes(*data.about.as_bytes());
                let precedence = report::precedence(&event.source, event.at, id);
                if let ReportOn::Completed {
                    asked,
                    harness_cost,
                    ..
                } = &data.on
                {
                    let before = self.figure(about);
                    if let Some(figure) = harness_cost {
                        self.figures
                            .entry(about)
                            .or_default()
                            .insert(precedence.clone(), *figure);
                    }
                    if let Some(asked) = asked {
                        self.asked
                            .entry(about)
                            .or_default()
                            .insert(precedence.clone(), asked.clone());
                    }
                    self.refigure(about, before);
                }
                Held::Report {
                    session,
                    about,
                    on: Family::on(&data.on),
                    precedence,
                }
            }
            Data::SessionCompacted(data) => {
                self.sessions
                    .entry(session)
                    .or_default()
                    .compactions
                    .insert(point, data.clone());
                Held::Compaction(session, point)
            }
            Data::SessionStatusRead(data) => {
                self.readings.entry(session).or_default().insert(
                    point,
                    status::Status {
                        agent: event.agent,
                        read: data.clone(),
                    },
                );
                Held::Status(session, point)
            }
            _ => return,
        };
        self.hold(id, held);
    }

    fn replace(&mut self, stored: &Stored) -> bool {
        let id = stored.event.id();
        self.take_back(id);
        if self.reads().takes(stored) {
            self.apply(stored);
        }
        true
    }

    fn reset(&mut self) {
        self.sessions.clear();
        self.readings.clear();
        self.held.clear();
        self.of_session.clear();
        self.figures.clear();
        self.asked.clear();
        self.fell_back.clear();
    }
}

/// Texts of events for the tests of the projections of cost, as `hive-core` writes them, and the
/// projections of them.
#[cfg(test)]
pub(crate) mod sample {
    use hive_core::actor::Actor;
    use hive_core::clock::Draw;
    use hive_core::cost::{
        CacheLifetime, CacheWrite, Count, PriceTableFields, TokenClass, TokenCountFields, TokenRow,
    };
    use hive_core::event::model_request::{self, ReportOn};
    use hive_core::event::{Event, EventFields, EventId, KindName, ReportKey, Source, agent, run};
    use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, WorkspaceId};
    use hive_core::name::HarnessName;
    use hive_core::spine::{AgentRole, Hosting, Shape, Trigger};
    use hive_core::time::Duration;

    use super::*;
    use crate::contract::{MemoryStore, Store, StoreId, Writer, rebuild};

    /// Five minutes, a lifetime of a write to the cache.
    pub(crate) const FIVE_MINUTES: u64 = 300_000;
    /// An hour, the other lifetime.
    pub(crate) const AN_HOUR: u64 = 3_600_000;

    /// A time, a number of seconds after the start of the tests: 2030-01-01.
    pub(crate) fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        start
            .checked_add(Duration::from_millis(second * 1000).expect("a duration"))
            .expect("a time")
    }

    /// Ten bytes for a made id: a byte for the type, and the number of the thing.
    pub(crate) fn random(of: u8, number: u16) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1..3].copy_from_slice(&number.to_be_bytes());
        random
    }

    pub(crate) fn run_id(number: u16) -> RunId {
        RunId::new(time(0), random(1, number))
    }

    pub(crate) fn agent_id(number: u16) -> AgentId {
        AgentId::new(time(0), random(2, number))
    }

    pub(crate) fn session_id(number: u16) -> SessionId {
        SessionId::new(time(0), random(3, number))
    }

    pub(crate) fn turn_id(number: u16) -> TurnId {
        TurnId::new(time(0), random(4, number))
    }

    pub(crate) fn dial(text: &str) -> DialSetting {
        DialSetting::from_reported(text).expect("a setting")
    }

    pub(crate) fn money(micros: u64) -> Money {
        Money::from_micros(micros).expect("an amount")
    }

    pub(crate) fn lifetime(millis: u64) -> CacheLifetime {
        CacheLifetime::new(Duration::from_millis(millis).expect("a duration")).expect("a lifetime")
    }

    /// Tokens: fresh input, output, read from the cache, and written to it with each lifetime.
    pub(crate) fn tokens(input: u64, output: u64, read: u64, writes: &[(u64, u64)]) -> TokenCounts {
        TokenCounts::new(TokenCountFields {
            input: Count::new(input).expect("a count"),
            output: Count::new(output).expect("a count"),
            cache_read: Count::new(read).expect("a count"),
            cache_write: writes
                .iter()
                .map(|(millis, written)| CacheWrite {
                    lifetime: lifetime(*millis),
                    tokens: Count::new(*written).expect("a count"),
                })
                .collect(),
        })
        .expect("a count of tokens")
    }

    /// A row of a model for a class of tokens, from a time, at a price per million.
    pub(crate) fn row(model: &str, class: TokenClass, from: Timestamp, micros: u64) -> TokenRow {
        TokenRow {
            model: dial(model),
            class,
            conditions: Vec::new(),
            prompt_above: None,
            from,
            per_million: money(micros),
        }
    }

    /// The prices of the tests: `model-a` and `model-b` in every class and with both lifetimes,
    /// from the start of time, and no price for any other model.
    pub(crate) fn prices() -> PriceTable {
        let mut tokens = Vec::new();
        for (model, input) in [("model-a", 3_000_000), ("model-b", 1_000_000)] {
            for (class, micros) in [
                (TokenClass::Input {}, input),
                (TokenClass::Output {}, input * 5),
                (TokenClass::CacheRead {}, input / 10),
                (
                    TokenClass::CacheWrite {
                        lifetime: lifetime(FIVE_MINUTES),
                    },
                    input / 4 * 5,
                ),
                (
                    TokenClass::CacheWrite {
                        lifetime: lifetime(AN_HOUR),
                    },
                    input * 2,
                ),
            ] {
                tokens.push(row(model, class, Timestamp::MIN, micros));
            }
        }
        PriceTable::new(PriceTableFields {
            as_of: Timestamp::MIN,
            neutral: Vec::new(),
            tokens,
            uses: Vec::new(),
        })
        .expect("a table")
    }

    /// The run, agent and session of an event: an event of a session names all three, and the
    /// turn where it has one.
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct Place {
        pub(crate) run: RunId,
        pub(crate) agent: AgentId,
        pub(crate) session: SessionId,
        pub(crate) turn: Option<TurnId>,
    }

    impl Place {
        pub(crate) fn of(run: u16, agent: u16, session: u16) -> Self {
            Self {
                run: run_id(run),
                agent: agent_id(agent),
                session: session_id(session),
                turn: None,
            }
        }

        /// The place in a turn.
        pub(crate) fn turn(self, turn: u16) -> Self {
            Self {
                turn: Some(turn_id(turn)),
                ..self
            }
        }

        /// The place of an agent hosted in this session.
        pub(crate) fn hosted(self, agent: u16) -> Self {
            Self {
                agent: agent_id(agent),
                ..self
            }
        }
    }

    /// The texts of a log, in the order they were written.
    pub(crate) struct Log {
        node: NodeId,
        person: PersonId,
        project: ProjectId,
        harness: HarnessName,
        made: u16,
        pub(crate) texts: Vec<String>,
    }

    impl Log {
        pub(crate) fn new() -> Self {
            Self {
                node: NodeId::new(time(0), random(5, 1)),
                person: PersonId::new(time(0), random(6, 1)),
                project: ProjectId::new(time(0), random(7, 1)),
                harness: "harness-a".parse().expect("a name"),
                made: 0,
                texts: Vec::new(),
            }
        }

        pub(crate) fn project(&self) -> ProjectId {
            self.project
        }

        pub(crate) fn node(&self) -> NodeId {
            self.node
        }

        pub(crate) fn harness(&self) -> &HarnessName {
            &self.harness
        }

        /// The event of a source at a second, as `hive-core` makes it: its id derived from its
        /// key where its kind and data name one, and made otherwise. Gives its id.
        pub(crate) fn event(
            &mut self,
            second: u64,
            source: Source,
            tree: (RunId, Option<AgentId>, Option<SessionId>, Option<TurnId>),
            actor: Option<Actor>,
            data: Data,
        ) -> Uuid {
            self.made += 1;
            let at = time(second);
            let mut fields = EventFields {
                id: EventId::new(at, random(9, self.made)),
                at,
                node: self.node,
                source: source.clone(),
                run: Some(tree.0),
                agent: tree.1,
                session: tree.2,
                turn: tree.3,
                actor,
                data,
            };
            if let Some(key) = fields.key() {
                fields.id = EventId::derived(&key);
            }
            if let Data::ModelRequestReported(report) = &fields.data {
                fields.id = EventId::reported(&ReportKey {
                    about: report.about,
                    kind: KindName::of::<model_request::Reported>(),
                    source,
                });
            }
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
            Uuid::from_bytes(*event.id.as_bytes())
        }

        /// An event of the family of a request or a compaction, from the telemetry, at its place.
        fn of_request(&mut self, second: u64, place: Place, data: Data) -> Uuid {
            let tree = (
                place.run,
                Some(place.agent),
                Some(place.session),
                place.turn,
            );
            self.event(second, Source::Telemetry, tree, None, data)
        }

        pub(crate) fn run(&mut self, second: u64, run: u16) {
            let data = run::Started {
                project: self.project,
                name: format!("run-{run}").parse().expect("a name"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: self.person,
            };
            let person = Actor::Person {
                person: self.person,
            };
            self.event(
                second,
                Source::Hive,
                (run_id(run), None, None, None),
                Some(person),
                data.into(),
            );
        }

        /// The start of an agent, with a role of Hive where one is given.
        pub(crate) fn agent(
            &mut self,
            second: u64,
            (run, agent): (u16, u16),
            parent: Option<u16>,
            role: Option<&str>,
            hosting: Hosting,
        ) {
            let data = agent::Started {
                parent: parent.map(agent_id),
                step: None,
                template: None,
                name: format!("agent-{agent}").parse().expect("a name"),
                role: role.map(|role| AgentRole::Role {
                    role: role.parse().expect("a role"),
                }),
                hosting,
                brief: None,
                worker: None,
            };
            self.event(
                second,
                Source::Hive,
                (run_id(run), Some(agent_id(agent)), None, None),
                None,
                data.into(),
            );
        }

        /// The start of a session that Hive named.
        pub(crate) fn session(&mut self, second: u64, place: Place) {
            let data = session::Started {
                harness: self.harness.clone(),
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: None,
            };
            self.event(
                second,
                Source::Hive,
                (place.run, Some(place.agent), Some(place.session), None),
                None,
                data.into(),
            );
        }

        /// A request of a model with its tokens, with the harness's id of it where one is given.
        pub(crate) fn request(
            &mut self,
            second: u64,
            place: Place,
            model: &str,
            tokens: TokenCounts,
            harness_id: Option<&str>,
        ) -> Uuid {
            self.billed(second, place, model, tokens, Billing::NONE, harness_id)
        }

        /// A request billed under a billing.
        pub(crate) fn billed(
            &mut self,
            second: u64,
            place: Place,
            model: &str,
            tokens: TokenCounts,
            billing: Billing,
            harness_id: Option<&str>,
        ) -> Uuid {
            let data = model_request::Completed {
                harness_id: harness_id.map(external),
                model: dial(model),
                tokens,
                billing,
            };
            self.of_request(second, place, data.into())
        }

        pub(crate) fn refused(&mut self, second: u64, place: Place, harness_id: &str) -> Uuid {
            let data = model_request::Refused {
                harness_id: external(harness_id),
            };
            self.of_request(second, place, data.into())
        }

        pub(crate) fn failed(&mut self, second: u64, place: Place, harness_id: &str) -> Uuid {
            let data = model_request::Failed {
                harness_id: Some(external(harness_id)),
                error: external("overloaded_error"),
            };
            self.of_request(second, place, data.into())
        }

        pub(crate) fn retried(&mut self, second: u64, place: Place, harness_id: &str) -> Uuid {
            let data = model_request::Retried {
                harness_id: Some(external(harness_id)),
                attempt: model_request::Attempt::new(2).expect("an attempt"),
            };
            self.of_request(second, place, data.into())
        }

        pub(crate) fn fell_back(
            &mut self,
            second: u64,
            place: Place,
            harness_id: &str,
            (from, to): (&str, &str),
        ) -> Uuid {
            let data = model_request::FellBack {
                harness_id: Some(external(harness_id)),
                from: dial(from),
                to: dial(to),
            };
            self.of_request(second, place, data.into())
        }

        /// A report of a source on an event, as the event's id names it.
        pub(crate) fn report(
            &mut self,
            second: u64,
            source: Source,
            place: Place,
            about: Uuid,
            on: ReportOn,
        ) -> Uuid {
            let data = model_request::Reported {
                about: about.to_string().parse().expect("an id of an event"),
                on,
            };
            let tree = (
                place.run,
                Some(place.agent),
                Some(place.session),
                place.turn,
            );
            self.event(second, source, tree, None, data.into())
        }

        pub(crate) fn compacted(&mut self, second: u64, place: Place, after: Option<u64>) -> Uuid {
            let data = session::Compacted {
                context_before: None,
                context_after: after.map(|after| Count::new(after).expect("a count")),
            };
            self.of_request(second, place, data.into())
        }
    }

    /// The text of an event as a later version of its kind writes it, which this build does not
    /// read.
    pub(crate) fn later_version(text: &str) -> String {
        let later = text.replacen("\"version\":1", "\"version\":9", 1);
        assert_ne!(later, text, "the text states its version");
        later
    }

    /// The text of an event whose data has a field that its kind does not have, which this build
    /// does not read.
    pub(crate) fn broken_data(text: &str) -> String {
        let broken = text.replacen("\"data\":{", "\"data\":{\"unknown\":1,", 1);
        assert_ne!(broken, text, "the text holds its data");
        broken
    }

    /// The id of an event that no log of the tests holds.
    pub(crate) fn absent(number: u16) -> Uuid {
        Uuid::from_bytes(*EventId::new(time(0), random(10, number)).as_bytes())
    }

    /// A report on a completed request, with the model it asked for and the harness's figure.
    pub(crate) fn on_completed(asked: Option<&str>, figure: Option<u64>) -> ReportOn {
        ReportOn::Completed {
            asked: asked.map(dial),
            effort: None,
            first_token: None,
            duration: None,
            thinking: None,
            harness_cost: figure.map(money),
        }
    }

    pub(crate) fn external(text: &str) -> ExternalId {
        ExternalId::from_reported(text).expect("an id")
    }

    /// A new store in memory.
    pub(crate) fn store() -> MemoryStore {
        MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [3; RANDOM_BYTES])))
    }

    /// A store in memory that took texts, in one batch.
    pub(crate) fn stored(texts: &[String]) -> MemoryStore {
        let mut store = store();
        store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        store
    }

    /// A projection rebuilt from the texts, taken in one batch by a store in memory.
    pub(crate) fn projected<P: Projection>(mut projection: P, texts: &[String]) -> P {
        rebuild(&mut projection, &stored(texts).reader()).expect("the store in memory reads");
        projection
    }

    /// The projection of cost of the texts, with the prices of the tests.
    pub(crate) fn cost(texts: &[String]) -> Cost {
        projected(Cost::new(prices(), Zone::utc()), texts)
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use hive_core::cost::{
        BillingFields, Condition, Count, PriceTableFields, TokenClass, TokenRow, UseCount, UseRow,
    };
    use hive_core::event::Source;
    use hive_core::strategy::{config, token_counts};
    use hive_core::time::Duration;
    use proptest::prelude::*;

    use super::amounts::Tokens;
    use super::sample::*;
    use super::*;
    use crate::contract::suite::check_order_of_arrival;
    use crate::contract::{Entry, Reader, Scope, Store, Writer, catch_up, rebuild};

    /// The amounts of every request that the projection holds, by the sums of its parts.
    fn total(cost: &Cost) -> Amounts {
        let mut total = Amounts::default();
        for (_, chain) in cost.chains() {
            for sums in chain.parts.values() {
                total.add(&sums.amounts);
            }
        }
        total
    }

    /// The request of an event, as the projection holds it.
    fn request(cost: &Cost, session: SessionId, id: Uuid) -> &Request {
        cost.chain(session)
            .and_then(|chain| {
                chain
                    .requests
                    .iter()
                    .find(|((_, of), _)| *of == id)
                    .map(|(_, request)| request)
            })
            .expect("the projection holds the request")
    }

    #[test]
    fn the_cost_projection_is_the_same_whatever_the_order_of_arrival() {
        let mut log = Log::new();
        let one = Place::of(1, 1, 1);
        let two = Place::of(1, 2, 2);
        let three = Place::of(2, 3, 3);
        // One session, two models: a write, a read that renews the clock, a write after the
        // clock ran out, and the other model's clock beside it; a compaction between.
        let a = |read: u64, written: u64| {
            let writes: &[(u64, u64)] = if written > 0 {
                &[(FIVE_MINUTES, 700)]
            } else {
                &[]
            };
            tokens(10, 20, read, writes)
        };
        log.request(0, one.turn(1), "model-a", a(0, 700), None);
        log.request(60, one.turn(1), "model-a", a(700, 0), None);
        log.request(
            100,
            one.turn(2),
            "model-b",
            tokens(5, 5, 0, &[(AN_HOUR, 400)]),
            None,
        );
        log.compacted(300, one, Some(700));
        log.request(200, one.turn(2), "model-b", tokens(5, 5, 400, &[]), None);
        log.request(400, one.turn(3), "model-a", a(0, 700), None);
        log.request(410, one.turn(3), "model-a", a(700, 0), None);
        // Another session: requests with the harness's ids, a refusal beside one, a failure and
        // its retry, a fallback, and reports of two sources, one before its request.
        let first = log.request(
            0,
            two,
            "model-a",
            tokens(1, 1, 0, &[(AN_HOUR, 50)]),
            Some("req-1"),
        );
        log.report(
            1,
            Source::Hook,
            two,
            first,
            on_completed(Some("model-c"), Some(7)),
        );
        log.report(
            2,
            Source::Telemetry,
            two,
            first,
            on_completed(Some("model-a"), Some(9)),
        );
        log.fell_back(0, two, "req-1", ("model-c", "model-a"));
        let written = tokens(1, 1, 50, &[(FIVE_MINUTES, 9)]);
        let second = log.request(3000, two, "model-a", written, Some("req-2"));
        log.refused(3000, two, "req-2");
        let failed = log.failed(3100, two, "req-3");
        log.retried(3101, two, "req-3");
        log.report(
            3102,
            Source::Telemetry,
            two,
            failed,
            on_completed(None, Some(3)),
        );
        log.report(
            3103,
            Source::Telemetry,
            two,
            second,
            on_completed(None, None),
        );
        log.report(
            9,
            Source::Telemetry,
            two,
            absent(1),
            on_completed(None, Some(4)),
        );
        // A session of another run whose model the table does not price.
        log.request(
            5,
            three,
            "model-x",
            tokens(3, 3, 0, &[(FIVE_MINUTES, 3)]),
            None,
        );
        log.request(6, three, "model-x", tokens(3, 3, 3, &[]), None);
        check_order_of_arrival(
            store,
            || Cost::new(prices(), Zone::utc()),
            Cost::clone,
            &log.texts,
        );
    }

    #[test]
    fn each_price_class_prices_its_tokens_once() {
        let table = PriceTable::new(PriceTableFields {
            as_of: Timestamp::MIN,
            neutral: Vec::new(),
            tokens: vec![
                row("model-c", TokenClass::Input {}, Timestamp::MIN, 3_000_000),
                row("model-c", TokenClass::Output {}, Timestamp::MIN, 15_000_000),
                row("model-c", TokenClass::CacheRead {}, Timestamp::MIN, 300_000),
                row(
                    "model-c",
                    TokenClass::CacheWrite {
                        lifetime: lifetime(FIVE_MINUTES),
                    },
                    Timestamp::MIN,
                    3_750_000,
                ),
                row(
                    "model-c",
                    TokenClass::CacheWrite {
                        lifetime: lifetime(AN_HOUR),
                    },
                    Timestamp::MIN,
                    6_000_000,
                ),
                TokenRow {
                    prompt_above: Some(200_000),
                    ..row("model-c", TokenClass::Input {}, Timestamp::MIN, 6_000_000)
                },
            ],
            uses: vec![UseRow {
                unit: external("web_search_requests"),
                from: Timestamp::MIN,
                per_million: money(10_000_000_000),
            }],
        })
        .expect("a table");
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        // A token of each class but the read, two read, and one search: 3 + 15 + 0.6 + 3.75 + 6
        // micro-dollars and a cent, rounded once to 10 028, and not class by class to 10 029.
        let searched = Billing::new(BillingFields {
            conditions: Vec::new(),
            uses: vec![UseCount {
                unit: external("web_search_requests"),
                count: Count::new(1).expect("a count"),
            }],
        })
        .expect("a billing");
        let every = tokens(1, 1, 2, &[(FIVE_MINUTES, 1), (AN_HOUR, 1)]);
        let small = log.billed(0, place, "model-c", every, searched, None);
        // A prompt of 200 001 tokens, past the threshold: the input at the price of a long
        // prompt, 6 micro-dollars, and the reads at their own, 60 000.
        let long = log.request(1, place, "model-c", tokens(1, 0, 200_000, &[]), None);
        let cost = projected(Cost::new(table.clone(), Zone::utc()), &log.texts);
        let session = place.session;
        assert_eq!(request(&cost, session, small).cost, Ok(money(10_028)));
        assert_eq!(request(&cost, session, long).cost, Ok(money(60_006)));
        for (id, second) in [(small, 0), (long, 1)] {
            let taken = request(&cost, session, id);
            assert_eq!(
                taken.cost,
                table
                    .cost(
                        taken
                            .model
                            .as_ref()
                            .expect("a request that is read has a model"),
                        time(second),
                        &taken.tokens,
                        &taken.billing
                    )
                    .map_err(Unpriced::Price),
                "the projection prices with the table, once"
            );
        }
        let sum = total(&cost);
        assert_eq!(sum.money(), Ok(money(70_034)));
        assert_eq!((sum.requests, sum.unpriced), (2, 0));
        assert_eq!(sum.tokens.prompt(), 1 + 2 + 1 + 1 + 1 + 200_000);
    }

    #[test]
    fn a_request_is_priced_at_its_own_time() {
        let (early, later, person) = (time(1000), time(2000), time(3000));
        let shipped = PriceTable::new(PriceTableFields {
            as_of: later,
            neutral: Vec::new(),
            tokens: vec![
                row("model-c", TokenClass::Input {}, early, 3_000_000),
                row("model-c", TokenClass::Input {}, later, 4_000_000),
            ],
            uses: Vec::new(),
        })
        .expect("a table");
        let own = PriceTable::new(PriceTableFields {
            as_of: person,
            neutral: Vec::new(),
            tokens: vec![row("model-c", TokenClass::Input {}, person, 5_000_000)],
            uses: Vec::new(),
        })
        .expect("a table");
        let laid = own.laid_over(&shipped).expect("a table laid over another");
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        // The requests are written in another order than that of their times.
        let ids: Vec<Uuid> = [3500, 999, 1000, 1999, 2000, 2999, 3000]
            .iter()
            .map(|second| {
                let million = tokens(1_000_000, 0, 0, &[]);
                log.request(*second, place, "model-c", million, None)
            })
            .collect();
        let priced = |table: &PriceTable| {
            let cost = projected(Cost::new(table.clone(), Zone::utc()), &log.texts);
            ids.iter()
                .map(|id| request(&cost, place.session, *id).cost.clone())
                .collect::<Vec<_>>()
        };
        let dollars = |n: u64| Ok(money(n * 1_000_000));
        let none = Err(Unpriced::Price(CostError::NoPrice(TokenClass::Input {})));
        // Before the first row there is no price, and a row prices from its own date on.
        assert_eq!(
            priced(&shipped),
            [
                dollars(4),
                none.clone(),
                dollars(3),
                dollars(3),
                dollars(4),
                dollars(4),
                dollars(4)
            ]
        );
        // The person's price holds from its own date on, and the shipped one before it.
        assert_eq!(
            priced(&laid),
            [
                dollars(5),
                none,
                dollars(3),
                dollars(3),
                dollars(4),
                dollars(4),
                dollars(5)
            ]
        );
        let sum = total(&projected(Cost::new(laid, Zone::utc()), &log.texts));
        assert_eq!(
            (sum.money(), sum.unpriced, sum.requests),
            (Ok(money(24_000_000)), 1, 7)
        );
    }

    #[test]
    fn a_report_that_comes_before_its_request_stands_once_the_request_comes() {
        let place = Place::of(1, 1, 1);
        // The request costs 33 micro-dollars: one token of input at 3 and two of output at 15.
        let mut later = Log::new();
        let request = later.request(10, place, "model-a", tokens(1, 2, 0, &[]), Some("req-1"));
        // The reports come first: the hook's stands before the telemetry's, whatever their times.
        let mut log = Log::new();
        let telemetry = on_completed(Some("model-a"), Some(32));
        log.report(30, Source::Telemetry, place, request, telemetry);
        let hook = on_completed(Some("model-c"), Some(34));
        log.report(40, Source::Hook, place, request, hook);
        // A report whose request never comes.
        let never = absent(1);
        log.report(
            50,
            Source::Hook,
            place,
            never,
            on_completed(Some("model-b"), Some(99)),
        );
        let before = cost(&log.texts);
        assert_eq!(before.figure(request), Some(money(34)));
        assert_eq!(before.asked(request), Some(&dial("model-c")));
        assert_eq!(before.figure(never), Some(money(99)));
        assert_eq!(
            total(&before),
            Amounts::default(),
            "a report alone adds nothing"
        );
        assert!(before.chain(place.session).is_none());
        // The request comes.
        log.texts.extend(later.texts);
        let after = cost(&log.texts);
        let chain = after
            .chain(place.session)
            .expect("the session of the request");
        let sums: Vec<&Sums> = chain.parts.values().collect();
        assert_eq!(sums.len(), 1);
        assert_eq!(
            sums[0].beside,
            Beside {
                requests: 1,
                hive: 33,
                harness: 34
            },
            "the figure of the hook stands beside the price"
        );
        assert!(sums[0].beside.differs(), "34 is more than 2 % from 33");
        assert_eq!(after.figure(never), Some(money(99)));
        assert_eq!(total(&after).money(), Ok(money(33)));
        // Taken in the other order, the projection is the same.
        let mut reversed = log.texts.clone();
        reversed.reverse();
        assert_eq!(cost(&reversed), after);
    }

    #[test]
    fn a_report_on_another_kind_of_the_family_is_a_difference() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        let failed = log.failed(0, place, "req-1");
        let retried = log.retried(1, place, "req-1");
        let refused = log.refused(2, place, "req-2");
        let completed = log.request(2, place, "model-a", tokens(1, 1, 0, &[]), Some("req-2"));
        // On a completion: about a failure, about a refusal, and about a completion.
        log.report(3, Source::Hook, place, failed, on_completed(None, Some(1)));
        log.report(3, Source::Hook, place, refused, on_completed(None, None));
        log.report(
            3,
            Source::Hook,
            place,
            completed,
            on_completed(None, Some(1)),
        );
        // On a retry: about the retry, about the completion, and about an event that never came.
        let waited = ReportOn::Retried {
            waited: Some(Duration::from_millis(4000).expect("a duration")),
        };
        log.report(4, Source::Hook, place, retried, waited.clone());
        log.report(4, Source::Telemetry, place, completed, waited.clone());
        log.report(4, Source::Hook, place, absent(1), waited);
        let cost = cost(&log.texts);
        // Three reports differ from the kind of their event and two do not, so a count of those
        // that agree, or of those whose event never came, is another number.
        assert_eq!(
            cost.differences(),
            3,
            "the reports about the failure and the refusal, and the retry about the completion"
        );
        // The figure of a failure stands beside no request.
        assert_eq!(total(&cost).requests, 1);
        let chain = cost.chain(place.session).expect("the session");
        let beside: Vec<&Beside> = chain.parts.values().map(|sums| &sums.beside).collect();
        let request = Beside {
            requests: 1,
            hive: 18,
            harness: 1,
        };
        assert_eq!(beside, [&request]);
    }

    #[test]
    fn a_refused_request_is_priced_once() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        let refused = log.refused(10, place, "req-1");
        let completed = log.request(10, place, "model-a", tokens(100, 0, 0, &[]), Some("req-1"));
        // The same request seen by a second source is one event: its id is derived from its key.
        let mut again = Log::new();
        let twice = again.request(10, place, "model-a", tokens(100, 0, 0, &[]), Some("req-1"));
        assert_eq!(twice, completed);
        log.texts.extend(again.texts);
        let cost = cost(&log.texts);
        let sum = total(&cost);
        assert_eq!(
            (sum.requests, sum.money()),
            (1, Ok(money(300))),
            "one request, priced once: 100 tokens of input at 3 micro-dollars"
        );
        assert_ne!(refused, completed);
        assert_eq!(cost.differences(), 0);
    }

    #[test]
    fn the_model_asked_for_is_that_of_the_fallback_before_that_of_a_report() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        let fell = log.request(0, place, "model-b", tokens(1, 1, 0, &[]), Some("req-1"));
        let plain = log.request(1, place, "model-a", tokens(1, 1, 0, &[]), Some("req-2"));
        let unknown = log.request(2, place, "model-a", tokens(1, 1, 0, &[]), None);
        log.fell_back(0, place, "req-1", ("model-a", "model-b"));
        log.report(
            3,
            Source::Hook,
            place,
            fell,
            on_completed(Some("model-c"), None),
        );
        log.report(
            3,
            Source::Hook,
            place,
            plain,
            on_completed(Some("model-a"), None),
        );
        // A fallback in another session is no fallback of this request.
        log.fell_back(0, Place::of(1, 1, 2), "req-2", ("model-c", "model-a"));
        let cost = cost(&log.texts);
        assert_eq!(
            cost.asked(fell),
            Some(&dial("model-a")),
            "the fallback's from"
        );
        assert_eq!(
            cost.asked(plain),
            Some(&dial("model-a")),
            "the report's asked"
        );
        assert_eq!(cost.asked(unknown), None);
        assert_eq!(
            cost.asked_differs(),
            1,
            "the fallback and the report name two models"
        );
    }

    #[test]
    fn an_event_that_comes_again_is_taken_in_place() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        let written = || tokens(1, 1, 0, &[(FIVE_MINUTES, 100)]);
        let first = log.request(0, place, "model-a", written(), Some("req-1"));
        log.request(100, place, "model-a", written(), Some("req-2"));
        log.report(
            5,
            Source::Telemetry,
            place,
            first,
            on_completed(None, Some(40)),
        );
        log.compacted(50, place, Some(10));
        let texts = log.texts.clone();
        // Twins under the same ids, from a source that the store holds first: the first request
        // moved past the second, whose clock is worked out again; the report with another
        // figure; the compaction in another session; and the second request in a version that
        // this build does not read, which the store holds first as well.
        let twin = |at: usize, changes: &[(&str, &str)]| {
            let mut twin = texts[at].replacen("\"source\":\"telemetry\"", "\"source\":\"hook\"", 1);
            for (from, to) in changes {
                twin = twin.replacen(from, to, 1);
            }
            twin
        };
        let (one, other) = (place.session.to_string(), session_id(2).to_string());
        let twins = [
            twin(
                0,
                &[("2030-01-01T00:00:00.000Z", "2030-01-01T00:10:00.000Z")],
            ),
            twin(1, &[("\"version\":1", "\"version\":9")]),
            twin(2, &[("\"harness_cost\":40", "\"harness_cost\":30")]),
            twin(3, &[(&one, &other)]),
        ];
        let mut followed = store();
        followed.append(texts.clone()).expect("the store appends");
        let mut cost = Cost::new(prices(), Zone::utc());
        let reached = rebuild(&mut cost, &followed.reader()).expect("the store reads");
        followed.append(twins.to_vec()).expect("the store appends");
        let reader = followed.reader();
        let page = reader
            .read(
                &Scope::All,
                reached.as_ref(),
                NonZeroUsize::new(64).expect("64"),
            )
            .expect("the store reads");
        let again: Vec<&Stored> = page.entries.iter().filter_map(Entry::event).collect();
        assert_eq!(again.len(), 4, "each twin comes again");
        for stored in again {
            assert!(stored.again);
            assert!(cost.replace(stored), "the projection takes it in place");
        }
        // The state is that of a projection that took the new events alone.
        let fresh = sample::cost(&twins);
        assert_eq!(cost, fresh);
        assert_eq!(cost.figure(first), Some(money(30)));
        let sum = total(&cost);
        assert_eq!(
            (sum.requests, sum.unpriced),
            (2, 1),
            "the request that this build does not read stays a request, of unknown cost"
        );
        assert!(
            cost.chain(place.session)
                .is_some_and(|chain| chain.compactions.is_empty())
        );
        assert!(
            cost.chain(session_id(2))
                .is_some_and(|chain| chain.compactions.len() == 1)
        );
        // A follower caught up gives the same.
        let mut follower = store();
        follower.append(texts).expect("the store appends");
        let mut caught = Cost::new(prices(), Zone::utc());
        let reached = catch_up(&mut caught, &follower.reader(), None).expect("the store reads");
        follower.append(twins.to_vec()).expect("the store appends");
        catch_up(&mut caught, &follower.reader(), reached.as_ref()).expect("the store reads");
        assert_eq!(caught, fresh);
    }

    /// The text of an event from the hook, which the store holds before the telemetry's text of
    /// the same id and version.
    fn from_hook(text: &str) -> String {
        let hook = text.replacen("\"source\":\"telemetry\"", "\"source\":\"hook\"", 1);
        assert_ne!(hook, text, "the text is the telemetry's");
        hook
    }

    /// Whether a text is read by this build.
    fn is_read(text: &str) -> bool {
        matches!(text.parse::<ReadEvent>(), Ok(ReadEvent::Read(_)))
    }

    #[test]
    fn a_request_this_build_cannot_read_is_counted_as_one_of_unknown_cost() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1).turn(1);
        // Each request: 10 tokens of input at 3 micro-dollars and 10 of output at 15.
        log.request(10, place, "model-a", tokens(10, 10, 0, &[]), None);
        let second = log.request(20, place, "model-a", tokens(10, 10, 0, &[]), None);
        for unread in [later_version(&log.texts[1]), broken_data(&log.texts[1])] {
            assert!(!is_read(&unread), "{unread}");
            let texts = vec![log.texts[0].clone(), unread];
            let cost = sample::cost(&texts);
            let sum = total(&cost);
            assert_eq!(
                (sum.requests, sum.unpriced, sum.money),
                (2, 1, 180),
                "two requests came, the cost of one is unknown, and the money is the other's: Cost::take_unread in crates/hive-store/src/projections/cost/mod.rs"
            );
            assert_eq!(sum.tokens, Tokens::of(&tokens(10, 10, 0, &[])));
            assert_eq!(
                request(&cost, place.session, second),
                &Request {
                    harness_id: None,
                    agent: Some(place.agent),
                    turn: place.turn,
                    model: None,
                    tokens: TokenCounts::ZERO,
                    billing: Billing::NONE,
                    day: cost.zone().day(time(20)),
                    cost: Err(Unpriced::Unread),
                    clock: None,
                    cold: false,
                },
                "it is taken from what its envelope states"
            );
            let turn = cost.turn_amounts(place.session, turn_id(1));
            assert_eq!((turn.requests, turn.unpriced), (2, 1), "the turn counts it");
        }
    }

    #[test]
    fn a_request_this_build_cannot_read_moves_no_clock_and_no_context() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        let write = || tokens(1_000, 10, 0, &[(FIVE_MINUTES, 4_000)]);
        log.request(0, place, "model-a", write(), None);
        log.request(200, place, "model-a", write(), None);
        log.request(400, place, "model-a", write(), None);
        let read = sample::cost(&log.texts);
        let texts = vec![
            log.texts[0].clone(),
            later_version(&log.texts[1]),
            log.texts[2].clone(),
        ];
        let unread = sample::cost(&texts);
        // Read, the request at 200 s renews the clock until 500 s, so the one at 400 s finds it
        // warm. Unread, it moves nothing: the clock of the first goes cold at 300 s.
        assert_eq!(total(&read).cold_starts, 1);
        assert_eq!(
            total(&unread).cold_starts,
            2,
            "the request that this build does not read renewed no clock"
        );
        // Before the third request, the card and the context are those of the first.
        let before = sample::cost(&texts[..2]);
        let card = before
            .cache(place.session, time(250))
            .expect("the first request wrote to the cache");
        assert_eq!(
            (card.cold_at, card.warm),
            (time(300), true),
            "the card shows the clock of the first request"
        );
        assert_eq!(
            before
                .context(place.session, &|_| None)
                .map(|context| context.tokens.get()),
            Some(5_000),
            "the context is the prompt of the last request that this build reads"
        );
        assert_eq!(
            before
                .context_over_time(place.session)
                .iter()
                .map(|point| point.at)
                .collect::<Vec<_>>(),
            [time(0)],
            "the context over time has no point of it"
        );
        assert_eq!(before.peak(place.session).map(Count::get), Some(5_000));
        let mut alone = Log::new();
        alone.request(0, place, "model-a", write(), None);
        let alone = sample::cost(&[later_version(&alone.texts[0])]);
        assert_eq!(
            (
                alone.cache(place.session, time(1)),
                alone.context(place.session, &|_| None),
                alone.peak(place.session)
            ),
            (None, None, None),
            "a session of requests that this build does not read has no cache and no context"
        );
        assert_eq!(total(&alone).requests, 1);
    }

    /// The projection that followed a store which took `first` and then `then`, and the projection
    /// rebuilt from that store.
    fn followed(first: &[String], then: &[String]) -> (Cost, Cost) {
        let mut followed = store();
        followed.append(first.to_vec()).expect("the store appends");
        let mut caught = Cost::new(prices(), Zone::utc());
        let reached = catch_up(&mut caught, &followed.reader(), None).expect("the store reads");
        followed.append(then.to_vec()).expect("the store appends");
        catch_up(&mut caught, &followed.reader(), reached.as_ref()).expect("the store reads");
        let mut rebuilt = Cost::new(prices(), Zone::utc());
        rebuild(&mut rebuilt, &followed.reader()).expect("the store reads");
        (caught, rebuilt)
    }

    #[test]
    fn a_request_replaced_by_one_this_build_cannot_read_and_back_is_taken_in_place() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        let write = || tokens(1, 1, 0, &[(FIVE_MINUTES, 100)]);
        log.request(0, place, "model-a", write(), None);
        log.request(100, place, "model-a", write(), None);
        let (first, second) = (log.texts[0].clone(), log.texts[1].clone());
        // Each request costs 3 + 15 + 375 micro-dollars. Read, the first request finds the cache
        // cold and the second finds it warm; with the first unread, the second is the cold start.
        let priced = 393;
        let cases = [
            // A text that is read, and a later version of it that the store holds first.
            (first.clone(), later_version(&first), (2, 1, priced, 1)),
            // A text whose data breaks a rule, and the hook's text that is read, held first.
            (
                broken_data(&first),
                from_hook(&first),
                (2, 0, 2 * priced, 1),
            ),
        ];
        for (earlier, held, (requests, unpriced, money, cold)) in cases {
            assert_ne!(is_read(&earlier), is_read(&held));
            for (came, then) in [(&earlier, &held), (&held, &earlier)] {
                let (caught, rebuilt) =
                    followed(&[came.clone(), second.clone()], std::slice::from_ref(then));
                let fresh = sample::cost(&[held.clone(), second.clone()]);
                assert_eq!(
                    caught, fresh,
                    "the state of the follower is the one rebuilt"
                );
                assert_eq!(rebuilt, fresh);
                let sum = total(&caught);
                assert_eq!(
                    (sum.requests, sum.unpriced, sum.money, sum.cold_starts),
                    (requests, unpriced, money, cold),
                    "the text that the store holds counts: Cost::take_back in crates/hive-store/src/projections/cost/mod.rs"
                );
            }
        }
    }

    #[test]
    fn requests_that_this_build_cannot_read_are_the_same_whatever_the_order_of_arrival() {
        let mut log = Log::new();
        let one = Place::of(1, 1, 1);
        let two = Place::of(1, 2, 2);
        let write = || tokens(1, 1, 0, &[(FIVE_MINUTES, 100)]);
        let first = log.request(0, one.turn(1), "model-a", write(), Some("req-1"));
        log.request(100, one.turn(1), "model-a", write(), None);
        log.request(200, one.turn(2), "model-a", tokens(1, 1, 100, &[]), None);
        log.request(250, one.turn(2), "model-b", write(), None);
        log.request(5, two, "model-a", write(), None);
        log.report(
            1,
            Source::Hook,
            one,
            first,
            on_completed(Some("model-a"), Some(400)),
        );
        log.compacted(300, one, Some(50));
        let mut texts = log.texts.clone();
        // The first request as a later version, beside the text that is read; the second with
        // data that breaks a rule, beside the hook's text that is read; the fourth and the request
        // of the other session as later versions alone.
        texts.push(later_version(&log.texts[0]));
        texts[1] = broken_data(&log.texts[1]);
        texts.push(from_hook(&log.texts[1]));
        texts[3] = later_version(&log.texts[3]);
        texts[4] = later_version(&log.texts[4]);
        check_order_of_arrival(
            store,
            || Cost::new(prices(), Zone::utc()),
            Cost::clone,
            &texts,
        );
    }

    #[test]
    fn a_condition_that_the_table_does_not_price_makes_the_cost_unknown_and_not_nothing() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        let geo = Billing::new(BillingFields {
            conditions: vec![Condition {
                name: external("inference_geo"),
                setting: external("us"),
            }],
            uses: Vec::new(),
        })
        .expect("a billing");
        let written = tokens(1, 1, 0, &[(FIVE_MINUTES, 5)]);
        let id = log.billed(0, place, "model-a", written, geo, None);
        let cost = cost(&log.texts);
        let taken = request(&cost, place.session, id);
        assert!(matches!(
            taken.cost,
            Err(Unpriced::Price(CostError::UnknownCondition(_)))
        ));
        let sum = total(&cost);
        assert_eq!(
            (sum.money, sum.unpriced, sum.cold_starts, sum.cold_unpriced),
            (0, 1, 1, 1)
        );
    }

    proptest! {
        #![proptest_config(config())]

        /// Requests of three sessions and three models, one of them of no price, split anywhere
        /// into two stores: the money, the requests whose cost is unknown, the requests and the
        /// tokens of the two projections sum to those of the whole.
        #[test]
        fn splitting_a_request_list_anywhere_gives_the_same_total(
            requests in proptest::collection::vec(
                (0_u16..3, 0_usize..3, token_counts(), 0_u64..100_000),
                0..24,
            ),
            cut in any::<prop::sample::Index>(),
        ) {
            let mut log = Log::new();
            for (session, model, counted, second) in &requests {
                let place = Place::of(1, *session + 1, *session + 1);
                let model = ["model-a", "model-b", "model-x"][*model];
                log.request(*second, place, model, counted.clone(), None);
            }
            let cut = cut.index(log.texts.len() + 1);
            let whole = total(&sample::cost(&log.texts));
            let mut parts = total(&sample::cost(&log.texts[..cut]));
            parts.add(&total(&sample::cost(&log.texts[cut..])));
            let consumed = |amounts: &Amounts| {
                (amounts.money, amounts.unpriced, amounts.requests, amounts.tokens.clone())
            };
            prop_assert_eq!(consumed(&parts), consumed(&whole));
            prop_assert_eq!(whole.requests, u64::try_from(requests.len()).expect("a count"));
        }
    }

    /// A fold forgets the sessions of its group, with every request, compaction, failure,
    /// fallback, report and reading of a status of theirs and the figure and the model asked that a
    /// report gives, leaves the sessions that stand as they are, and a group that comes back makes
    /// the projection what it would be had it never folded.
    #[test]
    fn a_fold_forgets_the_sessions_of_its_group_and_they_come_back_whole() {
        let mut log = Log::new();
        let stands = Place::of(2, 2, 2);
        let other = log.request(0, stands, "model-a", tokens(5, 5, 0, &[]), Some("req-9"));
        log.report(
            1,
            Source::Hook,
            stands,
            other,
            on_completed(Some("model-a"), Some(9)),
        );
        let read = |micros| hive_core::event::session::StatusRead {
            harness_cost: Some(money(micros)),
            ..status::tests::nothing()
        };
        status::tests::status(&mut log, 2, stands, read(11_000));
        let standing = log.texts.len();
        let place = Place::of(1, 1, 1);
        let fell = log.request(0, place, "model-b", tokens(1, 1, 0, &[]), Some("req-1"));
        log.request(
            1,
            place,
            "model-a",
            tokens(1, 1, 0, &[(5, FIVE_MINUTES)]),
            Some("req-2"),
        );
        log.fell_back(0, place, "req-1", ("model-a", "model-b"));
        log.failed(2, place, "req-3");
        log.compacted(3, place, Some(10));
        log.report(
            4,
            Source::Hook,
            place,
            fell,
            on_completed(Some("model-c"), Some(7)),
        );
        status::tests::status(&mut log, 5, place, read(13_000));
        let full = cost(&log.texts);
        assert!(
            full.readings.contains_key(&session_id(1)),
            "the reading is held"
        );
        let mut folded = full.clone();
        let mut group = Group::of(run_id(1));
        group.sessions.insert(session_id(1));
        assert!(folded.holds(&Key::Session(session_id(1))));
        folded.forget(&group);
        assert!(!folded.holds(&Key::Session(session_id(1))));
        assert_eq!(
            folded,
            cost(&log.texts[..standing]),
            "the group leaves memory and the session that stands stays: Cost::forget_sessions"
        );
        assert_eq!(folded.kept(), cost(&log.texts[..standing]).kept());
        assert!(folded.kept().events < full.kept().events);
        let page = stored(&log.texts[standing..])
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MIN.saturating_add(99))
            .expect("the store in memory reads");
        for event in page.entries.iter().filter_map(Entry::event) {
            folded.apply(event);
        }
        assert_eq!(folded, full, "the group comes back whole");
    }

    /// The log of one event of a session, as `add` writes it.
    fn one(add: impl FnOnce(&mut Log, Place)) -> Vec<String> {
        let mut log = Log::new();
        add(&mut log, Place::of(1, 1, 1));
        assert_eq!(log.texts.len(), 1, "one event");
        log.texts
    }

    /// Each kind of event of the family says by itself that the model was asked in its session, and
    /// a reading of the status does where it states a cost or a context.
    #[test]
    fn each_kind_alone_says_that_the_model_was_asked() {
        let session = session_id(1);
        let read = |cost: Option<u64>, context: Option<u64>| {
            one(|log, place| {
                let read = hive_core::event::session::StatusRead {
                    harness_cost: cost.map(money),
                    context: context.map(|context| Count::new(context).expect("a count")),
                    context_window: Some(Count::new(200_000).expect("a count")),
                    model: Some(dial("model-a")),
                    ..status::tests::nothing()
                };
                status::tests::status(log, 1, place, read);
            })
        };
        let cases = [
            ("no event of the session", Vec::new(), false),
            (
                "a request",
                one(|log, place| {
                    log.request(1, place, "model-a", tokens(1, 1, 0, &[]), None);
                }),
                true,
            ),
            (
                "a request that this build does not read",
                one(|log, place| {
                    log.request(1, place, "model-a", tokens(1, 1, 0, &[]), None);
                    log.texts[0] = later_version(&log.texts[0]);
                }),
                true,
            ),
            (
                "a failed request",
                one(|log, place| {
                    log.failed(1, place, "req-1");
                }),
                true,
            ),
            (
                "a refused request",
                one(|log, place| {
                    log.refused(1, place, "req-1");
                }),
                true,
            ),
            (
                "a retried request",
                one(|log, place| {
                    log.retried(1, place, "req-1");
                }),
                true,
            ),
            (
                "a request that fell back",
                one(|log, place| {
                    log.fell_back(1, place, "req-1", ("model-a", "model-c"));
                }),
                true,
            ),
            (
                "a report on a request that did not come",
                one(|log, place| {
                    let on = on_completed(None, None);
                    log.report(1, Source::Telemetry, place, absent(1), on);
                }),
                true,
            ),
            (
                "a compaction",
                one(|log, place| {
                    log.compacted(1, place, None);
                }),
                true,
            ),
            ("a reading that states neither", read(None, None), false),
            (
                "a reading that states nothing of both",
                read(Some(0), Some(0)),
                false,
            ),
            ("a reading that states a cost", read(Some(1), None), true),
            ("a reading that states a context", read(None, Some(1)), true),
        ];
        for (what, texts, asked) in cases {
            let cost = cost(&texts);
            assert_eq!(cost.asked_in(session), asked, "{what}: Cost::asked_in");
            assert!(!cost.asked_in(session_id(2)), "{what}, of another session");
        }
    }

    /// What says that the model was asked goes with its event: where a reading that states nothing
    /// takes the place of a reading that states a cost, where the event moves to another session,
    /// and where the session folds.
    #[test]
    fn what_says_that_the_model_was_asked_goes_with_its_event() {
        let (session, other) = (session_id(1), session_id(2));
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        log.failed(1, place, "req-1");
        let moved = from_hook(&log.texts[0]).replacen(&session.to_string(), &other.to_string(), 1);
        let mut followed = store();
        followed
            .append(log.texts.clone())
            .expect("the store appends");
        let mut cost = Cost::new(prices(), Zone::utc());
        let reached = rebuild(&mut cost, &followed.reader()).expect("the store reads");
        assert_eq!(
            (cost.asked_in(session), cost.asked_in(other)),
            (true, false)
        );
        followed.append(vec![moved]).expect("the store appends");
        catch_up(&mut cost, &followed.reader(), reached.as_ref()).expect("the store reads");
        assert_eq!(
            (cost.asked_in(session), cost.asked_in(other)),
            (false, true),
            "the event stands in the other session"
        );
        let mut group = Group::of(run_id(1));
        group.sessions.insert(other);
        cost.forget(&group);
        assert!(!cost.asked_in(other), "the session folded");

        let mut log = Log::new();
        let states = |cost: u64| hive_core::event::session::StatusRead {
            harness_cost: Some(money(cost)),
            ..status::tests::nothing()
        };
        status::tests::status(&mut log, 1, place, states(7));
        let nothing = log.texts[0]
            .replacen("\"source\":\"status_line\"", "\"source\":\"hook\"", 1)
            .replacen("\"harness_cost\":7", "\"harness_cost\":0", 1);
        let mut followed = store();
        followed
            .append(log.texts.clone())
            .expect("the store appends");
        let mut cost = Cost::new(prices(), Zone::utc());
        let reached = rebuild(&mut cost, &followed.reader()).expect("the store reads");
        assert!(cost.asked_in(session));
        followed.append(vec![nothing]).expect("the store appends");
        catch_up(&mut cost, &followed.reader(), reached.as_ref()).expect("the store reads");
        assert!(
            cost.status_readings(session).is_some(),
            "the reading stands"
        );
        assert!(!cost.asked_in(session), "it states nothing");
    }
}
