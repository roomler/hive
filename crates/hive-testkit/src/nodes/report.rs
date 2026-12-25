//! The report of `hive selftest` as the runner reads it: the parts that the table and the cells
//! need, from every form that the runner knows, and the whole object kept as it came.
//!
//! The kit is never built into the binary and the binary is never a dependency of the kit, so this
//! is a reader of its own of the one JSON line that `hive selftest --json` prints. Its key
//! `selftest` is the form, which only grows: a key is added, never changed or taken away. The
//! runner reads every form of [`FORMS`] and refuses another, and a report that it does not read is
//! a failure of the node's step, by its reason.
//!
//! ```json
//! {"selftest":1,"version":"0.1.0","identity":"user","outcome":"passed",
//!  "checks":[{"check":"setup","outcome":"passed","took_ms":3120,"said":null}, ...],
//!  "hooks":{"p99_ms":41,"share_p99_ms":12,"budget_ms":50, ...},"left":[], ...}
//! ```

use serde_json::Value;

/// The forms of the report that this reader knows.
pub const FORMS: &[u64] = &[1];

/// How a check, or the whole run, came out, as the report says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// `passed`
    Passed,
    /// `failed`
    Failed,
    /// `skipped`: not asked.
    Skipped,
    /// `not_run`: asked, and did not run.
    NotRun,
    /// `refused`: the selftest refused to start.
    Refused,
}

impl Outcome {
    /// The outcome of its name in the report.
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "passed" => Outcome::Passed,
            "failed" => Outcome::Failed,
            "skipped" => Outcome::Skipped,
            "not_run" => Outcome::NotRun,
            "refused" => Outcome::Refused,
            _ => return None,
        })
    }

    /// Its name, as the report and the table write it.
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

/// One check of a report.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CheckRead {
    /// Its name.
    pub check: String,
    /// How it came out.
    pub outcome: Outcome,
    /// What it took.
    pub took_ms: u64,
    /// Why it failed or did not run.
    pub said: Option<String>,
}

/// The times of one kind of call or start, in milliseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Times {
    /// The 50th percentile.
    pub p50: u64,
    /// The 95th percentile.
    pub p95: u64,
}

/// What `hooks` timed, one beside the other. A report of a build from before the check timed both
/// forms of a hook holds none of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HooksRead {
    /// The calls made of the form `command`.
    pub calls: u64,
    /// The hook of the form `command`.
    pub command: Times,
    /// The empty process of the system.
    pub empty: Times,
    /// The start of the program with `--version`.
    pub start: Times,
    /// The hook of the form `http`.
    pub http: Times,
    /// The price of a start: that start less the empty process, at the 50th percentile.
    pub start_share_p50_ms: u64,
    /// Whether the check failed by the start of the program, as the selftest judges it. A report
    /// that does not say it does not name the start.
    pub by_the_start: bool,
}

impl HooksRead {
    /// The times in the object `hooks` of a report, where it holds all of them.
    fn of(hooks: &Value) -> Option<Self> {
        let number = |key: &str| hooks.get(key)?.as_u64();
        let times = |p50: &str, p95: &str| {
            Some(Times {
                p50: number(p50)?,
                p95: number(p95)?,
            })
        };
        Some(HooksRead {
            calls: number("calls")?,
            command: times("p50_ms", "p95_ms")?,
            empty: times("empty_p50_ms", "empty_p95_ms")?,
            start: times("start_p50_ms", "start_p95_ms")?,
            http: times("http_p50_ms", "http_p95_ms")?,
            start_share_p50_ms: number("start_share_p50_ms")?,
            by_the_start: hooks.get("by_the_start").and_then(Value::as_bool) == Some(true),
        })
    }
}

/// A report, read.
#[derive(Clone, PartialEq, Debug)]
pub struct ReportRead {
    /// Its form.
    pub form: u64,
    /// The version of the binary.
    pub version: String,
    /// The kind of user it ran as.
    pub identity: String,
    /// How the run came out.
    pub outcome: Outcome,
    /// Its checks, in its order.
    pub checks: Vec<CheckRead>,
    /// The 99th percentile of the hundred calls of a hook, where `hooks` ran.
    pub hook_p99_ms: Option<u64>,
    /// Hive's share of such a call at the 99th percentile, which the budget holds, where `hooks` ran.
    pub hook_share_p99_ms: Option<u64>,
    /// The budget of a hook, where `hooks` ran.
    pub hook_budget_ms: Option<u64>,
    /// What `hooks` timed, where it ran and the report holds it.
    pub hooks: Option<HooksRead>,
    /// What it left behind, by place relative to its prefix: nothing where it cleaned up.
    pub left: Vec<String>,
    /// The whole object, as it came.
    pub whole: Value,
}

impl ReportRead {
    /// Reads the output of the step of the selftest: the last line that is a JSON object. A shell
    /// of a node may print lines of its own before it.
    pub fn read(output: &str) -> Result<Self, String> {
        let line = output
            .lines()
            .map(str::trim)
            .rfind(|line| line.starts_with('{'))
            .ok_or("the selftest printed no report")?;
        let whole: Value = serde_json::from_str(line)
            .map_err(|error| format!("the report of the selftest is no JSON: {error}"))?;
        let form = whole
            .get("selftest")
            .and_then(Value::as_u64)
            .ok_or("the report of the selftest has no form")?;
        if !FORMS.contains(&form) {
            return Err(format!(
                "the report of the selftest is of the form {form}, which the runner does not read"
            ));
        }
        let text = |key: &str| -> Result<String, String> {
            whole
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("the report of the selftest has no `{key}`"))
        };
        let outcome_of = |value: Option<&Value>, whose: &str| -> Result<Outcome, String> {
            value
                .and_then(Value::as_str)
                .and_then(Outcome::of)
                .ok_or_else(|| format!("the report of the selftest has no outcome of {whose}"))
        };
        let checks = whole
            .get("checks")
            .and_then(Value::as_array)
            .ok_or("the report of the selftest has no `checks`")?
            .iter()
            .map(|check| {
                let name = check
                    .get("check")
                    .and_then(Value::as_str)
                    .ok_or("a check of the report has no name")?;
                Ok(CheckRead {
                    check: name.to_owned(),
                    outcome: outcome_of(check.get("outcome"), &format!("the check `{name}`"))?,
                    took_ms: check.get("took_ms").and_then(Value::as_u64).unwrap_or(0),
                    said: check.get("said").and_then(Value::as_str).map(str::to_owned),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let hooks = whole.get("hooks").filter(|hooks| hooks.is_object());
        let left = whole
            .get("left")
            .and_then(Value::as_array)
            .ok_or("the report of the selftest has no `left`")?
            .iter()
            .map(|place| place.as_str().unwrap_or_default().to_owned())
            .collect();
        Ok(ReportRead {
            form,
            version: text("version")?,
            identity: text("identity")?,
            outcome: outcome_of(whole.get("outcome"), "the run")?,
            checks,
            hook_p99_ms: hooks.and_then(|hooks| hooks.get("p99_ms")?.as_u64()),
            hook_share_p99_ms: hooks.and_then(|hooks| hooks.get("share_p99_ms")?.as_u64()),
            hook_budget_ms: hooks.and_then(|hooks| hooks.get("budget_ms")?.as_u64()),
            hooks: hooks.and_then(HooksRead::of),
            left,
            whole,
        })
    }

    /// The outcome of a check, or `None` where the report has no such check.
    pub fn outcome_of(&self, check: &str) -> Option<Outcome> {
        self.checks
            .iter()
            .find(|read| read.check == check)
            .map(|read| read.outcome)
    }
}
