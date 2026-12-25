//! The completions of the four shells, made from the table: `hive completions <shell>` prints the
//! script that the person adds to the start of their shell.
//!
//! The scripts are written by `clap_complete` from the parser that [`super::engine`] builds from
//! the table, and from nothing else, so a command, a word or a value that the table gains is
//! completed at once. A [`super::Run::Passed`] command completes the words that its entry
//! declares, and the commands under it. A shim is completed by its name alone. No script runs
//! `hive` while it completes: the completions are static, and a run id or a project name is typed.
//!
//! The tests hold the scripts in two ways, so that a block that adds a command to the table changes
//! no file of this block:
//!
//! - **The table of the binary**, [`crate::cli::COMMANDS`], by what each script offers. At the
//!   place of each listed command, the script of each shell offers its name among those of the
//!   commands beside it, every word that it declares, and the values of each closed list where
//!   that shell offers values; and no script names a hidden command or a shim.
//! - **The engine and `clap_complete`**, by a snapshot of each script under
//!   `crates/hive/fixtures/cli/completions/`, on the three systems. The scripts are written from a
//!   fixed table of the test, a few commands of each kind that the table knows, so a change of the
//!   engine or of `clap_complete` shows in them, and a command that another block adds does not.

use super::{Command, engine};

/// A shell that `hive completions` writes a script for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shell {
    /// bash, from 4.
    Bash,
    /// zsh.
    Zsh,
    /// fish.
    Fish,
    /// PowerShell, 5.1 and 7.
    PowerShell,
}

impl Shell {
    /// Every shell, in the order of the help.
    pub const ALL: [Self; 4] = [Self::Bash, Self::Zsh, Self::Fish, Self::PowerShell];

    /// Its name, as `hive completions` takes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::PowerShell => "powershell",
        }
    }

    /// The shell of a name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shell| shell.name() == name)
    }

    /// The ending of the file of its script, as a snapshot names it.
    pub fn ending(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::PowerShell => "ps1",
        }
    }
}

/// The script of `shell` for the commands of `table`, which ends with a line feed and holds no
/// carriage return.
pub fn script(table: &'static [Command], shell: Shell) -> String {
    let mut text = engine::script(table, shell).replace("\r\n", "\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::ExitCode;

    use hive_testkit::golden::hold;

    use super::*;
    use crate::cli::COMMANDS;
    use crate::cli::code::Code;
    use crate::cli::completions::SHELLS;
    use crate::cli::words::{Call, Kind, Run, Streams, Value, Word};

    /// The lines of the part of `script` where `shell` offers what follows the commands of `path`,
    /// as `["router", "report"]`: the names of the commands under it and its words, with their
    /// values. `None` where the script has no such part. In zsh this is the part of its words, and
    /// [`names_of`] gives the part of the names. fish has a part for a path of at most two
    /// commands: clap_complete writes the words of a command no deeper.
    fn part_of(script: &str, shell: Shell, path: &[&str]) -> Option<Vec<String>> {
        let lines: Vec<&str> = script.lines().collect();
        let until = |start: usize, end: &dyn Fn(&str) -> bool| -> Vec<String> {
            lines[start..]
                .iter()
                .take_while(|line| !end(line))
                .map(|line| (*line).to_owned())
                .collect()
        };
        match shell {
            Shell::Bash => {
                // `case "${cmd},${i}"` names each step, `hive,router)` and then `cmd="..."`.
                let mut cmd = "hive".to_owned();
                for name in path {
                    let step = format!("{cmd},{name})");
                    let at = lines.iter().position(|line| line.trim() == step)?;
                    cmd = lines
                        .get(at + 1)?
                        .trim()
                        .strip_prefix("cmd=\"")?
                        .strip_suffix('"')?
                        .to_owned();
                }
                let head = format!("        {cmd})");
                let at = lines.iter().position(|line| *line == head)?;
                Some(until(at + 1, &|line| line == "            ;;"))
            }
            Shell::PowerShell => {
                let head = format!(
                    "'{}' {{",
                    ["hive"]
                        .iter()
                        .chain(path)
                        .copied()
                        .collect::<Vec<_>>()
                        .join(";")
                );
                let at = lines.iter().position(|line| line.trim() == head)?;
                Some(until(at + 1, &|line| line.trim() == "break"))
            }
            Shell::Fish => {
                let condition = match path {
                    [] => "__fish_hive_needs_command".to_owned(),
                    [one] => format!("__fish_hive_using_subcommand {one}"),
                    [one, two] => {
                        format!(
                            "__fish_hive_using_subcommand {one}; and __fish_seen_subcommand_from {two}"
                        )
                    }
                    _ => return None,
                };
                // A line of a group goes on with `; and not __fish_seen_subcommand_from <names>`,
                // and a line of values goes on in the lines after it.
                let mut part = Vec::new();
                let mut in_part = false;
                for line in &lines {
                    if let Some(rest) = line.strip_prefix("complete -c hive -n \"") {
                        let named = rest.split('"').next().unwrap_or_default();
                        in_part = named == condition
                            || (path.len() == 1
                                && named.starts_with(&format!(
                                    "{condition}; and not __fish_seen_subcommand_from "
                                )));
                        if in_part {
                            part.push((*line).to_owned());
                        }
                    } else if in_part && let Some(last) = part.last_mut() {
                        last.push('\n');
                        last.push_str(line);
                    }
                }
                (!part.is_empty()).then_some(part)
            }
            Shell::Zsh => {
                let (name, parent) = path.split_last()?;
                let context = format!(
                    ":{}-command-$line[1]:\"",
                    ["hive"]
                        .iter()
                        .chain(parent)
                        .copied()
                        .collect::<Vec<_>>()
                        .join("-")
                );
                let at = lines.iter().position(|line| {
                    line.trim_start().starts_with("curcontext=") && line.ends_with(&context)
                })?;
                // The arms of the commands beside it stand one `case` deep; those of a group's
                // commands stand deeper.
                let arm = format!("({name})");
                let mut depth = 0;
                for (index, line) in lines.iter().enumerate().skip(at + 1) {
                    let line = line.trim();
                    if line.starts_with("case ") && line.ends_with(" in") {
                        depth += 1;
                    } else if line == "esac" {
                        depth -= 1;
                        if depth == 0 {
                            return None;
                        }
                    } else if depth == 1
                        && line == arm
                        && lines.get(index + 1)?.starts_with("_arguments ")
                    {
                        return Some(until(index + 1, &|line| line == "&& ret=0"));
                    }
                }
                None
            }
        }
    }

    /// The lines where zsh offers the names of the commands under `path`, as `'runs:<about>'`.
    fn names_of(script: &str, path: &[&str]) -> Option<Vec<String>> {
        let lines: Vec<&str> = script.lines().collect();
        let tag = ["hive"]
            .iter()
            .chain(path)
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let describe = format!("_describe -t commands '{tag} commands' commands \"$@\"");
        let end = lines.iter().position(|line| line.trim() == describe)?;
        let start = lines[..end]
            .iter()
            .rposition(|line| line.contains("commands=("))?;
        Some(
            lines[start..end]
                .iter()
                .map(|line| (*line).to_owned())
                .collect(),
        )
    }

    /// The words of bash's `opts="..."`, which it offers after a command.
    fn opts_of(part: &[String]) -> Vec<&str> {
        part.iter()
            .find_map(|line| line.trim().strip_prefix("opts=\""))
            .and_then(|opts| opts.strip_suffix('"'))
            .map(|opts| opts.split(' ').collect())
            .unwrap_or_default()
    }

    /// Whether the script of `shell` offers `name` after the commands of `path`.
    fn offers_name(script: &str, shell: Shell, path: &[&str], name: &str) -> bool {
        match shell {
            Shell::Bash => part_of(script, shell, path)
                .is_some_and(|part| opts_of(&part).contains(&name)),
            Shell::Zsh => names_of(script, path).is_some_and(|part| {
                part.iter().any(|line| line.starts_with(&format!("'{name}:")))
            }),
            Shell::Fish => part_of(script, shell, path).is_some_and(|part| {
                part.iter()
                    .any(|line| line.contains(&format!(" -f -a \"{name}\" ")))
            }),
            Shell::PowerShell => part_of(script, shell, path).is_some_and(|part| {
                part.iter().any(|line| {
                    line.contains(&format!(
                        "[CompletionResult]::new('{name}', '{name}', [CompletionResultType]::ParameterValue"
                    ))
                })
            }),
        }
    }

    /// What is wrong with what the script of `shell` offers for the commands of `table`: at the
    /// place of each listed command, its name among the commands beside it, every word that it
    /// declares and the values of each closed list, where that shell offers them; and neither the
    /// name nor a place of a command that is not listed. Each is said in a line.
    fn wrongs(table: &'static [Command], script: &str, shell: Shell) -> Vec<String> {
        let mut wrongs = Vec::new();
        let mut stack: Vec<(Vec<&str>, &Command)> =
            table.iter().map(|command| (Vec::new(), command)).collect();
        while let Some((parent, command)) = stack.pop() {
            let mut path = parent.clone();
            path.push(command.name);
            let shown = path.join(" ");
            let offered = offers_name(script, shell, &parent, command.name);
            let part = part_of(script, shell, &path);
            if !command.kind.listed() {
                if offered || part.is_some() {
                    wrongs.push(format!(
                        "{shell:?} offers hive {shown}, which is not listed"
                    ));
                }
                continue;
            }
            if !offered {
                wrongs.push(format!("{shell:?} does not offer hive {shown}"));
            }
            for under in command.subcommands {
                stack.push((path.clone(), under));
            }
            let Some(part) = part else {
                if !(shell == Shell::Fish && path.len() > 2) {
                    wrongs.push(format!(
                        "{shell:?} has no place for the words of hive {shown}"
                    ));
                }
                continue;
            };
            for word in command.all_words() {
                if let Some(wrong) = word_wrong(&part, shell, word) {
                    wrongs.push(format!("{shell:?}, hive {shown}: {wrong}"));
                }
            }
        }
        wrongs
    }

    /// What is wrong with how `part`, the part of a command in the script of `shell`, offers
    /// `word` and its values. A place is named only by zsh, and the values of a closed list are
    /// offered by bash and zsh, and by fish for an option alone.
    fn word_wrong(part: &[String], shell: Shell, word: &Word) -> Option<String> {
        let values: &[&str] = match word.value {
            Value::OneOf(values) | Value::ListOf(values) => values,
            _ => &[],
        };
        let name = word.name;
        match shell {
            Shell::Bash => {
                let opts = opts_of(part);
                if word.is_place() {
                    return values
                        .iter()
                        .find(|value| !opts.contains(value))
                        .map(|value| format!("{name} does not offer {value}"));
                }
                if !opts.contains(&name) {
                    return Some(format!("{name} is not offered"));
                }
                if values.is_empty() {
                    return None;
                }
                let arm = part
                    .iter()
                    .position(|line| line.trim() == format!("{name})"));
                let offered = arm.and_then(|arm| part.get(arm + 1)).is_some_and(|line| {
                    line.contains(&format!("compgen -W \"{}\"", values.join(" ")))
                });
                (!offered).then(|| format!("{name} does not offer its values"))
            }
            Shell::Zsh => {
                let marks = if word.is_place() {
                    vec![format!(":{name} -- ")]
                } else {
                    vec![format!("{name}["), format!("{name}=[")]
                };
                let Some(line) = part
                    .iter()
                    .find(|line| marks.iter().any(|mark| line.contains(mark.as_str())))
                else {
                    return Some(format!("{name} is not offered"));
                };
                let list = format!(":({})'", values.join(" "));
                (!values.is_empty() && !line.contains(&list))
                    .then(|| format!("{name} does not offer its values"))
            }
            Shell::Fish => {
                if word.is_place() {
                    return None;
                }
                let mark = format!(" -l {} ", word.bare());
                let Some(line) = part.iter().find(|line| line.contains(&mark)) else {
                    return Some(format!("{name} is not offered"));
                };
                values
                    .iter()
                    .find(|value| !line.contains(&format!("{value}\\t''")))
                    .map(|value| format!("{name} does not offer {value}"))
            }
            Shell::PowerShell => {
                let offer = format!(
                    "[CompletionResult]::new('{name}', '{name}', [CompletionResultType]::ParameterName"
                );
                (!word.is_place() && !part.iter().any(|line| line.contains(&offer)))
                    .then(|| format!("{name} is not offered"))
            }
        }
    }

    #[test]
    fn the_script_of_each_shell_offers_every_command_of_the_table_and_its_words() {
        for shell in Shell::ALL {
            let text = script(COMMANDS, shell);
            assert!(!text.contains('\r'), "{shell:?}");
            assert!(text.ends_with('\n'), "{shell:?}");
            let wrongs = wrongs(COMMANDS, &text, shell);
            assert!(wrongs.is_empty(), "{}", wrongs.join("\n"));
        }
    }

    #[test]
    fn the_checks_of_what_a_script_offers_hold_each_kind_of_command() {
        for shell in Shell::ALL {
            // Every kind: a hidden command and a shim are not offered, a group two deep is.
            let wrongs_of_all = wrongs(&FIXED, &script(&FIXED, shell), shell);
            assert!(wrongs_of_all.is_empty(), "{}", wrongs_of_all.join("\n"));
            // A script without the first command, `list`, is found to lack it.
            let wrongs_without = wrongs(&FIXED, &script(&FIXED[1..], shell), shell);
            assert!(
                wrongs_without
                    .iter()
                    .any(|wrong| wrong.ends_with("does not offer hive list")),
                "{shell:?}: {wrongs_without:?}"
            );
            // A hidden command that the script offered is found.
            let shown: &'static [Command] = &SHOWN;
            let wrongs_shown = wrongs(&FIXED, &script(shown, shell), shell);
            assert!(
                wrongs_shown
                    .iter()
                    .any(|wrong| wrong.ends_with("offers hive unlisted, which is not listed")),
                "{shell:?}: {wrongs_shown:?}"
            );
        }
    }

    #[test]
    fn the_names_of_the_shells_are_those_that_the_command_takes() {
        let names: Vec<&str> = Shell::ALL.iter().map(|shell| shell.name()).collect();
        assert_eq!(names, SHELLS);
    }

    /// A command of the fixed table ran: it does nothing.
    fn parsed(_call: &mut Call<'_, '_>) -> Code {
        Code::Done
    }

    /// A command of the fixed table that reads its own words ran: it does nothing.
    fn passed(_home: &Path, _words: &[&str], _streams: &mut Streams<'_>) -> ExitCode {
        ExitCode::SUCCESS
    }

    /// A shim of the fixed table ran: it does nothing.
    fn shim(_words: &[&str], _home: Option<&Path>, _streams: &mut Streams<'_>) -> ExitCode {
        ExitCode::SUCCESS
    }

    /// A word of the fixed table.
    const fn word(name: &'static str, value: Value, many: bool, required: bool) -> Word {
        Word {
            name,
            value,
            many,
            required,
            about: "A word of the fixed table: it says what it is.",
        }
    }

    /// A command of the fixed table, with no words, clashes or subcommands.
    const fn command(name: &'static str, kind: Kind, about: &'static str, run: Run) -> Command {
        Command {
            name,
            phase: 1,
            block: "B15",
            kind,
            about,
            words: &[],
            clashes: &[],
            subcommands: &[],
            run,
        }
    }

    /// The fixed table of the snapshots: a few commands of each kind that the table knows, which
    /// no other block changes. A look with options of every value, a flag given many times, a
    /// place and a clash; a local command with places of a closed list and of a path; a command
    /// passed its words unread, with a name of two parts; a shim; a hidden command; and a group,
    /// with a group under it.
    static FIXED: [Command; 6] = [
        Command {
            words: &[
                word(
                    "--limit",
                    Value::Count {
                        least: 1,
                        most: 100,
                    },
                    false,
                    false,
                ),
                word("--state", Value::ListOf(&["live", "ended"]), false, false),
                word("--order", Value::OneOf(&["new", "old"]), false, false),
                word("--since", Value::Day, false, false),
                word("--after", Value::Cursor, false, false),
                word("--next", Value::Next, false, false),
                word("--session", Value::Session, true, false),
                word("--agent", Value::Id("agent"), false, false),
                word("--note", Value::Text("note"), false, false),
                word("--run", Value::Run, false, false),
                word("--loud", Value::Flag, true, false),
                word("--tree", Value::Flag, false, false),
                word("<run>", Value::Run, false, false),
            ],
            clashes: &[("--tree", "--json")],
            ..command(
                "list",
                Kind::Look,
                "Lists what the daemon holds: today's, and older.",
                Run::Parsed(parsed),
            )
        },
        Command {
            words: &[
                word("--into", Value::Path, false, false),
                word("<what>", Value::OneOf(&["first", "second"]), false, true),
                word("<file>", Value::Path, false, false),
            ],
            ..command(
                "pick",
                Kind::Local,
                "Picks one of two: the first, or the second.",
                Run::Parsed(parsed),
            )
        },
        Command {
            words: &[
                word("--until-done", Value::Flag, false, false),
                word("<what>", Value::OneOf(&["start", "stop"]), false, false),
            ],
            ..command(
                "passed-on",
                Kind::Local,
                "Reads its own words, which the engine passes on.",
                Run::Passed(passed),
            )
        },
        command(
            "shimmed",
            Kind::Shim,
            "A shim that a harness runs.",
            Run::Shim(shim),
        ),
        command(
            "unlisted",
            Kind::Hidden,
            "A hidden command, which runs and is listed nowhere.",
            Run::Parsed(parsed),
        ),
        Command {
            subcommands: &[
                Command {
                    words: &[word("--by", Value::ListOf(&["rule", "role"]), false, false)],
                    ..command(
                        "report",
                        Kind::Look,
                        "The report of the group.",
                        Run::Parsed(parsed),
                    )
                },
                Command {
                    subcommands: &[Command {
                        words: &[
                            word("--all", Value::Flag, false, false),
                            word("<folder>", Value::Path, true, false),
                        ],
                        ..command(
                            "leaf",
                            Kind::Local,
                            "A command two groups deep.",
                            Run::Parsed(parsed),
                        )
                    }],
                    ..command(
                        "inner-group",
                        Kind::Local,
                        "A group in a group.",
                        Run::Group,
                    )
                },
            ],
            ..command("group", Kind::Local, "Groups two commands.", Run::Group)
        },
    ];

    /// The hidden command of [`FIXED`] as a listed one, so that a script offers it.
    static SHOWN: [Command; 1] = [command(
        "unlisted",
        Kind::Local,
        "A hidden command, which runs and is listed nowhere.",
        Run::Parsed(parsed),
    )];

    /// A command that reads its own words, with a command under it, as `hive setup` with
    /// `hive setup claude`.
    static UNDER_PASSED: [Command; 1] = [Command {
        words: &[word("--until-done", Value::Flag, false, false)],
        subcommands: &[Command {
            words: &[word("--all", Value::Flag, false, false)],
            ..command(
                "inner",
                Kind::Local,
                "A command under one that reads its own words.",
                Run::Parsed(parsed),
            )
        }],
        ..command(
            "passed-on",
            Kind::Local,
            "Reads its own words, but for a command under it.",
            Run::Passed(passed),
        )
    }];

    /// [`UNDER_PASSED`] without its command under it.
    static PASSED_ALONE: [Command; 1] = [Command {
        words: &[word("--until-done", Value::Flag, false, false)],
        ..command(
            "passed-on",
            Kind::Local,
            "Reads its own words, but for a command under it.",
            Run::Passed(passed),
        )
    }];

    #[test]
    fn a_command_that_reads_its_own_words_offers_the_commands_under_it() {
        let table: &'static [Command] = &UNDER_PASSED;
        for shell in Shell::ALL {
            let wrongs_of_all = wrongs(table, &script(table, shell), shell);
            assert!(wrongs_of_all.is_empty(), "{}", wrongs_of_all.join("\n"));
            let wrongs_without = wrongs(table, &script(&PASSED_ALONE, shell), shell);
            assert!(
                wrongs_without
                    .iter()
                    .any(|wrong| wrong.ends_with("does not offer hive passed-on inner")),
                "{shell:?}: {wrongs_without:?}"
            );
        }
    }

    /// A command whose words the engine reads, with a command under it.
    static UNDER_PARSED: [Command; 1] = [Command {
        words: &[word("--until-done", Value::Flag, false, false)],
        subcommands: &[Command {
            words: &[word("<job>", Value::Text("job"), false, true)],
            ..command(
                "inner",
                Kind::Local,
                "A command under one whose words are read.",
                Run::Passed(passed),
            )
        }],
        ..command(
            "outer",
            Kind::Look,
            "Its words are read, and it has a command under it.",
            Run::Parsed(parsed),
        )
    }];

    #[test]
    fn a_command_whose_words_are_read_has_the_commands_under_it() {
        let table: &'static [Command] = &UNDER_PARSED;
        for shell in Shell::ALL {
            let wrongs = wrongs(table, &script(table, shell), shell);
            assert!(wrongs.is_empty(), "{}", wrongs.join("\n"));
        }
        // By itself it needs none of them, and its own words are read.
        match crate::cli::words::engine::read(table, &["outer", "--until-done"]) {
            Ok(crate::cli::words::Asked::Run(command, parsed)) => {
                assert_eq!(command.name, "outer");
                assert!(parsed.values.contains_key("--until-done"), "{parsed:?}");
            }
            other => panic!("{other:?}"),
        }
        match crate::cli::words::engine::read(table, &["outer", "inner", "one"]) {
            Ok(crate::cli::words::Asked::Passed(command, rest)) => {
                assert_eq!((command.name, rest), ("inner", vec!["one".to_owned()]));
            }
            other => panic!("{other:?}"),
        }
        let behind = crate::cli::words::engine::read(table, &["outer", "--until-done", "inner"]);
        assert!(behind.is_err(), "{behind:?}");
    }

    #[test]
    fn a_word_that_names_a_command_under_one_that_reads_its_own_words_leads_to_it() {
        let table: &'static [Command] = &UNDER_PASSED;
        match crate::cli::words::engine::read(table, &["passed-on", "inner", "--all"]) {
            Ok(crate::cli::words::Asked::Run(command, parsed)) => {
                assert_eq!(command.name, "inner");
                assert_eq!(parsed.path, ["passed-on", "inner"]);
                assert!(parsed.values.contains_key("--all"), "{parsed:?}");
            }
            other => panic!("{other:?}"),
        }
        // Every other word is its own, the name of the command under it too where it comes later.
        match crate::cli::words::engine::read(table, &["passed-on", "--until-done", "inner"]) {
            Ok(crate::cli::words::Asked::Passed(command, rest)) => {
                assert_eq!(command.name, "passed-on");
                assert_eq!(rest, ["--until-done", "inner"]);
            }
            other => panic!("{other:?}"),
        }
        match crate::cli::words::engine::read(table, &["help", "passed-on", "inner"]) {
            Ok(crate::cli::words::Asked::Help(path)) => {
                let names: Vec<&str> = path.iter().map(|command| command.name).collect();
                assert_eq!(names, ["passed-on", "inner"]);
            }
            other => panic!("{other:?}"),
        }
        let help = crate::cli::words::help::of_one("passed-on", &UNDER_PASSED[0]);
        assert!(help.contains("\ncommands:\n  inner"), "{help}");
    }

    #[test]
    fn each_script_is_held_by_its_snapshot() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/cli/completions");
        for shell in Shell::ALL {
            let file = fixtures.join(format!("hive.{}", shell.ending()));
            hold::snapshot(&file, &script(&FIXED, shell)).unwrap_or_else(|why| panic!("{why}"));
        }
    }
}
