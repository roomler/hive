//! The report of one selftest: one JSON object, the one thing that the selftest prints with
//! `--json`.
//!
//! It holds no path, no name of the user, the node or an organisation, no address and no value of
//! a setting: a path is said relative to the prefix (`<prefix>/home/...`), a user by the kind of
//! [`Identity`](super::identity::Identity), and an output of a child by its first line of at most
//! [`SAID_MOST`] characters, after every path of the prefix and of the user's home in it is
//! replaced by `<prefix>` and `<home>`, and every name of the user and of the node by `<user>` and
//! `<node>` ([`Plain`]). The test `what_a_child_said_holds_no_path_and_no_name` holds that. So
//! the node runner may publish it once it has replaced the name of the node with its tags.
//!
//! **Its size.** The line stays under [`LINE_MOST`] on every run: each sentence is cut to
//! [`SAID_MOST`] characters, and each list to [`LIST_MOST`] entries and a last one that counts the
//! rest ([`Report::line`]). The test `the_report_line_stays_under_64_kib` holds it with the longest
//! sentences and lists that a run can give.
//!
//! `selftest` is the version of the form, [`FORM`]. A reader reads every form it knows, and the
//! form only grows: a key is added, never changed or taken away.
//!
//! ```json
//! {"selftest":1,"version":"0.1.0","system":"linux","arch":"x86_64","identity":"user",
//!  "stand":"b22","within_s":240,"took_ms":41210,"outcome":"passed","swept":{...},
//!  "checks":[{"check":"setup","outcome":"passed","took_ms":3120,"said":null}, ...],
//!  "tree":{...},"hooks":{...},"load_p99_ms":null,"load_budget_ms":null,
//!  "load_floor_p99_ms":null,"restart":{...},
//!  "watched":{"before":12,"after":12,"changed":[]},"left":[]}
//! ```

use std::fmt::Write as _;
use std::path::Path;

use hive_core::place::System;
use serde::{Deserialize, Serialize};

use super::check::Check;
use super::prefix::Swept;
use super::steps::STAND;
use super::{Asked, Code, Env};

/// The version of the form of the report.
pub const FORM: u32 = 1;

/// The most characters of what a report says of a child.
pub const SAID_MOST: usize = 200;

/// The characters of the start of a sentence that a cut keeps. The rest of [`SAID_MOST`] is its end:
/// a sentence of a child says first what failed, and last why.
const SAID_START: usize = 80;

/// What stands in a cut sentence for what is left out.
const LEFT_OUT: &str = "...";

/// The most entries of each list of a report, before one more that counts the rest.
pub const LIST_MOST: usize = 16;

/// The most bytes of the line of a report.
pub const LINE_MOST: usize = 64 * 1024;

/// How a check, or the whole run, came out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// It ran and held.
    Passed,
    /// It ran and did not hold.
    Failed,
    /// It was not asked.
    Skipped,
    /// It was asked and did not run: the check it needs failed, or the time left could not hold it.
    NotRun,
    /// The selftest refused to start (the run as a whole).
    Refused,
}

impl Outcome {
    /// Its name, as the report writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Outcome::Passed => "passed",
            Outcome::Failed => "failed",
            Outcome::Skipped => "skipped",
            Outcome::NotRun => "not_run",
            Outcome::Refused => "refused",
        }
    }
}

/// One check of the run.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CheckReport {
    /// Its name.
    pub check: String,
    /// How it came out.
    pub outcome: Outcome,
    /// What it took, in milliseconds.
    pub took_ms: u64,
    /// Why it failed or did not run, in one sentence without a path or a name.
    pub said: Option<String>,
}

impl CheckReport {
    /// A check that came out as `outcome`, which took no time, with `said` where it says why.
    pub fn of(check: Check, outcome: Outcome, said: Option<String>) -> Self {
        Self {
            check: check.name().to_owned(),
            outcome,
            took_ms: 0,
            said,
        }
    }
}

/// What the tree of the played session held.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Tree {
    /// Its runs, agents and sessions.
    pub runs: u32,
    /// See [`Tree::runs`].
    pub agents: u32,
    /// See [`Tree::runs`].
    pub sessions: u32,
    /// The calls of tools of its agent.
    pub calls: u32,
}

/// The timings of the hundred calls of one hook in each of its two forms.
///
/// A hook of the form `command` starts a process for each call, so its budget is Hive's share
/// (block B12): the round trip less the start of an empty process of the system timed in turn with
/// it, at the 99th percentile, not over the budget. A hook of the form `http` starts none, and its
/// round trip is its budget. The start of this program with `--version`, timed in turn with them,
/// tells what a hook of the form `command` pays before it does anything: on a node whose protection
/// looks at each start, nearly the whole of the share is that start.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Hooks {
    /// The point.
    pub point: String,
    /// The calls made and the calls that ended with 0 within their bound.
    pub calls: u32,
    /// See [`Hooks::calls`].
    pub ended: u32,
    /// The round trip at the 50th, 90th and 99th percentile and the longest, in milliseconds.
    pub p50_ms: u64,
    /// See [`Hooks::p50_ms`].
    pub p90_ms: u64,
    /// See [`Hooks::p50_ms`].
    pub p99_ms: u64,
    /// See [`Hooks::p50_ms`].
    pub max_ms: u64,
    /// The round trip at the 95th percentile, in milliseconds.
    pub p95_ms: u64,
    /// The empty process at the 50th, 95th and 99th percentile, in milliseconds.
    pub empty_p50_ms: u64,
    /// See [`Hooks::empty_p50_ms`].
    pub empty_p95_ms: u64,
    /// See [`Hooks::empty_p50_ms`].
    pub empty_p99_ms: u64,
    /// The starts of this program with `--version` that were timed, in every other round.
    pub starts: u32,
    /// Such a start at the 50th and 95th percentile, in milliseconds.
    pub start_p50_ms: u64,
    /// See [`Hooks::start_p50_ms`].
    pub start_p95_ms: u64,
    /// The price of a start: that start at the 50th percentile less the empty process there. It is
    /// held to nothing itself.
    pub start_share_p50_ms: u64,
    /// Whether the check failed by the start of the program: every call ended and is held by the
    /// daemon, the form `http` kept its budget, and Hive's share is over it with that start as its
    /// larger part.
    pub by_the_start: bool,
    /// The calls of the form `http`, and those of them answered `200` within their bound.
    pub http_calls: u32,
    /// See [`Hooks::http_calls`].
    pub http_ended: u32,
    /// The round trip of the form `http` at the 50th, 95th and 99th percentile, its connection
    /// included, in milliseconds.
    pub http_p50_ms: u64,
    /// See [`Hooks::http_p50_ms`].
    pub http_p95_ms: u64,
    /// See [`Hooks::http_p50_ms`].
    pub http_p99_ms: u64,
    /// Whether [`Hooks::http_p99_ms`] is not over [`Hooks::budget_ms`].
    pub http_within: bool,
    /// Hive's share at the 99th percentile, in milliseconds: the round trip at the 99th percentile
    /// less the empty process at the 99th percentile, as the test of the budget of block B12
    /// reckons it.
    pub share_p99_ms: u64,
    /// The budget of Hive's share at the 99th percentile, and whether the calls kept it: whether
    /// [`Hooks::share_p99_ms`] is not over it.
    pub budget_ms: u64,
    /// See [`Hooks::budget_ms`].
    pub within: bool,
    /// The calls of the form `command` that the tree holds after them: all that it holds, less those
    /// of the form `http` that were answered. It holds a call from its `PreToolUse` on, which is
    /// posted, so this alone does not say that a hook of the form `command` delivered anything.
    pub in_tree: u32,
    /// Those of the calls made of the form `command` and of the form `http` whose end the log holds,
    /// which the timed hook of the call delivers and nothing else.
    pub delivered: u32,
    /// See [`Hooks::delivered`].
    pub http_delivered: u32,
}

/// What the check `load` timed: the round trip of its calls at the 99th percentile, and the budget
/// that it held them to, and the floor of the machine at the 99th percentile, in milliseconds.
/// The report holds the three as `load_p99_ms`, `load_budget_ms` and `load_floor_p99_ms`, each
/// `null` where `load` did not run or measured nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Load {
    /// The 99th percentile.
    pub p99_ms: u64,
    /// The budget at the 99th percentile.
    pub budget_ms: u64,
    /// The floor of the machine at the 99th percentile, beside the calls and never taken from
    /// them, where an ask of it was answered.
    pub floor_p99_ms: Option<u64>,
}

/// What a stop and a start of the daemon kept.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Restart {
    /// The calls while no daemon ran, and the 99th percentile of their round trip in milliseconds,
    /// which is the cost of a hook that the shim keeps in its spool.
    pub down_calls: u32,
    /// See [`Restart::down_calls`].
    pub down_p99_ms: u64,
    /// Whether the start bound the port of the start before it.
    pub port_kept: bool,
    /// The calls made while down that the tree holds after the start.
    pub in_tree: u32,
}

/// What the watched places held before and after.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Watched {
    /// The entries before and after.
    pub before: u32,
    /// See [`Watched::before`].
    pub after: u32,
    /// The entries that differ, each said by its place and its path below that place.
    pub changed: Vec<String>,
}

/// The percentiles of a set of times: nearest rank, so that each is a time that was measured.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Percentiles {
    /// The 50th, 90th, 95th and 99th percentile, and the longest.
    pub p50: u64,
    /// See [`Percentiles::p50`].
    pub p90: u64,
    /// See [`Percentiles::p50`].
    pub p95: u64,
    /// See [`Percentiles::p50`].
    pub p99: u64,
    /// See [`Percentiles::p50`].
    pub max: u64,
}

impl Percentiles {
    /// The percentiles of `times`, in any order; all 0 where there is none. The `p`th percentile
    /// of `n` times is the time of rank `ceil(p * n / 100)` in their order, so that of a hundred
    /// times the 99th percentile is the second longest.
    pub fn of(times: &[u64]) -> Self {
        let mut sorted = times.to_vec();
        sorted.sort_unstable();
        let at = |percent: usize| -> u64 {
            let rank = (percent * sorted.len()).div_ceil(100).max(1);
            sorted.get(rank - 1).copied().unwrap_or(0)
        };
        Self {
            p50: at(50),
            p90: at(90),
            p95: at(95),
            p99: at(99),
            max: sorted.last().copied().unwrap_or(0),
        }
    }
}

/// The report.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Report {
    /// [`FORM`].
    pub selftest: u32,
    /// The version of the binary.
    pub version: String,
    /// The system and the architecture, as Rust names them.
    pub system: String,
    /// See [`Report::system`].
    pub arch: String,
    /// The kind of user it ran as, or `unknown` where that did not read.
    pub identity: String,
    /// `b22`, or `stand-in` from a build before the commands of block B22 ([`super::steps::STAND`]).
    pub stand: String,
    /// The bound of the run, in seconds, and what it took, in milliseconds.
    pub within_s: u64,
    /// See [`Report::within_s`].
    pub took_ms: u64,
    /// `passed` where every check that ran passed and nothing is left; `failed`, or `refused`.
    pub outcome: Outcome,
    /// What the sweep found before the run.
    pub swept: Swept,
    /// Every check, asked or not, in the one order.
    pub checks: Vec<CheckReport>,
    /// What `session` read of the tree.
    pub tree: Option<Tree>,
    /// What `hooks` timed.
    pub hooks: Option<Hooks>,
    /// What `load` timed ([`Load`]).
    pub load_p99_ms: Option<u64>,
    /// See [`Report::load_p99_ms`].
    pub load_budget_ms: Option<u64>,
    /// See [`Report::load_p99_ms`].
    pub load_floor_p99_ms: Option<u64>,
    /// What `restart` kept.
    pub restart: Option<Restart>,
    /// The watched places.
    pub watched: Watched,
    /// What could not be removed, or may outlive the selftest, by its place.
    pub left: Vec<String>,
}

impl Report {
    /// The report of a run of `asked` in `env` before any check ran: every check asked and not
    /// run, every other skipped, nothing swept, watched or left.
    pub fn begun(asked: &Asked, env: &Env) -> Self {
        Self {
            selftest: FORM,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            system: system_name(env.system).to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            identity: env
                .identity
                .map_or("unknown", |identity| identity.name())
                .to_owned(),
            stand: STAND.to_owned(),
            within_s: asked.within.as_secs(),
            took_ms: 0,
            outcome: Outcome::Failed,
            swept: Swept::default(),
            checks: Check::ALL
                .into_iter()
                .map(|check| {
                    let outcome = if asked.checks.holds(check) {
                        Outcome::NotRun
                    } else {
                        Outcome::Skipped
                    };
                    CheckReport::of(check, outcome, None)
                })
                .collect(),
            tree: None,
            hooks: None,
            load_p99_ms: None,
            load_budget_ms: None,
            load_floor_p99_ms: None,
            restart: None,
            watched: Watched::default(),
            left: Vec::new(),
        }
    }

    /// The report of a selftest of `asked` in `env` that refused to start, with why: each check
    /// asked is not run and says why.
    pub fn refused(asked: &Asked, env: &Env, why: &str) -> Self {
        let mut report = Self::begun(asked, env);
        for check in &mut report.checks {
            if check.outcome == Outcome::NotRun {
                check.said = Some(cut(why));
            }
        }
        report.outcome = Outcome::Refused;
        report
    }

    /// Sets the outcome of the run from its checks, its watched places and what is left: passed
    /// where a check passed, setup passed unless it was skipped, no check failed, no watched entry
    /// changed and nothing is left. A run whose checks were all skipped or not run checked
    /// nothing, and fails, as does a run whose setup did not run: no other check stood on it.
    pub fn settle(&mut self) {
        if self.outcome == Outcome::Refused {
            return;
        }
        let failed = self
            .checks
            .iter()
            .any(|check| check.outcome == Outcome::Failed);
        let checked = self
            .checks
            .iter()
            .any(|check| check.outcome == Outcome::Passed);
        let set_up = self
            .checks
            .iter()
            .filter(|check| check.check == Check::Setup.name())
            .all(|check| matches!(check.outcome, Outcome::Passed | Outcome::Skipped));
        self.outcome = if failed
            || !checked
            || !set_up
            || !self.watched.changed.is_empty()
            || !self.left.is_empty()
        {
            Outcome::Failed
        } else {
            Outcome::Passed
        };
    }

    /// The report as one line of JSON, of at most [`LINE_MOST`] bytes.
    pub fn line(&self) -> String {
        serde_json::to_string(&self.bounded()).unwrap_or_default()
    }

    /// The report with each sentence cut to [`SAID_MOST`] characters and each list to
    /// [`LIST_MOST`] entries and one that counts the rest.
    pub fn bounded(&self) -> Self {
        let mut bounded = self.clone();
        for check in &mut bounded.checks {
            check.said = check.said.as_deref().map(cut);
        }
        bounded.checks.truncate(Check::ALL.len());
        bound_list(&mut bounded.watched.changed);
        bound_list(&mut bounded.left);
        bound_list(&mut bounded.swept.left);
        for word in [
            &mut bounded.version,
            &mut bounded.system,
            &mut bounded.arch,
            &mut bounded.identity,
            &mut bounded.stand,
        ] {
            *word = cut(word);
        }
        if let Some(hooks) = &mut bounded.hooks {
            hooks.point = cut(&hooks.point);
        }
        bounded
    }

    /// The report as a short table for a person, cut as [`Report::line`] is.
    pub fn table(&self) -> String {
        let bounded = self.bounded();
        let mut table = String::new();
        let _ = writeln!(
            table,
            "hive selftest {}: {} in {}, as {} on {} {} ({})",
            bounded.version,
            bounded.outcome.name(),
            seconds(bounded.took_ms),
            bounded.identity,
            bounded.system,
            bounded.arch,
            bounded.stand
        );
        let _ = writeln!(table);
        let _ = writeln!(table, "{:<8} {:<8} {:>8}  said", "check", "outcome", "took");
        for check in &bounded.checks {
            let _ = writeln!(
                table,
                "{:<8} {:<8} {:>8}  {}",
                check.check,
                check.outcome.name(),
                seconds(check.took_ms),
                check.said.as_deref().unwrap_or("")
            );
        }
        let _ = writeln!(table);
        if let Some(tree) = &self.tree {
            let _ = writeln!(
                table,
                "tree: {} run, {} agent, {} session, {} call",
                tree.runs, tree.agents, tree.sessions, tree.calls
            );
        }
        if let Some(hooks) = &bounded.hooks {
            let _ = writeln!(
                table,
                "hooks: {} of {} calls of {} ended; p50 {} ms, p95 {} ms, p99 {} ms, longest {} ms; an empty process p50 {} ms, p95 {} ms, p99 {} ms; Hive's share p99 {} ms, budget {} ms, {}; {} in the tree, {} delivered",
                hooks.ended,
                hooks.calls,
                hooks.point,
                hooks.p50_ms,
                hooks.p95_ms,
                hooks.p99_ms,
                hooks.max_ms,
                hooks.empty_p50_ms,
                hooks.empty_p95_ms,
                hooks.empty_p99_ms,
                hooks.share_p99_ms,
                hooks.budget_ms,
                if hooks.within { "kept" } else { "not kept" },
                hooks.in_tree,
                hooks.delivered
            );
            let _ = writeln!(
                table,
                "a start of hive: {} timed; p50 {} ms, p95 {} ms, {} ms above an empty process at p50",
                hooks.starts, hooks.start_p50_ms, hooks.start_p95_ms, hooks.start_share_p50_ms
            );
            let _ = writeln!(
                table,
                "hooks over http: {} of {} calls answered, {} delivered; p50 {} ms, p95 {} ms, p99 {} ms, budget {} ms, {}",
                hooks.http_ended,
                hooks.http_calls,
                hooks.http_delivered,
                hooks.http_p50_ms,
                hooks.http_p95_ms,
                hooks.http_p99_ms,
                hooks.budget_ms,
                if hooks.http_within {
                    "kept"
                } else {
                    "not kept"
                }
            );
        }
        if let (Some(p99), Some(budget)) = (self.load_p99_ms, self.load_budget_ms) {
            let _ = writeln!(
                table,
                "load: p99 {p99} ms; budget {budget} ms at p99, {}; floor {}",
                if p99 <= budget { "kept" } else { "not kept" },
                self.load_floor_p99_ms.map_or_else(
                    || "not measured".to_owned(),
                    |floor| format!("p99 {floor} ms")
                )
            );
        }
        if let Some(restart) = &self.restart {
            let _ = writeln!(
                table,
                "restart: {} calls while down, p99 {} ms; the port {}; {} in the tree",
                restart.down_calls,
                restart.down_p99_ms,
                if restart.port_kept {
                    "kept"
                } else {
                    "not kept"
                },
                restart.in_tree
            );
        }
        let _ = writeln!(
            table,
            "swept: {} removed, {} left, {} of a selftest that runs",
            self.swept.removed,
            self.swept.left.len(),
            self.swept.running
        );
        let _ = writeln!(
            table,
            "watched: {} entries before, {} after, {} changed",
            self.watched.before,
            self.watched.after,
            self.watched.changed.len()
        );
        for changed in &bounded.watched.changed {
            let _ = writeln!(table, "  changed: {changed}");
        }
        if self.left.is_empty() {
            let _ = writeln!(table, "left: nothing");
        } else {
            for left in &bounded.left {
                let _ = writeln!(table, "left: {left}");
            }
        }
        table
    }

    /// The exit code of the run: passed where the outcome is, and failed otherwise, also where the
    /// selftest was refused or left something behind, which the report says ([`Code`]). The
    /// outcome is the one of [`Report::settle`], which fails a run that left something.
    pub fn code(&self) -> Code {
        match self.outcome {
            Outcome::Passed => Code::Passed,
            _ => Code::Failed,
        }
    }
}

/// The name of a system, as Rust names it.
pub const fn system_name(system: System) -> &'static str {
    match system {
        System::Windows => "windows",
        System::MacOs => "macos",
        System::Linux => "linux",
    }
}

/// Milliseconds as seconds with one decimal, for the table.
fn seconds(millis: u64) -> String {
    format!("{}.{} s", millis / 1000, (millis % 1000) / 100)
}

/// A list cut to [`LIST_MOST`] entries, each cut to [`SAID_MOST`] characters, and one more that
/// counts the rest.
fn bound_list(list: &mut Vec<String>) {
    let more = list.len().saturating_sub(LIST_MOST);
    list.truncate(LIST_MOST);
    for entry in list.iter_mut() {
        *entry = cut(entry);
    }
    if more > 0 {
        list.push(format!("and {more} more"));
    }
}

/// A sentence cut to its first line and, in its middle, to [`SAID_MOST`] characters, with every character of
/// control made a space.
pub fn cut(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let plain: String = line
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let long = plain.chars().count();
    if long <= SAID_MOST {
        return plain;
    }
    let end = SAID_MOST - SAID_START - LEFT_OUT.len();
    let mut kept: String = plain.chars().take(SAID_START).collect();
    kept.push_str(LEFT_OUT);
    kept.extend(plain.chars().skip(long - end));
    kept
}

/// What a report replaces in what it says of a child: the paths of the prefix, of the selftest's own
/// program and of the user's home, in each spelling that an output gives them, and the names of the
/// user and of the node, the domain of a fully qualified name of the node on its own too, and each
/// domain of the user that Windows keeps, which may name an organisation: `USERDOMAIN`, as
/// `ZORBCORP\quux` does, that of a roaming profile in `USERDOMAIN_ROAMINGPROFILE`, and the DNS
/// domain in `USERDNSDOMAIN`, as `corp.zorbcorp.example`.
///
/// The domain is replaced whole as `<domain>`, and so is each of its labels where an output says it
/// alone, such as the name of an organisation in `node.zorbcorp.example`. A label of
/// [`COMMON_LABELS`] is not replaced, and neither is a domain that is one such label: a top-level
/// label, a word that names no one, such as `local` or `home`, and the words between `<` and `>`
/// that the report writes itself. Each is a word of many sentences and names no node, and replacing
/// it would make the report unreadable.
///
/// A name of fewer than [`NAME_LEAST`] characters is not replaced: it is part of many words, and
/// replacing it would make every sentence unreadable. A report of a user or a node so named may say
/// that name; the names of the nodes of the landscape are longer.
///
/// A variable that it reads whose value is not UTF-8 cannot be found in an output, and so cannot be
/// replaced: [`Plain::unread`] says it, and the selftest refuses to run with it.
#[derive(Clone, Debug, Default)]
pub struct Plain {
    /// Each path as an output may spell it, the longest first, with what replaces it.
    paths: Vec<(String, &'static str)>,
    /// Each name of the user and of the node, with what replaces it.
    names: Vec<(String, &'static str)>,
    /// The variables that it reads whose value is not UTF-8, by their names.
    unread: Vec<String>,
}

/// The least characters of a name that a report replaces: a shorter one is part of many words.
pub const NAME_LEAST: usize = 3;

/// The labels of a domain that a report does not replace alone: the common top-level labels, the
/// words that a domain of a home or an office is given and that name no one, and the words that the
/// report writes between `<` and `>`. Compared without case.
pub const COMMON_LABELS: &[&str] = &[
    "app",
    "arpa",
    "biz",
    "cloud",
    "com",
    "corp",
    "dev",
    "domain",
    "edu",
    "example",
    "gov",
    "home",
    "info",
    "int",
    "internal",
    "intranet",
    "invalid",
    "lan",
    "local",
    "localdomain",
    "localhost",
    "mil",
    "net",
    "node",
    "office",
    "online",
    "org",
    "prefix",
    "private",
    "program",
    "site",
    "test",
    "user",
    "work",
];

/// Whether `label` is one of [`COMMON_LABELS`].
fn common(label: &str) -> bool {
    COMMON_LABELS
        .iter()
        .any(|common| common.eq_ignore_ascii_case(label))
}

/// What a report replaces of `domain`: the domain whole, and each of its labels, but for a common
/// one.
fn of_domain(domain: &str) -> Vec<String> {
    let domain = domain.trim().trim_end_matches('.');
    std::iter::once(domain)
        .chain(domain.split('.'))
        .filter(|part| !common(part))
        .map(str::to_owned)
        .collect()
}

/// The variables whose values [`Plain`] replaces: the homes, the names of the user, the domains
/// of the user on Windows, and the names of the node that [`super::names::nodes`] reads.
const READ_VARS: &[&str] = &[
    "USERPROFILE",
    "HOME",
    "USER",
    "USERNAME",
    "LOGNAME",
    "USERDOMAIN",
    "USERDOMAIN_ROAMINGPROFILE",
    "USERDNSDOMAIN",
    "COMPUTERNAME",
    "HOSTNAME",
];

impl Plain {
    /// What replaces the paths and the names of `env`, with the prefix `prefix` where there is one.
    pub fn of(env: &Env, prefix: Option<&Path>) -> Self {
        let var = |name: &str| -> Option<String> {
            env.vars
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .and_then(|(_, value)| value.to_str())
                .map(str::to_owned)
                .filter(|value| !value.trim().is_empty())
        };
        let mut paths = Vec::new();
        let mut spell = |path: &str, with: &'static str| {
            let path = path.trim_end_matches(['/', '\\']);
            if path.is_empty() {
                return;
            }
            for spelling in [
                path.to_owned(),
                path.replace('\\', "/"),
                path.replace('\\', r"\\"),
                path.replace('/', "\\"),
            ] {
                if !paths.iter().any(|(known, _)| *known == spelling) {
                    paths.push((spelling, with));
                }
            }
        };
        if let Some(prefix) = prefix {
            spell(&prefix.to_string_lossy(), "<prefix>");
        }
        // `hive setup` names the binary that it installs, which may lie outside the home.
        if env.program.is_absolute() {
            spell(&env.program.to_string_lossy(), "<program>");
        }
        for home in ["USERPROFILE", "HOME"] {
            if let Some(home) = var(home) {
                spell(&home, "<home>");
            }
        }
        for short in &env.short_homes {
            spell(short, "<home>");
        }
        paths.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        let mut names: Vec<(String, &'static str)> = Vec::new();
        let mut name = |name: String, with: &'static str| {
            let name = name.trim().trim_end_matches('.').to_owned();
            if name.chars().count() >= NAME_LEAST
                && !names
                    .iter()
                    .any(|(known, _)| known.eq_ignore_ascii_case(&name))
            {
                names.push((name, with));
            }
        };
        for user in ["USER", "USERNAME", "LOGNAME"] {
            if let Some(user) = var(user) {
                name(user, "<user>");
            }
        }
        let homes = ["USERPROFILE", "HOME"]
            .into_iter()
            .filter_map(var)
            .chain(env.short_homes.iter().cloned());
        for home in homes {
            if let Some(last) = home
                .split(['/', '\\'])
                .rfind(|part| !part.is_empty())
                .map(str::to_owned)
            {
                name(last, "<user>");
            }
        }
        for node in &env.nodes {
            let node = node.trim();
            if let Some((first, domain)) = node.split_once('.') {
                name(first.to_owned(), "<node>");
                for part in of_domain(domain) {
                    name(part, "<domain>");
                }
            }
            name(node.to_owned(), "<node>");
        }
        // On a node that is in no domain, Windows gives the name of the node here, which is
        // already replaced as such above.
        for domain in ["USERDOMAIN", "USERDOMAIN_ROAMINGPROFILE", "USERDNSDOMAIN"] {
            for part in var(domain).iter().flat_map(|domain| of_domain(domain)) {
                name(part, "<domain>");
            }
        }
        names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        let unread = READ_VARS
            .iter()
            .filter_map(|wanted| {
                env.vars
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(wanted))
            })
            .filter(|(_, value)| value.to_str().is_none())
            .map(|(key, _)| key.clone())
            .collect();
        Self {
            paths,
            names,
            unread,
        }
    }

    /// The names of the variables that it reads whose value is not UTF-8, which it cannot replace.
    pub fn unread(&self) -> &[String] {
        &self.unread
    }

    /// `text` with every path and name replaced, cut to its first line and to [`SAID_MOST`]
    /// characters.
    pub fn said(&self, text: &str) -> String {
        let line = text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("");
        let mut said = line.to_owned();
        for (path, with) in &self.paths {
            said = replace_ignoring_case(&said, path, with, false);
        }
        for (name, with) in &self.names {
            said = replace_ignoring_case(&said, name, with, true);
        }
        cut(&said)
    }
}

/// `text` with each `needle` replaced by `with`, compared without case of the letters of ASCII.
/// Where `whole` is set, a needle is replaced only where no letter or digit stands next to it.
fn replace_ignoring_case(text: &str, needle: &str, with: &str, whole: bool) -> String {
    if needle.is_empty() {
        return text.to_owned();
    }
    let lower = text.to_ascii_lowercase();
    let needle = needle.to_ascii_lowercase();
    let joins = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    let mut at = 0;
    while let Some(found) = lower.get(at..).and_then(|rest| rest.find(&needle)) {
        let start = at + found;
        let end = start + needle.len();
        let before = text.get(..start).and_then(|head| head.chars().next_back());
        let after = text.get(end..).and_then(|tail| tail.chars().next());
        if whole && (joins(before) || joins(after)) {
            at = start + needle.chars().next().map_or(1, char::len_utf8);
            continue;
        }
        out.push_str(text.get(from..start).unwrap_or(""));
        out.push_str(with);
        from = end;
        at = end;
    }
    out.push_str(text.get(from..).unwrap_or(""));
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::time::Duration;

    use super::super::check::Checks;
    use super::super::identity::Identity;
    use super::*;

    fn env(vars: &[(&str, &str)], system: System) -> Env {
        Env {
            program: PathBuf::from("hive"),
            system,
            vars: vars
                .iter()
                .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
                .collect::<BTreeMap<_, _>>(),
            identity: Some(Identity::User),
            elevated: false,
            nodes: Vec::new(),
            short_homes: Vec::new(),
        }
    }

    fn asked() -> Asked {
        Asked {
            json: true,
            checks: Checks::DEFAULT,
            within: Duration::from_secs(240),
            root: None,
        }
    }

    /// The longest numbers that a run of `hooks` on `point` can give, neither form within its budget.
    fn longest_hooks(point: &str) -> Hooks {
        Hooks {
            point: point.to_owned(),
            calls: 100,
            ended: 100,
            p50_ms: u64::MAX,
            p90_ms: u64::MAX,
            p99_ms: u64::MAX,
            max_ms: u64::MAX,
            p95_ms: u64::MAX,
            empty_p50_ms: u64::MAX,
            empty_p95_ms: u64::MAX,
            empty_p99_ms: u64::MAX,
            starts: u32::MAX,
            start_p50_ms: u64::MAX,
            start_p95_ms: u64::MAX,
            start_share_p50_ms: u64::MAX,
            http_calls: u32::MAX,
            http_ended: u32::MAX,
            http_p50_ms: u64::MAX,
            http_p95_ms: u64::MAX,
            http_p99_ms: u64::MAX,
            http_within: false,
            share_p99_ms: u64::MAX,
            budget_ms: 50,
            within: false,
            in_tree: 100,
            delivered: u32::MAX,
            http_delivered: u32::MAX,
            by_the_start: false,
        }
    }

    /// The table says of each form by itself whether it kept its budget.
    #[test]
    fn the_table_says_of_each_form_of_a_hook_whether_it_kept_its_budget() {
        for (within, http_within) in [(true, false), (false, true)] {
            let mut report = Report::begun(&asked(), &env(&[], System::Linux));
            report.hooks = Some(Hooks {
                within,
                http_within,
                ..longest_hooks("PostToolUse")
            });
            let table = report.table();
            let line = |begin: &str| {
                table
                    .lines()
                    .find(|line| line.starts_with(begin))
                    .unwrap_or_else(|| panic!("no line of {begin}: {table}"))
            };
            assert_eq!(
                line("hooks: ").contains("budget 50 ms, kept; "),
                within,
                "{table}"
            );
            assert_eq!(
                line("hooks: ").contains("budget 50 ms, not kept; "),
                !within,
                "{table}"
            );
            let says = if http_within { "kept" } else { "not kept" };
            assert!(
                line("hooks over http: ").ends_with(&format!("budget 50 ms, {says}")),
                "{table}"
            );
        }
    }

    #[test]
    fn the_report_line_stays_under_64_kib() {
        // The longest sentence a run can give: characters of four bytes and quotes, which JSON
        // escapes, on lines of their own.
        let long: String = "\u{1F41D}\"\\\u{7}".repeat(5_000) + "\nsecond line";
        let mut report = Report::begun(&asked(), &env(&[], System::Linux));
        for check in &mut report.checks {
            check.outcome = Outcome::Failed;
            check.said = Some(long.clone());
        }
        report.checks.extend(report.checks.clone());
        report.watched.changed = vec![long.clone(); 10_000];
        report.left = vec![long.clone(); 10_000];
        report.swept.left = vec![long.clone(); 10_000];
        // A word of one line longer than a line may be, which only the cut keeps under it.
        report.version = "\u{1F41D}".repeat(LINE_MOST / 2);
        report.identity = long.clone();
        report.hooks = Some(longest_hooks(&long));
        report.tree = Some(Tree {
            runs: u32::MAX,
            agents: u32::MAX,
            sessions: u32::MAX,
            calls: u32::MAX,
        });
        report.load_p99_ms = Some(u64::MAX);
        report.load_budget_ms = Some(u64::MAX);
        report.load_floor_p99_ms = Some(u64::MAX);
        report.restart = Some(Restart {
            down_calls: u32::MAX,
            down_p99_ms: u64::MAX,
            port_kept: false,
            in_tree: u32::MAX,
        });
        let line = report.line();
        assert!(
            line.len() < LINE_MOST,
            "the line of the longest report is {} bytes, under {LINE_MOST}",
            line.len()
        );
        assert!(!line.contains('\n'), "the report is one line");
        let read: Report = serde_json::from_str(&line).expect("the line reads back");
        assert_eq!(read.checks.len(), Check::ALL.len(), "each check once");
        assert_eq!(
            read.left.len(),
            LIST_MOST + 1,
            "a long list ends with a count"
        );
        assert_eq!(read.left.last().map(String::as_str), Some("and 9984 more"));
        assert!(
            read.checks
                .iter()
                .all(
                    |check| check
                        .said
                        .as_ref()
                        .is_some_and(|said| said.chars().count() <= SAID_MOST
                            && !said.contains("second line"))
                ),
            "a sentence is its first line, of at most {SAID_MOST} characters"
        );
        let table = report.table();
        assert!(
            table.lines().all(|line| line.len() < LINE_MOST),
            "the table is cut alike, its first line too"
        );
        assert!(
            !table.contains("second line"),
            "the table says only the first line of each sentence"
        );
    }

    #[test]
    fn the_percentiles_of_a_hundred_calls() {
        // A hundred times out of order: 1 to 100 ms.
        let times: Vec<u64> = (0..100).map(|i| (i * 37) % 100 + 1).collect();
        assert_eq!(
            Percentiles::of(&times),
            Percentiles {
                p50: 50,
                p90: 90,
                p95: 95,
                p99: 99,
                max: 100
            },
            "of a hundred calls the 99th percentile is the second longest"
        );
        let one_slow: Vec<u64> = (0..100).map(|i| if i == 42 { 900 } else { 4 }).collect();
        let spread = Percentiles::of(&one_slow);
        assert_eq!(
            (spread.p99, spread.max),
            (4, 900),
            "one slow call of a hundred is the longest and not the 99th percentile"
        );
        let two_slow: Vec<u64> = (0..100).map(|i| if i < 2 { 900 } else { 4 }).collect();
        assert_eq!(
            Percentiles::of(&two_slow).p99,
            900,
            "two slow calls of a hundred are the 99th percentile"
        );
        assert_eq!(Percentiles::of(&[]), Percentiles::default());
        assert_eq!(
            Percentiles::of(&[7]),
            Percentiles {
                p50: 7,
                p90: 7,
                p95: 7,
                p99: 7,
                max: 7
            }
        );
        let ten: Vec<u64> = (1..=10).collect();
        assert_eq!(
            Percentiles::of(&ten),
            Percentiles {
                p50: 5,
                p90: 9,
                p95: 10,
                p99: 10,
                max: 10
            },
            "of the ten calls of restart the 99th percentile is the longest"
        );
    }

    #[test]
    fn what_a_child_said_holds_no_path_and_no_name() {
        let mut windows = env(
            &[
                ("USERPROFILE", r"C:\Users\zorblax"),
                ("USERNAME", "zorblax"),
            ],
            System::Windows,
        );
        windows.nodes = vec!["BOX-OF-QUUX".to_owned()];
        let prefix =
            PathBuf::from(r"C:\Users\zorblax\AppData\Local\hive-selftest\run-0a1b2c3d4e5f");
        let plain = Plain::of(&windows, Some(&prefix));
        assert_eq!(
            plain.said(
                r"error: C:\Users\zorblax\AppData\Local\hive-selftest\run-0a1b2c3d4e5f\home\hive.db is held by zorblax on box-of-quux"
            ),
            r"error: <prefix>\home\hive.db is held by <user> on <node>"
        );
        assert_eq!(
            plain.said(r#"{"cwd":"C:\\Users\\zorblax\\work","to":"c:/users/ZORBLAX/x"}"#),
            r#"{"cwd":"<home>\\work","to":"<home>/x"}"#,
            "a path is replaced in each spelling and case that an output gives it"
        );
        assert_eq!(
            plain.said("zorblaxes and box-of-quux.example.test\nC:\\Users\\zorblax"),
            "zorblaxes and <node>.example.test",
            "a name is replaced where it stands alone, and only the first line is said"
        );
        let linux = env(&[("HOME", "/home/quux"), ("USER", "quux")], System::Linux);
        let plain = Plain::of(
            &linux,
            Some(Path::new("/home/quux/.cache/hive-selftest/run-1")),
        );
        assert_eq!(
            plain.said("cannot open /home/quux/.cache/hive-selftest/run-1/home/x and /home/quux/y"),
            "cannot open <prefix>/home/x and <home>/y"
        );
        assert_eq!(
            plain.said("held on home and on /home/x"),
            "held on home and on /home/x",
            "a word of a path is no name of the node, whatever the node is called"
        );
    }

    /// The names of the node come from [`Env::nodes`] on every system, and from no variable or
    /// file that `Plain` reads itself: macOS sets neither `COMPUTERNAME` nor `HOSTNAME`.
    #[test]
    fn the_name_of_the_node_is_replaced_on_macos_and_linux() {
        for (system, home, node, said, plain_said) in [
            (
                System::MacOs,
                "/Users/quux",
                "quux-mac.example.test",
                "bound on quux-mac.example.test:7000 by quux-mac of example.test",
                "bound on <node>:7000 by <node> of <domain>",
            ),
            (
                System::Linux,
                "/home/quux",
                "quuxbox",
                "bound on quuxbox:7000 by quuxbox.local",
                "bound on <node>:7000 by <node>.local",
            ),
        ] {
            let mut env = env(&[("HOME", home), ("USER", "quux")], system);
            env.nodes = vec![node.to_owned()];
            assert_eq!(
                Plain::of(&env, None).said(said),
                plain_said,
                "{system:?}: the name of the node, its first part and its domain are replaced"
            );
        }
    }

    #[test]
    fn a_long_sentence_keeps_its_start_and_its_end() {
        let text = format!(
            "hive setup ended with 1: hive setup: stopped: {}: the file holds no JSON",
            "a/path/".repeat(60)
        );
        let kept = cut(&text);
        assert_eq!(kept.chars().count(), SAID_MOST);
        assert!(kept.starts_with("hive setup ended with 1: hive setup: stopped: a/path/"));
        assert!(kept.ends_with("a/path/: the file holds no JSON"), "{kept}");
        assert_eq!(kept.matches(LEFT_OUT).count(), 1);
        assert_eq!(cut(&kept), kept, "a sentence that was cut stays as it is");
        let whole = "\u{e9}".repeat(SAID_MOST);
        assert_eq!(cut(&whole), whole);
        assert_eq!(cut(&format!("{whole}\u{e9}")).chars().count(), SAID_MOST);
    }

    #[test]
    fn the_path_of_the_program_is_replaced_where_it_lies_outside_the_home() {
        let mut env = env(&[("HOME", "/home/quux")], System::Linux);
        let program = std::env::temp_dir().join("zorb deploy").join("hive");
        env.program = program.clone();
        assert_eq!(
            Plain::of(&env, None).said(&format!("write the bytes of {} here", program.display())),
            "write the bytes of <program> here"
        );
    }

    /// A label of the domain is replaced where an output says it alone, as the name of an
    /// organisation may be, and a common label is not: a domain `home` leaves the word and the
    /// `<home>` of the report as they are.
    #[test]
    fn a_label_of_the_domain_is_replaced_alone_unless_it_is_common() {
        let mut env = env(&[("HOME", "/home/quux"), ("USER", "quux")], System::Linux);
        env.nodes = vec!["quuxbox.dept.ZorbCorp.lan".to_owned()];
        assert_eq!(
            Plain::of(&env, None).said(
                "zorbcorp and Dept build on lan at home; quuxbox.dept.zorbcorp.lan and zorbcorp.lan"
            ),
            "<domain> and <domain> build on lan at home; <node> and <domain>.lan",
            "each label but the common one, and the fully qualified name and domain whole"
        );
        env.nodes = vec!["quuxbox.home".to_owned()];
        assert_eq!(
            Plain::of(&env, None).said("held on /home/quux/x at home by quuxbox.home"),
            "held on <home>/x at home by <node>",
            "a domain that is a common word is not replaced"
        );
    }

    /// A common label is not replaced in any case of its letters, in the domain of the node and as
    /// the domain of the user alike.
    #[test]
    fn a_common_label_in_mixed_case_is_not_replaced() {
        let mut env = env(
            &[
                ("USERPROFILE", r"C:\Users\quux"),
                ("USERNAME", "quux"),
                ("USERDOMAIN", "Corp"),
            ],
            System::Windows,
        );
        env.nodes = vec!["quuxbox.ZorbCorp.Lan".to_owned()];
        assert_eq!(
            Plain::of(&env, None).said("Corp and LAN and Home; zorbcorp on Corp\\quux"),
            "Corp and LAN and Home; <domain> on Corp\\<user>",
            "a common label stays in any case, and the label that names no one is replaced"
        );
    }

    /// The domain of the user that Windows keeps in `USERDOMAIN` is replaced where it names an
    /// organisation, and is the name of the node where the node is in no domain.
    #[test]
    fn the_domain_of_the_user_on_windows_is_replaced() {
        let mut env = env(
            &[
                ("USERPROFILE", r"C:\Users\quux"),
                ("USERNAME", "quux"),
                ("USERDOMAIN", "ZORBCORP"),
            ],
            System::Windows,
        );
        env.nodes = vec!["QUUXPC".to_owned()];
        assert_eq!(
            Plain::of(&env, None).said(r"refused to ZorbCorp\quux on quuxpc"),
            r"refused to <domain>\<user> on <node>",
            "the domain of the user is replaced in any case"
        );
        env.vars
            .insert("USERDOMAIN".to_owned(), OsString::from("QUUXPC"));
        assert_eq!(
            Plain::of(&env, None).said(r"refused to QUUXPC\quux"),
            r"refused to <node>\<user>",
            "a domain that is the name of the node is replaced as the node"
        );
        env.vars.insert(
            "USERDOMAIN_ROAMINGPROFILE".to_owned(),
            OsString::from("VANTORCORP"),
        );
        env.vars.insert(
            "USERDNSDOMAIN".to_owned(),
            OsString::from("CORP.QUILLCORP.EXAMPLE"),
        );
        assert_eq!(
            Plain::of(&env, None).said(r"refused to VantorCorp\quux on quuxpc"),
            r"refused to <domain>\<user> on <node>",
            "the domain of a roaming profile is replaced in any case"
        );
        assert_eq!(
            Plain::of(&env, None).said("corp.quillcorp.example of quillcorp, a corp in an example"),
            "<domain> of <domain>, a corp in an example",
            "the DNS domain is replaced whole and by each label but a common one"
        );
    }

    /// The publishing step of the node runner passes over the same labels of a domain as the
    /// report, which neither can take from the other.
    #[test]
    fn the_common_labels_are_those_of_the_publishing_step() {
        assert_eq!(COMMON_LABELS, hive_testkit::nodes::publish::COMMON_LABELS);
    }

    /// A variable whose value is not UTF-8 cannot be found in an output: `Plain` says it by its
    /// name, and says no other.
    #[test]
    fn a_variable_that_is_not_utf_8_is_said() {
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
        let mut env = env(&[("HOME", "/home/quux"), ("USER", "quux")], System::Linux);
        assert!(Plain::of(&env, None).unread().is_empty());
        env.vars.insert("ComputerName".to_owned(), broken.clone());
        env.vars.insert("LOGNAME".to_owned(), broken.clone());
        env.vars.insert("SOMETHING_ELSE".to_owned(), broken);
        let plain = Plain::of(&env, None);
        assert_eq!(plain.unread(), ["LOGNAME", "ComputerName"]);
    }

    /// A Windows output may spell the home in the short form that the system gives it, and that
    /// is replaced as the home, and its last part as the name of the user.
    #[test]
    fn the_short_form_of_a_windows_home_is_replaced() {
        let mut windows = env(
            &[
                ("USERPROFILE", r"C:\Users\zorblax quux"),
                ("USERNAME", "zorblax quux"),
            ],
            System::Windows,
        );
        windows.short_homes = vec![r"C:\Users\ZORBLA~1".to_owned()];
        let plain = Plain::of(&windows, None);
        assert_eq!(
            plain.said(
                r"temp C:\Users\ZORBLA~1\AppData\Local\Temp and c:/users/zorbla~1/x, as ZORBLA~1"
            ),
            r"temp <home>\AppData\Local\Temp and <home>/x, as <user>"
        );
    }

    #[test]
    fn the_code_is_passed_or_failed_and_the_report_says_refused_and_left() {
        let env = env(&[], System::Linux);
        let mut report = Report::begun(&asked(), &env);
        report.settle();
        assert_eq!(
            (report.outcome, report.code()),
            (Outcome::Failed, Code::Failed),
            "a run whose checks were all not run or skipped checked nothing"
        );
        let ran = |report: &mut Report| {
            for check in &mut report.checks {
                if check.outcome == Outcome::NotRun {
                    check.outcome = Outcome::Passed;
                }
            }
        };
        ran(&mut report);
        report.settle();
        assert_eq!(
            (report.outcome, report.code()),
            (Outcome::Passed, Code::Passed)
        );
        report.checks[Check::Setup as usize].outcome = Outcome::NotRun;
        report.settle();
        assert_eq!(
            (report.outcome, report.code()),
            (Outcome::Failed, Code::Failed),
            "a run whose setup did not run fails, whatever else passed"
        );
        let mut skipped = Report::begun(&asked(), &env);
        for check in &mut skipped.checks {
            check.outcome = Outcome::Skipped;
        }
        skipped.settle();
        assert_eq!(
            (skipped.outcome, skipped.code()),
            (Outcome::Failed, Code::Failed),
            "a run whose checks were all skipped, setup too, checked nothing"
        );
        report.checks[Check::Setup as usize].outcome = Outcome::Passed;
        report.checks[2].outcome = Outcome::Failed;
        report.settle();
        assert_eq!(
            (report.outcome, report.code()),
            (Outcome::Failed, Code::Failed)
        );
        let mut left = Report::begun(&asked(), &env);
        ran(&mut left);
        left.left.push("prefix".to_owned());
        left.settle();
        assert_eq!(
            (left.outcome, left.code()),
            (Outcome::Failed, Code::Failed),
            "a run that left something fails, and its report names what"
        );
        let mut changed = Report::begun(&asked(), &env);
        ran(&mut changed);
        changed
            .watched
            .changed
            .push("added: hive-daemon-entry".to_owned());
        changed.settle();
        assert_eq!(
            (changed.outcome, changed.code()),
            (Outcome::Failed, Code::Failed),
            "a run that changed a watched place fails"
        );
        let refused = Report::refused(&asked(), &env, "it runs as the superuser");
        assert_eq!(
            (refused.outcome, refused.code()),
            (Outcome::Refused, Code::Failed),
            "a refused run exits 1, and its report says refused"
        );
        assert!(refused.line().contains(r#""outcome":"refused""#));
        assert!(
            refused
                .checks
                .iter()
                .filter(|check| check.check != "logon" && check.check != "load")
                .all(|check| check.outcome == Outcome::NotRun
                    && check.said.as_deref() == Some("it runs as the superuser")),
            "every check asked says why it did not run"
        );
        assert_eq!(
            (refused.checks[4].outcome, refused.checks[6].outcome),
            (Outcome::Skipped, Outcome::Skipped),
            "load and logon were not asked"
        );
    }
}
