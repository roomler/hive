//! The detectors of time: the whole tree idle while it waits for the person, a model kept awake
//! to poll, and workers waiting on one another.
//!
//! The states are the tree's (block B09), [`Tree::states`] of every session of the run, so a
//! stretch that a detector names is one that the cards showed. A finished turn of the coordinator
//! waits for the person, and a finished turn of a worker waits for nothing known. Every span ends
//! at the time of the facts at the latest ([`Facts::at`]): what a session does after it is not
//! read, and a state that still stands then counts up to it.
//!
//! [`Tree::states`]: hive_store::projections::tree::Tree::states

use std::collections::{BTreeMap, BTreeSet};

use hive_core::cost::{MAX_EXACT, Money};
use hive_core::event::Data;
use hive_core::finding::Topic;
use hive_core::id::{AgentId, ExternalId, SessionId};
use hive_core::spine::Session;
use hive_core::task::{TaskId, TaskStatus};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::tree::activity::{Idle, State, StateAt};
use uuid::Uuid;

use super::index::Point;
use super::{Detector, Facts};
use crate::findings::{Found, Measure, Number};

/// The idle time of a run in all at or above which it is a finding, in milliseconds.
pub const IDLE_AT_LEAST: u64 = 10 * 60 * 1000;

/// The shortest stretch that counts toward the idle time, in milliseconds: a shorter one is the
/// time it takes the person to read.
pub const STRETCH_AT_LEAST: u64 = 60 * 1000;

/// The requests in a row at least that a session makes only to poll.
pub const POLLS_AT_LEAST: usize = 10;

/// The pause before each of them at least, in milliseconds.
pub const POLL_PAUSE_AT_LEAST: u64 = 30 * 1000;

/// The output of each of them at most, in tokens.
pub const POLL_OUTPUT_AT_MOST: u64 = 200;

/// The time that tasks of workers stood blocked in all at or above which it is a finding, in
/// milliseconds.
pub const BLOCKED_AT_LEAST: u64 = 10 * 60 * 1000;

/// The kinds of the events that open a stretch of idle time, which `tree-idle` names: the end of a
/// turn, a needs-you item raised, and the end of a session.
pub const OPENERS: &[&str] = &["turn.ended", "needs_you.raised", "session.ended"];

/// The detectors of this module.
pub const ALL: &[&dyn Detector] = &[&TreeIdle, &KeptAwake, &WorkersWait];

/// One stretch in which no session of a run works and one waits for the person.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Stretch {
    /// Its start.
    pub since: Timestamp,
    /// Its length.
    pub lasted: Duration,
    /// The session that waits for the person at its start, the first by its id.
    pub waits: SessionId,
}

/// One session of the run, with whether its agent is a worker, one that an agent started.
pub(super) struct OfRun<'a> {
    /// The session.
    pub(super) session: &'a Session,
    /// Whether its agent is a worker.
    pub(super) worker: bool,
}

/// Every session of the run: of each agent of the run, in the order of the tree, each of its
/// generations.
pub(super) fn sessions_of<'a>(facts: &Facts<'a>) -> Vec<OfRun<'a>> {
    let tree = facts.tree;
    tree.agents(facts.run)
        .into_iter()
        .flat_map(|node| {
            let worker = node.agent.parent.is_some();
            tree.sessions(node.agent.id)
                .into_iter()
                .map(move |session| OfRun { session, worker })
        })
        .collect()
}

/// Whether a state is work: a turn that runs, a start, or a compaction.
fn works(state: State) -> bool {
    matches!(state, State::Running | State::Starting | State::Compacting)
}

/// Whether a state waits for the person: a question or a permission in a turn, or a turn of the
/// coordinator that finished.
fn waits_for_person(state: State) -> bool {
    matches!(state, State::Waiting | State::Idle(Idle::Person))
}

/// The time from one moment to another, in milliseconds, nothing where the second is not later.
pub(super) fn millis(from: Timestamp, to: Timestamp) -> u64 {
    to.since(from).map_or(0, Duration::as_millis)
}

/// A sum of milliseconds as a duration, the longest duration where it passes it.
pub(super) fn duration(millis: u64) -> Duration {
    Duration::from_millis(millis).unwrap_or_else(|_| {
        Timestamp::MAX
            .since(Timestamp::MIN)
            .unwrap_or(Duration::ZERO)
    })
}

/// A sum of micro-dollars as money, the largest amount where it passes it.
fn money(micros: u128) -> Money {
    let micros = u64::try_from(micros).map_or(MAX_EXACT, |micros| micros.min(MAX_EXACT));
    Money::from_micros(micros).unwrap_or(Money::ZERO)
}

/// A number of a count.
pub(super) fn count(name: &'static str, value: u64) -> Number {
    Number::new(name, Measure::Count(value))
}

/// A number of a span of time.
pub(super) fn span(name: &'static str, millis: u64) -> Number {
    Number::new(name, Measure::Duration(duration(millis)))
}

/// The one value of a set, where the set holds exactly one.
pub(super) fn sole<T: Copy + Ord>(of: impl IntoIterator<Item = T>) -> Option<T> {
    let set: BTreeSet<T> = of.into_iter().collect();
    match set.len() {
        1 => set.first().copied(),
        _ => None,
    }
}

/// The stretches of a run in which no session works (running, starting or compacting) and one
/// waits for the person (waiting, or idle for the person), up to the time of the facts, each of
/// [`STRETCH_AT_LEAST`] at least, that count as the tree idle for the person: those that work
/// follows, and of the rest, those in which a session waits on a question or a permission.
///
/// A stretch that ends as a session starts to work is time that the tree waited for the person
/// before work went on. A stretch that ends as the sessions end, or at the time of the facts, is
/// the time after the last answer, in which nothing waited, unless a session in it was `Waiting`:
/// a question or a permission that the person did not answer.
///
/// It merges the states of every session of the run and sweeps through their times (`sweep`):
/// at each time at which a state of a session changes, every session's state at that time
/// decides, so states of one instant count together, whatever the order of their events. A
/// stretch that still stands at the time of the facts ends there.
pub fn idle_stretches(facts: &Facts<'_>) -> Vec<Stretch> {
    let states: Vec<(SessionId, Vec<StateAt>)> = sessions_of(facts)
        .into_iter()
        .map(|of| {
            let id = of.session.id;
            (id, facts.tree.states(id, facts.activity))
        })
        .collect();
    sweep(&states, facts.at)
}

/// A stretch that the sweep has open.
struct Open {
    /// Its start.
    since: Timestamp,
    /// The session that waits for the person at its start, the first by its id.
    waits: SessionId,
    /// Whether a session in it waits on a question or a permission.
    asked: bool,
}

/// What the sessions are doing at one time of the sweep: the state of each, and how many of them
/// work, wait for the person, and wait on a question or a permission.
#[derive(Default)]
struct Now {
    /// The state of each session that has one.
    states: BTreeMap<SessionId, State>,
    /// The sessions that work.
    working: usize,
    /// The sessions that wait for the person.
    for_person: BTreeSet<SessionId>,
    /// The sessions that wait on a question or a permission.
    asked: usize,
}

impl Now {
    /// A session moves to a state.
    fn moves(&mut self, session: SessionId, state: State) {
        if let Some(before) = self.states.insert(session, state) {
            self.count(session, before, false);
        }
        self.count(session, state, true);
    }

    /// Counts a session in a state, or no longer.
    fn count(&mut self, session: SessionId, state: State, now: bool) {
        let by = |count: &mut usize| *count = if now { *count + 1 } else { *count - 1 };
        if works(state) {
            by(&mut self.working);
        }
        if state == State::Waiting {
            by(&mut self.asked);
        }
        if waits_for_person(state) {
            if now {
                self.for_person.insert(session);
            } else {
                self.for_person.remove(&session);
            }
        }
    }
}

/// The stretches of the states of sessions up to a time, by the rule of [`idle_stretches`].
///
/// It reads each change of state once, in the order of their times, and of the session and its own
/// order within one time, so the last state of a session at a time stands; and it keeps what the
/// sessions are doing as it goes ([`Now`]). So it is linear in the changes, whatever the number
/// of sessions.
fn sweep(states: &[(SessionId, Vec<StateAt>)], until: Timestamp) -> Vec<Stretch> {
    let mut changes: Vec<(Timestamp, SessionId, usize, State)> = states
        .iter()
        .flat_map(|(id, states)| {
            states
                .iter()
                .enumerate()
                .map(move |(place, state)| (state.since, *id, place, state.state))
        })
        .filter(|(since, ..)| *since < until)
        .collect();
    changes.sort_unstable_by_key(|(since, id, place, _)| (*since, *id, *place));
    let mut stretches = Vec::new();
    let mut close = |open: Open, at: Timestamp, worked: bool| {
        let lasted = millis(open.since, at);
        if lasted >= STRETCH_AT_LEAST && (worked || open.asked) {
            stretches.push(Stretch {
                since: open.since,
                lasted: duration(lasted),
                waits: open.waits,
            });
        }
    };
    let mut now = Now::default();
    let mut open: Option<Open> = None;
    let mut next = changes.into_iter().peekable();
    while let Some((at, id, _, state)) = next.next() {
        visited(1);
        now.moves(id, state);
        if next.peek().is_some_and(|(then, ..)| *then == at) {
            continue;
        }
        let waits = now.for_person.first().copied();
        match (now.working > 0, waits, open.as_mut()) {
            (false, Some(waits), None) => {
                open = Some(Open {
                    since: at,
                    waits,
                    asked: now.asked > 0,
                });
            }
            (worked, None, Some(_)) | (worked @ true, _, Some(_)) => {
                if let Some(open) = open.take() {
                    close(open, at, worked);
                }
            }
            (false, Some(_), Some(open)) => open.asked |= now.asked > 0,
            _ => {}
        }
    }
    if let Some(open) = open.take() {
        close(open, until, false);
    }
    stretches
}

// The changes of state that the sweep of `tree-idle` reads, counted for the tests alone, which
// hold that it reads each once.
#[cfg(test)]
thread_local! {
    static VISITED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// Counts changes of state read, for the tests.
#[cfg(test)]
fn visited(count: u64) {
    VISITED.with(|visited| visited.set(visited.get() + count));
}

/// Counts nothing outside the tests.
#[cfg(not(test))]
fn visited(_count: u64) {}

/// The events that opened a stretch: the ends of turns, the needs-you items raised and the ends of
/// sessions of the run at its start ([`OPENERS`]), or where the index holds none, every event of the
/// run's sessions at that instant that the projection of time holds.
fn opened(facts: &Facts<'_>, sessions: &[OfRun<'_>], since: Timestamp) -> Vec<Point> {
    let named: Vec<Point> = OPENERS
        .iter()
        .flat_map(|kind| facts.index.of_kind(kind))
        .filter(|seen| seen.point.0 == since)
        .map(|seen| seen.point)
        .collect();
    if !named.is_empty() {
        return named;
    }
    sessions
        .iter()
        .filter_map(|of| facts.time.track(of.session.id))
        .flat_map(|track| {
            track
                .events
                .range((since, Uuid::nil())..=(since, Uuid::max()))
                .copied()
        })
        .collect()
}

/// `tree-idle`: the whole tree idle for the person for [`IDLE_AT_LEAST`] at least in all.
///
/// Numbers: `idle`, `stretches`, `longest`. Agent and session: the one whose session waited
/// first. Events: the events that opened each stretch (an end of a turn, a needs-you item raised,
/// or an end of a session).
pub struct TreeIdle;

impl Detector for TreeIdle {
    fn name(&self) -> &'static str {
        "tree-idle"
    }
    fn about(&self) -> Topic {
        Topic::Time
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let stretches = idle_stretches(facts);
        let idle = stretches.iter().fold(0u64, |sum, stretch| {
            sum.saturating_add(stretch.lasted.as_millis())
        });
        if idle < IDLE_AT_LEAST {
            return Vec::new();
        }
        let longest = stretches
            .iter()
            .map(|stretch| stretch.lasted.as_millis())
            .max()
            .unwrap_or(0);
        let sessions = sessions_of(facts);
        let points: Vec<Point> = stretches
            .iter()
            .flat_map(|stretch| opened(facts, &sessions, stretch.since))
            .collect();
        if points.is_empty() {
            return Vec::new();
        }
        let first = stretches.first().map(|stretch| stretch.waits);
        let agent = first.and_then(|waits| {
            sessions
                .iter()
                .find(|of| of.session.id == waits)
                .map(|of| of.session.agent)
        });
        let numbers = vec![
            span("idle", idle),
            count("stretches", stretches.len() as u64),
            span("longest", longest),
        ];
        vec![Found {
            agent,
            session: first,
            ..Found::new(self, numbers, points)
        }]
    }
}

/// The polls of one session: its requests in a row, each a poll, that make up one streak.
#[derive(Default)]
struct Streak {
    /// The tool called between them.
    tool: Option<ExternalId>,
    /// The time of the request before the first of them, from which the session polls.
    from: Option<Timestamp>,
    /// The requests, by their points, with their cost.
    polls: Vec<(Point, Option<Money>)>,
}

/// What the polls of a session come to, over every streak of [`POLLS_AT_LEAST`] at least.
#[derive(Default)]
struct Polled {
    /// The polls, by their points.
    polls: Vec<Point>,
    /// The time that the session polled, in milliseconds.
    span: u64,
    /// The cost of the polls priced, in micro-dollars.
    micros: u128,
    /// The polls of unknown cost.
    unpriced: u64,
}

impl Polled {
    /// Adds a streak that ended, where it is long enough.
    fn take(&mut self, streak: Streak) {
        if streak.polls.len() < POLLS_AT_LEAST {
            return;
        }
        if let (Some(from), Some((last, _))) = (streak.from, streak.polls.last()) {
            self.span = self.span.saturating_add(millis(from, last.0));
        }
        for (point, cost) in streak.polls {
            self.polls.push(point);
            match cost {
                Some(cost) => self.micros += u128::from(cost.micros()),
                None => self.unpriced += 1,
            }
        }
    }
}

/// `kept-awake`: a session with [`POLLS_AT_LEAST`] requests in a row, each after a pause of
/// [`POLL_PAUSE_AT_LEAST`] at least since the request before it, each with an output of
/// [`POLL_OUTPUT_AT_MOST`] at most, and with calls of one tool alone between them, one call at
/// least. A call stamped at the time of a request comes after it, since the harness calls a tool
/// once the answer is there. One finding for each session, over every such streak of it.
///
/// A request that this build does not read is no poll, since its output is not known.
///
/// Numbers: `polls`, `span` (from the request before the first poll of each streak to its last
/// poll, summed), `cost` (of the polls priced), and `unpriced` where a poll has no known cost.
/// Agent and session: the session's. Events: the polls.
pub struct KeptAwake;

impl KeptAwake {
    /// The polls of one session.
    fn polled(facts: &Facts<'_>, session: SessionId) -> Polled {
        let mut polled = Polled::default();
        let (Some(chain), Some(track)) = (facts.cost.chain(session), facts.time.track(session))
        else {
            return polled;
        };
        let mut streak = Streak::default();
        let mut before: Option<Point> = None;
        let requests = chain
            .requests
            .iter()
            .filter(|(point, _)| point.0 <= facts.at);
        for (point, request) in requests {
            let tool = before.and_then(|before| {
                // A call at the time of a request comes after it: the harness calls a tool once
                // the answer is there.
                let between = (before.0, Uuid::nil())..(point.0, Uuid::nil());
                let tools: BTreeSet<&ExternalId> = track
                    .calls
                    .range(between)
                    .map(|(_, call)| &call.tool)
                    .collect();
                match tools.len() {
                    1 => tools.first().map(|tool| (*tool).clone()),
                    _ => None,
                }
            });
            let pause = before.map_or(0, |before| millis(before.0, point.0));
            let short =
                request.model.is_some() && request.tokens.output.get() <= POLL_OUTPUT_AT_MOST;
            let poll = tool
                .clone()
                .filter(|_| short && pause >= POLL_PAUSE_AT_LEAST);
            match poll {
                Some(tool) if streak.tool.as_ref() == Some(&tool) => {
                    streak
                        .polls
                        .push((*point, request.cost.as_ref().ok().copied()));
                }
                Some(tool) => {
                    polled.take(core::mem::take(&mut streak));
                    streak = Streak {
                        tool: Some(tool),
                        from: before.map(|before| before.0),
                        polls: vec![(*point, request.cost.as_ref().ok().copied())],
                    };
                }
                None => polled.take(core::mem::take(&mut streak)),
            }
            before = Some(*point);
        }
        polled.take(streak);
        polled
    }
}

impl Detector for KeptAwake {
    fn name(&self) -> &'static str {
        "kept-awake"
    }
    fn about(&self) -> Topic {
        Topic::Time
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        sessions_of(facts)
            .iter()
            .filter_map(|of| {
                let polled = Self::polled(facts, of.session.id);
                if polled.polls.is_empty() {
                    return None;
                }
                let mut numbers = vec![
                    count("polls", polled.polls.len() as u64),
                    span("span", polled.span),
                    Number::new("cost", Measure::Money(money(polled.micros))),
                ];
                if polled.unpriced > 0 {
                    numbers.push(count("unpriced", polled.unpriced));
                }
                Some(Found {
                    agent: Some(of.session.agent),
                    session: Some(of.session.id),
                    ..Found::new(self, numbers, polled.polls)
                })
            })
            .collect()
    }
}

/// The spans of a session in a state: from each time that it enters the state to the time that it
/// leaves it, or to `until`, as `(from, to)` in milliseconds since 1970.
fn spans_in(states: &[StateAt], state: State, until: Timestamp) -> Vec<(i64, i64)> {
    let mut spans = Vec::new();
    for (at, step) in states.iter().enumerate() {
        if step.state != state || step.since >= until {
            continue;
        }
        let to = states
            .get(at + 1)
            .map_or(until, |next| next.since.min(until));
        if to > step.since {
            spans.push((step.since.unix_millis(), to.unix_millis()));
        }
    }
    spans
}

/// The time in milliseconds that a union of spans covers within one span.
fn covered(within: (i64, i64), spans: &[(i64, i64)]) -> u64 {
    let mut clipped: Vec<(i64, i64)> = spans
        .iter()
        .map(|(from, to)| ((*from).max(within.0), (*to).min(within.1)))
        .filter(|(from, to)| from < to)
        .collect();
    clipped.sort_unstable();
    let mut sum = 0u64;
    let mut reach = i64::MIN;
    for (from, to) in clipped {
        let from = from.max(reach);
        if to > from {
            sum = sum.saturating_add(u64::try_from(to - from).unwrap_or(0));
        }
        reach = reach.max(to);
    }
    sum
}

/// One stretch in which a task stood blocked.
struct Blocked {
    /// The update that blocked it, and the one that ended the block, where one did.
    points: Vec<Point>,
    /// Its start and its end, in milliseconds since 1970.
    span: (i64, i64),
    /// The agent that works on the task, as the update that blocked it says.
    owner: Option<AgentId>,
}

/// The stretches in which each task of the run stood blocked, by the updates of the index: from an
/// update that says it is blocked to the next update of it that says otherwise, or to the time of
/// the facts.
fn blocked(facts: &Facts<'_>) -> BTreeMap<TaskId, Vec<Blocked>> {
    let mut updates: BTreeMap<TaskId, Vec<(Point, TaskStatus, Option<AgentId>)>> = BTreeMap::new();
    for seen in facts.index.of_kind("task.updated") {
        if let Data::TaskUpdated(update) = &seen.event.data {
            let owner = update.owner.or(seen.agent);
            updates
                .entry(update.task)
                .or_default()
                .push((seen.point, update.status, owner));
        }
    }
    let until = facts.at;
    let mut by_task: BTreeMap<TaskId, Vec<Blocked>> = BTreeMap::new();
    for (task, updates) in updates {
        let mut open: Option<(Point, Option<AgentId>)> = None;
        for (point, status, owner) in &updates {
            match (status, open) {
                (TaskStatus::Blocked, None) if point.0 < until => open = Some((*point, *owner)),
                (TaskStatus::Blocked, _) => {}
                (_, Some((from, owner))) => {
                    let to = point.0.min(until);
                    let points = [Some(from), (point.0 <= until).then_some(*point)];
                    by_task.entry(task).or_default().push(Blocked {
                        points: points.into_iter().flatten().collect(),
                        span: (from.0.unix_millis(), to.unix_millis()),
                        owner,
                    });
                    open = None;
                }
                (_, None) => {}
            }
        }
        if let Some((from, owner)) = open {
            by_task.entry(task).or_default().push(Blocked {
                points: vec![from],
                span: (from.0.unix_millis(), until.unix_millis()),
                owner,
            });
        }
    }
    by_task
}

/// `workers-wait`: tasks of workers that stood blocked for [`BLOCKED_AT_LEAST`] in all while
/// another worker of the run was running.
///
/// A task stands blocked from a `task.updated` that says so to the next one of it that says
/// otherwise, or to the time of the facts. Its time counts where a worker whose agent is not the
/// one that works on the task, as that update names it, was running.
///
/// Numbers: `blocked`, `tasks`. Agent: the one that works on every such task, where one does.
/// Events: the `task.updated` that blocked and unblocked them.
pub struct WorkersWait;

impl Detector for WorkersWait {
    fn name(&self) -> &'static str {
        "workers-wait"
    }
    fn about(&self) -> Topic {
        Topic::Time
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let running: Vec<(AgentId, Vec<(i64, i64)>)> = sessions_of(facts)
            .into_iter()
            .filter(|of| of.worker)
            .map(|of| {
                let states = facts.tree.states(of.session.id, facts.activity);
                (
                    of.session.agent,
                    spans_in(&states, State::Running, facts.at),
                )
            })
            .collect();
        let mut sum = 0u64;
        let mut tasks = 0u64;
        let mut owners: Vec<Option<AgentId>> = Vec::new();
        let mut points: Vec<Point> = Vec::new();
        for stretches in blocked(facts).into_values() {
            let mut of_task = 0u64;
            for stretch in &stretches {
                let others: Vec<(i64, i64)> = running
                    .iter()
                    .filter(|(agent, _)| Some(*agent) != stretch.owner)
                    .flat_map(|(_, spans)| spans.iter().copied())
                    .collect();
                let waited = covered(stretch.span, &others);
                if waited > 0 {
                    of_task = of_task.saturating_add(waited);
                    owners.push(stretch.owner);
                    points.extend(stretch.points.iter().copied());
                }
            }
            if of_task > 0 {
                tasks += 1;
                sum = sum.saturating_add(of_task);
            }
        }
        if sum < BLOCKED_AT_LEAST || points.is_empty() {
            return Vec::new();
        }
        let numbers = vec![span("blocked", sum), count("tasks", tasks)];
        vec![Found {
            agent: sole(owners).flatten(),
            ..Found::new(self, numbers, points)
        }]
    }
}

#[cfg(test)]
pub(crate) mod played;

#[cfg(test)]
mod tests {
    use super::played::{HEAD, play};
    use super::*;

    /// The minutes of a duration.
    fn minutes(duration: Duration) -> f64 {
        let millis = u32::try_from(duration.as_millis()).expect("a short duration");
        f64::from(millis) / 60_000.0
    }

    /// The stretches of a log at a time, each as its start in minutes after the run's and its
    /// length in minutes.
    fn sweep(played: &played::Played, at: Option<Timestamp>) -> Vec<(f64, f64)> {
        let facts = match at {
            Some(at) => played.facts_with(at, &[], None),
            None => played.facts(),
        };
        idle_stretches(&facts)
            .into_iter()
            .map(|stretch| {
                let since = stretch
                    .since
                    .since(played.run.started_at)
                    .expect("after the start");
                (minutes(since), minutes(stretch.lasted))
            })
            .collect()
    }

    #[test]
    fn a_worker_running_breaks_a_stretch() {
        // The coordinator finishes its turn at 2m and waits for the person until 22m. A worker
        // runs from 5m to 11m.
        let alone = format!(
            "{HEAD}sessions:
  - id: lead
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
      - work: {{ requests: 2, tools: 2, usage: {{ input: 4000, output: 800 }}, over: 2m }}
      - stop
      - pause: 20m
      - prompt: \"Go on.\"
      - work: {{ requests: 1, tools: 1, usage: {{ input: 2000, output: 400 }}, over: 1m }}
      - stop
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
  - {{ when: lead.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        );
        let worker = alone.replace(
            "hive:\n",
            "  - id: helper
    parent: lead
    surfaces: [hook_http]
    starts: 5m
    plays:
      - prompt: \"Change the tests of the cart.\"
      - work: { requests: 3, tools: 3, usage: { input: 6000, output: 900 }, over: 6m }
      - stop
      - end
hive:\n",
        );
        assert_eq!(sweep(&play(&alone), None), [(2.0, 20.0)]);
        let played = play(&worker);
        assert_eq!(
            sweep(&played, None),
            [(2.0, 3.0), (11.0, 11.0)],
            "the worker starts at 5m and runs until it ends at 11m"
        );
        let facts = played.facts();
        let found = TreeIdle.detect(&facts);
        assert_eq!(found.len(), 1);
        let found = &found[0];
        found.check().expect("the finding keeps the rules");
        assert_eq!(
            found.number("idle"),
            Some(Measure::Duration(duration(14 * 60_000)))
        );
        assert_eq!(found.number("stretches"), Some(Measure::Count(2)));
        assert_eq!(
            found.number("longest"),
            Some(Measure::Duration(duration(11 * 60_000)))
        );
        let lead = played.tree.runs()[0].clone();
        let root = played.tree.agents(lead.id)[0].agent.id;
        assert_eq!(found.agent, Some(root), "the coordinator waited first");
        // The end of the coordinator's turn opened the first stretch, and the end of the
        // worker's session, with the end of its turn at the same time, the second.
        let kinds: Vec<&str> = found
            .events
            .iter()
            .map(|point| {
                OPENERS
                    .iter()
                    .find(|kind| facts.index.of_kind(kind).any(|seen| seen.point == *point))
                    .copied()
                    .expect("an opener")
            })
            .collect();
        assert_eq!(kinds, ["turn.ended", "session.ended", "turn.ended"]);
    }

    #[test]
    fn a_stretch_ends_at_the_time_of_the_facts() {
        // The coordinator asks the person a question at 2m and waits for the answer until 22m,
        // and the run has not ended: the facts are taken at its last event, at 23m.
        let asks = |ask: &str, resume: &str, raised: &str| {
            play(&format!(
                "{HEAD}sessions:
  - id: lead
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
      - work: {{ requests: 2, tools: 2, usage: {{ input: 4000, output: 800 }}, over: 2m }}
{ask}      - pause: 20m
{resume}      - work: {{ requests: 1, tools: 1, usage: {{ input: 2000, output: 400 }}, over: 1m }}
      - stop
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
{raised}"
            ))
        };
        let played = asks(
            "      - question: \"Which file holds the cart?\"\n",
            "",
            "  - { when: lead.question, kind: needs_you.raised, session: lead }
  - { when: \"+22m\", kind: needs_you.answered, session: lead }
",
        );
        assert_eq!(played.run.end, None);
        assert_eq!(sweep(&played, None), [(2.0, 20.0)], "at its last event");
        assert_eq!(
            sweep(&played, Some(played.after(12 * 60))),
            [(2.0, 10.0)],
            "at 12m: the stretch stands on the question, and ends at the time of the facts"
        );
        // Had the turn finished at 2m with no question, nothing at 12m says that the person was
        // waited for: no work has followed yet, and no question waits.
        let finished = asks("      - stop\n", "      - prompt: \"Go on.\"\n", "");
        assert_eq!(sweep(&finished, Some(finished.after(12 * 60))), []);
        assert_eq!(sweep(&finished, None), [(2.0, 20.0)], "work followed it");
        assert_eq!(
            sweep(&played, Some(played.after(2 * 60 + 59))),
            [],
            "at 2m59s: 59 seconds are too short a stretch"
        );
        assert_eq!(
            sweep(&played, Some(played.after(60))),
            [],
            "before the end of the turn"
        );
        let at = |seconds| {
            TreeIdle
                .detect(&played.facts_with(played.after(seconds), &[], None))
                .len()
        };
        assert_eq!(at(12 * 60), 1, "ten minutes idle at 12m");
        assert_eq!(at(12 * 60 - 1), 0, "a second short of ten minutes");
    }

    /// A run of one session that works for 3 minutes and ends 30 minutes later, where `ask`, a
    /// question that the person leaves unanswered, comes before the 30 minutes.
    fn left_open(ask: bool) -> played::Played {
        let (question, raised) = if ask {
            (
                "      - question: \"Which channel gets the notes?\"\n",
                "  - { when: dev.question, kind: needs_you.raised, session: dev }\n",
            )
        } else {
            ("      - stop\n", "")
        };
        play(&format!(
            "{HEAD}sessions:
  - id: dev
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
      - work: {{ requests: 3, tools: 3, usage: {{ input: 9000, output: 1500 }}, over: 3m }}
{question}      - pause: 30m
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
{raised}  - {{ when: dev.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        ))
    }

    #[test]
    fn the_time_after_the_last_answer_is_no_idle_of_the_tree() {
        // The person leaves the session open for 30 minutes after its last answer: nothing waits
        // and no work follows.
        let played = left_open(false);
        assert_eq!(sweep(&played, None), [], "the tail after the last answer");
        assert_eq!(TreeIdle.detect(&played.facts()), []);
        // A question that the person leaves unanswered until the session ends waits all along.
        let asked = left_open(true);
        assert_eq!(sweep(&asked, None), [(3.0, 30.0)], "the question left open");
        assert_eq!(TreeIdle.detect(&asked.facts()).len(), 1);
    }

    #[test]
    fn an_item_raised_in_a_stretch_that_no_work_follows_keeps_it() {
        // The stretch opens at 2m with nothing asked, and an item that Hive raises for the person
        // at 10m stands open until the session ends: the stretch counts though no work follows.
        let played = play(&format!(
            "{HEAD}sessions:
  - id: dev
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
      - work: {{ requests: 3, tools: 3, usage: {{ input: 9000, output: 1500 }}, over: 2m }}
      - stop
      - pause: 30m
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
  - {{ when: \"+10m\", kind: needs_you.raised, session: dev, data: {{ id: \"${{made:item}}\", kind: {{ kind: question }}, question: \"${{body}}\", options: [], recommended: null, deadline: null }} }}
  - {{ when: dev.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        ));
        assert_eq!(
            sweep(&played, None),
            [(2.0, 30.0)],
            "the item raised at 10m stands open until the end"
        );
        assert_eq!(TreeIdle.detect(&played.facts()).len(), 1);
    }

    #[test]
    fn the_sweep_reads_each_change_of_state_once() {
        // Forty sessions, each through twenty changes of state at times of its own: the sweep reads
        // the eight hundred changes once each, where reading the state of every session at each
        // time would read tens of thousands.
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let at = |second: i64| {
            Timestamp::from_unix_millis(start.unix_millis() + second * 1000).expect("a time")
        };
        let states: Vec<(SessionId, Vec<StateAt>)> = (0..40_u8)
            .map(|n| {
                let mut random = [0; hive_core::id::RANDOM_BYTES];
                random[0] = n;
                let changes = (0..20_i64)
                    .map(|k| StateAt {
                        state: if k % 2 == 0 {
                            State::Running
                        } else {
                            State::Idle(Idle::Person)
                        },
                        since: at(i64::from(n) + 40 * k),
                    })
                    .collect();
                (SessionId::new(start, random), changes)
            })
            .collect();
        VISITED.with(|visited| visited.set(0));
        let stretches = super::sweep(&states, at(10_000));
        assert_eq!(VISITED.with(core::cell::Cell::get), 800);
        assert_eq!(stretches, [], "a session runs at every time");
    }

    /// A worker that polls a status `polls` times, each poll a call of `tool` that takes 40
    /// seconds and a request of `output` tokens, between a request of 900 tokens of output before
    /// them and one of 800 after them.
    fn poller(polls: u32, output: u32, tool: &str) -> String {
        format!(
            "{HEAD}parts:
  poll:
    - tool: {{ name: \"${{tool}}\", input: \"gh run view\", takes: 40s }}
    - usage: {{ input: 3000, output: \"${{output}}\", takes: 2s }}
sessions:
  - id: lead
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Wait for the build.\"
      - usage: {{ input: 5000, output: 900, takes: 5s }}
      - part: {{ name: poll, times: {polls}, with: {{ tool: {tool}, output: {output} }} }}
      - tool: {{ name: Edit, input: \"cart.rs\", takes: 5s }}
      - usage: {{ input: 4000, output: 800, takes: 5s }}
      - stop
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
  - {{ when: lead.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        )
    }

    #[test]
    fn ten_polls_in_a_row_keep_a_model_awake_and_nine_do_not() {
        let played = play(&poller(10, 120, "Bash"));
        let found = KeptAwake.detect(&played.facts());
        assert_eq!(found.len(), 1);
        let found = &found[0];
        found.check().expect("the finding keeps the rules");
        assert_eq!(found.number("polls"), Some(Measure::Count(10)));
        assert_eq!(
            found.number("span"),
            Some(Measure::Duration(duration(10 * 42_000))),
            "from the request before the polls to the last poll, 42 seconds each"
        );
        // Each poll: 3,000 tokens of input and 120 of output at the bench's prices.
        let chain = played
            .cost
            .chain(found.session.expect("a session"))
            .expect("the chain of the session");
        let micros: u64 = found
            .events
            .iter()
            .map(|point| {
                chain.requests[point]
                    .cost
                    .as_ref()
                    .expect("priced")
                    .micros()
            })
            .sum();
        assert_eq!(
            found.number("cost"),
            Some(Measure::Money(Money::from_micros(micros).expect("money")))
        );
        assert!(micros > 0);
        assert_eq!(found.number("unpriced"), None);
        assert_eq!(found.events.len(), 10);
        assert_eq!(found.rests_on, 10);

        assert_eq!(KeptAwake.detect(&play(&poller(9, 120, "Bash")).facts()), []);
        assert_eq!(
            KeptAwake.detect(&play(&poller(10, 201, "Bash")).facts()),
            [],
            "an output of 201 tokens is no poll"
        );
    }

    #[test]
    fn a_call_of_another_tool_breaks_the_polls() {
        // Ten polls, the sixth after a call of Read: five and four in a row.
        let broken = poller(10, 120, "Bash").replace(
            "      - tool: { name: Edit",
            "      - part: { name: poll, times: 1, with: { tool: Read, output: 120 } }
      - part: { name: poll, times: 4, with: { tool: Bash, output: 120 } }
      - tool: { name: Edit",
        );
        let broken = broken.replace("times: 10,", "times: 5,");
        assert_eq!(KeptAwake.detect(&play(&broken).facts()), []);
        // Eleven polls of another tool, in a row.
        let played = play(&poller(11, 120, "Read"));
        let found = KeptAwake.detect(&played.facts());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].number("polls"), Some(Measure::Count(11)));
    }

    /// A coordinator that waits for two workers: `a` works until 3m, its task stands blocked from
    /// 3m to 18m, and `b` runs from 5m to 15m. The task `own` of `b` stands blocked from 6m to 18m.
    const BLOCKED: &str = "sessions:
  - id: lead
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
      - usage: { input: 4000, output: 800, takes: 10s }
      - wait: workers
      - stop
      - end
  - id: a
    parent: lead
    surfaces: [hook_http]
    starts: 1m
    plays:
      - prompt: \"Change the cart.\"
      - work: { requests: 2, tools: 2, usage: { input: 4000, output: 800 }, over: 2m }
      - stop
      - pause: 16m
      - prompt: \"Go on.\"
      - work: { requests: 1, tools: 1, usage: { input: 2000, output: 400 }, over: 1m }
      - stop
      - end
  - id: b
    parent: lead
    surfaces: [hook_http]
    starts: 5m
    plays:
      - prompt: \"Change the tests.\"
      - work: { requests: 4, tools: 4, usage: { input: 8000, output: 1600 }, over: 10m }
      - stop
      - end
hive:
  - { when: \"+0s\", kind: run.started, run: one }
  - { when: \"+0s\", kind: task.created, run: one, data: { id: \"${made:cart}\", title: \"${body}\", description: null, owner: null, checklist: [], ticket: null } }
  - { when: \"+0s\", kind: task.created, run: one, data: { id: \"${made:own}\", title: \"${body}\", description: null, owner: null, checklist: [], ticket: null } }
  - { when: \"+3m\", kind: task.updated, session: a, data: { task: \"${made:cart}\", status: blocked, owner: \"${agent}\", checklist: null } }
  - { when: \"+6m\", kind: task.updated, session: b, data: { task: \"${made:own}\", status: blocked, owner: \"${agent}\", checklist: null } }
  - { when: \"+18m\", kind: task.updated, session: a, data: { task: \"${made:cart}\", status: doing, owner: \"${agent}\", checklist: null } }
  - { when: \"+18m\", kind: task.updated, session: b, data: { task: \"${made:own}\", status: doing, owner: \"${agent}\", checklist: null } }
  - { when: lead.end, kind: run.ended, run: one, data: { outcome: met } }
";

    #[test]
    fn a_task_blocked_counts_only_while_another_worker_runs() {
        let played = play(&format!("{HEAD}{BLOCKED}"));
        let facts = played.facts();
        let found = WorkersWait.detect(&facts);
        assert_eq!(found.len(), 1);
        let found = &found[0];
        found.check().expect("the finding keeps the rules");
        // The task of `a` counts the ten minutes in which `b` runs. The task of `b` counts
        // nothing: `a` does not run while it stands blocked, and `b` works on it itself.
        assert_eq!(
            found.number("blocked"),
            Some(Measure::Duration(duration(10 * 60_000)))
        );
        assert_eq!(found.number("tasks"), Some(Measure::Count(1)));
        assert_eq!(
            found.events.len(),
            2,
            "the update that blocked it and the one after"
        );
        let a = facts
            .index
            .of_kind("task.updated")
            .find(|seen| seen.point == found.events[0])
            .and_then(|seen| seen.agent);
        assert_eq!(found.agent, a);

        // Blocked from 3m to 12m, while `b` runs from 5m: seven minutes.
        let shorter = BLOCKED.replace("\"+18m\"", "\"+12m\"");
        assert_eq!(
            WorkersWait.detect(&play(&format!("{HEAD}{shorter}")).facts()),
            []
        );
    }

    #[test]
    fn a_task_still_blocked_counts_up_to_the_time_of_the_facts() {
        let open = BLOCKED.replace(
            "  - { when: \"+18m\", kind: task.updated, session: a,",
            "  - { when: \"+18m\", kind: task.created, session: a,",
        );
        let open = open.replace(
            "data: { task: \"${made:cart}\", status: doing, owner: \"${agent}\", checklist: null } }\n  - { when: \"+18m\", kind: task.updated, session: b",
            "data: { id: \"${made:later}\", title: \"${body}\", description: null, owner: null, checklist: [], ticket: null } }\n  - { when: \"+18m\", kind: task.updated, session: b",
        );
        let played = play(&format!("{HEAD}{open}"));
        let at = |minutes: i64| {
            WorkersWait
                .detect(&played.facts_with(played.after(minutes * 60), &[], None))
                .first()
                .and_then(|found| found.number("blocked"))
        };
        assert_eq!(at(12), None, "seven minutes at 12m");
        assert_eq!(at(15), Some(Measure::Duration(duration(10 * 60_000))));
        assert_eq!(
            at(30),
            Some(Measure::Duration(duration(10 * 60_000))),
            "b ended at 15m"
        );
    }
}
