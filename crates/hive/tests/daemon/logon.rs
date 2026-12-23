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
//!
//! The daemon of an entry that ended without a stop comes again by the system alone. A test holds it
//! on macOS and Linux. Which ends of a program the Task Scheduler of Windows takes for a failure, its
//! pages do not say, so there a test measures it and holds nothing: it writes one line for each case,
//! which begins with `MEASURED-TASK`, into the log of the job.

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive::daemon::install::{Entry, Installed as Entered, installed};
use hive::daemon::kept::read_kept;
use hive::daemon::lock::HomeLock;
use hive::daemon::sources::pause;
use hive_api::contract::door::API_FILE;

use super::commands::{COMMAND_MOST, Ran, Started, end_process, held, hive, run, until};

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
    assert!(
        !stopped.output.contains("hive daemon uninstall ends that"),
        "a stop that stopped the daemon says nothing of another: {stopped:?}"
    );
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

/// How the daemon of an entry ends without a stop.
#[derive(Clone, Copy, Debug)]
enum Failure {
    /// It is killed, as one that crashes.
    Killed,
    /// It ends with 1, since another process holds its home and no daemon of the home answers.
    Held,
}

/// The pause between two looks of [`comes_again`].
const LOOK: Duration = Duration::from_millis(100);

/// Ends the daemon of the entry of a new home by `failure`, and gives after how many looks the home
/// has another one, which answers and which nothing but the system started: `None` where none came
/// within `looks`.
fn comes_again(failure: Failure, looks: u32) -> Option<u32> {
    let home = Installed::new("comes-again");
    let process = || {
        let kept = read_kept(home.folder()).ok().flatten();
        kept.map(|kept| kept.process)
    };
    let done = run(home.folder(), &["daemon", "install"]);
    assert_eq!(done.code(), Some(0), "{done:?}");
    let first = process().expect("the entry has a daemon");
    match failure {
        Failure::Killed => end_process(first),
        Failure::Held => {
            let stopped = run(home.folder(), &["daemon", "stop"]);
            assert_eq!(stopped.code(), Some(0), "{stopped:?}");
            let _lock = HomeLock::take(home.folder()).expect("the lock of the home");
            logon(&home.entry());
            let log = home.folder().join("logs").join("daemon.log");
            assert!(
                until(|| std::fs::read_to_string(&log)
                    .is_ok_and(|log| log.contains("no daemon of the home answers"))),
                "the daemon of the entry says why it ends"
            );
        }
    }
    let look = (1..=looks).find(|_| {
        pause(LOOK);
        process().is_some_and(|process| process != first)
    })?;
    assert!(
        until(|| run(home.folder(), &["daemon", "status"]).code() == Some(0)),
        "the daemon that came answers"
    );
    Some(look)
}

/// A daemon that was killed, and one that ended since its home was held and not served, comes again
/// with no logon and no command: systemd and launchd start it, seconds after its end.
#[cfg(not(windows))]
#[test]
fn the_system_starts_a_daemon_again_that_failed() {
    if !allowed() {
        return;
    }
    for failure in [Failure::Killed, Failure::Held] {
        assert!(
            comes_again(failure, 600).is_some(),
            "{failure:?}: the system starts a daemon within a minute"
        );
    }
}

/// How often a test of Windows looks: for two and a half minutes, where a task waits a minute before
/// it starts again.
#[cfg(windows)]
const LOOKS: u32 = 1500;

/// What starts a task as its registration ends, as the logon does not in a test.
#[cfg(windows)]
const REGISTERED: &str = "<RegistrationTrigger><Enabled>true</Enabled></RegistrationTrigger>";

/// The same, and each minute from then on.
#[cfg(windows)]
const EACH_MINUTE: &str = "<RegistrationTrigger><Repetition><Interval>PT1M</Interval></Repetition><Enabled>true</Enabled></RegistrationTrigger>";

/// Registers a task with the settings of an entry whose program notes that it started and ends with
/// `code`, and says when it started within [`LOOKS`] and what the Task Scheduler gives as its last
/// result. `trigger` starts it, and where there is none, `schtasks /Run`.
#[cfg(windows)]
fn starts_of(code: i32, trigger: Option<&str>) -> String {
    use hive::daemon::install::windows::{task_xml, user};

    let home = Installed::new("ends-with");
    let entry = home.entry();
    let user = user().expect("Windows names the user");
    let mut xml = task_xml(&entry, &user.sid);
    let words = format!("/d /c echo x&gt;&gt;starts&amp; exit {code}");
    for (element, holds) in [
        ("Triggers", trigger.unwrap_or_default()),
        ("Command", "cmd.exe"),
        ("Arguments", &words),
    ] {
        let (open, close) = (format!("<{element}>"), format!("</{element}>"));
        let (before, rest) = xml.split_once(&open).expect("the element begins");
        let (_, after) = rest.split_once(&close).expect("the element ends");
        xml = format!("{before}{open}{holds}{close}{after}");
    }
    let file = home.folder().join("task.xml");
    let bytes: Vec<u8> = std::iter::once(0xfeff)
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    std::fs::write(&file, bytes).expect("the file of the task is written");
    let tool = |words: &[&str]| {
        let ran = Command::new("schtasks").args(words).output();
        let ran = ran.expect("schtasks runs");
        let (output, errors) = (&ran.stdout, &ran.stderr);
        assert!(
            ran.status.success(),
            "schtasks {words:?}: {}",
            String::from_utf8_lossy(errors)
        );
        String::from_utf8_lossy(output).into_owned()
    };
    let (name, file) = (entry.name(), file.to_string_lossy());
    tool(&["/Create", "/XML", &file, "/TN", &name, "/F"]);
    if trigger.is_none() {
        logon(&entry);
    }
    let mut at = Vec::new();
    for look in 0..LOOKS {
        let notes = std::fs::read_to_string(home.folder().join("starts")).unwrap_or_default();
        while at.len() < notes.lines().count() {
            at.push(look / 10);
        }
        pause(LOOK);
    }
    let said = tool(&["/Query", "/TN", &name, "/V", "/FO", "LIST"]);
    let last: Vec<&str> = said
        .lines()
        .filter(|line| line.starts_with("Last Result") || line.starts_with("Status"))
        .collect();
    format!("{} starts, after about {at:?} s; {last:?}", at.len())
}

/// Writes what the Task Scheduler does after the end of a program: for the daemon of an entry, killed
/// or ended since its home was held, and for a program that ends with a code, which a trigger or the
/// tool of the system started. The cases run side by side, and none of them fails the test.
#[cfg(windows)]
#[test]
fn what_the_task_scheduler_starts_again_is_measured() {
    if !allowed() {
        return;
    }
    let mut cases = Vec::new();
    for failure in [Failure::Killed, Failure::Held] {
        let case = thread::spawn(move || match comes_again(failure, LOOKS) {
            Some(look) => format!("another daemon after about {} s", look / 10),
            None => "no other daemon".to_owned(),
        });
        cases.push((format!("the daemon of an entry, {failure:?}"), case));
    }
    // A clean end, an end with 1, the general error of Windows, and a program that read what it may
    // not, as in a crash.
    for code in [
        0,
        1,
        0x8000_4005_u32.cast_signed(),
        0xc000_0005_u32.cast_signed(),
    ] {
        for (starter, trigger) in [("the tool", None), ("a trigger", Some(REGISTERED))] {
            let case = thread::spawn(move || starts_of(code, trigger));
            cases.push((
                format!("{starter}, a program that ends with {code:#x}"),
                case,
            ));
        }
    }
    let case = thread::spawn(move || starts_of(1, Some(EACH_MINUTE)));
    cases.push((
        "a trigger each minute, a program that ends with 0x1".to_owned(),
        case,
    ));
    for (case, runs) in cases {
        let found = runs.join().unwrap_or_else(|why| {
            let plain = why.downcast_ref::<&str>().copied();
            let why = why.downcast_ref::<String>().map(String::as_str);
            format!("not measured: {}", why.or(plain).unwrap_or("no word"))
        });
        // The handle itself, since what a test that passes prints by a macro is not shown.
        let _ = writeln!(std::io::stderr(), "MEASURED-TASK {case}: {found}");
    }
}
