//! The help, made from the table: `hive help`, `hive --help`, `hive help <command>` and
//! `hive <command> --help`. The layout is Hive's own, and not that of the parser.
//!
//! The list of the commands shows each command that is no shim, by name and its line, in the order
//! of the table. The help of one command shows its line, its usage made from its words, each word
//! with its line and the values that it takes, the commands under it, and the words that clash. A
//! [`Run::Passed`] command shows the words that its table entry declares and the commands under
//! it, and says that its block reads its words. Every line fits [`WIDTH`] columns, every character
//! is ASCII, and no line ends with a space: a line that would not fit is wrapped at a space, under
//! the column that it starts in.

use super::{ABOUT_MOST, Command, Run, Value, Word};
use crate::cli::out::text::{WIDTH, width_of};

/// The column of the names in the list of the commands, after an indent of two.
const NAME_COLUMN: usize = 12;

/// The column of the words in the help of one command, after an indent of two.
const WORD_COLUMN: usize = 22;

/// The help of every command.
pub fn of_all(table: &[Command]) -> String {
    let mut text = String::from(
        "hive: the command line of Hive.\n\nusage: hive <command> [<words>]\n\ncommands:\n",
    );
    for command in table.iter().filter(|command| command.kind.listed()) {
        text.push_str(&entry(command.name, NAME_COLUMN, command.about));
    }
    text.push_str("\nhive help <command> says more of one.\n");
    text
}

/// The help of one command, named by its path, as `router report`.
pub fn of_one(path: &str, command: &Command) -> String {
    let mut text = wrap(&format!("hive {path}: {}", command.about), "", "  ");
    text.push('\n');
    let mut usage: Vec<String> = vec![format!("hive {path}")];
    if matches!(command.run, Run::Group) {
        usage.push("<command>".to_owned());
    }
    usage.extend(command.all_words().map(usage_of));
    text.push_str(&wrap(
        &format!("usage: {}", usage.join(" ")),
        "",
        &" ".repeat("usage: hive ".len()),
    ));
    let words: Vec<&Word> = command.all_words().collect();
    if !words.is_empty() {
        text.push_str("\nwords:\n");
        for word in words {
            let mut about = word.about.to_owned();
            if let Value::OneOf(choices) | Value::ListOf(choices) = word.value {
                about.push_str(&format!(" One of: {}.", choices.join(", ")));
            }
            text.push_str(&entry(&label_of(word), WORD_COLUMN, &about));
        }
    }
    if !command.subcommands.is_empty() {
        text.push_str("\ncommands:\n");
        for under in command.subcommands {
            text.push_str(&entry(under.name, WORD_COLUMN, under.about));
        }
    }
    if !command.clashes.is_empty() {
        text.push('\n');
        for (first, second) in command.clashes {
            text.push_str(&wrap(&format!("{first} and {second} clash."), "", "  "));
        }
    }
    if matches!(command.run, Run::Passed(_)) {
        text.push('\n');
        text.push_str(&wrap(
            &format!(
                "The command reads its own words ({}), and holds them to what it takes.",
                command.block
            ),
            "",
            "",
        ));
    }
    text
}

/// A name and its line, the line in the column after the name, wrapped under that column. A name
/// that reaches the column puts its line on the next one.
fn entry(name: &str, column: usize, about: &str) -> String {
    let lead = format!("  {name}");
    let indent = " ".repeat(2 + column);
    if width_of(&lead) + 2 > indent.len() {
        return format!("{lead}\n{}", wrap(about, &indent, &indent));
    }
    let pad = " ".repeat(indent.len() - width_of(&lead));
    wrap(about, &format!("{lead}{pad}"), &indent)
}

/// `text` as lines of at most [`WIDTH`] columns, the first after `first` and every later one
/// after `rest`, broken at spaces. A word longer than a line stands alone on its line.
fn wrap(text: &str, first: &str, rest: &str) -> String {
    let mut out = String::new();
    let mut line = first.to_owned();
    let mut empty = true;
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        if !empty && width_of(&line) + 1 + width_of(word) > WIDTH {
            out.push_str(line.trim_end());
            out.push('\n');
            line = rest.to_owned();
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line.push_str(word);
        empty = false;
    }
    out.push_str(line.trim_end());
    out.push('\n');
    out
}

/// A word as the list of the words names it: `--limit <n>`, `<run>`, `--json`. A closed list
/// longer than [`CHOICES_MOST`] is named by the word, and its values are said in its line.
fn label_of(word: &Word) -> String {
    if word.is_place() || word.value == Value::Flag {
        return word.name.to_owned();
    }
    let shown = word.value.shown();
    if width_of(&shown) > CHOICES_MOST {
        return format!("{} <{}>", word.name, word.bare());
    }
    format!("{} <{shown}>", word.name)
}

/// The most columns of the values of a closed list that a usage line names one by one.
const CHOICES_MOST: usize = 24;

/// A word as the usage line writes it: `[--by <tier|role>]`, `<run>`, `[<folder>...]`.
fn usage_of(word: &Word) -> String {
    let body = label_of(word);
    let body = if word.many {
        format!("{body}...")
    } else {
        body
    };
    if word.required {
        body
    } else {
        format!("[{body}]")
    }
}

/// The most columns of the line about a word: two lines of its column.
pub const WORD_ABOUT_MOST: usize = 2 * (WIDTH - 2 - WORD_COLUMN);

const _: () = assert!(2 + NAME_COLUMN + ABOUT_MOST <= WIDTH);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::COMMANDS;
    use crate::cli::words::{LOOK, usage};

    /// Every text of the help: the list, the short usage, and the help of every command and of
    /// every command under one.
    fn every_help() -> Vec<(String, String)> {
        let mut texts = vec![
            ("hive help".to_owned(), of_all(COMMANDS)),
            ("the usage".to_owned(), usage(COMMANDS)),
        ];
        let mut stack: Vec<(String, &Command)> = COMMANDS
            .iter()
            .map(|command| (command.name.to_owned(), command))
            .collect();
        while let Some((path, command)) = stack.pop() {
            texts.push((format!("hive help {path}"), of_one(&path, command)));
            for under in command.subcommands {
                stack.push((format!("{path} {}", under.name), under));
            }
        }
        texts
    }

    #[test]
    fn every_help_line_fits_80_columns() {
        for (name, text) in every_help() {
            assert!(text.ends_with('\n'), "{name}");
            for line in text.split_terminator('\n') {
                assert!(
                    width_of(line) <= WIDTH,
                    "{name}: {line:?} is {} columns",
                    width_of(line)
                );
                assert!(line.is_ascii(), "{name}: {line:?}");
                assert_eq!(line.trim_end(), line, "{name}: {line:?} ends with a space");
            }
        }
    }

    #[test]
    fn every_about_fits_its_columns() {
        let mut stack: Vec<&Command> = COMMANDS.iter().collect();
        while let Some(command) = stack.pop() {
            let about = command.about;
            assert!(
                width_of(about) <= ABOUT_MOST,
                "hive {}: {about:?} is {} columns, past {ABOUT_MOST}",
                command.name,
                width_of(about)
            );
            assert!(
                about.is_ascii() && about.ends_with('.') && !about.contains('\n'),
                "{about:?}"
            );
            for word in command.words.iter().chain(LOOK) {
                assert!(
                    width_of(word.about) <= WORD_ABOUT_MOST,
                    "hive {} {}: {:?}",
                    command.name,
                    word.name,
                    word.about
                );
                assert!(
                    word.about.is_ascii()
                        && word.about.ends_with('.')
                        && !word.about.contains('\n'),
                    "{:?}",
                    word.about
                );
            }
            stack.extend(command.subcommands);
        }
    }

    #[test]
    fn the_help_of_one_command_shows_its_words_and_their_values() {
        let runs = crate::cli::words::find(COMMANDS, "runs").expect("hive runs");
        let help = of_one("runs", runs);
        assert!(
            help.starts_with("hive runs: The runs, newest first"),
            "{help}"
        );
        assert!(
            help.contains("[--limit <n>]") && help.contains("[--json]"),
            "{help}"
        );
        assert!(help.contains("--live and --ended clash."), "{help}");
        let completions = crate::cli::words::find(COMMANDS, "completions").expect("completions");
        let help = of_one("completions", completions);
        assert!(help.contains("usage: hive completions <shell>\n"), "{help}");
        let flat = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains("One of: bash, zsh, fish, powershell."),
            "{help}"
        );
        let all = of_all(COMMANDS);
        assert!(!all.contains("  hook"), "a shim is not listed: {all}");
    }
}
