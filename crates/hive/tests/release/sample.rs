//! The sample of the check of an upgrade: the twelve hours and 25 minutes of the golden log
//! `ep-7` of the test kit, written into a home by the store of this checkout.
//!
//! The job `sample` of `release.yml` runs it from the checkout of the tag before, with
//! `HIVE_SAMPLE_OUT` naming a folder, so the database is the one that the release before writes,
//! and the repository keeps no database of its own (B22's design, open point 7). The job
//! `upgrade` puts that home under the release of this tag ([`super::upgrade`]). Without the
//! variable the test passes at once and writes nothing.
//!
//! The home holds the ids of a home of its own beside the store, as `tests/daemon/examples.rs`
//! writes them: a node and a project for what no project declares that the log never names, and
//! the person of the installation of the log, so that every node of the log is judged by its
//! reports.

use std::fs;
use std::path::{Path, PathBuf};

use hive::daemon::ids::write_ids;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::{NodeId, ProjectId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use hive_store::contract::Writer as _;
use hive_store::ingest::Home as Ids;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_testkit::golden::samples::Sample;
use hive_testkit::mock_api::golden::GoldenLog;

/// The variable that names the folder into which the sample is written, as a home.
pub(crate) const SAMPLE_OUT_VAR: &str = "HIVE_SAMPLE_OUT";

#[test]
fn write_the_twelve_hour_sample() {
    let Some(out) = std::env::var_os(SAMPLE_OUT_VAR).map(PathBuf::from) else {
        return;
    };
    let log = Sample::Ep7.read().expect("the sample ep-7 reads");
    write(&out, &log);
}

/// Writes the ids of a home of its own and every line of `log` into the home `home`, through the
/// store of this checkout, which it closes.
pub(crate) fn write(home: &Path, log: &GoldenLog) {
    fs::create_dir_all(home).unwrap_or_else(|why| panic!("{}: {why}", home.display()));
    let ids = Ids {
        node: NodeId::new(Timestamp::MIN, [0x5a; RANDOM_BYTES]),
        person: log.views.installation.person,
        unfiled: ProjectId::new(Timestamp::MIN, [0x5b; RANDOM_BYTES]),
    };
    write_ids(home, &ids).unwrap_or_else(|why| panic!("the ids of {}: {why}", home.display()));
    let mut store = opened(home);
    let appended = store
        .append(log.texts.clone())
        .unwrap_or_else(|why| panic!("the store takes the log: {why}"));
    assert_eq!(appended.len(), log.texts.len(), "each line of the log");
    store
        .close()
        .unwrap_or_else(|why| panic!("the store closes: {why}"));
}

/// The store of the home `home`, opened by this checkout.
pub(crate) fn opened(home: &Path) -> SqliteStore {
    // The ids of the store are drawn at the least time from a seed, so that two runs write the
    // same store.
    let made = draw(
        &SimulatedClock::new(Timestamp::MIN),
        &SeededEntropy::new(11),
    )
    .expect("seeded entropy draws");
    SqliteStore::open(
        home,
        made,
        &Roots::of_this_process(),
        hive::cli::db::pause(),
    )
    .unwrap_or_else(|why| panic!("the store of {} opens: {why}", home.display()))
    .store
}
