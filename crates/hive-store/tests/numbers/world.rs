//! The world of a golden log of the bench, and the projections of its first events.

use std::path::PathBuf;

use hive_core::account::Account;
use hive_core::clock::Draw;
use hive_core::cost::{Count, PriceTable};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Projection, Store, StoreId, Writer, rebuild};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::Limits;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_testkit::golden::format::{Checkpoint, GoldenLog};
use hive_testkit::runner::bench;

/// The folders of the golden logs of the bench, in order.
pub fn folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(hive_testkit::golden::logs())
        .expect("the folder of the golden logs of the kit reads")
        .map(|entry| entry.expect("an entry of the folder of the logs").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// The world that the bench plays a log in.
pub struct World {
    /// The bench's price table, from the start of time.
    pub prices: PriceTable,
    /// The zone of the log's installation.
    pub zone: Zone,
    /// The listed accounts of the views.
    pub accounts: Vec<Account>,
}

impl World {
    /// The world of a log at a checkpoint.
    pub fn of(log: &GoldenLog, checkpoint: &Checkpoint) -> Self {
        Self {
            prices: bench::prices(Timestamp::MIN),
            zone: Zone::named(&log.views.installation.zone).expect("the zone of a golden log"),
            accounts: checkpoint
                .views
                .accounts
                .iter()
                .filter_map(|view| view.account.clone())
                .collect(),
        }
    }

    /// The window of a model of the bench.
    pub fn window(model: &DialSetting) -> Option<Count> {
        bench::MODELS
            .iter()
            .find(|known| known.name == model.as_str())
            .map(|known| Count::new(known.window).expect("a window is a count"))
    }
}

/// The projections of the first events of a log.
pub struct Projected {
    /// The tree.
    pub tree: Tree,
    /// Cost, with the cache clocks.
    pub cost: Cost,
    /// Time.
    pub time: Time,
    /// Limits.
    pub limits: Limits,
}

/// A store in memory that holds the first `after` events of a log, appended in the order of the
/// log in one batch.
pub fn store(log: &GoldenLog, after: u32) -> MemoryStore {
    stored(&log.texts[..after as usize])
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

/// The projections of the first `after` events of a log, appended to a store in memory in the
/// order of the log, in its world. A test that reads fewer of them rebuilds those alone from
/// [`store`] with [`rebuilt`].
pub fn projected(log: &GoldenLog, after: u32, world: &World) -> Projected {
    let store = store(log, after);
    Projected {
        tree: rebuilt(Tree::default(), &store),
        cost: rebuilt(Cost::new(world.prices.clone(), world.zone.clone()), &store),
        time: rebuilt(Time::default(), &store),
        limits: rebuilt(Limits::default(), &store),
    }
}
