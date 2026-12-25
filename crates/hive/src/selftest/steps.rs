//! The body of each check: the command lines of this binary that it runs, and what it holds of
//! their answers.
//!
//! `setup`, `doctor` and `undo` run the commands of block B22 as a person runs them:
//!
//! | Check | Runs | Holds |
//! |---|---|---|
//! | `setup` | this binary, `setup --prefix <prefix> --home <home> --config-dir <harness> --no-path --no-logon --json`, which puts itself into `bin` of the prefix, starts the daemon of the home and runs `hive setup claude` | it ends with 0, and its outcome says that the binary, the daemon and the profile are done ([`SETUP_STEPS`]) |
//! | `doctor` | `bin/hive doctor --config-dir <harness> --json`, with `bin` first on its path and `--only` for each of its checks but [`NOT_ASKED`] | the report holds each check asked and no other, and none fails |
//! | `undo` | `bin/hive setup` with the words of setup and `--undo --remove-home` | the files of the prefix are those that it held before setup ([`watch::of_prefix`]) |
//!
//! **The path of the doctor.** The doctor fails where another `hive` comes first on the path, as
//! on a node whose person uses Hive. The selftest leaves the person's path alone (`--no-path`), so
//! it gives the doctor the path that setup would have made: `bin` of the prefix, then the person's
//! own.
//!
//! **The harness of the person is never started.** One check of the doctor, [`NOT_ASKED`], starts the
//! `claude` of the path for its version, so the selftest leaves that one out and asks every other by
//! its name, from the doctor's own list: a check that a later build adds is asked too. The other
//! checks of the harness are about Hive: `hooks` reads the profile that setup wrote and what the node
//! forbids, and `roundtrip` starts Hive's own hook against the daemon of the prefix. Neither asks for
//! `claude`, so a failure of either is a failure here.
//!
//! **The folder of the doctor** is the top of the disk that holds the prefix. The doctor gives a tool
//! of the system ten seconds and goes on without it, as `schtasks` on a machine under load, and a
//! tool that runs on in a folder of the prefix keeps Windows from removing it.
//!
//! **What undo runs with.** Undo removes the installed binary, so `undo` first takes back an entry
//! at logon that the marker still names, and leaves the binary where that fails: it alone removes
//! the entry later ([`super::prefix`]). Where setup stopped before the binary was in place, this
//! binary undoes it, and so it does where the installed one does not start, as where a policy of the
//! node forbids it ([`undo_by_this`]). On Windows a copy of the installed binary removes it a moment after undo has
//! ended, and is then removed itself, so `undo` lists the files again until they are as before and
//! the copy is gone, or its time is.
//!
//! **A daemon that may still run.** Where undo did not pass, the frame asks `hive daemon stop`
//! ([`Steps::stop_daemon`]). Where that does not end with 0 the prefix is kept, and the report names
//! it in `left`.
//!
//! Every other child that a check starts is this binary in `bin` of the prefix too. Each but
//! the doctor runs in the folder `work` of the prefix, each has the variables of [`Children`] and is
//! bounded by the time left of the
//! check, and each of undo by at least [`super::prefix::SWEEP_BOUND`]. A child
//! that does not start, that outlives its bound or that ends with another code than 0 fails its
//! check, which says the first line that the child wrote.
//!
//! **What the tree holds** is read from the API of the prefix's daemon, through the client of the
//! command line ([`crate::cli::client::Client`]): the newest run, its tree, and what each of its
//! agents used. The daemon folds what a hook wrote a little after the hook is answered, so a check
//! reads the tree again, [`FOLD_PAUSE`] apart, until it holds what the check made or the time of the
//! check is gone. `hooks` reads the log beside it, for the ends of its calls ([`seen`]), and waits
//! for them by a bound of its own ([`LATE_MOST`]).
//!
//! **The start at logon** of the system is touched by `logon` alone, which runs only where it is
//! named: every child of a check passes [`may_ask`], which refuses `hive daemon install` and
//! `hive daemon uninstall` to every other check. `setup`, `session`, `hooks`, `restart` and
//! `undo` start and stop the daemon of the prefix's home and nothing more, but that `undo` takes
//! back an entry that `logon` left.

use std::collections::BTreeSet;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_api::contract::live::{EventItem, EventPage};
use hive_api::contract::views::{One, RunPage, RunTree, Uses};
use hive_core::clock::{Clock, Entropy};
use hive_core::event::tool::ToolOutcome;
use hive_core::event::{Data, ReadEvent};
use hive_core::place::System;
use hive_core::time::Timestamp;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::check::Check;
use super::load::{self, Kept, Post as _};
use super::prefix::Prefix;
use super::process::{self, Child, Children, Ran};
use super::report::{CheckReport, Hooks, Load, Outcome, Percentiles, Plain, Restart, Tree};
use super::session::{self, Played, Settings, Shell};
use super::watch::{self, List};
use super::{Env, timing};
use crate::cli::client::Client;
use crate::daemon::paths::HOOK_KEY;
use crate::doctor::report::{FORMAT as DOCTOR_FORMAT, Id};
use crate::setup::steps::{FORMAT as SETUP_FORMAT, Outcome as SetupOutcome, State};

/// The pause between two reads of the tree while the daemon folds what the hooks wrote.
pub const FOLD_PAUSE: Duration = Duration::from_millis(250);

/// The most that one request to the API of the prefix's daemon waits.
pub const ASK_WAIT: Duration = Duration::from_secs(10);

/// What the report says of how `setup`, `doctor` and `undo` ran: through the commands of block B22.
/// The form of the report only grows, so its key `stand` stays, and a report of a build from before
/// the commands were there says `stand-in`.
pub const STAND: &str = "b22";

/// The steps of `hive setup` that `setup` holds as done, by their names in its outcome: the binary,
/// the start of the daemon and the profile of the harness.
pub const SETUP_STEPS: [&str; 3] = ["place_binary", "logon", "harness"];

/// The one check of the doctor that the selftest does not ask: it starts the `claude` of the person,
/// which the selftest never does.
pub const NOT_ASKED: Id = Id::Harness;

/// The budget of Hive's share of a call of a hook of the form `command` at the 99th percentile, in
/// milliseconds: its round trip less the start of an empty process (block B12).
pub const HOOK_BUDGET_MS: u64 = 50;

/// The calls of a tool that `hooks` makes and times in each form of a hook.
pub const HOOK_CALLS: u32 = 100;

/// The most events of one page of the log, which holds the ends of both forms.
pub const EVENTS_MOST: u32 = 1000;

/// The least calls from which `hooks` judges a budget, where the time of the check cut the rest.
pub const HOOK_LEAST: u32 = 30;

/// The calls of a tool that `restart` makes while no daemon runs.
pub const DOWN_CALLS: u32 = 10;

/// The code of `hive daemon status` where no daemon of the home runs (block B14).
pub const STATUS_DOWN: i32 = 3;

/// The most that the empty process of [`hooks`] may take before it is ended.
pub const EMPTY_BOUND: Duration = Duration::from_secs(10);

/// The time that `hooks` keeps, out of its own, for the daemon to come to hold the calls made: its
/// rounds end that long before its deadline, so that the tree and the log are read for that long
/// also where the calls were cut.
pub const TREE_SETTLE: Duration = Duration::from_secs(5);

/// The most that `hooks` waits, after its last call, for the daemon to hold the calls made. A hook
/// that delivers later than that fails the check as one that delivers nothing.
///
/// The daemon has written a call to its log when it answers the hook, and folds it into the tree a
/// little later, so the usual wait is that of a fold. The bound is far over it on purpose: a whole
/// selftest, its hundred rounds included, took under 15 s on a hosted runner of Windows that
/// measured coverage, and a run that was cut has about [`TREE_SETTLE`] here alone. So a machine does
/// not fail by it for being slow.
pub const LATE_MOST: Duration = Duration::from_secs(30);

/// The empty process at the 99th percentile, in milliseconds, from which `hooks` says it beside a
/// call over http that is over [`HOOK_BUDGET_MS`]. A call over http takes some 10 ms, so with
/// such an empty process beside it the machine has used up nearly the whole budget by itself.
pub const NEAR_BUDGET_MS: u64 = 40;

/// The words of `hive daemon` that register or remove the start at logon, which only `logon` asks.
pub const LOGON_WORDS: &[&str] = &["install", "uninstall"];

/// Whether `check` may ask this binary for `words`: every check but `logon` is refused the words
/// of [`LOGON_WORDS`], so that no other check touches the start at logon of the system.
pub fn may_ask(check: Check, words: &[&str]) -> bool {
    check == Check::Logon || !matches!(words, ["daemon", word, ..] if LOGON_WORDS.contains(word))
}

/// What every check runs with.
///
/// Every child that a check starts is bounded by the less of its own bound and [`Context::left`],
/// so that the check ends by its deadline and the run within `--within`.
pub struct Context<'a> {
    /// The selftest's own process.
    pub env: &'a Env,
    /// The prefix.
    pub prefix: &'a Prefix,
    /// The environment of every child.
    pub children: &'a Children,
    /// The clock of the system.
    pub clock: &'a dyn Clock,
    /// The randomness of the system.
    pub entropy: &'a dyn Entropy,
    /// The time by which this check has ended: its start and its bound, which the time left of
    /// the run holds, or for undo the end of the run less the removal of the prefix, and at least
    /// [`super::UNDO_LEAST`] after its start.
    pub deadline: Timestamp,
    /// What replaces the paths and names in what a check says of a child.
    pub plain: &'a Plain,
    /// The files of the prefix before setup ([`watch::of_prefix`]), as undo leaves them.
    pub before: &'a List,
}

impl Context<'_> {
    /// The time left before the deadline, by the clock, or zero.
    pub fn left(&self) -> Duration {
        timing::between(self.clock.now(), self.deadline)
    }
}

/// The bodies of the checks, which a test replaces.
pub trait Steps {
    /// [`setup`].
    fn setup(&self, context: &Context<'_>) -> CheckReport;
    /// [`doctor`].
    fn doctor(&self, context: &Context<'_>) -> CheckReport;
    /// [`session()`](fn@session).
    fn session(&self, context: &Context<'_>) -> (CheckReport, Option<Tree>);
    /// [`hooks`].
    fn hooks(&self, context: &Context<'_>) -> (CheckReport, Option<Hooks>);
    /// [`load`].
    fn load(&self, context: &Context<'_>) -> (CheckReport, Option<Load>);
    /// [`restart`].
    fn restart(&self, context: &Context<'_>) -> (CheckReport, Option<Restart>);
    /// [`logon`].
    fn logon(&self, context: &Context<'_>) -> CheckReport;
    /// [`undo`].
    fn undo(&self, context: &Context<'_>) -> CheckReport;
    /// `hive daemon uninstall` of the prefix's home, which the frame asks wherever the marker
    /// still names an entry at logon once the checks ended ([`super::prefix::take_back_logon`]).
    ///
    /// # Errors
    ///
    /// Why the entry may still be registered.
    fn take_back_logon(&self, context: &Context<'_>) -> Result<(), String>;
    /// `hive daemon stop` of the prefix's home, which the frame asks where undo did not pass
    /// ([`super::prefix::stop_daemon`]).
    ///
    /// # Errors
    ///
    /// Why the daemon may still run.
    fn stop_daemon(&self, context: &Context<'_>) -> Result<(), String>;
}

/// The bodies of this module.
pub struct Real;

impl Steps for Real {
    fn setup(&self, context: &Context<'_>) -> CheckReport {
        setup(context)
    }
    fn doctor(&self, context: &Context<'_>) -> CheckReport {
        doctor(context)
    }
    fn session(&self, context: &Context<'_>) -> (CheckReport, Option<Tree>) {
        session(context)
    }
    fn hooks(&self, context: &Context<'_>) -> (CheckReport, Option<Hooks>) {
        hooks(context)
    }
    fn load(&self, context: &Context<'_>) -> (CheckReport, Option<Load>) {
        load(context)
    }
    fn restart(&self, context: &Context<'_>) -> (CheckReport, Option<Restart>) {
        restart(context)
    }
    fn logon(&self, context: &Context<'_>) -> CheckReport {
        logon(context)
    }
    fn undo(&self, context: &Context<'_>) -> CheckReport {
        undo(context)
    }
    fn take_back_logon(&self, context: &Context<'_>) -> Result<(), String> {
        super::prefix::take_back_logon(context.prefix, context.env, context.children, context.clock)
    }
    fn stop_daemon(&self, context: &Context<'_>) -> Result<(), String> {
        super::prefix::stop_daemon(context.prefix, context.env, context.children, context.clock)
    }
}

/// The bound of a child of a check.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bound {
    /// The time left of the check.
    Left,
    /// The time left of the check, and at least [`super::prefix::SWEEP_BOUND`]: for a child that
    /// takes back what the check registered, which runs also where the check used up its time.
    Own,
}

impl Bound {
    /// The bound of a child in `context`.
    fn of(self, context: &Context<'_>) -> Duration {
        self.within(context.left())
    }

    /// The bound of a child where `left` is the time left of the check.
    fn within(self, left: Duration) -> Duration {
        match self {
            Bound::Left => left,
            Bound::Own => left.max(super::prefix::SWEEP_BOUND),
        }
    }
}

/// How a check asks this binary for its words, within a bound: the binary of the prefix in a run, a
/// stand-in in a test.
pub type Ask<'a> = &'a mut dyn FnMut(&[&str], Bound) -> io::Result<Ran>;

/// What a panic said.
fn panic_said(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic that says nothing".to_owned())
}

/// A check that held.
fn passed(check: Check) -> CheckReport {
    CheckReport::of(check, Outcome::Passed, None)
}

/// A check that did not hold, because of `why`.
fn failed(check: Check, why: String) -> CheckReport {
    CheckReport::of(check, Outcome::Failed, Some(why))
}

/// The first line of what a child wrote, its errors before its output, or `nothing`.
fn first_line(ran: &Ran) -> String {
    [&ran.errors, &ran.output]
        .into_iter()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .find_map(|text| {
            text.lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "nothing".to_owned())
}

/// `ran`, where it ended with 0 within its bound; otherwise the failure of `check`, which says how
/// `what` ended and the first line that it wrote.
fn held(check: Check, what: &str, ran: io::Result<Ran>) -> Result<Ran, CheckReport> {
    let ran = ran.map_err(|error| failed(check, format!("{what} did not start: {error}")))?;
    if ran.timed_out {
        return Err(failed(
            check,
            format!("{what} did not end within its bound of {} ms", ran.took_ms),
        ));
    }
    match ran.code {
        Some(0) => Ok(ran),
        Some(code) => Err(failed(
            check,
            format!("{what} ended with {code}: {}", first_line(&ran)),
        )),
        None => Err(failed(
            check,
            format!("{what} was ended by a signal: {}", first_line(&ran)),
        )),
    }
}

/// Runs this binary in `bin` of the prefix with `words` for `check`, within `bound`; refuses words
/// that [`may_ask`] refuses to it.
fn hive_by(context: &Context<'_>, check: Check, words: &[&str], bound: Bound) -> io::Result<Ran> {
    let program = process::in_prefix(context.prefix, context.env.system);
    hive_of(
        context,
        program,
        context.children,
        check,
        words,
        bound,
        context.prefix.work(),
    )
}

/// [`hive_by`] of the binary `program`, with the environment `children`, in the folder `folder`.
fn hive_of(
    context: &Context<'_>,
    program: PathBuf,
    children: &Children,
    check: Check,
    words: &[&str],
    bound: Bound,
    folder: PathBuf,
) -> io::Result<Ran> {
    if !may_ask(check, words) {
        return Err(io::Error::other(format!(
            "the check {} may not touch the start at logon",
            check.name()
        )));
    }
    let child = Child {
        program,
        args: process::words(words),
        folder,
        input: Vec::new(),
        bound: bound.of(context),
    };
    process::run(&child, children, context.clock)
}

/// The words of `hive setup` for `prefix`, which its undo takes too: the binary, the home and the
/// configuration folder of the prefix, and neither the person's path nor the start at logon.
fn setup_words(prefix: &Prefix) -> Vec<String> {
    let text = |path: &Path| path.display().to_string();
    vec![
        "setup".to_owned(),
        "--prefix".to_owned(),
        text(prefix.folder()),
        "--home".to_owned(),
        text(&prefix.home()),
        "--config-dir".to_owned(),
        text(&prefix.harness()),
        "--no-path".to_owned(),
        "--no-logon".to_owned(),
        "--json".to_owned(),
    ]
}

/// `setup`: the binary, the hooks and the status line in place, and the daemon of the prefix up,
/// all through `hive setup` of this binary (the module doc).
pub fn setup(context: &Context<'_>) -> CheckReport {
    let check = Check::Setup;
    let words = setup_words(context.prefix);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let ran = hive_of(
        context,
        context.env.program.clone(),
        context.children,
        check,
        &words,
        Bound::Left,
        context.prefix.work(),
    );
    match held(check, "hive setup", ran) {
        Ok(ran) => set_up(&ran.output).map_or_else(|why| failed(check, why), |()| passed(check)),
        Err(failure) => failure,
    }
}

/// Holds that the outcome that `hive setup --json` printed says each of [`SETUP_STEPS`] done: a
/// step that setup passed over ends with 0 too, and the checks after it stand on what it does.
fn set_up(output: &[u8]) -> Result<(), String> {
    let outcome: SetupOutcome = serde_json::from_slice(output)
        .map_err(|error| format!("the outcome of hive setup did not read: {error}"))?;
    if outcome.setup != SETUP_FORMAT || outcome.undo {
        return Err("the outcome of hive setup is not that of a setup".to_owned());
    }
    for step in SETUP_STEPS {
        let mut ran = outcome.steps.iter().filter(|ran| ran.step == step);
        match ran.next() {
            None => return Err(format!("hive setup ran no step {step}")),
            Some(first) => {
                if let Some(ran) = [first]
                    .into_iter()
                    .chain(ran)
                    .find(|ran| ran.state != State::Done)
                {
                    return Err(format!(
                        "hive setup did not do its step {step}: {}",
                        ran.says
                    ));
                }
            }
        }
    }
    Ok(())
}

/// `doctor`: no check of `hive doctor` that is asked fails (the module doc).
pub fn doctor(context: &Context<'_>) -> CheckReport {
    let check = Check::Doctor;
    let asks = match DoctorAsks::of(context.children, context.prefix) {
        Ok(asks) => asks,
        Err(error) => {
            return failed(
                check,
                format!("the path of the doctor cannot be made: {error}"),
            );
        }
    };
    let words: Vec<&str> = asks.words.iter().map(String::as_str).collect();
    let ran = hive_of(
        context,
        process::in_prefix(context.prefix, context.env.system),
        &asks.children,
        check,
        &words,
        Bound::Left,
        asks.folder,
    );
    judged(ran, &asked_of_the_doctor())
}

/// The checks that the selftest asks of the doctor, in the doctor's order: every one that it has but
/// [`NOT_ASKED`].
fn asked_of_the_doctor() -> Vec<String> {
    Id::ALL
        .into_iter()
        .filter(|id| *id != NOT_ASKED)
        .map(|id| id.to_string())
        .collect()
}

/// How the selftest starts the doctor (the module doc).
struct DoctorAsks {
    /// Its words: the configuration folder of the prefix, and `--only` for each check asked.
    words: Vec<String>,
    /// Its environment: that of every child, with `bin` of the prefix first on the path.
    children: Children,
    /// Its folder: the top of the disk that holds the prefix.
    folder: PathBuf,
}

impl DoctorAsks {
    /// An error where a folder of the path cannot be joined to another.
    fn of(children: &Children, prefix: &Prefix) -> io::Result<Self> {
        let mut words = vec![
            "doctor".to_owned(),
            "--config-dir".to_owned(),
            prefix.harness().display().to_string(),
            "--json".to_owned(),
        ];
        for id in asked_of_the_doctor() {
            words.extend(["--only".to_owned(), id]);
        }
        Ok(Self {
            words,
            children: doctors(children, prefix)?,
            folder: top(prefix),
        })
    }
}

/// The folder of the doctor (the module doc): the top of the disk that holds `prefix`.
fn top(prefix: &Prefix) -> PathBuf {
    let folder = prefix.folder();
    folder.ancestors().last().unwrap_or(folder).to_path_buf()
}

/// The environment of the doctor (the module doc): that of every child, with `bin` of the prefix
/// first on the path. An error where a folder of the path cannot be joined to another.
fn doctors(children: &Children, prefix: &Prefix) -> io::Result<Children> {
    let mut children = children.clone();
    let name = children
        .vars
        .keys()
        .find(|name| name.eq_ignore_ascii_case("PATH"))
        .cloned()
        .unwrap_or_else(|| "PATH".to_owned());
    let own = children.vars.get(&name).cloned().unwrap_or_default();
    let path = std::env::join_paths(
        std::iter::once(prefix.bin())
            .chain(std::env::split_paths(&own).filter(|folder| !folder.as_os_str().is_empty())),
    )
    .map_err(io::Error::other)?;
    children.vars.insert(name, path);
    Ok(children)
}

/// The report of `hive doctor --json` as the selftest reads it: the ids and the states as text, so
/// that a check of an id or a state that this reader does not know is held like any other.
#[derive(Deserialize)]
struct Doctor {
    /// The version of the format.
    doctor: u32,
    /// The checks.
    checks: Vec<Found>,
}

/// One check of a [`Doctor`].
#[derive(Deserialize)]
struct Found {
    /// Its id.
    id: String,
    /// What it found: `pass`, `skip`, `warn` or `fail`.
    state: String,
}

/// The report of `doctor` from how `hive doctor --json` ran with `--only` for each of `asked`: passed
/// where its report reads, holds each check asked and no other, and each is `pass`, `skip` or `warn`.
/// The failure names every other by its id, and leaves out what they say: that names folders of the
/// node and its proxy, and the report holds none. The doctor ends with 1 where a check failed, so that
/// code is held against the report, and any other but 0 is a failure.
fn judged(ran: io::Result<Ran>, asked: &[String]) -> CheckReport {
    let check = Check::Doctor;
    let what = "hive doctor";
    let ran = match ran {
        Ok(ran) if ran.code == Some(1) && !ran.timed_out => ran,
        ran => match held(check, what, ran) {
            Ok(ran) => ran,
            Err(failure) => return failure,
        },
    };
    let report: Doctor = match serde_json::from_slice(&ran.output) {
        Ok(report) => report,
        Err(error) => {
            return failed(
                check,
                format!(
                    "the report of {what} did not read: {error}: {}",
                    first_line(&ran)
                ),
            );
        }
    };
    if report.doctor != DOCTOR_FORMAT || report.checks.is_empty() {
        return failed(
            check,
            format!(
                "the report of {what} is of the format {} with {} checks",
                report.doctor,
                report.checks.len()
            ),
        );
    }
    let missing: Vec<&str> = asked
        .iter()
        .map(String::as_str)
        .filter(|id| report.checks.iter().all(|found| found.id != *id))
        .collect();
    if !missing.is_empty() {
        return failed(
            check,
            format!("the report of {what} leaves out {}", missing.join(", ")),
        );
    }
    if let Some(found) = report
        .checks
        .iter()
        .find(|found| !asked.contains(&found.id))
    {
        return failed(
            check,
            format!(
                "the report of {what} holds {}, which was not asked",
                found.id
            ),
        );
    }
    let wrong: Vec<&str> = report
        .checks
        .iter()
        .filter(|found| !matches!(found.state.as_str(), "pass" | "skip" | "warn"))
        .map(|found| found.id.as_str())
        .collect();
    if wrong.is_empty() != (ran.code == Some(0)) {
        return failed(
            check,
            format!(
                "{what} ended with {}, and its report holds {} checks that failed",
                code_of(&ran),
                wrong.len()
            ),
        );
    }
    if wrong.is_empty() {
        passed(check)
    } else {
        failed(check, format!("{what} fails {}", wrong.join(", ")))
    }
}

/// `session`: the session played, and its run, its agent, its session and its call of a tool in
/// the tree that the API gives.
///
/// It passes where every handler and the status line ended with 0 and the tree of the newest run,
/// which holds the session played, holds an agent, a session and a call of a tool.
pub fn session(context: &Context<'_>) -> (CheckReport, Option<Tree>) {
    let check = Check::Session;
    let Playing { settings, played } = match Playing::of(context, check) {
        Ok(playing) => playing,
        Err(failure) => return (failure, None),
    };
    let fired = match session::play(
        &settings,
        &played,
        context.children,
        &Shell::of(context.env.system, &context.children.vars),
        context.left(),
        context.clock,
    ) {
        Ok(fired) => fired,
        Err(why) => {
            return (
                failed(check, format!("the session cannot be played: {why}")),
                None,
            );
        }
    };
    for fired in fired {
        let what = format!("the handler of {}", fired.point);
        if let Err(failure) = held(check, &what, Ok(fired.ran)) {
            return (failure, None);
        }
    }
    let (tree, why) = tree_until(context, Some(&played.session), session_held);
    match (tree, why) {
        (Some(tree), None) => (passed(check), Some(tree)),
        (tree, Some(why)) => (failed(check, why), tree),
        (None, None) => (
            failed(check, "the tree of the session was not read".to_owned()),
            None,
        ),
    }
}

/// A session that a check plays point by point, through the hooks that setup wrote, under an id
/// of its own.
struct Playing {
    /// The settings that setup wrote.
    settings: Settings,
    /// The id and the folder of the session.
    played: Played,
}

impl Playing {
    /// Reads the settings and draws the id of the session, or the failure of `check`.
    fn of(context: &Context<'_>, check: Check) -> Result<Self, CheckReport> {
        let system = context.env.system;
        let settings = Settings::read(
            &context.prefix.harness(),
            &process::in_prefix(context.prefix, system),
            &context.prefix.home(),
            system,
        )
        .map_err(|why| failed(check, format!("the session cannot be played: {why}")))?;
        let drawn = hive_core::clock::draw(context.clock, context.entropy).map_err(|_| {
            failed(
                check,
                "the system gave no randomness for the id of the session".to_owned(),
            )
        })?;
        Ok(Self {
            settings,
            played: Played {
                session: drawn.uuid().to_string(),
                work: context.prefix.work(),
            },
        })
    }

    /// Fires the handlers of `point` with the call `call`: their round trip together in
    /// milliseconds, where each ended with 0 within its bound, and otherwise the failure of
    /// `check`.
    fn held(
        &self,
        context: &Context<'_>,
        check: Check,
        point: &str,
        call: u32,
    ) -> Result<u64, CheckReport> {
        let fired = session::fire(
            &self.settings,
            &self.played,
            context.children,
            point,
            call,
            context.left(),
            context.clock,
        )
        .map_err(|why| failed(check, format!("the session cannot be played: {why}")))?;
        let mut took: u64 = 0;
        for fired in fired {
            let what = format!("the handler of {}", fired.point);
            took = took.saturating_add(held(check, &what, Ok(fired.ran))?.took_ms);
        }
        Ok(took)
    }
}

/// Whether the tree of the session played holds what `session` asks: a run, an agent, a session
/// and a call of a tool.
fn session_held(tree: &Tree) -> bool {
    tree.runs >= 1 && tree.agents >= 1 && tree.sessions >= 1 && tree.calls >= 1
}

/// Whether one of `ids`, the harness's ids of the sessions of a run, is `session`.
fn harness_ids_hold<'a>(mut ids: impl Iterator<Item = Option<&'a str>>, session: &str) -> bool {
    ids.any(|id| id == Some(session))
}

/// What the tree of the newest run holds, or `None` where there is no run yet, or where
/// `session` names a session of the harness that the newest run does not hold.
fn tree(context: &Context<'_>, session: Option<&str>) -> io::Result<Option<Tree>> {
    let client = Client::find(&context.prefix.home())?;
    let Some(item) = newest_run(context, &client)? else {
        return Ok(None);
    };
    tree_in(context, &client, &item, session)
}

/// The newest run with its tree, or `None` where there is no run yet.
fn newest_run(context: &Context<'_>, client: &Client) -> io::Result<Option<RunTree>> {
    let page: RunPage = asked(context, client, "/v1/runs?limit=1")?;
    let Some(newest) = page.items.first() else {
        return Ok(None);
    };
    let run = newest.run.id;
    let tree: One<RunTree> = asked(context, client, &format!("/v1/runs/{run}/tree"))?;
    Ok(Some(tree.item))
}

/// What the tree `item` holds, or `None` as [`tree`] says it.
fn tree_in(
    context: &Context<'_>,
    client: &Client,
    item: &RunTree,
    session: Option<&str>,
) -> io::Result<Option<Tree>> {
    tree_of(
        item.sessions
            .iter()
            .map(|view| view.session.harness_id.as_ref().map(|id| id.as_str())),
        item.sessions.len(),
        &item.agents,
        session,
        |agent| {
            let agent = agent.agent.id;
            let uses: One<Uses> = asked(context, client, &format!("/v1/agents/{agent}/uses"))?;
            Ok(uses
                .item
                .tools
                .iter()
                .map(|tool| tool.calls.get())
                .sum::<u64>())
        },
    )
}

/// What the daemon holds of the session that `hooks` played.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Seen {
    /// The calls that the tree of its run holds, of both forms.
    calls: u32,
    /// The calls of the form `command` whose end the log holds.
    command: u32,
    /// The calls of the form `http` whose end the log holds.
    http: u32,
}

/// What the daemon holds of the session that the harness names `session`, or `None` where the
/// newest run does not hold it. The tree counts a call from its `PreToolUse` on, which `hooks` posts
/// for both forms, so the tree alone does not say whether a hook delivered anything: the log does,
/// by the ends of the calls `made`, of the form `command` and of the form `http`.
fn seen(context: &Context<'_>, session: &str, made: (u32, u32)) -> io::Result<Option<Seen>> {
    let client = Client::find(&context.prefix.home())?;
    let Some(item) = newest_run(context, &client)? else {
        return Ok(None);
    };
    let Some(tree) = tree_in(context, &client, &item, Some(session))? else {
        return Ok(None);
    };
    let Some(played) = item.sessions.iter().find(|view| {
        let id = view.session.harness_id.as_ref().map(|id| id.as_str());
        harness_ids_hold(std::iter::once(id), session)
    }) else {
        return Ok(None);
    };
    let target = format!(
        "/v1/events?session={}&kind=tool.finished&limit={EVENTS_MOST}",
        played.session.id
    );
    let page: EventPage = asked(context, &client, &target)?;
    let (command, http) = ends_of(&page.items, made);
    Ok(Some(Seen {
        calls: tree.calls,
        command,
        http,
    }))
}

/// How many of the calls `made` of each form ended by the events `items` of the session of `hooks`:
/// of the form `command`, whose calls are numbered from 1, and of the form `http`, whose calls are
/// numbered after the [`HOOK_CALLS`] of those ([`over_http`]). A call counts once, by its own id, where its tool
/// returned its result, as the input of [`session::TIMED_POINT`] says it. A call that the end of the
/// rounds cut may have delivered all the same: it is none of those made, so it does not count, and
/// does not stand in for one that is missing.
fn ends_of(items: &[EventItem], made: (u32, u32)) -> (u32, u32) {
    let ended: BTreeSet<String> = items
        .iter()
        .filter_map(|item| match item {
            EventItem::Read { event, .. } => event.read().ok(),
            _ => None,
        })
        .filter_map(|event| {
            let ReadEvent::Read(event) = event else {
                return None;
            };
            match &event.data {
                Data::ToolFinished(end) if end.outcome == ToolOutcome::Ok => {
                    end.harness_id.as_ref().map(|id| id.as_str().to_owned())
                }
                _ => None,
            }
        })
        .collect();
    let count = |made: u32, call_of: &dyn Fn(u32) -> u32| {
        (1..=made).fold(0, |held, round| {
            held + u32::from(ended.contains(&session::tool_use(call_of(round))))
        })
    };
    (count(made.0, &|round| round), count(made.1, &over_http))
}

/// The call of the form `http` of the round `round`, beside that of the form `command`, which bears
/// the number of its round.
fn over_http(round: u32) -> u32 {
    HOOK_CALLS + round
}

/// What the tree of one run holds, from the harness's ids of its sessions (`ids`, `sessions` of
/// them), its `agents`, and the calls of each agent that `calls_of` reads. `None` where `session`
/// names a session of the harness that the run does not hold, so that an older run never stands
/// in for the session played; then no agent is read.
fn tree_of<'a, A>(
    ids: impl Iterator<Item = Option<&'a str>>,
    sessions: usize,
    agents: &[A],
    session: Option<&str>,
    mut calls_of: impl FnMut(&A) -> io::Result<u64>,
) -> io::Result<Option<Tree>> {
    if let Some(session) = session
        && !harness_ids_hold(ids, session)
    {
        return Ok(None);
    }
    let mut calls: u64 = 0;
    for agent in agents {
        calls = calls.saturating_add(calls_of(agent)?);
    }
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    Ok(Some(Tree {
        runs: 1,
        agents: count(agents.len()),
        sessions: count(sessions),
        calls: u32::try_from(calls).unwrap_or(u32::MAX),
    }))
}

/// The answer of the daemon to `GET target`, read as a `T`, within the less of [`ASK_WAIT`] and
/// the time left of the check.
fn asked<T: DeserializeOwned>(
    context: &Context<'_>,
    client: &Client,
    target: &str,
) -> io::Result<T> {
    let answer = client.ask("GET", target, b"", ASK_WAIT.min(context.left()))?;
    if answer.status != 200 {
        return Err(io::Error::other(format!(
            "the API answered {}",
            answer.status
        )));
    }
    serde_json::from_slice(&answer.body).map_err(io::Error::other)
}

/// Reads the tree of the newest run, which holds `session` where it is named, until it holds what
/// `enough` asks, [`FOLD_PAUSE`] apart, while the check has time left. Gives the last tree that
/// read, and why it is not enough where it is not ([`last_tree`]).
fn tree_until(
    context: &Context<'_>,
    session: Option<&str>,
    enough: impl Fn(&Tree) -> bool,
) -> (Option<Tree>, Option<String>) {
    last_read(
        &mut || tree(context, session),
        enough,
        &mut || context.left(),
        &mut || process::pause(FOLD_PAUSE),
    )
}

/// The reads of [`tree_until`] and of `hooks`: `read` until what it gives holds what `enough` asks,
/// with `pause` between two reads, while `left` says that more than [`FOLD_PAUSE`] is left. The last
/// one that read is kept across a later read that gave none: the last read has next to no time for
/// its answer, so its failure says nothing of the calls that the one before it held.
fn last_read<T>(
    read: &mut dyn FnMut() -> io::Result<Option<T>>,
    enough: impl Fn(&T) -> bool,
    left: &mut dyn FnMut() -> Duration,
    pause: &mut dyn FnMut(),
) -> (Option<T>, Option<String>) {
    const SHORT: &str = "the daemon did not come to hold what the check made";
    let mut last: Option<T> = None;
    loop {
        let none = match read() {
            Ok(Some(tree)) if enough(&tree) => return (Some(tree), None),
            Ok(Some(tree)) => {
                last = Some(tree);
                None
            }
            Ok(None) => Some("the daemon holds no run of the session".to_owned()),
            Err(error) => Some(format!("the tree did not read: {error}")),
        };
        if left() <= FOLD_PAUSE {
            let why = match (&last, none) {
                (_, None) => SHORT.to_owned(),
                (Some(_), Some(none)) => format!("{SHORT}, and at the last read {none}"),
                (None, Some(none)) => none,
            };
            return (last, Some(why));
        }
        pause();
    }
}

/// `hooks`: a hundred calls of a hook in each of its two forms, each timed against the budget of
/// that form, and the calls in the tree and their ends in the log.
///
/// It plays a session of its own: `SessionStart`, then [`HOOK_CALLS`] rounds. Each round times, one
/// after the other ([`Kind`]):
///
/// - the empty process of the system, `cmd /d /c rem` on Windows and `true` elsewhere;
/// - in every other round, the installed program with `--version`, which does nothing else: what a
///   start of Hive costs before a hook does any work;
/// - the hook of the form `command`, the handler of [`session::TIMED_POINT`] that setup wrote;
/// - the hook of the form `http`: the same input of another call, posted to the daemon with the key
///   of the hooks as the harness posts it, over a connection of its own.
///
/// Each round begins with another of them, so that what slows the machine for a while slows all
/// alike, as block B12 asks. Before each of the two hooks its `PreToolUse` goes to the daemon, not
/// timed and posted as well: a start more in each round would not leave a hundred rounds the time on
/// a node where a start takes half a second.
///
/// Hive's share of the form `command` is reckoned as block B12's test of the budget reckons it: the
/// 99th percentile of the round trips less that of the empty process. The round trip of the form
/// `http` is its own budget. It passes where every call was made and ended within its bound, neither
/// is over [`HOOK_BUDGET_MS`], the tree of the session's run holds the calls, and the log holds the
/// end of each, which its timed hook alone delivers ([`seen`]): a hook that ends with 0 and delivers
/// nothing within [`LATE_MOST`] of the last call fails the check, in either form. The start of the
/// program is held to nothing itself: it is named as the cause where it is most of a share over the
/// budget ([`hooks_held`]).
///
/// The rounds end [`TREE_SETTLE`] before the deadline ([`rounds_end`]), and what they have not
/// measured by then is left out: a call or a start that this end cuts is no failure of its own.
pub fn hooks(context: &Context<'_>) -> (CheckReport, Option<Hooks>) {
    let check = Check::Hooks;
    let playing = match Playing::of(context, check) {
        Ok(playing) => playing,
        Err(failure) => return (failure, None),
    };
    if let Err(failure) = playing.held(context, check, "SessionStart", 0) {
        return (failure, None);
    }
    let door = match HookDoor::of(context) {
        Ok(door) => door,
        Err(error) => {
            return (
                failed(
                    check,
                    format!("the daemon gave no key of the hooks of the form http: {error}"),
                ),
                None,
            );
        }
    };
    let rounds = Context {
        deadline: rounds_end(context.clock, context.deadline),
        ..*context
    };
    let posted = |point: &str, call: u32| {
        door.post(&rounds, point, &playing.played, call)
            .map_err(|why| failed(check, why))
    };
    let timed = timed_calls(
        rounds.clock,
        rounds.deadline,
        &mut |kind, round| match kind {
            Kind::Empty => started(&rounds, &empty(&rounds), "the empty process of the system"),
            Kind::Program => started(&rounds, &version(&rounds), "hive --version"),
            Kind::Command => posted("PreToolUse", round)
                .and_then(|_| playing.held(&rounds, check, session::TIMED_POINT, round)),
            Kind::Http => {
                let call = over_http(round);
                posted("PreToolUse", call).and_then(|_| posted(session::TIMED_POINT, call))
            }
        },
    );
    let timed = match timed {
        Ok(timed) => timed,
        Err(failure) => return (failure, None),
    };
    let made = (timed.command.made, timed.http.made);
    let (seen, why) = timed.seen(|enough| {
        held_in_time(
            context.clock,
            context.deadline,
            &mut |deadline| {
                let late = Context {
                    deadline,
                    ..*context
                };
                seen(&late, &playing.played.session, made)
            },
            enough,
            &mut || process::pause(FOLD_PAUSE),
        )
    });
    let hooks = timed.judged(session::TIMED_POINT, &seen);
    let report = hooks_held(&hooks, timed.command.first, timed.http.first, why);
    (report, Some(hooks))
}

/// The end of the rounds of `hooks`: [`TREE_SETTLE`] before `deadline`, the end of the check.
fn rounds_end(clock: &dyn Clock, deadline: Timestamp) -> Timestamp {
    let now = clock.now();
    timing::after(
        now,
        timing::between(now, deadline).saturating_sub(TREE_SETTLE),
    )
}

/// The reads of `hooks` after its last call: `read`, which is given the time by which it has to
/// answer, until what it gives holds what `enough` asks ([`last_read`]), for [`LATE_MOST`] at most
/// and not past `deadline`. Where it does not come to hold it, the reason names that wait,
/// since what comes after it is not told from what never comes.
fn held_in_time<T>(
    clock: &dyn Clock,
    deadline: Timestamp,
    read: &mut dyn FnMut(Timestamp) -> io::Result<Option<T>>,
    enough: impl Fn(&T) -> bool,
    pause: &mut dyn FnMut(),
) -> (Option<T>, Option<String>) {
    let now = clock.now();
    let most = LATE_MOST.min(timing::between(now, deadline));
    let end = timing::after(now, most);
    let (held, why) = last_read(
        &mut || read(end),
        enough,
        &mut || timing::between(clock.now(), end),
        pause,
    );
    let why = why.map(|why| format!("in the {} s after the last call, {why}", most.as_secs()));
    (held, why)
}

/// The way of the hooks of the form `http`: the port of the daemon of the prefix and the key that it
/// gives for them, which its home holds until undo removes it.
struct HookDoor {
    /// The port.
    port: u16,
    /// The key.
    key: String,
}

impl HookDoor {
    /// Asks the daemon of the prefix for the key, as `hive setup claude --http` does. The selftest
    /// does not run that command: it refuses a home whose daemon does not start at logon, and the
    /// selftest leaves the start at logon of the node alone.
    fn of(context: &Context<'_>) -> io::Result<Self> {
        let client = Client::find(&context.prefix.home())?;
        let answer = client.ask("POST", HOOK_KEY, b"{}", ASK_WAIT.min(context.left()))?;
        if answer.status != 200 {
            return Err(io::Error::other(format!("it answered {}", answer.status)));
        }
        Ok(Self {
            port: client.port(),
            key: key_of(&answer.body)?,
        })
    }

    /// Posts the input of `point` of the call `call`: the time in milliseconds from before the
    /// connect to after the answer, where that is `200`, or what was met.
    fn post(
        &self,
        context: &Context<'_>,
        point: &str,
        played: &Played,
        call: u32,
    ) -> Result<u64, String> {
        let body = serde_json::to_vec(&session::input(point, played, call)).unwrap_or_default();
        let start = context.clock.now();
        let by = timing::after(start, load::CALL_BOUND.min(context.left()));
        let answer = Kept::open(self.port, &self.key, context.clock, by)
            .and_then(|mut kept| kept.post(&body, context.clock, by));
        let took = timing::between(start, context.clock.now());
        match answer {
            Ok(200) => Ok(u64::try_from(took.as_millis()).unwrap_or(u64::MAX)),
            Ok(status) => Err(format!("{point} over http was answered {status}")),
            Err(error) => Err(format!("{point} over http was not answered: {error}")),
        }
    }
}

/// The key in the answer of the daemon to [`HOOK_KEY`].
fn key_of(body: &[u8]) -> io::Result<String> {
    /// The part of the answer that is read.
    #[derive(Deserialize)]
    struct Given {
        /// The key that stands.
        key: Option<String>,
    }
    let given: Given = serde_json::from_slice(body).map_err(io::Error::other)?;
    given
        .key
        .ok_or_else(|| io::Error::other("its answer holds no key"))
}

/// What a round of `hooks` times.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// The empty process of the system.
    Empty,
    /// The installed program with `--version`.
    Program,
    /// The hook of the form `command`.
    Command,
    /// The hook of the form `http`.
    Http,
}

impl Kind {
    /// Each kind, in the order of the first round. Each later round begins one further.
    const ALL: [Kind; 4] = [Kind::Command, Kind::Empty, Kind::Http, Kind::Program];

    /// The kinds of the round `round`, counted from 1, in its order: every second round leaves the
    /// start of the program out.
    fn of_round(round: u32) -> impl Iterator<Item = Kind> {
        let first = usize::try_from(round - 1).unwrap_or(0);
        (0..Self::ALL.len())
            .map(move |at| Self::ALL[(first + at) % Self::ALL.len()])
            .filter(move |kind| *kind != Kind::Program || round % 2 == 1)
    }
}

/// The [`HOOK_CALLS`] rounds of `hooks`, while `clock` says that time is left before `deadline`, the
/// end of the rounds: each `one` of the kinds of the round, which gives its time. A call of a hook
/// that fails is counted and not timed. An empty process or a start of the program that fails fails
/// the check. What fails once no time is left was cut by the end of the rounds, which bounds each of
/// them, and says nothing of itself: it is left out, and what was measured before it stands.
fn timed_calls(
    clock: &dyn Clock,
    deadline: Timestamp,
    one: &mut dyn FnMut(Kind, u32) -> Result<u64, CheckReport>,
) -> Result<Timed, CheckReport> {
    let over = || timing::between(clock.now(), deadline).is_zero();
    let mut timed = Timed::default();
    for round in 1..=HOOK_CALLS {
        for kind in Kind::of_round(round) {
            if over() {
                return Ok(timed);
            }
            let took = one(kind, round);
            if took.is_err() && over() {
                return Ok(timed);
            }
            match kind {
                Kind::Empty => timed.empties.push(took?),
                Kind::Program => timed.starts.push(took?),
                Kind::Command => timed.command.add(took),
                Kind::Http => timed.http.add(took),
            }
        }
    }
    Ok(timed)
}

/// The calls of a hook in one of its forms.
#[derive(Default)]
struct Calls {
    /// The calls made, and those of them that ended as they should within their bound.
    made: u32,
    /// See [`Calls::made`].
    ended: u32,
    /// The round trip of each call that ended, in milliseconds.
    trips: Vec<u64>,
    /// What the first call that did not end said.
    first: Option<String>,
}

impl Calls {
    /// Counts one call, which took `took` or failed.
    fn add(&mut self, took: Result<u64, CheckReport>) {
        self.made += 1;
        match took {
            Ok(trip) => {
                self.ended += 1;
                self.trips.push(trip);
            }
            Err(failure) => self.first = self.first.take().or(failure.said),
        }
    }
}

/// What the rounds of `hooks` measured, in milliseconds.
#[derive(Default)]
struct Timed {
    /// The calls of the form `command`.
    command: Calls,
    /// The calls of the form `http`.
    http: Calls,
    /// The empty process of each round.
    empties: Vec<u64>,
    /// The start of the program of every other round.
    starts: Vec<u64>,
}

impl Timed {
    /// What the daemon holds by `until`, which reads until the tree holds the calls made in both
    /// forms and the log the end of each that ended, and why it does not hold them where it does
    /// not. The calls made are fewer than [`HOOK_CALLS`] where the time of the check cut them, and
    /// the daemon never comes to hold [`HOOK_CALLS`] of those.
    fn seen(
        &self,
        until: impl FnOnce(&dyn Fn(&Seen) -> bool) -> (Option<Seen>, Option<String>),
    ) -> (Seen, Option<String>) {
        let (seen, why) = until(&|seen| {
            seen.calls >= self.command.made + self.http.ended
                && seen.command >= self.command.ended
                && seen.http >= self.http.ended
        });
        (seen.unwrap_or_default(), why)
    }

    /// The report of the calls of `point`, of which the daemon holds `seen`.
    fn judged(&self, point: &str, seen: &Seen) -> Hooks {
        let trips = Percentiles::of(&self.command.trips);
        let empty = Percentiles::of(&self.empties);
        let start = Percentiles::of(&self.starts);
        let http = Percentiles::of(&self.http.trips);
        let share = trips.p99.saturating_sub(empty.p99);
        let mut hooks = Hooks {
            point: point.to_owned(),
            calls: self.command.made,
            ended: self.command.ended,
            p50_ms: trips.p50,
            p90_ms: trips.p90,
            p95_ms: trips.p95,
            p99_ms: trips.p99,
            max_ms: trips.max,
            empty_p50_ms: empty.p50,
            empty_p95_ms: empty.p95,
            empty_p99_ms: empty.p99,
            starts: u32::try_from(self.starts.len()).unwrap_or(u32::MAX),
            start_p50_ms: start.p50,
            start_p95_ms: start.p95,
            start_share_p50_ms: start.p50.saturating_sub(empty.p50),
            share_p99_ms: share,
            budget_ms: HOOK_BUDGET_MS,
            within: !self.command.trips.is_empty() && share <= HOOK_BUDGET_MS,
            http_calls: self.http.made,
            http_ended: self.http.ended,
            http_p50_ms: http.p50,
            http_p95_ms: http.p95,
            http_p99_ms: http.p99,
            http_within: !self.http.trips.is_empty() && http.p99 <= HOOK_BUDGET_MS,
            in_tree: seen
                .calls
                .saturating_sub(self.http.ended)
                .min(self.command.made),
            delivered: seen.command,
            http_delivered: seen.http,
            by_the_start: false,
        };
        hooks.by_the_start = !lost(&hooks)
            && share_is_over(&hooks)
            && !http_is_over(&hooks)
            && most_of_the_share(&hooks) == Most::Start;
        hooks
    }
}

/// Whether a call of either form did not end, or the daemon does not hold a call or its end.
fn lost(hooks: &Hooks) -> bool {
    hooks.ended < hooks.calls
        || hooks.http_ended < hooks.http_calls
        || hooks.delivered < hooks.calls
        || hooks.http_delivered < hooks.http_calls
        || hooks.in_tree < hooks.calls
}

/// Whether enough calls of the form `command` were made to judge it, and its share is over the
/// budget.
fn share_is_over(hooks: &Hooks) -> bool {
    hooks.calls >= HOOK_LEAST && !hooks.within
}

/// Whether enough calls of the form `http` were made to judge it, and it is over the budget.
fn http_is_over(hooks: &Hooks) -> bool {
    hooks.http_calls >= HOOK_LEAST && !hooks.http_within
}

/// What most of Hive's share of a call is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Most {
    /// The start of the program, before the hook does any work.
    Start,
    /// What the hook does after that start.
    Own,
    /// Neither by itself, and the two together.
    Both,
    /// None of that: the usual call is not slow, and single ones are, whose cause nothing measured.
    Single,
}

/// What most of Hive's share is, by what was measured of the usual call. The share is held at the
/// 99th percentile, and its parts are measured at the 50th: the price of a start, and Hive's own
/// work, which is the hook less that start. The larger of the two is named where it is more than half
/// of the share, and both where only the two together are. Where they are not, the share is that of
/// single calls, as on a node whose protection looks at some starts, or on a busy one. This is the
/// one rule that names a cause of a share over the budget, in what the check says and in the table
/// of the node runner, which reads [`Hooks::by_the_start`].
fn most_of_the_share(hooks: &Hooks) -> Most {
    let start = hooks.start_share_p50_ms;
    let own = hooks.p50_ms.saturating_sub(hooks.start_p50_ms);
    let half = hooks.share_p99_ms / 2;
    if start > half && start >= own {
        Most::Start
    } else if own > half {
        Most::Own
    } else if start.saturating_add(own) > half {
        Most::Both
    } else {
        Most::Single
    }
}

/// Whether the calls of `hooks` held: each made ended, the log holds the end of each and the tree
/// each call, each form is within its budget, and the calls were all made. `first` and `first_http`
/// are what the first call of each form that did not end said, and `unread` why the daemon did not
/// come to hold them.
///
/// A call that did not end and one that the daemon does not hold are said before anything of time,
/// so that a failure by the time of the machine alone says only that. A budget is judged from
/// [`HOOK_LEAST`] calls on, so that a node too slow for a hundred says what is slow and not only
/// that the time was cut; the check still asks for the hundred, and says in how many it judged.
/// Each form over its budget is said, and of the share what most of it is ([`most_of_the_share`]).
/// Beside a call over http stands the empty process where that is near the budget itself
/// ([`NEAR_BUDGET_MS`]): a machine that stalls so stalls the call too.
fn hooks_held(
    hooks: &Hooks,
    first: Option<String>,
    first_http: Option<String>,
    unread: Option<String>,
) -> CheckReport {
    let nothing = || "nothing".to_owned();
    let not_read = |why: &Option<String>| why.clone().unwrap_or_else(|| "it was not read".into());
    let budget = hooks.budget_ms;
    let made = hooks.calls.min(hooks.http_calls);
    let mut over = Vec::new();
    if share_is_over(hooks) {
        let start = hooks.start_share_p50_ms;
        let own = hooks.p50_ms.saturating_sub(hooks.start_p50_ms);
        let cause = match most_of_the_share(hooks) {
            Most::Start => format!("most of it the start of the program ({start} ms at p50)"),
            Most::Own => format!("most of it Hive's own work (the start {start} ms at p50)"),
            Most::Both => {
                format!("by the start and Hive's work ({start} and {own} ms at p50)")
            }
            Most::Single => format!(
                "by single slow calls (a start {} ms at p50, {} at p95)",
                hooks.start_p50_ms, hooks.start_p95_ms
            ),
        };
        over.push(format!(
            "Hive's share of a call, {} ms, {cause}",
            hooks.share_p99_ms
        ));
    }
    if http_is_over(hooks) {
        let empty = hooks.empty_p99_ms;
        let beside = if empty >= NEAR_BUDGET_MS {
            format!(" (an empty process {empty} ms)")
        } else {
            String::new()
        };
        over.push(format!(
            "a call over http, {} ms{beside}",
            hooks.http_p99_ms
        ));
    }
    let said = if hooks.ended < hooks.calls {
        format!(
            "{} of {} calls did not end with 0 within their bound: {}",
            hooks.calls - hooks.ended,
            hooks.calls,
            first.unwrap_or_else(nothing)
        )
    } else if hooks.http_ended < hooks.http_calls {
        format!(
            "{} of {} calls over http were not answered 200 within their bound: {}",
            hooks.http_calls - hooks.http_ended,
            hooks.http_calls,
            first_http.unwrap_or_else(nothing)
        )
    } else if hooks.delivered < hooks.calls {
        format!(
            "{} of the {} calls of the form command delivered nothing: {}",
            hooks.calls - hooks.delivered,
            hooks.calls,
            not_read(&unread)
        )
    } else if hooks.http_delivered < hooks.http_calls {
        format!(
            "{} of the {} calls over http delivered nothing: {}",
            hooks.http_calls - hooks.http_delivered,
            hooks.http_calls,
            not_read(&unread)
        )
    } else if hooks.in_tree < hooks.calls {
        format!(
            "the tree holds {} of the {} calls: {}",
            hooks.in_tree,
            hooks.calls,
            not_read(&unread)
        )
    } else if !over.is_empty() {
        let cut = if made < HOOK_CALLS {
            format!(", in {made} of {HOOK_CALLS} calls")
        } else {
            String::new()
        };
        format!(
            "over the budget of {budget} ms at p99{cut}: {}",
            over.join("; ")
        )
    } else if made < HOOK_CALLS {
        format!("{made} of {HOOK_CALLS} calls were made within the time of the check")
    } else {
        return passed(Check::Hooks);
    };
    failed(Check::Hooks, said)
}

/// The empty process of the system, which ends with 0 and does nothing else: `cmd /d /c rem` of
/// `System32` on Windows and `true` elsewhere, in the folder `work` of the prefix, bounded by the
/// less of [`EMPTY_BOUND`] and the time left of the check.
fn empty(context: &Context<'_>) -> Child {
    let (program, args) = match context.env.system {
        System::Windows => (
            process::system_program("cmd.exe"),
            process::words(&["/d", "/c", "rem"]),
        ),
        System::MacOs | System::Linux => (process::unix_program("true"), Vec::new()),
    };
    Child {
        program,
        args,
        folder: context.prefix.work(),
        input: Vec::new(),
        bound: EMPTY_BOUND.min(context.left()),
    }
}

/// The installed program with `--version`, bounded as the empty process is.
fn version(context: &Context<'_>) -> Child {
    Child {
        program: process::in_prefix(context.prefix, context.env.system),
        args: process::words(&["--version"]),
        folder: context.prefix.work(),
        input: Vec::new(),
        bound: EMPTY_BOUND.min(context.left()),
    }
}

/// The time of `child`, which the report calls `what`, in milliseconds, or the failure of `hooks`.
fn started(context: &Context<'_>, child: &Child, what: &str) -> Result<u64, CheckReport> {
    let check = Check::Hooks;
    match process::run(child, context.children, context.clock) {
        Ok(ran) if ran.passed() => Ok(ran.took_ms),
        Ok(ran) => Err(failed(
            check,
            format!("{what} ended with {}", code_of(&ran)),
        )),
        Err(error) => Err(failed(check, format!("{what} did not start: {error}"))),
    }
}

/// The exit code of a child as a sentence says it.
fn code_of(ran: &Ran) -> String {
    match (ran.code, ran.timed_out) {
        (_, true) => format!("nothing, ended at its bound of {} ms", ran.took_ms),
        (Some(code), false) => code.to_string(),
        (None, false) => "a signal".to_owned(),
    }
}

/// `load`: calls of hooks over kept connections to the daemon of the prefix, as the load test of
/// block B14 makes them, each timed against the budget of an answer ([`super::load`]).
pub fn load(context: &Context<'_>) -> (CheckReport, Option<Load>) {
    super::load::run(context)
}

/// `restart`: stop, ten calls with no daemon, start, the port kept and the ten calls in the tree.
///
/// It reads the port of the daemon, runs `hive daemon stop`, and holds that `hive daemon status`
/// then ends with [`STATUS_DOWN`]. While no daemon runs it plays a session of its own:
/// `SessionStart`, then [`DOWN_CALLS`] calls of a tool, `PreToolUse` and the timed `PostToolUse`,
/// which the hook keeps in its spool. It then runs `hive daemon start`, also where a call failed,
/// so that the checks after it find the daemon up, reads the port again, and reads the tree until
/// the session's run holds the calls.
pub fn restart(context: &Context<'_>) -> (CheckReport, Option<Restart>) {
    restart_by(
        &mut |words, bound| hive_by(context, Check::Restart, words, bound),
        &mut || Client::find(&context.prefix.home()).map(|client| client.port()),
        &mut || play_down(context),
        &mut |session| tree_until(context, Some(session), |tree| tree.calls >= DOWN_CALLS),
    )
}

/// The id of the session that `restart` played while no daemon ran, and the round trip of each
/// of its timed calls.
type DownCalls = (String, Vec<u64>);

/// What the tree of a session read: the tree, and why it did not come to hold what was asked.
type TreeRead = (Option<Tree>, Option<String>);

/// The steps of [`restart`], each child asked through `ask`: the port of the daemon read through
/// `port`, the session of its own played through `play` while no daemon runs, and the tree of
/// that session read through `tree`. `hive daemon start` runs also where a call failed.
fn restart_by(
    ask: Ask<'_>,
    port: &mut dyn FnMut() -> io::Result<u16>,
    play: &mut dyn FnMut() -> Result<DownCalls, CheckReport>,
    tree: &mut dyn FnMut(&str) -> TreeRead,
) -> (CheckReport, Option<Restart>) {
    let check = Check::Restart;
    let before = match port() {
        Ok(before) => before,
        Err(error) => {
            return (
                failed(
                    check,
                    format!("the port of the daemon did not read: {error}"),
                ),
                None,
            );
        }
    };
    if let Err(failure) = held(
        check,
        "hive daemon stop",
        ask(&["daemon", "stop"], Bound::Left),
    ) {
        return (failure, None);
    }
    let down = down(&mut *ask).and_then(|()| play());
    let started = held(
        check,
        "hive daemon start",
        ask(&["daemon", "start"], Bound::Own),
    );
    let (session, trips) = match down {
        Ok(down) => down,
        Err(failure) => return (failure, None),
    };
    if let Err(failure) = started {
        return (failure, None);
    }
    let after = port().ok();
    let (read, why) = tree(&session);
    let kept = Restart {
        down_calls: u32::try_from(trips.len()).unwrap_or(u32::MAX),
        down_p99_ms: Percentiles::of(&trips).p99,
        port_kept: after == Some(before),
        in_tree: read.map_or(0, |tree| tree.calls),
    };
    (restart_held(&kept, why), Some(kept))
}

/// What `restart` holds once the daemon stopped: `hive daemon status` ends with [`STATUS_DOWN`].
fn down(ask: Ask<'_>) -> Result<(), CheckReport> {
    let check = Check::Restart;
    let status = ask(&["daemon", "status"], Bound::Left)
        .map_err(|error| failed(check, format!("hive daemon status did not start: {error}")))?;
    if status.code != Some(STATUS_DOWN) || status.timed_out {
        return Err(failed(
            check,
            format!(
                "hive daemon status ended with {} after the stop, not {STATUS_DOWN}: {}",
                code_of(&status),
                first_line(&status)
            ),
        ));
    }
    Ok(())
}

/// The session of its own that `restart` plays while no daemon runs. The id of that session and
/// the round trip of each timed call, or the failure of the check.
fn play_down(context: &Context<'_>) -> Result<DownCalls, CheckReport> {
    let check = Check::Restart;
    let playing = Playing::of(context, check)?;
    playing.held(context, check, "SessionStart", 0)?;
    let mut trips = Vec::new();
    for call in 1..=DOWN_CALLS {
        playing.held(context, check, "PreToolUse", call)?;
        trips.push(playing.held(context, check, session::TIMED_POINT, call)?);
    }
    Ok((playing.played.session, trips))
}

/// Whether what `restart` kept held: the calls made, the port kept, and the calls in the tree.
/// `unread` is why the tree did not come to hold them.
fn restart_held(kept: &Restart, unread: Option<String>) -> CheckReport {
    let check = Check::Restart;
    if kept.down_calls < DOWN_CALLS {
        return failed(
            check,
            format!(
                "{} of {DOWN_CALLS} calls were made while no daemon ran",
                kept.down_calls
            ),
        );
    }
    if !kept.port_kept {
        return failed(
            check,
            "the start did not bind the port of the start before it".to_owned(),
        );
    }
    if kept.in_tree < kept.down_calls {
        return failed(
            check,
            format!(
                "the tree holds {} of the {} calls made while no daemon ran: {}",
                kept.in_tree,
                kept.down_calls,
                unread.unwrap_or_else(|| "it was not read".to_owned())
            ),
        );
    }
    passed(check)
}

/// `logon`: the start at logon of the prefix's home, registered, answering, and removed.
///
/// It runs only where it is named. It writes the name of the entry into the marker of the prefix
/// before it registers it, so that the sweep of a later selftest removes an entry that a killed
/// run left, and takes the name out once the entry is removed. Then:
///
/// 1. `hive daemon stop`, so that the entry starts the daemon;
/// 2. `hive daemon install`, which waits until the daemon that the entry started answers;
/// 3. `hive daemon status`, which ends with 0;
/// 4. `hive daemon uninstall`, also where a step before it failed, which removes the entry and
///    stops the daemon;
/// 5. `hive daemon status`, which ends with [`STATUS_DOWN`];
/// 6. `hive daemon start`, so that undo finds the daemon as setup left it.
pub fn logon(context: &Context<'_>) -> CheckReport {
    let check = Check::Logon;
    let bin = process::in_prefix(context.prefix, context.env.system);
    let entry = match crate::daemon::install::Entry::of(&bin, &context.prefix.home()) {
        Ok(entry) => entry.name(),
        Err(error) => {
            return failed(
                check,
                format!("the entry at logon of the prefix's home is not known: {error}"),
            );
        }
    };
    logon_by(
        &entry,
        &mut |words, bound| hive_by(context, check, words, bound),
        &mut |name| context.prefix.mark_logon(name),
    )
}

/// The steps of [`logon`] for the entry `entry`, each asked of this binary through `ask`, with the
/// name of the entry written into the marker and taken out through `mark`.
fn logon_by(
    entry: &str,
    ask: Ask<'_>,
    mark: &mut dyn FnMut(Option<&str>) -> io::Result<()>,
) -> CheckReport {
    let check = Check::Logon;
    if let Err(error) = mark(Some(entry)) {
        return failed(
            check,
            format!("the marker did not take the name of the entry: {error}"),
        );
    }
    // A panic before the uninstall is that step's failure, so that the uninstall still runs.
    let registered = catch_unwind(AssertUnwindSafe(|| {
        ended_with(&mut *ask, &["daemon", "stop"], Bound::Left, 0)
            .and_then(|()| ended_with(&mut *ask, &["daemon", "install"], Bound::Left, 0))
            .and_then(|()| ended_with(&mut *ask, &["daemon", "status"], Bound::Left, 0))
    }))
    .unwrap_or_else(|panic| {
        Err(failed(
            check,
            format!(
                "a step before the uninstall panicked: {}",
                panic_said(panic.as_ref())
            ),
        ))
    });
    let removed = ended_with(&mut *ask, &["daemon", "uninstall"], Bound::Own, 0);
    let gone = match &removed {
        Ok(()) => ended_with(&mut *ask, &["daemon", "status"], Bound::Own, STATUS_DOWN),
        Err(_) => Ok(()),
    };
    let started = ended_with(&mut *ask, &["daemon", "start"], Bound::Own, 0);
    let unmarked = match &removed {
        Ok(()) => mark(None).map_err(|error| {
            failed(
                check,
                format!("the marker kept the name of the entry that was removed: {error}"),
            )
        }),
        Err(_) => Ok(()),
    };
    match (registered, removed, gone, started, unmarked) {
        (Err(failure), ..)
        | (_, Err(failure), ..)
        | (_, _, Err(failure), ..)
        | (.., Err(failure), _)
        | (.., Err(failure)) => failure,
        _ => passed(check),
    }
}

/// Asks `words` of `logon` through `ask` within `bound`, and holds that it ended with `wanted`.
fn ended_with(ask: Ask<'_>, words: &[&str], bound: Bound, wanted: i32) -> Result<(), CheckReport> {
    let check = Check::Logon;
    let what = format!("hive {}", words.join(" "));
    let ran = ask(words, bound)
        .map_err(|error| failed(check, format!("{what} did not start: {error}")))?;
    if ran.code == Some(wanted) && !ran.timed_out {
        Ok(())
    } else {
        Err(failed(
            check,
            format!(
                "{what} ended with {}, not {wanted}: {}",
                code_of(&ran),
                first_line(&ran)
            ),
        ))
    }
}

/// `undo`: setup taken back, with the daemon, the binary and the home, so that the files of the
/// prefix are as before setup (the module doc). It runs wherever `setup` ran, also where that
/// failed halfway.
pub fn undo(context: &Context<'_>) -> CheckReport {
    let prefix = context.prefix;
    let mut words = setup_words(prefix);
    words.extend(["--undo", "--remove-home"].map(str::to_owned));
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let installed = process::in_prefix(prefix, context.env.system);
    undo_by(
        &words,
        // A marker that does not read may name an entry, and is taken as one that does.
        prefix
            .marker()
            .map_or(true, |marker| marker.logon.is_some()),
        &mut || {
            super::prefix::take_back_logon(prefix, context.env, context.children, context.clock)?;
            prefix
                .mark_logon(None)
                .map_err(|error| format!("the marker kept its name: {error}"))
        },
        &mut |words, bound| {
            let by = |program: PathBuf| {
                hive_of(
                    context,
                    program,
                    context.children,
                    Check::Undo,
                    words,
                    bound,
                    prefix.work(),
                )
            };
            if !installed.is_file() {
                return by(context.env.program.clone());
            }
            by(installed.clone()).or_else(|error| undo_by_this(context, &installed, error, &by))
        },
        &mut || changed_until(context),
    )
}

/// `hive setup --undo` through `by` with this binary, where `installed` did not start because of
/// `error`. The undo asks the installed binary for its own children wherever its file is there, so
/// this binary first stops the daemon, and the file, which lies in the prefix, is removed.
///
/// # Errors
///
/// `error` where the daemon did not stop, and what the removal or the start of this binary gave.
fn undo_by_this(
    context: &Context<'_>,
    installed: &Path,
    error: io::Error,
    by: &dyn Fn(PathBuf) -> io::Result<Ran>,
) -> io::Result<Ran> {
    let prefix = context.prefix;
    if super::prefix::stop_daemon(prefix, context.env, context.children, context.clock).is_err() {
        return Err(error);
    }
    prefix.remove_file(installed)?;
    by(context.env.program.clone())
}

/// The steps of [`undo`]: `take_back` removes the entry at logon where the marker names one
/// (`entry`), then `words`, `hive setup --undo`, are asked through `ask`, and `changed` lists what
/// differs from the files before setup. Where the entry stays, the binary that can remove it stays
/// too, and setup is not undone. Each child has a bound of its own.
fn undo_by(
    words: &[&str],
    entry: bool,
    take_back: &mut dyn FnMut() -> Result<(), String>,
    ask: Ask<'_>,
    changed: &mut dyn FnMut() -> Vec<String>,
) -> CheckReport {
    let check = Check::Undo;
    let taken = if entry { take_back() } else { Ok(()) };
    let undone = match taken {
        Ok(()) => held(check, "hive setup --undo", ask(words, Bound::Own)).map(|_| ()),
        Err(why) => Err(failed(
            check,
            format!("the entry at logon was not taken back, so its binary is kept: {why}"),
        )),
    };
    if let Err(failure) = undone {
        return failure;
    }
    let changed = changed();
    if changed.is_empty() {
        passed(check)
    } else {
        failed(
            check,
            format!(
                "hive setup --undo did not leave the files as before setup: {}",
                changed.join(", ")
            ),
        )
    }
}

/// What differs between the files of the prefix and those before setup, listed again
/// [`FOLD_PAUSE`] apart until nothing does or a bound of [`Bound::Own`] is gone.
fn changed_until(context: &Context<'_>) -> Vec<String> {
    let until = timing::after(context.clock.now(), Bound::Own.of(context));
    loop {
        let now = watch::of_prefix(context.prefix);
        let changed = watch::compare(context.before, &now).changed;
        if changed.is_empty() || timing::between(context.clock.now(), until).is_zero() {
            return changed;
        }
        process::pause(FOLD_PAUSE);
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_testkit::runner::home::Home;

    use super::super::process::tests::{LEAVES, env_with, leaves_a_file, prefix};
    use super::super::report::SAID_MOST;
    use super::*;
    use crate::doctor::report::{Check as DoctorCheck, Report as DoctorReport};
    use crate::setup::command::Asked as SetupAsked;
    use crate::setup::steps::{Options, Ran as SetupRan};

    fn ran(code: Option<i32>, output: &str, errors: &str) -> Ran {
        Ran {
            id: 1,
            code,
            output: output.as_bytes().to_vec(),
            errors: errors.as_bytes().to_vec(),
            took_ms: 7,
            timed_out: false,
        }
    }

    fn said(report: &CheckReport) -> &str {
        report.said.as_deref().unwrap_or("")
    }

    #[test]
    fn the_first_line_is_of_the_errors_before_the_output() {
        assert_eq!(
            first_line(&ran(Some(1), "out\n", "\n  err one \nerr two")),
            "err one"
        );
        assert_eq!(first_line(&ran(Some(1), "\n out \n", " \n")), "out");
        assert_eq!(first_line(&ran(Some(1), "", "")), "nothing");
    }

    #[test]
    fn a_child_holds_only_where_it_ended_with_0_within_its_bound() {
        let check = Check::Setup;
        assert!(held(check, "a child", Ok(ran(Some(0), "", ""))).is_ok());
        let code = held(check, "a child", Ok(ran(Some(4), "", "it broke"))).expect_err("4");
        assert_eq!(said(&code), "a child ended with 4: it broke");
        assert_eq!(code.outcome, Outcome::Failed);
        let mut late = ran(None, "", "");
        late.timed_out = true;
        let late = held(check, "a child", Ok(late)).expect_err("late");
        assert_eq!(said(&late), "a child did not end within its bound of 7 ms");
        let signal = held(check, "a child", Ok(ran(None, "gone", ""))).expect_err("signal");
        assert_eq!(said(&signal), "a child was ended by a signal: gone");
        let start = held(check, "a child", Err(io::Error::other("no program"))).expect_err("start");
        assert_eq!(said(&start), "a child did not start: no program");
    }

    #[test]
    fn only_logon_may_touch_the_start_at_logon() {
        for check in Check::ALL {
            for words in [&["daemon", "install"][..], &["daemon", "uninstall", "--x"]] {
                assert_eq!(
                    may_ask(check, words),
                    check == Check::Logon,
                    "{} asks {words:?}",
                    check.name()
                );
            }
            for words in [
                &["daemon", "start"][..],
                &["daemon", "stop"],
                &["daemon", "status"],
                &["setup", "claude", "--undo"],
                &["install"],
            ] {
                assert!(may_ask(check, words), "{} asks {words:?}", check.name());
            }
        }
    }

    /// What the stand-in of `hive` was asked, and what the marker was given, in their order.
    fn logon_with(codes: &[(&str, i32)], marks: bool) -> (CheckReport, Vec<String>) {
        let mut asked: Vec<String> = Vec::new();
        let mut marked: Vec<String> = Vec::new();
        let report = logon_by(
            "hive-daemon-0a1b2c3d",
            &mut |words, _bound| {
                let line = words.join(" ");
                asked.push(line.clone());
                let code = codes
                    .iter()
                    .find(|(asked, _)| *asked == line)
                    .map_or(0, |(_, code)| *code);
                Ok(ran(Some(code), "", "a stand-in says no"))
            },
            &mut |name| {
                marked.push(format!("mark {}", name.unwrap_or("none")));
                if marks {
                    Ok(())
                } else {
                    Err(io::Error::other("the marker is read-only"))
                }
            },
        );
        let mut order = marked.first().cloned().into_iter().collect::<Vec<_>>();
        order.extend(asked);
        order.extend(marked.into_iter().skip(1));
        (report, order)
    }

    #[test]
    fn logon_marks_the_entry_registers_it_removes_it_and_starts_the_daemon_again() {
        let mut status = 0;
        let mut asked: Vec<String> = Vec::new();
        let mut marked: Vec<Option<String>> = Vec::new();
        let report = logon_by(
            "hive-daemon-0a1b2c3d",
            &mut |words, _bound| {
                asked.push(words.join(" "));
                let code = if words == ["daemon", "status"] {
                    status += 1;
                    if status == 1 { 0 } else { STATUS_DOWN }
                } else {
                    0
                };
                Ok(ran(Some(code), "", ""))
            },
            &mut |name| {
                marked.push(name.map(str::to_owned));
                Ok(())
            },
        );
        assert_eq!(report.outcome, Outcome::Passed, "{report:?}");
        assert_eq!(
            asked,
            [
                "daemon stop",
                "daemon install",
                "daemon status",
                "daemon uninstall",
                "daemon status",
                "daemon start"
            ]
        );
        assert_eq!(
            marked,
            [Some("hive-daemon-0a1b2c3d".to_owned()), None],
            "the name is in the marker before the entry is made and out once it is removed"
        );
    }

    #[test]
    fn logon_removes_the_entry_also_where_a_step_before_failed() {
        let (report, order) = logon_with(&[("daemon install", 1)], true);
        assert_eq!(report.outcome, Outcome::Failed);
        assert_eq!(
            said(&report),
            "hive daemon install ended with 1, not 0: a stand-in says no"
        );
        assert_eq!(
            order,
            [
                "mark hive-daemon-0a1b2c3d",
                "daemon stop",
                "daemon install",
                "daemon uninstall",
                "daemon status",
                "daemon start",
                "mark none"
            ]
        );

        let (report, order) = logon_with(&[("daemon uninstall", 1)], true);
        assert_eq!(report.outcome, Outcome::Failed);
        assert_eq!(
            said(&report),
            "hive daemon uninstall ended with 1, not 0: a stand-in says no"
        );
        assert!(
            !order.contains(&"mark none".to_owned()),
            "an entry that was not removed stays in the marker, for the sweep: {order:?}"
        );
        assert!(order.contains(&"daemon start".to_owned()), "{order:?}");

        let (report, order) = logon_with(&[], false);
        assert_eq!(report.outcome, Outcome::Failed);
        assert!(said(&report).starts_with("the marker did not take the name of the entry"));
        assert_eq!(
            order,
            ["mark hive-daemon-0a1b2c3d"],
            "no entry is made that the marker could not name"
        );
    }

    /// The calls of a hook that all ended, after `trips` milliseconds each.
    fn calls(trips: &[u64]) -> Calls {
        let made = u32::try_from(trips.len()).expect("few");
        Calls {
            made,
            ended: made,
            trips: trips.to_vec(),
            first: None,
        }
    }

    /// As many rounds as `trips` names, whose hook of the form `http` took 2 ms and whose start of
    /// the program took as long as the empty process.
    fn timed(trips: &[u64], empties: &[u64]) -> Timed {
        Timed {
            command: calls(trips),
            http: calls(&vec![2; trips.len()]),
            empties: empties.to_vec(),
            starts: empties.to_vec(),
        }
    }

    /// A daemon whose tree holds `in_tree` calls of the form `command` beside [`HOOK_CALLS`] of the
    /// form `http`, and whose log holds the end of each call.
    fn held_by(in_tree: u32) -> Seen {
        Seen {
            calls: in_tree + HOOK_CALLS,
            command: HOOK_CALLS,
            http: HOOK_CALLS,
        }
    }

    /// What `hooks` says of `hooks`, whose calls all ended, or `None` where it passes.
    fn held_as(hooks: &Hooks) -> Option<String> {
        hooks_held(hooks, None, None, None).said
    }

    #[test]
    fn hives_share_is_the_round_trip_less_the_empty_process_timed_in_turn() {
        // A slow start of every process, as under endpoint protection, is no share of Hive's.
        let trips: Vec<u64> = (0..100).map(|call| 200 + call % 40).collect();
        let empties: Vec<u64> = (0..100).map(|call| 180 + call % 40).collect();
        let hooks = timed(&trips, &empties).judged("PostToolUse", &held_by(100));
        assert_eq!(
            (hooks.p99_ms, hooks.empty_p99_ms, hooks.share_p99_ms),
            (239, 219, 20)
        );
        assert!(hooks.within, "{hooks:?}");
        assert_eq!(held_as(&hooks), None);

        // A hook that is slow twice in a hundred calls is over the budget at the 99th percentile.
        let mut trips = trips;
        trips[0] = 300;
        trips[1] = 300;
        let hooks = timed(&trips, &empties).judged("PostToolUse", &held_by(100));
        assert_eq!(hooks.share_p99_ms, 81);
        assert!(!hooks.within);
        assert_eq!(
            said(&hooks_held(&hooks, None, None, None)),
            "over the budget of 50 ms at p99: Hive's share of a call, 81 ms, by single slow calls (a start 196 ms at p50, 217 at p95)"
        );

        // A share of the budget itself keeps it, as B12's test of the budget reckons it, and no
        // call measured keeps nothing.
        let hooks = timed(&[70; 100], &[20; 100]).judged("PostToolUse", &held_by(100));
        assert_eq!(hooks.share_p99_ms, HOOK_BUDGET_MS);
        assert!(hooks.within);
        let hooks = timed(&[71; 100], &[20; 100]).judged("PostToolUse", &held_by(100));
        assert!(!hooks.within);
        assert!(!timed(&[], &[]).judged("PostToolUse", &held_by(0)).within);
    }

    /// The numbers of a locked-down laptop: the start of the program is the share, and is named. The
    /// usual call and the empty process stand in the report at the 50th and the 95th percentile.
    #[test]
    fn a_share_that_is_the_start_of_the_program_says_so() {
        let mut slow = timed(&[581; 100], &[70; 100]);
        slow.starts = vec![564; 50];
        let hooks = slow.judged("PostToolUse", &held_by(100));
        assert_eq!(
            (
                hooks.p50_ms,
                hooks.p95_ms,
                hooks.empty_p50_ms,
                hooks.empty_p95_ms
            ),
            (581, 581, 70, 70)
        );
        assert_eq!(
            (
                hooks.starts,
                hooks.start_p50_ms,
                hooks.start_p95_ms,
                hooks.start_share_p50_ms
            ),
            (50, 564, 564, 494)
        );
        assert!(!hooks.within, "no budget is loosened: {hooks:?}");
        assert!(hooks.by_the_start);
        assert_eq!(
            held_as(&hooks).as_deref(),
            Some(
                "over the budget of 50 ms at p99: Hive's share of a call, 511 ms, most of it the start of the program (494 ms at p50)"
            )
        );

        // The start is named by its part of the share, and not by being over the budget itself: a
        // start of 60 ms is no cause of a share of 460 ms, whose rest is Hive's own work.
        let mut own = timed(&[530; 100], &[70; 100]);
        own.starts = vec![130; 50];
        let hooks = own.judged("PostToolUse", &held_by(100));
        assert!(!hooks.by_the_start);
        assert_eq!(
            held_as(&hooks).as_deref(),
            Some(
                "over the budget of 50 ms at p99: Hive's share of a call, 460 ms, most of it Hive's own work (the start 60 ms at p50)"
            )
        );
        // The bound of the rule: a half of the share is not its larger part, and a little more is.
        own.starts = vec![300; 50];
        assert!(!own.judged("PostToolUse", &held_by(100)).by_the_start);
        own.starts = vec![301; 50];
        assert!(own.judged("PostToolUse", &held_by(100)).by_the_start);

        // A slow start fails nothing by itself.
        let mut fine = timed(&[120; 100], &[70; 100]);
        fine.starts = vec![564; 50];
        let hooks = fine.judged("PostToolUse", &held_by(100));
        assert_eq!((held_as(&hooks), hooks.by_the_start), (None, false));
    }

    /// Times that are slow in single calls alone, as measured on a machine where one start in 13
    /// took 400 ms: neither the start nor Hive's own work is the cause at the usual call, so neither
    /// is named, and the start stands there at both percentiles.
    #[test]
    fn a_share_of_single_slow_calls_names_neither_the_start_nor_hives_own_work() {
        let tail = |usual: u64, slow: u64, of: u64| {
            let one = |call: u64| if call % 13 == 12 { slow } else { usual };
            (0..of).map(one).collect::<Vec<u64>>()
        };
        let mut single = timed(&tail(10, 423, 100), &[2; 100]);
        single.starts = tail(4, 406, 50);
        let hooks = single.judged("PostToolUse", &held_by(100));
        assert_eq!(
            (hooks.p50_ms, hooks.start_share_p50_ms, hooks.share_p99_ms),
            (10, 2, 421)
        );
        assert!(!hooks.within && !hooks.by_the_start, "{hooks:?}");
        assert_eq!(
            held_as(&hooks).as_deref(),
            Some(
                "over the budget of 50 ms at p99: Hive's share of a call, 421 ms, by single slow calls (a start 4 ms at p50, 406 at p95)"
            )
        );

        // Hive's own work is named by the same measure as the start: more than half of the share,
        // which is 100 ms here, at the usual call.
        let most = |usual: u64, start: u64| {
            let mut trips = vec![usual; 98];
            trips.extend([120; 2]);
            let mut timed = timed(&trips, &[20; 100]);
            timed.starts = vec![start; 50];
            let hooks = timed.judged("PostToolUse", &held_by(100));
            assert_eq!(hooks.share_p99_ms, 100);
            (
                most_of_the_share(&hooks),
                held_as(&hooks).unwrap_or_default(),
            )
        };
        assert_eq!(most(70, 20).0, Most::Single, "50 of 100 ms, all its own");
        assert_eq!(most(71, 20).0, Most::Own, "51 of 100 ms");
        assert_eq!(most(70, 70).0, Most::Single, "50 of 100 ms, all the start");
        assert_eq!(most(71, 71).0, Most::Start, "51 of 100 ms");

        // The usual call is most of the share by the two together, and no single call is blamed.
        let (which, says) = most(100, 65);
        assert_eq!(which, Most::Both);
        assert!(
            says.ends_with("100 ms, by the start and Hive's work (45 and 35 ms at p50)"),
            "{says}"
        );
        assert_eq!(most(71, 50).0, Most::Both, "30 and 21 of 100 ms");
        assert_eq!(most(70, 50).0, Most::Single, "30 and 20 of 100 ms");

        // An empty process that is slow at its 99th percentile alone makes the share small, so that
        // both parts are more than half of it: the larger one is named.
        let both = |start: u64| {
            let mut timed = timed(&[300; 100], &[20; 100]);
            timed.empties[98] = 100;
            timed.empties[99] = 100;
            timed.starts = vec![start; 50];
            let hooks = timed.judged("PostToolUse", &held_by(100));
            assert_eq!(hooks.share_p99_ms, 200);
            (most_of_the_share(&hooks), hooks.by_the_start)
        };
        assert_eq!(both(150), (Most::Own, false));
        assert_eq!(both(170), (Most::Start, true));
    }

    /// The report names the start as the cause only of a check that failed by it: not where a call
    /// is lost, where the form `http` is over its budget too, or on fewer calls than are judged.
    #[test]
    fn the_start_is_the_cause_only_where_nothing_else_failed() {
        let slow = |rounds: usize| {
            let mut slow = timed(&vec![581; rounds], &vec![70; rounds]);
            slow.starts = vec![564; rounds];
            slow
        };
        let by = |timed: &Timed, seen: &Seen| timed.judged("PostToolUse", seen).by_the_start;
        let whole = held_by(100);
        assert!(by(&slow(100), &whole));
        assert!(by(&slow(97), &whole), "cut, by the same start");
        assert!(!by(&slow(29), &whole));
        assert!(!by(&slow(100), &held_by(99)));
        for lost in [
            Seen {
                command: 99,
                ..whole.clone()
            },
            Seen {
                http: 99,
                ..whole.clone()
            },
        ] {
            assert!(!by(&slow(100), &lost), "{lost:?}");
        }
        let mut broken = slow(100);
        broken.command.ended = 99;
        assert!(!by(&broken, &whole));
        broken.command.ended = 100;
        broken.http.ended = 99;
        assert!(!by(&broken, &whole));
        broken.http = calls(&[51; 100]);
        assert!(!by(&broken, &whole), "http is over its budget too");
    }

    /// Times that differ, so that no percentile stands for another: each key of the report holds
    /// its own, the form `http` is held at its 99th, and the price of a start is taken at the 50th.
    #[test]
    fn each_percentile_of_the_report_is_its_own() {
        // 1 to 100 ms, 101 to 200 ms, and so on: the 50th, 95th and 99th percentile are the 50th,
        // 95th and 99th of the hundred.
        let from = |least: u64| (least..least + 100).collect::<Vec<u64>>();
        let mut uneven = timed(&from(1_001), &from(101));
        uneven.http = calls(&(0..100).map(|call| 2 + call / 98 * 49).collect::<Vec<_>>());
        uneven.starts = (0..50).map(|start| 200 + start * 10).collect();
        let hooks = uneven.judged("PostToolUse", &held_by(100));
        assert_eq!(
            (
                hooks.p50_ms,
                hooks.p90_ms,
                hooks.p95_ms,
                hooks.p99_ms,
                hooks.max_ms
            ),
            (1_050, 1_090, 1_095, 1_099, 1_100)
        );
        assert_eq!(
            (hooks.empty_p50_ms, hooks.empty_p95_ms, hooks.empty_p99_ms),
            (150, 195, 199)
        );
        assert_eq!(
            (
                hooks.start_p50_ms,
                hooks.start_p95_ms,
                hooks.start_share_p50_ms
            ),
            (440, 670, 290)
        );
        assert_eq!(hooks.share_p99_ms, 900);
        assert_eq!(
            (hooks.http_p50_ms, hooks.http_p95_ms, hooks.http_p99_ms),
            (2, 2, 51),
            "two slow calls in a hundred"
        );
        assert!(!hooks.http_within, "held at the 99th percentile");
        uneven.http = calls(&(1..=100).collect::<Vec<_>>());
        let hooks = uneven.judged("PostToolUse", &held_by(100));
        assert_eq!(
            (hooks.http_p50_ms, hooks.http_p95_ms, hooks.http_p99_ms),
            (50, 95, 99)
        );
    }

    /// The form `http` is held by its round trip, on its own.
    #[test]
    fn the_form_http_is_held_by_its_round_trip() {
        let mut slow = timed(&[30; 100], &[20; 100]);
        slow.http = calls(&[50; 100]);
        let hooks = slow.judged("PostToolUse", &held_by(100));
        assert_eq!(
            (
                hooks.http_calls,
                hooks.http_ended,
                hooks.http_p50_ms,
                hooks.http_p95_ms
            ),
            (100, 100, 50, 50)
        );
        assert!(hooks.http_within, "the budget itself keeps it");
        assert_eq!(held_as(&hooks), None);
        slow.http = calls(&[51; 100]);
        let hooks = slow.judged("PostToolUse", &held_by(100));
        assert!(hooks.within && !hooks.http_within, "{hooks:?}");
        assert_eq!(
            held_as(&hooks).as_deref(),
            Some("over the budget of 50 ms at p99: a call over http, 51 ms")
        );
        // A machine that stalls so that an empty process alone is near the budget is said beside it.
        let stalled = |empty: u64| {
            let mut slow = timed(&[60; 100], &[empty; 100]);
            slow.http = calls(&[57; 100]);
            held_as(&slow.judged("PostToolUse", &held_by(100))).unwrap_or_default()
        };
        assert!(stalled(39).ends_with(": a call over http, 57 ms"));
        assert_eq!(
            stalled(40),
            "over the budget of 50 ms at p99: a call over http, 57 ms (an empty process 40 ms)"
        );

        slow.http.ended = 99;
        let hooks = slow.judged("PostToolUse", &held_by(100));
        let refused = Some("PostToolUse over http was answered 401".to_owned());
        assert_eq!(
            said(&hooks_held(&hooks, None, refused, None)),
            "1 of 100 calls over http were not answered 200 within their bound: PostToolUse over http was answered 401"
        );
        slow.http = Calls::default();
        assert!(
            !slow.judged("PostToolUse", &held_by(100)).http_within,
            "no call keeps nothing"
        );
    }

    /// A node too slow for a hundred rounds: from [`HOOK_LEAST`] calls on the check says which form
    /// is over its budget, and below it only that the time was cut. It never passes on fewer.
    #[test]
    fn a_budget_is_judged_from_thirty_calls_on() {
        let slow = |calls: usize| {
            held_as(
                &timed(&vec![300; calls], &vec![20; calls])
                    .judged("PostToolUse", &held_by(u32::try_from(calls).expect("few"))),
            )
        };
        assert_eq!(
            slow(30).as_deref(),
            Some(
                "over the budget of 50 ms at p99, in 30 of 100 calls: Hive's share of a call, 280 ms, most of it Hive's own work (the start 0 ms at p50)"
            )
        );
        assert_eq!(
            slow(29).as_deref(),
            Some("29 of 100 calls were made within the time of the check")
        );
    }

    /// Both forms over the budget are both said, with the calls of a run that was cut, and no part
    /// of the sentence is cut away, also where a call takes a minute and a start nearly all of
    /// [`EMPTY_BOUND`].
    #[test]
    fn both_forms_over_the_budget_are_said_and_the_sentence_is_whole() {
        let both = |command: u64, start: u64, http: u64| {
            let mut slow = timed(&[command + 20; 97], &[20; 97]);
            slow.starts = vec![start + 20; 48];
            slow.http = calls(&[http; 97]);
            held_as(&slow.judged("PostToolUse", &held_by(97))).unwrap_or_default()
        };
        assert_eq!(
            both(752, 730, 212),
            "over the budget of 50 ms at p99, in 97 of 100 calls: Hive's share of a call, 752 ms, most of it the start of the program (730 ms at p50); a call over http, 212 ms"
        );
        // The usual call, its start and the empty process, with two calls of a minute among them.
        let longest = |usual: u64, start: u64| {
            let mut trips = vec![usual; 97];
            trips[95..].fill(69_999);
            let mut slow = timed(&trips, &[9_999; 97]);
            slow.starts = vec![start; 48];
            slow.http = calls(&[60_000; 97]);
            held_as(&slow.judged("PostToolUse", &held_by(97))).unwrap_or_default()
        };
        for (usual, start, says) in [
            (69_999, 9_999, "most of it Hive's own work"),
            (69_999, 65_000, "most of it the start of the program"),
            (49_998, 19_998, "by the start and Hive's work"),
            (10_000, 9_999, "by single slow calls"),
        ] {
            let said = longest(usual, start);
            assert!(said.contains(says), "{said}");
            assert!(
                said.ends_with("; a call over http, 60000 ms (an empty process 9999 ms)"),
                "{said}"
            );
            assert!(said.chars().count() <= SAID_MOST, "{said}");
        }

        // The form `http` may be one call short of the other where the rounds were cut.
        let mut short = timed(&[30; 100], &[20; 100]);
        short.http = calls(&[2; 99]);
        assert_eq!(
            held_as(&short.judged("PostToolUse", &held_by(100))).as_deref(),
            Some("99 of 100 calls were made within the time of the check")
        );
    }

    /// A hook that ends with 0 and delivers nothing fails the check, in either form by itself,
    /// though the tree holds every call by the `PreToolUse` that was posted for it.
    #[test]
    fn a_form_that_delivers_nothing_fails_the_check() {
        let fine = timed(&[30; 100], &[20; 100]);
        let said_of = |command: u32, http: u32| {
            let (seen, why) = fine.seen(|enough| {
                last_of(
                    vec![Ok(Some(Seen {
                        calls: 200,
                        command,
                        http,
                    }))],
                    enough,
                )
                .0
            });
            let hooks = fine.judged("PostToolUse", &seen);
            assert_eq!(
                (hooks.in_tree, hooks.delivered, hooks.http_delivered),
                (100, command, http)
            );
            hooks_held(&hooks, None, None, why).said
        };
        assert_eq!(said_of(100, 100), None);
        for (command, http, says) in [
            (
                0,
                100,
                "100 of the 100 calls of the form command delivered nothing",
            ),
            (
                99,
                100,
                "1 of the 100 calls of the form command delivered nothing",
            ),
            (100, 0, "100 of the 100 calls over http delivered nothing"),
            (100, 99, "1 of the 100 calls over http delivered nothing"),
        ] {
            assert_eq!(
                said_of(command, http),
                Some(format!(
                    "{says}: the daemon did not come to hold what the check made"
                ))
            );
        }
    }

    /// The ends of the two forms are told apart by the ids of their calls. An end counts once, and
    /// neither an end of another call nor one without a result is an end that the hook delivered.
    #[test]
    fn the_ends_of_each_form_are_counted_by_their_own_calls() {
        let end = |call: &str, outcome: &str| -> EventItem {
            let text = include_str!("../../../hive-core/golden/tool.finished/v1.jsonl");
            let mut event: serde_json::Value =
                serde_json::from_str(text.lines().next().expect("a line")).expect("an event");
            event["data"] =
                serde_json::json!({"harness_id": call, "tool": "Bash", "outcome": outcome});
            serde_json::from_value(serde_json::json!({
                "state": "read", "cursor": "c1", "again": false, "event": event,
                "stored_version": 1,
            }))
            .expect("an item")
        };
        let of = |call: u32| end(&session::tool_use(call), "ok");
        let all = (HOOK_CALLS, HOOK_CALLS);
        assert_eq!(ends_of(&[], all), (0, 0));
        let ends = [of(1), of(1), of(100), of(101), of(150), of(200)];
        assert_eq!(ends_of(&ends, all), (2, 3));

        // The end of the rounds cut the call after the last one made, which had delivered already:
        // it is not counted, and does not hide that a call made before it is missing.
        let cut = [of(1), of(3), of(4), of(101), of(103), of(104)];
        assert_eq!(ends_of(&cut, (3, 3)), (2, 2));
        assert_eq!(ends_of(&cut, (4, 3)), (3, 2), "each form by its own calls");
        assert_eq!(
            ends_of(
                &[
                    of(0),
                    of(201),
                    end("toolu_other", "ok"),
                    end(&session::tool_use(2), "interrupted"),
                    end(&session::tool_use(3), "refused"),
                ],
                all
            ),
            (0, 0)
        );
        assert_eq!((over_http(1), over_http(HOOK_CALLS)), (101, 200));
    }

    #[test]
    fn the_hooks_hold_only_with_every_call_made_ended_and_in_the_tree() {
        let fine = timed(&[30; 100], &[20; 100]);
        let few = timed(&[30; 60], &[20; 60]);
        assert_eq!(
            held_as(&few.judged("PostToolUse", &held_by(60))).as_deref(),
            Some("60 of 100 calls were made within the time of the check")
        );
        let mut broken = timed(&[30; 100], &[20; 100]);
        broken.command.ended = 99;
        assert_eq!(
            said(&hooks_held(
                &broken.judged("PostToolUse", &held_by(99)),
                Some("the handler of PostToolUse ended with 1: no".to_owned()),
                None,
                None
            )),
            "1 of 100 calls did not end with 0 within their bound: the handler of PostToolUse ended with 1: no"
        );
        assert_eq!(
            said(&hooks_held(
                &fine.judged("PostToolUse", &held_by(98)),
                None,
                None,
                Some("the daemon did not come to hold what the check made".to_owned())
            )),
            "the tree holds 98 of the 100 calls: the daemon did not come to hold what the check made"
        );
        assert_eq!(held_as(&fine.judged("PostToolUse", &held_by(100))), None);

        // What is not about time is said before the time: a call that did not end, then a tree
        // that misses a call, before calls cut by the time of the check or a share over budget.
        let mut cut_and_broken = timed(&[30; 55], &[20; 55]);
        cut_and_broken.command.ended = 54;
        assert_eq!(
            said(&hooks_held(
                &cut_and_broken.judged("PostToolUse", &held_by(54)),
                Some("a call broke".to_owned()),
                None,
                None
            )),
            "1 of 55 calls did not end with 0 within their bound: a call broke"
        );
        let none = Seen {
            calls: 60,
            ..held_by(0)
        };
        assert_eq!(
            held_as(&few.judged("PostToolUse", &none)).as_deref(),
            Some("the tree holds 0 of the 60 calls: it was not read")
        );
        let slow = timed(&[300; 100], &[20; 100]).judged("PostToolUse", &held_by(99));
        assert!(!slow.within);
        assert_eq!(
            held_as(&slow).as_deref(),
            Some("the tree holds 99 of the 100 calls: it was not read")
        );
    }

    #[test]
    fn the_restart_holds_only_with_the_calls_the_port_and_the_tree() {
        let kept = Restart {
            down_calls: DOWN_CALLS,
            down_p99_ms: 120,
            port_kept: true,
            in_tree: DOWN_CALLS,
        };
        assert_eq!(restart_held(&kept, None).outcome, Outcome::Passed);
        let few = Restart {
            down_calls: 3,
            ..kept.clone()
        };
        assert_eq!(
            said(&restart_held(&few, None)),
            "3 of 10 calls were made while no daemon ran"
        );
        let moved = Restart {
            port_kept: false,
            ..kept.clone()
        };
        assert_eq!(
            said(&restart_held(&moved, None)),
            "the start did not bind the port of the start before it"
        );
        let lost = Restart { in_tree: 9, ..kept };
        assert_eq!(
            said(&restart_held(&lost, None)),
            "the tree holds 9 of the 10 calls made while no daemon ran: it was not read"
        );
    }

    /// How `hive doctor --json` ran with the code `code` over the checks `ids`, where `failing` are
    /// those that failed and every other passed, printed by the doctor's own report.
    fn doctor_ran(code: i32, ids: &[Id], failing: &[Id]) -> io::Result<Ran> {
        let checks = ids
            .iter()
            .map(|id| {
                if failing.contains(id) {
                    DoctorCheck::fail(*id, format!("{id} is seeded"), "mend it")
                } else {
                    DoctorCheck::pass(*id, "well")
                }
            })
            .collect();
        let report = DoctorReport::of("0.1.0", System::Linux, checks);
        Ok(ran(Some(code), &report.json(), ""))
    }

    /// Every check of the doctor but the one that starts the harness of the person.
    fn asked_ids() -> Vec<Id> {
        Id::ALL
            .into_iter()
            .filter(|id| *id != Id::Harness)
            .collect()
    }

    /// Each check that is asked fails `doctor` alone, those of the harness too, and is named. It is
    /// held over every check that the doctor has, so that one added later is held too.
    #[test]
    fn the_doctor_fails_with_any_check_that_is_asked() {
        let asked = asked_of_the_doctor();
        let ids = asked_ids();
        assert_eq!(
            asked,
            ids.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "every check but the one that starts the harness"
        );
        let judge = |code, failing: &[Id]| judged(doctor_ran(code, &ids, failing), &asked);
        assert_eq!(judge(0, &[]), passed(Check::Doctor));
        for id in &ids {
            let alone = judge(1, &[*id]);
            assert_eq!(alone.outcome, Outcome::Failed, "{id}");
            assert_eq!(said(&alone), format!("hive doctor fails {id}"));
        }
        assert_eq!(
            said(&judge(1, &[Id::Roundtrip, Id::Hooks, Id::Home])),
            "hive doctor fails home, harness.claude-code.hooks, harness.claude-code.roundtrip",
            "every one is named, in the order of the doctor"
        );
    }

    #[test]
    fn a_report_of_the_doctor_holds_the_checks_that_were_asked_and_no_other() {
        let asked = asked_of_the_doctor();
        let ids = asked_ids();
        for id in &ids {
            let others: Vec<Id> = ids.iter().copied().filter(|other| other != id).collect();
            assert_eq!(
                said(&judged(doctor_ran(0, &others, &[]), &asked)),
                format!("the report of hive doctor leaves out {id}")
            );
        }
        assert_eq!(
            said(&judged(doctor_ran(0, &Id::ALL, &[]), &asked)),
            "the report of hive doctor holds harness.claude-code.version, which was not asked"
        );
    }

    #[test]
    fn a_report_of_the_doctor_that_does_not_hold_is_a_failure() {
        let line = |checks: &str| format!("{{\"doctor\":1,\"green\":false,\"checks\":[{checks}]}}");
        let one = |state: &str| {
            line(&format!(
                "{{\"id\":\"a_new_check\",\"state\":\"{state}\",\"says\":\"it says\",\"new\":1}}"
            ))
        };
        let asked = ["a_new_check".to_owned()];
        let judge = |code: i32, output: &str| judged(Ok(ran(Some(code), output, "a word")), &asked);
        assert_eq!(judge(0, &one("warn")).outcome, Outcome::Passed);
        for (code, output, why) in [
            (1, one("fail"), "hive doctor fails a_new_check"),
            (1, one("a new state"), "hive doctor fails a_new_check"),
            (
                0,
                one("fail"),
                "hive doctor ended with 0, and its report holds 1 checks that failed",
            ),
            (
                1,
                one("pass"),
                "hive doctor ended with 1, and its report holds 0 checks that failed",
            ),
            (
                0,
                line(""),
                "the report of hive doctor is of the format 1 with 0 checks",
            ),
            (2, one("pass"), "hive doctor ended with 2: a word"),
        ] {
            let judged = judge(code, &output);
            assert_eq!(judged.outcome, Outcome::Failed, "{output}");
            assert_eq!(said(&judged), why);
        }
        assert!(said(&judge(1, "")).starts_with("the report of hive doctor did not read: "));
        let mut late = ran(Some(0), &one("pass"), "");
        late.timed_out = true;
        assert!(said(&judged(Ok(late), &asked)).contains("did not end within its bound"));
        assert!(said(&judged(Err(io::Error::other("no")), &asked)).contains("did not start"));
    }

    #[test]
    fn the_doctor_is_asked_by_name_at_the_top_of_the_disk_with_the_hive_of_the_prefix_first() {
        let home = Home::new("selftest-doctors").expect("a folder of the test");
        let prefix = Prefix::at(home.folder().join("run-00000000003a"));
        let own = [home.folder().join("one"), home.folder().join("two")];
        for name in ["PATH", "Path"] {
            let children = Children {
                vars: [
                    (name.to_owned(), std::env::join_paths(&own).expect("a path")),
                    ("HIVE_HOME".to_owned(), prefix.home().into_os_string()),
                ]
                .into(),
            };
            let asks = DoctorAsks::of(&children, &prefix).expect("the path joins");
            let given = asks.children.vars;
            assert_eq!(given.len(), 2, "one path alone: {given:?}");
            let folders: Vec<PathBuf> = std::env::split_paths(&given[name]).collect();
            assert_eq!(folders, [prefix.bin(), own[0].clone(), own[1].clone()]);
            assert_eq!(given["HIVE_HOME"], prefix.home().into_os_string());
            assert!(asks.folder.is_dir() && asks.folder.parent().is_none());
            assert!(prefix.folder().starts_with(&asks.folder));
            let words: Vec<&str> = asks.words.iter().map(String::as_str).collect();
            assert_eq!(words[0], "doctor");
            let read = crate::doctor::command::read(&words[1..]).expect("the doctor takes them");
            assert_eq!(read.only, asked_ids());
        }
        let none = doctors(&Children { vars: [].into() }, &prefix).expect("the path joins");
        assert_eq!(none.vars["PATH"], prefix.bin().into_os_string());
    }

    /// The outcome of a setup in which each step named came out as said, as JSON.
    fn outcome_of(undo: bool, steps: &[(&str, State)]) -> Vec<u8> {
        serde_json::to_vec(&SetupOutcome {
            setup: SETUP_FORMAT,
            undo,
            steps: steps
                .iter()
                .map(|(step, state)| SetupRan {
                    step: (*step).to_owned(),
                    state: *state,
                    says: format!("{step} says"),
                })
                .collect(),
            record: None,
        })
        .expect("the outcome is JSON")
    }

    #[test]
    fn setup_holds_the_binary_the_daemon_and_the_profile_as_done() {
        let whole = [
            ("guard", State::Done),
            ("place_binary", State::Done),
            ("add_path", State::Skipped),
            ("logon", State::Done),
            ("harness", State::Done),
            ("record", State::Done),
        ];
        assert_eq!(set_up(&outcome_of(false, &whole)), Ok(()));
        for step in SETUP_STEPS {
            let without: Vec<_> = whole
                .iter()
                .copied()
                .filter(|(name, _)| *name != step)
                .collect();
            assert_eq!(
                set_up(&outcome_of(false, &without)),
                Err(format!("hive setup ran no step {step}"))
            );
            let passed_over = whole
                .map(|(name, state)| (name, if name == step { State::Skipped } else { state }));
            assert_eq!(
                set_up(&outcome_of(false, &passed_over)),
                Err(format!(
                    "hive setup did not do its step {step}: {step} says"
                ))
            );
        }
        assert!(
            set_up(&outcome_of(true, &whole)).is_err(),
            "an undo is no setup"
        );
        assert!(set_up(b"").is_err(), "nothing printed is no outcome");
    }

    #[test]
    fn setup_leaves_the_path_and_the_start_at_logon_of_the_person_alone() {
        let home = Home::new("selftest-words").expect("a folder of the test");
        let prefix = Prefix::at(home.folder().join("run-00000000003b"));
        let words = setup_words(&prefix);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        assert!(may_ask(Check::Setup, &words) && may_ask(Check::Undo, &words));
        let Ok(SetupAsked::Setup(options)) = crate::setup::command::read(&words[1..]) else {
            panic!("hive setup takes the words: {words:?}");
        };
        assert_eq!(
            options,
            Options {
                prefix: Some(prefix.folder().to_path_buf()),
                home: Some(prefix.home()),
                profiles: vec![prefix.harness()],
                no_path: true,
                no_logon: true,
                json: true,
                ..Options::default()
            }
        );
    }

    /// A stand-in of `hive` that notes each line it is asked with its bound, ends each with the
    /// code that `codes` names for it, or 0, and panics where `panics` names the line.
    fn stand_in<'a>(
        noted: &'a mut Vec<(String, Bound)>,
        codes: &'a [(&'a str, i32)],
        panics: Option<&'a str>,
    ) -> impl FnMut(&[&str], Bound) -> io::Result<Ran> + 'a {
        move |words, bound| {
            let line = words.join(" ");
            noted.push((line.clone(), bound));
            assert!(
                panics != Some(line.as_str()),
                "the stand-in panics at {line}"
            );
            let code = codes
                .iter()
                .rev()
                .find(|(asked, _)| *asked == line)
                .map_or(0, |(_, code)| *code);
            Ok(ran(Some(code), "", "a stand-in says no"))
        }
    }

    fn lines(noted: &[(String, Bound)]) -> Vec<&str> {
        noted.iter().map(|(line, _)| line.as_str()).collect()
    }

    #[test]
    fn logon_still_uninstalls_where_a_step_before_panicked() {
        let mut noted = Vec::new();
        let mut marked = Vec::new();
        let report = logon_by(
            "hive-daemon-0a1b2c3d",
            &mut stand_in(&mut noted, &[], Some("daemon install")),
            &mut |name| {
                marked.push(name.map(str::to_owned));
                Ok(())
            },
        );
        assert_eq!(report.outcome, Outcome::Failed);
        assert!(
            said(&report).starts_with("a step before the uninstall panicked: the stand-in panics"),
            "{report:?}"
        );
        assert_eq!(
            lines(&noted),
            [
                "daemon stop",
                "daemon install",
                "daemon uninstall",
                "daemon status",
                "daemon start"
            ]
        );
    }

    #[test]
    fn what_takes_back_the_entry_has_a_bound_of_its_own() {
        assert_eq!(Bound::Left.within(Duration::ZERO), Duration::ZERO);
        assert_eq!(
            Bound::Own.within(Duration::ZERO),
            super::super::prefix::SWEEP_BOUND,
            "with no time left, the uninstall still has its bound"
        );
        let long = super::super::prefix::SWEEP_BOUND * 3;
        assert_eq!(Bound::Own.within(long), long);
        let mut noted = Vec::new();
        let _ = logon_by(
            "hive-daemon-0a1b2c3d",
            &mut stand_in(&mut noted, &[("daemon status", STATUS_DOWN)], None),
            &mut |_| Ok(()),
        );
        let bounds: Vec<(&str, Bound)> = noted
            .iter()
            .map(|(line, bound)| (line.as_str(), *bound))
            .collect();
        assert_eq!(
            bounds,
            [
                ("daemon stop", Bound::Left),
                ("daemon install", Bound::Left),
                ("daemon status", Bound::Left),
                ("daemon uninstall", Bound::Own),
                ("daemon status", Bound::Own),
                ("daemon start", Bound::Own),
            ]
        );
    }

    /// `undo` through stand-ins: what it asked, how often it took the entry back, and its report.
    /// `entry` is how the entry at logon is taken back where the marker names one, `code` how
    /// `hive setup --undo` ends, and `changed` what then differs.
    fn undo_with(
        entry: Option<Result<(), String>>,
        code: i32,
        changed: &[&str],
    ) -> (CheckReport, Vec<(String, Bound)>, u32) {
        let mut noted = Vec::new();
        let mut taken = 0;
        let report = undo_by(
            &["setup", "--undo"],
            entry.is_some(),
            &mut || {
                taken += 1;
                entry.clone().unwrap_or(Ok(()))
            },
            &mut stand_in(&mut noted, &[("setup --undo", code)], None),
            &mut || changed.iter().map(|line| (*line).to_owned()).collect(),
        );
        (report, noted, taken)
    }

    #[test]
    fn undo_takes_setup_back_and_holds_the_files_as_before() {
        let undone = ("setup --undo".to_owned(), Bound::Own);
        let (report, noted, taken) = undo_with(None, 0, &[]);
        assert_eq!((report, taken), (passed(Check::Undo), 0));
        assert_eq!(
            noted,
            std::slice::from_ref(&undone),
            "undo stops the daemon itself, and removes its binary"
        );
        let (report, noted, _) = undo_with(None, 0, &["prefix:bin (added)", "prefix:home (added)"]);
        assert_eq!(
            said(&report),
            "hive setup --undo did not leave the files as before setup: prefix:bin (added), prefix:home (added)"
        );
        assert_eq!(noted, std::slice::from_ref(&undone));
        let (report, noted, _) = undo_with(None, 1, &[]);
        assert_eq!(
            said(&report),
            "hive setup --undo ended with 1: a stand-in says no"
        );
        assert_eq!(noted, [undone], "the frame asks for the stop of the daemon");
    }

    #[test]
    fn undo_keeps_the_binary_while_its_entry_at_logon_may_still_be_registered() {
        let (report, noted, taken) = undo_with(Some(Ok(())), 0, &[]);
        assert_eq!((report, taken), (passed(Check::Undo), 1));
        assert_eq!(lines(&noted), ["setup --undo"]);
        let (report, noted, taken) = undo_with(Some(Err("it says no".to_owned())), 0, &[]);
        assert_eq!(
            said(&report),
            "the entry at logon was not taken back, so its binary is kept: it says no"
        );
        assert_eq!(taken, 1);
        assert!(
            noted.is_empty(),
            "setup is not undone, since undo removes the binary that can take the entry back"
        );
    }

    /// A clock that is a minute further at each look, so that what waits for a bound looks once.
    struct Hasty(SimulatedClock);

    impl Clock for Hasty {
        fn now(&self) -> Timestamp {
            self.0
                .advance(hive_core::time::Duration::from_millis(60_000).expect("a minute"))
        }
    }

    /// The installed binary does not start, so this one stops the daemon and undoes setup. Each leaves
    /// a file in the folder that it runs in, as a build that measures coverage does, and undo passes.
    #[test]
    fn a_file_that_the_stop_of_the_daemon_leaves_in_its_folder_is_none_of_setup() {
        let (home, prefix) = prefix("selftest-stop-leaves");
        let mut env = env_with(&[]);
        env.program = leaves_a_file(home.folder());
        let children = Children::of(&env, &prefix);
        std::fs::create_dir(prefix.bin()).expect("the folder of the binary is made");
        let before = watch::of_prefix(&prefix);
        let installed = process::in_prefix(&prefix, env.system);
        std::fs::write(&installed, b"no program\n").expect("the installed file is written");
        let clock = Hasty(SimulatedClock::new(Timestamp::MIN));
        let report = undo(&Context {
            env: &env,
            prefix: &prefix,
            children: &children,
            clock: &clock,
            entropy: &SeededEntropy::new(3),
            deadline: Timestamp::MIN,
            plain: &Plain::default(),
            before: &before,
        });
        assert_eq!(report, passed(Check::Undo));
        for words in ["daemon-stop", "setup---prefix"] {
            assert!(
                prefix.work().join(format!("{LEAVES}{words}")).is_file(),
                "this binary was asked for {words} in the folder of the session"
            );
        }
        prefix.remove().expect("the prefix is removed");
    }

    /// `restart` through stand-ins: the status after the stop must end with 3, the start runs
    /// also where the status or a call failed, and the port and the tree are held.
    fn restart_with(
        codes: &[(&str, i32)],
        plays: bool,
        ports: [u16; 2],
    ) -> (CheckReport, Option<Restart>, Vec<String>) {
        let mut noted = Vec::new();
        let mut read = ports.into_iter();
        let (report, kept) = restart_by(
            &mut stand_in(&mut noted, codes, None),
            &mut || read.next().ok_or_else(|| io::Error::other("no port")),
            &mut || {
                if plays {
                    Ok(("one".to_owned(), vec![5; DOWN_CALLS as usize]))
                } else {
                    Err(failed(Check::Restart, "a call failed".to_owned()))
                }
            },
            &mut |session| {
                assert_eq!(session, "one");
                (
                    Some(Tree {
                        runs: 1,
                        agents: 1,
                        sessions: 1,
                        calls: DOWN_CALLS,
                    }),
                    None,
                )
            },
        );
        let asked = lines(&noted).into_iter().map(str::to_owned).collect();
        (report, kept, asked)
    }

    #[test]
    fn restart_holds_the_status_after_the_stop_and_starts_again_whatever_failed() {
        let all = ["daemon stop", "daemon status", "daemon start"];
        let (report, kept, asked) = restart_with(&[("daemon status", STATUS_DOWN)], true, [7, 7]);
        assert_eq!(report.outcome, Outcome::Passed, "{report:?}");
        assert_eq!(asked, all);
        assert!(kept.is_some_and(|kept| kept.port_kept && kept.in_tree == DOWN_CALLS));

        let (report, _, asked) = restart_with(&[("daemon status", 0)], true, [7, 7]);
        assert_eq!(
            said(&report),
            "hive daemon status ended with 0 after the stop, not 3: a stand-in says no"
        );
        assert_eq!(asked, all, "the daemon is started again");

        let (report, _, asked) = restart_with(&[("daemon status", STATUS_DOWN)], false, [7, 7]);
        assert_eq!(said(&report), "a call failed");
        assert_eq!(
            asked, all,
            "the daemon is started again after a failed call"
        );

        let (report, _, _) = restart_with(&[("daemon status", STATUS_DOWN)], true, [7, 8]);
        assert_eq!(
            said(&report),
            "the start did not bind the port of the start before it"
        );
    }

    /// The rounds of `hooks`, driven by a clock that the test moves by hand: each round begins with
    /// another kind, every second one leaves the start of the program out, and the rounds stop once
    /// no time is left.
    #[test]
    fn hooks_times_each_kind_in_turn_while_time_is_left() {
        use Kind::{Command, Empty, Http, Program};
        use hive_core::clock::SimulatedClock;
        let clock = SimulatedClock::new(Timestamp::from_unix_millis(1_000).expect("a time"));
        let step = |millis: u64| {
            clock.advance(hive_core::time::Duration::from_millis(millis).expect("a length"));
        };
        // A round takes 300 ms, or 400 ms with the start of the program. The fifth is cut after its
        // first call.
        let deadline = Timestamp::from_unix_millis(1_000 + 1_401).expect("a time");
        let mut order = Vec::new();
        let timed = timed_calls(&clock, deadline, &mut |kind, round| {
            order.push((round, kind));
            step(100);
            Ok(match kind {
                Empty => 3,
                Program => 4,
                Command => 40,
                Http => 1,
            })
        })
        .unwrap_or_else(|failure| panic!("{failure:?}"));
        let expected = [
            (1, vec![Command, Empty, Http, Program]),
            (2, vec![Empty, Http, Command]),
            (3, vec![Http, Program, Command, Empty]),
            (4, vec![Command, Empty, Http]),
            (5, vec![Command]),
        ];
        let expected: Vec<(u32, Kind)> = expected
            .into_iter()
            .flat_map(|(round, kinds)| kinds.into_iter().map(move |kind| (round, kind)))
            .collect();
        assert_eq!(order, expected);
        assert_eq!((timed.command.made, timed.command.trips), (5, vec![40; 5]));
        assert_eq!((timed.http.made, timed.http.trips), (4, vec![1; 4]));
        assert_eq!(timed.empties, [3; 4]);
        assert_eq!(timed.starts, [4; 2], "every other round");

        let mut none = 0;
        let late = timed_calls(&clock, deadline, &mut |_, _| {
            none += 1;
            Ok(2)
        })
        .unwrap_or_else(|failure| panic!("{failure:?}"));
        assert_eq!(
            (late.command.made, none),
            (0, 0),
            "at the deadline no call is made"
        );
    }

    /// What the end of the rounds cuts is no failure: neither an empty process, whose own failure
    /// would fail the check and lose what was measured, nor a call, which would count as one that
    /// did not end. The same failure with time left is one.
    #[test]
    fn what_the_end_of_the_rounds_cuts_is_left_out() {
        use hive_core::clock::SimulatedClock;
        let run = |cut: Kind, late: bool| {
            let clock = SimulatedClock::new(Timestamp::from_unix_millis(1_000).expect("a time"));
            let deadline = timing::after(clock.now(), Duration::from_secs(60));
            timed_calls(&clock, deadline, &mut |kind, round| {
                if round < 41 || kind != cut {
                    return Ok(2);
                }
                if late {
                    let minute = hive_core::time::Duration::from_millis(60_000).expect("a length");
                    clock.advance(minute);
                }
                Err(failed(
                    Check::Hooks,
                    "ended at its bound of 1 ms".to_owned(),
                ))
            })
        };
        for kind in Kind::ALL {
            let timed = run(kind, true).unwrap_or_else(|failure| panic!("{kind:?}: {failure:?}"));
            for calls in [&timed.command, &timed.http] {
                assert_eq!(calls.made, calls.ended, "{kind:?}");
                assert!((40..=41).contains(&calls.made), "{kind:?}: {}", calls.made);
                assert_eq!(calls.first, None);
            }
        }
        assert!(run(Kind::Empty, false).is_err());
        let timed = run(Kind::Http, false).unwrap_or_else(|failure| panic!("{failure:?}"));
        assert_eq!((timed.http.made, timed.http.ended), (100, 40));
    }

    /// A call of a hook that fails is counted and not timed, in its own form, with what the first
    /// one said. An empty process or a start of the program that fails fails the check.
    #[test]
    fn a_call_that_fails_is_counted_and_a_floor_that_fails_fails_the_check() {
        use hive_core::clock::SimulatedClock;
        let clock = SimulatedClock::new(Timestamp::from_unix_millis(1_000).expect("a time"));
        let far = Timestamp::from_unix_millis(4_000_000_000_000).expect("a time");
        let run = |broken: Kind| {
            timed_calls(&clock, far, &mut |kind, round| {
                if kind == broken && (round == 3 || round == 7) {
                    Err(failed(Check::Hooks, format!("round {round} broke")))
                } else {
                    Ok(2)
                }
            })
        };
        let of = |calls: &Calls| {
            (
                calls.made,
                calls.ended,
                calls.trips.len(),
                calls.first.clone(),
            )
        };
        let whole = (HOOK_CALLS, HOOK_CALLS, 100, None);
        let two_less = (
            HOOK_CALLS,
            HOOK_CALLS - 2,
            98,
            Some("round 3 broke".to_owned()),
        );
        let timed = run(Kind::Command).unwrap_or_else(|failure| panic!("{failure:?}"));
        assert_eq!(
            (of(&timed.command), of(&timed.http)),
            (two_less.clone(), whole.clone())
        );
        let timed = run(Kind::Http).unwrap_or_else(|failure| panic!("{failure:?}"));
        assert_eq!((of(&timed.command), of(&timed.http)), (whole, two_less));
        for floor in [Kind::Empty, Kind::Program] {
            let failure = run(floor).err().expect("the check fails");
            assert_eq!(said(&failure), "round 3 broke");
        }
    }

    #[test]
    fn the_key_of_the_hooks_is_read_from_the_answer_of_the_daemon() {
        let key = |body: &str| key_of(body.as_bytes()).map_err(|error| error.to_string());
        assert_eq!(
            key(r#"{"key":"an-invented-key","port":1}"#).as_deref(),
            Ok("an-invented-key")
        );
        assert_eq!(
            key(r#"{"key":null,"port":1}"#)
                .as_ref()
                .map_err(String::as_str),
            Err("its answer holds no key")
        );
        assert!(key("no JSON").is_err());
    }

    /// A tree of one run with `calls` calls.
    fn tree_with(calls: u32) -> Tree {
        Tree {
            runs: 1,
            agents: 1,
            sessions: 1,
            calls,
        }
    }

    /// Runs [`last_read`] over `reads`, the last of which has no time left after it, and gives with
    /// its answer how many of them it made.
    fn last_of<T>(
        reads: Vec<io::Result<Option<T>>>,
        enough: &dyn Fn(&T) -> bool,
    ) -> ((Option<T>, Option<String>), usize) {
        let all = reads.len();
        let made = std::cell::Cell::new(0);
        let mut reads = reads.into_iter();
        let given = last_read(
            &mut || {
                made.set(made.get() + 1);
                reads.next().expect("no read once the time is gone")
            },
            enough,
            &mut || {
                if made.get() < all {
                    Duration::from_secs(1)
                } else {
                    Duration::ZERO
                }
            },
            &mut || {},
        );
        (given, made.get())
    }

    /// Where the time of the check cut the calls, `hooks` waits for the calls that were made, and
    /// not for the hundred that it would have made, which its tree can never come to hold.
    #[test]
    fn the_tree_is_read_until_it_holds_the_calls_that_were_made() {
        let cut = timed(&[30; 94], &[20; 94]);
        let mut made = 0;
        let given = cut.seen(|enough| {
            let reads = [
                (94, 94, 94),
                (187, 94, 94),
                (188, 93, 94),
                (188, 94, 93),
                (188, 94, 94),
                (188, 94, 94),
            ];
            let reads = reads.map(|(calls, command, http)| {
                Ok(Some(Seen {
                    calls,
                    command,
                    http,
                }))
            });
            let (given, reads) = last_of(reads.into(), enough);
            made = reads;
            given
        });
        assert_eq!(given.1, None, "the daemon holds every call made");
        assert_eq!(
            made, 5,
            "the calls of both forms and their ends are waited for, and no read follows the one that held them"
        );
        let report = hooks_held(
            &cut.judged(session::TIMED_POINT, &given.0),
            None,
            None,
            given.1,
        );
        assert_eq!(
            said(&report),
            "94 of 100 calls were made within the time of the check",
            "the check fails by its time, and says no call lost"
        );
    }

    /// The rounds leave [`TREE_SETTLE`] of the time of the check to the daemon, also where they were
    /// cut, and end at once where no more than that is left.
    #[test]
    fn the_rounds_end_before_the_check_does() {
        use hive_core::clock::SimulatedClock;
        let at = |millis: i64| Timestamp::from_unix_millis(millis).expect("a time");
        let clock = SimulatedClock::new(at(1_000));
        assert_eq!(rounds_end(&clock, at(121_000)), at(116_000));
        assert_eq!(rounds_end(&clock, at(5_000)), at(1_000));
    }

    /// A daemon that comes to hold the calls late is waited for by [`LATE_MOST`] and no longer, and
    /// by less where the check has less left. What fails then names the wait.
    #[test]
    fn a_late_delivery_is_waited_for_by_a_bound_that_the_check_names() {
        use hive_core::clock::SimulatedClock;
        let at = |millis: i64| Timestamp::from_unix_millis(millis).expect("a time");
        // The daemon holds the last call `late` ms after it. Gives whether the check saw it, what
        // it said and how long it waited.
        let run = |late: i64, left: i64| {
            let clock = SimulatedClock::new(at(1_000));
            let mut ends = BTreeSet::new();
            let (held, why) = held_in_time(
                &clock,
                at(1_000 + left),
                &mut |end| {
                    ends.insert(end);
                    Ok(Some(clock.now() >= at(1_000 + late)))
                },
                |all| *all,
                &mut || {
                    let pause = hive_core::time::Duration::from_millis(250).expect("a length");
                    clock.advance(pause);
                },
            );
            let waited = timing::between(at(1_000), clock.now());
            assert_eq!(ends.len(), 1, "every read has the end of the wait");
            assert_eq!(ends.first(), Some(&at(1_000 + left.min(30_000))));
            (held, why, waited)
        };
        assert_eq!(
            run(0, 100_000),
            (Some(true), None, Duration::ZERO),
            "nothing is waited for that is there"
        );
        assert_eq!(
            run(29_000, 100_000),
            (Some(true), None, Duration::from_secs(29))
        );
        let said = |secs: u64| {
            format!(
                "in the {secs} s after the last call, the daemon did not come to hold what the check made"
            )
        };
        assert_eq!(
            run(31_000, 100_000),
            (Some(false), Some(said(30)), Duration::from_millis(29_750))
        );
        assert_eq!(
            run(6_000, 5_000),
            (Some(false), Some(said(5)), Duration::from_millis(4_750)),
            "the rounds were cut"
        );
    }

    /// The last tree that read stands where a later read failed or found no run, with why it is
    /// not enough and what the last read gave; where none ever read, the last read alone is said.
    #[test]
    fn the_last_tree_that_read_is_kept_over_a_later_read_that_fails() {
        let late = || Err(io::Error::other("no answer within 0 s"));
        let enough = |tree: &Tree| tree.calls >= 100;
        let ((tree, why), _) = last_of(vec![Ok(Some(tree_with(97))), late()], &enough);
        assert_eq!(tree, Some(tree_with(97)), "the tree before it is kept");
        assert_eq!(
            why.as_deref(),
            Some(
                "the daemon did not come to hold what the check made, and at the last read the tree did not read: no answer within 0 s"
            )
        );
        let ((tree, why), _) = last_of(vec![Ok(Some(tree_with(97))), Ok(None)], &enough);
        assert_eq!(tree, Some(tree_with(97)));
        assert!(why.is_some_and(|why| why.ends_with("the daemon holds no run of the session")));
        let ((tree, why), _) = last_of(vec![late(), Ok(Some(tree_with(98)))], &enough);
        assert_eq!(tree, Some(tree_with(98)), "the newest tree counts");
        assert_eq!(
            why.as_deref(),
            Some("the daemon did not come to hold what the check made")
        );
        let ((tree, why), _) = last_of(vec![Ok(None), late()], &enough);
        assert_eq!(tree, None);
        assert_eq!(
            why.as_deref(),
            Some("the tree did not read: no answer within 0 s")
        );
    }

    /// The tree of a run holds the session played only where one of its sessions bears the
    /// harness's id of it, and no agent is read otherwise; without a session asked, any run holds.
    #[test]
    fn the_tree_of_a_run_is_read_only_where_it_holds_the_session_played() {
        let agents = ["one", "two"];
        let mut read = Vec::new();
        let other = tree_of(
            [Some("older")].into_iter(),
            1,
            &agents,
            Some("played"),
            |agent| {
                read.push(*agent);
                Ok(1)
            },
        )
        .expect("the tree reads");
        assert_eq!(other, None, "an older run never stands in for the session");
        assert!(read.is_empty(), "no agent of another run is read");
        let played = tree_of(
            [None, Some("played")].into_iter(),
            2,
            &agents,
            Some("played"),
            |agent| {
                read.push(*agent);
                Ok(if *agent == "one" { 3 } else { 4 })
            },
        )
        .expect("the tree reads");
        assert_eq!(
            played,
            Some(Tree {
                runs: 1,
                agents: 2,
                sessions: 2,
                calls: 7,
            })
        );
        assert_eq!(read, ["one", "two"]);
        let any = tree_of(std::iter::empty(), 0, &agents, None, |_| Ok(0)).expect("the tree reads");
        assert_eq!(any.map(|tree| tree.runs), Some(1));
        let broken = tree_of(std::iter::empty(), 0, &agents, None, |_| {
            Err(io::Error::other("the uses did not read"))
        });
        assert!(broken.is_err(), "a read that fails is said");
    }

    #[test]
    fn the_tree_holds_the_session_only_by_its_harness_id_and_with_a_call() {
        assert!(harness_ids_hold([None, Some("one")].into_iter(), "one"));
        assert!(!harness_ids_hold([None, Some("two")].into_iter(), "one"));
        assert!(!harness_ids_hold(std::iter::empty(), "one"));
        let tree = |calls| Tree {
            runs: 1,
            agents: 1,
            sessions: 1,
            calls,
        };
        assert!(session_held(&tree(1)));
        assert!(
            !session_held(&tree(0)),
            "a session without a call does not hold"
        );
        assert!(!session_held(&Tree {
            agents: 0,
            ..tree(1)
        }));
    }
}
