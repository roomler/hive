//! The reader of TOML, with the crate `toml` of the Cargo workspace (`std`, `parse` and `serde`).
//!
//! - [`places`] parses the text with `::toml::de::DeTable::parse`, whose every key and value
//!   has its span in bytes, and records the place of each key and of each item of an array, by
//!   path. A break of the grammar, a key written twice among them, is `syntax` at the start of
//!   the span of the error, with the crate's message.
//! - [`read`] takes the places first, then types the text with `::toml::from_str::<T>`. Its error
//!   gives a span in bytes, which `Place::of_offset` turns into a line and a column, and a message
//!   (`toml::de::Error::message`, without the line of the file that the error's display quotes).
//!   The text parsed once already, so every error of the typing is about a value or a key, and
//!   one that serde's words do not tell is `wrong_value`.
//!
//! The keys of a table come sorted by name from the crate, and the places do not depend on that
//! order: each place is found by its path. A text of more entries than a definition may hold is
//! `too_large` (`crate::place`, What a file may hold), before it is typed.

use serde::de::DeserializeOwned;
use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::{Read, Unread};
use crate::place::{Entries, Lines, Place, Places};
use crate::problem::Code;

/// The fewest bytes that an entry takes in a text, as an item of a list with its comma.
const SHORTEST_ENTRY: usize = 2;

/// Reads a TOML text into the fields of a kind.
pub(super) fn read<T: DeserializeOwned>(text: &str) -> Result<Read<T>, Unread> {
    let places = places(text)?;
    let fields = toml::from_str::<T>(text).map_err(|error| {
        let (code, message) = super::typed(error.message(), Code::WrongValue);
        Unread {
            at: start_of(text, &error),
            code,
            message,
            entries: places.len(),
        }
    })?;
    Ok(Read {
        fields,
        places,
        body: None,
    })
}

/// The places of a TOML text.
pub(super) fn places(text: &str) -> Result<Places, Unread> {
    let table = DeTable::parse(text).map_err(|error| Unread {
        at: start_of(text, &error),
        code: Code::Syntax,
        message: error.message().to_owned(),
        entries: text.len() / SHORTEST_ENTRY,
    })?;
    let mut entries = Entries::default();
    walk_table(&Lines::of(text), "", table.get_ref(), &mut entries);
    entries.done().map_err(super::too_large)
}

/// The place where the span of an error starts, or the start of the file where it has none.
fn start_of(text: &str, error: &toml::de::Error) -> Place {
    error
        .span()
        .map_or(Place::START, |span| Place::of_offset(text, span.start))
}

/// Records the place of each key of a table below a path, and of what is below each.
fn walk_table(lines: &Lines<'_>, above: &str, table: &DeTable<'_>, entries: &mut Entries) {
    for (key, value) in table.iter() {
        let path = entries.meet(|| {
            let path = Places::key(above, key.get_ref());
            (path, lines.place(key.span().start))
        });
        walk_value(lines, &path, value, entries);
    }
}

/// Records the places of what is below a value at a path.
fn walk_value(lines: &Lines<'_>, path: &str, value: &Spanned<DeValue<'_>>, entries: &mut Entries) {
    match value.get_ref() {
        DeValue::Table(table) => walk_table(lines, path, table, entries),
        DeValue::Array(array) => {
            for (index, item) in array.iter().enumerate() {
                let item_path = entries.meet(|| {
                    let item_path = Places::item(path, index);
                    (item_path, lines.place(item.span().start))
                });
                walk_value(lines, &item_path, item, entries);
            }
        }
        DeValue::String(_)
        | DeValue::Integer(_)
        | DeValue::Float(_)
        | DeValue::Boolean(_)
        | DeValue::Datetime(_) => {}
    }
}
