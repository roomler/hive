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
//! The decision that the shim made by the table where no daemon answered (`fallback.rs`) is recorded
//! by the drain, from the frame of the hook in the spool. It draws under a third label,
//! `"hive-rule-shim"` ([`RuleEntropy::of_the_shim`]): a daemon that answered too late may have kept
//! its own decisions of the same hook, under the same seed, and the two are two decisions, each
//! with its id.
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

/// The label of the draws of the decision that the shim made where no daemon answered, before the
/// number of the draw.
pub const SHIM_LABEL: &[u8] = b"hive-rule-shim";

/// The source of randomness of the decisions of a stamped hook: the n-th draw the same for the
/// same seed, and never a draw of the observed events of that seed.
#[derive(Debug)]
pub struct RuleEntropy {
    label: &'static [u8],
    seed: [u8; SEED_BYTES],
    drawn: AtomicU64,
}

impl RuleEntropy {
    /// The source of a seed, before its first draw.
    pub fn of(seed: [u8; SEED_BYTES]) -> Self {
        Self::under(LABEL, seed)
    }

    /// The source of the decision that the shim made of the hook of a seed, before its first
    /// draw: never a draw of the decisions that a daemon made of that hook.
    pub fn of_the_shim(seed: [u8; SEED_BYTES]) -> Self {
        Self::under(SHIM_LABEL, seed)
    }

    fn under(label: &'static [u8], seed: [u8; SEED_BYTES]) -> Self {
        Self {
            label,
            seed,
            drawn: AtomicU64::new(0),
        }
    }
}

impl Entropy for RuleEntropy {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let n = self.drawn.fetch_add(1, Ordering::Relaxed);
        let mut message = self.label.to_vec();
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
            let decided = draws(&RuleEntropy::of(seed), 64);
            let by_the_shim = draws(&RuleEntropy::of_the_shim(seed), 64);
            for draw in decided.iter().chain(&by_the_shim) {
                prop_assert!(!observed.contains(draw), "a decision drew an observed event's id");
            }
            for draw in &by_the_shim {
                prop_assert!(!decided.contains(draw), "the shim's decision drew a daemon's id");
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
        for (label, entropy) in [
            (&b"hive-rule"[..], RuleEntropy::of(seed)),
            (b"hive-rule-shim", RuleEntropy::of_the_shim(seed)),
        ] {
            let mut message = label.to_vec();
            message.extend_from_slice(&0_u64.to_le_bytes());
            let mac = hmac_sha256(&seed, &message);
            assert_eq!(
                draws(&entropy, 1)[0][..],
                mac[..RANDOM_BYTES],
                "the label of the draws is part of the format of the ids"
            );
        }
    }
}
