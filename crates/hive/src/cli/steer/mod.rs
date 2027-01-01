//! `hive steer`: the person's actions of the cockpit on the command line (B38,
//! `docs/concepts/cockpit.md`, Panels).
//!
//! Every action but the turn of the setting is a command of the API with the person as its actor, as it
//! is in the terminal UI and in the browser. `hive steer` groups them:
//!
//! - `hive steer on` and `hive steer off`: turn the setting steer of the installation, without which
//!   nothing goes from Hive into a session. They are no command of the API, so no page turns it
//!   ([`switch`]).
//! - `hive steer launch [<folder>]`: starts a session of Claude Code in a folder of a project, with the
//!   person's brief, `sessions.launch`. It says what the session would run on, lists what its folder and its
//!   profile bring into it, and asks once more, unless `--yes` gives the answer ([`launch`]). After the yes it
//!   says whether the session started, and what it runs on where a budget lowered that ([`started`]).
//! - `hive steer prompt <session> <text>`: gives a live session that Hive launched its next prompt,
//!   `sessions.prompt` ([`launch::prompt`]).
//! - `hive steer stop <session>`: stops a live session that Hive launched, `sessions.stop`. A stop
//!   cannot be undone, so the command asks once more, on the standard error, and reads the answer
//!   from the standard input, unless `--yes` gives it ([`session`]). With `--all` it stops every
//!   session that Hive launched and that may run ([`all`]).
//! - `hive steer pause <session>`: interrupts the turn of a live session that Hive launched, which
//!   then waits for its next prompt, `sessions.interrupt`. A pause is undone by the next prompt,
//!   so it asks nothing.
//! - `hive steer over [<session>]`: the person says that a session is over of which Hive knows no process, which it
//!   asks at a terminal alone. Without a session it lists those of which that can be said ([`over`]).
//! - `hive steer budget`: lists the caps that the person set on what a run, a project or an account may spend, with what is
//!   left, and sets, changes and takes one away, `budgets.set` ([`budget`]).
//! - `hive steer rules`: shows the standing rules that the definition files declare, and with
//!   `--confirm` confirms them as a whole, `inbox.rules.declared` and `inbox.rules.confirm` ([`rules`]).
//!
//! A session is named as for every command, and a short id also names one that has not started yet
//! ([`session::session_of`]).
//!
//! The answers of the inbox are `hive answer` (B33), a rotation `hive rotate` (B35) and the
//! proposals `hive proposals` (B37): each is the command of the block that builds what it does.

pub mod all;
pub(super) mod brought;
pub mod budget;
pub mod launch;
pub mod over;
pub mod rules;
pub mod session;
pub mod started;
pub mod switch;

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
    about: "Turns steer on or off, runs sessions and caps what they spend.",
    words: &[],
    clashes: &[],
    subcommands: &[
        ON,
        OFF,
        LAUNCH,
        PROMPT,
        STOP,
        PAUSE,
        OVER,
        budget::BUDGET,
        RULES,
    ],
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

/// The word that names the session, or `--all` in its place.
pub const ONE: Word = Word {
    required: false,
    ..SESSION
};

/// The word that stops every session that Hive launched.
pub const ALL: Word = Word {
    name: "--all",
    value: Value::Flag,
    many: false,
    required: false,
    about: "Every session that Hive launched and that may run, one that is being launched too.",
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

/// A word that the turn off takes and does not need: it let the turn go beside sessions that Hive launched and that have
/// no end, before the turn went out first. A script that gives it is not to fail at the brake.
pub const LEAVES: Word = Word {
    name: "--yes",
    value: Value::Flag,
    many: false,
    required: false,
    about: "Changes nothing: off asks no question. Taken for scripts that give it.",
};

/// `hive steer on`.
pub const ON: Command = Command {
    name: "on",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Lets your answers in Hive reach the sessions that it launched.",
    words: &[JSON],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(switch::on),
};

/// `hive steer off`.
pub const OFF: Command = Command {
    name: "off",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Turns steer off: nothing goes from Hive into a session.",
    words: &[LEAVES, JSON],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(switch::off),
};

/// `hive steer launch [<folder>]`.
pub const LAUNCH: Command = Command {
    name: "launch",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Starts a session of Claude Code in a folder of a project.",
    words: &[
        Word {
            name: "<folder>",
            value: Value::Path,
            many: false,
            required: false,
            about: "The folder that it works in, one of a project. Left out: this folder.",
        },
        Word {
            name: "--brief",
            value: Value::Text("text"),
            many: false,
            required: false,
            about: "What it is to do: its first prompt.",
        },
        Word {
            name: "--brief-file",
            value: Value::Path,
            many: false,
            required: false,
            about: "The file that holds the brief, in the place of --brief.",
        },
        Word {
            name: "--tier",
            value: Value::OneOf(launch::TIERS),
            many: false,
            required: false,
            about: "The tier that it runs on. Left out: the one that your router file gives.",
        },
        Word {
            name: "--yes",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Launches without asking once more, but for a yes to what the folder brings or to lost events of the log.",
        },
        JSON,
    ],
    clashes: &[("--brief", "--brief-file")],
    subcommands: &[],
    run: Run::Parsed(launch::run),
};

/// `hive steer prompt <session> <text>`.
pub const PROMPT: Command = Command {
    name: "prompt",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Gives a session that Hive launched its next prompt.",
    words: &[
        SESSION,
        Word {
            name: "<text>",
            value: Value::Text("text"),
            many: false,
            required: true,
            about: "The prompt, in quotes.",
        },
        JSON,
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(launch::run_prompt),
};

/// `hive steer stop <session>`.
pub const STOP: Command = Command {
    name: "stop",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Stops a session that Hive launched; it cannot be undone.",
    words: &[ONE, ALL, YES, JSON],
    clashes: &[("<session>", "--all"), ("--all", "--json")],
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

/// `hive steer over [<session>]`.
pub const OVER: Command = Command {
    name: "over",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Says that a session is over of which Hive knows no process.",
    words: &[
        Word {
            about: "The session, named as for hive steer stop. Left out: lists those that you can say it of.",
            ..ONE
        },
        Word {
            about: "Prints the answer of the daemon as JSON.",
            ..JSON
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(over::run),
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

/// What the command says where no word says what to stop.
pub const NO_SESSION: &str =
    "Name the session to stop, or stop every one that Hive launched with --all.";

/// `hive steer stop`.
fn stop(call: &mut Call<'_, '_>) -> Code {
    if call.parsed.flag(ALL.name) {
        return all::run(call);
    }
    if call.parsed.one(ONE.name).is_none() {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {NO_SESSION}");
        return Code::Words;
    }
    session::run(call, Action::Stop)
}

/// `hive steer pause`.
fn pause(call: &mut Call<'_, '_>) -> Code {
    session::run(call, Action::Pause)
}
