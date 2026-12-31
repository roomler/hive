//! `hive proposals`: what the optimizer finds in the files that a person keeps
//! (`docs/concepts/optimizer.md`).
//!
//! `hive proposals look` runs the finders and tells everything that they find ([`look`]). It asks no
//! daemon and writes nothing. The list of the proposals and the decision on one join once the daemon
//! serves them.

pub mod look;

use super::words::{Command, Kind, Run, Value, Word};

/// The command.
pub const COMMAND: Command = Command {
    name: "proposals",
    phase: 2,
    block: "B37",
    kind: Kind::Local,
    about: "What the optimizer finds in your instruction files.",
    words: &[],
    clashes: &[],
    subcommands: &[LOOK],
    run: Run::Group,
};

/// `hive proposals look`.
const LOOK: Command = Command {
    name: "look",
    phase: 2,
    block: "B37",
    kind: Kind::Local,
    about: "Tells what it finds in the instruction files; writes nothing.",
    words: &[Word {
        name: "<folder>",
        value: Value::Path,
        many: true,
        required: false,
        about: "A folder in a repository to look through; the current one where none is named.",
    }],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(look::command),
};
