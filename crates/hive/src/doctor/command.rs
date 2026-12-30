//! The words of `hive doctor`, and its codes.
//!
//! The command's row in the table of the command line ([`COMMAND`]) is a command of the kind
//! `Local` that reads its own words (`Run::Passed`): `--json`, `--config-dir <folder>` (many) and
//! `--only <check>` (many, each a name of [`crate::doctor::report::Id`]). The row declares them,
//! so that the help and the completions name them, and [`read`] reads them.
//!
//! | Code | When |
//! |---|---|
//! | 0 | no check failed |
//! | 1 | a check failed |
//! | 2 | the words are wrong |
//!
//! The text form says each check as it ends, and before a check that takes longer than some seconds that it takes
//! long, so that nobody takes a doctor that reads a large database for one that hangs. With `--json` the report
//! comes whole at the end.
//!
//! A daemon that does not run is a failed check, and not the code 3 of the command line, since
//! the doctor is what a person runs to learn why.
//!
//! The record of setup in the home ([`crate::setup::record`]) says which program was installed
//! and which profiles of the harness were set up. The profiles that the checks read are those of
//! `--config-dir`, else those of the record, else the one of the environment
//! ([`crate::setup::harness::profiles`]). Without `--config-dir` the profile that
//! `CLAUDE_CONFIG_DIR` names and the one of the user's folder are read beside those, and what is
//! wrong with one of them is a warning: Hive sees no session under it. Where the record says that the person passed
//! `--no-harness` and no `--config-dir` names one, the one of the environment is read only where it
//! holds an entry of Hive's, as after a `hive setup claude` by hand. A record that names no profile
//! and does not say that is no word of the person: setup found no Claude Code, or did not end, or
//! a build before the field wrote it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::checks::harness::{PROJECT, usual};
use super::checks::{self, Given, Step};
use super::machine::Machine;
use super::report::{self, Id, Report};
use crate::cli::code::Code;
use crate::cli::words::{Command, Kind, Run, Streams, Value, Word};
use crate::setup::harness::{self, Profile};
use crate::setup::record::{self, Record};

/// The name of the command.
pub const NAME: &str = "doctor";

/// The line of the command in the list of the commands.
pub const ABOUT: &str = "Checks an installation and says what to fix.";

/// The names of the checks, in the order of [`Id::ALL`]: the values of `--only`.
pub const CHECKS: [&str; 19] = [
    "binary",
    "marks",
    "home",
    "database",
    "bodies",
    "spool",
    "vault",
    "daemon",
    "logon",
    "web",
    "harness.claude-code.version",
    "harness.claude-code.hooks",
    "harness.claude-code.roundtrip",
    "harness.claude-code.leftover",
    "import",
    "clock",
    "long_paths",
    "proxy",
    "trust",
];

/// The row of `hive doctor` in the table of the command line.
pub const COMMAND: Command = Command {
    name: NAME,
    phase: 1,
    block: "B22",
    kind: Kind::Local,
    about: ABOUT,
    words: &[
        Word {
            name: "--json",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints the report as JSON, in its format 1.",
        },
        Word {
            name: "--config-dir",
            value: Value::Path,
            many: true,
            required: false,
            about: "A profile of Claude Code; else those that setup wrote, or CLAUDE_CONFIG_DIR.",
        },
        Word {
            name: "--only",
            value: Value::OneOf(&CHECKS),
            many: true,
            required: false,
            about: "Runs the checks named, and no other.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(passed),
};

/// The words of `hive doctor`, as the command line passes them on.
fn passed(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    main(home, words, streams.output, streams.errors)
}

/// The usage of the command, which a wrong word prints.
pub const USAGE: &str = "usage: hive doctor [--json] [--config-dir <path>...] [--only <only>...]\n";

/// What the words ask for.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Asked {
    /// `--json`.
    pub json: bool,
    /// `--config-dir`, each time it is given.
    pub profiles: Vec<PathBuf>,
    /// `--only`, each time it is given.
    pub only: Vec<Id>,
}

/// What the checks are given on a machine, for a home and the words: the record of the home, and
/// the profiles that the words, the record or the environment name.
pub fn given<'a>(machine: &'a dyn Machine, home: &Path, asked: &Asked) -> Given<'a> {
    let (record, record_unread) = match record::read(home) {
        Ok(record) => (record, None),
        Err(error) => (None, Some(error.to_string())),
    };
    let profiles = profiles(machine, home, record.as_ref(), &asked.profiles);
    let beside = if asked.profiles.is_empty() {
        beside(machine, &profiles)
    } else {
        Vec::new()
    };
    Given {
        machine,
        home: home.to_owned(),
        record,
        record_unread,
        profiles,
        beside,
        hive: env!("CARGO_PKG_VERSION"),
        built_at: option_env!("HIVE_BUILT_AT"),
    }
}

/// The profiles of the harness that the checks read (the module doc).
fn profiles(
    machine: &dyn Machine,
    home: &Path,
    record: Option<&Record>,
    named: &[PathBuf],
) -> Vec<PathBuf> {
    if !named.is_empty() {
        return named.to_vec();
    }
    let usual = usual(machine);
    match record {
        Some(record) if !record.profiles().is_empty() => record.profiles().to_vec(),
        Some(record) if record.harness_asked == Some(false) => usual
            .filter(|profile| {
                matches!(
                    harness::read(
                        profile,
                        &record.program,
                        None,
                        &harness::Known::of(home, profile, &record.program)
                    ),
                    Profile::Set | Profile::Other(_)
                )
            })
            .into_iter()
            .collect(),
        _ => usual.into_iter().collect(),
    }
}

/// The profiles that a session may run under beside those that the checks read ([`Given::beside`]).
fn beside(machine: &dyn Machine, read: &[PathBuf]) -> Vec<PathBuf> {
    if read.is_empty() {
        return Vec::new();
    }
    let named = machine
        .var(harness::CONFIG_VAR)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from);
    let own = machine
        .user()
        .map(|user| user.join(PROJECT))
        .filter(|folder| folder.is_dir());
    let mut beside: Vec<PathBuf> = Vec::new();
    for profile in named.into_iter().chain(own) {
        let known = read
            .iter()
            .chain(&beside)
            .any(|known| harness::same_profile(known, &profile));
        if !known {
            beside.push(profile);
        }
    }
    beside
}

/// Runs the doctor on a machine, for the home that the command line found, and prints the report
/// in the form asked: the text as the checks end, and the JSON at the end.
pub fn run(machine: &dyn Machine, home: &Path, asked: &Asked, output: &mut dyn Write) -> ExitCode {
    let given = given(machine, home, asked);
    if asked.json {
        let report = checks::run(&given, &asked.only);
        return print(&report, true, output);
    }
    let ids = Id::ALL.into_iter();
    let width = report::width_of(ids.filter(|id| asked.only.is_empty() || asked.only.contains(id)));
    let mut say = |text: &str| {
        let _ = output.write_all(text.as_bytes());
        let _ = output.flush();
    };
    say(&report::head(given.hive, machine.system()));
    let report = checks::run_told(&given, &asked.only, &mut |step| {
        say(&match step {
            Step::Slow(id, why) => report::waits(id, &why, width),
            Step::Done(check) => check.lines(width),
        });
    });
    say(&report.last_line());
    code(&report)
}

/// Prints a report in the form asked, and gives its code.
pub fn print(report: &Report, json: bool, output: &mut dyn Write) -> ExitCode {
    let text = if json { report.json() } else { report.text() };
    let _ = output.write_all(text.as_bytes());
    let _ = output.flush();
    code(report)
}

/// The code of a report.
fn code(report: &Report) -> ExitCode {
    if report.green {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(Code::Failed.number())
    }
}

/// Why words are no form of the command.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// A word that the command does not take.
    Unknown(String),
    /// A word that needs a value, without one.
    NoValue(&'static str),
    /// A name of `--only` that is no check.
    NoCheck(String),
}

impl std::fmt::Display for Wrong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(word) => write!(f, "{word} is no word of hive doctor"),
            Self::NoValue(word) => write!(f, "{word} needs a value"),
            Self::NoCheck(name) => write!(
                f,
                "{name} is no check: the checks are {}",
                Id::ALL.map(|id| id.to_string()).join(", ")
            ),
        }
    }
}

/// Reads the words after `doctor`.
pub fn read(words: &[&str]) -> Result<Asked, Wrong> {
    let mut asked = Asked::default();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match *word {
            "--json" => asked.json = true,
            "--config-dir" => match words.next() {
                Some(folder) if !folder.is_empty() => asked.profiles.push(PathBuf::from(folder)),
                _ => return Err(Wrong::NoValue("--config-dir")),
            },
            "--only" => match words.next() {
                Some(name) => {
                    let id = Id::named(name).ok_or_else(|| Wrong::NoCheck((*name).to_owned()))?;
                    if !asked.only.contains(&id) {
                        asked.only.push(id);
                    }
                }
                None => return Err(Wrong::NoValue("--only")),
            },
            other => return Err(Wrong::Unknown(other.to_owned())),
        }
    }
    Ok(asked)
}

/// Runs `hive doctor` on this machine, in the home that the command line found.
pub fn main(
    home: &Path,
    words: &[&str],
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    match read(words) {
        Ok(asked) => run(&super::machine::Real, home, &asked, output),
        Err(wrong) => {
            let _ = writeln!(errors, "hive doctor: {wrong}");
            let _ = errors.write_all(USAGE.as_bytes());
            ExitCode::from(Code::Words.number())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::report::State;
    use crate::doctor::testing::Fake;
    use crate::setup::record::HarnessDone;

    #[test]
    fn the_values_of_only_are_the_names_of_the_checks_in_their_order() {
        assert_eq!(CHECKS.map(str::to_owned), Id::ALL.map(|id| id.to_string()));
        for name in CHECKS {
            assert_eq!(read(&["--only", name]).map(|asked| asked.only.len()), Ok(1));
        }
    }

    #[test]
    fn the_words_of_the_row_are_those_that_the_command_reads() {
        let names: Vec<&str> = COMMAND.words.iter().map(|word| word.name).collect();
        assert_eq!(names, ["--json", "--config-dir", "--only"]);
        assert!(read(&["--json", "--config-dir", "a", "--config-dir", "b"]).is_ok());
        assert!(matches!(COMMAND.run, Run::Passed(_)));
    }

    #[test]
    fn the_words_of_the_command() {
        assert_eq!(read(&[]), Ok(Asked::default()));
        assert_eq!(
            read(&[
                "--config-dir",
                "one",
                "--json",
                "--only",
                "proxy",
                "--config-dir",
                "two",
                "--only",
                "harness.claude-code.hooks",
                "--only",
                "proxy",
            ]),
            Ok(Asked {
                json: true,
                profiles: vec![PathBuf::from("one"), PathBuf::from("two")],
                only: vec![Id::Proxy, Id::Hooks],
            })
        );
        assert_eq!(read(&["--config-dir"]), Err(Wrong::NoValue("--config-dir")));
        assert_eq!(read(&["--only"]), Err(Wrong::NoValue("--only")));
        assert_eq!(
            read(&["--only", "hooks"]),
            Err(Wrong::NoCheck("hooks".to_owned())),
            "a check is named as the JSON names it"
        );
        assert_eq!(read(&["--fix"]), Err(Wrong::Unknown("--fix".to_owned())));
    }

    #[test]
    fn a_wrong_word_is_code_2_and_the_usage() {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = main(Path::new("home"), &["--fix"], &mut output, &mut errors);
        assert_eq!(code, ExitCode::from(Code::Words.number()));
        assert!(output.is_empty());
        let errors = String::from_utf8(errors).expect("text");
        assert!(
            errors.contains("--fix") && errors.ends_with(USAGE),
            "{errors}"
        );
        let help = crate::cli::words::help::of_one(NAME, &COMMAND);
        assert!(
            help.contains(USAGE.trim_end()),
            "the usage is the help's: {help}"
        );
    }

    /// An output that keeps what it held at each flush.
    #[derive(Default)]
    struct Flushed(Vec<u8>, Vec<usize>);

    impl Write for Flushed {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.1
                .push(self.0.iter().filter(|byte| **byte == b'\n').count());
            Ok(())
        }
    }

    /// The text is written as the checks end, and is the text of the whole report. The JSON comes at once.
    #[test]
    fn the_text_is_written_check_by_check_and_the_json_whole() {
        let folder = std::env::temp_dir();
        let machine = Fake::in_folder(&folder);
        let home = folder.join("a home that is not there");
        let only = vec![Id::Home, Id::Clock, Id::LongPaths];
        let mut asked = Asked {
            only: only.clone(),
            ..Asked::default()
        };
        let whole = checks::run(&given(&machine, &home, &asked), &only);
        let mut text = Flushed::default();
        assert_eq!(run(&machine, &home, &asked, &mut text), code(&whole));
        assert_eq!(String::from_utf8(text.0).expect("text"), whole.text());
        // The first line, the home with its advice, two checks of a line, and the last line.
        assert_eq!(text.1, [1, 3, 4, 5, 6], "{}", whole.text());
        asked.json = true;
        let mut json = Flushed::default();
        assert_eq!(run(&machine, &home, &asked, &mut json), code(&whole));
        assert_eq!(String::from_utf8(json.0).expect("text"), whole.json());
        assert_eq!(json.1, [1], "one line, at once");
    }

    #[test]
    fn the_code_is_0_where_no_check_fails_and_1_where_one_does() {
        let folder = std::env::temp_dir();
        let machine = Fake::in_folder(&folder);
        let given = machine.given(&folder);
        let mut output = Vec::new();
        let green = checks::run(&given, &[Id::LongPaths]);
        assert_eq!(print(&green, true, &mut output), ExitCode::SUCCESS);
        let json: Report = serde_json::from_slice(&output).expect("the JSON of the report");
        assert_eq!(json, green);
        let mut red = green.clone();
        red.checks[0].state = State::Fail;
        red.green = false;
        assert_eq!(
            print(&red, false, &mut Vec::new()),
            ExitCode::from(Code::Failed.number())
        );
    }

    #[test]
    fn the_profiles_are_those_named_else_those_of_the_record_else_the_environment() {
        let folder = std::env::temp_dir();
        let mut machine = Fake::in_folder(&folder);
        machine.set(harness::CONFIG_VAR, "from-the-environment");
        let named = [PathBuf::from("named")];
        assert_eq!(profiles(&machine, &folder, None, &named), named.to_vec());
        let mut record = Record {
            setup: record::FORMAT,
            hive: "0.1.0".to_owned(),
            prefix: None,
            program: folder.join("hive"),
            made: Vec::new(),
            made_home: true,
            path: record::PathDone::NotAsked,
            logon: Some(record::LogonDone::Started),
            harness: HarnessDone::Claude {
                profiles: vec![PathBuf::from("recorded")],
            },
            harness_asked: Some(true),
            looked_at: Vec::new(),
            import_asked: None,
            listed: Vec::new(),
        };
        assert_eq!(
            profiles(&machine, &folder, Some(&record), &[]),
            vec![PathBuf::from("recorded")]
        );
        let recorded = [PathBuf::from("recorded")];
        assert_eq!(
            beside(&machine, &recorded),
            vec![PathBuf::from("from-the-environment")],
            "the sessions of this environment are of the profile that it names"
        );
        assert_eq!(
            beside(&machine, &[PathBuf::from("from-the-environment")]),
            Vec::<PathBuf>::new()
        );
        assert_eq!(
            beside(&machine, &[]),
            Vec::<PathBuf>::new(),
            "the person asked for no profile"
        );
        assert_eq!(
            profiles(&machine, &folder, Some(&record), &named),
            named.to_vec()
        );
        record.harness = HarnessDone::NotAsked;
        for asked in [None, Some(true)] {
            record.harness_asked = asked;
            assert_eq!(
                profiles(&machine, &folder, Some(&record), &[]),
                vec![PathBuf::from("from-the-environment")],
                "{asked:?}: a record without a profile is no word of the person"
            );
        }
        record.harness_asked = Some(false);
        assert_eq!(
            profiles(&machine, &folder, Some(&record), &[]),
            Vec::<PathBuf>::new(),
            "the person passed --no-harness: no profile is read"
        );
        machine.user = None;
        assert_eq!(
            profiles(&machine, &folder, None, &[]),
            vec![PathBuf::from("from-the-environment")]
        );
    }
}
