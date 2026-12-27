//! What a simple command does, by its words: whether it runs `hive answer`, and whether it names
//! the route of an item's answer.
//!
//! - The words of the shell's own grammar and the assignments before the command are passed over.
//! - A program that runs the command given to it ([`RUNNERS`]) is passed over with its options,
//!   their values and what it is told first, and what is left is read as a command.
//! - The program is named by the last part of its path, in any case, with or without `.exe`, or by
//!   a variable to which the same text gave such a name.
//! - `hive` runs an answer where `answer` is its first word after its options, each of which may
//!   take the word after it. A call for its help answers nothing.
//! - `cargo run` of this repository's program is read as that program.
//! - A shell reads the command that it is given, and so does `eval`, and `Start-Process` starts a
//!   program with its words. Each is read in its turn.
//! - The route is looked for in the words of every other command, but of those that search, print
//!   or record a text ([`TEXT_ALONE`]).

use std::collections::BTreeSet;

use super::bodies::{Kept, is_an_output};
use super::commands::{Around, Dialect, Judge, NESTED_MOST, Simple, Words, nested};

/// The name of the program of Hive.
const HIVE: &str = "hive";

/// The command that answers an item or puts it aside.
const ANSWER: &str = "answer";

/// The words that ask a command of Hive for its help, wherever they stand before `--`.
const HELP: [&str; 2] = ["--help", "-h"];

/// The words of the shell's own grammar after which a command stands.
const GRAMMAR: [&str; 10] = [
    "{", "}", "!", "if", "then", "elif", "else", "while", "until", "do",
];

/// The commands of a shell of POSIX that give a variable its value as their word.
const DECLARES: [&str; 5] = ["declare", "export", "local", "readonly", "typeset"];

/// The programs whose words are a text that they search, print or record, in which a route is no
/// request.
const TEXT_ALONE: [&str; 7] = ["cat", "gh", "git", "grep", "jq", "rg", "sed"];

/// The commands of a shell that read their words as a text of the same shell.
const READERS: [&str; 3] = ["eval", "iex", "invoke-expression"];

/// A program, or a word of a shell, that runs the command given to it as its words.
struct RunnerOf {
    name: &'static str,
    /// The letters of its options that take a word.
    letters: &'static str,
    /// Its long options that take the next word where they have none of their own.
    long: &'static [&'static str],
    /// How many words it is told before the command, beside the assignments.
    told: usize,
}

const fn runner(
    name: &'static str,
    letters: &'static str,
    long: &'static [&'static str],
    told: usize,
) -> RunnerOf {
    RunnerOf {
        name,
        letters,
        long,
        told,
    }
}

const RUNNERS: [RunnerOf; 19] = [
    runner("builtin", "", &[], 0),
    runner("call", "", &[], 0),
    runner("command", "", &[], 0),
    runner("coproc", "", &[], 0),
    runner("doas", "uC", &[], 0),
    runner("env", "uC", &["--unset", "--chdir"], 0),
    runner("exec", "a", &[], 0),
    runner("ionice", "cnpPu", &["--class", "--classdata"], 0),
    runner("nice", "n", &["--adjustment"], 0),
    runner("nohup", "", &[], 0),
    runner("setsid", "", &[], 0),
    runner("start", "", &[], 0),
    runner("stdbuf", "ioe", &["--input", "--output", "--error"], 0),
    runner(
        "sudo",
        "CDghpRrTtUu",
        &[
            "--close-from",
            "--chdir",
            "--group",
            "--host",
            "--prompt",
            "--chroot",
            "--role",
            "--command-timeout",
            "--type",
            "--other-user",
            "--user",
        ],
        0,
    ),
    runner("time", "of", &["--format", "--output"], 0),
    runner("timeout", "ks", &["--kill-after", "--signal"], 1),
    runner("winpty", "", &[], 0),
    runner("wsl", "du", &["--distribution", "--user", "--cd"], 0),
    runner(
        "xargs",
        "adEILnPs",
        &[
            "--arg-file",
            "--delimiter",
            "--max-args",
            "--max-lines",
            "--max-procs",
            "--max-chars",
        ],
        0,
    ),
];

impl RunnerOf {
    fn named(name: &str) -> Option<&'static Self> {
        RUNNERS.iter().find(|runner| runner.name == name)
    }

    /// The words of the command among the words given to this runner.
    fn given<'w>(&self, words: &'w [&'w str]) -> &'w [&'w str] {
        let mut told = self.told;
        let mut at = 0;
        while let Some(word) = words.get(at) {
            if let Some(option) = word.strip_prefix('-') {
                // The command `command` says where a program lies, and runs none.
                if self.name == "command" && option.contains(['v', 'V']) {
                    return &[];
                }
                at += 1 + usize::from(self.takes_the_next(word));
            } else if assigns(word) || self.is_told(word) {
                at += 1;
            } else if told > 0 {
                told -= 1;
                at += 1;
            } else {
                break;
            }
        }
        words.get(at..).unwrap_or_default()
    }

    /// Whether the option `word` takes the word after it.
    fn takes_the_next(&self, word: &str) -> bool {
        if word.starts_with("--") {
            return self.long.contains(&word);
        }
        // Of the letters of one word, the first that takes a word takes the rest of it, if any.
        word.char_indices()
            .skip(1)
            .find(|(_, letter)| self.letters.contains(*letter))
            .is_some_and(|(at, letter)| at + letter.len_utf8() == word.len())
    }

    /// Whether `word`, which is no option by its sign, tells this runner how to run: the title of
    /// a window and the options of Windows for `start`, and the folder of `wsl`.
    fn is_told(&self, word: &str) -> bool {
        match self.name {
            "start" => {
                word.is_empty()
                    || word.contains(' ') && !word.contains(['/', '\\'])
                    || word
                        .strip_prefix('/')
                        .is_some_and(|option| !option.contains(['/', '\\']))
            }
            "wsl" => word == "~",
            _ => false,
        }
    }
}

/// The variables of a text that hold a name of the program of Hive.
#[derive(Default)]
pub(super) struct Variables(BTreeSet<String>);

impl Variables {
    /// Takes what the command of these words assigns.
    pub(super) fn take(&mut self, words: &[&str], dialect: Dialect) {
        match dialect {
            Dialect::Posix => {
                let mut declares = false;
                for word in words {
                    if let Some((name, value)) = word.split_once('=').filter(|_| assigns(word)) {
                        self.hold(name.to_owned(), value);
                    } else if DECLARES.contains(word) {
                        declares = true;
                    } else if !(GRAMMAR.contains(word) || declares && word.starts_with('-')) {
                        return;
                    }
                }
            }
            Dialect::PowerShell => {
                let (name, value) = match *words {
                    [name, "=", value] => (name, value),
                    [assigned, value] if assigned.ends_with('=') => {
                        (assigned.trim_end_matches('='), value)
                    }
                    [assigned] => match assigned.split_once('=') {
                        Some(parts) => parts,
                        None => return,
                    },
                    _ => return,
                };
                if let Some(name) = name.strip_prefix('$') {
                    self.hold(plain(name).to_ascii_lowercase(), value);
                }
            }
            Dialect::Cmd => {}
        }
    }

    fn hold(&mut self, name: String, value: &str) {
        if program(value) == HIVE {
            self.0.insert(name);
        } else {
            self.0.remove(&name);
        }
    }

    /// The program that a word names, as [`program`] does, or Hive's where a variable holds it.
    fn program(&self, word: &str, dialect: Dialect) -> String {
        let held = word.strip_prefix('$').is_some_and(|name| {
            let name = plain(name);
            match dialect {
                Dialect::PowerShell => self.0.contains(&name.to_ascii_lowercase()),
                Dialect::Posix | Dialect::Cmd => {
                    // `${HIVE:-hive}` says what stands there where the variable holds nothing.
                    let (name, instead) = name.split_once(":-").unwrap_or((name, ""));
                    self.0.contains(name) || program(instead) == HIVE
                }
            }
        });
        if held { HIVE.to_owned() } else { program(word) }
    }
}

/// The name of a variable without the braces that a shell may write around it.
fn plain(name: &str) -> &str {
    name.strip_prefix('{')
        .and_then(|name| name.strip_suffix('}'))
        .unwrap_or(name)
}

/// The name of the program that a word names: the last part of its path, in small letters, without
/// `.exe`.
fn program(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.to_ascii_lowercase();
    name.strip_suffix(".exe").map(str::to_owned).unwrap_or(name)
}

/// Whether a word assigns a variable before a command, as a shell of POSIX has it.
pub(super) fn assigns(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        let name = name.strip_suffix('+').unwrap_or(name);
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The command that a simple command runs in the end.
struct Command<'w> {
    /// The name of its program.
    program: String,
    /// The word that names it.
    word: &'w str,
    /// The words before those that the program is given, its own name among them.
    before: &'w [&'w str],
    /// The words that the program is given.
    rest: &'w [&'w str],
    /// Whether another program runs it, as `sudo` does.
    is_run: bool,
}

impl<'w> Command<'w> {
    /// The command of these words, or `None` where they name none, as an assignment alone.
    fn of(words: &'w [&'w str], dialect: Dialect, variables: &Variables) -> Option<Self> {
        let mut left = words;
        let mut is_run = false;
        loop {
            let (word, rest) = named(left)?;
            let program = variables.program(word, dialect);
            match RunnerOf::named(&program) {
                // PowerShell has the word `start` for `Start-Process`. A runner that is given no command
                // is the program itself, as `env`, which then prints what it would give to one.
                Some(runner)
                    if !starts_a_process(&program, dialect)
                        && named(runner.given(rest)).is_some() =>
                {
                    left = runner.given(rest);
                    is_run = true;
                }
                _ => {
                    return Some(Self {
                        program,
                        word,
                        before: &words[..words.len() - rest.len()],
                        rest,
                        is_run,
                    });
                }
            }
        }
    }
}

/// The word that names the program of a command, with the words after it, or `None` where the
/// words name none.
pub(super) fn named<'w>(words: &'w [&'w str]) -> Option<(&'w str, &'w [&'w str])> {
    let mut words = words;
    loop {
        let (first, rest) = words.split_first()?;
        words = match first
            .strip_prefix('$')
            .and_then(|name| name.split_once('='))
        {
            // PowerShell keeps what a command says in a variable: `$said = hive answer 1 yes`.
            Some((_, "")) => rest,
            Some((_, value)) => return Some((value, rest)),
            None if first.starts_with('$') && rest.first() == Some(&"=") => &rest[1..],
            None if GRAMMAR.contains(first) || assigns(first) => rest,
            None => return Some((first, rest)),
        };
    }
}

/// Whether PowerShell keeps in a variable what the command of these words says ([`named`]).
pub(super) fn is_kept(words: &[&str]) -> bool {
    let name = words.first().and_then(|first| first.strip_prefix('$'));
    name.is_some_and(|name| name.contains('=') || words.get(1) == Some(&"="))
}

/// Whether the words of `program` are a text alone, in which a route is no request.
pub(in crate::guard) fn takes_a_text(program: &str) -> bool {
    TEXT_ALONE.contains(&program)
}

/// Whether `program`, given these words, answers an item.
pub(super) fn answers(program: &str, words: &[&str]) -> bool {
    runs_hive(program, words, &[ANSWER])
}

/// Whether `program`, given these words, runs the command `command` of Hive.
pub(in crate::guard) fn runs_hive(program: &str, words: &[&str], command: &[&str]) -> bool {
    match program {
        HIVE => runs(words, command),
        "cargo" => cargo_runs(words, command),
        _ => false,
    }
}

/// The name of the program that these words run, where they name one.
pub(super) fn program_of(
    words: &[&str],
    dialect: Dialect,
    variables: &Variables,
) -> Option<String> {
    Command::of(words, dialect, variables).map(|command| command.program)
}

/// Whether the command of these words, with this around it, in a text at `depth` that is read as `dialect`, is one
/// that `judge` asks about, or runs one.
pub(super) fn judged(
    Words {
        words,
        quotes,
        called,
        around,
    }: Words<'_>,
    dialect: Dialect,
    depth: u8,
    variables: &Variables,
    judge: &dyn Judge,
) -> bool {
    let texts = |words: &[&str]| words.iter().any(|word| judge.text(word));
    let is_a_value =
        dialect == Dialect::PowerShell && !called && matches!(quotes.first(), Some(Some((0, _))));
    let command = match words {
        // `"NAME=$value"` and `"$name = $value"` assign nothing there.
        [word, rest @ ..] if is_a_value && (assigns(word) || is_kept(&words[..1])) => {
            Some(Command {
                program: program(word),
                word,
                before: &words[..1],
                rest,
                is_run: false,
            })
        }
        _ => Command::of(words, dialect, variables),
    };
    let Some(Command {
        program,
        word,
        before,
        rest,
        is_run,
    }) = command
    else {
        let unnamed = Simple {
            around,
            ..Simple::default()
        };
        let has_files = !(around.reads.is_empty() && around.writes.is_empty());
        return has_files && judge.command(&unnamed) || judge.is_open_to("") && texts(words);
    };
    let program = program.as_str();
    // The quotes of the word that names the program, where they stand right before its name.
    let at = before.len() - 1;
    let quoted = quotes.get(at).copied().flatten();
    let value = quoted.filter(|(from, _)| words[at].len() == from + word.len());
    // A program that another one runs is none that PowerShell reads as a value: `sudo 'a'`.
    let is_there = dialect == Dialect::PowerShell && !called && !is_run;
    let command = Simple {
        program,
        words: rest,
        word,
        value: value.filter(|_| is_there).map(|(_, quote)| quote),
        around: Around {
            kept: around.kept || dialect == Dialect::PowerShell && !is_a_value && is_kept(words),
            ..around
        },
    };
    if judge.command(&command) {
        return true;
    }
    let open = judge.is_open_to(program);
    if open && texts(before) {
        return true;
    }
    if READERS.contains(&program) {
        return nested(&rest.join(" "), dialect, depth, judge);
    }
    if starts_a_process(program, dialect) {
        let started = started(rest);
        let started: Vec<&str> = started.iter().map(String::as_str).collect();
        return open && texts(rest)
            || depth < NESTED_MOST
                // PowerShell reads no file with `<`, and what the program prints goes into a window of its own.
                && judged(Words::of(&started), dialect, depth + 1, variables, judge);
    }
    if let Some(shell) = Dialect::of_the_shell(program)
        && let Some(given) = Given::to(program, shell, rest)
    {
        return open && (texts(&rest[..given.from]) || texts(&rest[given.to..]))
            || nested(&given.text, shell, depth, judge);
    }
    open && texts(rest)
}

/// What a command does with the text that it reads from its standard input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Input {
    /// A shell runs it as its commands.
    Run(Dialect),
    /// It is searched, printed, recorded or written into a file.
    Text,
    /// Anything else.
    Other,
}

impl Input {
    /// What the command of these words does with its standard input.
    pub(super) fn of(
        words: &[&str],
        dialect: Dialect,
        variables: &Variables,
        judge: &dyn Judge,
    ) -> Self {
        let Some(command) = Command::of(words, dialect, variables) else {
            return Self::Other;
        };
        let program = command.program.as_str();
        match Dialect::of_the_shell(program) {
            Some(shell) if Given::to(program, shell, command.rest).is_none() => Self::Run(shell),
            _ if program == "tee" || !judge.is_open_to_the_input_of(program, command.rest) => {
                Self::Text
            }
            _ => Self::Other,
        }
    }
}

/// Where the command of these words of a shell of POSIX gives what it reads from its standard input, where that is
/// known to be no shell, and `None` where it is not. It writes to the files `writes`, and the text goes on with
/// `behind`. It is known of two commands alone:
///
/// - `cat`, given nothing else, which writes it into one file. With a pipe behind it some shells give it to both.
/// - Python and Node.js, which take it for their code where they are given no other. What code runs is not read,
///   here as elsewhere.
///
/// Behind another program, as `sudo`, `env` and `xargs`, nothing is known of either.
pub(super) fn keeps_its_input(words: &[&str], writes: &[&str], behind: &str) -> Option<Kept> {
    let (word, given) = named(words)?;
    let is_a_path = |sign: char| sign.is_ascii_alphanumeric() || " _-./\\:~".contains(sign);
    if !word.chars().all(is_a_path) {
        return None;
    }
    let program = program(word);
    if program == "cat" {
        let is_piped = behind.starts_with('|') && !behind.starts_with("||");
        // A shell puts the name of an output in the place of a pattern, `/d?v/std?ut`, and of `{a,/dev/stdout}`.
        let is_a_file = |file: &str| {
            let is_a_pattern =
                file.contains(['*', '?', '[']) || file.replace("${", "").contains('{');
            !is_an_output(file) && !file.contains("$(") && !is_a_pattern
        };
        let is_kept =
            matches!(given, [] | ["-"]) && matches!(writes, [file] if is_a_file(file)) && !is_piped;
        return is_kept.then_some(Kept::InAFile);
    }
    let of_a_version = |sign: char| sign.is_ascii_digit() || sign == '.';
    let is_option = |word: &str| match program.trim_end_matches(of_a_version) {
        "python" => is_of_python(word),
        "py" => {
            let version = word.strip_prefix("-3");
            version.is_some_and(|rest| rest.chars().all(of_a_version)) || is_of_python(word)
        }
        "node" => word.starts_with("--input-type="),
        _ => false,
    };
    let is_known = matches!(
        program.trim_end_matches(of_a_version),
        "python" | "py" | "node"
    );
    // Behind the hyphen stands what the code is given.
    let mut options = given.iter().take_while(|word| **word != "-");
    (is_known && options.all(|word| is_option(word))).then_some(Kept::AsCode)
}

/// Whether `word` is options of Python that take no other word: `-u`, `-Bs`.
fn is_of_python(word: &str) -> bool {
    let options = word.strip_prefix('-');
    options.is_some_and(|options| {
        !options.is_empty() && options.chars().all(|of| "BEIOSsu".contains(of))
    })
}

/// The words after `command`, with its place, where it is the first of `words` after the options,
/// each of which may take the word after it.
pub(in crate::guard) fn after_options<'w>(
    words: &'w [&'w str],
    command: impl Fn(&str) -> bool,
) -> Option<(usize, &'w [&'w str])> {
    let mut option = false;
    for (at, word) in words.iter().enumerate() {
        if command(word) {
            return Some((at, &words[at + 1..]));
        }
        if *word == "--" {
            option = false;
        } else if word.starts_with('-') {
            option = !word.contains('=');
        } else if !std::mem::take(&mut option) {
            return None;
        }
    }
    None
}

/// Whether a program with commands, given these words, runs its command `command`, whose words may each stand
/// after options, and is not asked for its help.
pub(in crate::guard) fn runs(words: &[&str], command: &[&str]) -> bool {
    let mut rest = words;
    for name in command {
        let Some((_, after)) = after_options(rest, |word| word == *name) else {
            return false;
        };
        rest = after;
    }
    let before = &words[..words.len() - rest.len()];
    let own = rest.iter().take_while(|word| **word != "--");
    !before.iter().chain(own).any(|word| HELP.contains(word))
}

/// Whether `cargo`, given these words, runs the command `command` of the program of Hive. A run that names no
/// package and no program is taken for one of this repository.
fn cargo_runs(words: &[&str], command: &[&str]) -> bool {
    let words = match words.split_first() {
        Some((toolchain, rest)) if toolchain.starts_with('+') => rest,
        _ => words,
    };
    let Some((_, rest)) = after_options(words, |word| matches!(word, "run" | "r")) else {
        return false;
    };
    let mut own = rest.iter().take_while(|word| **word != "--");
    while let Some(word) = own.next() {
        let (option, value) = match word.split_once('=') {
            Some((option, value)) => (option, Some(value)),
            None => (*word, None),
        };
        let of_hive = match option {
            "-p" | "--package" | "--bin" => value.or_else(|| own.next().copied()) == Some(HIVE),
            "--example" => false,
            _ => true,
        };
        if !of_hive {
            return false;
        }
    }
    // The words after `--` are the program's own. Without it the first word that is no option of
    // `cargo` begins them.
    let own = rest.iter().position(|word| *word == "--");
    runs(own.map_or(rest, |at| &rest[at + 1..]), command)
}

/// Whether the command of these words, as far as they are read, is the one of PowerShell that
/// starts a program with its words.
pub(super) fn starts(words: &[String]) -> bool {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    named(&words).is_some_and(|(word, _)| starts_a_process(&program(word), Dialect::PowerShell))
}

/// Whether `program` is the command of PowerShell that starts a program with its words.
fn starts_a_process(program: &str, dialect: Dialect) -> bool {
    dialect == Dialect::PowerShell && matches!(program, "start-process" | "saps" | "start")
}

/// The words of the command that `Start-Process` starts, given `words`: its program, and the
/// words of its list of arguments, which a comma or a space parts.
fn started(words: &[&str]) -> Vec<String> {
    let mut file = None;
    let mut list = String::new();
    let mut at = 0;
    while let Some(word) = words.get(at) {
        at += 1;
        let option = word.to_ascii_lowercase();
        let names = |long: &str| option.len() > 1 && long.starts_with(&option);
        let into_list = if !option.starts_with('-') || option.contains(',') {
            at -= 1;
            file.is_some()
        } else if names("-argumentlist") || option == "-args" {
            true
        } else if names("-filepath") {
            false
        } else {
            let alone = ["-wait", "-nonewwindow", "-passthru", "-usenewenvironment"];
            at += usize::from(!alone.iter().any(|long| names(long)));
            continue;
        };
        let Some(value) = words.get(at) else {
            break;
        };
        at += 1;
        if !into_list {
            file = Some(*value);
            continue;
        }
        list.push_str(value);
        // A list goes on after a comma that stands at the end of a word or before the next.
        while let Some(next) = words
            .get(at)
            .filter(|next| list.ends_with(',') || next.starts_with(','))
        {
            list.push_str(next);
            at += 1;
        }
        list.push(' ');
    }
    let words = list.split([',', ' ']).filter(|word| !word.is_empty());
    file.into_iter().chain(words).map(str::to_owned).collect()
}

/// The command that a shell is given with its words.
struct Given {
    text: String,
    /// The first of the words that it was given in.
    from: usize,
    /// The word after the last of them.
    to: usize,
}

impl Given {
    /// The command that `program`, the shell `shell`, is given with `words`, or `None` where it is
    /// given none and reads one from its standard input or from a file.
    fn to(program: &str, shell: Dialect, words: &[&str]) -> Option<Self> {
        let from = match shell {
            Dialect::Posix => {
                let at = posix(words)?;
                return Some(Self {
                    text: words[at].to_owned(),
                    from: at,
                    to: at + 1,
                });
            }
            Dialect::PowerShell => power_shell(program, words)?,
            Dialect::Cmd => {
                1 + words.iter().position(|word| {
                    matches!(
                        word.to_ascii_lowercase().as_str(),
                        "/c" | "/k" | "/r" | "//c" | "//k" | "//r"
                    )
                })?
            }
        };
        Some(Self {
            text: words[from..].join(" "),
            from,
            to: words.len(),
        })
    }
}

/// The place of the command among the words of a shell of POSIX: the first word that is no
/// option, where one of the options is `c`: `-c`, `-lc`. An option may take the word after it, as
/// `-o pipefail`, before the `c`.
fn posix(words: &[&str]) -> Option<usize> {
    let mut asked = false;
    let mut value = false;
    for (at, word) in words.iter().enumerate() {
        if word.starts_with(['-', '+']) {
            asked = asked || (!word.starts_with("--") && word.contains('c'));
            value = word.ends_with(['o', 'O']) || word.ends_with("file");
        } else if !std::mem::take(&mut value) {
            return asked.then_some(at);
        }
    }
    None
}

/// The place of the first word of the command among the words of PowerShell: after any beginning
/// of `-Command`, or, for the PowerShell of Windows, the first word that is no option. The newer
/// one reads that word as the name of a file.
fn power_shell(program: &str, words: &[&str]) -> Option<usize> {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        let option = word.to_ascii_lowercase();
        let named = |long: &str| option.len() > 1 && long.starts_with(&option);
        if named("-command") || option == "/c" {
            // A single hyphen has it read its standard input.
            return (words.get(at + 1) != Some(&"-")).then_some(at + 1);
        }
        if !option.starts_with('-') {
            return (program == "powershell").then_some(at);
        }
        if named("-file") || option == "-ec" || named("-encodedcommand") {
            return None;
        }
        let alone = ["-no", "-sta", "-mta", "-login", "-interactive"];
        at += if alone.iter().any(|alone| option.starts_with(alone)) {
            1
        } else {
            2
        };
    }
    None
}
