//! An item of a conversation as text: a line of Hive's that says when, who and what, and the text of
//! the item behind the mark of `hive answer`.

use std::fmt::Write as _;

use hive_api::contract::transcripts::TranscriptItem;
use hive_core::time::Timestamp;
use hive_tui::transcript::words::{Calls, folded, said};

use super::follow::Stands;
use crate::cli::answer::show::{Fit, Rows, set_in};

/// What stands before an item that was printed before and changed since.
pub const AGAIN: &str =
    "The next item changed since it was printed above, and takes the place of the one there.";

/// What stands before an item whose place is among those that were printed before.
pub const AMONG: &str =
    "The next item came with one that was printed above, and stands right after that one.";

/// The text of `item` for a terminal of `columns`, or of one that does not say how wide it is. What is
/// printed cannot be taken back, so an item that does not stand after the others says where it
/// stands.
pub fn item(
    item: &TranscriptItem,
    stands: Stands,
    calls: &mut Calls,
    columns: Option<usize>,
) -> String {
    let said = said(item, calls);
    let at = item
        .at
        .map_or_else(|| "at a time not stated".to_owned(), second);
    let mut text = String::new();
    let place = match stands {
        Stands::Again => Some(AGAIN),
        Stands::Among => Some(AMONG),
        Stands::Last | Stands::Same | Stands::Before => None,
    };
    if let Some(place) = place {
        let _ = writeln!(text, "({place})");
    }
    let _ = writeln!(text, "{at}  {}", said.lead);
    if let Some(words) = &said.text {
        let start = if said.folds { folded(words) } else { None };
        set_in(
            &mut text,
            start.unwrap_or(words),
            Fit::of(Rows::All, columns),
        );
        if start.is_some() {
            let _ = writeln!(
                text,
                "(Only the start is shown, of {} bytes: --json gives more of it.)",
                said.bytes
            );
        }
    }
    for note in &said.notes {
        let _ = writeln!(text, "({note})");
    }
    text
}

/// A time to the second, in UTC: `2030-01-07T08:00:01Z`.
pub fn second(at: Timestamp) -> String {
    let text = at.to_string();
    match text.get(..19) {
        Some(head) if text.len() > 20 => format!("{head}Z"),
        _ => text,
    }
}
