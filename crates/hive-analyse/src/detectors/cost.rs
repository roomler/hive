//! The detectors of cost: a coordinator that costs the most, a large opening block, cold starts
//! and their price, a cost far above the norm of its place, a tier that the shadow rules of the
//! router would have placed lower, and requests that no row of the price table prices.
//!
//! Every sum is the projection of cost's (block B10), with the same prices and the same lines as
//! the cards, so a finding and a card never disagree. A request whose cost is unknown is counted
//! apart and never as nothing: a finding that rests on a sum of money says how many requests it
//! leaves out (`unpriced`). Money is summed in whole micro-dollars, and a share is taken by the
//! long division of the projection ([`per_million`]), so no amount passes through a float.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::cost::{Money, PriceTable, TokenClass};
use hive_core::event::placement::Level;
use hive_core::finding::Topic;
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::placement::DialSetting;
use hive_core::spine::{Agent, AgentRole};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::cache::clock::Clock;
use hive_store::projections::cost::amounts::Amounts;
use hive_store::projections::cost::measures::per_million;
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::cost::{Chain, Cost, Request};

use super::index::Point;
use super::{Detector, Facts};
use crate::findings::{EVIDENCE_MOST, Found, Measure, Number};
use crate::norms;

/// A coordinator's share of the cost of its run at or above which the coordinator that is the
/// largest single line is a finding, in parts per million.
pub const SHARE_AT_LEAST: u32 = 250_000;

/// The workers a run has at least for a coordinator's share to be a finding: with fewer, the
/// coordinator does the work.
pub const LEAST_WORKERS: usize = 2;

/// The prompt of the first request of a worker session at or above which it is a large opening
/// block, in tokens: input, cache reads and cache writes.
pub const OPENING_AT_LEAST: u64 = 50_000;

/// The worker sessions of a run with a large opening block at least for it to be a finding.
pub const LEAST_OPENINGS: usize = 3;

/// The cold starts of a session after the first write of their model at least for them to be a
/// finding.
pub const LEAST_COLD: u64 = 1;

/// How many times the median of its norm a cost is at least to be a finding.
pub const NORM_TIMES: u64 = 2;

/// The saving of a run at the tiers of its shadow decisions at least for it to be a finding, in
/// micro-dollars.
pub const SAVING_AT_LEAST: u64 = 1_000_000;

/// The detectors of this module.
pub const ALL: &[&dyn Detector] = &[
    &CoordinatorShare,
    &OpeningBlock,
    &ColdStart,
    &CostAboveNorm,
    &ShadowTier,
    &Unpriced,
];

/// What the detectors of cost read of one run: its agents and its sessions, joined to the tree as
/// the cards join them ([`Spine`]), what each agent spent, and its requests, read from the chains
/// of the sessions of the run alone.
///
/// A pass reads it once ([`Spent::of`]) and gives it to every detector in the facts of the run
/// ([`Facts::spent`]), and the norms take the measures of the run from it (`norms::Measured`). What
/// an agent spent is what its lines of cost hold (`Cost::lines`), which the cards sum: of a session
/// of the run that ran with a placement, each part of its chain counts under the agent that
/// [`Spine::counts_under`] gives, where that agent is of the run and the line can name the model of
/// the part. A test holds the two equal on every log.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Spent {
    /// The agents of the run, in the order of the tree.
    pub agents: Vec<Agent>,
    /// The sessions of the run, each with the agent it stands under.
    pub sessions: BTreeMap<SessionId, AgentId>,
    /// What each agent of the run spent, of those that made a request.
    pub by_agent: BTreeMap<AgentId, Amounts>,
    /// Every request of the sessions of the run, by session and then by point.
    pub asked: Vec<Asked>,
}

/// One request of a run, with the session it was made in and the agent it counts under.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Asked {
    /// Its session.
    pub session: SessionId,
    /// The agent it counts under, `None` where its session does not count.
    pub agent: Option<AgentId>,
    /// Where it stands in its session.
    pub point: Point,
}

impl Spent {
    /// What a run spent, read from the chains of the sessions of the run alone.
    pub fn of(spine: &Spine<'_>, cost: &Cost, run: RunId) -> Self {
        let agents: Vec<Agent> = spine.agents_of(run).into_iter().cloned().collect();
        let sessions: BTreeMap<SessionId, AgentId> = agents
            .iter()
            .flat_map(|agent| {
                spine
                    .sessions_of(agent.id)
                    .into_iter()
                    .map(|session| (session.id, agent.id))
            })
            .collect();
        let of_run = |agent: AgentId| spine.agent(agent).is_some_and(|(_, of)| of.id == run);
        let mut by_agent: BTreeMap<AgentId, Amounts> = BTreeMap::new();
        let mut asked = Vec::new();
        let mut chains = 0;
        for session in sessions.keys() {
            let Some(chain) = cost.chain(*session) else {
                continue;
            };
            chains += 1;
            // A session that ran with no placement has no line: what it spent waits.
            let placed = !spine.placements(*session).is_empty();
            for ((envelope, _, model), sums) in &chain.parts {
                let named = model.clone().map(DialSetting::try_from).transpose().is_ok();
                let counts = spine
                    .counts_under(*envelope, *session)
                    .filter(|agent| of_run(*agent));
                if let (true, true, Some(agent)) = (placed, named, counts) {
                    by_agent.entry(agent).or_default().add(&sums.amounts);
                }
            }
            for (point, request) in &chain.requests {
                asked.push(Asked {
                    session: *session,
                    agent: spine.counts_under(request.agent, *session),
                    point: *point,
                });
            }
        }
        read(chains);
        Self {
            agents,
            sessions,
            by_agent,
            asked,
        }
    }

    /// Whether an agent is a root of the run: it has no parent.
    pub fn is_root(&self, agent: AgentId) -> bool {
        self.agents
            .iter()
            .any(|known| known.id == agent && known.parent.is_none())
    }

    /// The role of an agent of the run.
    pub fn role(&self, agent: AgentId) -> Option<AgentRole> {
        self.agents
            .iter()
            .find(|known| known.id == agent)
            .and_then(|known| known.role.clone())
    }

    /// The sessions of an agent of the run.
    pub fn sessions_of(&self, agent: AgentId) -> impl Iterator<Item = SessionId> + '_ {
        self.sessions
            .iter()
            .filter(move |(_, of)| **of == agent)
            .map(|(session, _)| *session)
    }

    /// Every request of the sessions of the run, with the request as the projection of cost keeps
    /// it, by session and then by point.
    pub fn requests<'s, 'c>(
        &'s self,
        cost: &'c Cost,
    ) -> impl Iterator<Item = (&'s Asked, &'c Request)> {
        self.asked.iter().filter_map(move |asked| {
            let request = cost.chain(asked.session)?.requests.get(&asked.point)?;
            Some((asked, request))
        })
    }

    /// The share of the run's cost that its coordinator spent: the money of its root agents
    /// against the money of the run, in parts per million, as the measure of the cards
    /// (`measures::coordinator_share`) takes it. `None` where the run spent nothing that is
    /// priced.
    pub fn coordinator_share(&self) -> Option<u32> {
        let (mut part, mut whole) = (0_u128, 0_u128);
        for (agent, amounts) in &self.by_agent {
            whole = whole.saturating_add(amounts.money);
            if self.is_root(*agent) {
                part = part.saturating_add(amounts.money);
            }
        }
        per_million(part, whole)
    }
}

// What `Spent::of` read: how many times it ran and how many chains it read, counted for the tests
// alone, which hold that a pass reads it once and reads the chains of the run alone.
#[cfg(test)]
thread_local! {
    pub(crate) static READ: core::cell::Cell<(u64, u64)> = const { core::cell::Cell::new((0, 0)) };
}

/// Counts one reading of what a run spent and the chains it read, for the tests.
#[cfg(test)]
fn read(chains: u64) {
    READ.with(|read| {
        let (times, read_before) = read.get();
        read.set((times + 1, read_before + chains));
    });
}

/// Counts nothing outside the tests.
#[cfg(not(test))]
fn read(_chains: u64) {}

/// A number of a finding.
fn number(name: &'static str, value: Measure) -> Number {
    Number::new(name, value)
}

/// An amount of micro-dollars as money, `None` past what an amount holds.
fn money(micros: u128) -> Option<Money> {
    Money::from_micros(u64::try_from(micros).ok()?).ok()
}

/// A count of tokens as a measure, the most there is past it.
fn tokens(count: u128) -> Measure {
    Measure::Tokens(u64::try_from(count).unwrap_or(u64::MAX))
}

/// A count of things as a measure.
fn count(n: usize) -> Measure {
    Measure::Count(u64::try_from(n).unwrap_or(u64::MAX))
}

/// What the cache reads of a request cost, in millionths of a micro-dollar: its tokens read from
/// the cache times the price of the row that priced them in its cost, the row of the class at its
/// own time, conditions and prompt (`PriceTable::row`, by which `PriceTable::cost` prices each
/// class). Nothing for a request whose cost is unknown, which every sum of money leaves out.
fn cache_reads(prices: &PriceTable, at: Timestamp, request: &Request) -> u128 {
    let (Some(model), Ok(_)) = (&request.model, &request.cost) else {
        return 0;
    };
    let read = request.tokens.cache_read.get();
    if read == 0 {
        return 0;
    }
    match prices.row(
        model,
        TokenClass::CacheRead {},
        at,
        &request.billing.conditions,
        request.tokens.prompt(),
    ) {
        Ok(Some(row)) => u128::from(read) * u128::from(row.per_million.micros()),
        _ => 0,
    }
}

/// `coordinator-share`: the coordinator is the largest single line of cost of its run, the run
/// has [`LEAST_WORKERS`] workers at least, and its share is [`SHARE_AT_LEAST`] at least.
///
/// The coordinator is the root agent of the run, and an agent's line is the sum of its lines of
/// cost: the agent card's. The share is the projection's measure of the run
/// (`measures::coordinator_share`), which the cards show. Numbers: `share`, `cost`,
/// `cache_read_share` (of its cost: the cache reads of its requests, each priced by the row that
/// priced them), `requests`, `compactions`, `peak_context` (the greatest prompt of its sessions,
/// where one is known) and `unpriced` (its requests of unknown cost). A run in which a request of
/// another agent is of unknown cost is no finding: that request may cost anything, so the line
/// that is the largest cannot be shown. Agent: the coordinator. Events: its
/// [`EVIDENCE_MOST`] costliest requests, the costliest first and then by their points, and it
/// rests on every request of it.
pub struct CoordinatorShare;

impl Detector for CoordinatorShare {
    fn name(&self) -> &'static str {
        "coordinator-share"
    }
    fn about(&self) -> Topic {
        Topic::Cost
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        self.found(facts, &facts.spent).into_iter().collect()
    }
}

impl CoordinatorShare {
    /// The finding of a run, where there is one.
    fn found(&self, facts: &Facts<'_>, spent: &Spent) -> Option<Found> {
        let workers = spent
            .agents
            .iter()
            .filter(|agent| agent.parent.is_some())
            .count();
        if workers < LEAST_WORKERS {
            return None;
        }
        let by_agent = &spent.by_agent;
        // The largest line, the first in the order of the tree of two alike: a parent stands
        // before its children, so a coordinator that ties with a worker is the largest.
        let mut largest: Option<(AgentId, u128)> = None;
        for agent in &spent.agents {
            let spent_by = by_agent.get(&agent.id).map_or(0, |amounts| amounts.money);
            if largest.is_none_or(|(_, most)| spent_by > most) {
                largest = Some((agent.id, spent_by));
            }
        }
        let (coordinator, most) = largest?;
        if most == 0 || !spent.is_root(coordinator) {
            return None;
        }
        // A request of another agent whose cost is unknown may cost anything, so neither the
        // largest line nor the share can be shown. Those of the coordinator only add to it: the
        // share is then at least the one stated, and they are counted in `unpriced`.
        let unknown_elsewhere = by_agent
            .iter()
            .any(|(agent, amounts)| *agent != coordinator && amounts.unpriced > 0);
        if unknown_elsewhere {
            return None;
        }
        let share = spent.coordinator_share()?;
        if share < SHARE_AT_LEAST {
            return None;
        }
        let amounts = by_agent.get(&coordinator)?;
        let mut costliest: Vec<(Option<u64>, Point)> = Vec::new();
        let mut read_back: u128 = 0;
        for (asked, request) in spent.requests(facts.cost) {
            if asked.agent != Some(coordinator) {
                continue;
            }
            let cost = request.cost.as_ref().ok().map(|cost| cost.micros());
            costliest.push((cost, asked.point));
            read_back =
                read_back.saturating_add(cache_reads(facts.cost.prices(), asked.point.0, request));
        }
        let rests_on = costliest.len() as u64;
        costliest.sort_by_key(|(cost, point)| {
            (
                core::cmp::Reverse(cost.is_some()),
                core::cmp::Reverse(cost.unwrap_or(0)),
                *point,
            )
        });
        let named = costliest
            .into_iter()
            .take(EVIDENCE_MOST)
            .map(|(_, point)| point);
        let sessions: Vec<SessionId> = spent.sessions_of(coordinator).collect();
        let compactions: u64 = sessions
            .iter()
            .map(|session| facts.cost.compactions(*session))
            .sum();
        let peak = sessions
            .iter()
            .filter_map(|session| facts.cost.peak(*session))
            .map(|peak| peak.get())
            .max();
        let whole = amounts.money.saturating_mul(1_000_000);
        let mut numbers = vec![
            number("share", Measure::Share(share)),
            number("cost", Measure::Money(money(amounts.money)?)),
            number(
                "cache_read_share",
                Measure::Share(per_million(read_back, whole).unwrap_or(0)),
            ),
            number("requests", Measure::Count(amounts.requests)),
            number("compactions", Measure::Count(compactions)),
        ];
        if let Some(peak) = peak {
            numbers.push(number("peak_context", Measure::Tokens(peak)));
        }
        numbers.push(number("unpriced", Measure::Count(amounts.unpriced)));
        Some(Found {
            agent: Some(coordinator),
            role: spent.role(coordinator),
            rests_on,
            ..Found::new(self, numbers, named)
        })
    }
}

/// The first request of a session that this build reads, with the prompts of the requests after
/// it, in the order of their points.
fn opening(chain: &Chain) -> Option<(Point, u128, Vec<u128>)> {
    let mut read = chain
        .requests
        .iter()
        .filter(|(_, request)| request.model.is_some());
    let (first, request) = read.next()?;
    let later = read.map(|(_, later)| later.tokens.prompt()).collect();
    Some((*first, request.tokens.prompt(), later))
}

/// `opening-block`: [`LEAST_OPENINGS`] worker sessions at least whose first request's prompt is
/// [`OPENING_AT_LEAST`] tokens at least.
///
/// A worker session is a session of an agent of the run that has a parent, and its first request
/// is the first that this build reads. Each later request of such a session sends the opening
/// again, or as much of it as its prompt holds. Numbers: `median_opening` (tokens, of the large
/// openings, by [`norms::median`]), `sessions`, `requests` (the later requests of those
/// sessions, which resent it), `resent` (tokens: the sum over them of the smaller of the opening
/// and their prompt) and `resent_share` (of the prompt tokens of every worker session of the
/// run). Events: the first request of each.
pub struct OpeningBlock;

impl Detector for OpeningBlock {
    fn name(&self) -> &'static str {
        "opening-block"
    }
    fn about(&self) -> Topic {
        Topic::Cost
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let spent = &facts.spent;
        let mut openings: Vec<(Point, u64)> = Vec::new();
        let (mut resent, mut resending, mut prompts) = (0_u128, 0_usize, 0_u128);
        for (session, agent) in &spent.sessions {
            if spent.is_root(*agent) {
                continue;
            }
            let Some((first, size, later)) = facts.cost.chain(*session).and_then(opening) else {
                continue;
            };
            prompts = later
                .iter()
                .fold(prompts.saturating_add(size), |sum, prompt| {
                    sum.saturating_add(*prompt)
                });
            if size < u128::from(OPENING_AT_LEAST) {
                continue;
            }
            openings.push((first, u64::try_from(size).unwrap_or(u64::MAX)));
            resending += later.len();
            resent = later
                .iter()
                .fold(resent, |sum, prompt| sum.saturating_add(size.min(*prompt)));
        }
        if openings.len() < LEAST_OPENINGS {
            return Vec::new();
        }
        let mut sizes: Vec<u64> = openings.iter().map(|(_, size)| *size).collect();
        sizes.sort_unstable();
        let Some(median) = norms::median(&sizes) else {
            return Vec::new();
        };
        let numbers = vec![
            number("median_opening", Measure::Tokens(median)),
            number("sessions", count(openings.len())),
            number("requests", count(resending)),
            number("resent", tokens(resent)),
            number(
                "resent_share",
                Measure::Share(per_million(resent, prompts).unwrap_or(0)),
            ),
        ];
        vec![Found::new(
            self,
            numbers,
            openings.into_iter().map(|(point, _)| point),
        )]
    }
}

/// The cause of a cold start, as the clock of the cache before it says.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum ColdCause {
    /// The pause before it outlived the cache.
    Pause,
    /// The session compacted its context before it.
    Compaction,
    /// Nothing that the events say.
    Unknown,
}

impl ColdCause {
    /// The name of its count among the numbers of a finding.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::Compaction => "compaction",
            Self::Unknown => "unknown",
        }
    }
}

/// The cause of a cold start at a time, from the clock of the cache of its model after the last use
/// of that model before it, and whether the session compacted its context since that use.
///
/// A request at or after the time that clock goes cold (`Clock::cold_at`) comes after a pause
/// that the cache did not outlive: the pause is the cause, whatever else came. Short of that, a
/// compaction since the last use is the cause: the conversation was rewritten. Otherwise the events
/// say nothing. Requests of another model between say nothing of it, since the projection keeps one
/// clock for each model of a session and a change of model is no cause of its own. A cold start
/// with no clock before it has no cause that the clock says.
pub fn cause(at: Timestamp, clock: Option<Clock>, compacted: bool) -> ColdCause {
    match clock {
        Some(clock) if !clock.warm_at(at) => ColdCause::Pause,
        Some(_) if compacted => ColdCause::Compaction,
        _ => ColdCause::Unknown,
    }
}

/// One cold start of a session after the first write of its model.
struct Cold {
    /// Where it stands.
    point: Point,
    /// The pause before it: the time since the last use of its model in its session.
    pause: Duration,
    /// Its cause.
    cause: ColdCause,
}

/// The cold starts of a chain after the first write of their model, in the order of their points.
fn colds(chain: &Chain) -> Vec<Cold> {
    let mut written: BTreeSet<&str> = BTreeSet::new();
    let mut colds = Vec::new();
    for (point, request) in &chain.requests {
        let Some(model) = &request.model else {
            continue;
        };
        if request.cold && written.contains(model.as_str()) {
            // The last use of the model, whatever requests of other models came after it.
            let last = chain
                .requests
                .range(..*point)
                .rev()
                .find(|(_, earlier)| earlier.model.as_ref() == Some(model));
            let clock = last.and_then(|(_, earlier)| earlier.clock);
            let pause = last
                .and_then(|(earlier, _)| point.0.since(earlier.0))
                .unwrap_or(Duration::ZERO);
            // A compaction since the last use of the clock: its time and the lifetime pass the
            // time that the clock went cold, which is the last use and the lifetime.
            let compacted = clock.is_some_and(|clock| {
                chain.compactions.range(..*point).any(|((at, _), _)| {
                    at.checked_add(clock.lifetime.duration())
                        .is_none_or(|end| end >= clock.cold_at)
                })
            });
            colds.push(Cold {
                point: *point,
                pause,
                cause: cause(point.0, clock, compacted),
            });
        }
        if !request.tokens.cache_write.is_empty() {
            written.insert(model.as_str());
        }
    }
    colds
}

/// `cold-start`: requests after the first write of their model in their session that found the
/// cache of that model cold and wrote it again, [`LEAST_COLD`] at least in a session, one finding
/// for each session.
///
/// A request is cold as the projection of cost's clock says (`Request::cold`); the first write of
/// a model in a session is always cold, and is the price of the session's start. The cause of each
/// is [`cause`]. Numbers: `cold_starts`, `cost` (of those whose cost is known), `rewritten`
/// (tokens written to the cache), `longest_pause` (the longest time since the last use of the
/// model of one of them, in its session), a count of each cause that came (`pause`,
/// `compaction`, `unknown`) and `unpriced`. Agent and session: the session's. Events: the cold
/// requests.
pub struct ColdStart;

impl Detector for ColdStart {
    fn name(&self) -> &'static str {
        "cold-start"
    }
    fn about(&self) -> Topic {
        Topic::Cost
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let spent = &facts.spent;
        let mut found = Vec::new();
        for (session, agent) in &spent.sessions {
            let Some(chain) = facts.cost.chain(*session) else {
                continue;
            };
            let colds = colds(chain);
            if (colds.len() as u64) < LEAST_COLD {
                continue;
            }
            let (mut paid, mut unpriced, mut rewritten) = (0_u128, 0_u64, 0_u128);
            let mut causes: BTreeMap<ColdCause, u64> = BTreeMap::new();
            for cold in &colds {
                let Some(request) = chain.requests.get(&cold.point) else {
                    continue;
                };
                match &request.cost {
                    Ok(cost) => paid = paid.saturating_add(u128::from(cost.micros())),
                    Err(_) => unpriced += 1,
                }
                rewritten = request
                    .tokens
                    .cache_write
                    .iter()
                    .fold(rewritten, |sum, write| {
                        sum.saturating_add(u128::from(write.tokens.get()))
                    });
                *causes.entry(cold.cause).or_default() += 1;
            }
            let longest = colds
                .iter()
                .map(|cold| cold.pause)
                .max()
                .unwrap_or(Duration::ZERO);
            let Some(paid) = money(paid) else {
                continue;
            };
            let mut numbers = vec![
                number("cold_starts", count(colds.len())),
                number("cost", Measure::Money(paid)),
                number("rewritten", tokens(rewritten)),
                number("longest_pause", Measure::Duration(longest)),
            ];
            numbers.extend(
                causes
                    .into_iter()
                    .map(|(cause, n)| number(cause.name(), Measure::Count(n))),
            );
            numbers.push(number("unpriced", Measure::Count(unpriced)));
            found.push(Found {
                agent: Some(*agent),
                role: spent.role(*agent),
                session: Some(*session),
                ..Found::new(self, numbers, colds.iter().map(|cold| cold.point))
            });
        }
        found
    }
}

/// `cost-above-norm`: an agent whose cost per session is [`NORM_TIMES`] the median of its place's
/// norm at least, and above the ninth decile of that norm, where the norm stands on enough runs
/// (`norms::LEAST_RUNS`) and its median is more than nothing.
///
/// The cost of an agent is the sum of its lines, over its sessions in the tree; the norm of its
/// place is `cost_per_session` of [`Facts::norms`]. Its requests of unknown cost only add to it,
/// so the cost stated is the least it spent, and they are counted in `unpriced`. Numbers:
/// `cost_per_session`, `norm_median`, `norm_ninth_decile`, `norm_runs`, `sessions`, `unpriced`.
/// Agent, role and step: the agent's. Events: its sessions' starts; where the index holds none of
/// them, nothing is found, since nothing could be shown.
pub struct CostAboveNorm;

impl Detector for CostAboveNorm {
    fn name(&self) -> &'static str {
        "cost-above-norm"
    }
    fn about(&self) -> Topic {
        Topic::Cost
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let Some(run) = facts.tree.run(facts.run) else {
            return Vec::new();
        };
        let spent = &facts.spent;
        let by_agent = &spent.by_agent;
        let mut found = Vec::new();
        for agent in &spent.agents {
            let Some(norm) = facts.norms.of(run, agent, norms::COST_PER_SESSION) else {
                continue;
            };
            let sessions: BTreeSet<SessionId> = spent.sessions_of(agent.id).collect();
            let (paid, unpriced) = by_agent
                .get(&agent.id)
                .map_or((0, 0), |amounts| (amounts.money, amounts.unpriced));
            let Some(per_session) = paid.checked_div(sessions.len() as u128) else {
                continue;
            };
            let median = u128::from(norm.median);
            let far = norm.median > 0
                && per_session >= median.saturating_mul(u128::from(NORM_TIMES))
                && per_session > u128::from(norm.ninth_decile);
            if !far {
                continue;
            }
            let starts = facts
                .index
                .of_kind("session.started")
                .filter(|seen| {
                    seen.session
                        .is_some_and(|session| sessions.contains(&session))
                })
                .map(|seen| seen.point)
                .collect::<Vec<Point>>();
            if starts.is_empty() {
                continue;
            }
            let (Some(per_session), Some(median), Some(decile)) = (
                money(per_session),
                money(median),
                money(u128::from(norm.ninth_decile)),
            ) else {
                continue;
            };
            let numbers = vec![
                number("cost_per_session", Measure::Money(per_session)),
                number("norm_median", Measure::Money(median)),
                number("norm_ninth_decile", Measure::Money(decile)),
                number("norm_runs", Measure::Count(u64::from(norm.runs))),
                number("sessions", count(sessions.len())),
                number("unpriced", Measure::Count(unpriced)),
            ];
            found.push(Found {
                agent: Some(agent.id),
                role: agent.role.clone(),
                step: norms::step_of(run, agent),
                ..Found::new(self, numbers, starts)
            });
        }
        found
    }
}

/// `shadow-tier`: sessions whose shadow decision would have cost less than they did, with a
/// saving of [`SAVING_AT_LEAST`] at least over the run.
///
/// The sessions are those of the run with a `placement.decided` at the level `shadow`, and what
/// each would have cost comes through the seam to the router ([`Facts::shadow`]), over the
/// requests priced on both sides. A session that the decided tier would have made dearer, or as
/// dear, is no saving and is left out. Numbers: `saving`, `measured`, `predicted` (each the sum
/// over the sessions that save), `sessions`, `left_out` (their requests priced on one side
/// alone). Events: their shadow decisions. Silent while the seam to the router is empty.
pub struct ShadowTier;

impl Detector for ShadowTier {
    fn name(&self) -> &'static str {
        "shadow-tier"
    }
    fn about(&self) -> Topic {
        Topic::Cost
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let Some(shadow) = facts.shadow else {
            return Vec::new();
        };
        let spent = &facts.spent;
        let mut decided: BTreeMap<SessionId, Vec<Point>> = BTreeMap::new();
        for decision in facts.decisions.newest_first() {
            if decision.decided.level == Level::Shadow
                && spent.sessions.contains_key(&decision.session)
            {
                decided
                    .entry(decision.session)
                    .or_default()
                    .push((decision.at, decision.id));
            }
        }
        let (mut measured, mut predicted, mut left_out) = (0_u128, 0_u128, 0_u64);
        let mut sessions = 0_usize;
        let mut points = Vec::new();
        for (session, decisions) in decided {
            let Some(prediction) = shadow.predicted(session) else {
                continue;
            };
            if prediction.predicted >= prediction.measured {
                continue;
            }
            measured = measured.saturating_add(u128::from(prediction.measured.micros()));
            predicted = predicted.saturating_add(u128::from(prediction.predicted.micros()));
            left_out = left_out.saturating_add(prediction.left_out);
            sessions += 1;
            points.extend(decisions);
        }
        let saving = measured.saturating_sub(predicted);
        if saving < u128::from(SAVING_AT_LEAST) {
            return Vec::new();
        }
        let (Some(saving), Some(measured), Some(predicted)) =
            (money(saving), money(measured), money(predicted))
        else {
            return Vec::new();
        };
        let numbers = vec![
            number("saving", Measure::Money(saving)),
            number("measured", Measure::Money(measured)),
            number("predicted", Measure::Money(predicted)),
            number("sessions", count(sessions)),
            number("left_out", Measure::Count(left_out)),
        ];
        vec![Found::new(self, numbers, points)]
    }
}

/// `unpriced`: requests of the run whose cost is unknown, one finding for each spelling of a
/// model that the price table does not price, and one for the requests that this build does not
/// read. The spelling is the subject of the finding, and the requests that this build does not
/// read have none.
///
/// Numbers: `requests`, `sessions`. Events: the requests.
pub struct Unpriced;

impl Detector for Unpriced {
    fn name(&self) -> &'static str {
        "unpriced"
    }
    fn about(&self) -> Topic {
        Topic::Cost
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let spent = &facts.spent;
        let mut by_model: BTreeMap<Option<&str>, (Vec<Point>, BTreeSet<SessionId>)> =
            BTreeMap::new();
        for (asked, request) in spent.requests(facts.cost) {
            if request.cost.is_ok() {
                continue;
            }
            let model = request.model.as_ref().map(DialSetting::as_str);
            let (points, sessions) = by_model.entry(model).or_default();
            points.push(asked.point);
            sessions.insert(asked.session);
        }
        by_model
            .into_iter()
            .map(|(model, (points, sessions))| {
                let numbers = vec![
                    number("requests", count(points.len())),
                    number("sessions", count(sessions.len())),
                ];
                Found {
                    subject: model.and_then(|model| ExternalId::try_from(model.to_owned()).ok()),
                    ..Found::new(self, numbers, points)
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::cost::{CacheLifetime, PriceTable};
    use hive_core::spine::Run;
    use hive_store::contract::{
        MemoryStore, Projection, Store as _, StoreId, Writer as _, rebuild,
    };
    use hive_store::projections::cost::day::Zone;
    use hive_store::projections::cost::measures::coordinator_share;
    use hive_store::projections::time::Time;
    use hive_store::projections::tree::Tree;
    use hive_store::projections::tree::activity::Activity;
    use hive_store::projections::tree::decisions::Decisions;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::bench;

    use super::*;
    use crate::detectors::index::Index;
    use crate::norms::Norms;

    /// The projections of a sample of the kit, as the daemon folds them.
    struct World {
        store: MemoryStore,
        tree: Tree,
        activity: Activity,
        decisions: Decisions,
        cost: Cost,
        time: Time,
    }

    /// A projection rebuilt from every event of a store.
    fn rebuilt<P: Projection>(mut projection: P, store: &MemoryStore) -> P {
        rebuild(&mut projection, &store.reader()).expect("the store in memory reads");
        projection
    }

    /// The bench's prices, from the start of time.
    fn prices() -> PriceTable {
        bench::prices(Timestamp::MIN)
    }

    impl World {
        /// The world of a sample.
        fn of(sample: Sample) -> Self {
            Self::with(sample, |texts| texts)
        }

        /// The world of a sample with its texts changed.
        fn with(sample: Sample, change: impl FnOnce(Vec<String>) -> Vec<String>) -> Self {
            let log = sample.read().expect("the sample reads");
            let zone = Zone::named(&log.views.installation.zone).expect("the zone of the log");
            let at = Timestamp::from_unix_millis(0).expect("a time");
            let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [4; 10])));
            store
                .append(change(log.texts))
                .expect("the store in memory appends");
            Self {
                tree: rebuilt(Tree::default(), &store),
                activity: rebuilt(Activity::default(), &store),
                decisions: rebuilt(Decisions::default(), &store),
                cost: rebuilt(Cost::new(prices(), zone), &store),
                time: rebuilt(Time::default(), &store),
                store,
            }
        }

        /// The first run of the world, and its index.
        fn run(&self) -> (Run, Index) {
            let run = self.tree.runs()[0].clone();
            let index =
                Index::read(&self.tree, run.id, &self.store.reader()).expect("the store reads");
            (run, index)
        }

        /// The facts of a run, with no norms and no seams.
        fn facts<'a>(&'a self, run: &Run, norms: &'a Norms, index: &'a Index) -> Facts<'a> {
            Facts {
                run: run.id,
                project: run.project,
                at: crate::detectors::facts::at(run, index),
                tree: &self.tree,
                activity: &self.activity,
                decisions: &self.decisions,
                cost: &self.cost,
                time: &self.time,
                accounts: &[],
                norms,
                index,
                spent: Spent::of(&Spine::of(&self.tree), &self.cost, run.id),
                shadow: None,
                given: None,
            }
        }
    }

    fn millis(n: u64) -> Duration {
        Duration::from_millis(n).expect("a duration")
    }

    #[test]
    fn the_coordinator_cost_is_its_lines() {
        let world = World::of(Sample::Ep7);
        let (run, index) = world.run();
        let norms = Norms::none();
        let facts = world.facts(&run, &norms, &index);
        let found = CoordinatorShare.detect(&facts);
        assert_eq!(found.len(), 1, "the coordinator of ep-7: {found:?}");
        let found = &found[0];
        found.check().expect("the finding keeps the rules");

        // The sums of the card: the coordinator's lines, and the measure of the run.
        let spine = Spine::of(&world.tree);
        let lines = world.cost.lines(&spine, &[]).lines;
        let coordinator = found.agent.expect("the finding names the coordinator");
        let node = world
            .tree
            .agent(coordinator)
            .expect("the agent is in the tree");
        assert_eq!(node.agent.parent, None, "the coordinator is a root");
        let mut of_coordinator = Amounts::default();
        for line in lines.iter().filter(|line| line.agent == coordinator) {
            of_coordinator.add(&line.amounts);
        }
        assert_eq!(
            found.number("cost"),
            Some(Measure::Money(of_coordinator.money().expect("an amount"))),
            "the cost is the sum of the coordinator's lines"
        );
        assert_eq!(
            found.number("share"),
            coordinator_share(&lines, &spine, run.id).map(Measure::Share),
            "the share is the measure that the cards show"
        );
        assert_eq!(found.number("requests"), Some(Measure::Count(664)));
        assert_eq!(found.number("compactions"), Some(Measure::Count(6)));
        assert_eq!(found.number("unpriced"), Some(Measure::Count(0)));
        assert_eq!(found.rests_on, 664, "it rests on every request");
        assert_eq!(found.events.len(), EVIDENCE_MOST);

        // The cache reads, priced at the kit's price of a cache read of the model.
        let mut read = 0_u128;
        let mut costs: Vec<(Point, u64)> = Vec::new();
        for session in world.tree.sessions(coordinator) {
            let chain = world
                .cost
                .chain(session.id)
                .expect("the session has requests");
            for (point, request) in &chain.requests {
                read += u128::from(request.tokens.cache_read.get());
                costs.push((*point, request.cost.clone().expect("priced").micros()));
            }
        }
        let opus = bench::MODELS
            .iter()
            .find(|model| model.name == "opus-5.5")
            .expect("the kit prices opus-5.5");
        let millionths = read * u128::from(opus.cache_read);
        assert_eq!(
            found.number("cache_read_share"),
            per_million(millionths, of_coordinator.money * 1_000_000).map(Measure::Share)
        );
        // Half of the coordinator's cost is reading its context back: 49.998 % of $70.42.
        assert_eq!(
            found.number("cache_read_share"),
            Some(Measure::Share(499_980))
        );

        // The events are its costliest requests: none left out costs more than one named.
        let named: BTreeSet<Point> = found.events.iter().copied().collect();
        let least_named = costs
            .iter()
            .filter(|(point, _)| named.contains(point))
            .map(|(_, cost)| *cost)
            .min()
            .expect("a request is named");
        assert!(
            costs
                .iter()
                .filter(|(point, _)| !named.contains(point))
                .all(|(_, cost)| *cost <= least_named)
        );
    }

    #[test]
    fn what_a_run_spent_is_read_from_the_chains_of_its_sessions_alone() {
        // Two samples in one log: two runs, each with sessions of its own.
        let world = World::with(Sample::Cache, |mut texts| {
            texts.extend(
                Sample::NightlyImport
                    .read()
                    .expect("the sample reads")
                    .texts,
            );
            texts
        });
        let spine = Spine::of(&world.tree);
        let runs = spine.runs();
        assert_eq!(runs.len(), 2, "a run of each sample");
        let chains = world.cost.chains().count();
        for run in runs {
            let own = spine
                .agents_of(run.id)
                .into_iter()
                .flat_map(|agent| spine.sessions_of(agent.id))
                .filter(|session| world.cost.chain(session.id).is_some())
                .count() as u64;
            READ.with(|read| read.set((0, 0)));
            let spent = Spent::of(&spine, &world.cost, run.id);
            assert_eq!(
                READ.with(core::cell::Cell::get),
                (1, own),
                "one reading, of the chains of the run"
            );
            assert!(own > 0 && own < chains as u64, "{own} of {chains}");
            assert!(!spent.by_agent.is_empty(), "the run spent");
        }
    }

    /// A request whose envelope names another agent of the run than the agent of its session, as
    /// an agent hosted in the session of another makes, counts under the agent of its envelope, in
    /// what the run spent as in its lines (`Spine::counts_under`).
    #[test]
    fn a_request_of_a_hosted_agent_counts_under_the_agent_of_its_envelope() {
        let base = World::of(Sample::Ep7);
        let run = base.tree.runs()[0].clone();
        let spine = Spine::of(&base.tree);
        let agents = spine.agents_of(run.id);
        let root = agents
            .iter()
            .find(|agent| agent.parent.is_none())
            .expect("a coordinator")
            .id;
        let worker = agents
            .iter()
            .find(|agent| agent.parent.is_some())
            .expect("a worker")
            .id;
        let (root_text, worker_text) = (
            format!("\"agent\":\"{root}\""),
            format!("\"agent\":\"{worker}\""),
        );
        let world = World::with(Sample::Ep7, |mut texts| {
            let at = texts
                .iter()
                .position(|text| {
                    text.contains("\"kind\":\"model_request.completed\"")
                        && text.contains(&root_text)
                })
                .expect("a request of the coordinator");
            texts[at] = texts[at].replace(&root_text, &worker_text);
            texts
        });
        let spine = Spine::of(&world.tree);
        let lines = world.cost.lines(&spine, &[]).lines;
        let mut by_agent: BTreeMap<AgentId, Amounts> = BTreeMap::new();
        for line in lines.iter().filter(|line| line.run == run.id) {
            by_agent.entry(line.agent).or_default().add(&line.amounts);
        }
        let spent = Spent::of(&spine, &world.cost, run.id);
        assert_eq!(spent.by_agent, by_agent, "what the run spent is its lines");
        let before = Spent::of(&Spine::of(&base.tree), &base.cost, run.id);
        assert_ne!(
            spent.by_agent.get(&worker),
            before.by_agent.get(&worker),
            "the request counts under the agent of its envelope"
        );
    }

    #[test]
    fn the_evidence_of_a_coordinator_is_its_costliest_requests() {
        // The last request of the coordinator of ep-7 made the costliest by far: it is named,
        // though the 32 requests that come first by their time cost as much as any other.
        let world = World::with(Sample::Ep7, |mut texts| {
            let last = texts
                .iter()
                .rposition(|text| {
                    text.contains("\"kind\":\"model_request.completed\"")
                        && text.contains("\"model\":\"opus-5.5\"")
                })
                .expect("the coordinator's last request");
            assert_eq!(texts[last].matches("\"output\":1061").count(), 1);
            texts[last] = texts[last].replacen("\"output\":1061", "\"output\":500000", 1);
            texts
        });
        let (run, index) = world.run();
        let norms = Norms::none();
        let found = CoordinatorShare.detect(&world.facts(&run, &norms, &index));
        assert_eq!(found.len(), 1, "{found:?}");
        let costliest = world
            .cost
            .chains()
            .flat_map(|(_, chain)| chain.requests.iter())
            .find(|(_, request)| request.tokens.output.get() == 500_000)
            .map(|(point, _)| *point)
            .expect("the changed request");
        assert!(found[0].events.contains(&costliest), "{found:?}");
        assert_eq!(found[0].events.len(), EVIDENCE_MOST);
    }

    #[test]
    fn a_pause_past_the_lifetime_is_the_cause() {
        let used = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let after = |n: u64| used.checked_add(millis(n)).expect("a time");
        let five = CacheLifetime::new(millis(300_000)).expect("a lifetime");
        let clock = Some(Clock {
            lifetime: five,
            cold_at: after(300_000),
        });
        assert_eq!(cause(after(300_000), clock, false), ColdCause::Pause);
        assert_eq!(
            cause(after(600_000), clock, true),
            ColdCause::Pause,
            "a pause past the lifetime is the cause, though the session compacted"
        );
        assert_eq!(cause(after(299_999), clock, true), ColdCause::Compaction);
        assert_eq!(cause(after(299_999), clock, false), ColdCause::Unknown);
        assert_eq!(cause(after(600_000), None, true), ColdCause::Unknown);

        // The sample cache: the first write is the price of the start, and the write after the
        // person's ten minutes away is the one cold start, which the pause caused.
        let world = World::of(Sample::Cache);
        let (run, index) = world.run();
        let norms = Norms::none();
        let found = ColdStart.detect(&world.facts(&run, &norms, &index));
        assert_eq!(found.len(), 1, "one session with a cold start: {found:?}");
        let found = &found[0];
        found.check().expect("the finding keeps the rules");
        assert_eq!(found.number("cold_starts"), Some(Measure::Count(1)));
        assert_eq!(found.number("pause"), Some(Measure::Count(1)));
        assert_eq!(found.number("compaction"), None);
        assert_eq!(found.number("unknown"), None);
        // 1,500 tokens of input, 41,000 written and 700 of output at the kit's prices: $0.05625.
        assert_eq!(
            found.number("cost"),
            Some(Measure::Money(
                Money::from_micros(56_250).expect("an amount")
            ))
        );
        assert_eq!(found.number("rewritten"), Some(Measure::Tokens(41_000)));
        let Some(Measure::Duration(pause)) = found.number("longest_pause") else {
            panic!("the finding states its longest pause: {found:?}");
        };
        assert!(pause >= millis(600_000), "the ten minutes away: {pause:?}");
        assert_eq!(found.events.len(), 1);
        assert!(found.session.is_some() && found.agent.is_some());
    }

    /// The cause of a cold start is read from the clock of its model: the sample cache, with one
    /// request of another model ten seconds before the cold write. The clock of `fake-model` went
    /// cold five minutes after its last use, so the pause is the cause, and the longest pause is
    /// the time since that use, not since the request of the other model.
    #[test]
    fn a_request_of_another_model_between_does_not_hide_the_pause() {
        let world = World::with(Sample::Cache, |mut texts| {
            let cold = texts
                .iter()
                .position(|text| {
                    text.contains("\"harness_id\":\"r6\"") && text.contains("\"source\":\"hook\"")
                })
                .expect("the cold write of the sample");
            let other = texts[cold]
                .replace(
                    "54f32e27-c32b-8114-b000-a0b66cc81ad2",
                    "54f32e27-c32b-8114-b000-0000000000aa",
                )
                .replace("2030-01-09T10:12:50.000Z", "2030-01-09T10:12:40.000Z")
                .replace("\"harness_id\":\"r6\"", "\"harness_id\":\"rx\"")
                .replace("\"model\":\"fake-model\"", "\"model\":\"other-model\"")
                .replace("[{\"lifetime\":300000,\"tokens\":41000}]", "[]");
            assert_ne!(
                other, texts[cold],
                "the request of the other model is another text"
            );
            texts.insert(cold, other);
            texts
        });
        let (run, index) = world.run();
        let norms = Norms::none();
        let found = ColdStart.detect(&world.facts(&run, &norms, &index));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(
            (found[0].number("pause"), found[0].number("compaction")),
            (Some(Measure::Count(1)), None),
            "the clock of the model says the pause: {found:#?}"
        );
        let Some(Measure::Duration(pause)) = found[0].number("longest_pause") else {
            panic!("the finding states its longest pause: {found:?}");
        };
        assert!(
            pause >= millis(600_000),
            "the ten minutes since its last use: {pause:?}"
        );
    }

    #[test]
    fn a_request_this_build_does_not_read_is_unpriced_with_no_subject() {
        // The first request of the sample cache, in a later version of its kind: the projection
        // keeps it as a request of unknown cost, with no model.
        let world = World::with(Sample::Cache, |mut texts| {
            let first = texts
                .iter()
                .position(|text| text.contains("\"kind\":\"model_request.completed\""))
                .expect("the sample holds a request");
            assert_eq!(texts[first].matches("\"version\":1").count(), 1);
            texts[first] = texts[first].replacen("\"version\":1", "\"version\":9", 1);
            texts
        });
        let (run, index) = world.run();
        let norms = Norms::none();
        let found = Unpriced.detect(&world.facts(&run, &norms, &index));
        assert_eq!(found.len(), 1, "{found:?}");
        let found = &found[0];
        found.check().expect("the finding keeps the rules");
        assert_eq!(found.subject, None, "no spelling of a model");
        assert_eq!(found.number("requests"), Some(Measure::Count(1)));
        assert_eq!(found.number("sessions"), Some(Measure::Count(1)));
        assert_eq!(found.rests_on, 1);
    }

    /// The sample ep-7 with the first request of a model, by its time in the log, given another spelling, which the price
    /// table does not list.
    fn ep_7_with_one_unknown(model: &str) -> World {
        World::with(Sample::Ep7, |mut texts| {
            let spelled = format!("\"model\":\"{model}\"");
            let first = texts
                .iter()
                .position(|text| {
                    text.contains("\"kind\":\"model_request.completed\"") && text.contains(&spelled)
                })
                .expect("the sample holds a request of the model");
            texts[first] =
                texts[first].replacen(&spelled, "\"model\":\"model-without-a-price\"", 1);
            texts
        })
    }

    #[test]
    fn a_request_of_unknown_cost_of_another_agent_leaves_the_largest_line_unshown() {
        let norms = Norms::none();
        // The first request on sonnet-5.5 is a worker's: it may cost anything.
        let world = ep_7_with_one_unknown("sonnet-5.5");
        let (run, index) = world.run();
        let facts = world.facts(&run, &norms, &index);
        assert_eq!(CoordinatorShare.detect(&facts), []);
        let unpriced = Unpriced.detect(&facts);
        assert_eq!(unpriced.len(), 1);
        assert_eq!(
            unpriced[0].subject.as_ref().map(ExternalId::as_str),
            Some("model-without-a-price")
        );

        // The first request on opus-5.5 is the coordinator's own: it only adds to its share,
        // which stands as the least it is, with the request counted apart.
        let world = ep_7_with_one_unknown("opus-5.5");
        let (run, index) = world.run();
        let found = CoordinatorShare.detect(&world.facts(&run, &norms, &index));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].number("unpriced"), Some(Measure::Count(1)));
        assert_eq!(found[0].number("requests"), Some(Measure::Count(664)));
        assert_eq!(found[0].rests_on, 664);
    }

    #[test]
    fn the_detectors_of_cost_are_silent_where_their_facts_are_not() {
        // The sample cache has one session and no worker; it writes no request of unknown cost.
        let world = World::of(Sample::Cache);
        let (run, index) = world.run();
        let norms = Norms::none();
        let facts = world.facts(&run, &norms, &index);
        assert_eq!(CoordinatorShare.detect(&facts), []);
        assert_eq!(OpeningBlock.detect(&facts), []);
        assert_eq!(Unpriced.detect(&facts), []);
        assert_eq!(ShadowTier.detect(&facts), [], "no seam");
        // The sample ep-7 writes no cache: no request is cold.
        let world = World::of(Sample::Ep7);
        let (run, index) = world.run();
        assert_eq!(ColdStart.detect(&world.facts(&run, &norms, &index)), []);
    }
}
