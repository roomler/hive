//! The seeded source of the ids of a firing (the rule of #229 for a seeded source).
//!
//! The events of one firing take their ids, in the order of its batch, from a source seeded by the
//! timer's id and its due time, and from a clock that stands at the due time. A firing that is
//! made twice, as after a crash in which the outcome of its write is unknown, so draws the same
//! ids in the same order, and the store keeps the second write of each event as the first. The
//! bytes are the first ten of the SHA-256 of a tag, the seed and the number of the draw, which
//! pass the check of a source of the core.

use std::sync::atomic::{AtomicU32, Ordering};

use hive_core::clock::{Clock, Entropy, NoEntropy};
use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;
use sha2::{Digest as _, Sha256};

use super::record::TimerId;

/// What tells the bytes of this source from those of every other seeded source.
const TAG: &[u8] = b"hive-timer-fired/1";

/// The source of the ids of one firing: seeded by the timer and its due time, and counting its
/// draws.
#[derive(Debug)]
pub struct FiringEntropy {
    timer: TimerId,
    due: Timestamp,
    drawn: AtomicU32,
}

impl FiringEntropy {
    /// The source of the firing of `timer`, due at `due`, before its first draw.
    pub fn of(timer: TimerId, due: Timestamp) -> Self {
        Self {
            timer,
            due,
            drawn: AtomicU32::new(0),
        }
    }
}

impl Entropy for FiringEntropy {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let count = self.drawn.fetch_add(1, Ordering::Relaxed);
        let mut hash = Sha256::new();
        hash.update(TAG);
        hash.update(self.timer.as_bytes());
        hash.update(self.due.unix_millis().to_be_bytes());
        hash.update(count.to_be_bytes());
        let digest = hash.finalize();
        let mut random = [0; RANDOM_BYTES];
        random.copy_from_slice(&digest[..RANDOM_BYTES]);
        Ok(random)
    }
}

/// A clock that stands at one instant: the due time of a firing, of which the ids of its events
/// are made.
#[derive(Clone, Copy, Debug)]
pub struct DueClock(pub Timestamp);

impl Clock for DueClock {
    fn now(&self) -> Timestamp {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::{check_entropy, draw};

    use super::*;

    /// The instant of every test.
    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).unwrap()
    }

    /// The source of a firing passes the check of a source of the core: its bytes are spread, and
    /// it neither counts nor repeats.
    #[test]
    fn the_source_of_a_firing_passes_the_check_of_entropy() {
        let timer = TimerId::new(at(1_765_000_000_000), [7; RANDOM_BYTES]);
        let source = FiringEntropy::of(timer, at(1_765_000_300_000));
        assert_eq!(check_entropy(&source), Ok(()));
    }

    /// A firing made again draws the same ids in the same order, and the firing of another timer
    /// or of another due time draws others.
    #[test]
    fn a_firing_made_again_draws_the_same_ids() {
        let timer = TimerId::new(at(1_765_000_000_000), [7; RANDOM_BYTES]);
        let due = at(1_765_000_300_000);
        let ids = |timer: TimerId, due: Timestamp| {
            let (clock, source) = (DueClock(due), FiringEntropy::of(timer, due));
            (0..3)
                .map(|_| draw(&clock, &source).unwrap().id(TimerId::new))
                .collect::<Vec<_>>()
        };
        let first = ids(timer, due);
        assert_eq!(first, ids(timer, due));
        assert_eq!(first.len(), 3);
        assert!(first[0] != first[1] && first[1] != first[2] && first[0] != first[2]);
        let other = TimerId::new(at(1_765_000_000_000), [8; RANDOM_BYTES]);
        assert!(ids(other, due).iter().all(|id| !first.contains(id)));
        let later = at(1_765_000_300_001);
        assert!(ids(timer, later).iter().all(|id| !first.contains(id)));
        // The source takes in the due time itself, and not only the clock of the ids.
        let drawn = |due: Timestamp| {
            let source = FiringEntropy::of(timer, due);
            (0..3).map(|_| source.draw().unwrap()).collect::<Vec<_>>()
        };
        assert!(drawn(later).iter().all(|bytes| !drawn(due).contains(bytes)));
    }
}
