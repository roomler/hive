//! Whose an entry of a settings file is: which hook and which status line are Hive's.
//!
//! **What counts.** An entry is Hive's where the program that it runs is Hive and the words after
//! the program are those that setup writes. The words alone show nothing: another tool may name its
//! own command `hook claude-code`, and such a hook is the person's.
//!
//! | The entry | It is Hive's where |
//! |---|---|
//! | a hook in the form with no shell | its `command` is Hive's program, and its `args` are `hook claude-code`, with a home after `--home` or without |
//! | a hook or a status line that a shell reads | the line is Hive's program as one word, those words, and nothing else |
//! | a hook of the type `http` | it posts to `http://127.0.0.1:<port>`, at the path of this harness's hooks, with a header `Authorization` of `Bearer` and a key of the form that the daemon draws |
//!
//! **Hive's program** is a file with the name `hive`, or `hive.exe`, in any case where the system
//! reads names so (Windows and macOS). A file with another name is Hive's program where the caller
//! says so: the binary that runs, or the one that the record of setup holds
//! ([`Record::programs`]), since setup writes the path of the binary that runs it, whatever its name.
//!
//! **One word.** Setup writes the program bare where its path is plain, in single quotes for a
//! POSIX shell, and in single quotes after `&` for PowerShell, and has written no other form. A
//! person who writes the line by hand may take double quotes, which hold one word as well. A line
//! with anything before the program, such as a wrapper or a variable that is set for it, with a word
//! that is quoted in parts, or with anything after the words, is not Hive's.
//!
//! **An entry that looks like Hive's and is not** ([`like_hives`]) stays byte for byte, and setup
//! and undo say where it stands. It may run Hive's program all the same, inside a wrapper or a line
//! of several commands ([`wraps_hive`]), so whoever takes the program away asks that as well. One of
//! them setup does not go past: a status line that runs `hive statusline` in a form that is not
//! Hive's ([`runs_hives_line`]), or that names the key of the profile ([`names_profile`]). Setup
//! keeps the command of the person's status line and Hive's status line runs it, so this one would
//! start itself without end.

use hive_core::id::ProfileKey;
use hive_core::place::System;
use serde_json::Value;

use super::json;
use super::{
    HOME_WORD, HOOK_ARGS, HOOK_PATH, HOOKS, LAUNCHED_WORD, Record, STATUS_LINE, STATUS_WORDS, Shell,
};
use crate::hooks::point::HookPoint;

/// The names of Hive's program.
const NAMES: [&str; 2] = ["hive", "hive.exe"];

/// Whether `program` is Hive's program on `system`: by the name of its file, or as one of
/// `programs`.
fn is_hives_program(program: &str, programs: &[&str], system: System) -> bool {
    let spelled = |path: &str| {
        let path = match system {
            System::Windows => path.replace('\\', "/"),
            _ => path.to_owned(),
        };
        match system {
            System::Linux => path,
            _ => path.to_lowercase(),
        }
    };
    let program = spelled(program);
    let name = program.rsplit('/').next().unwrap_or_default();
    NAMES.contains(&name)
        || programs
            .iter()
            .any(|known| !known.is_empty() && spelled(known) == program)
}

/// The first word of a line as `shell` reads it, and what follows it: a bare word, or one that
/// stands in quotes whole. `None` for a word of another form, such as one that is quoted in parts,
/// and for a sign that the shell acts on.
fn first_word(line: &str, shell: Shell) -> Option<(String, &str)> {
    let mut word = String::new();
    let rest = if let Some(mut rest) = line.strip_prefix('\'') {
        // A quote inside the quotes, as `status_line_command` writes it.
        let escaped = match shell {
            Shell::Posix => "\\''",
            Shell::PowerShell => "'",
        };
        loop {
            let (inside, after) = rest.split_once('\'')?;
            word.push_str(inside);
            match after.strip_prefix(escaped) {
                Some(after) => {
                    word.push('\'');
                    rest = after;
                }
                None => break after,
            }
        }
    } else if let Some(rest) = line.strip_prefix('"') {
        let (inside, after) = rest.split_once('"')?;
        // A command inside the quotes would run, and an escaped quote does not end them.
        if inside.contains('`') || inside.contains("$(") || inside.ends_with('\\') {
            return None;
        }
        word.push_str(inside);
        after
    } else {
        let end = line.find(char::is_whitespace).unwrap_or(line.len());
        let (bare, after) = line.split_at(end);
        // What a shell acts on, and `=`, which makes a word before the program a variable.
        if bare.contains(|c: char| ";|&<>(){}'\"`=*?[]!#^".contains(c)) {
            return None;
        }
        word.push_str(bare);
        after
    };
    let ended = rest.is_empty() || rest.starts_with(char::is_whitespace);
    (ended && !word.is_empty()).then_some((word, rest))
}

/// The words of a line as `shell` reads them, the program first: `None` where one of them has a
/// form that [`first_word`] does not read.
fn words_of(line: &str, shell: Shell) -> Option<Vec<String>> {
    let mut rest = line.trim();
    let mut words = Vec::new();
    while !rest.is_empty() {
        let (word, after) = first_word(rest, shell)?;
        words.push(word);
        rest = after.trim_start();
        // A line end begins another command.
        if after[..after.len() - rest.len()].contains(['\n', '\r']) {
            return None;
        }
    }
    Some(words)
}

/// Whether a shell that reads the line runs Hive's program with words that `ours` takes, and
/// nothing else.
fn runs(line: &str, programs: &[&str], system: System, ours: impl Fn(&[&str]) -> bool) -> bool {
    let line = line.trim();
    let read: Vec<Option<Vec<String>>> = match line.strip_prefix('&') {
        Some(called) => vec![words_of(called, Shell::PowerShell)],
        // PowerShell runs a quoted program only after `&`, and a bare one as a POSIX shell does,
        // where the quotes of the home alone tell the two apart.
        None if line.starts_with(['\'', '"']) => vec![words_of(line, Shell::Posix)],
        None => vec![
            words_of(line, Shell::Posix),
            words_of(line, Shell::PowerShell),
        ],
    };
    read.into_iter().flatten().any(|words| {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        words.split_first().is_some_and(|(program, words)| {
            is_hives_program(program, programs, system) && ours(words)
        })
    })
}

/// Whether the words after the binary are those of Hive's hook: [`HOOK_ARGS`], and a home after
/// [`HOME_WORD`] where setup names one.
fn hook_words(words: &[&str]) -> bool {
    match words.strip_prefix(&HOOK_ARGS[..]) {
        Some([]) => true,
        Some([word, _home]) => *word == HOME_WORD,
        _ => false,
    }
}

/// Whether the words after the binary are those of Hive's status line: the key of a profile, and a
/// home after [`HOME_WORD`] where setup names one.
fn status_words(words: &[&str]) -> bool {
    let mut own = STATUS_WORDS.split_whitespace();
    let (Some(command), Some(option)) = (own.next(), own.next()) else {
        return false;
    };
    match words {
        [first, second, key, home @ ..] => {
            *first == command
                && *second == option
                && ProfileKey::try_from((*key).to_owned()).is_ok()
                && (home.is_empty() || matches!(home, [word, _home] if *word == HOME_WORD))
        }
        _ => false,
    }
}

/// The characters of a key that the daemon draws for the hooks: 32 bytes in base64url.
const KEY_LENGTH: usize = 43;

/// Whether a hook of the type `http` is of the form that setup writes: the address of the daemon on
/// this machine with the path of this harness's hooks, and the key in the header `Authorization`.
/// Another tool may listen on this machine at the same path, and holds no key of that form.
fn posts_to_hive(handler: &Value) -> bool {
    let port = handler.get("url").and_then(Value::as_str).and_then(|url| {
        url.strip_prefix("http://127.0.0.1:")?
            .strip_suffix(HOOK_PATH)
    });
    let key = handler.get("headers").and_then(|headers| {
        headers
            .get("Authorization")?
            .as_str()?
            .strip_prefix("Bearer ")
    });
    port.is_some_and(|port| {
        port.bytes().all(|byte| byte.is_ascii_digit()) && port.parse::<u16>().is_ok()
    }) && key.is_some_and(|key| {
        key.len() == KEY_LENGTH
            && key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
    })
}

/// Whether a status line command may be Hive's, whatever program it runs: after
/// ` statusline --profile ` it holds a key of a profile and nothing else, or a key and the home
/// after ` --home `. It is wide on purpose ([`is_hive_handler`]).
pub fn is_hive_status_line(command: &str) -> bool {
    let line = command.trim_end();
    let home_tail = format!(" {HOME_WORD} ");
    line.match_indices(STATUS_WORDS).any(|(at, words)| {
        let rest = &line[at + words.len()..];
        let key = rest.split_once(&home_tail).map_or(rest, |(key, _)| key);
        ProfileKey::try_from(key.to_owned()).is_ok()
    }) || is_hives_own_status_line(command, &[])
}

/// Whether a status line command is Hive's own (the module doc), where Hive's program may also be
/// one of `programs`.
pub fn is_hives_own_status_line(command: &str, programs: &[&str]) -> bool {
    is_line_on(command, programs, System::here())
}

/// [`is_hives_own_status_line`] on `system`.
pub(super) fn is_line_on(command: &str, programs: &[&str], system: System) -> bool {
    runs(command, programs, system, status_words)
}

/// Whether a handler of a hook may be Hive's, whatever program it runs: a command whose `args` are
/// the words of Hive's hook, a command of the form with a shell whose last words are those, or a
/// hook of the type `http` that posts to the path of Hive's hooks. It is wide on purpose, for a
/// reader that keeps the program of Hive where a hook may run it: one hook too many costs nothing
/// there. What writes to the settings asks [`is_hives_own_handler`], and what has to know each hook
/// that runs Hive's program asks [`wraps_hive`] too.
pub fn is_hive_handler(handler: &Value) -> bool {
    let text = |key: &str| handler.get(key).and_then(Value::as_str);
    let ends = match (text("type"), handler.get("args")) {
        (Some("command"), Some(args)) => args_of(args).is_some_and(|words| hook_words(&words)),
        (Some("command"), None) => text("command").is_some_and(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            (0..words.len()).any(|at| hook_words(&words[at..]))
        }),
        (Some("http"), _) => text("url").is_some_and(|url| url.ends_with(HOOK_PATH)),
        _ => false,
    };
    ends || is_hives_own_handler(handler, &[])
}

/// Whether a handler of a hook is Hive's own (the module doc), whatever home it names, where Hive's
/// program may also be one of `programs`.
pub fn is_hives_own_handler(handler: &Value, programs: &[&str]) -> bool {
    is_handler_on(handler, programs, System::here())
}

/// [`is_hives_own_handler`] on `system`.
pub(super) fn is_handler_on(handler: &Value, programs: &[&str], system: System) -> bool {
    let text = |key: &str| handler.get(key).and_then(Value::as_str);
    match (text("type"), handler.get("args")) {
        (Some("command"), Some(args)) => {
            text("command").is_some_and(|program| is_hives_program(program, programs, system))
                && args_of(args).is_some_and(|words| hook_words(&words))
        }
        (Some("command"), None) => {
            text("command").is_some_and(|line| runs(line, programs, system, hook_words))
        }
        (Some("http"), _) => posts_to_hive(handler),
        _ => false,
    }
}

/// The `args` of a handler, where they are a list of texts.
fn args_of(args: &Value) -> Option<Vec<&str>> {
    args.as_array()?.iter().map(Value::as_str).collect()
}

/// Whether a handler of a hook ends in the words of Hive's hook, or in the path that it posts to,
/// whatever it runs and wherever it posts. Every handler of Hive's does, and one of another program
/// may.
pub(super) fn looks_like_hives_handler(handler: &Value) -> bool {
    let text = |key: &str| handler.get(key).and_then(Value::as_str);
    match (text("type"), handler.get("args")) {
        (Some("command"), Some(args)) => args_of(args).is_some_and(|words| ends_in(&words)),
        (Some("command"), None) => text("command").is_some_and(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            ends_in(&words)
        }),
        (Some("http"), _) => text("url").is_some_and(|url| url.ends_with(HOOK_PATH)),
        _ => false,
    }
}

/// Whether the last of these words are those of Hive's hook, or those and a home after
/// [`HOME_WORD`], which stands in several words where its path holds a space.
fn ends_in(words: &[&str]) -> bool {
    (0..words.len()).any(|at| match words[at..].strip_prefix(&HOOK_ARGS[..]) {
        Some([]) => true,
        Some([word, home @ ..]) => {
            *word == HOME_WORD && home.last().is_some_and(|last| *last != LAUNCHED_WORD)
        }
        None => false,
    })
}

/// The words of a text without the signs that a shell acts on: what a line may run or name, in
/// whatever form it does.
fn loose_words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| c.is_whitespace() || "'\"`;|&<>()=".contains(c))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
}

/// The words that a line may run or name: the program whole where the line reads as plain words, so
/// that a folder of its path is no word, and everything else as [`loose_words`].
fn named_words(line: &str) -> Vec<String> {
    let line = line.trim();
    let read = match line.strip_prefix('&') {
        Some(called) => words_of(called, Shell::PowerShell),
        None => words_of(line, Shell::Posix),
    };
    match read {
        Some(words) => {
            let mut words = words.into_iter();
            let program = words.next();
            program
                .into_iter()
                .chain(words.flat_map(|word| loose_words(&word).collect::<Vec<_>>()))
                .collect()
        }
        None => loose_words(line).collect(),
    }
}

/// The words from Hive's program on, where one of `words` is it.
fn from_hives_program<'w>(words: &'w [String], programs: &[&str]) -> Option<&'w [String]> {
    words
        .iter()
        .position(|word| is_hives_program(word, programs, System::here()))
        .map(|at| &words[at..])
}

/// Whether a handler is not Hive's and runs Hive's program with the words of Hive's hook all the
/// same: in a wrapper, in a line of several commands, or in a word that is quoted in parts. It errs
/// towards Hive, for a caller that would take the program away under such a hook.
pub fn wraps_hive(handler: &Value, programs: &[&str]) -> bool {
    if handler.get("type").and_then(Value::as_str) != Some("command")
        || is_hives_own_handler(handler, programs)
    {
        return false;
    }
    let command = handler.get("command").and_then(Value::as_str);
    let words: Vec<String> = match handler.get("args").and_then(args_of) {
        Some(args) => command
            .map(str::to_owned)
            .into_iter()
            .chain(args.into_iter().flat_map(loose_words))
            .collect(),
        None => command.map(named_words).unwrap_or_default(),
    };
    from_hives_program(&words, programs).is_some_and(|words| {
        words
            .windows(HOOK_ARGS.len())
            .any(|words| words == HOOK_ARGS)
            && !words.iter().any(|word| word == LAUNCHED_WORD)
    })
}

/// Whether a status line command runs `hive statusline` with the key of a profile somewhere in it:
/// Hive's own does, and so does a line that wraps it. Without a key it runs no kept command.
pub fn runs_hives_line(command: &str, programs: &[&str]) -> bool {
    let words = named_words(command);
    let own = STATUS_WORDS.split_whitespace().next();
    from_hives_program(&words, programs).is_some_and(|words| {
        let line = words.iter().position(|word| Some(word.as_str()) == own);
        line.is_some_and(|line| {
            words[line..]
                .iter()
                .any(|word| ProfileKey::try_from(word.clone()).is_ok())
        })
    })
}

/// Whether a status line command names the key of the profile that `own`, the command of Hive's
/// status line there, names. The key is Hive's alone, so such a line is Hive's in some form, whatever
/// the program in it is called.
pub fn names_profile(command: &str, own: &str) -> bool {
    own.split_once(STATUS_WORDS)
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .is_some_and(|key| command.contains(key))
}

/// An entry of a settings file that looks like Hive's and is not.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LooksAlike {
    /// Where it stands: `hooks.<point>`, or `statusLine`.
    pub place: String,
    /// Whether it runs Hive's program all the same ([`wraps_hive`], [`runs_hives_line`]).
    pub wraps: bool,
}

/// The entries of a settings file that look like Hive's and are not: each handler that
/// ends in the words of Hive's hook or wraps its program, and a status line that does so with those
/// of Hive's, where neither is Hive's own. Empty where the file does not read as JSON.
pub fn like_hives(text: &[u8], programs: &[&str]) -> Vec<LooksAlike> {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let Ok(root) = serde_json::from_slice::<Value>(text) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let points = root.get(HOOKS).and_then(Value::as_object);
    for (point, groups) in points.into_iter().flatten() {
        let handlers = groups
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten();
        found.extend(
            handlers
                .filter(|handler| {
                    (looks_like_hives_handler(handler) || wraps_hive(handler, programs))
                        && !is_hives_own_handler(handler, programs)
                })
                .map(|handler| LooksAlike {
                    place: format!("{HOOKS}.{}", point.escape_debug()),
                    wraps: wraps_hive(handler, programs),
                }),
        );
    }
    let line = root
        .get(STATUS_LINE)
        .and_then(|line| line.get("command"))
        .and_then(Value::as_str);
    if let Some(line) = line.filter(|line| {
        (is_hive_status_line(line) || runs_hives_line(line, programs))
            && !is_hives_own_status_line(line, programs)
    }) {
        found.push(LooksAlike {
            place: STATUS_LINE.to_owned(),
            wraps: runs_hives_line(line, programs),
        });
    }
    found.dedup();
    found
}

impl Record {
    /// The program that the hooks of setup run, as the record holds it, or none. Setup adds its group
    /// at the end of the list of each point, so the last group of a list in the file as setup left it
    /// is Hive's, and at the start of a session it is a command in every form. No other point is read:
    /// a setup of another build may not have written there.
    pub fn programs(&self) -> Vec<String> {
        let handler = || {
            let root = json::read(&self.after).ok()?;
            let hooks = root.named(HOOKS).next()?;
            let list = hooks.value.named(HookPoint::SessionStart.name()).next()?;
            let group = json::value_at(&self.after, &list.value.items()?.last()?.span)?;
            group.get("hooks")?.get(0).cloned()
        };
        handler()
            .filter(|handler| {
                let words = handler.get("args").and_then(args_of);
                words.is_some_and(|words| hook_words(&words))
            })
            .and_then(|handler| handler.get("command")?.as_str().map(str::to_owned))
            .into_iter()
            .collect()
    }
}
