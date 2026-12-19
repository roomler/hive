//! The body of each check: the command lines of this binary that it runs, and what it holds of
//! their answers.
//!
//! **Before block B22 is joined** the selftest will stand in for `hive setup` and `hive doctor`,
//! which B22 builds, with what the main branch has:
//!
//! | Check | Until the join | After the join |
//! |---|---|---|
//! | `setup` | copy this binary to `bin` of the prefix; `bin/hive setup claude --config-dir <harness>` (B12) with `HIVE_HOME` of the prefix; `bin/hive daemon start` (B14) | `hive setup --prefix <bin> --home <home> --config-dir <harness> --no-path --no-logon --json`, then `bin/hive daemon start` |
//! | `doctor` | not run, with the reason `waits for B22` | `bin/hive doctor --config-dir <harness> --json` with `HIVE_HOME` of the prefix: no check fails but one whose id starts with `harness.` |
//! | `undo` | `bin/hive setup claude --undo --config-dir <harness>`, `bin/hive daemon stop` | `bin/hive setup --undo ... --json`, `bin/hive daemon stop` |
//!
//! The join will change the bodies of [`setup`], [`doctor`] and [`undo`] and nothing else, in a
//! commit of B25's after B22 has landed. [`Stand`] says which a build has, and the report names it.
//!
//! `session`, `hooks`, `load`, `restart` and `logon` need only blocks B12, B14 and B15 as merged.
//!
//! Every child that a check starts is this binary in `bin` of the prefix, with the variables of
//! [`Children`], in the folder `work` of the prefix, bounded by the time left of the check. A child
//! that does not start, that outlives its bound or that ends with another code than 0 fails its
//! check, which says the first line that the child wrote.
//!
//! **What the tree holds** is read from the API of the prefix's daemon, through the client of the
//! command line ([`crate::cli::client::Client`]): the newest run, its tree, and what each of its
//! agents used. The daemon folds what a hook wrote a little after the hook is answered, so a check
//! reads the tree again, [`FOLD_PAUSE`] apart, until it holds what the check made or the time of the
//! check is gone.
//!
//! **The start at logon** of the system is touched by `logon` alone, which runs only where it is
//! named: every child of a check passes [`may_ask`], which refuses `hive daemon install` and
//! `hive daemon uninstall` to every other check. `setup`, `session`, `hooks`, `restart` and
//! `undo` start and stop the daemon of the prefix's home and nothing more.
//!
//! **Until its body is built**, in a later part of block B25, the check `load` of [`Real`] is
//! `not_run` with the reason [`UNBUILT`].

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use hive_api::contract::views::{One, RunPage, RunTree, Uses};
use hive_core::clock::{Clock, Entropy};
use hive_core::place::System;
use hive_core::time::Timestamp;
use serde::de::DeserializeOwned;

use super::check::Check;
use super::prefix::Prefix;
use super::process::{self, Child, Children, Ran};
use super::report::{CheckReport, Hooks, Load, Outcome, Percentiles, Plain, Restart, Tree};
use super::session::{self, Played, Settings, Shell};
use super::{Env, timing};
use crate::cli::client::Client;

/// The pause between two reads of the tree while the daemon folds what the hooks wrote.
pub const FOLD_PAUSE: Duration = Duration::from_millis(250);

/// The most that one request to the API of the prefix's daemon waits.
pub const ASK_WAIT: Duration = Duration::from_secs(10);

/// Whether this build runs `setup`, `doctor` and `undo` through the commands of block B22.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stand {
    /// Through the stand-ins of the module doc.
    StandIn,
    /// Through `hive setup` and `hive doctor` of block B22.
    B22,
}

impl Stand {
    /// Its name in the report.
    pub const fn name(self) -> &'static str {
        match self {
            Stand::StandIn => "stand-in",
            Stand::B22 => "b22",
        }
    }
}

/// What this build has.
pub const STAND: Stand = Stand::StandIn;

/// The budget of Hive's share of a call of a hook of the form `command` at the 99th percentile, in
/// milliseconds: its round trip less the start of an empty process (block B12).
pub const HOOK_BUDGET_MS: u64 = 50;

/// The calls of a tool that `hooks` makes and times.
pub const HOOK_CALLS: u32 = 100;

/// The calls of a tool that `restart` makes while no daemon runs.
pub const DOWN_CALLS: u32 = 10;

/// The code of `hive daemon status` where no daemon of the home runs (block B14).
pub const STATUS_DOWN: i32 = 3;

/// The most that the empty process of [`hooks`] may take before it is ended.
pub const EMPTY_BOUND: Duration = Duration::from_secs(10);

/// The time that `hooks` keeps, out of its own, for the tree to come to hold the calls made: its
/// calls stop that long before its deadline, so that the tree is read for that long also where the
/// calls were cut.
pub const TREE_SETTLE: Duration = Duration::from_secs(5);

/// The words of `hive daemon` that register or remove the start at logon, which only `logon` asks.
pub const LOGON_WORDS: &[&str] = &["install", "uninstall"];

/// The reason of `doctor` until the join with block B22, which builds `hive doctor`.
pub const WAITS_FOR_B22: &str = "waits for B22";

/// Whether `check` may ask this binary for `words`: every check but `logon` is refused the words
/// of [`LOGON_WORDS`], so that no other check touches the start at logon of the system.
pub fn may_ask(check: Check, words: &[&str]) -> bool {
    check == Check::Logon || !matches!(words, ["daemon", word, ..] if LOGON_WORDS.contains(word))
}

/// The reason of a check whose body is not built yet.
pub const UNBUILT: &str = "its body is built in a later part of block B25";

/// The report of a check whose body is not built yet: `not_run`, with [`UNBUILT`].
fn unbuilt(check: Check) -> CheckReport {
    CheckReport::of(check, Outcome::NotRun, Some(UNBUILT.to_owned()))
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

/// Runs this binary in `bin` of the prefix with `words` for `check`, bounded by the time left of
/// the check; refuses words that [`may_ask`] refuses to it.
fn hive(context: &Context<'_>, check: Check, words: &[&str]) -> io::Result<Ran> {
    hive_by(context, check, words, Bound::Left)
}

/// [`hive`] within `bound`.
fn hive_by(context: &Context<'_>, check: Check, words: &[&str], bound: Bound) -> io::Result<Ran> {
    if !may_ask(check, words) {
        return Err(io::Error::other(format!(
            "the check {} may not touch the start at logon",
            check.name()
        )));
    }
    let child = Child {
        program: process::in_prefix(context.prefix, context.env.system),
        args: process::words(words),
        folder: context.prefix.work(),
        input: Vec::new(),
        bound: bound.of(context),
    };
    process::run(&child, context.children, context.clock)
}

/// The words of the configuration folder of the prefix, `--config-dir <harness>`.
fn config_dir(context: &Context<'_>) -> [String; 2] {
    [
        "--config-dir".to_owned(),
        context.prefix.harness().display().to_string(),
    ]
}

/// `setup`: the binary, the hooks and the status line in place, and the daemon of the prefix up.
///
/// Until the join with block B22 it stands in for `hive setup`: it copies this binary to `bin` of
/// the prefix, starts the daemon of the prefix's home, which gives the home its node, and then runs
/// `hive setup claude` of block B12 on the configuration folder of the prefix.
pub fn setup(context: &Context<'_>) -> CheckReport {
    let check = Check::Setup;
    let bin = process::in_prefix(context.prefix, context.env.system);
    if let Err(error) = std::fs::copy(&context.env.program, &bin) {
        return failed(
            check,
            format!("this binary was not copied to the prefix: {error}"),
        );
    }
    if let Err(failure) = held(
        check,
        "hive daemon start",
        hive(context, check, &["daemon", "start"]),
    ) {
        return failure;
    }
    let [flag, harness] = config_dir(context);
    match held(
        check,
        "hive setup claude",
        hive(context, check, &["setup", "claude", &flag, &harness]),
    ) {
        Ok(_) => passed(check),
        Err(failure) => failure,
    }
}

/// `doctor`: no check fails but those of the harness's own program.
///
/// Until the join with block B22, which builds `hive doctor`, it is `not_run` with the reason
/// [`WAITS_FOR_B22`].
pub fn doctor(context: &Context<'_>) -> CheckReport {
    let _ = context;
    waiting()
}

/// The report of `doctor` until the join: `not_run`, with [`WAITS_FOR_B22`].
fn waiting() -> CheckReport {
    CheckReport::of(
        Check::Doctor,
        Outcome::NotRun,
        Some(WAITS_FOR_B22.to_owned()),
    )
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
    let page: RunPage = asked(context, &client, "/v1/runs?limit=1")?;
    let Some(newest) = page.items.first() else {
        return Ok(None);
    };
    let run = newest.run.id;
    let tree: One<RunTree> = asked(context, &client, &format!("/v1/runs/{run}/tree"))?;
    let item = &tree.item;
    tree_of(
        item.sessions
            .iter()
            .map(|view| view.session.harness_id.as_ref().map(|id| id.as_str())),
        item.sessions.len(),
        &item.agents,
        session,
        |agent| {
            let agent = agent.agent.id;
            let uses: One<Uses> = asked(context, &client, &format!("/v1/agents/{agent}/uses"))?;
            Ok(uses
                .item
                .tools
                .iter()
                .map(|tool| tool.calls.get())
                .sum::<u64>())
        },
    )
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
/// `enough` asks, [`FOLD_PAUSE`] apart, while the check has time left. Gives the last tree read,
/// and why it is not enough where it is not.
fn tree_until(
    context: &Context<'_>,
    session: Option<&str>,
    enough: impl Fn(&Tree) -> bool,
) -> (Option<Tree>, Option<String>) {
    loop {
        let read = tree(context, session);
        if let Ok(Some(tree)) = &read
            && enough(tree)
        {
            return (Some(tree.clone()), None);
        }
        if context.left() <= FOLD_PAUSE {
            return match read {
                Ok(Some(tree)) => (
                    Some(tree),
                    Some("the tree did not come to hold what the check made".to_owned()),
                ),
                Ok(None) => (
                    None,
                    Some("the daemon holds no run of the session".to_owned()),
                ),
                Err(error) => (None, Some(format!("the tree did not read: {error}"))),
            };
        }
        process::pause(FOLD_PAUSE);
    }
}

/// `hooks`: a hundred calls of a hook, each timed against the budget of a hook, and the hundred
/// calls in the tree.
///
/// It plays a session of its own: `SessionStart`, then for each of [`HOOK_CALLS`] calls of a tool
/// `PreToolUse` and the timed `PostToolUse` ([`session::TIMED_POINT`]), each with the call's own
/// id. After each timed call it times the empty process of the system (`cmd /d /c rem` on
/// Windows, `true` elsewhere) the same way, before the call in every other call, so that Hive's
/// share is the round trip less that start, measured in turn with it as block B12 asks for a hook
/// of the form `command`, and reckoned as its test of the budget reckons it: the 99th percentile of
/// the round trips less that of the empty process. It passes where every call was made and ended
/// with 0 within its bound, Hive's share is not over [`HOOK_BUDGET_MS`], and the tree of the
/// session's run holds the calls.
pub fn hooks(context: &Context<'_>) -> (CheckReport, Option<Hooks>) {
    let check = Check::Hooks;
    let playing = match Playing::of(context, check) {
        Ok(playing) => playing,
        Err(failure) => return (failure, None),
    };
    if let Err(failure) = playing.held(context, check, "SessionStart", 0) {
        return (failure, None);
    }
    let timed = timed_calls(
        context.clock,
        context.deadline,
        TREE_SETTLE,
        &mut || floor(context),
        &mut |call| {
            playing
                .held(context, check, "PreToolUse", call)
                .and_then(|_| playing.held(context, check, session::TIMED_POINT, call))
        },
    );
    let timed = match timed {
        Ok(timed) => timed,
        Err(failure) => return (failure, None),
    };
    let (tree, why) = tree_until(context, Some(&playing.played.session), |tree| {
        tree.calls >= HOOK_CALLS
    });
    let in_tree = tree.map_or(0, |tree| tree.calls);
    let hooks = timed.judged(session::TIMED_POINT, in_tree);
    (hooks_held(&hooks, timed.first, why), Some(hooks))
}

/// The [`HOOK_CALLS`] timed calls of `hooks`, while `clock` says that more than `keep` is left
/// before `deadline`, the deadline of the check, as [`Context::left`] reads it: each `call` timed in
/// turn with an empty process, `floor`, which goes first in every other call, so that what slows
/// the machine for a while slows both alike, as the test of the budget of block B12 times them. A
/// call that fails is counted and not timed; an empty process that fails fails the check.
fn timed_calls(
    clock: &dyn Clock,
    deadline: Timestamp,
    keep: Duration,
    floor: &mut dyn FnMut() -> Result<u64, CheckReport>,
    call: &mut dyn FnMut(u32) -> Result<u64, CheckReport>,
) -> Result<Timed, CheckReport> {
    let mut timed = Timed::default();
    for number in 1..=HOOK_CALLS {
        if timing::between(clock.now(), deadline) <= keep {
            break;
        }
        timed.calls += 1;
        let before = if number % 2 == 0 {
            Some(floor()?)
        } else {
            None
        };
        let trip = match call(number) {
            Ok(trip) => {
                timed.ended += 1;
                trip
            }
            Err(failure) => {
                timed.first = timed.first.or(failure.said);
                continue;
            }
        };
        let empty = match before {
            Some(took) => took,
            None => floor()?,
        };
        timed.trips.push(trip);
        timed.empties.push(empty);
    }
    Ok(timed)
}

/// What the calls of `hooks` measured, in milliseconds.
#[derive(Default)]
struct Timed {
    /// The calls made, and those of them that ended with 0 within their bound.
    calls: u32,
    /// See [`Timed::calls`].
    ended: u32,
    /// The round trip of each call that ended, and the empty process timed after it, in turn.
    trips: Vec<u64>,
    /// See [`Timed::trips`].
    empties: Vec<u64>,
    /// What the first call that did not end said.
    first: Option<String>,
}

impl Timed {
    /// The report of the calls of `point`, `in_tree` of which the tree holds.
    fn judged(&self, point: &str, in_tree: u32) -> Hooks {
        let trips = Percentiles::of(&self.trips);
        let empty = Percentiles::of(&self.empties).p99;
        let share = trips.p99.saturating_sub(empty);
        Hooks {
            point: point.to_owned(),
            calls: self.calls,
            ended: self.ended,
            p50_ms: trips.p50,
            p90_ms: trips.p90,
            p99_ms: trips.p99,
            max_ms: trips.max,
            empty_p99_ms: empty,
            share_p99_ms: share,
            budget_ms: HOOK_BUDGET_MS,
            within: !self.trips.is_empty() && share <= HOOK_BUDGET_MS,
            in_tree,
        }
    }
}

/// Whether the calls of `hooks` held: each made ended, the tree holds each, the calls were all
/// made, and Hive's share is within the budget. `first` is what the first call that did not end
/// said, and `unread` why the tree did not come to hold them. A call that did not end and a tree
/// that misses a call are said before the calls cut by the time of the check and a share over
/// the budget, so that a failure by the time of the machine alone says only that.
fn hooks_held(hooks: &Hooks, first: Option<String>, unread: Option<String>) -> CheckReport {
    let check = Check::Hooks;
    if hooks.ended < hooks.calls {
        return failed(
            check,
            format!(
                "{} of {} calls did not end with 0 within their bound: {}",
                hooks.calls - hooks.ended,
                hooks.calls,
                first.unwrap_or_else(|| "nothing".to_owned())
            ),
        );
    }
    if hooks.in_tree < hooks.calls {
        return failed(
            check,
            format!(
                "the tree holds {} of the {} calls: {}",
                hooks.in_tree,
                hooks.calls,
                unread.unwrap_or_else(|| "it was not read".to_owned())
            ),
        );
    }
    if hooks.calls < HOOK_CALLS {
        return failed(
            check,
            format!(
                "{} of {HOOK_CALLS} calls were made within the time of the check",
                hooks.calls
            ),
        );
    }
    if !hooks.within {
        return failed(
            check,
            format!(
                "Hive's share of a call of {} was {} ms at the 99th percentile, over its budget of {} ms",
                hooks.point, hooks.share_p99_ms, hooks.budget_ms
            ),
        );
    }
    passed(check)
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

/// The start of the empty process of the system, in milliseconds, or the failure of `hooks`.
fn floor(context: &Context<'_>) -> Result<u64, CheckReport> {
    let check = Check::Hooks;
    match process::run(&empty(context), context.children, context.clock) {
        Ok(ran) if ran.passed() => Ok(ran.took_ms),
        Ok(ran) => Err(failed(
            check,
            format!(
                "the empty process of the system ended with {}",
                code_of(&ran)
            ),
        )),
        Err(error) => Err(failed(
            check,
            format!("the empty process of the system did not start: {error}"),
        )),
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
/// block B14 makes them, each timed; it passes where every call was answered and the 99th
/// percentile kept the budget.
pub fn load(context: &Context<'_>) -> (CheckReport, Option<Load>) {
    let _ = context;
    (unbuilt(Check::Load), None)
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

/// `undo`: setup taken back and the daemon stopped. It runs wherever `setup` ran.
///
/// Until the join with block B22 it runs `hive setup claude --undo` on the configuration folder of
/// the prefix and then `hive daemon stop`, the second also where the first failed, and fails where
/// either did.
pub fn undo(context: &Context<'_>) -> CheckReport {
    let [flag, harness] = config_dir(context);
    undo_by(&flag, &harness, &mut |words, bound| {
        hive_by(context, Check::Undo, words, bound)
    })
}

/// The steps of [`undo`] on the configuration folder `flag harness`, each child asked through
/// `ask`: `hive daemon stop` runs also where `hive setup claude --undo` failed, within a bound of
/// its own.
fn undo_by(flag: &str, harness: &str, ask: Ask<'_>) -> CheckReport {
    let check = Check::Undo;
    let taken = held(
        check,
        "hive setup claude --undo",
        ask(&["setup", "claude", "--undo", flag, harness], Bound::Left),
    );
    let stopped = held(
        check,
        "hive daemon stop",
        ask(&["daemon", "stop"], Bound::Own),
    );
    match (taken, stopped) {
        (Err(failure), _) | (Ok(_), Err(failure)) => failure,
        (Ok(_), Ok(_)) => passed(check),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn timed(trips: &[u64], empties: &[u64]) -> Timed {
        Timed {
            calls: HOOK_CALLS,
            ended: HOOK_CALLS,
            trips: trips.to_vec(),
            empties: empties.to_vec(),
            first: None,
        }
    }

    #[test]
    fn hives_share_is_the_round_trip_less_the_empty_process_timed_in_turn() {
        // A slow start of every process, as under endpoint protection, is no share of Hive's.
        let trips: Vec<u64> = (0..100).map(|call| 200 + call % 40).collect();
        let empties: Vec<u64> = (0..100).map(|call| 180 + call % 40).collect();
        let hooks = timed(&trips, &empties).judged("PostToolUse", 100);
        assert_eq!(
            (hooks.p99_ms, hooks.empty_p99_ms, hooks.share_p99_ms),
            (239, 219, 20)
        );
        assert!(hooks.within, "{hooks:?}");
        assert_eq!(hooks_held(&hooks, None, None).outcome, Outcome::Passed);

        // A hook that is slow twice in a hundred calls is over the budget at the 99th percentile.
        let mut trips = trips;
        trips[0] = 300;
        trips[1] = 300;
        let hooks = timed(&trips, &empties).judged("PostToolUse", 100);
        assert_eq!(hooks.share_p99_ms, 81);
        assert!(!hooks.within);
        assert_eq!(
            said(&hooks_held(&hooks, None, None)),
            "Hive's share of a call of PostToolUse was 81 ms at the 99th percentile, over its budget of 50 ms"
        );

        // A share of the budget itself keeps it, as B12's test of the budget reckons it, and no
        // call measured keeps nothing.
        let hooks = timed(&[70; 100], &[20; 100]).judged("PostToolUse", 100);
        assert_eq!(hooks.share_p99_ms, HOOK_BUDGET_MS);
        assert!(hooks.within);
        let hooks = timed(&[71; 100], &[20; 100]).judged("PostToolUse", 100);
        assert!(!hooks.within);
        assert!(!timed(&[], &[]).judged("PostToolUse", 0).within);
    }

    #[test]
    fn the_hooks_hold_only_with_every_call_made_ended_and_in_the_tree() {
        let fine = timed(&[30; 100], &[20; 100]);
        let mut few = timed(&[30; 60], &[20; 60]);
        few.calls = 60;
        few.ended = 60;
        assert_eq!(
            said(&hooks_held(&few.judged("PostToolUse", 60), None, None)),
            "60 of 100 calls were made within the time of the check"
        );
        let mut broken = timed(&[30; 99], &[20; 99]);
        broken.ended = 99;
        assert_eq!(
            said(&hooks_held(
                &broken.judged("PostToolUse", 99),
                Some("the handler of PostToolUse ended with 1: no".to_owned()),
                None
            )),
            "1 of 100 calls did not end with 0 within their bound: the handler of PostToolUse ended with 1: no"
        );
        assert_eq!(
            said(&hooks_held(
                &fine.judged("PostToolUse", 98),
                None,
                Some("the tree did not come to hold what the check made".to_owned())
            )),
            "the tree holds 98 of the 100 calls: the tree did not come to hold what the check made"
        );
        assert_eq!(
            hooks_held(&fine.judged("PostToolUse", 100), None, None).outcome,
            Outcome::Passed
        );

        // What is not about time is said before the time: a call that did not end, then a tree
        // that misses a call, before calls cut by the time of the check or a share over budget.
        let mut cut_and_broken = timed(&[30; 54], &[20; 54]);
        cut_and_broken.calls = 55;
        cut_and_broken.ended = 54;
        assert_eq!(
            said(&hooks_held(
                &cut_and_broken.judged("PostToolUse", 54),
                Some("a call broke".to_owned()),
                None
            )),
            "1 of 55 calls did not end with 0 within their bound: a call broke"
        );
        assert_eq!(
            said(&hooks_held(&few.judged("PostToolUse", 0), None, None)),
            "the tree holds 0 of the 60 calls: it was not read"
        );
        let slow = timed(&[300; 100], &[20; 100]).judged("PostToolUse", 99);
        assert!(!slow.within);
        assert_eq!(
            said(&hooks_held(&slow, None, None)),
            "the tree holds 99 of the 100 calls: it was not read"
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

    #[test]
    fn doctor_waits_for_b22_until_the_join() {
        assert_eq!(STAND, Stand::StandIn);
        let waiting = waiting();
        assert_eq!(waiting.check, "doctor");
        assert_eq!(waiting.outcome, Outcome::NotRun);
        assert_eq!(said(&waiting), "waits for B22");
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

    #[test]
    fn undo_stops_the_daemon_also_where_the_undo_of_setup_failed() {
        for code in [0, 1] {
            let mut noted = Vec::new();
            let report = undo_by(
                "--config-dir",
                "harness",
                &mut stand_in(
                    &mut noted,
                    &[("setup claude --undo --config-dir harness", code)],
                    None,
                ),
            );
            assert_eq!(
                noted,
                [
                    (
                        "setup claude --undo --config-dir harness".to_owned(),
                        Bound::Left
                    ),
                    ("daemon stop".to_owned(), Bound::Own),
                ]
            );
            let wanted = if code == 0 {
                Outcome::Passed
            } else {
                Outcome::Failed
            };
            assert_eq!(report.outcome, wanted, "{report:?}");
        }
        let mut noted = Vec::new();
        let stopped = undo_by(
            "--config-dir",
            "h",
            &mut stand_in(&mut noted, &[("daemon stop", 1)], None),
        );
        assert_eq!(
            said(&stopped),
            "hive daemon stop ended with 1: a stand-in says no"
        );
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

    /// The hundred calls of `hooks`, driven by a clock that the test moves by hand: the empty
    /// process goes first in every other call, and the calls stop once no time is left.
    #[test]
    fn hooks_times_each_call_in_turn_with_the_empty_process_while_time_is_left() {
        use hive_core::clock::SimulatedClock;
        let clock = SimulatedClock::new(Timestamp::from_unix_millis(1_000).expect("a time"));
        let deadline = Timestamp::from_unix_millis(1_000 + 5 * 300).expect("a time");
        let order = std::cell::RefCell::new(Vec::new());
        let step = |millis: u64| {
            clock.advance(hive_core::time::Duration::from_millis(millis).expect("a length"));
        };
        let timed = timed_calls(
            &clock,
            deadline,
            Duration::ZERO,
            &mut || {
                order.borrow_mut().push("empty".to_owned());
                step(100);
                Ok(3)
            },
            &mut |call| {
                order.borrow_mut().push(format!("call {call}"));
                step(200);
                Ok(40)
            },
        )
        .unwrap_or_else(|failure| panic!("{failure:?}"));
        assert_eq!(timed.calls, 5, "five calls fit the time");
        assert_eq!(
            order.into_inner(),
            [
                "call 1", "empty", "empty", "call 2", "call 3", "empty", "empty", "call 4",
                "call 5", "empty"
            ]
        );
        assert_eq!((timed.trips.len(), timed.empties.len()), (5, 5));
        let mut none = 0;
        let late = timed_calls(&clock, deadline, Duration::ZERO, &mut || Ok(1), &mut |_| {
            none += 1;
            Ok(2)
        })
        .unwrap_or_else(|failure| panic!("{failure:?}"));
        assert_eq!(
            (late.calls, none),
            (0, 0),
            "at the deadline no call is made"
        );
        let kept = timed_calls(
            &clock,
            timing::after(clock.now(), Duration::from_millis(1_000)),
            Duration::from_millis(400),
            &mut || Ok(1),
            &mut |_| {
                step(200);
                Ok(2)
            },
        )
        .unwrap_or_else(|failure| panic!("{failure:?}"));
        assert_eq!(
            kept.calls, 3,
            "the calls stop once no more than the time kept for the tree is left"
        );
        let failing = timed_calls(
            &clock,
            Timestamp::from_unix_millis(4_000_000_000_000).expect("a time"),
            Duration::ZERO,
            &mut || Ok(1),
            &mut |call| {
                if call == 3 {
                    Err(failed(Check::Hooks, "call 3 broke".to_owned()))
                } else {
                    Ok(2)
                }
            },
        )
        .unwrap_or_else(|failure| panic!("{failure:?}"));
        assert_eq!(
            (failing.calls, failing.ended, failing.first.as_deref()),
            (HOOK_CALLS, HOOK_CALLS - 1, Some("call 3 broke"))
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
