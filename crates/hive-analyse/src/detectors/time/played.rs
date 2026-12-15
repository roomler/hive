//! Logs for the unit tests of the detectors: a scenario of the kit written in the test, played on
//! the bench, and folded as the daemon folds it, with the facts of its first run.
//!
//! A unit test holds one rule of a detector to a log as short as the rule, so it writes the
//! scenario beside its asserts. The cases of `tests/detect/` hold the detectors to whole runs.

use std::path::Path;

use hive_core::account::Account;
use hive_core::clock::Draw;
use hive_core::spine::Run;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Projection, Store as _, StoreId, Writer as _, rebuild};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
use hive_testkit::golden::check;
use hive_testkit::runner::bench;
use hive_testkit::scenario::expand::expand;
use hive_testkit::scenario::read::read;

use crate::detectors::Facts;
use crate::detectors::cost::Spent;
use crate::detectors::facts::Given;
use crate::detectors::index::Index;
use crate::norms::Norms;

/// The head of a scenario of one run `one` in the project `shop`, from 09:00: what a scenario
/// of a unit test writes before its sessions.
pub(crate) const HEAD: &str = "scenario: 1
name: a run of a unit test of the detectors
clock: simulated
seed: 3
start: 2030-03-04T09:00:00Z
world:
  node: desk
  person: dev
  zone: UTC
  projects:
    - name: shop
runs:
  - id: one
    project: shop
    goal: Change the cart.
    trigger: prompt
";

/// A scenario played and folded.
pub(crate) struct Played {
    /// The tree.
    pub(crate) tree: Tree,
    /// The states.
    pub(crate) activity: Activity,
    /// The decisions of placements.
    pub(crate) decisions: Decisions,
    /// Cost, at the bench's prices.
    pub(crate) cost: Cost,
    /// Time.
    pub(crate) time: Time,
    /// The first run of the log.
    pub(crate) run: Run,
    /// The index of that run.
    pub(crate) index: Index,
    /// No norms.
    pub(crate) norms: Norms,
}

/// A projection rebuilt from every event of a store.
fn rebuilt<P: Projection>(mut projection: P, store: &MemoryStore) -> P {
    rebuild(&mut projection, &store.reader()).expect("the store in memory reads");
    projection
}

/// Plays a scenario written as text on the bench, holds its log to the rules of a golden log, and
/// folds it.
pub(crate) fn play(scenario: &str) -> Played {
    let (texts, zone) = texts(scenario);
    fold(texts, zone)
}

/// The texts of the log of a scenario written as text, played on the bench and held to the rules
/// of a golden log, and the zone that it states.
pub(crate) fn texts(scenario: &str) -> (Vec<String>, Zone) {
    let file = Path::new("unit.yaml");
    let scenario = read(file, scenario).unwrap_or_else(|why| panic!("{why}"));
    let plan = expand(&scenario).unwrap_or_else(|why| panic!("the scenario expands: {why}"));
    let log = bench::play(&plan).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
    let broken = check::check(&log);
    assert!(broken.is_empty(), "the log keeps the rules: {broken:?}");
    let zone = Zone::named(&log.views.installation.zone).expect("the zone of the log");
    (log.texts, zone)
}

/// The texts of a log folded, in a zone.
pub(crate) fn fold(texts: Vec<String>, zone: Zone) -> Played {
    let at = Timestamp::from_unix_millis(0).expect("a time");
    let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [11; 10])));
    store.append(texts).expect("the store in memory appends");
    let tree = rebuilt(Tree::default(), &store);
    let run = tree
        .runs()
        .last()
        .map(|run| (*run).clone())
        .expect("the log holds a run");
    let index = Index::read(&tree, run.id, &store.reader()).expect("the store in memory reads");
    Played {
        activity: rebuilt(Activity::default(), &store),
        decisions: rebuilt(Decisions::default(), &store),
        cost: rebuilt(Cost::new(bench::prices(Timestamp::MIN), zone), &store),
        time: rebuilt(Time::default(), &store),
        tree,
        run,
        index,
        norms: Norms::none(),
    }
}

impl Played {
    /// The facts of the run, taken at its end or its last event, with no seams.
    pub(crate) fn facts(&self) -> Facts<'_> {
        self.facts_with(
            crate::detectors::facts::at(&self.run, &self.index),
            &[],
            None,
        )
    }

    /// The facts of the run, taken at a time, with the listed accounts and what each session was
    /// given.
    pub(crate) fn facts_with<'a>(
        &'a self,
        at: Timestamp,
        accounts: &'a [Account],
        given: Option<&'a dyn Given>,
    ) -> Facts<'a> {
        Facts {
            run: self.run.id,
            project: self.run.project,
            at,
            tree: &self.tree,
            activity: &self.activity,
            decisions: &self.decisions,
            cost: &self.cost,
            time: &self.time,
            accounts,
            norms: &self.norms,
            index: &self.index,
            spent: Spent::of(&Spine::of(&self.tree), &self.cost, self.run.id),
            shadow: None,
            given,
        }
    }

    /// A time after the start of the run, in seconds.
    pub(crate) fn after(&self, seconds: i64) -> Timestamp {
        Timestamp::from_unix_millis(self.run.started_at.unix_millis() + seconds * 1000)
            .expect("a time")
    }
}
