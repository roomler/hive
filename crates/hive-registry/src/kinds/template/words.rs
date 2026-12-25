//! A command as a file writes it, split into a program and its arguments the same way on every
//! system.
//!
//! No shell reads the command, so what a shell would do with a sign does not happen, and a file
//! that counts on it would do something else than it says. Such a sign is therefore refused outside
//! of quotes, and within double quotes where a shell reads it there too. A backslash is a backslash,
//! as in a path of Windows, and escapes nothing; one before a closing quote is refused, since a
//! shell and this reader take it differently.

use std::fmt;

/// Why a command does not split into words. No message repeats the command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotWords {
    /// It names no program.
    Empty,
    /// A quote is not closed.
    Open,
    /// It holds a sign that a shell would read.
    Shell,
    /// It holds a line end or another control character.
    Control,
    /// A backslash stands before a quote.
    Escape,
    /// The first word sets a variable.
    Variable,
}

impl fmt::Display for NotWords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "a script has a command: a program and its arguments",
            Self::Open => "a quote of the command is not closed",
            Self::Shell => {
                "the command is started without a shell, and it holds a sign that a shell reads, one of | & ; < > ( ) $ ` * ? [ { ! or a ~ or # that begins a word: put the word in single quotes, or name the shell with `shell`"
            }
            Self::Control => {
                "the command is started without a shell and stands on one line, without a control character: name the shell with `shell` for more"
            }
            Self::Escape => {
                "a backslash before a quote escapes nothing here: use the other kind of quotes"
            }
            Self::Variable => {
                "the command begins with its program, and a variable is set by a shell: name the shell with `shell`"
            }
        })
    }
}

/// The program and the arguments of a command, or why it does not split.
pub fn words(text: &str) -> Result<(String, Vec<String>), NotWords> {
    let mut all: Vec<String> = Vec::new();
    // The word being read, and the quote that is open in it.
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut before = ' ';
    for sign in text.chars() {
        if sign.is_control() && sign != '\t' {
            return Err(NotWords::Control);
        }
        match quote {
            Some(open) if sign == open => {
                if before == '\\' {
                    return Err(NotWords::Escape);
                }
                quote = None;
            }
            Some('"') if matches!(sign, '$' | '`') => return Err(NotWords::Shell),
            Some(_) => word.get_or_insert_default().push(sign),
            None => match sign {
                ' ' | '\t' => all.extend(word.take()),
                '"' | '\'' => {
                    if before == '\\' {
                        return Err(NotWords::Escape);
                    }
                    word.get_or_insert_default();
                    quote = Some(sign);
                }
                '|' | '&' | ';' | '<' | '>' | '(' | ')' | '$' | '`' | '*' | '?' | '[' | '{'
                | '!' => {
                    return Err(NotWords::Shell);
                }
                '~' | '#' if word.is_none() => return Err(NotWords::Shell),
                _ => word.get_or_insert_default().push(sign),
            },
        }
        before = sign;
    }
    if quote.is_some() {
        return Err(NotWords::Open);
    }
    all.extend(word);
    let mut all = all.into_iter();
    match all.next() {
        None => Err(NotWords::Empty),
        Some(program) if program.trim().is_empty() => Err(NotWords::Empty),
        Some(program) if program.contains('=') => Err(NotWords::Variable),
        Some(program) => Ok((program, all.collect())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of a command, the program first.
    fn split(text: &str) -> Result<Vec<String>, NotWords> {
        words(text).map(|(program, arguments)| [vec![program], arguments].concat())
    }

    #[test]
    fn a_command_is_its_words() {
        for (text, wanted) in [
            (
                "just rig-status --json",
                vec!["just", "rig-status", "--json"],
            ),
            (
                "  cargo\ttest  -p media ",
                vec!["cargo", "test", "-p", "media"],
            ),
            (
                r#"echo "two words" 'a|b $c'"#,
                vec!["echo", "two words", "a|b $c"],
            ),
            (
                r#"echo --name="a b"c '' """#,
                vec!["echo", "--name=a bc", "", ""],
            ),
            (
                r"tools\check.exe C:\dir\file",
                vec![r"tools\check.exe", r"C:\dir\file"],
            ),
            ("echo a~b x=1 '~'", vec!["echo", "a~b", "x=1", "~"]),
            (
                "echo a#1 a]b '# no' a}",
                vec!["echo", "a#1", "a]b", "# no", "a}"],
            ),
            (r#"echo "it's""#, vec!["echo", "it's"]),
        ] {
            let wanted: Vec<String> = wanted.into_iter().map(str::to_owned).collect();
            assert_eq!(split(text), Ok(wanted), "{text}");
        }
    }

    #[test]
    fn what_a_shell_would_read_is_refused() {
        for sign in [
            "|", "&", ";", "<", ">", "(", ")", "$", "`", "*", "?", "[", "{", "!",
        ] {
            assert_eq!(
                split(&format!("echo a{sign}b")),
                Err(NotWords::Shell),
                "{sign}"
            );
            assert_eq!(
                split(&format!("echo 'a{sign}b'")),
                Ok(vec!["echo".to_owned(), format!("a{sign}b")]),
                "{sign}"
            );
        }
        for (text, why) in [
            ("", NotWords::Empty),
            (" \t ", NotWords::Empty),
            ("'' a", NotWords::Empty),
            ("echo ~/x", NotWords::Shell),
            ("echo a # why", NotWords::Shell),
            (r#"echo "$HOME""#, NotWords::Shell),
            (r#"echo "`x`""#, NotWords::Shell),
            ("echo 'a", NotWords::Open),
            (r#"echo "a"#, NotWords::Open),
            (r#"echo "a\"b""#, NotWords::Escape),
            (r#"echo \"a"#, NotWords::Escape),
            ("a\nb", NotWords::Control),
            ("a\u{0}b", NotWords::Control),
            ("LEVEL=1 make", NotWords::Variable),
        ] {
            assert_eq!(split(text), Err(why), "{text:?}");
        }
    }
}
