//! The reader of YAML.
//!
//! [`places`] walks the events of `serde_saphyr::granit_parser::Parser` with a stack of paths,
//! and records the start of each key of a mapping and of each item of a sequence. A break of the
//! grammar stops it, as `syntax` at the place of the parser's marker with the parser's own words
//! (`ScanError::info`, without the place that its display adds). [`read`] takes the places
//! first, then types the text with `serde_saphyr::from_str_with_options` and the options of
//! `super::yaml_options`. Its error gives a location, its line and its column from 1, and its
//! message is the one of `serde_saphyr::DefaultMessageFormatter` for the error without its
//! snippet, since the snippet quotes the file.
//!
//! An error of the typing that serde's words do not tell is `wrong_value` where the reader refused
//! a value (a custom message of a type, a boolean that is not `true` or `false`, a scalar of no
//! type, a null where a text belongs, a number that is not finite), and `syntax` for the rest: a key
//! written twice, a merge key, a tag that the reader does not know, a budget spent. A boolean
//! other than `true` and `false`, and a number that is not finite, are said in the words of the
//! TOML reader. A tag that the reader does not know, a tag on a key and a key written twice are
//! said in words of Hive's own, since the reader's words repeat the tag or the key.
//!
//! Both take a number of lines to add, so that the front matter of a Markdown file names the
//! lines of the file. A text of more entries than a definition may hold is `too_large`
//! (`crate::place`, What a file may hold), before it is typed. An alias is one entry there, and what it
//! repeats has the limits of `super::yaml_options`.

use serde::de::DeserializeOwned;
use serde_saphyr::budget::BudgetBreach;
use serde_saphyr::granit_parser::{Event, Parser};
use serde_saphyr::{DefaultMessageFormatter, Error, MessageFormatter as _};

use super::{Read, Unread};
use crate::place::{Entries, MOST_ENTRIES, Place, Places};
use crate::problem::Code;

/// What the reader of `serde-saphyr` says after its message of a key written twice: words for the
/// developer of a program, and not for the person who writes the file.
const POLICY_HINT: &str = ", set DuplicateKeyPolicy in Options if acceptable";

/// Reads a YAML text into the fields of a kind. `before` lines of the file stand before it.
pub(super) fn read<T: DeserializeOwned>(text: &str, before: u32) -> Result<Read<T>, Unread> {
    let places = places(text, before)?;
    let fields = serde_saphyr::from_str_with_options::<T>(text, super::yaml_options())
        .map_err(|error| unread(&error, before, places.len()))?;
    Ok(Read {
        fields,
        places,
        body: None,
    })
}

/// The problem of an error of the typing of a text of so many entries.
fn unread(error: &Error, before: u32, entries: usize) -> Unread {
    let at = error.location().map_or(
        Place {
            line: before.saturating_add(1),
            column: 1,
        },
        |location| Place {
            line: u32::try_from(location.line())
                .unwrap_or(u32::MAX)
                .max(1)
                .saturating_add(before),
            column: u32::try_from(location.column()).unwrap_or(u32::MAX).max(1),
        },
    );
    let original = original(error);
    let repeats_too_much = matches!(
        original,
        Error::AliasReplayLimitExceeded { .. }
            | Error::Budget {
                breach: BudgetBreach::ScalarBytes { .. },
                ..
            }
    );
    if repeats_too_much {
        return Unread {
            at,
            code: Code::TooLarge,
            message: format!(
                "the aliases of the file repeat more than they may, so nothing of it is read: {MOST_ENTRIES} events of the reader, which are each key and value and the start and the end of each list and mapping, or {} bytes of text",
                super::MOST_TEXT
            ),
            entries,
        };
    }
    let formatted = DefaultMessageFormatter.format_message(error.without_snippet());
    let refused = matches!(
        original,
        Error::Message { .. }
            | Error::InvalidBooleanStrict { .. }
            | Error::InvalidScalar { .. }
            | Error::NullIntoString { .. }
            | Error::InvalidCharNull { .. }
            | Error::InvalidCharNotSingleScalar { .. }
            | Error::NonFiniteFloat { .. }
            | Error::NumericUnderscoresDisabled { .. }
            | Error::UppercaseRadixPrefixDisabled { .. }
    );
    // A tag and a key are the file's own, and the reader's words of a tag that it does not know,
    // of a tag on a key and of a key written twice repeat them (decision D20).
    let message = match original {
        Error::NonFiniteFloat { .. } => "expected a finite number".to_owned(),
        Error::InvalidBooleanStrict { .. } => "expected a boolean, `true` or `false`".to_owned(),
        Error::UnsupportedTag { .. } => {
            "a tag that the reader does not know: a value has no tag but those of YAML's core schema"
                .to_owned()
        }
        Error::TaggedStructFieldName { .. } => "a key has no tag".to_owned(),
        Error::DuplicateMappingKey { .. } => "a key is written twice in one mapping".to_owned(),
        _ => formatted.replace(POLICY_HINT, ""),
    };
    let (code, message) = super::typed(
        &message,
        if refused {
            Code::WrongValue
        } else {
            Code::Syntax
        },
    );
    Unread {
        at,
        code,
        message,
        entries,
    }
}

/// The error behind the wrappers of a snippet and of an alias.
fn original(error: &Error) -> &Error {
    match error {
        Error::WithSnippet { error, .. } | Error::AliasError { error, .. } => original(error),
        other => other,
    }
}

/// Where a node stands in the walk of the events.
enum Frame {
    /// A mapping at a path, with the path of the value whose key was read last, or `None` where a
    /// key comes next.
    Map { path: String, value: Option<String> },
    /// A sequence at a path, with the index of the next item.
    Seq { path: String, next: usize },
}

/// The places of a YAML text. `before` lines of the file stand before it.
pub(super) fn places(text: &str, before: u32) -> Result<Places, Unread> {
    let mut entries = Entries::default();
    let mut stack: Vec<Frame> = Vec::new();
    for event in Parser::new_from_str(text) {
        let (event, span) = event.map_err(|error| Unread {
            at: place(error.marker(), before),
            code: Code::Syntax,
            message: error.info(),
            entries: entries.met(),
        })?;
        let at = place(&span.start, before);
        match event {
            Event::Scalar { value, .. } => {
                if let Some(Frame::Map { path, value: next }) = stack.last_mut()
                    && next.is_none()
                {
                    *next = Some(entries.meet(|| (Places::key(path, &value), at)));
                } else {
                    node_at(&stack, at, &mut entries);
                    finished(&mut stack, &mut entries);
                }
            }
            Event::Alias { .. } => {
                node_at(&stack, at, &mut entries);
                finished(&mut stack, &mut entries);
            }
            Event::MappingStart { .. } | Event::SequenceStart { .. } => {
                let path = node_at(&stack, at, &mut entries);
                stack.push(if matches!(event, Event::MappingStart { .. }) {
                    Frame::Map { path, value: None }
                } else {
                    Frame::Seq { path, next: 0 }
                });
            }
            Event::MappingEnd { .. } | Event::SequenceEnd { .. } => {
                stack.pop();
                finished(&mut stack, &mut entries);
            }
            _ => {}
        }
    }
    entries.done().map_err(super::too_large)
}

/// The path of a node that starts at a place, with the place recorded for an item of a sequence.
/// A mapping or a sequence that stands as a key has a path of its own that no kind names.
fn node_at(stack: &[Frame], at: Place, entries: &mut Entries) -> String {
    match stack.last() {
        None => String::new(),
        Some(Frame::Map {
            value: Some(path), ..
        }) => path.clone(),
        Some(Frame::Map { path, value: None }) => entries.meet_unplaced(|| Places::key(path, "?")),
        Some(Frame::Seq { path, next }) => entries.meet(|| (Places::item(path, *next), at)),
    }
}

/// Moves the frame above on after a node that ended: a key of a mapping that is no scalar is
/// followed by its value, a value by the next key, and an item by the next item.
fn finished(stack: &mut [Frame], entries: &mut Entries) {
    match stack.last_mut() {
        Some(Frame::Map { path, value }) => {
            *value = match value {
                Some(_) => None,
                None => Some(entries.meet_unplaced(|| Places::key(path, "?"))),
            };
        }
        Some(Frame::Seq { next, .. }) => *next += 1,
        None => {}
    }
}

/// The place of a marker of the parser: its line from 1 and its column from 0.
fn place(marker: &serde_saphyr::granit_parser::Marker, before: u32) -> Place {
    Place {
        line: u32::try_from(marker.line())
            .unwrap_or(u32::MAX)
            .max(1)
            .saturating_add(before),
        column: u32::try_from(marker.col())
            .unwrap_or(u32::MAX)
            .saturating_add(1),
    }
}
