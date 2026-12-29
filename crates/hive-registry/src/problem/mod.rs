//! What a definition file gets wrong: the problems that the loader and the checks find.
//!
//! A problem names the file, the line and the column where it stands, and what was expected
//! there. It never repeats a text of the file, a value, a key, a tag or a name of a table: any of
//! them may be a secret written in the wrong place, and `hive check` prints into the logs of CI. A
//! message names the keys that the kind knows and what was expected, and the place points at what
//! was found. There is one exception, on purpose: a problem of a rule may name the rule by its
//! name once that is checked ([`hive_core::name::RuleName`]), and by nothing else of the file. A
//! list refuses a rule by its name, and the person looks for that rule in the file. The name is no
//! secret by its use: Hive prints it wherever the rule acts, in the events of its decisions and in
//! `hive rules`. A name that does not check is a text like any other, so its rule is said by its
//! place, `rule[n]`.
//!
//! The readers drop what serde writes of a value or a key found, and say a tag in words of their
//! own (the module doc of `crate::format`), and a kind's check writes its own words.
//!
//! Of one file at most [`MOST_PROBLEMS`] problems are said each in its words, by its own reading and by
//! the checks across files alike. Where it has more, one more problem, `left_out`, says how many are left
//! out: a person mends the first and looks again, and whoever wrote the file of a checkout decides how
//! many it has.
//!
//! A problem holds the file and the message as they are, and what prints it hides nothing in them
//! and shows nothing that is not there: a control character, a format character (the marks of
//! direction, the invisible joiners and spaces, the byte order mark, the tags) and a line or a
//! paragraph separator are each written as an escape, so that a name or a key can neither move
//! the cursor of a terminal, nor turn a line around, nor break it in a viewer of logs. `hive
//! check` prints one problem a line as [`Problem`] displays it, `<file>:<line>:<column>:
//! <severity>: <message> [<code>]` with each such character as its escape in Rust (`\u{202e}`)
//! ([`printable`]), and `--json` writes the same fields with each such character as its escape
//! in JSON (`\u202e`) ([`json`]), which a program reads back exactly.

use core::fmt;
use std::collections::BTreeMap;

use serde::Serialize;

/// The most problems of one file that are said each in its words.
pub const MOST_PROBLEMS: usize = 100;

/// How much a problem weighs. An error keeps its file from loading, or fails `hive check`. A
/// warning is said and holds nothing back.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The file does not load, or a check across files fails.
    Error,
    /// Something that is likely a mistake and changes nothing that loads.
    Warning,
}

/// What kind of problem it is: a stable word for `hive check --json` and for the tests. Its
/// serialised form is the snake case of the variant, as `unknown_key`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// The file could not be read.
    Unreadable,
    /// The file is over a bound of a definition file, which the message names: it is longer than
    /// [`crate::file::MOST_BYTES`], holds more keys and items of lists than
    /// [`crate::place::MOST_ENTRIES`], or takes more to check than its kind allows. Or the files of its
    /// checkout before it reached a bound of a checkout ([`crate::registry::CHECKOUT_FILES`] and the two
    /// beside it). Nothing of it is read.
    TooLarge,
    /// The file is not UTF-8.
    NotText,
    /// The text breaks the grammar of its format.
    Syntax,
    /// A Markdown file has no front matter between two lines `---` at its top.
    FrontMatter,
    /// A key that the kind does not know. The message lists the keys it knows there.
    UnknownKey,
    /// A key that the kind needs is not there.
    MissingKey,
    /// A value of the wrong type, or one that its type refuses.
    WrongValue,
    /// A tier that is none of `deep`, `standard`, `fast`, `bulk` and `max`.
    UnknownTier,
    /// A value stands where a handle belongs. The value is not repeated.
    NotAHandle,
    /// A name written in the file differs from the name that its place gives it. As a warning: a
    /// project file names another project than the one for which the home lists its folder.
    NameDiffers,
    /// Two definitions of one kind share a name where it has to be unique, or a value stands twice
    /// where it stands once: a tag of an account, or the folder of a profile of a harness in the
    /// accounts file.
    DuplicateName,
    /// A project file, or an account of the accounts file, names no id.
    NoId,
    /// Two project files name one id where they are not one project: two folders of the home, a
    /// repository and a folder of the home, or two repositories that name the project with
    /// another name or parent. The checkouts of one repository that agree on its name and its
    /// parent are one project, and are no duplicate. Two accounts of the accounts file name one
    /// id.
    DuplicateId,
    /// A project names a parent that no project file declares.
    UnknownParent,
    /// A chain of parents leads in a circle.
    Cycle,
    /// A rule of the router stands after one that matches everything that it matches.
    NeverMatches,
    /// A pattern of paths that is none.
    BadPattern,
    /// A rule or the default of the router names a tier that no router file gives a dial on the
    /// harness it runs on.
    NoDial,
    /// A setting of a dial, a model or an effort, that does not begin with a letter or a digit.
    /// The setting is not repeated.
    BadSetting,
    /// A personal file, an account or a landscape file, stands inside a repository.
    PersonalFile,
    /// A repository file names an account by its name, where it may name a tag alone.
    AccountByName,
    /// A file of a kind that a later block builds, or a key of a file that a later block reads,
    /// as a profile on another node in the accounts file. It is not read yet.
    NotBuilt,
    /// A file under a root that no kind reads.
    UnknownFile,
    /// A file or a folder of a repository's `.hive/`, or `.hive/` itself, whose canonical path is
    /// not below the checkout, as through a link that points out of it. It is not read.
    LeavesCheckout,
    /// A folder that a file names lies on another machine than the file, or names a device. It is
    /// not asked for.
    Elsewhere,
    /// A budget, a landscape or a handle of a project file is wider than a project above it allows. The
    /// file loads, and its other values count: the narrower limit above holds, so this one gives nothing.
    WiderLimit,
    /// The price table does not hold together: two prices of one key from one time, a lifetime
    /// that is none, or a table that cannot be laid over the shipped one.
    Prices,
    /// The file has more than [`MOST_PROBLEMS`] problems. The message says how many are left out. Where each
    /// error among those is one of a project file that loads, the code is theirs.
    LeftOut,
}

/// One problem of one file.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Problem {
    /// The file, as the system spells its path, or `<shipped>/<path>` for a file shipped with Hive.
    pub file: String,
    /// The line, from 1. A problem about the file as a whole stands at line 1, column 1.
    pub line: u32,
    /// The column, from 1, counted in characters.
    pub column: u32,
    /// What kind of problem.
    pub code: Code,
    /// How much it weighs.
    pub severity: Severity,
    /// What was expected, in plain words.
    pub message: String,
}

impl Problem {
    /// Whether a project file loads all the same, though the problem at it is an error: what it says
    /// counts, but for the value at which the problem stands. Of any other error at a project file the file
    /// does not load, or what it says is open, so whoever asks whether one was read asks this and not
    /// [`Severity`] alone. A warning holds nothing back by itself, and is not asked about here.
    ///
    /// It answers for project files alone. A file of another kind may load with an error of its own, as a
    /// router file with `no_dial` does, and the kind says which.
    pub fn is_of_a_file_that_loads(&self) -> bool {
        self.severity == Severity::Error && self.code == Code::WiderLimit
    }

    /// An error at a place of a file.
    pub fn error(
        file: &str,
        line: u32,
        column: u32,
        code: Code,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.to_owned(),
            line,
            column,
            code,
            severity: Severity::Error,
            message: message.into(),
        }
    }

    /// A warning at a place of a file.
    pub fn warning(
        file: &str,
        line: u32,
        column: u32,
        code: Code,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(file, line, column, code, message)
        }
    }
}

/// The problems as they are said: of each file the first [`MOST_PROBLEMS`], in their order, and after
/// them all one more for each file that has more, which is an error where one that it leaves out is. Where
/// each error that it leaves out is of a file that loads all the same
/// ([`Problem::is_of_a_file_that_loads`]), so is that one, by its code.
pub(crate) fn bounded(problems: Vec<Problem>) -> Vec<Problem> {
    if problems.len() <= MOST_PROBLEMS {
        return problems;
    }
    let mut met: BTreeMap<String, usize> = BTreeMap::new();
    let mut left: BTreeMap<String, (usize, Severity, Code)> = BTreeMap::new();
    let mut said = Vec::new();
    for problem in problems {
        let of_file = met.entry(problem.file.clone()).or_default();
        *of_file += 1;
        if *of_file <= MOST_PROBLEMS {
            said.push(problem);
        } else {
            let is_error = problem.severity == Severity::Error;
            let loads = problem.is_of_a_file_that_loads();
            let none = (0, Severity::Warning, Code::LeftOut);
            let (count, severity, code) = left.entry(problem.file).or_insert(none);
            *count += 1;
            // The first error gives the code, and any other one of a file that does not load takes it back.
            if is_error && (*severity == Severity::Warning || !loads) {
                *code = if loads { problem.code } else { Code::LeftOut };
                *severity = Severity::Error;
            }
        }
    }
    said.extend(left.into_iter().map(|(file, (count, severity, code))| {
        let message = format!(
            "this file has {} problems, of which the first {MOST_PROBLEMS} are said and {count} left out: mend those, and check it again",
            MOST_PROBLEMS + count
        );
        Problem {
            severity,
            ..Problem::error(&file, 1, 1, code, message)
        }
    }));
    said
}

/// The format characters of Unicode 16 (its category Cf), as ranges of code points.
const FORMAT: &[(char, char)] = &[
    ('\u{ad}', '\u{ad}'),
    ('\u{600}', '\u{605}'),
    ('\u{61c}', '\u{61c}'),
    ('\u{6dd}', '\u{6dd}'),
    ('\u{70f}', '\u{70f}'),
    ('\u{890}', '\u{891}'),
    ('\u{8e2}', '\u{8e2}'),
    ('\u{180e}', '\u{180e}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{202a}', '\u{202e}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{fff9}', '\u{fffb}'),
    ('\u{110bd}', '\u{110bd}'),
    ('\u{110cd}', '\u{110cd}'),
    ('\u{13430}', '\u{1343f}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0001}', '\u{e0001}'),
    ('\u{e0020}', '\u{e007f}'),
];

/// Whether a character is one that no printed line holds as it is: a control character (Cc), a
/// format character (Cf), or a line or a paragraph separator (Zl, Zp).
pub fn hidden(character: char) -> bool {
    character.is_control()
        || matches!(character, '\u{2028}' | '\u{2029}')
        || FORMAT
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&character))
}

/// A text with each [`hidden`] character written as its escape in Rust, as `\u{1b}` and
/// `\u{202e}`, and `\n`, `\r` and `\t` as those.
pub fn printable(text: &str) -> String {
    let mut printable = String::with_capacity(text.len());
    for character in text.chars() {
        if hidden(character) {
            printable.extend(character.escape_default());
        } else {
            printable.push(character);
        }
    }
    printable
}

/// A value as one line of JSON, with each [`hidden`] character of its texts written as its
/// escape in JSON, as `\u202e`, so that what a program reads back is exact and what a person
/// sees holds none.
pub fn json<T: Serialize + ?Sized>(value: &T) -> String {
    let mut written = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut written, Escaping);
    value
        .serialize(&mut serializer)
        .unwrap_or_else(|_| unreachable!("plain data is written"));
    String::from_utf8(written).unwrap_or_else(|_| unreachable!("JSON is UTF-8"))
}

/// The formatter of compact JSON that writes each [`hidden`] character as its escape. serde_json
/// escapes the control characters below U+0020 itself, and passes the rest of a text here.
struct Escaping;

impl serde_json::ser::Formatter for Escaping {
    fn write_string_fragment<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        fragment: &str,
    ) -> std::io::Result<()> {
        let mut units = [0_u16; 2];
        let mut start = 0;
        for (at, character) in fragment.char_indices() {
            if hidden(character) {
                writer.write_all(&fragment.as_bytes()[start..at])?;
                for unit in character.encode_utf16(&mut units) {
                    write!(writer, "\\u{unit:04x}")?;
                }
                start = at + character.len_utf8();
            }
        }
        writer.write_all(&fragment.as_bytes()[start..])
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let code = serde_json::to_value(self.code)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default();
        write!(
            f,
            "{}:{}:{}: {severity}: {} [{code}]",
            printable(&self.file),
            self.line,
            self.column,
            printable(&self.message)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_is_shown_on_one_line_with_its_code() {
        let problem = Problem::warning("roles/a.md", 3, 7, Code::UnknownFile, "no kind reads it");
        assert_eq!(
            problem.to_string(),
            "roles/a.md:3:7: warning: no kind reads it [unknown_file]"
        );
        let error = Problem::error("router.toml", 1, 1, Code::NeverMatches, "x");
        assert_eq!(
            error.to_string(),
            "router.toml:1:1: error: x [never_matches]"
        );
    }

    /// Whoever asks whether a file was read must not take a file with a wider limit for one that was not.
    #[test]
    fn an_error_of_a_wider_limit_alone_is_of_a_file_that_loads() {
        let of = |code| Problem::error("project.toml", 5, 1, code, "x");
        let wider = of(Code::WiderLimit);
        assert_eq!(
            wider.to_string(),
            "project.toml:5:1: error: x [wider_limit]"
        );
        assert!(wider.is_of_a_file_that_loads());
        for code in [
            Code::Unreadable,
            Code::TooLarge,
            Code::NotText,
            Code::Syntax,
            Code::UnknownKey,
            Code::MissingKey,
            Code::WrongValue,
            Code::NotAHandle,
            Code::NoId,
            // What such a file says is open.
            Code::DuplicateId,
            Code::DuplicateName,
            Code::UnknownParent,
            // It may leave out an error of any code.
            Code::LeftOut,
        ] {
            assert!(!of(code).is_of_a_file_that_loads(), "{code:?}");
        }
    }

    #[test]
    fn a_file_has_its_first_problems_said_and_one_more_for_the_rest() {
        let of = |file: &str, line| Problem::warning(file, line, 1, Code::UnknownKey, "x");
        let many = |file: &str, count: usize| -> Vec<Problem> {
            (1..=count)
                .map(|line| of(file, u32::try_from(line).unwrap_or(0)))
                .collect()
        };
        let most = many("a.toml", MOST_PROBLEMS);
        assert_eq!(bounded(most.clone()), most, "as many as are said");
        // Each file for itself, in the order in which they came.
        let two = [most.clone(), many("b.toml", 3)].concat();
        assert_eq!(bounded(two.clone()), two, "more than that of two files");
        let mut mixed = many("a.toml", MOST_PROBLEMS + 7);
        mixed.extend(many("b.toml", 3));
        let said = bounded(mixed.clone());
        assert_eq!(said[..MOST_PROBLEMS], most);
        assert_eq!(said[MOST_PROBLEMS..MOST_PROBLEMS + 3], many("b.toml", 3));
        let [rest] = &said[MOST_PROBLEMS + 3..] else {
            panic!("one problem for the rest: {}", said.len());
        };
        assert_eq!(
            rest.to_string(),
            "a.toml:1:1: warning: this file has 107 problems, of which the first 100 are said and 7 left out: mend those, and check it again [left_out]"
        );
        // An error that is left out keeps its weight, wherever it stands among them.
        for at in [MOST_PROBLEMS, MOST_PROBLEMS + 3, MOST_PROBLEMS + 6] {
            mixed[at].severity = Severity::Error;
            let last = bounded(mixed.clone())
                .pop()
                .map(|one| (one.severity, one.code));
            assert_eq!(last, Some((Severity::Error, Code::LeftOut)), "{at}");
            mixed[at].severity = Severity::Warning;
        }
        // Where the errors that are left out are each of a file that loads, the one for the rest is as well,
        // whatever warnings stand among them, and one of another code takes that back wherever it stands.
        let rest = |codes: &[(usize, Code)]| {
            let mut mixed = mixed.clone();
            for (at, code) in codes {
                mixed[MOST_PROBLEMS + at] = Problem::error("a.toml", 1, 1, *code, "x");
            }
            let last = bounded(mixed).pop().expect("a problem for the rest");
            assert_eq!(last.severity, Severity::Error);
            last.is_of_a_file_that_loads()
        };
        let (wider, wrong) = (Code::WiderLimit, Code::WrongValue);
        assert!(rest(&[(0, wider), (3, wider)]));
        assert!(!rest(&[(0, wider), (3, wrong)]));
        assert!(!rest(&[(0, wrong), (3, wider)]));
    }

    /// Characters that no printed line holds: controls of C0, C1 and DEL, marks and overrides of
    /// direction, invisible joiners and spaces, the byte order mark, a tag, and the separators of
    /// lines and paragraphs.
    const HIDDEN: &str = "\u{1b}\n\r\t\u{7f}\u{85}\u{9b}\u{200b}\u{200d}\u{200e}\u{202a}\u{202e}\u{2066}\u{2069}\u{2060}\u{feff}\u{ad}\u{e0041}\u{e007f}\u{2028}\u{2029}";

    #[test]
    fn a_hidden_character_is_printed_as_its_escape() {
        let file = format!("roles/a{HIDDEN}.md");
        let message = format!("a{HIDDEN}b");
        let problem = Problem::error(&file, 1, 1, Code::Syntax, message.as_str());
        // The problem holds its text as it is.
        assert_eq!(
            (problem.file.as_str(), problem.message.as_str()),
            (file.as_str(), message.as_str())
        );
        let line = problem.to_string();
        assert!(!line.chars().any(hidden), "{line:?}");
        for escape in [
            "\\u{1b}",
            "\\n",
            "\\u{85}",
            "\\u{202e}",
            "\\u{2028}",
            "\\u{e0041}",
            "\\u{feff}",
        ] {
            assert!(line.contains(escape), "{line}: {escape}");
        }
        // What is printable stays as it is, a letter of any script and a space among it.
        let plain = "naïve 名前 ß ok \u{a0}";
        assert_eq!(printable(plain), plain);
        assert!(!hidden('\u{a0}') && !hidden('é') && !hidden('\u{fffd}'));
        for character in HIDDEN.chars() {
            assert!(hidden(character), "{character:?}");
        }
    }

    #[test]
    fn json_writes_a_hidden_character_as_its_escape_and_reads_back_exact() {
        let file = format!("roles/a{HIDDEN}.md");
        let problem = Problem::warning(&file, 2, 3, Code::UnknownFile, format!("x{HIDDEN}"));
        let written = json(&problem);
        assert!(!written.chars().any(hidden), "{written:?}");
        assert!(
            written.contains("\\u202e") && written.contains("\\udb40\\udc41"),
            "{written}"
        );
        let read: serde_json::Value =
            serde_json::from_str(&written).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(read["file"], file);
        assert_eq!(read["message"], format!("x{HIDDEN}"));
        // The rest is what serde_json writes.
        let plain = Problem::error("a\"b\\c.md", 1, 1, Code::Syntax, "naïve");
        assert_eq!(
            json(&plain),
            serde_json::to_string(&plain).unwrap_or_default()
        );
    }
}
