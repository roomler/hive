//! How much of a call is read, and which part of it does not count.
//!
//! A call of at most [`READ_MOST`] bytes is read whole. A longer one is read where so much of it as a shell reads is
//! within that bound: the body of a here-document is no command where its end is quoted, so that nothing in it is
//! substituted, and where no shell is given it. An agent writes a file so, `cat > a.py <<'EOF'`, and gives a program
//! its code.
//!
//! **The reader of the commands counts, and nobody before it.** A walk of its own would find another here-document
//! than the reader does, and what lies between the two would be read by nobody. So the reader goes through the text
//! up to a limit, which moves on by the length of each body that does not count ([`Budget`]). Where it comes to the
//! limit it stops, and the call is one that was not read.
//!
//! **What does not count takes time all the same**, so a small part of it counts, as large as its share of the time:
//! one byte of [`OF_THE_WHOLE`] of the whole input, before anything of it is read, and one of [`OF_CODE`] of a body
//! that the rules search. So no call takes longer than one of [`READ_MOST`] bytes that a shell reads, wherever the
//! body stands in it.
//!
//! **A body counts whole unless it is known that it does not**, which is so where all of this holds:
//!
//! - The text is that of the call itself, read as a shell of POSIX, and the here-document stands in no substitution.
//! - The end is one plain word in quotes, and a line of the text is that word, letter for letter ([`is_a_plain_end`]).
//! - The command is `cat`, given nothing else and written into one file with no pipe behind it, or Python or Node.js,
//!   which take the body for their code ([`super::words::keeps_its_input`]).
//! - Nothing stood before it that a shell can read in another way than the reader does, so that both are at the same
//!   place in the text: a construct that only one of the two takes for a quote would turn commands into a body. The
//!   reader keeps to the plain forms ([`is_plain`], [`is_a_plain_variable`]) and doubts every other, and what can
//!   change how a shell reads or what a name runs ([`changes_the_reading`]).
//!
//! What a rule asks about a body does not change with its length: the code of a program is searched as that of a
//! short call is.

use std::cell::Cell;

/// The most bytes of a call's input, as the harness gives it, that are read: of all its texts together, but for the
/// bodies that do not count.
/// Most texts of this size are read in a few milliseconds of the ten that an ask has
/// ([`ASK_MOST`](crate::list::asker::ASK_MOST)). Lists of PowerShell within lists take longer than those
/// ten, and then nobody judged the call.
pub const READ_MOST: usize = 16 * 1024;

/// The most bytes of an input of which a part is read, with the bodies that do not count: twice the longest file that an
/// agent was seen to write with a command. A longer one is written with the harness's own tool.
pub const WHOLE_MOST: usize = 128 * 1024;

/// The most members of such an input. The one of a call that runs a command has a few, each a text, a number or a
/// yes, and one of many small values takes the parser of JSON many times as long as a text of its length.
const MEMBERS_MOST: usize = 16;

/// Of how many bytes of an input that is longer than [`READ_MOST`] one counts, whatever they are: what the parser of
/// JSON and the search for the end of a body take for the worst of them, beside what the reader takes for a command.
const OF_THE_WHOLE: usize = 32;

/// Of how many bytes of a body one counts that is the code of a program, which the rules search
/// ([`Judge::text`](super::commands::Judge)): the worst of it takes a fifth of the time that the reader takes for the
/// worst commands.
const OF_CODE: usize = 5;

/// Where a body goes that no shell is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kept {
    /// Into a file.
    InAFile,
    /// To a program that takes it for its code.
    AsCode,
}

/// What is left to read of a call that is longer than [`READ_MOST`].
pub(super) struct Budget {
    /// The bytes that may be read yet.
    left: Cell<usize>,
    /// The bytes that count of the whole input.
    counts: Cell<usize>,
    /// Whether the reader came to the limit.
    is_used_up: Cell<bool>,
}

impl Budget {
    /// What may be read of `input`, which is longer than [`READ_MOST`], or `None` where nothing of it is: it is
    /// longer than [`WHOLE_MOST`], holds no here-document, or is no plain object ([`is_flat`]). That is said before
    /// anything is made of it.
    pub(super) fn of(input: &str) -> Option<Self> {
        let is_read = input.len() <= WHOLE_MOST && input.contains("<<") && is_flat(input);
        let of_the_whole = input.len().div_ceil(OF_THE_WHOLE);
        is_read.then(|| Self {
            left: Cell::new(READ_MOST - of_the_whole),
            counts: Cell::new(input.len() + of_the_whole),
            is_used_up: Cell::new(false),
        })
    }

    /// Takes `text` from what is left, as far as that goes from the byte `from` on, and gives the byte up to which it
    /// goes.
    pub(super) fn reach(&self, text: &str, from: usize) -> usize {
        let mut left = self.left.get();
        let mut to = from;
        for byte in &text.as_bytes()[from..] {
            let takes = 1 + usize::from(is_escaped(*byte));
            if takes > left {
                break;
            }
            left -= takes;
            to += 1;
        }
        // A sign of several bytes that does not fit whole is left for later.
        let whole = text.floor_char_boundary(to);
        self.left.set(left + to - whole);
        whole
    }

    /// Gives back what the body between the bytes `from` and `to` of `text` took, which goes where `kept` says, and
    /// gives the new limit. All up to `limit` was taken before.
    pub(super) fn free(
        &self,
        text: &str,
        (from, to): (usize, usize),
        kept: Kept,
        limit: usize,
    ) -> usize {
        let bytes = text.as_bytes();
        let taken = written(&bytes[from..to.min(limit)]);
        let rest = if to > limit {
            written(&bytes[limit..to])
        } else {
            0
        };
        let counts = match kept {
            Kept::InAFile => 0,
            Kept::AsCode => (taken + rest).div_ceil(OF_CODE),
        };
        let Some(left) = (self.left.get() + taken).checked_sub(counts) else {
            return limit;
        };
        self.left.set(left);
        self.counts.set(self.counts.get() - (taken + rest) + counts);
        self.reach(text, to.max(limit))
    }

    /// Says that the reader came to the limit.
    pub(super) fn use_up(&self) {
        self.is_used_up.set(true);
    }

    /// Whether the reader came to the limit, or words of one command went over it.
    pub(super) fn is_used_up(&self) -> bool {
        self.is_used_up.get()
    }

    /// Whether more stands in the input than may be read, once all of it was gone through.
    pub(super) fn is_over(&self) -> bool {
        self.is_used_up.get() || self.counts.get() > READ_MOST
    }

    /// Takes `words` whole from what is left, and says whether they fit.
    pub(super) fn takes(&self, words: &[&str]) -> bool {
        let fits = (words.iter()).all(|word| self.reach(word, 0) == word.len());
        self.is_used_up.set(self.is_used_up.get() || !fits);
        fits
    }
}

/// Whether `input`, a text of JSON, is one object of at most [`MEMBERS_MOST`] members in which no other object and no list
/// stands. It is asked of the text itself, before values are made of it.
fn is_flat(input: &str) -> bool {
    let (mut is_in_a_string, mut is_escaped) = (false, false);
    let (mut opened, mut members) = (0, 1);
    for byte in input.bytes() {
        match byte {
            _ if is_escaped => is_escaped = false,
            b'\\' if is_in_a_string => is_escaped = true,
            b'"' => is_in_a_string = !is_in_a_string,
            _ if is_in_a_string => {}
            b'{' | b'[' => opened += 1,
            b',' => members += 1,
            _ => {}
        }
    }
    input.trim_start().starts_with('{') && opened == 1 && members <= MEMBERS_MOST
}

/// How many bytes JSON takes at the least for these of a text.
fn written(bytes: &[u8]) -> usize {
    let escaped = bytes.iter().filter(|byte| is_escaped(**byte)).count();
    bytes.len() + escaped
}

/// Whether JSON writes a sign before `byte`.
fn is_escaped(byte: u8) -> bool {
    byte < b' ' || byte == b'"' || byte == b'\\'
}

/// Where a body ends.
pub(super) struct Body {
    /// The byte at which the line of its end begins, or the end of the text.
    pub(super) to: usize,
    /// The byte behind that line.
    pub(super) behind: usize,
    /// Whether that line is the end letter for letter, without a carriage return.
    pub(super) is_ended: bool,
}

impl Body {
    /// The body with which `text` begins and which the line `end` ends, before which tabs may stand where `tabs`
    /// says so.
    pub(super) fn of(text: &str, end: &str, tabs: bool) -> Self {
        let end = end.as_bytes();
        // Of a line of `text`, whether it is the end, and whether it is so letter for letter.
        let ends = |line: &[u8]| {
            let before = line.iter().take_while(|byte| tabs && **byte == b'\t');
            let line = &line[before.count()..];
            let is_ended = line == end;
            (is_ended || line.strip_suffix(b"\r") == Some(end)).then_some(is_ended)
        };
        // The lines are many and short, or few and long: a look at each byte takes the same time for both.
        let mut to = 0;
        for (at, _) in text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n') {
            if let Some(is_ended) = ends(&text.as_bytes()[to..at]) {
                return Self {
                    to,
                    behind: at + 1,
                    is_ended,
                };
            }
            to = at + 1;
        }
        let last = (to < text.len())
            .then(|| ends(&text.as_bytes()[to..]))
            .flatten();
        Self {
            to: if last.is_some() { to } else { text.len() },
            behind: text.len(),
            is_ended: last.unwrap_or(false),
        }
    }
}

/// Whether `rest`, what stands behind the sign of a here-document, begins with an end that every shell reads alike: a
/// word of letters, digits, `_`, `-` and `.`, as it is or between two quotes.
pub(super) fn is_a_plain_end(rest: &str) -> bool {
    let rest = rest.trim_start_matches([' ', '\t']);
    let quote = rest
        .chars()
        .next()
        .filter(|sign| matches!(sign, '\'' | '"'));
    let word = &rest[quote.map_or(0, char::len_utf8)..];
    let is_of_it = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '_' | '-' | '.');
    let behind = word.trim_start_matches(is_of_it);
    let closed = quote.map_or(Some(behind), |quote| behind.strip_prefix(quote));
    behind.len() < word.len()
        && closed.is_some_and(|behind| {
            behind.is_empty() || behind.starts_with([' ', '\t', '\n', ';', '&', '|', '<', '>', ')'])
        })
}

/// Whether `sign`, which stands in a word outside quotes, is a letter of it to every shell.
pub(super) fn is_plain(sign: char) -> bool {
    sign.is_ascii_alphanumeric() || "_-./:=,+%@~^*?[]{}!#".contains(sign)
}

/// Whether `text`, what stands behind `$'`, names no sign by its number up to the quote that ends it, `$'\x65val'`: the
/// reader takes the text as it is written.
fn spells_no_sign(text: &str) -> bool {
    let mut signs = text.chars();
    loop {
        match signs.next() {
            None => return false,
            Some('\'') => return true,
            Some('\\') if !matches!(signs.next(), Some('n' | 't' | 'r' | '\\' | '\'' | '"')) => {
                return false;
            }
            _ => {}
        }
    }
}

/// Whether `rest`, what stands behind a `$`, is read alike by every shell and by the reader: a name, or one in braces
/// with nothing in it that quotes or that begins something else.
pub(super) fn is_a_plain_variable(rest: &str) -> bool {
    if let Some(text) = rest.strip_prefix('\'') {
        return spells_no_sign(text);
    }
    let Some(name) = rest.strip_prefix('{') else {
        return !rest.starts_with(['$', '[', '\\', '`']);
    };
    let is_of_it = |sign: char| sign.is_ascii_alphanumeric() || "_:-+=?/.,%#*@^!~[]".contains(sign);
    let begins = |sign: char| sign.is_ascii_alphanumeric() || "_#!@*?".contains(sign);
    name.starts_with(begins) && name.trim_start_matches(is_of_it).starts_with('}')
}

/// The words that change how a shell reads what follows, what a name runs or where an output leads, wherever they
/// stand in a command. `case` has parentheses that nothing opened, and `=~` takes signs that end a word elsewhere.
const CHANGES: [&str; 22] = [
    "=~", "alias", "autoload", "case", "coproc", "disable", "emulate", "enable", "eval", "exec",
    "function", "hash", "ln", "mkfifo", "mklink", "mknod", "setopt", "shopt", "trap", "unalias",
    "unsetopt", "zmodload",
];

/// Whether a command with `word` can change how a shell reads what follows, what a name runs or where an output leads.
pub(super) fn changes_the_reading(word: &str) -> bool {
    // A program may be named by its whole path, `/bin/ln`, and Bash keeps in two variables of its own what a name runs.
    let name = word.strip_prefix('/').map_or(word, |path| {
        let last = path.rsplit('/').next();
        last.unwrap_or(path)
    });
    CHANGES.contains(&name)
        || is_an_output(word)
        || ["BASH_ALIASES", "BASH_CMDS"]
            .iter()
            .any(|of| word.contains(of))
}

/// Whether the command `set`, given these words, changes how a shell reads. It does not where it says what ends a
/// script or shows its commands: `set -euo pipefail`.
pub(super) fn sets_the_reading(words: &[&str]) -> bool {
    let is_harmless = |word: &&str| {
        let is_option = |option: &str| option.chars().all(|sign| "euxo".contains(sign));
        *word == "pipefail" || word.strip_prefix(['-', '+']).is_some_and(is_option)
    };
    !words.iter().all(is_harmless)
}

/// Whether `path` may name what a program has open already and no file: `/dev/stdout`, `/dev/fd/3`, `/dev/tcp/a/1`.
pub(super) fn is_an_output(path: &str) -> bool {
    let mut names = path
        .split(['/', '='])
        .filter(|name| !matches!(*name, "" | "."));
    let is_a_device = path.starts_with('/') && matches!(names.clone().next(), Some("dev" | "proc"));
    let last = names.clone().next_back().unwrap_or_default();
    is_a_device && last != "null"
        || matches!(last, "stdin" | "stdout" | "stderr" | "tty")
        || path.contains('/') && names.any(|name| name == "fd")
}

#[cfg(test)]
mod tests;
