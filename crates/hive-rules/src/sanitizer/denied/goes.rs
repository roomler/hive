//! Where what a command prints goes, as far as its text says it: a command shows nothing whose output a file takes.
//!
//! A shell writes it so with `>`, which the reader of commands tells. PowerShell has commands for it at the end of
//! a pipe, and they are the way to change a file and to load one there: `(Get-Content .env) -replace 'a', 'b' |
//! Set-Content .env`, and `Get-Content .env | ForEach-Object { ... SetEnvironmentVariable(...) }`. No other pipe is
//! followed.

use super::Ran;

/// The files that are the terminal, or what the command prints to.
const SHOWN: [&str; 8] = [
    "-",
    "/dev/stderr",
    "/dev/stdout",
    "/dev/tty",
    "/dev/fd/1",
    "/dev/fd/2",
    "con",
    "con:",
];

/// The commands of PowerShell that give what a file holds to a pipe.
const READS: [&str; 4] = ["cat", "gc", "get-content", "type"];

/// The commands of PowerShell that write what a pipe gives them into a file.
const WRITES: [&str; 5] = ["ac", "add-content", "out-file", "sc", "set-content"];

/// The commands of PowerShell that do something with each line.
const FOR_EACH: [&str; 3] = ["%", "foreach", "foreach-object"];

/// What shows a line in the middle of a pipe, in small letters.
const SHOWS: [&str; 6] = [
    "-passthru",
    "echo",
    "out-host",
    "tee",
    "write-host",
    "write-output",
];

/// The most bytes of a pipe that are read to see where it ends, since one can be asked about at each of its commands.
const PIPE_MOST: usize = 4 * 1024;

/// Whether a file takes what `ran` prints. Of several the last one does.
pub(super) fn into_a_file(ran: Ran<'_>) -> bool {
    let last = ran.writes.last().map(|file| file.to_lowercase());
    last.is_some_and(|file| !SHOWN.contains(&file.as_str()))
}

/// Whether a pipe of PowerShell puts what `ran` reads of a file into a file, or into the environment, and shows
/// nothing of it.
pub(super) fn is_put_away(ran: Ran<'_>) -> bool {
    if !READS.contains(&ran.program) {
        return false;
    }
    ends_in(ran, |last| {
        let first = first_word(last);
        WRITES.contains(&first)
            || FOR_EACH.contains(&first) && last.contains("setenvironmentvariable")
    })
}

/// Whether a pipe of PowerShell gives what `ran` prints to a file, to nobody, or to a program that says itself that it
/// takes a secret in: `docker login --password-stdin`.
pub(super) fn is_taken_in(ran: Ran<'_>) -> bool {
    let takes_one = |word: &str| ["--password-stdin", "--with-token"].contains(&word);
    ends_in(ran, |last| {
        let first = first_word(last);
        WRITES.contains(&first) || first == "out-null" || last.split_whitespace().any(takes_one)
    })
}

/// Whether the pipe behind `ran` ends in a command that `is`, in small letters, and shows nothing before.
fn ends_in(ran: Ran<'_>, is: impl Fn(&str) -> bool) -> bool {
    let read = &ran.behind[..ran.behind.floor_char_boundary(PIPE_MOST)];
    let (pipe, last) = pipe(read);
    let is_cut = read.len() < ran.behind.len() && pipe.len() == read.len();
    let pipe = pipe.to_lowercase();
    !is_cut && !SHOWS.iter().any(|word| pipe.contains(word)) && is(&last.to_lowercase())
}

/// The first word of a command, without quotes and without its folder.
fn first_word(command: &str) -> &str {
    let mut words = command.split(|sign: char| sign.is_whitespace() || matches!(sign, '{' | '('));
    let word = words.find(|word| !word.is_empty()).unwrap_or_default();
    let word = word.trim_matches(['"', '\'']);
    word.rsplit(['/', '\\']).next().unwrap_or(word)
}

/// The rest of the pipe in which a command stands whose text goes on with `behind`, and the last command of it. It
/// is empty where the command ends no pipe. A parenthesis that closes is passed over, since the command can stand
/// in one: `(Get-Content a) -replace 'b', 'c' | Set-Content a`.
fn pipe(behind: &str) -> (&str, &str) {
    let mut open = 0_usize;
    let mut quote = None;
    let mut last = None;
    let mut end = behind.len();
    let mut signs = behind.char_indices().peekable();
    while let Some((at, sign)) = signs.next() {
        if let Some(begun) = quote {
            if sign == begun {
                quote = None;
            } else if (begun, sign) == ('"', '`') {
                signs.next();
            }
            continue;
        }
        let begins =
            |last: Option<usize>| last.is_some_and(|from| behind[from..at].trim().is_empty());
        match sign {
            '`' => {
                signs.next();
            }
            '"' | '\'' => quote = Some(sign),
            '(' | '{' => open += 1,
            ')' => open = open.saturating_sub(1),
            '}' if open > 0 => open -= 1,
            '|' if open == 0 && signs.next_if(|(_, next)| *next == '|').is_none() => {
                last = Some(at + 1);
            }
            // The line after the sign of a pipe goes on with it.
            '\n' if open == 0 && begins(last) => {}
            '|' | '&' | ';' | '\n' | '}' if open == 0 => {
                end = at;
                break;
            }
            _ => {}
        }
    }
    last.map_or(("", ""), |from| (&behind[..end], &behind[from..end]))
}
