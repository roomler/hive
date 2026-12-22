//! The block of a start file of a shell: pure functions of bytes to bytes, with no file in them.
//!
//! ```text
//! # >>> hive >>> the folder of the hive binary; hive setup --undo takes these lines out
//! case ":${PATH}:" in *:"$HOME/.local/bin":*) ;; *) PATH="$HOME/.local/bin":"${PATH}"; export PATH ;; esac
//! # <<< hive <<<
//! ```
//!
//! The block puts the folder at the front of `PATH` where `PATH` does not hold it already, so the
//! `hive` of setup is the one that a shell finds, and a shell that reads two of the start files
//! adds it once. The folder is written as `"$HOME/..."` where it lies in the user's folder and its
//! name holds no character that double quotes give a meaning (`$`, `` ` ``, `"`, `\`), and else in
//! single quotes, each `'` of it written `'\''`. The fish form is
//! `fish_add_path --path <folder>` between the same marks, which puts the folder at the front where
//! it is missing, with the quotes of fish, in which `\` and `'` are written `\\` and `\'`. A folder
//! with `:` in it can be on no `PATH`, and is refused.
//!
//! **Hive owns its own line between the marks, and every other byte is the person's.** A text
//! holds one block, for one folder: `add` for another folder writes Hive's line anew where it
//! stands. Another line that stands between the marks stays there: `remove` takes out Hive's line
//! alone then, and the marks stay with what is left. Which line is Hive's is told in this order:
//!
//! 1. the line that names the folder asked for;
//! 2. the one line of Hive's form whose folder is named `bin`, as setup names it;
//! 3. the one line between the marks, where it has Hive's form.
//!
//! Where none of these tells it, as where a person put two such lines there, no line is taken for
//! Hive's: `add` puts its own after them, and `remove` leaves them. Where what `remove` leaves
//! would be taken for Hive's line later, as a copy of it that the person made for a folder of
//! their own, the marks go and the lines stay, so no later setup or undo takes them.
//!
//! The block keeps the line ends of the file (CRLF where the file has one, LF else), and it is
//! preceded by one line end of its own, in an empty file as well, so that the last line of the
//! file keeps its end, or its lack of one. Where that last line had none, Hive's line ends with
//! [`NOTE`], since the text alone does not tell this file from one in which the person typed on
//! the blank line above the block. `remove` takes the line end out with the block where the line
//! above the block is blank, or where the note says that the file had none at its end and no text
//! follows the block. Everywhere else the line end stays, so no two lines become one. A block that
//! an older build wrote has no note, and a file that had no line end at its end keeps one then.
//!
//! In a file that setup made, Hive's line ends with [`MADE`]: a second setup, under another prefix
//! and with a record of its own, finds the file there, and its undo tells by this that the file
//! goes with the block. A line keeps its note where it is written anew.
//!
//! `remove(add(text)) == text` for every text without the marks, also where `add` ran for several
//! folders, and `remove` of a text without the block is the text. A text that the person wrote
//! after the block follows the text before it, on a line of its own. Property tests hold these.

use std::ops::Range;

/// The first line of the block.
pub const OPEN: &str =
    "# >>> hive >>> the folder of the hive binary; hive setup --undo takes these lines out";

/// The last line of the block.
pub const CLOSE: &str = "# <<< hive <<<";

/// The end of Hive's line where the file had no line end after its last line (the module doc).
pub const NOTE: &str = " # the line above had no line end";

/// The end of Hive's line in a file that setup made (the module doc).
pub const MADE: &str = " # hive setup made this file";

/// What stands before, between and after the two mentions of the folder in the line of
/// [`Form::Posix`].
const POSIX: [&str; 3] = [
    "case \":${PATH}:\" in *:",
    ":*) ;; *) PATH=",
    ":\"${PATH}\"; export PATH ;; esac",
];

/// What stands before the folder in the line of [`Form::Fish`].
const FISH: &str = "fish_add_path --path ";

/// The form of the line between the marks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// `sh`, `bash` and `zsh`.
    Posix,
    /// `fish`.
    Fish,
}

/// Why a text cannot take or give up the block.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BlockError {
    /// The text holds a mark of the block without its other mark, or the marks twice, or out of
    /// their order.
    Broken,
    /// The text is not UTF-8.
    NotText,
    /// The folder holds `:`, which `PATH` splits at, or a line end.
    NoFolderOfPath,
}

impl BlockError {
    /// What the person does about it, after which setup, or undo where `undo` is given, goes on.
    pub fn remedy(&self, undo: bool) -> &'static str {
        match (self, undo) {
            (Self::NoFolderOfPath, _) => "Run setup with another folder, or with --no-path",
            (Self::NotText, false) => {
                "Write the file as UTF-8, or run setup with --no-path, and put the folder on PATH by hand"
            }
            (Self::Broken, false) => "Take the block out by hand, and run setup again",
            (_, true) => {
                "Take Hive's line and the two marks out by hand, and run hive setup --undo again"
            }
        }
    }
}

impl std::fmt::Display for BlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Broken => write!(
                f,
                "the lines of Hive's block are broken: one of `{OPEN}` and `{CLOSE}` stands without the other, twice, or out of order"
            ),
            Self::NotText => f.write_str("the file is no UTF-8 text"),
            Self::NoFolderOfPath => {
                f.write_str("the folder holds `:` or a line end, so it can be on no PATH")
            }
        }
    }
}

impl std::error::Error for BlockError {}

/// A text after [`remove`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Removed {
    /// The text without Hive's part.
    pub text: Vec<u8>,
    /// Whether another line stood between the marks, which the text holds still.
    pub kept: bool,
}

/// The text with the block for `folder` at its end, where `user` is the user's folder. A text
/// that holds the block for that folder already is given back as it is, and in one that holds the
/// block for another folder Hive's line is written anew where it stands.
pub fn add(text: &[u8], folder: &str, user: &str, form: Form) -> Result<Vec<u8>, BlockError> {
    added(text, folder, user, form, false)
}

/// The text of a start file that setup makes: the block alone, whose line says so ([`MADE`]).
pub fn made(folder: &str, user: &str, form: Form) -> Result<Vec<u8>, BlockError> {
    added(b"", folder, user, form, true)
}

/// [`add`], or [`made`] where `made` is given, which is of an empty text.
fn added(
    text: &[u8],
    folder: &str,
    user: &str,
    form: Form,
    made: bool,
) -> Result<Vec<u8>, BlockError> {
    let text = std::str::from_utf8(text).map_err(|_| BlockError::NotText)?;
    if folder.contains([':', '\n', '\r']) {
        return Err(BlockError::NoFolderOfPath);
    }
    let line = line(&word(folder, user, form), form);
    let out = match marks(text)? {
        None => {
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let note = if made {
                MADE
            } else if text.is_empty() || text.ends_with('\n') {
                ""
            } else {
                NOTE
            };
            format!("{text}{end}{OPEN}{end}{line}{note}{end}{CLOSE}{end}")
        }
        // A block that is there keeps its line ends, and Hive's line its note.
        Some(held) => match own(&text[held.inner.clone()], Some((folder, user))) {
            Some(own) => {
                let at = held.inner.start + own.start..held.inner.start + own.end;
                let bare = bare(&text[at.clone()]);
                let note = &bare[unnoted(bare).len()..];
                let (before, after) = (&text[..at.start], &text[at.start + bare.len()..]);
                format!("{before}{line}{note}{after}")
            }
            // Last, so that its folder is the first on `PATH`.
            None => {
                let (before, after) = text.split_at(held.inner.end);
                format!("{before}{line}{}{after}", held.end)
            }
        },
    };
    Ok(out.into_bytes())
}

/// The text without Hive's line, its marks and the line end that `add` put before them, as the
/// module doc says, where `folder` is the folder of the undo and `user` the user's folder.
pub fn remove(text: &[u8], folder: &str, user: &str) -> Result<Removed, BlockError> {
    let whole = |text: &str, kept| Removed {
        text: text.as_bytes().to_vec(),
        kept,
    };
    let text = std::str::from_utf8(text).map_err(|_| BlockError::NotText)?;
    let Some(held) = marks(text)? else {
        return Ok(whole(text, false));
    };
    let inner = &text[held.inner.clone()];
    let (rest, noted) = match own(inner, Some((folder, user))) {
        Some(own) => (
            [&inner[..own.start], &inner[own.end..]].concat(),
            bare(&inner[own]).ends_with(NOTE),
        ),
        None if inner.is_empty() => (String::new(), false),
        None => return Ok(whole(text, true)),
    };
    if !rest.is_empty() && own(&rest, None).is_none() {
        let (before, after) = (&text[..held.inner.start], &text[held.inner.end..]);
        return Ok(whole(&[before, &rest, after].concat(), true));
    }
    let after = [&rest, &text[held.block.end..]].concat();
    let before = &text[..held.block.start];
    let before = match before.strip_suffix(held.end) {
        Some(cut) if cut.is_empty() || cut.ends_with('\n') || (noted && after.is_empty()) => cut,
        _ => before,
    };
    Ok(whole(&[before, &after].concat(), !rest.is_empty()))
}

/// Whether the text holds the block.
pub fn holds(text: &[u8]) -> bool {
    std::str::from_utf8(text).is_ok_and(|text| matches!(marks(text), Ok(Some(_))))
}

/// Whether the text holds the block of a file that setup made ([`MADE`]).
pub fn says_made(text: &[u8]) -> bool {
    std::str::from_utf8(text).is_ok_and(|text| {
        matches!(marks(text), Ok(Some(held)) if text[held.inner.clone()]
            .lines()
            .any(|line| line.ends_with(MADE)))
    })
}

/// Whether a line of the text is a mark of the block, also in a text that is not UTF-8 and in one
/// whose block is broken.
pub fn marked(text: &[u8]) -> bool {
    text.split(|byte| *byte == b'\n').any(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        line == OPEN.as_bytes() || line == CLOSE.as_bytes()
    })
}

/// Where a block lies in its text.
struct Held {
    /// The block: from its first line to the byte after the line end of its last line, or after
    /// its last line where the text ends there.
    block: Range<usize>,
    /// What stands between the marks: whole lines.
    inner: Range<usize>,
    /// The line end of the first line, which is the one that the block was written with.
    end: &'static str,
}

/// Where the block lies. `None` where the text holds neither mark.
fn marks(text: &str) -> Result<Option<Held>, BlockError> {
    let mut open = None;
    let mut close = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let next = at + line.len();
        if bare(line) == OPEN {
            if open.is_some() || close.is_some() {
                return Err(BlockError::Broken);
            }
            let end = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            open = Some((at, next, end));
        } else if bare(line) == CLOSE {
            if open.is_none() || close.is_some() {
                return Err(BlockError::Broken);
            }
            close = Some((at, next));
        }
        at = next;
    }
    match (open, close) {
        (None, None) => Ok(None),
        (Some((start, inner, end)), Some((inner_end, block_end))) => Ok(Some(Held {
            block: start..block_end,
            inner: inner..inner_end,
            end,
        })),
        _ => Err(BlockError::Broken),
    }
}

/// A line without its line end.
fn bare(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |line| line.strip_suffix('\r').unwrap_or(line))
}

/// A line, without its line end, without the note at the end of it.
fn unnoted(line: &str) -> &str {
    line.strip_suffix(NOTE)
        .or_else(|| line.strip_suffix(MADE))
        .unwrap_or(line)
}

/// Hive's own line among those between the marks, with its line end, by the order of the module
/// doc. `asked` is the folder asked for and the user's folder.
fn own(inner: &str, asked: Option<(&str, &str)>) -> Option<Range<usize>> {
    let mut lines = Vec::new();
    let mut at = 0;
    for line in inner.split_inclusive('\n') {
        lines.push((at..at + line.len(), word_of(bare(line))));
        at += line.len();
    }
    if let Some((folder, user)) = asked {
        let asked = [Form::Posix, Form::Fish].map(|form| line(&word(folder, user, form), form));
        let named = lines.iter().find(|(at, _)| {
            let line = unnoted(bare(&inner[at.clone()]));
            asked.iter().any(|asked| asked == line)
        });
        if let Some((line, _)) = named {
            return Some(line.clone());
        }
    }
    let mut of_setup = lines.iter().filter(|(_, word)| {
        word.is_some_and(|word| word.ends_with("/bin\"") || word.ends_with("/bin'"))
    });
    match (of_setup.next(), of_setup.next(), lines.as_slice()) {
        (Some((line, _)), None, _) | (None, _, [(line, Some(_))]) => Some(line.clone()),
        _ => None,
    }
}

/// Hive's line for a folder written as `word`.
fn line(word: &str, form: Form) -> String {
    match form {
        Form::Posix => format!("{}{word}{}{word}{}", POSIX[0], POSIX[1], POSIX[2]),
        Form::Fish => format!("{FISH}{word}"),
    }
}

/// The folder, as [`word`] writes it, of a line of Hive's form, or `None` where the line has
/// another one.
fn word_of(line: &str) -> Option<&str> {
    let line = unnoted(line);
    let word = if let Some(word) = line.strip_prefix(FISH) {
        word
    } else {
        let both = line.strip_prefix(POSIX[0])?.strip_suffix(POSIX[2])?;
        let word = both.get(..both.len().checked_sub(POSIX[1].len())? / 2)?;
        (both == format!("{word}{}{word}", POSIX[1])).then_some(word)?
    };
    let single = |word: &str| {
        // What stands for a character of its own in the quotes of either form is passed over.
        let plain = [r"'\''", r"\\", r"\'"]
            .iter()
            .fold(word.to_owned(), |word, quoted| word.replace(quoted, ""));
        !plain.contains('\'')
    };
    let one = if let Some(rest) = word.strip_prefix("\"$HOME") {
        rest.strip_suffix('"').is_some_and(|rest| {
            (rest.is_empty() || rest.starts_with('/')) && !rest.contains(['$', '`', '"', '\\'])
        })
    } else {
        word.strip_prefix('\'')
            .and_then(|rest| rest.strip_suffix('\''))
            .is_some_and(|rest| rest.starts_with('/') && single(rest))
    };
    one.then_some(word)
}

/// The folder as one word of the shell's line (the module doc).
fn word(folder: &str, user: &str, form: Form) -> String {
    let user = user.trim_end_matches('/');
    let rest = folder
        .strip_prefix(user)
        .filter(|rest| !user.is_empty() && (rest.is_empty() || rest.starts_with('/')));
    match rest {
        Some(rest) if !rest.contains(['$', '`', '"', '\\']) => format!("\"$HOME{rest}\""),
        _ => match form {
            Form::Posix => format!("'{}'", folder.replace('\'', r"'\''")),
            Form::Fish => format!("'{}'", folder.replace('\\', r"\\").replace('\'', r"\'")),
        },
    }
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;

    /// The folder of the binary of the tests, in the user's folder.
    const FOLDER: &str = "/home/someone/.local/bin";

    /// The user's folder of the tests.
    const USER: &str = "/home/someone";

    /// The text without Hive's part, for the folder of the tests.
    fn remove(text: &[u8]) -> Result<Vec<u8>, BlockError> {
        super::remove(text, FOLDER, USER).map(|removed| removed.text)
    }

    /// A text of a start file: lines of a shell, with LF or CRLF ends, the last with an end or
    /// without one, and never a mark of the block.
    fn start_text() -> impl Strategy<Value = String> {
        let line = "[ -~]{0,24}".prop_filter("no mark of the block", |line: &String| {
            line != OPEN && line != CLOSE
        });
        (
            proptest::collection::vec(line, 0..6),
            any::<bool>(),
            any::<bool>(),
        )
            .prop_map(|(lines, crlf, last_end)| {
                let end = if crlf { "\r\n" } else { "\n" };
                let mut text = lines.join(end);
                if last_end && !lines.is_empty() {
                    text.push_str(end);
                }
                text
            })
    }

    /// A folder: in the user's folder or outside it, with characters that a shell gives a meaning.
    fn folder() -> impl Strategy<Value = String> {
        prop_oneof![
            "[a-z .'$`\"\\\\]{1,12}".prop_map(|rest| format!("{USER}/{rest}")),
            "[a-z .'$`\"\\\\]{1,12}".prop_map(|rest| format!("/opt/{rest}")),
        ]
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn remove_undoes_add(text in start_text(), folder in folder(), fish in any::<bool>()) {
            let form = if fish { Form::Fish } else { Form::Posix };
            let added = add(text.as_bytes(), &folder, USER, form).expect("the block is added");
            prop_assert!(holds(&added));
            prop_assert_eq!(
                add(&added, &folder, USER, form).expect("a text with the block takes it again"),
                added.clone(),
                "a text that holds the block is given back as it is"
            );
            prop_assert_eq!(remove(&added).expect("the block is taken out"), text.into_bytes());
        }

        #[test]
        fn a_block_for_another_folder_is_written_anew_and_remove_undoes_both(
            text in start_text(),
            one in folder(),
            other in folder(),
            later in start_text(),
            fish in any::<bool>(),
        ) {
            let form = if fish { Form::Fish } else { Form::Posix };
            let first = add(text.as_bytes(), &one, USER, form).expect("the block is added");
            let second = add(&first, &other, USER, form).expect("the block is written anew");
            prop_assert_eq!(
                &second,
                &add(text.as_bytes(), &other, USER, form).expect("the block is added"),
                "the block is the one of the last folder, where the first stood"
            );
            prop_assert_eq!(remove(&second).expect("the block is taken out"), text.as_bytes());
            let first = [first, later.clone().into_bytes()].concat();
            let second = [second, later.into_bytes()].concat();
            prop_assert_eq!(
                add(&first, &other, USER, form).expect("the block is written anew"),
                second,
                "what the person wrote after the block stays"
            );
        }

        #[test]
        fn a_text_after_the_block_stays_on_a_line_of_its_own(
            text in start_text(),
            folder in folder(),
            later in start_text(),
            fish in any::<bool>(),
        ) {
            let form = if fish { Form::Fish } else { Form::Posix };
            let added = add(text.as_bytes(), &folder, USER, form).expect("the block is added");
            let changed = [added, later.clone().into_bytes()].concat();
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let parted = !text.is_empty() && !text.ends_with('\n') && !later.is_empty();
            let end = if parted { end } else { "" };
            prop_assert_eq!(
                String::from_utf8(remove(&changed).expect("the block is taken out")).expect("text"),
                format!("{text}{end}{later}")
            );
        }

        #[test]
        fn hives_line_alone_is_written_anew_and_taken_out_among_other_lines(
            text in start_text(),
            above in proptest::collection::vec("[ -~]{0,24}", 0..3),
            below in proptest::collection::vec("[ -~]{0,24}", 0..3),
            one in folder(),
            other in folder(),
            fish in any::<bool>(),
        ) {
            prop_assume!(!above.is_empty() || !below.is_empty());
            // Setup names the folder `bin`, by which Hive's line is told among others.
            let (one, other) = (format!("{one}/bin"), format!("{other}/bin"));
            let form = if fish { Form::Fish } else { Form::Posix };
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let among = |added: Vec<u8>| {
                let added = String::from_utf8(added).expect("text");
                let whole = |lines: &[String]| {
                    lines.iter().map(|line| format!("{line}{end}")).collect::<String>()
                };
                added
                    .replace(&format!("{OPEN}{end}"), &format!("{OPEN}{end}{}", whole(&above)))
                    .replace(CLOSE, &format!("{}{CLOSE}", whole(&below)))
                    .into_bytes()
            };
            let add = |text: &[u8], folder: &str| {
                add(text, folder, USER, form).expect("the block is added")
            };
            let first = among(add(text.as_bytes(), &one));
            prop_assert_eq!(add(&first, &one), first.clone(), "setup again");
            let second = add(&first, &other);
            prop_assert_eq!(&second, &among(add(text.as_bytes(), &other)), "another folder");
            let removed = super::remove(&second, &other, USER).expect("Hive's line goes");
            prop_assert!(removed.kept);
            let text = String::from_utf8(second).expect("text");
            let own = text
                .split_inclusive('\n')
                .find(|line| word_of(bare(line)).is_some())
                .expect("Hive's line");
            prop_assert_eq!(
                String::from_utf8(removed.text.clone()).expect("text"),
                text.replacen(own, "", 1)
            );
            // The marks stand still, and setup and undo go on around the person's lines.
            let again = super::remove(&add(&removed.text, &one), &one, USER);
            prop_assert_eq!(again.expect("Hive's line goes"), removed);
        }

        #[test]
        fn remove_of_a_text_without_the_block_is_the_text(text in start_text()) {
            prop_assert!(!holds(text.as_bytes()));
            prop_assert_eq!(remove(text.as_bytes()).expect("a text without the block"), text.into_bytes());
        }
    }

    #[test]
    fn the_posix_form() {
        let added = add(b"export EDITOR=vi\n", FOLDER, USER, Form::Posix).expect("it is added");
        assert_eq!(
            String::from_utf8(added).expect("text"),
            format!(
                "export EDITOR=vi\n\n{OPEN}\ncase \":${{PATH}}:\" in *:\"$HOME/.local/bin\":*) ;; *) PATH=\"$HOME/.local/bin\":\"${{PATH}}\"; export PATH ;; esac\n{CLOSE}\n"
            )
        );
        assert_eq!(
            String::from_utf8(add(b"", FOLDER, USER, Form::Posix).expect("it is added"))
                .expect("text")
                .lines()
                .next(),
            Some(""),
            "an empty file gets the line end before the block as well"
        );
    }

    #[test]
    fn crlf_is_kept() {
        let text = b"set -o vi\r\nexport EDITOR=vi";
        let added = add(text, FOLDER, USER, Form::Posix).expect("it is added");
        let added = String::from_utf8(added).expect("text");
        assert!(added.starts_with("set -o vi\r\nexport EDITOR=vi\r\n# >>> hive"));
        assert_eq!(
            added.matches('\n').count(),
            added.matches("\r\n").count(),
            "every line end of the block is CRLF: {added:?}"
        );
        assert_eq!(remove(added.as_bytes()).expect("it is removed"), text);
    }

    #[test]
    fn a_folder_with_a_quote_is_quoted() {
        let added = add(b"", "/opt/it's/bin", USER, Form::Posix).expect("it is added");
        let added = String::from_utf8(added).expect("text");
        assert!(
            added.contains(r"*:'/opt/it'\''s/bin':*) ;; *) PATH='/opt/it'\''s/bin':"),
            "a folder outside the user's folder is in single quotes: {added}"
        );
        let added = add(b"", "/home/someone/it's", USER, Form::Posix).expect("it is added");
        assert!(
            String::from_utf8(added)
                .expect("text")
                .contains("PATH=\"$HOME/it's\":"),
            "a quote in the user's folder stands in double quotes"
        );
        let added = add(b"", "/home/someone/$x", USER, Form::Posix).expect("it is added");
        assert!(
            String::from_utf8(added)
                .expect("text")
                .contains("PATH='/home/someone/$x':"),
            "a `$` is no variable: the folder goes in single quotes"
        );
        assert_eq!(
            add(b"", "/opt/a:b", USER, Form::Posix),
            Err(BlockError::NoFolderOfPath)
        );
    }

    #[test]
    fn a_broken_block_is_refused() {
        for text in [
            format!("{OPEN}\n"),
            format!("{CLOSE}\n"),
            format!("{CLOSE}\n{OPEN}\n"),
            format!("{OPEN}\n{OPEN}\n{CLOSE}\n"),
            format!("{OPEN}\n{CLOSE}\n{OPEN}\n{CLOSE}\n"),
        ] {
            assert_eq!(remove(text.as_bytes()), Err(BlockError::Broken), "{text:?}");
            assert_eq!(
                add(text.as_bytes(), FOLDER, USER, Form::Posix),
                Err(BlockError::Broken),
                "{text:?}"
            );
        }
        assert_eq!(remove(&[0xff, 0xfe]), Err(BlockError::NotText));
    }

    #[test]
    fn lines_that_the_person_wrote_after_the_block_stay() {
        let added = add(b"one\n", FOLDER, USER, Form::Posix).expect("it is added");
        let mut later = added;
        later.extend_from_slice(b"two\n");
        assert_eq!(remove(&later).expect("it is removed"), b"one\ntwo\n");
    }

    #[test]
    fn a_line_after_the_block_is_not_joined_to_a_last_line_without_an_end() {
        for (text, later, left) in [
            (
                "alias ll='ls -l'",
                "later line\n",
                "alias ll='ls -l'\nlater line\n",
            ),
            ("one\r\ntwo", "three\r\n", "one\r\ntwo\r\nthree\r\n"),
            ("one\n", "two", "one\ntwo"),
            ("one\r\n", "two", "one\r\ntwo"),
            ("", "one", "one"),
            ("one", "", "one"),
        ] {
            let added = add(text.as_bytes(), FOLDER, USER, Form::Posix).expect("it is added");
            let changed = [added.as_slice(), later.as_bytes()].concat();
            assert_eq!(
                String::from_utf8(remove(&changed).expect("it is removed")).expect("text"),
                left,
                "{text:?}, then {later:?}"
            );
        }
    }

    #[test]
    fn a_block_whose_last_line_lost_its_end_is_the_same_block() {
        let added = add(b"one\n", FOLDER, USER, Form::Posix).expect("it is added");
        let cut = added.strip_suffix(b"\n").expect("a line end");
        assert_eq!(
            add(cut, FOLDER, USER, Form::Posix).expect("it is there"),
            cut
        );
        assert_eq!(remove(cut).expect("it is removed"), b"one\n");
    }

    #[test]
    fn lines_that_the_person_wrote_before_the_block_of_an_empty_file_keep_their_line_end() {
        for end in ["\n", "\r\n"] {
            let added = add(b"", FOLDER, USER, Form::Posix).expect("it is added");
            let added = String::from_utf8(added).expect("text").replace('\n', end);
            let later = format!("one{end}{added}");
            assert_eq!(
                String::from_utf8(remove(later.as_bytes()).expect("it is removed")).expect("text"),
                format!("one{end}"),
                "{end:?}"
            );
            assert_eq!(remove(added.as_bytes()).expect("it is removed"), b"");
        }
    }

    #[test]
    fn a_line_typed_on_the_blank_line_above_the_block_keeps_its_end() {
        for end in ["\n", "\r\n"] {
            for text in ["", "one\n"] {
                let text = text.replace('\n', end);
                let added = add(text.as_bytes(), FOLDER, USER, Form::Posix).expect("it is added");
                let added = String::from_utf8(added)
                    .expect("text")
                    .replace("\r\n", "\n");
                let added = added.replace('\n', end);
                let typed = added.replace(&format!("{end}{OPEN}"), &format!("typed{end}{OPEN}"));
                assert_ne!(typed, added);
                assert_eq!(
                    remove(typed.as_bytes()).expect("it is removed"),
                    format!("{text}typed{end}").into_bytes(),
                    "{text:?}"
                );
            }
        }
        // The blank line itself is taken away, and a block of an older build has no note.
        let added = add(b"one\n", FOLDER, USER, Form::Posix).expect("it is added");
        let added = String::from_utf8(added)
            .expect("text")
            .replace("\n\n", "\n");
        assert_eq!(remove(added.as_bytes()).expect("it is removed"), b"one\n");
    }

    #[test]
    fn the_note_stays_with_a_block_that_is_written_anew() {
        let noted = |text: &[u8]| String::from_utf8_lossy(text).matches(NOTE).count();
        let added = add(b"one", FOLDER, USER, Form::Posix).expect("it is added");
        assert_eq!(noted(&added), 1);
        let anew = add(&added, "/opt/two/bin", USER, Form::Posix).expect("it is written anew");
        assert_eq!(noted(&anew), 1);
        assert_eq!(remove(&anew).expect("it is removed"), b"one");
        let added = add(b"one\n", FOLDER, USER, Form::Posix).expect("it is added");
        assert_eq!(noted(&added), 0);
    }

    #[test]
    fn a_copy_of_hives_line_for_a_folder_of_the_person_is_never_taken_for_hives() {
        let of = |folder: &str| line(&word(folder, USER, Form::Posix), Form::Posix);
        let block = |lines: &[&str]| format!("one\n\n{OPEN}\n{}\n{CLOSE}\n", lines.join("\n"));
        let hives = of(FOLDER);
        for mine in ["/home/someone/tools", "/home/someone/tools/bin"] {
            let mine = of(mine);
            for lines in [[&*hives, &*mine], [&*mine, &*hives]] {
                let text = block(&lines);
                assert_eq!(
                    add(text.as_bytes(), FOLDER, USER, Form::Posix).expect("setup again"),
                    text.as_bytes()
                );
                let anew = add(text.as_bytes(), "/opt/two/bin", USER, Form::Posix)
                    .expect("setup with another folder");
                let anew = String::from_utf8(anew).expect("text");
                assert!(anew.contains(&mine), "{anew}");
                assert!(anew.contains(&of("/opt/two/bin")), "{anew}");
                let mut left = super::remove(text.as_bytes(), FOLDER, USER).expect("undo");
                assert!(left.kept);
                // The marks are gone, so setup and undo again leave the line where it is.
                assert_eq!(left.text, format!("one\n{mine}\n").into_bytes());
                for _ in 0..2 {
                    left = super::remove(&left.text, FOLDER, USER).expect("undo again");
                    assert_eq!(left.text, format!("one\n{mine}\n").into_bytes());
                    left.text = add(&left.text, FOLDER, USER, Form::Posix).expect("setup again");
                }
            }
        }
        // Two lines that either may be Hive's, and the folder asked for is in neither.
        let text = block(&[&of("/opt/one/bin"), &of("/opt/two/bin")]);
        let left = super::remove(text.as_bytes(), FOLDER, USER).expect("undo");
        assert_eq!(left.text, text.as_bytes());
        assert!(left.kept);
        let added = add(text.as_bytes(), FOLDER, USER, Form::Posix).expect("setup");
        assert_eq!(
            String::from_utf8(added.clone()).expect("text"),
            block(&[&of("/opt/one/bin"), &of("/opt/two/bin"), &hives]),
            "the last is the first on PATH"
        );
        assert_eq!(remove(&added).expect("undo"), text.as_bytes());
    }

    #[test]
    fn a_file_that_setup_made_says_so_also_after_setup_with_another_folder() {
        for form in [Form::Posix, Form::Fish] {
            let text = made(FOLDER, USER, form).expect("it is made");
            assert_eq!(add(&text, FOLDER, USER, form).expect("again"), text);
            let anew = add(&text, "/opt/two/bin", USER, form).expect("it is written anew");
            assert_eq!(anew, made("/opt/two/bin", USER, form).expect("it is made"));
            assert!(says_made(&text) && says_made(&anew));
            for (text, folder) in [(&text, FOLDER), (&anew, "/opt/two/bin"), (&anew, FOLDER)] {
                let removed = super::remove(text, folder, USER).expect("undo");
                assert!(removed.text.is_empty(), "{removed:?}");
            }
            let found = add(b"", FOLDER, USER, form).expect("it is added");
            assert!(!says_made(&found));
        }
    }

    #[test]
    fn a_block_without_a_line_goes_whole() {
        let text = format!("one\n\n{OPEN}\n{CLOSE}\n");
        assert_eq!(remove(text.as_bytes()).expect("undo"), b"one\n");
    }

    #[test]
    fn a_mark_is_found_in_a_text_that_is_not_utf_8() {
        assert!(marked(&[b"\xff\n", OPEN.as_bytes(), b"\r\n"].concat()));
        assert!(marked(CLOSE.as_bytes()));
        assert!(!marked(b"\xff\n# >>> hive\n"));
    }

    #[test]
    fn the_fish_form() {
        let added = add(b"", FOLDER, USER, Form::Fish).expect("it is added");
        assert_eq!(
            String::from_utf8(added).expect("text"),
            format!("\n{OPEN}\nfish_add_path --path \"$HOME/.local/bin\"\n{CLOSE}\n")
        );
        let added = add(b"", r"/opt/it's\bin", USER, Form::Fish).expect("it is added");
        assert!(
            String::from_utf8(added)
                .expect("text")
                .contains(r"fish_add_path --path '/opt/it\'s\\bin'"),
            "fish quotes `'` and `\\` with a backslash"
        );
    }
}
