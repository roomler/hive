//! The world of the tests of the detectors: the logs that they read, the projections of a log as
//! the daemon folds them, and the facts of one of its runs.
//!
//! A log is a sample of the kit or a case of this crate ([`Log`]). A case is a scenario of the
//! kit, `fixtures/detect/<case>.yaml`, which the bench plays. Its log is held as the golden file
//! `fixtures/detect/<case>/events.jsonl` by one test alone
//! (`cases::every_case_plays_to_its_golden_log`), so that no test reads a file that another one
//! writes, and every other test plays the case again.

use std::fs;
use std::path::{Path, PathBuf};

use hive_analyse::detectors::cost::Spent;
use hive_analyse::detectors::facts::{Predicted, Shadow};
use hive_analyse::detectors::given::GivenReports;
use hive_analyse::detectors::index::Index;
use hive_analyse::detectors::shadow::ShadowMode;
use hive_analyse::detectors::{Detector, Facts};
use hive_analyse::findings::Found;
use hive_analyse::findings::pass::{self, Followed, Passed};
use hive_analyse::norms::{Measured, Norms};
use hive_core::clock::Draw;
use hive_core::cost::PriceTable;
use hive_core::id::SessionId;
use hive_core::spine::Run;
use hive_core::time::Timestamp;
use hive_router::shadow::ledger::Ledger;
use hive_store::contract::{MemoryStore, Projection, Store, StoreId, Writer, rebuild};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
use hive_testkit::golden::check;
use hive_testkit::golden::format::GoldenLog;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::bench;
use hive_testkit::scenario::Scenario;
use hive_testkit::scenario::expand::expand;
use hive_testkit::scenario::read::read;

/// The folder of the cases: `fixtures/detect/` of this crate.
pub fn cases() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("detect")
}

/// Every case, by its name, in the order of the names: each scenario of [`cases`].
pub fn every_case() -> Vec<String> {
    let folder = cases();
    let entries = fs::read_dir(&folder)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", folder.display()));
    let mut names: Vec<String> = entries
        .map(|entry| entry.expect("an entry of the folder of the cases").path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "yaml"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .collect();
    names.sort();
    names
}

/// Every log that a detector is held to: each case, by its name, and each sample of the kit.
pub fn every_log() -> Vec<Log> {
    every_case()
        .into_iter()
        .map(|case| Log::Case(Box::leak(case.into_boxed_str())))
        .chain(Sample::ALL.iter().map(|sample| Log::Sample(*sample)))
        .collect()
}

/// A log that a detector is held to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Log {
    /// A sample run of the kit, read from its golden log.
    Sample(Sample),
    /// A case of this crate, by its name, played on the bench.
    Case(&'static str),
}

impl Log {
    /// Its name: the name of the sample, or of the case.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sample(sample) => sample.name(),
            Self::Case(case) => case,
        }
    }

    /// The log: the golden log of a sample, or the play of a case on the bench.
    pub fn log(self) -> GoldenLog {
        match self {
            Self::Sample(sample) => sample
                .read()
                .unwrap_or_else(|why| panic!("the sample {} reads: {why}", sample.name())),
            Self::Case(case) => play(case),
        }
    }
}

/// The scenario of a case.
pub fn scenario(case: &str) -> Scenario {
    let file = cases().join(format!("{case}.yaml"));
    let text = fs::read_to_string(&file)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
    let scenario = read(&file, &text).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(
        scenario.expect.events.as_deref(),
        Some(case),
        "the case {case} names its golden log by its own name"
    );
    scenario
}

/// A case played on the bench, held to the rules of a golden log.
pub fn play(case: &str) -> GoldenLog {
    let plan = expand(&scenario(case))
        .unwrap_or_else(|why| panic!("the case {case} does not expand: {why}"));
    let log = bench::play(&plan)
        .unwrap_or_else(|why| panic!("the case {case} does not play on the bench: {why}"));
    let broken = check::check(&log);
    assert!(
        broken.is_empty(),
        "the log of the case {case} breaks the rules of a golden log:\n{}",
        broken.join("\n")
    );
    log
}

/// The projections of a log.
pub struct Folded {
    /// The store in memory that holds the log.
    pub store: MemoryStore,
    /// The tree.
    pub tree: Tree,
    /// The states.
    pub activity: Activity,
    /// The decisions of placements.
    pub decisions: Decisions,
    /// Cost.
    pub cost: Cost,
    /// Time.
    pub time: Time,
    /// The ledger of shadow mode, which the seam to the router reads.
    pub ledger: Ledger,
    /// The reports of what each session was given, the seam of what a session was given.
    pub given: GivenReports,
}

/// The seam to the router over the log, as the daemon is to give it to the pass: the ledger of
/// shadow mode and the projection of cost, read by [`ShadowMode`].
impl Shadow for Folded {
    fn predicted(&self, session: SessionId) -> Option<Predicted> {
        ShadowMode {
            ledger: &self.ledger,
            cost: &self.cost,
        }
        .predicted(session)
    }
}

impl Folded {
    /// The runs of the log, oldest first: by their start, and then by their id.
    pub fn runs(&self) -> Vec<Run> {
        let mut runs: Vec<Run> = self.tree.runs().into_iter().cloned().collect();
        runs.reverse();
        runs
    }

    /// The index of a run.
    pub fn index(&self, run: &Run) -> Index {
        Index::read(&self.tree, run.id, &self.store.reader()).expect("the store in memory reads")
    }
}

/// A store in memory that holds the given texts, appended in their order in one batch.
pub fn stored(texts: &[String]) -> MemoryStore {
    let at = Timestamp::from_unix_millis(0).expect("a time");
    let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [7; 10])));
    store
        .append(texts.to_vec())
        .expect("the store in memory appends");
    store
}

/// A projection rebuilt from every event of a store.
pub fn rebuilt<P: Projection>(mut projection: P, store: &MemoryStore) -> P {
    rebuild(&mut projection, &store.reader()).expect("the store in memory reads");
    projection
}

/// The bench's prices, from the start of time.
pub fn prices() -> PriceTable {
    bench::prices(Timestamp::MIN)
}

/// The projections of the texts of a log, in the world of the bench.
pub fn folded(texts: &[String], zone: Zone) -> Folded {
    let store = stored(texts);
    Folded {
        tree: rebuilt(Tree::default(), &store),
        activity: rebuilt(Activity::default(), &store),
        decisions: rebuilt(Decisions::default(), &store),
        cost: rebuilt(Cost::new(prices(), zone), &store),
        time: rebuilt(Time::default(), &store),
        ledger: rebuilt(Ledger::new(), &store),
        given: rebuilt(GivenReports::new(), &store),
        store,
    }
}

/// The projections of a log, in the zone that it states.
pub fn folded_log(log: &GoldenLog) -> Folded {
    let zone = Zone::named(&log.views.installation.zone).expect("the zone of a golden log");
    folded(&log.texts, zone)
}

/// The facts of one run of a folded log, taken at the time that its end or its last event gives,
/// with no seams and the given norms.
pub fn facts<'a>(folded: &'a Folded, run: &Run, norms: &'a Norms, index: &'a Index) -> Facts<'a> {
    Facts {
        run: run.id,
        project: run.project,
        at: hive_analyse::detectors::facts::at(run, index),
        tree: &folded.tree,
        activity: &folded.activity,
        decisions: &folded.decisions,
        cost: &folded.cost,
        time: &folded.time,
        accounts: &[],
        norms,
        index,
        spent: Spent::of(&Spine::of(&folded.tree), &folded.cost, run.id),
        shadow: None,
        given: None,
    }
}

/// What one detector finds in each run of a log, with no norms and no seams, the runs oldest
/// first.
pub fn found_by(detector: &dyn Detector, log: Log) -> Vec<Found> {
    let folded = folded_log(&log.log());
    let norms = Norms::none();
    folded
        .runs()
        .iter()
        .flat_map(|run| {
            let index = folded.index(run);
            detector.detect(&facts(&folded, run, &norms, &index))
        })
        .collect()
}

/// The pass over one run of a folded log, as the daemon makes it at the end of the run
/// (`pass::analyse`): every detector, the norms of the earlier runs of its project in the log, the
/// seam to the router and the seam of what a session was given over the log, the facts taken at
/// its end or its last event.
pub fn passed(folded: &Folded, run: &Run) -> Passed {
    passed_with(folded, run, &mut Measured::default())
}

/// The pass over one run of a folded log, with the measures kept of the runs passed before it,
/// which it keeps its own measures in.
pub fn passed_with(folded: &Folded, run: &Run, measured: &mut Measured) -> Passed {
    let followed = Followed {
        tree: &folded.tree,
        activity: &folded.activity,
        decisions: &folded.decisions,
        cost: &folded.cost,
        time: &folded.time,
        accounts: &[],
        shadow: Some(folded),
        given: Some(&folded.given),
    };
    pass::analyse(run, &followed, measured, &folded.store.reader())
        .expect("the store in memory reads")
        .expect("the norms stand on every run before")
        .0
}

/// The pass over each run of a log, the runs oldest first, each keeping its measures for the
/// norms of the runs after it, as the daemon keeps them.
pub fn passes(log: Log) -> Vec<(Run, Passed)> {
    let folded = folded_log(&log.log());
    let mut measured = Measured::default();
    folded
        .runs()
        .into_iter()
        .map(|run| {
            let passed = passed_with(&folded, &run, &mut measured);
            (run, passed)
        })
        .collect()
}
