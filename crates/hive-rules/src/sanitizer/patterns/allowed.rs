//! The texts of which the person said that they are no secret, though a pattern takes them for one: a
//! hash, or the data of a test (`docs/concepts/sanitizer.md`, the rules).
//!
//! Nobody keeps such a text itself, since the person can be wrong: what is kept is its print ([`TextPrint`]), which
//! whoever holds the key of the home takes of it and of the name of the pattern. So a text is allowed for the
//! pattern that found it and for no other, and the file that holds the print says nothing of the text to whoever
//! has no key.
//!
//! It lifts what a pattern found and nothing else. A value of the vault is found by the vault, and the
//! person takes it out of the vault where it is no secret any more.

use core::fmt;
use std::str::FromStr;

use hive_core::handle::PatternName;

/// Says what the person allowed.
pub trait Allows: fmt::Debug + Send + Sync {
    /// Whether the person allowed `text`, which the pattern `pattern` found.
    fn allows(&self, pattern: &PatternName, text: &[u8]) -> bool;
}

/// The print of a text that is allowed, as `sanitizer.toml` keeps it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct TextPrint(pub [u8; 32]);

/// A text that is no print: one is written as 64 of the digits 0 to 9 and a to f.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoPrint;

impl fmt::Display for NoPrint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "`hive sanitize --allow` writes it: 64 digits, each 0 to 9 or a to f, which are a print of the text",
        )
    }
}

impl std::error::Error for NoPrint {}

impl FromStr for TextPrint {
    type Err = NoPrint;

    fn from_str(text: &str) -> Result<Self, NoPrint> {
        let digit = |byte: u8| match byte {
            b'0'..=b'9' => Ok(byte - b'0'),
            b'a'..=b'f' => Ok(byte - b'a' + 10),
            _ => Err(NoPrint),
        };
        let (pairs, _) = text.as_bytes().as_chunks::<2>();
        let mut print = [0; 32];
        if text.len() != 2 * print.len() {
            return Err(NoPrint);
        }
        for (byte, [high, low]) in print.iter_mut().zip(pairs) {
            *byte = digit(*high)? << 4 | digit(*low)?;
        }
        Ok(Self(print))
    }
}

impl fmt::Display for TextPrint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        (self.0.iter()).try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}
