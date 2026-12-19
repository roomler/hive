//! The ids of the decisions of a hook: drawn from the seed of its stamp, apart from the draws of
//! the events that the adapter observed.
//!
//! The daemon observes a stamped hook with the source of its stamp (`daemon/stamp.rs`), whose
//! n-th draw is the first ten bytes of `HMAC-SHA256(seed, "hive-stamp" | n)`. The decisions of the
//! rules of that hook draw from the same seed under another label, `"hive-rule"`, so that:
//!
//! - an input observed again, sent, refused for a busy daemon, spooled and sent again, makes its
//!   decisions with the ids it made the first time, as its observed events keep theirs;
//! - asking the list never moves the draws of the observed events: a list of no rule and a list of
//!   fifty make the same ids for what the adapter observed.
//!
//! A hook without a stamp, from a shim of an older build, draws its decisions from the daemon's
//! own source, as it draws its observed events.

use std::sync::atomic::{AtomicU64, Ordering};

use hive_api::contract::proof::hmac_sha256;
use hive_core::clock::{Entropy, NoEntropy};
use hive_core::id::RANDOM_BYTES;

use crate::daemon::stamp::SEED_BYTES;

/// The label of the draws of the decisions, before the number of the draw.
pub const LABEL: &[u8] = b"hive-rule";

/// The source of randomness of the decisions of a stamped hook: the n-th draw the same for the
/// same seed, and never a draw of the observed events of that seed.
#[derive(Debug)]
pub struct RuleEntropy {
    seed: [u8; SEED_BYTES],
    drawn: AtomicU64,
}

impl RuleEntropy {
    /// The source of a seed, before its first draw.
    pub fn of(seed: [u8; SEED_BYTES]) -> Self {
        Self {
            seed,
            drawn: AtomicU64::new(0),
        }
    }
}

impl Entropy for RuleEntropy {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let n = self.drawn.fetch_add(1, Ordering::Relaxed);
        let mut message = LABEL.to_vec();
        message.extend_from_slice(&n.to_le_bytes());
        let mac = hmac_sha256(&self.seed, &message);
        let mut bytes = [0; RANDOM_BYTES];
        bytes.copy_from_slice(&mac[..RANDOM_BYTES]);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::clock::check_entropy;
    use proptest::prelude::*;

    use super::*;
    use crate::daemon::stamp::StampEntropy;

    fn draws(entropy: &dyn Entropy, count: usize) -> Vec<[u8; RANDOM_BYTES]> {
        (0..count)
            .map(|_| entropy.draw().unwrap_or_else(|_| panic!("a seed draws")))
            .collect()
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn the_draws_of_a_seed_are_the_same_at_each_observation(
            seed in proptest::array::uniform16(any::<u8>()),
        ) {
            prop_assert_eq!(
                draws(&RuleEntropy::of(seed), 8),
                draws(&RuleEntropy::of(seed), 8)
            );
        }

        #[test]
        fn the_draws_of_the_decisions_are_never_those_of_the_observed_events(
            seed in proptest::array::uniform16(any::<u8>()),
        ) {
            let observed: BTreeSet<_> = draws(&StampEntropy::of(seed), 64).into_iter().collect();
            for draw in draws(&RuleEntropy::of(seed), 64) {
                prop_assert!(!observed.contains(&draw), "a decision drew an observed event's id");
            }
        }
    }

    #[test]
    fn the_draws_of_a_seed_pass_the_check_of_randomness() {
        for seed in [[0; SEED_BYTES], [0xff; SEED_BYTES], *b"hive-rules-seed!"] {
            check_entropy(&RuleEntropy::of(seed))
                .unwrap_or_else(|error| panic!("the draws of {seed:?}: {error:?}"));
        }
    }

    #[test]
    fn the_first_draw_of_a_seed_is_the_hmac_of_the_label_and_zero() {
        let seed = [7; SEED_BYTES];
        let mut message = b"hive-rule".to_vec();
        message.extend_from_slice(&0_u64.to_le_bytes());
        let mac = hmac_sha256(&seed, &message);
        assert_eq!(
            draws(&RuleEntropy::of(seed), 1)[0][..],
            mac[..RANDOM_BYTES],
            "the label of the draws is part of the format of the ids"
        );
    }
}
