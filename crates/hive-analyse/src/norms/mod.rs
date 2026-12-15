//! Norms: what is usual for a place in the runs of a project, so that a detector can say that a run
//! was far from it.
//!
//! A place is the coordinator, a role, the kind a harness reported of a worker it started, or a
//! worker with neither, each within a step of a workflow where the agent ran one. The norm of a
//! measure at a place is taken over the latest [`WINDOW`] runs of the same project that gave the
//! measure there and that ended before the end of the run it is for, that run left out, and stands
//! only on [`LEAST_RUNS`] runs at least. A run that ends later moves no norm of a run that ended
//! before it.
//!
//! The measures of a run are read from the projections as the cards read them: the money of an
//! agent is the sum of its lines of cost, and its sessions are its generations in the tree. They
//! are taken at the pass of the run and kept ([`Measured`]), and the norms of a later run read them
//! as they were taken, never taking them again. After a restart nothing is kept: the runs of a
//! project are measured again, from the log as it then stands, [`MOST_MEASURED_PER_TICK`] in one
//! tick at most and the oldest end first, and a run whose norms lack the measures of an earlier run
//! waits for a later tick ([`Norms::lacking`]). So where events of an earlier run come after its
//! pass, a norm of a later run may differ across a restart: before it, the norm reads the measures
//! taken at the pass of the earlier run, and after it, those taken from the log as it then stands.
//!
//! The agents of one place in one run are taken together, so a run gives one value of each measure
//! at each place: the money of the place's agents over their sessions, say. A run whose agents of a
//! place made a request of unknown cost gives no cost at that place, since that cost may be
//! anything. Phase 1 takes the norms of the same project alone, and not of its ancestors (decision
//! D7 of B20).

use std::collections::BTreeMap;

use hive_core::finding::StepRef;
use hive_core::id::{ProjectId, RunId};
use hive_core::spine::{Agent, AgentRole, Run, Shape};
use hive_core::time::Timestamp;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::time::Time;

use crate::detectors::cost::Spent;

/// The runs a norm stands on at least.
pub const LEAST_RUNS: usize = 5;

/// The runs a norm stands on at most: of the runs that gave its measure at its place, the latest.
///
/// It is twice the runs that a trend counts ([`LAST_RUNS`](crate::findings::kept::LAST_RUNS)): a
/// norm judges one run against its peers, and needs more of them to be stable than a trend needs
/// to show a turn. A run passed late, once runs that ended after it pushed out of the window of a
/// place values that ended before it, as after twenty later runs of that place were measured, gets
/// no norm at that place ([`Measured`]), never a norm read from fewer runs as if whole.
pub const WINDOW: usize = 20;

/// The earlier runs that the norms measure in one tick at most ([`Measured::tick`]), as a tick
/// takes eight passes at most: after a restart, the history of a project is measured again over
/// many ticks.
pub const MOST_MEASURED_PER_TICK: usize = 8;

/// The cost of a session at a place, in micro-dollars.
pub const COST_PER_SESSION: &str = "cost_per_session";

/// The requests of a session at a place.
pub const REQUESTS_PER_SESSION: &str = "requests_per_session";

/// The length of a session at a place, from its start to its end, in milliseconds.
pub const LENGTH_PER_SESSION: &str = "length_per_session";

/// The generations of an agent at a place: its sessions, one after another.
pub const GENERATIONS: &str = "generations";

/// The prompt of the first request of a session at a place, in tokens.
pub const OPENING: &str = "opening";

/// The measures that a norm is kept of.
pub const MEASURES: &[&str] = &[
    COST_PER_SESSION,
    REQUESTS_PER_SESSION,
    LENGTH_PER_SESSION,
    GENERATIONS,
    OPENING,
];

/// Where an agent stands in its run, for its norm.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Place {
    /// The root agent that the run started.
    Coordinator,
    /// A role of Hive, by its name.
    Role(String),
    /// What a harness reported as the kind of a worker it started natively, as it spelled it.
    Reported(String),
    /// A worker with neither.
    Worker,
}

impl Place {
    /// The place of an agent: the coordinator where it has no parent, else its role.
    pub fn of(agent: &Agent) -> Self {
        match (&agent.parent, &agent.role) {
            (None, _) => Self::Coordinator,
            (Some(_), Some(AgentRole::Role { role })) => Self::Role(role.as_str().to_owned()),
            (Some(_), Some(AgentRole::Reported { name })) => {
                Self::Reported(name.as_str().to_owned())
            }
            (Some(_), None) => Self::Worker,
        }
    }
}

/// The step of a workflow that an agent ran: the workflow of the shape of its run and the step of
/// the agent, where both are there.
pub fn step_of(run: &Run, agent: &Agent) -> Option<StepRef> {
    let (Some(Shape::Workflow { workflow }), Some(step)) = (&run.shape, &agent.step) else {
        return None;
    };
    Some(StepRef {
        workflow: workflow.clone(),
        step: step.step.clone(),
    })
}

/// What a norm is of: a place, within a step of a workflow where there is one, and a measure.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct NormKey {
    /// The workflow and its step, by their names, `None` outside a workflow.
    pub step: Option<(String, String)>,
    /// The place.
    pub place: Place,
    /// The measure, one of [`MEASURES`].
    pub measure: &'static str,
}

impl NormKey {
    /// The key of a measure at the place of an agent of a run.
    pub fn of(run: &Run, agent: &Agent, measure: &'static str) -> Self {
        Self {
            step: step_of(run, agent).map(|step| {
                (
                    step.workflow.as_str().to_owned(),
                    step.step.as_str().to_owned(),
                )
            }),
            place: Place::of(agent),
            measure,
        }
    }
}

/// A norm: the median of a measure over the runs it stands on, and its ninth decile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Norm {
    /// The runs it stands on.
    pub runs: u32,
    /// The median, in the unit of the measure.
    pub median: u64,
    /// The ninth decile.
    pub ninth_decile: u64,
}

/// The measures of one run at each place.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunMeasures {
    /// The run.
    pub run: RunId,
    /// Its project.
    pub project: ProjectId,
    /// When it ended.
    pub ended: Timestamp,
    /// Each measure at each place.
    pub values: BTreeMap<NormKey, u64>,
}

/// The median of values in ascending order: the middle one, or of two in the middle the mean of
/// the two, rounded down. `None` for no value. It is taken in whole numbers, so a median of money
/// passes through no float.
pub fn median(sorted: &[u64]) -> Option<u64> {
    let half = sorted.len() / 2;
    match sorted.len() {
        0 => None,
        n if n % 2 == 1 => Some(sorted[half]),
        _ => {
            let sum = u128::from(sorted[half - 1]) + u128::from(sorted[half]);
            u64::try_from(sum / 2).ok()
        }
    }
}

/// The ninth decile of values in ascending order, by the nearest rank: the value at the rank of
/// nine tenths of their count, rounded up. `None` for no value.
pub fn ninth_decile(sorted: &[u64]) -> Option<u64> {
    let rank = (sorted.len() * 9).div_ceil(10);
    sorted.get(rank.checked_sub(1)?).copied()
}

/// What the agents of one place of a run add up to.
#[derive(Default)]
struct AtPlace {
    /// The agents.
    agents: u64,
    /// Their sessions.
    sessions: u64,
    /// Their money, the requests of known cost.
    money: u128,
    /// Their requests of unknown cost.
    unpriced: u64,
    /// Their requests.
    requests: u64,
    /// The lengths of their sessions, in milliseconds.
    length: u128,
    /// The prompts of the first requests of their sessions, and how many sessions had one.
    opening: (u128, u64),
}

/// A sum over a count, rounded down, `None` over none.
fn per(sum: u128, count: u64) -> Option<u64> {
    u64::try_from(sum.checked_div(u128::from(count))?).ok()
}

/// The measures of a run that has ended, from what it spent ([`Spent`]) and the time of its
/// sessions. `None` for a run that has not ended.
pub fn measures(
    spine: &Spine<'_>,
    spent: &Spent,
    cost: &Cost,
    time: &Time,
    run: &Run,
) -> Option<RunMeasures> {
    let ended = run.end.as_ref()?.at;
    let by_agent = &spent.by_agent;
    let mut places: BTreeMap<(Option<(String, String)>, Place), AtPlace> = BTreeMap::new();
    for agent in &spent.agents {
        let key = NormKey::of(run, agent, COST_PER_SESSION);
        let at = places.entry((key.step, key.place)).or_default();
        at.agents += 1;
        if let Some(amounts) = by_agent.get(&agent.id) {
            at.money = at.money.saturating_add(amounts.money);
            at.unpriced += amounts.unpriced;
            at.requests += amounts.requests;
        }
        for session in spent.sessions_of(agent.id) {
            at.sessions += 1;
            if let Some(length) = time.session(spine, session, ended) {
                at.length = at.length.saturating_add(u128::from(length.as_millis()));
            }
            let first = cost.chain(session).and_then(|chain| {
                chain
                    .requests
                    .values()
                    .find(|request| request.model.is_some())
            });
            if let Some(first) = first {
                at.opening.0 = at.opening.0.saturating_add(first.tokens.prompt());
                at.opening.1 += 1;
            }
        }
    }
    let mut values = BTreeMap::new();
    for ((step, place), at) in places {
        let unpriced = at.unpriced > 0;
        let measures = [
            (
                COST_PER_SESSION,
                per(at.money, at.sessions).filter(|_| !unpriced),
            ),
            (
                REQUESTS_PER_SESSION,
                per(u128::from(at.requests), at.sessions),
            ),
            (LENGTH_PER_SESSION, per(at.length, at.sessions)),
            (GENERATIONS, per(u128::from(at.sessions), at.agents)),
            (OPENING, per(at.opening.0, at.opening.1)),
        ];
        for (measure, value) in measures {
            if let Some(value) = value {
                let key = NormKey {
                    step: step.clone(),
                    place: place.clone(),
                    measure,
                };
                values.insert(key, value);
            }
        }
    }
    Some(RunMeasures {
        run: run.id,
        project: run.project,
        ended,
        values,
    })
}

/// A norm from the values of a measure at a place, `None` where they are fewer than
/// [`LEAST_RUNS`].
fn norm_of(mut values: Vec<u64>) -> Option<Norm> {
    if values.len() < LEAST_RUNS {
        return None;
    }
    values.sort_unstable();
    Some(Norm {
        runs: u32::try_from(values.len()).ok()?,
        median: median(&values)?,
        ninth_decile: ninth_decile(&values)?,
    })
}

/// Where a run stands among the runs of its project: its end, and of two that ended at once, its
/// id.
type Ended = (Timestamp, RunId);

/// The measures of the runs that have ended, taken at the pass of each run and kept for the norms
/// of the runs after it.
///
/// It keeps no more than the norms read: of each measure at each place of a project, the values of
/// the latest [`WINDOW`] runs that gave it, and a value older than those is dropped as a newer one
/// comes. So its windows grow with the places of a project, and not with its runs. Beside them it
/// knows by their ids the runs measured that ended at or after the time of the last norms of the
/// project that stood whole, and the runs that ended before it by that time alone: between a
/// restart and the first norms that stand whole that map holds a whole history of the project, and
/// after them the runs that ended since.
///
/// The measures of a run come of three projections at the end of the run, and no event holds them,
/// so they are kept beside the projections rather than in one of them: the daemon keeps one
/// `Measured` for its whole life, gives it to every pass, and calls [`Measured::tick`] at each of
/// its ticks. A run that the analyser ran on before the daemon started is measured when a norm
/// first needs it, [`MOST_MEASURED_PER_TICK`] runs in one tick at most, the oldest end first
/// ([`Norms::for_run`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Measured {
    /// What is kept of each project.
    by_project: BTreeMap<ProjectId, OfProject>,
    /// The earlier runs that the norms may still measure in this tick.
    budget: usize,
}

/// What [`Measured`] keeps of one project.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct OfProject {
    /// Of each measure at each place, the values of the latest [`WINDOW`] runs that gave it.
    windows: BTreeMap<NormKey, BTreeMap<Ended, u64>>,
    /// Of each measure at each place, the latest run whose value was dropped.
    dropped: BTreeMap<NormKey, Ended>,
    /// Every run of the project that the tree held and that ended before this time was measured.
    whole_before: Option<Timestamp>,
    /// The runs measured that ended at or after `whole_before`, by their ids.
    measured: BTreeMap<RunId, Timestamp>,
}

impl OfProject {
    /// Whether the run that ended at a time was measured.
    fn knows(&self, run: RunId, ended: Timestamp) -> bool {
        self.whole_before.is_some_and(|whole| ended < whole) || self.measured.contains_key(&run)
    }
}

impl Default for Measured {
    fn default() -> Self {
        Self {
            by_project: BTreeMap::new(),
            budget: MOST_MEASURED_PER_TICK,
        }
    }
}

impl Measured {
    /// Keeps the measures of a run, in place of any kept before. A value at a place that already
    /// holds the values of [`WINDOW`] runs drops the oldest of them, which may be its own.
    pub fn keep(&mut self, measures: RunMeasures) {
        let of = self.by_project.entry(measures.project).or_default();
        for window in of.windows.values_mut() {
            window.retain(|(_, run), _| *run != measures.run);
        }
        let ended = (measures.ended, measures.run);
        for (key, value) in measures.values {
            let window = of.windows.entry(key.clone()).or_default();
            window.insert(ended, value);
            if window.len() > WINDOW
                && let Some((oldest, _)) = window.pop_first()
            {
                let dropped = of.dropped.entry(key).or_insert(oldest);
                *dropped = (*dropped).max(oldest);
            }
        }
        of.windows.retain(|_, window| !window.is_empty());
        if of.whole_before.is_none_or(|whole| measures.ended >= whole) {
            of.measured.insert(measures.run, measures.ended);
        }
    }

    /// The measures kept of a run, those of its values that the windows still hold; `None` where
    /// they hold none.
    pub fn of(&self, run: RunId) -> Option<RunMeasures> {
        self.by_project.iter().find_map(|(project, of)| {
            let mut ended = None;
            let mut values = BTreeMap::new();
            for (key, window) in &of.windows {
                for ((at, id), value) in window {
                    if *id == run {
                        ended = Some(*at);
                        values.insert(key.clone(), *value);
                    }
                }
            }
            Some(RunMeasures {
                run,
                project: *project,
                ended: ended?,
                values,
            })
        })
    }

    /// How many runs the windows hold a value of.
    pub fn runs(&self) -> usize {
        let mut runs: Vec<RunId> = self
            .by_project
            .values()
            .flat_map(|of| of.windows.values())
            .flat_map(|window| window.keys().map(|(_, run)| *run))
            .collect();
        runs.sort_unstable();
        runs.dedup();
        runs.len()
    }

    /// How many values the windows hold, of every run, measure and place.
    pub fn values(&self) -> usize {
        self.by_project
            .values()
            .flat_map(|of| of.windows.values())
            .map(BTreeMap::len)
            .sum()
    }

    /// A new tick: the norms may measure [`MOST_MEASURED_PER_TICK`] earlier runs again.
    pub fn tick(&mut self) {
        self.budget = MOST_MEASURED_PER_TICK;
    }

    /// The earlier runs that the norms may still measure in this tick.
    pub fn budget(&self) -> usize {
        self.budget
    }

    /// Notes that every run of a project that the tree holds and that ended before a time is
    /// measured, and forgets which of them were.
    fn whole(&mut self, project: ProjectId, before: Timestamp) {
        let of = self.by_project.entry(project).or_default();
        let whole = of.whole_before.map_or(before, |whole| whole.max(before));
        of.whole_before = Some(whole);
        of.measured.retain(|_, ended| *ended >= whole);
    }

    /// The norms of a project for a run, from the values kept of the runs that ended before
    /// `until`, the run left out: of each measure at each place, the latest [`WINDOW`]. A norm whose
    /// window no longer holds every value that it reads, as for a run passed after many runs that
    /// ended after it, stands on nothing rather than on a part of them.
    fn norms(&self, project: ProjectId, run: RunId, until: Timestamp) -> Norms {
        let mut by_key = BTreeMap::new();
        if let Some(of) = self.by_project.get(&project) {
            for (key, window) in &of.windows {
                let values: Vec<u64> = window
                    .iter()
                    .rev()
                    .filter(|((ended, id), _)| *ended < until && *id != run)
                    .take(WINDOW)
                    .map(|(_, value)| *value)
                    .collect();
                let part = values.len() < WINDOW
                    && of.dropped.get(key).is_some_and(|(ended, _)| *ended < until);
                if let (false, Some(norm)) = (part, norm_of(values)) {
                    by_key.insert(key.clone(), norm);
                }
            }
        }
        Norms {
            project: Some(project),
            by_key,
            lacking: 0,
        }
    }
}

/// The norms of a project for one run.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Norms {
    /// The project.
    project: Option<ProjectId>,
    /// Each norm that stands on enough runs.
    by_key: BTreeMap<NormKey, Norm>,
    /// The earlier runs whose measures the norms lack.
    lacking: usize,
}

impl Norms {
    /// The norms of the project of `run` from the measures of the runs of that project that ended
    /// before `until`, `run` left out: of each measure at each place, the latest [`WINDOW`] runs
    /// that gave it, by their ends and of two at once by their ids. A run that comes twice counts
    /// once. A norm stands where [`LEAST_RUNS`] runs at least give its measure at its place.
    pub fn over<'r>(
        project: ProjectId,
        run: RunId,
        until: Timestamp,
        runs: impl IntoIterator<Item = &'r RunMeasures>,
    ) -> Self {
        let mut earlier: BTreeMap<RunId, &RunMeasures> = BTreeMap::new();
        for measures in runs {
            if measures.project == project && measures.run != run && measures.ended < until {
                earlier.entry(measures.run).or_insert(measures);
            }
        }
        let mut values: BTreeMap<&NormKey, BTreeMap<Ended, u64>> = BTreeMap::new();
        for measures in earlier.values() {
            for (key, value) in &measures.values {
                values
                    .entry(key)
                    .or_default()
                    .insert((measures.ended, measures.run), *value);
            }
        }
        let by_key = values
            .into_iter()
            .filter_map(|(key, values)| {
                let latest = values.into_values().rev().take(WINDOW).collect();
                Some((key.clone(), norm_of(latest)?))
            })
            .collect();
        Self {
            project: Some(project),
            by_key,
            lacking: 0,
        }
    }

    /// The norms of a run: those of [`Norms::over`], from the measures of the runs of its project
    /// that the tree holds and that ended before `until`, the run left out, as `measured` keeps
    /// them. A pass gives it the time of its facts (`facts::at`).
    ///
    /// An earlier run that `measured` has no measures of is measured and kept, the oldest end
    /// first, while the tick allows ([`MOST_MEASURED_PER_TICK`]). Where earlier runs are left
    /// unmeasured, the norms say how many ([`Norms::lacking`]) and hold no norm, rather than one
    /// read from a part of the runs, and the pass of the run waits for a later tick. A run that
    /// ended before a run whose norms stood whole, and that the tree did not hold then, is not
    /// measured here: its own pass keeps its measures.
    pub fn for_run(
        spine: &Spine<'_>,
        cost: &Cost,
        time: &Time,
        run: &Run,
        until: Timestamp,
        measured: &mut Measured,
    ) -> Self {
        let of = measured.by_project.get(&run.project);
        let mut unknown: Vec<(Ended, &Run)> = spine
            .runs()
            .into_iter()
            .filter(|earlier| earlier.project == run.project && earlier.id != run.id)
            .filter_map(|earlier| {
                let ended = earlier.end.as_ref()?.at;
                let known = of.is_some_and(|of| of.knows(earlier.id, ended));
                (ended < until && !known).then_some(((ended, earlier.id), earlier))
            })
            .collect();
        unknown.sort_unstable_by_key(|(ended, _)| *ended);
        let mut lacking = 0;
        for (_, earlier) in unknown {
            if measured.budget == 0 {
                lacking += 1;
                continue;
            }
            measured.budget -= 1;
            let spent = Spent::of(spine, cost, earlier.id);
            if let Some(measures) = measures(spine, &spent, cost, time, earlier) {
                measured.keep(measures);
            }
        }
        if lacking > 0 {
            return Self {
                project: Some(run.project),
                by_key: BTreeMap::new(),
                lacking,
            };
        }
        measured.whole(run.project, until);
        measured.norms(run.project, run.id, until)
    }

    /// No norm: the norms of a project with no history.
    pub fn none() -> Self {
        Self::default()
    }

    /// The project.
    pub fn project(&self) -> Option<ProjectId> {
        self.project
    }

    /// The earlier runs whose measures the norms lack, which this tick did not measure: none
    /// where the norms stand on every earlier run.
    pub fn lacking(&self) -> usize {
        self.lacking
    }

    /// The norm of a measure at a place, `None` where it stands on too few runs.
    pub fn norm(&self, key: &NormKey) -> Option<&Norm> {
        self.by_key.get(key)
    }

    /// The norm of a measure at the place of an agent of a run.
    pub fn of(&self, run: &Run, agent: &Agent, measure: &'static str) -> Option<&Norm> {
        self.norm(&NormKey::of(run, agent, measure))
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::strategy::config;
    use hive_core::time::Duration;
    use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _, rebuild};
    use hive_store::projections::cost::amounts::Amounts;
    use hive_store::projections::cost::day::Zone;
    use hive_store::projections::tree::Tree;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::bench;
    use proptest::collection::vec;
    use proptest::prelude::*;

    use core::cell::Cell;
    use std::path::Path;

    use super::*;
    use crate::detectors::cost::READ;
    use crate::detectors::time::played;

    /// A time, `minute` minutes after a start.
    fn at(minute: u64) -> Timestamp {
        Timestamp::from_unix_millis(1_900_000_000_000)
            .expect("a time")
            .checked_add(Duration::from_millis(minute * 60_000).expect("a span"))
            .expect("a time")
    }

    fn run_id(n: u16) -> RunId {
        let [high, low] = n.to_be_bytes();
        Draw::given(at(0), [high, low, 1, 0, 0, 0, 0, 0, 0, 0]).id(RunId::new)
    }

    fn project(n: u8) -> ProjectId {
        Draw::given(at(0), [n, 0, 2, 0, 0, 0, 0, 0, 0, 0]).id(ProjectId::new)
    }

    /// The key of the cost of a session at a place, outside a workflow.
    fn cost_at(place: Place) -> NormKey {
        NormKey {
            step: None,
            place,
            measure: COST_PER_SESSION,
        }
    }

    /// The measures of a run of a project that ended at a minute, with the cost of a session of a
    /// worker and of the coordinator.
    fn run(n: u16, of: ProjectId, ended: u64, worker: u64, coordinator: u64) -> RunMeasures {
        RunMeasures {
            run: run_id(n),
            project: of,
            ended: at(ended),
            values: BTreeMap::from([
                (cost_at(Place::Worker), worker),
                (cost_at(Place::Coordinator), coordinator),
            ]),
        }
    }

    #[test]
    fn the_median_and_the_ninth_decile_are_whole_numbers_of_the_values() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[7]), Some(7));
        assert_eq!(median(&[1, 4]), Some(2), "the mean of two, rounded down");
        assert_eq!(median(&[1, 2, 9]), Some(2));
        assert_eq!(median(&[u64::MAX - 1, u64::MAX]), Some(u64::MAX - 1));
        assert_eq!(ninth_decile(&[]), None);
        assert_eq!(ninth_decile(&[5]), Some(5));
        assert_eq!(
            ninth_decile(&[1, 2, 3, 4, 5]),
            Some(5),
            "the rank of 4.5 is 5"
        );
        let ten: Vec<u64> = (1..=10).collect();
        assert_eq!(ninth_decile(&ten), Some(9));
        let eleven: Vec<u64> = (1..=11).collect();
        assert_eq!(ninth_decile(&eleven), Some(10), "the rank of 9.9 is 10");
    }

    #[test]
    fn a_norm_needs_five_runs() {
        let shop = project(1);
        let mut runs: Vec<RunMeasures> = (1..=4)
            .map(|n| run(n, shop, u64::from(n) * 10, 100 + u64::from(n), 50))
            .collect();
        let until = at(100);
        let worker = cost_at(Place::Worker);
        let four = Norms::over(shop, run_id(99), until, &runs);
        assert_eq!(four.norm(&worker), None, "four runs are too few");
        assert_eq!(four.project(), Some(shop));

        runs.push(run(5, shop, 50, 140, 50));
        let five = Norms::over(shop, run_id(99), until, &runs);
        assert_eq!(
            five.norm(&worker),
            Some(&Norm {
                runs: 5,
                median: 103,
                ninth_decile: 140,
            })
        );
        // A place that one of the five runs does not give stands on four.
        runs[0].values.remove(&cost_at(Place::Coordinator));
        let fewer = Norms::over(shop, run_id(99), until, &runs);
        assert_eq!(fewer.norm(&cost_at(Place::Coordinator)), None);
        assert!(fewer.norm(&worker).is_some());
        assert_eq!(Norms::none().norm(&worker), None);
    }

    #[test]
    fn the_run_is_left_out_of_its_norm() {
        let shop = project(1);
        let until = at(100);
        let mut runs: Vec<RunMeasures> = (1..=5)
            .map(|n| run(n, shop, u64::from(n) * 10, 100, 50))
            .collect();
        let alone = Norms::over(shop, run_id(9), until, &runs);
        let worker = cost_at(Place::Worker);
        assert_eq!(alone.norm(&worker).map(|norm| norm.median), Some(100));

        // The run itself, with its end before `until`, a run of another project, a run that ended
        // at `until`, and one run given twice: none moves the norm.
        runs.push(run(9, shop, 60, 1_000_000, 50));
        runs.push(run(10, project(2), 60, 1_000_000, 50));
        runs.push(run(11, shop, 100, 1_000_000, 50));
        runs.push(run(3, shop, 30, 100, 50));
        assert_eq!(Norms::over(shop, run_id(9), until, &runs), alone);

        // Four runs and the run itself are four runs.
        runs.remove(0);
        assert_eq!(
            Norms::over(shop, run_id(9), until, &runs).norm(&worker),
            None
        );
    }

    #[test]
    fn a_norm_reads_the_latest_runs_of_its_place() {
        let shop = project(1);
        let until = at(1_000);
        let worker = cost_at(Place::Worker);
        // Thirty runs before `until`: the first ten cost 1,000,000 a session, the twenty after
        // them 100. The norm reads the twenty latest alone.
        let runs: Vec<RunMeasures> = (1..=30)
            .map(|n| {
                let cost = if n <= 10 { 1_000_000 } else { 100 };
                run(n, shop, u64::from(n) * 10, cost, 50)
            })
            .collect();
        let norms = Norms::over(shop, run_id(99), until, &runs);
        assert_eq!(
            norms.norm(&worker),
            Some(&Norm {
                runs: 20,
                median: 100,
                ninth_decile: 100,
            })
        );
    }

    #[test]
    fn what_is_kept_is_bounded_by_the_window_of_each_place() {
        // Two hundred runs of a project, each with a value at two places, kept as their passes
        // keep them, the oldest end first.
        let shop = project(1);
        let mut measured = Measured::default();
        let mut all: Vec<RunMeasures> = Vec::new();
        for n in 1..=200_u16 {
            let measures = run(
                n,
                shop,
                u64::from(n) * 10,
                u64::from(n * 7 % 31) * 100,
                u64::from(n % 13),
            );
            // The norms of each run, before it is kept, are those of every run before it.
            let until = measures.ended;
            assert_eq!(
                measured.norms(shop, measures.run, until),
                Norms::over(shop, measures.run, until, &all),
                "the norms of run {n}"
            );
            all.push(measures.clone());
            measured.keep(measures);
            assert!(
                measured.values() <= 2 * WINDOW && measured.runs() <= WINDOW,
                "after run {n}: {} values of {} runs",
                measured.values(),
                measured.runs()
            );
        }
        assert_eq!(measured.values(), 2 * WINDOW, "the window of each place");
        assert_eq!(measured.of(run_id(1)), None, "the oldest are dropped");
        assert_eq!(measured.of(run_id(200)).as_ref(), all.last());

        // A run passed late, which ended before every run that the windows hold: every value that
        // its norm would read is dropped, so it stands on nothing. The test after this one holds a
        // late run of whose values the windows hold a part.
        let worker = cost_at(Place::Worker);
        let late = at(1_000);
        assert_eq!(measured.norms(shop, run_id(999), late).norm(&worker), None);
        assert!(
            Norms::over(shop, run_id(999), late, &all)
                .norm(&worker)
                .is_some()
        );
    }

    /// A run passed late, after the windows dropped values that its norm would read, while the
    /// windows still hold five values or more of runs that ended before it: no norm stands, rather
    /// than one read from a part of the runs as if whole.
    #[test]
    fn a_late_run_whose_window_lost_values_it_reads_gets_no_norm() {
        let shop = project(1);
        let mut measured = Measured::default();
        let mut all: Vec<RunMeasures> = Vec::new();
        for n in 1..=200_u16 {
            let measures = run(n, shop, u64::from(n) * 10, 100 + u64::from(n), 5);
            all.push(measures.clone());
            measured.keep(measures);
        }
        let worker = cost_at(Place::Worker);
        // Runs 181 to 189 ended before minute 1,900 and the windows hold them; 1 to 180 are dropped.
        let late = at(1_900);
        assert!(
            Norms::over(shop, run_id(999), late, &all)
                .norm(&worker)
                .is_some_and(|norm| norm.runs == 20)
        );
        assert_eq!(measured.norms(shop, run_id(999), late).norm(&worker), None);
        // A run passed after every run kept reads the whole window.
        let after = at(2_010);
        assert_eq!(
            measured.norms(shop, run_id(999), after).norm(&worker),
            Norms::over(shop, run_id(999), after, &all).norm(&worker)
        );
    }

    #[test]
    fn the_runs_known_by_their_ids_are_those_since_the_last_whole_norms() {
        let shop = project(1);
        let known = |measured: &Measured| -> Vec<Timestamp> {
            measured
                .by_project
                .get(&shop)
                .map(|of| of.measured.values().copied().collect())
                .unwrap_or_default()
        };
        // As after a restart, before any norm of the project stands whole, every run kept is known
        // by its id: a whole history.
        let mut measured = Measured::default();
        for n in 1..=100_u16 {
            measured.keep(run(n, shop, u64::from(n) * 10, 100, 5));
        }
        assert_eq!(known(&measured).len(), 100);

        // The norms of a run stand whole at minute 905: runs 91 to 100 ended at or after it.
        measured.whole(shop, at(905));
        let since = known(&measured);
        assert_eq!(
            since.len(),
            10,
            "the runs that ended at or after the whole norms"
        );
        assert!(since.iter().all(|ended| *ended >= at(905)));
        let of = measured.by_project.get(&shop).expect("the project is kept");
        assert!(
            of.knows(run_id(1), at(10)),
            "an earlier run is known by the time"
        );

        // A run kept later that ended before that time is known by the time alone, and one that
        // ended after it by its id, until the next norms that stand whole.
        measured.keep(run(150, shop, 500, 100, 5));
        measured.keep(run(151, shop, 2_000, 100, 5));
        assert_eq!(known(&measured).len(), 11);
        measured.whole(shop, at(2_001));
        assert_eq!(
            known(&measured),
            [],
            "every run ended before the whole norms"
        );
    }

    /// The tree, the cost and the time of the sample nightly-import, its texts changed.
    fn nightly(change: impl FnOnce(Vec<String>) -> Vec<String>) -> (Tree, Cost, Time) {
        let log = Sample::NightlyImport.read().expect("the sample reads");
        let zone = Zone::named(&log.views.installation.zone).expect("a zone");
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at(0), [6; 10])));
        store
            .append(change(log.texts))
            .expect("the store in memory appends");
        let (mut tree, mut cost, mut time) = (
            Tree::default(),
            Cost::new(bench::prices(Timestamp::MIN), zone),
            Time::default(),
        );
        rebuild(&mut tree, &store.reader()).expect("the store reads");
        rebuild(&mut cost, &store.reader()).expect("the store reads");
        rebuild(&mut time, &store.reader()).expect("the store reads");
        (tree, cost, time)
    }

    #[test]
    fn a_place_with_a_request_of_unknown_cost_gives_no_cost() {
        // The first request of the sample on a model that the price table does not list.
        let (tree, cost, time) = nightly(|mut texts| {
            let first = texts
                .iter()
                .position(|text| text.contains("\"kind\":\"model_request.completed\""))
                .expect("the sample holds a request");
            assert_eq!(texts[first].matches("\"model\":\"haiku-5.5\"").count(), 1);
            texts[first] = texts[first].replacen(
                "\"model\":\"haiku-5.5\"",
                "\"model\":\"model-without-a-price\"",
                1,
            );
            texts
        });
        let record = tree.runs()[0].clone();
        let spine = Spine::of(&tree);
        let spent = Spent::of(&spine, &cost, record.id);
        let measured = measures(&spine, &spent, &cost, &time, &record).expect("the run ended");
        let place = |measure| NormKey {
            step: None,
            place: Place::Coordinator,
            measure,
        };
        assert_eq!(
            measured.values.get(&place(COST_PER_SESSION)),
            None,
            "a cost that may be anything is no value of a norm"
        );
        assert!(measured.values.contains_key(&place(REQUESTS_PER_SESSION)));
    }

    #[test]
    fn the_measures_of_a_run_are_its_lines_over_its_sessions() {
        let (tree, cost, time) = nightly(|texts| texts);
        let record = tree.runs()[0].clone();
        let spine = Spine::of(&tree);
        let spent = Spent::of(&spine, &cost, record.id);
        let measured = measures(&spine, &spent, &cost, &time, &record).expect("the run ended");
        assert_eq!(measured.run, record.id);
        assert_eq!(measured.project, record.project);
        assert_eq!(measured.ended, record.end.as_ref().expect("an end").at);

        let mut amounts = Amounts::default();
        for line in cost.lines(&spine, &[]).lines {
            amounts.add(&line.amounts);
        }
        let agents = tree.agents(record.id);
        assert_eq!(agents.len(), 1, "one agent does the import");
        let sessions = tree.sessions(agents[0].agent.id).len() as u128;
        let place = |measure| NormKey {
            step: None,
            place: Place::Coordinator,
            measure,
        };
        assert_eq!(
            measured.values.get(&place(COST_PER_SESSION)),
            u64::try_from(amounts.money / sessions).ok().as_ref()
        );
        assert_eq!(
            measured.values.get(&place(REQUESTS_PER_SESSION)),
            u64::try_from(u128::from(amounts.requests) / sessions)
                .ok()
                .as_ref()
        );
        assert_eq!(measured.values.get(&place(GENERATIONS)), Some(&1));
        assert!(measured.values.contains_key(&place(LENGTH_PER_SESSION)));
        assert!(measured.values.contains_key(&place(OPENING)));
    }

    #[test]
    fn the_norms_of_a_run_read_the_measures_kept_and_take_none_again() {
        // The six runs of the case cost-norm-a: the worker of the last against the five before.
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/detect/cost-norm-a.yaml");
        let text = std::fs::read_to_string(&file).expect("the case reads");
        let (texts, zone) = played::texts(&text);
        let played = played::fold(texts, zone);
        let spine = Spine::of(&played.tree);
        let mut runs = spine.runs();
        runs.reverse();
        let (last, earlier) = runs.split_last().expect("the case has runs");
        assert_eq!(earlier.len(), 5);
        let until = last.end.as_ref().expect("the last run ended").at;
        let worker = |norms: &Norms| {
            norms
                .norm(&NormKey {
                    step: None,
                    place: Place::Worker,
                    measure: COST_PER_SESSION,
                })
                .map(|norm| (norm.median, norm.ninth_decile, norm.runs))
        };

        // Nothing kept: each run before is measured once, and kept.
        let mut measured = Measured::default();
        READ.with(|read| read.set((0, 0)));
        let norms = Norms::for_run(
            &spine,
            &played.cost,
            &played.time,
            last,
            until,
            &mut measured,
        );
        assert_eq!(READ.with(Cell::get).0, 5, "each run before, once");
        assert_eq!(measured.runs(), 5);
        assert_eq!(norms.lacking(), 0);
        assert_eq!(worker(&norms), Some((120_000, 140_000, 5)));

        // The measures kept stand for the runs: the norms read them, and measure nothing again.
        for run in earlier {
            let mut kept = measured.of(run.id).expect("the run is kept");
            for value in kept.values.values_mut() {
                *value = 7;
            }
            measured.keep(kept);
        }
        READ.with(|read| read.set((0, 0)));
        let again = Norms::for_run(
            &spine,
            &played.cost,
            &played.time,
            last,
            until,
            &mut measured,
        );
        assert_eq!(READ.with(Cell::get).0, 0, "nothing is measured again");
        assert_eq!(worker(&again), Some((7, 7, 5)));
    }

    /// The measures of runs of a project, each ended some minutes from a time, the ids from a
    /// first number on: a value at a few places.
    fn runs_of(
        of: ProjectId,
        from: u16,
        ended: impl Strategy<Value = u64>,
    ) -> impl Strategy<Value = Vec<RunMeasures>> {
        let places = || {
            prop_oneof![
                Just(Place::Coordinator),
                Just(Place::Worker),
                Just(Place::Role("reviewer".to_owned()))
            ]
        };
        vec((ended, vec((places(), 0..1_000_000u64), 1..3)), 0..9).prop_map(move |runs| {
            runs.into_iter()
                .enumerate()
                .map(|(n, (ended, values))| RunMeasures {
                    run: run_id(from + u16::try_from(n).expect("few runs")),
                    project: of,
                    ended: at(ended),
                    values: values
                        .into_iter()
                        .map(|(place, value)| (cost_at(place), value))
                        .collect(),
                })
                .collect()
        })
    }

    proptest! {
        #![proptest_config(config())]

        /// The norms of a run are a function of the runs of its project that ended before it: a
        /// run that ends at its time or later, a run of another project, and the run itself, given
        /// in any order among them, move no norm.
        #[test]
        fn a_later_run_does_not_move_an_earlier_norm(
            earlier in runs_of(project(1), 0, 0..1_000u64),
            later in runs_of(project(1), 100, 1_000..2_000u64),
            other in runs_of(project(2), 200, 0..2_000u64),
            itself in runs_of(project(1), 300, 0..1_000u64),
            order in vec(any::<u64>(), 28),
        ) {
            let shop = project(1);
            let until = at(1_000);
            // The run is the first of `itself`, where there is one.
            let the_run = itself.first().map_or(run_id(300), |first| first.run);
            let before = Norms::over(shop, the_run, until, &earlier);
            let all: Vec<RunMeasures> = earlier
                .iter()
                .chain(&later)
                .chain(&other)
                .chain(itself.iter().take(1))
                .cloned()
                .collect();
            // Each run takes a drawn key, and the runs stand in the order of their keys.
            let mut keyed: Vec<(u64, RunMeasures)> = order.into_iter().zip(all).collect();
            keyed.sort_by_key(|(key, _)| *key);
            let all: Vec<RunMeasures> = keyed.into_iter().map(|(_, measures)| measures).collect();
            prop_assert_eq!(Norms::over(shop, the_run, until, &all), before);
        }
    }
}
