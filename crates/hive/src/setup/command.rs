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
//! Where another user can write into the home, setup says so at its end on the standard error, with the command that
//! mends it, by the check of `hive doctor` ([`crate::doctor::checks::store::rights`]). It changes no right by itself, and its
//! code stays that of its steps.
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

use crate::cli::out::text::printable;
use crate::cli::words::{Command, Kind, Run, Streams, Value, Word};
use crate::daemon::command::{refused_for, start_refused_for};
use crate::daemon::install;
use crate::doctor::checks::{on_path, store};
use crate::doctor::report::{Findings, Id};

use super::alone::{Alone, Another, alone};
use super::binary;
use super::harness::{self, Again, Call};
use super::joins::{claude_options, setup_claude};
use super::layout::{Layout, NoLayout};
use super::past;
use super::path;
use super::record::{self, PathDone};
use super::serving::{self, Serving};
use super::session;
use super::steps::{self, Found, Options, Outcome, Real, State, carry_out, planned, tell};

/// The words that setup and undo take. Undo takes the same words as setup, so a program that set
/// up with some words undoes with them; where the home holds a record, the record decides what is
/// taken back, and a word that differs from it is said and passed over.
pub const WORDS: [&str; 12] = [
    "--prefix",
    "--home",
    "--config-dir",
    "--no-path",
    "--no-logon",
    "--no-harness",
    "--no-import",
    "--json",
    "--dry-run",
    "--undo",
    harness::GONE,
    "--remove-home",
];

/// The name of the command.
pub const NAME: &str = "setup";

/// What the command prints where its words are wrong.
pub const USAGE: &str = "usage: hive setup [--prefix <folder>] [--home <folder>] [--config-dir <folder>]... [--no-path] [--no-logon] [--no-harness] [--no-import] [--json] [--dry-run]\n       hive setup --undo [the same words] [--gone <folder>]... [--remove-home]\n       hive setup claude [--config-dir <folder>]... [--dry-run] [--undo]\n";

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
            name: "--no-import",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Leaves the past sessions of the profiles out, now and at every later setup.",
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
            name: harness::GONE,
            value: Value::Path,
            many: true,
            required: false,
            about: "With --undo, a profile that is deleted for good, whose folder is not there.",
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
            harness::GONE => {
                options.gone.push(folder(harness::GONE)?);
                continue;
            }
            "--no-path" => &mut options.no_path,
            "--no-logon" => &mut options.no_logon,
            "--no-harness" => &mut options.no_harness,
            "--no-import" => &mut options.no_import,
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
    if !options.gone.is_empty() && !options.undo {
        return Err(Wrong::Clash(harness::GONE, "--undo"));
    }
    if options.remove_home && !options.undo {
        return Err(Wrong::Clash("--remove-home", "--undo"));
    }
    Ok(Asked::Setup(options))
}

/// The folders of `--gone` that undo takes for deleted, and what is wrong with each other one: it was
/// seen to be there, or none of the records knows it. Without a record, as in a second undo, nothing
/// hangs on it. One that does not open, as behind a link that leads
/// nowhere, is not there: the person decides. The folder of a record in the home stands for its profile,
/// whose own folder nobody may know any more, as one behind a link that is gone too.
fn said_gone(
    options: &Options,
    record: Option<&record::Record>,
    home: &Path,
) -> (Vec<PathBuf>, Vec<String>) {
    let of_record: Vec<&PathBuf> = record
        .into_iter()
        .flat_map(|record| record.profiles().iter().chain(&record.looked_at))
        .collect();
    let (mut gone, mut wrong) = (Vec::new(), Vec::new());
    for folder in &options.gone {
        let folder = &std::path::absolute(folder).unwrap_or_else(|_| folder.clone());
        let fits = harness::gone_as(folder, &of_record);
        if harness::is_record(home, folder) {
            gone.push(folder.clone());
        } else if folder.is_dir() {
            wrong.push(format!(
                "the folder {}, which --gone names, is there, and undo cleans it as any other",
                folder.display()
            ));
        } else if let [known] = fits.as_slice() {
            gone.push((*known).clone());
        } else if !fits.is_empty() {
            let fits: Vec<String> = fits.iter().map(|fit| fit.display().to_string()).collect();
            wrong.push(format!(
                "--gone {} may be each of {}: name it as it stands there",
                folder.display(),
                fits.join(" and ")
            ));
        } else if harness::holds_record(home, folder)
            || (record.is_none() && harness::unnamed(home, &[]).is_empty())
        {
            gone.push(folder.clone());
        } else {
            wrong.push(format!(
                "no record knows a profile at {}, which --gone names",
                folder.display()
            ));
        }
    }
    (gone, wrong)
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
            tell(errors, "hive setup", &wrong.to_string());
            let _ = write!(errors, "{USAGE}");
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
                if harness::read(
                    &profile,
                    &record.program,
                    None,
                    &harness::Known::of(home, &profile, &record.program),
                ) == harness::Profile::Clear =>
            {
                steps::remove_profile(&mut record, &profile);
            }
            _ => {}
        }
    }
    if record != before
        && let Err(error) = record::write(home, &record)
    {
        let file = record::file(home);
        let says = format!(
            "the record {} does not name the profile: {error}",
            file.display()
        );
        tell(errors, "hive setup claude", &says);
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
                let says = format!("{} is left: {error}", program.display());
                tell(errors, "hive setup", &says);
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
            let says = format!("--prefix names {}, which is no full path", prefix.display());
            tell(errors, "hive setup", &says);
            let _ = write!(errors, "{USAGE}");
            return ExitCode::from(2);
        }
        // The command makes --home a full path above, so this is the guard of the layout alone.
        Err(NoLayout::HomeNotFull(home)) => {
            let says = format!("--home names {}, which is no full path", home.display());
            tell(errors, "hive setup", &says);
            let _ = write!(errors, "{USAGE}");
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
    // Before the look, so that what this run finds is not changed by another one. It is held to the end.
    let alone = if options.dry_run {
        None
    } else {
        match only(&options, &layout, user.as_deref(), &env, errors) {
            Ok(alone) => Some(alone),
            Err(Another) => return ExitCode::FAILURE,
        }
    };
    let made = alone.as_ref().map_or(&[][..], Alone::made);
    let found = match found(&options, layout, user.as_deref(), &env, made) {
        Ok(found) => found,
        Err(error) => {
            tell(errors, "hive setup", &error.to_string());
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
            tell(errors, "hive setup", &refused.to_string());
            ExitCode::FAILURE
        }
        Ok(outcome) => {
            let again = found.again(&options);
            let code = ended(
                &outcome,
                &options,
                &found.layout,
                &again,
                found.in_a_session.is_some(),
                output,
                errors,
            );
            if !outcome.undo && !outcome.done() {
                let now = serving::serving(&found.layout.home, &found.layout.program());
                if let Some(start) = steps::start_by_hand(&outcome, &found, &now) {
                    tell(errors, "hive setup", &start);
                }
            }
            if !outcome.undo
                && let Some(open) = open_to_others(&found.layout.home)
            {
                tell(errors, "hive setup", &open);
            }
            if outcome.done() && !options.json {
                for next in steps::all_last_words(&options, &outcome, &found, &doer) {
                    tell(output, "hive setup", &next);
                }
            }
            code
        }
    }
}

/// What setup says of a home into which another user can write, or whose rights do not read, with what mends it, in the
/// words of the doctor. `None` for a home that is the user's alone, and for one that is not there.
fn open_to_others(home: &Path) -> Option<String> {
    let mut findings = Findings::of(Id::Home);
    if home.is_dir() {
        store::rights(home, &mut findings);
    }
    let check = findings.check();
    let advice = check.advice?;
    Some(format!(
        "{} To mend it, {advice}",
        ended_by_a_stop(&check.says)
    ))
}

/// `text` with a stop at its end.
fn ended_by_a_stop(text: &str) -> String {
    let text = text.trim_end_matches('.');
    format!("{text}.")
}

/// The lock of this run over the home ([`super::alone`]). Where another setup or undo holds it, this
/// one says so. Where the system gives none, it says that too, and goes on.
fn only(
    options: &Options,
    layout: &Layout,
    user: Option<&Path>,
    env: &dyn Fn(&str) -> Option<OsString>,
    errors: &mut dyn Write,
) -> Result<Alone, Another> {
    let home = &layout.home;
    let mut profiles = harness::profiles(&options.profiles, env, user.unwrap_or(Path::new("")));
    profiles.extend(harness::kept_profiles(home));
    if let Ok(Some(record)) = record::read(home) {
        profiles.extend_from_slice(record.profiles());
    }
    let settings: Vec<PathBuf> = profiles
        .iter()
        .map(|profile| super::claude::settings(profile))
        .collect();
    let alone = alone(layout, !options.undo, &settings);
    match &alone {
        Err(Another) => tell(
            errors,
            "hive setup",
            &format!(
                "another setup or undo of {} is at work, and this one changed nothing: run it again once that one has ended",
                home.display()
            ),
        ),
        Ok(Alone::Without(why)) => tell(
            errors,
            "hive setup",
            &format!(
                "no lock is taken over {}: {why}. So nothing keeps a second setup or undo of it away: run one at a time",
                home.display()
            ),
        ),
        Ok(Alone::Held(_)) => {}
    }
    alone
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
    made: &[PathBuf],
) -> io::Result<Found> {
    let this = plain(std::env::current_exe().map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("the binary does not say where it lies: {error}"),
        )
    })?);
    let program = layout.program();
    let record = record::read(&layout.home)?;
    let named_home = (!layout.default_home).then_some(layout.home.as_path());
    let mut looked = match user {
        Some(user) => harness::profiles(&options.profiles, env, user),
        None => harness::profiles(&options.profiles, env, Path::new(""))
            .into_iter()
            .filter(|profile| profile.is_absolute())
            .collect(),
    };
    let program_of_record = record
        .as_ref()
        .filter(|_| options.undo)
        .map_or_else(|| program.clone(), |record| record.program.clone());
    let installed = program_of_record.is_file();
    let state = |profile: &Path| {
        if options.undo {
            harness::owned(profile, &program_of_record, named_home, &layout.home, user)
        } else {
            let known = harness::Known::of(&layout.home, profile, &program_of_record);
            harness::read(profile, &program_of_record, named_home, &known)
        }
    };
    if options.undo {
        // Every profile that anything knows of, beside those that the words name.
        let own = user.map(|user| user.join(".claude"));
        looked.extend(
            user.map(|user| harness::profiles(&[], env, user))
                .unwrap_or_default(),
        );
        looked.extend(own.filter(|own| own.is_dir()));
        looked.extend(harness::kept_profiles(&layout.home));
        looked.extend(record.iter().flat_map(|record| record.looked_at.clone()));
    }
    let (gone, mut wrong) = said_gone(options, record.as_ref(), &layout.home);
    let is_gone = |profile: &Path| gone.iter().any(|gone| harness::same_folder(gone, profile));
    looked.retain(|profile| !is_gone(profile));
    let states: Vec<(PathBuf, harness::Profile)> = looked
        .iter()
        .filter(|_| options.undo || !options.no_harness)
        .cloned()
        .map(|profile| {
            let state = state(&profile);
            (profile, state)
        })
        .collect();
    // With `--no-harness`, undo looks at them, and changes none but those of the record.
    let profiles = if options.no_harness {
        Vec::new()
    } else {
        states.clone()
    };
    // The state of each profile of the record too, whatever its record says, for undo.
    let recorded: Vec<(PathBuf, harness::Profile)> = record
        .as_ref()
        .filter(|_| options.undo)
        .map_or(&[][..], record::Record::profiles)
        .iter()
        .filter(|profile| !is_gone(profile))
        .map(|profile| {
            let state = state(profile);
            (profile.clone(), state)
        })
        .collect();
    let call = Call::of(&layout, if installed { &program_of_record } else { &this });
    let standing = profiles
        .iter()
        .chain(&recorded)
        .filter_map(|(profile, _): &(PathBuf, harness::Profile)| {
            harness::standing(profile, &layout.home, user, &call).map(|why| (profile.clone(), why))
        })
        .collect();
    let no_limit = (profiles.iter())
        .map(|(profile, _)| profile)
        .filter(|profile| {
            let known = harness::Known::of(&layout.home, profile, &layout.program());
            harness::ends_with_no_limit(profile, &known)
        })
        .cloned()
        .collect();
    let unnamed = if options.undo {
        let of_record = recorded.iter().map(|(profile, _)| profile);
        let known: Vec<PathBuf> = looked
            .iter()
            .chain(of_record)
            .chain(&gone)
            .cloned()
            .collect();
        harness::unnamed(&layout.home, &known)
    } else {
        Vec::new()
    };
    let of_record: Vec<&PathBuf> = record
        .iter()
        .filter(|_| options.undo)
        .flat_map(|record| record.profiles().iter().chain(&record.looked_at))
        .collect();
    let known: Vec<(PathBuf, harness::Profile)> = states.iter().chain(&recorded).cloned().collect();
    let away = if options.undo {
        harness::away(&layout.home, &of_record, &known)
    } else {
        Vec::new()
    };
    if options.undo && !options.no_harness {
        let not_there = known.iter().filter(|(profile, state)| {
            *state == harness::Profile::NoFolder
                && options.profiles.contains(profile)
                && !away.iter().any(|away| harness::same_folder(away, profile))
        });
        for (profile, _) in not_there {
            wrong.push(format!(
                "there is no folder {}, which --config-dir names, and no record knows it",
                profile.display()
            ));
        }
        wrong.dedup();
    }
    // Which record in the home is the one of a folder that is not there, nobody knows.
    let stale = if options.undo && away.is_empty() {
        let kept: Vec<&Path> = states
            .iter()
            .chain(&recorded)
            .filter(|(_, state)| {
                use harness::Profile::{Part, Set, Unreadable};
                matches!(state, Set | Part(_) | Unreadable(_))
            })
            .map(|(profile, _)| profile.as_path())
            .collect();
        harness::stale(&layout.home, &kept, &unnamed)
    } else {
        Vec::new()
    };
    // What the home keeps of a profile that stands goes only once its settings hold the person's own
    // status line again.
    let left: Vec<&Path> = states
        .iter()
        .chain(&recorded)
        .map(|(profile, _)| profile.as_path())
        .collect();
    let mut lines_kept = harness::lines_kept(&layout.home, &left);
    lines_kept.retain(|(_, folder, _)| stale.contains(folder));
    lines_kept.sort();
    lines_kept.dedup_by(|one, other| one.1 == other.1);
    let mut stale = stale;
    stale.retain(|stale| !lines_kept.iter().any(|(_, folder, _)| folder == stale));
    // Without a record, an entry on the Path is Hive's only where its program stands there already.
    let ours = installed && layout.prefix.is_none();
    let path = match (record.is_none() && !options.no_path, user) {
        (true, Some(user)) if options.undo => path::found(&layout.bin, env, user, ours)?,
        (true, Some(_)) => path::own_entry(&layout.bin, ours)?,
        _ => PathDone::NotAsked,
    };
    let logon = session::logon(
        layout.system,
        env,
        &|path| path.exists(),
        &session::owner,
        session::user(),
    );
    // In the shell of a session the system alone may start the daemon that setup stops. So it is asked
    // now whether it answers, before anything is stopped: that its socket is there does not say so.
    let in_a_session = if options.undo { None } else { refused_for() };
    let logon = logon && (in_a_session.is_none() || install::answers().is_ok());
    let entries = logon_entries(layout.system, logon, options, env, user);
    let noted = record
        .as_ref()
        .is_none_or(|record| record.logon == Some(record::LogonDone::Installed));
    let left_out =
        options.no_import || record.as_ref().and_then(|record| record.import_asked) == Some(false);
    let past = profiles
        .iter()
        .filter(|(_, state)| !options.undo && !left_out && *state != harness::Profile::NoFolder)
        .map(|(profile, _)| {
            let looked = past::looked(&layout.home, &past::projects(profile));
            (profile.clone(), looked)
        })
        .collect();
    let entry = (options.undo && !options.no_logon && logon && !noted)
        .then(|| steps::entry_of(&this, &layout.home))
        .flatten();
    let (serving, first) = if options.undo {
        (Serving::Not { before: false }, None)
    } else {
        let first = on_path(&crate::doctor::machine::Real, "hive")
            .filter(|first| !options.no_path && !binary::same_file(first, &program))
            .filter(|first| {
                let path = env("PATH").unwrap_or_default();
                first.parent().is_some_and(|other| {
                    serving::first_before(layout.system, &path, &layout.bin, other)
                })
            });
        (serving::serving(&layout.home, &program), first)
    };
    let start_refused =
        in_a_session.is_some() && start_refused_for(&program, &layout.home).is_some();
    Ok(Found {
        in_a_session,
        start_refused,
        at_the_desktop: session::at_the_desktop(),
        serving,
        first,
        this_is_installed: installed && binary::same_file(&this, &program),
        logon,
        elevated: session::elevated(),
        home_exists: layout.home.is_dir() && !made.contains(&layout.home),
        database: super::made::holds_hive(&layout.home),
        unproven: if options.undo {
            super::made::Unproven::default()
        } else {
            super::made::unproven(&layout.home)
        },
        gone,
        wrong,
        missing: steps::missing(&layout, entries.as_deref(), made),
        this,
        installed,
        record,
        profiles,
        recorded,
        standing,
        no_limit,
        unnamed,
        away,
        entry,
        stale,
        lines_kept: lines_kept
            .into_iter()
            .map(|(profile, _, line)| (profile, line))
            .collect(),
        past,
        looked,
        default_home: user.map(|user| user.join(".hive")),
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
        tell(errors, "hive setup", &refused.to_string());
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
            tell(errors, "hive setup would fail", &ran.says);
            code = ExitCode::FAILURE;
        } else if !options.json {
            // A step passed over says how things are, and not what setup would do.
            let begins = if ran.state == State::Skipped {
                "hive setup"
            } else {
                "hive setup would"
            };
            tell(output, begins, &ran.says);
        }
    }
    code
}

/// The end of a run: the outcome as JSON, or, once, the step at which a failed run stopped and why,
/// that the daemon was not started again where that failed too, and what to run next. A run that
/// went to its end and left an entry of the start at logon that this user may not change says that
/// alone, with what is left to do. In the shell of a session it does not name `--no-logon`, which is
/// refused there.
fn ended(
    outcome: &Outcome,
    options: &Options,
    layout: &Layout,
    again: &Again,
    in_a_session: bool,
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
            tell(errors, "hive setup", &ran.says);
        }
    }
    // This program is there, whatever became of the installed one.
    let call = Call::of(
        layout,
        &std::env::current_exe().map_or_else(|_| layout.program(), plain),
    );
    let call = call.after(again);
    let setup = call.again("setup", &[], "");
    let undo = if options.undo {
        call.again("setup --undo", &[], "")
    } else {
        call.line("setup --undo", &[])
    };
    if !stopped {
        let says = if options.undo {
            "All else is taken back, and that entry stays".to_owned()
        } else {
            format!(
                "All else is set up. While that entry stands, this home has no start at logon of its own, and {setup} adds one once it is gone"
            )
        };
        let _ = writeln!(errors, "{}", printable(&says));
        return ExitCode::FAILURE;
    }
    let mut failed = outcome
        .steps
        .iter()
        .filter(|ran| ran.state == State::Failed);
    let logon = failed.clone().any(|ran| ran.step == "logon");
    // What failed says the command that ends it, and the same words again would not.
    let ends = failed.clone().any(|ran| ran.says.ends_with(harness::ENDS));
    let stops_at_the_record = failed.clone().any(|ran| ran.step == "record");
    if let Some(ran) = failed.next() {
        let begins = format!("hive setup: stopped: the step {} failed", ran.step);
        tell(errors, &begins, &ran.says);
    }
    for ran in failed {
        tell(errors, "hive setup: failed as well", &ran.says);
    }
    if ends {
        return ExitCode::FAILURE;
    }
    let next = if options.undo {
        format!("{undo} again goes on from there")
    } else if logon && !options.no_logon && !in_a_session {
        format!(
            "{setup} again goes on from there, with --no-logon it goes on without the start at logon, and {undo} takes back what was done"
        )
    } else {
        format!("{setup} again goes on from there, and {undo} takes back what was done")
    };
    let says = if stops_at_the_record {
        format!("Once that file may be written, {next}")
    } else {
        let file = record::file(&layout.home);
        format!(
            "The steps that ran are in the record {}: {next}",
            file.display()
        )
    };
    let _ = writeln!(errors, "{}", printable(&says));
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

    /// A home that is not there, as after a run that failed before it made one, has no rights to say.
    #[test]
    fn a_home_that_is_not_there_is_open_to_nobody() {
        let home = Home::new("setup-no-home").expect("a home of the test");
        assert_eq!(open_to_others(&home.folder().join("not-there")), None);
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
        let says_in = |in_a_session: bool, options: &Options, steps: Vec<steps::Ran>| {
            let outcome = Outcome {
                setup: steps::FORMAT,
                undo: options.undo,
                steps,
                record: None,
            };
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = ended(
                &outcome,
                options,
                &layout,
                &Again::of(options),
                in_a_session,
                &mut output,
                &mut errors,
            );
            assert_eq!(code, ExitCode::FAILURE);
            assert!(output.is_empty(), "the standard output holds no failure");
            String::from_utf8(errors).expect("text")
        };
        let says = |options: &Options, steps| says_in(false, options, steps);
        let setup = Options::default();
        // The flag is refused in the shell of a session, so no word there sends the person to it.
        let failed = vec![ran("logon", State::Failed, "no entry was registered")];
        let said = says_in(true, &setup, failed);
        assert!(
            said.contains("again goes on from there") && !said.contains("--no-logon"),
            "{said}"
        );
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
            said.contains("again goes on from there") && said.contains(" setup --undo"),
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
            said.contains(" setup --undo") && !said.contains("--no-logon"),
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
            let missing = steps::missing(&layout, named.as_deref(), &[]);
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

    /// The entry of the folder on the user's path is the person's where no record names it: under a
    /// prefix, and in the default layout where no program of Hive stands in the folder. The way is the
    /// one that the command goes: the test reads the user's path, and writes nothing.
    #[cfg(windows)]
    #[test]
    fn an_entry_that_stands_on_the_path_is_the_persons_without_a_record() {
        let text = crate::setup::registry::user_path(crate::setup::registry::ENVIRONMENT)
            .expect("the user's path reads")
            .map(|value| value.text)
            .unwrap_or_default();
        let plain = |entry: &&str| {
            let path = Path::new(entry);
            path.is_absolute() && !entry.contains('%') && !entry.ends_with('\\')
        };
        // A user without an entry of their own has none that setup could have written.
        let Some(entry) = text.split(';').find(plain) else {
            return;
        };
        let home = Home::new("setup-found-path").expect("a folder of the test");
        let mut layout = Layout::under(System::here(), home.folder(), None).expect("a full path");
        layout.bin = PathBuf::from(entry);
        if layout.program().exists() {
            return;
        }
        for prefix in [layout.prefix.clone(), None] {
            let layout = Layout {
                prefix,
                ..layout.clone()
            };
            for (undo, no_path) in [(false, false), (true, false), (false, true)] {
                let options = Options {
                    undo,
                    no_path,
                    no_harness: true,
                    no_logon: true,
                    ..Options::default()
                };
                let found = found(
                    &options,
                    layout.clone(),
                    Some(home.folder()),
                    &|_| None,
                    &[],
                )
                .expect("the machine is found");
                let wanted = if no_path {
                    record::PathDone::NotAsked
                } else {
                    record::PathDone::WasThere
                };
                assert_eq!(found.path, wanted, "undo {undo}, --no-path {no_path}");
            }
        }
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
            "--no-import",
            "--json",
            "--dry-run",
            "--undo",
            "--gone",
            "three",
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
                gone: vec![PathBuf::from("three")],
                no_import: true,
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
        assert_eq!(
            read(&["--gone", "one"]),
            Err(Wrong::Clash("--gone", "--undo"))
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
