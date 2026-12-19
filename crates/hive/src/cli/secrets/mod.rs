//! `hive secrets`: the handles of the vault of the node, and the one way a value enters it (B29).
//!
//! A value is typed into a prompt that does not echo, or read from the standard input. No word of
//! the command takes a value, and no error, list or answer of the command holds one: the list
//! shows handles, and an error names the place of a wrong word and never repeats the word, which
//! may be a value typed in the wrong place.
//!
//! This module holds the parts that need neither the daemon nor the store of the system: the words
//! ([`words`]), the value from the standard input ([`value`]) and the list ([`list`]). The command
//! joins the table of the commands with the routes of `secrets` (CC-3) and the stores of the
//! system: it then checks that the daemon serves `secrets`, writes the store and the book through
//! `hive_vault::vault::Vault`, sends the command, and finishes the change once the daemon took it
//! or takes it back where the daemon refused it (`hive_vault::vault::Change`).

pub mod list;
pub mod value;
pub mod words;

#[cfg(test)]
mod tests;
