//! The cache clock: the rule by which a request finds the prompt cache of its model warm or cold.
//!
//! The provider keeps what a request wrote to its cache for the lifetime of the write after its
//! last use, five minutes or an hour (`docs/concepts/cache.md`). The clock follows the requests of
//! one model in one session in the order of their time:
//!
//! - a request that writes to the cache found it cold where there was no clock or the clock had
//!   run out at its time, and that is a cold start. Either way it sets the clock: the lifetime of
//!   its longest write, from its time;
//! - a request that writes nothing and reads from the cache renews a clock that is there, with the
//!   lifetime that the clock has;
//! - any other request leaves the clock as it was.
//!
//! The cache is warm before the time it goes cold and cold from that time on: at the second the
//! lifetime ends it is cold. This is a pure core of the nightly mutation lane (B23).

use hive_core::cost::{CacheLifetime, TokenCounts};
use hive_core::time::{Duration, Timestamp};

/// The clock of the cache of one model in one session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Clock {
    /// The lifetime of the write that set it.
    pub lifetime: CacheLifetime,
    /// The time it goes cold: the time of its last use plus the lifetime, or the last time there
    /// is where that sum lies past it.
    pub cold_at: Timestamp,
}

impl Clock {
    /// The clock that a use at `at` sets with a lifetime.
    fn from(at: Timestamp, lifetime: CacheLifetime) -> Self {
        Self {
            lifetime,
            cold_at: at
                .checked_add(lifetime.duration())
                .unwrap_or(Timestamp::MAX),
        }
    }

    /// Whether the cache is warm at a time: before the time it goes cold.
    pub fn warm_at(&self, at: Timestamp) -> bool {
        at < self.cold_at
    }

    /// The time left at a time, nothing once it is cold.
    pub fn left_at(&self, at: Timestamp) -> Duration {
        self.cold_at.since(at).unwrap_or(Duration::ZERO)
    }
}

/// What one request does to the clock of its model.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Step {
    /// The clock after the request, `None` while nothing was written.
    pub clock: Option<Clock>,
    /// Whether the request wrote to a cold cache.
    pub cold: bool,
}

/// The step of a request at `at` with `tokens`, after the clock `before`.
pub fn step(before: Option<Clock>, at: Timestamp, tokens: &TokenCounts) -> Step {
    // The writes are listed by lifetime, the shortest first, so the last is the longest.
    if let Some(longest) = tokens.cache_write.last() {
        return Step {
            clock: Some(Clock::from(at, longest.lifetime)),
            cold: before.is_none_or(|clock| !clock.warm_at(at)),
        };
    }
    let clock = match before {
        Some(clock) if tokens.cache_read.get() > 0 => Some(Clock::from(at, clock.lifetime)),
        other => other,
    };
    Step { clock, cold: false }
}

#[cfg(test)]
mod tests {
    use hive_core::cost::{CacheWrite, Count, TokenCountFields};

    use super::*;

    const FIVE_MINUTES: u64 = 300_000;
    const AN_HOUR: u64 = 3_600_000;

    fn millis(n: u64) -> Duration {
        Duration::from_millis(n).expect("a duration")
    }

    fn lifetime(n: u64) -> CacheLifetime {
        CacheLifetime::new(millis(n)).expect("a lifetime")
    }

    fn at(minute: u64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000)
            .expect("a time")
            .checked_add(millis(minute * 60_000))
            .expect("a time")
    }

    fn tokens(read: u64, writes: &[u64]) -> TokenCounts {
        TokenCounts::new(TokenCountFields {
            input: Count::new(3).expect("a count"),
            output: Count::new(5).expect("a count"),
            cache_read: Count::new(read).expect("a count"),
            cache_write: writes
                .iter()
                .map(|lifetime_ms| CacheWrite {
                    lifetime: lifetime(*lifetime_ms),
                    tokens: Count::new(1000).expect("a count"),
                })
                .collect(),
        })
        .expect("a count of tokens")
    }

    #[test]
    fn a_clock_goes_cold_at_the_second_its_lifetime_ends() {
        for length in [FIVE_MINUTES, AN_HOUR] {
            let written = step(None, at(0), &tokens(0, &[length]));
            assert!(written.cold, "a first write finds no clock: a cold start");
            let clock = written.clock.expect("a write sets the clock");
            assert_eq!(clock.lifetime, lifetime(length));
            let end = at(0).checked_add(millis(length)).expect("a time");
            assert_eq!(clock.cold_at, end);
            let before = Timestamp::from_unix_millis(end.unix_millis() - 1).expect("a time");
            assert!(
                clock.warm_at(before),
                "warm a millisecond before {length} ms"
            );
            assert_eq!(clock.left_at(before), millis(1));
            assert!(!clock.warm_at(end), "cold at {length} ms");
            assert_eq!(clock.left_at(end), Duration::ZERO);
            assert_eq!(clock.left_at(at(24 * 60)), Duration::ZERO);
            assert!(
                step(Some(clock), end, &tokens(0, &[length])).cold,
                "the next write at the end of the lifetime is a cold start"
            );
            assert!(
                !step(Some(clock), before, &tokens(0, &[length])).cold,
                "a write a millisecond before the end is no cold start"
            );
        }
        // A request that writes with two lifetimes sets the clock to the longer.
        let both = step(None, at(0), &tokens(0, &[FIVE_MINUTES, AN_HOUR]));
        assert_eq!(
            both.clock.map(|clock| (clock.lifetime, clock.cold_at)),
            Some((lifetime(AN_HOUR), at(60)))
        );
    }

    #[test]
    fn a_read_renews_a_clock_and_a_write_to_a_warm_cache_is_no_cold_start() {
        let written = step(None, at(0), &tokens(0, &[FIVE_MINUTES]));
        let read = step(written.clock, at(4), &tokens(9000, &[]));
        assert!(!read.cold, "a read is no cold start");
        assert_eq!(
            read.clock.map(|clock| (clock.lifetime, clock.cold_at)),
            Some((lifetime(FIVE_MINUTES), at(9))),
            "a read renews the clock with its lifetime from its own time"
        );
        // At eight minutes the clock of the first write alone had run out; the read kept it warm.
        let again = step(read.clock, at(8), &tokens(9000, &[FIVE_MINUTES]));
        assert!(!again.cold, "a write to a warm cache is no cold start");
        assert_eq!(again.clock.map(|clock| clock.cold_at), Some(at(13)));
        // A write with a shorter lifetime than the clock's sets the clock to its own.
        let hour = step(None, at(0), &tokens(0, &[AN_HOUR]));
        let shorter = step(hour.clock, at(10), &tokens(0, &[FIVE_MINUTES]));
        assert_eq!(
            shorter
                .clock
                .map(|clock| (clock.lifetime, clock.cold_at, shorter.cold)),
            Some((lifetime(FIVE_MINUTES), at(15), false))
        );
        // A read with no clock sets none.
        assert_eq!(
            step(None, at(1), &tokens(9000, &[])),
            Step {
                clock: None,
                cold: false
            }
        );
    }

    #[test]
    fn a_request_that_neither_reads_nor_writes_leaves_the_clock() {
        let written = step(None, at(0), &tokens(0, &[FIVE_MINUTES]));
        let plain = step(written.clock, at(3), &tokens(0, &[]));
        assert_eq!(
            plain,
            Step {
                clock: written.clock,
                cold: false
            },
            "input and output alone leave the clock where the write set it"
        );
        let late = step(written.clock, at(30), &tokens(0, &[]));
        assert_eq!(late.clock, written.clock, "and leave a clock that ran out");
        assert_eq!(
            step(None, at(3), &tokens(0, &[])),
            Step {
                clock: None,
                cold: false
            }
        );
    }

    #[test]
    fn a_clock_past_the_last_time_goes_cold_at_the_last_time() {
        let late = Timestamp::from_unix_millis(Timestamp::MAX.unix_millis() - 1_800_000)
            .expect("half an hour before the last time");
        let written = step(None, late, &tokens(0, &[AN_HOUR]));
        let clock = written.clock.expect("a write sets the clock");
        assert_eq!(clock.cold_at, Timestamp::MAX);
        assert!(clock.warm_at(late));
        assert!(
            !clock.warm_at(Timestamp::MAX),
            "cold at the last time there is"
        );
        let read = step(Some(clock), Timestamp::MAX, &tokens(9000, &[]));
        assert_eq!(read.clock.map(|clock| clock.cold_at), Some(Timestamp::MAX));
    }
}
