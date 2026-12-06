//! Generators for the property tests, and the one configuration they run with.
//!
//! Every property test runs from a fixed seed and keeps no file of failures, so a failure in CI is
//! the same failure on every machine. The steps that follow add their generators here.

use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, RngSeed};

use crate::time::Timestamp;

/// The configuration of every property test: a fixed seed, no file of failures, and every setting
/// that the environment could change pinned to proptest's own default, so that a variable such as
/// `PROPTEST_RNG_ALGORITHM` on a runner changes no case.
pub fn config() -> Config {
    Config {
        cases: 256,
        rng_seed: RngSeed::Fixed(0x4849_5645_4233),
        rng_algorithm: RngAlgorithm::ChaCha,
        failure_persistence: None,
        max_local_rejects: 65_536,
        max_global_rejects: 1024,
        max_flat_map_regens: 1_000_000,
        max_default_size_range: 100,
        max_shrink_time: 0,
        max_shrink_iters: u32::MAX,
        ..Config::default()
    }
}

/// Any timestamp in the range.
pub fn timestamp() -> impl Strategy<Value = Timestamp> {
    (0..=Timestamp::MAX.unix_millis())
        .prop_map(|millis| Timestamp::from_unix_millis(millis).unwrap())
}
