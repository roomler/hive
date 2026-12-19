//! `hive selftest`: a whole Hive set up on this node under a temporary prefix, checked as a person
//! would use it, and removed, with one report.
//!
//! ```text
//! hive selftest [--json] [--checks <check>,...] [--within <seconds>] [--root <folder>]
//! ```
//!
//! The selftest is a mode of the release binary and nothing else: no script, no second program, no
//! network. It makes a prefix of its own under the root of this system ([`prefix`]), and in it a
//! home, a folder of the binary and a configuration folder of the harness. It runs the checks that
//! are asked ([`check`]) in their one order, each by starting this binary as a child process
//! ([`process`]) with the words that a person types.
//!
//! **No more rights than the user.** It asks for none: no `sudo`, no `runas`, no prompt of
//! elevation. It refuses to run as the superuser of macOS or Linux and as the system account of
//! Windows ([`identity`]), and it says in its report where it runs elevated on Windows.
//!
//! **Nothing outside its prefix.** Every file that it writes lies under its prefix, and every
//! child that it starts gets the home, the configuration folder of the harness and the temporary
//! folder of the prefix in its environment, and no variable of a real account.
//!
//! **It removes itself, also when it fails.** A selftest that was killed leaves its prefix with its
//! marker, and the next selftest under the same root sweeps it first ([`prefix::sweep`]).

pub mod check;
pub mod identity;
pub mod names;
pub mod prefix;
pub mod process;
pub mod report;
pub mod steps;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use hive_core::place::System;

use self::identity::Identity;

pub use self::check::{Check, Checks};
pub use self::report::Report;

/// What the command prints where it does not know its words.
pub const USAGE: &str =
    "usage: hive selftest [--json] [--checks <check>,...] [--within <seconds>] [--root <folder>]\n";

/// The bound of the whole run where `--within` is not given: under the longest time that a carrier
/// gives one command (300 seconds for Roomler), with room for the carrier's own transport.
pub const WITHIN_DEFAULT: Duration = Duration::from_secs(240);

/// The least and the most that `--within` takes. The least holds setup, whose bound is the
/// longest of a check but `hooks`, and the reserve: a shorter run could run no check at all.
pub const WITHIN_LEAST: Duration = Duration::from_secs(90);
/// See [`WITHIN_LEAST`].
pub const WITHIN_MOST: Duration = Duration::from_secs(3600);

/// The exit codes of `hive selftest`: 0, 1 and 2, and no other, so that they never say the codes
/// that the command line gives its own outcomes (3, no daemon, and 4, not there). A selftest that
/// was refused, and one that left something behind, exits with [`Code::Failed`], and its report
/// says which: its `outcome` is `refused`, and its `left` names what is left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Code {
    /// Every check that ran passed, nothing that it watched changed, and the prefix is gone.
    Passed = 0,
    /// A check failed, the selftest was refused, a watched place changed or something is left.
    /// The report says which.
    Failed = 1,
    /// The words were not understood.
    Words = 2,
}

impl From<Code> for ExitCode {
    fn from(code: Code) -> Self {
        ExitCode::from(code as u8)
    }
}

/// What the words of the command ask for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asked {
    /// Print the report as one line of JSON.
    pub json: bool,
    /// The checks to run, in their one order whatever the order of the words.
    pub checks: Checks,
    /// The bound of the whole run.
    pub within: Duration,
    /// The folder under which the prefix is made, where it is not the root of this system.
    pub root: Option<PathBuf>,
}

/// Words that the command does not take.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// A word that is no word of the command.
    Unknown(String),
    /// A word that needs a value and has none.
    NoValue(&'static str),
    /// A value that the word does not take.
    BadValue {
        /// The word.
        word: &'static str,
        /// The value, as given.
        value: String,
    },
    /// A word given twice.
    Twice(&'static str),
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Wrong::Unknown(word) => write!(f, "{word:?} is no word of the selftest"),
            Wrong::NoValue(word) => write!(f, "{word} needs a value"),
            Wrong::BadValue { word, value } => {
                let takes = match *word {
                    "--checks" => "names of checks joined by commas, each once".to_owned(),
                    "--within" => format!(
                        "whole seconds from {} to {}",
                        WITHIN_LEAST.as_secs(),
                        WITHIN_MOST.as_secs()
                    ),
                    _ => "a full path".to_owned(),
                };
                write!(f, "{word} takes {takes}, and not {value:?}")
            }
            Wrong::Twice(word) => write!(f, "{word} is given twice"),
        }
    }
}

impl Asked {
    /// Reads the words after `selftest`. Without `--checks` the checks are [`Checks::DEFAULT`],
    /// and without `--within` the bound is [`WITHIN_DEFAULT`]. `--root` takes a full path, since
    /// every child runs in a folder of its own.
    pub fn read(words: &[&str]) -> Result<Self, Wrong> {
        let mut json = false;
        let mut checks = None;
        let mut within = None;
        let mut root = None;
        let mut words = words.iter();
        while let Some(word) = words.next() {
            let mut value = |name: &'static str| words.next().copied().ok_or(Wrong::NoValue(name));
            let bad = |word: &'static str, value: &str| Wrong::BadValue {
                word,
                value: value.to_owned(),
            };
            match *word {
                "--json" if json => return Err(Wrong::Twice("--json")),
                "--json" => json = true,
                "--checks" => {
                    let given = value("--checks")?;
                    if checks.is_some() {
                        return Err(Wrong::Twice("--checks"));
                    }
                    checks = Some(Checks::read(given).map_err(|_| bad("--checks", given))?);
                }
                "--within" => {
                    let given = value("--within")?;
                    if within.is_some() {
                        return Err(Wrong::Twice("--within"));
                    }
                    let seconds = given
                        .parse::<u64>()
                        .ok()
                        .map(Duration::from_secs)
                        .filter(|seconds| (WITHIN_LEAST..=WITHIN_MOST).contains(seconds))
                        .ok_or_else(|| bad("--within", given))?;
                    within = Some(seconds);
                }
                "--root" => {
                    let given = value("--root")?;
                    if root.is_some() {
                        return Err(Wrong::Twice("--root"));
                    }
                    let folder = PathBuf::from(given);
                    if !folder.is_absolute() {
                        return Err(bad("--root", given));
                    }
                    root = Some(folder);
                }
                other => return Err(Wrong::Unknown(other.to_owned())),
            }
        }
        Ok(Self {
            json,
            checks: checks.unwrap_or(Checks::DEFAULT),
            within: within.unwrap_or(WITHIN_DEFAULT),
            root,
        })
    }
}

/// What the selftest takes from the process that runs it, given whole so that a test gives another.
#[derive(Clone, Debug)]
pub struct Env {
    /// This binary, by its full path.
    pub program: PathBuf,
    /// The system it runs on.
    pub system: System,
    /// The variables of its environment.
    pub vars: BTreeMap<String, OsString>,
    /// Whom it runs as, or `None` where that does not read.
    pub identity: Option<Identity>,
    /// The names of this node, which a report replaces ([`names::nodes`]).
    pub nodes: Vec<String>,
    /// The short forms that Windows gives of the user's home, which an output may spell in its
    /// place ([`names::short`]). None on macOS and Linux.
    pub short_homes: Vec<String>,
}

impl Env {
    /// The environment of this process.
    pub fn of_this_process() -> std::io::Result<Self> {
        let system = System::here();
        let vars: BTreeMap<String, OsString> = std::env::vars_os()
            .filter_map(|(name, value)| name.into_string().ok().map(|name| (name, value)))
            .collect();
        let mut short_homes: Vec<String> = Vec::new();
        for home in ["USERPROFILE", "HOME"] {
            let short = vars
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(home))
                .and_then(|(_, value)| names::short(std::path::Path::new(value)));
            if let Some(short) = short.filter(|short| !short_homes.contains(short)) {
                short_homes.push(short);
            }
        }
        Ok(Self {
            program: std::env::current_exe()?,
            system,
            nodes: names::nodes(&vars, names::hosts()),
            short_homes,
            vars,
            identity: identity::of_this_process(system).ok(),
        })
    }

    /// A variable and the name under which it is set: on Windows a name in any case, as the
    /// system finds it.
    pub fn entry(&self, name: &str) -> Option<(&String, &OsString)> {
        self.vars.get_key_value(name).or_else(|| {
            if self.system == System::Windows {
                self.vars
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
            } else {
                None
            }
        })
    }

    /// A variable that is set and not empty.
    pub fn var(&self, name: &str) -> Option<&OsStr> {
        self.entry(name)
            .map(|(_, value)| value.as_os_str())
            .filter(|value| !value.is_empty())
    }
}

/// The arithmetic of the times of the clock and the lengths of the standard library.
pub(crate) mod timing {
    use std::time::Duration;

    use hive_core::time::Timestamp;

    /// The time from `from` to `to`, or zero where `to` is not later: a clock that was set back
    /// gives a length of zero.
    pub fn between(from: Timestamp, to: Timestamp) -> Duration {
        to.since(from).map_or(Duration::ZERO, |length| {
            Duration::from_millis(length.as_millis())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Asked, Check, Checks, WITHIN_DEFAULT, Wrong};

    #[test]
    fn the_words_of_the_selftest_read() {
        assert_eq!(
            Asked::read(&[]),
            Ok(Asked {
                json: false,
                checks: Checks::DEFAULT,
                within: WITHIN_DEFAULT,
                root: None,
            })
        );
        let root = std::env::temp_dir().join("root");
        let root_word = root.to_string_lossy().into_owned();
        assert_eq!(
            Asked::read(&[
                "--within", "250", "--json", "--checks", "hooks", "--root", &root_word
            ]),
            Ok(Asked {
                json: true,
                checks: Checks::of(&[Check::Hooks]),
                within: Duration::from_secs(250),
                root: Some(root),
            })
        );
        for (words, wrong) in [
            (&["--json", "--json"][..], Wrong::Twice("--json")),
            (&["--within"][..], Wrong::NoValue("--within")),
            (
                &["--within", "59"][..],
                Wrong::BadValue {
                    word: "--within",
                    value: "59".to_owned(),
                },
            ),
            (
                &["--within", "3601"][..],
                Wrong::BadValue {
                    word: "--within",
                    value: "3601".to_owned(),
                },
            ),
            (
                &["--checks", "hooks,nothing"][..],
                Wrong::BadValue {
                    word: "--checks",
                    value: "hooks,nothing".to_owned(),
                },
            ),
            (
                &["--root", "relative"][..],
                Wrong::BadValue {
                    word: "--root",
                    value: "relative".to_owned(),
                },
            ),
            (
                &["--checks", "setup", "--checks", "undo"][..],
                Wrong::Twice("--checks"),
            ),
            (
                &["--within", "250", "--within", "250"][..],
                Wrong::Twice("--within"),
            ),
            (
                &["--root", &root_word, "--root", &root_word][..],
                Wrong::Twice("--root"),
            ),
            (&["selftest"][..], Wrong::Unknown("selftest".to_owned())),
        ] {
            assert_eq!(Asked::read(words), Err(wrong), "{words:?}");
        }
    }

    #[test]
    fn each_wrong_word_says_why() {
        let bad = |word: &'static str, value: &str| Wrong::BadValue {
            word,
            value: value.to_owned(),
        };
        for (wrong, says) in [
            (
                Wrong::Unknown("selftest".to_owned()),
                r#""selftest" is no word of the selftest"#,
            ),
            (Wrong::NoValue("--within"), "--within needs a value"),
            (
                bad("--checks", "hooks,nothing"),
                r#"--checks takes names of checks joined by commas, each once, and not "hooks,nothing""#,
            ),
            (
                bad("--within", "59"),
                r#"--within takes whole seconds from 90 to 3600, and not "59""#,
            ),
            (
                bad("--root", "relative"),
                r#"--root takes a full path, and not "relative""#,
            ),
            (Wrong::Twice("--root"), "--root is given twice"),
        ] {
            assert_eq!(wrong.to_string(), says);
        }
    }
}
