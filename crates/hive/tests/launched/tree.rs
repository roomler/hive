//! A stop leaves no process of a launched session's tree, on the three systems, and ends the tree
//! politely before it ends it hard.
//!
//! A helper of this file ([`keeper`]) plays the keeper of a session: it holds its own process as
//! the keeper does, starts a harness in the tree, and ends the tree when the test asks. The fake
//! harness plays a script that starts an orphan, a process that leaves its parent and runs on, as
//! a process that a tool call puts in the background does, and then waits for a follow-up that
//! never comes, so the harness still runs when the tree ends. Another helper ([`harness`]) plays a
//! harness that ends as its input closes, as it is asked to, or by a hard end alone. The test
//! starts the keeper without a console, as the daemon starts a keeper, and holds that no process
//! of the tree runs once the end gave back.

use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use hive::daemon::launched::start::Start;
use hive::daemon::launched::tree::{Bounds, hold_this_process};
use hive::daemon::sources::SystemClock;
use hive_core::clock::Clock as _;
use hive_testkit::fake::args::{DIALECT, HOME, VARIABLES};
use hive_testkit::fake::install::Folder;
use hive_testkit::fake::orphan::{Orphans, runs};
#[cfg(unix)]
use hive_testkit::fake::orphan::{file, stay};
use hive_testkit::fake::script::{Awaited, SCRIPT, Script, Step, Timed};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;

/// The variable that makes [`keeper`] play the keeper, with the folder of the installed harness.
const ROLE: &str = "HIVE_LAUNCHED_TREE_KEEPER";

/// The name of [`keeper`] among the tests of the executable.
const HELPER: &str = "tree::keeper";

/// The variable that names the harness that [`keeper`] starts: the fake harness where it is not
/// set, else the way of [`harness`] and the file that it writes once it is ready, as
/// `deaf:<file>`.
const KIND: &str = "HIVE_LAUNCHED_TREE_KIND";

/// The variable that makes [`harness`] play a harness, as [`KIND`] names it.
const HARNESS_ROLE: &str = "HIVE_LAUNCHED_TREE_HARNESS";

/// The name of [`harness`] among the tests of the executable.
const HARNESS_HELPER: &str = "tree::harness";

/// The harness's id of the session that the harness plays.
pub(crate) const SESSION: &str = "orchard-session";

/// What the keeper says before the id of the harness's process.
const HARNESS: &str = "the harness runs as ";

/// The line by which a test asks the keeper what was left behind in the tree, and what the keeper says before it.
const LEFT: &str = "left behind in the tree: ";

/// What the keeper says before how the end went: `whole`, how the harness ended and how long the
/// end took, or the error.
const ENDED: &str = "the tree ended: ";

/// The bound of each wait of a test: a line of the keeper, an orphan, the end of a process.
pub(crate) const WAIT: Duration = Duration::from_secs(60);

/// The grace of the end in the keeper of the tests, in milliseconds.
const GRACE: u64 = 2_000;

/// The bounds of the end in the keeper of the tests: the grace, then twenty seconds.
fn bounds() -> Bounds {
    let millis = |millis| hive_core::time::Duration::from_millis(millis).expect("a duration");
    Bounds {
        grace: millis(GRACE),
        hard: millis(20_000),
    }
}

/// The variable by which [`keeper`] stands as it writes down which process the harness is, until a line of the test.
const STANDS: &str = "HIVE_LAUNCHED_TREE_STANDS";

/// What it says before the error with which the harness did not start.
const STARTED: &str = "the start gave: ";

/// The line at which it cannot write that down.
const CANNOT: &str = "cannot";

/// A program of the tests below, which plays the keeper of a session over the harness installed
/// in the folder that its variable names, or over [`harness`] as [`KIND`] names it. Without its
/// variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn keeper() {
    let Some(installed) = std::env::var_os(ROLE) else {
        return;
    };
    let holder = hold_this_process().unwrap_or_else(|error| panic!("the keeper holds: {error}"));
    let set = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    let (program, args, remove, set) = if let Ok(kind) = std::env::var(KIND) {
        (
            std::env::current_exe().expect("the path of the test executable"),
            vec![HARNESS_HELPER, "--exact", "--ignored"],
            vec![ROLE, KIND],
            vec![set(HARNESS_ROLE, &kind)],
        )
    } else {
        (
            hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}")),
            vec!["--session-id", SESSION],
            VARIABLES.to_vec(),
            vec![
                set(HOME, installed.to_str().expect("a folder of text")),
                set(DIALECT, "native"),
            ],
        )
    };
    let owned = |texts: Vec<&str>| texts.into_iter().map(str::to_owned).collect::<Vec<_>>();
    let nothing = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let start = Start {
        program: &program,
        args: &owned(args),
        dir: &std::env::current_dir().expect("a working folder"),
        remove: &owned(remove),
        set: &set,
        errors: File::options()
            .write(true)
            .open(nothing)
            .expect("the null device"),
    };
    let stands = |id| {
        let mut line = String::new();
        if std::env::var_os(STANDS).is_some() {
            say(&format!("{HARNESS}{id}"));
            let _ = std::io::stdin().read_line(&mut line);
        }
        if line.trim() == CANNOT {
            return Err(std::io::Error::other(CANNOT));
        }
        Ok(())
    };
    let started = holder.start(start, &stands);
    if std::env::var_os(STANDS).is_some() {
        let error = started.as_ref().err().map(ToString::to_string);
        say(&format!("{STARTED}{}", error.unwrap_or_default()));
        // The test looks at what is left before this process ends.
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    let mut tree = started.unwrap_or_else(|error| panic!("the keeper starts the harness: {error}"));
    let mut output = tree.harness().stdout.take().expect("the output");
    std::thread::spawn(move || std::io::copy(&mut output, &mut std::io::sink()));
    // Held open, so that the harness waits for its follow-up, until the end closes it.
    let input = tree.harness().stdin.take();
    say(&format!("{HARNESS}{}", tree.id()));
    // The test's line, or the end of its input where the test ended, asks for the end.
    let mut line = String::new();
    loop {
        line.clear();
        let _ = std::io::stdin().read_line(&mut line);
        if line.trim() != LEFT.trim() {
            break;
        }
        let left = tree.left_behind();
        let left = left.map_or_else(|error| error.to_string(), |left| left.to_string());
        say(&format!("{LEFT}{left}"));
    }
    let began = SystemClock.now();
    let ended = tree.end(input, &SystemClock, bounds());
    let took = SystemClock
        .now()
        .since(began)
        .map_or(0, hive_core::time::Duration::as_millis);
    say(&format!(
        "{ENDED}{}",
        ended.map_or_else(
            |error| error.to_string(),
            |status| format!("whole, {}, {took} ms", how(status.as_ref()))
        )
    ));
    // It runs on until the test lets it go: on Windows its own end ends its job, and with it
    // whatever the end left, which the test would then not see.
    let _ = std::io::stdin().read_line(&mut line);
}

/// How a harness ended, as the keeper says it: `signal <n>` where a signal ended it, else
/// `code <n>`.
fn how(status: Option<&std::process::ExitStatus>) -> String {
    #[cfg(unix)]
    if let Some(signal) = status.and_then(std::os::unix::process::ExitStatusExt::signal) {
        return format!("signal {signal}");
    }
    match status.and_then(std::process::ExitStatus::code) {
        Some(code) => format!("code {code}"),
        None => "unknown".to_owned(),
    }
}

/// A program of the tests below, which plays a harness that writes its file once it is ready and
/// reads its input to the end. As `polite:<file>` it lets `SIGTERM` be and ends with the code 7
/// once its input closes; as `deaf:<file>` it runs on once its input closes and ends as `SIGTERM`
/// asks it to; as `stubborn:<file>` it does neither, so that a hard end alone ends it within a
/// minute. The other ways start processes or are what they start. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn harness() {
    let Ok(kind) = std::env::var(HARNESS_ROLE) else {
        return;
    };
    let (way, file) = kind.split_once(':').expect("a way and a file");
    if way != "deaf" {
        let_sigterm_be();
    }
    match way {
        "breeder" => return breed(),
        "sleeper" => return sleep_a_minute(),
        "breeding" => start_the_breeder(),
        "serving" => serve(),
        "serving-and-left" => {
            serve();
            leave_by_a_shell();
        }
        #[cfg(unix)]
        "stayer" => panic!("{}", stay(Path::new(file))),
        #[cfg(unix)]
        "between" => return start_the_stayer(Path::new(file)),
        #[cfg(unix)]
        "leaving" => leave(Path::new(file)),
        #[cfg(target_os = "macos")]
        "line" => start_a_line(&beside(file, LINE)),
        #[cfg(target_os = "macos")]
        "root" => start_as_root(&beside(file, ROOT)),
        _ => {}
    }
    std::fs::write(file, b"ready").expect("the harness says that it is ready");
    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
    if way == "polite" {
        std::process::exit(7);
    }
    // Longer than any end of a test takes, and not for ever: a keeper that is killed ends nothing.
    sleep_a_minute();
}

/// Lets `SIGTERM` be, on Linux and macOS.
#[cfg_attr(
    unix,
    allow(
        unsafe_code,
        reason = "signal, the call of the system that sets what a signal does, which the standard library does not give"
    )
)]
fn let_sigterm_be() {
    #[cfg(unix)]
    // SAFETY: the call sets the action of one signal to the system's own `SIG_IGN`.
    unsafe {
        libc::signal(libc::SIGTERM, libc::SIG_IGN);
    }
}

/// The variable that makes [`breakaway`] play a keeper in a job that lets its processes go.
#[cfg(windows)]
const BREAKAWAY_ROLE: &str = "HIVE_LAUNCHED_TREE_BREAKAWAY";

/// The name of [`breakaway`] among the tests of the executable.
#[cfg(windows)]
const BREAKAWAY_HELPER: &str = "tree::breakaway";

/// What [`breakaway`] says before whether its child broke away: `started` or `refused`.
#[cfg(windows)]
const BROKE: &str = "the breakaway was ";

/// A program of the tests below, which runs in a job that lets a process break away, holds its
/// own process as the keeper does, and starts a child that asks to break away from its jobs.
/// Without its variable it passes at once.
#[cfg(windows)]
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn breakaway() {
    use std::os::windows::process::CommandExt as _;
    if std::env::var_os(BREAKAWAY_ROLE).is_none() {
        return;
    }
    in_a_job_that_lets_go();
    let _holder = hold_this_process().unwrap_or_else(|error| panic!("the keeper holds: {error}"));
    let mut command =
        Command::new(std::env::current_exe().expect("the path of the test executable"));
    command
        .args([HARNESS_HELPER, "--exact", "--ignored"])
        .env_remove(BREAKAWAY_ROLE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB);
    match command.spawn() {
        Ok(mut child) => {
            let _ = child.kill();
            say(&format!("{BROKE}started"));
        }
        Err(error) => say(&format!("{BROKE}refused: {error}")),
    }
}

/// Puts this process in a new job that lets a process break away.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make a job object and put this process in it, which the standard library does not give"
)]
fn in_a_job_that_lets_go() {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: the call takes no attributes and no name, and gives a handle or null. The handle is
    // never closed: the job lives as long as this process.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    assert!(!job.is_null(), "{}", std::io::Error::last_os_error());
    // SAFETY: the information is plain data, of which all zeros is a value.
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK;
    let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).expect("a size");
    // SAFETY: the handle is open, and the information is a place of its own of that size.
    let limited = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size,
        )
    };
    assert_ne!(limited, 0, "{}", std::io::Error::last_os_error());
    // SAFETY: both handles are open; the handle of this process needs no close.
    let took = unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) };
    assert_ne!(took, 0, "{}", std::io::Error::last_os_error());
}

/// Writes one line on the standard output of the keeper.
fn say(line: &str) {
    let mut output = std::io::stdout();
    let _ = writeln!(output, "{line}");
    let _ = output.flush();
}

/// A keeper that a test started, with what it said. It is killed as it is dropped, whatever the
/// test asserts.
struct Keeper {
    child: Child,
    input: Option<ChildStdin>,
    said: Receiver<String>,
}

impl Keeper {
    /// Starts the helper over the harness installed in `installed`, with no console on Windows,
    /// as the daemon starts a keeper.
    fn start(installed: &Path) -> Self {
        Self::over(installed, None)
    }

    /// Starts the helper over the harness installed in `installed`, or over [`harness`] as `kind`
    /// names it.
    fn over(installed: &Path, kind: Option<&str>) -> Self {
        Self::of(Self::command(installed, kind), 0).0
    }

    /// The command of [`Keeper::over`].
    fn command(installed: &Path, kind: Option<&str>) -> Command {
        let mut command =
            Command::new(std::env::current_exe().expect("the path of the test executable"));
        command
            .args([HELPER, "--exact", "--ignored", "--nocapture"])
            .env(ROLE, installed);
        if let Some(kind) = kind {
            command.env(KIND, kind);
        }
        command
    }

    /// Starts the helper over [`harness`], which writes the file `ready` once it runs, and gives it as it stands
    /// ([`STANDS`]), with the id of the process that it is to write down.
    fn standing(home: &Home, ready: &Path) -> (Self, u32) {
        let kind = format!("deaf:{}", ready.display());
        let mut command = Self::command(home.folder(), Some(&kind));
        command.env(STANDS, "1");
        let keeper = Self::of(command, 0).0;
        let harness = keeper.after(HARNESS).parse().expect("the id is a number");
        assert_eq!(runs(harness), Ok(true), "no process is there");
        (keeper, harness)
    }

    /// Starts `command` with its input and output piped, with no console and these flags on
    /// Windows. Where Windows refuses the flags, as a job refuses to let the process break away,
    /// it starts it without them, and says so with `false`.
    fn of(mut command: Command, flags: u32) -> (Self, bool) {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        let started = {
            use std::os::windows::process::CommandExt as _;
            use windows_sys::Win32::System::Threading::DETACHED_PROCESS;
            command.creation_flags(DETACHED_PROCESS | flags);
            match command.spawn() {
                Ok(child) => Ok((child, true)),
                Err(_) => {
                    command.creation_flags(DETACHED_PROCESS);
                    command.spawn().map(|child| (child, false))
                }
            }
        };
        #[cfg(not(windows))]
        let started = {
            let _ = flags;
            command.spawn().map(|child| (child, true))
        };
        let (mut child, flagged) = started.expect("the keeper starts");
        let input = child.stdin.take();
        let output = child.stdout.take().expect("the output of the keeper");
        let (says, said) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                if says.send(line).is_err() {
                    break;
                }
            }
        });
        (Self { child, input, said }, flagged)
    }
    /// What the keeper said after `what`, on the first line that holds it.
    fn after(&self, what: &str) -> String {
        loop {
            let line = self
                .said
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| panic!("the keeper did not say {what:?} within {WAIT:?}"));
            if let Some(at) = line.find(what) {
                return line[at + what.len()..].trim().to_owned();
            }
        }
    }

    /// How many programs the keeper says were left behind in the tree.
    fn left(&mut self) -> String {
        let input = self.input.as_mut().expect("the input of the keeper");
        writeln!(input, "{LEFT}").expect("the keeper is asked");
        input.flush().expect("the keeper is asked");
        self.after(LEFT)
    }

    /// Asks the keeper to end the tree, and gives how the end went. The keeper runs on until it is
    /// dropped.
    fn end(&mut self) -> String {
        let input = self.input.as_mut().expect("the input of the keeper");
        input
            .write_all(b"end\n")
            .expect("the keeper is asked to end");
        input.flush().expect("the keeper is asked to end");
        self.after(ENDED)
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The folder of a harness installed under `home`, whose session plays these steps.
pub(crate) fn installed(home: &Home, steps: Vec<Step>) -> PathBuf {
    let kit = hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"));
    let folder = Folder::new(home.folder().join("harness"), kit)
        .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
    let installed = folder.installed();
    installed
        .install(Some("1.0.0"))
        .unwrap_or_else(|error| panic!("the harness is installed: {error}"));
    installed
        .put(&Script {
            script: SCRIPT,
            harness: "hive-fake".into(),
            version: Some("1.0.0".into()),
            session: SESSION.into(),
            parent: None,
            model: "model-a".into(),
            workspace: "orchard".into(),
            start_ms: 1_894_003_200_000,
            steps: steps
                .into_iter()
                .zip(1..)
                .map(|(step, turn_of)| Timed {
                    at_ms: turn_of * 1000,
                    turn_of,
                    step,
                })
                .collect(),
        })
        .unwrap_or_else(|error| panic!("the script is put: {error}"));
    installed.folder().to_owned()
}

/// A session that starts an orphan, in a session of its own where `new_session`, and then waits
/// for a follow-up where `waits`, or ends.
fn steps(new_session: bool, waits: bool) -> Vec<Step> {
    let mut steps = vec![
        Step::Start { resumed_from: None },
        Step::Orphan { new_session },
        Step::Prompt {
            text: "Run the build in the background.".into(),
            nobody: false,
        },
        Step::Stop,
    ];
    if waits {
        steps.push(Step::Await(Awaited::FollowUp));
    }
    steps.push(Step::End { exit: 0 });
    steps
}

/// The id of the one orphan of the harness, once its file is written.
pub(crate) fn the_orphan(orphans: &Orphans) -> u32 {
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    loop {
        let ids = orphans.ids().unwrap_or_else(|why| panic!("{why}"));
        if let [id] = ids[..] {
            return id;
        }
        assert!(
            !deadline.passed(),
            "the harness started no orphan within {WAIT:?}: {ids:?}"
        );
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
}

/// Whether the process `id` has ended, at the first look: the end gives back once none of the tree
/// runs.
pub(crate) fn gone(id: u32) -> bool {
    runs(id) == Ok(false)
}

/// Whether the process `id` has ended within [`WAIT`].
pub(crate) fn gone_within(id: u32) -> bool {
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    loop {
        if runs(id) == Ok(false) {
            return true;
        }
        if deadline.passed() {
            return false;
        }
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
}

/// Starts a keeper over a session of these steps, and gives it with the ids of the harness and of
/// its orphan, both running, and the orphans, which are killed as they are dropped.
fn running(home: &Home, steps: Vec<Step>) -> (Keeper, u32, u32, Orphans) {
    let installed = installed(home, steps);
    let orphans = Orphans::of(&installed);
    let keeper = Keeper::start(&installed);
    let harness = keeper
        .after(HARNESS)
        .parse::<u32>()
        .expect("the id of the harness is a number");
    let orphan = the_orphan(&orphans);
    assert_eq!(runs(orphan), Ok(true), "the orphan does not run");
    (keeper, harness, orphan, orphans)
}

/// The words of a folder of the test.
fn word(name: &str) -> String {
    format!("launched-tree-{name}")
}

#[test]
fn a_stop_ends_the_harness_and_the_orphan_that_left_it() {
    let home = Home::new(&word("stop")).expect("a folder");
    let (mut keeper, harness, orphan, _orphans) = running(&home, steps(false, true));
    assert_eq!(
        runs(harness),
        Ok(true),
        "the harness ended before its follow-up: look at the script in crates/hive/tests/launched/tree.rs"
    );
    whole(&keeper.end());
    assert!(
        gone(harness),
        "the harness ({harness}) runs on after the end: look at Tree::end in crates/hive/src/daemon/launched/tree.rs"
    );
    assert!(
        gone(orphan),
        "the orphan ({orphan}) runs on after the end: look at Tree::end in crates/hive/src/daemon/launched/tree.rs"
    );
}

#[test]
fn a_stop_after_the_harness_ended_by_itself_ends_its_orphan() {
    let home = Home::new(&word("after")).expect("a folder");
    let (mut keeper, harness, orphan, _orphans) = running(&home, steps(false, false));
    assert!(
        gone_within(harness),
        "the harness ({harness}) did not end by itself"
    );
    assert_eq!(runs(orphan), Ok(true), "the orphan ended with its harness");
    whole(&keeper.end());
    assert!(
        gone(orphan),
        "the orphan ({orphan}) runs on after the end: look at Tree::end in crates/hive/src/daemon/launched/tree.rs"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_stop_ends_an_orphan_that_made_a_session_of_its_own() {
    let home = Home::new(&word("setsid")).expect("a folder");
    let (mut keeper, harness, orphan, _orphans) = running(&home, steps(true, true));
    whole(&keeper.end());
    assert!(
        gone(harness),
        "the harness ({harness}) runs on after the end"
    );
    assert!(
        gone(orphan),
        "the orphan ({orphan}) in a session of its own runs on after the end: look at linux::reap_orphans in crates/hive/src/daemon/launched/tree.rs"
    );
}

/// [`harness`] in the way `way`, in a session of its own and with no handle of this process.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "setsid between fork and exec, the call of the system that makes a session, which the standard library does not give"
)]
fn in_a_session_of_its_own(way: &str) -> Command {
    use std::os::unix::process::CommandExt as _;
    let mut command =
        Command::new(std::env::current_exe().expect("the path of the test executable"));
    command
        .args([HARNESS_HELPER, "--exact", "--ignored"])
        .env(HARNESS_ROLE, way)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: the closure calls `setsid` alone, which is safe between fork and exec: it takes no
    // lock and no memory.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command
}

/// The way of [`harness`] that starts a process between ([`start_the_stayer`]), as a tool call
/// starts a shell, waits until that has ended, and goes on as a harness that heeds no ask. `ready`
/// is the harness's file, beside which the folder of the orphans is.
#[cfg(unix)]
fn leave(ready: &Path) {
    let stayer = file(ready.parent().expect("a folder"), SESSION, 1);
    std::fs::create_dir_all(stayer.parent().expect("a folder")).expect("the folder is made");
    let ended = in_a_session_of_its_own(&format!("between:{}", stayer.display()))
        .status()
        .expect("the process between starts");
    assert!(ended.success(), "the process between ended with {ended}");
}

/// The way of [`harness`] between a harness and a process that stays, which it starts in a session
/// of its own again: it ends once that one has written its file, so that process 1, or the keeper
/// on Linux, adopts it.
#[cfg(unix)]
#[allow(
    clippy::zombie_processes,
    reason = "the process is started to run on after this one, which never waits for it"
)]
fn start_the_stayer(stayer: &Path) {
    in_a_session_of_its_own(&format!("stayer:{}", stayer.display()))
        .spawn()
        .expect("the process that stays starts");
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    while !stayer.exists() {
        assert!(
            !deadline.passed(),
            "the process did not stay within {WAIT:?}"
        );
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
}

/// The orphan is neither in the group of its harness nor in a session with any process that runs,
/// and the process that started it has ended. Beside it runs a process of the same kind that is not
/// of the tree, which the end lets be.
#[cfg(unix)]
#[test]
fn a_stop_ends_an_orphan_two_sessions_away_and_no_process_beside_the_tree() {
    let home = Home::new(&word("leaving")).expect("a folder");
    let orphans = Orphans::of(home.folder());
    let (mut keeper, harness) = ready(&home, "leaving");
    let orphan = the_orphan(&orphans);
    assert_eq!(runs(orphan), Ok(true), "the orphan does not run");
    // Started after the keeper, as the processes of the tree are.
    let beside = Home::new(&word("beside")).expect("a folder");
    let others = Orphans::of(beside.folder());
    leave(&beside.folder().join("ready"));
    let other = the_orphan(&others);
    whole(&keeper.end());
    assert!(
        gone(harness),
        "the harness ({harness}) runs on after the end"
    );
    assert!(
        gone(orphan),
        "the orphan ({orphan}) in a session of its own runs on after the end: look at linux::reap_orphans and macos::Watch in crates/hive/src/daemon/launched/tree.rs"
    );
    assert_eq!(
        runs(other),
        Ok(true),
        "the end ended a process ({other}) that is not of the tree: look at kin::Kin::look in crates/hive/src/daemon/launched/tree.rs"
    );
}

/// The name of the file that each process of a line holds locked ([`start_a_line`]).
#[cfg(target_os = "macos")]
const LINE: &str = "line";

/// The name of the file with the id of the program that runs as root ([`start_as_root`]).
#[cfg(target_os = "macos")]
const ROOT: &str = "root";

/// The file `name` beside the harness's file `ready`.
#[cfg(target_os = "macos")]
fn beside(ready: impl AsRef<Path>, name: &str) -> PathBuf {
    ready.as_ref().with_file_name(name)
}

/// The way of [`harness`] that starts a line of processes in a session of its own, each of which
/// starts the next and ends at once, for some seconds more than the grace of the end. Each of them
/// holds the lock of `held`, which the first took.
#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "fork without a program after it, setsid and _exit, the calls of the system by which a process starts the next faster than a program starts, which the standard library does not give"
)]
fn start_a_line(held: &Path) {
    let held = File::create(held).expect("the file of the line");
    held.lock().expect("the lock of the line");
    let deadline = Deadline::after(Duration::from_millis(GRACE + 2_000));
    // SAFETY: the child calls `setsid`, `fork`, `_exit` and the clock alone, which take no lock and
    // no memory, and never gives back.
    unsafe {
        if libc::fork() != 0 {
            return;
        }
        libc::setsid();
        while !deadline.passed() && libc::fork() == 0 {}
        libc::_exit(0);
    }
}

/// The processes of the tree end faster than they are looked at. The end gives an error or waits
/// until the last has ended: it never says that the tree has ended while one of them runs.
#[cfg(target_os = "macos")]
#[test]
fn an_end_never_says_whole_while_a_line_of_processes_of_the_tree_runs() {
    let home = Home::new(&word("line")).expect("a folder");
    let (mut keeper, _) = ready(&home, "line");
    let said = keeper.end();
    let line = File::open(beside(home.folder().join("ready"), LINE)).expect("the file of the line");
    assert!(
        !said.starts_with("whole") || line.try_lock().is_ok(),
        "the end said {said:?} while a process of the tree runs: look at kin::Kin::look in crates/hive/src/daemon/launched/tree.rs"
    );
}

/// The way of [`harness`] that starts a program that the system runs as root, whoever starts it, in
/// a group of its own and for a minute at most, and writes its id.
#[cfg(target_os = "macos")]
#[allow(
    clippy::zombie_processes,
    reason = "the program is started to run on until the end ends it"
)]
fn start_as_root(id: &Path) {
    use std::os::unix::process::CommandExt as _;
    let program = Command::new("/usr/bin/top")
        .args(["-l", "60", "-s", "1"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .expect("the program starts");
    std::fs::write(id, program.id().to_string()).expect("the id is written");
}

/// A program that runs as another user is of the tree too, and the system lets the person who
/// started it end it.
#[cfg(target_os = "macos")]
#[test]
fn a_stop_ends_a_program_that_runs_as_root() {
    let home = Home::new(&word("root")).expect("a folder");
    let (mut keeper, _) = ready(&home, "root");
    let id = std::fs::read_to_string(beside(home.folder().join("ready"), ROOT))
        .ok()
        .and_then(|id| id.parse::<u32>().ok())
        .expect("the id of the program");
    assert_eq!(runs(id), Ok(true), "the program does not run");
    whole(&keeper.end());
    assert!(
        gone(id),
        "the program ({id}) runs on after the end: look at macos::process in crates/hive/src/daemon/launched/tree.rs"
    );
}

#[cfg(windows)]
#[test]
fn a_keeper_that_is_killed_takes_its_tree_with_it() {
    let home = Home::new(&word("killed")).expect("a folder");
    let (mut keeper, harness, orphan, _orphans) = running(&home, steps(false, true));
    // The keeper alone is killed, by its own id, as a person or a crash ends it.
    keeper.child.kill().expect("the keeper is killed");
    let _ = keeper.child.wait();
    assert!(
        gone_within(harness),
        "the harness ({harness}) runs on after its keeper was killed: look at windows::Job in crates/hive/src/daemon/launched/tree.rs"
    );
    assert!(
        gone_within(orphan),
        "the orphan ({orphan}) runs on after its keeper was killed"
    );
}

/// How the keeper said the end went, `whole` and how the harness ended, with how long the end
/// took in milliseconds; a failure of the test where the end gave an error.
fn whole(said: &str) -> (String, u64) {
    let fields: Vec<&str> = said.split(", ").collect();
    let ["whole", how, took] = fields[..] else {
        panic!("the end did not end the tree: {said}");
    };
    let took = took
        .strip_suffix(" ms")
        .and_then(|took| took.parse().ok())
        .unwrap_or_else(|| panic!("how long the end took: {said}"));
    (how.to_owned(), took)
}

/// Starts a keeper over [`harness`] in this way, and gives it with the id of the harness, once the
/// harness is ready.
fn ready(home: &Home, way: &str) -> (Keeper, u32) {
    let ready = home.folder().join("ready");
    let keeper = Keeper::over(home.folder(), Some(&format!("{way}:{}", ready.display())));
    let harness = keeper
        .after(HARNESS)
        .parse::<u32>()
        .expect("the id of the harness is a number");
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    while !ready.exists() {
        assert!(
            !deadline.passed(),
            "the harness was not ready within {WAIT:?}"
        );
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
    (keeper, harness)
}

/// Starts a keeper over [`harness`] in this way, once the harness is ready, and gives how the end
/// went.
fn ended(home: &Home, way: &str) -> (String, u64) {
    let (mut keeper, harness) = ready(home, way);
    let said = whole(&keeper.end());
    assert!(
        gone(harness),
        "the harness ({harness}) runs on after the end"
    );
    said
}

/// No program of a session runs before its keeper has written down which process it is: a keeper that is killed as it
/// writes leaves no process that nothing names.
#[test]
fn a_keeper_that_is_killed_as_it_records_the_harness_leaves_none() {
    let home = Home::new(&word("unrecorded")).expect("a folder");
    let ready = home.folder().join("ready");
    let (mut keeper, harness) = Keeper::standing(&home, &ready);
    keeper.child.kill().expect("the keeper is killed");
    let _ = keeper.child.wait();
    assert!(
        gone_within(harness),
        "the process of the harness ({harness}) outlives the keeper that did not record it: look at start in crates/hive/src/daemon/launched/start.rs"
    );
    assert!(!ready.exists(), "the harness ran before it was recorded");
}

/// A harness that cannot be recorded is not started, and the start gives why.
#[test]
fn a_harness_that_cannot_be_recorded_does_not_start() {
    let home = Home::new(&word("not-recorded")).expect("a folder");
    let ready = home.folder().join("ready");
    let (mut keeper, harness) = Keeper::standing(&home, &ready);
    let input = keeper.input.as_mut().expect("the input of the keeper");
    writeln!(input, "{CANNOT}").expect("the word of the test");
    assert_eq!(keeper.after(STARTED), CANNOT);
    assert!(gone_within(harness), "its process ({harness}) stays");
    assert!(!ready.exists(), "it ran");
}

#[test]
fn a_harness_that_ends_as_its_input_closes_is_let_end() {
    let home = Home::new(&word("polite")).expect("a folder");
    let (how, _) = ended(&home, "polite");
    assert_eq!(
        how, "code 7",
        "the harness did not end by itself as its input closed: look at Tree::end in crates/hive/src/daemon/launched/tree.rs"
    );
}

#[cfg(unix)]
#[test]
fn a_harness_is_asked_to_end_before_it_is_ended_hard() {
    let home = Home::new(&word("deaf")).expect("a folder");
    let (how, _) = ended(&home, "deaf");
    assert_eq!(
        how,
        format!("signal {}", libc::SIGTERM),
        "the harness was not asked to end: look at Tree::signal in crates/hive/src/daemon/launched/tree.rs"
    );
}

#[test]
fn a_harness_that_heeds_no_ask_is_ended_hard_once_the_grace_has_passed() {
    let home = Home::new(&word("stubborn")).expect("a folder");
    let (how, took) = ended(&home, "stubborn");
    let hard = if cfg!(unix) { "signal 9" } else { "code 1" };
    assert_eq!(how, hard, "the harness was not ended hard");
    assert!(
        took >= GRACE,
        "the end took {took} ms, less than its grace of {GRACE} ms: look at Until in crates/hive/src/daemon/launched/tree.rs"
    );
}

#[cfg(windows)]
#[test]
fn a_child_that_asks_to_break_away_from_the_job_is_refused() {
    let mut command =
        Command::new(std::env::current_exe().expect("the path of the test executable"));
    command
        .args([BREAKAWAY_HELPER, "--exact", "--ignored", "--nocapture"])
        .env(BREAKAWAY_ROLE, "1");
    // Out of the jobs of the test where they let it go, so that the keeper's job alone refuses.
    let (keeper, outside) = Keeper::of(
        command,
        windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB,
    );
    if !outside {
        // Measured: inside such a job a child that asks to break away still leaves the jobs below
        // it that let it go, so the keeper's job is still the one that refuses it.
        eprintln!("note: the helper runs inside a job of the test that lets no process break away");
    }
    let broke = keeper.after(BROKE);
    assert!(
        broke.starts_with("refused"),
        "a child broke away from the keeper's job: look at windows::Job::new in crates/hive/src/daemon/launched/tree.rs"
    );
}

/// The words of the helpers are exact names, which a rename of the file would break unseen.
#[test]
fn the_helpers_are_found_by_their_names() {
    #[cfg(windows)]
    let helpers = [HELPER, HARNESS_HELPER, BREAKAWAY_HELPER];
    #[cfg(not(windows))]
    let helpers = [HELPER, HARNESS_HELPER];
    for helper in helpers {
        let listed =
            Command::new(std::env::current_exe().expect("the path of the test executable"))
                .args([helper, "--exact", "--ignored", "--list"])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .expect("the tests are listed");
        let listed = String::from_utf8_lossy(&listed.stdout);
        assert!(
            listed.contains(&format!("{helper}: test")),
            "{helper} is not among the tests: {listed}"
        );
    }
}

/// The way of [`harness`] that starts the breeder ([`breed`]) and goes on as a harness that
/// heeds no ask: on Linux and macOS in a process group of its own, outside the harness's.
#[allow(
    clippy::zombie_processes,
    reason = "the breeder is reaped by the keeper, the reaper of the orphans below it, or ended by the end"
)]
fn start_the_breeder() {
    let mut command =
        Command::new(std::env::current_exe().expect("the path of the test executable"));
    command
        .args([HARNESS_HELPER, "--exact", "--ignored"])
        .env(HARNESS_ROLE, "breeder:-")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    command.spawn().expect("the breeder starts");
}

/// The way of [`harness`] that starts a process without pause, for a minute at most, each of
/// which sleeps a minute unless an end ends it first, and each of which lets `SIGTERM` be.
#[allow(
    clippy::zombie_processes,
    reason = "the processes started are reaped by the keeper once the breeder is gone"
)]
fn breed() {
    let deadline = Deadline::after(Duration::from_secs(60));
    let (_open, pause) = mpsc::channel::<()>();
    while !deadline.passed() {
        #[cfg(unix)]
        let mut command = {
            let mut command = Command::new("sleep");
            command.arg("60");
            command
        };
        #[cfg(not(unix))]
        let mut command = {
            let mut command =
                Command::new(std::env::current_exe().expect("the path of the test executable"));
            command
                .args([HARNESS_HELPER, "--exact", "--ignored"])
                .env(HARNESS_ROLE, "sleeper:-");
            command
        };
        let _ = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let _ = pause.recv_timeout(Duration::from_millis(if cfg!(unix) { 4 } else { 20 }));
    }
}

/// Starts a program that sleeps a minute as the server of a harness, which holds it.
#[allow(
    clippy::zombie_processes,
    reason = "the server is ended by the end of the tree"
)]
fn serve() {
    let mut command =
        Command::new(std::env::current_exe().expect("the path of the test executable"));
    command
        .args([HARNESS_HELPER, "--exact", "--ignored"])
        .env(HARNESS_ROLE, "sleeper:-")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.spawn().expect("the server starts");
}

/// Has a shell start a program that sleeps a minute in the background, and gives back once the shell has ended.
fn leave_by_a_shell() {
    let program = std::env::current_exe().expect("the path of the test executable");
    #[cfg(unix)]
    let mut command = {
        let mut command = Command::new("/bin/sh");
        let line = format!("\"$0\" {HARNESS_HELPER} --exact --ignored &");
        command.args(["-c", &line]).arg(program);
        command
    };
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt as _;
        let mut command = Command::new("cmd.exe");
        command.raw_arg(format!(
            "/D /S /C \"start \"\" /B \"{}\" {HARNESS_HELPER} --exact --ignored\"",
            program.display()
        ));
        command
    };
    let ended = command
        .env(HARNESS_ROLE, "sleeper:-")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("the shell starts");
    assert!(ended.success(), "the shell started nothing");
}

/// The way of [`harness`] that sleeps a minute.
fn sleep_a_minute() {
    let (_open, pause) = mpsc::channel::<()>();
    let _ = pause.recv_timeout(Duration::from_secs(60));
}

/// A server that the harness holds is none that a command left behind, and a program that a shell put in the
/// background and left is one, though its harness never heard of it. Either ends with the tree.
#[test]
fn a_program_that_a_shell_left_running_is_left_behind_and_a_server_is_not() {
    for (way, left) in [("serving", "0"), ("serving-and-left", "1")] {
        let home = Home::new(&word(way)).expect("a folder");
        let (mut keeper, harness) = ready(&home, way);
        assert_eq!(
            keeper.left(),
            left,
            "{way}: look at left_behind in crates/hive/src/daemon/launched/tree.rs"
        );
        whole(&keeper.end());
        assert!(gone(harness), "{way}: the harness ({harness}) runs on");
    }
}

/// A harness whose child, outside its group on Linux and macOS, heeds no ask and starts processes
/// without pause: the hard end ends again, in each round, what was started since the last.
#[test]
fn a_tree_that_keeps_starting_processes_is_ended_whole() {
    let home = Home::new(&word("breeding")).expect("a folder");
    let (how, _) = ended(&home, "breeding");
    let hard = if cfg!(unix) { "signal 9" } else { "code 1" };
    assert_eq!(
        how, hard,
        "the harness was not ended hard: look at Tree::wait in crates/hive/src/daemon/launched/tree.rs"
    );
}
