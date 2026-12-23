//! The cursor of a conversation: a place between two lines of one transcript, told by the file
//! alone.
//!
//! It is `<offset>.<print>`. The offset is where a line starts. The print is 96 bits of SHA-256 of
//! whose transcript it is, the offset, the first [`HEAD`] bytes of the file and the last
//! [`BEFORE`] bytes before the offset, or as many as lie before it. A read takes a cursor only where
//! the file is at least as long, a line starts at the offset, and the print is the same.
//!
//! So a cursor holds across a restart of the daemon, a rename and a move, and for a copy with the
//! same bytes, in which nothing that the client holds has changed. It holds no longer once the file
//! was cut below the place, written again in place, or replaced by another. The print is no secret
//! and guards nothing: it tells that a file changed.

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::transcripts::UnreadWhy;
use sha2::{Digest as _, Sha256};

use super::file::{Bytes, Key, between, count};

/// How much of the start of the file goes into a print.
pub const HEAD: u64 = 4 * 1024;

/// How much of what stands right before the offset goes into a print. A line of a transcript may end
/// with some hundred bytes that are the same in every line, so this is more than an end.
pub const BEFORE: u64 = 4 * 1024;

/// The bytes of a print.
const PRINT: usize = 12;

/// The cursor of the place `at` of the transcript `key`, or `None` where the file ends before it or
/// no line starts there.
pub fn cursor(key: &Key, file: &dyn Bytes, at: u64) -> Result<Option<TranscriptCursor>, UnreadWhy> {
    let Some(head) = between(file, 0, at.min(HEAD))? else {
        return Ok(None);
    };
    let Some(before) = between(file, at.saturating_sub(BEFORE), at)? else {
        return Ok(None);
    };
    if before.last().is_some_and(|last| *last != b'\n') {
        return Ok(None);
    }
    let mut digest = Sha256::new();
    for part in [
        b"hive transcript".as_slice(),
        key.to_string().as_bytes(),
        &at.to_be_bytes(),
        &head,
        &before,
    ] {
        digest.update(count(part.len()).to_be_bytes());
        digest.update(part);
    }
    let digest = digest.finalize();
    let mut text = format!("{at}.");
    for byte in &digest[..PRINT] {
        text.push_str(&format!("{byte:02x}"));
    }
    Ok(TranscriptCursor::try_from(text).ok())
}

/// The offset that `cursor` names in the transcript `key`, whose lines are shown from `from` on, or
/// `None` where it fits this file no longer, or never did.
pub fn place(
    key: &Key,
    file: &dyn Bytes,
    from: u64,
    given: &TranscriptCursor,
) -> Result<Option<u64>, UnreadWhy> {
    let Some(at) = given
        .as_str()
        .split_once('.')
        .and_then(|(at, _)| at.parse::<u64>().ok())
        .filter(|at| *at >= from)
    else {
        return Ok(None);
    };
    if at > file.length()? {
        return Ok(None);
    }
    Ok((cursor(key, file, at)?.as_ref() == Some(given)).then_some(at))
}
