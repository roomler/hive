//! The property layer: the findings of a log do not depend on the order in which the events of one
//! instant are stored, nor on the batches in which they come.
//!
//! The strategy takes a log among cases that set off most detectors and a sample of the kit, and
//! shuffles the events of each instant among the places of that instant in the log, or cuts the
//! log into batches at drawn places, which the projections follow one by one as the daemon follows
//! its store. The pass over each run gives the same findings, in the same order, with the same
//! numbers and the same events, as the pass over the log as it was played.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use hive_analyse::detectors::given::GivenReports;
use hive_analyse::findings::pass::Passed;
use hive_core::clock::Draw;
use hive_core::event::ReadEvent;
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use hive_router::shadow::ledger::Ledger;
use hive_store::contract::{
    MemoryStore, Position, Projection, Store as _, StoreId, Writer as _, catch_up,
};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
use hive_testkit::golden::samples::Sample;
use proptest::collection::vec;
use proptest::prelude::*;

use super::world::{Folded, Log, folded, passed, prices};

/// The logs that the properties draw from: cases in which most detectors fire, and the cache of
/// one session.
const LOGS: &[Log] = &[
    Log::Case("unreliable-build"),
    Log::Case("time-person"),
    Log::Case("cost-heavy"),
    Log::Case("carried-unused"),
    Log::Sample(Sample::Cache),
];

/// A log as the properties take it: its texts, the zone of its days, the instant of each text, and
/// the passes over its runs as it was played.
struct Played {
    texts: Vec<String>,
    zone: Zone,
    instants: Vec<Option<Timestamp>>,
    passes: Vec<Passed>,
}

/// The log of [`LOGS`] at `at`, played once for every case of a property.
fn played(at: usize) -> &'static Played {
    static PLAYED: OnceLock<Vec<Played>> = OnceLock::new();
    &PLAYED.get_or_init(|| {
        LOGS.iter()
            .map(|log| {
                let log = log.log();
                let zone = Zone::named(&log.views.installation.zone).expect("the zone of a log");
                let instants = log
                    .texts
                    .iter()
                    .map(|text| match text.parse::<ReadEvent>().ok()? {
                        ReadEvent::Read(event) => Some(event.at),
                        ReadEvent::Unread(unread) => unread.at(),
                    })
                    .collect();
                let passes = passes_of(&folded(&log.texts, zone.clone()));
                Played {
                    texts: log.texts,
                    zone,
                    instants,
                    passes,
                }
            })
            .collect()
    })[at]
}

/// The pass over each run of a folded log, the runs oldest first.
fn passes_of(folded: &Folded) -> Vec<Passed> {
    folded
        .runs()
        .iter()
        .map(|run| passed(folded, run))
        .collect()
}

/// A log and a key for each of its texts.
fn keyed() -> impl Strategy<Value = (usize, Vec<u32>)> {
    (0..LOGS.len()).prop_flat_map(|at| (Just(at), vec(any::<u32>(), played(at).texts.len())))
}

/// A log and the places at which it is cut into batches.
fn cut() -> impl Strategy<Value = (usize, Vec<usize>)> {
    (0..LOGS.len()).prop_flat_map(|at| (Just(at), vec(0..=played(at).texts.len(), 0..6)))
}

/// A projection that follows a store, with the position it reached.
struct Following<P: Projection> {
    projection: P,
    reached: Option<Position>,
}

impl<P: Projection> Following<P> {
    fn new(projection: P) -> Self {
        Self {
            projection,
            reached: None,
        }
    }

    /// Applies what the store holds after the position reached.
    fn follow(&mut self, store: &MemoryStore) {
        self.reached = catch_up(&mut self.projection, &store.reader(), self.reached.as_ref())
            .expect("the store in memory reads");
    }
}

proptest! {
    #![proptest_config(config())]

    /// The events of each instant, put in the order of their drawn keys among the places that the
    /// instant holds in the log, give the findings of the log as it was played.
    #[test]
    fn the_findings_do_not_depend_on_the_order_of_one_instant((at, keys) in keyed()) {
        let played = played(at);
        let mut places: BTreeMap<Option<Timestamp>, Vec<usize>> = BTreeMap::new();
        for (place, instant) in played.instants.iter().enumerate() {
            places.entry(*instant).or_default().push(place);
        }
        let mut texts = played.texts.clone();
        for places in places.values() {
            let mut drawn = places.clone();
            drawn.sort_by_key(|place| (keys[*place], *place));
            for (to, from) in places.iter().zip(drawn) {
                texts[*to].clone_from(&played.texts[from]);
            }
        }
        let shuffled = passes_of(&folded(&texts, played.zone.clone()));
        prop_assert_eq!(&shuffled, &played.passes, "{}", LOGS[at].name());
    }

    /// The log appended in batches cut at drawn places, with the projections following the store
    /// after each batch, gives the findings of the log folded in one.
    #[test]
    fn the_findings_do_not_depend_on_the_batches((at, mut cuts) in cut()) {
        let played = played(at);
        cuts.push(0);
        cuts.push(played.texts.len());
        cuts.sort_unstable();
        cuts.dedup();
        let made = Draw::given(Timestamp::MIN, [7; 10]);
        let mut store = MemoryStore::new(StoreId::new(made));
        let mut tree = Following::new(Tree::default());
        let mut activity = Following::new(Activity::default());
        let mut decisions = Following::new(Decisions::default());
        let mut cost = Following::new(Cost::new(prices(), played.zone.clone()));
        let mut time = Following::new(Time::default());
        let mut ledger = Following::new(Ledger::new());
        let mut given = Following::new(GivenReports::new());
        for batch in cuts.windows(2) {
            store
                .append(played.texts[batch[0]..batch[1]].to_vec())
                .expect("the store in memory appends");
            tree.follow(&store);
            activity.follow(&store);
            decisions.follow(&store);
            cost.follow(&store);
            time.follow(&store);
            ledger.follow(&store);
            given.follow(&store);
        }
        let folded = Folded {
            store,
            tree: tree.projection,
            activity: activity.projection,
            decisions: decisions.projection,
            cost: cost.projection,
            time: time.projection,
            ledger: ledger.projection,
            given: given.projection,
        };
        prop_assert_eq!(&passes_of(&folded), &played.passes, "{}", LOGS[at].name());
    }
}
