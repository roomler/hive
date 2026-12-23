//! A page of a conversation: the newest items, or those before a cursor.
//!
//! The file is read from the end of the page back, line by line, until the page is full: at the
//! items that the request asks for, at [`Bounds::text`] bytes of their text, or at [`Bounds::read`]
//! bytes of the file. So the first look at a file of any length reads its end alone, and a file of
//! long records that give no item is paged through and never read whole for one request.

use std::collections::VecDeque;

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::transcripts::{TranscriptAppended, TranscriptItem, UnreadWhy};

use super::Bounds;
use super::cursor::{cursor, place};
use super::file::{Key, Look};
use super::lines::{Back, Fore, first, last_end};
use super::mask::Masks;
use super::show::{Gives, ReadLine, gives, weight};

/// How the lines of one transcript are read.
#[derive(Clone, Copy)]
pub struct Reads<'a> {
    /// Whose transcript it is.
    pub key: &'a Key,
    /// What reads a line of its harness.
    pub read: ReadLine<'a>,
    /// The masks.
    pub masks: &'a Masks,
    /// The bounds.
    pub bounds: &'a Bounds,
}

/// A page, as the contract has it but for whose it is.
pub struct Page {
    /// The items, oldest first.
    pub items: Vec<TranscriptItem>,
    /// Where the page starts, unless that is the first line that may be shown.
    pub older: Option<TranscriptCursor>,
    /// Whether lines before the page may not be shown, on the page that starts at the first that may.
    pub held_back: bool,
    /// Where it ends.
    pub newer: TranscriptCursor,
    /// How many of its lines give no item.
    pub passed: u32,
    /// The bytes after the newest page that have no end of a line yet.
    pub unfinished: u64,
}

/// The page of `look` before the cursor `before`, or the newest, of about `limit` items. `None`
/// where the cursor fits the file no longer, and where the file was cut while it was read.
pub fn page(
    look: &Look<'_>,
    reads: Reads<'_>,
    before: Option<&TranscriptCursor>,
    limit: usize,
) -> Result<Option<Page>, UnreadWhy> {
    let file = look.file.as_ref();
    let bounds = reads.bounds;
    let length = file.length()?;
    let from = first(file, look.from, length, bounds)?;
    let (end, unfinished) = match before {
        Some(before) => match place(reads.key, file, from, before)? {
            Some(at) => (at, 0),
            None => return Ok(None),
        },
        None => {
            let end = last_end(file, from, length, bounds)?.unwrap_or(from);
            (end, length - end)
        }
    };
    let mut lines = Back::new(file, from, end, *bounds);
    let mut items: VecDeque<TranscriptItem> = VecDeque::new();
    let (mut at, mut passed, mut text) = (end, 0_u32, 0);
    while items.len() < limit && text < bounds.text && end - at < bounds.read {
        let Some(line) = lines.line()? else {
            break;
        };
        at = line.start;
        match gives(&line, reads.read, reads.masks) {
            Gives::Items(more) => {
                text += more.iter().map(weight).sum::<usize>();
                for item in more.into_iter().rev() {
                    items.push_front(item);
                }
            }
            Gives::Passed => passed = passed.saturating_add(1),
            Gives::NoReader => return Err(UnreadWhy::NoReader),
        }
    }
    let older = if at > from {
        let Some(older) = cursor(reads.key, file, at)? else {
            return Ok(None);
        };
        Some(older)
    } else {
        None
    };
    Ok(cursor(reads.key, file, end)?.map(|newer| Page {
        items: items.into(),
        held_back: older.is_none() && look.from > 0,
        older,
        newer,
        passed,
        unfinished,
    }))
}

/// The lines of `look` from `at`, where one starts, as far as `end`, where one ends, or to where
/// a frame is full, with the place where they end. `None` where the file was cut while it was read.
pub fn onward(
    look: &Look<'_>,
    reads: Reads<'_>,
    at: u64,
    end: u64,
) -> Result<Option<(u64, TranscriptAppended)>, UnreadWhy> {
    let file = look.file.as_ref();
    let mut lines = Fore::new(file, at, end, *reads.bounds);
    let mut items = Vec::new();
    let (mut reached, mut passed, mut text) = (at, 0_u32, 0);
    while reached < end
        && items.len() < reads.bounds.items
        && text < reads.bounds.text
        && reached - at < reads.bounds.read
    {
        let Some(line) = lines.line()? else {
            return Ok(None);
        };
        reached = line.end;
        match gives(&line, reads.read, reads.masks) {
            Gives::Items(more) => {
                text += more.iter().map(weight).sum::<usize>();
                items.extend(more);
            }
            Gives::Passed => passed = passed.saturating_add(1),
            Gives::NoReader => return Err(UnreadWhy::NoReader),
        }
    }
    Ok(cursor(reads.key, file, reached)?.map(|cursor| {
        (
            reached,
            TranscriptAppended {
                cursor,
                items,
                passed,
            },
        )
    }))
}
