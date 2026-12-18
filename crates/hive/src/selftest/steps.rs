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
//! **Until their bodies are built**, in a later part of block B25, each check of [`Real`] is
//! `not_run` with the reason [`UNBUILT`], and the frame around them runs as it will: the order,
//! undo where setup ran, the removal of the prefix, and the report.

use std::time::Duration;

use hive_core::clock::{Clock, Entropy};
use hive_core::time::Timestamp;

use super::check::Check;
use super::prefix::Prefix;
use super::process::Children;
use super::report::{CheckReport, Hooks, Load, Outcome, Plain, Restart, Tree};
use super::{Env, timing};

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
    /// [`session`].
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
}

/// `setup`: the binary, the hooks and the status line in place, and the daemon of the prefix up.
pub fn setup(context: &Context<'_>) -> CheckReport {
    let _ = context;
    unbuilt(Check::Setup)
}

/// `doctor`: no check fails but those of the harness's own program.
pub fn doctor(context: &Context<'_>) -> CheckReport {
    let _ = context;
    unbuilt(Check::Doctor)
}

/// `session`: the session played, and its run, its agent, its session and its call of a tool in
/// the tree that the API gives.
pub fn session(context: &Context<'_>) -> (CheckReport, Option<Tree>) {
    let _ = context;
    (unbuilt(Check::Session), None)
}

/// `hooks`: a hundred calls of a hook, each timed against the budget of a hook, and the hundred
/// calls in the tree.
pub fn hooks(context: &Context<'_>) -> (CheckReport, Option<Hooks>) {
    let _ = context;
    (unbuilt(Check::Hooks), None)
}

/// `load`: calls of hooks over kept connections to the daemon of the prefix, as the load test of
/// block B14 makes them, each timed; it passes where every call was answered and the 99th
/// percentile kept the budget.
pub fn load(context: &Context<'_>) -> (CheckReport, Option<Load>) {
    let _ = context;
    (unbuilt(Check::Load), None)
}

/// `restart`: stop, ten calls with no daemon, start, the port kept and the ten calls in the tree.
pub fn restart(context: &Context<'_>) -> (CheckReport, Option<Restart>) {
    let _ = context;
    (unbuilt(Check::Restart), None)
}

/// `logon`: the start at logon of the prefix's home, registered, answering, and removed.
pub fn logon(context: &Context<'_>) -> CheckReport {
    let _ = context;
    unbuilt(Check::Logon)
}

/// `undo`: setup taken back and the daemon stopped. It runs wherever `setup` ran.
pub fn undo(context: &Context<'_>) -> CheckReport {
    let _ = context;
    unbuilt(Check::Undo)
}
