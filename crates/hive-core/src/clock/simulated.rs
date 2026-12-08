//! A clock and a source of randomness for tests: time passes only when a test says so, and one
//! seed draws one sequence of bytes.
//!
//! Both exist only under `cfg(test)` and the feature `testing`, never in a release.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use super::{Clock, Entropy, NoEntropy};
use crate::id::RANDOM_BYTES;
use crate::time::{Duration, Timestamp};

/// A clock that stands still until a test moves it. Clones share one time, so a test keeps one
/// clone and hands the others to the code under test.
///
/// It moves forward by a length of time, as time passes, and is set to any time, an earlier one
/// included, as a clock that a person sets back or a laptop that wakes from sleep. A move past the
/// range of a timestamp stops at its end.
///
/// It exists only for tests, under `cfg(test)` and the feature `testing`. A clock in a release
/// gives the time of day as the system gives it, and a clock that stands still would stamp every
/// event of a node with one time and leave every timer of the node waiting.
#[derive(Clone, Debug)]
pub struct SimulatedClock(Arc<AtomicI64>);

impl SimulatedClock {
    /// A clock that stands at `at`.
    pub fn new(at: Timestamp) -> Self {
        Self(Arc::new(AtomicI64::new(at.unix_millis())))
    }

    /// Moves the clock forward by `by`, no further than [`Timestamp::MAX`], and gives the new time.
    pub fn advance(&self, by: Duration) -> Timestamp {
        let step = i64::try_from(by.as_millis()).unwrap_or(i64::MAX);
        let mut now = self.0.load(Ordering::SeqCst);
        loop {
            let next = now.saturating_add(step).min(Timestamp::MAX.unix_millis());
            match self
                .0
                .compare_exchange(now, next, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return Timestamp::from_unix_millis(next).unwrap_or(Timestamp::MAX),
                Err(seen) => now = seen,
            }
        }
    }

    /// Sets the clock to `at`, earlier or later than it stood.
    pub fn set(&self, at: Timestamp) {
        self.0.store(at.unix_millis(), Ordering::SeqCst);
    }
}

impl Clock for SimulatedClock {
    fn now(&self) -> Timestamp {
        // The value was stored from a timestamp, so it lies in the range.
        Timestamp::from_unix_millis(self.0.load(Ordering::SeqCst)).unwrap_or(Timestamp::MIN)
    }
}

/// The step of SplitMix64 between two states: the odd number nearest to 2^64 over the golden
/// ratio.
const GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// A source of random bytes that draws one sequence from one seed, for tests that must give the
/// same ids twice. It never fails.
///
/// Each draw mixes two states of SplitMix64 into ten bytes, so the draws are no count and no step
/// and pass `check_entropy` as a real source does. Sources of one seed draw one sequence, also
/// where threads share one source, since each draw takes its two states in one step.
///
/// It exists only for tests, under `cfg(test)` and the feature `testing`. A seeded source in a
/// release would make the same ids on two nodes of one seed, and a store keeps two events under one
/// id as one event, so one of them would be lost without a word.
#[derive(Debug)]
pub struct SeededEntropy(AtomicU64);

impl SeededEntropy {
    /// A source that draws the sequence of `seed`.
    pub fn new(seed: u64) -> Self {
        Self(AtomicU64::new(seed))
    }
}

/// The output of SplitMix64 for one state.
fn mix(state: u64) -> u64 {
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl Entropy for SeededEntropy {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let state = self.0.fetch_add(GAMMA.wrapping_mul(2), Ordering::SeqCst);
        let first = mix(state.wrapping_add(GAMMA)).to_be_bytes();
        let second = mix(state.wrapping_add(GAMMA.wrapping_mul(2))).to_be_bytes();
        let mut bytes = [0; RANDOM_BYTES];
        bytes[..8].copy_from_slice(&first);
        bytes[8..].copy_from_slice(&second[..RANDOM_BYTES - 8]);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    /// A clock stands still until it is moved, moves by what it is told, is set back, stops at the
    /// end of the range, and is one clock in all its clones.
    #[test]
    fn a_simulated_clock_moves_only_when_told() {
        let clock = SimulatedClock::new(at("2026-12-07T08:00:00.000Z"));
        let held = clock.clone();
        assert_eq!(
            clock.now(),
            clock.now(),
            "a simulated clock moved on its own: look at SimulatedClock::now"
        );
        let hour = Duration::from_millis(3_600_000).unwrap();
        assert_eq!(
            clock.advance(hour),
            at("2026-12-07T09:00:00.000Z"),
            "a simulated clock moves by what it is told: look at SimulatedClock::advance"
        );
        assert_eq!(
            held.now(),
            at("2026-12-07T09:00:00.000Z"),
            "the clones of a simulated clock share one time"
        );
        held.set(at("2026-12-07T07:59:59.999Z"));
        assert_eq!(
            clock.now(),
            at("2026-12-07T07:59:59.999Z"),
            "a set back moves the clock back"
        );
        let longest = Duration::from_millis(Timestamp::MAX.unix_millis().unsigned_abs()).unwrap();
        assert_eq!(
            clock.advance(longest),
            Timestamp::MAX,
            "a move past the range stops at its end: look at SimulatedClock::advance"
        );
        assert_eq!(
            clock.advance(hour),
            Timestamp::MAX,
            "a move stops at the end"
        );
        assert_eq!(
            clock.now(),
            Timestamp::MAX,
            "a simulated clock stands where it was moved to: look at SimulatedClock::now"
        );
    }

    /// Two sources of one seed draw the same bytes, draw after draw, and two seeds draw different
    /// ones. The first draws of seed 0 are fixed, so a change of the sequence, which changes the
    /// ids of every test that draws from it, is seen here first.
    #[test]
    fn one_seed_draws_one_sequence() {
        let (a, b, c) = (
            SeededEntropy::new(42),
            SeededEntropy::new(42),
            SeededEntropy::new(43),
        );
        for n in 0..64 {
            let drawn = a.draw().unwrap();
            assert_eq!(drawn, b.draw().unwrap(), "draw {n} of seed 42 differs");
            assert_ne!(
                drawn,
                c.draw().unwrap(),
                "draw {n} of seeds 42 and 43 is one"
            );
        }
        let zero = SeededEntropy::new(0);
        // The first two outputs of SplitMix64 from the state 0, in the reference of its author:
        // 0xe220a8397b1dcdaf and 0x6e789e6aa1b965f4.
        assert_eq!(
            zero.draw().unwrap(),
            [0xe2, 0x20, 0xa8, 0x39, 0x7b, 0x1d, 0xcd, 0xaf, 0x6e, 0x78],
            "the sequence of SeededEntropy moved: the ids that tests draw from it move with it"
        );
    }
}
