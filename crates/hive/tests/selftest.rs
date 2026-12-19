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
//! starts Claude Code: the selftest plays its session through the hooks that its setup wrote.
//!
//! **The start at logon.** No run of these tests asks for the check `logon` but
//! [`the_start_at_logon_is_taken_back`], which registers a real entry with the system and runs only
//! where B14's `HIVE_LOGON_TESTS` is `1` on a runner that GitHub hosts and throws away after the
//! job ([`logon_allowed`]), through [`logon_selftest`], the one way of a test to such a run.
//! Everywhere else it makes no command, says that it is left out and passes.
//!
//! **The time of a hook.** The check `hooks` holds Hive's share of a call within its budget, and a
//! hundred calls within its bound of 120 s. Both are times of the machine: a runner that GitHub
//! hosts starts a process slower than a node (B12's test of the budget holds no share there), and a
//! machine that other work loads may not fit the calls in the bound (on a machine of 32 threads at a
//! load of about 25, 76 calls fit). The budget is held by B12's test of it and on the real nodes. So
//! here `hooks` may fail by time alone, the share over its budget or the calls cut at its bound,
//! where every call made ended with 0 and, for the share, the tree holds every call
//! ([`failed_by_time_alone`]), and the test says so with the numbers; any other failure of it fails
//! the test, and every other check must pass and nothing may be left.
//!
//! **Its bound.** A run of the default checks may take up to its `--within` of 240 s: `hooks` has
//! 120 s and `restart` 60 s, and each starts only where that much is left. A profile of nextest
//! that stops a test sooner stops this one on a slow machine.
//!
//! **The report as the runner reads it.** The node runner reads the report through a reader of its
//! own, [`hive_testkit::nodes::report`], since the kit is never a dependency of the binary.
//! [`the_runner_reads_the_report_that_the_selftest_writes`] holds that it reads what a real run
//! printed, with lines of a shell before it, as the selftest wrote it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

use hive::daemon::kept::{KEPT_FILE, read_kept};
use hive::selftest::prefix::{MARKER, ROOT_NAME, RUN};
use hive::selftest::process::runs as runs_process;
use hive::selftest::steps::DOWN_CALLS;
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

/// The longest wait of a test for a run that it watches to reach a step.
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

/// A folder of a user that a test makes, under a home of the kit, with the folders that a profile
/// of each system has, empty, and a folder beside it in which the binary runs.
struct Profile {
    made: Home,
    user: PathBuf,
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
        Self { made, user }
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
        ]
    }

    /// `hive selftest --json` and `words`, in this profile alone.
    fn selftest(&self, words: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .arg("selftest")
            .arg("--json")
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

    /// Every path under the folder of the user.
    fn listed(&self) -> hive_testkit::nodes::files::Listing {
        list(&self.user, &[]).unwrap_or_else(|error| panic!("the profile lists: {error}"))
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

/// Waits within [`WATCH`] until a run under `root` has a daemon up, by the file of its API in its
/// home, while `child` runs. It fails where the child ended first or the wait passed.
fn wait_for_a_daemon(root: &Path, child: &mut Child) -> PathBuf {
    let deadline = Deadline::after(WATCH);
    loop {
        if let Some(run) = runs(root)
            .into_iter()
            .find(|run| run.join(MARKER).is_file() && run.join("home").join(KEPT_FILE).is_file())
        {
            return run;
        }
        if let Ok(Some(status)) = child.try_wait() {
            panic!("the selftest ended before its daemon was up: {status}");
        }
        assert!(
            !deadline.passed(),
            "no run under the root had a daemon up within {WATCH:?}"
        );
        pause_between_tries(LOOK);
    }
}

/// Whether the check `hooks` of `report` failed by the time of the machine alone: every call made
/// ended with 0, and either fewer calls were made than asked within its bound, or Hive's share was
/// over its budget while the tree held every call. A call that did not end, or a tree that misses
/// a call, is no failure of time, and neither is any other failure of the check.
fn failed_by_time_alone(report: &Value) -> bool {
    let check = report["checks"]
        .as_array()
        .and_then(|checks| checks.iter().find(|each| each["check"] == "hooks"));
    let outcome = check.and_then(|hooks| hooks["outcome"].as_str());
    let said = check
        .and_then(|hooks| hooks["said"].as_str())
        .unwrap_or_default();
    let count = |name: &str| report["hooks"][name].as_u64();
    let calls = count("calls");
    let all_ended = calls.is_some() && count("ended") == calls;
    let all_in_tree = calls.is_some() && count("in_tree") == calls;
    let cut = said.ends_with(" calls were made within the time of the check");
    let share = said.starts_with("Hive's share of a call")
        && said.ends_with(" ms")
        && said.contains(", over its budget of ");
    outcome == Some("failed") && all_ended && (cut || (share && all_in_tree))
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
            "hooks": { "calls": calls, "ended": ended, "in_tree": in_tree },
        })
    };
    let cut = "62 of 100 calls were made within the time of the check";
    let share = "Hive's share of a call of PostToolUse was 81 ms at the 99th percentile, over its budget of 50 ms";
    let not_ended = "1 of 55 calls did not end with 0 within their bound: the handler ended with 1";
    let tree = "the tree holds 0 of the 62 calls: it was not read";
    for (said, calls, ended, in_tree, by_time) in [
        (cut, 62, 62, 62, true),
        (share, 100, 100, 100, true),
        (cut, 62, 55, 0, false),
        (cut, 62, 61, 62, false),
        (share, 100, 99, 99, false),
        (share, 100, 100, 99, false),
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
    for check in ["setup", "session", "restart", "undo"] {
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
    assert_eq!(run.outcome("doctor"), "not_run", "{}", run.said());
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
}

#[test]
fn a_killed_selftest_is_swept_by_the_next() {
    let profile = Profile::new("selftest-killed");
    let root = profile.root();
    let mut first = Started(
        profile
            .selftest(&["--checks", "session"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| panic!("the binary starts: {error}")),
    );
    let killed = wait_for_a_daemon(&root, &mut first.0);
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
