//! The words of the command line: one table of the commands, from which the parser, the help, the
//! completions and the check of the docs are all made.
//!
//! Each command is a [`Command`], a constant in the folder of the block that builds it, and one
//! line of [`crate::cli::COMMANDS`] names it. The table says of each command its name, the phase
//! and the block that bring it, its [`Kind`], one line about it, its words and how it runs.
//!
//! - A [`Kind::Shim`] runs before anything is parsed: [`crate::cli::run()`] finds it by its first
//!   word in the table, which is a slice of constants, and gives it the raw words. No parser is
//!   built on its path, so the parser costs a hook nothing ([`engine::BUILT`]).
//! - A [`Run::Passed`] command reads its own words, as the commands of blocks that landed before
//!   this table do. The parser takes its name and passes every later word to it unread. Its
//!   [`Command::words`] say what the help and the completions offer, and its own parser decides.
//!   Where it has [`Command::subcommands`], a word after its name that names one of them leads to
//!   that command, as under a group, and every other word is its own.
//! - A [`Run::Parsed`] command gets a [`Parsed`]: the engine has read every word against the
//!   table, and refused what the table does not hold with [`Wrong`] and the code 2. Where it has
//!   [`Command::subcommands`], the word right after its name leads to one of them in the same way.
//!   One that stands behind its own words is refused.
//!
//! A [`Kind::Look`] command reads through the API, and takes the words of [`LOOK`] beside its
//! own: `--project` and `--json`. A [`Kind::Hidden`] command runs and is listed nowhere (D14).

pub mod complete;
pub mod engine;
pub mod help;

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

use hive_api::contract::cursor::{Cursor, PageToken};
use hive_api::contract::query::Day;

use super::code::Code;
use super::look::{Fault, Look};
use super::out::text::printable;
use super::out::{self, Out, Style};

/// What kind of command an entry is: what it takes, and how it starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A shim that a harness runs: the raw words, before any parser, and the code 0 always.
    Shim,
    /// A mode of the binary, or a command over the files of the home: words of its own only.
    Local,
    /// A look through the API: `--project` and `--json` beside its own words.
    Look,
    /// A command that runs as a [`Kind::Local`] does and is listed nowhere: not in the help, the
    /// short usage, the completions, the suggestions of a near name or the table of the commands
    /// in the docs (D14). `hive selftest` (B25) is the first.
    Hidden,
}

impl Kind {
    /// Whether a command of this kind is listed: in the help, the short usage and the table of
    /// the commands in the docs, and as the near name of a word that names no command. A shim is
    /// not, since a harness runs it and a person never does, nor is a hidden command.
    pub fn listed(self) -> bool {
        !matches!(self, Self::Shim | Self::Hidden)
    }
}

/// The streams of a command.
pub struct Streams<'a> {
    /// The standard input.
    pub input: &'a mut dyn Read,
    /// The standard output.
    pub output: &'a mut dyn Write,
    /// The standard error.
    pub errors: &'a mut dyn Write,
}

/// A shim: the words after its name, the home where there is one, and the streams.
pub type ShimFn = fn(&[&str], Option<&Path>, &mut Streams<'_>) -> ExitCode;

/// A command that reads its own words: the home, the words after its name, and the streams.
pub type PassedFn = fn(&Path, &[&str], &mut Streams<'_>) -> ExitCode;

/// A command whose words the engine read.
pub type ParsedFn = fn(&mut Call<'_, '_>) -> Code;

/// How a command runs.
#[derive(Clone, Copy)]
pub enum Run {
    /// A shim ([`Kind::Shim`]).
    Shim(ShimFn),
    /// A command that reads its own words.
    Passed(PassedFn),
    /// A command whose words the engine read.
    Parsed(ParsedFn),
    /// A command that only groups others, as `hive router`: it runs one of its
    /// [`Command::subcommands`].
    Group,
}

/// What a word takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Value {
    /// Nothing: a flag.
    Flag,
    /// One of these words.
    OneOf(&'static [&'static str]),
    /// Some of these words, split at commas: a word that takes a list, as `--by` and `--state`.
    ListOf(&'static [&'static str]),
    /// Projects, by their paths or their ids, split at commas (`hive_tui::narrow::resolve`).
    Projects,
    /// A run, by its id or its name.
    Run,
    /// A session, by its id, by the last or the first characters of it, or by the name of its run
    /// (`super::look::named`).
    Session,
    /// An id of the thing named, as `agent`.
    Id(&'static str),
    /// A calendar day, `2026-12-06`.
    Day,
    /// A whole number from `least` to `most`.
    Count {
        /// The least.
        least: u32,
        /// The most.
        most: u32,
    },
    /// A cursor of the log.
    Cursor,
    /// The token of the next page.
    Next,
    /// A path of a file or a folder.
    Path,
    /// Any text, by the name that the help shows for it.
    Text(&'static str),
}

impl Value {
    /// The name of its value in a usage line, without the brackets: `n`, `run`, `tier|role`.
    /// [`Value::Flag`] takes none and has none.
    pub fn shown(&self) -> String {
        match self {
            Self::Flag => String::new(),
            Self::OneOf(choices) | Self::ListOf(choices) => choices.join("|"),
            Self::Projects => "a,b".to_owned(),
            Self::Run => "run".to_owned(),
            Self::Session => "session".to_owned(),
            Self::Id(what) | Self::Text(what) => (*what).to_owned(),
            Self::Day => "day".to_owned(),
            Self::Count { .. } => "n".to_owned(),
            Self::Cursor => "cursor".to_owned(),
            Self::Next => "next".to_owned(),
            Self::Path => "path".to_owned(),
        }
    }

    /// What it takes, for a sentence of [`Wrong::BadValue`]: `a whole number from 1 to 1000`.
    pub fn takes(&self) -> String {
        match self {
            Self::Flag => "no value".to_owned(),
            Self::OneOf(choices) => choices_of(choices),
            Self::ListOf(choices) => format!("{}, split at commas", choices_of(choices)),
            Self::Count { least, most } => format!("a whole number from {least} to {most}"),
            Self::Projects => "projects by their paths or ids, split at commas".to_owned(),
            Self::Run => "a run by its id or its name".to_owned(),
            Self::Session => {
                "a session by its id, its last 8 characters or the name of its run".to_owned()
            }
            Self::Id(what @ "agent") => format!("the id of an {what}"),
            Self::Id(what) => format!("the id of a {what}"),
            Self::Day => "a day, as 2026-12-06".to_owned(),
            Self::Cursor => "a cursor of the log".to_owned(),
            Self::Next => "the token of a next page".to_owned(),
            Self::Path => "a path".to_owned(),
            Self::Text(what) => format!("a {what}"),
        }
    }

    /// Whether `value` reads as what it takes. The engine holds a value to it before a look opens,
    /// so a value that does not read ends the command with 2 whether or not a daemon runs: a word
    /// of a closed list, the bounds of a number, and the grammar of a cursor, a day, an id and the
    /// token of a next page, each read as the API reads it. A run, by its id or its name, a session and a
    /// project are held by the command that names them, which can say what they name.
    pub fn reads(&self, value: &str) -> bool {
        match self {
            Self::OneOf(choices) => choices.contains(&value),
            Self::ListOf(choices) => value.split(',').all(|one| choices.contains(&one)),
            Self::Count { least, most } => {
                !value.starts_with('+')
                    && value
                        .parse::<u32>()
                        .is_ok_and(|n| (*least..=*most).contains(&n))
            }
            Self::Cursor => value.parse::<Cursor>().is_ok(),
            Self::Day => value.parse::<Day>().is_ok(),
            Self::Next => value.parse::<PageToken>().is_ok(),
            Self::Id(what) => id_reads(what, value),
            Self::Flag
            | Self::Projects
            | Self::Run
            | Self::Session
            | Self::Path
            | Self::Text(_) => true,
        }
    }
}

/// The choices of a closed list, for a sentence: `"a"`, or `"a", "b" or "c"`.
fn choices_of(choices: &[&str]) -> String {
    match choices.split_last() {
        Some((last, [])) => format!("\"{last}\""),
        Some((last, rest)) => format!("\"{}\" or \"{last}\"", rest.join("\", \"")),
        None => "nothing".to_owned(),
    }
}

/// Whether `value` reads as the id of a `what`, by the grammar of its type. An id of a thing
/// that no type here names is held by the command that names it.
fn id_reads(what: &str, value: &str) -> bool {
    use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};

    match what {
        "session" => value.parse::<SessionId>().is_ok(),
        "run" => value.parse::<RunId>().is_ok(),
        "agent" => value.parse::<AgentId>().is_ok(),
        "node" => value.parse::<NodeId>().is_ok(),
        "project" => value.split(',').all(|one| one.parse::<ProjectId>().is_ok()),
        _ => true,
    }
}

/// One word of a command: a flag or an option, `--json`, or a place, `<run>`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Word {
    /// `--name` for a flag or an option, `<name>` for a place.
    pub name: &'static str,
    /// What it takes.
    pub value: Value,
    /// Whether it may be given more than once, or, for a place, take every word left.
    pub many: bool,
    /// Whether the command needs it.
    pub required: bool,
    /// One line about it, for the help.
    pub about: &'static str,
}

impl Word {
    /// Whether it is a place, `<name>`, and no flag or option.
    pub fn is_place(&self) -> bool {
        self.name.starts_with('<')
    }

    /// Its name without its marks: `json` for `--json`, `run` for `<run>`.
    pub fn bare(&self) -> &'static str {
        self.name
            .trim_start_matches("--")
            .trim_start_matches('<')
            .trim_end_matches('>')
    }
}

/// The words that every [`Kind::Look`] command takes beside its own.
pub const LOOK: &[Word] = &[
    Word {
        name: "--project",
        value: Value::Projects,
        many: false,
        required: false,
        about: "Narrows to these projects, by path or id, a parent with its subtree.",
    },
    Word {
        name: "--json",
        value: Value::Flag,
        many: false,
        required: false,
        about: "Prints the answers of the API as one line of JSON.",
    },
];

/// One command of the table.
#[derive(Clone, Copy)]
pub struct Command {
    /// Its name, the word after `hive`.
    pub name: &'static str,
    /// The phase of the plan that brings it.
    pub phase: u8,
    /// The block that builds it, as `B15`.
    pub block: &'static str,
    /// Its kind.
    pub kind: Kind,
    /// One line about it, for the list of the commands: at most [`ABOUT_MOST`] columns.
    pub about: &'static str,
    /// Its own words, in the order that the help shows them.
    pub words: &'static [Word],
    /// Pairs of its words that clash, as `--json` and `--mermaid`.
    pub clashes: &'static [(&'static str, &'static str)],
    /// The commands under it, as `report` under `router`.
    pub subcommands: &'static [Command],
    /// How it runs.
    pub run: Run,
}

/// The most columns of [`Command::about`], so that the list of the commands fits 80 columns.
pub const ABOUT_MOST: usize = 64;

impl Command {
    /// Every word that it takes: its own, and those of [`LOOK`] for a look.
    pub fn all_words(&self) -> impl Iterator<Item = &'static Word> + '_ {
        let look: &'static [Word] = if self.kind == Kind::Look { LOOK } else { &[] };
        self.words.iter().chain(look)
    }
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "hive {} ({}, phase {})",
            self.name, self.block, self.phase
        )
    }
}

/// The words of a command as the engine read them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Parsed {
    /// The names of the command, as `["router", "report"]`.
    pub path: Vec<&'static str>,
    /// The values given, by the name of their word. A flag that is given has one empty value.
    pub values: BTreeMap<&'static str, Vec<String>>,
}

impl Parsed {
    /// Whether the flag `name` is given.
    pub fn flag(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// The value of `name`, where it is given.
    pub fn one(&self, name: &str) -> Option<&str> {
        self.values
            .get(name)
            .and_then(|values| values.first())
            .map(String::as_str)
    }

    /// Every value of `name`, in the order given.
    pub fn all(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }

    /// Whether `--json` is given.
    pub fn json(&self) -> bool {
        self.flag("--json")
    }
}

/// What the words ask for, once read.
#[derive(Debug)]
pub enum Asked {
    /// A command whose words were read.
    Run(&'static Command, Parsed),
    /// A command that reads its own words, or a shim, and the words after its name, unread.
    Passed(&'static Command, Vec<String>),
    /// The help: of every command where the path is empty, else of the command at the end of the
    /// path, as `[router, report]`.
    Help(Vec<&'static Command>),
    /// The version of the binary.
    Version,
}

/// Why words are wrong. Each says so in one sentence of its own, in which a word that was given is
/// made printable (`out::text::printable`). The code is always 2.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// No command was named.
    NoCommand,
    /// A command that the table does not hold, with the nearest that it does, where one is near.
    UnknownCommand {
        /// What was given.
        given: String,
        /// The nearest name.
        near: Option<&'static str>,
    },
    /// A word that the command does not take, with the nearest that it does, where one is near.
    UnknownWord {
        /// The command, as `hive runs`.
        command: String,
        /// The word.
        word: String,
        /// The nearest word, or the nearest command under a group.
        near: Option<&'static str>,
    },
    /// An option given without its value.
    NoValue {
        /// The command.
        command: String,
        /// The option.
        word: &'static str,
    },
    /// A value that does not read.
    BadValue {
        /// The command.
        command: String,
        /// The word.
        word: &'static str,
        /// The value.
        value: String,
        /// What the word takes, for the person.
        takes: String,
    },
    /// A word that the command needs and that was not given.
    Missing {
        /// The command.
        command: String,
        /// The word.
        word: &'static str,
    },
    /// A word given twice that takes one value.
    Twice {
        /// The command.
        command: String,
        /// The word.
        word: &'static str,
    },
    /// Two words that clash.
    Clash {
        /// The command.
        command: String,
        /// The first word.
        first: &'static str,
        /// The second word.
        second: &'static str,
    },
    /// A word that stands alone, `--version`, given with others.
    Alone {
        /// The word.
        word: &'static str,
    },
    /// Words that do not read for a reason that no other case names.
    Unread {
        /// The command.
        command: String,
    },
}

impl Wrong {
    /// The command whose words are wrong, as `hive runs`, or `hive` where none was named.
    pub fn command(&self) -> &str {
        match self {
            Self::NoCommand | Self::UnknownCommand { .. } | Self::Alone { .. } => "hive",
            Self::UnknownWord { command, .. }
            | Self::NoValue { command, .. }
            | Self::BadValue { command, .. }
            | Self::Missing { command, .. }
            | Self::Twice { command, .. }
            | Self::Clash { command, .. }
            | Self::Unread { command } => command,
        }
    }
}

impl fmt::Display for Wrong {
    /// One sentence, which ends with a full stop, and which the command line writes after the
    /// command, as `hive runs: <sentence>`. A word that the person gave is written as
    /// [`printable`] makes it, inside double quotes, so that it moves no terminal and its ends
    /// show.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCommand => write!(f, "No command was named."),
            Self::UnknownCommand { given, near } => {
                write!(f, "\"{}\" is no command.", printable(given))?;
                near_one(f, *near)
            }
            Self::UnknownWord { word, near, .. } => {
                write!(f, "\"{}\" is no word of this command.", printable(word))?;
                near_one(f, *near)
            }
            Self::NoValue { word, .. } => write!(f, "{word} takes a value, and none was given."),
            Self::BadValue {
                word, value, takes, ..
            } => write!(
                f,
                "{word} takes {takes}, and \"{}\" is none.",
                printable(value)
            ),
            Self::Missing { word, .. } => write!(f, "{word} is needed."),
            Self::Twice { word, .. } => write!(f, "{word} is taken once, and was given twice."),
            Self::Clash { first, second, .. } => {
                write!(f, "{first} and {second} clash: give one of them.")
            }
            Self::Alone { word } => write!(f, "{word} stands alone: no other word goes with it."),
            Self::Unread { .. } => write!(f, "The words do not read."),
        }
    }
}

/// Adds ` Did you mean "<near>"?` where a near name is known.
fn near_one(f: &mut fmt::Formatter<'_>, near: Option<&str>) -> fmt::Result {
    match near {
        Some(near) => write!(f, " Did you mean \"{near}\"?"),
        None => Ok(()),
    }
}

/// What a command that the engine read runs with.
pub struct Call<'a, 'o> {
    /// The home.
    pub home: &'a Path,
    /// Its words.
    pub parsed: &'a Parsed,
    /// The look through the API, opened before the command runs, for a [`Kind::Look`] alone: the
    /// daemon found, its installation read and held to this build, and `--project` resolved
    /// ([`Look`]). A command of another kind has none.
    pub look: Option<&'a Look<'a>>,
    /// The standard output, with its style.
    pub out: &'a mut Out<'o>,
    /// The standard error.
    pub errors: &'a mut dyn Write,
    /// The standard input.
    pub input: &'a mut dyn Read,
}

impl Call<'_, '_> {
    /// The command, as `hive runs`.
    pub fn command(&self) -> String {
        format!("hive {}", self.parsed.path.join(" "))
    }

    /// Prints `raw`, an answer as the daemon gave it, where `--json` is given, else the text that
    /// `text` makes in the style of the output, and gives the code of what was written.
    pub fn show(&mut self, raw: &serde_json::Value, text: impl FnOnce(Style) -> String) -> Code {
        let written = if self.parsed.json() {
            self.out.json(raw)
        } else {
            let text = text(self.out.style);
            self.out.text(&text)
        };
        out::shown(written)
    }

    /// Says `fault` on the standard error, as `hive runs: <sentence>`, and gives its code.
    pub fn fault(&mut self, fault: &Fault) -> Code {
        let _ = writeln!(self.errors, "{}: {}", self.command(), fault.sentence());
        fault.code()
    }
}

/// The command of `name` in `table`, at the top.
pub fn find(table: &'static [Command], name: &str) -> Option<&'static Command> {
    table.iter().find(|command| command.name == name)
}

/// The commands that the first of `words` name: a command of `table`, then for each group, and
/// for each other command that has commands under it, the command under it that the next word
/// names. Empty where the first word names no command.
pub fn path_of(table: &'static [Command], words: &[&str]) -> Vec<&'static Command> {
    let mut path: Vec<&'static Command> = Vec::new();
    let mut under = table;
    for word in words {
        let Some(command) = find(under, word) else {
            break;
        };
        path.push(command);
        if matches!(command.run, Run::Shim(_)) {
            break;
        }
        under = command.subcommands;
    }
    path
}

/// A path as a person reads it: `hive router report`, or `hive` for none.
pub fn shown(path: &[&Command]) -> String {
    let mut text = String::from("hive");
    for command in path {
        text.push(' ');
        text.push_str(command.name);
    }
    text
}

/// The short usage, for `hive` alone and for wrong words: the commands that are listed, by name,
/// on lines of at most 80 columns, made from the table.
pub fn usage(table: &[Command]) -> String {
    let mut text = String::from("usage: hive <command> [<words>]\ncommands:");
    let mut line = String::new();
    for command in table.iter().filter(|command| command.kind.listed()) {
        if line.len() + command.name.len() + 1 > 70 {
            text.push_str(&line);
            text.push_str("\n ");
            line.clear();
        }
        line.push(' ');
        line.push_str(command.name);
    }
    text.push_str(&line);
    text.push_str("\nhive help <command> says more.\n");
    text
}
