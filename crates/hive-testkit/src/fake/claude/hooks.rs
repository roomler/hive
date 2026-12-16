//! How the fake harness runs the hooks and the status line of its settings file, as the page
//! "Hooks reference" and the page "Customize your status line" of Claude Code say that the harness
//! runs them (<https://code.claude.com/docs/en/hooks>,
//! <https://code.claude.com/docs/en/statusline>).
//!
//! # A hook
//!
//! A handler of the type `command` whose matcher matches the point runs as a process of its own
//! (`settings.rs` says which run, and how their commands read). It runs in the folder of the
//! session, and it gets the input of its point on its standard input, which is then closed.
//!
//! Its environment starts empty. Of the environment of the fake it gets the variables of the
//! system that a process needs ([`SYSTEM`]: the path of programs, the home folder, the temporary
//! folders, and on Windows the folders of the system and the endings of programs) and
//! `CLAUDE_CONFIG_DIR`, which the person sets, and no other: no variable of the process that runs
//! the tests reaches a hook, whatever its name, as none of a session of Claude Code that runs them
//! does. It then gets the variables of `env` of the settings file, as the harness gives them to
//! every process that it starts (`settings.rs`), each in the place of a variable of the system of
//! the same name: so a test gives a hook the folder of its own daemon, and never the person's.
//! Last, the fake gives the hook what the harness gives one, each in the place of a variable of
//! `env` of the same name: `CLAUDECODE` with `1`, `CLAUDE_CODE_SESSION_ID` with the `session_id`
//! of the input, which a `/clear` changes, `CLAUDE_PID` with the process of the harness and
//! `CLAUDE_PROJECT_DIR` with the folder of the session. The run of a status line gets the same
//! environment with `CLAUDECODE` alone of these, and `COLUMNS` and `LINES`. A shell that runs a
//! command of the shell form adds its own.
//!
//! A command of the shell form runs in a shell (`settings.rs`), which stays the parent of the
//! processes that it starts: Git Bash and PowerShell do for a line of one command, and so does
//! `dash`, the `sh` of Debian and Ubuntu, for the last command of its line. Where the fake ends
//! such a hook or run of the status line before its end, it ends the shell with every process
//! under it, since the standard library ends one process: by `taskkill /T /F` on Windows, which
//! the runner ends a tree with as well, and elsewhere by one `kill` of the processes that
//! `pgrep -P` finds under the shell, level by level. There the fake then waits, within 10 seconds,
//! until each process under the shell that it killed is gone or a zombie, whose files, and so its
//! connections, are closed: the signal ends a process once the system runs it, after `kill` gave
//! back, and the shell that the fake reaps is no sign of the processes under it. Where `taskkill`,
//! `pgrep`, `kill` or `ps` cannot be started, `pgrep` fails, or a
//! process that it killed is still there at the end of that wait, the fake ends the shell, and
//! what it found under it where `kill` starts, and the end of the hook fails: the debug file says
//! so and why, in the place of `timed out` or `cancelled`, so that no process that outlived its
//! shell takes the answer of a hook unseen.
//!
//! What this does not hold, on Windows: `taskkill /T` follows the parent of each process, and finds
//! no process whose parent is gone, as `runner/process.rs` says of the runner. Git Bash runs a line
//! of more than one command, as `a; b` or `a | b`, in processes that it forks, whose parent may end
//! before them, so a process of such a line can outlive the end of its hook. A job object holds
//! those, and needs a crate from outside or unsafe code. A line of one command is ended with its
//! shell, once the shell started its program: a program that the shell starts after `taskkill`
//! looked at its tree, as a shell ended at once after its own start can still do, outlives the
//! end as well.
//!
//! What a hook prints does not change what a case plays: a case that a hook refuses plays the
//! refusal itself (`refused-by-rule`). The fake reads it all the same, the first 4 KiB of each of
//! its outputs, and writes it in the debug file with the exit code of the hook, so that a test
//! holds a hook that has to say nothing to the session silent, and its exit code clear of 2, which
//! blocks a prompt or a call where the harness reads it.
//!
//! - **Side by side.** The hooks of one point start together, and the harness waits for all of
//!   them, each within its own wait.
//! - **The wait of a hook.** A hook runs at most the `timeout` that it names, in seconds, and else
//!   600 seconds, 30 at `UserPromptSubmit`, `Interrupt`, `PreModelSwitch` and `PostModelSwitch`,
//!   and 10 at `MessageDisplay`. Past it the hook is killed, and the harness goes on. The hooks of
//!   `SessionEnd` share a budget of 1.5 seconds: a hook that names its own `timeout` has that,
//!   up to 60 seconds, and one that names none keeps the 1.5 seconds.
//! - **`async`.** A hook registered `async` runs in the background: the harness goes on as soon as
//!   it started it, and no wait holds it while the session runs. At `Interrupt` the harness
//!   ignores `async` and waits for the hook.
//! - **The end.** A headless session, started with `-p`, kills every hook that still runs in the
//!   background at its teardown, and the hook ends `cancelled`. The teardown comes after the last
//!   point of the case, or at the end of its last turn where the case says so
//!   ([`Beat::Teardown`](super::case::Beat::Teardown)), as release 2.1.347 was recorded to tear
//!   down: a hook that starts after it, as one of `SessionEnd`, is ended at the end of the
//!   session. The harness says nothing of such a hook as an interactive session ends: the fake
//!   waits for it there within the wait of its point, counted from its input, so that it leaves no
//!   process behind.
//! - **A tree that is ended.** Where the tree of the harness is ended from outside, every hook
//!   ends with it at once.
//!
//! The points that the harness fires side by side
//! ([`Beat::Together`](super::case::Beat::Together)) arrive in the order of the case: the
//! processes of all of them start at once, in the order in which the harness fired them, and each
//! point gets its input only once the hooks of the point that arrives before it ended, each within
//! its wait, in the background or not. So a hook arrives after another, as a slow start of its
//! process makes it arrive on a real node, whichever was fired first. The wait of a hook counts
//! from the moment that it got its input.
//!
//! # What the harness writes of its hooks
//!
//! The harness writes how each hook ended in its debug file, and the fake does as well, in
//! `debug/<session>.txt` of the configuration folder, one line each:
//! `Hooks: <point>[:<matched>] [<command>] <outcome>`, where the outcome is
//! `finished with status <code>; stdout: <text>; stderr: <text>`, each text a string of JSON,
//! `timed out after <ms>ms`, `cancelled`, `moved to the background`, `failed to start: <why>`,
//! where the command could not start, is one that the fake refuses, or needs a shell that the
//! node does not have (`settings.rs`), or `failed to end: <why>`, where the fake could not end
//! what the shell of the hook started. The harness adds the time that a run took, and the fake,
//! which reads no clock for what it writes, leaves it out. A hook in the background has the line
//! `moved to the background` as it starts, and a second as it ends. A process that still runs as
//! the session ends, which the fake ends then, has a line
//! `Hooks: a process of the session failed to end: <why>` where its end fails.
//!
//! # The status line
//!
//! An interactive session runs the command of its status line, in the shell form or the exec form
//! (`settings.rs`), at each update that the case asks for, with the input of the update on its
//! standard input and `COLUMNS` and `LINES` in its environment, for a terminal of 120 columns and
//! 40 lines. The harness holds an update back for 300 ms, and an update that comes within that
//! time takes the place of the one held back, which never runs. The fake reads no clock for it:
//! the case says which update the next follows within that time ([`Then::Soon`]), and the fake
//! holds that update until the next takes its place, and runs any other at once. A run that is in
//! flight as a new update comes is cancelled. The first line that a run printed shows on the
//! standard error of the fake as
//! `status-line: <line>`, and the debug file says how the run ended, as
//! `Status line: [<command>] <outcome>`, where the outcome is `finished with status <code>`,
//! `timed out after <ms>ms`, `cancelled`, `failed to start: <why>` or `failed to end: <why>`. A
//! run that does not end within a minute is killed. A headless session runs no status line, as its
//! case asks for no update (`case.rs`).

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::case::{Fired, Then};
use super::settings::{CONFIG_DIR, Command as Registered, Launch, Settings, Shells};
use crate::runner::process::{Deadline, TICK, pause, until};

/// The variable with which the harness tells a process that it runs it.
pub const CLAUDECODE: &str = "CLAUDECODE";

/// The variable that names the session to a hook.
pub const SESSION_ID: &str = "CLAUDE_CODE_SESSION_ID";

/// The variable that names the process of the harness to a hook.
pub const PID: &str = "CLAUDE_PID";

/// The variable that names the folder of the session to a hook.
pub const PROJECT_DIR: &str = "CLAUDE_PROJECT_DIR";

/// The variables of the system that a process needs, which a hook and the status line get from
/// the environment of the fake where it has them, and no other but `CLAUDE_CONFIG_DIR` (the
/// module doc).
#[cfg(windows)]
pub const SYSTEM: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "COMSPEC",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "HOME",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
];

/// The variables of the system that a process needs, which a hook and the status line get from
/// the environment of the fake where it has them, and no other but `CLAUDE_CONFIG_DIR` (the
/// module doc).
#[cfg(not(windows))]
pub const SYSTEM: &[&str] = &["PATH", "HOME", "TMPDIR", "LANG"];

/// The most bytes of each output of a hook that the debug file holds.
const PRINTED_MOST: usize = 4 * 1024;

/// The wait of a hook that names no `timeout`, at most points.
const HOOK_WAIT: Duration = Duration::from_secs(600);

/// The wait of a hook that names no `timeout` at the points that have a shorter one.
const SHORT_WAIT: Duration = Duration::from_secs(30);

/// The points that have [`SHORT_WAIT`].
const SHORT: &[&str] = &[
    "UserPromptSubmit",
    "Interrupt",
    "PreModelSwitch",
    "PostModelSwitch",
];

/// The wait of a hook of `MessageDisplay` that names no `timeout`.
const MESSAGE_WAIT: Duration = Duration::from_secs(10);

/// The budget of the hooks of `SessionEnd` that name no `timeout`.
const SESSION_END_BUDGET: Duration = Duration::from_millis(1500);

/// The most that a `timeout` raises the budget of `SessionEnd` to.
const SESSION_END_MOST: Duration = Duration::from_secs(60);

/// The most that a run of the status line takes before it is killed: no page names one.
const STATUS_MOST: Duration = Duration::from_secs(60);

/// How long a hook or a run of the status line that ended is given to let go of its output.
const OUTPUT_WAIT: Duration = Duration::from_secs(1);

/// The size of the terminal of the status line.
const COLUMNS: &str = "120";
/// The height of that terminal.
const LINES: &str = "40";

/// The most bytes of the output of a run of the status line that are read.
const OUTPUT_MOST: u64 = 64 * 1024;

/// The processes that a session started, which its end and a tree ended from outside end. A
/// clone ends the same processes, from any thread.
#[derive(Clone, Default)]
pub struct Procs {
    state: Arc<Mutex<Held>>,
}

/// The processes under the lock of their [`Procs`].
#[derive(Default)]
struct Held {
    /// Whether the session ended, so that no process starts.
    ended: bool,
    next: u64,
    running: Vec<Running>,
}

/// A process that runs, with its number, and whether a shell runs it.
struct Running {
    id: u64,
    child: Child,
    shell: bool,
}

/// The most processes under a shell that its end looks for: far more than a command of a test
/// starts.
const TREE_MOST: usize = 256;

/// How long the end of a shell waits for the processes under it that it killed to be gone: far
/// past the moment that the system takes to end a process that it killed, on a busy node as well.
const TREE_GONE: Duration = Duration::from_secs(10);

/// Ends a process and waits for its end: where it is a shell, with every process under it (the
/// module doc). Gives why the end of what the shell started failed, where it did: the process
/// itself is ended all the same.
fn end_process(child: &mut Child, shell: bool) -> Result<(), String> {
    end_process_with(child, shell, end_tree, TREE_GONE)
}

/// [`end_process`], with the end of the processes under a shell and the bound of the wait for them
/// given, so that a test gives its own: [`end_tree`] and [`TREE_GONE`] in the fake.
fn end_process_with(
    child: &mut Child,
    shell: bool,
    end_tree: impl FnOnce(u32) -> Result<Vec<String>, String>,
    bound: Duration,
) -> Result<(), String> {
    let tree = if shell && matches!(child.try_wait(), Ok(None)) {
        end_tree(child.id())
    } else {
        Ok(Vec::new())
    };
    let _ = child.kill();
    let _ = child.wait();
    tree.and_then(|under| gone(&under, bound))
}

/// Ends the process `id` with every process under it: by `taskkill /T /F` on Windows, and
/// elsewhere by one `kill` of the processes that `pgrep -P` finds under it, level by level. Gives
/// the processes under it that it killed, for [`gone`] to wait for: none on Windows. Fails where
/// one of those programs cannot be started, or `pgrep` fails, after it ended what it found.
fn end_tree(id: u32) -> Result<Vec<String>, String> {
    let quiet = |program: &str, args: &[String]| {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(drop)
            .map_err(|error| format!("`{program}` could not be started: {error}"))
    };
    if cfg!(windows) {
        let args = ["/T", "/F", "/PID", &id.to_string()].map(str::to_owned);
        return quiet("taskkill", &args).map(|()| Vec::new());
    }
    let mut tree = vec![id.to_string()];
    let mut looked = 0;
    let mut failed = None;
    while looked < tree.len() && tree.len() < TREE_MOST {
        let under = Command::new("pgrep")
            .args(["-P", &tree[looked]])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match under {
            // 1 is no process found; 2 and 3 are an error of `pgrep`.
            Ok(under) if under.status.code().is_some_and(|code| code > 1) => {
                failed = Some(format!(
                    "`pgrep -P {}` ended with {}, so what the shell started was not looked for",
                    tree[looked], under.status
                ));
                break;
            }
            Ok(under) => tree.extend(
                String::from_utf8_lossy(&under.stdout)
                    .lines()
                    .filter_map(|line| line.trim().parse::<u32>().ok())
                    .map(|one| one.to_string()),
            ),
            Err(error) => {
                failed = Some(format!(
                    "`pgrep` could not be started, so what the shell started was not looked for: {error}"
                ));
                break;
            }
        }
        looked += 1;
    }
    let args: Vec<String> = ["-s", "KILL", "--"]
        .into_iter()
        .map(str::to_owned)
        .chain(tree.iter().cloned())
        .collect();
    let killed = quiet("kill", &args);
    match failed {
        Some(why) => Err(why),
        None => killed.map(|()| tree.split_off(1)),
    }
}

/// Waits within `bound`, [`TREE_GONE`] at the end of a shell, until each process `under` it, which
/// [`end_tree`] killed, is gone ([`runs`]): the signal ends a process after `kill` gave back, once
/// the system ran it, and its shell, which the fake reaps, is no sign of it. Fails where `kill` or
/// `ps` cannot be started, or a process still runs at the end of the bound.
fn gone(under: &[String], bound: Duration) -> Result<(), String> {
    let mut left = under.to_vec();
    let looked = until(bound, TICK, || {
        let mut kept = Vec::new();
        for pid in std::mem::take(&mut left) {
            match runs(&pid) {
                Ok(true) => kept.push(pid),
                Ok(false) => {}
                Err(why) => return Some(Err(why)),
            }
        }
        left = kept;
        left.is_empty().then_some(Ok(()))
    });
    looked.unwrap_or_else(|| {
        Err(format!(
            "the process {} under the shell still ran {bound:?} after it was killed",
            left.join(", ")
        ))
    })
}

/// Whether the process `pid` still runs: whether `kill -s 0`, which sends nothing, reaches it,
/// and `ps -o stat=` then gives a state that is not that of a zombie, `Z`, on Linux and macOS
/// alike. A zombie has ended and closed its files, so its connections are closed, and it waits
/// only for its parent to reap it: no process does where nothing reaps an orphan, as in a
/// container whose first process is the test runner.
fn runs(pid: &str) -> Result<bool, String> {
    let unseen = |program: &str, error: std::io::Error| {
        format!(
            "`{program}` could not be started, so the end of what the shell started was not seen: {error}"
        )
    };
    let reached = Command::new("kill")
        .args(["-s", "0", "--", pid])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| unseen("kill", error))?;
    if !reached.success() {
        return Ok(false);
    }
    let state = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| unseen("ps", error))?;
    Ok(state.status.success()
        && !String::from_utf8_lossy(&state.stdout)
            .trim_start()
            .starts_with('Z'))
}

/// How a process stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stands {
    Runs,
    Ended(ExitStatus),
    /// The end of the session ended it, or it was killed.
    Gone,
}

impl Procs {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts a process, unless the session ended, and gives its number and its standard input:
    /// `shell` says whether a shell runs it.
    fn start(
        &self,
        command: &mut Command,
        shell: bool,
    ) -> io::Result<Option<(u64, Option<ChildStdin>)>> {
        // Started under the lock, so that an end either comes before the start and starts
        // nothing, or after it and ends this process.
        let mut held = self.held();
        if held.ended {
            return Ok(None);
        }
        let mut child = command.spawn()?;
        let stdin = child.stdin.take();
        held.next += 1;
        let id = held.next;
        held.running.push(Running { id, child, shell });
        Ok(Some((id, stdin)))
    }

    /// Takes the standard output and the standard error of a process that runs.
    fn outputs(&self, id: u64) -> (Option<ChildStdout>, Option<ChildStderr>) {
        self.held()
            .running
            .iter_mut()
            .find(|running| running.id == id)
            .map_or((None, None), |running| {
                (running.child.stdout.take(), running.child.stderr.take())
            })
    }

    /// How a process stands: one that ended is forgotten.
    fn stands(&self, id: u64) -> Stands {
        let mut held = self.held();
        let Some(place) = held.running.iter().position(|running| running.id == id) else {
            return Stands::Gone;
        };
        match held.running[place].child.try_wait() {
            Ok(None) => Stands::Runs,
            Ok(Some(status)) => {
                held.running.remove(place);
                Stands::Ended(status)
            }
            Err(_) => {
                // A process whose state cannot be read is ended, and its tree with it where the
                // system lets the fake look; it is gone either way.
                let mut running = held.running.remove(place);
                let _ = end_process(&mut running.child, running.shell);
                Stands::Gone
            }
        }
    }

    /// Kills a process and waits for its end, and gives whether it still ran, or why the end of
    /// what its shell started failed (the module doc).
    fn kill(&self, id: u64) -> Result<bool, String> {
        let taken = {
            let mut held = self.held();
            held.running
                .iter()
                .position(|running| running.id == id)
                .map(|place| held.running.remove(place))
        };
        let Some(mut running) = taken else {
            return Ok(false);
        };
        let ran = matches!(running.child.try_wait(), Ok(None));
        end_process(&mut running.child, running.shell).map(|()| ran)
    }

    /// Ends every process that runs, and starts none after this: gives why the end of what a
    /// shell started failed, for each where it did.
    pub fn end(&self) -> Vec<String> {
        let running = {
            let mut held = self.held();
            held.ended = true;
            std::mem::take(&mut held.running)
        };
        running
            .into_iter()
            .filter_map(|mut one| end_process(&mut one.child, one.shell).err())
            .collect()
    }
}

/// The outcome of a process that the fake ended as `outcome` says: that, or the failure of its
/// end, which takes its place (the module doc).
fn ended(killed: &Result<bool, String>, outcome: String) -> String {
    match killed {
        Ok(_) => outcome,
        Err(why) => format!("failed to end: {why}"),
    }
}

/// The debug file of the session, which the threads of the session write to.
#[derive(Clone, Default)]
pub struct Log {
    file: Option<Arc<Mutex<PathBuf>>>,
}

impl Log {
    /// The debug file at this path, whose folder is made where it is missing.
    pub fn at(path: PathBuf) -> Self {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        Self {
            file: Some(Arc::new(Mutex::new(path))),
        }
    }

    /// Writes one line. A line that cannot be written is let go: the file says what happened,
    /// and nothing of the session hangs on it.
    pub(super) fn line(&self, text: &str) {
        let Some(file) = &self.file else {
            return;
        };
        let path = file.lock().unwrap_or_else(PoisonError::into_inner);
        if let Ok(mut out) = OpenOptions::new().create(true).append(true).open(&*path) {
            let _ = out.write_all(format!("{text}\n").as_bytes());
        }
    }
}

/// One hook that runs.
struct Hook {
    id: u64,
    /// The point, its matched value and its command, as the debug file names them.
    named: String,
    background: bool,
    wait: Duration,
    /// When its wait runs out, counted from the moment that it got its input: a hook that the
    /// fake started before and held for the order of arrival has its whole wait after that.
    by: Deadline,
    stdin: Option<ChildStdin>,
    printed: Printed,
}

/// What a process prints, read as it prints it by a thread for each of its outputs, which keeps
/// the first [`PRINTED_MOST`] bytes and reads the rest away, so that no output that fills its pipe
/// holds the process up.
struct Printed {
    out: Arc<Mutex<Vec<u8>>>,
    err: Arc<Mutex<Vec<u8>>>,
    /// One message for each output that ended.
    ended: Receiver<()>,
}

impl Printed {
    fn read(out: Option<ChildStdout>, err: Option<ChildStderr>) -> Self {
        let (ends, ended) = mpsc::channel();
        let printed = Self {
            out: Arc::default(),
            err: Arc::default(),
            ended,
        };
        keep(out, Arc::clone(&printed.out), ends.clone());
        keep(err, Arc::clone(&printed.err), ends);
        printed
    }

    /// What the process printed, once both its outputs ended, or once [`OUTPUT_WAIT`] passed for
    /// an output that a process it started holds open: each as a string of JSON.
    fn said(&self) -> String {
        for _ in 0..2 {
            if self.ended.recv_timeout(OUTPUT_WAIT).is_err() {
                break;
            }
        }
        let text = |bytes: &Arc<Mutex<Vec<u8>>>| {
            let bytes = bytes.lock().unwrap_or_else(PoisonError::into_inner);
            serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned()).to_string()
        };
        format!("stdout: {}; stderr: {}", text(&self.out), text(&self.err))
    }
}

/// Reads an output to its end on a thread of its own, keeps its first [`PRINTED_MOST`] bytes in
/// `into`, and says on `ends` that it ended.
fn keep(output: Option<impl Read + Send + 'static>, into: Arc<Mutex<Vec<u8>>>, ends: Sender<()>) {
    thread::spawn(move || {
        if let Some(mut output) = output {
            let mut chunk = [0_u8; 4096];
            loop {
                match output.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        let mut kept = into.lock().unwrap_or_else(PoisonError::into_inner);
                        let room = PRINTED_MOST.saturating_sub(kept.len()).min(count);
                        kept.extend_from_slice(&chunk[..room]);
                    }
                }
            }
        }
        let _ = ends.send(());
    });
}

/// Gives a process of the session its environment (the module doc): an empty one, with the
/// variables of [`SYSTEM`] and `CLAUDE_CONFIG_DIR` that the fake has, then the variables `env` of
/// the settings file, then `CLAUDECODE`, each in the place of one of the same name before it.
fn environment(command: &mut Command, env: &BTreeMap<String, String>) {
    command.env_clear();
    for name in SYSTEM.iter().chain([&CONFIG_DIR]) {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command.envs(env);
    command.env(CLAUDECODE, "1");
}

/// The `session_id` of an input, which the harness names to the hooks of the input.
fn session_of(input: &str) -> String {
    serde_json::from_str::<serde_json::Value>(input)
        .ok()
        .and_then(|input| input.get("session_id")?.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The hooks and the status line of one session.
pub struct Hooks {
    settings: Settings,
    /// The shells of the node, in which a command of the shell form runs.
    shells: Shells,
    project: String,
    headless: bool,
    procs: Procs,
    log: Log,
    /// The hooks that run in the background.
    background: Vec<Hook>,
    status: Option<StatusLine>,
}

impl Hooks {
    /// The hooks of these settings, for a session in the folder `project`, which writes what its
    /// hooks did to `log`. Settings that name a status line start it.
    pub fn new(settings: Settings, project: &str, headless: bool, log: Log) -> Self {
        let procs = Procs::default();
        let shells = Shells::find();
        let status = settings.status_line.as_ref().map(|command| {
            StatusLine::start(
                Shows {
                    command: command.clone(),
                    shells: shells.clone(),
                    project: project.to_owned(),
                    env: settings.env.clone(),
                    procs: procs.clone(),
                    log: log.clone(),
                },
                procs.clone(),
            )
        });
        Self {
            settings,
            shells,
            project: project.to_owned(),
            headless,
            procs,
            log,
            background: Vec::new(),
            status,
        }
    }

    /// Fires one point, and gives back once the hooks that the harness waits for ended.
    pub fn fire(&mut self, fired: &Fired) {
        self.reap();
        let mut hooks = self.start(fired);
        feed(&mut hooks, &fired.input);
        self.settle(hooks);
    }

    /// Fires points that the harness fires side by side, in the order in which it fired them,
    /// and lets them arrive in the order of `arrival`, the places of the points in `fired` (the
    /// module doc).
    pub fn together(&mut self, fired: &[Fired], arrival: &[usize]) {
        self.reap();
        let mut started: Vec<Vec<Hook>> = fired.iter().map(|one| self.start(one)).collect();
        let order: Vec<usize> = arrival
            .iter()
            .copied()
            .filter(|place| *place < fired.len())
            .collect();
        let last = order.last().copied();
        for place in order {
            let mut hooks = std::mem::take(&mut started[place]);
            feed(&mut hooks, &fired[place].input);
            if Some(place) == last {
                self.settle(hooks);
            } else {
                self.wait_out(hooks);
            }
        }
    }

    /// Updates the status line with this input, and goes on as `then` says. A session without a
    /// status line goes on at once.
    pub fn status(&mut self, input: &str, then: Then) {
        self.reap();
        if let Some(status) = &self.status {
            status.update(input, then);
        }
    }

    /// The end of the session, after its last point: the teardown of a headless one, and the
    /// wait for the hooks in the background of an interactive one (the module doc, The end).
    pub fn end(&mut self) {
        if let Some(status) = self.status.take() {
            status.stop();
        }
        if self.headless {
            self.teardown();
        } else {
            self.reap();
            let background = std::mem::take(&mut self.background);
            self.wait_out(background);
        }
        for why in self.procs.end() {
            self.log.line(&format!(
                "Hooks: a process of the session failed to end: {why}"
            ));
        }
    }

    /// The teardown of a headless session: every hook that still runs in the background is
    /// killed and ends `cancelled`, and one that ended is written as it ended (the module doc,
    /// The end). An interactive session has none, and its hooks in the background run on.
    pub fn teardown(&mut self) {
        self.reap();
        if !self.headless {
            return;
        }
        for hook in std::mem::take(&mut self.background) {
            match self.procs.stands(hook.id) {
                Stands::Runs => {
                    let killed = self.procs.kill(hook.id);
                    let outcome = ended(&killed, "cancelled".to_owned());
                    self.log.line(&format!("Hooks: {} {outcome}", hook.named));
                }
                Stands::Ended(status) => self.log.line(&finished(&hook, status)),
                Stands::Gone => {}
            }
        }
    }

    /// The tree of the harness is ended from outside: every process ends at once, and nothing
    /// is written.
    pub fn gone(&mut self) {
        if let Some(status) = self.status.take() {
            let _ = status.procs.end();
            status.stop();
        }
        let _ = self.procs.end();
        self.background.clear();
    }

    /// The wait of a hook of a point.
    fn wait_of(&self, point: &str, timeout_ms: Option<u64>) -> Duration {
        let own = timeout_ms.map(Duration::from_millis);
        match (point, own) {
            ("SessionEnd", Some(own)) => own.min(SESSION_END_MOST),
            ("SessionEnd", None) => SESSION_END_BUDGET,
            (_, Some(own)) => own,
            ("MessageDisplay", None) => MESSAGE_WAIT,
            (point, None) if SHORT.contains(&point) => SHORT_WAIT,
            (_, None) => HOOK_WAIT,
        }
    }

    /// Starts the hooks of a point, without their input.
    fn start(&self, fired: &Fired) -> Vec<Hook> {
        let point = fired.point;
        let at = match &fired.matched {
            Some(matched) => format!("{point}:{matched}"),
            None => point.to_owned(),
        };
        let session = session_of(&fired.input);
        let mut hooks = Vec::new();
        for handler in self.settings.handlers(point, fired.matched.as_deref()) {
            let Some(command) = &handler.command else {
                continue;
            };
            let named = format!("{at} [{}]", command.shown());
            let wait = self.wait_of(point, handler.timeout_ms);
            let started = command
                .launch(&self.project, &self.shells)
                .map_err(io::Error::other)
                .and_then(|launch| {
                    self.procs
                        .start(&mut self.command(&launch, &session), launch.shell)
                });
            match started {
                Ok(Some((id, stdin))) => {
                    let (out, err) = self.procs.outputs(id);
                    hooks.push(Hook {
                        id,
                        named,
                        // The harness ignores `async` at `Interrupt`.
                        background: handler.background && point != "Interrupt",
                        wait,
                        by: Deadline::after(wait),
                        stdin,
                        printed: Printed::read(out, err),
                    });
                }
                Ok(None) => {}
                Err(error) => self
                    .log
                    .line(&format!("Hooks: {named} failed to start: {error}")),
            }
        }
        hooks
    }

    /// The process of a hook of the session `session`, in the folder of the session, with the
    /// environment that the harness gives a hook (the module doc).
    fn command(&self, launch: &Launch, session: &str) -> Command {
        let mut command = Command::new(&launch.argv[0]);
        command.args(&launch.argv[1..]).current_dir(&self.project);
        environment(&mut command, &self.settings.env);
        command
            .env(SESSION_ID, session)
            .env(PID, std::process::id().to_string())
            .env(PROJECT_DIR, &self.project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// Waits for the hooks that the harness waits for, and leaves those in the background
    /// running.
    fn settle(&mut self, hooks: Vec<Hook>) {
        let (background, waited): (Vec<Hook>, Vec<Hook>) =
            hooks.into_iter().partition(|hook| hook.background);
        for hook in &background {
            self.log
                .line(&format!("Hooks: {} moved to the background", hook.named));
        }
        self.background.extend(background);
        self.wait_out(waited);
    }

    /// Waits for each hook to end within its wait, all of them side by side, and kills one that
    /// runs past it.
    fn wait_out(&self, mut hooks: Vec<Hook>) {
        while !hooks.is_empty() {
            hooks.retain(|hook| match self.procs.stands(hook.id) {
                Stands::Runs if hook.by.passed() => {
                    let killed = self.procs.kill(hook.id);
                    if killed != Ok(false) {
                        let timed_out = format!("timed out after {}ms", hook.wait.as_millis());
                        let outcome = ended(&killed, timed_out);
                        self.log.line(&format!("Hooks: {} {outcome}", hook.named));
                    }
                    false
                }
                Stands::Runs => true,
                Stands::Ended(status) => {
                    self.log.line(&finished(hook, status));
                    false
                }
                Stands::Gone => false,
            });
            if !hooks.is_empty() {
                pause(TICK);
            }
        }
    }

    /// Writes the end of hooks in the background that ended, and forgets them.
    fn reap(&mut self) {
        let procs = self.procs.clone();
        let log = self.log.clone();
        self.background.retain(|hook| match procs.stands(hook.id) {
            Stands::Runs => true,
            Stands::Ended(status) => {
                log.line(&finished(hook, status));
                false
            }
            Stands::Gone => false,
        });
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        if let Some(status) = self.status.take() {
            status.stop();
        }
        // After the end, which wrote what failed: nothing is left to end.
        let _ = self.procs.end();
    }
}

/// Gives each hook its input on its standard input and closes it, each from a thread of its own,
/// so that a hook that reads nothing holds nothing up.
fn feed(hooks: &mut [Hook], input: &str) {
    for hook in hooks {
        hook.by = Deadline::after(hook.wait);
        if let Some(mut stdin) = hook.stdin.take() {
            let bytes = input.as_bytes().to_vec();
            thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
            });
        }
    }
}

/// The line of a hook that ended: its exit code, and what it printed.
fn finished(hook: &Hook, status: ExitStatus) -> String {
    let code = status
        .code()
        .map_or_else(|| "no status".to_owned(), |code| format!("status {code}"));
    format!(
        "Hooks: {} finished with {code}; {}",
        hook.named,
        hook.printed.said()
    )
}

/// One update of the status line, with where the thread of the status line tells how it went.
struct Update {
    input: String,
    /// Whether the next update comes within the time that holds this one back, and takes its
    /// place ([`Then::Soon`]).
    held: bool,
    told: Sender<Told>,
}

/// What became of an update.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Told {
    /// It was held back and a later one took its place: it never ran.
    Dropped,
    /// Its run started.
    Started,
    /// Its run ended, or was cancelled or killed.
    Ended,
}

/// The status line of an interactive session: a thread that holds updates back and runs them.
struct StatusLine {
    updates: Option<Sender<Update>>,
    thread: Option<JoinHandle<()>>,
    procs: Procs,
}

impl StatusLine {
    /// Starts the thread that shows the status line, which runs its command with `procs`.
    fn start(shows: Shows, procs: Procs) -> Self {
        let (updates, taken) = mpsc::channel();
        let thread = thread::spawn(move || shows.run(&taken));
        Self {
            updates: Some(updates),
            thread: Some(thread),
            procs,
        }
    }

    /// Sends an update, and waits as `then` says.
    fn update(&self, input: &str, then: Then) {
        let Some(updates) = &self.updates else {
            return;
        };
        let (told, hears) = mpsc::channel();
        if updates
            .send(Update {
                input: input.to_owned(),
                held: then == Then::Soon,
                told,
            })
            .is_err()
        {
            return;
        }
        match then {
            Then::Soon => {}
            // Whatever comes first: the start, or an end without one.
            Then::Started => {
                let _ = hears.recv();
            }
            Then::Ran => while let Ok(Told::Started) = hears.recv() {},
        }
    }

    /// Ends the thread, which cancels a run in flight.
    fn stop(mut self) {
        self.updates.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The thread of the status line.
struct Shows {
    command: Registered,
    shells: Shells,
    project: String,
    /// The variables `env` of the settings file.
    env: BTreeMap<String, String>,
    procs: Procs,
    log: Log,
}

/// A run of the status line in flight.
struct Run {
    id: u64,
    by: Deadline,
    told: Sender<Told>,
    output: Receiver<Vec<u8>>,
}

impl Shows {
    fn run(&self, updates: &Receiver<Update>) {
        let mut held: Option<Update> = None;
        let mut running: Option<Run> = None;
        loop {
            let came = if running.is_some() {
                updates.recv_timeout(TICK)
            } else {
                updates.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match came {
                Ok(update) => {
                    // A new update cancels the run in flight, and takes the place of the one
                    // held back.
                    if let Some(run) = running.take() {
                        self.cancel(run);
                    }
                    if let Some(before) = held.take() {
                        let _ = before.told.send(Told::Dropped);
                    }
                    if update.held {
                        held = Some(update);
                    } else {
                        running = self.begin(update);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    if let Some(run) = running.take() {
                        self.cancel(run);
                    }
                    if let Some(before) = held.take() {
                        let _ = before.told.send(Told::Dropped);
                    }
                    return;
                }
            }
            if let Some(run) = running.take() {
                running = self.look(run);
            }
        }
    }

    /// Starts the run of an update.
    fn begin(&self, update: Update) -> Option<Run> {
        let shown = self.command.shown();
        let started = self
            .command
            .launch(&self.project, &self.shells)
            .map_err(io::Error::other)
            .and_then(|launch| {
                let mut command = Command::new(&launch.argv[0]);
                command.args(&launch.argv[1..]).current_dir(&self.project);
                environment(&mut command, &self.env);
                command
                    .env("COLUMNS", COLUMNS)
                    .env("LINES", LINES)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null());
                self.procs.start(&mut command, launch.shell)
            });
        let (id, stdin) = match started {
            Ok(Some(started)) => started,
            Ok(None) => {
                let _ = update.told.send(Told::Ended);
                return None;
            }
            Err(error) => {
                self.log
                    .line(&format!("Status line: [{shown}] failed to start: {error}"));
                let _ = update.told.send(Told::Ended);
                return None;
            }
        };
        let (sender, output) = mpsc::channel();
        let (stdout, _) = self.procs.outputs(id);
        thread::spawn(move || {
            let mut out = Vec::new();
            if let Some(stdout) = stdout {
                let _ = stdout.take(OUTPUT_MOST).read_to_end(&mut out);
            }
            let _ = sender.send(out);
        });
        if let Some(mut stdin) = stdin {
            let bytes = update.input.into_bytes();
            thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
            });
        }
        let _ = update.told.send(Told::Started);
        Some(Run {
            id,
            by: Deadline::after(STATUS_MOST),
            told: update.told,
            output,
        })
    }

    /// Looks whether a run ended, and shows its line where it did: gives back the run while it
    /// runs.
    fn look(&self, run: Run) -> Option<Run> {
        match self.procs.stands(run.id) {
            Stands::Runs if run.by.passed() => {
                let killed = self.procs.kill(run.id);
                let timed_out = format!("timed out after {}ms", STATUS_MOST.as_millis());
                self.log.line(&format!(
                    "Status line: [{}] {}",
                    self.command.shown(),
                    ended(&killed, timed_out)
                ));
            }
            Stands::Runs => return Some(run),
            Stands::Ended(status) => self.show(&run, status),
            Stands::Gone => {}
        }
        let _ = run.told.send(Told::Ended);
        None
    }

    /// Cancels a run in flight. One that ended before it is shown as it ended.
    fn cancel(&self, run: Run) {
        match self.procs.stands(run.id) {
            Stands::Runs => {
                let killed = self.procs.kill(run.id);
                self.log.line(&format!(
                    "Status line: [{}] {}",
                    self.command.shown(),
                    ended(&killed, "cancelled".to_owned())
                ));
            }
            Stands::Ended(status) => self.show(&run, status),
            Stands::Gone => {}
        }
        let _ = run.told.send(Told::Ended);
    }

    /// Shows the line of a run that ended, and writes how it ended.
    fn show(&self, run: &Run, status: ExitStatus) {
        if let Ok(out) = run.output.recv_timeout(OUTPUT_WAIT)
            && let Some(Ok(line)) = BufReader::new(out.as_slice()).lines().next()
        {
            // A message, let go where it cannot be written: the reader of standard error may be
            // gone.
            let _ = io::stderr().write_all(format!("status-line: {line}\n").as_bytes());
        }
        let code = status
            .code()
            .map_or_else(|| "no status".to_owned(), |code| format!("status {code}"));
        self.log.line(&format!(
            "Status line: [{}] finished with {code}",
            self.command.shown()
        ));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// `cat` with its input piped from the test: it runs until the test ends it.
    fn cat() -> Child {
        Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("`cat` starts")
    }

    #[test]
    fn a_process_that_was_killed_and_not_reaped_is_gone() {
        let mut shell = cat();
        let mut under = cat();
        let ended = end_process_with(
            &mut shell,
            true,
            |_| {
                under
                    .kill()
                    .map(|()| vec![under.id().to_string()])
                    .map_err(|error| error.to_string())
            },
            TREE_GONE,
        );
        let _ = under.wait();
        assert_eq!(
            ended,
            Ok(()),
            "the end of a shell does not count as gone a process under it that it killed and that nothing reaped, a zombie, whose files are closed"
        );
    }

    #[test]
    fn a_process_that_still_runs_fails_the_end_with_its_id() {
        let mut shell = cat();
        let mut under = cat();
        let pid = under.id().to_string();
        let ended = end_process_with(
            &mut shell,
            true,
            |_| Ok(vec![pid.clone()]),
            Duration::from_millis(100),
        );
        let _ = under.kill();
        let _ = under.wait();
        assert!(
            ended.as_ref().is_err_and(|why| why.contains(&pid)),
            "the end of a shell gives {ended:?} where the process {pid} under it still runs, where it was to give an error that names it"
        );
    }
}
