//! The one runner of scripts: a command on this node, under a limit of time, with its end and its
//! last lines kept.
//!
//! The script rung of a template runs through it, and so does the script that checks an item of a
//! checklist. It runs outside of every harness and its permissions, as the person who runs the
//! daemon, so:
//!
//! - **A yes goes before it.** [`start`] takes a [`Yes`], which says who let the command run: Hive
//!   ships it, the person confirmed the template in this version, or a rule or an answer of the
//!   person allowed it. The runner asks nobody and judges nothing. The value is there so that no
//!   caller starts a command without having to say why it may.
//! - **It gets no variable by accident.** The environment is built from nothing: those of [`KEPT`]
//!   that the daemon's own process has, and what the caller adds. No name of Hive, no token and no
//!   other variable of the daemon passes. Of `PATH` it gets the absolute folders, and those of the
//!   system where none is left: any other would be a folder of the work that the script judges. For
//!   the same reason `cmd` looks for no program in the folder that it runs in, and neither does one
//!   that a file of the script starts.
//! - **No shell reads it** unless the definition names one, since the default shell differs on the
//!   three systems. A program without a folder is looked for in `PATH`, on Windows with the endings
//!   of `PATHEXT`. One with a folder is taken from the folder of the script on, `..` too, and an
//!   absolute one as it stands.
//! - **It ends.** At its limit, at a stop, and once the program that was started has ended, the
//!   whole tree is ended, so that no script leaves a process behind. On Windows the tree is a job
//!   object, which the program is in before it runs and which no process leaves. On macOS and Linux
//!   it is the group of the program, which leads a session of its own, so that it cannot leave that
//!   group itself. It loses the terminal of the daemon by that, where the daemon has one: `/dev/tty`
//!   does not open, so a program that asks there for a password, as `ssh`, `sudo` and `git` do, fails
//!   and does not wait for an answer, and no key that is pressed there reaches the script. The group
//!   has two gaps:
//!   - A process of it that makes a group or a session of its own, as `setsid`, the job control of a shell
//!     and a detached child of Node do, runs on past the end and past the limit. Where it holds
//!     neither end of what the script prints, nothing says so ([`Ended::closed`]).
//!   - Where the daemon is killed, the script runs on without a limit, and nobody waits for it. On
//!     Windows the job ends with the daemon, and the script with the job.
//!
//!   [`Running::id`] and [`Running::began`] are there for who closes both: a keeper of its own for
//!   each script, and the end of what an earlier daemon recorded. Until those stand, no template and
//!   no rule starts a script on a daemon.
//! - **What it prints is read to its end and not kept to its end.** Megabytes hold up neither the
//!   script nor the daemon: the last bytes are kept, by the limit of the caller, and no line is torn
//!   by one of the other pipe (`tail.rs`).
//!
//! What was printed is raw. It may hold the value of a secret, so the caller has it pass the
//! sanitizer before it is stored, shown or given to a model, and cuts it to its last lines only
//! after that ([`last_lines`]). Where what is kept is not all ([`Tail::cut`]), a value of several lines
//! may stand there without its first ones, so the caller tells the sanitizer that too.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak, mpsc};

use hive_core::clock::Clock;
use hive_core::name::{RuleName, TemplateName};
use hive_core::needs::NeedsYouId;
use hive_core::plan::DefinitionVersion;
use hive_core::task::ExitStatus;
use hive_core::time::{Duration, Timestamp};
use hive_registry::kinds::template::{Script, Shell};

mod tail;
mod tree;

pub use tail::{Tail, last_lines};

use tail::{Of, Printed};
use tree::Tree;

/// The variables of the daemon's own process that a script gets, where the daemon has them: what a
/// system needs to start a program, where the person's own files and tools stand, and the language.
/// On Windows a name is found in any case.
pub const KEPT: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "TEMP",
    "TMP",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "USERPROFILE",
    "USERNAME",
    "HOMEDRIVE",
    "HOMEPATH",
    "LOCALAPPDATA",
    "APPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROCESSOR_ARCHITECTURE",
    "NUMBER_OF_PROCESSORS",
    "CARGO_HOME",
    "RUSTUP_HOME",
];

/// How long an ended tree has to be gone and what it printed to be read to its end, both together.
const GONE: std::time::Duration = std::time::Duration::from_secs(10);

/// Who let a command run. The caller records it with the end.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Yes {
    /// The template ships with Hive.
    Shipped(TemplateName),
    /// The person confirmed the template in this version.
    Confirmed {
        /// The template.
        template: TemplateName,
        /// The version that was confirmed.
        version: DefinitionVersion,
    },
    /// A rule that the person confirmed allows it.
    Rule(RuleName),
    /// The person said so, by the answer to an item.
    Person(NeedsYouId),
}

/// A command to start.
#[derive(Clone, PartialEq, Eq)]
pub struct Start {
    /// The program and its arguments, or the text of a shell.
    pub script: Script,
    /// The folder it runs in, such as the worktree of its agent.
    pub folder: PathBuf,
    /// The variables that the caller adds. One of these replaces one of [`KEPT`].
    pub added: Vec<(OsString, OsString)>,
    /// The most that it may take, counted from the call of [`Running::end`], which the caller makes
    /// at once: a script whose end nobody waits for has no limit.
    pub within: Duration,
    /// The most bytes kept of what it prints, the last ones.
    pub kept: usize,
}

/// The kind of the script and the names of the variables alone: the command and the values may hold
/// what the sanitizer has not seen.
impl fmt::Debug for Start {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let script = match &self.script {
            Script::Words { arguments, .. } => format!("a program, {} arguments", arguments.len()),
            Script::Shell { shell, text } => format!("{shell:?}, {} bytes", text.len()),
        };
        let added: Vec<&OsString> = self.added.iter().map(|(name, _)| name).collect();
        f.debug_struct("Start")
            .field("script", &script)
            .field("added", &added)
            .field("within", &self.within)
            .field("kept", &self.kept)
            .finish_non_exhaustive()
    }
}

/// Why a command did not start. No message repeats the command, which may hold what the sanitizer
/// has not seen.
#[derive(Debug)]
pub enum NotStarted {
    /// The folder is none.
    Folder,
    /// The program, or the shell that the definition names, stands in no folder of `PATH`.
    NotInPath,
    /// The program is named with a folder, and no file that can be started stands there.
    NotThere,
    /// Windows has no `bash` or `sh` in `PATH` that is taken.
    NoShell {
        /// Whether its own stands there, which starts another system.
        of_windows: bool,
    },
    /// The program is there, and the system finds nothing that runs it.
    NoInterpreter,
    /// The system did not start it, or did not hold it so that it could be ended.
    System(io::Error),
}

impl fmt::Display for NotStarted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folder => f.write_str("the folder that the script runs in is not there"),
            Self::NotInPath => f.write_str(
                "the program of the script was not found on this node: it stands in no folder of PATH",
            ),
            Self::NotThere => f.write_str(
                "the program of the script is named with a folder, and no file that can be started stands there, seen from the folder that the script runs in",
            ),
            Self::NoShell { of_windows } => {
                let but = if *of_windows {
                    " but the one of Windows, which starts another system and is not taken"
                } else {
                    ""
                };
                write!(
                    f,
                    "this node has no such shell in PATH{but}: put the folder `bin` of Git for Windows into PATH"
                )
            }
            Self::NoInterpreter => f.write_str(
                "the program of the script is there, and what runs it is not: its first line names an interpreter that this node has not, or ends with a carriage return",
            ),
            Self::System(error) => write!(f, "the system did not start the script: {error}"),
        }
    }
}

impl std::error::Error for NotStarted {}

/// How a script ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// By itself.
    Exited(ExitStatus),
    /// It ran past its limit and was ended. It did not pass, whatever its program returned.
    TimedOut {
        /// The end of its program as the system gave it, such as the signal 9, or `None` where
        /// the program was not gone in time. It is 0 where the program ended by itself at the
        /// moment of the limit.
        exit: Option<ExitStatus>,
    },
    /// It was stopped, which is no failure of it.
    Stopped,
}

/// The end of a script.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ended {
    /// How it ended.
    pub how: How,
    /// How long it took.
    pub took: Duration,
    /// The last of what it printed, its output and its errors together, line by line in the order in
    /// which the lines ended.
    pub printed: Tail,
    /// The last of its output alone.
    pub output: Tail,
    /// Whether both ends of what it printed were closed in time. Where they were not, a process that
    /// it started is out of the tree and holds them. Where they were, that says nothing of a process
    /// that is out of the tree and holds neither, as a service that writes to a file of its own.
    pub closed: bool,
    /// Whether the system took the end of the tree and its program was gone after it. Where not, a
    /// process of the tree may run on. A process of another user in the tree, as one of `sudo`, is not ended, and macOS and
    /// Linux say so only where the tree held no other.
    pub tree_ended: bool,
}

/// A program that ended, or whose wait failed. Dropping it reaps it, so that a script whose end nobody
/// took stays no zombie of the daemon.
struct Unreaped(Child);

impl Drop for Unreaped {
    fn drop(&mut self) {
        let _ = self.0.wait();
    }
}

/// What the threads of a script tell the one that waits for its end.
#[derive(Default)]
struct State {
    /// Its program, once it ended, and whether the wait for it went well. It is not yet reaped on
    /// macOS and Linux.
    ended: Option<(Unreaped, io::Result<()>)>,
    /// Whether somebody stopped it before its program ended.
    stopped: bool,
    /// How many ends of what it prints are open.
    open: usize,
}

/// The state, and the wait for it to change.
#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state and wakes who waits for it.
    fn tell(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state());
        self.changed.notify_all();
    }

    /// The state once `waits` no longer holds of it, or once `within` passed.
    fn wait(
        &self,
        within: std::time::Duration,
        waits: impl FnMut(&mut State) -> bool,
    ) -> MutexGuard<'_, State> {
        self.changed
            .wait_timeout_while(self.state(), within, waits)
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }
}

/// A script that runs. Dropping it ends its tree.
pub struct Running {
    tree: Tree,
    shared: Arc<Shared>,
    printed: Arc<Printed>,
    id: u32,
    began: Timestamp,
    within: Duration,
    /// [`GONE`], and shorter in a test.
    gone: std::time::Duration,
}

impl fmt::Debug for Running {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Running")
            .field("id", &self.id)
            .field("began", &self.began)
            .field("within", &self.within)
            .finish_non_exhaustive()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.end_tree();
    }
}

/// A handle that stops a script from another thread.
#[derive(Clone)]
pub struct Stopper(Weak<Shared>);

impl fmt::Debug for Stopper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Stopper")
    }
}

impl Stopper {
    /// Stops the script. One that has ended already stays as it ended.
    pub fn stop(&self) {
        if let Some(shared) = self.0.upgrade() {
            shared.tell(|state| state.stopped |= state.ended.is_none());
        }
    }
}

/// The variables that a script gets: those of [`KEPT`] among `own`, and then `added`.
pub fn environment(
    own: impl IntoIterator<Item = (OsString, OsString)>,
    added: &[(OsString, OsString)],
) -> BTreeMap<OsString, OsString> {
    let same = |one: &OsStr, other: &OsStr| {
        if cfg!(windows) {
            one.eq_ignore_ascii_case(other)
        } else {
            one == other
        }
    };
    let mut all: BTreeMap<OsString, OsString> = own
        .into_iter()
        .filter(|(name, _)| KEPT.iter().any(|kept| same(name, OsStr::new(kept))))
        .collect();
    if cfg!(windows) {
        // Else `cmd` looks in the folder that it runs in before it looks in `PATH`.
        all.insert("NoDefaultCurrentDirectoryInExePath".into(), "1".into());
    }
    for (name, value) in added {
        all.retain(|known, _| !same(known, name));
        all.insert(name.clone(), value.clone());
    }
    // A shell without a `PATH`, or with an empty one, takes a default of its own, in which the folder
    // that it runs in may stand. So it has one always.
    let known = all.keys().find(|name| same(name, OsStr::new("PATH")));
    let name = known.cloned().unwrap_or_else(|| "PATH".into());
    let mut left = all.get(&name).map_or_else(Vec::new, |value| folders(value));
    if left.is_empty() {
        left = of_the_system(&all);
    }
    all.insert(name, std::env::join_paths(left).unwrap_or_default());
    all
}

/// The folders in which a system keeps the programs that every one of its machines has.
fn of_the_system(variables: &BTreeMap<OsString, OsString>) -> Vec<PathBuf> {
    if cfg!(windows) {
        let root = value_of(variables, "SYSTEMROOT").map(PathBuf::from);
        let root = root.filter(|root| root.is_absolute());
        root.map_or_else(Vec::new, |root| vec![root.join("System32"), root])
    } else {
        vec!["/usr/bin".into(), "/bin".into()]
    }
}

/// The value of a variable, by its name in any case, as Windows has them.
fn value_of(variables: &BTreeMap<OsString, OsString>, wanted: &str) -> Option<OsString> {
    let mut all = variables.iter();
    all.find(|(name, _)| name.eq_ignore_ascii_case(wanted))
        .map(|(_, value)| value.clone())
}

/// The folders of a `PATH` in which a program is looked for: the absolute ones. An empty one, `.` and
/// any other that is not absolute would be a folder of the script's own.
fn folders(path: &OsStr) -> Vec<PathBuf> {
    std::env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .collect()
}

/// Starts a thread that waits for one thing and works on it, so that a script starts only once every
/// thread that it needs is there.
fn worker<T: Send + 'static>(
    name: &str,
    work: impl FnOnce(T) + Send + 'static,
) -> Result<mpsc::Sender<T>, NotStarted> {
    let (give, given) = mpsc::channel();
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            if let Ok(thing) = given.recv() {
                work(thing);
            }
        })
        .map_err(NotStarted::System)?;
    Ok(give)
}

/// Starts a command that `yes` let run, with the environment of `own` ([`environment`]).
pub fn start(
    start: &Start,
    yes: &Yes,
    own: impl IntoIterator<Item = (OsString, OsString)>,
    clock: &dyn Clock,
) -> Result<Running, NotStarted> {
    // The reason is the caller's to record. It is taken here so that no call goes without one.
    let _ = yes;
    if !start.folder.is_dir() {
        return Err(NotStarted::Folder);
    }
    let variables = environment(own, &start.added);
    let mut command = command(&start.script, &start.folder, &variables)?;
    command
        .current_dir(&start.folder)
        .env_clear()
        .envs(&variables)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let shared = Arc::new(Shared::default());
    let printed = Arc::new(Printed::new(start.kept));
    let waiter = {
        let shared = Arc::clone(&shared);
        worker("a script's end", move |mut program: Unreaped| {
            let waited = tree::wait_unreaped(&mut program.0);
            shared.tell(|state| state.ended = Some((program, waited)));
        })?
    };
    let (outputs, errors) = (
        reader(&shared, &printed, Of::Output)?,
        reader(&shared, &printed, Of::Errors)?,
    );
    let began = clock.now();
    let (mut child, tree) = tree::start(&mut command).map_err(|error| {
        // The folder and the program were found, so what is missing is what runs it.
        if error.kind() == io::ErrorKind::NotFound {
            NotStarted::NoInterpreter
        } else {
            NotStarted::System(error)
        }
    })?;
    let id = child.id();
    shared.state().open = 2;
    // Each of the three threads waits for its one thing, so none of them is refused.
    if let Some(pipe) = child.stdout.take() {
        let _ = outputs.send(Box::new(pipe));
    }
    if let Some(pipe) = child.stderr.take() {
        let _ = errors.send(Box::new(pipe));
    }
    let _ = waiter.send(Unreaped(child));
    Ok(Running {
        tree,
        shared,
        printed,
        id,
        began,
        within: start.within,
        gone: GONE,
    })
}

/// A thread that reads one end of what a script prints to its end, and then says that it closed.
fn reader(
    shared: &Arc<Shared>,
    printed: &Arc<Printed>,
    of: Of,
) -> Result<mpsc::Sender<Box<dyn io::Read + Send>>, NotStarted> {
    let (shared, printed) = (Arc::clone(shared), Arc::clone(printed));
    worker(
        "what a script prints",
        move |pipe: Box<dyn io::Read + Send>| {
            printed.read(pipe, of);
            shared.tell(|state| state.open = state.open.saturating_sub(1));
        },
    )
}

impl Running {
    /// A handle that stops it from another thread.
    pub fn stopper(&self) -> Stopper {
        Stopper(Arc::downgrade(&self.shared))
    }

    /// The id of its program, which on macOS and Linux is that of its group. Another process may have
    /// the number once the script ended, so who keeps it keeps [`Running::began`] beside it.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// When it was started, by the clock of the daemon.
    pub fn began(&self) -> Timestamp {
        self.began
    }

    /// Ends its tree. Where the wait for its program failed, nothing says that its id is still its
    /// own, so on macOS and Linux nothing is ended by it.
    fn end_tree(&self) -> io::Result<()> {
        let known = !matches!(&self.shared.state().ended, Some((_, Err(_))));
        self.tree.end(known)
    }

    /// Waits for its end, or ends it at its limit or at a stop, and gives how it ended with the
    /// last of what it printed.
    pub fn end(self, clock: &dyn Clock) -> Ended {
        let limit = std::time::Duration::from_millis(self.within.as_millis());
        let cut = {
            let state = (self.shared).wait(limit, |state| state.ended.is_none() && !state.stopped);
            match (&state.ended, state.stopped) {
                (_, true) => Cut::Stop,
                (Some(_), false) => Cut::No,
                (None, false) => Cut::Limit,
            }
        };
        let took = clock
            .now()
            .unix_millis()
            .saturating_sub(self.began.unix_millis());
        // Whatever ended the script, what it started goes with it. On macOS and Linux its program
        // is not reaped before this, so that its id still names the group.
        let took_it = self.end_tree().is_ok();
        let (program, closed) = {
            let mut state =
                (self.shared).wait(self.gone, |state| state.ended.is_none() || state.open > 0);
            (state.ended.take(), state.open == 0)
        };
        let tree_ended = took_it && program.is_some();
        let status = program.and_then(|(mut program, waited)| {
            waited.ok()?;
            program.0.wait().ok()
        });
        let (printed, output) = self.printed.taken();
        Ended {
            how: how(cut, status),
            took: Duration::from_millis(u64::try_from(took).unwrap_or(0)).unwrap_or(self.within),
            printed,
            output,
            closed,
            tree_ended,
        }
    }
}

/// How a script ended, by what ended the wait for it and the status of its program, where that was
/// gone in time and can be read.
fn how(cut: Cut, status: Option<std::process::ExitStatus>) -> How {
    match cut {
        // A program whose end cannot be read did not pass.
        Cut::No => How::Exited(status.map_or(ExitStatus::Code { code: u32::MAX }, exit)),
        Cut::Limit => How::TimedOut {
            exit: status.map(exit),
        },
        Cut::Stop => How::Stopped,
    }
}

/// What ended the wait for a script.
#[derive(Clone, Copy)]
enum Cut {
    /// Its program ended by itself.
    No,
    /// The limit came.
    Limit,
    /// It was stopped.
    Stop,
}

/// How a program ended, as Hive writes it.
fn exit(status: std::process::ExitStatus) -> ExitStatus {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        let signal = status
            .signal()
            .and_then(|signal| u32::try_from(signal).ok());
        if let Some(signal) = signal.and_then(std::num::NonZeroU32::new) {
            return ExitStatus::Signal { signal };
        }
    }
    // A status without a code or a signal does not occur: it would be a program that still runs.
    let code = status.code().map_or(u32::MAX, i32::cast_unsigned);
    ExitStatus::Code { code }
}

/// The command of a script, its program found.
fn command(
    script: &Script,
    folder: &Path,
    variables: &BTreeMap<OsString, OsString>,
) -> Result<Command, NotStarted> {
    match script {
        Script::Words { program, arguments } => {
            let mut command = Command::new(find(program, folder, variables)?);
            command.args(arguments);
            Ok(command)
        }
        Script::Shell { shell, text } => {
            let (name, before): (&str, &[&str]) = match shell {
                Shell::Sh => ("sh", &["-c"]),
                Shell::Bash => ("bash", &["-c"]),
                Shell::Pwsh => ("pwsh", &["-NoProfile", "-NonInteractive", "-Command"]),
                Shell::Cmd => ("cmd", &["/d", "/s", "/c"]),
            };
            let mut command = Command::new(find(name, folder, variables)?);
            command.args(before);
            #[cfg(windows)]
            if *shell == Shell::Cmd {
                use std::os::windows::process::CommandExt as _;
                // `cmd` reads its line by rules of its own: with `/s` it takes off the outer
                // quotes and runs what stands between them as it stands.
                command.raw_arg(format!("\"{text}\""));
                return Ok(command);
            }
            command.arg(text);
            Ok(command)
        }
    }
}

/// The program of a name: from `folder` on where the name has a folder, and else in `PATH`.
fn find(
    name: &str,
    folder: &Path,
    variables: &BTreeMap<OsString, OsString>,
) -> Result<PathBuf, NotStarted> {
    let has_folder = name.contains('/') || (cfg!(windows) && name.contains('\\'));
    let places: Vec<PathBuf> = if has_folder {
        vec![folder.to_owned()]
    } else {
        folders(&value_of(variables, "PATH").unwrap_or_default())
    };
    let mut endings = vec![String::new()];
    if cfg!(windows) {
        let known = value_of(variables, "PATHEXT")
            .and_then(|text| text.into_string().ok())
            .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".to_owned());
        let known: Vec<String> = known
            .split(';')
            .filter(|ending| ending.starts_with('.'))
            .map(str::to_owned)
            .collect();
        let whole = known.iter().any(|ending| {
            name.to_ascii_lowercase()
                .ends_with(&ending.to_ascii_lowercase())
        });
        // A file without an ending, as the script for `sh` that npm puts beside its own for `cmd`,
        // is no program of Windows.
        if !whole {
            endings = known;
        }
    }
    let is_shell = cfg!(windows) && !has_folder && matches!(name, "bash" | "sh");
    let root = value_of(variables, "SYSTEMROOT").map(PathBuf::from);
    let (of_windows, places): (Vec<PathBuf>, Vec<PathBuf>) = (places.into_iter())
        .partition(|path| is_shell && starts_another_system(path, root.as_deref()));
    let first = |places: &[PathBuf]| {
        let named = |path: &PathBuf, ending: &String| path.join(format!("{name}{ending}"));
        (places.iter())
            .flat_map(|path| endings.iter().map(move |ending| named(path, ending)))
            .find(|file| is_program(file))
    };
    first(&places).ok_or_else(|| {
        if is_shell {
            let of_windows = first(&of_windows).is_some();
            NotStarted::NoShell { of_windows }
        } else if has_folder {
            NotStarted::NotThere
        } else {
            NotStarted::NotInPath
        }
    })
}

/// Whether a `bash` in a folder of Windows is the one that starts another system, whose paths differ:
/// that of the folder of Windows itself, and that of the folder in which the store puts the names of
/// its programs. Windows tells no case apart in the name of a folder.
fn starts_another_system(folder: &Path, root: Option<&Path>) -> bool {
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    let folder = lower(folder);
    root.is_some_and(|root| folder.starts_with(lower(root)))
        || folder.file_name() == Some(OsStr::new("windowsapps"))
}

/// Whether a file can be started: a file, and on macOS and Linux one that somebody may run.
fn is_program(file: &Path) -> bool {
    // A program of the store of Windows stands in `PATH` as a name that leads to it and that nobody can
    // open, as `pwsh.exe` does. The name itself can be read.
    let of_the_store = |error| {
        if cfg!(windows) {
            file.symlink_metadata()
        } else {
            Err(error)
        }
    };
    let Ok(found) = file.metadata().or_else(of_the_store) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if found.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    found.is_file()
}

#[cfg(test)]
mod tests;
