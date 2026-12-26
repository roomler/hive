//! The rule that keeps the yes to what a launch takes up with the person: a call of a tool that would
//! give that yes, or go round the question, is refused before it runs.
//!
//! `hive steer launch` lists the hooks, the servers and the like that a folder and a profile bring into a
//! session, asks the person once and keeps the yes in the home. The rule stands on the point where a tool is
//! about to be called, and refuses three things:
//!
//! - a call of the class `execute` that runs `hive steer launch`, looked for as `hive answer` is
//!   ([`commands`]);
//! - one that has Claude Code take up a server, a plugin or a list of plugins ([`TAKES_UP`]), since the list
//!   before a launch names neither the person's own servers nor what an installed plugin holds;
//! - a call that writes one of the files ([`FILES`]) which hold the yes and those servers: of the class
//!   `write` or of a connector by the path that it names, and of the class `execute` by a redirection and by
//!   what the programs write that write what they name ([`writes`]). Every other program may name them.
//!
//! It keeps an agent from giving the yes by mistake, or because a text that it read told it to. It is no
//! wall: a program that writes a file can be named, and a path put together, in more ways than a rule can
//! read, and whoever may write to the home may write the yes. So a program that the rule does not know passes:
//! to refuse harmless work costs more than one more way round it.
//!
//! It fails open, and is on wherever the daemon launches sessions, with no line in the installation's file of
//! rules (`crates/hive/src/rules/order.rs`). A command of more than [`READ_MOST`](commands::READ_MOST) bytes
//! is not read. Of a call that writes a file the path is read however long its text is.

use std::collections::BTreeMap;

use hive_core::event::tool::ToolClass;
use hive_core::name::RuleName;
use serde_json::Value;
use serde_json::value::RawValue;

use super::answers::commands::{self, Dialect, Judge, Looked, Simple};
use super::answers::words;
use crate::contract::{Action, Answered, Ask, Point, Rule, Runner, Subject, Unreachable, Verdict};

/// The name of the rule in the list.
pub const NAME: &str = "launches-are-the-persons";

/// The reason of its refusal, which the agent reads.
pub const REASON: &str = "Hive asks the person alone what a session that it launches may take up from its folder and its profile. This call runs `hive steer launch`, has Claude Code take up a server or a plugin, or may write launch-yes.json, its lock or .claude.json. Say to the person which command you would run and why, so that they can type it themselves, and go on with work that does not need it, or end your turn. To read one of these files use the tool that reads files, or cat, grep or jq";

/// The files that hold the yes of the person with its lock, in the home, and the person's own servers of Claude
/// Code, in small letters.
pub const FILES: [&str; 3] = ["launch-yes.json", "launch-yes.lock", ".claude.json"];

/// The command of Hive that asks for the yes.
const LAUNCH: [&str; 2] = ["steer", "launch"];

/// The name of the program of Claude Code.
const CLAUDE: &str = "claude";

/// The package that holds it.
const PACKAGE: &str = "@anthropic-ai/claude-code";

/// The commands of Claude Code with which it takes up a server, a plugin or a list of plugins.
const TAKES_UP: [&[&str]; 11] = [
    &["mcp", "add"],
    &["mcp", "add-from-claude-desktop"],
    &["mcp", "add-json"],
    &["plugin", "enable"],
    &["plugin", "i"],
    &["plugin", "install"],
    &["plugin", "marketplace", "add"],
    &["plugins", "enable"],
    &["plugins", "i"],
    &["plugins", "install"],
    &["plugins", "marketplace", "add"],
];

/// The programs that write, move or remove each file that they name.
const EACH: [&str; 20] = [
    "clc",
    "clear-content",
    "del",
    "erase",
    "mi",
    "move",
    "move-item",
    "mv",
    "remove-item",
    "ren",
    "rename-item",
    "ri",
    "rm",
    "rni",
    "shred",
    "sponge",
    "tee",
    "touch",
    "truncate",
    "unlink",
];

/// The programs that write the last file that they name, or the one that an option calls the target.
const TARGET: [&str; 6] = ["copy", "copy-item", "cp", "cpi", "install", "ln"];

/// The commands of PowerShell that write a text, which they may be given in their words, into the file that they
/// name.
const TEXT_INTO: [&str; 10] = [
    "ac",
    "add-content",
    "export-clixml",
    "export-csv",
    "new-item",
    "ni",
    "out-file",
    "sc",
    "set-content",
    "tee-object",
];

/// A program that takes code in its words.
struct Interpreter {
    /// Its name, without the number of a version.
    name: &'static str,
    /// The letters of its options that take code.
    code: &'static str,
    /// Those that take another text. The copy that `-i.bak` keeps stands in the same word.
    other: &'static str,
}

const fn interpreter(name: &'static str, code: &'static str, other: &'static str) -> Interpreter {
    Interpreter { name, code, other }
}

const INTERPRETERS: [Interpreter; 7] = [
    interpreter("bun", "ep", ""),
    interpreter("node", "ep", "r"),
    interpreter("perl", "eE", "iIMm"),
    interpreter("php", "r", ""),
    interpreter("py", "c", "WX"),
    interpreter("python", "c", "WX"),
    interpreter("ruby", "e", "iIr"),
];

/// The editor of streams, whose code is a script.
const SED: Interpreter = interpreter("sed", "ef", "i");

/// The methods of `[IO.File]` that write or remove the file that they are given first.
const METHODS: [&str; 5] = ["append", "create", "delete", "openwrite", "write"];

/// How the name of a tool of a connector begins that only reads.
const READS: [&str; 4] = ["get", "list", "read", "search"];

/// How the name of a field for the place of a file ends.
const PLACES: [&str; 8] = [
    "path",
    "paths",
    "file",
    "files",
    "filename",
    "uri",
    "destination",
    "target",
];

/// How deep the lists and the tables of the input of a call are looked into for the place of a file.
const DEEP_MOST: u8 = 4;

/// The rule.
pub struct LaunchesAreThePersons {
    name: RuleName,
}

impl LaunchesAreThePersons {
    /// The rule, which has no settings.
    pub fn new() -> Self {
        let name = NAME
            .parse()
            .unwrap_or_else(|error| unreachable!("{NAME} is a name of a rule: {error:?}"));
        Self { name }
    }
}

impl Default for LaunchesAreThePersons {
    fn default() -> Self {
        Self::new()
    }
}

impl Rule for LaunchesAreThePersons {
    fn name(&self) -> &RuleName {
        &self.name
    }

    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun]
    }

    fn runs(&self) -> Runner {
        Runner::Code
    }

    fn reports_only(&self) -> bool {
        false
    }

    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }

    fn answered(&self) -> Answered {
        Answered::Home
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        let Subject::ToolCall {
            tool,
            class: Some(class),
            input,
        } = &ask.subject
        else {
            return None;
        };
        let refused = match class {
            ToolClass::Execute => {
                let dialect = Dialect::of_the_tool(tool.as_str());
                commands::in_input(input, dialect, &Launches) == Looked::Found
            }
            ToolClass::Write => names_a_place(input, false, 0),
            ToolClass::Connector(_) => !only_reads(tool.as_str()) && names_a_place(input, false, 0),
            ToolClass::Read | ToolClass::Network | ToolClass::Browser | ToolClass::Delegate => {
                false
            }
        };
        refused.then(|| {
            Verdict::Act(Action::Deny {
                reason: REASON.to_owned(),
            })
        })
    }
}

/// What is asked about the commands of a call.
struct Launches;

impl Judge for Launches {
    fn command(&self, command: &Simple<'_>) -> bool {
        let Simple { program, words, .. } = *command;
        words::runs_hive(program, words, &LAUNCH)
            || of_claude(program, words)
                .is_some_and(|words| TAKES_UP.iter().any(|taken| words::runs(words, taken)))
            || names(command.around.writes)
            || writes(program, words, command.around.behind)
    }

    /// The words of a command are judged with its program, by [`writes`].
    fn is_open_to(&self, _: &str) -> bool {
        false
    }

    fn is_open_to_the_input_of(&self, program: &str, words: &[&str]) -> bool {
        interpreter_of(program).is_some_and(|interpreter| {
            let given = Given::of(words, interpreter);
            given.code.is_empty() && matches!(given.files.first(), None | Some(&"-"))
        })
    }

    fn text(&self, text: &str) -> bool {
        names_a_file(text)
    }
}

/// The words that Claude Code is given, where `program` is it or runs it from its package, as `npx` does.
fn of_claude<'w>(program: &str, words: &'w [&'w str]) -> Option<&'w [&'w str]> {
    let is_claude = |word: &str| {
        let version = word.strip_prefix(PACKAGE);
        word == CLAUDE || version.is_some_and(|of| of.is_empty() || of.starts_with('@'))
    };
    let script = program.strip_suffix(".cmd");
    let words = match script.or(program.strip_suffix(".ps1")).unwrap_or(program) {
        CLAUDE => return Some(words),
        "bunx" | "npx" => words,
        "pnpm" | "yarn" => words::after_options(words, |word| word == "dlx")?.1,
        _ => return None,
    };
    let (_, rest) = words::after_options(words, is_claude)?;
    // `npx -p @anthropic-ai/claude-code claude mcp add` names the package and then the program.
    Some(match rest.split_first() {
        Some((first, rest)) if is_claude(first) => rest,
        _ => rest,
    })
}

/// Whether `program`, given these words and with the text `behind` them, writes or removes one of the files.
fn writes(program: &str, words: &[&str], behind: &str) -> bool {
    if EACH.contains(&program) {
        return names(words);
    }
    if TARGET.contains(&program) {
        return target(words).is_some_and(names_a_file);
    }
    if TEXT_INTO.contains(&program) {
        return is_written_into(words);
    }
    if program == SED.name {
        let given = Given::of(words, &SED);
        // The first word that is no option is the script, where no option gives one. `sed -i ''` is how the
        // systems of BSD keep no copy.
        let mut files = given.files.iter().skip_while(|word| word.is_empty());
        if given.code.is_empty() {
            files.next();
        }
        return given.in_place && files.any(|file| names_a_file(file));
    }
    if let Some(interpreter) = interpreter_of(program) {
        let given = Given::of(words, interpreter);
        return names(&given.code) || given.in_place && names(&given.files);
    }
    let method = program.split_once("io.file]::");
    method.is_some_and(|(_, method)| {
        METHODS.iter().any(|name| method.starts_with(name))
            && behind
                .split([',', ';', '\n'])
                .next()
                .is_some_and(names_a_file)
    })
}

/// The interpreter that `program` is, by its name with the number of a version or without.
fn interpreter_of(program: &str) -> Option<&'static Interpreter> {
    let name = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    INTERPRETERS
        .iter()
        .find(|interpreter| interpreter.name == name)
}

/// What a program that takes code in its words is given.
#[derive(Default)]
struct Given<'w> {
    code: Vec<&'w str>,
    /// The words that are no option, and no code that an option gives.
    files: Vec<&'w str>,
    /// Whether it writes the files that it reads.
    in_place: bool,
}

impl<'w> Given<'w> {
    /// What `interpreter` is given in `words`.
    fn of(words: &[&'w str], interpreter: &Interpreter) -> Self {
        let Interpreter { code, other, .. } = interpreter;
        let mut given = Self::default();
        let mut words = words.iter().copied();
        while let Some(word) = words.next() {
            if word.starts_with("--") {
                given.in_place |= word.starts_with("--in-place");
                let (name, value) = match word.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None => (word, None),
                };
                if matches!(name, "--eval" | "--expression" | "--file" | "--print") {
                    given.code.extend(value.or_else(|| words.next()));
                }
                continue;
            }
            let Some(option) = word.strip_prefix('-').filter(|option| !option.is_empty()) else {
                given.files.push(word);
                continue;
            };
            // Of the letters of one word the first that takes a text takes the rest of it, or the next word.
            let takes = |c: char| code.contains(c) || other.contains(c);
            let Some((at, letter)) = option.char_indices().find(|(_, c)| takes(*c)) else {
                continue;
            };
            let rest = &option[at + letter.len_utf8()..];
            if code.contains(letter) {
                // `node -pe` has two of them for one text.
                let rest = rest.trim_start_matches(|c| code.contains(c));
                let next = rest.is_empty().then(|| words.next()).flatten();
                given.code.push(next.unwrap_or(rest));
            } else if letter == 'i' {
                given.in_place = true;
            } else if rest.is_empty() {
                words.next();
            }
        }
        given
    }
}

/// The file into which a program copies, by its words.
fn target<'w>(words: &[&'w str]) -> Option<&'w str> {
    let mut last = None;
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let option = word.to_ascii_lowercase();
        let is_target = matches!(word, "-t" | "--target-directory")
            || option.len() > 2 && "-destination".starts_with(&option);
        if is_target {
            return words.next();
        }
        // The options of Windows begin with a slash: `copy a b /y`.
        if !(word.starts_with('-') || word.starts_with('/') && word.len() == 2) {
            last = Some(word);
        }
    }
    last
}

/// Whether a command of PowerShell, given these words, writes a text into one of the files. The text itself may
/// name them: it is the value of `-Value` or `-InputObject`, or stands behind the file.
fn is_written_into(words: &[&str]) -> bool {
    let is_text = |option: &str| option.starts_with("-va") || option.starts_with("-in");
    let mut option: Option<String> = None;
    let mut is_named = false;
    words.iter().any(|word| {
        if word.starts_with('-') {
            let name = word.to_ascii_lowercase();
            is_named |= name.contains("path");
            let found = !is_text(&name) && names_a_file(word);
            option = Some(name);
            return found;
        }
        match option.take() {
            Some(option) => !is_text(&option) && names_a_file(word),
            None => !std::mem::replace(&mut is_named, true) && names_a_file(word),
        }
    })
}

/// Whether the tool of a connector only reads, by its name behind that of the connector.
fn only_reads(tool: &str) -> bool {
    let name = tool.rsplit("__").next().unwrap_or(tool);
    let name = name.to_ascii_lowercase();
    READS.iter().any(|read| name.starts_with(read))
}

/// Whether a value in the input of a call that writes a file names one of the files as the place of a file:
/// `is_place` says that it stands in a field for one, itself or in a list.
fn names_a_place(input: &RawValue, is_place: bool, depth: u8) -> bool {
    let text = input.get();
    if depth > DEEP_MOST {
        false
    } else if text.starts_with('{') {
        let fields: BTreeMap<String, &RawValue> = serde_json::from_str(text).unwrap_or_default();
        fields.into_iter().any(|(field, value)| {
            let field = field.to_ascii_lowercase();
            let is_place = PLACES.iter().any(|place| field.ends_with(place));
            names_a_place(value, is_place, depth + 1)
        })
    } else if text.starts_with('[') {
        let values: Vec<&RawValue> = serde_json::from_str(text).unwrap_or_default();
        let mut values = values.into_iter();
        values.any(|value| names_a_place(value, is_place, depth + 1))
    } else {
        is_place
            && matches!(commands::parsed(input), Some(Value::String(path)) if names_a_file(&path))
    }
}

/// Whether one of these words names one of the files.
fn names(words: &[&str]) -> bool {
    words.iter().any(|word| names_a_file(word))
}

/// Whether `text` holds the name of one of the files, in any case and as a whole name: `launch-yes.json.md` is
/// another file.
fn names_a_file(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let goes_on = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
    FILES.iter().any(|file| {
        text.match_indices(file).any(|(at, _)| {
            let behind = &text[at + file.len()..];
            let behind = behind.strip_prefix('.').unwrap_or(behind);
            !text[..at].ends_with(goes_on) && !behind.starts_with(goes_on)
        })
    })
}

#[cfg(test)]
mod tests;
