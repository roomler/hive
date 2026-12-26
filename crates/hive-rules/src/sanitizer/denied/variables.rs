//! The commands that print a variable whose name says that it holds a secret: `echo "$DB_PASSWORD"`.
//!
//! That is how a session looks whether one is set, and the value is masked in what it gives only where the vault
//! has it or its form is known. What says no more than whether it is set, or how long it is, passes, and so does
//! what gives it to a file or to a program that prints nothing of it.
//!
//! **In PowerShell the place decides**, since it prints each value that nothing takes ([`Place`]). The variable is
//! refused where a statement begins with it, with a string that holds it, or with a parenthesis or a `$( )` that
//! does, whatever follows, and anywhere among the words of a command that prints. It passes where a variable takes
//! the value, a condition asks it, an operator alone says yes or no about it, or another program is given it.

use super::goes::{into_a_file, is_taken_in};
use super::programs::shows_what_it_reads;
use super::{Place, Quote, Ran};
use crate::guard::answers::commands::{Dialect, first_program, names_a_command};

/// The programs that print their words.
const PRINTS: [&str; 5] = ["echo", "print", "printf", "write", "write-output"];

/// The commands of PowerShell that print their words past every pipe and every variable.
const TELLS: [&str; 6] = [
    "write-debug",
    "write-error",
    "write-host",
    "write-information",
    "write-verbose",
    "write-warning",
];

/// The operators of PowerShell that say yes or no about the value before them.
const ASKS: [&str; 6] = ["eq", "like", "match", "ne", "notlike", "notmatch"];

/// The end of the method of .NET that gives a variable, in small letters.
const GETS: &str = "::getenvironmentvariable";

/// The form in which `ran` prints a variable of a secret, or `None` where it prints none. It holds no word of the
/// call.
pub(super) fn prints_a_secret(ran: Ran<'_>) -> Option<String> {
    let form = form(ran)?;
    let is_told = ran.value.is_none() && TELLS.contains(&ran.program);
    let is_taken = || {
        ran.kept
            || into_a_file(ran)
            || if ran.place == Place::Untold {
                goes_to_one_that_prints_nothing(ran.behind)
            } else {
                is_taken_in(ran)
            }
    };
    (is_told || !is_taken()).then_some(form)
}

/// The form in which `ran` gives a variable of a secret back, whatever takes it then.
fn form(ran: Ran<'_>) -> Option<String> {
    let Ran { program, words, .. } = ran;
    let prints = ran.value.is_none() && prints_its_words(program);
    if prints && words.iter().any(|word| holds_a_secret(word)) {
        return Some(format!("{program} $NAME"));
    }
    let shows = program.is_empty() || shows_what_it_reads(program);
    if shows && ran.given.iter().any(|text| holds_a_secret(text)) {
        return Some(format!("{program} <<< $NAME"));
    }
    if ["declare", "typeset"].contains(&program) {
        let prints = |word: &&str| word.starts_with('-') && word.contains('p');
        let is_named = |word: &&str| !word.starts_with('-') && is_of_a_secret(word);
        if words.iter().any(prints) && words.iter().any(is_named) {
            return Some(format!("{program} -p NAME"));
        }
    }
    if is_printed_by_its_place(ran) {
        return Some("$env:NAME".to_owned());
    }
    if is_the_method_printed(ran) {
        let given = ran.behind.strip_prefix('(')?;
        let name = given.split([',', ')']).next().unwrap_or_default();
        let name = name.trim().trim_matches(['"', '\'']);
        return is_of_a_secret(name).then(|| "GetEnvironmentVariable".to_owned());
    }
    None
}

/// Whether PowerShell prints what the method of .NET gives that is the last word of `ran`, whose parenthesis comes
/// next. It is the only one of a statement, or stands behind an operator in what is printed.
fn is_the_method_printed(ran: Ran<'_>) -> bool {
    let is_it = |word: &&str| word.to_lowercase().ends_with(GETS);
    match ran.place {
        Place::Statement => ran.program.ends_with(GETS) && !says_yes_or_no(ran),
        Place::Printed => is_it(ran.words.last().unwrap_or(&ran.word)) && !says_yes_or_no(ran),
        Place::Given => is_it(ran.words.last().unwrap_or(&ran.word)),
        Place::Untold | Place::Kept | Place::Elsewhere => false,
    }
}

/// Whether the words of `ran` are one value of PowerShell that says no more than yes or no of what they name:
/// `$null -ne $env:NAME`, `-not $env:NAME` and `[bool]$env:NAME`. More words than an operator takes are read as
/// something else, as in `$env:NAME -ne $null ? $env:NAME : 'a'`, and so are two values without a blank between them.
fn says_yes_or_no(ran: Ran<'_>) -> bool {
    let is_one = |word: &str| word.matches('$').count() < 2 && !word.contains(',');
    let first = ran.word.to_lowercase();
    is_one(ran.word)
        && ran.words.iter().all(|word| is_one(word))
        && match ran.words {
            [] => ran.value.is_none() && (first.starts_with("[bool]") || first.starts_with('!')),
            [_] => ["[bool]", "-not", "!"].contains(&first.as_str()),
            [operator, _] => asks(operator) && !can_be_a_list(ran, &first),
            _ => false,
        }
        && !chooses_a_secret(ran)
}

/// Whether the value before an operator, `first` in small letters, can be a list. Of one the operator says no yes or
/// no and gives back what it finds: `$passwords -ne ''`, `[string[]]$env:NAME -ne ''` and `$env:NAME[0..9] -ne ''`.
/// A variable of the environment, `$null` and a string are none, and of any other nobody can say it.
fn can_be_a_list(ran: Ran<'_>, first: &str) -> bool {
    if ran.value.is_some() {
        return first.ends_with(']');
    }
    let first = first.strip_prefix("[string]").unwrap_or(first);
    let braced = first.strip_prefix("${env:");
    let name = braced.map_or_else(
        || first.strip_prefix("$env:"),
        |name| name.strip_suffix('}'),
    );
    let is_one = name.is_some_and(|name| name.chars().all(is_of_a_name));
    !(is_one || first == "$null")
}

/// The most bytes behind a value that are read for a choice, since one can be asked about at each value of a line.
const CHOICE_MOST: usize = 4 * 1024;

/// Whether what `ran` says only chooses, further on in its line, between two values that can give a secret:
/// `($env:NAME -ne $null) ? $env:NAME : 'a'`. The sign stands by itself there, so that of an address,
/// `https://a.example/?key=$env:NAME`, is none, and neither is `| ? { ... }`, a command. What nobody read to the end
/// of the line counts as such a choice.
fn chooses_a_secret(ran: Ran<'_>) -> bool {
    let gives = |text: &str| holds_a_secret(text) || text.to_lowercase().contains(GETS);
    let read = &ran.behind[..ran.behind.floor_char_boundary(CHOICE_MOST)];
    // A value in the next line begins a statement there, and is judged as one.
    let line = read.split('\n').next().unwrap_or_default();
    if line.len() == read.len() && read.len() < ran.behind.len() {
        return true;
    }
    let is_a_choice = |at: &usize| {
        let before = &line[..*at];
        let stands = before.ends_with(|sign: char| {
            sign.is_whitespace() || matches!(sign, ')' | ']' | '}' | '"' | '\'')
        });
        stands && !before.trim_end().ends_with('|')
    };
    let mut signs = line.match_indices('?').map(|(at, _)| at);
    signs.find(is_a_choice).is_some_and(|at| gives(&line[at..]))
}

/// Whether `word` is an operator of PowerShell that says yes or no about the value before it: `-ne`, `-cmatch`.
fn asks(word: &str) -> bool {
    let word = word.to_lowercase();
    let operator = word.strip_prefix('-').unwrap_or_default();
    ASKS.contains(&operator) || operator.starts_with(['c', 'i']) && ASKS.contains(&&operator[1..])
}

/// Whether `program` prints the words that it is given.
pub(super) fn prints_its_words(program: &str) -> bool {
    PRINTS.contains(&program) || TELLS.contains(&program)
}

/// Whether PowerShell prints a variable of a secret since `ran` stands where it does.
fn is_printed_by_its_place(ran: Ran<'_>) -> bool {
    let begins = match ran.value {
        Some(Quote::Literal) => false,
        Some(Quote::Expands) => holds_a_secret(ran.word),
        None => ran.word.starts_with('$') && first_holds_a_secret(ran.word),
    };
    let next = ran.words.first().copied().unwrap_or_default();
    match ran.place {
        // `$env:NAME += 'a'` prints nothing, and `$env:NAME -ne $null` says whether it is set, but where it chooses.
        Place::Statement => {
            let mut chosen = ran.words.iter().skip_while(|word| **word != "?");
            let is_asked = asks(next) && !chosen.any(|word| holds_a_secret(word));
            begins && !next.ends_with('=') && !is_asked
        }
        // A command that prints nothing takes its words, and a value is printed with all that it is made of.
        Place::Printed if ran.value.is_none() && names_a_command(ran.word) => false,
        Place::Printed | Place::Given => {
            let holds = begins
                || ran.value.is_none() && holds_a_secret(ran.word)
                || ran.words.iter().any(|word| holds_a_secret(word));
            holds && !(ran.place == Place::Printed && says_yes_or_no(ran))
        }
        Place::Untold | Place::Kept | Place::Elsewhere => false,
    }
}

/// The most bytes behind the sign of a pipe that are read for the program that stands there, since a text can hold
/// thousands of pipes.
const NEXT_MOST: usize = 256;

/// Whether what a command prints goes on in a pipe to a program that is not known to print what it reads:
/// `echo "$REGISTRY_TOKEN" | docker login --password-stdin`, and not `| sudo tee -a log`.
fn goes_to_one_that_prints_nothing(behind: &str) -> bool {
    let Some(next) = behind
        .strip_prefix('|')
        .filter(|next| !next.starts_with('|'))
    else {
        return false;
    };
    let next = next.trim_start_matches('&');
    let next = &next[..next.floor_char_boundary(NEXT_MOST)];
    let next = first_program(next, Dialect::Posix);
    let next = next.as_str();
    !(next == "tee" || PRINTS.contains(&next) || shows_what_it_reads(next))
}

/// Whether a value of a secret stands in `word`, as a shell writes it there: `$NAME`, `${NAME}` and `$env:NAME`.
/// `${NAME:+set}` says whether it is set, and `${#NAME}` how long it is.
fn holds_a_secret(word: &str) -> bool {
    let mut variables = word.match_indices('$');
    variables.any(|(at, _)| first_holds_a_secret(&word[at..]))
}

/// Whether the variable with which `word` begins is one of a secret.
fn first_holds_a_secret(word: &str) -> bool {
    let rest = &word[1..];
    let (rest, braced) = (rest.strip_prefix('{')).map_or((rest, false), |rest| (rest, true));
    let of_the_environment = rest
        .get(..4)
        .is_some_and(|drive| drive.eq_ignore_ascii_case("env:"));
    let rest = if of_the_environment { &rest[4..] } else { rest };
    let ends = rest.find(|sign: char| !is_of_a_name(sign));
    let (name, behind) = rest.split_at(ends.unwrap_or(rest.len()));
    let says_whether = braced && behind.trim_start_matches(':').starts_with('+');
    is_of_a_secret(name) && !says_whether
}

/// Whether `sign` can stand in the name of a variable.
fn is_of_a_name(sign: char) -> bool {
    sign.is_alphanumeric() || sign == '_'
}

/// Whether a variable of this name reads as one that holds a secret: `DB_PASSWORD`, `GITHUB_TOKEN`,
/// `SERVICE_API_KEY`. `PWD` alone is the folder of a shell.
pub(super) fn is_of_a_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    let last = name.rsplit_once('_').map_or("", |(_, last)| last);
    [
        "password",
        "passwd",
        "passphrase",
        "secret",
        "apikey",
        "credential",
    ]
    .iter()
    .any(|part| name.contains(part))
        || name.split('_').any(|part| part.ends_with("token"))
        || ["auth", "dsn", "key", "keys", "pass", "pat", "pw", "pwd"].contains(&last)
}
