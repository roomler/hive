//! The quoting of each shell, held against the real shells of this computer: `sh`, and PowerShell
//! as `powershell` on Windows and `pwsh` where it is installed.

use std::process::Command;
use std::time::Duration;

use proptest::prelude::*;
use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::TestRunner;

use crate::nodes::carrier::bounded;
use crate::nodes::carrier::fake::{self, on_path, shell_command};
use crate::nodes::landscape::NodeSystem;
use crate::nodes::probe;
use crate::nodes::remote::{Reach, Step, line};
use crate::nodes::shell::{Shell, Unquotable, quote, through_wsl, word};

/// The values in one line of a shell: enough for few starts of a shell, which takes seconds for
/// PowerShell on a loaded machine, and few enough for the length of a command line of Windows.
const CHUNK: usize = 96;

/// The wait for one line of a shell, far past what a start of PowerShell takes on a loaded machine.
const WAIT: Duration = Duration::from_secs(120);

/// A character that one shell or another reads as more than itself, or one of any kind.
fn character() -> impl Strategy<Value = char> {
    let hazards: Vec<char> = vec![
        '\'',
        '"',
        '\\',
        ' ',
        '\t',
        '\n',
        '\r',
        '$',
        '`',
        ';',
        '&',
        '|',
        '*',
        '?',
        '[',
        ']',
        '{',
        '}',
        '(',
        ')',
        '#',
        '%',
        '-',
        '~',
        '=',
        ',',
        '@',
        '<',
        '>',
        '!',
        '^',
        '\u{2018}',
        '\u{2019}',
        '\u{201A}',
        '\u{201B}',
        '\u{201C}',
        '\u{201D}',
        '\u{2014}',
        '\u{00A0}',
        '\u{3000}',
        '\u{0085}',
        '\u{FEFF}',
        'é',
        '\u{1F41D}',
    ];
    prop_oneof![
        3 => proptest::sample::select(hazards),
        2 => proptest::char::range('a', 'z'),
        1 => any::<char>().prop_filter("no NUL", |c| *c != '\0'),
    ]
}

/// A value of up to 24 characters.
fn value() -> impl Strategy<Value = String> {
    proptest::collection::vec(character(), 0..24).prop_map(|chars| chars.into_iter().collect())
}

/// The values of the cases of `strategy::config`, drawn from its seed, with the words that must
/// come through every shell besides them.
fn values() -> Vec<String> {
    let mut runner = TestRunner::new(hive_core::strategy::config());
    let cases = runner.config().cases;
    let strategy = value();
    let mut values: Vec<String> = [
        "",
        " ",
        "a b\\",
        "a\\b",
        "\\",
        "'",
        "''",
        "\"",
        "--%",
        "-c",
        "$HOME",
        "`n",
        "a\nb",
        "\u{2018}x\u{2019}",
        "C:\\Program Files\\",
        "*",
        "~",
    ]
    .map(str::to_owned)
    .to_vec();
    for _ in 0..cases {
        values.push(
            strategy
                .new_tree(&mut runner)
                .expect("a value is drawn")
                .current(),
        );
    }
    values
}

/// The words that the small program printed, one in hex on each line, where an empty word is an
/// empty line. PowerShell writes the lines of a program again, each with its own end.
fn printed(output: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(output);
    let mut lines: Vec<&str> = text.split('\n').map(str::trim).collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
        .into_iter()
        .map(|hex| {
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("hex"))
                .collect();
            String::from_utf8(bytes).expect("UTF-8")
        })
        .collect()
}

/// Runs `line` in a shell of this computer as the fake carrier runs it, or for `sh` on Windows,
/// whose shell is no node's, from its standard input past the quoting of a command line of
/// Windows, and with the conversion of paths of its runtime switched off.
fn run_in(shell: &str, line: &str) -> bounded::Output {
    let (command, input) = if shell == "sh" && cfg!(windows) {
        let mut command = Command::new("sh");
        command
            .arg("-s")
            .env("MSYS2_ARG_CONV_EXCL", "*")
            .env("MSYS_NO_PATHCONV", "1");
        (command, Some(line.as_bytes()))
    } else {
        (
            shell_command(shell, line).expect("a shell of the fake"),
            None,
        )
    };
    bounded::run(shell, command, input, WAIT, 1024 * 1024).expect("the shell ran")
}

/// The shells of this computer to hold the quoting against: `sh` always, `powershell` on Windows,
/// and `pwsh` where it is installed, which a runner of CI must have.
fn shells() -> Vec<(&'static str, Shell)> {
    let mut shells = vec![("sh", Shell::Sh)];
    if cfg!(windows) {
        shells.push(("powershell", Shell::PowerShell));
    }
    if on_path("pwsh") {
        shells.push(("pwsh", Shell::PowerShell));
    } else {
        assert!(
            std::env::var_os("CI").is_none(),
            "pwsh is not on the path of programs of this runner of CI"
        );
    }
    shells
}

/// A value quoted as a word of a program that each shell starts reaches the program as it was,
/// whatever it holds, and a value that a shell cannot pass as written is refused, for the reason
/// that it gives.
#[test]
fn any_value_reaches_the_program_as_it_was() {
    let program = fake::program().expect("the fake carrier is built");
    let program = program.to_string_lossy().into_owned();
    let values = values();
    for (name, shell) in shells() {
        let mut passed: Vec<&String> = Vec::new();
        // Git's `sh` of Windows reads its script with a carriage return dropped, a rule of its own
        // and of no node: there no value holds one.
        let msys = shell == Shell::Sh && cfg!(windows);
        for value in values
            .iter()
            .filter(|value| !(msys && value.contains('\r')))
        {
            match word(shell, value) {
                Ok(_) => passed.push(value),
                Err(Unquotable::Empty) => assert!(value.is_empty() && shell == Shell::PowerShell),
                Err(Unquotable::DoubleQuote) => {
                    assert!(value.contains('"') && shell == Shell::PowerShell);
                }
                Err(Unquotable::TrailingBackslash) => assert!(
                    value.ends_with('\\')
                        && value.chars().any(char::is_whitespace)
                        && shell == Shell::PowerShell
                ),
                Err(Unquotable::StopParsing) => {
                    assert!(value == "--%" && shell == Shell::PowerShell);
                }
                Err(Unquotable::Nul) => panic!("a value without NUL is refused as one: {value:?}"),
            }
        }
        assert!(
            passed.len() > values.len() / 2,
            "{name} passed too few values to hold"
        );
        for chunk in passed.chunks(CHUNK) {
            let words: Vec<String> = chunk
                .iter()
                .map(|value| word(shell, value).expect("quoted above"))
                .collect();
            // Git's `sh` of Windows, which is no shell of a node, writes the words of a program of
            // Windows into a command line by rules of its own, and drops an empty one: there
            // the small program is its own `printf`, which writes each word and a NUL.
            let start = match shell {
                Shell::Sh if msys => "printf '%s\\0'".to_owned(),
                Shell::Sh => format!("{} words", quote(shell, &program).expect("the path quotes")),
                Shell::PowerShell => {
                    format!(
                        "& {} words",
                        quote(shell, &program).expect("the path quotes")
                    )
                }
            };
            let line = format!("{start} {}", words.join(" "));
            let ran = run_in(name, &line);
            assert_eq!(
                ran.code,
                Some(0),
                "{name} did not run the line: {}",
                String::from_utf8_lossy(&ran.errors)
            );
            let got = if msys {
                let mut got: Vec<String> = ran
                    .output
                    .split(|byte| *byte == 0)
                    .map(|word| String::from_utf8(word.to_vec()).expect("UTF-8"))
                    .collect();
                assert_eq!(got.pop().as_deref(), Some(""), "each word ends in a NUL");
                got
            } else {
                printed(&ran.output)
            };
            let wanted: Vec<String> = chunk.iter().map(|value| (*value).clone()).collect();
            if got != wanted {
                let first = got
                    .iter()
                    .zip(&wanted)
                    .position(|(got, wanted)| got != wanted)
                    .unwrap_or(got.len().min(wanted.len()));
                panic!(
                    "{name}: the program got {:?} for the value {:?}, quoted {:?}; {} words for {}",
                    got.get(first),
                    wanted.get(first),
                    wanted.get(first).map(|value| word(shell, value)),
                    got.len(),
                    wanted.len()
                );
            }
        }
    }
}

/// No shell holds a NUL byte, as a literal or as a word, and no line for WSL does.
#[test]
fn a_nul_is_refused_by_every_shell() {
    for shell in [Shell::Sh, Shell::PowerShell] {
        for value in ["\0", "a\0b", "ab\0"] {
            assert_eq!(quote(shell, value), Err(Unquotable::Nul), "{shell:?}");
            assert_eq!(word(shell, value), Err(Unquotable::Nul), "{shell:?}");
        }
    }
    assert_eq!(through_wsl("Ubuntu", "echo \0"), Err(Unquotable::Nul));
    assert_eq!(through_wsl("Ub\0untu", "echo"), Err(Unquotable::Nul));
}

/// Windows PowerShell 5.1 drops an empty word of a program and does not escape a `"` in one, puts
/// a word with white space in `"`, which a `\` at its end escapes, and stops its parsing at a word
/// `--%` in quotes as well: each is refused as a word for PowerShell, and each is a literal of
/// PowerShell and a word of `sh`.
#[test]
fn an_empty_word_and_a_double_quote_are_refused_for_powershell() {
    assert_eq!(word(Shell::PowerShell, ""), Err(Unquotable::Empty));
    assert_eq!(
        word(Shell::PowerShell, "a\"b"),
        Err(Unquotable::DoubleQuote)
    );
    assert_eq!(word(Shell::PowerShell, "\""), Err(Unquotable::DoubleQuote));
    assert_eq!(
        word(Shell::PowerShell, "C:\\Program Files\\"),
        Err(Unquotable::TrailingBackslash)
    );
    assert_eq!(
        word(Shell::PowerShell, "a\u{3000}b\\"),
        Err(Unquotable::TrailingBackslash)
    );
    assert_eq!(word(Shell::PowerShell, "a\\"), Ok("'a\\'".to_owned()));
    assert_eq!(word(Shell::PowerShell, "--%"), Err(Unquotable::StopParsing));
    assert_eq!(word(Shell::PowerShell, "--%x"), Ok("'--%x'".to_owned()));
    assert_eq!(word(Shell::Sh, "--%"), Ok("'--%'".to_owned()));
    assert_eq!(quote(Shell::PowerShell, ""), Ok("''".to_owned()));
    assert_eq!(quote(Shell::PowerShell, "a\"b"), Ok("'a\"b'".to_owned()));
    assert_eq!(
        quote(Shell::PowerShell, "it's \u{2018}x\u{2019}"),
        Ok("'it''s \u{2018}\u{2018}x\u{2019}\u{2019}'".to_owned())
    );
    assert_eq!(word(Shell::Sh, ""), Ok("''".to_owned()));
    assert_eq!(word(Shell::Sh, "a\"b"), Ok("'a\"b'".to_owned()));
    assert_eq!(word(Shell::Sh, "it's"), Ok("'it'\\''s'".to_owned()));
}

/// A line for a node of WSL is a line of PowerShell that holds no `"`: one that would need one is
/// refused, and every line of the runner for a node of WSL is one.
#[test]
fn a_line_for_wsl_holds_no_double_quote() {
    let wsl = |line: &str| through_wsl("Ubuntu", line);
    assert_eq!(wsl("echo \"x\""), Err(Unquotable::DoubleQuote));
    assert_eq!(wsl(""), Err(Unquotable::Empty));
    let made = wsl("printf '%s\\n' it's").expect("a line");
    assert!(
        made.starts_with("wsl.exe '--distribution' 'Ubuntu' '--exec' '/bin/sh' '-c' "),
        "{made}"
    );
    assert!(!made.contains('"'), "{made}");
    let reach = Reach::Wsl {
        distribution: "Ubuntu".to_owned(),
    };
    for step in [
        Step::Probe {
            user: Some("tester".to_owned()),
        },
        Step::Probe { user: None },
        Step::CleanBefore,
        Step::Fetch {
            url: "https://127.0.0.1:1/r/hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
            file: "hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
            proxy: Some("http://proxy.example:3128".to_owned()),
        },
        Step::Sum {
            file: "hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
        },
        Step::Unpack {
            file: "hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
        },
        Step::Selftest {
            checks: vec!["setup".to_owned(), "undo".to_owned()],
            within: Duration::from_secs(250),
        },
        Step::CleanAfter,
    ] {
        let made = line(&step, NodeSystem::Wsl, &reach, "r7").expect("a line for WSL");
        assert!(!made.contains('"'), "{}: {made}", step.name());
        assert!(made.starts_with("wsl.exe "), "{made}");
    }
    assert!(
        !probe::line(Shell::Sh, Some("tester"))
            .expect("the probe")
            .contains('"')
    );
    for value in values() {
        if let Ok(made) =
            quote(Shell::Sh, &value).and_then(|quoted| wsl(&format!("printf %s {quoted}")))
        {
            assert!(!made.contains('"'), "{value:?}: {made}");
        }
    }
}
