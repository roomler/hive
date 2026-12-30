//! The report of the doctor, and its two forms: the text for the person and the JSON of
//! [`FORMAT`] for a program.
//!
//! ```json
//! {"doctor":1,"hive":"0.1.0","system":"linux","green":true,
//!  "checks":[{"id":"binary","state":"pass","says":"..."},
//!            {"id":"harness.claude-code.version","state":"pass","says":"..."},
//!            {"id":"long_paths","state":"skip","says":"not Windows"},
//!            {"id":"proxy","state":"warn","says":"...","advice":"..."}]}
//! ```
//!
//! The JSON only grows: a later build adds a check or a field, and never takes one back or
//! changes what one means. A reader takes a check whose `id` it does not know as it takes any
//! other, and a field that it does not know it passes over. The checks of a harness have ids that
//! start with `harness.` and the name of the harness, as `harness.claude-code.hooks`, which the
//! selftest of block B25 reads. `says` and `advice` are text for a person and name folders of
//! the machine, so a program that sends a report off the machine scrubs them first.
//!
//! The JSON is printed on one line, and the golden file `report.golden.json` beside this module
//! holds its form.

use std::fmt;

use hive_core::place::System;
use serde::{Deserialize, Serialize};

use crate::cli::out::text::printable;

/// The version of the JSON of the report.
pub const FORMAT: u32 = 1;

/// A check of the doctor, by its name in the JSON.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Id {
    /// The installed binary is this program, it is first on the path as `hive`, and nothing of an
    /// upgrade is left beside it.
    Binary,
    /// The binary bears no mark of a download that stops it or slows it: `com.apple.quarantine`
    /// on macOS, `Zone.Identifier` on Windows.
    Marks,
    /// The home is the user's own, no other user may write it, and it lies on a local disk.
    Home,
    /// The database is a store of Hive of a schema that this build knows, and passes the quick
    /// check where the daemon holds it open.
    Database,
    /// The folder of the bodies lists, and each entry in it reads.
    Bodies,
    /// No hook lies aside in the spool that the daemon could not read.
    Spool,
    /// The vault gives the values by which Hive masks what it stores.
    Vault,
    /// The daemon of the home answers with the proof of its nonce, and is of this build.
    Daemon,
    /// The start at logon names this program and this home; on Linux the user's manager outlives
    /// the session.
    Logon,
    /// The daemon serves the web UI.
    Web,
    /// The harness is installed, and its version is one that Hive was tested against.
    #[serde(rename = "harness.claude-code.version")]
    Harness,
    /// Each profile holds Hive's hooks and status line, naming this program, and nothing turns
    /// them off.
    #[serde(rename = "harness.claude-code.hooks")]
    Hooks,
    /// A hook goes from the harness's command to the daemon and back within the harness's bound.
    #[serde(rename = "harness.claude-code.roundtrip")]
    Roundtrip,
    /// No hook, status line or plugin of a tool that Hive replaces is installed beside Hive's.
    #[serde(rename = "harness.claude-code.leftover")]
    Leftover,
    /// Each folder that is listed for the import of transcripts is there, and the importer takes it.
    Import,
    /// The system's clock is not behind the build.
    Clock,
    /// Windows: long paths are allowed.
    LongPaths,
    /// A proxy of the environment or of the system leaves the loopback address alone.
    Proxy,
    /// The files of trusted certificates that the environment names are there and read as PEM.
    Trust,
}

impl Id {
    /// Every check, in the order of the table.
    pub const ALL: [Self; 19] = [
        Self::Binary,
        Self::Marks,
        Self::Home,
        Self::Database,
        Self::Bodies,
        Self::Spool,
        Self::Vault,
        Self::Daemon,
        Self::Logon,
        Self::Web,
        Self::Harness,
        Self::Hooks,
        Self::Roundtrip,
        Self::Leftover,
        Self::Import,
        Self::Clock,
        Self::LongPaths,
        Self::Proxy,
        Self::Trust,
    ];

    /// The check of a name of the JSON, as `--only` takes it.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.to_string() == name)
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = serde_json::to_value(self)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default();
        f.write_str(&name)
    }
}

/// What a check found, from best to worst.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Nothing to do.
    Pass,
    /// The check does not apply here, or an earlier check failed that it needs.
    Skip,
    /// Hive works, and the advice makes it work better.
    Warn,
    /// Hive does not work as it should until the advice is followed.
    Fail,
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Pass => "pass",
            Self::Skip => "skip",
            Self::Warn => "warn",
            Self::Fail => "fail",
        })
    }
}

/// One check's finding.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Check {
    /// The check.
    pub id: Id,
    /// What it found.
    pub state: State,
    /// What it found, in a line.
    pub says: String,
    /// What to do about it, for each state but `pass` and `skip`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advice: Option<String>,
}

impl Check {
    /// A check that found nothing to do.
    pub fn pass(id: Id, says: impl Into<String>) -> Self {
        Self {
            id,
            state: State::Pass,
            says: says.into(),
            advice: None,
        }
    }

    /// A check that does not apply, and why.
    pub fn skip(id: Id, says: impl Into<String>) -> Self {
        Self {
            id,
            state: State::Skip,
            says: says.into(),
            advice: None,
        }
    }

    /// A finding that leaves Hive working, with what makes it work better.
    pub fn warn(id: Id, says: impl Into<String>, advice: impl Into<String>) -> Self {
        Self {
            id,
            state: State::Warn,
            says: says.into(),
            advice: given(advice.into()),
        }
    }

    /// A finding that keeps Hive from working as it should, with what to do.
    pub fn fail(id: Id, says: impl Into<String>, advice: impl Into<String>) -> Self {
        Self {
            id,
            state: State::Fail,
            says: says.into(),
            advice: given(advice.into()),
        }
    }

    /// Its lines in the text of the report ([`Report::text`]), whose names are `width` wide.
    pub fn lines(&self, width: usize) -> String {
        let id = self.id.to_string();
        let mut text = format!("{}  {id:<width$}  {}\n", self.state, printable(&self.says));
        if let Some(advice) = (self.advice.as_deref()).filter(|_| self.state != State::Pass) {
            text.push_str(&format!("      {:width$}  {}\n", "", printable(advice)));
        }
        text
    }
}

/// The line that says before the check `id` ends that it takes long, and why. It stands in the text alone.
pub fn waits(id: Id, why: &str, width: usize) -> String {
    let id = id.to_string();
    format!("wait  {id:<width$}  {}\n", printable(why))
}

/// The first line of the text of the report.
pub fn head(hive: &str, system: System) -> String {
    format!("hive doctor {hive} on {}\n", system_name(system))
}

/// How wide the names of these checks are in the text of the report.
pub fn width_of(ids: impl IntoIterator<Item = Id>) -> usize {
    let widths = ids.into_iter().map(|id| id.to_string().len());
    widths.max().unwrap_or(0)
}

/// The advice of a finding, `None` where it is empty, so that the JSON leaves it out.
fn given(advice: String) -> Option<String> {
    (!advice.is_empty()).then_some(advice)
}

/// The findings of one check that looks at several things: the worst of their states, what each
/// says, and the advice of each that is not `pass`.
#[derive(Clone, Debug)]
pub struct Findings {
    id: Id,
    state: State,
    says: Vec<String>,
    advice: Vec<String>,
}

impl Findings {
    /// No finding yet.
    pub fn of(id: Id) -> Self {
        Self {
            id,
            state: State::Pass,
            says: Vec::new(),
            advice: Vec::new(),
        }
    }

    /// Something that is as it should be.
    pub fn pass(&mut self, says: impl Into<String>) {
        self.says.push(says.into());
    }

    /// Something that leaves Hive working, and what makes it work better.
    pub fn warn(&mut self, says: impl Into<String>, advice: impl Into<String>) {
        self.found(State::Warn, says.into(), advice.into());
    }

    /// Something that keeps Hive from working as it should, and what to do.
    pub fn fail(&mut self, says: impl Into<String>, advice: impl Into<String>) {
        self.found(State::Fail, says.into(), advice.into());
    }

    /// The findings of a part of which nothing hangs that Hive was asked for: what failed there is
    /// a warning here.
    pub fn milder(&mut self, part: Self) {
        self.state = self.state.max(part.state.min(State::Warn));
        self.says.extend(part.says);
        for advice in part.advice {
            if !self.advice.contains(&advice) {
                self.advice.push(advice);
            }
        }
    }

    /// Whether a finding so far failed.
    pub fn failed(&self) -> bool {
        self.state == State::Fail
    }

    /// The worst state of the findings so far, `pass` where there is none.
    pub fn state(&self) -> State {
        self.state
    }

    fn found(&mut self, state: State, says: String, advice: String) {
        self.state = self.state.max(state);
        self.says.push(says);
        if !advice.is_empty() && !self.advice.contains(&advice) {
            self.advice.push(advice);
        }
    }

    /// The check: the worst state, what each finding says, and the advice of those that are not
    /// `pass`, each joined with `; `.
    pub fn check(self) -> Check {
        Check {
            id: self.id,
            state: self.state,
            says: self.says.join("; "),
            advice: (!self.advice.is_empty()).then(|| self.advice.join("; ")),
        }
    }
}

/// The report.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Report {
    /// The version of the format, [`FORMAT`].
    pub doctor: u32,
    /// The version of this build.
    pub hive: String,
    /// The system.
    pub system: System,
    /// Whether no check failed.
    pub green: bool,
    /// The checks, in the order of the table.
    pub checks: Vec<Check>,
}

impl Report {
    /// The report of the checks: green where none failed.
    pub fn of(hive: &str, system: System, checks: Vec<Check>) -> Self {
        let green = checks.iter().all(|check| check.state != State::Fail);
        Self {
            doctor: FORMAT,
            hive: hive.to_owned(),
            system,
            green,
            checks,
        }
    }

    /// The JSON of [`FORMAT`], on one line and with its end of line.
    pub fn json(&self) -> String {
        let mut text = serde_json::to_string(self).unwrap_or_else(|error| {
            // A report holds strings and enums alone, which always serialise.
            format!("{{\"doctor\":{FORMAT},\"error\":\"{error}\"}}")
        });
        text.push('\n');
        text
    }

    /// The text for the person: a line for each check, with its state, and its advice indented
    /// below a finding that is not `pass`; the last line says how many warned and failed. A sign of a
    /// name that would move the text of the terminal is shown as its escape.
    pub fn text(&self) -> String {
        let width = width_of(self.checks.iter().map(|check| check.id));
        let mut text = head(&self.hive, self.system);
        for check in &self.checks {
            text.push_str(&check.lines(width));
        }
        text.push_str(&self.last_line());
        text
    }

    /// The last line of the text: whether the report is green, and how many checks failed and warned.
    pub fn last_line(&self) -> String {
        let count = |state: State| {
            self.checks
                .iter()
                .filter(|check| check.state == state)
                .count()
        };
        let (failed, warned) = (count(State::Fail), count(State::Warn));
        let green = if self.green { "green" } else { "not green" };
        format!("{green}: {failed} failed, {warned} warned\n")
    }
}

/// The name of a system as the text of the report says it.
fn system_name(system: System) -> &'static str {
    match system {
        System::Windows => "Windows",
        System::MacOs => "macOS",
        System::Linux => "Linux",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The report of the golden file: one check of each state, a harness's check among them.
    fn sample() -> Report {
        Report::of(
            "0.1.0",
            System::Linux,
            vec![
                Check::pass(Id::Binary, "the installed program is this program"),
                Check::pass(
                    Id::Harness,
                    "claude-code 2.1.347 is a version that Hive was tested against",
                ),
                Check::skip(Id::LongPaths, "not Windows"),
                Check::warn(
                    Id::Proxy,
                    "HTTPS_PROXY names a proxy and NO_PROXY leaves out the loopback address",
                    "add localhost and 127.0.0.1 to NO_PROXY",
                ),
                Check::fail(
                    Id::Daemon,
                    "no daemon runs for the home",
                    "start it with hive daemon start",
                ),
            ],
        )
    }

    #[test]
    fn the_json_of_format_1() {
        let golden = include_str!("report.golden.json");
        assert_eq!(
            sample().json(),
            golden,
            "the JSON of format 1 changed: a reader of format 1 reads every field that it read before"
        );
        let read: Report = serde_json::from_str(golden).expect("the golden file reads");
        assert_eq!(read, sample(), "the golden file reads back as the report");
        let value: serde_json::Value = serde_json::from_str(golden).expect("JSON");
        assert_eq!(value["doctor"], FORMAT);
        assert!(
            value["checks"][0].get("advice").is_none(),
            "a check without advice has no field advice"
        );
        let with_more = golden.replacen("\"green\":false,", "\"green\":false,\"later\":[1,2],", 1);
        assert_eq!(
            serde_json::from_str::<Report>(&with_more).ok(),
            Some(sample()),
            "a field that a later build adds is passed over"
        );
    }

    #[test]
    fn green_where_no_check_fails() {
        let report = |states: &[State]| {
            Report::of(
                "0.1.0",
                System::Windows,
                states
                    .iter()
                    .zip(Id::ALL)
                    .map(|(state, id)| Check {
                        id,
                        state: *state,
                        says: "found".to_owned(),
                        advice: None,
                    })
                    .collect(),
            )
        };
        assert!(report(&[]).green, "no check, no failure");
        assert!(report(&[State::Pass, State::Skip, State::Warn]).green);
        assert!(!report(&[State::Pass, State::Fail, State::Warn]).green);
        let text = report(&[State::Warn, State::Fail, State::Warn]).text();
        assert!(
            text.ends_with("not green: 1 failed, 2 warned\n"),
            "the last line counts: {text}"
        );
        assert!(
            report(&[State::Pass])
                .text()
                .ends_with("green: 0 failed, 0 warned\n"),
            "a green report says so"
        );
    }

    /// The name of a folder may hold what moves the text of a terminal: the text of the report shows
    /// it as its escape, and it makes no line of its own.
    #[test]
    fn what_moves_the_text_of_a_terminal_is_shown_as_its_escape() {
        let name = "a\u{1b}[2J\u{202e}b\nc";
        let shown = r"a\u{1b}[2J\u{202e}b\u{a}c";
        let check = Check::warn(Id::Home, format!("says {name}"), format!("do {name}"));
        let text = Report::of("0.1.0", System::Linux, vec![check]).text();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[1].ends_with(&format!("says {shown}")), "{text:?}");
        assert!(lines[2].ends_with(&format!("do {shown}")), "{text:?}");
        assert!(!text.contains(['\u{1b}', '\u{202e}']), "{text:?}");
    }

    #[test]
    fn harness_ids_start_with_harness_dot() {
        for id in Id::ALL {
            let name = id.to_string();
            let harness = matches!(id, Id::Harness | Id::Hooks | Id::Roundtrip | Id::Leftover);
            assert_eq!(
                name.starts_with("harness.claude-code."),
                harness,
                "{id:?} is named {name}"
            );
            assert!(!name.is_empty(), "{id:?} has a name");
            assert_eq!(Id::named(&name), Some(id), "{name} reads back");
        }
        assert_eq!(Id::named("harness"), None);
    }

    #[test]
    fn the_text_indents_the_advice_of_a_finding_that_is_not_pass() {
        let text = sample().text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "hive doctor 0.1.0 on Linux");
        assert!(lines[1].starts_with("pass  binary  "), "{}", lines[1]);
        let proxy = lines
            .iter()
            .position(|line| line.starts_with("warn  proxy"))
            .expect("the line of the proxy");
        assert!(
            lines[proxy + 1].trim_start().starts_with("add localhost"),
            "the advice follows its finding: {text}"
        );
        assert!(lines[proxy + 1].starts_with("      "), "indented: {text}");
    }

    #[test]
    fn an_empty_advice_is_left_out() {
        let id = Id::ALL[0];
        assert_eq!(Check::warn(id, "it says", "").advice, None);
        assert_eq!(Check::fail(id, "it says", "").advice, None);
        assert_eq!(
            Check::warn(id, "it says", "do this").advice.as_deref(),
            Some("do this")
        );
    }

    #[test]
    fn findings_take_the_worst_state_and_each_advice_once() {
        let mut findings = Findings::of(Id::Binary);
        findings.pass("one");
        assert_eq!(findings.clone().check().state, State::Pass);
        findings.warn("two", "do a");
        findings.fail("three", "do b");
        findings.warn("four", "do a");
        let check = findings.check();
        assert_eq!(check.state, State::Fail);
        assert_eq!(check.says, "one; two; three; four");
        assert_eq!(check.advice.as_deref(), Some("do a; do b"));
    }
}
