//! A new order of the accounts, written into the text of the accounts file ([`reordered`]).
//!
//! The person gives a new order by a command, and it changes the key `order` of the file and nothing
//! else. A new order names the accounts of the old one, so the entries of the list change their places
//! and each byte around them stays: the comments between them, their quotes, their line ends. A file
//! without the key gets it as its first line.
//!
//! The file is judged as the registry judges it, before and after: a file with a problem keeps its last good
//! definition in a daemon, so a new order written into it would be told as done and would not hold.
//!
//! Nothing here reads or writes a file.

use core::ops::Range;
use std::path::PathBuf;

use hive_core::id::AccountId;
use toml::de::{DeTable, DeValue};

use super::{ACCOUNTS_FILE, AccountsKind};
use crate::file::{Memory, Root};
use crate::kind::Kinds;
use crate::registry::load;

/// The text of the accounts file with a new order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reordered {
    /// The text.
    pub text: String,
    /// The order that stood before.
    pub before: Vec<AccountId>,
}

/// Why a new order is not written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotReordered {
    /// The file does not load: `hive check` names a problem of it. Or it would not with the new order.
    Unread,
    /// The file has another order than the one that the person was shown.
    Changed,
    /// The new order does not name each account of the file once.
    NotEach,
    /// The new order is the one that stands.
    Same,
}

/// The text of the accounts file with the accounts in the order `order`, where they stand in the order
/// `seen` now.
pub fn reordered(
    text: &str,
    order: &[AccountId],
    seen: &[AccountId],
) -> Result<Reordered, NotReordered> {
    let accounts = accounts(text)?;
    let entries = entries(text)?;
    // A file that loads names each account in `order` once, so the entries stand in the order of the accounts.
    let before: Vec<AccountId> = accounts.iter().map(|(id, _)| *id).collect();
    if before != seen {
        return Err(NotReordered::Changed);
    }
    if !each_once(order, &accounts) {
        return Err(NotReordered::NotEach);
    }
    if order == before {
        return Err(NotReordered::Same);
    }
    let text = match entries {
        Some(entries) => {
            let mut new = String::with_capacity(text.len());
            let mut from = 0;
            for ((_, place), id) in entries.iter().zip(order) {
                new.push_str(&text[from..place.start]);
                let old = before.iter().position(|one| one == id);
                let (_, taken) = &entries[old.ok_or(NotReordered::NotEach)?];
                new.push_str(&text[taken.clone()]);
                from = place.end;
            }
            new.push_str(&text[from..]);
            new
        }
        None => {
            let named = order.iter().filter_map(|id| {
                let found = accounts.iter().find(|(one, _)| one == id);
                found.map(|(_, name)| toml_string(name))
            });
            let line = format!("order = [{}]", named.collect::<Vec<_>>().join(", "));
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let mark = if text.starts_with('\u{feff}') {
                '\u{feff}'.len_utf8()
            } else {
                0
            };
            format!("{}{line}{end}{}", &text[..mark], &text[mark..])
        }
    };
    let holds = self::accounts(&text)?.into_iter().map(|(id, _)| id);
    if !holds.eq(order.iter().copied()) {
        return Err(NotReordered::Unread);
    }
    Ok(Reordered { text, before })
}

/// Whether `order` names each account once and no other.
fn each_once(order: &[AccountId], accounts: &[(AccountId, String)]) -> bool {
    order.len() == accounts.len() && accounts.iter().all(|(id, _)| order.contains(id))
}

/// The accounts of the file in the person's order, the id and the name of each, as the registry loads them
/// from a home that holds this file alone.
fn accounts(text: &str) -> Result<Vec<(AccountId, String)>, NotReordered> {
    let home = PathBuf::from("home");
    let files = Memory::new();
    files.write(&home.join(ACCOUNTS_FILE), text.as_bytes());
    let kinds = Kinds::new().with(AccountsKind);
    let snapshot = load(&kinds, &[Root::Home(home)], &files);
    if !snapshot.problems().is_empty() {
        return Err(NotReordered::Unread);
    }
    let accounts = super::accounts(&snapshot).into_iter();
    Ok(accounts.map(|one| (one.id, one.name.to_string())).collect())
}

/// An entry of the key `order`: the name, and its place in the text.
type Entry = (String, Range<usize>);

/// The entries of the key `order`, or `None` without the key.
fn entries(text: &str) -> Result<Option<Vec<Entry>>, NotReordered> {
    let table = DeTable::parse(text).map_err(|_| NotReordered::Unread)?;
    let found = (table.get_ref().iter()).find(|(key, _)| key.get_ref().as_ref() == "order");
    let Some((_, value)) = found else {
        return Ok(None);
    };
    let DeValue::Array(array) = value.get_ref() else {
        return Err(NotReordered::Unread);
    };
    let entry = |item: &toml::Spanned<DeValue<'_>>| match item.get_ref() {
        DeValue::String(name) => Ok((name.to_string(), item.span())),
        _ => Err(NotReordered::Unread),
    };
    (array.iter().map(entry).collect::<Result<Vec<_>, _>>()).map(Some)
}

/// A name as a string of TOML.
fn toml_string(name: &str) -> String {
    let mut text = String::with_capacity(name.len() + 2);
    text.push('"');
    for letter in name.chars() {
        match letter {
            '"' | '\\' => {
                text.push('\\');
                text.push(letter);
            }
            _ if letter.is_control() => {
                text.push_str(&format!("\\u{:04X}", u32::from(letter)));
            }
            _ => text.push(letter),
        }
    }
    text.push('"');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "019af463-8f9b-7001-8203-040506070809";
    const B: &str = "019af463-8f9b-7002-8203-040506070809";
    const C: &str = "019af463-8f9b-7003-8203-040506070809";

    fn id(text: &str) -> AccountId {
        text.parse().unwrap_or_else(|_| panic!("an id"))
    }

    fn ids(of: &[&str]) -> Vec<AccountId> {
        of.iter().map(|one| id(one)).collect()
    }

    /// The three accounts, `a`, `b` and `c`, in this order in the file.
    fn listed() -> String {
        [(A, "a"), (B, "b"), (C, "c")]
            .iter()
            .map(|(id, name)| {
                format!("\n[[account]] # {name}\nid = \"{id}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n")
            })
            .collect()
    }

    #[test]
    fn the_entries_change_their_places_and_every_other_byte_stays() {
        let file = format!(
            "# mine\norder = [ 'c', # the best one\n  \"a\"  ,\n\t\"b\", ] # end\n\n[use]\nrotate_at = \"96%\"\n{}",
            listed()
        );
        let new = reordered(&file, &ids(&[B, C, A]), &ids(&[C, A, B])).expect("a new order");
        assert_eq!(new.before, ids(&[C, A, B]));
        assert_eq!(
            new.text,
            file.replace(
                "[ 'c', # the best one\n  \"a\"  ,\n\t\"b\", ]",
                "[ \"b\", # the best one\n  'c'  ,\n\t\"a\", ]"
            )
        );
        let back = reordered(&new.text, &ids(&[C, A, B]), &ids(&[B, C, A])).expect("it reads");
        assert_eq!(back.text, file);
    }

    #[test]
    fn a_file_without_the_key_gets_it_as_its_first_line() {
        for (mark, end) in [("", "\n"), ("", "\r\n"), ("\u{feff}", "\n")] {
            let rest = format!("# mine\n{}", listed()).replace('\n', end);
            let file = format!("{mark}{rest}");
            let new = reordered(&file, &ids(&[C, B, A]), &ids(&[A, B, C])).expect("a new order");
            assert_eq!(
                new.text,
                format!("{mark}order = [\"c\", \"b\", \"a\"]{end}{rest}")
            );
            assert_eq!(new.before, ids(&[A, B, C]));
            let again = reordered(&new.text, &ids(&[A, B, C]), &ids(&[C, B, A]));
            assert_eq!(again.expect("it reads").before, ids(&[C, B, A]));
        }
    }

    #[test]
    fn an_order_that_was_not_seen_or_that_is_none_writes_nothing() {
        let file = format!("order = [\"c\", \"a\", \"b\"]\n{}", listed());
        let now = ids(&[C, A, B]);
        let refused = |order: &[&str], seen: &[AccountId]| reordered(&file, &ids(order), seen);
        for (order, seen, why) in [
            (vec![A, B, C], ids(&[A, B, C]), NotReordered::Changed),
            (vec![A, B, C], ids(&[C, A]), NotReordered::Changed),
            (vec![A, B], now.clone(), NotReordered::NotEach),
            (vec![A, B, B], now.clone(), NotReordered::NotEach),
            (vec![A, B, C, C], now.clone(), NotReordered::NotEach),
            (vec![C, A, B], now, NotReordered::Same),
        ] {
            assert_eq!(refused(&order, &seen), Err(why), "{order:?}");
        }
    }

    #[test]
    fn a_file_that_does_not_read_is_left_alone() {
        let twice = listed().replace(B, A);
        let named_twice = listed().replace("name = \"b\"", "name = \"a\"");
        let without_id = listed().replace(&format!("id = \"{B}\"\n"), "");
        // What parses, and is refused by the kind alone.
        let share = format!("[use]\nrotate_at = \"120%\"\n{}", listed());
        let provider = format!("[use.provider.nobody]\nrotate_at = \"90%\"\n{}", listed());
        let profile =
            "  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"below\"\n";
        let folder = format!("{}{profile}", listed());
        for file in [
            format!("order = [\"a\", \"b\"]\n{}", listed()),
            format!("order = [\"a\", \"b\", \"b\", \"c\"]\n{}", listed()),
            format!("order = [\"a\", \"b\", \"d\"]\n{}", listed()),
            format!("order = \"a\"\n{}", listed()),
            format!("order = [\"a\",\n{}", listed()),
            twice,
            named_twice,
            without_id,
            share,
            provider,
            folder,
        ] {
            assert_eq!(
                reordered(&file, &ids(&[C, B, A]), &ids(&[A, B, C])),
                Err(NotReordered::Unread),
                "{file}"
            );
        }
    }

    #[test]
    fn a_name_is_written_as_a_string_that_reads_as_that_name() {
        for name in ["plain", "with \"quotes\"", "back\\slash", "a\u{1}b", "über"] {
            let text = format!("name = {}", toml_string(name));
            let table = DeTable::parse(&text).expect("it parses");
            let (_, value) = table.get_ref().iter().next().expect("one key");
            assert_eq!(value.get_ref().as_str(), Some(name), "{text}");
        }
    }
}
