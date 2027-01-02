//! The conversation of a session of this node, read live from the transcript that its harness keeps
//! (block B69, `docs/concepts/session.md`, The transcript).
//!
//! The text of a conversation is read while somebody looks at it, and at no other time. It enters
//! no event, no row of the store, no log file and no trace, and no copy of it is kept past the last
//! viewer. No type that holds it prints it: the raw text is `hive_adapter::Raw`, and what leaves is
//! `Shown` of the contract, whose `Debug` both say a length.
//!
//! | Module | What it does |
//! |---|---|
//! | [`file`] | what a read needs of a file, apart from which file it is |
//! | [`lines`] | the whole lines after and before a place |
//! | [`cursor`] | a place in a file, told by the file alone |
//! | [`mask`], [`guard`] | the handle in the place of each value of the vault, and the vault as it stands now |
//! | [`show`] | a line as the items of the contract |
//! | [`page`] | the newest items, or those before a cursor |
//! | [`prompts`] | whose a prompt is that Hive handed over, where its line does not say it |
//! | [`tail`] | the live end, looked at once for all its viewers |
//! | [`title`] | the title of a session, from the end of its file |
//! | [`unread`] | what is said where there is nothing to read |

use hive_api::contract::query::TranscriptQuery;
use hive_api::contract::transcripts::TEXT_OF_PAGE_MOST;

use crate::import::follow::LINE_MOST;

pub mod cursor;
pub mod file;
pub mod guard;
pub mod left;
pub mod lines;
pub mod mask;
pub mod page;
pub mod prompts;
pub mod serve;
pub mod shelf;
pub mod show;
pub mod tail;
pub mod title;
pub mod unread;

#[cfg(test)]
mod tests;

/// How much is read, held and given at once: [`BOUNDS`] in the daemon, and smaller ones in a test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// How much of a file one read takes, in bytes, unless a line is longer.
    pub piece: usize,
    /// The longest line that is held, in bytes. A longer one is measured and said.
    pub line: usize,
    /// The text of a page or a frame, in bytes: it ends with the line that reaches it.
    pub text: usize,
    /// The items of a frame: it ends with the line that reaches them. A page has its own `limit`.
    pub items: usize,
    /// How much of the file is read for one page, one frame or one look, in bytes: it ends with
    /// the line that reaches it.
    pub read: u64,
    /// How much of the newest frames is kept for the viewers of one transcript, in bytes.
    pub kept: usize,
}

/// The bounds in the daemon.
pub const BOUNDS: Bounds = Bounds {
    piece: 256 * 1024,
    line: LINE_MOST,
    text: TEXT_OF_PAGE_MOST,
    items: TranscriptQuery::MOST as usize,
    read: LINE_MOST as u64,
    kept: 1024 * 1024,
};
