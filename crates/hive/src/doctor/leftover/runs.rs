//! What the text of a command says of a program of the list. No shell is read here, since a line can
//! say one thing in more ways than a reader of it knows. Two questions are answered, and each errs to
//! its safe side:
//!
//! - **Is the program seen?** ([`names`]) Its file name stands as a word anywhere in the text, whatever
//!   path stands before it and whatever is done with it. One seen too often costs the person a look.
//! - **Is the command that program and nothing else?** ([`only_script`]) Only one plain form is: a known
//!   interpreter, one script, and options that name nothing. An advice to take the entry out can rest
//!   on that alone.
//!
//! Nothing is run and no file is opened.

/// The interpreters of the plain form, each of which runs the script that is its first word.
const INTERPRETERS: [&str; 11] = [
    "node", "bun", "python", "python3", "ruby", "perl", "php", "bash", "sh", "zsh", "pwsh",
];

/// The other programs that run the program of someone else.
const RUNNERS: [&str; 14] = [
    "deno",
    "tsx",
    "py",
    "npx",
    "uv",
    "uvx",
    "env",
    "cmd",
    "powershell",
    "fish",
    "dash",
    "ksh",
    "start",
    "winpty",
];

/// The signs of a shell, any of which can make another command of a line.
const SIGNS: &str = "&|;<>()$%~`\"'*?[]{}!#^,@";

/// A path with `/`, one between two names, as `C:\\x` is `C:\x` once a shell read it.
fn plain(path: &str) -> String {
    let mut plain = String::with_capacity(path.len());
    for sign in path.chars() {
        let sign = if sign == '\\' { '/' } else { sign };
        if sign != '/' || !plain.ends_with('/') {
            plain.push(sign);
        }
    }
    plain
}

/// The file name of a program, without its ending and in small letters.
fn name(mark: &str) -> String {
    let mark = plain(mark).to_lowercase();
    let file = mark.rsplit('/').next().unwrap_or_default();
    match file.rsplit_once('.') {
        Some((name, _)) if !name.is_empty() => name.to_owned(),
        _ => file.to_owned(),
    }
}

/// Whether the file name of the program that `mark` names stands as a word in one of the texts, with
/// any ending or none. A shell drops quotes and signs of escape, so the text is read without them too.
pub fn names(texts: &[&str], mark: &str) -> bool {
    let name = name(mark);
    let in_a_name = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let stands_in = |text: &str| {
        text.match_indices(&name).any(|(at, _)| {
            !text[..at].ends_with(in_a_name) && !text[at + name.len()..].starts_with(in_a_name)
        })
    };
    texts.iter().any(|text| {
        let text = text.to_lowercase();
        stands_in(&text) || stands_in(&text.replace(['"', '\'', '^', '`', '\\'], ""))
    })
}

/// The path of the script that a command runs, where it is the plain form and nothing else runs:
/// `node /x/old.mjs --quiet`, or `node "/a folder/old.mjs"`. With `args` no shell reads the command,
/// which is the interpreter alone.
pub fn only_script(command: &str, args: Option<&[&str]>) -> Option<String> {
    let (program, path, options) = match args {
        Some(args) => {
            let (path, options) = args.split_first()?;
            (command, *path, options.to_vec())
        }
        None => {
            let (program, rest) = command.split_once(' ')?;
            let quote = rest.chars().next().filter(|sign| "\"'".contains(*sign));
            let (path, options) = match quote {
                Some(quote) => rest[1..].split_once(quote)?,
                None => rest.split_at(rest.find(' ').unwrap_or(rest.len())),
            };
            let is_whole = options.is_empty() || options.starts_with(' ');
            let options = options.split(' ').filter(|word| !word.is_empty());
            is_whole.then_some((program, path, options.collect()))?
        }
    };
    let is_a_path = !path.is_empty()
        && !path.starts_with('-')
        && path.trim() == path
        && !path.contains(|sign: char| sign.is_control() || SIGNS.contains(sign));
    // An option that holds a value or a dot can name a file or a program.
    let is_an_option = |word: &&str| {
        word.starts_with('-')
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    (INTERPRETERS.contains(&program) && is_a_path && options.iter().all(is_an_option))
        .then(|| plain(path))
}

/// Whether a path that [`only_script`] gave is the one that a mark names: the same, or one that
/// ends in it, from a whole name on.
pub fn is_the_mark(path: &str, mark: &str) -> bool {
    let mark = plain(mark);
    path.strip_suffix(mark.as_str())
        .is_some_and(|before| before.is_empty() || before.ends_with('/'))
}

/// Why a name of a program tells no tool, where it does not: it is empty, or it names a program that
/// runs others, or Hive. A path of Windows in double quotes of TOML holds a tab for its `\t`.
pub(super) fn tells_nothing(mark: &str) -> Option<&'static str> {
    if mark.contains(char::is_control) {
        return Some("which holds a control sign: write the path with / or in single quotes");
    }
    if mark.trim() != mark || mark.is_empty() || mark.ends_with(['/', '\\']) {
        return Some("which is no name of a file");
    }
    // The version of an interpreter is a part of its name, as in `python3.12`.
    let name = name(mark);
    let short = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    if name == "hive" {
        return Some("which is Hive's own");
    }
    [name.as_str(), short]
        .iter()
        .any(|name| INTERPRETERS.contains(name) || RUNNERS.contains(name))
        .then_some("which runs the programs of many tools: name the script")
}
