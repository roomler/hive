//! The time and the random bytes that come from outside, behind two interfaces, and the timers
//! that wait on them.
//!
//! This crate reads no clock and draws no randomness: a time and the ten random bytes of a made id
//! come in as values (`crate::time`, `crate::id`). This module says through what they come in.
//! [`Clock`] says what time it is, [`Entropy`] draws random bytes, and [`draw`] takes one of each
//! for a made id. Every crate is handed its clock and its source as a `&dyn Clock` and a
//! `&dyn Entropy`, and reads time and randomness through nothing else.
//!
//! The system's clock and the system's source of randomness are the binary's, block B14, and no
//! other crate makes them. Its clock gives the time of day as the system gives it. Its source gives
//! bytes from the system's source of randomness, the one that the operating system gives each
//! process: never a count, and never a generator from a seed, since two nodes of one seed make one
//! id and a store keeps two events under one id as one event. A source that draws from a seed
//! keeps the rule where the system's source of randomness drew that seed for one input alone: that
//! input taken twice makes the same ids, and no other input draws from its seed. The binary holds
//! its source to `check_entropy`, which every source has to pass, so that the seam "ids are unique
//! everywhere" of `docs/later.md` is held where the bytes come from.
//!
//! For tests there are a clock that moves only when it is told, `SimulatedClock`, and a source that
//! draws one sequence from one seed, `SeededEntropy`. Both and the check exist only under
//! `cfg(test)` and the feature `testing`, which a crate turns on under its `[dev-dependencies]`
//! alone, so that a release cannot hold them.
//!
//! Nothing here sleeps. Code that waits for a time asks [`Timers`] which deadline comes next, and
//! waits for it in its own way: the daemon on its runtime, a test by moving its simulated clock and
//! asking again.

#[cfg(any(test, feature = "testing"))]
mod check;
#[cfg(any(test, feature = "testing"))]
mod simulated;
mod timers;

#[cfg(any(test, feature = "testing"))]
pub use check::{ByteOrder, DRAWS, NotRandom, check_entropy};
#[cfg(any(test, feature = "testing"))]
pub use simulated::{SeededEntropy, SimulatedClock};
pub use timers::{Due, Timers};

use core::fmt;

use uuid::Uuid;

use crate::id::RANDOM_BYTES;
use crate::time::Timestamp;

/// What time of day it is, in UTC, to the millisecond.
///
/// The time of day is what the clock of a node says, and a correction can move it either way: a
/// person sets the clock back, a laptop wakes from sleep, a node takes the time from the network.
/// So nothing may take two readings to be in order, the later reading after the earlier, and no
/// length of time is measured as the difference of two readings. A time that only moves forward is
/// another interface, which this module does not have yet.
///
/// A clock never fails: a reading outside the range of a [`Timestamp`] is given as the nearest end
/// of that range.
pub trait Clock: Send + Sync {
    /// The time of day now.
    fn now(&self) -> Timestamp;
}

/// A source of random bytes, for made ids and for anything else that must not be guessed.
///
/// Every draw is independent of every other: no two draws are a count, a step or a function of
/// each other, and two sources on two nodes never draw one sequence. A draw fails only where the
/// source cannot give bytes at all, and then nothing that needs a made id is made.
pub trait Entropy: Send + Sync {
    /// Ten random bytes, the random part of a made id.
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy>;
}

/// What one made id is made from: the time it is made and its ten random bytes, taken together.
///
/// A draw makes one id. It is made only by [`draw`], from a clock and a source, and under the
/// feature `testing` by `Draw::given`. It cannot be copied or cloned, and its parts cannot be
/// read, so [`Draw::id`] and [`Draw::uuid`], which take it by value, are the only ways to use it
/// and each uses it up. Two ids made from one draw would be one id, and a store keeps two events
/// under one id as one event, so the type holds that no two ids are made from one draw.
///
/// A draw makes an id through the constructor of the id's own type and through nothing else, so a
/// made id is a UUID of version 7 as `crate::id` makes it, whoever drew it.
///
/// Two ids are made from two draws:
///
/// ```
/// use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
/// use hive_core::event::EventId;
/// use hive_core::id::RunId;
///
/// fn two_ids(clock: &dyn Clock, entropy: &dyn Entropy) -> Result<(RunId, EventId), NoEntropy> {
///     let made = draw(clock, entropy)?;
///     Ok((made.id(RunId::new), draw(clock, entropy)?.id(EventId::new)))
/// }
/// ```
///
/// and the same from one draw does not compile, since a draw is used once (E0382, a value used
/// after it moved):
///
/// ```compile_fail
/// use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
/// use hive_core::event::EventId;
/// use hive_core::id::RunId;
///
/// fn two_ids(clock: &dyn Clock, entropy: &dyn Entropy) -> Result<(RunId, EventId), NoEntropy> {
///     let made = draw(clock, entropy)?;
///     Ok((made.id(RunId::new), made.id(EventId::new)))
/// }
/// ```
///
/// A draw comes from [`draw`], whatever its parts are:
///
/// ```
/// use hive_core::clock::{Clock, Draw, Entropy, NoEntropy, draw};
/// use hive_core::id::RunId;
///
/// fn one_id(clock: &dyn Clock, entropy: &dyn Entropy) -> Result<RunId, NoEntropy> {
///     let (at, random) = (clock.now(), entropy.draw()?);
///     let made = draw(clock, entropy)?;
///     Ok(made.id(RunId::new))
/// }
/// ```
///
/// and is not made from them outside this crate (E0451, a private field):
///
/// ```compile_fail
/// use hive_core::clock::{Clock, Draw, Entropy, NoEntropy, draw};
/// use hive_core::id::RunId;
///
/// fn one_id(clock: &dyn Clock, entropy: &dyn Entropy) -> Result<RunId, NoEntropy> {
///     let (at, random) = (clock.now(), entropy.draw()?);
///     let made = Draw { at, random };
///     Ok(made.id(RunId::new))
/// }
/// ```
#[derive(PartialEq, Eq, Debug)]
pub struct Draw {
    /// When the id is made, as the clock read it.
    at: Timestamp,
    /// The random bytes, as the source drew them.
    random: [u8; RANDOM_BYTES],
}

impl Draw {
    /// A draw of a given time and given bytes, for a test that needs an id it can write down.
    ///
    /// It exists only under `cfg(test)` and the feature `testing`, as the seeded source does: in
    /// a release every draw comes from [`draw`], so that its bytes come from the system's source
    /// of randomness.
    #[cfg(any(test, feature = "testing"))]
    pub fn given(at: Timestamp, random: [u8; RANDOM_BYTES]) -> Self {
        Self { at, random }
    }

    /// Makes an id of the type whose constructor is given, as `draw.id(RunId::new)` or
    /// `draw.id(EventId::new)`, from the time and the bytes of this draw, and uses the draw up.
    pub fn id<T>(self, make: fn(Timestamp, [u8; RANDOM_BYTES]) -> T) -> T {
        make(self.at, self.random)
    }

    /// The UUID of the made id of this draw, for an id that a crate keeps to itself and that never
    /// stands in an event or a record, such as the id of a store. It uses the draw up.
    ///
    /// It is the UUID that every id type of `crate::id` makes from this draw, so that there is one
    /// way to make an id. An id that an event or a record names is a type of `crate::id` and is
    /// made with [`Draw::id`].
    pub fn uuid(self) -> Uuid {
        crate::id::make_uuid(self.at, self.random)
    }
}

/// Takes the time from the clock and ten bytes from the source, for one made id. Each call is one
/// draw, and each draw makes one id.
pub fn draw(clock: &dyn Clock, entropy: &dyn Entropy) -> Result<Draw, NoEntropy> {
    let (at, random) = (clock.now(), entropy.draw()?);
    // The line that the doc of Draw shows refused outside this crate: keep the two alike.
    let made = Draw { at, random };
    Ok(made)
}

/// The source of randomness gave no bytes, so no id was made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoEntropy;

impl fmt::Display for NoEntropy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the source of randomness gave no bytes, so no id was made")
    }
}

impl std::error::Error for NoEntropy {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::EventId;
    use crate::id::RunId;

    /// What a failure of a made id has to do.
    const MADE: &str = "a draw makes an id through the constructor of its type, from the time and the bytes of the draw: look at Draw::id in clock/mod.rs";

    /// A source that cannot give bytes.
    struct Empty;

    impl Entropy for Empty {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            Err(NoEntropy)
        }
    }

    /// A draw holds the time of its clock and the bytes of its source, and makes each id through
    /// the constructor of the id's type: the same id as that constructor makes from them.
    #[test]
    fn a_draw_makes_an_id_of_the_time_of_its_clock_and_the_bytes_of_its_source() {
        let at: Timestamp = "2026-12-07T10:00:00.250Z".parse().unwrap();
        let clock = SimulatedClock::new(at);
        let entropy = SeededEntropy::new(7);
        let expected = SeededEntropy::new(7).draw().unwrap();
        // Three sources of one seed draw one sequence, so their first draws are one draw.
        let same = || draw(&clock, &SeededEntropy::new(7)).unwrap();
        let made = draw(&clock, &entropy).unwrap();
        assert_eq!(
            made,
            Draw::given(at, expected),
            "a draw takes the time from its clock and the bytes from its source, once each: look at clock::draw"
        );
        let run = made.id(RunId::new);
        assert_eq!(run, RunId::new(at, expected), "{MADE}");
        assert_eq!(run.made_at(), Some(at), "{MADE}");
        assert!(!run.is_derived(), "{MADE}");
        assert_eq!(
            same().uuid().as_bytes(),
            run.as_bytes(),
            "the UUID of a draw is the one that every id type makes from it: look at Draw::uuid in clock/mod.rs"
        );
        let event = same().id(EventId::new);
        assert_eq!(event, EventId::new(at, expected), "{MADE}");
        assert_eq!(event.made_at(), Some(at), "{MADE}");
        assert_ne!(
            draw(&clock, &entropy).unwrap().id(RunId::new),
            run,
            "a second draw of one source at one time makes another id"
        );
    }

    /// A source that gives no bytes gives no draw, and so no id, and says why.
    #[test]
    fn a_source_without_bytes_makes_no_id() {
        let clock = SimulatedClock::new(Timestamp::MIN);
        assert_eq!(
            draw(&clock, &Empty),
            Err(NoEntropy),
            "a draw from a source without bytes fails: look at clock::draw"
        );
        assert_eq!(
            NoEntropy.to_string(),
            "the source of randomness gave no bytes, so no id was made"
        );
    }
}
