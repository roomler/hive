//! The pass at the end of a run: every detector that is on, over the facts of the run, with the
//! findings in one order and each detector held to its budget.
//!
//! The daemon is to run it on its tick, as it closes runs, once a change in the name of block B14
//! wires it (decision D5 of B20): over a few of the runs that have ended and that the analyser has
//! not run on at each tick ([`due`]), writing what it gives in one job (`write::events`). Until
//! then nothing runs it but the tests. The command `hive detect` reads what the daemon wrote.
//! Every detector records: which detectors are on by default decides what is shown, and not what is
//! found (`rated.rs`).

use core::cmp::Reverse;

use hive_core::account::Account;
use hive_core::id::RunId;
use hive_core::spine::Run;
use hive_core::time::Timestamp;
use hive_store::contract::{Reader, StoreError};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;

use super::Found;
use super::analysed::Analysed;
use crate::detectors::cost::Spent;
use crate::detectors::facts::{Given, Shadow};
use crate::detectors::index::Index;
use crate::detectors::{Detector, Facts, all};
use crate::norms::{self, Measured, Norms};

/// The findings of one detector in one run at most. A detector that finds more keeps those whose
/// stated number is largest, and the pass counts the rest.
pub const MOST_PER_DETECTOR: usize = 3;

/// The runs that one tick takes at most ([`due`]): the first tick after the pass is wired finds
/// the whole history of the home due, and takes it over many ticks.
pub const MOST_PER_TICK: usize = 8;

/// What a pass gave.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Passed {
    /// The findings, in the order of [`Found::key`].
    pub found: Vec<Found>,
    /// The findings left out by [`MOST_PER_DETECTOR`], by detector.
    pub over: Vec<(&'static str, u64)>,
    /// The findings that broke the rules of a finding, by detector: a fault of the detector, which
    /// a test holds at none.
    pub broken: Vec<(&'static str, u64)>,
}

/// Runs the detectors over the facts of one run. A detector that `on` turns off is not run.
///
/// A finding that breaks a rule of a finding ([`Found::check`]), or that names another detector
/// than the one that gave it, is left out and counted in [`Passed::broken`]. Of the findings of
/// one detector that keep the rules, the [`MOST_PER_DETECTOR`] whose stated number is largest are
/// kept, the first in the order of [`Found::key`] where two state the same, and the rest are
/// counted in [`Passed::over`]. The findings that are kept are listed in the order of
/// [`Found::key`], whatever the order of the detectors given, so two passes over one log list the
/// same findings in the same order.
pub fn run(facts: &Facts<'_>, detectors: &[&dyn Detector], on: &dyn Fn(&str) -> bool) -> Passed {
    let mut passed = Passed::default();
    for detector in detectors {
        let name = detector.name();
        if !on(name) {
            continue;
        }
        let (mut kept, broken): (Vec<Found>, Vec<Found>) = detector
            .detect(facts)
            .into_iter()
            .partition(|found| found.detector == name && found.check().is_ok());
        if !broken.is_empty() {
            passed.broken.push((name, broken.len() as u64));
        }
        kept.sort_by(|a, b| {
            let stated = |found: &Found| Reverse(found.numbers.first().map(|number| number.value));
            stated(a)
                .cmp(&stated(b))
                .then_with(|| a.key().cmp(&b.key()))
        });
        if kept.len() > MOST_PER_DETECTOR {
            passed
                .over
                .push((name, (kept.len() - MOST_PER_DETECTOR) as u64));
            kept.truncate(MOST_PER_DETECTOR);
        }
        passed.found.extend(kept);
    }
    passed.found.sort_by(|a, b| a.key().cmp(&b.key()));
    passed.over.sort_unstable();
    passed.broken.sort_unstable();
    passed
}

/// What the daemon follows that a pass reads: its projections, the listed accounts, and the two
/// seams, which phase 1 leaves empty.
#[derive(Clone, Copy)]
pub struct Followed<'a> {
    /// The tree of runs, agents and sessions.
    pub tree: &'a Tree,
    /// The states of the sessions.
    pub activity: &'a Activity,
    /// The decisions of placements.
    pub decisions: &'a Decisions,
    /// Cost.
    pub cost: &'a Cost,
    /// Time.
    pub time: &'a Time,
    /// The listed accounts.
    pub accounts: &'a [Account],
    /// What the shadow rules would have cost, `None` until the router's shadow mode is joined.
    pub shadow: Option<&'a dyn Shadow>,
    /// What each session was given, `None` until a kind holds it.
    pub given: Option<&'a dyn Given>,
}

/// The pass of the daemon over one run: the index of the run read from the store, the facts taken
/// at the end of the run, the norms of its project as of then, and every detector of the
/// installation's own, each on, since every detector records (`rated.rs`). It gives what the pass
/// found and the time the facts are taken at, at which [`super::write::events`] writes it.
///
/// The daemon keeps one `measured` for its whole life ([`Measured`]). It gives `None` where the
/// norms of the run lack the measures of earlier runs that this tick did not take
/// ([`Norms::lacking`]): nothing is written, the run stays due, and a later tick passes it.
///
/// The norms are taken before the index is read, where the run has ended: the time of its facts
/// is its end then, which needs no index (`facts::at`), so a run that waits for its norms reads
/// nothing of the store at a tick. The index of a run that goes on is read first, for its time.
pub fn analyse(
    run: &Run,
    followed: &Followed<'_>,
    measured: &mut Measured,
    reader: &dyn Reader,
) -> Result<Option<(Passed, Timestamp)>, StoreError> {
    let mut read = None;
    let at = match &run.end {
        Some(end) => end.at,
        None => {
            let index = read.insert(Index::read(followed.tree, run.id, reader)?);
            crate::detectors::facts::at(run, index)
        }
    };
    let spine = Spine::of(followed.tree);
    let norms = Norms::for_run(&spine, followed.cost, followed.time, run, at, measured);
    if norms.lacking() > 0 {
        return Ok(None);
    }
    let index = match read {
        Some(index) => index,
        None => Index::read(followed.tree, run.id, reader)?,
    };
    let spent = Spent::of(&spine, followed.cost, run.id);
    if let Some(own) = norms::measures(&spine, &spent, followed.cost, followed.time, run) {
        measured.keep(own);
    }
    let facts = Facts {
        run: run.id,
        project: run.project,
        at,
        tree: followed.tree,
        activity: followed.activity,
        decisions: followed.decisions,
        cost: followed.cost,
        time: followed.time,
        accounts: followed.accounts,
        norms: &norms,
        index: &index,
        spent,
        shadow: followed.shadow,
        given: followed.given,
    };
    Ok(Some((self::run(&facts, &all(), &|_| true), at)))
}

/// The runs that have ended and that the analyser has not run on, the oldest end first, and of two
/// that ended at once the lesser id first: [`MOST_PER_TICK`] of them at most, so that one tick
/// takes a few, and the ticks after it the rest.
pub fn due(tree: &Tree, analysed: &Analysed) -> Vec<RunId> {
    let mut due: Vec<(Timestamp, RunId)> = tree
        .runs()
        .into_iter()
        .filter(|run| !analysed.has(run.id))
        .filter_map(|run| Some((run.end.as_ref()?.at, run.id)))
        .collect();
    due.sort_unstable();
    due.into_iter()
        .take(MOST_PER_TICK)
        .map(|(_, run)| run)
        .collect()
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::finding::Topic;
    use hive_core::id::{NodeId, RunId};
    use hive_core::time::{Duration, Timestamp};
    use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _, rebuild};
    use hive_testkit::golden::samples::Sample;
    use uuid::Uuid;

    use core::cell::Cell;

    use super::*;
    use crate::detectors::cost::READ;
    use crate::detectors::index::{Index, Point};
    use crate::findings::{Measure, Number, write};
    use crate::norms::Norms;

    /// A double of a detector that gives what it is made with, whatever the facts.
    struct Gives {
        name: &'static str,
        found: fn(&dyn Detector) -> Vec<Found>,
    }

    impl Detector for Gives {
        fn name(&self) -> &'static str {
            self.name
        }
        fn about(&self) -> Topic {
            Topic::Reliability
        }
        fn detect(&self, _: &Facts<'_>) -> Vec<Found> {
            (self.found)(self)
        }
    }

    fn point(n: u8) -> Point {
        let at = Timestamp::from_unix_millis(1_900_000_000_000 + i64::from(n)).expect("a time");
        (at, Uuid::from_bytes([n; 16]))
    }

    /// A finding of `count` at the point `n`.
    fn counted(detector: &dyn Detector, count: u64, n: u8) -> Found {
        let numbers = vec![Number::new("count", Measure::Count(count))];
        Found::new(detector, numbers, [point(n)])
    }

    /// Five findings, stated 1 to 5, at points in the other order.
    fn five(detector: &dyn Detector) -> Vec<Found> {
        (1..=5u8)
            .map(|n| counted(detector, u64::from(n), 10 - n))
            .collect()
    }

    /// Two findings that keep the rules, one with no event, and one in another detector's name.
    fn some_broken(detector: &dyn Detector) -> Vec<Found> {
        let mut no_event = counted(detector, 7, 1);
        no_event.events.clear();
        let other = Found {
            detector: "other",
            ..counted(detector, 8, 2)
        };
        vec![
            counted(detector, 2, 3),
            no_event,
            other,
            counted(detector, 1, 4),
        ]
    }

    /// The facts of the run of the sample `cache`, which no detector of this test reads.
    fn with_facts<T>(then: impl FnOnce(&Facts<'_>) -> T) -> T {
        let texts = Sample::Cache.read().expect("the sample reads").texts;
        let at = Timestamp::from_unix_millis(0).expect("a time");
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [5; 10])));
        store.append(texts).expect("the store in memory appends");
        let mut tree = Tree::default();
        rebuild(&mut tree, &store.reader()).expect("the store in memory reads");
        let run = tree.runs()[0].clone();
        let index = Index::read(&tree, run.id, &store.reader()).expect("the store in memory reads");
        let norms = Norms::none();
        let activity = hive_store::projections::tree::activity::Activity::default();
        let decisions = hive_store::projections::tree::decisions::Decisions::default();
        let time = hive_store::projections::time::Time::default();
        let cost = hive_store::projections::cost::Cost::new(
            hive_testkit::runner::bench::prices(Timestamp::MIN),
            hive_store::projections::cost::day::Zone::utc(),
        );
        let facts = Facts {
            run: run.id,
            project: run.project,
            at: crate::detectors::facts::at(&run, &index),
            tree: &tree,
            activity: &activity,
            decisions: &decisions,
            cost: &cost,
            time: &time,
            accounts: &[],
            norms: &norms,
            index: &index,
            spent: Spent::default(),
            shadow: None,
            given: None,
        };
        then(&facts)
    }

    #[test]
    fn a_pass_reads_what_its_run_spent_once_and_keeps_its_measures() {
        // The six runs of the case cost-norm-a, of one project, passed the oldest first.
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/detect/cost-norm-a.yaml");
        let text = std::fs::read_to_string(&file).expect("the case reads");
        let (texts, zone) = crate::detectors::time::played::texts(&text);
        let at = Timestamp::from_unix_millis(0).expect("a time");
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [8; 10])));
        store.append(texts).expect("the store in memory appends");
        let (mut tree, mut activity, mut decisions, mut time) = (
            Tree::default(),
            Activity::default(),
            Decisions::default(),
            Time::default(),
        );
        let mut cost = Cost::new(hive_testkit::runner::bench::prices(Timestamp::MIN), zone);
        rebuild(&mut tree, &store.reader()).expect("the store in memory reads");
        rebuild(&mut activity, &store.reader()).expect("the store in memory reads");
        rebuild(&mut decisions, &store.reader()).expect("the store in memory reads");
        rebuild(&mut cost, &store.reader()).expect("the store in memory reads");
        rebuild(&mut time, &store.reader()).expect("the store in memory reads");
        let followed = Followed {
            tree: &tree,
            activity: &activity,
            decisions: &decisions,
            cost: &cost,
            time: &time,
            accounts: &[],
            shadow: None,
            given: None,
        };
        let mut runs: Vec<Run> = tree.runs().into_iter().cloned().collect();
        runs.reverse();
        assert_eq!(runs.len(), 6);

        // Each pass reads what its run spent once, and the norms read what the passes before it
        // kept.
        let mut measured = Measured::default();
        let mut found = Vec::new();
        for (passed, run) in runs.iter().enumerate() {
            READ.with(|read| read.set((0, 0)));
            let (gave, _) = analyse(run, &followed, &mut measured, &store.reader())
                .expect("the store reads")
                .expect("the norms stand on every run before");
            assert_eq!(READ.with(Cell::get).0, 1, "the pass over run {passed}");
            assert_eq!(
                measured.runs(),
                passed + 1,
                "each pass keeps its own measures"
            );
            found.extend(gave.found);
        }
        assert!(
            found
                .iter()
                .any(|found| found.detector == "cost-above-norm"),
            "the last run stands on the norms kept: {found:?}"
        );

        // A pass with nothing kept, as after a restart, measures each run before once.
        let mut fresh = Measured::default();
        READ.with(|read| read.set((0, 0)));
        analyse(&runs[5], &followed, &mut fresh, &store.reader())
            .expect("the store reads")
            .expect("five runs before are fewer than a tick measures");
        assert_eq!(READ.with(Cell::get).0, 6, "its own, and the five before it");
        for run in &runs {
            assert_eq!(
                fresh.of(run.id),
                measured.of(run.id),
                "the measures taken late are those kept"
            );
        }
    }

    #[test]
    fn a_detector_keeps_its_three_largest_and_the_pass_counts_the_rest() {
        let many = Gives {
            name: "many",
            found: five,
        };
        let passed = with_facts(|facts| run(facts, &[&many], &|_| true));
        let stated: Vec<Option<Measure>> = passed
            .found
            .iter()
            .map(|found| found.number("count"))
            .collect();
        // The three largest, 5, 4 and 3, at the points 5, 6 and 7, listed by their points.
        assert_eq!(
            stated,
            [
                Some(Measure::Count(5)),
                Some(Measure::Count(4)),
                Some(Measure::Count(3))
            ]
        );
        assert_eq!(passed.over, [("many", 2)]);
        assert!(passed.broken.is_empty());
    }

    #[test]
    fn a_broken_finding_is_counted_and_left_out() {
        let broken = Gives {
            name: "broken",
            found: some_broken,
        };
        let passed = with_facts(|facts| run(facts, &[&broken], &|_| true));
        assert_eq!(passed.broken, [("broken", 2)]);
        assert_eq!(passed.found.len(), 2);
        assert!(passed.found.iter().all(|found| found.check().is_ok()));
        assert!(passed.found.iter().all(|found| found.detector == "broken"));
    }

    #[test]
    fn the_findings_are_in_the_order_of_their_keys_whatever_the_order_of_the_detectors() {
        let many = Gives {
            name: "many",
            found: five,
        };
        let broken = Gives {
            name: "broken",
            found: some_broken,
        };
        let (one, two) = with_facts(|facts| {
            (
                run(facts, &[&many, &broken], &|_| true),
                run(facts, &[&broken, &many], &|_| true),
            )
        });
        assert_eq!(one, two);
        let keys: Vec<_> = one.found.iter().map(Found::key).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
        assert_eq!(one.found[0].detector, "broken");

        let off = with_facts(|facts| run(facts, &[&many, &broken], &|name| name != "many"));
        assert!(off.found.iter().all(|found| found.detector == "broken"));
        assert!(off.over.is_empty(), "a detector that is off is not run");
    }

    #[test]
    fn a_run_is_due_once_it_ended_and_until_it_is_marked() {
        let texts = Sample::NightlyImport
            .read()
            .expect("the sample reads")
            .texts;
        let at = Timestamp::from_unix_millis(0).expect("a time");
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [5; 10])));
        store.append(texts).expect("the store in memory appends");
        let mut tree = Tree::default();
        rebuild(&mut tree, &store.reader()).expect("the store in memory reads");
        let ended: Vec<RunId> = tree
            .runs()
            .iter()
            .filter(|run| run.end.is_some())
            .map(|run| run.id)
            .collect();
        assert_eq!(ended.len(), 1, "the run of nightly-import ends");
        let mut analysed = Analysed::default();
        rebuild(&mut analysed, &store.reader()).expect("the store in memory reads");
        assert_eq!(due(&tree, &analysed), ended);

        let node = Draw::given(at, [7; 10]).id(NodeId::new);
        let took = Duration::from_millis(250).expect("a span of time");
        let marker = write::marker(ended[0], at, node, Draw::given(at, [8; 10]), took)
            .expect("the marker is an event");
        store
            .append(vec![
                serde_json::to_string(&marker).expect("an event is JSON"),
            ])
            .expect("the store in memory appends");
        rebuild(&mut analysed, &store.reader()).expect("the store in memory reads");
        assert!(analysed.has(ended[0]), "the marker marks the run");
        assert_eq!(
            due(&tree, &analysed),
            [],
            "a run with its marker is not due"
        );

        let cache = Sample::Cache.read().expect("the sample reads").texts;
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [6; 10])));
        store.append(cache).expect("the store in memory appends");
        let mut going = Tree::default();
        rebuild(&mut going, &store.reader()).expect("the store in memory reads");
        assert!(
            due(&going, &Analysed::default()).is_empty(),
            "a run that goes on is not due"
        );
    }
}
