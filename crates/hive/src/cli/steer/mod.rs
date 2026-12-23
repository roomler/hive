//! `hive steer`: the person's actions of the cockpit on the command line (B38,
//! `docs/concepts/cockpit.md`, Panels).
//!
//! Every action is a command of the API with the person as its actor, as it is in the terminal UI
//! and in the browser: the command line has no path of its own. `hive steer` groups them:
//!
//! - `hive steer stop <session>`: stops a live session that Hive launched, `sessions.stop`. A stop
//!   cannot be undone, so the command asks once more, on the standard error, and reads the answer
//!   from the standard input, unless `--yes` gives it ([`session`]).
//! - `hive steer pause <session>`: interrupts the turn of a live session that Hive launched, which
//!   then waits for its next prompt, `sessions.interrupt`. A pause is undone by the next prompt,
//!   so it asks nothing.
//! - `hive steer rules`: shows the standing rules that the definition files declare, and with
//!   `--confirm` confirms them as a whole, `inbox.rules.declared` and `inbox.rules.confirm` ([`rules`]).
//!
//! The answers of the inbox are `hive answer` (B33), a rotation `hive rotate` (B35) and the
//! proposals `hive proposals` (B37): each is the command of the block that builds what it does.

pub mod rules;
pub mod session;

#[cfg(test)]
mod tests;

use session::Action;

use crate::cli::code::Code;
use crate::cli::words::{Call, Command, Kind, Run, Value, Word};

/// The command, which groups the actions.
pub const COMMAND: Command = Command {
    name: "steer",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Stops or pauses a session, and confirms the standing rules.",
    words: &[],
    clashes: &[],
    subcommands: &[STOP, PAUSE, RULES],
    run: Run::Group,
};

/// The word that names the session.
pub const SESSION: Word = Word {
    name: "<session>",
    value: Value::Session,
    many: false,
    required: true,
    about: "The session, by its id, its last 8 characters or the name of its run.",
};

/// The word that prints the answer that took the command as JSON: the fields that this build reads
/// of it, and none that a later revision added.
pub const JSON: Word = Word {
    name: "--json",
    value: Value::Flag,
    many: false,
    required: false,
    about: "Prints the command, its event and its cursor as JSON.",
};

/// The word that gives the answer to the question that a stop asks once more.
pub const YES: Word = Word {
    name: "--yes",
    value: Value::Flag,
    many: false,
    required: false,
    about: "Stops without asking once more.",
};

/// `hive steer stop <session>`.
pub const STOP: Command = Command {
    name: "stop",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Stops a session that Hive launched; it cannot be undone.",
    words: &[SESSION, YES, JSON],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(stop),
};

/// `hive steer pause <session>`.
pub const PAUSE: Command = Command {
    name: "pause",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Interrupts the turn of a session, which waits for a prompt.",
    words: &[SESSION, JSON],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(pause),
};

/// `hive steer rules`.
pub const RULES: Command = Command {
    name: "rules",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "The standing rules that your files declare, to confirm them.",
    words: &[
        Word {
            name: "--confirm",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Shows them, asks once more, and confirms them as a whole.",
        },
        Word {
            name: "--hash",
            value: Value::Text("hash"),
            many: false,
            required: false,
            about: "Confirms the rules of this hash without asking, for a script. It goes with --seen.",
        },
        Word {
            name: "--seen",
            value: Value::Text("event"),
            many: false,
            required: false,
            about: "The confirmation that stood last as you read the rules: its event, or none.",
        },
        JSON,
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(rules::run),
};

/// `hive steer stop`.
fn stop(call: &mut Call<'_, '_>) -> Code {
    session::run(call, Action::Stop)
}

/// `hive steer pause`.
fn pause(call: &mut Call<'_, '_>) -> Code {
    session::run(call, Action::Pause)
}
