//! The memory that the daemon let go, given back to the system (`memory.rs`): once the daemon
//! serves, and once a minute at the most where a group folded, with the hub free.

use std::sync::{Arc, Mutex, mpsc};

use hive_store::contract::StoreError;
use hive_store::log::follow::Followers;
use hive_store::log::writer::Log;
use hive_store::sqlite::SqliteStore;

use super::super::super::{Hub, Rebuilt, lock};
use super::before::of_the_step;
use super::{Bench, DAY_MS, Stamp, after, folded, post};
use crate::daemon::keep::QUEUE_OF_JOBS;
use crate::daemon::listen::{close_on_the_tick, tick_of_the_ends};

/// Has `hub` tell `told`, each time that it would give memory back, whether its lock was free then.
fn tells(hub: &Arc<Mutex<Hub<SqliteStore>>>, told: mpsc::Sender<bool>) {
    let of_the_hub = Arc::downgrade(hub);
    lock(hub).gives_back = Arc::new(move || {
        let hub = of_the_hub.upgrade().expect("the hub stands");
        let free = hub.try_lock().is_ok();
        let _ = told.send(free);
    });
}

/// A runtime of a test.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test")
}

/// The memory of a group that folded is given back on the tick that folded it, where that tick counts,
/// and otherwise on the next that does, once for all that folded since the last time. A tick that
/// finds nothing let go asks for nothing, the first one too.
#[test]
fn the_memory_of_a_fold_is_given_back_once_a_minute_with_the_hub_free() {
    let (hooks, others) = (of_the_step(0), of_the_step(6));
    let mut bench = Bench::new("fold-given-back", hooks[0].0.at);
    let mut hub = bench.hub(true);
    let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
        .expect("the writer of the store starts");
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let later = |stamp: &Stamp| Stamp {
        at: after(stamp.at, DAY_MS),
        ..*stamp
    };
    for (stamp, input) in &others {
        post(&bench, &mut hub, &later(stamp), input);
    }
    let first = hooks[0].0.at;
    let hub = Arc::new(Mutex::new(hub));
    let (told, tells_of) = mpsc::channel();
    tells(&hub, told);
    let runtime = runtime();
    let mut seen = Vec::new();
    // The second session ends an hour and a day after the first. The fourth tick comes two seconds
    // after the third and the fifth two after that, so neither counts, and the sixth a minute after.
    for hours in [2, 3, 28, 60, 60, 60, 60] {
        bench.clock.set(after(first, hours * 3_600_000));
        let _ = runtime.block_on(tick_of_the_ends(&hub));
        let given: Vec<bool> = tells_of.try_iter().collect();
        seen.push((folded(&lock(&hub)), given));
    }
    drop(runtime);
    assert_eq!(
        seen,
        [
            (0, vec![]),
            (0, vec![]),
            (1, vec![true]),
            (2, vec![]),
            (2, vec![]),
            (2, vec![true]),
            (2, vec![]),
        ],
        "the groups folded after each tick, and whether the hub was free at each time that memory was given back: Hub::lets_go in crates/hive/src/daemon/hub/fold.rs"
    );
    let hub = (Arc::into_inner(hub)
        .expect("the test holds the hub alone")
        .into_inner())
    .expect("the hub");
    drop(hub);
    bench.store = Some(running.stop().expect("the writer stops"));
}

/// What the start let go is given back once the daemon serves, before the wait for the first tick.
#[test]
fn what_the_start_let_go_is_given_back_once_the_daemon_serves() {
    let hooks = of_the_step(0);
    let mut bench = Bench::new("start-given-back", hooks[0].0.at);
    let hub = Arc::new(Mutex::new(bench.hub(true)));
    let (told, tells_of) = mpsc::channel();
    tells(&hub, told);
    let runtime = runtime();
    runtime.spawn(close_on_the_tick(Arc::clone(&hub), Arc::new(|| true)));
    let given = tells_of.recv_timeout(std::time::Duration::from_secs(30));
    assert_eq!(
        given,
        Ok(true),
        "the memory of the start is given back with the hub free: close_on_the_tick in crates/hive/src/daemon/listen.rs"
    );
    runtime.shutdown_background();
}

/// The projections whose place a rebuild took, here one by a new price table, are given back on the
/// next tick that counts, once, though no group folded. So is what a rebuild built that failed.
#[test]
fn the_memory_of_a_rebuild_is_given_back_on_the_next_tick_that_counts() {
    let hooks = of_the_step(0);
    let mut bench = Bench::new("rebuild-given-back", hooks[0].0.at);
    let mut hub = bench.hub(true);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let table = hive_core::cost::PriceTable::new(hive_core::cost::PriceTableFields {
        as_of: hive_core::time::Timestamp::from_unix_millis(1).expect("a time"),
        neutral: Vec::new(),
        tokens: Vec::new(),
        uses: Vec::new(),
    })
    .expect("a table");
    hub.define(hive_api::server::read::World::default(), Some(table));
    let hub = Arc::new(Mutex::new(hub));
    let (told, tells_of) = mpsc::channel();
    tells(&hub, told);
    let runtime = runtime();
    let mut seen = Vec::new();
    for fails in [false, false, true] {
        if fails {
            lock(&hub).rebuilt(Rebuilt {
                followers: Followers::new(),
                failed: Some(StoreError::new("the test fails the rebuild")),
            });
        }
        let _ = runtime.block_on(tick_of_the_ends(&hub));
        let given: Vec<bool> = tells_of.try_iter().collect();
        seen.push((folded(&lock(&hub)), given));
    }
    drop(runtime);
    assert_eq!(
        seen,
        [(0, vec![true]), (0, vec![]), (0, vec![true])],
        "the groups folded after each tick, and whether the hub was free at each time that memory was given back: Hub::rebuilt in crates/hive/src/daemon/hub.rs"
    );
}
