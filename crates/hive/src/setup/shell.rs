//! A path in a command that Hive prints for a person to run: written so that the shell reads the
//! path and runs nothing in it.
//!
//! A folder may be named `a$(command)`. In double quotes a shell runs that command as the person
//! pastes the line, so a path stands there in one of two forms:
//!
//! | The path holds | sh | Windows |
//! |---|---|---|
//! | letters, digits, blanks and `. _ - ( ) / :` alone, on Windows `\` and `~` too | `"path"` | `"path"`, which PowerShell and the command prompt both read |
//! | any other sign | `'path'`, a `'` in it as `'\''` | `'path'` for PowerShell alone, a `'` in it twice; the words around it say so ([`Quoted::shell_named`]) |
//! | a sign that moves the text of a terminal, as the end of a line or one that turns the order of the letters, or what is no Unicode | none | none |
//!
//! Where there is no form ([`quoted`] gives `None`), no command is printed: the words say what to do
//! by hand. PowerShell takes the four typographic single quotes for a `'` as well, so each of them
//! is written twice too.

use std::path::Path;

use crate::cli::out::text::printable;

/// The shell that a line is written for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shell {
    /// The shells of macOS and Linux.
    Posix,
    /// PowerShell, and the command prompt where the path allows both.
    Windows,
}

impl Shell {
    /// The shell of this system.
    pub(crate) const HERE: Self = if cfg!(windows) {
        Self::Windows
    } else {
        Self::Posix
    };
}

/// A path as one word of a command (the module doc).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Quoted {
    /// The word, with its quotes.
    pub(crate) word: String,
    /// Whether PowerShell alone reads it, and not the command prompt.
    pub(crate) powershell: bool,
}

impl Quoted {
    /// What the words around the command say of the shell: ` in PowerShell` where no other of the
    /// system reads the line, and else nothing.
    pub(crate) fn shell_named(&self) -> &'static str {
        if self.powershell {
            " in PowerShell"
        } else {
            ""
        }
    }
}

/// The path for the shell of this system.
pub(crate) fn quoted(path: &Path) -> Option<Quoted> {
    quoted_for(Shell::HERE, path)
}

/// The path for the shell `shell`.
pub(crate) fn quoted_for(shell: Shell, path: &Path) -> Option<Quoted> {
    let text = path.to_str()?;
    if printable(text) != text {
        return None;
    }
    let plain = text.chars().all(|sign| {
        sign.is_alphanumeric()
            || " ._-()/:".contains(sign)
            // A short name of Windows holds a `~`, which each shell there reads as itself in quotes.
            || (matches!(sign, '\\' | '~') && shell == Shell::Windows)
    });
    // A program of Windows reads a `\` before the closing quote as one that keeps the quote.
    let end = if shell == Shell::Windows && text.ends_with('\\') {
        "\\"
    } else {
        ""
    };
    let word = match shell {
        _ if plain => format!("\"{text}{end}\""),
        Shell::Posix => format!("'{}'", text.replace('\'', r"'\''")),
        Shell::Windows => {
            let mut word = String::from("'");
            for sign in text.chars() {
                if matches!(sign, '\'' | '\u{2018}'..='\u{201b}') {
                    word.push(sign);
                }
                word.push(sign);
            }
            word.push_str(end);
            word.push('\'');
            word
        }
    };
    Some(Quoted {
        word,
        powershell: shell == Shell::Windows && !plain,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use hive_testkit::runner::home::Home;

    use super::*;

    fn word(shell: Shell, path: &str) -> Option<(String, bool)> {
        quoted_for(shell, Path::new(path)).map(|quoted| (quoted.word, quoted.powershell))
    }

    #[test]
    fn a_plain_path_stands_in_double_quotes_and_any_other_in_single_ones() {
        let both = |path: &str| {
            let double = Some((format!("\"{path}\""), false));
            assert_eq!(word(Shell::Posix, path), double, "{path}");
            assert_eq!(word(Shell::Windows, path), double, "{path}");
        };
        both("/work/user/a home (1)/.hive_x-y");
        both("/work/\u{e9}t\u{e9}");
        assert_eq!(
            word(Shell::Windows, r"C:\Program Files (x86)\hive.exe"),
            Some((r#""C:\Program Files (x86)\hive.exe""#.to_owned(), false))
        );
        assert_eq!(
            word(Shell::Windows, r"D:\"),
            Some((r#""D:\\""#.to_owned(), false))
        );
        for sign in "$`!\"'%&;|<>*?[]{}#^=,@+".chars() {
            let path = format!("/a{sign}b");
            let (posix, _) = word(Shell::Posix, &path).expect("a form");
            let (windows, powershell) = word(Shell::Windows, &path).expect("a form");
            let twice = if sign == '\'' { "''" } else { "" };
            let escaped = if sign == '\'' { r"'\''" } else { "" };
            let shown = |other: &str| {
                let sign = if other.is_empty() {
                    sign.to_string()
                } else {
                    other.to_owned()
                };
                format!("'/a{sign}b'")
            };
            assert_eq!(posix, shown(escaped), "{sign}");
            assert_eq!((windows, powershell), (shown(twice), true), "{sign}");
        }
        assert_eq!(
            word(Shell::Posix, r"/a\b"),
            Some((r"'/a\b'".to_owned(), false))
        );
        assert_eq!(
            word(Shell::Windows, r"C:\SHORT~1\hive"),
            Some((r#""C:\SHORT~1\hive""#.to_owned(), false))
        );
        assert_eq!(
            word(Shell::Posix, "/a~b"),
            Some(("'/a~b'".to_owned(), false))
        );
        for sign in ['\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'] {
            let (word, _) = word(Shell::Windows, &format!("a{sign}b")).expect("a form");
            assert_eq!(word, format!("'a{sign}{sign}b'"));
        }
    }

    #[test]
    fn a_path_that_moves_the_text_of_a_terminal_has_no_form() {
        for path in [
            "a\nb",
            "a\rb",
            "a\u{1b}[2Jb",
            "a\u{202e}b",
            "a\u{200b}b",
            "a\u{7f}b",
        ] {
            assert_eq!(word(Shell::Posix, path), None, "{path:?}");
            assert_eq!(word(Shell::Windows, path), None, "{path:?}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt as _;
            let path = Path::new(std::ffi::OsStr::from_bytes(b"/a\xffb"));
            assert_eq!(quoted(path), None);
        }
    }

    /// Runs the line in the shells of this system that read it, in `folder`.
    fn printed(folder: &Path, line: &str, powershell: bool) -> Vec<String> {
        let shells: &[&[&str]] = if cfg!(windows) {
            &[
                &["powershell", "-NoProfile", "-NonInteractive", "-Command"],
                &["cmd", "/d", "/c"],
            ]
        } else {
            &[&["sh", "-c"]]
        };
        let shells = &shells[..if powershell { 1 } else { shells.len() }];
        shells
            .iter()
            .map(|shell| {
                let mut command = Command::new(shell[0]);
                command.args(&shell[1..]).current_dir(folder);
                #[cfg(windows)]
                if shell[0] == "cmd" {
                    use std::os::windows::process::CommandExt as _;
                    command.raw_arg(line);
                } else {
                    command.arg(line);
                }
                #[cfg(not(windows))]
                command.arg(line);
                let ran = command.output().expect("the shell runs");
                assert!(ran.status.success(), "{shell:?} {line}: {ran:?}");
                String::from_utf8_lossy(&ran.stdout).into_owned()
            })
            .collect()
    }

    /// The printed line, run in its shell: it reaches the folder of the name, and what the name says
    /// is not run. A name in double quotes makes the file, which shows that the test would see it.
    #[test]
    fn a_name_that_holds_a_command_is_a_name_to_the_shell() {
        let home = Home::new("setup-shell").expect("a folder of the test");
        let test = home.folder();
        let run = if cfg!(windows) { "ni ran" } else { "touch ran" };
        let names = [
            "a plain (one)".to_owned(),
            "SHORT~1 (one)".to_owned(),
            format!("a$({run})b"),
            format!("a'; {run}; 'b"),
            format!("a' $({run}) 'b"),
            "a%PATH%$HOME&b^c!d".to_owned(),
            format!("a\u{2019}; {run}; \u{2018}b"),
            format!("a`{run}`b"),
        ];
        for name in names {
            let folder = test.join(&name);
            fs::create_dir(&folder).expect("the folder");
            fs::write(folder.join("a-file"), b"").expect("a file in it");
            let quoted = quoted(&folder).expect("a form");
            let list = match (cfg!(windows), quoted.powershell) {
                (false, _) => "ls",
                (true, true) => "Get-ChildItem -Name -LiteralPath",
                (true, false) => "icacls",
            };
            for said in printed(test, &format!("{list} {}", quoted.word), quoted.powershell) {
                assert!(
                    said.contains("a-file") || said.contains("(one)"),
                    "{name}: {said}"
                );
            }
            assert!(!test.join("ran").exists(), "{name}: {}", quoted.word);
        }
        let echo = if cfg!(windows) {
            "Write-Output"
        } else {
            "echo"
        };
        printed(test, &format!("{echo} \"a$({run})b\""), true);
        assert!(test.join("ran").exists(), "double quotes run it");
    }
}
