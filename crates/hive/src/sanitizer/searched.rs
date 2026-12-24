//! The pass of a body that is a part of a text which was searched already.
//!
//! The words of a call are as long as the call is, and stand byte for byte in the input that brought it.
//! The input is searched before its job begins, on no thread that others wait for, and the job stores the
//! words on the writer of the store. To look for them in the input takes the time of reading both once,
//! where another search of them would hold up the writer for as long as the first took.

use hive_core::event::secret::Door;
use hive_store::contract::{Checked, Sanitizer};

/// A text as it came and as it was read, with each value masked that is known now.
///
/// Whoever makes one says by it that the search went by the values that the vault guards now, with the
/// sanitizer open then and now. Where that is not so, there is none.
#[derive(Clone, Copy)]
pub struct Reading<'a> {
    /// The text as it came.
    pub came: &'a [u8],
    /// The text as it was read.
    pub read: &'a [u8],
    /// Whether the text as it was read is the one that was searched, to its end and as a whole
    /// ([`hive_rules::sanitizer::Input::searched`]).
    pub whole: bool,
}

/// The sanitizer of the bodies that are parts of one text: what its reading says of them, and what
/// `sanitizer` says where the reading does not.
#[derive(Clone, Copy)]
pub struct Searched<'a> {
    /// The reading of the text, where it holds now.
    pub reading: Option<Reading<'a>>,
    /// What searches a body of which the reading says nothing.
    pub sanitizer: &'a dyn Sanitizer,
}

impl Sanitizer for Searched<'_> {
    /// A body that stands in the text as it was read is clean where all of it was searched. One that
    /// stands only in the text as it came had something in it that was masked or withheld, so it is held.
    /// Any other is searched.
    fn check(&self, door: Door, body: &[u8]) -> Checked {
        if let Some(Reading { came, read, whole }) = self.reading {
            let reads = stands_in(body, read);
            if reads && whole {
                return Checked::Clean;
            }
            if !reads && stands_in(body, came) {
                return Checked::Held;
            }
        }
        self.sanitizer.check(door, body)
    }
}

/// Whether `words` stand in `text`, byte for byte. It takes time by the length of the two and by no
/// product of them.
fn stands_in(words: &[u8], text: &[u8]) -> bool {
    match (std::str::from_utf8(words), std::str::from_utf8(text)) {
        (Ok(words), Ok(text)) => text.contains(words),
        _ => false,
    }
}
