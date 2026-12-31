//! The projection of time: where an agent's time went (`docs/concepts/run.md`, durations).
//!
//! It keeps, for each session, what its events say of time, and joins them to the tree at the
//! time of a reading ([`split`], [`uses`]):
//!
//! - **model time**: each request takes its duration as a source reported it, by the precedence
//!   of the sources ([`crate::projections::cost::report`]), else the time since the latest event
//!   of its agent in its session stamped strictly before it, else nothing. The events of an agent
//!   are those whose envelopes name it. An event of another agent of the session, such as a worker
//!   that runs beside it, is none, since it says nothing of when this one asked its model. An event
//!   that the build does not read is none either, and an event stamped at the time of the request
//!   is none before it;
//! - **a worker that is taken up again**: the end of a worker ends its time. Where the latest event
//!   of a worker before its request is its own end, the time since that end is a pause and none of
//!   its model, so the request takes the time since the latest event of the session after that end,
//!   whatever its agent, and nothing where there is none ([`Resumed`]). That event stands for what
//!   woke the worker, and is not always it, so such a request can take too much or too little. Where
//!   nothing in the record says what woke the worker, as where a command of its own in the background
//!   ended, the pause counts as model from the last event of the session on. Where other agents
//!   went on after the worker was woken, the request takes less than it took, and it takes nothing
//!   where the worker goes on after its end with no event of the session between. The second start
//!   and the second end of a worker come under the ids of the first, so the store keeps the first
//!   alone, no event marks a later pause, and it counts as model;
//! - **a worker in the session of its parent**: its start and its end name no session in their
//!   envelopes, and name it in their data as the session in which the harness reported the worker.
//!   So they are events of the worker there, and its first request takes the time since its start.
//!   An end that the import of a transcript wrote is an event of the parent as well: the import
//!   writes it at the result of the call that started the worker, which the parent waited for, and
//!   writes no call and no end of one, so nothing else says there that the wait was over. It writes
//!   one only where the result of a call of `Agent` says that the worker completed, so the wait for a
//!   worker that failed or was stopped, or that a call of another name started, counts as model. And
//!   it names the agent of the session as the parent of every worker, so the end of a worker of a
//!   worker is an event of the agent of the session: it cuts a request of that agent that ran beside
//!   it, and the wait of the worker between the two counts as model. An end that another source wrote
//!   says when the worker stopped, which its parent may not have waited for, and the end of the call
//!   says it where it did;
//! - **tool time**: a call that ended takes the duration that a source reported of its end, else
//!   the time from the call to its end, and a call that was refused takes none, since it never
//!   ran. The calls and the ends of a session are paired in the order of their time, the calls of
//!   one time before its ends: an end takes the first open call before it, in the order of their
//!   points, with the same harness id, else one of the same tool where either has no harness id.
//!   A call that has not ended runs until the end of its session or the time of the reading,
//!   whichever is earlier, and is added at the reading;
//! - **whether the tool time is known**: it is where a call of the agent took a time, or where a
//!   source that sees calls watched the agent ([`Eye`]), no end stands without its call, and no report
//!   of a call without its end. The import of a transcript writes no call, so an agent whose record of
//!   a session begins with what the import wrote was at work there while nobody saw its calls. An end
//!   that no call was paired with is a call whose time does not count, and so is a report about an end
//!   that the session does not hold: telemetry alone writes the end of a call that went well and no
//!   call, and of one that failed the report alone. Where the agent has any of them and no call that
//!   took a time, its tool time is nothing for want of a record ([`Time::agent`]);
//! - **what an agent used**: the calls of each tool, by its class, the failures among them and
//!   their time, for `agents.uses` (K10 of the API).
//!
//! Every fact is kept by the point of its event, the time and then the id, so the projection
//! depends on the set of events: an end written early is the same to it as an event of another
//! session that comes late (the note of B06). An event that comes late changes the model time of
//! the requests of its agent stamped after it and no later than the next event of that agent, those
//! of a worker taken up again in whose pause it lies, and the pair of its call or of its end, and the
//! projection works those out again. Where every call
//! and every end of the session states a harness id, a late one touches no pair but that of its own
//! id. Else it may move every pair from its time on ([`Again`]). Time does not add up along the tree: an agent's time is its own, and a run's
//! agent time is the sum of the agents' totals, kept apart from the run's duration.
//!
//! An event that comes again is taken in place of the earlier event of its id: the projection
//! keeps the point of every event that it holds by its id in the track of its session, takes back
//! what the earlier event gave, and takes the new one.
//!
//! The projection parts its state by session ([`Parted`]): the points of a session's events and
//! the reports of a duration in it live in its [`Track`], and a group of runs that folds takes its
//! sessions with them (`docs/concepts/storage.md`, retention). The start and the end of a worker
//! live in the track of the session that their data names, with which they fold. Every kind of
//! report names a session, since each sits at the depth of a session or of a turn, so a report is kept with the
//! session of its envelope, which is the session of the event that it is about. Beside the tracks
//! it keeps, by agent, the sessions whose requests and calls name that agent in their envelopes and
//! those in which a harness reported it as a worker,
//! made from the tracks and going with them, so that the time of one agent and what it used read
//! the sessions in which its events may count and no other.

pub mod split;
pub mod uses;

use core::ops::{Bound, RangeBounds};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use hive_core::event::tool::ToolClass;
use hive_core::event::tool::ToolOutcome;
use hive_core::event::{Data, Event, ReadEvent, Source, model_request, tool};
use hive_core::id::{AgentId, ExternalId, SessionId};
use hive_core::time::{Duration, Timestamp};
use uuid::Uuid;

use crate::contract::{Projection, Reads, Stored};
use crate::log::fold::{Group, Key, Parted};
use crate::projections::cost::report::{Precedence, precedence};
use crate::projections::cost::spine::Spine;
use crate::projections::cost::{Kept, Point};

/// A request, as the projection of time keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request {
    /// The agent of its envelope.
    pub agent: Option<AgentId>,
    /// The model time that it takes, as the rule gives it now.
    pub model: Duration,
}

/// A tool call, as the projection keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Call {
    /// The agent of its envelope.
    pub agent: Option<AgentId>,
    /// The harness's id of the call.
    pub harness_id: Option<ExternalId>,
    /// The tool.
    pub tool: ExternalId,
    /// Its class, where the harness or a role gave one.
    pub class: Option<ToolClass>,
}

/// The end of a tool call, as the projection keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct End {
    /// The agent of its envelope.
    pub agent: Option<AgentId>,
    /// The harness's id of the call.
    pub harness_id: Option<ExternalId>,
    /// The tool.
    pub tool: ExternalId,
    /// How it ended.
    pub outcome: ToolOutcome,
}

/// The time of one envelope agent of a session, summed. An agent whose requests took no time, and
/// of which no call ended but refused ones, has no entry.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Spent {
    /// The model time of its requests, in milliseconds.
    pub model: u128,
    /// The time of its calls that ended, in milliseconds.
    pub tools: u128,
    /// Its calls that ended and took a time, which may be nothing: every one but those that were
    /// refused, which never ran.
    pub timed: u64,
    /// The ends under it that no call was paired with, but those of a refusal: calls that ran and
    /// whose time does not count.
    pub unpaired: u64,
}

/// What an event says of whether the calls of its agent were seen when it was written.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Eye {
    /// A source wrote it that sees the calls of tools: a hook, telemetry, or a source that this build
    /// has no name for.
    Watched,
    /// The import of a transcript wrote it, and it says that the agent was at work: a request, or the
    /// start or the end of a worker. The import writes no call.
    Imported,
    /// It says neither: what Hive, the status line or the import wrote beside the work of the agent, and
    /// what the stream of a launch wrote, which leaves the calls and their ends to the hooks and gives
    /// the refusals alone.
    Silent,
}

impl Eye {
    /// What an event says.
    fn of(event: &Event) -> Self {
        match (&event.source, &event.data) {
            (
                Source::TranscriptImport,
                Data::ModelRequestCompleted(_) | Data::AgentStarted(_) | Data::AgentFinished(_),
            ) => Self::Imported,
            (
                Source::TranscriptImport | Source::LaunchStream | Source::StatusLine | Source::Hive,
                _,
            ) => Self::Silent,
            _ => Self::Watched,
        }
    }
}

/// What one envelope agent of a session used of one tool of one class. A tool that it never
/// called has no entry.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Used {
    /// The calls, ended or not.
    pub calls: u64,
    /// The calls that ended failed.
    pub failures: u64,
    /// The time of the calls that ended, in milliseconds.
    pub time: u128,
}

/// The key of what an agent used: the agent of the envelope, the tool, its class.
pub type UseKey = (Option<AgentId>, ExternalId, Option<ToolClass>);

/// Points of a session, each under an agent, with what its event says of the calls of that agent.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Points(BTreeMap<Option<AgentId>, BTreeMap<Point, Eye>>);

impl Points {
    /// The latest of them, whatever its agent.
    pub fn last(&self) -> Option<&Point> {
        (self.0.values())
            .filter_map(|points| points.last_key_value())
            .map(|(point, _)| point)
            .max()
    }

    /// Those of a range, in their order, whatever their agents.
    pub fn range(&self, range: impl RangeBounds<Point> + Clone) -> impl Iterator<Item = &Point> {
        let mut points: Vec<&Point> = (self.0.values())
            .flat_map(|points| points.range(range.clone()))
            .map(|(point, _)| point)
            .collect();
        points.sort_unstable();
        points.into_iter()
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Takes a point of an agent.
    fn insert(&mut self, agent: Option<AgentId>, point: Point, eye: Eye) {
        self.0.entry(agent).or_default().insert(point, eye);
    }

    /// The first time at which an event of an agent says whether its calls were seen, and what it
    /// says. Where two of that time say it, the one that saw them stands.
    fn first_eye(&self, agent: Option<AgentId>) -> Option<(Timestamp, Eye)> {
        let mut eyes = (self.0.get(&agent)?.iter())
            .filter(|(_, eye)| **eye != Eye::Silent)
            .map(|(point, eye)| (point.0, *eye))
            .peekable();
        let first = eyes.peek()?.0;
        eyes.take_while(|(time, _)| *time == first).min()
    }

    /// Lets a point of an agent go.
    fn remove(&mut self, agent: Option<AgentId>, point: Point) {
        let Some(points) = self.0.get_mut(&agent) else {
            return;
        };
        points.remove(&point);
        if points.is_empty() {
            self.0.remove(&agent);
        }
    }

    /// The agent of a point: `near` where the point is one of its, else whichever has it.
    fn agent_of(&self, point: Point, near: Option<AgentId>) -> Option<Option<AgentId>> {
        let has = |agent: &Option<AgentId>| {
            (self.0.get(agent)).is_some_and(|points| points.contains_key(&point))
        };
        (has(&near).then_some(near)).or_else(|| self.0.keys().copied().find(has))
    }

    /// The time of the latest point strictly before a time, whatever its agent.
    fn latest_before(&self, time: Timestamp) -> Option<Timestamp> {
        (self.0.values())
            .filter_map(|points| points.range(..first_at(time)).next_back())
            .map(|(point, _)| point.0)
            .max()
    }

    /// The time of the latest point of an agent strictly before a time.
    fn before(&self, agent: Option<AgentId>, time: Timestamp) -> Option<Timestamp> {
        let points = self.0.get(&agent)?;
        points
            .range(..first_at(time))
            .next_back()
            .map(|(point, _)| point.0)
    }

    /// The points of an agent at the next time after a time at which it has one.
    fn next(&self, agent: Option<AgentId>, time: Timestamp) -> Vec<Point> {
        let Some(points) = self.0.get(&agent) else {
            return Vec::new();
        };
        let mut after = points
            .range((Bound::Excluded(last_at(time)), Bound::Unbounded))
            .map(|(point, _)| point)
            .peekable();
        let next = after.peek().map(|point| point.0);
        after
            .take_while(|point| Some(point.0) == next)
            .copied()
            .collect()
    }
}

/// The starts and the ends of a worker that a harness reported in a session, one of each where the
/// writer of the events kept the rule of their ids.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Worker {
    /// Its starts, with the parent that each names.
    starts: BTreeMap<Point, (Option<AgentId>, Eye)>,
    /// Its ends. One that the import wrote stands at the result of the call that started the worker.
    ends: BTreeMap<Point, Eye>,
}

impl Worker {
    /// The moments that its starts and its ends give, each with its agent: all of them to the
    /// worker, and an end at the result of its call to the parent of its first start as well.
    fn moments(&self, worker: AgentId) -> Vec<(AgentId, Point, Eye)> {
        let parent = self.starts.values().next().and_then(|(parent, _)| *parent);
        let starts = self.starts.iter().map(|(start, (_, eye))| (*start, *eye));
        let ends = self.ends.iter().map(|(end, eye)| (*end, *eye));
        let returned = ends.clone().filter(|(_, eye)| *eye == Eye::Imported);
        (starts.chain(ends).map(|(point, eye)| (worker, point, eye)))
            .chain(returned.filter_map(|(end, eye)| Some((parent?, end, eye))))
            .collect()
    }
}

/// A pause of a worker before a request: the latest event of the worker before the request is its
/// own end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Resumed {
    /// The time of its end.
    ended: Timestamp,
    /// The time of the latest event of the session after that end and before the request, whatever
    /// its agent, where there is one.
    woken: Option<Timestamp>,
}

/// What the projection keeps of one session.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Track {
    /// Every event of the session that this build reads, by the agent of its envelope and its
    /// point.
    pub events: Points,
    /// The workers that a harness reported in the session.
    workers: BTreeMap<AgentId, Worker>,
    /// What their starts and their ends give to the agents of the session ([`Worker::moments`]).
    moments: Points,
    /// The requests before which their worker had ended, few as a rule.
    resumed: BTreeMap<Point, Resumed>,
    /// Its requests.
    pub requests: BTreeMap<Point, Request>,
    /// Its tool calls.
    pub calls: BTreeMap<Point, Call>,
    /// The ends of its tool calls.
    pub ends: BTreeMap<Point, End>,
    /// The call that each end ended, by the point of the end.
    pub pairs: BTreeMap<Point, Point>,
    /// The time of each envelope agent.
    pub spent: BTreeMap<Option<AgentId>, Spent>,
    /// What each envelope agent used.
    pub used: BTreeMap<UseKey, Used>,
    /// The calls that no end took, by their point: the calls less those that `pairs` names.
    open: BTreeSet<Point>,
    /// How many of its calls and its ends state no harness id. While there is one, an end may take a
    /// call of another id than its own ([`Track::open_call_for`]).
    unnamed: usize,
    /// How many ends state each harness id, by a hash of it, which takes far less memory than the id.
    /// Two ids of one hash count as one that two ends state, which costs time alone.
    ended: BTreeMap<u32, u32>,
    /// The point of each event of the session, by its id: so a report reaches its request or its
    /// end, and an event that comes again finds the earlier one. It goes with the session.
    homes: BTreeMap<Uuid, Point>,
    /// The family and the id of the event that each report of a duration in the session is about,
    /// by the id of the report.
    abouts: BTreeMap<Uuid, (Family, Uuid)>,
    /// The end that each report of a call in the session is about, whether it says a duration or not,
    /// by the agent of its envelope and the id of the report ([`Track::reports_alone`]).
    reports: BTreeMap<Option<AgentId>, BTreeMap<Uuid, Uuid>>,
}

/// The reports of the duration of the events of one family: by the id of the event that each is
/// about, and then by its precedence.
type Durations = BTreeMap<Uuid, BTreeMap<Precedence, Duration>>;

/// The projection of time.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Time {
    /// Each session that a read event names.
    sessions: BTreeMap<SessionId, Track>,
    /// The sessions whose requests and calls name each agent in their envelopes, and those in which a
    /// harness reported it as a worker, with how many events do: with the sessions whose record names
    /// the agent, the sessions in which its time may count ([`Time::counting`]), so that the time of
    /// one agent reads no other session. It is made from the tracks alone, and goes with them.
    named: BTreeMap<AgentId, BTreeMap<SessionId, u64>>,
    /// The duration of each request that a source reported, by the id of the request's event.
    request_durations: Durations,
    /// The duration of each tool call's end that a source reported, by the id of the end's event.
    /// Each report is kept while the session of its envelope stands, and the [`Track`] of that
    /// session names it.
    call_durations: Durations,
}

/// The ends whose pairs an event of a call or of an end may change, as it comes or goes.
#[derive(Clone, Copy, Debug)]
enum Again {
    /// This one at most: the one end of the harness id that the event states, in a session where every
    /// call and every end states one. An end takes a call of its own id alone there.
    Of(Option<Point>),
    /// Every end from this time on.
    From(Timestamp),
}

/// The hash under which a session counts the ends of a harness id ([`Track::ended`]).
fn hashed(id: &ExternalId) -> u32 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    let [a, b, c, d, ..] = hasher.finish().to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// Counts a request or a call of a session whose envelope names an agent.
fn name(
    named: &mut BTreeMap<AgentId, BTreeMap<SessionId, u64>>,
    agent: Option<AgentId>,
    session: SessionId,
) {
    if let Some(agent) = agent {
        *named.entry(agent).or_default().entry(session).or_default() += 1;
    }
}

/// Takes back a request or a call of a session whose envelope names an agent.
fn unname(
    named: &mut BTreeMap<AgentId, BTreeMap<SessionId, u64>>,
    agent: Option<AgentId>,
    session: SessionId,
) {
    let Some(agent) = agent else {
        return;
    };
    let Some(sessions) = named.get_mut(&agent) else {
        return;
    };
    if let Some(count) = sessions.get_mut(&session) {
        *count = count.saturating_sub(1);
        if *count == 0 {
            sessions.remove(&session);
        }
    }
    if sessions.is_empty() {
        named.remove(&agent);
    }
}

/// The time from one moment to another, nothing where the second is not later.
pub(crate) fn between(from: Timestamp, to: Timestamp) -> Duration {
    to.since(from).unwrap_or(Duration::ZERO)
}

/// A sum of milliseconds as a duration: the longest duration, the span of every time there is,
/// where the sum passes it.
pub(crate) fn duration(millis: u128) -> Duration {
    let longest = between(Timestamp::MIN, Timestamp::MAX);
    u64::try_from(millis)
        .ok()
        .and_then(|millis| Duration::from_millis(millis).ok())
        .map_or(longest, |sum| sum.min(longest))
}

/// The least point at a time, before every point of that time.
fn first_at(time: Timestamp) -> Point {
    (time, Uuid::nil())
}

/// The greatest point at a time, after every point of that time.
fn last_at(time: Timestamp) -> Point {
    (time, Uuid::max())
}

/// The duration that stands of an event, where a source reported one.
fn reported(durations: &Durations, about: Uuid) -> Option<Duration> {
    durations
        .get(&about)
        .and_then(|reports| reports.values().next().copied())
}

/// The milliseconds of a duration, to be summed.
fn millis(duration: Duration) -> u128 {
    u128::from(duration.as_millis())
}

impl Track {
    /// The time of the latest event of an agent in the session stamped strictly before a time.
    fn before(&self, agent: Option<AgentId>, time: Timestamp) -> Option<Timestamp> {
        (self.events.before(agent, time)).max(self.moments.before(agent, time))
    }

    /// The pause of an agent before its request at a time, where the latest of its events before the
    /// request, which is at `last`, is its own end. Another event of the worker at the time of its end
    /// is none after it.
    fn pause(&self, agent: Option<AgentId>, last: Timestamp, time: Timestamp) -> Option<Resumed> {
        let worker = self.workers.get(&agent?)?;
        let mut ends = worker.ends.range(first_at(last)..=last_at(last));
        ends.next()?;
        let latest = (self.events.latest_before(time)).max(self.moments.latest_before(time));
        Some(Resumed {
            ended: last,
            woken: latest.filter(|latest| *latest > last),
        })
    }

    /// Works out the model time of the request at a point again, and moves its agent's sum: the
    /// duration reported for it, else the time since the latest event of its agent in the session
    /// stamped strictly before it, or since the latest event of the session after that one where it
    /// is the end of the agent, else nothing.
    fn retime(&mut self, point: Point, durations: &Durations) {
        let Some((agent, before)) =
            (self.requests.get(&point)).map(|kept| (kept.agent, kept.model))
        else {
            return;
        };
        let last = self.before(agent, point.0);
        let resumed = last.and_then(|last| self.pause(agent, last, point.0));
        let from = resumed.map_or(last, |resumed| resumed.woken);
        match resumed {
            Some(resumed) => self.resumed.insert(point, resumed),
            None => self.resumed.remove(&point),
        };
        let model = reported(durations, point.1)
            .unwrap_or_else(|| from.map_or(Duration::ZERO, |from| between(from, point.0)));
        if let Some(request) = self.requests.get_mut(&point) {
            request.model = model;
        }
        self.spend(agent, |spent| {
            spent.model = spent.model.saturating_sub(millis(before)) + millis(model);
        });
    }

    /// The requests of workers taken up again that an event of the session at `time` may have woken,
    /// as it came or went: those of a worker that had ended before `time`, unless a later event woke
    /// it. They all stand at the first time after `time` at which there is a request of a worker taken
    /// up again: each later one has that request before it, as an event of the session after `time`
    /// that woke its worker, or its worker ended after that.
    fn woken_by(&self, time: Timestamp) -> Vec<Point> {
        let later = (Bound::Excluded(last_at(time)), Bound::Unbounded);
        let mut later = (self.resumed.range(later)).inspect(|_| looked()).peekable();
        let first = later.peek().map(|(point, _)| point.0);
        later
            .take_while(|(point, _)| Some(point.0) == first)
            .filter(|(_, resumed)| resumed.ended < time && resumed.woken <= Some(time))
            .map(|(point, _)| *point)
            .collect()
    }

    /// Works out again the model time of the requests that an event of an agent at `time` may have
    /// changed as it came or went: those of the agent at the next time at which it has an event,
    /// since a later one has that event before it, and those of the workers that it may have woken
    /// ([`Track::woken_by`]).
    fn retime_after(&mut self, agent: Option<AgentId>, time: Timestamp, durations: &Durations) {
        let mut again = self.events.next(agent, time);
        again.extend(self.woken_by(time));
        for point in again {
            self.retime(point, durations);
        }
    }

    /// The worker of a start or an end: `near` where it is one of its, else whichever has it.
    fn worker_of(&self, point: Point, near: Option<AgentId>) -> Option<AgentId> {
        let has = |id: &AgentId| {
            (self.workers.get(id)).is_some_and(|worker| {
                worker.starts.contains_key(&point) || worker.ends.contains_key(&point)
            })
        };
        near.filter(has)
            .or_else(|| self.workers.keys().copied().find(has))
    }

    /// Changes the starts and the ends of a worker of the session, drops it where it has none left,
    /// and works out again the requests that what they give to it and to its parent may change.
    fn change_worker<T>(
        &mut self,
        id: AgentId,
        durations: &Durations,
        change: impl FnOnce(&mut Worker) -> T,
    ) -> T {
        let worker = self.workers.entry(id).or_default();
        let before = worker.moments(id);
        let changed = change(worker);
        let after = worker.moments(id);
        if *worker == Worker::default() {
            self.workers.remove(&id);
        }
        for (agent, point, _) in &before {
            self.moments.remove(Some(*agent), *point);
        }
        for (agent, point, eye) in &after {
            self.moments.insert(Some(*agent), *point, *eye);
        }
        for (agent, point, _) in before.into_iter().chain(after) {
            self.retime_after(Some(agent), point.0, durations);
        }
        changed
    }

    /// Changes the sums of an envelope agent, and drops them where they come to nothing.
    fn spend(&mut self, agent: Option<AgentId>, change: impl FnOnce(&mut Spent)) {
        let spent = self.spent.entry(agent).or_default();
        change(spent);
        if *spent == Spent::default() {
            self.spent.remove(&agent);
        }
    }

    /// Changes what an envelope agent used of a tool, and drops it where it comes to nothing.
    fn use_tool(&mut self, key: UseKey, change: impl FnOnce(&mut Used)) {
        let used = self.used.entry(key.clone()).or_default();
        change(used);
        if *used == Used::default() {
            self.used.remove(&key);
        }
    }

    /// The time of a call that an end took: nothing where the end says the call was refused, else
    /// the duration reported for the end, else the time from the call to the end.
    ///
    /// A refused call never ran, and its end may be written well after it, as a harness writes the
    /// end of a call that it refused at the end of the turn. So the time from the call to that end
    /// is the time the call waited for a verdict, which is waiting and none of the call's own
    /// (`docs/concepts/run.md`, durations).
    fn call_time(
        end: Point,
        call: Point,
        outcome: Option<ToolOutcome>,
        durations: &Durations,
    ) -> u128 {
        if outcome == Some(ToolOutcome::Refused) {
            return 0;
        }
        millis(reported(durations, end.1).unwrap_or_else(|| between(call.0, end.0)))
    }

    /// Adds what a pair gives, or takes it away: the time of the call to its agent and to its tool,
    /// and a failure where the end says the call failed. The end is one without a call no longer, or
    /// one again.
    fn count_pair(&mut self, end: Point, call: Point, durations: &Durations, add: bool) {
        self.count_unpaired(end, !add);
        let outcome = self.ends.get(&end).map(|end| end.outcome);
        let time = Self::call_time(end, call, outcome, durations);
        let failed = outcome == Some(ToolOutcome::Failed);
        let Some(call) = self.calls.get(&call) else {
            return;
        };
        let (agent, key) = (
            call.agent,
            (call.agent, call.tool.clone(), call.class.clone()),
        );
        let failures = u64::from(failed);
        let timed = u64::from(outcome != Some(ToolOutcome::Refused));
        if add {
            self.spend(agent, |spent| {
                spent.tools += time;
                spent.timed += timed;
            });
            self.use_tool(key, |used| {
                used.time += time;
                used.failures += failures;
            });
        } else {
            self.spend(agent, |spent| {
                spent.tools = spent.tools.saturating_sub(time);
                spent.timed = spent.timed.saturating_sub(timed);
            });
            self.use_tool(key, |used| {
                used.time = used.time.saturating_sub(time);
                used.failures = used.failures.saturating_sub(failures);
            });
        }
    }

    /// Counts an end of the session among those that no call was paired with, or takes it from them. The
    /// end of a call that was refused is none: the call never ran, so its time is known to be nothing.
    fn count_unpaired(&mut self, end: Point, add: bool) {
        let Some(end) = (self.ends.get(&end)).filter(|end| end.outcome != ToolOutcome::Refused)
        else {
            return;
        };
        self.spend(end.agent, |spent| {
            spent.unpaired = if add {
                spent.unpaired + 1
            } else {
                spent.unpaired.saturating_sub(1)
            };
        });
    }

    /// Takes back the pairs that a call or an end at `point` with this harness id may change as it comes
    /// or goes, and says which they are, for [`Track::pair`] once it came or went. An end has `is_end`.
    fn unpair(
        &mut self,
        point: Point,
        id: Option<&ExternalId>,
        is_end: bool,
        durations: &Durations,
    ) -> Again {
        let again = self.moved(point, id, is_end);
        match again {
            Again::Of(end) => {
                if let Some(end) = end
                    && let Some(call) = self.pairs.get(&end).copied()
                {
                    self.count_pair(end, call, durations, false);
                    self.pairs.remove(&end);
                    self.open.insert(call);
                }
            }
            Again::From(time) => self.unpair_from(time, durations),
        }
        again
    }

    /// The ends that a call or an end at `point` with this harness id may move as it comes or goes: the
    /// end itself, or the one end that states the id of the call, else every one from its time on.
    fn moved(&self, point: Point, id: Option<&ExternalId>, is_end: bool) -> Again {
        let every = Again::From(point.0);
        let Some(id) = id.filter(|_| self.unnamed == 0) else {
            return every;
        };
        let itself = u32::from(is_end && self.ends.contains_key(&point));
        let others = self.ended.get(&hashed(id)).copied().unwrap_or_default();
        match (is_end, others.saturating_sub(itself)) {
            (true, 0) => Again::Of(Some(point)),
            (false, 0) => Again::Of(None),
            // An end comes soon after its call as a rule, so few ends are read. One before the call
            // takes another one, or none.
            (false, 1) => Again::Of(
                (self.ends.range(first_at(point.0)..))
                    .find(|(_, end)| end.harness_id.as_ref() == Some(id))
                    .map(|(end, _)| *end),
            ),
            _ => every,
        }
    }

    /// Pairs the ends again whose pairs [`Track::unpair`] took back.
    fn pair(&mut self, again: Again, durations: &Durations) {
        match again {
            Again::Of(end) => {
                if let Some(end) = end {
                    self.pair_end(end, durations);
                }
            }
            Again::From(time) => self.pair_from(time, durations),
        }
    }

    /// Pairs an end with the open call that it takes, where there is one.
    fn pair_end(&mut self, end: Point, durations: &Durations) {
        if let Some(call) = self.open_call_for(end) {
            self.open.remove(&call);
            self.pairs.insert(end, call);
            paired();
            self.count_pair(end, call, durations, true);
        }
    }

    /// Takes a call of the session.
    fn insert_call(&mut self, point: Point, call: Call) -> Option<Call> {
        self.unnamed += usize::from(call.harness_id.is_none());
        self.open.insert(point);
        self.calls.insert(point, call)
    }

    /// Lets a call of the session go.
    fn remove_call(&mut self, point: Point) -> Option<Call> {
        let call = self.calls.remove(&point)?;
        let unnamed = usize::from(call.harness_id.is_none());
        self.unnamed = self.unnamed.saturating_sub(unnamed);
        self.open.remove(&point);
        Some(call)
    }

    /// Takes an end of a call of the session.
    fn insert_end(&mut self, point: Point, end: End) {
        match &end.harness_id {
            Some(id) => *self.ended.entry(hashed(id)).or_default() += 1,
            None => self.unnamed += 1,
        }
        self.count_unpaired(point, false);
        self.ends.insert(point, end);
        self.count_unpaired(point, true);
    }

    /// Lets an end of a call of the session go.
    fn remove_end(&mut self, point: Point) {
        self.count_unpaired(point, false);
        let Some(end) = self.ends.remove(&point) else {
            return;
        };
        let Some(id) = &end.harness_id else {
            self.unnamed = self.unnamed.saturating_sub(1);
            return;
        };
        let hash = hashed(id);
        if let Some(count) = self.ended.get_mut(&hash) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.ended.remove(&hash);
            }
        }
    }

    /// Takes back the pairs of the ends from a time on, and leaves every call from that time on
    /// out of the open calls, so that [`Track::pair_from`] pairs them again.
    fn unpair_from(&mut self, from: Timestamp, durations: &Durations) {
        let undone: Vec<(Point, Point)> = self
            .pairs
            .range(first_at(from)..)
            .map(|(end, call)| (*end, *call))
            .collect();
        for (end, call) in undone {
            self.count_pair(end, call, durations, false);
            self.pairs.remove(&end);
            self.open.insert(call);
        }
        let _ = self.open.split_off(&first_at(from));
    }

    /// Pairs the ends from a time on, after [`Track::unpair_from`] at that time: in the order of
    /// their time, the calls of one time before its ends, each end with the first open call that
    /// fits it.
    fn pair_from(&mut self, from: Timestamp, durations: &Durations) {
        let ends: Vec<Point> = self
            .ends
            .range(first_at(from)..)
            .map(|(end, _)| *end)
            .collect();
        let mut calls = self
            .calls
            .range(first_at(from)..)
            .map(|(call, _)| *call)
            .collect::<Vec<Point>>()
            .into_iter()
            .peekable();
        for end in ends {
            while let Some(call) = calls.next_if(|call| call.0 <= end.0) {
                self.open.insert(call);
            }
            self.pair_end(end, durations);
        }
        self.open.extend(calls);
    }

    /// The open call that an end takes: the first with its harness id, else the first of its tool
    /// where either has no harness id. None is later than the end.
    fn open_call_for(&self, point: Point) -> Option<Point> {
        let end = self.ends.get(&point)?;
        let first = |fits: &dyn Fn(&Call) -> bool| {
            self.open
                .range(..=last_at(point.0))
                .find(|point| self.calls.get(*point).is_some_and(fits))
                .copied()
        };
        end.harness_id
            .as_ref()
            .and_then(|id| first(&|call| call.harness_id.as_ref() == Some(id)))
            .or_else(|| {
                first(&|call| {
                    call.tool == end.tool && (end.harness_id.is_none() || call.harness_id.is_none())
                })
            })
    }

    /// Whether the record of an agent in the session begins with work whose calls nobody saw, by the
    /// envelope agents that count under it: the first of their events, or of the starts and the ends
    /// of workers that count as theirs, that says it of its time ([`Eye`]).
    ///
    /// The first one decides. In a session that Hive watched, the start of the agent or the prompt that
    /// a hook wrote stands before the first request that the import read for it. In one that was
    /// imported and then gone on with, the requests of the import stand first.
    fn unseen(&self, counts: impl Fn(Option<AgentId>) -> bool) -> bool {
        let first = |points: &Points| {
            (points.0.keys().copied())
                .filter(|agent| counts(*agent))
                .filter_map(|agent| points.first_eye(agent))
                .min()
        };
        (first(&self.events).into_iter())
            .chain(first(&self.moments))
            .min()
            .is_some_and(|(_, eye)| eye == Eye::Imported)
    }

    /// Whether a report in the session is about the end of a call that the session does not hold, by the
    /// envelope agents that count under an agent: a call that ran, of which the log has no end. So
    /// telemetry writes a call that failed.
    fn reports_alone(&self, counts: impl Fn(Option<AgentId>) -> bool) -> bool {
        let holds =
            |end: &Uuid| (self.homes.get(end)).is_some_and(|point| self.ends.contains_key(point));
        (self.reports.iter())
            .filter(|(agent, _)| counts(**agent))
            .any(|(_, ends)| ends.values().any(|end| !holds(end)))
    }

    /// Lets a report of an agent go, where the event of the id is one.
    fn remove_report(&mut self, agent: Option<AgentId>, id: Uuid) {
        if let Some(reports) = self.reports.get_mut(&agent) {
            reports.remove(&id);
            if reports.is_empty() {
                self.reports.remove(&agent);
            }
        }
    }

    /// The calls that no end took, by their point.
    fn open_calls(&self) -> impl Iterator<Item = (&Point, &Call)> {
        self.open
            .iter()
            .filter_map(|point| self.calls.get(point).map(|call| (point, call)))
    }
}

impl Time {
    /// What the projection keeps of a session.
    pub fn track(&self, session: SessionId) -> Option<&Track> {
        self.sessions.get(&session)
    }

    /// The sessions in which an event may count under an agent, each once and by id, with what the
    /// projection keeps of each: those whose requests or calls name the agent in their envelopes,
    /// those in which a harness reported it as a worker, and those whose record names it
    /// (`Spine::sessions_named`), where an event whose envelope names no agent whose run started
    /// counts. An event of any other session counts under another agent (`Spine::counts_under`),
    /// so the time of an agent and what it used read these and no other.
    fn counting<'a>(
        &'a self,
        spine: &Spine<'_>,
        agent: AgentId,
    ) -> Vec<(&'a SessionId, &'a Track)> {
        let mut sessions: BTreeSet<SessionId> = self
            .named
            .get(&agent)
            .map(|named| named.keys().copied().collect())
            .unwrap_or_default();
        sessions.extend(spine.sessions_named(agent).iter().copied());
        sessions
            .into_iter()
            .filter_map(|session| self.sessions.get_key_value(&session))
            .collect()
    }

    /// Takes a read event of a session: its point, and what it says of a request, a call or an
    /// end.
    fn take(&mut self, event: &Event, id: Uuid, session: SessionId) {
        let point = (event.at, id);
        let track = self.sessions.entry(session).or_default();
        track.homes.insert(id, point);
        track.events.insert(event.agent, point, Eye::of(event));
        match &event.data {
            Data::ModelRequestCompleted(_) => {
                let request = Request {
                    agent: event.agent,
                    model: Duration::ZERO,
                };
                if let Some(before) = track.requests.insert(point, request) {
                    unname(&mut self.named, before.agent, session);
                }
                name(&mut self.named, event.agent, session);
                track.retime(point, &self.request_durations);
            }
            Data::ToolCalled(data) => {
                let call = Call {
                    agent: event.agent,
                    harness_id: data.harness_id.clone(),
                    tool: data.tool.clone(),
                    class: data.class.clone(),
                };
                track.use_tool(
                    (call.agent, call.tool.clone(), call.class.clone()),
                    |used| used.calls += 1,
                );
                let id = data.harness_id.as_ref();
                let again = track.unpair(point, id, false, &self.call_durations);
                if let Some(before) = track.insert_call(point, call) {
                    unname(&mut self.named, before.agent, session);
                }
                name(&mut self.named, event.agent, session);
                track.pair(again, &self.call_durations);
            }
            Data::ToolFinished(data) => {
                let id = data.harness_id.as_ref();
                let again = track.unpair(point, id, true, &self.call_durations);
                let end = End {
                    agent: event.agent,
                    harness_id: data.harness_id.clone(),
                    tool: data.tool.clone(),
                    outcome: data.outcome,
                };
                track.insert_end(point, end);
                track.pair(again, &self.call_durations);
            }
            Data::ToolReported(data) => {
                let about = Uuid::from_bytes(*data.about.as_bytes());
                (track.reports.entry(event.agent).or_default()).insert(id, about);
            }
            _ => {}
        }
        track.retime_after(event.agent, event.at, &self.request_durations);
    }

    /// Takes the start or the end of a worker in the session in which its harness reported it.
    fn take_worker(&mut self, event: &Event, id: Uuid) {
        let (Some(agent), Some(session)) = (event.agent, worker_session(&event.data)) else {
            return;
        };
        let point = (event.at, id);
        let track = self.sessions.entry(session).or_default();
        track.homes.insert(id, point);
        let eye = Eye::of(event);
        let before =
            track.change_worker(agent, &self.request_durations, |worker| match &event.data {
                Data::AgentStarted(started) => {
                    (worker.starts.insert(point, (started.parent, eye))).map(|_| ())
                }
                _ => worker.ends.insert(point, eye).map(|_| ()),
            });
        if before.is_none() {
            name(&mut self.named, Some(agent), session);
        }
    }

    /// Takes a report of a duration in its session: the duration that it says, by its precedence
    /// among the reports about the same event. Every kind of report names a session, since each
    /// sits at the depth of a session or of a turn and reading holds an event to its depth, so the
    /// report is kept with the session of its envelope.
    fn take_report(&mut self, event: &Event, id: Uuid, session: SessionId) {
        let report = match &event.data {
            Data::ModelRequestReported(data) => match &data.on {
                model_request::ReportOn::Completed {
                    duration: Some(duration),
                    ..
                } => Some((Family::Request, data.about, *duration)),
                _ => None,
            },
            Data::ToolReported(data) => match &data.on {
                tool::ReportOn::Finished {
                    duration: Some(duration),
                    ..
                } => Some((Family::Call, data.about, *duration)),
                tool::ReportOn::Finished { duration: None, .. } => None,
            },
            _ => None,
        };
        if let Some((family, about, duration)) = report {
            let about = Uuid::from_bytes(*about.as_bytes());
            self.sessions
                .entry(session)
                .or_default()
                .abouts
                .insert(id, (family, about));
            let key = precedence(&event.source, event.at, id);
            self.reported(family, about, Some(session), |durations| {
                durations.entry(about).or_default().insert(key, duration);
            });
        }
    }

    /// The session and the point of the event of an id that the projection holds: in the session
    /// `near` where that one holds it, as the session of a report holds the event it is about,
    /// else in any session.
    fn home(&self, id: Uuid, near: Option<SessionId>) -> Option<(SessionId, Point)> {
        let near = near.and_then(|session| {
            let point = self.sessions.get(&session)?.homes.get(&id)?;
            Some((session, *point))
        });
        near.or_else(|| {
            self.sessions
                .iter()
                .find_map(|(session, track)| track.homes.get(&id).map(|point| (*session, *point)))
        })
    }

    /// Changes the reported durations of a family about one event, and works out again what the
    /// duration that stands gives: the model time of a request, or the time of the call that an
    /// end took. The event is looked for first in the session `near`.
    fn reported(
        &mut self,
        family: Family,
        about: Uuid,
        near: Option<SessionId>,
        change: impl FnOnce(&mut Durations),
    ) {
        let home = self.home(about, near);
        match family {
            Family::Request => {
                change(&mut self.request_durations);
                if let Some((session, point)) = home
                    && let Some(track) = self.sessions.get_mut(&session)
                {
                    track.retime(point, &self.request_durations);
                }
            }
            Family::Call => {
                let pair = home.and_then(|(session, end)| {
                    let track = self.sessions.get(&session)?;
                    track.pairs.get(&end).map(|call| (session, end, *call))
                });
                if let Some((session, end, call)) = pair
                    && let Some(track) = self.sessions.get_mut(&session)
                {
                    track.count_pair(end, call, &self.call_durations, false);
                }
                change(&mut self.call_durations);
                if let Some((session, end, call)) = pair
                    && let Some(track) = self.sessions.get_mut(&session)
                {
                    track.count_pair(end, call, &self.call_durations, true);
                }
            }
        }
    }

    /// Takes back what the event of an id gave, where the projection holds it, looking for it
    /// first in the session `near`, and there under the agent `by`.
    fn take_back(&mut self, id: Uuid, near: Option<SessionId>, by: Option<AgentId>) {
        let Some((session, point)) = self.home(id, near) else {
            return;
        };
        let about = self
            .sessions
            .get_mut(&session)
            .and_then(|track| track.abouts.remove(&id));
        if let Some((family, about)) = about {
            self.reported(family, about, Some(session), |durations| {
                unreport(durations, about, id);
            });
        }
        let Some(track) = self.sessions.get_mut(&session) else {
            return;
        };
        track.homes.remove(&id);
        let at = point.0;
        let call = track.calls.get(&point).map(|call| call.harness_id.clone());
        let end = track.ends.get(&point).map(|end| end.harness_id.clone());
        let is_end = end.is_some();
        if let Some(id) = end.or(call) {
            let again = track.unpair(point, id.as_ref(), is_end, &self.call_durations);
            if let Some(call) = track.remove_call(point) {
                unname(&mut self.named, call.agent, session);
                track.use_tool((call.agent, call.tool, call.class), |used| {
                    used.calls = used.calls.saturating_sub(1);
                });
            }
            track.remove_end(point);
            track.pair(again, &self.call_durations);
        }
        if let Some(request) = track.requests.remove(&point) {
            track.resumed.remove(&point);
            unname(&mut self.named, request.agent, session);
            track.spend(request.agent, |spent| {
                spent.model = spent.model.saturating_sub(millis(request.model));
            });
        }
        if let Some(agent) = track.events.agent_of(point, by) {
            track.events.remove(agent, point);
            track.remove_report(agent, id);
            track.retime_after(agent, at, &self.request_durations);
        } else if let Some(worker) = track.worker_of(point, by) {
            track.change_worker(worker, &self.request_durations, |worker| {
                worker.starts.remove(&point);
                worker.ends.remove(&point);
            });
            unname(&mut self.named, Some(worker), session);
        }
        if track.events.is_empty() && track.workers.is_empty() {
            self.sessions.remove(&session);
        }
    }

    /// Forgets the sessions of a group that folded, with every event that they hold and every
    /// report of a duration that they name. A report of a forgotten session about an event of a
    /// session that stands is taken back from it as the report would be.
    fn forget_sessions(&mut self, sessions: &BTreeSet<SessionId>) {
        let gone: Vec<(SessionId, Track)> = sessions
            .iter()
            .filter_map(|session| Some((*session, self.sessions.remove(session)?)))
            .collect();
        for (session, track) in &gone {
            let agents = track.requests.values().map(|request| request.agent);
            let workers = (track.workers.iter()).flat_map(|(agent, worker)| {
                let events = worker.starts.len() + worker.ends.len();
                core::iter::repeat_n(Some(*agent), events)
            });
            let calls = track.calls.values().map(|call| call.agent);
            for agent in agents.chain(calls).chain(workers) {
                unname(&mut self.named, agent, *session);
            }
        }
        for (_, track) in &gone {
            for (id, (family, about)) in &track.abouts {
                let (id, about) = (*id, *about);
                if gone
                    .iter()
                    .any(|(_, track)| track.homes.contains_key(&about))
                {
                    let durations = match family {
                        Family::Request => &mut self.request_durations,
                        Family::Call => &mut self.call_durations,
                    };
                    unreport(durations, about, id);
                } else {
                    self.reported(*family, about, None, |durations| {
                        unreport(durations, about, id);
                    });
                }
            }
        }
    }

    /// How much the projection holds: the sessions, the events by their id, and the reports of a
    /// duration with the events that they are about.
    pub fn kept(&self) -> Kept {
        Kept {
            sessions: self.sessions.len(),
            events: self.sessions.values().map(|track| track.homes.len()).sum(),
            reports: self.request_durations.len() + self.call_durations.len(),
        }
    }
}

/// The session in which a harness reported a worker, of the start or of the end of one.
fn worker_session(data: &Data) -> Option<SessionId> {
    let worker = match data {
        Data::AgentStarted(started) => started.worker.as_ref(),
        Data::AgentFinished(finished) => finished.worker.as_ref(),
        _ => None,
    };
    worker.map(|worker| worker.session)
}

/// Takes the report of an id about an event out of the reported durations.
fn unreport(durations: &mut Durations, about: Uuid, id: Uuid) {
    if let Some(reports) = durations.get_mut(&about) {
        reports.retain(|key, _| key.3 != id);
        if reports.is_empty() {
            durations.remove(&about);
        }
    }
}

/// The family of the event that a report of a duration is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    /// A model request: its model time.
    Request,
    /// The end of a tool call: the time of the call.
    Call,
}

impl Parted for Time {
    /// Forgets the sessions of the group, with the events of each by their id and the reports in
    /// them.
    fn forget(&mut self, group: &Group) {
        self.forget_sessions(&group.sessions);
    }

    /// Whether it holds a session. It keeps nothing by a run, an agent or a harness id of its own:
    /// the time of an agent lives in its sessions, and the sessions that name an agent go with
    /// them.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Session(session) => self.sessions.contains_key(session),
            _ => false,
        }
    }
}

impl Projection for Time {
    fn name(&self) -> &'static str {
        "time"
    }

    fn version(&self) -> u32 {
        4
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let id = stored.event.id();
        if let Some(session) = event.session {
            self.take_report(event, id, session);
            self.take(event, id, session);
        } else {
            self.take_worker(event, id);
        }
    }

    fn replace(&mut self, stored: &Stored) -> bool {
        let (near, by) = match &stored.event {
            ReadEvent::Read(event) => (
                event.session.or_else(|| worker_session(&event.data)),
                event.agent,
            ),
            ReadEvent::Unread(unread) => (unread.session(), unread.agent()),
        };
        self.take_back(stored.event.id(), near, by);
        self.apply(stored);
        true
    }

    fn reset(&mut self) {
        self.sessions.clear();
        self.named.clear();
        self.request_durations.clear();
        self.call_durations.clear();
    }
}

// The tracks of sessions that a reading of the time of an agent, or of what it used, visits,
// counted for the tests alone, which hold that such a reading of one agent visits the sessions in
// which its events may count and no other.
#[cfg(test)]
thread_local! {
    static VISITED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };

    // The pairs of a call and an end made, counted for the tests alone, which hold that a late call
    // makes its own and no other.
    static PAIRED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };

    // The requests of workers taken up again that an event looked at, counted for the tests alone,
    // which hold that a late event looks at the first of them after it and not at every later one.
    static LOOKED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// Counts a request looked at, for the tests.
#[cfg(test)]
fn looked() {
    LOOKED.with(|looked| looked.set(looked.get() + 1));
}

/// Counts nothing outside the tests.
#[cfg(not(test))]
fn looked() {}

/// The requests that the projections of this thread looked at since the last call, for the tests.
#[cfg(test)]
fn requests_looked_at() -> u64 {
    LOOKED.with(|looked| looked.replace(0))
}

/// Counts a pair made, for the tests.
#[cfg(test)]
fn paired() {
    PAIRED.with(|paired| paired.set(paired.get() + 1));
}

/// Counts nothing outside the tests.
#[cfg(not(test))]
fn paired() {}

/// The pairs that the projections of this thread made since the last call, for the tests.
#[cfg(test)]
fn pairs_made() -> u64 {
    PAIRED.with(|paired| paired.replace(0))
}

/// Counts a track visited, for the tests.
#[cfg(test)]
fn visited() {
    VISITED.with(|visited| visited.set(visited.get() + 1));
}

/// Counts nothing outside the tests.
#[cfg(not(test))]
fn visited() {}

/// The tracks that the readings of this thread visited since the last call, for the tests.
#[cfg(test)]
fn tracks_visited() -> u64 {
    VISITED.with(|visited| visited.replace(0))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::sync::atomic::{AtomicU64, Ordering};

    use hive_core::actor::Actor;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::cost::{Billing, TokenCounts};
    use hive_core::event::{
        EventFields, EventId, KindName, ReportKey, Source, agent, run, session, turn,
    };
    use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, TurnId, WorkspaceId};
    use hive_core::name::HarnessName;
    use hive_core::placement::DialSetting;
    use hive_core::spine::{AgentOutcome, EndCause, Hosting, RunOutcome, Shape, Trigger};

    use super::*;
    use crate::contract::suite::check_order_of_arrival;
    use crate::contract::{
        Entry, MemoryStore, Position, Reader as _, Scope, Store, StoreId, Writer, catch_up, rebuild,
    };
    use crate::projections::tree::Tree;

    /// A time of a test: a number of seconds after its start.
    pub(super) fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        start.checked_add(seconds(second)).expect("a time")
    }

    /// A number of seconds.
    pub(super) fn seconds(count: u64) -> Duration {
        Duration::from_millis(count * 1000).expect("a duration")
    }

    /// Ten bytes for a made id: a byte for the type, and the number of the thing.
    fn random(of: u8, number: u16) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1..3].copy_from_slice(&number.to_be_bytes());
        random
    }

    pub(super) fn run_id(number: u16) -> RunId {
        RunId::new(time(0), random(1, number))
    }

    pub(super) fn agent_id(number: u16) -> AgentId {
        AgentId::new(time(0), random(2, number))
    }

    pub(super) fn session_id(number: u16) -> SessionId {
        SessionId::new(time(0), random(3, number))
    }

    /// The name of a tool, or the id of a call that a harness gave.
    pub(super) fn external(text: &str) -> ExternalId {
        ExternalId::from_reported(text).expect("an id of the test")
    }

    /// The id of the event at a point.
    fn event_id(point: Point) -> EventId {
        point.1.to_string().parse().expect("the id of an event")
    }

    /// Where an event of a session sits: its run, the agent of its envelope and its session.
    #[derive(Clone, Copy, Debug)]
    pub(super) struct Place {
        pub(super) run: RunId,
        pub(super) agent: AgentId,
        pub(super) session: SessionId,
    }

    /// A new store in memory with an id of its own.
    fn store() -> MemoryStore {
        static SEED: AtomicU64 = AtomicU64::new(0);
        let clock = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
        MemoryStore::new(StoreId::new(
            draw(&clock, &entropy).expect("a seeded source never fails"),
        ))
    }

    /// The projection of time and the tree, rebuilt from the events of a log in its order.
    pub(super) fn rebuilt(texts: &[String]) -> (Time, Tree) {
        let mut store = store();
        store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let reader = store.reader();
        let (mut time, mut tree) = (Time::default(), Tree::default());
        rebuild(&mut time, &reader).expect("the store in memory reads");
        rebuild(&mut tree, &reader).expect("the store in memory reads");
        (time, tree)
    }

    /// The texts of the events of a test, as `hive-core` writes them, each at a number of seconds
    /// after the start of the test.
    pub(super) struct Log {
        node: NodeId,
        person: PersonId,
        project: ProjectId,
        made: u16,
        pub(super) texts: Vec<String>,
    }

    impl Log {
        pub(super) fn new() -> Self {
            Self {
                node: NodeId::new(time(0), random(4, 1)),
                person: PersonId::new(time(0), random(5, 1)),
                project: ProjectId::new(time(0), random(6, 1)),
                made: 0,
                texts: Vec::new(),
            }
        }

        /// Writes an event under the id that its kind asks for: derived from its key where it
        /// states an id of its harness, derived from what it is about where it is a report, and
        /// made otherwise. It gives the point of the event.
        fn push(
            &mut self,
            second: u64,
            tree: (RunId, Option<AgentId>, Option<SessionId>),
            source: Source,
            data: Data,
        ) -> Point {
            self.made += 1;
            let at = time(second);
            let in_turn = data.name().starts_with("tool.") || data.name().starts_with("turn.");
            let turn = (in_turn && tree.2.is_some()).then(|| TurnId::new(time(0), random(7, 1)));
            // A run starts by a person, and a person stops one: only the close has no actor.
            let by_person = match &data {
                Data::RunStarted(_) => true,
                Data::RunEnded(ended) => ended.outcome != RunOutcome::Closed,
                _ => false,
            };
            let actor = by_person.then_some(Actor::Person {
                person: self.person,
            });
            let mut fields = EventFields {
                id: EventId::new(at, random(9, self.made)),
                at,
                node: self.node,
                source: source.clone(),
                run: Some(tree.0),
                agent: tree.1,
                session: tree.2,
                turn,
                actor,
                data,
            };
            if let Some(key) = fields.key() {
                fields.id = EventId::derived(&key);
            }
            if let Some(about) = fields.data.about() {
                fields.id = EventId::reported(&ReportKey {
                    about,
                    kind: KindName::try_from(fields.data.name().to_owned()).expect("a kind"),
                    source,
                });
            }
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
            (at, Uuid::from_bytes(*event.id.as_bytes()))
        }

        /// Writes the event written last again, in a version that this build does not read.
        pub(super) fn unread(&mut self) {
            let text = self.texts.pop().expect("an event");
            self.texts
                .push(text.replacen("\"version\":1", "\"version\":9", 1));
        }

        pub(super) fn run(&mut self, second: u64, run: RunId) {
            let data = run::Started {
                project: self.project,
                name: "one".parse().expect("a name"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: self.person,
            };
            self.push(second, (run, None, None), Source::Hive, data.into());
        }

        pub(super) fn agent(
            &mut self,
            second: u64,
            (run, agent): (RunId, AgentId),
            parent: Option<AgentId>,
            name: &str,
            hosting: Hosting,
        ) {
            let data = agent::Started {
                parent,
                step: None,
                template: None,
                name: name.parse().expect("a name"),
                role: None,
                hosting,
                brief: None,
                worker: None,
            };
            self.push(second, (run, Some(agent), None), Source::Hive, data.into());
        }

        /// The start of a worker that a harness reported in the session of a place under an id, by
        /// a source, with the agent of the place as its parent. It gives the place of the worker.
        pub(super) fn worker(
            &mut self,
            (second, source): (u64, Source),
            of: Place,
            id: &str,
        ) -> Place {
            let worker = agent::Worker {
                session: of.session,
                harness_id: external(id),
            };
            let agent = AgentId::worker(of.session, &worker.harness_id);
            let data = agent::Started {
                parent: Some(of.agent),
                step: None,
                template: None,
                name: "explore".parse().expect("a name"),
                role: None,
                hosting: Hosting::InSession,
                brief: None,
                worker: Some(worker),
            };
            self.push(second, (of.run, Some(agent), None), source, data.into());
            Place { agent, ..of }
        }

        /// The end of the worker of a place that a harness reported under an id, by a source.
        pub(super) fn worker_ended(
            &mut self,
            (second, source): (u64, Source),
            of: Place,
            id: &str,
        ) {
            let worker = agent::Worker {
                session: of.session,
                harness_id: external(id),
            };
            let data = agent::Finished::of(AgentOutcome::Done, Some(worker));
            self.push(second, (of.run, Some(of.agent), None), source, data.into());
        }

        pub(super) fn finished(&mut self, second: u64, (run, agent): (RunId, AgentId)) {
            let data = agent::Finished::of(AgentOutcome::Done, None);
            self.push(second, (run, Some(agent), None), Source::Hive, data.into());
        }

        /// The start of the session of a place, for the agent of the place.
        pub(super) fn session(&mut self, second: u64, place: Place) {
            let data = session::Started {
                harness: "claude-code".parse::<HarnessName>().expect("a name"),
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: None,
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, Source::Hive, data.into());
        }

        pub(super) fn ended(&mut self, second: u64, place: Place) {
            let data = session::Ended {
                cause: EndCause::Closed {},
                harness_id: None,
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, Source::Hive, data.into());
        }

        /// The start of a turn: an event of the session that says nothing of time.
        pub(super) fn turn(&mut self, second: u64, place: Place) -> Point {
            let data = turn::Started { harness_id: None };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, Source::Hook, data.into())
        }

        pub(super) fn request(&mut self, second: u64, place: Place) -> Point {
            self.request_by((second, Source::Hook), place)
        }

        /// A request that a source wrote.
        pub(super) fn request_by(
            &mut self,
            (second, source): (u64, Source),
            place: Place,
        ) -> Point {
            let data = model_request::Completed {
                harness_id: None,
                model: DialSetting::from_reported("model-a").expect("a model"),
                tokens: TokenCounts::ZERO,
                billing: Billing::NONE,
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, source, data.into())
        }

        /// A report by a source that the request at a point took a number of seconds.
        pub(super) fn request_took(
            &mut self,
            (second, source): (u64, Source),
            place: Place,
            about: Point,
            took: u64,
        ) -> Point {
            let data = model_request::Reported {
                about: event_id(about),
                on: model_request::ReportOn::Completed {
                    asked: None,
                    effort: None,
                    first_token: None,
                    duration: Some(seconds(took)),
                    thinking: None,
                    harness_cost: None,
                },
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, source, data.into())
        }

        pub(super) fn called(
            &mut self,
            second: u64,
            place: Place,
            (harness_id, tool): (Option<&str>, &str),
            class: Option<ToolClass>,
        ) -> Point {
            let data = tool::Called {
                harness_id: harness_id.map(external),
                tool: external(tool),
                class,
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, Source::Hook, data.into())
        }

        pub(super) fn call_ended(
            &mut self,
            second: u64,
            place: Place,
            (harness_id, tool): (Option<&str>, &str),
            outcome: ToolOutcome,
        ) -> Point {
            let data = tool::Finished {
                harness_id: harness_id.map(external),
                tool: external(tool),
                outcome,
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, Source::Hook, data.into())
        }

        /// A report by telemetry that the call of the end at a point took a number of seconds.
        pub(super) fn call_took(
            &mut self,
            second: u64,
            place: Place,
            about: Point,
            took: u64,
        ) -> Point {
            let data = tool::Reported {
                about: event_id(about),
                on: tool::ReportOn::Finished {
                    result_size: None,
                    duration: Some(seconds(took)),
                },
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, Source::Telemetry, data.into())
        }

        /// A report by telemetry of the size of the result alone, of the call of the end at a point.
        pub(super) fn call_gave(&mut self, second: u64, place: Place, about: Point) -> Point {
            let data = tool::Reported {
                about: event_id(about),
                on: tool::ReportOn::Finished {
                    result_size: Some(hive_core::cost::Count::new(40).expect("a size")),
                    duration: None,
                },
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, Source::Telemetry, data.into())
        }

        /// The end of a run with `outcome`: `closed` as the ingest writes it for a run that it
        /// opened.
        pub(super) fn run_ended(&mut self, second: u64, run: RunId, outcome: RunOutcome) {
            let data = run::Ended { outcome };
            self.push(second, (run, None, None), Source::Hive, data.into());
        }

        /// A session started by hand that states the id of its harness, with the run and the
        /// agent that the ingest opens around it, under the ids derived from it. It gives the
        /// place of the session and the point of its start.
        pub(super) fn by_hand(&mut self, second: u64, harness_id: &str) -> (Place, Point) {
            let harness: HarnessName = "claude-code".parse().expect("a name");
            let id = external(harness_id);
            let session = SessionId::derived(&harness, None, &id);
            let (run, agent) = (RunId::derived(session), AgentId::derived(session));
            self.run(second, run);
            self.agent(second, (run, agent), None, "root", Hosting::OwnSession);
            let data = session::Started {
                harness,
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: Some(id),
            };
            let tree = (run, Some(agent), Some(session));
            let start = self.push(second, tree, Source::Hook, data.into());
            (
                Place {
                    run,
                    agent,
                    session,
                },
                start,
            )
        }

        /// The report of the hook that the session of a place, whose start is at a point,
        /// resumed the earlier session whose harness states an id.
        pub(super) fn resumes(&mut self, second: u64, place: Place, start: Point, earlier: &str) {
            let data = session::Reported {
                about: event_id(start),
                on: session::ReportOn::Started {
                    model: None,
                    effort: None,
                    account: None,
                    derived_from: Some(vec![session::Derivation {
                        how: session::DerivedHow::Resumed,
                        session: external(earlier),
                    }]),
                },
            };
            let tree = (place.run, Some(place.agent), Some(place.session));
            self.push(second, tree, Source::Hook, data.into());
        }
    }

    /// A place of the run of these tests, in a session of the number given.
    fn place(session: u16) -> Place {
        Place {
            run: run_id(1),
            agent: agent_id(1),
            session: session_id(session),
        }
    }

    /// The model time of each request of a session, by its point.
    fn model_times(time: &Time, session: SessionId) -> BTreeMap<Point, Duration> {
        time.track(session)
            .expect("the session has events")
            .requests
            .iter()
            .map(|(point, request)| (*point, request.model))
            .collect()
    }

    #[test]
    fn the_time_projection_is_the_same_whatever_the_order_of_arrival() {
        let mut log = Log::new();
        let (one, two) = (place(1), place(2));
        log.session(0, one);
        log.turn(1, one);
        // A request that two sources timed, of which the first outranks the second, and a request
        // at the same time, which the first is no event before.
        let timed = log.request(4, one);
        log.request_took((5, Source::Telemetry), one, timed, 2);
        log.request_took((5, Source::TranscriptImport), one, timed, 9);
        log.request(4, one);
        // Calls of one tool with and without ids, and their ends: one written early and timed by
        // a source, one at the time of its call that failed, and one refused.
        log.called(4, one, (Some("a"), "Read"), Some(ToolClass::Read));
        let early = log.call_ended(30, one, (Some("a"), "Read"), ToolOutcome::Ok);
        log.call_took(31, one, early, 3);
        log.called(6, one, (None, "Read"), Some(ToolClass::Read));
        log.called(6, one, (Some("b"), "Read"), None);
        log.call_ended(6, one, (None, "Read"), ToolOutcome::Failed);
        log.call_ended(8, one, (Some("b"), "Read"), ToolOutcome::Refused);
        log.request(10, one);
        // An event that this build does not read, and a call that never ends.
        log.turn(11, one);
        log.unread();
        log.request(12, one);
        log.called(13, one, (None, "Bash"), Some(ToolClass::Execute));
        // A second session, with an end whose call never came and a report whose request never
        // came.
        log.request(2, two);
        log.call_ended(3, two, (None, "Write"), ToolOutcome::Ok);
        let never = (
            time(1),
            Uuid::from_bytes(*RunId::new(time(1), random(10, 1)).as_bytes()),
        );
        log.request_took((4, Source::Telemetry), two, never, 5);
        log.request(9, two);
        check_order_of_arrival(store, Time::default, Time::clone, &log.texts);
        let (time, _) = rebuilt(&log.texts);
        assert_eq!(
            model_times(&time, one.session).get(&timed),
            Some(&seconds(2)),
            "the duration of the telemetry stands over that of the transcript import, by the order of the sources: reported in crates/hive-store/src/projections/time/mod.rs"
        );
    }

    #[test]
    fn a_request_without_a_reported_duration_takes_the_time_since_the_event_before_it() {
        let mut log = Log::new();
        let (one, two) = (place(1), place(2));
        log.session(0, one);
        log.turn(2, one);
        // A call stamped at the time of the request, as a harness writes it, is no event before
        // the request: the request takes the time since the turn.
        let first = log.request(5, one);
        log.called(5, one, (None, "Read"), Some(ToolClass::Read));
        // Two requests at one time take the time since the call, and not since each other.
        let second = log.request(9, one);
        let third = log.request(9, one);
        // A request that a source timed takes that time.
        let timed = log.request(12, one);
        log.request_took((13, Source::Telemetry), one, timed, 1);
        // The first event of a session has no event before it.
        let alone = log.request(3, two);
        let (time, _) = rebuilt(&log.texts);
        assert_eq!(
            model_times(&time, one.session),
            BTreeMap::from([
                (first, seconds(3)),
                (second, seconds(4)),
                (third, seconds(4)),
                (timed, seconds(1)),
            ]),
            "a request takes its reported duration, else the time since the latest event of its agent stamped strictly before it: Track::retime in crates/hive-store/src/projections/time/mod.rs"
        );
        assert_eq!(
            model_times(&time, two.session),
            BTreeMap::from([(alone, Duration::ZERO)]),
            "a request with no event of its agent before it takes no model time"
        );
    }

    /// The projection of a log whose events come one at a time, in the order of its texts.
    fn followed(texts: &[String]) -> Time {
        let mut follower = Time::default();
        let mut store = store();
        let mut reached: Option<Position> = None;
        for text in texts {
            store
                .append(vec![text.clone()])
                .expect("the store in memory appends");
            reached = catch_up(&mut follower, &store.reader(), reached.as_ref())
                .expect("the store in memory reads");
        }
        follower
    }

    /// The model time of the request at each of these points of a session.
    fn model_of<const N: usize>(time: &Time, session: SessionId, of: [Point; N]) -> [Duration; N] {
        let times = model_times(time, session);
        of.map(|point| times[&point])
    }

    #[test]
    fn a_request_takes_the_time_since_the_event_of_its_own_agent() {
        let mut log = Log::new();
        let one = place(1);
        let two = Place {
            agent: agent_id(2),
            ..one
        };
        log.session(0, one);
        log.turn(1, one);
        log.called(2, two, (Some("a"), "Read"), Some(ToolClass::Read));
        log.call_ended(3, two, (Some("a"), "Read"), ToolOutcome::Ok);
        // Each asked its model while the other went on, and the events of the two lie between
        // each other.
        let of_two = log.request(50, two);
        let of_one = log.request(51, one);
        let then_two = log.request(90, two);
        // One that a source timed takes that time, whatever its agent did before it.
        let timed = log.request(95, one);
        log.request_took((96, Source::Telemetry), one, timed, 7);
        let (time, _) = rebuilt(&log.texts);
        assert_eq!(
            model_of(&time, one.session, [of_two, of_one, then_two, timed]),
            [47, 50, 40, 7].map(seconds),
            "a request takes the time since the latest event of its own agent, and not since that of another agent of the session: Track::retime in crates/hive-store/src/projections/time/mod.rs"
        );
        let events = &time.track(one.session).expect("a track").events;
        assert_eq!(
            events.range((of_two.0, Uuid::nil())..).collect::<Vec<_>>()[..3],
            [&of_two, &of_one, &then_two],
            "the events of a session read in the order of their time, whatever their agents"
        );
        check_order_of_arrival(store, Time::default, Time::clone, &log.texts);
    }

    #[test]
    fn an_event_that_comes_late_moves_the_requests_of_its_own_agent_alone() {
        let mut log = Log::new();
        let one = place(1);
        let two = Place {
            agent: agent_id(2),
            ..one
        };
        log.session(0, one);
        log.turn(1, two);
        let of_one = log.request(20, one);
        let of_two = log.request(21, two);
        let same_time = log.request(21, two);
        let later = log.request(30, two);
        let all = [of_one, of_two, same_time, later];
        assert_eq!(
            model_of(&followed(&log.texts), one.session, all),
            [20, 20, 20, 9].map(seconds),
            "before the late event"
        );
        assert_eq!(
            (followed(&log.texts).track(one.session)).and_then(|track| track.events.last()),
            Some(&later),
            "the latest event of a session is the latest of all its agents, and not of the first: Points::last in crates/hive-store/src/projections/time/mod.rs"
        );
        // The end of a call of the second agent comes after what follows it.
        log.call_ended(15, two, (None, "Read"), ToolOutcome::Ok);
        let follower = followed(&log.texts);
        assert_eq!(
            model_of(&follower, one.session, all),
            [20, 6, 6, 9].map(seconds),
            "the late event moves each request of its agent at the next time of that agent, and none of the other: Track::retime_after in crates/hive-store/src/projections/time/mod.rs"
        );
        // And the same events with those of the one agent behind all of the other's, as where an
        // import reads the file of each after the other.
        let mut by_agent = log.texts.clone();
        let of_one = by_agent.remove(2);
        by_agent.push(of_one);
        assert_eq!(followed(&by_agent), follower, "whatever came first");
    }

    #[test]
    fn the_first_request_of_a_worker_takes_the_time_since_its_start() {
        let mut log = Log::new();
        let one = place(1);
        log.session(0, one);
        log.called(4, one, (Some("a"), "Agent"), None);
        let worker = log.worker((5, Source::Hook), one, "w");
        log.turn(9, one);
        let first = log.request(12, worker);
        let (time, _) = rebuilt(&log.texts);
        assert_eq!(
            model_of(&time, one.session, [first]),
            [seconds(7)],
            "the start of a worker names its session in its data, and is an event of the worker there: Time::take_worker in crates/hive-store/src/projections/time/mod.rs"
        );
        // Where the start comes after the request, as one that a hook sends late.
        let start = log.texts.remove(2);
        assert_eq!(
            model_of(&followed(&log.texts), one.session, [first]),
            [Duration::ZERO],
            "a request before which nothing is known of its agent takes no time"
        );
        log.texts.push(start);
        assert_eq!(followed(&log.texts), time);
        check_order_of_arrival(store, Time::default, Time::clone, &log.texts);
    }

    /// A run that was only imported holds the requests of each agent, and the start and the end of
    /// each worker, and no call of a tool.
    #[test]
    fn a_parent_in_an_import_does_not_count_its_wait_for_its_worker() {
        let import = |second: u64| (second, Source::TranscriptImport);
        let mut log = Log::new();
        let one = place(1);
        log.session(0, one);
        log.turn(1, one);
        let asked = log.request(5, one);
        let first = log.worker(import(5), one, "first");
        let second = log.worker(import(5), one, "second");
        let of_first = log.request(30, first);
        let of_second = log.request(200, second);
        log.worker_ended(import(31), first, "first");
        log.worker_ended(import(201), second, "second");
        let after = log.request(210, one);
        let (time, tree) = rebuilt(&log.texts);
        assert_eq!(
            model_of(&time, one.session, [asked, of_first, of_second, after]),
            [4, 25, 195, 9].map(seconds),
            "the end of a worker that an import wrote stands at the result that its parent waited for: Worker::moments in crates/hive-store/src/projections/time/mod.rs"
        );
        assert!(
            tree.agent(first.agent).is_some(),
            "the worker is of the tree"
        );
        check_order_of_arrival(store, Time::default, Time::clone, &log.texts);
    }

    #[test]
    fn the_stop_of_a_worker_that_a_hook_saw_cuts_no_request_of_its_parent() {
        let mut log = Log::new();
        let one = place(1);
        log.session(0, one);
        // The worker runs in the background, so its parent goes on and waits for nothing.
        let worker = log.worker((2, Source::Hook), one, "w");
        log.turn(3, one);
        log.worker_ended((40, Source::Hook), worker, "w");
        let after = log.request(43, one);
        let (time, _) = rebuilt(&log.texts);
        assert_eq!(
            model_of(&time, one.session, [after]),
            [seconds(40)],
            "a stop that a hook saw is no event of the parent: Time::take_worker in crates/hive-store/src/projections/time/mod.rs"
        );
    }

    /// A worker that ended and is taken up again after a night, by hooks and in an import alike: the
    /// night is none of its model time.
    #[test]
    fn a_worker_that_is_taken_up_again_does_not_count_its_pause() {
        const NIGHT: u64 = 30_000;
        let one = place(1);
        for source in [Source::Hook, Source::TranscriptImport] {
            let mut log = Log::new();
            log.session(0, one);
            let worker = log.worker((2, source.clone()), one, "w");
            let first = log.request(5, worker);
            log.worker_ended((9, source.clone()), worker, "w");
            let again = log.request(NIGHT + 8, worker);
            let then = log.request(NIGHT + 10, worker);
            let all = [first, again, then];
            assert_eq!(
                model_of(&followed(&log.texts), one.session, all),
                [3, 0, 2].map(seconds),
                "{source:?}: the end of a worker is an event of the worker and ends its time, and where nothing says what woke it, its next request takes none: Track::pause in crates/hive-store/src/projections/time/mod.rs"
            );
            // The events of its parent come late: one of the evening, and the one that woke it.
            log.request(20, one);
            log.turn(NIGHT, one);
            let follower = followed(&log.texts);
            assert_eq!(
                model_of(&follower, one.session, all),
                [3, 8, 2].map(seconds),
                "{source:?}: the first request of a worker taken up again takes the time since the latest event of the session after its end: Track::retime_after in crates/hive-store/src/projections/time/mod.rs"
            );
            // Its second end comes under the id of the first, so the store holds the first alone, and
            // no event says that it paused once more.
            log.turn(2 * NIGHT, one);
            let later = log.request(2 * NIGHT + 8, worker);
            assert_eq!(
                model_of(&followed(&log.texts), one.session, [again, later]),
                [8, NIGHT - 2].map(seconds),
                "{source:?}: a later pause, which no event marks, counts, as docs/concepts/run.md says"
            );
            check_order_of_arrival(store, Time::default, Time::clone, &log.texts);
        }
    }

    /// What a drawn event is to the rule of the model time.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Drawn {
        /// An event of a turn, or a request.
        Own,
        /// The start of a worker.
        Start,
        /// The end of a worker, with whether an import wrote it.
        End(bool),
    }

    /// The model time of a request of an agent at a second, read from the events of its session by
    /// the words of the rule alone, each the number of its agent, its second and what it is. Agent 0
    /// is the parent of the others. With it, whether the agent had ended before the request.
    fn by_the_words(events: &[(usize, u64, Drawn)], of: usize, at: u64) -> (u64, bool) {
        let started = |worker: usize| events.iter().any(|e| (e.0, e.2) == (worker, Drawn::Start));
        let is_own = |(agent, _, what): (usize, u64, Drawn)| {
            agent == of || (of == 0 && what == Drawn::End(true) && started(agent))
        };
        let before = || events.iter().copied().filter(|event| event.1 < at);
        let Some(own) = before().filter(|e| is_own(*e)).map(|e| e.1).max() else {
            return (0, false);
        };
        let ended = before().any(|e| (e.0, e.1) == (of, own) && matches!(e.2, Drawn::End(_)));
        let from = if ended {
            before().map(|e| e.1).filter(|second| *second > own).max()
        } else {
            Some(own)
        };
        (from.map_or(0, |from| at - from), ended)
    }

    /// Whatever two workers and their parent do in one session, and in whatever order it comes and is
    /// taken back, each request takes what the words of the rule give it.
    #[test]
    fn drawn_workers_that_end_and_go_on_take_the_time_of_the_rule_in_any_order() {
        const ROUNDS: u64 = 300;
        let one = place(1);
        let (mut woken, mut silent) = (0, 0);
        for round in 0..ROUNDS {
            let mut state = round;
            let mut draw = |below: u64| {
                state = (state.wrapping_mul(6_364_136_223_846_793_005))
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) % below
            };
            let mut log = Log::new();
            let places = [one, worker_at(one, "w1"), worker_at(one, "w2")];
            let mut events: Vec<(usize, u64, Drawn)> = Vec::new();
            let mut requests: Vec<Option<Point>> = Vec::new();
            for (of, id) in [(1, "w1"), (2, "w2")] {
                let mut source =
                    || [Source::Hook, Source::TranscriptImport][draw(2) as usize].clone();
                let (starts, ends) = (source(), source());
                // One worker in eight has no start, and one in eight no end.
                if draw(8) > 0 {
                    let second = draw(6);
                    log.worker((second, starts), one, id);
                    events.push((of, second, Drawn::Start));
                }
                if draw(8) > 0 {
                    let second = 3 + draw(9);
                    let imported = ends == Source::TranscriptImport;
                    log.worker_ended((second, ends), places[of], id);
                    events.push((of, second, Drawn::End(imported)));
                }
            }
            requests.resize(events.len(), None);
            for _ in 0..10 {
                let (of, second) = (draw(3) as usize, draw(16));
                let asks = draw(3) > 0;
                requests.push(if asks {
                    Some(log.request(second, places[of]))
                } else {
                    log.turn(second, places[of]);
                    None
                });
                events.push((of, second, Drawn::Own));
            }
            // They come in an order of their own.
            for last in (1..events.len()).rev() {
                let other = draw(last as u64 + 1) as usize;
                events.swap(last, other);
                requests.swap(last, other);
                log.texts.swap(last, other);
            }
            let mut time = followed(&log.texts);
            while !events.is_empty() {
                for (event, request) in events.iter().zip(&requests) {
                    let Some(request) = request else { continue };
                    let (want, ended) = by_the_words(&events, event.0, event.1);
                    woken += u64::from(ended && want > 0);
                    silent += u64::from(ended && want == 0);
                    assert_eq!(
                        model_of(&time, one.session, [*request]),
                        [seconds(want)],
                        "round {round}, {event:?} of {events:?}: Track::pause and Track::retime_after in crates/hive-store/src/projections/time/mod.rs"
                    );
                }
                assert_eq!(time, rebuilt(&log.texts).0, "round {round}, {events:?}");
                time.take_back(id_of(&log.texts.remove(0)), None, None);
                events.remove(0);
                requests.remove(0);
            }
            assert_eq!(time, Time::default(), "round {round}");
        }
        assert!(
            woken > 100 && silent > 100,
            "the runs hold both: {woken} requests of a worker that something woke, {silent} of one that nothing did"
        );
    }

    /// A worker of a place, under the id that its harness gave it.
    fn worker_at(of: Place, id: &str) -> Place {
        let agent = AgentId::worker(of.session, &external(id));
        Place { agent, ..of }
    }

    /// The id of the event of a text.
    fn id_of(text: &str) -> Uuid {
        let event: serde_json::Value = serde_json::from_str(text).expect("an event is JSON");
        let id = event["id"].as_str().expect("an event has an id");
        id.parse().expect("the id of an event")
    }

    /// Where many workers of one session are taken up again, an event may have woken those of the
    /// first time after it alone, whatever comes and goes and in whatever order: a walk through every
    /// later one finds no other, and the projection is the one that a rebuild makes.
    #[test]
    fn an_event_wakes_no_worker_but_those_taken_up_again_first_after_it() {
        const ROUNDS: u64 = 100;
        const WORKERS: u64 = 8;
        const LAST: u64 = 24;
        let one = place(1);
        let (mut woken, mut later, mut side_by_side) = (0, 0, 0);
        for round in 0..ROUNDS {
            let mut state = round;
            let mut draw = |below: u64| {
                state = (state.wrapping_mul(6_364_136_223_846_793_005))
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) % below
            };
            let mut log = Log::new();
            for number in 0..WORKERS {
                let id = format!("w{number}");
                let source = [Source::Hook, Source::TranscriptImport][draw(2) as usize].clone();
                let start = draw(4);
                let worker = log.worker((start, source.clone()), one, &id);
                let end = start + 1 + draw(12);
                log.worker_ended((end, source), worker, &id);
                log.request(end + 1 + draw(LAST - end), worker);
            }
            for _ in 0..6 {
                let of = draw(WORKERS + 1);
                let of = if of == WORKERS {
                    one
                } else {
                    worker_at(one, &format!("w{of}"))
                };
                if draw(2) > 0 {
                    log.request(draw(LAST), of);
                } else {
                    log.turn(draw(LAST), of);
                }
            }
            for last in (1..log.texts.len()).rev() {
                log.texts.swap(last, draw(last as u64 + 1) as usize);
            }
            let mut time = followed(&log.texts);
            while !log.texts.is_empty() {
                assert_eq!(time, rebuilt(&log.texts).0, "round {round}");
                if let Some(track) = time.track(one.session) {
                    for second in 0..=LAST {
                        let at = self::time(second);
                        let after = || track.resumed.iter().filter(|(point, _)| point.0 > at);
                        let every: Vec<Point> = after()
                            .filter(|(_, resumed)| resumed.ended < at && resumed.woken <= Some(at))
                            .map(|(point, _)| *point)
                            .collect();
                        assert_eq!(
                            track.woken_by(at),
                            every,
                            "round {round}, second {second} of {:?}: Track::woken_by in crates/hive-store/src/projections/time/mod.rs",
                            track.resumed
                        );
                        woken += every.len();
                        later += after().count() - every.len();
                        side_by_side += usize::from(every.len() > 1);
                    }
                }
                time.take_back(id_of(&log.texts.remove(0)), None, None);
            }
            assert_eq!(time, Time::default(), "round {round}");
        }
        assert!(
            woken > 1000 && later > 1000 && side_by_side > 100,
            "the runs hold each: {woken} requests that an event may have woken, {later} later ones that it did not, {side_by_side} times more than one at once"
        );
    }

    /// The requests of workers taken up again that one late event looks at, as it comes and as it
    /// goes, in a session in which so many workers ended before it and were taken up again after it.
    fn looked_at_by_a_late_event(workers: u16) -> [u64; 2] {
        let one = place(1);
        let mut log = Log::new();
        log.session(0, one);
        for number in 0..workers {
            let id = format!("w{number}");
            let worker = log.worker((1, Source::Hook), one, &id);
            log.worker_ended((2, Source::Hook), worker, &id);
            log.request(10 + u64::from(number), worker);
        }
        let (mut time, mut store) = (Time::default(), store());
        store
            .append(log.texts.clone())
            .expect("the store in memory appends");
        let reached =
            catch_up(&mut time, &store.reader(), None).expect("the store in memory reads");
        let track = time.track(one.session).expect("the session has events");
        assert_eq!(
            track.resumed.len(),
            usize::from(workers),
            "all were taken up again"
        );
        log.turn(5, one);
        let late = log.texts.last().expect("the late event");
        store
            .append(vec![late.clone()])
            .expect("the store in memory appends");
        requests_looked_at();
        catch_up(&mut time, &store.reader(), reached.as_ref()).expect("the store in memory reads");
        let came = requests_looked_at();
        time.take_back(id_of(late), None, None);
        [came, requests_looked_at()]
    }

    /// What an event costs does not grow with the requests after it: it looks at the first of a worker
    /// taken up again, and at the one behind that to see that it stands at a later time.
    #[test]
    fn a_late_event_looks_at_no_more_requests_where_more_workers_were_taken_up_again() {
        for workers in [3, 30, 300] {
            assert_eq!(
                looked_at_by_a_late_event(workers),
                [2, 2],
                "{workers} workers: Track::woken_by in crates/hive-store/src/projections/time/mod.rs"
            );
        }
    }

    /// The start and the end of a worker that the import wrote, and then those of its hooks in
    /// their places, as the store holds the hook's where both came.
    #[test]
    fn a_start_and_an_end_that_come_again_are_taken_in_place_of_the_earlier() {
        let one = place(1);
        let written = |start: (u64, Source), end: (u64, Source)| {
            let mut log = Log::new();
            log.session(0, one);
            let worker = log.worker(start, one, "w");
            log.worker_ended(end, worker, "w");
            let (of_worker, of_parent) = (log.request(10, worker), log.request(30, one));
            (log, of_worker, of_parent)
        };
        let (imported, ..) = written(
            (3, Source::TranscriptImport),
            (20, Source::TranscriptImport),
        );
        let (hooked, of_worker, of_parent) = written((4, Source::Hook), (19, Source::Hook));
        let (want, _) = rebuilt(&hooked.texts);
        assert_eq!(
            model_of(&want, one.session, [of_worker, of_parent]),
            [6, 30].map(seconds)
        );
        let (mut time, _) = rebuilt(&imported.texts);
        assert_eq!(
            model_of(&time, one.session, [of_worker, of_parent]),
            [7, 10].map(seconds)
        );
        let mut again = store();
        (again.append(hooked.texts[1..3].to_vec())).expect("the store in memory appends");
        let page = (again.reader())
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("the store in memory reads");
        for entry in &page.entries {
            assert!(time.replace(entry.event().expect("an event")));
        }
        assert_eq!(
            time, want,
            "what the earlier start and end gave is taken back: Time::take_back in crates/hive-store/src/projections/time/mod.rs"
        );
        let kept = time.kept();
        assert_eq!((kept.sessions, kept.events), (1, 5));
        time.forget_sessions(&BTreeSet::from([one.session]));
        assert_eq!(time, Time::default(), "and goes with its session");
    }

    /// An event is found by its id alone where what comes in its place names neither its session nor
    /// its agent, and what is left is what the others give: the start of a session goes, and the
    /// workers reported in it stay.
    #[test]
    fn each_event_that_is_taken_back_leaves_what_the_others_give() {
        let mut log = Log::new();
        let one = place(1);
        log.session(0, one);
        let first = log.worker((2, Source::TranscriptImport), one, "first");
        let second = log.worker((3, Source::Hook), one, "second");
        log.worker_ended((9, Source::TranscriptImport), first, "first");
        log.turn(5, first);
        log.request(8, first);
        log.request(11, second);
        log.worker_ended((12, Source::Hook), second, "second");
        log.request(20, one);
        // Work that the import read, a call that took a time and one that was refused, ends whose calls
        // are not there, and a report whose end goes before it.
        log.request_by((21, Source::TranscriptImport), one);
        log.called(22, one, (Some("a"), "Read"), Some(ToolClass::Read));
        log.call_ended(23, one, (Some("a"), "Read"), ToolOutcome::Ok);
        log.called(24, one, (Some("b"), "Bash"), Some(ToolClass::Execute));
        log.call_ended(25, one, (Some("b"), "Bash"), ToolOutcome::Refused);
        log.call_ended(26, second, (Some("c"), "Read"), ToolOutcome::Ok);
        log.call_ended(27, first, (None, "Bash"), ToolOutcome::Failed);
        let end = log.call_ended(28, one, (Some("d"), "Read"), ToolOutcome::Failed);
        log.call_took(29, one, end, 2);
        let (mut time, _) = rebuilt(&log.texts);
        while !log.texts.is_empty() {
            let text = log.texts.remove(0);
            let gone: serde_json::Value = serde_json::from_str(&text).expect("an event is JSON");
            let id = gone["id"].as_str().and_then(|id| id.parse().ok());
            time.take_back(id.expect("the id of an event"), None, None);
            assert_eq!(
                time,
                rebuilt(&log.texts).0,
                "with {} left: Time::take_back in crates/hive-store/src/projections/time/mod.rs",
                log.texts.len()
            );
        }
        assert_eq!(time, Time::default());
    }

    /// The rows of version 3 hold nothing of whether the time of the tools is known, so a store that
    /// holds them has them written again.
    #[test]
    fn the_version_is_the_one_whose_rows_say_whether_the_tool_time_is_known() {
        assert_eq!(
            Time::default().version(),
            4,
            "a change of what the projection keeps or gives raises its version, and the number here with it: Projection::version in crates/hive-store/src/projections/time/mod.rs"
        );
    }

    #[test]
    fn an_end_takes_the_first_open_call_of_its_harness_id_else_of_its_tool() {
        let mut log = Log::new();
        let one = place(1);
        log.session(0, one);
        let (read, execute) = (Some(ToolClass::Read), Some(ToolClass::Execute));
        let first = log.called(1, one, (Some("a"), "Read"), read.clone());
        let second = log.called(2, one, (Some("b"), "Read"), read.clone());
        let third = log.called(3, one, (None, "Read"), read);
        let bash = log.called(4, one, (None, "Bash"), execute.clone());
        // The id of the second call, while the first call of the tool is open.
        let by_id = log.call_ended(5, one, (Some("b"), "Read"), ToolOutcome::Ok);
        // No id: the first open call of the tool, which has an id.
        let by_tool = log.call_ended(6, one, (None, "Read"), ToolOutcome::Ok);
        // An id that no call has: the first open call of the tool without an id.
        let no_id = log.call_ended(7, one, (Some("z"), "Read"), ToolOutcome::Ok);
        let bash_end = log.call_ended(8, one, (Some("q"), "Bash"), ToolOutcome::Ok);
        // An id that no call has, of a tool whose open call has an id of its own: no call.
        let other = log.called(9, one, (Some("c"), "Bash"), execute);
        let none = log.call_ended(10, one, (Some("d"), "Bash"), ToolOutcome::Ok);
        let (time, _) = rebuilt(&log.texts);
        let track = time.track(one.session).expect("the session has events");
        assert_eq!(
            track.pairs,
            BTreeMap::from([
                (by_id, second),
                (by_tool, first),
                (no_id, third),
                (bash_end, bash),
            ]),
            "an end takes the first open call of its harness id, else the first of its tool where either has no harness id: Track::open_call_for in crates/hive-store/src/projections/time/mod.rs"
        );
        assert!(
            !track.pairs.contains_key(&none),
            "an end whose id and tool fit no open call takes none"
        );
        assert_eq!(
            track
                .open_calls()
                .map(|(point, _)| *point)
                .collect::<Vec<_>>(),
            [other],
            "the call that no end took stays open"
        );
    }

    /// Where every call and end states a harness id, each end is paired once, in whatever order the
    /// events came: with the events of one moment, with the first behind the last, as hooks that the spool
    /// held come behind live ones, and with those of one agent after those of another. Where each late
    /// call paired every end after it again, the work grew with the square of the length. An end that
    /// comes again, as that of a hook after telemetry wrote it, is paired alone as well.
    #[test]
    fn a_late_call_or_end_pairs_alone_where_each_states_its_harness_id() {
        const CALLS: usize = 200;
        let one = place(1);
        let written = |apart: u64| {
            let mut log = Log::new();
            for n in 0..CALLS {
                let (id, at) = (format!("call-{n}"), 10 * apart * n as u64);
                let named = (Some(id.as_str()), "Read");
                log.called(at, one, named, Some(ToolClass::Read));
                log.call_ended(at + 25 * apart, one, named, ToolOutcome::Ok);
            }
            log.texts
        };
        let behind = |mut texts: Vec<String>| {
            texts.rotate_left(CALLS);
            texts
        };
        let by_agent = |texts: Vec<String>| {
            let of = |agent: usize| texts.chunks(2).skip(agent).step_by(4).flatten().cloned();
            (0..4).flat_map(of).collect::<Vec<String>>()
        };
        let ends_first = |texts: Vec<String>| {
            let of = |first: usize| texts.iter().skip(first).step_by(2).cloned();
            of(1).chain(of(0)).collect::<Vec<String>>()
        };
        let orders = [
            ("in their order", written(1), written(1)),
            ("of one moment", written(0), written(0)),
            ("the first behind the last", behind(written(1)), written(1)),
            (
                "one agent after the other",
                by_agent(written(1)),
                written(1),
            ),
            ("the ends first", ends_first(written(1)), written(1)),
        ];
        for (order, texts, in_time) in orders {
            let (want, _) = rebuilt(&in_time);
            pairs_made();
            let (time, _) = rebuilt(&texts);
            assert_eq!(
                pairs_made(),
                CALLS as u64,
                "{order}: each end is paired once: Track::moved in crates/hive-store/src/projections/time/mod.rs"
            );
            assert!(
                time == want,
                "{order}: the projection is that of the order of time"
            );
        }
        let (mut time, _) = rebuilt(&written(1));
        let mut again = store();
        (again.append(written(1)[1..2].to_vec())).expect("the store in memory appends");
        let page = (again.reader().read(&Scope::All, None, NonZeroUsize::MIN))
            .expect("the store in memory reads");
        let end = page.entries.first().and_then(Entry::event);
        pairs_made();
        assert!(time.replace(end.expect("the first end")));
        assert_eq!(pairs_made(), 1, "an end that comes again is paired alone");
        assert!(time == rebuilt(&written(1)).0, "and changes nothing");
    }

    /// Whatever calls and ends come and go, in whatever order, with an id that several state or with
    /// none, the pairs and what they sum to are those of the whole session paired anew in the order of
    /// its time.
    #[test]
    fn drawn_calls_and_ends_give_the_pairs_of_the_session_paired_anew() {
        const ROUNDS: u64 = 400;
        let durations = Durations::default();
        for round in 0..ROUNDS {
            let mut state = round;
            let mut draw = |below: u64| {
                state = (state.wrapping_mul(6_364_136_223_846_793_005))
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) % below
            };
            // One round in four has calls and ends with no id, and one in two has ids that come twice.
            let (unnamed, ids) = (round % 4 == 0, if round % 2 == 0 { 6 } else { 1_000 });
            let mut track = Track::default();
            for n in 0..60 {
                let known = track.calls.len() + track.ends.len();
                let is_end = draw(2) == 0;
                if known > 0 && draw(4) == 0 {
                    let mut points = track.calls.keys().chain(track.ends.keys());
                    let point = *points.nth(draw(known as u64) as usize).expect("a point");
                    let is_end = track.ends.contains_key(&point);
                    let id = match track.ends.get(&point) {
                        Some(end) => end.harness_id.clone(),
                        None => track.calls[&point].harness_id.clone(),
                    };
                    let again = track.unpair(point, id.as_ref(), is_end, &durations);
                    track.remove_call(point);
                    track.remove_end(point);
                    track.pair(again, &durations);
                } else {
                    let point = (
                        time(draw(12)),
                        Uuid::from_u128((u128::from(draw(1 << 30)) << 16) | n),
                    );
                    let named = !unnamed || draw(4) > 0;
                    let harness_id = named.then(|| external(&format!("call-{}", draw(ids))));
                    let tool = external(["Read", "Bash"][draw(2) as usize]);
                    let again = track.unpair(point, harness_id.as_ref(), is_end, &durations);
                    if is_end {
                        let outcome = [ToolOutcome::Ok, ToolOutcome::Failed][draw(2) as usize];
                        track.insert_end(
                            point,
                            End {
                                agent: None,
                                harness_id,
                                tool,
                                outcome,
                            },
                        );
                    } else {
                        let (agent, class) = (None, None);
                        track.insert_call(
                            point,
                            Call {
                                agent,
                                harness_id,
                                tool,
                                class,
                            },
                        );
                    }
                    track.pair(again, &durations);
                }
                let mut anew = track.clone();
                anew.unpair_from(Timestamp::MIN, &durations);
                anew.pair_from(Timestamp::MIN, &durations);
                assert_eq!(track, anew, "round {round}, step {n}");
            }
        }
    }

    #[test]
    fn an_event_that_the_build_does_not_read_is_no_event_before_a_request() {
        let mut log = Log::new();
        let one = place(1);
        log.session(0, one);
        log.turn(1, one);
        log.turn(4, one);
        log.unread();
        let request = log.request(6, one);
        let (time, _) = rebuilt(&log.texts);
        assert_eq!(
            model_times(&time, one.session),
            BTreeMap::from([(request, seconds(5))]),
            "the request takes the time since the turn at second 1, and not since the event at second 4, which this build does not read"
        );
    }

    #[test]
    fn an_end_written_early_is_the_same_as_an_event_that_comes_late() {
        // A harness writes the end of a call where the call started, stamped at the end: the
        // events of the time between, of its session and of another, come after it.
        let mut log = Log::new();
        let (one, two) = (place(1), place(2));
        log.session(0, one);
        log.session(0, two);
        let call = log.called(1, one, (None, "Bash"), Some(ToolClass::Execute));
        let end = log.call_ended(9, one, (None, "Bash"), ToolOutcome::Ok);
        let request = log.request(5, one);
        log.called(3, one, (None, "Bash"), Some(ToolClass::Execute));
        log.request(4, two);
        let in_order: Vec<String> = [0, 1, 2, 5, 6, 4, 3]
            .map(|index: usize| log.texts[index].clone())
            .to_vec();
        // A follower takes the events one at a time, in the order in which they were written.
        let follower = followed(&log.texts);
        let (in_time, _) = rebuilt(&in_order);
        assert_eq!(
            follower, in_time,
            "the projection of the events as they were written is the projection of the events in the order of their time"
        );
        let track = follower.track(one.session).expect("the session has events");
        assert_eq!(
            track.pairs,
            BTreeMap::from([(end, call)]),
            "the end written early takes the call before it, and the call at second 3 stays open"
        );
        assert_eq!(
            track.requests.get(&request).map(|request| request.model),
            Some(seconds(2)),
            "the request takes the time since the call at second 3, which came after it"
        );
    }
}
