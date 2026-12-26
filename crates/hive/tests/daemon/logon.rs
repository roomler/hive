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
//! The daemon of an entry that ended without a stop comes again with no logon and no command, on the
//! three systems. On Windows, where a process of the entry starts it and not the system, a test holds
//! too that one that was stopped stays away for longer than two minutes.

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive::daemon::holder::{OfTheSystem, harness_above};
use hive::daemon::install::{Entry, Installed as Entered, installed};
use hive::daemon::kept::read_kept;
use hive::daemon::lock::HomeLock;
use hive::daemon::sources::{Variable, pause};
use hive_api::contract::door::API_FILE;

use super::commands::{
    COMMAND_MOST, Harness, Ran, Started, daemon_of, end_daemon, held, hive, is_another, run,
    run_below, until, variable_of,
};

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
        none.code() == Some(0)
            && none.output.contains("hive daemon uninstall ends that") != cfg!(windows),
        "a stop that finds none says that the entry may start one, but on Windows, where none comes: {none:?}"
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

/// In the shell of a session `hive daemon start` and `restart` have the system start the daemon by the
/// entry of the home, so it stands below no harness, and gets no variable of the one that ran the command.
#[test]
fn a_start_in_a_session_goes_through_the_entry_of_the_system() {
    if !allowed() {
        return;
    }
    let home = Installed::new("logon-session");
    let done = run(home.folder(), &["daemon", "install"]);
    assert_eq!(done.code(), Some(0), "{done:?}");
    let stopped = run(home.folder(), &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    let harness = Harness::start();
    for word in ["start", "restart"] {
        let ran = run_below(home.folder(), &["daemon", word], "", Some(harness.id()));
        assert_eq!(ran.code(), Some(0), "{word}: {ran:?}");
        let kept = read_kept(home.folder()).expect("daemon.json reads");
        let daemon = kept.expect("a daemon runs").process;
        assert_eq!(variable_of(daemon, "CLAUDE_PID"), Variable::Unset, "{word}");
        let above = harness_above(daemon, &mut OfTheSystem::default());
        assert_eq!(
            above, None,
            "{word}: the daemon {daemon} stands below no harness"
        );
    }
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

/// What the Task Scheduler says of the task of the home, and Windows of the processes whose command names
/// the home.
#[cfg(windows)]
fn tasks_and_processes(home: &Path) -> String {
    // The names come through the environment, so that the command of this look names no home itself.
    const LOOK: &str = "\
        $task = Get-ScheduledTask -TaskName $env:HIVE_LOOK_TASK -ErrorAction SilentlyContinue; \
        if ($task) { \
            $last = $task | Get-ScheduledTaskInfo; \
            'the task: {0}, its last result 0x{1:X}, its last run {2:o}' -f \
                $task.State, $last.LastTaskResult, $last.LastRunTime \
        } else { 'no task' }; \
        Get-CimInstance Win32_Process | \
            Where-Object { $_.CommandLine -and $_.CommandLine.Contains($env:HIVE_LOOK_HOME) } | \
            ForEach-Object { 'the process {0} of {1} in the session {2}, made {3:o}' -f \
                $_.ProcessId, $_.ParentProcessId, $_.SessionId, $_.CreationDate }";
    let entry = Entry::of(hive(), home).expect("the entry of the home");
    let asked = Command::new("powershell")
        .args(["-NoProfile", "-Command", LOOK])
        .env("HIVE_LOOK_TASK", entry.name())
        .env("HIVE_LOOK_HOME", home)
        .output();
    asked.map_or_else(
        |why| why.to_string(),
        |asked| {
            let said = [asked.stdout, asked.stderr].concat();
            let said = String::from_utf8_lossy(&said);
            said.lines().collect::<Vec<_>>().join("; ")
        },
    )
}

/// What the home says of its daemons and of what starts them, for a test in which no daemon came: a
/// starter that waits for the end of a daemon names its process, and one that pauses names none. On
/// Windows the look tells the starter to start none any more, so it is the last of a test.
fn said(home: &Path) -> String {
    let (kept, held) = (daemon_of(home), held(home));
    #[cfg(windows)]
    let starter = {
        let stands = hive::daemon::again::stands(home);
        let system = tasks_and_processes(home);
        let runs = hive::daemon::again::Starter::of(home).map(|mut starter| {
            let runs = starter.runs();
            runs.map(|runs| (runs.starter, runs.daemon))
        });
        format!(
            "{system}; a starter stands: {stands}, it and the daemon that it waits for: {runs:?}, "
        )
    };
    #[cfg(not(windows))]
    let starter = "";
    // Read at the end, so that it says what came while the others were asked.
    let log = std::fs::read_to_string(home.join("logs").join("daemon.log"));
    format!(
        "{starter}the home is held: {held}, its daemon.json: {kept:?}, its log: {}",
        log.unwrap_or_else(|why| why.to_string())
    )
}

/// Ends the daemon of the entry of a new home by `failure`, and gives after how many looks the home
/// has another one, which answers and which nothing but the system started. Where none came within
/// `looks`, it gives what the home says.
fn comes_again(failure: Failure, looks: u32) -> Result<u32, String> {
    let home = Installed::new("comes-again");
    let done = run(home.folder(), &["daemon", "install"]);
    assert_eq!(done.code(), Some(0), "{done:?}");
    let first = daemon_of(home.folder()).expect("the entry has a daemon");
    match failure {
        Failure::Killed => end_daemon(&first),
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
        daemon_of(home.folder()).is_some_and(|now| is_another(&now, &first))
    });
    let Some(look) = look else {
        return Err(format!(
            "the one before: {first:?}, {}",
            said(home.folder())
        ));
    };
    assert!(
        until(|| run(home.folder(), &["daemon", "status"]).code() == Some(0)),
        "the daemon that came answers"
    );
    Ok(look)
}

/// A daemon that was killed, and one that ended since its home was held and not served, comes again
/// with no logon and no command: systemd, launchd and the starter of the task of Windows start it,
/// seconds after its end.
#[test]
fn a_daemon_that_failed_comes_again() {
    if !allowed() {
        return;
    }
    for failure in [Failure::Killed, Failure::Held] {
        let came = comes_again(failure, 600);
        assert!(
            came.is_ok(),
            "{failure:?}: another daemon comes within a minute: {came:?}"
        );
    }
}

/// A daemon that was stopped on purpose stays away for longer than two minutes, twice the longest pause
/// between two tries, whether it served as the stop came or had failed and was about to be tried again.
/// The next logon starts it. The two run side by side.
#[cfg(windows)]
#[test]
fn a_daemon_that_was_stopped_stays_away_until_the_next_logon() {
    if !allowed() {
        return;
    }
    let started = thread::spawn(starts_by_the_entry);
    let cases = [false, true].map(|failed| thread::spawn(move || stays_away(failed)));
    for case in cases.into_iter().chain([started]) {
        if let Err(why) = case.join() {
            std::panic::resume_unwind(why);
        }
    }
}

/// After a stop, `hive daemon start` and `restart` start the daemon by the entry, so one that is killed
/// after either comes again.
#[cfg(windows)]
fn starts_by_the_entry() {
    let home = Installed::new("by-entry");
    let done = run(home.folder(), &["daemon", "install"]);
    assert_eq!(done.code(), Some(0), "{done:?}");
    let stopped = run(home.folder(), &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    for word in ["start", "restart"] {
        let done = run(home.folder(), &["daemon", word]);
        assert_eq!(done.code(), Some(0), "{word}: {done:?}");
        assert!(
            hive::daemon::again::stands(home.folder()),
            "{word}: a starter waits for the end of the daemon"
        );
        let first = daemon_of(home.folder()).expect("a daemon");
        end_daemon(&first);
        assert!(
            until(
                || daemon_of(home.folder()).is_some_and(|now| is_another(&now, &first))
                    && run(home.folder(), &["daemon", "status"]).code() == Some(0)
            ),
            "{word}: another daemon comes after a kill: {}",
            said(home.folder())
        );
    }
}

/// Stops the daemon of the entry of a new home, or where `failed` says so the tries after it was killed,
/// and holds that the home has none for 130 s, and one after a logon.
#[cfg(windows)]
fn stays_away(failed: bool) {
    const LOOKS: u32 = 1300;

    let home = Installed::new("stays-away");
    let done = run(home.folder(), &["daemon", "install"]);
    assert_eq!(done.code(), Some(0), "{done:?}");
    if failed {
        let kept = read_kept(home.folder()).expect("daemon.json reads");
        end_daemon(&kept.expect("the entry has a daemon"));
        let log = home.folder().join("logs").join("daemon.log");
        assert!(
            until(|| std::fs::read_to_string(&log)
                .is_ok_and(|log| log.contains("Another is started in"))),
            "the starter waits to start another"
        );
    }
    let stopped = run(home.folder(), &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    let kept = || read_kept(home.folder()).expect("daemon.json reads");
    let last = kept();
    for look in 0..LOOKS {
        assert!(
            !held(home.folder()) && kept() == last,
            "a daemon came {} s after the stop, failed before it: {failed}",
            look / 10
        );
        pause(LOOK);
    }
    logon(&home.entry());
    assert!(
        until(|| run(home.folder(), &["daemon", "status"]).code() == Some(0)),
        "the next logon starts the daemon"
    );
    // The daemon needs nothing of the process of its task, not in the job of the task either.
    let daemon = kept().expect("the daemon of the logon");
    let asked = Command::new("powershell")
        .args(["-NoProfile", "-Command"])
        .arg(format!(
            "(Get-CimInstance Win32_Process -Filter 'ProcessId={}').ParentProcessId",
            daemon.process
        ))
        .output()
        .expect("powershell runs");
    let starter = String::from_utf8_lossy(&asked.stdout).trim().parse();
    // It runs since before the daemon that it started.
    let starter = starter.expect("the process that started the daemon");
    assert!(
        super::commands::end_process(starter, daemon.started_at),
        "the starter runs"
    );
    pause(Duration::from_secs(2));
    let status = run(home.folder(), &["daemon", "status"]);
    assert_eq!(status.code(), Some(0), "the daemon runs on: {status:?}");
    assert_eq!(kept(), Some(daemon));
}

/// PROBE, never merged: the homes of the red test and the one that goes beside it, round after round. The
/// first rounds have one of each, as the queue has them, and the later ones four.
#[cfg(windows)]
#[test]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
fn probe_rounds() {
    use super::commands::says;

    if !allowed() {
        return;
    }
    let began = std::time::Instant::now();
    let mut round = 0;
    let mut red = 0;
    while began.elapsed() < Duration::from_secs(540) {
        round += 1;
        let pairs = if round <= 8 { 1 } else { 4 };
        let mut cases = Vec::new();
        for _ in 0..pairs {
            cases.push(thread::spawn(|| {
                starts_by_the_entry();
                Ok(0)
            }));
            cases.push(thread::spawn(|| {
                comes_again(Failure::Killed, 200)
                    .map_err(|said| format!("Killed: {said}"))
                    .and_then(|_| {
                        comes_again(Failure::Held, 200).map_err(|said| format!("Held: {said}"))
                    })
            }));
        }
        for case in cases {
            match case.join() {
                Ok(Ok(_)) => {}
                Ok(Err(said)) => {
                    red += 1;
                    says(&format!("round {round} RED {said}"));
                }
                Err(why) => {
                    red += 1;
                    let why = why.downcast_ref::<String>().cloned();
                    says(&format!("round {round} RED by the entry: {why:?}"));
                }
            }
        }
        says(&format!("round {round} of {pairs} done, {red} red so far"));
    }
}
