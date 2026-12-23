//! The start at logon, on the system the test runs on: install, a logon simulated by the start that
//! the system's own tool gives, a scenario through the command line, and uninstall. The test runs
//! on the runners of the three systems in the workflow of the merge queue; the log off and on of
//! the checklist is the person's sitting on each system.
//!
//! These tests register an entry with the system: a task of the Task Scheduler, an agent of
//! launchd or a unit of systemd. So they run only where the variable [`LOGON_VAR`] is `1`, which
//! the job of the merge queue sets on its runners and nobody sets on a machine of their own:
//! without it each test passes at once and touches nothing. Each test uninstalls what it installed,
//! also where it fails ([`Installed`]).

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;

use hive::daemon::install::{Entry, Installed as Entered, installed};
use hive::daemon::kept::read_kept;
use hive_api::contract::door::API_FILE;

use super::commands::{COMMAND_MOST, Ran, Started, held, hive, run, until};

/// The variable that lets these tests register entries with the system.
pub(crate) const LOGON_VAR: &str = "HIVE_LOGON_TESTS";

/// Whether this run may register entries with the system.
fn allowed() -> bool {
    std::env::var_os(LOGON_VAR).is_some_and(|value| value == "1")
}

/// A home whose entry the test installs: its drop uninstalls the entry, before the home stops its
/// daemon and goes.
struct Installed {
    home: Started,
}

impl Installed {
    /// A new home of the test.
    fn new(word: &str) -> Self {
        Self {
            home: Started::new(word),
        }
    }

    /// The folder of the home.
    fn folder(&self) -> &Path {
        &self.home.folder
    }

    /// The entry of the home, as `install` names it.
    fn entry(&self) -> Entry {
        Entry::of(hive(), self.folder()).expect("the entry of the home of the test")
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        let _ = run(self.folder(), &["daemon", "uninstall"]);
    }
}

/// Runs `hive <words>` in `home` with `input` on its standard input, bounded as [`run`] is, and
/// with a `USERDOMAIN` that is the domain of no account, as a session of OpenSSH on Windows has the
/// workgroup there: Hive takes no user from a variable.
fn run_with(home: &Path, words: &[&str], input: &str) -> Ran {
    let mut child = Command::new(hive())
        .args(words)
        .env(hive::daemon::home::HOME_VAR, home)
        .env("USERDOMAIN", "NO-SUCH-DOMAIN")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|why| panic!("hive {} does not start: {why}", words.join(" ")));
    let mut stdin = child.stdin.take().expect("the pipe of the input");
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    let mut out = child.stdout.take().expect("the pipe of the output");
    let mut err = child.stderr.take().expect("the pipe of the errors");
    let (done, ends) = mpsc::channel();
    thread::spawn(move || {
        let mut output = String::new();
        let mut errors = String::new();
        let _ = out.read_to_string(&mut output);
        let _ = err.read_to_string(&mut errors);
        let _ = done.send((output, errors));
    });
    let Ok((output, errors)) = ends.recv_timeout(COMMAND_MOST) else {
        let _ = child.kill();
        let _ = child.wait();
        panic!(
            "hive {} did not end within {COMMAND_MOST:?}",
            words.join(" ")
        );
    };
    super::commands::note(home);
    let status = child.wait().expect("the command ended");
    Ran {
        status,
        output,
        errors,
    }
}

/// Starts the entry of the home as the system starts it at logon, with the system's own tool.
fn logon(entry: &Entry) {
    let name = entry.name();
    #[cfg(windows)]
    let started = Command::new("schtasks")
        .args(["/Run", "/TN", &name])
        .output();
    #[cfg(target_os = "macos")]
    let started = {
        let uid = Command::new("id").arg("-u").output().expect("id runs");
        let uid = String::from_utf8_lossy(&uid.stdout).trim().to_owned();
        Command::new("launchctl")
            .args(["kickstart", &format!("gui/{uid}/{name}")])
            .output()
    };
    #[cfg(target_os = "linux")]
    let started = Command::new("systemctl")
        .args(["--user", "start", &format!("{name}.service")])
        .output();
    let started = started.expect("the tool of the system runs");
    assert!(
        started.status.success(),
        "the system starts the entry {name}: {}",
        String::from_utf8_lossy(&started.stderr)
    );
}

/// Whether the system has any entry of the home: the task, the agent's file or the unit's file.
fn has_entry(entry: &Entry) -> bool {
    !matches!(installed(entry), Ok(Entered::No))
}

#[test]
fn install_starts_the_daemon_and_a_scenario_runs_through_the_command_line() {
    if !allowed() {
        return;
    }
    let home = Installed::new("logon");
    let entry = home.entry();
    let first = run_with(home.folder(), &["daemon", "install"], "");
    assert_eq!(
        first.code(),
        Some(0),
        "install is done, whatever USERDOMAIN holds: {first:?}"
    );
    assert!(
        first.output.contains(&entry.name()),
        "install names its entry: {first:?}"
    );
    assert!(has_entry(&entry), "the system has the entry");
    let status = run(home.folder(), &["daemon", "status"]);
    assert_eq!(
        status.code(),
        Some(0),
        "install starts the daemon now: {status:?}"
    );
    // What the Task Scheduler gives back of the task is the task as it would be written, so that a
    // second install leaves it as it is: with the least rights, and for its user to change.
    #[cfg(windows)]
    {
        use hive::daemon::install::windows::{Found, Standing, standing, task, user};

        let found = task(&entry.name()).expect("the Task Scheduler answers");
        let Found::Task(task) = found else {
            panic!("the task stands: {found:?}");
        };
        let user = user().expect("Windows names the user");
        assert_eq!(
            standing(&task, &entry, &user),
            Standing::Right,
            "{task:?} {user:?}"
        );
        assert!(!task.xml.contains("HighestAvailable"), "{task:?}");
    }
    let again = run(home.folder(), &["daemon", "install"]);
    assert_eq!(again.code(), Some(0), "install is done twice: {again:?}");
    // The logon, as the system's own start of the entry stands for it.
    let stopped = run(home.folder(), &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    assert!(!held(home.folder()), "no daemon runs before the logon");
    let none = run(home.folder(), &["daemon", "stop"]);
    assert!(
        none.code() == Some(0) && none.output.contains("hive daemon uninstall ends that"),
        "a stop that finds none says that the entry may start one: {none:?}"
    );
    logon(&entry);
    assert!(
        until(|| run(home.folder(), &["daemon", "status"]).code() == Some(0)),
        "the entry starts the daemon at the logon"
    );
    let kept = read_kept(home.folder())
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    for hook in [
        r#"{"hook_event_name":"SessionStart","session_id":"logon","cwd":"/work/shop","source":"startup"}"#,
        r#"{"hook_event_name":"SubagentStart","session_id":"logon","agent_id":"a1","agent_type":"Explore"}"#,
    ] {
        let hooked = run_with(home.folder(), &["hook", "claude-code"], hook);
        assert_eq!(hooked.code(), Some(0), "the hook is taken: {hooked:?}");
    }
    let tree = run(home.folder(), &["tree"]);
    assert_eq!(tree.code(), Some(0), "the tree is read: {tree:?}");
    assert!(
        tree.output.contains("explore"),
        "the daemon that the logon started took the hooks: {tree:?}"
    );
    let uninstalled = run(home.folder(), &["daemon", "uninstall"]);
    assert_eq!(uninstalled.code(), Some(0), "{uninstalled:?}");
    assert!(!held(home.folder()), "uninstall stops the daemon");
    assert!(
        !home.folder().join(API_FILE).exists(),
        "the stopped daemon took its api.json"
    );
    assert_eq!(
        read_kept(home.folder()).expect("daemon.json reads"),
        Some(kept),
        "uninstall leaves the files of the home"
    );
}

#[test]
fn uninstall_leaves_no_entry() {
    if !allowed() {
        return;
    }
    let home = Installed::new("unlogon");
    let entry = home.entry();
    let none = run(home.folder(), &["daemon", "uninstall"]);
    assert_eq!(
        none.code(),
        Some(0),
        "uninstall where nothing is installed is done: {none:?}"
    );
    let installed = run(home.folder(), &["daemon", "install"]);
    assert_eq!(installed.code(), Some(0), "{installed:?}");
    assert!(has_entry(&entry), "the system has the entry");
    let first = run(home.folder(), &["daemon", "uninstall"]);
    assert_eq!(first.code(), Some(0), "{first:?}");
    let again = run(home.folder(), &["daemon", "uninstall"]);
    assert_eq!(again.code(), Some(0), "uninstall is done twice: {again:?}");
    assert!(
        !has_entry(&entry),
        "no task, agent file or unit file is left"
    );
    #[cfg(windows)]
    {
        let queried = Command::new("schtasks")
            .args(["/Query", "/TN", &entry.name()])
            .output()
            .expect("schtasks runs");
        assert!(
            !queried.status.success(),
            "the Task Scheduler has no task of the entry"
        );
    }
    #[cfg(target_os = "linux")]
    {
        let unit = Command::new("systemctl")
            .args(["--user", "cat", &format!("{}.service", entry.name())])
            .output()
            .expect("systemctl runs");
        assert!(!unit.status.success(), "systemd has no unit of the entry");
    }
    assert!(!held(home.folder()), "no daemon runs");
    assert!(
        home.folder().join("logs").is_dir() && home.folder().join("daemon.json").is_file(),
        "the data and the logs of the home stay"
    );
}
