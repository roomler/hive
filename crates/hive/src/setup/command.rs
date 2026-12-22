//! The words of `hive setup`, and its codes.
//!
//! `hive setup claude ...` is block B12's command. The command's row in the table of the command
//! line (block B15) is a command that reads its own words (`Run::Passed`), of the kind `Local`,
//! and names B12's `claude` as the command under it: the engine of the table leads that word to
//! B12's row, passes the words after it on unread, and answers its help. Every other form is read
//! here.
//!
//! | Code | When |
//! |---|---|
//! | 0 | every step ran, or `--dry-run` printed them |
//! | 1 | a step failed, an entry of the start at logon that this user may not change is left ([`State::Left`](super::steps::State::Left)), the home's database is newer than this build ([`super::guard`]), the home is a folder that is none and holds files under names of Hive's ([`super::made::unproven`]), a dry run finds that the home may not go, or the process is elevated ([`super::session`]) |
//! | 2 | the words are wrong |
//!
//! Without `--json` each step is said on the standard output as it ends, and what the children
//! print as they print it. With `--json` the standard output holds the [`Outcome`] alone, and what the children
//! print is in the line of their step where they fail.

use std::ffi::OsString;
use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hive_core::place::System;

use crate::cli::words::{Command, Kind, Run, Streams, Value, Word};

use super::binary;
use super::harness;
use super::joins::{claude_options, setup_claude};
use super::layout::{Layout, NoLayout};
use super::path;
use super::record::{self, PathDone};
use super::session;
use super::steps::{self, Found, Options, Outcome, Real, State, carry_out, planned};

/// The words that setup and undo take. Undo takes the same words as setup, so a program that set
/// up with some words undoes with them; where the home holds a record, the record decides what is
/// taken back, and a word that differs from it is said and passed over.
pub const WORDS: [&str; 10] = [
    "--prefix",
    "--home",
    "--config-dir",
    "--no-path",
    "--no-logon",
    "--no-harness",
    "--json",
    "--dry-run",
    "--undo",
    "--remove-home",
];

/// The name of the command.
pub const NAME: &str = "setup";

/// What the command prints where its words are wrong.
pub const USAGE: &str = "usage: hive setup [--prefix <folder>] [--home <folder>] [--config-dir <folder>]... [--no-path] [--no-logon] [--no-harness] [--json] [--dry-run]\n       hive setup --undo [the same words] [--remove-home]\n       hive setup claude [--config-dir <folder>]... [--dry-run] [--undo]\n";

/// The about of `hive setup`, in the table of the command line and in its row of the commands of
/// `docs/architecture.md`, section 7.
pub const ABOUT: &str = "Puts Hive in place for the user, or takes it out again.";

/// The row of `hive setup` in the table of the command line (block B15). It reads its own words
/// ([`main`]), and names the command under block B12's group `setup`, `hive setup claude`, as
/// the one under it: the engine leads a first word `claude` there, so that its help, its
/// completions and `hive help setup claude` are those of B12's row.
pub const COMMAND: Command = Command {
    name: NAME,
    phase: 1,
    block: "B22",
    kind: Kind::Local,
    about: ABOUT,
    words: &[
        Word {
            name: "--prefix",
            value: Value::Path,
            many: false,
            required: false,
            about: "A folder that holds the binary and the home, in place of the user's.",
        },
        Word {
            name: "--home",
            value: Value::Path,
            many: false,
            required: false,
            about: "The home, in place of the default or of the prefix's.",
        },
        Word {
            name: "--config-dir",
            value: Value::Path,
            many: true,
            required: false,
            about: "A profile of Claude Code; else CLAUDE_CONFIG_DIR, or .claude in the user's home folder.",
        },
        Word {
            name: "--no-path",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Leaves the user's path as it is.",
        },
        Word {
            name: "--no-logon",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Starts the daemon once, with no start at logon.",
        },
        Word {
            name: "--no-harness",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Sets up no profile of a harness.",
        },
        Word {
            name: "--json",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints what each step did as JSON.",
        },
        Word {
            name: "--dry-run",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints the steps, and does nothing.",
        },
        Word {
            name: "--undo",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Takes out again what setup put in place, as its record names it.",
        },
        Word {
            name: "--remove-home",
            value: Value::Flag,
            many: false,
            required: false,
            about: "With --undo, removes what Hive made in the home last, its database and logs with it.",
        },
    ],
    clashes: &[],
    subcommands: &[Command {
        run: Run::Passed(claude_passed),
        ..crate::setup::claude::COMMAND.subcommands[0]
    }],
    run: Run::Passed(passed),
};

/// `hive setup claude` of block B12 with the words after `claude`, as the command line passes them
/// on.
fn claude_passed(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    claude(home, words, streams.output, streams.errors)
}

/// Runs `hive setup claude`, and notes in the record of setup what became of its profiles.
fn claude(home: &Path, words: &[&str], output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    let code = setup_claude(words, home, output, errors);
    note_claude(words, home, errors);
    code
}

/// The words of `hive setup`, as the command line passes them on.
fn passed(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    main(home, words, streams.output, streams.errors)
}

/// The word of the hidden step of the removal on Windows (`super::remove`).
pub const REMOVE_AFTER: &str = "--remove-after";

/// Why words are no form of the command.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// A word that the command does not take.
    Unknown(String),
    /// A word that needs a value, without one.
    NoValue(&'static str),
    /// Two words that do not go together, as `--remove-home` without `--undo`.
    Clash(&'static str, &'static str),
    /// A word that is given twice, which only `--config-dir` may be.
    Twice(&'static str),
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(word) => write!(f, "{word} is no word of hive setup"),
            Self::NoValue(word) => write!(f, "{word} names no folder"),
            Self::Clash(word, other) => write!(f, "{word} goes with {other} alone"),
            Self::Twice(word) => write!(f, "{word} is given twice"),
        }
    }
}

/// What the words ask for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Asked {
    /// `hive setup claude ...`: block B12's command, with the words after `claude`. The command
    /// line leads these words to B12's row before [`main`] sees them; a caller of [`main`] gets
    /// the same command.
    Claude(Vec<String>),
    /// Setup or undo.
    Setup(Options),
    /// The hidden step of the removal on Windows (`super::remove`).
    RemoveAfter {
        /// The process of undo.
        process: u32,
        /// The program to remove.
        program: PathBuf,
        /// The folders that setup made, which go where they are empty.
        made: Vec<PathBuf>,
    },
}

/// Reads the words after `setup`.
pub fn read(words: &[&str]) -> Result<Asked, Wrong> {
    match words {
        ["claude", rest @ ..] => {
            return Ok(Asked::Claude(
                rest.iter().map(|word| (*word).to_owned()).collect(),
            ));
        }
        [REMOVE_AFTER, process, program, made @ ..] => {
            let process = process
                .parse()
                .map_err(|_| Wrong::Unknown((*process).to_owned()))?;
            return Ok(Asked::RemoveAfter {
                process,
                program: PathBuf::from(program),
                made: made.iter().map(PathBuf::from).collect(),
            });
        }
        _ => {}
    }
    let mut options = Options::default();
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        let mut folder = |name: &'static str| {
            rest.next()
                .filter(|folder| !folder.is_empty())
                .map(PathBuf::from)
                .ok_or(Wrong::NoValue(name))
        };
        let flag = match *word {
            "--prefix" if options.prefix.is_some() => return Err(Wrong::Twice("--prefix")),
            "--prefix" => {
                options.prefix = Some(folder("--prefix")?);
                continue;
            }
            "--home" if options.home.is_some() => return Err(Wrong::Twice("--home")),
            "--home" => {
                options.home = Some(folder("--home")?);
                continue;
            }
            "--config-dir" => {
                options.profiles.push(folder("--config-dir")?);
                continue;
            }
            "--no-path" => &mut options.no_path,
            "--no-logon" => &mut options.no_logon,
            "--no-harness" => &mut options.no_harness,
            "--json" => &mut options.json,
            "--dry-run" => &mut options.dry_run,
            "--undo" => &mut options.undo,
            "--remove-home" => &mut options.remove_home,
            other => return Err(Wrong::Unknown(other.to_owned())),
        };
        if *flag {
            let named = WORDS
                .iter()
                .copied()
                .find(|known| known == word)
                .unwrap_or("a word");
            return Err(Wrong::Twice(named));
        }
        *flag = true;
    }
    if options.remove_home && !options.undo {
        return Err(Wrong::Clash("--remove-home", "--undo"));
    }
    Ok(Asked::Setup(options))
}

/// Runs `hive setup` in the home that the command line found.
pub fn main(
    home: &Path,
    words: &[&str],
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let asked = match read(words) {
        Ok(asked) => asked,
        Err(wrong) => {
            let _ = write!(errors, "hive setup: {wrong}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match asked {
        Asked::Claude(rest) => {
            let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
            claude(home, &rest, output, errors)
        }
        Asked::RemoveAfter {
            process,
            program,
            made,
        } => remove_after(process, &program, &made, errors),
        Asked::Setup(options) => setup(home, &options, output, errors),
    }
}

/// Notes in the record of the home, where there is one, the profiles that `hive setup claude` with
/// `words` set up or took out, so that undo and the doctor know those that the person set up by
/// hand, whatever the environment names then. What the home keeps of a profile and what its
/// settings hold say what became of it, so a command that failed for one of several is noted for
/// the others, and a profile that still holds an entry of Hive's stays in the record.
fn note_claude(words: &[&str], home: &Path, errors: &mut dyn Write) {
    let user = std::env::home_dir();
    let Ok(asked) = claude_options(words, &|name| std::env::var_os(name), user.as_deref()) else {
        return;
    };
    let Ok(Some(before)) = record::read(home) else {
        return;
    };
    if asked.dry_run || asked.turn_key {
        return;
    }
    let mut record = before.clone();
    for profile in &asked.profiles {
        let profile = std::path::absolute(profile).unwrap_or_else(|_| profile.clone());
        match (asked.undo, harness::keeps(home, &profile)) {
            (false, true) => steps::add_profile(&mut record, &profile),
            (true, false)
                if harness::read(&profile, &record.program, None) == harness::Profile::Clear =>
            {
                steps::remove_profile(&mut record, &profile);
            }
            _ => {}
        }
    }
    if record != before
        && let Err(error) = record::write(home, &record)
    {
        let _ = writeln!(
            errors,
            "hive setup claude: the record {} does not name the profile: {error}",
            record::file(home).display()
        );
    }
}

/// The hidden step of the removal, which runs from the copy that undo started alone.
fn remove_after(
    process: u32,
    program: &Path,
    made: &[PathBuf],
    errors: &mut dyn Write,
) -> ExitCode {
    #[cfg(windows)]
    {
        let this = std::env::current_exe().unwrap_or_default();
        if !super::remove::may_remove_after(&this, &std::env::temp_dir()) {
            let _ = writeln!(
                errors,
                "hive setup: {REMOVE_AFTER} is the step of the copy that undo starts, and runs from that copy alone"
            );
            return ExitCode::from(2);
        }
        match super::remove::remove_after(process, program, made) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                let _ = writeln!(errors, "hive setup: {} is left: {error}", program.display());
                ExitCode::FAILURE
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (process, program, made);
        let _ = write!(
            errors,
            "hive setup: {REMOVE_AFTER} is a step of Windows alone\n{USAGE}"
        );
        ExitCode::from(2)
    }
}

/// A path that the system gave, without the prefix `\\?\` that Windows may give it.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// A path as a full one, against the folder that the command runs in.
fn full(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// A full prefix, tidied as the home is ([`full`]), so that the paths under it have one kind of
/// separator. A relative one stays as it is given, and the layout refuses it.
fn tidied(prefix: &Path) -> PathBuf {
    if prefix.is_absolute() {
        full(prefix)
    } else {
        prefix.to_path_buf()
    }
}

/// Setup or undo, as the options say.
fn setup(
    home: &Path,
    options: &Options,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let system = System::here();
    let env = |name: &str| std::env::var_os(name);
    let user = std::env::home_dir();
    let mut options = options.clone();
    options.home = options.home.as_deref().map(full);
    options.prefix = options.prefix.as_deref().map(tidied);
    options.profiles = options
        .profiles
        .iter()
        .map(|profile| full(profile))
        .collect();
    let layout = match &options.prefix {
        Some(prefix) => Layout::under(system, prefix, options.home.as_deref()),
        None => Layout::of_user(
            system,
            &env,
            user.as_deref(),
            &options.home.clone().unwrap_or_else(|| full(home)),
        ),
    };
    let layout = match layout {
        Ok(layout) => layout,
        Err(NoLayout::PrefixNotFull(prefix)) => {
            let _ = write!(
                errors,
                "hive setup: --prefix names {}, which is no full path\n{USAGE}",
                prefix.display()
            );
            return ExitCode::from(2);
        }
        // The command makes --home a full path above, so this is the guard of the layout alone.
        Err(NoLayout::HomeNotFull(home)) => {
            let _ = write!(
                errors,
                "hive setup: --home names {}, which is no full path\n{USAGE}",
                home.display()
            );
            return ExitCode::from(2);
        }
        Err(NoLayout::NoUser) => {
            let _ = writeln!(
                errors,
                "hive setup: the user's folder is not known (HOME, or USERPROFILE on Windows): set it, or name a folder with --prefix"
            );
            return ExitCode::FAILURE;
        }
    };
    let found = match found(&options, layout, user.as_deref(), &env) {
        Ok(found) => found,
        Err(error) => {
            let _ = writeln!(errors, "hive setup: {error}");
            return ExitCode::FAILURE;
        }
    };
    if options.dry_run {
        return dry_run(&options, &found, user.as_deref(), output, errors);
    }
    let mut doer = Real {
        home: found.layout.home.clone(),
        user,
        this: found.this.clone(),
    };
    let mut sink = io::sink();
    let said: &mut dyn Write = if options.json { &mut sink } else { output };
    match carry_out(&options, &found, &mut doer, said) {
        Err(refused) => {
            let _ = writeln!(errors, "hive setup: {refused}");
            ExitCode::FAILURE
        }
        Ok(outcome) => {
            let code = ended(&outcome, &options, &found.layout, output, errors);
            let next = steps::next_of_the_harness(&options, &found);
            if let Some(next) = next.filter(|_| outcome.done() && !options.json) {
                let _ = writeln!(output, "hive setup: {next}");
            }
            code
        }
    }
}

/// The folder of the entry of the start at logon, where setup installs one: on a system that
/// starts the daemon at logon, without `--no-logon` and `--undo`. The record names what of it
/// setup made, and undo removes that where it is empty (`steps::missing`).
fn logon_entries(
    system: System,
    logon: bool,
    options: &Options,
    env: &dyn Fn(&str) -> Option<OsString>,
    user: Option<&Path>,
) -> Option<PathBuf> {
    (logon && !options.no_logon && !options.undo)
        .then(|| session::logon_folder(system, env, user))
        .flatten()
}

/// What setup finds on the machine before it plans (`steps::Found`).
fn found(
    options: &Options,
    layout: Layout,
    user: Option<&Path>,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> io::Result<Found> {
    let this = plain(std::env::current_exe().map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("the binary does not say where it lies: {error}"),
        )
    })?);
    let program = layout.program();
    let installed = program.is_file();
    let record = record::read(&layout.home)?;
    let named_home = (!layout.default_home).then_some(layout.home.as_path());
    let profiles = match (options.no_harness, user) {
        (true, _) => Vec::new(),
        (false, Some(user)) => harness::profiles(&options.profiles, env, user),
        (false, None) => harness::profiles(&options.profiles, env, Path::new(""))
            .into_iter()
            .filter(|profile| profile.is_absolute())
            .collect(),
    };
    let profiles = profiles
        .into_iter()
        .map(|profile| {
            let state = harness::read(&profile, &program, named_home);
            (profile, state)
        })
        .collect();
    let path = match (options.undo && record.is_none() && !options.no_path, user) {
        (true, Some(user)) => path::found(&layout.bin, env, user)?,
        _ => PathDone::NotAsked,
    };
    let logon = session::logon(
        layout.system,
        env,
        &|path| path.exists(),
        &session::owner,
        session::user(),
    );
    let entries = logon_entries(layout.system, logon, options, env, user);
    Ok(Found {
        this_is_installed: installed && binary::same_file(&this, &program),
        logon,
        elevated: session::elevated(),
        home_exists: layout.home.is_dir(),
        database: super::made::holds_hive(&layout.home),
        unproven: if options.undo {
            super::made::Unproven::default()
        } else {
            super::made::unproven(&layout.home)
        },
        missing: steps::missing(&layout, entries.as_deref()),
        this,
        installed,
        record,
        profiles,
        path,
        layout,
    })
}

/// `--dry-run`: the steps, and nothing done. It ends with 1 where the run would be refused, and where
/// a step of it would be.
fn dry_run(
    options: &Options,
    found: &Found,
    user: Option<&Path>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    if let Some(refused) = steps::refused(options, found) {
        let _ = writeln!(errors, "hive setup: {refused}");
        return ExitCode::FAILURE;
    }
    let plan = steps::plan(options, found);
    let outcome = planned(&plan, &found.layout, user);
    let mut code = ExitCode::SUCCESS;
    if options.json {
        code = json(&outcome, output, errors);
    }
    for ran in &outcome.steps {
        if ran.state == State::Failed {
            let _ = writeln!(errors, "hive setup would fail: {}", ran.says);
            code = ExitCode::FAILURE;
        } else if !options.json {
            let _ = writeln!(output, "hive setup would: {}", ran.says);
        }
    }
    code
}

/// The end of a run: the outcome as JSON, or, once, the step at which a failed run stopped and why,
/// that the daemon was not started again where that failed too, and what to run next. A run that
/// went to its end and left an entry of the start at logon that this user may not change says that
/// alone, with what is left to do.
fn ended(
    outcome: &Outcome,
    options: &Options,
    layout: &Layout,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let code = if options.json {
        json(outcome, output, errors)
    } else {
        ExitCode::SUCCESS
    };
    if outcome.done() {
        return code;
    }
    let mut stopped = false;
    for ran in &outcome.steps {
        stopped |= ran.state == State::Failed;
        if ran.state == State::Left {
            let _ = writeln!(errors, "hive setup: {}", ran.says);
        }
    }
    if !stopped {
        let _ = writeln!(
            errors,
            "{}",
            if options.undo {
                "All else is taken back, and that entry stays"
            } else {
                "All else is set up. While that entry stands, this home has no start at logon of its own, and hive setup adds one once it is gone"
            }
        );
        return ExitCode::FAILURE;
    }
    let mut failed = outcome
        .steps
        .iter()
        .filter(|ran| ran.state == State::Failed);
    let logon = failed.clone().any(|ran| ran.step == "logon");
    if let Some(ran) = failed.next() {
        let _ = writeln!(
            errors,
            "hive setup: stopped: the step {} failed: {}",
            ran.step, ran.says
        );
    }
    for ran in failed {
        let _ = writeln!(errors, "hive setup: failed as well: {}", ran.says);
    }
    let next = if options.undo {
        "hive setup --undo again goes on from there"
    } else if logon && !options.no_logon {
        "hive setup again goes on from there, with --no-logon it goes on without the start at logon, and hive setup --undo takes back what was done"
    } else {
        "hive setup again goes on from there, and hive setup --undo takes back what was done"
    };
    let _ = writeln!(
        errors,
        "The steps that ran are in the record {}: {next}",
        record::file(&layout.home).display()
    );
    ExitCode::FAILURE
}

/// Prints the outcome as JSON on its own line.
fn json(outcome: &Outcome, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    match serde_json::to_string(outcome) {
        Ok(text) => {
            let _ = writeln!(output, "{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            let _ = writeln!(
                errors,
                "hive setup: the outcome does not write as JSON: {error}"
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    /// Runs the command in a home of the test with the words given.
    fn ran(home: &Path, words: &[&str]) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = main(home, words, &mut output, &mut errors);
        (
            code,
            String::from_utf8(output).expect("text"),
            String::from_utf8(errors).expect("text"),
        )
    }

    /// The end of a run that failed names the step, says each failure once, and says what to run.
    #[test]
    fn a_failed_run_says_each_failure_once_and_what_to_run_next() {
        let ran = |step: &str, state, says: &str| steps::Ran {
            step: step.to_owned(),
            state,
            says: says.to_owned(),
        };
        let layout = Layout::under(
            System::here(),
            &std::env::temp_dir().join("hive-test-no-prefix"),
            None,
        )
        .expect("a full path");
        let says = |options: &Options, steps: Vec<steps::Ran>| {
            let outcome = Outcome {
                setup: steps::FORMAT,
                undo: options.undo,
                steps,
                record: None,
            };
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = ended(&outcome, options, &layout, &mut output, &mut errors);
            assert_eq!(code, ExitCode::FAILURE);
            assert!(output.is_empty(), "the standard output holds no failure");
            String::from_utf8(errors).expect("text")
        };
        let setup = Options::default();
        let said = says(
            &setup,
            vec![
                ran("guard", State::Done, "the guard passed"),
                ran("logon", State::Failed, "no entry was registered"),
                ran("start_again", State::Failed, "no daemon answered"),
            ],
        );
        assert!(
            said.starts_with(
                "hive setup: stopped: the step logon failed: no entry was registered\nhive setup: failed as well: no daemon answered\n"
            ),
            "{said}"
        );
        for once in [
            "no entry was registered",
            "no daemon answered",
            "--no-logon",
        ] {
            assert_eq!(said.matches(once).count(), 1, "{once}: {said}");
        }
        assert!(
            said.contains("hive setup again") && said.contains("hive setup --undo"),
            "{said}"
        );
        let said = says(
            &setup,
            vec![
                ran("add_path", State::Failed, "a start file does not read"),
                ran("start_again", State::Done, "the daemon runs again"),
            ],
        );
        assert!(
            said.contains("stopped: the step add_path failed: a start file does not read")
                && !said.contains("the daemon runs again")
                && !said.contains("--no-logon"),
            "{said}"
        );
        let undo = Options {
            undo: true,
            ..Options::default()
        };
        let said = says(&undo, vec![ran("logon", State::Failed, "no stop")]);
        assert!(
            said.contains("hive setup --undo again") && !said.contains("--no-logon"),
            "{said}"
        );
        // An entry that is left is said with the way out, and no word sends the person to a second
        // run that would fail alike.
        for (options, all) in [
            (&setup, "All else is set up"),
            (&undo, "All else is taken back"),
        ] {
            let said = says(
                options,
                vec![
                    ran("logon", State::Left, "the way out"),
                    ran("record", State::Done, "the record"),
                ],
            );
            assert_eq!(said.matches("the way out").count(), 1, "{said}");
            assert!(
                said.contains(all) && !said.contains("goes on from there"),
                "{said}"
            );
        }
        // One of another user: it says whose it is, and no word sends the person to remove it.
        let another = crate::daemon::install::Locked::Another {
            name: "hive-daemon".to_owned(),
            user: Some("S-1-5-21-1-2-3-1002".to_owned()),
        }
        .to_string();
        for options in [&setup, &undo] {
            let said = says(options, vec![ran("logon", State::Left, &another)]);
            assert_eq!(said.matches("S-1-5-21-1-2-3-1002").count(), 1, "{said}");
            for word in ["command", "administrator", "schtasks"] {
                assert!(!said.contains(word), "{said}");
            }
        }
        let said = says(
            &undo,
            vec![
                ran("logon", State::Left, "the way out"),
                ran("remove_binary", State::Failed, "it is held"),
            ],
        );
        assert!(
            said.contains("the way out")
                && said.contains("stopped: the step remove_binary failed: it is held")
                && said.contains("goes on from there"),
            "{said}"
        );
    }

    #[test]
    fn setup_names_the_folder_of_the_start_at_logon_among_those_that_it_makes() {
        let home = Home::new("setup-command-logon").expect("a folder of the test");
        let user = home.folder().join("user");
        let none = |_: &str| None;
        for system in [System::Linux, System::MacOs] {
            let layout =
                Layout::under(system, &home.folder().join("prefix"), None).expect("a full path");
            let folder = session::logon_folder(system, &none, Some(&user))
                .expect("a folder of the start at logon");
            let named = logon_entries(system, true, &Options::default(), &none, Some(&user));
            assert_eq!(named.as_deref(), Some(folder.as_path()), "{system:?}");
            let missing = steps::missing(&layout, named.as_deref());
            assert!(
                missing.contains(&folder) && missing.contains(&user),
                "{system:?}: setup makes the folder of the entry and each above it: {missing:?}"
            );
            let not_asked = [
                Options {
                    no_logon: true,
                    ..Options::default()
                },
                Options {
                    undo: true,
                    ..Options::default()
                },
            ];
            for options in &not_asked {
                assert_eq!(
                    logon_entries(system, true, options, &none, Some(&user)),
                    None,
                    "{system:?} {options:?}"
                );
            }
            assert_eq!(
                logon_entries(system, false, &Options::default(), &none, Some(&user)),
                None,
                "{system:?}: no start at logon on a system that cannot start one"
            );
        }
        assert_eq!(
            logon_entries(
                System::Windows,
                true,
                &Options::default(),
                &none,
                Some(&user)
            ),
            None,
            "Windows keeps its entry in no folder"
        );
    }

    #[test]
    fn claude_is_passed_on_unread() {
        assert_eq!(
            read(&["claude", "--config-dir", "one", "--no-such-word"]),
            Ok(Asked::Claude(
                ["--config-dir", "one", "--no-such-word"]
                    .map(str::to_owned)
                    .to_vec()
            ))
        );
    }

    /// A command line of the binary's table, with no home: its code, its output and its errors.
    fn line(words: &[&str]) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = crate::cli::run_with(
            crate::cli::COMMANDS,
            words,
            None,
            &|| crate::cli::out::Style::PLAIN,
            &mut Streams {
                input: &mut &b""[..],
                output: &mut output,
                errors: &mut errors,
            },
        );
        (
            code,
            String::from_utf8(output).expect("text"),
            String::from_utf8(errors).expect("text"),
        )
    }

    /// B12's row of `hive setup claude`, under its group `setup`.
    fn claude_row() -> &'static Command {
        crate::setup::claude::COMMAND
            .subcommands
            .iter()
            .find(|command| command.name == "claude")
            .expect("B12's group names claude")
    }

    #[test]
    fn the_row_names_the_command_of_b12_under_it() {
        let names: Vec<&str> = COMMAND.subcommands.iter().map(|under| under.name).collect();
        assert_eq!(names, ["claude"]);
        assert_eq!(COMMAND.subcommands[0].block, "B12");
        let help = crate::cli::words::help::of_one(NAME, &COMMAND);
        assert!(help.contains("\ncommands:\n  claude"), "{help}");
    }

    #[test]
    fn the_help_of_setup_claude_is_that_of_its_row_however_it_is_asked() {
        let expected = crate::cli::words::help::of_one("setup claude", claude_row());
        assert!(expected.contains("--config-dir"), "{expected}");
        for words in [
            &["help", "setup", "claude"][..],
            &["--help", "setup", "claude"],
            &["-h", "setup", "claude"],
            &["setup", "claude", "--help"],
            &["setup", "claude", "-h"],
        ] {
            let (code, output, errors) = line(words);
            assert_eq!(code, ExitCode::SUCCESS, "{words:?}: {errors}");
            assert_eq!(output, expected, "{words:?}");
            assert!(errors.is_empty(), "{words:?}: {errors}");
        }
    }

    #[test]
    fn the_completions_offer_setup_claude_and_its_words() {
        use crate::cli::words::complete::{Shell, script};
        let about = claude_row().about;
        for shell in Shell::ALL {
            let text = script(crate::cli::COMMANDS, shell);
            let marks = match shell {
                Shell::Bash => vec![
                    "hive__subcmd__setup,claude)".to_owned(),
                    "--http --undo --turn-key\"".to_owned(),
                ],
                Shell::Zsh => vec![format!("'claude:{about}'"), "--turn-key[".to_owned()],
                Shell::Fish => vec![
                    format!(
                        "__fish_hive_using_subcommand setup; and not __fish_seen_subcommand_from claude\" -f -a \"claude\" -d '{about}'"
                    ),
                    "__fish_seen_subcommand_from claude\" -l turn-key".to_owned(),
                ],
                Shell::PowerShell => vec![
                    format!(
                        "[CompletionResult]::new('claude', 'claude', [CompletionResultType]::ParameterValue, '{about}')"
                    ),
                    "'hive;setup;claude' {".to_owned(),
                ],
            };
            for mark in marks {
                assert!(text.contains(&mark), "{}: {mark}", shell.name());
            }
        }
    }

    #[test]
    fn the_words_after_claude_reach_the_row_of_b12_unread() {
        let words = ["setup", "claude", "--config-dir", "one", "--no-such-word"];
        match crate::cli::words::engine::read(crate::cli::COMMANDS, &words) {
            Ok(crate::cli::words::Asked::Passed(command, rest)) => {
                assert_eq!((command.name, command.block), ("claude", "B12"));
                assert_eq!(command.about, claude_row().about);
                assert_eq!(rest, ["--config-dir", "one", "--no-such-word"]);
            }
            other => panic!("{other:?}"),
        }
        // A word of setup before it keeps the line setup's own, and `claude` there is wrong.
        match crate::cli::words::engine::read(crate::cli::COMMANDS, &["setup", "--json", "claude"])
        {
            Ok(crate::cli::words::Asked::Passed(command, rest)) => {
                assert_eq!(command.block, "B22");
                assert_eq!(rest, ["--json", "claude"]);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            read(&["--json", "claude"]),
            Err(Wrong::Unknown("claude".to_owned()))
        );
    }

    #[test]
    fn the_row_names_every_word_that_setup_reads() {
        let named: Vec<&str> = COMMAND.words.iter().map(|word| word.name).collect();
        assert_eq!(named, WORDS.to_vec());
        assert_eq!(COMMAND.about, ABOUT);
    }

    #[test]
    fn every_word_reads() {
        let words = [
            "--prefix",
            "p",
            "--home",
            "h",
            "--config-dir",
            "one",
            "--config-dir",
            "two",
            "--no-path",
            "--no-logon",
            "--no-harness",
            "--json",
            "--dry-run",
            "--undo",
            "--remove-home",
        ];
        assert_eq!(
            read(&words),
            Ok(Asked::Setup(Options {
                undo: true,
                prefix: Some(PathBuf::from("p")),
                home: Some(PathBuf::from("h")),
                profiles: vec![PathBuf::from("one"), PathBuf::from("two")],
                no_path: true,
                no_logon: true,
                no_harness: true,
                remove_home: true,
                dry_run: true,
                json: true,
            }))
        );
        assert_eq!(read(&[]), Ok(Asked::Setup(Options::default())));
        for word in WORDS {
            assert!(
                words.contains(&word),
                "{word} is read by the test of every word"
            );
        }
    }

    #[test]
    fn remove_home_without_undo_clashes() {
        assert_eq!(
            read(&["--remove-home"]),
            Err(Wrong::Clash("--remove-home", "--undo"))
        );
        let home = Home::new("setup-command-clash").expect("a folder of the test");
        let (code, output, errors) = ran(home.folder(), &["--remove-home", "--no-path"]);
        assert_eq!(code, ExitCode::from(2));
        assert_eq!(output, "");
        assert!(
            errors.contains("--remove-home goes with --undo alone"),
            "{errors}"
        );
        assert!(errors.contains(USAGE));
    }

    #[test]
    fn an_unknown_word_is_code_2() {
        let home = Home::new("setup-command-unknown").expect("a folder of the test");
        for (words, said) in [
            (
                &["--no-such-word"][..],
                "--no-such-word is no word of hive setup",
            ),
            (&["--prefix"], "--prefix names no folder"),
            (&["--home", ""], "--home names no folder"),
            (&["--no-path", "--no-path"], "--no-path is given twice"),
            (
                &["--prefix", "a", "--prefix", "b"],
                "--prefix is given twice",
            ),
        ] {
            let (code, output, errors) = ran(home.folder(), words);
            assert_eq!(code, ExitCode::from(2), "{words:?}");
            assert_eq!(output, "", "{words:?}");
            assert!(
                errors.starts_with(&format!("hive setup: {said}\n")),
                "{words:?}: {errors}"
            );
        }
        assert_eq!(
            fs_entries(home.folder()),
            0,
            "words that are wrong change nothing"
        );
    }

    /// The count of the entries of a folder.
    fn fs_entries(folder: &Path) -> usize {
        std::fs::read_dir(folder).map_or(0, Iterator::count)
    }

    #[test]
    fn a_full_prefix_is_tidied_and_a_relative_one_is_left() {
        assert_eq!(tidied(Path::new("relative")), PathBuf::from("relative"));
        // A path compares by its parts, so the text is compared, separators and all.
        #[cfg(windows)]
        assert_eq!(
            tidied(Path::new("C:/an/invented/p")).as_os_str(),
            std::ffi::OsStr::new(r"C:\an\invented\p")
        );
    }

    #[test]
    fn a_relative_prefix_is_code_2() {
        let home = Home::new("setup-command-relative").expect("a folder of the test");
        let (code, _, errors) = ran(home.folder(), &["--prefix", "relative", "--dry-run"]);
        assert_eq!(code, ExitCode::from(2));
        assert!(errors.contains("which is no full path"), "{errors}");
    }

    #[test]
    fn remove_after_is_refused_outside_the_temporary_folder() {
        let home = Home::new("setup-command-remove-after").expect("a folder of the test");
        let program = home.folder().join("hive.exe");
        std::fs::write(&program, b"an invented program").expect("a program is written");
        assert_eq!(
            read(&[REMOVE_AFTER, "7", program.to_str().expect("text")]),
            Ok(Asked::RemoveAfter {
                process: 7,
                program: program.clone(),
                made: Vec::new()
            })
        );
        let (code, _, errors) = ran(
            home.folder(),
            &[REMOVE_AFTER, "7", program.to_str().expect("text")],
        );
        assert_eq!(
            code,
            ExitCode::from(2),
            "the test's program is no copy in the temporary folder: {errors}"
        );
        assert!(program.exists(), "nothing is removed");
    }
}
