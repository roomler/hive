//! The job `analysis`: the analyser's pass (B20) as a job. In phase 1 the pass runs on the tick of
//! the daemon; this job takes it over where the person switches it on. It wants one timer for
//! each run that has ended and that the analyser has not run on, due when the run ended, standing
//! at the run and keyed by nothing, and when one fires it asks the daemon to run the pass over the
//! run of its place. A run whose end moves has its timer replaced, and one that the analyser has
//! run on has its live timer cancelled as unwanted. A run whose pass ran is not asked again, so a
//! pass that was asked and has not marked its run yet is not asked twice.
//!
//! A pass that failed, or that did nothing, as where the daemon answers that the seam of the
//! analyser is not built, leaves its run without a pass, and the run is asked again: its timer is
//! due [`AGAIN_MS`] after the last such firing at the run began, twice as long after each such
//! firing that follows, and at most [`AGAIN_AT_MOST_MS`] after it. A run is asked [`ASKED_AT_MOST`]
//! times at most: a run whose every pass so failed or did nothing is asked no more, which `hive jobs`
//! shows in the outcomes of the firings of the job, and the analyser's own tick or `hive detect`
//! takes it from there.
//!
//! A firing asks for the pass only while the tree holds its run and the run has no pass: a run
//! that the tree has forgotten, as when its group folded, is asked no more. A run of a group that
//! folds while it still has no pass is given up, and the job names it in what it says of the fold
//! ([`Job::folding`]), with the count of the asks that failed or did nothing, never in silence.
//!
//! It reads two projections that the daemon follows: the tree (`hive_store`), for the runs and
//! their ends, and the runs analysed (`hive_analyse`), the markers of the passes. Where the daemon
//! follows either one not, the job wants no timer: it never takes a run for one without a pass
//! because it cannot see the pass.

use hive_analyse::findings::analysed::Analysed;
use hive_core::id::RunId;
use hive_core::time::{Duration, Timestamp};
use hive_store::log::fold::Group;
use hive_store::log::follow::Followers;
use hive_store::projections::tree::Tree;

use super::{Job, ask};
use crate::timers::book::Book;
use crate::timers::drive::{Ask, Done, Run};
use crate::timers::plan::{Firing, Want, Wish};
use crate::timers::record::{JobName, Place, TimerOutcome};

/// The name of the job.
pub const NAME: &str = "analysis";

/// How long after a pass that failed or did nothing its run is asked again, the first time: a
/// quarter of an hour.
pub const AGAIN_MS: u64 = 15 * 60_000;

/// The longest a run without a pass waits to be asked again: a day.
pub const AGAIN_AT_MOST_MS: u64 = 24 * 60 * 60_000;

/// The most times the job asks for the pass of one run: the first, and seven after passes that
/// failed or did nothing, the last of them about 32 hours after the run ended.
pub const ASKED_AT_MOST: usize = 8;

/// The job `analysis`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Analysis;

impl Analysis {
    /// A timer for each run that has ended and that the analyser has not run on, in the order of
    /// the ids of the runs: due at its end, or again after the passes that failed or did nothing,
    /// and none where a pass ran or the run was asked [`ASKED_AT_MOST`] times.
    pub fn wishes(book: &Book, seen: &Followers) -> Vec<Wish> {
        let (Some(tree), Some(analysed)) = (seen.get::<Tree>(), seen.get::<Analysed>()) else {
            return Vec::new();
        };
        let name = Self.name();
        let fired: Vec<(Place, Timestamp, TimerOutcome)> = book
            .fired(&name)
            .into_iter()
            .filter_map(|(_, fired)| {
                let entry = book.entry(fired.timer)?;
                Some((entry.place, fired.began, fired.outcome))
            })
            .collect();
        let mut wishes: Vec<Wish> = tree
            .runs()
            .into_iter()
            .filter(|run| !analysed.has(run.id))
            .filter_map(|run| {
                let place = Place {
                    run: Some(run.id),
                    agent: None,
                    session: None,
                };
                let at_run = fired.iter().filter(|(at, _, _)| *at == place);
                if at_run
                    .clone()
                    .any(|(_, _, outcome)| *outcome == TimerOutcome::Ran)
                {
                    return None;
                }
                let times = at_run.clone().count();
                if times >= ASKED_AT_MOST {
                    return None;
                }
                let end = run.end.as_ref()?.at;
                let due = match at_run.map(|(_, began, _)| *began).max() {
                    None => end,
                    Some(last) => last.checked_add(again(times))?,
                };
                Some(Wish {
                    place,
                    key: None,
                    due,
                })
            })
            .collect();
        wishes.sort_unstable_by_key(|wish| wish.place);
        wishes
    }
}

impl Analysis {
    /// Whether a firing at a run asks for its pass: the daemon follows the tree and the runs
    /// analysed, the tree holds the run, and the run has no pass.
    pub fn asks(seen: &Followers, run: RunId) -> bool {
        let (Some(tree), Some(analysed)) = (seen.get::<Tree>(), seen.get::<Analysed>()) else {
            return false;
        };
        tree.run(run).is_some() && !analysed.has(run)
    }

    /// The runs of a group that folds that the tree holds and that have no pass, in the order of
    /// their ids, each with the count of the firings at it that failed or did nothing.
    pub fn given_up(group: &Group, book: &Book, seen: &Followers) -> Vec<(RunId, usize)> {
        let (Some(tree), Some(analysed)) = (seen.get::<Tree>(), seen.get::<Analysed>()) else {
            return Vec::new();
        };
        let name = Self.name();
        let fired = book.fired(&name);
        group
            .runs
            .iter()
            .filter(|run| tree.run(**run).is_some() && !analysed.has(**run))
            .map(|run| {
                let asked = fired
                    .iter()
                    .filter(|(_, fired)| fired.outcome != TimerOutcome::Ran)
                    .filter_map(|(_, fired)| book.entry(fired.timer))
                    .filter(|entry| entry.place.run == Some(*run))
                    .count();
                (*run, asked)
            })
            .collect()
    }
}

/// How long after the last of `times` passes that failed or did nothing a run is asked again:
/// [`AGAIN_MS`] after the first, twice as long after each that follows, and at most
/// [`AGAIN_AT_MOST_MS`].
pub fn again(times: usize) -> Duration {
    let doublings = u32::try_from(times.saturating_sub(1))
        .unwrap_or(u32::MAX)
        .min(16);
    let millis = AGAIN_MS
        .saturating_mul(1 << doublings)
        .min(AGAIN_AT_MOST_MS);
    Duration::from_millis(millis).unwrap_or(Duration::ZERO)
}

impl Job for Analysis {
    fn name(&self) -> JobName {
        NAME.parse()
            .unwrap_or_else(|_| unreachable!("the name of the job keeps the rule of a name"))
    }

    fn want(&self, book: &Book, seen: &Followers, now: Timestamp) -> Want {
        let _ = now;
        Want::These(Self::wishes(book, seen))
    }

    /// Asks for the pass over the run of the firing, and for nothing where the run is not one
    /// that it asks for ([`Analysis::asks`]): the firing is then idle.
    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        let _ = now;
        match firing.place.run {
            Some(run) if Self::asks(seen, run) => ask(Ask::Analyse),
            _ => Run::Done(Done::idle()),
        }
    }

    /// A line for each run of the group that it gives up ([`Analysis::given_up`]).
    fn folding(&self, group: &Group, book: &Book, seen: &Followers) -> Vec<String> {
        Self::given_up(group, book, seen)
            .into_iter()
            .map(|(run, asked)| {
                let why = match asked {
                    0 => "and it was never asked".to_owned(),
                    asked => format!("after {asked} asks that failed or did nothing"),
                };
                let given_up = format!("the job {NAME} gives up the run {run}");
                format!("{given_up}: it has no pass as its group folds, {why}")
            })
            .collect()
    }
}
