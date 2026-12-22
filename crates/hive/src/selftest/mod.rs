//! `hive selftest`: a whole Hive set up on this node under a temporary prefix, checked as a person
//! would use it, and removed, with one report.
//!
//! ```text
//! hive selftest [--json] [--checks <check>,...] [--within <seconds>] [--root <folder>]
//! ```
//!
//! The selftest is a mode of the release binary and nothing else: no script, no second program, no
//! network. It makes a prefix of its own under the root of this system ([`prefix`]), and in it a
//! configuration folder of the harness. `hive setup` puts the home and the folder of the binary
//! beside it, and its undo takes them out again ([`steps`]). The selftest runs the checks that
//! are asked ([`check`]) in their one order, each by starting this binary as a child process
//! ([`process`]) with the words that a person types.
//!
//! **No more rights than the user.** It asks for none: no `sudo`, no `runas`, no prompt of
//! elevation. It refuses to run as the superuser of macOS or Linux and as the system account of
//! Windows ([`identity`]), and where User Account Control elevated it, as `hive setup` does. Its
//! report says where it runs elevated on Windows otherwise.
//!
//! **Nothing outside its prefix.** Every file that it writes lies under its prefix, and every
//! child that it starts gets the home, the configuration folder of the harness and the temporary
//! folder of the prefix in its environment, and no variable of a real account.
//!
//! **It removes itself, also when it fails.** A selftest that was killed leaves its prefix with its
//! marker, and the next selftest under the same root sweeps it first ([`prefix::sweep`]).
//!
//! **What it starts ends with it.** A child past its bound is ended with every process that it
//! started ([`process`]), and on Windows every process that the selftest started ends when the
//! selftest ends, also where it is killed ([`job`]).

pub mod check;
pub mod identity;
pub mod job;
pub mod load;
pub mod names;
pub mod prefix;
pub mod process;
pub mod report;
pub mod session;
pub mod steps;
pub mod watch;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use hive_core::clock::{Clock, Entropy};
use hive_core::place::System;

use self::identity::Identity;
use self::prefix::Prefix;
use self::process::Children;
use self::report::{CheckReport, Outcome, Plain};
use self::steps::Context;
use crate::cli::words::{Command, Kind, Run, Streams};
use crate::daemon::sources::{SystemClock, SystemEntropy};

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

/// The time kept, out of `--within`, for undo and the removal of the prefix.
pub const RESERVE: Duration = Duration::from_secs(30);

/// The least time that undo gets, also where the checks before it used the reserve.
pub const UNDO_LEAST: Duration = Duration::from_secs(10);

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
    /// Whether `hive setup` refuses this process as elevated ([`crate::setup::session::elevated`]):
    /// on Windows one that User Account Control elevated, or whose token does not read.
    pub elevated: bool,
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
            elevated: crate::setup::session::elevated(),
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

/// `hive selftest`, a command that runs and is listed nowhere ([`Kind::Hidden`]), and reads its own
/// words ([`run`]): its line in the table of the commands passes them on.
pub const COMMAND: Command = Command {
    name: "selftest",
    phase: 1,
    block: "B25",
    kind: Kind::Hidden,
    about: "Sets up, checks and removes a whole Hive under a prefix.",
    words: &[],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(passed),
};

/// [`run`] as a line of the table of the commands. The home of the command line is not the
/// selftest's: it makes its own, in its prefix.
fn passed(_home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    run(words, streams.output, streams.errors)
}

/// Runs `hive selftest` with the words after `selftest`, on the system's clock and randomness.
pub fn run(words: &[&str], output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    let asked = match Asked::read(words) {
        Ok(asked) => asked,
        Err(wrong) => {
            let _ = writeln!(errors, "hive selftest: {wrong}");
            let _ = errors.write_all(USAGE.as_bytes());
            return Code::Words.into();
        }
    };
    // Kept until this process ends: what the selftest starts ends with it ([`job`]).
    let holds = job::keep(job::hold_this_process());
    let mut report = match Env::of_this_process() {
        Ok(env) => selftest(&asked, &env, &SystemClock, &SystemEntropy),
        Err(_) => {
            let env = Env {
                program: PathBuf::new(),
                system: System::here(),
                vars: BTreeMap::new(),
                identity: None,
                elevated: false,
                nodes: Vec::new(),
                short_homes: Vec::new(),
            };
            Report::refused(&asked, &env, "the system does not say which program runs")
        }
    };
    say_unheld(&mut report, holds, System::here());
    if asked.json {
        let _ = writeln!(output, "{}", report.line());
    } else {
        let _ = output.write_all(report.table().as_bytes());
    }
    report.code().into()
}

/// The selftest itself: sweeps, makes the prefix, runs the checks, undoes, removes, and gives the
/// report. It never panics: a panic inside a check is that check's failure.
pub fn selftest(asked: &Asked, env: &Env, clock: &dyn Clock, entropy: &dyn Entropy) -> Report {
    selftest_with(asked, env, clock, entropy, &steps::Real)
}

/// Says in `left` of `report` that Windows made no job for the selftest, where `holds` is false on
/// `system` Windows, and settles the report again, which fails it: a process that the selftest
/// started may then outlive a selftest that is killed. A refused report stays as it is, and so does
/// a report off Windows, where the selftest makes no job.
fn say_unheld(report: &mut Report, holds: bool, system: System) {
    if system == System::Windows && !holds && report.outcome != Outcome::Refused {
        report.left.push(
            "job: Windows made no job for the selftest, so a process that it started may outlive a selftest that is killed"
                .to_owned(),
        );
        report.settle();
    }
}

/// [`selftest`] with the bodies of the checks given, so that a test holds the order, the undo and
/// the removal around a check that fails or panics.
pub fn selftest_with(
    asked: &Asked,
    env: &Env,
    clock: &dyn Clock,
    entropy: &dyn Entropy,
    steps: &dyn steps::Steps,
) -> Report {
    let started = clock.now();
    let refused = |why: &str| {
        let mut report = Report::refused(asked, env, why);
        report.took_ms = millis(timing::between(started, clock.now()));
        report
    };
    match env.identity {
        Some(identity) if identity.may_run() => {}
        Some(identity) => {
            return refused(&format!(
                "the selftest runs as a user, and this process runs as {}",
                identity.name()
            ));
        }
        None => return refused("the system does not say whom this process runs as"),
    }
    // `hive setup` would refuse this process: said here, before anything is made.
    if env.elevated {
        return refused(
            "User Account Control elevated this process, or its token does not read: run the selftest as the person, from a shell that was not started as administrator",
        );
    }
    // A name that the report cannot replace may pass into it: the run is refused, as an identity
    // that does not read is.
    if env.nodes.is_empty() {
        return refused(
            "the system gives no name of this node, so the report could not replace it",
        );
    }
    if let Some(name) = Plain::of(env, None).unread().first() {
        return refused(&format!(
            "the variable {name} is not UTF-8, so the report could not replace it"
        ));
    }
    let Some(root) = asked.root.clone().or_else(|| prefix::root_of(env)) else {
        return refused("the variables of this process name no folder for the root");
    };
    let made = match make_root(&root) {
        Ok(made) => made,
        Err(error) => return refused(&format!("the root cannot be made: {}", error.kind())),
    };
    let swept = prefix::sweep(&root, env, clock);
    let prefix = match Prefix::make(&root, clock, entropy, asked.checks) {
        Ok(prefix) => prefix,
        Err(error) => {
            unmake_root(&made);
            let mut report = refused(&format!("the root cannot hold a prefix: {}", error.kind()));
            report.swept = swept;
            return report;
        }
    };
    let folder = prefix.folder().to_path_buf();
    let before = watch::list(env, &root, Some(&folder));
    let before_setup = watch::of_prefix(&prefix);
    let plain = Plain::of(env, Some(&folder));
    let children = Children::of(env, &prefix);
    let mut report = Report::begun(asked, env);
    report.swept = swept;
    let end = timing::after(started, asked.within);
    let deadline = timing::after(started, asked.within.saturating_sub(RESERVE));
    let context = |deadline| Context {
        env,
        prefix: &prefix,
        children: &children,
        clock,
        entropy,
        deadline,
        plain: &plain,
        before: &before_setup,
    };
    let mut setup: Option<Outcome> = None;
    for check in Check::ALL.into_iter().filter(|check| *check != Check::Undo) {
        if !asked.checks.holds(check) {
            continue;
        }
        let at = check as usize;
        if check != Check::Setup && setup != Some(Outcome::Passed) {
            let why = if setup.is_some_and(|setup| setup != Outcome::NotRun) {
                "it needs setup, which did not pass"
            } else {
                "it needs setup, which did not run"
            };
            report.checks[at] = CheckReport::of(check, Outcome::NotRun, Some(why.to_owned()));
            continue;
        }
        let now = clock.now();
        let left = timing::between(now, deadline);
        if left < check.bound() {
            report.checks[at] = CheckReport::of(
                check,
                Outcome::NotRun,
                Some(format!(
                    "the time left, {} s, cannot hold its bound of {} s",
                    left.as_secs(),
                    check.bound().as_secs()
                )),
            );
            continue;
        }
        let ran = run_check(
            check,
            steps,
            &context(timing::after(now, check.bound())),
            &mut report,
        );
        if check == Check::Setup {
            setup = Some(ran);
        }
    }
    let mut running = Ok(());
    if setup.is_some() {
        let now = clock.now();
        let until_end = timing::between(now, end).saturating_sub(prefix::REMOVE_WAIT);
        let given = until_end.max(UNDO_LEAST).min(Check::Undo.bound());
        let undone = run_check(
            Check::Undo,
            steps,
            &context(timing::after(now, given)),
            &mut report,
        );
        // An undo that did not pass may have left the daemon up: on macOS and Linux it would outlive
        // this process.
        if undone != Outcome::Passed {
            running = catch_unwind(AssertUnwindSafe(|| {
                steps.stop_daemon(&context(clock.now()))
            }))
            .unwrap_or_else(|_| Err("its stop panicked".to_owned()));
        }
    } else if asked.checks.holds(Check::Undo) {
        report.checks[Check::Undo as usize] = CheckReport::of(
            Check::Undo,
            Outcome::NotRun,
            Some("setup did not run, so there is nothing to take back".to_owned()),
        );
    }
    // Wherever the marker still names an entry at logon, whatever the checks did, the frame asks
    // for its uninstall itself, and takes the name out only where that ended with 0. A prefix whose
    // marker does not read, or names an entry that stays, is kept for the next selftest to sweep.
    let kept = match prefix.marker() {
        Err(error) => Some(format!(
            "marker: {}, so the prefix is kept for the next selftest to sweep",
            plain.said(&format!("it did not read: {error}"))
        )),
        Ok(marker) if marker.logon.is_some() => {
            let taken = catch_unwind(AssertUnwindSafe(|| {
                steps.take_back_logon(&context(clock.now()))
            }))
            .unwrap_or_else(|_| Err("its uninstall panicked".to_owned()))
            .and_then(|()| {
                prefix
                    .mark_logon(None)
                    .map_err(|error| format!("the marker kept its name: {error}"))
            });
            taken.err().map(|why| {
                format!(
                    "logon: the entry at logon of the prefix's home may still be registered ({}), and the prefix is kept for the next selftest to sweep",
                    plain.said(&why)
                )
            })
        }
        Ok(_) => None,
    };
    let running = running.err().map(|why| {
        format!(
            "daemon: the daemon of the prefix may still run ({}), and the prefix is kept for the next selftest to sweep",
            plain.said(&why)
        )
    });
    if kept.is_some() || running.is_some() {
        report.left.extend(kept.into_iter().chain(running));
    } else if let Err(error) = prefix.remove() {
        report.left.push(format!(
            "prefix: {}",
            plain.said(&format!("it could not be removed: {error}"))
        ));
    }
    unmake_root(&made);
    let after = watch::list(env, &root, Some(&folder));
    report.watched = watch::compare(&before, &after);
    for line in &mut report.watched.changed {
        *line = plain.said(line);
    }
    report.took_ms = millis(timing::between(started, clock.now()));
    report.settle();
    report
}

/// Runs one check, with a panic inside it taken as its failure, writes its report and what it
/// measured into `report`, and gives its outcome. The frame times the check and passes what it says
/// through [`Plain`] once more.
fn run_check(
    check: Check,
    steps: &dyn steps::Steps,
    context: &Context<'_>,
    report: &mut Report,
) -> Outcome {
    let began = context.clock.now();
    let mut tree = None;
    let mut hooks = None;
    let mut load = None;
    let mut restart = None;
    quiet_checks();
    IN_CHECK.with(|within| within.set(true));
    let ran = catch_unwind(AssertUnwindSafe(|| match check {
        Check::Setup => steps.setup(context),
        Check::Doctor => steps.doctor(context),
        Check::Session => {
            let (ran, read) = steps.session(context);
            tree = read;
            ran
        }
        Check::Hooks => {
            let (ran, timed) = steps.hooks(context);
            hooks = timed;
            ran
        }
        Check::Load => {
            let (ran, timed) = steps.load(context);
            load = timed;
            ran
        }
        Check::Restart => {
            let (ran, kept) = steps.restart(context);
            restart = kept;
            ran
        }
        Check::Logon => steps.logon(context),
        Check::Undo => steps.undo(context),
    }));
    IN_CHECK.with(|within| within.set(false));
    let mut said = match ran {
        Ok(said) => said,
        Err(panic) => {
            let message = panic
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a panic that says nothing".to_owned());
            CheckReport::of(
                check,
                Outcome::Failed,
                Some(format!("it panicked: {message}")),
            )
        }
    };
    said.check = check.name().to_owned();
    said.took_ms = millis(timing::between(began, context.clock.now()));
    said.said = said.said.as_deref().map(|text| context.plain.said(text));
    let outcome = said.outcome;
    report.checks[check as usize] = said;
    if tree.is_some() {
        report.tree = tree;
    }
    if hooks.is_some() {
        report.hooks = hooks;
    }
    if let Some(load) = load {
        report.load_p99_ms = Some(load.p99_ms);
        report.load_budget_ms = Some(load.budget_ms);
        report.load_floor_p99_ms = load.floor_p99_ms;
    }
    if restart.is_some() {
        report.restart = restart;
    }
    outcome
}

thread_local! {
    /// Whether this thread runs the body of a check, whose panic the report says ([`run_check`]).
    /// It is of the thread: a panic on a thread that a check starts goes to the hook that was there,
    /// and prints.
    static IN_CHECK: Cell<bool> = const { Cell::new(false) };
}

/// Puts a hook of panics before the one that is there, once, which says nothing of a panic inside
/// the body of a check: its message may hold a path or a name, and the report says it through
/// [`Plain`] alone. Every other panic goes to the hook that was there.
fn quiet_checks() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !IN_CHECK.with(Cell::get) {
                before(info);
            }
        }));
    });
}

/// Makes the root with every folder above it that is not there, and gives those that it made, the
/// deepest first.
fn make_root(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let missing: Vec<PathBuf> = root
        .ancestors()
        .take_while(|folder| std::fs::symlink_metadata(folder).is_err())
        .map(Path::to_path_buf)
        .collect();
    std::fs::create_dir_all(root)?;
    Ok(missing)
}

/// Removes the folders that [`make_root`] made, the deepest first, each where it is empty, and
/// stops at the first that is not.
fn unmake_root(made: &[PathBuf]) {
    for folder in made {
        if std::fs::remove_dir(folder).is_err() {
            break;
        }
    }
}

/// A length of time in whole milliseconds.
fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// The arithmetic of the times of the clock and the lengths of the standard library.
pub(crate) mod timing {
    use std::time::Duration;

    use hive_core::time::{Duration as Length, Timestamp};

    /// The time `wait` after `at`, or the last time there is.
    pub fn after(at: Timestamp, wait: Duration) -> Timestamp {
        u64::try_from(wait.as_millis())
            .ok()
            .and_then(|millis| Length::from_millis(millis).ok())
            .and_then(|length| at.checked_add(length))
            .unwrap_or(Timestamp::MAX)
    }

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
    use std::sync::Mutex;

    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::report::{Hooks, Load, Restart, Tree};
    use super::*;

    /// What a fake check does.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Act {
        Pass,
        Fail,
        Panic,
        NotRun,
    }

    /// Bodies of the checks that a test plans: each does its act after the clock moved on by its
    /// time, and notes that it ran, and whether its prefix was there then.
    struct Fake {
        acts: BTreeMap<Check, (Act, Duration)>,
        clock: SimulatedClock,
        ran: Mutex<Vec<(Check, bool)>>,
        /// Each call of `take_back_logon`.
        taken: Mutex<Vec<()>>,
        /// Whether `take_back_logon` removes the entry.
        take_back: bool,
        /// Each call of `stop_daemon`.
        stopped: Mutex<Vec<()>>,
        /// Whether `stop_daemon` stops the daemon.
        stops: bool,
        /// Whether `session` writes a marker that does not read.
        spoils_marker: bool,
    }

    impl Fake {
        fn new(clock: &SimulatedClock, acts: &[(Check, Act, u64)]) -> Self {
            Self {
                acts: acts
                    .iter()
                    .map(|(check, act, seconds)| (*check, (*act, Duration::from_secs(*seconds))))
                    .collect(),
                clock: clock.clone(),
                ran: Mutex::new(Vec::new()),
                taken: Mutex::new(Vec::new()),
                take_back: true,
                stopped: Mutex::new(Vec::new()),
                stops: true,
                spoils_marker: false,
            }
        }

        fn act(&self, check: Check, context: &Context<'_>) -> CheckReport {
            let there = context.prefix.work().is_dir() && context.prefix.harness().is_dir();
            self.ran
                .lock()
                .unwrap_or_else(|held| held.into_inner())
                .push((check, there));
            // The fake `logon` registers its entry as the real one does: its name in the marker.
            if check == Check::Logon {
                context
                    .prefix
                    .mark_logon(Some("hive-daemon-0a1b2c3d"))
                    .expect("the marker takes the name");
            }
            if check == Check::Session && self.spoils_marker {
                std::fs::write(context.prefix.folder().join(prefix::MARKER), b"{")
                    .expect("the marker is spoiled");
            }
            let (act, time) = self
                .acts
                .get(&check)
                .copied()
                .unwrap_or((Act::Pass, Duration::ZERO));
            let length = hive_core::time::Duration::from_millis(
                u64::try_from(time.as_millis()).unwrap_or(0),
            )
            .unwrap_or_default();
            self.clock.advance(length);
            match act {
                Act::Pass => CheckReport::of(check, Outcome::Passed, None),
                Act::Fail => CheckReport::of(
                    check,
                    Outcome::Failed,
                    Some(format!(
                        "{} said no",
                        context.prefix.folder().join("home").display()
                    )),
                ),
                Act::Panic => panic!("the fake {} panics", check.name()),
                Act::NotRun => CheckReport::of(
                    check,
                    Outcome::NotRun,
                    Some("the fake does not run it".to_owned()),
                ),
            }
        }

        fn ran(&self) -> Vec<Check> {
            self.ran
                .lock()
                .unwrap_or_else(|held| held.into_inner())
                .iter()
                .map(|(check, there)| {
                    assert!(there, "the prefix is there while {} runs", check.name());
                    *check
                })
                .collect()
        }
    }

    impl steps::Steps for Fake {
        fn setup(&self, context: &Context<'_>) -> CheckReport {
            self.act(Check::Setup, context)
        }
        fn doctor(&self, context: &Context<'_>) -> CheckReport {
            self.act(Check::Doctor, context)
        }
        fn session(&self, context: &Context<'_>) -> (CheckReport, Option<Tree>) {
            let tree = Tree {
                runs: 1,
                agents: 1,
                sessions: 1,
                calls: 1,
            };
            (self.act(Check::Session, context), Some(tree))
        }
        fn hooks(&self, context: &Context<'_>) -> (CheckReport, Option<Hooks>) {
            (self.act(Check::Hooks, context), None)
        }
        fn load(&self, context: &Context<'_>) -> (CheckReport, Option<Load>) {
            let timed = Load {
                p99_ms: 12,
                budget_ms: 50,
                floor_p99_ms: Some(3),
            };
            (self.act(Check::Load, context), Some(timed))
        }
        fn restart(&self, context: &Context<'_>) -> (CheckReport, Option<Restart>) {
            (self.act(Check::Restart, context), None)
        }
        fn logon(&self, context: &Context<'_>) -> CheckReport {
            self.act(Check::Logon, context)
        }
        fn undo(&self, context: &Context<'_>) -> CheckReport {
            self.act(Check::Undo, context)
        }
        fn take_back_logon(&self, context: &Context<'_>) -> Result<(), String> {
            let _ = context;
            self.taken
                .lock()
                .unwrap_or_else(|held| held.into_inner())
                .push(());
            if self.take_back {
                Ok(())
            } else {
                Err("a stand-in says no".to_owned())
            }
        }
        fn stop_daemon(&self, context: &Context<'_>) -> Result<(), String> {
            assert!(context.prefix.work().is_dir(), "the prefix is still there");
            self.stopped
                .lock()
                .unwrap_or_else(|held| held.into_inner())
                .push(());
            if self.stops {
                Ok(())
            } else {
                Err("hive daemon stop ended with 1".to_owned())
            }
        }
    }

    /// A profile of the test, the environment of a user in it, and the root under it.
    fn profile(word: &str) -> (Home, Env, PathBuf) {
        let home = Home::new(word).expect("a folder of the test");
        let profile = home.folder().join("profile");
        let vars: BTreeMap<String, OsString> = [
            ("HOME", profile.clone()),
            ("USERPROFILE", profile.clone()),
            ("LOCALAPPDATA", profile.join("AppData").join("Local")),
            ("XDG_CACHE_HOME", profile.join(".cache")),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.into_os_string()))
        .collect();
        // On Windows the entries at logon are the tasks of the real user, which `schtasks` takes
        // seconds to list. The frame is the same on every system, so its tests read the places of
        // Linux in the profile of the test there, and `watch` holds the tasks of Windows itself.
        let system = if cfg!(windows) {
            System::Linux
        } else {
            System::here()
        };
        let env = Env {
            program: std::env::current_exe().expect("the test knows its program"),
            system,
            vars,
            identity: Some(Identity::User),
            elevated: false,
            nodes: vec!["quuxbox".to_owned()],
            short_homes: Vec::new(),
        };
        let root = prefix::root_of(&env).expect("the profile names a root");
        (home, env, root)
    }

    fn asked(checks: Checks, within: u64) -> Asked {
        Asked {
            json: true,
            checks,
            within: Duration::from_secs(within),
            root: None,
        }
    }

    fn outcomes(report: &Report) -> Vec<(&str, Outcome)> {
        report
            .checks
            .iter()
            .map(|check| (check.check.as_str(), check.outcome))
            .collect()
    }

    fn start() -> SimulatedClock {
        SimulatedClock::new(Timestamp::from_unix_millis(1_800_000_000_000).expect("a time"))
    }

    #[test]
    fn a_prefix_whose_daemon_may_still_run_is_kept_and_named() {
        for (act, stops, asks) in [
            (Act::Pass, false, 0),
            (Act::Fail, true, 1),
            (Act::Panic, true, 1),
            (Act::Fail, false, 1),
            (Act::Panic, false, 1),
        ] {
            let (_home, env, root) = profile("selftest-daemon-left");
            let clock = start();
            let mut fake = Fake::new(&clock, &[(Check::Undo, act, 1)]);
            fake.stops = stops;
            let report = selftest_with(
                &asked(Checks::of(&[Check::Setup]), 240),
                &env,
                &clock,
                &SeededEntropy::new(11),
                &fake,
            );
            let stopped = fake.stopped.lock().map_or(0, |stopped| stopped.len());
            assert_eq!(
                stopped, asks,
                "{act:?}: the stop is asked where undo did not pass"
            );
            if asks == 0 || stops {
                assert!(report.left.is_empty(), "{act:?}: {:?}", report.left);
                assert!(!root.exists(), "{act:?}: the prefix and the root are gone");
            } else {
                assert_eq!(
                    report.left,
                    [
                        "daemon: the daemon of the prefix may still run (hive daemon stop ended with 1), and the prefix is kept for the next selftest to sweep"
                    ],
                    "{act:?}"
                );
                let kept = std::fs::read_dir(&root).map_or(0, Iterator::count);
                assert_eq!(kept, 1, "{act:?}: the prefix is kept");
            }
        }
    }

    #[test]
    fn a_process_that_setup_would_refuse_is_refused_before_anything_is_made() {
        let (_home, mut env, root) = profile("selftest-elevated");
        env.identity = Some(Identity::Elevated);
        env.elevated = true;
        let clock = start();
        let fake = Fake::new(&clock, &[]);
        let asked = asked(Checks::DEFAULT, 240);
        let report = selftest_with(&asked, &env, &clock, &SeededEntropy::new(12), &fake);
        assert_eq!(report.outcome, Outcome::Refused);
        assert!(
            report
                .line()
                .contains("run the selftest as the person, from a shell"),
            "{}",
            report.line()
        );
        assert!(fake.ran().is_empty() && !root.exists(), "nothing is made");
        // An administrator where User Account Control is off is elevated too, and setup takes them.
        env.elevated = false;
        let report = selftest_with(&asked, &env, &clock, &SeededEntropy::new(13), &fake);
        assert_eq!(report.outcome, Outcome::Passed, "{}", report.line());
    }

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
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(&["--nothing"], &mut output, &mut errors);
        assert_eq!(code, ExitCode::from(Code::Words as u8));
        assert!(output.is_empty());
        assert!(String::from_utf8_lossy(&errors).ends_with(USAGE));
    }

    #[test]
    fn the_selftest_is_a_hidden_line_of_the_table_of_the_commands() {
        let line = crate::cli::COMMANDS
            .iter()
            .find(|command| command.name == "selftest")
            .expect("the table of the commands holds the selftest");
        assert_eq!((line.kind, line.block), (Kind::Hidden, "B25"));
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = crate::cli::run_with(
            crate::cli::COMMANDS,
            &["selftest", "--within", "59"],
            Some(PathBuf::from("home")),
            &|| crate::cli::out::Style::PLAIN,
            &mut Streams {
                input: &mut std::io::empty(),
                output: &mut output,
                errors: &mut errors,
            },
        );
        let said = String::from_utf8_lossy(&errors);
        assert_eq!(code, ExitCode::from(Code::Words as u8), "{said}");
        assert!(output.is_empty());
        assert!(
            said.starts_with("hive selftest: ") && said.ends_with(USAGE),
            "the line passes the words on, and the selftest reads them: {said}"
        );
        assert!(
            !crate::cli::words::help::of_all(crate::cli::COMMANDS).contains("selftest"),
            "the help lists no hidden command"
        );
    }

    #[test]
    fn the_selftest_refuses_root_and_system() {
        let (_home, mut env, root) = profile("selftest-refuse");
        let clock = start();
        let entropy = SeededEntropy::new(11);
        for (identity, kind) in [
            (Some(Identity::Root), "root"),
            (Some(Identity::System), "system"),
            (None, "unknown"),
        ] {
            env.identity = identity;
            let fake = Fake::new(&clock, &[]);
            let report = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
            assert_eq!(report.outcome, Outcome::Refused, "{kind}");
            assert_eq!(
                report.code(),
                Code::Failed,
                "a refused selftest exits with 1 ({kind})"
            );
            assert_eq!(report.identity, kind, "the report names the kind alone");
            assert!(fake.ran().is_empty(), "no check runs as {kind}");
            assert!(
                !root.exists() && !root.parent().is_some_and(Path::exists),
                "nothing is made as {kind}"
            );
            assert!(
                report
                    .checks
                    .iter()
                    .all(|check| check.outcome != Outcome::NotRun
                        || check.said.as_deref().is_some_and(|said| !said.is_empty())),
                "each check asked says why it did not run"
            );
        }
        env.identity = Some(Identity::Elevated);
        let fake = Fake::new(&clock, &[]);
        let report = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
        assert_eq!(
            report.identity, "elevated",
            "an elevated user runs, and is said"
        );
        assert_eq!(report.code(), Code::Passed, "{report:?}");
        assert!(
            !fake.ran().contains(&Check::Logon),
            "a run that does not name logon never calls its body, the one check that touches the start at logon"
        );
    }

    /// The variable that makes [`panic_helper`] run a selftest whose check panics.
    const PANIC_ROLE: &str = "HIVE_SELFTEST_PANIC_HELPER";

    /// What the check `session` of [`panic_helper`] panics with ([`Fake::act`]).
    const PANIC_SAYS: &str = "the fake session panics";

    /// A program of the test below: a selftest whose check `session` panics, which says the
    /// outcome of that check on its standard output. Without its variable it passes at once.
    #[test]
    #[ignore = "a helper program that the test below starts; it does nothing without its variable"]
    fn panic_helper() {
        if std::env::var_os(PANIC_ROLE).is_none() {
            return;
        }
        let (_home, env, _root) = profile("selftest-panic");
        let clock = start();
        let fake = Fake::new(&clock, &[(Check::Session, Act::Panic, 1)]);
        let report = selftest_with(
            &asked(Checks::DEFAULT, 240),
            &env,
            &clock,
            &SeededEntropy::new(9),
            &fake,
        );
        println!(
            "session {:?}",
            report.checks[Check::Session as usize].outcome
        );
    }

    /// The message of a panic inside a check reaches the report through `Plain`, and the standard
    /// error not at all: the hook of panics says nothing of it.
    #[test]
    fn a_panic_inside_a_check_is_said_by_the_report_alone() {
        let output = std::process::Command::new(
            std::env::current_exe().expect("the path of the test executable"),
        )
        .args([
            "selftest::tests::panic_helper",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(PANIC_ROLE, "1")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the helper runs");
        let said = String::from_utf8_lossy(&output.stdout);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{said}{errors}");
        assert!(said.contains("session Failed"), "{said}");
        assert!(
            !said.contains(PANIC_SAYS) && !errors.contains(PANIC_SAYS),
            "the panic is said outside the report: {said}{errors}"
        );
    }

    /// A job that Windows did not make is said in `left` and fails a run that had passed; a job made,
    /// another system, and a refused report change nothing.
    #[test]
    fn a_job_that_windows_did_not_make_is_said_and_fails_the_run() {
        let (_home, env, _root) = profile("selftest-unheld");
        let clock = start();
        let steps = Fake::new(&clock, &[]);
        let passed = selftest_with(
            &asked(Checks::DEFAULT, 240),
            &env,
            &clock,
            &SeededEntropy::new(5),
            &steps,
        );
        assert_eq!(passed.outcome, Outcome::Passed, "{passed:?}");
        let mut unheld = passed.clone();
        say_unheld(&mut unheld, false, System::Windows);
        assert_eq!(unheld.outcome, Outcome::Failed);
        assert_eq!(unheld.code(), Code::Failed);
        assert!(
            unheld.left.len() == passed.left.len() + 1
                && unheld
                    .left
                    .last()
                    .is_some_and(|line| line.starts_with("job: ")),
            "{:?}",
            unheld.left
        );
        for (holds, system) in [
            (true, System::Windows),
            (false, System::Linux),
            (false, System::MacOs),
        ] {
            let mut same = passed.clone();
            say_unheld(&mut same, holds, system);
            assert_eq!(same, passed, "{holds} on {system:?}");
        }
        let refused = Report::refused(&asked(Checks::DEFAULT, 240), &env, "no");
        let mut still = refused.clone();
        say_unheld(&mut still, false, System::Windows);
        assert_eq!(still, refused, "a refused report stays refused");
    }

    /// A run whose checks were each not run or skipped checked nothing, and fails: here the body of
    /// every check, undo too, says that it did not run.
    #[test]
    fn a_run_that_checked_nothing_fails() {
        let (_home, env, _root) = profile("selftest-nothing");
        let clock = start();
        let steps = Fake::new(&clock, &Check::ALL.map(|check| (check, Act::NotRun, 1)));
        let report = selftest_with(
            &asked(Checks::DEFAULT, 240),
            &env,
            &clock,
            &SeededEntropy::new(3),
            &steps,
        );
        assert!(
            report
                .checks
                .iter()
                .all(|check| matches!(check.outcome, Outcome::NotRun | Outcome::Skipped)),
            "{report:?}"
        );
        assert_eq!(report.outcome, Outcome::Failed);
        assert_eq!(report.code(), Code::Failed);
    }

    /// A node that the system gives no name of, and a variable of a name that is not UTF-8, are
    /// refused before anything is made: the report could not replace the name.
    #[test]
    fn a_name_that_the_report_cannot_replace_is_refused() {
        #[cfg(unix)]
        let broken = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![b'q', 0xff, b'x'])
        };
        #[cfg(windows)]
        let broken = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[u16::from(b'q'), 0xd800, u16::from(b'x')])
        };
        let (_home, env, root) = profile("selftest-nameless");
        let mut nameless = env.clone();
        nameless.nodes = Vec::new();
        let mut unread = env;
        unread.vars.insert("USER".to_owned(), broken);
        for (env, says) in [
            (nameless, "no name of this node"),
            (unread, "USER is not UTF-8"),
        ] {
            let clock = start();
            let fake = Fake::new(&clock, &[]);
            let report = selftest_with(
                &asked(Checks::DEFAULT, 240),
                &env,
                &clock,
                &SeededEntropy::new(4),
                &fake,
            );
            assert_eq!(report.outcome, Outcome::Refused, "{says}");
            assert!(
                report.left.iter().any(|left| left.contains(says))
                    || report.checks.iter().any(|check| check
                        .said
                        .as_deref()
                        .is_some_and(|said| said.contains(says))),
                "{says}: {report:?}"
            );
            assert!(fake.ran().is_empty(), "no check ran");
            assert!(!root.exists(), "no root was made");
        }
    }

    /// Wherever the marker still names an entry at logon once the checks ended, as after a `logon`
    /// that panicked before its uninstall, the frame asks for the uninstall itself: the prefix goes
    /// where it removed the entry, and stays, said in `left`, where it did not.
    #[test]
    fn the_frame_takes_back_an_entry_that_the_marker_still_names() {
        let (_home, env, root) = profile("selftest-takeback");
        let clock = start();
        let entropy = SeededEntropy::new(6);
        let logon = Checks::read("logon").expect("logon reads");
        for take_back in [true, false] {
            let mut fake = Fake::new(&clock, &[(Check::Logon, Act::Panic, 1)]);
            fake.take_back = take_back;
            let report = selftest_with(&asked(logon, 240), &env, &clock, &entropy, &fake);
            assert_eq!(fake.taken.lock().expect("the calls").len(), 1, "{report:?}");
            assert_eq!(
                report.checks[Check::Logon as usize].outcome,
                Outcome::Failed
            );
            let runs = std::fs::read_dir(&root).map_or(0, Iterator::count);
            if take_back {
                assert!(report.left.is_empty(), "{report:?}");
                assert!(!root.exists(), "the prefix is gone: {report:?}");
            } else {
                assert_eq!(report.left.len(), 1, "{report:?}");
                assert!(
                    report.left[0].starts_with("logon: ") && report.left[0].contains("kept"),
                    "{report:?}"
                );
                assert_eq!(runs, 1, "the prefix is kept for the next sweep");
                std::fs::remove_dir_all(&root).expect("the test clears the root");
            }
        }
        // Without `logon`, the frame asks for no uninstall.
        let fake = Fake::new(&clock, &[]);
        let _ = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
        assert!(fake.taken.lock().expect("the calls").is_empty());
    }

    /// A marker that does not read once the checks ended may have lost the name of an entry at
    /// logon, so the prefix is kept, said in `left`, for the next sweep.
    #[test]
    fn a_marker_that_does_not_read_keeps_the_prefix() {
        let (_home, env, root) = profile("selftest-spoiled");
        let clock = start();
        let entropy = SeededEntropy::new(7);
        let mut fake = Fake::new(&clock, &[]);
        fake.spoils_marker = true;
        let report = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
        assert_eq!(report.left.len(), 1, "{report:?}");
        assert!(report.left[0].starts_with("marker: "), "{report:?}");
        assert_eq!(std::fs::read_dir(&root).map_or(0, Iterator::count), 1);
        assert!(fake.taken.lock().expect("the calls").is_empty());
    }

    #[test]
    fn a_failing_check_still_takes_setup_back_and_removes_the_prefix() {
        let (_home, env, root) = profile("selftest-undo");
        let clock = start();
        let entropy = SeededEntropy::new(5);
        let all = Checks::of(&Check::ALL);

        // A check that fails and one that panics end themselves; every other runs, then undo.
        let fake = Fake::new(
            &clock,
            &[
                (Check::Session, Act::Panic, 1),
                (Check::Hooks, Act::Fail, 1),
            ],
        );
        let report = selftest_with(&asked(all, 240), &env, &clock, &entropy, &fake);
        assert_eq!(fake.ran(), Check::ALL.to_vec(), "every check ran, in order");
        assert_eq!(
            outcomes(&report),
            vec![
                ("setup", Outcome::Passed),
                ("doctor", Outcome::Passed),
                ("session", Outcome::Failed),
                ("hooks", Outcome::Failed),
                ("load", Outcome::Passed),
                ("restart", Outcome::Passed),
                ("logon", Outcome::Passed),
                ("undo", Outcome::Passed),
            ]
        );
        assert_eq!(
            report.checks[2].said.as_deref(),
            Some("it panicked: the fake session panics")
        );
        let said = if cfg!(windows) {
            "<prefix>\\home said no"
        } else {
            "<prefix>/home said no"
        };
        assert_eq!(
            report.checks[3].said.as_deref(),
            Some(said),
            "what a check says holds no path"
        );
        assert_eq!(report.checks[2].took_ms, 1000, "the frame times a check");
        assert_eq!(
            (report.outcome, report.code()),
            (Outcome::Failed, Code::Failed)
        );
        assert!(
            report.tree.is_none(),
            "a check that panicked measured nothing"
        );
        assert_eq!(
            (
                report.load_p99_ms,
                report.load_budget_ms,
                report.load_floor_p99_ms
            ),
            (Some(12), Some(50), Some(3)),
            "load, named, ran in its place and its timing is kept"
        );
        assert!(
            !root.exists(),
            "the prefix is gone, and the root that the selftest made with it"
        );
        assert!(
            report.left.is_empty() && report.watched.changed.is_empty(),
            "{report:?}"
        );

        // A setup that panics is still taken back, and nothing else runs.
        for act in [Act::Panic, Act::Fail] {
            let fake = Fake::new(&clock, &[(Check::Setup, act, 0)]);
            let report = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
            assert_eq!(fake.ran(), vec![Check::Setup, Check::Undo], "{act:?}");
            assert_eq!(
                outcomes(&report),
                vec![
                    ("setup", Outcome::Failed),
                    ("doctor", Outcome::NotRun),
                    ("session", Outcome::NotRun),
                    ("hooks", Outcome::NotRun),
                    ("load", Outcome::Skipped),
                    ("restart", Outcome::NotRun),
                    ("logon", Outcome::Skipped),
                    ("undo", Outcome::Passed),
                ],
                "{act:?}"
            );
            assert_eq!(report.code(), Code::Failed);
            assert!(
                !root.exists(),
                "the prefix is gone after a setup that failed ({act:?})"
            );
        }

        // An undo that panics still lets the prefix go.
        let fake = Fake::new(&clock, &[(Check::Undo, Act::Panic, 0)]);
        let report = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
        assert_eq!(report.checks[7].outcome, Outcome::Failed);
        assert!(
            !root.exists(),
            "the prefix is gone after an undo that panicked"
        );

        // A root that was there before stays, with what else it holds.
        let stage = root.join("stage-00000000000a");
        std::fs::create_dir_all(&stage).expect("a stage of the runner");
        let fake = Fake::new(&clock, &[]);
        let report = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
        assert_eq!(report.code(), Code::Passed, "{report:?}");
        assert!(report.tree.is_some(), "what a check measured is kept");
        assert_eq!(
            (
                report.load_p99_ms,
                report.load_budget_ms,
                report.load_floor_p99_ms
            ),
            (None, None, None),
            "load runs only where it is named"
        );
        assert_eq!(report.watched.before, report.watched.after);
        let left: Vec<_> = std::fs::read_dir(&root)
            .expect("the root stays")
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(
            left,
            vec![OsString::from("stage-00000000000a")],
            "only the stage is left"
        );
    }

    #[test]
    fn a_check_the_time_left_cannot_hold_is_not_run() {
        let (_home, env, root) = profile("selftest-time");
        let clock = start();
        let entropy = SeededEntropy::new(9);
        // Of 240 s, 210 are for the checks. Setup takes 100 s: 110 are left, which holds a check
        // of 60 s and not hooks, of 120 s. Session takes 55 s: 55 are left, which holds no check
        // of 60 s.
        let fake = Fake::new(
            &clock,
            &[
                (Check::Setup, Act::Pass, 100),
                (Check::Doctor, Act::Pass, 0),
                (Check::Session, Act::Pass, 55),
            ],
        );
        let report = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
        assert_eq!(
            fake.ran(),
            vec![Check::Setup, Check::Doctor, Check::Session, Check::Undo]
        );
        assert_eq!(
            outcomes(&report),
            vec![
                ("setup", Outcome::Passed),
                ("doctor", Outcome::Passed),
                ("session", Outcome::Passed),
                ("hooks", Outcome::NotRun),
                ("load", Outcome::Skipped),
                ("restart", Outcome::NotRun),
                ("logon", Outcome::Skipped),
                ("undo", Outcome::Passed),
            ]
        );
        assert_eq!(
            report.checks[3].said.as_deref(),
            Some("the time left, 55 s, cannot hold its bound of 120 s")
        );
        assert_eq!(
            report.checks[5].said.as_deref(),
            Some("the time left, 55 s, cannot hold its bound of 60 s")
        );
        assert_eq!(
            report.code(),
            Code::Passed,
            "a check that was not run is said, and fails nothing"
        );
        assert_eq!(report.took_ms, 155_000);
        assert!(!root.exists());

        // Undo runs where the checks used the reserve, with at least its least time.
        let fake = Fake::new(&clock, &[(Check::Setup, Act::Pass, 300)]);
        let report = selftest_with(&asked(Checks::DEFAULT, 240), &env, &clock, &entropy, &fake);
        assert_eq!(fake.ran(), vec![Check::Setup, Check::Undo]);
        assert_eq!(report.checks[7].outcome, Outcome::Passed);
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
