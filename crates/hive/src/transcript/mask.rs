//! The masks of a conversation: each value of the vault that stands in a text is replaced by its
//! handle before the text leaves the daemon.
//!
//! A text is searched after the adapter took it out of the JSON of its line and before it is cut
//! to what is given, so neither an escape nor a cut hides a value. In the input of a call each
//! string and each name is searched as the tool reads it, and then the whole input once more as the
//! text that is given, which finds a value that stands there as a number.
//!
//! A handle that would read as another one with what stands right beside it stands in square brackets,
//! by the rule of the sanitizer ([`handle_between()`]).
//!
//! What finds the values is the matcher of the vault (`hive_vault::matcher`), which knows each in
//! 13 forms and holds none. The masks fail closed: where the vault guards values and gives no
//! matcher, there are no masks and no text is given ([`UnreadWhy::Unmasked`]). A home with no vault,
//! or whose vault guards nothing, has nothing to replace.
//!
//! What is not found: a value that the harness split over two texts, or one that stands in an image,
//! of which nothing is given. A key that no handle covers is not looked for. The one who reads is
//! the person, whose own harness shows the same text.
//!
//! [`UnreadWhy::Unmasked`]: hive_api::contract::transcripts::UnreadWhy::Unmasked

use std::borrow::Cow;
use std::sync::Arc;

use hive_api::contract::transcripts::{Shown, TITLE_MOST};
use hive_core::id::ExternalId;
use hive_rules::sanitizer::handle_between;
use hive_vault::matcher::Matcher;
use serde_json::Value;

/// What replaces the values of the vault.
pub struct Masks(Option<Matcher>);

impl Masks {
    /// The masks of a home that has no vault.
    pub fn none() -> Self {
        Self(None)
    }

    /// The masks of the values that `matcher` knows.
    pub fn of(matcher: Matcher) -> Self {
        Self(Some(matcher))
    }

    /// Whether `one` and `other` replace the same values: they are of one opening of the vault, or none
    /// replaces any.
    pub fn same(one: &Arc<Self>, other: &Arc<Self>) -> bool {
        Arc::ptr_eq(one, other) || (one.0.is_none() && other.0.is_none())
    }

    /// `text` with the handle in the place of each value, and how many it replaced. Two values that
    /// overlap are replaced together by both handles, one after the other.
    fn put<'t>(&self, text: &'t str) -> (Cow<'t, str>, u32) {
        let spans = match &self.0 {
            Some(matcher) => matcher.find(text.as_bytes()),
            None => Vec::new(),
        };
        if spans.is_empty() {
            return (Cow::Borrowed(text), 0);
        }
        let mut masked = String::with_capacity(text.len());
        let mut done = 0;
        for (at, span) in spans.iter().enumerate() {
            // A span in base64 is widened by bytes and may begin or end within a character.
            let start = text.floor_char_boundary(span.start);
            let end = text.ceil_char_boundary(span.end);
            if start > done {
                masked.push_str(&text[done..start]);
            }
            done = done.max(end);
            // What comes behind the handle: the one of a value that begins before this one is over, or
            // right after it, and else the text.
            let next =
                (spans.get(at + 1)).filter(|next| text.floor_char_boundary(next.start) <= done);
            let behind = next.map_or(&text[done..], |next| next.handle.as_str());
            let handle = span.handle.as_str();
            let handle = handle_between(masked.as_bytes(), handle, behind.as_bytes());
            masked.push_str(&handle);
        }
        masked.push_str(&text[done..]);
        (
            Cow::Owned(masked),
            u32::try_from(spans.len()).unwrap_or(u32::MAX),
        )
    }

    /// `text` as it is given.
    pub fn shown(&self, text: &str) -> Shown {
        let (text, masked) = self.put(text);
        Shown::of(&text, masked)
    }

    /// The title `text` of a session, as it is given.
    pub fn title(&self, text: &str) -> Shown {
        let (text, masked) = self.put(text);
        Shown::within(&text, masked, TITLE_MOST)
    }

    /// The input `json` of a call, as it is given: the text of its JSON as the harness wrote it, with
    /// the names in their order and the numbers as they are spelled. Each string and each name is
    /// searched as the tool reads it, and stays as it was spelled where it holds no value.
    pub fn input(&self, json: &str) -> Shown {
        let mut given = String::with_capacity(json.len());
        let mut masked = 0_u32;
        let mut rest = json;
        // A quote outside a string of JSON begins one.
        while let Some(at) = rest.find('"') {
            given.push_str(&rest[..at]);
            let (string, after) = rest[at..].split_at(string_end(&rest[at..]));
            masked = masked.saturating_add(self.write(string, &mut given));
            rest = after;
        }
        given.push_str(rest);
        let (text, more) = self.put(&given);
        Shown::of(&text, masked.saturating_add(more))
    }

    /// Writes the string of JSON `string`, with its quotes, to `given`, and says how many values it
    /// replaced in it.
    fn write(&self, string: &str, given: &mut String) -> u32 {
        // Half of a pair of UTF-16 is no text, so it cannot be searched, and none of it is given.
        let Ok(text) = serde_json::from_str::<String>(string) else {
            given.push_str(NO_TEXT);
            return 0;
        };
        let (text, masked) = self.put(&text);
        if masked == 0 {
            given.push_str(string);
        } else {
            given.push_str(&Value::from(text).to_string());
        }
        masked
    }

    /// `text` as an id of the harness, as the events write one, or `None` where it is longer than such
    /// an id or holds a value.
    pub fn mark(&self, text: &str) -> Option<ExternalId> {
        let (_, masked) = self.put(text);
        (masked == 0)
            .then(|| ExternalId::from_reported(text).ok())
            .flatten()
    }
}

/// What stands in the place of a string of an input that is no text.
const NO_TEXT: &str = "\"[no text]\"";

/// Where the string of JSON ends that `text` begins with: after its second quote that no backslash
/// escapes.
fn string_end(text: &str) -> usize {
    let mut escaped = false;
    for (at, byte) in text.bytes().enumerate().skip(1) {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'"' => return at + 1,
            _ => {}
        }
    }
    text.len()
}
