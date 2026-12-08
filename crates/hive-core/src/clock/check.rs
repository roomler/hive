//! The check that every source of randomness has to pass: its draws do not repeat and are not a
//! count.

use core::fmt;
use std::collections::BTreeMap;

use super::Entropy;
use crate::id::RANDOM_BYTES;

/// The number of draws that [`check_entropy`] takes.
pub const DRAWS: usize = 4096;

/// The bits of the ten bytes that go into an id, byte by byte: of the first byte the low four and
/// of the third the low six, since the version and the variant take the others (`crate::id`).
const KEPT: [u8; RANDOM_BYTES] = [0x0f, 0xff, 0x3f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];

/// The fewest and the most draws of [`DRAWS`] in which one bit of a source may be set: a quarter
/// and three quarters. A source that draws each bit by chance lands near the half, about 32 draws
/// to either side, so a bit of a fair source falls outside by chance about once in 10^200 checks.
const ONES: (usize, usize) = (DRAWS / 4, DRAWS - DRAWS / 4);

/// Holds a source of randomness to what every source has to keep: it draws [`DRAWS`] times, and
/// the draws do not repeat and are not a count.
///
/// Only the 74 bits of a draw that go into an id are read, so two draws that differ only in the
/// bits that the version and the variant of an id take are one draw here, as their ids are one id.
/// The check refuses a source
///
/// - that cannot give bytes,
/// - whose draws repeat, as a source that draws from a few values or starts again,
/// - whose draws step, the difference of two draws in a row read as a number, in either order of
///   the bytes, coming again, as a count does by any step and from any start,
/// - or with a bit that is set in fewer than a quarter or more than three quarters of the draws,
///   as a source that leaves a byte as it is or counts in a part of the bytes.
///
/// Two draws of a fair source meet in their 74 bits, or two of its steps meet, about once in 10^15
/// checks, and its bits leave their window far less often, so a failure is a source to mend and
/// not chance. One source alone cannot show that it is no generator from a seed: such a source
/// passes, as `SeededEntropy` does. The system's source, which the binary holds to this check, is
/// never one, and a seeded source is never in a release.
pub fn check_entropy(entropy: &dyn Entropy) -> Result<(), NotRandom> {
    let mut draws = Vec::with_capacity(DRAWS);
    for draw in 0..DRAWS {
        let mut bytes = entropy.draw().map_err(|_| NotRandom::NoBytes { draw })?;
        for (byte, kept) in bytes.iter_mut().zip(KEPT) {
            *byte &= kept;
        }
        draws.push(bytes);
    }

    let mut seen = BTreeMap::new();
    for (draw, bytes) in draws.iter().enumerate() {
        if let Some(first) = seen.insert(*bytes, draw) {
            return Err(NotRandom::Repeats { first, again: draw });
        }
    }

    for order in [ByteOrder::BigEndian, ByteOrder::LittleEndian] {
        let numbers: Vec<u128> = draws.iter().map(|bytes| order.number(bytes)).collect();
        let mut steps = BTreeMap::new();
        for (draw, pair) in numbers.windows(2).enumerate() {
            let step = pair[1].wrapping_sub(pair[0]) & ((1 << (8 * RANDOM_BYTES)) - 1);
            if let Some(first) = steps.insert(step, draw + 1) {
                return Err(NotRandom::Steps {
                    order,
                    first,
                    again: draw + 1,
                });
            }
        }
    }

    for (byte, kept) in KEPT.iter().enumerate() {
        for bit in (0..8).rev().filter(|bit| kept & (1 << bit) != 0) {
            let ones = draws
                .iter()
                .filter(|bytes| bytes[byte] & (1 << bit) != 0)
                .count();
            if !(ONES.0..=ONES.1).contains(&ones) {
                return Err(NotRandom::Stuck {
                    byte,
                    bit: 7 - bit,
                    ones,
                });
            }
        }
    }
    Ok(())
}

/// In which order the bytes of a draw are read as a number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ByteOrder {
    /// The first byte the highest.
    BigEndian,
    /// The first byte the lowest.
    LittleEndian,
}

impl ByteOrder {
    /// The bytes as one number of 80 bits.
    fn number(self, bytes: &[u8; RANDOM_BYTES]) -> u128 {
        let fold = |n: u128, byte: &u8| (n << 8) | u128::from(*byte);
        match self {
            Self::BigEndian => bytes.iter().fold(0, fold),
            Self::LittleEndian => bytes.iter().rev().fold(0, fold),
        }
    }
}

/// Why a source of randomness failed [`check_entropy`]. Draws are counted from 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NotRandom {
    /// The source gave no bytes at this draw.
    NoBytes {
        /// The draw that failed.
        draw: usize,
    },
    /// Two draws gave the same bits of an id.
    Repeats {
        /// The earlier draw.
        first: usize,
        /// The later draw, which gave the same bits again.
        again: usize,
    },
    /// Two draws differ from the draw before each by one step, read in one order of the bytes.
    Steps {
        /// The order of the bytes in which the step was read.
        order: ByteOrder,
        /// The earlier draw that took the step.
        first: usize,
        /// The later draw that took the same step again.
        again: usize,
    },
    /// One bit of the bits of an id was set in too few or too many of the draws.
    Stuck {
        /// The byte of the bit, from 0.
        byte: usize,
        /// The bit in its byte, from 0 for the highest.
        bit: usize,
        /// In how many of the draws it was set.
        ones: usize,
    },
}

impl fmt::Display for NotRandom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the source of randomness under check_entropy ")?;
        match self {
            Self::NoBytes { draw } => write!(f, "gave no bytes at draw {draw} of {DRAWS}")?,
            Self::Repeats { first, again } => write!(
                f,
                "gave the same bits of an id at draws {first} and {again} of {DRAWS}, so two ids made from it would be one id"
            )?,
            Self::Steps {
                order,
                first,
                again,
            } => write!(
                f,
                "counts: draws {first} and {again} of {DRAWS} each differ from the draw before by one step, with the bytes read {}, so its ids can be told in advance",
                match order {
                    ByteOrder::BigEndian => "first byte highest",
                    ByteOrder::LittleEndian => "first byte lowest",
                }
            )?,
            Self::Stuck { byte, bit, ones } => write!(
                f,
                "set bit {bit} of byte {byte} in {ones} of {DRAWS} draws, where a random bit is set in about half, so a part of its bytes is held still or counted"
            )?,
        }
        f.write_str(
            ". A source of randomness gives each draw from the system's source of randomness, never from a count or a seed: give the source its bytes from the operating system, and run the check again",
        )
    }
}

impl std::error::Error for NotRandom {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{NoEntropy, SeededEntropy};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A source that counts: each draw is the one before plus `step`, written into the ten bytes
    /// by `write`.
    struct Counting {
        next: AtomicU64,
        step: u64,
        write: fn(u64) -> [u8; RANDOM_BYTES],
    }

    impl Counting {
        fn new(start: u64, step: u64, write: fn(u64) -> [u8; RANDOM_BYTES]) -> Self {
            Self {
                next: AtomicU64::new(start),
                step,
                write,
            }
        }
    }

    impl Entropy for Counting {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            Ok((self.write)(
                self.next.fetch_add(self.step, Ordering::SeqCst),
            ))
        }
    }

    /// The count in the last eight bytes, the highest first.
    fn low_end(n: u64) -> [u8; RANDOM_BYTES] {
        let mut bytes = [0; RANDOM_BYTES];
        bytes[2..].copy_from_slice(&n.to_be_bytes());
        bytes
    }

    /// The count in the first eight bytes, the lowest first.
    fn high_end(n: u64) -> [u8; RANDOM_BYTES] {
        let mut bytes = [0; RANDOM_BYTES];
        bytes[..8].copy_from_slice(&n.to_le_bytes());
        bytes
    }

    /// The check reads the 74 bits of a draw that go into an id and no other: a bit changes the
    /// id made from the bytes exactly where the check keeps it.
    #[test]
    fn the_check_reads_the_bits_that_go_into_an_id() {
        let at = crate::time::Timestamp::MIN;
        let random = SeededEntropy::new(3).draw().unwrap();
        let id = crate::id::RunId::new(at, random);
        let mut kept = 0;
        for byte in 0..RANDOM_BYTES {
            for bit in 0..8 {
                let mut flipped = random;
                flipped[byte] ^= 1 << bit;
                let moves = crate::id::RunId::new(at, flipped) != id;
                assert_eq!(
                    moves,
                    KEPT[byte] & (1 << bit) != 0,
                    "bit {bit} of byte {byte}: the bits that check_entropy reads (KEPT in clock/check.rs) differ from those that crate::id puts into an id; make KEPT the bits that make_uuid keeps"
                );
                kept += usize::from(moves);
            }
        }
        assert_eq!(
            kept, 74,
            "an id takes 74 of the 80 bits of a draw: look at KEPT in clock/check.rs"
        );
    }

    /// The seeded source passes, as every fair source does.
    #[test]
    fn the_seeded_source_passes_the_check() {
        for seed in [0, 1, 0x4849_5645, u64::MAX] {
            if let Err(why) = check_entropy(&SeededEntropy::new(seed)) {
                panic!("the seeded source of seed {seed} failed the check: {why}");
            }
        }
    }

    /// A source that counts fails, by any step, from any start and in either order of the bytes.
    #[test]
    fn a_source_that_counts_fails_the_check() {
        let cases = [
            ("by one, the last byte lowest", Counting::new(0, 1, low_end)),
            (
                "by a large odd step, the last byte lowest",
                Counting::new(u64::MAX - 5, GAMMA_LIKE, low_end),
            ),
            (
                "by one, the first byte lowest",
                Counting::new(9, 1, high_end),
            ),
            (
                "by a large odd step, the first byte lowest",
                Counting::new(3, GAMMA_LIKE, high_end),
            ),
        ];
        for (what, source) in cases {
            match check_entropy(&source) {
                Err(NotRandom::Steps { .. } | NotRandom::Repeats { .. }) => {}
                other => panic!(
                    "a source that counts {what} gave {other:?}, where check_entropy refuses it as a count: look at the steps in clock/check.rs"
                ),
            }
        }
    }

    /// A large odd step, as a counter that hides its count might take.
    const GAMMA_LIKE: u64 = 0x9e37_79b9_7f4a_7c15;

    /// A source whose draws differ only in the bits that the version and the variant of an id
    /// take repeats, since its ids are one id, and so does one that starts again.
    #[test]
    fn a_source_that_repeats_fails_the_check() {
        let hidden = Counting::new(0, 1, |n| {
            let mut bytes = [0x5a; RANDOM_BYTES];
            bytes[0] = (bytes[0] & 0x0f) | (u8::try_from(n % 16).unwrap() << 4);
            bytes[2] = (bytes[2] & 0x3f) | (u8::try_from(n / 16 % 4).unwrap() << 6);
            bytes
        });
        assert_eq!(
            check_entropy(&hidden),
            Err(NotRandom::Repeats { first: 0, again: 1 }),
            "draws that differ only in the bits of the version and the variant make one id: look at KEPT and the repeats in clock/check.rs"
        );
        let seeded = SeededEntropy::new(5);
        let few: Vec<_> = (0..100).map(|_| seeded.draw().unwrap()).collect();
        let next = AtomicU64::new(0);
        let again = FromList(&few, &next);
        assert_eq!(
            check_entropy(&again),
            Err(NotRandom::Repeats {
                first: 0,
                again: 100
            }),
            "a source that starts again repeats: look at the repeats in check_entropy, clock/check.rs"
        );
    }

    /// A source that draws again and again from a list.
    struct FromList<'a>(&'a [[u8; RANDOM_BYTES]], &'a AtomicU64);

    impl Entropy for FromList<'_> {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            let n = usize::try_from(self.1.fetch_add(1, Ordering::SeqCst)).unwrap();
            Ok(self.0[n % self.0.len()])
        }
    }

    /// A source that holds a part of its bytes still, or draws a part of them by a count beside
    /// random bytes, fails: a bit of it is set in too few or too many draws.
    #[test]
    fn a_source_with_bits_held_still_fails_the_check() {
        let seeded = SeededEntropy::new(11);
        let still = Counting::new(0, 1, |_| [0; RANDOM_BYTES]);
        assert!(
            matches!(check_entropy(&still), Err(NotRandom::Repeats { .. })),
            "a source that gives one value fails as one that repeats: look at the repeats in check_entropy, clock/check.rs"
        );
        struct Half<'a>(&'a SeededEntropy);
        impl Entropy for Half<'_> {
            fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
                let mut bytes = self.0.draw()?;
                bytes[6] = 0xff;
                Ok(bytes)
            }
        }
        assert_eq!(
            check_entropy(&Half(&seeded)),
            Err(NotRandom::Stuck {
                byte: 6,
                bit: 0,
                ones: DRAWS
            }),
            "a byte held still leaves its bits set in every draw: look at the bits in check_entropy, clock/check.rs"
        );
        struct CountedTail<'a>(&'a SeededEntropy, AtomicU64);
        impl Entropy for CountedTail<'_> {
            fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
                let mut bytes = self.0.draw()?;
                let n = self.1.fetch_add(1, Ordering::SeqCst);
                bytes[8..].copy_from_slice(&u16::try_from(n).unwrap().to_be_bytes());
                Ok(bytes)
            }
        }
        assert_eq!(
            check_entropy(&CountedTail(&seeded, AtomicU64::new(0))),
            Err(NotRandom::Stuck {
                byte: 8,
                bit: 0,
                ones: 0
            }),
            "a count of 4096 draws in the last two bytes leaves their four highest bits unset"
        );
    }

    /// A source that gives no bytes fails at its first draw that gives none, and every failure
    /// names the check, what the source did and what to do.
    #[test]
    fn a_failure_names_what_the_source_did_and_what_to_do() {
        struct Fails;
        impl Entropy for Fails {
            fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
                Err(NoEntropy)
            }
        }
        assert_eq!(
            check_entropy(&Fails),
            Err(NotRandom::NoBytes { draw: 0 }),
            "a source without bytes fails at its first draw: look at check_entropy in clock/check.rs"
        );
        let why = check_entropy(&Counting::new(0, 1, low_end))
            .unwrap_err()
            .to_string();
        assert_eq!(
            why,
            "the source of randomness under check_entropy counts: draws 1 and 2 of 4096 each differ from the draw before by one step, with the bytes read first byte highest, so its ids can be told in advance. A source of randomness gives each draw from the system's source of randomness, never from a count or a seed: give the source its bytes from the operating system, and run the check again"
        );
    }
}
