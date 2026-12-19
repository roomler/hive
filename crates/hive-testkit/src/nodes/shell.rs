//! The shells of the nodes, and the quoting that each needs.
//!
//! A command reaches a node as one line, which the carrier gives to the node's shell: PowerShell on
//! Windows, `sh` on macOS, Linux and WSL. Every value in a line, a path, a URL or a word of the
//! selftest, is quoted for that shell here, and no line is put together from a value any other way.
//!
//! | Shell | A value is | Refused |
//! |---|---|---|
//! | `sh` | in `'`, each `'` in it written `'\''` | a NUL byte |
//! | PowerShell | in `'`, each `'` and each of the quotes `‘ ’ ‚ ‛`, which PowerShell reads as `'`, doubled | a NUL byte; for a word of a program that PowerShell starts, what Windows PowerShell 5.1 passes to the program otherwise than written: an empty value, which it drops, a `"`, which it does not escape, a value with white space that ends in `\`, which it puts in `"` that the `\` then escapes, and the value `--%`, which it takes for the token that stops its parsing even in quotes |
//!
//! A line for a node of WSL is a line for `sh` inside a line for PowerShell: `wsl.exe
//! --distribution <d> --exec /bin/sh -c <line>`, each word quoted for PowerShell as a word of a
//! program, `<line>` among them. So a line for WSL holds no `"`.
//!
//! The test `any_value_reaches_the_program_as_it_was` is a property test that gives the quoted value
//! to the shells of the computer that runs it, `sh` and PowerShell (`powershell` on Windows, `pwsh`
//! where it is installed), as a word of a small program, and holds that the program got the value
//! as it was.

/// A shell of a node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shell {
    /// `sh`.
    Sh,
    /// Windows PowerShell 5.1, or PowerShell 7.
    PowerShell,
}

impl Shell {
    /// Its name for the carrier's `--shell`.
    pub const fn name(self) -> &'static str {
        match self {
            Shell::Sh => "sh",
            Shell::PowerShell => "powershell",
        }
    }
}

/// A value that a shell cannot hold as written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unquotable {
    /// It holds a NUL byte.
    Nul,
    /// It is empty, as a word of a program that PowerShell starts; and the checks of the selftest
    /// that are none or hold an empty name, for every shell.
    Empty,
    /// It holds a `"`, as a word of a program that PowerShell starts.
    DoubleQuote,
    /// It holds white space and ends in a `\`, as a word of a program that PowerShell starts.
    TrailingBackslash,
    /// It is `--%`, as a word of a program that PowerShell starts.
    StopParsing,
}

impl std::fmt::Display for Unquotable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Unquotable::Nul => "it holds a NUL byte, which no shell holds",
            Unquotable::Empty => "it is empty, and Windows PowerShell 5.1 drops an empty word of a program",
            Unquotable::DoubleQuote => "it holds a `\"`, which Windows PowerShell 5.1 passes to a program otherwise than written",
            Unquotable::TrailingBackslash => "it holds white space and ends in a `\\`, which Windows PowerShell 5.1 passes to a program otherwise than written",
            Unquotable::StopParsing => "it is `--%`, which Windows PowerShell 5.1 takes for the token that stops its parsing, also in quotes",
        })
    }
}

impl std::error::Error for Unquotable {}

/// The characters that PowerShell reads as a single quote, each doubled inside a literal.
const POWERSHELL_SINGLE_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

/// `value` as a literal of `shell`.
pub fn quote(shell: Shell, value: &str) -> Result<String, Unquotable> {
    if value.contains('\0') {
        return Err(Unquotable::Nul);
    }
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('\'');
    match shell {
        Shell::Sh => quoted.push_str(&value.replace('\'', r"'\''")),
        Shell::PowerShell => {
            for c in value.chars() {
                if POWERSHELL_SINGLE_QUOTES.contains(&c) {
                    quoted.push(c);
                }
                quoted.push(c);
            }
        }
    }
    quoted.push('\'');
    Ok(quoted)
}

/// `value` as a word of a program that `shell` starts: [`quote`], with the refusals of a word.
pub fn word(shell: Shell, value: &str) -> Result<String, Unquotable> {
    if value.contains('\0') {
        return Err(Unquotable::Nul);
    }
    if shell == Shell::PowerShell {
        if value.is_empty() {
            return Err(Unquotable::Empty);
        }
        if value.contains('"') {
            return Err(Unquotable::DoubleQuote);
        }
        if value.ends_with('\\') && value.chars().any(char::is_whitespace) {
            return Err(Unquotable::TrailingBackslash);
        }
        if value == "--%" {
            return Err(Unquotable::StopParsing);
        }
    }
    quote(shell, value)
}

/// A line for `sh` as a line for the PowerShell of the node of Windows that a node of WSL is
/// reached through: `wsl.exe --distribution <d> --exec /bin/sh -c <line>`, every word quoted for
/// PowerShell as a word of a program. The line runs as the default user of the distribution.
pub fn through_wsl(distribution: &str, line: &str) -> Result<String, Unquotable> {
    let words = [
        "--distribution",
        distribution,
        "--exec",
        "/bin/sh",
        "-c",
        line,
    ]
    .into_iter()
    .map(|value| word(Shell::PowerShell, value))
    .collect::<Result<Vec<String>, Unquotable>>()?;
    Ok(format!("wsl.exe {}", words.join(" ")))
}
