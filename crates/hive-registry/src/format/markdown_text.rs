//! The reader of Markdown with front matter: the YAML between a first line `---` and the next
//! line `---`, and the body below it.
//!
//! The front matter is read by the YAML reader with one line before it, so that a place names the
//! line of the file. The body starts on the line after the closing `---` and is kept as written. A
//! file whose first line is not `---`, or whose front matter is not closed, is `front_matter` at
//! line 1.

use serde::de::DeserializeOwned;

use super::{Read, Unread, yaml_text};
use crate::place::{Place, Places};
use crate::problem::Code;

/// The line that opens and closes the front matter.
const FENCE: &str = "---";

/// Reads a Markdown text with front matter into the fields of a kind and its body.
pub(super) fn read<T: DeserializeOwned>(text: &str) -> Result<Read<T>, Unread> {
    let (front, body) = split(text)?;
    let read = yaml_text::read(front, 1)?;
    Ok(Read {
        body: Some(body.to_owned()),
        ..read
    })
}

/// The places of the front matter of a Markdown text.
pub(super) fn places(text: &str) -> Result<Places, Unread> {
    let (front, _) = split(text)?;
    yaml_text::places(front, 1)
}

/// The front matter and the body of a text, or the problem of a text without a front matter.
fn split(text: &str) -> Result<(&str, &str), Unread> {
    let refused = || Unread {
        at: Place::START,
        code: Code::FrontMatter,
        message: "expected a front matter: a first line `---`, YAML, and a line `---`".to_owned(),
        entries: 0,
    };
    let rest = match text.strip_prefix(FENCE) {
        Some(rest) if rest.is_empty() || rest.starts_with('\n') => rest,
        _ => return Err(refused()),
    };
    let front_start = FENCE.len() + usize::from(!rest.is_empty());
    let mut at = front_start;
    while at <= text.len() {
        let end = text[at..].find('\n').map_or(text.len(), |found| at + found);
        if &text[at..end] == FENCE {
            let body = (end + 1).min(text.len());
            return Ok((&text[front_start..at], &text[body..]));
        }
        at = end + 1;
    }
    Err(refused())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_matter_ends_at_the_next_fence_and_the_body_is_kept() {
        assert_eq!(
            split("---\na: 1\n---\nbody\n").ok(),
            Some(("a: 1\n", "body\n"))
        );
        assert_eq!(split("---\n---\n").ok(), Some(("", "")));
        assert_eq!(split("---\na: 1\n---").ok(), Some(("a: 1\n", "")));
        assert_eq!(
            split("---\na: 1\n---\n---\nmore").ok(),
            Some(("a: 1\n", "---\nmore"))
        );
        for refused in [
            "",
            "a: 1\n",
            "---",
            "---\na: 1\n",
            "---x\na\n---\n",
            " ---\n---\n",
        ] {
            assert_eq!(
                split(refused).map_err(|unread| (unread.at, unread.code)),
                Err((Place::START, Code::FrontMatter)),
                "{refused:?}"
            );
        }
    }
}
