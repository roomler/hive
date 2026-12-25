//! `hive project`: the projects of the home on the command line (B27, `docs/concepts/project.md`).
//!
//! - `hive project moves`: the projects that moved or are gone, whose work waits, and with `--confirm` the
//!   word of the person that it is right, `project-moves.list` and `project-moves.confirm` ([`moves`]).
//!
//! Its test holds the accounts that `hive_registry::tree::settings` shows against those by which the router
//! holds the work, since neither of the two crates may ask the other.

pub mod moves;
#[cfg(test)]
mod tests;

use crate::cli::words::{Command, Kind, Run, Value, Word};

/// The command, which groups what is asked of the projects.
pub const COMMAND: Command = Command {
    name: "project",
    phase: 2,
    block: "B27",
    kind: Kind::Local,
    about: "Projects that moved or are gone, to confirm them.",
    words: &[],
    clashes: &[],
    subcommands: &[MOVES],
    run: Run::Group,
};

/// `hive project moves`.
pub const MOVES: Command = Command {
    name: "moves",
    phase: 2,
    block: "B27",
    kind: Kind::Local,
    about: "The projects that moved or are gone, and wait for your word.",
    words: &[
        Word {
            name: "<project>",
            value: Value::Text("project"),
            many: false,
            required: false,
            about: "One of them alone, by the path that it had or by its id.",
        },
        Word {
            name: "--confirm",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Shows them, asks once more, and confirms what the files say now.",
        },
        Word {
            name: "--shown",
            value: Value::Text("hash"),
            many: false,
            required: false,
            about: "Confirms the project of this hash without asking, for a script. It goes with <project>.",
        },
        Word {
            name: "--json",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints the answers of the daemon as JSON.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(moves::run),
};
