//! The engine that reads words against the table.
//!
//! The engine is `clap` (D1 of the design), built from the table by [`parser`] and by nothing
//! else, with the builder of clap and no derive: one `clap::Command` for each [`Command`], one
//! `clap::Arg` for each [`Word`], the values of a closed list as its possible values, `required`
//! as clap's, and each pair of [`Command::clashes`] as a conflict. This module is the one place of
//! the crate that names a type of clap, so the engine can be changed in one file.
//!
//! clap's own sentences are never printed, and its help is never shown. An error of clap is turned
//! into a [`Wrong`] by its kind and its context, so every sentence is the command line's own, says
//! a word that the person gave only as printable text, and is in British spelling. The help is
//! made by [`super::help`] from the table. clap is built without its feature of colour, and reads
//! no variable of the environment.
//!
//! Some words are read before any parser is built, since no table decides them: `--help`, `-h`
//! and `help` with the names of a command, and `--version` alone. Each stands first: `-h runs`
//! reads as `help runs`, and a word after `--version` is wrong (`Wrong::Alone`). The words of a [`Run::Passed`]
//! command, and of a shim, are passed on unread: the parser never sees them, so `--` and every
//! word after the name reach the command as they were given, but for a first word that names a
//! command under it, which leads to that command.
//!
//! The parser is built only here, and only for words that name no shim: [`BUILT`] counts each
//! build, and `a_shim_runs_before_any_parser_is_built` holds that a hook builds none.

use std::cell::Cell;
use std::ffi::OsStr;

use clap::builder::{PossibleValue, TypedValueParser};
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::parser::ValueSource;
use clap::{Arg, ArgAction, ArgMatches};

use super::complete::Shell;
use super::{Asked, Command, Kind, Parsed, Run, Value, Word, Wrong, find, path_of, shown};

thread_local! {
    /// How many parsers this thread built: a test reads it.
    pub static BUILT: Cell<u32> = const { Cell::new(0) };
}

/// The words that ask for the help, after a command or alone.
pub const HELP: [&str; 2] = ["--help", "-h"];

/// The word that asks for the version of the binary.
pub const VERSION: &str = "--version";

/// The id of the word of help that every command takes, which no word of the table has: theirs
/// start with `--` or `<`.
const HELP_ID: &str = "help";

/// Reads `words`, the words after `hive`, against `table`.
pub fn read(table: &'static [Command], words: &[&str]) -> Result<Asked, Wrong> {
    let Some((first, rest)) = words.split_first() else {
        return Err(Wrong::NoCommand);
    };
    // The help and the version stand alone: `-h <command>` reads as `help <command>`, and any other
    // word after them is wrong.
    if *first == VERSION {
        return match rest.first() {
            None => Ok(Asked::Version),
            Some(_) => Err(Wrong::Alone { word: VERSION }),
        };
    }
    if HELP.contains(first) || *first == "help" {
        let path = path_of(table, rest);
        if path.len() == rest.len() {
            return Ok(Asked::Help(path));
        }
        // A word past the names of a command: the parser says what is wrong with it, and words
        // that read ask for the help of the command that they name.
        return parse(table, rest).map(|_| Asked::Help(path));
    }
    let path = path_of(table, words);
    if let Some(command) = path.last()
        && matches!(command.run, Run::Passed(_) | Run::Shim(_))
    {
        let rest = &words[path.len()..];
        if matches!(rest, [one] if HELP.contains(one)) {
            return Ok(Asked::Help(path));
        }
        return Ok(Asked::Passed(
            command,
            rest.iter().map(|word| (*word).to_owned()).collect(),
        ));
    }
    parse(table, words)
}

/// Reads `words` with the parser of `table`.
fn parse(table: &'static [Command], words: &[&str]) -> Result<Asked, Wrong> {
    let path = path_of(table, words);
    match parser(table).try_get_matches_from(std::iter::once("hive").chain(words.iter().copied())) {
        Ok(matches) => asked(table, &matches),
        Err(error) => wrong(table, &path, &error),
    }
}

/// The parser of `table`: one subcommand for each command, a shim and a command that reads its
/// own words among them, so that the completions offer every name and every declared word. A
/// hidden command ([`Kind::Hidden`]) is read as any other, and hidden from clap.
pub fn parser(table: &'static [Command]) -> clap::Command {
    parser_of(table.iter())
}

/// The parser of `commands`, built and counted in [`BUILT`].
fn parser_of(commands: impl Iterator<Item = &'static Command>) -> clap::Command {
    BUILT.with(|built| built.set(built.get() + 1));
    clap::Command::new("hive")
        .bin_name("hive")
        .disable_help_flag(true)
        .disable_help_subcommand(true)
        .disable_version_flag(true)
        .subcommand_required(true)
        .subcommands(commands.map(command_of))
}

/// The script of completions of `shell` for `table`, as `clap_complete` writes it from the
/// parser of every command of the table that is listed ([`Kind::listed`]): neither a hidden
/// command nor a shim, which a harness runs and a person never does, and which clap_complete
/// would offer.
pub fn script(table: &'static [Command], shell: Shell) -> String {
    use clap_complete::aot::{Bash, Fish, PowerShell, Zsh, generate};

    let mut parser = parser_of(table.iter().filter(|command| command.kind.listed()));
    let mut bytes = Vec::new();
    match shell {
        Shell::Bash => generate(Bash, &mut parser, "hive", &mut bytes),
        Shell::Zsh => generate(Zsh, &mut parser, "hive", &mut bytes),
        Shell::Fish => generate(Fish, &mut parser, "hive", &mut bytes),
        Shell::PowerShell => generate(PowerShell, &mut parser, "hive", &mut bytes),
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The subcommand of one command.
fn command_of(command: &'static Command) -> clap::Command {
    let mut built = clap::Command::new(command.name)
        .about(command.about)
        .hide(command.kind == Kind::Hidden)
        .disable_help_flag(true)
        .disable_help_subcommand(true)
        .disable_version_flag(true)
        .arg(
            Arg::new(HELP_ID)
                .long("help")
                .short('h')
                .action(ArgAction::Help)
                .help("Shows the help of the command."),
        )
        .args(command.all_words().map(arg_of));
    for (first, second) in command.clashes {
        built = built.mut_arg(*first, |arg| arg.conflicts_with(*second));
    }
    if matches!(command.run, Run::Group) {
        built = built.subcommand_required(true);
    }
    if matches!(command.run, Run::Parsed(_)) && !command.subcommands.is_empty() {
        built = built.args_conflicts_with_subcommands(true);
    }
    if matches!(command.run, Run::Group | Run::Parsed(_) | Run::Passed(_)) {
        built = built.subcommands(command.subcommands.iter().map(command_of));
    }
    built
}

/// The argument of one word.
fn arg_of(word: &'static Word) -> Arg {
    let arg = Arg::new(word.name).help(word.about).required(word.required);
    if word.is_place() {
        let arg = arg.value_name(word.bare()).value_parser(Holds(word));
        return if word.many {
            arg.action(ArgAction::Append).num_args(1..)
        } else {
            arg.action(ArgAction::Set)
        };
    }
    let arg = arg.long(word.bare());
    match (word.value, word.many) {
        (Value::Flag, false) => arg.action(ArgAction::SetTrue),
        (Value::Flag, true) => arg.action(ArgAction::Count),
        (value, many) => arg
            .value_name(value_name(word, value))
            .value_parser(Holds(word))
            .num_args(1)
            .action(if many {
                ArgAction::Append
            } else {
                ArgAction::Set
            }),
    }
}

/// The name of the value of an option, as a shell's completions show it: that of
/// [`Value::shown`], but the word's own name for a closed list, whose values the completions
/// offer one by one.
fn value_name(word: &'static Word, value: Value) -> &'static str {
    match value {
        Value::Flag | Value::OneOf(_) | Value::ListOf(_) => word.bare(),
        Value::Projects => "a,b",
        Value::Run => "run",
        Value::Session => "session",
        Value::Id(what) | Value::Text(what) => what,
        Value::Day => "day",
        Value::Count { .. } => "n",
        Value::Cursor => "cursor",
        Value::Next => "next",
        Value::Path => "path",
    }
}

/// The parser of the value of one word: it holds the value to [`Value::reads`], keeps it as the
/// text given, and names the values of a closed list for the completions.
#[derive(Clone)]
struct Holds(&'static Word);

impl TypedValueParser for Holds {
    type Value = String;

    fn parse_ref(
        &self,
        command: &clap::Command,
        _arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<String, clap::Error> {
        let text = value.to_string_lossy().into_owned();
        if self.0.value.reads(&text) {
            return Ok(text);
        }
        let mut error = clap::Error::new(ErrorKind::InvalidValue).with_cmd(command);
        error.insert(
            ContextKind::InvalidArg,
            ContextValue::String(self.0.name.to_owned()),
        );
        error.insert(ContextKind::InvalidValue, ContextValue::String(text));
        Err(error)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        match self.0.value {
            Value::OneOf(choices) | Value::ListOf(choices) => {
                Some(Box::new(choices.iter().map(PossibleValue::new)))
            }
            _ => None,
        }
    }
}

/// What words that read ask for: the command at the end of their subcommands, with its words.
fn asked(table: &'static [Command], matches: &ArgMatches) -> Result<Asked, Wrong> {
    let mut under = table;
    let mut matches = matches;
    let mut path = Vec::new();
    while let Some((name, below)) = matches.subcommand() {
        let command = find(under, name).ok_or_else(|| Wrong::Unread {
            command: shown(&path),
        })?;
        path.push(command);
        under = command.subcommands;
        matches = below;
    }
    let command = *path.last().ok_or(Wrong::NoCommand)?;
    let mut parsed = Parsed {
        path: path.iter().map(|command| command.name).collect(),
        ..Parsed::default()
    };
    for word in command.all_words() {
        if matches.value_source(word.name) != Some(ValueSource::CommandLine) {
            continue;
        }
        let values = match (word.value, word.many) {
            (Value::Flag, false) => vec![String::new()],
            (Value::Flag, true) => vec![String::new(); usize::from(matches.get_count(word.name))],
            _ => matches
                .get_many::<String>(word.name)
                .map(|values| values.cloned().collect())
                .unwrap_or_default(),
        };
        parsed.values.insert(word.name, values);
    }
    Ok(Asked::Run(command, parsed))
}

/// The [`Wrong`] of an error of clap, by its kind and its context, for the command of `path`; or
/// the help or the version where the error is clap's way of asking for them.
fn wrong(
    table: &'static [Command],
    path: &[&'static Command],
    error: &clap::Error,
) -> Result<Asked, Wrong> {
    let command = shown(path);
    let leaf = path.last();
    let text = |kind| match error.get(kind) {
        Some(ContextValue::String(text)) => Some(text.as_str()),
        Some(ContextValue::Strings(texts)) => texts.first().map(String::as_str),
        _ => None,
    };
    let word = |kind| leaf.and_then(|leaf| word_of(leaf, text(kind)?));
    let unread = || Wrong::Unread {
        command: command.clone(),
    };
    Err(match error.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            return Ok(Asked::Help(path.to_vec()));
        }
        ErrorKind::DisplayVersion => return Ok(Asked::Version),
        ErrorKind::InvalidSubcommand => {
            let given = text(ContextKind::InvalidSubcommand).unwrap_or_default();
            let under = leaf.map_or(table, |leaf| leaf.subcommands);
            let near = text(ContextKind::SuggestedSubcommand)
                .and_then(|near| find(under, near))
                .filter(|near| near.kind.listed())
                .map(|near| near.name);
            if path.is_empty() {
                Wrong::UnknownCommand {
                    given: given.to_owned(),
                    near,
                }
            } else {
                Wrong::UnknownWord {
                    command,
                    word: given.to_owned(),
                    near,
                }
            }
        }
        ErrorKind::UnknownArgument => Wrong::UnknownWord {
            word: text(ContextKind::InvalidArg).unwrap_or_default().to_owned(),
            near: word(ContextKind::SuggestedArg).map(|word| word.name),
            command,
        },
        // A flag given a value is named in its sentence: `--json takes no value`.
        ErrorKind::TooManyValues => match word(ContextKind::InvalidArg) {
            Some(flag) if flag.value == Value::Flag => Wrong::BadValue {
                command,
                word: flag.name,
                value: text(ContextKind::InvalidValue)
                    .unwrap_or_default()
                    .to_owned(),
                takes: flag.value.takes(),
            },
            _ => Wrong::UnknownWord {
                word: text(ContextKind::InvalidValue)
                    .unwrap_or_default()
                    .to_owned(),
                near: None,
                command,
            },
        },
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            let Some(word) = word(ContextKind::InvalidArg) else {
                return Err(unread());
            };
            match text(ContextKind::InvalidValue) {
                None | Some("") => Wrong::NoValue {
                    command,
                    word: word.name,
                },
                Some(value) => Wrong::BadValue {
                    command,
                    word: word.name,
                    value: value.to_owned(),
                    takes: word.value.takes(),
                },
            }
        }
        ErrorKind::NoEquals | ErrorKind::TooFewValues | ErrorKind::WrongNumberOfValues => {
            match word(ContextKind::InvalidArg) {
                Some(word) => Wrong::NoValue {
                    command,
                    word: word.name,
                },
                None => unread(),
            }
        }
        ErrorKind::ArgumentConflict => {
            match (word(ContextKind::InvalidArg), word(ContextKind::PriorArg)) {
                (Some(later), Some(prior)) if later.name == prior.name => Wrong::Twice {
                    command,
                    word: later.name,
                },
                (Some(later), Some(prior)) => {
                    // The two are said in the order of the table's pair.
                    let clashes = leaf.map_or(&[][..], |leaf| leaf.clashes);
                    let (first, second) = clashes
                        .iter()
                        .copied()
                        .find(|pair| *pair == (prior.name, later.name))
                        .or_else(|| {
                            clashes
                                .iter()
                                .copied()
                                .find(|pair| *pair == (later.name, prior.name))
                        })
                        .unwrap_or((prior.name, later.name));
                    Wrong::Clash {
                        command,
                        first,
                        second,
                    }
                }
                _ => unread(),
            }
        }
        ErrorKind::MissingRequiredArgument => match word(ContextKind::InvalidArg) {
            Some(word) => Wrong::Missing {
                command,
                word: word.name,
            },
            None => unread(),
        },
        ErrorKind::MissingSubcommand => {
            if path.is_empty() {
                Wrong::NoCommand
            } else {
                Wrong::Missing {
                    command,
                    word: "<command>",
                }
            }
        }
        _ => unread(),
    })
}

/// The word of `command` that clap names by `shown`: its name, as the parser of a value names it,
/// or clap's own form of it, `--limit <n>`, `--limit=<n>`, `<run>`, `[run]` or `<run>...`.
fn word_of(command: &'static Command, shown: &str) -> Option<&'static Word> {
    let shown = shown.trim_end_matches("...");
    let name = if shown.starts_with("--") {
        shown.split([' ', '=']).next().unwrap_or(shown)
    } else {
        shown
            .trim_start_matches(['<', '['])
            .split(['>', ']'])
            .next()
            .unwrap_or(shown)
    };
    command
        .all_words()
        .find(|word| word.name == name || (word.is_place() && word.bare() == name))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::cli::COMMANDS;
    use crate::cli::out::text::moves;

    /// The words of `line`, split at spaces.
    fn read_line(line: &str) -> Result<Asked, Wrong> {
        let words: Vec<&str> = line.split(' ').filter(|word| !word.is_empty()).collect();
        read(COMMANDS, &words)
    }

    /// The words that `line` asks a command with, by name.
    fn ran(line: &str) -> (&'static str, Vec<(&'static str, Vec<String>)>) {
        match read_line(line) {
            Ok(Asked::Run(command, parsed)) => (command.name, parsed.values.into_iter().collect()),
            other => panic!("hive {line}: {other:?}"),
        }
    }

    /// The text of a file of the repository, by its path from the root.
    fn file(path: &str) -> String {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        std::fs::read_to_string(root.join(path)).unwrap_or_else(|why| panic!("{path}: {why}"))
    }

    #[test]
    fn clap_has_no_colour_and_reads_no_environment() {
        let workspace = file("Cargo.toml");
        let line = workspace
            .lines()
            .find(|line| line.starts_with("clap ="))
            .expect("the Cargo workspace names clap");
        assert!(line.contains("default-features = false"), "{line}");
        let features = line
            .split_once("features = [")
            .and_then(|(_, rest)| rest.split_once(']'))
            .map(|(features, _)| features)
            .expect("the line names its features");
        let features: Vec<&str> = features
            .split(',')
            .map(|feature| feature.trim().trim_matches('"'))
            .collect();
        assert_eq!(
            features,
            ["std", "help", "usage", "error-context", "suggestions"],
            "clap takes these features and no other: no colour, no reading of the environment"
        );
        let own = file("crates/hive/Cargo.toml");
        let lines: Vec<&str> = own
            .lines()
            .filter(|line| line.starts_with("clap"))
            .collect();
        assert!(
            lines.iter().all(|line| line.ends_with(".workspace = true")),
            "the crate adds no feature to the line of the Cargo workspace: {lines:?}"
        );
    }

    #[test]
    fn only_the_engine_names_clap() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut folders = vec![src.clone()];
        let mut named = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).expect("a folder of the sources") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|ending| ending == "rs")
                    && !path.ends_with("cli/words/engine.rs")
                {
                    let text = std::fs::read_to_string(&path).expect("a source");
                    if text.contains("clap::")
                        || text.contains("clap_complete::")
                        || text.contains("use clap")
                    {
                        named.push(
                            path.strip_prefix(&src)
                                .unwrap_or(&path)
                                .display()
                                .to_string(),
                        );
                    }
                }
            }
        }
        assert_eq!(
            named,
            Vec::<String>::new(),
            "only words/engine.rs names a type of clap"
        );
    }

    #[test]
    fn the_parser_of_the_table_holds_together() {
        // clap checks a command that it builds, in a debug build: two words of one name, a place
        // that is not needed before one that is, a clash with a word that the command lacks.
        parser(COMMANDS).debug_assert();
    }

    #[test]
    fn words_that_read_give_their_values_by_name() {
        assert_eq!(ran("status"), ("status", vec![]));
        assert_eq!(
            ran("runs --live --limit 5 --json"),
            (
                "runs",
                vec![
                    ("--json", vec![String::new()]),
                    ("--limit", vec!["5".to_owned()]),
                    ("--live", vec![String::new()]),
                ]
            )
        );
        assert_eq!(
            ran("tree --mermaid -- --odd-name"),
            (
                "tree",
                vec![
                    ("--mermaid", vec![String::new()]),
                    ("<run>", vec!["--odd-name".to_owned()]),
                ]
            ),
            "a place may start with a dash after --"
        );
        assert_eq!(
            ran("cost --by=tier,day --project media,books"),
            (
                "cost",
                vec![
                    ("--by", vec!["tier,day".to_owned()]),
                    ("--project", vec!["media,books".to_owned()]),
                ]
            ),
            "a closed list split at commas is kept as given, and --name=value reads"
        );
        assert_eq!(
            ran("completions bash"),
            ("completions", vec![("<shell>", vec!["bash".to_owned()])])
        );
    }

    #[test]
    fn the_help_and_the_version_are_asked_by_their_words() {
        let help_of = |line: &str| match read_line(line) {
            Ok(Asked::Help(path)) => path.iter().map(|command| command.name).collect::<Vec<_>>(),
            other => panic!("hive {line}: {other:?}"),
        };
        for line in ["--help", "-h", "help"] {
            assert_eq!(help_of(line), Vec::<&str>::new(), "hive {line}");
        }
        for (line, name) in [
            ("help status", "status"),
            ("--help status", "status"),
            ("-h runs", "runs"),
            ("-h runs --live", "runs"),
            ("status --help", "status"),
            ("status -h", "status"),
            ("runs --live --help", "runs"),
            ("help runs --live", "runs"),
            ("help daemon", "daemon"),
            ("daemon --help", "daemon"),
            ("completions --help", "completions"),
        ] {
            assert_eq!(help_of(line), [name], "hive {line}");
        }
        assert!(matches!(read_line("--version"), Ok(Asked::Version)));
        assert!(
            matches!(read_line("help nosuch"), Err(Wrong::UnknownCommand { .. })),
            "the help of a command that is not there is wrong words"
        );
    }

    #[test]
    fn the_help_and_the_version_stand_alone() {
        for (line, wrong) in [
            ("--version garbage", Wrong::Alone { word: "--version" }),
            ("--version runs", Wrong::Alone { word: "--version" }),
            (
                "--help garbage",
                Wrong::UnknownCommand {
                    given: "garbage".to_owned(),
                    near: None,
                },
            ),
            (
                "-h runs --lve",
                Wrong::UnknownWord {
                    command: "hive runs".to_owned(),
                    word: "--lve".to_owned(),
                    near: Some("--live"),
                },
            ),
        ] {
            assert_eq!(read_line(line).map(|_| ()), Err(wrong), "hive {line}");
        }
        assert_eq!(
            Wrong::Alone { word: "--version" }.to_string(),
            "--version stands alone: no other word goes with it."
        );
    }

    #[test]
    fn a_command_that_reads_its_own_words_gets_them_unread() {
        match read_line("daemon --until-stdin-ends -- x --help") {
            Ok(Asked::Passed(command, rest)) => {
                assert_eq!(command.name, "daemon");
                assert_eq!(rest, ["--until-stdin-ends", "--", "x", "--help"]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_wrong_word_has_its_case() {
        let cases: &[(&str, Wrong)] = &[
            ("", Wrong::NoCommand),
            (
                "runz",
                Wrong::UnknownCommand {
                    given: "runz".to_owned(),
                    near: Some("runs"),
                },
            ),
            (
                "zzzz",
                Wrong::UnknownCommand {
                    given: "zzzz".to_owned(),
                    near: None,
                },
            ),
            (
                "runs --lve",
                Wrong::UnknownWord {
                    command: "hive runs".to_owned(),
                    word: "--lve".to_owned(),
                    near: Some("--live"),
                },
            ),
            (
                "tree one two",
                Wrong::UnknownWord {
                    command: "hive tree".to_owned(),
                    word: "two".to_owned(),
                    near: None,
                },
            ),
            (
                "runs --limit",
                Wrong::NoValue {
                    command: "hive runs".to_owned(),
                    word: "--limit",
                },
            ),
            (
                "runs --limit=",
                Wrong::NoValue {
                    command: "hive runs".to_owned(),
                    word: "--limit",
                },
            ),
            (
                "runs --limit 0",
                Wrong::BadValue {
                    command: "hive runs".to_owned(),
                    word: "--limit",
                    value: "0".to_owned(),
                    takes: "a whole number from 1 to 1000".to_owned(),
                },
            ),
            (
                "completions tcsh",
                Wrong::BadValue {
                    command: "hive completions".to_owned(),
                    word: "<shell>",
                    value: "tcsh".to_owned(),
                    takes: "\"bash\", \"zsh\", \"fish\" or \"powershell\"".to_owned(),
                },
            ),
            (
                "completions bash,zsh",
                Wrong::BadValue {
                    command: "hive completions".to_owned(),
                    word: "<shell>",
                    value: "bash,zsh".to_owned(),
                    takes: "\"bash\", \"zsh\", \"fish\" or \"powershell\"".to_owned(),
                },
            ),
            (
                "cost --by tier,nosuch",
                Wrong::BadValue {
                    command: "hive cost".to_owned(),
                    word: "--by",
                    value: "tier,nosuch".to_owned(),
                    takes: "\"project\", \"run\", \"agent\", \"session\", \"tier\", \"role\", \
                            \"account\", \"node\", \"model\", \"harness\" or \"day\", split at commas"
                        .to_owned(),
                },
            ),
            (
                "completions",
                Wrong::Missing {
                    command: "hive completions".to_owned(),
                    word: "<shell>",
                },
            ),
            (
                "runs --limit 1 --limit 2",
                Wrong::Twice {
                    command: "hive runs".to_owned(),
                    word: "--limit",
                },
            ),
            (
                "runs --json=1",
                Wrong::BadValue {
                    command: "hive runs".to_owned(),
                    word: "--json",
                    value: "1".to_owned(),
                    takes: "no value".to_owned(),
                },
            ),
            (
                "runs --json --json",
                Wrong::Twice {
                    command: "hive runs".to_owned(),
                    word: "--json",
                },
            ),
            (
                "runs --ended --live",
                Wrong::Clash {
                    command: "hive runs".to_owned(),
                    first: "--live",
                    second: "--ended",
                },
            ),
            (
                "tree --json --mermaid",
                Wrong::Clash {
                    command: "hive tree".to_owned(),
                    first: "--mermaid",
                    second: "--json",
                },
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(
                read_line(line).map(|_| ()),
                Err(expected.clone()),
                "hive {line}"
            );
        }
    }

    #[test]
    fn a_wrong_word_ends_with_2_and_names_the_word_printable() {
        // Words with an escape sequence that clears the screen, a mark that turns the text
        // around, and a separator of lines: each is said back as its escape.
        for words in [
            &["st\u{1b}[2Jatus"][..],
            &["runs", "--\u{202e}live"],
            &["runs", "--limit", "1\u{2028}"],
            &["tree", "one", "\u{1b}]0;title\u{7}"],
            &["help", "\u{9b}31m"],
        ] {
            let wrong = read(COMMANDS, words).expect_err("the words are wrong");
            let said = wrong.to_string();
            assert!(
                !said.chars().any(moves),
                "{words:?}: the sentence {said:?} holds a character that moves a terminal"
            );
            assert!(
                said.contains("\\u{"),
                "{words:?}: {said:?} names the word by its escapes"
            );
        }
    }

    /// One word as a person may type it: a name or a word of the table, a value, or any text.
    fn a_word() -> impl Strategy<Value = String> {
        let known: Vec<String> = COMMANDS
            .iter()
            .flat_map(|command| {
                std::iter::once(command.name.to_owned())
                    .chain(command.all_words().map(|word| word.name.to_owned()))
            })
            .chain(["--", "-h", "--help", "help", "--version", "--by=tier", "5"].map(str::to_owned))
            .collect();
        prop_oneof![
            proptest::sample::select(known),
            "\\PC{0,8}",
            ".{0,6}",
            "-{1,2}[a-z=]{0,8}",
        ]
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn the_engine_reads_any_words_without_panic(words in proptest::collection::vec(a_word(), 0..6)) {
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            if let Err(wrong) = read(COMMANDS, &words) {
                let said = wrong.to_string();
                prop_assert!(!said.chars().any(moves), "{:?}: {:?}", words, said);
            }
        }
    }
}
