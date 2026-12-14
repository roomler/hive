//! Generators of the readings of the status of a session.

use proptest::option::of;
use proptest::prelude::*;

use super::cost::lifetime;
use super::event::{Generator, kind};
use super::{any_count, dial, external_id, limit_reading, money, profile_key, timestamp};
use crate::account::LimitReading;
use crate::event::session::{CacheReading, StatusRead};
use crate::id::ExternalId;

/// Any state of a prompt cache, as a status says it: mostly warm, with or without its expiry and
/// its lifetime, and now and then cold.
pub fn cache_reading() -> impl Strategy<Value = CacheReading> {
    prop_oneof![
        3 => (of(timestamp()), of(lifetime())).prop_map(|(expires_at, lifetime)| {
            CacheReading::Warm {
                expires_at,
                lifetime,
            }
        }),
        1 => Just(CacheReading::Cold {}),
    ]
}

/// The version of a harness, as it reports its own: mostly three numbers, and now and then any id
/// of a harness, which a version may be as well.
fn harness_version() -> impl Strategy<Value = ExternalId> {
    prop_oneof![
        3 => "[0-9]{1,2}\\.[0-9]{1,2}\\.[0-9]{1,3}"
            .prop_map(|text| ExternalId::try_from(text).unwrap()),
        1 => external_id(),
    ]
}

/// The readings of the limits of one status: up to three, each of a window of its own, in any
/// order, and none of a window that Hive knows by name under that name as one that the harness
/// reported.
fn limits() -> impl Strategy<Value = Vec<LimitReading>> {
    proptest::collection::vec(limit_reading(), 0..4)
        .prop_map(|mut readings| {
            readings.retain(|reading| !StatusRead::names_a_known_window(&reading.window));
            readings.sort_by(|a, b| a.window.cmp(&b.window));
            readings.dedup_by(|a, b| a.window == b.window);
            readings
        })
        .prop_shuffle()
}

/// Any reading of the status of a session that keeps the rule of its kind: no window twice, and
/// none named two ways.
pub fn status_read() -> impl Strategy<Value = StatusRead> {
    (
        of(harness_version()),
        of(dial()),
        of(dial()),
        of(money()),
        of(any_count()),
        of(any_count()),
        limits(),
        of(cache_reading()),
        of(profile_key()),
    )
        .prop_map(
            |(
                harness_version,
                model,
                effort,
                harness_cost,
                context,
                context_window,
                limits,
                cache,
                profile,
            )| StatusRead {
                harness_version,
                model,
                effort,
                harness_cost,
                context,
                context_window,
                limits,
                cache,
                profile,
            },
        )
}

/// The generator of the data of a reading of a status.
pub(super) fn status_kinds() -> Vec<Generator> {
    vec![kind(status_read())]
}
