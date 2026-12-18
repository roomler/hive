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
//! The block keeps the line ends of the file (CRLF where the file has one, LF else), and it is
//! preceded by one line end of its own, in an empty file as well, so that the last line of the
//! file keeps its end, or its lack of one. `remove` takes out the block and that line end, and
//! keeps every line that the person wrote before or after the block, with its line end: lines
//! written later above the block of a file that was empty keep the end of their last line.
//!
//! `remove(add(text)) == text` for every text without the marks, and `remove` of a text without
//! the block is the text: a property test holds both.

/// The first line of the block.
pub const OPEN: &str =
    "# >>> hive >>> the folder of the hive binary; hive setup --undo takes these lines out";

/// The last line of the block.
pub const CLOSE: &str = "# <<< hive <<<";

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

impl std::fmt::Display for BlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Broken => write!(
                f,
                "the lines of Hive's block are broken: one of `{OPEN}` and `{CLOSE}` stands without the other, twice, or out of order. Take the block out by hand, and run setup again"
            ),
            Self::NotText => f.write_str("the file is no UTF-8 text"),
            Self::NoFolderOfPath => {
                f.write_str("the folder holds `:` or a line end, so it can be on no PATH")
            }
        }
    }
}

impl std::error::Error for BlockError {}

/// The text with the block for `folder` at its end, where `user` is the user's folder. A text
/// that holds the block already is given back as it is.
pub fn add(text: &[u8], folder: &str, user: &str, form: Form) -> Result<Vec<u8>, BlockError> {
    let text = std::str::from_utf8(text).map_err(|_| BlockError::NotText)?;
    if folder.contains([':', '\n', '\r']) {
        return Err(BlockError::NoFolderOfPath);
    }
    if marks(text)?.is_some() {
        return Ok(text.as_bytes().to_vec());
    }
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let word = word(folder, user, form);
    let line = match form {
        Form::Posix => format!(
            "case \":${{PATH}}:\" in *:{word}:*) ;; *) PATH={word}:\"${{PATH}}\"; export PATH ;; esac"
        ),
        Form::Fish => format!("fish_add_path --path {word}"),
    };
    let mut out = String::with_capacity(text.len() + OPEN.len() + line.len() + CLOSE.len() + 8);
    out.push_str(text);
    out.push_str(end);
    for part in [OPEN, &line, CLOSE] {
        out.push_str(part);
        out.push_str(end);
    }
    Ok(out.into_bytes())
}

/// The text without the block, and the line end that `add` put before it.
pub fn remove(text: &[u8]) -> Result<Vec<u8>, BlockError> {
    let text = std::str::from_utf8(text).map_err(|_| BlockError::NotText)?;
    let Some((open, close)) = marks(text)? else {
        return Ok(text.as_bytes().to_vec());
    };
    // The line end before the block, which `add` put there in the form of the block's own, goes
    // with it.
    let crlf = text[open..].starts_with(&format!("{OPEN}\r\n"));
    let start = if open == 0 {
        0
    } else if crlf && text[..open].ends_with("\r\n") {
        open - 2
    } else {
        open - 1
    };
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..start]);
    out.push_str(&text[close..]);
    Ok(out.into_bytes())
}

/// Whether the text holds the block.
pub fn holds(text: &[u8]) -> bool {
    std::str::from_utf8(text).is_ok_and(|text| matches!(marks(text), Ok(Some(_))))
}

/// Where the block lies: the byte where its first line starts, and the byte after the line end of
/// its last line, or after its last line where the text ends there. `None` where the text holds
/// neither mark.
fn marks(text: &str) -> Result<Option<(usize, usize)>, BlockError> {
    let mut open = None;
    let mut close = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let bare = line
            .strip_suffix('\n')
            .map_or(line, |line| line.strip_suffix('\r').unwrap_or(line));
        if bare == OPEN {
            if open.is_some() || close.is_some() {
                return Err(BlockError::Broken);
            }
            open = Some(at);
        } else if bare == CLOSE {
            if open.is_none() || close.is_some() {
                return Err(BlockError::Broken);
            }
            close = Some(at + line.len());
        }
        at += line.len();
    }
    match (open, close) {
        (None, None) => Ok(None),
        (Some(open), Some(close)) => Ok(Some((open, close))),
        _ => Err(BlockError::Broken),
    }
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
