//! `hive selftest` end to end, through the binary: a real run of its checks in a profile of a
//! person that the test makes, whose folder the test lists whole before and after, a run that is
//! killed halfway and swept by the next, and a report that names no path and no person.
//!
//! **The profile.** Each test makes a folder of a user under a home of the kit and gives the
//! binary only that folder, as `HOME`, `USERPROFILE`, `LOCALAPPDATA`, `APPDATA` and the folders of
//! `XDG_*`, with the variables of the system that a program needs to start and an invented name of
//! a user. The selftest then makes its root, its prefix and its daemon under that folder, and sets
//! up a harness of its own, so that no run reads or writes the person's own files, and the list of
//! [`hive_testkit::nodes::files`] holds that the folder is as it was. No test calls a model or
//! starts Claude Code: the selftest plays its session through the hooks that its setup wrote, and a
//! `claude` of the test comes first on the path of each profile, which leaves a mark where it is
//! started. No run leaves the mark.
//!
//! **The start at logon.** No run of these tests asks for the check `logon` but
//! [`the_start_at_logon_is_taken_back`], which registers a real entry with the system and runs only
//! where B14's `HIVE_LOGON_TESTS` is `1` on a runner that GitHub hosts and throws away after the
//! job ([`logon_allowed`]), through [`logon_selftest`], the one way of a test to such a run.
//! Everywhere else it makes no command, says that it is left out and passes.
//!
//! **The time of a hook.** The check `hooks` holds Hive's share of a call within its budget, and a
//! hundred calls of each form of a hook within its bound of 120 s. Both are times of the machine: a
//! runner that GitHub hosts starts a process slower than a node (B12's test of the budget holds no
//! share there), and a machine that other work loads may not fit the calls in the bound (on a
//! machine of 32 threads at a load of about 25, 76 calls fit). The budget is held by B12's test
//! of it and on the real nodes. So here `hooks` may fail by time alone, a form over its budget or the
//! calls cut at its bound, where every call made ended with 0, the log holds its end and the tree
//! holds it ([`failed_by_time_alone`]), and the test says so with the numbers; any other failure of it
//! fails the test, and every other check must pass and nothing may be left.
//!
//! **Its bound.** A run of the default checks may take up to its `--within` of 240 s: `hooks` has
//! 120 s and `restart` 60 s, and each starts only where that much is left. A profile of nextest
//! that stops a test sooner stops this one on a slow machine.
//!
//! **The selftest that is killed.** A run of the binary may end before a test that looks for it now
//! and then sees it at work. So the run that [`a_killed_selftest_is_swept_by_the_next`] kills is a
//! process of this test binary, [`HELD_TEST`], which runs the selftest with the checks as they are
//! and is held at the check `session` ([`Held`]): its setup has ended, its daemon is up, and it goes
//! no further before the test ends it. The sweep is that of the binary.
//!
//! **The report as the runner reads it.** The node runner reads the report through a reader of its
//! own, [`hive_testkit::nodes::report`], since the kit is never a dependency of the binary.
//! [`the_runner_reads_the_report_that_the_selftest_writes`] holds that it reads what a real run
//! printed, with lines of a shell before it, as the selftest wrote it.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use hive::daemon::kept::read_kept;
use hive::daemon::sources::{SystemClock, SystemEntropy};
use hive::selftest::prefix::{MARKER, Prefix, ROOT_NAME, RUN};
use hive::selftest::process::{in_prefix, runs as runs_process};
use hive::selftest::report::{CheckReport, Hooks, Load, Outcome as CheckOutcome, Restart, Tree};
use hive::selftest::steps::{Context, DOWN_CALLS, Real, Steps};
use hive::selftest::{Asked, Check, Checks, Env, identity, selftest_with};
use hive::setup::session::elevated;
use hive_core::place::System;
use hive_testkit::nodes::carrier::pause_between_tries;
use hive_testkit::nodes::files::{differ, list};
use hive_testkit::nodes::report::{FORMS, Outcome, ReportRead};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde_json::Value;

/// The variables of the system that the binary is given as this process has them: what a program
/// needs to start, to find the programs of the system and to write text, and the file into which a
/// binary built to measure coverage writes its counts.
const KEPT: &[&str] = &[
    "PATH",
    "PATHEXT",
    "COMSPEC",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "LANG",
    "LC_ALL",
    "LLVM_PROFILE_FILE",
];

/// The invented name of the user of a profile of the test.
const PERSON: &str = "quill-tester";

/// B14's variable that lets a test register entries with the system.
const LOGON_VAR: &str = "HIVE_LOGON_TESTS";

/// The variable that GitHub sets to `true` on each runner of its workflows.
const ACTIONS_VAR: &str = "GITHUB_ACTIONS";

/// The variable that GitHub sets on each runner of its workflows, which says who hosts the runner.
const RUNNER_VAR: &str = "RUNNER_ENVIRONMENT";

/// The value of [`RUNNER_VAR`] on a runner that GitHub hosts.
const GITHUB_HOSTED: &str = "github-hosted";

/// The variable that tells the child [`HELD_TEST`] that the test which kills it started it.
const HELD_VAR: &str = "HIVE_TEST_HELD_SELFTEST";

/// The test that is the child of [`a_killed_selftest_is_swept_by_the_next`].
const HELD_TEST: &str = "the_child_that_is_held_at_its_session";

/// The line that the child writes once its selftest is held at the check `session`.
const HELD_LINE: &str = "held at session";

/// The longest wait of a test for a daemon that was stopped to end.
const WATCH: Duration = Duration::from_secs(120);

/// The pause between two looks of a wait.
const LOOK: Duration = Duration::from_millis(50);

/// Whether the test of the start at logon may run, under the values of [`LOGON_VAR`],
/// [`ACTIONS_VAR`] and [`RUNNER_VAR`]: only where B14's variable is `1` and the runner is one that
/// GitHub hosts. The variable alone could be set on a person's machine by a copied command, and a
/// start at logon there outlives the test; the runner that GitHub hosts is thrown away after the
/// job.
fn logon_allowed(logon: Option<&str>, actions: Option<&str>, runner: Option<&str>) -> bool {
    logon == Some("1") && actions == Some("true") && runner == Some(GITHUB_HOSTED)
}

/// The one way of the tests to a selftest that registers a start at logon: where
/// [`logon_allowed`] allows it under `vars`, the values of [`LOGON_VAR`], [`ACTIONS_VAR`] and
/// [`RUNNER_VAR`], it makes `hive selftest --json --checks logon --root <root>` and gives it to
/// `run`, and gives what `run` gave; elsewhere it makes no command and gives `None`.
fn logon_selftest<T>(
    vars: [Option<&str>; 3],
    root: &Path,
    run: impl FnOnce(Command) -> T,
) -> Option<T> {
    let [logon, actions, runner] = vars;
    if !logon_allowed(logon, actions, runner) {
        return None;
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
    command
        .args(["selftest", "--json", "--checks", "logon", "--root"])
        .arg(root)
        .stdin(Stdio::null());
    Some(run(command))
}

/// Lets the user start `file`, which Windows does by its name alone.
fn startable(file: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|error| panic!("{error}"));
    }
    #[cfg(windows)]
    {
        assert!(file.is_file());
    }
}

/// Forbids the user to start `file`, as a policy of a node does, and leaves it to be read and removed.
fn forbid(file: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o644))
            .unwrap_or_else(|error| panic!("{error}"));
    }
    #[cfg(windows)]
    {
        let system = std::env::var_os("SYSTEMROOT").expect("Windows names its folder");
        let ended = Command::new(PathBuf::from(system).join("System32").join("icacls.exe"))
            .arg(file)
            .args(["/deny", "*S-1-1-0:(X)"])
            .stdin(Stdio::null())
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(ended.status.success(), "{ended:?}");
    }
    let error = Command::new(file)
        .arg("--version")
        .output()
        .expect_err("the file does not start");
    assert_eq!(
        error.kind(),
        std::io::ErrorKind::PermissionDenied,
        "{error}"
    );
}

/// A folder of a user that a test makes, under a home of the kit, with the folders that a profile
/// of each system has, empty, and a folder beside it in which the binary runs.
struct Profile {
    made: Home,
    user: PathBuf,
    /// The folder that comes first on the path, with the `claude` of the test, outside the folder of the user.
    tools: PathBuf,
}

impl Profile {
    fn new(word: &str) -> Self {
        let made = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
        let user = made.folder().join("user \u{e9}t\u{e9}");
        for folder in [
            user.clone(),
            user.join("AppData").join("Local"),
            user.join("AppData").join("Roaming"),
            user.join(".cache"),
            user.join(".config"),
            user.join(".local").join("share"),
            user.join(".local").join("state"),
            user.join("tmp"),
            made.folder().join("work"),
        ] {
            std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
        }
        let tools = made.folder().join("tools");
        std::fs::create_dir_all(&tools).unwrap_or_else(|error| panic!("{error}"));
        let profile = Self { made, user, tools };
        profile.claude();
        profile
    }

    /// The file that the `claude` of the profile leaves where it is started.
    fn mark(&self) -> PathBuf {
        self.tools.join("claude-was-started")
    }

    /// Puts a `claude` first on the path that leaves [`Profile::mark`] beside it and says a version.
    fn claude(&self) {
        #[cfg(windows)]
        let (name, text) = (
            "claude.cmd",
            "@echo off\r\ntype nul > \"%~dp0claude-was-started\"\r\necho 0.0.1\r\n",
        );
        #[cfg(unix)]
        let (name, text) = (
            "claude",
            "#!/bin/sh\n: > \"${0%/*}/claude-was-started\"\necho 0.0.1\n",
        );
        let file = self.tools.join(name);
        std::fs::write(&file, text).unwrap_or_else(|error| panic!("{error}"));
        startable(&file);
    }

    /// Puts a file of the name of the program `name` first on the path, which may be started and is
    /// no program, so that its start fails.
    fn no_program(&self, name: &str) {
        let file = self
            .tools
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&file, b"no program\n").unwrap_or_else(|error| panic!("{error}"));
        startable(&file);
    }

    /// The path of this process, with the folder of the tools first.
    fn path(&self) -> OsString {
        let own = std::env::var_os("PATH").unwrap_or_default();
        std::env::join_paths(std::iter::once(self.tools.clone()).chain(std::env::split_paths(&own)))
            .unwrap_or_else(|error| panic!("{error}"))
    }

    /// The root of the selftest under this profile, as the selftest finds it on this system.
    fn root(&self) -> PathBuf {
        let base = if cfg!(windows) {
            self.user.join("AppData").join("Local")
        } else if cfg!(target_os = "macos") {
            self.user.join("Library").join("Caches")
        } else {
            self.user.join(".cache")
        };
        base.join(ROOT_NAME)
    }

    /// The variables of the profile.
    fn vars(&self) -> Vec<(&'static str, OsString)> {
        let at = |path: PathBuf| path.into_os_string();
        vec![
            ("HOME", at(self.user.clone())),
            ("USERPROFILE", at(self.user.clone())),
            ("LOCALAPPDATA", at(self.user.join("AppData").join("Local"))),
            ("APPDATA", at(self.user.join("AppData").join("Roaming"))),
            ("XDG_CACHE_HOME", at(self.user.join(".cache"))),
            ("XDG_CONFIG_HOME", at(self.user.join(".config"))),
            ("XDG_DATA_HOME", at(self.user.join(".local").join("share"))),
            ("XDG_STATE_HOME", at(self.user.join(".local").join("state"))),
            ("TMPDIR", at(self.user.join("tmp"))),
            ("TEMP", at(self.user.join("tmp"))),
            ("TMP", at(self.user.join("tmp"))),
            ("USER", OsString::from(PERSON)),
            ("USERNAME", OsString::from(PERSON)),
            ("LOGNAME", OsString::from(PERSON)),
            ("PATH", self.path()),
        ]
    }

    /// `hive selftest --json` and `words`, in this profile alone.
    fn selftest(&self, words: &[&str]) -> Command {
        let mut command = self.hive(&["selftest", "--json"]);
        command.args(words);
        command
    }

    /// `hive` and `words`, in this profile alone.
    fn hive(&self, words: &[&str]) -> Command {
        self.command(Path::new(env!("CARGO_BIN_EXE_hive")), words)
    }

    /// The child [`HELD_TEST`] of this test binary, in this profile alone. It is killed while it
    /// runs, so it writes its counts of coverage beside the profile, where a file that is cut short
    /// fails no merge.
    fn held(&self) -> Command {
        let program = std::env::current_exe().expect("the path of the test executable");
        let mut command = self.command(
            &program,
            &[HELD_TEST, "--exact", "--ignored", "--nocapture"],
        );
        command.env(HELD_VAR, "1").env(
            "LLVM_PROFILE_FILE",
            self.made.folder().join("held-%p.profraw"),
        );
        command
    }

    /// `program` and `words`, in this profile alone.
    fn command(&self, program: &Path, words: &[&str]) -> Command {
        let mut command = Command::new(program);
        command
            .args(words)
            .env_clear()
            .current_dir(self.made.folder().join("work"))
            .stdin(Stdio::null());
        for name in KEPT {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command.envs(self.vars());
        command
    }

    /// The process of a selftest of this profile, as [`Profile::selftest`] starts it, for a run in
    /// this process.
    fn env(&self) -> Env {
        env_of(
            KEPT.iter()
                .filter_map(|name| Some(((*name).to_owned(), std::env::var_os(name)?)))
                .chain(
                    self.vars()
                        .into_iter()
                        .map(|(name, value)| (name.to_owned(), value)),
                )
                .collect(),
        )
    }

    /// Every path under the folder of the user.
    fn listed(&self) -> hive_testkit::nodes::files::Listing {
        list(&self.user, &[]).unwrap_or_else(|error| panic!("the profile lists: {error}"))
    }
}

/// The process of a selftest of the binary under `vars`, for a run in this process.
fn env_of(vars: BTreeMap<String, OsString>) -> Env {
    let system = System::here();
    Env {
        program: PathBuf::from(env!("CARGO_BIN_EXE_hive")),
        system,
        vars,
        identity: identity::of_this_process(system).ok(),
        elevated: elevated(),
        nodes: vec!["quuxbox".to_owned()],
        short_homes: Vec::new(),
    }
}

/// What a run of the selftest gave: its code, its report and the line of the report.
struct Ran {
    code: Option<i32>,
    line: String,
    report: Value,
    errors: String,
}

impl Ran {
    fn of(output: &Output) -> Self {
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        let line = text
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .to_owned();
        let report = serde_json::from_str(&line).unwrap_or_else(|error| {
            panic!("the report reads as JSON: {error}\noutput: {text}\nerrors: {errors}")
        });
        Self {
            code: output.status.code(),
            line,
            report,
            errors,
        }
    }

    /// The outcome of `check`.
    fn outcome(&self, check: &str) -> &str {
        self.report["checks"]
            .as_array()
            .and_then(|checks| checks.iter().find(|each| each["check"] == check))
            .and_then(|each| each["outcome"].as_str())
            .unwrap_or_else(|| panic!("the report has {check}: {}", self.line))
    }

    /// The report, and what the selftest wrote to its errors, for a message.
    fn said(&self) -> String {
        format!("report: {}\nerrors: {}", self.line, self.errors)
    }
}

/// Runs `command` to its end. The selftest bounds itself by its `--within`.
fn ran(mut command: Command) -> Ran {
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("the binary runs: {error}"));
    Ran::of(&output)
}

/// The runs of a selftest under `root`, by their folders.
fn runs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(RUN))
        })
        .collect()
}

/// A selftest that a test started in the background: ended and waited for where the test ends
/// first, also by a panic, so that it never runs on to its own bound.
struct Started(Child);

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Reads what `child` writes until it says that its selftest is held ([`HELD_LINE`]). It fails where
/// the child ends first. The checks before it bound themselves, so the child says one or the other.
fn wait_until_held(child: &mut Child) {
    let output = child.stdout.take().expect("the child has an output");
    let mut lines = Vec::new();
    for line in BufReader::new(output).lines() {
        let line = line.unwrap_or_else(|error| panic!("the output of the child reads: {error}"));
        // The harness of the tests may leave its own words before the first line of a test.
        if line.ends_with(HELD_LINE) {
            return;
        }
        lines.push(line);
    }
    panic!(
        "the selftest ended before it was held: {}",
        lines.join("\n")
    );
}

/// Whether the check `hooks` of `report` failed by the time of the machine alone: every call made
/// ended with 0, the log holds the end of each and the tree each call, and either fewer calls were
/// made than asked within its bound, or a form was over its budget. A call that did not end, and one
/// that the daemon does not hold, are no failure of time, and neither is any other failure of the
/// check.
fn failed_by_time_alone(report: &Value) -> bool {
    let check = report["checks"]
        .as_array()
        .and_then(|checks| checks.iter().find(|each| each["check"] == "hooks"));
    let outcome = check.and_then(|hooks| hooks["outcome"].as_str());
    let said = check
        .and_then(|hooks| hooks["said"].as_str())
        .unwrap_or_default();
    let count = |name: &str| report["hooks"][name].as_u64();
    let whole = |calls: &str, held: &[&str]| {
        count(calls).is_some() && held.iter().all(|name| count(name) == count(calls))
    };
    let all_held = whole("calls", &["ended", "delivered", "in_tree"])
        && whole("http_calls", &["http_ended", "http_delivered"]);
    let cut = said.ends_with(" calls were made within the time of the check");
    let over = said.starts_with("over the budget of ");
    outcome == Some("failed") && all_held && (cut || over)
}

/// The acceptance of a failure of `hooks` by time alone, over fixed lines of a report.
#[test]
fn hooks_may_fail_by_the_time_of_the_machine_alone_and_by_nothing_else() {
    let report = |said: &str, calls: u32, ended: u32, in_tree: u32| {
        serde_json::json!({
            "checks": [
                { "check": "session", "outcome": "passed" },
                { "check": "hooks", "outcome": "failed", "said": said },
            ],
            "hooks": {
                "calls": calls, "ended": ended, "in_tree": in_tree, "delivered": calls,
                "http_calls": calls, "http_ended": calls, "http_delivered": calls,
            },
        })
    };
    let cut = "62 of 100 calls were made within the time of the check";
    let share = "over the budget of 50 ms at p99: Hive's share of a call, 81 ms, by single slow calls (a start 4 ms at p50, 60 at p95)";
    let start = "over the budget of 50 ms at p99, in 62 of 100 calls: Hive's share of a call, 518 ms, most of it the start of the program (494 ms at p50)";
    let http = "over the budget of 50 ms at p99: a call over http, 61 ms (an empty process 56 ms)";
    let nothing = "100 of the 100 calls of the form command delivered nothing: in the 30 s after the last call, the daemon did not come to hold what the check made";
    let not_answered = "1 of 100 calls over http were not answered 200 within their bound: PostToolUse over http was answered 401";
    let not_ended = "1 of 55 calls did not end with 0 within their bound: the handler ended with 1";
    let tree = "the tree holds 0 of the 62 calls: it was not read";
    for (said, calls, ended, in_tree, by_time) in [
        (cut, 62, 62, 62, true),
        (share, 100, 100, 100, true),
        (cut, 62, 55, 0, false),
        (cut, 62, 61, 62, false),
        (share, 100, 99, 99, false),
        (share, 100, 100, 99, false),
        (start, 62, 62, 62, true),
        (start, 62, 62, 61, false),
        (nothing, 100, 100, 100, false),
        (http, 100, 100, 100, true),
        (http, 100, 100, 99, false),
        (not_answered, 100, 100, 100, false),
        (not_ended, 55, 54, 0, false),
        (tree, 62, 62, 0, false),
        ("the session cannot be played: no handler", 0, 0, 0, false),
    ] {
        assert_eq!(
            failed_by_time_alone(&report(said, calls, ended, in_tree)),
            by_time,
            "{said}: calls {calls}, ended {ended}, in the tree {in_tree}"
        );
    }
    let mut passed = report(cut, 62, 62, 62);
    passed["checks"][1]["outcome"] = Value::from("passed");
    assert!(
        !failed_by_time_alone(&passed),
        "a check that passed did not fail"
    );
    for lost in ["delivered", "http_ended", "http_delivered"] {
        let mut report = report(share, 100, 100, 100);
        assert!(failed_by_time_alone(&report));
        report["hooks"][lost] = Value::from(99);
        assert!(!failed_by_time_alone(&report), "{lost}");
    }
    let mut bare = report(share, 100, 100, 100);
    bare["hooks"] = Value::Null;
    assert!(
        !failed_by_time_alone(&bare),
        "a report without the numbers of hooks says nothing of time"
    );
}

#[test]
fn the_logon_test_runs_only_on_a_runner_that_github_hosts_with_the_variable_set() {
    for (logon, actions, runner, allowed) in [
        (Some("1"), Some("true"), Some(GITHUB_HOSTED), true),
        (Some("1"), None, None, false),
        (Some("1"), Some("true"), None, false),
        (Some("1"), Some("true"), Some("self-hosted"), false),
        (Some("1"), None, Some(GITHUB_HOSTED), false),
        (None, Some("true"), Some(GITHUB_HOSTED), false),
        (Some("0"), Some("true"), Some(GITHUB_HOSTED), false),
        (Some("true"), Some("true"), Some(GITHUB_HOSTED), false),
        (Some("1"), Some("true"), Some("GitHub-hosted"), false),
    ] {
        assert_eq!(
            logon_allowed(logon, actions, runner),
            allowed,
            "{LOGON_VAR} {logon:?}, {ACTIONS_VAR} {actions:?}, {RUNNER_VAR} {runner:?}"
        );
    }
}

/// The test of the start at logon reaches its selftest only through [`logon_selftest`]: with the
/// three variables unset, or any of them wrong, no command is made and none is run, so no
/// `daemon install` is ever asked; with all three right, the command asks `logon` under the root.
#[test]
fn without_the_three_variables_no_selftest_of_the_start_at_logon_is_made() {
    let root = PathBuf::from("root-of-the-gate");
    let mut asked: Vec<Vec<String>> = Vec::new();
    let words = |command: &Command| -> Vec<String> {
        command
            .get_args()
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    };
    for vars in [
        [None, None, None],
        [Some("1"), None, None],
        [Some("1"), Some("true"), Some("self-hosted")],
        [None, Some("true"), Some(GITHUB_HOSTED)],
    ] {
        let made = logon_selftest(vars, &root, |command| asked.push(words(&command)));
        assert!(made.is_none(), "{vars:?}");
    }
    assert_eq!(asked, [] as [Vec<String>; 0], "no selftest of logon is run");
    let made = logon_selftest(
        [Some("1"), Some("true"), Some(GITHUB_HOSTED)],
        &root,
        |command| {
            asked.push(words(&command));
        },
    );
    assert!(made.is_some());
    assert_eq!(
        asked,
        [[
            "selftest",
            "--json",
            "--checks",
            "logon",
            "--root",
            "root-of-the-gate"
        ]]
    );
}

#[test]
fn the_selftest_passes_and_leaves_nothing_behind() {
    let profile = Profile::new("selftest-passes");
    let before = profile.listed();
    let run = ran(profile.selftest(&[]));
    let after = profile.listed();
    assert_eq!(differ(&before, &after), [] as [String; 0], "{}", run.said());
    for check in ["setup", "doctor", "session", "restart", "undo"] {
        assert_eq!(run.outcome(check), "passed", "{check}: {}", run.said());
    }
    if failed_by_time_alone(&run.report) {
        eprintln!(
            "hooks failed by the time of this machine alone: {}",
            run.report["hooks"]
        );
    } else {
        assert_eq!(run.outcome("hooks"), "passed", "{}", run.said());
        assert_eq!(run.code, Some(0), "{}", run.said());
        assert_eq!(run.report["outcome"], "passed", "{}", run.said());
    }
    assert_eq!(run.outcome("logon"), "skipped", "{}", run.said());
    assert_eq!(run.report["stand"], "b22", "{}", run.said());
    let tree = &run.report["tree"];
    for count in ["runs", "agents", "sessions", "calls"] {
        assert!(
            tree[count].as_u64().is_some_and(|count| count >= 1),
            "the tree holds the played session's {count}: {}",
            run.said()
        );
    }
    let restart = &run.report["restart"];
    assert_eq!(restart["port_kept"], true, "{}", run.said());
    assert_eq!(restart["down_calls"], DOWN_CALLS, "{}", run.said());
    assert_eq!(restart["in_tree"], DOWN_CALLS, "{}", run.said());
    assert_eq!(
        run.report["left"],
        Value::Array(Vec::new()),
        "{}",
        run.said()
    );
    assert_eq!(
        run.report["watched"]["changed"],
        Value::Array(Vec::new()),
        "{}",
        run.said()
    );
    assert!(!profile.root().exists(), "the root it made is gone");
    assert!(!profile.mark().exists(), "no `claude` is started");
}

/// A node whose person has a Hive of their own first on the path, and a `claude`: the doctor looks at
/// the Hive of the prefix and not at the person's, and starts no `claude`, which it would start for
/// the one check that the selftest leaves out.
#[test]
fn the_doctor_passes_on_a_node_with_another_hive_on_the_path() {
    let profile = Profile::new("selftest-other-hive");
    profile.no_program("hive");
    let before = profile.listed();
    let run = ran(profile.selftest(&["--checks", "doctor"]));
    for check in ["setup", "doctor", "undo"] {
        assert_eq!(run.outcome(check), "passed", "{check}: {}", run.said());
    }
    assert_eq!(run.report["outcome"], "passed", "{}", run.said());
    assert_eq!(run.code, Some(0), "{}", run.said());
    let after = profile.listed();
    assert_eq!(differ(&before, &after), [] as [String; 0], "{}", run.said());
    assert!(!profile.mark().exists(), "no `claude` is started");
    let asked = profile
        .hive(&["doctor", "--json", "--only", "harness.claude-code.version"])
        .output()
        .unwrap_or_else(|error| panic!("the binary runs: {error}"));
    assert!(
        profile.mark().is_file(),
        "the doctor finds the `claude` of the test where it is asked: {asked:?}"
    );
}

/// What [`Halfway`] saw of the prefix once its setup had failed, and once its undo had ended.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Seen {
    /// The process of the daemon, where the home keeps one.
    daemon: Option<u32>,
    /// What the prefix holds, by name, but the marker and the folders that the selftest writes.
    holds: Vec<String>,
}

impl Seen {
    fn of(context: &Context<'_>) -> Self {
        let prefix = context.prefix;
        let home = prefix.home();
        let harness = std::fs::read_dir(prefix.harness()).map_or(0, Iterator::count);
        let mut holds: Vec<String> = [("bin", prefix.bin()), ("home", home.clone())]
            .into_iter()
            .filter(|(_, folder)| folder.exists())
            .map(|(name, _)| name.to_owned())
            .collect();
        if harness > 0 {
            holds.push(format!("{harness} in harness"));
        }
        Self {
            daemon: read_kept(&home).ok().flatten().map(|kept| kept.process),
            holds,
        }
    }
}

/// Where in a prefix a file of [`Halfway`] lies.
type Place = fn(&Prefix) -> PathBuf;

/// The checks as they are, but that a file that holds no JSON lies at a place of the prefix while
/// `hive setup` runs, which fails there, or that the installed binary may not be started once setup
/// ended. The file is taken out again before undo, which leaves the prefix as it was given.
struct Halfway {
    /// The place of the file, or none where setup is let through and its binary is forbidden.
    place: Option<Place>,
    failed: Mutex<Seen>,
    undone: Mutex<Seen>,
}

impl Steps for Halfway {
    fn setup(&self, context: &Context<'_>) -> CheckReport {
        let Some(place) = self.place else {
            let report = Real.setup(context);
            forbid(&in_prefix(context.prefix, context.env.system));
            *self.failed.lock().expect("no test panics here") = Seen::of(context);
            return report;
        };
        let file = place(context.prefix);
        std::fs::write(&file, b"{ \"hooks\": ").expect("the file is written");
        let report = Real.setup(context);
        assert_eq!(
            std::fs::read(&file).expect("the file reads"),
            b"{ \"hooks\": ",
            "setup leaves a file that is not its own"
        );
        std::fs::remove_file(&file).expect("the file is removed");
        *self.failed.lock().expect("no test panics here") = Seen::of(context);
        report
    }
    fn undo(&self, context: &Context<'_>) -> CheckReport {
        let report = Real.undo(context);
        *self.undone.lock().expect("no test panics here") = Seen::of(context);
        report
    }
    fn doctor(&self, context: &Context<'_>) -> CheckReport {
        Real.doctor(context)
    }
    fn session(&self, context: &Context<'_>) -> (CheckReport, Option<Tree>) {
        Real.session(context)
    }
    fn hooks(&self, context: &Context<'_>) -> (CheckReport, Option<Hooks>) {
        Real.hooks(context)
    }
    fn load(&self, context: &Context<'_>) -> (CheckReport, Option<Load>) {
        Real.load(context)
    }
    fn restart(&self, context: &Context<'_>) -> (CheckReport, Option<Restart>) {
        Real.restart(context)
    }
    fn logon(&self, context: &Context<'_>) -> CheckReport {
        Real.logon(context)
    }
    fn take_back_logon(&self, context: &Context<'_>) -> Result<(), String> {
        Real.take_back_logon(context)
    }
    fn stop_daemon(&self, context: &Context<'_>) -> Result<(), String> {
        Real.stop_daemon(context)
    }
}

/// The checks as they are, but that `session` says that it is reached and waits there for as long as
/// the input of this process is open, which is as long as the test that started it holds it.
struct Held;

impl Steps for Held {
    fn session(&self, _: &Context<'_>) -> (CheckReport, Option<Tree>) {
        let mut output = std::io::stdout();
        writeln!(output, "{HELD_LINE}").expect("the line is written");
        output.flush().expect("the line is written");
        let _ = std::io::stdin().read(&mut [0]);
        panic!("the test that started the selftest ended before it killed it");
    }
    fn setup(&self, context: &Context<'_>) -> CheckReport {
        Real.setup(context)
    }
    fn doctor(&self, context: &Context<'_>) -> CheckReport {
        Real.doctor(context)
    }
    fn hooks(&self, context: &Context<'_>) -> (CheckReport, Option<Hooks>) {
        Real.hooks(context)
    }
    fn load(&self, context: &Context<'_>) -> (CheckReport, Option<Load>) {
        Real.load(context)
    }
    fn restart(&self, context: &Context<'_>) -> (CheckReport, Option<Restart>) {
        Real.restart(context)
    }
    fn logon(&self, context: &Context<'_>) -> CheckReport {
        Real.logon(context)
    }
    fn undo(&self, context: &Context<'_>) -> CheckReport {
        Real.undo(context)
    }
    fn take_back_logon(&self, context: &Context<'_>) -> Result<(), String> {
        Real.take_back_logon(context)
    }
    fn stop_daemon(&self, context: &Context<'_>) -> Result<(), String> {
        Real.stop_daemon(context)
    }
}

/// Runs the selftest in a profile of its own, named `word`, with a setup that fails at a file at
/// a place and says why in the words given, or whose binary may not be started after it where there
/// is no place, and holds that its undo passes and leaves nothing, in the prefix, in the profile or
/// running. Gives what the prefix held once setup had ended.
fn undone_after(word: &str, fails: Option<(Place, &str)>) -> Seen {
    let place = fails.map(|(place, _)| place);
    let profile = Profile::new(word);
    let before = profile.listed();
    let halfway = Halfway {
        place,
        failed: Mutex::default(),
        undone: Mutex::default(),
    };
    let asked = Asked {
        json: true,
        checks: if place.is_some() {
            Checks::DEFAULT
        } else {
            Checks::of(&[Check::Setup])
        },
        within: Duration::from_secs(240),
        root: None,
    };
    let report = selftest_with(
        &asked,
        &profile.env(),
        &SystemClock,
        &SystemEntropy,
        &halfway,
    );
    let line = report.line();
    let check = |name: &str| {
        report
            .checks
            .iter()
            .find(|check| check.check == name)
            .unwrap_or_else(|| panic!("the report has {name}: {line}"))
    };
    let setup = check("setup");
    if let Some((_, why)) = fails {
        assert_eq!(setup.outcome, CheckOutcome::Failed, "{line}");
        assert!(
            setup.said.as_deref().is_some_and(|said| {
                said.starts_with("hive setup ended with 1: hive setup: stopped: ")
                    && said.contains(why)
            }),
            "{line}"
        );
    } else {
        assert_eq!(setup.outcome, CheckOutcome::Passed, "{line}");
    }
    let failed = halfway.failed.lock().expect("no test panics here").clone();
    assert_eq!(check("undo").outcome, CheckOutcome::Passed, "{line}");
    assert_eq!(
        *halfway.undone.lock().expect("no test panics here"),
        Seen::default(),
        "undo leaves the prefix as it was before setup: {line}"
    );
    let deadline = Deadline::after(WATCH);
    while failed.daemon.is_some_and(|daemon| {
        runs_process(daemon).unwrap_or_else(|error| panic!("the system says what runs: {error}"))
    }) {
        assert!(!deadline.passed(), "the daemon still runs: {line}");
        pause_between_tries(LOOK);
    }
    if place.is_some() {
        for name in ["doctor", "session", "hooks", "restart"] {
            assert_eq!(check(name).outcome, CheckOutcome::NotRun, "{name}: {line}");
        }
    }
    assert_eq!(report.outcome, setup.outcome, "{line}");
    assert!(report.left.is_empty(), "{line}");
    let after = profile.listed();
    assert_eq!(differ(&before, &after), [] as [String; 0], "{line}");
    failed
}

/// The last part of setup, `hive setup claude`, refuses settings that are no JSON, so setup fails with
/// its binary in place and its daemon up.
#[test]
fn a_setup_that_fails_with_its_daemon_up_is_undone_too() {
    let failed = undone_after(
        "selftest-halfway",
        Some((
            |prefix| prefix.harness().join("settings.json"),
            "the file is not strict JSON",
        )),
    );
    assert_eq!(failed.holds, ["bin", "home"]);
    assert!(failed.daemon.is_some(), "setup failed with its daemon up");
}

/// A file in place of the folder of the binary stops setup before the binary is there: its record is
/// written, and the undo runs from the selftest's own binary.
#[test]
fn a_setup_that_fails_before_its_binary_is_in_place_is_undone_too() {
    let failed = undone_after(
        "selftest-no-binary",
        Some((Prefix::bin, "write the bytes of <program> as <prefix>")),
    );
    assert_eq!(
        failed,
        Seen {
            daemon: None,
            holds: vec!["home".to_owned()]
        }
    );
}

/// A policy of the node that forbids the installed binary: the selftest's own stops the daemon and
/// undoes setup.
#[test]
fn a_setup_whose_binary_may_not_be_started_is_undone_too() {
    let ended = undone_after("selftest-forbidden", None);
    assert!(ended.daemon.is_some(), "the daemon was up");
    assert!(ended.holds.contains(&"bin".to_owned()), "{ended:?}");
}

/// The child of [`a_killed_selftest_is_swept_by_the_next`]: the selftest of its profile, held at its
/// session ([`Held`]). It does nothing where no test started it.
#[test]
#[ignore = "the child of a_killed_selftest_is_swept_by_the_next, which starts it"]
fn the_child_that_is_held_at_its_session() {
    if std::env::var_os(HELD_VAR).is_none() {
        return;
    }
    let vars = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
        .filter(|(name, _)| name != HELD_VAR)
        .collect();
    let asked = Asked {
        json: true,
        checks: Checks::of(&[Check::Session]),
        within: Duration::from_secs(240),
        root: None,
    };
    let report = selftest_with(&asked, &env_of(vars), &SystemClock, &SystemEntropy, &Held);
    panic!("the selftest was not killed: {}", report.line());
}

#[test]
fn a_killed_selftest_is_swept_by_the_next() {
    let profile = Profile::new("selftest-killed");
    let root = profile.root();
    let mut first = Started(
        profile
            .held()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("the child starts: {error}")),
    );
    wait_until_held(&mut first.0);
    let held = runs(&root);
    let [killed] = held.as_slice() else {
        panic!("one run is under the root: {held:?}");
    };
    assert!(killed.join(MARKER).is_file(), "the run has its marker");
    let daemon = read_kept(&killed.join("home"))
        .unwrap_or_else(|error| panic!("the kept file of the daemon reads: {error}"))
        .unwrap_or_else(|| panic!("the daemon of the killed run kept its port"))
        .process;
    first.0.kill().unwrap_or_else(|error| panic!("{error}"));
    let _ = first.0.wait();
    assert!(killed.is_dir(), "the killed run left its prefix");

    let next = ran(profile.selftest(&["--checks", "session"]));
    assert_eq!(next.report["swept"]["removed"], 1, "{}", next.said());
    assert_eq!(
        next.report["swept"]["left"],
        Value::Array(Vec::new()),
        "{}",
        next.said()
    );
    assert_eq!(next.outcome("session"), "passed", "{}", next.said());
    assert_eq!(next.report["outcome"], "passed", "{}", next.said());
    assert_eq!(next.code, Some(0), "{}", next.said());
    assert!(!killed.exists(), "the sweep removed the killed run");
    // The sweep's `daemon stop` ended it; the system may take a moment to say so.
    let deadline = Deadline::after(WATCH);
    while runs_process(daemon).unwrap_or_else(|error| panic!("the system says what runs: {error}"))
    {
        assert!(
            !deadline.passed(),
            "the daemon of the killed run still runs after {WATCH:?}"
        );
        pause_between_tries(LOOK);
    }
    assert_eq!(
        runs(&root),
        [] as [PathBuf; 0],
        "no run is left under the root"
    );
}

#[test]
fn the_runner_reads_the_report_that_the_selftest_writes() {
    let profile = Profile::new("selftest-read");
    let output = profile
        .selftest(&["--checks", "session"])
        .output()
        .unwrap_or_else(|error| panic!("the binary runs: {error}"));
    let run = Ran::of(&output);
    assert_eq!(run.outcome("session"), "passed", "{}", run.said());
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let through_a_shell = format!("Last login: never\n{{not the report\n{printed}");
    for text in [printed.as_str(), through_a_shell.as_str()] {
        let read = ReportRead::read(text)
            .unwrap_or_else(|why| panic!("the runner reads the report: {why}\n{}", run.said()));
        assert!(FORMS.contains(&read.form), "{}", run.said());
        assert_eq!(read.whole, run.report, "the runner keeps the report whole");
        assert_eq!(read.version, env!("CARGO_PKG_VERSION"), "{}", run.said());
        assert_eq!(
            Some(read.identity.as_str()),
            run.report["identity"].as_str()
        );
        assert_eq!(read.outcome, Outcome::Passed, "{}", run.said());
        assert_eq!(read.outcome_of("session"), Some(Outcome::Passed));
        assert_eq!(
            read.outcome_of("hooks"),
            Some(Outcome::Skipped),
            "a check not asked"
        );
        let written: Vec<(String, String)> = run.report["checks"]
            .as_array()
            .unwrap_or_else(|| panic!("the report has its checks: {}", run.said()))
            .iter()
            .map(|check| {
                (
                    check["check"].as_str().unwrap_or_default().to_owned(),
                    check["outcome"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect();
        let read_back: Vec<(String, String)> = read
            .checks
            .iter()
            .map(|check| (check.check.clone(), check.outcome.name().to_owned()))
            .collect();
        assert_eq!(
            read_back, written,
            "every check, in its order and its outcome"
        );
        assert_eq!(
            (read.hook_p99_ms, read.hook_budget_ms),
            (None, None),
            "hooks was not asked"
        );
        assert!(read.left.is_empty(), "{}", run.said());
    }
}

#[test]
fn a_report_holds_no_path_and_no_name_of_the_node() {
    let profile = Profile::new("selftest-names");
    let run = ran(profile.selftest(&["--checks", "session,restart"]));
    assert_eq!(run.outcome("session"), "passed", "{}", run.said());
    assert_eq!(run.outcome("restart"), "passed", "{}", run.said());
    let mut names: Vec<String> = vec![PERSON.to_owned()];
    for folder in [profile.made.folder(), profile.user.as_path()] {
        let text = folder.to_string_lossy().into_owned();
        names.push(text.replace('\\', "/"));
        names.push(text.replace('\\', "\\\\"));
        names.push(text);
    }
    names.push("user \u{e9}t\u{e9}".to_owned());
    for name in ["USER", "USERNAME", "COMPUTERNAME", "HOSTNAME"] {
        if let Ok(value) = std::env::var(name) {
            names.push(value);
        }
    }
    if let Ok(output) = Command::new("hostname").stdin(Stdio::null()).output() {
        names.push(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    let lower = run.line.to_lowercase();
    for name in names.iter().filter(|name| name.chars().count() >= 4) {
        assert!(
            !lower.contains(&name.to_lowercase()),
            "the report names {name:?}: {}",
            run.line
        );
    }
}

#[test]
fn the_start_at_logon_is_taken_back() {
    let var = |name: &str| std::env::var(name).ok();
    let vars = [var(LOGON_VAR), var(ACTIONS_VAR), var(RUNNER_VAR)];
    // The real places of the start at logon: the runner's own profile, and a root of the test.
    let made = Home::new("selftest-logon").unwrap_or_else(|error| panic!("{error}"));
    let root = made.folder().join("root");
    let Some(run) = logon_selftest(vars.each_ref().map(Option::as_deref), &root, ran) else {
        eprintln!(
            "left out: the start at logon is registered only where {LOGON_VAR} is 1 on a runner that GitHub hosts"
        );
        return;
    };
    assert_eq!(run.outcome("logon"), "passed", "{}", run.said());
    assert_eq!(run.outcome("undo"), "passed", "{}", run.said());
    assert_eq!(run.report["outcome"], "passed", "{}", run.said());
    assert_eq!(run.code, Some(0), "{}", run.said());
    assert_eq!(
        run.report["left"],
        Value::Array(Vec::new()),
        "{}",
        run.said()
    );
    assert_eq!(
        run.report["watched"]["before"],
        run.report["watched"]["after"],
        "{}",
        run.said()
    );
    assert_eq!(
        runs(&root),
        [] as [PathBuf; 0],
        "no run is left under the root"
    );
}
