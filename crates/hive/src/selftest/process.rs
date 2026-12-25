//! One child of the selftest: started with its words, its input and its environment, timed from its
//! start to its end by the clock, and ended where it passes its bound.
//!
//! A thread waits for the child, and the selftest waits for that thread on a channel within the
//! bound (`recv_timeout`), which is the wait of a channel that the testing page allows, and reads
//! the clock as that wait returns. So the time of a child is not that of a pause: a hook that takes
//! 12 ms reads as 12 ms on every system, to the millisecond of
//! [`SystemClock`](crate::daemon::sources::SystemClock). Where the bound passes, the child is
//! ended with every process that it started, by the system's own program, since the workspace
//! denies unsafe code, and the run says that it timed out. On Windows that is
//! `taskkill /PID <id> /T /F`, which ends the tree of the child. On macOS and Linux each child
//! starts as the leader of a process group of its own, and `kill -KILL -- -<id>` ends that group,
//! so a process that the child started under `sh -c` ends with it.
//!
//! Every program of the system that the selftest starts, `kill`, `ps`, `id` and the programs of
//! `System32` of Windows, is started by its full path (`system_program`, `unix_program`),
//! never through the path of programs, so that a program of that name that comes first there is
//! not started.
//!
//! Two more threads read its standard output and error, each up to [`OUTPUT_MOST`]: what a child
//! writes past it is read and dropped, so that a child is never held by a full pipe. Once the child
//! has ended, each reader has [`READ_GRACE`] to reach the end of its pipe. A process that the child
//! started and that outlives it, as the daemon that `hive daemon start` starts, may hold the pipe
//! open: the run then keeps what was read and lets that reader go on alone. A fourth thread writes
//! the input, so that a child that does not read it holds nothing either.
//!
//! On Windows a child starts with no window of its own (`CREATE_NO_WINDOW`), so that a selftest
//! that a carrier starts without a console shows nothing on the desktop of the person.
//!
//! A child gets the environment that the selftest gives it ([`Children`]) and no other: the
//! variables of the system that a process needs, `HIVE_HOME`, `CLAUDE_CONFIG_DIR` and the temporary
//! folder of the prefix, [`IN_SESSION_VAR`], and none whose name starts with `ANTHROPIC_`, `CLAUDE_`
//! or `HIVE_` beyond those, so that nothing of a real account, profile or home reaches it.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hive_core::clock::Clock;
use hive_core::place::System;

use super::Env;
use super::identity;
use super::prefix::{Prefix, lexical};
use super::timing;

/// The most of each output of a child that the selftest keeps.
pub const OUTPUT_MOST: usize = 1 << 20;

/// How long each reader of an output of a child has to reach its end once the child has ended.
pub const READ_GRACE: Duration = Duration::from_secs(2);

/// How long the selftest waits for a child that it ended to be gone.
pub const ENDED_WAIT: Duration = Duration::from_secs(10);

/// The variables of the system that a child keeps, where the selftest's own process has them. On
/// Windows a name is found in any case, as the system finds it.
pub const SYSTEM_VARS: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LC_ALL",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "USERPROFILE",
    "LOCALAPPDATA",
    "APPDATA",
    "USERNAME",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROCESSOR_ARCHITECTURE",
];

/// The variables that the selftest sets for every child to the prefix's own folders.
pub const PREFIX_VARS: &[&str] = &["HIVE_HOME", "CLAUDE_CONFIG_DIR", "TMPDIR", "TEMP", "TMP"];

/// The variable that says to `hive daemon start` that a start in the shell of a session of a harness
/// is meant, where it would refuse it: such a daemon ends with the session. The selftest sets it to
/// `1` for every child, whatever its own process was given. The daemon of a prefix ends with the
/// selftest, which may well run in such a shell.
pub const IN_SESSION_VAR: &str = "HIVE_START_IN_SESSION";

/// The environment that every child of one selftest gets.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Children {
    /// The variables, whole.
    pub vars: BTreeMap<String, OsString>,
}

impl Children {
    /// The environment of the children of a selftest in `prefix`, from the selftest's own `env`:
    /// each of [`SYSTEM_VARS`] that it has, by the name it has, then `HIVE_HOME`, `CLAUDE_CONFIG_DIR`
    /// and the temporary folder of the prefix, and [`IN_SESSION_VAR`].
    pub fn of(env: &Env, prefix: &Prefix) -> Self {
        let mut vars = BTreeMap::new();
        for name in SYSTEM_VARS {
            if let Some((name, value)) = env.entry(name) {
                vars.insert(name.clone(), value.clone());
            }
        }
        vars.insert("HIVE_HOME".to_owned(), prefix.home().into_os_string());
        vars.insert(
            "CLAUDE_CONFIG_DIR".to_owned(),
            prefix.harness().into_os_string(),
        );
        for name in ["TMPDIR", "TEMP", "TMP"] {
            vars.insert(name.to_owned(), prefix.temp().into_os_string());
        }
        vars.insert(IN_SESSION_VAR.to_owned(), OsString::from("1"));
        Self { vars }
    }
}

/// One child to start.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Child {
    /// The program, by its full path.
    pub program: PathBuf,
    /// Its words.
    pub args: Vec<OsString>,
    /// Its folder.
    pub folder: PathBuf,
    /// What it gets on its standard input, which is then closed.
    pub input: Vec<u8>,
    /// The most that it may run.
    pub bound: Duration,
}

/// How a child ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ran {
    /// Its process id, which the system may give another process once it has ended.
    pub id: u32,
    /// Its exit code, or `None` where it ended by a signal or was ended at its bound.
    pub code: Option<i32>,
    /// What it wrote on its standard output, up to [`OUTPUT_MOST`].
    pub output: Vec<u8>,
    /// What it wrote on its standard error, up to [`OUTPUT_MOST`].
    pub errors: Vec<u8>,
    /// The time from just before its start to just after its end, in milliseconds by the clock.
    pub took_ms: u64,
    /// Whether it passed its bound and was ended.
    pub timed_out: bool,
}

impl Ran {
    /// Whether it ended with 0 within its bound.
    pub fn passed(&self) -> bool {
        self.code == Some(0) && !self.timed_out
    }
}

/// One output of a child, read by a thread of its own.
struct Reading {
    /// What was read, up to [`OUTPUT_MOST`].
    kept: Arc<Mutex<Vec<u8>>>,
    /// Says that the reader reached the end of the pipe.
    done: mpsc::Receiver<()>,
}

impl Reading {
    /// Starts a reader of `pipe`.
    fn of(pipe: Option<impl Read + Send + 'static>) -> Self {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let (says, done) = mpsc::channel();
        if let Some(mut pipe) = pipe {
            let into = Arc::clone(&kept);
            std::thread::spawn(move || {
                let mut buffer = [0u8; 8192];
                loop {
                    match pipe.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => {
                            let mut kept = into.lock().unwrap_or_else(|held| held.into_inner());
                            let room = OUTPUT_MOST.saturating_sub(kept.len());
                            kept.extend_from_slice(&buffer[..read.min(room)]);
                        }
                    }
                }
                let _ = says.send(());
            });
        }
        Self { kept, done }
    }

    /// What was read once the reader reached the end of its pipe, or once `grace` passed.
    fn taken(self, grace: Duration) -> Vec<u8> {
        let _ = self.done.recv_timeout(grace);
        let kept = self.kept.lock().unwrap_or_else(|held| held.into_inner());
        kept.clone()
    }
}

/// Starts `child` with the environment `children`, and waits for it within its bound.
pub fn run(child: &Child, children: &Children, clock: &dyn Clock) -> io::Result<Ran> {
    let mut command = Command::new(&child.program);
    command
        .args(&child.args)
        .current_dir(&child.folder)
        .env_clear()
        .envs(&children.vars)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// The flag of `CreateProcess` that starts a program of the console without a window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let before = clock.now();
    let mut started = command.spawn()?;
    let id = started.id();
    if let Some(mut pipe) = started.stdin.take() {
        let input = child.input.clone();
        std::thread::spawn(move || {
            let _ = pipe.write_all(&input);
        });
    }
    let output = Reading::of(started.stdout.take());
    let errors = Reading::of(started.stderr.take());
    let (says, ended) = mpsc::channel::<io::Result<ExitStatus>>();
    std::thread::spawn(move || {
        let _ = says.send(started.wait());
    });
    let (status, timed_out) = match ended.recv_timeout(child.bound) {
        Ok(status) => (Some(status), false),
        Err(RecvTimeoutError::Timeout) => {
            let _ = end_tree(id);
            (ended.recv_timeout(ENDED_WAIT).ok(), true)
        }
        Err(RecvTimeoutError::Disconnected) => (None, false),
    };
    let after = clock.now();
    let code = match status {
        Some(Ok(status)) if !timed_out => status.code(),
        Some(Err(error)) if !timed_out => return Err(error),
        _ => None,
    };
    Ok(Ran {
        id,
        code,
        output: output.taken(READ_GRACE),
        errors: errors.taken(READ_GRACE),
        took_ms: millis(timing::between(before, after)),
        timed_out,
    })
}

/// A length of time in whole milliseconds.
fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// The most that a program of the system that the selftest asks takes: `whoami`, `id`,
/// `tasklist`, `ps`, `schtasks`, `taskkill` and `kill`. A machine under load answers in seconds.
pub const SYSTEM_BOUND: Duration = Duration::from_secs(30);

/// Runs a program of the system with no input and its standard output and errors read, within
/// [`SYSTEM_BOUND`], and ends it where it passes that bound (`end` where `ends` is set), so that
/// a program of the system that hangs holds the selftest no longer than that.
pub(super) fn ask(mut command: Command, ends: bool) -> io::Result<Output> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// The flag of `CreateProcess` that starts a program of the console without a window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let started = command.spawn()?;
    let id = started.id();
    let (says, said) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = says.send(started.wait_with_output());
    });
    match said.recv_timeout(SYSTEM_BOUND) {
        Ok(output) => output,
        Err(_) => {
            if ends {
                let _ = end(id);
            }
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "a program of the system did not answer within {} s",
                    SYSTEM_BOUND.as_secs()
                ),
            ))
        }
    }
}

/// Ends the process `id`, and on Windows what it started, with the system's own program.
pub fn end(id: u32) -> io::Result<()> {
    let id = id.to_string();
    if cfg!(windows) {
        ended(&["/PID", &id, "/T", "/F"])
    } else {
        ended(&["-KILL", &id])
    }
}

/// Ends a child of [`run`] with every process that it started: its tree on Windows, and its
/// process group, which it leads, on macOS and Linux.
pub fn end_tree(id: u32) -> io::Result<()> {
    let id = id.to_string();
    if cfg!(windows) {
        ended(&["/PID", &id, "/T", "/F"])
    } else {
        ended(&["-KILL", "--", &format!("-{id}")])
    }
}

/// Runs the system's program that ends a process, `taskkill` on Windows and `kill` elsewhere,
/// with `words`.
fn ended(words: &[&str]) -> io::Result<()> {
    let mut command = Command::new(if cfg!(windows) {
        system_program("taskkill.exe")
    } else {
        unix_program("kill")
    });
    command.args(words);
    let status = ask(command, false)?.status;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the system's program that ends a process ended with {status}"
        )))
    }
}

/// Whether a process of the id `id` runs, by the system's own means: the folder of the process
/// under `/proc` on Linux, `ps -p` on macOS and on a Linux without `/proc`, and `tasklist` on
/// Windows. An error where the system does not say.
pub fn runs(id: u32) -> io::Result<bool> {
    if cfg!(windows) {
        let mut command = Command::new(system_program("tasklist.exe"));
        command.args(["/FI", &format!("PID eq {id}"), "/FO", "CSV", "/NH"]);
        let answer = ask(command, true)?;
        if !answer.status.success() {
            return Err(io::Error::other("tasklist did not answer"));
        }
        let id = id.to_string();
        return Ok(String::from_utf8_lossy(&answer.stdout)
            .lines()
            .any(|line| identity::fields(line.trim()).get(1) == Some(&id)));
    }
    if cfg!(target_os = "linux") && Path::new("/proc/self").exists() {
        return Ok(Path::new("/proc").join(id.to_string()).exists());
    }
    let mut command = Command::new(unix_program("ps"));
    command.args(["-p", &id.to_string(), "-o", "pid="]);
    let answer = ask(command, true)?;
    Ok(answer.status.success() && String::from_utf8_lossy(&answer.stdout).trim() == id.to_string())
}

/// A program of the folder `System32` of Windows, by its full path where the system names its
/// folder, so that a program of that name that comes first on the path is not started.
pub(super) fn system_program(name: &str) -> PathBuf {
    std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("windir"))
        .map_or_else(
            || PathBuf::from(name),
            |folder| PathBuf::from(folder).join("System32").join(name),
        )
}

/// A program of macOS or Linux by its full path: the first of `/usr/bin/<name>` and `/bin/<name>`
/// that is a file, and `/usr/bin/<name>`, which then does not start, where neither is. Never the
/// path of programs.
pub(super) fn unix_program(name: &str) -> PathBuf {
    ["/usr/bin", "/bin"]
        .into_iter()
        .map(|folder| Path::new(folder).join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| Path::new("/usr/bin").join(name))
}

/// The wait of the selftest for what nothing signals: the time between two tries of a removal
/// that the system refused, as Windows refuses a file for a while after the process that held it
/// ended, and between two reads of the tree while the daemon folds what the hooks wrote
/// (`steps::FOLD_PAUSE`). It is the wait of a channel within a bound (`recv_timeout`), the one
/// kind of wait that the design of the selftest takes, on a channel on which nothing sends, and
/// not a sleep of the thread, which `clippy.toml` refuses. Its callers bound how often it runs:
/// a count of tries, or the time left of a check.
pub(super) fn pause(wait: Duration) {
    let (_keep, never) = mpsc::channel::<()>();
    let _ = never.recv_timeout(wait);
}

/// The words of this binary for a child, as `[setup, --undo]`.
pub fn words(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

/// The program of a child that is this binary in the prefix.
pub fn in_prefix(prefix: &Prefix, system: System) -> PathBuf {
    let name = if matches!(system, System::Windows) {
        "hive.exe"
    } else {
        "hive"
    };
    prefix.bin().join(name)
}

/// Whether `path` names a program that a child may be: a file of the prefix's `bin`, or the
/// selftest's own program. The paths are compared as their words read, `.` and `..` taken, and
/// without case on Windows.
pub fn may_start(path: &Path, prefix: &Prefix, env: &Env) -> bool {
    let spelled = |path: &Path| -> Option<String> {
        let read = lexical(path)?.to_string_lossy().into_owned();
        Some(if env.system == System::Windows {
            read.replace('/', "\\").to_lowercase()
        } else {
            read
        })
    };
    if !path.is_absolute() {
        return false;
    }
    let Some(asked) = spelled(path) else {
        return false;
    };
    if spelled(&env.program).is_some_and(|program| program == asked) {
        return true;
    }
    let in_bin = lexical(path).and_then(|read| read.parent().and_then(spelled));
    in_bin.is_some_and(|folder| Some(folder) == spelled(&prefix.bin()))
}

#[cfg(test)]
pub(super) mod tests {
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use hive_testkit::runner::process::Deadline;

    use super::super::check::Checks;
    use super::super::identity::Identity;
    use super::*;

    /// A prefix made under a folder of the test, and that folder.
    pub(in crate::selftest) fn prefix(word: &str) -> (Home, Prefix) {
        let home = Home::new(word).expect("a folder of the test");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let prefix = Prefix::make(
            home.folder(),
            &clock,
            &SeededEntropy::new(3),
            Checks::DEFAULT,
        )
        .expect("a prefix is made");
        (home, prefix)
    }

    /// The environment of this process, as the selftest takes it, with the variables `more`.
    pub(in crate::selftest) fn env_with(more: &[(&str, &str)]) -> Env {
        let mut env = Env::of_this_process().expect("this process says what it runs");
        env.identity = Some(Identity::User);
        for (name, value) in more {
            env.vars.insert((*name).to_owned(), OsString::from(value));
        }
        env
    }

    /// What the program of [`leaves_a_file`] leaves, but its first two words.
    pub(in crate::selftest) const LEAVES: &str = "left-by-";

    /// A program in `folder` that leaves an empty file in the folder that it runs in, named by its
    /// first two words after [`LEAVES`], and ends with 0, as a binary that is built to measure
    /// coverage leaves its counts.
    pub(in crate::selftest) fn leaves_a_file(folder: &Path) -> PathBuf {
        let (name, text) = if cfg!(windows) {
            (
                "leaves.cmd",
                format!("@echo off\r\ntype nul > \"{LEAVES}%~1-%~2\"\r\nexit /b 0\r\n"),
            )
        } else {
            (
                "leaves",
                format!("#!/bin/sh\n: > \"{LEAVES}$1-$2\"\nexit 0\n"),
            )
        };
        let program = folder.join(name);
        std::fs::write(&program, text).expect("the program is written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
                .expect("the program may be started");
        }
        program
    }

    /// A program of the system that prints its environment, and its words.
    fn printing_env() -> (PathBuf, Vec<OsString>) {
        if cfg!(windows) {
            (system_program("cmd.exe"), words(&["/d", "/c", "set"]))
        } else {
            (PathBuf::from("/usr/bin/env"), Vec::new())
        }
    }

    #[test]
    fn a_child_gets_no_variable_of_a_real_account() {
        let (_home, prefix) = prefix("selftest-env");
        let real = [
            ("ANTHROPIC_API_KEY", "sk-ant-invented"),
            ("ANTHROPIC_BASE_URL", "https://example.test"),
            ("CLAUDE_CODE_OAUTH_TOKEN", "invented"),
            ("CLAUDE_CONFIG_DIR", "/invented/real/profile"),
            ("CLAUDE_CODE_USE_BEDROCK", "1"),
            ("HIVE_HOME", "/invented/real/home"),
            ("HIVE_TOKEN", "invented"),
            (IN_SESSION_VAR, "an-invented-word"),
            ("GITHUB_TOKEN", "invented"),
            ("AWS_SECRET_ACCESS_KEY", "invented"),
            ("TMPDIR", "/invented/real/temp"),
        ];
        let env = env_with(&real);
        let children = Children::of(&env, &prefix);
        let allowed = |name: &str| {
            SYSTEM_VARS.iter().chain(PREFIX_VARS).any(|kept| {
                if env.system == System::Windows {
                    kept.eq_ignore_ascii_case(name)
                } else {
                    *kept == name
                }
            })
        };
        assert_eq!(
            children.vars.get(IN_SESSION_VAR),
            Some(&OsString::from("1")),
            "set by the selftest, and not handed on as it was given"
        );
        assert_eq!(
            Children::of(&env_with(&[]), &prefix)
                .vars
                .get(IN_SESSION_VAR),
            Some(&OsString::from("1")),
            "set where the selftest was given none"
        );
        for (name, value) in children
            .vars
            .iter()
            .filter(|(name, _)| *name != IN_SESSION_VAR)
        {
            assert!(
                allowed(name),
                "{name} is a variable of the system or of the prefix"
            );
            let upper = name.to_ascii_uppercase();
            if upper.starts_with("ANTHROPIC_")
                || upper.starts_with("CLAUDE_")
                || upper.starts_with("HIVE_")
            {
                assert!(
                    Path::new(value).starts_with(prefix.folder()),
                    "{name} names the prefix"
                );
            }
        }
        assert_eq!(
            children.vars.get("HIVE_HOME"),
            Some(&prefix.home().into_os_string())
        );
        assert_eq!(
            children.vars.get("CLAUDE_CONFIG_DIR"),
            Some(&prefix.harness().into_os_string())
        );
        for temp in ["TMPDIR", "TEMP", "TMP"] {
            assert_eq!(
                children.vars.get(temp),
                Some(&prefix.temp().into_os_string())
            );
        }

        // A real child sees that and nothing more: the system adds no variable of the account.
        let (program, args) = printing_env();
        let ran = run(
            &Child {
                program,
                args,
                folder: prefix.work(),
                input: Vec::new(),
                bound: Duration::from_secs(60),
            },
            &children,
            &hive_core::clock::SimulatedClock::new(Timestamp::MIN),
        )
        .expect("the child runs");
        assert!(ran.passed(), "the child ends with 0: {ran:?}");
        let printed = String::from_utf8_lossy(&ran.output);
        let mut seen = Vec::new();
        for line in printed.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            seen.push(name.to_owned());
            for (real_name, real_value) in &real {
                assert!(
                    !value.contains(real_value) || real_value.len() < 2,
                    "the child sees {name}={value}, the value of {real_name}"
                );
            }
            let upper = name.to_ascii_uppercase();
            assert!(
                !upper.starts_with("ANTHROPIC_")
                    && (!upper.starts_with("CLAUDE_") || upper == "CLAUDE_CONFIG_DIR")
                    && (!upper.starts_with("HIVE_")
                        || upper == "HIVE_HOME"
                        || (upper == IN_SESSION_VAR && value == "1")),
                "the child sees {name}"
            );
        }
        for name in ["HIVE_HOME", "CLAUDE_CONFIG_DIR", IN_SESSION_VAR] {
            assert!(
                seen.iter().any(|seen| seen.eq_ignore_ascii_case(name)),
                "the child sees {name}: {seen:?}"
            );
        }
        prefix.remove().expect("the prefix is removed");
    }

    /// Whether the process `id` is gone within `wait`: the system ends a process that was killed,
    /// and its parent's end makes another process reap it, as nothing signals, so the test looks
    /// again after each short pause until a deadline of the real clock.
    pub(in crate::selftest) fn gone_within(id: u32, image: &str, wait: Duration) -> bool {
        let deadline = Deadline::after(wait);
        loop {
            if !runs_as(id, image) {
                return true;
            }
            if deadline.passed() {
                return false;
            }
            pause(Duration::from_millis(100));
        }
    }

    /// Whether a process of this id runs, and on Windows, where an id comes back soon after its
    /// process ended, only where it is of the program `image` as well.
    fn runs_as(id: u32, image: &str) -> bool {
        running_as(id, image).expect("the system says whether a process runs")
    }

    /// [`runs_as`], or an error where the system does not say.
    fn running_as(id: u32, image: &str) -> io::Result<bool> {
        if !cfg!(windows) {
            return runs(id);
        }
        let mut command = Command::new(system_program("tasklist.exe"));
        command.args(["/FI", &format!("PID eq {id}"), "/FO", "CSV", "/NH"]);
        let answer = ask(command, true)?;
        if !answer.status.success() {
            return Err(io::Error::other("tasklist did not answer"));
        }
        let id = id.to_string();
        Ok(String::from_utf8_lossy(&answer.stdout).lines().any(|line| {
            let fields = identity::fields(line.trim());
            fields.get(1) == Some(&id)
                && fields
                    .first()
                    .is_some_and(|name| name.eq_ignore_ascii_case(image))
        }))
    }

    /// A process that a test started, of the id and the program, which its drop ends where it
    /// still runs as that program: a test that fails leaves no process running, and the folder of
    /// the test, which the process may hold, can be removed after it.
    struct Ends(u32, String);

    impl Drop for Ends {
        fn drop(&mut self) {
            if running_as(self.0, &self.1).unwrap_or(false) {
                let _ = end(self.0);
            }
        }
    }

    /// The variable that makes [`helper`] start its wait.
    const ROLE: &str = "HIVE_SELFTEST_PROCESS_HELPER";

    /// The name of [`helper`] among the tests of the executable.
    const HELPER: &str = "selftest::process::tests::helper";

    /// What a child of the test below writes before the id of the process that it started.
    const SAYS: &str = "the wait runs as ";

    /// The child of the test below on Windows: this test executable, which starts at once and
    /// needs no variable that the selftest takes from its children. With its variable it starts a
    /// wait of five minutes on the loopback alone, a program of its own, says its id and waits for
    /// it. Without its variable it passes at once.
    #[test]
    #[ignore = "a helper program that the test of the bound starts; it does nothing without its variable"]
    fn helper() {
        if std::env::var_os(ROLE).is_none() {
            return;
        }
        let mut wait = Command::new(system_program("PING.EXE"))
            .args(["-n", "300", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the helper starts its wait");
        let mut output = io::stdout();
        writeln!(output, "{SAYS}{}", wait.id()).expect("the helper says the id of its wait");
        output.flush().expect("the helper says the id of its wait");
        let _ = wait.wait();
    }

    #[test]
    fn a_child_past_its_bound_is_ended_and_says_so() {
        let (_home, prefix) = prefix("selftest-bound");
        let env = env_with(&[]);
        let mut children = Children::of(&env, &prefix);
        // A child that waits for its input, which the selftest closes at once, ends by itself.
        let (program, args) = if cfg!(windows) {
            (system_program("sort.exe"), Vec::new())
        } else {
            (PathBuf::from("cat"), Vec::new())
        };
        let echoed = run(
            &Child {
                program: program.clone(),
                args: args.clone(),
                folder: prefix.work(),
                input: b"one line\n".to_vec(),
                bound: Duration::from_secs(60),
            },
            &children,
            &SimulatedClock::new(Timestamp::MIN),
        )
        .expect("the child runs");
        assert!(echoed.passed(), "{echoed:?}");
        assert_eq!(
            String::from_utf8_lossy(&echoed.output).trim(),
            "one line",
            "the child read its input and the selftest its output"
        );
        // A child that outlasts its bound and starts a process of its own, says its id and waits
        // for it: on Windows this test executable as [`helper`], which starts a wait of five
        // minutes on the loopback alone, and on macOS and Linux a shell with a wait of five
        // minutes. The test executable is given the time to start on a loaded machine.
        let (program, args, bound, images) = if cfg!(windows) {
            let program = std::env::current_exe().expect("the path of the test executable");
            let image = program
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .expect("the test executable has a name");
            children
                .vars
                .insert(ROLE.to_owned(), OsString::from("wait"));
            (
                program,
                words(&[
                    HELPER,
                    "--exact",
                    "--ignored",
                    "--nocapture",
                    "--test-threads=1",
                ]),
                Duration::from_secs(15),
                (image, "PING.EXE"),
            )
        } else {
            (
                PathBuf::from("/bin/sh"),
                words(&["-c", &format!("sleep 300 & echo {SAYS}$!; wait")]),
                Duration::from_millis(500),
                ("sh".to_owned(), "sleep"),
            )
        };
        let ran = run(
            &Child {
                program,
                args,
                folder: prefix.work(),
                input: Vec::new(),
                bound,
            },
            &children,
            &SimulatedClock::new(Timestamp::MIN),
        )
        .expect("the child runs");
        let child = Ends(ran.id, images.0);
        assert!(ran.timed_out, "the child passed its bound: {ran:?}");
        assert_eq!(ran.code, None, "a child ended at its bound has no code");
        assert!(!ran.passed());
        let said = String::from_utf8_lossy(&ran.output);
        let grandchild = said
            .find(SAYS)
            .map(|at| &said[at + SAYS.len()..])
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|id| id.parse::<u32>().ok())
            .unwrap_or_else(|| panic!("the child says the id of its wait: {ran:?}"));
        let grandchild = Ends(grandchild, images.1.to_owned());
        for (what, ended) in [
            ("the child", &child),
            ("the process that the child started", &grandchild),
        ] {
            assert!(
                gone_within(ended.0, &ended.1, Duration::from_secs(60)),
                "{what} ({}) runs on past the bound of the child",
                ended.0
            );
        }
        let missing = run(
            &Child {
                program: prefix.bin().join("no-such-program"),
                args: Vec::new(),
                folder: prefix.work(),
                input: Vec::new(),
                bound: Duration::from_secs(5),
            },
            &children,
            &SimulatedClock::new(Timestamp::MIN),
        );
        assert!(
            missing.is_err(),
            "a program that is not there does not start"
        );
        prefix.remove().expect("the prefix is removed");
    }

    #[test]
    fn a_child_is_this_binary_or_a_program_of_the_bin_of_the_prefix() {
        let (_home, prefix) = prefix("selftest-start");
        let env = env_with(&[]);
        let program = in_prefix(&prefix, env.system);
        assert!(may_start(&program, &prefix, &env));
        assert!(
            may_start(&env.program, &prefix, &env),
            "the selftest's own program"
        );
        assert!(may_start(
            &prefix.bin().join("..").join("bin").join("hive"),
            &prefix,
            &env
        ));
        for refused in [
            prefix.home().join("hive"),
            prefix.bin().join("deeper").join("hive"),
            prefix.bin(),
            prefix.bin().join("..").join("..").join("hive"),
            PathBuf::from("hive"),
            PathBuf::from("bin/hive"),
        ] {
            assert!(
                !may_start(&refused, &prefix, &env),
                "{} is no program that setup put in place",
                refused.display()
            );
        }
        if env.system == System::Windows {
            let shouted = PathBuf::from(program.to_string_lossy().to_uppercase());
            assert!(
                may_start(&shouted, &prefix, &env),
                "Windows reads a path without case"
            );
        }
        prefix.remove().expect("the prefix is removed");
    }

    #[test]
    fn a_process_runs_until_it_ended() {
        assert!(
            runs(std::process::id()).expect("the system says"),
            "this process runs"
        );
        let mut child = Command::new(if cfg!(windows) {
            system_program("sort.exe")
        } else {
            PathBuf::from("cat")
        })
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("a process starts");
        let id = child.id();
        assert!(
            runs(id).expect("the system says"),
            "a child that waits runs"
        );
        end(id).expect("the system ends it");
        child.wait().expect("it ended");
        drop(child);
        assert!(
            !runs(id).expect("the system says"),
            "a child that was ended runs no more"
        );
    }
}
