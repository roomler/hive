//! The title of a session, from the end of its transcript.
//!
//! The harness writes the title as a record of its own and writes it again as the session goes on,
//! so the last one stands near the end of the file. Only the last [`TAIL`] bytes are read, whatever
//! the length of the file and wherever its trusted part begins: a list asks for the titles of many
//! sessions at once. Where they hold none, there is none, and where they hold no name that was
//! given, it is the title that the harness made.
//!
//! The file is opened, judged and masked as for a page of the conversation (`super::page`), and the
//! title goes nowhere but into the answer.

use hive_adapter::Raw;
use hive_api::contract::transcripts::{Shown, TitledBy, UnreadWhy};

use super::file::{Look, between};
use super::mask::Masks;

/// How much of the end of a transcript is read for its title. A harness writes single lines of about
/// 150 KB, so this holds one and the title before it.
pub const TAIL: u64 = 192 * 1024;

/// What reads a line of the transcripts of one harness for a title, and gives it with who gave it.
pub type ReadsTitles = fn(&[u8]) -> Option<(Raw, TitledBy)>;

/// The title that the end of the transcript of `look` holds, and who gave it: the last name that the
/// session was given, else the last title that the harness made.
///
/// # Errors
///
/// Why the file cannot be read.
pub fn title(
    look: &Look<'_>,
    read: ReadsTitles,
    masks: &Masks,
) -> Result<Option<(Shown, TitledBy)>, UnreadWhy> {
    let file = &*look.file;
    let length = file.length()?;
    let trusted = look.from.min(length);
    // One byte more says whether a line starts at the place.
    let start = (trusted.saturating_sub(1)).max(length.saturating_sub(TAIL + 1));
    let Some(bytes) = between(file, start, length)? else {
        return Ok(None);
    };
    // The last line may have no end yet: the harness is writing it. The first may have begun before
    // what is read, or before the trusted part.
    let ends = |byte: &u8| *byte == b'\n';
    let begins = if trusted == 0 && start == 0 {
        Some(0)
    } else {
        bytes.iter().position(ends).map(|at| at + 1)
    };
    let whole = (begins.zip(bytes.iter().rposition(ends)))
        .and_then(|(begins, end)| bytes.get(begins..end))
        .unwrap_or_default();
    let mut made = None;
    for line in whole.rsplit(ends) {
        match read(line) {
            Some((text, TitledBy::Given)) => {
                return Ok(Some((masks.title(text.as_str()), TitledBy::Given)));
            }
            Some(other) if made.is_none() => made = Some(other),
            _ => {}
        }
    }
    Ok(made.map(|(text, by)| (masks.title(text.as_str()), by)))
}
