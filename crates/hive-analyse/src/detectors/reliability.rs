//! The detectors of reliability: retries, tool failures by tool, lost sessions, rotations by
//! cause, and the two rules between records that the ingest (block B09) left to findings: two live
//! sessions of one agent, and a session that says it kept the account of the generation before it
//! and runs on another.
//!
//! Each reads what stands at the time of the facts ([`Facts::at`]): an event after it is not
//! counted, and a session that is live then is live up to it.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::account::{AccountError, check_kept};
use hive_core::event::Data;
use hive_core::event::tool::ToolOutcome;
use hive_core::finding::Topic;
use hive_core::id::{AgentId, ExternalId, SessionId, TurnId};
use hive_core::spine::{EndCause, Generation, RotationCause, Session};
use hive_core::time::Timestamp;
use hive_store::projections::tree::activity::{State, StateAt};

use super::index::{Point, Seen};
use super::time::{count, millis, sessions_of, sole, span};
use super::{Detector, Facts};
use crate::findings::{Found, Measure, Number};

/// The requests of a run retried or failed at least for them to be a finding: each request once,
/// however many times it was retried.
pub const RETRIES_AT_LEAST: u64 = 3;

/// The failed calls of one tool in a run at least for them to be a finding.
pub const FAILURES_AT_LEAST: u64 = 3;

/// The share of the calls of one tool that failed at least for them to be a finding, in parts per
/// million.
pub const FAILURE_SHARE_AT_LEAST: u32 = 200_000;

/// The later generations of one agent in a run at least for them to be a finding.
pub const ROTATIONS_AT_LEAST: u32 = 3;

/// The time two sessions of one agent are live at once at least for it to be a finding, in
/// milliseconds: a shorter overlap is the time it takes a harness to report the end of a session
/// after the next one started.
pub const OVERLAP_AT_LEAST: u64 = 60 * 1000;

/// The names of the counts of `rotations`, one for each cause of `RotationCause` as it is
/// serialised, in the order in which a finding names them.
pub const CAUSES: &[&str] = &["context", "cache", "account", "tier", "place", "loss"];

/// The detectors of this module.
pub const ALL: &[&dyn Detector] = &[
    &Retries,
    &ToolFailures,
    &LostSessions,
    &Rotations,
    &TwoLiveSessions,
    &AccountMoved,
];

/// The events of a kind in the index at the time of the facts or before it.
fn kept<'a>(facts: &'a Facts<'_>, kind: &'a str) -> impl Iterator<Item = &'a Seen> {
    let at = facts.at;
    facts
        .index
        .of_kind(kind)
        .filter(move |seen| seen.point.0 <= at)
}

/// The points of the events of a kind of one session, at the time of the facts or before it.
fn of_session(facts: &Facts<'_>, kind: &str, session: SessionId) -> Vec<Point> {
    kept(facts, kind)
        .filter(|seen| seen.session == Some(session))
        .map(|seen| seen.point)
        .collect()
}

/// One request retried or failed in a run: the events of it.
#[derive(Default)]
struct Retried<'a> {
    /// Its retries and its failures, as the index keeps them.
    events: Vec<&'a Seen>,
    /// The attempt of its last retry, `None` for a failure that no retry followed.
    attempt: Option<u32>,
}

/// The session and the turn of an event, by which its retries and failures are of one request.
type Of = (Option<SessionId>, Option<TurnId>);

/// The requests of a run that were retried or that failed, at the time of the facts or before it.
///
/// The harness writes one `model_request.retried` for each attempt after the first, and a
/// `model_request.failed` for an attempt that failed. Within a session and a turn, in the order of
/// their times and then of their attempts, a retry of attempt 2 opens the retries of one request,
/// and a retry of a greater attempt than the last retry of the request open there is one more of
/// that request; any other retry opens a request too. A failure at the instant of a retry of the
/// same session and turn belongs to the request of that retry, and a failure that no retry meets
/// is a request of its own.
fn retried_requests<'a>(facts: &'a Facts<'_>) -> Vec<Retried<'a>> {
    let of = |seen: &Seen| -> Of { (seen.session, seen.event.turn) };
    let mut retries: Vec<(&Seen, u32)> = kept(facts, "model_request.retried")
        .filter_map(|seen| match &seen.event.data {
            Data::ModelRequestRetried(retried) => Some((seen, u32::from(retried.attempt))),
            _ => None,
        })
        .collect();
    retries.sort_by_key(|(seen, attempt)| (of(seen), seen.point.0, *attempt, seen.point.1));
    let mut requests: Vec<Retried<'a>> = Vec::new();
    let mut open: BTreeMap<Of, usize> = BTreeMap::new();
    let mut at_instant: BTreeMap<(Of, Timestamp), usize> = BTreeMap::new();
    for (seen, attempt) in retries {
        let key = of(seen);
        let goes_on = open
            .get(&key)
            .filter(|place| {
                attempt > 2 && requests[**place].attempt.is_some_and(|last| last < attempt)
            })
            .copied();
        let place = goes_on.unwrap_or_else(|| {
            requests.push(Retried::default());
            requests.len() - 1
        });
        requests[place].events.push(seen);
        requests[place].attempt = Some(attempt);
        open.insert(key, place);
        at_instant.entry((key, seen.point.0)).or_insert(place);
    }
    for seen in kept(facts, "model_request.failed") {
        match at_instant.get(&(of(seen), seen.point.0)) {
            Some(place) => requests[*place].events.push(seen),
            None => requests.push(Retried {
                events: vec![seen],
                attempt: None,
            }),
        }
    }
    requests
}

/// `retries`: requests retried or failed, [`RETRIES_AT_LEAST`] at least in the run, each counted
/// once however many times it was retried (`retried_requests`).
///
/// Numbers: `requests`, `retried` (the retries of them), `failed` (their failures), `sessions`.
/// Agent and session: the one of every such event, where one is. Events: the
/// `model_request.retried` and `model_request.failed`.
pub struct Retries;

impl Detector for Retries {
    fn name(&self) -> &'static str {
        "retries"
    }
    fn about(&self) -> Topic {
        Topic::Reliability
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let requests = retried_requests(facts);
        if (requests.len() as u64) < RETRIES_AT_LEAST {
            return Vec::new();
        }
        let all: Vec<&Seen> = requests
            .iter()
            .flat_map(|request| request.events.iter().copied())
            .collect();
        let retried = all
            .iter()
            .filter(|seen| matches!(seen.event.data, Data::ModelRequestRetried(_)))
            .count();
        let sessions: BTreeSet<SessionId> = all.iter().filter_map(|seen| seen.session).collect();
        let numbers = vec![
            count("requests", requests.len() as u64),
            count("retried", retried as u64),
            count("failed", (all.len() - retried) as u64),
            count("sessions", sessions.len() as u64),
        ];
        vec![Found {
            agent: sole(all.iter().map(|seen| seen.agent)).flatten(),
            session: sole(all.iter().map(|seen| seen.session)).flatten(),
            ..Found::new(self, numbers, all.iter().map(|seen| seen.point))
        }]
    }
}

/// What the calls of one tool came to in a run.
#[derive(Default)]
struct OfTool {
    calls: u64,
    failed: Vec<Point>,
    agents: Vec<Option<AgentId>>,
}

/// `tool-failures`: one tool whose calls failed [`FAILURES_AT_LEAST`] times at least and in a
/// share of [`FAILURE_SHARE_AT_LEAST`] at least, one finding for each tool, the tool its subject.
///
/// The calls and their ends are those of the projection of time (`Track::calls` and
/// `Track::ends`) in every session of the run.
///
/// Numbers: `failures`, `calls`, `failure_share`. Agent: the one whose calls failed, where one
/// agent's did. Events: the failed ends.
pub struct ToolFailures;

impl Detector for ToolFailures {
    fn name(&self) -> &'static str {
        "tool-failures"
    }
    fn about(&self) -> Topic {
        Topic::Reliability
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let mut tools: BTreeMap<ExternalId, OfTool> = BTreeMap::new();
        for of in sessions_of(facts) {
            let Some(track) = facts.time.track(of.session.id) else {
                continue;
            };
            for (_, call) in track.calls.iter().filter(|(point, _)| point.0 <= facts.at) {
                tools.entry(call.tool.clone()).or_default().calls += 1;
            }
            let ends = track
                .ends
                .iter()
                .filter(|(point, end)| point.0 <= facts.at && end.outcome == ToolOutcome::Failed);
            for (point, end) in ends {
                let agent = track
                    .pairs
                    .get(point)
                    .and_then(|call| track.calls.get(call))
                    .map_or(of.session.agent, |call| {
                        call.agent.unwrap_or(of.session.agent)
                    });
                let tool = tools.entry(end.tool.clone()).or_default();
                tool.failed.push(*point);
                tool.agents.push(Some(agent));
            }
        }
        tools
            .into_iter()
            .filter_map(|(tool, of)| {
                let failures = of.failed.len() as u64;
                let calls = of.calls.max(failures);
                let share = u128::from(failures) * 1_000_000;
                let enough = share >= u128::from(FAILURE_SHARE_AT_LEAST) * u128::from(calls);
                if failures < FAILURES_AT_LEAST || !enough {
                    return None;
                }
                let share = u32::try_from(share / u128::from(calls)).unwrap_or(1_000_000);
                let numbers = vec![
                    count("failures", failures),
                    count("calls", calls),
                    Number::new("failure_share", Measure::Share(share)),
                ];
                Some(Found {
                    agent: sole(of.agents).flatten(),
                    subject: Some(tool),
                    ..Found::new(self, numbers, of.failed)
                })
            })
            .collect()
    }
}

/// `lost-sessions`: sessions whose end that stands is `lost`, the end that Hive presumes where its
/// node no longer reports a session and nothing says how it ended. One finding for the run.
///
/// Numbers: `lost`, `sessions` (every session of the run). Agent and session: the one of every
/// lost session, where one is. Events: their starts, and their ends `lost`; where the index holds
/// none of them, nothing is found, since nothing could be shown.
pub struct LostSessions;

impl Detector for LostSessions {
    fn name(&self) -> &'static str {
        "lost-sessions"
    }
    fn about(&self) -> Topic {
        Topic::Reliability
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let sessions = sessions_of(facts);
        let lost: Vec<&Session> = sessions
            .iter()
            .map(|of| of.session)
            .filter(|session| {
                session
                    .end
                    .as_ref()
                    .is_some_and(|end| end.cause == EndCause::Lost {} && end.at <= facts.at)
            })
            .collect();
        if lost.is_empty() {
            return Vec::new();
        }
        let points: Vec<Point> = lost
            .iter()
            .flat_map(|session| {
                let ends = kept(facts, "session.ended").filter(move |seen| {
                    seen.session == Some(session.id)
                        && matches!(&seen.event.data, Data::SessionEnded(ended) if ended.cause == EndCause::Lost {})
                });
                of_session(facts, "session.started", session.id)
                    .into_iter()
                    .chain(ends.map(|seen| seen.point))
            })
            .collect();
        if points.is_empty() {
            return Vec::new();
        }
        let numbers = vec![
            count("lost", lost.len() as u64),
            count("sessions", sessions.len() as u64),
        ];
        vec![Found {
            agent: sole(lost.iter().map(|session| session.agent)),
            session: sole(lost.iter().map(|session| session.id)),
            ..Found::new(self, numbers, points)
        }]
    }
}

/// The name of the count of a cause of a rotation, as [`CAUSES`] names it.
fn cause_name(cause: RotationCause) -> &'static str {
    match cause {
        RotationCause::Context => "context",
        RotationCause::Cache => "cache",
        RotationCause::Account => "account",
        RotationCause::Tier => "tier",
        RotationCause::Place => "place",
        RotationCause::Loss => "loss",
    }
}

/// `rotations`: an agent with [`ROTATIONS_AT_LEAST`] rotations at least, one finding for each
/// agent.
///
/// A rotation is a later generation that a rotation started, with its cause. A later generation
/// with none, a session that the person resumed by hand, is no rotation.
///
/// Numbers: `rotations`, `span` (from the start of its first generation to the start of its
/// last rotation), and one count for each cause that occurs, in the order of [`CAUSES`]. Agent:
/// the agent. Events: the starts of the rotations.
pub struct Rotations;

impl Detector for Rotations {
    fn name(&self) -> &'static str {
        "rotations"
    }
    fn about(&self) -> Topic {
        Topic::Reliability
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let mut found = Vec::new();
        for node in facts.tree.agents(facts.run) {
            let sessions: Vec<&Session> = facts
                .tree
                .sessions(node.agent.id)
                .into_iter()
                .filter(|session| session.started_at <= facts.at)
                .collect();
            let later: Vec<(&Session, RotationCause)> = sessions
                .iter()
                .filter(|session| session.generation > Generation::FIRST)
                .filter_map(|session| Some((*session, session.rotation?)))
                .collect();
            if (later.len() as u64) < u64::from(ROTATIONS_AT_LEAST) {
                continue;
            }
            let first = sessions.iter().map(|session| session.started_at).min();
            let last = later.iter().map(|(session, _)| session.started_at).max();
            let spanned = first
                .zip(last)
                .map_or(0, |(first, last)| millis(first, last));
            let mut numbers = vec![
                count("rotations", later.len() as u64),
                span("span", spanned),
            ];
            for name in CAUSES {
                let of_cause = later
                    .iter()
                    .filter(|(_, cause)| cause_name(*cause) == *name)
                    .count();
                if of_cause > 0 {
                    numbers.push(count(name, of_cause as u64));
                }
            }
            let points = later
                .iter()
                .flat_map(|(session, _)| of_session(facts, "session.started", session.id));
            let finding = Found {
                agent: Some(node.agent.id),
                ..Found::new(self, numbers, points)
            };
            if !finding.events.is_empty() {
                found.push(finding);
            }
        }
        found
    }
}

/// The spans in which a session is live, up to `until`: from each state that is not `ended` to
/// the next state that is, or to `until`, as `(from, to)` in milliseconds since 1970.
fn live(states: &[StateAt], until: Timestamp) -> Vec<(i64, i64)> {
    let mut spans: Vec<(i64, i64)> = Vec::new();
    let mut since: Option<Timestamp> = None;
    for state in states.iter().filter(|state| state.since <= until) {
        match (state.state == State::Ended, since) {
            (false, None) => since = Some(state.since),
            (true, Some(from)) => {
                spans.push((from.unix_millis(), state.since.unix_millis()));
                since = None;
            }
            _ => {}
        }
    }
    if let Some(from) = since {
        spans.push((from.unix_millis(), until.unix_millis()));
    }
    spans.retain(|(from, to)| from < to);
    spans
}

/// The time in milliseconds in which two spans of the lists or more cover one moment, each list
/// the spans of one session.
fn overlap(of: &[Vec<(i64, i64)>]) -> u64 {
    // At one time an end comes before a start, so two spans that touch do not overlap.
    let mut edges: Vec<(i64, i8)> = of
        .iter()
        .flatten()
        .flat_map(|(from, to)| [(*from, 1), (*to, -1)])
        .collect();
    edges.sort_unstable();
    let (mut live, mut sum, mut last) = (0i64, 0u64, i64::MIN);
    for (at, step) in edges {
        if live >= 2 {
            sum = sum.saturating_add(u64::try_from(at - last).unwrap_or(0));
        }
        live += i64::from(step);
        last = at;
    }
    sum
}

/// Whether two lists of spans cover one moment.
fn meet(a: &[(i64, i64)], b: &[(i64, i64)]) -> bool {
    a.iter()
        .any(|(from, to)| b.iter().any(|(other, end)| from < end && other < to))
}

/// `two-live-sessions`: two sessions of one agent that were live at once for
/// [`OVERLAP_AT_LEAST`] at least in all, as a resume or a later generation makes them. One finding
/// for each agent.
///
/// A session is live from a state that is not `ended` to the next state that is, by its states in
/// the tree, so a resume after its end makes it live again.
///
/// Numbers: `overlap`, `sessions` (those that were live beside another). Agent: the agent.
/// Events: the starts and resumes of those sessions.
pub struct TwoLiveSessions;

impl Detector for TwoLiveSessions {
    fn name(&self) -> &'static str {
        "two-live-sessions"
    }
    fn about(&self) -> Topic {
        Topic::Reliability
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let mut found = Vec::new();
        for node in facts.tree.agents(facts.run) {
            let spans: Vec<(SessionId, Vec<(i64, i64)>)> = facts
                .tree
                .sessions(node.agent.id)
                .into_iter()
                .map(|session| {
                    let states = facts.tree.states(session.id, facts.activity);
                    (session.id, live(&states, facts.at))
                })
                .collect();
            let lists: Vec<Vec<(i64, i64)>> =
                spans.iter().map(|(_, spans)| spans.clone()).collect();
            let overlap = overlap(&lists);
            if overlap < OVERLAP_AT_LEAST {
                continue;
            }
            let met: Vec<SessionId> = spans
                .iter()
                .filter(|(id, mine)| {
                    spans
                        .iter()
                        .any(|(other, theirs)| other != id && meet(mine, theirs))
                })
                .map(|(id, _)| *id)
                .collect();
            let points = met.iter().flat_map(|session| {
                let mut points = of_session(facts, "session.started", *session);
                points.extend(of_session(facts, "session.resumed", *session));
                points
            });
            let numbers = vec![
                span("overlap", overlap),
                count("sessions", met.len() as u64),
            ];
            let finding = Found {
                agent: Some(node.agent.id),
                ..Found::new(self, numbers, points)
            };
            if !finding.events.is_empty() {
                found.push(finding);
            }
        }
        found
    }
}

/// `account-moved`: a session that says it kept the account of the generation before it and runs
/// on another, as `check_kept` of `hive-core` refuses it with the listed accounts of the facts. One
/// finding for each agent.
///
/// Numbers: `sessions` (those that moved). Agent: the agent. Events: the starts of the two
/// generations, and the decision of the placement that says the account was kept.
pub struct AccountMoved;

impl Detector for AccountMoved {
    fn name(&self) -> &'static str {
        "account-moved"
    }
    fn about(&self) -> Topic {
        Topic::Reliability
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let mut found = Vec::new();
        for node in facts.tree.agents(facts.run) {
            let sessions: Vec<&Session> = facts
                .tree
                .sessions(node.agent.id)
                .into_iter()
                .filter(|session| session.started_at <= facts.at)
                .collect();
            let mut moved = 0u64;
            let mut points: Vec<Point> = Vec::new();
            for session in &sessions {
                let before = session
                    .generation
                    .get()
                    .checked_sub(1)
                    .and_then(Generation::new)
                    .and_then(|before| sessions.iter().find(|other| other.generation == before));
                let Some(before) = before else { continue };
                let pair = [(*before).clone(), (*session).clone()];
                if check_kept(&pair, facts.accounts) != Err(AccountError::KeptChanged) {
                    continue;
                }
                moved += 1;
                points.extend(of_session(facts, "session.started", before.id));
                points.extend(of_session(facts, "session.started", session.id));
                let decided = facts
                    .tree
                    .placements(session.id)
                    .last()
                    .and_then(|set| set.0);
                points.extend(decided.filter(|point| point.0 <= facts.at));
            }
            if moved == 0 || points.is_empty() {
                continue;
            }
            found.push(Found {
                agent: Some(node.agent.id),
                ..Found::new(self, vec![count("sessions", moved)], points)
            });
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use hive_core::time::Duration;

    use super::super::time::played::{HEAD, Played, play};
    use super::*;

    /// A run of one session that ends, with the given plays and the given events of Hive.
    fn alone(plays: &str, hive: &str) -> Played {
        play(&format!(
            "{HEAD}sessions:
  - id: dev
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
{plays}      - stop
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
{hive}  - {{ when: dev.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        ))
    }

    /// The one finding of a detector on a log.
    fn one(detector: &dyn Detector, played: &Played) -> Found {
        let mut found = detector.detect(&played.facts());
        assert_eq!(found.len(), 1, "{found:?}");
        let found = found.remove(0);
        found.check().expect("the finding keeps the rules");
        found
    }

    /// The minutes of a duration as a measure.
    fn minutes(count: u64) -> Measure {
        Measure::Duration(Duration::from_millis(count * 60_000).expect("a duration"))
    }

    /// The root agent of the run of a log.
    fn root(played: &Played) -> AgentId {
        played.tree.agents(played.run.id)[0].agent.id
    }

    #[test]
    fn three_requests_retried_or_failed_are_a_finding_and_two_are_not() {
        let plays = "      - usage: { input: 3000, output: 400, takes: 10s }
      - usage: { input: 3000, output: 400, takes: 10s }
      - usage: { input: 3000, output: 400, takes: 10s }
";
        // A request that fails and is retried at the instant of its failure.
        let failed = "  - { when: dev.usage#1, kind: model_request.failed, session: dev, data: { harness_id: null, error: overloaded_error } }
  - { when: dev.usage#1, kind: model_request.retried, session: dev, data: { harness_id: null, attempt: 2 } }
";
        // A request retried twice, the two retries at one instant.
        let twice = "  - { when: dev.usage#2, kind: model_request.retried, session: dev, data: { harness_id: null, attempt: 3 } }
  - { when: dev.usage#2, kind: model_request.retried, session: dev, data: { harness_id: null, attempt: 2 } }
";
        // A request that fails, and is not retried.
        let alone_failed = "  - { when: dev.usage#3, kind: model_request.failed, session: dev, data: { harness_id: null, error: overloaded_error } }
";
        let played = alone(plays, &format!("{failed}{twice}{alone_failed}"));
        let found = one(&Retries, &played);
        assert_eq!(found.number("requests"), Some(Measure::Count(3)));
        assert_eq!(found.number("retried"), Some(Measure::Count(3)));
        assert_eq!(found.number("failed"), Some(Measure::Count(2)));
        assert_eq!(found.number("sessions"), Some(Measure::Count(1)));
        assert_eq!(found.events.len(), 5);
        assert_eq!(found.agent, Some(root(&played)));
        let two = alone(plays, &format!("{failed}{twice}"));
        assert_eq!(Retries.detect(&two.facts()), [], "two requests");
    }

    /// One request that the harness retried three times is one request retried, not three: the
    /// decision and the page say "three requests or more retried or failed".
    #[test]
    fn one_request_retried_three_times_is_one_request() {
        let plays = "      - usage: { input: 3000, output: 400, takes: 10s }
      - usage: { input: 3000, output: 400, takes: 10s }
";
        let retried = "  - { when: dev.usage#1, kind: model_request.retried, session: dev, data: { harness_id: null, attempt: 2 } }
  - { when: dev.usage#1, kind: model_request.retried, session: dev, data: { harness_id: null, attempt: 3 } }
  - { when: dev.usage#1, kind: model_request.retried, session: dev, data: { harness_id: null, attempt: 4 } }
";
        let played = alone(plays, retried);
        assert_eq!(Retries.detect(&played.facts()), [], "one request retried");
    }

    /// Two retries of attempt 3 in one session and turn, with no retry of attempt 2 between them,
    /// are two requests: a retry goes on the request open before it only where its attempt is
    /// greater than that request's last.
    #[test]
    fn two_retries_of_one_attempt_are_two_requests() {
        let plays = "      - usage: { input: 3000, output: 400, takes: 10s }
      - usage: { input: 3000, output: 400, takes: 10s }
      - usage: { input: 3000, output: 400, takes: 10s }
";
        let retried = "  - { when: dev.usage#1, kind: model_request.retried, session: dev, data: { harness_id: null, attempt: 3 } }
  - { when: dev.usage#2, kind: model_request.retried, session: dev, data: { harness_id: null, attempt: 3 } }
";
        let failed = "  - { when: dev.usage#3, kind: model_request.failed, session: dev, data: { harness_id: null, error: overloaded_error } }
";
        let two = alone(plays, retried);
        assert_eq!(retried_requests(&two.facts()).len(), 2, "two requests");
        let played = alone(plays, &format!("{retried}{failed}"));
        let found = one(&Retries, &played);
        assert_eq!(found.number("requests"), Some(Measure::Count(3)));
        assert_eq!(found.number("retried"), Some(Measure::Count(2)));
        assert_eq!(found.number("failed"), Some(Measure::Count(1)));
    }

    /// The plays of a session that calls Bash `ok` times with success and `failed` times with a
    /// failure, and Read twice with a failure.
    fn calls(ok: u32, failed: u32) -> String {
        format!(
            "      - part: {{ name: ok, times: {ok} }}
      - part: {{ name: failed, times: {failed} }}
      - tool: {{ name: Read, input: \"cart.rs\", takes: 1s, fails: true }}
      - tool: {{ name: Read, input: \"cart.rs\", takes: 1s, fails: true }}
"
        )
    }

    /// A run of one session with the parts `ok` and `failed`.
    fn with_calls(plays: &str) -> Played {
        let parts = "parts:
  ok:
    - tool: { name: Bash, input: \"cargo test\", takes: 10s }
  failed:
    - tool: { name: Bash, input: \"cargo test\", takes: 10s, fails: true }
sessions:";
        let text = format!(
            "{HEAD}sessions:
  - id: dev
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
{plays}      - stop
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
  - {{ when: dev.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        );
        play(&text.replacen("sessions:", parts, 1))
    }

    #[test]
    fn a_tool_that_fails_three_times_in_a_fifth_of_its_calls() {
        let played = with_calls(&calls(12, 3));
        let found = one(&ToolFailures, &played);
        assert_eq!(found.number("failures"), Some(Measure::Count(3)));
        assert_eq!(found.number("calls"), Some(Measure::Count(15)));
        assert_eq!(found.number("failure_share"), Some(Measure::Share(200_000)));
        assert_eq!(
            found.subject.as_ref().map(ExternalId::as_str),
            Some("Bash"),
            "Read failed twice, too few"
        );
        assert_eq!(found.events.len(), 3);
        assert_eq!(found.agent, Some(root(&played)));
        assert_eq!(
            ToolFailures.detect(&with_calls(&calls(13, 3)).facts()),
            [],
            "three failures in sixteen calls"
        );
    }

    /// A coordinator that ends, and a worker that never says how it ends.
    fn worker_without_an_end(hive: &str, after: &str) -> Played {
        play(&format!(
            "{HEAD}sessions:
  - id: lead
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
      - usage: {{ input: 3000, output: 400, takes: 10m }}
      - stop
      - end
  - id: dev
    parent: lead
    surfaces: [hook_http]
    starts: 1m
    plays:
      - prompt: \"Change the tests.\"
      - usage: {{ input: 3000, output: 400, takes: 2m }}
      - stop
{after}hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
{hive}  - {{ when: lead.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        ))
    }

    #[test]
    fn a_session_that_ended_lost_is_a_finding() {
        let lost = "  - { when: \"+5m\", kind: session.ended, session: dev, data: { cause: { kind: lost }, harness_id: null } }\n";
        let played = worker_without_an_end(lost, "");
        let found = one(&LostSessions, &played);
        assert_eq!(found.number("lost"), Some(Measure::Count(1)));
        assert_eq!(found.number("sessions"), Some(Measure::Count(2)));
        assert_eq!(found.events.len(), 2, "its start and its end");
        assert_ne!(found.agent, Some(root(&played)), "the worker");
        assert!(found.session.is_some());
        // The harness says later how it ended: that end stands over the one that Hive presumed.
        let ended = worker_without_an_end(lost, "      - pause: 5m\n      - end\n");
        assert_eq!(LostSessions.detect(&ended.facts()), []);
    }

    /// One agent through `rotations` later generations, each started for a cause of `causes`.
    fn rotated(causes: &[&str]) -> Played {
        let plays: String = causes
            .iter()
            .map(|why| {
                format!(
                    "      - usage: {{ input: 3000, output: 400, takes: 2m }}
      - rotate: {{ why: {why}, from: handoff }}
      - prompt: \"Go on from the handoff.\"
"
                )
            })
            .collect();
        alone(
            &format!("{plays}      - usage: {{ input: 3000, output: 400, takes: 2m }}\n"),
            "",
        )
    }

    #[test]
    fn three_later_generations_are_rotations_by_cause() {
        let played = rotated(&["context", "account_limit", "context"]);
        let found = one(&Rotations, &played);
        let names: Vec<&str> = found
            .numbers
            .iter()
            .map(|number| number.name.as_ref())
            .collect();
        assert_eq!(names, ["rotations", "span", "context", "account"]);
        assert_eq!(found.number("rotations"), Some(Measure::Count(3)));
        assert_eq!(found.number("context"), Some(Measure::Count(2)));
        assert_eq!(found.number("account"), Some(Measure::Count(1)));
        assert_eq!(found.number("span"), Some(minutes(6)), "from g1 to g4");
        assert_eq!(found.events.len(), 3, "the starts of g2, g3 and g4");
        assert_eq!(found.agent, Some(root(&played)));
        assert_eq!(
            Rotations.detect(&rotated(&["context", "cache"]).facts()),
            []
        );
    }

    /// A session that rotates once, and where `resumed`, is taken up again at the end of its first
    /// generation.
    fn resumed_at_its_rotation(resumed: bool) -> Played {
        let plays = "      - usage: { input: 3000, output: 400, takes: 2m }
      - stop
      - rotate: { why: context, from: handoff }
      - prompt: \"Go on from the handoff.\"
      - usage: { input: 3000, output: 400, takes: 5m }
";
        let hive = if resumed {
            "  - { when: dev.stop#1, kind: session.resumed, session: dev, data: { rotation: null, placement: null } }\n"
        } else {
            ""
        };
        alone(plays, hive)
    }

    #[test]
    fn a_resume_of_the_generation_before_makes_two_live_sessions() {
        let played = resumed_at_its_rotation(true);
        let found = one(&TwoLiveSessions, &played);
        assert_eq!(
            found.number("overlap"),
            Some(minutes(5)),
            "g1 is live again from 2m, beside g2 until the end at 7m"
        );
        assert_eq!(found.number("sessions"), Some(Measure::Count(2)));
        assert_eq!(found.events.len(), 3, "two starts and the resume");
        assert_eq!(found.agent, Some(root(&played)));
        assert_eq!(
            TwoLiveSessions.detect(&resumed_at_its_rotation(false).facts()),
            [],
            "a rotation alone: g1 ends where g2 starts"
        );
    }

    /// A session that rotates for the limit of its account, its second generation placed on the
    /// account `then` with the account kept.
    fn kept_on(then: &str) -> Played {
        let placed = |prompt: &str, account: &str, kept: &str| {
            format!(
                "  - when: dev.prompt#{prompt}
    kind: placement.decided
    session: dev
    data:
      placement:
        harness: hive-fake
        node: \"${{node}}\"
        workspace: \"${{workspace}}\"
        tier: standard
        model: sonnet-5.5
        effort: high
        account: {{ kind: listed, account: \"${{account:{account}}}\" }}
        reason: {{ harness: {{ kind: {kept} }}, tier: {{ kind: role, role: developer }}, downgraded_from: null, account: {{ kind: {kept} }}, node: {{ kind: {kept} }}, workspace: {{ kind: {kept} }} }}
      level: enforce
"
            )
        };
        let first = placed("1", "a", "default").replace(
            "account: { kind: default }, node: { kind: default }, workspace: { kind: default }",
            "account: { kind: priority }, node: { kind: fit }, workspace: { kind: made }",
        );
        let second = placed("2", then, "kept");
        let plays = "      - usage: { input: 3000, output: 400, takes: 2m }
      - rotate: { why: account_limit, from: handoff }
      - prompt: \"Go on from the handoff.\"
      - usage: { input: 3000, output: 400, takes: 2m }
";
        let text = format!(
            "{HEAD}sessions:
  - id: dev
    run: one
    model: sonnet-5.5
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
{plays}      - stop
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
{first}{second}  - {{ when: dev.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        );
        play(&text.replacen("  zone: UTC\n", "  zone: UTC\n  accounts: [a, b]\n", 1))
    }

    #[test]
    fn a_session_that_kept_its_account_and_runs_on_another() {
        let played = kept_on("b");
        let found = one(&AccountMoved, &played);
        assert_eq!(found.number("sessions"), Some(Measure::Count(1)));
        assert_eq!(
            found.events.len(),
            3,
            "the starts of g1 and g2, and the decision that kept the account"
        );
        assert_eq!(found.agent, Some(root(&played)));
        assert_eq!(AccountMoved.detect(&kept_on("a").facts()), []);
    }
}
