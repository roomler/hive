//! `hive secrets`: the handles of the vault of the node, and the one way a value enters it (B29).
//!
//! A value is typed into a prompt that does not echo ([`prompt`]), or read from the standard input
//! ([`value`]). No word of the command takes a value, and no error, list or answer of the command
//! holds one: the list shows handles ([`list`]), and an error names the place of a wrong word and
//! never repeats the word, which may be a value typed in the wrong place ([`words`]).
//!
//! The command reads its own words ([`Run::Passed`]), so that no error of the engine of the table
//! repeats a word. It checks that the daemon serves `secrets` before it asks for a value, writes
//! the store and the book through the vault of the home (`crate::vault`), sends the command that
//! records the change (CC-3), and finishes the change once the daemon took it or takes it back
//! where the daemon did not ([`command`]).

pub mod command;
pub mod list;
pub mod prompt;
pub mod value;
pub mod words;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::process::ExitCode;

use crate::cli::words::{Command, Kind, Run, Streams};

/// The command.
pub const COMMAND: Command = Command {
    name: "secrets",
    phase: 2,
    block: "B29",
    kind: Kind::Local,
    about: "The vault's handles, never a value; changes wait for the daemon.",
    words: &[],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(passed),
};

/// `hive secrets` with the words after its name.
fn passed(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    command::run(words, &command::System { home }, streams).into()
}
