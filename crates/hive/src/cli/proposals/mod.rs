//! `hive proposals`: what the optimizer finds in the files that a person keeps, the changes that it proposes,
//! and the person's decision on each (`docs/concepts/optimizer.md`).
//!
//! `hive proposals look` runs the finders and tells everything that they find ([`look`]). It asks no
//! daemon and writes nothing. The other commands ask the daemon: `list` and `show` read, and `accept` and
//! `reject` send what the person says ([`decide`]), and `sets` tells what each role was given and never used
//! ([`sets`]).

pub mod decide;
pub mod look;
mod page;
pub mod sets;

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
    subcommands: &[LIST, SHOW, ACCEPT, REJECT, SETS, LOOK],
    run: Run::Group,
};

const PROPOSAL: Word = Word {
    name: "<proposal>",
    value: Value::Text("proposal"),
    many: false,
    required: true,
    about: "The proposal, by the id that hive proposals list prints.",
};

const SHOWN: Word = Word {
    name: "--shown",
    value: Value::Text("diff"),
    many: false,
    required: false,
    about: "The reference of the diff that is meant, for a script: it is not asked.",
};

const JSON: Word = Word {
    name: "--json",
    value: Value::Flag,
    many: false,
    required: false,
    about: "Prints the answer of the daemon as JSON.",
};

/// `hive proposals list`.
const LIST: Command = Command {
    name: "list",
    phase: 2,
    block: "B37",
    kind: Kind::Local,
    about: "The changes that wait for your decision.",
    words: &[
        Word {
            name: "--all",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Those that you decided as well, the latest first.",
        },
        JSON,
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(decide::list),
};

/// `hive proposals show`.
const SHOW: Command = Command {
    name: "show",
    phase: 2,
    block: "B37",
    kind: Kind::Local,
    about: "One of them whole, and what accepting it does.",
    words: &[PROPOSAL, JSON],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(decide::show),
};

/// `hive proposals accept`.
const ACCEPT: Command = Command {
    name: "accept",
    phase: 2,
    block: "B37",
    kind: Kind::Local,
    about: "Shows it, asks once more, and commits the change.",
    words: &[PROPOSAL, SHOWN, JSON],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(decide::accept),
};

/// `hive proposals reject`.
const REJECT: Command = Command {
    name: "reject",
    phase: 2,
    block: "B37",
    kind: Kind::Local,
    about: "Shows it, asks once more, and does not propose it again.",
    words: &[PROPOSAL, SHOWN, JSON],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(decide::reject),
};

/// `hive proposals sets`.
const SETS: Command = Command {
    name: "sets",
    phase: 2,
    block: "B37",
    kind: Kind::Local,
    about: "What each role was given and never used: servers, skills, tools.",
    words: &[JSON],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(sets::command),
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
