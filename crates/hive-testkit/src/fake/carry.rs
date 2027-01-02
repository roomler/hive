//! Where what a fake session says goes.
//!
//! [`Direct`] hands each thing to a function of the same process and takes its answer from it. It
//! is how a golden log is made and how the suite records, and it has no socket, no file and no
//! process. [`Wire`] puts each thing where a harness puts it. A test holds the two to each other:
//! one script gives the same bytes on each surface in the same order both ways.
//!
//! # Over HTTP
//!
//! An HTTP hook and telemetry go as one request each, `POST` to the path of their surface
//! ([`path_of`]), and the two shims of the program send the command hook and the status line to
//! the paths of theirs. [`ask`] sends each through the client of the mock server
//! (`mock_api::client`), the one client of HTTP of the kit, and so keeps its rules (the module doc
//! of `mock_api/client.rs`):
//!
//! - **No port of the client's machine is left waiting.** A request says `Connection: close`, and
//!   after its answer the client waits for the server to close, so that the place that a close
//!   leaves waiting is the server's. Where it ends a connection itself, it ends it with a reset:
//!   the linger of the socket set to zero, no byte sent, nothing waited for.
//! - **Every wait is bounded.** The connect, each write and each read wait at most the wait of the
//!   request, by the timeout of the socket, and the watch of the client holds the whole answer to
//!   that wait as well, counted in its ticks, which a busy machine lets run late. A read whose
//!   wait ran out is the last read of its connection, and the error that Windows now and then
//!   gives for such a read, 997, is taken for the timeout that it is.
//!
//! So an answer is whole with the close of its server: an HTTP/1.1 server closes the connection
//! once it answered a request that says `Connection: close` (RFC 9112, 9.6), and the stub daemon
//! of the tests does (`catch.rs`). An answer whose head, body or close does not come within the
//! wait of its hook is no answer, and the harness goes on as it does where nothing came.
//!
//! # Through a command
//!
//! A command hook and the status line are commands without a shell: the program and its
//! arguments. The command is fed the bytes on its standard input, which is then closed, and its
//! standard output up to its end is the answer. The wait of a hook holds the whole command, from
//! its start to its end. A command that does not end its output within it is killed, and the
//! harness goes on. One that ended its output gave its answer, and the harness waits for its end
//! within what is left of that wait: one that closed its output and runs on past it is killed as
//! well, and its answer is no answer.
//!
//! A command is a question of the harness about one point of its session, and its answer goes to
//! that session alone. So no command outlives its session: the end of the session ends the
//! command that runs, and no command starts after it ([`Commands`]). The session does not wait
//! for the command within its wait instead: a session ends at once where its conductor ends it or
//! is gone, whatever it is doing (the module doc of the program), and a wait for a hook, a minute
//! where the harness names none, would keep it past that end. Where a command ran on, it would
//! hold what it inherited of the session: on Windows a process that the harness starts inherits
//! every handle of the harness that can be inherited, and the standard input, output and error
//! of the harness can be, so that a reader of the output of the session waited for the command to
//! its own end. Only the command itself is ended: a process that it started in its turn is not.

use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use super::engine::{Emitted, Engine, Next, Surface};
use crate::mock_api::{client, http};
use crate::runner::process::{Deadline, until};

// Whether an error says that the wait of a socket ran out, as each system says it: the reading of
// the mock's client, under the name that this module gave it.
pub(crate) use crate::mock_api::client::ran_out;

/// The most bytes of the output of a command that are read: as many as the client of HTTP reads
/// of the body of an answer, so that an answer is bounded alike whichever way it comes.
const OUTPUT_MOST: u64 = client::ANSWER_MOST;

/// A way to carry what a fake session says.
pub trait Carry: Send {
    /// Carries one thing, and gives the answer where the harness waits for one.
    fn carry(&mut self, emitted: &Emitted) -> io::Result<Option<Vec<u8>>>;
}

/// Carries to a function of the same process.
pub struct Direct<F>(pub F);

impl<F: FnMut(&Emitted) -> Option<Vec<u8>> + Send> Carry for Direct<F> {
    fn carry(&mut self, emitted: &Emitted) -> io::Result<Option<Vec<u8>>> {
        Ok((self.0)(emitted))
    }
}

/// Plays a session to its end through one carrier, and gives its exit code.
///
/// Each thing that the session says is carried in its order, and the answer of each answered one
/// goes back to the engine before the next is carried. An answered one that gets no answer lets
/// the harness go on. Nothing comes from outside in such a play: what a step that waits takes has
/// to be given to the engine before ([`Engine::came`]), and a step that waits for something that
/// did not come ends the play with an error that names it.
pub fn play(engine: &mut Engine, carry: &mut dyn Carry) -> io::Result<i32> {
    loop {
        match engine.step() {
            Next::Say(emitted) => {
                for one in &emitted {
                    if let Some(answer) = carry.carry(one)?
                        && one.answered
                    {
                        engine.answered(one.surface, &answer);
                    }
                }
            }
            Next::Wait(awaited) => {
                return Err(io::Error::other(format!(
                    "the session waits for {awaited:?} at the count {}, and nothing comes in a play \
                     of one carrier: give it to the engine before the play",
                    engine.next_count()
                )));
            }
            Next::Done(exit) => return Ok(exit),
        }
    }
}

/// Where each surface of a fake session leads, as its harness was set up.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Ends {
    /// The address that an HTTP hook is sent to.
    pub hook_http: Option<SocketAddr>,
    /// The command of a command hook, with its arguments.
    pub hook_command: Option<Vec<String>>,
    /// The command of the status line, with its arguments.
    pub status_line: Option<Vec<String>>,
    /// The transcript file.
    pub transcript: Option<PathBuf>,
    /// The address that telemetry is sent to.
    pub telemetry: Option<SocketAddr>,
    /// How long the harness waits for the answer to a hook, in milliseconds, as the waits of the
    /// client of HTTP ([`ask`]) or the wait for the command. A hook that does not answer in time
    /// lets the harness go on, as a harness does.
    pub hook_wait_ms: u64,
}

/// Carries as a harness does: over HTTP, through a command, to standard output and to a file.
pub struct Wire {
    ends: Ends,
    commands: Commands,
}

impl Wire {
    /// A carrier to these ends. The stream goes to the standard output of this process.
    pub fn new(ends: Ends) -> Self {
        Self {
            ends,
            commands: Commands::default(),
        }
    }

    /// The commands that this carrier runs, for the end of its session to end them from any
    /// thread (the module doc, Through a command).
    pub fn commands(&self) -> Commands {
        self.commands.clone()
    }

    /// Runs a command that waits as the hook of a harness does, as one of the commands that end with
    /// their session, within `wait_ms` milliseconds or the wait of every hook where it is `None`. A
    /// command that fails or does not answer in time gives no answer, and the harness goes on. One
    /// that did not start is given as one that ended with 1.
    pub fn hook(&self, argv: &[OsString], input: &[u8], wait_ms: Option<u64>) -> Ran {
        let wait = wait_ms.map_or_else(|| self.wait(), |wait| Duration::from_millis(wait.max(1)));
        self.commands.run(argv, input, wait).unwrap_or_else(|error| {
            // A message, let go where it cannot be written, as below.
            let _ = io::stderr().write_all(
                format!(
                    "hive-fake-harness: the harness goes on without an answer to a hook of --settings: {error}\n"
                )
                .as_bytes(),
            );
            Ran {
                answer: None,
                exit: Some(1),
            }
        })
    }

    /// The wait for the answer to a hook, at least a millisecond.
    fn wait(&self) -> Duration {
        Duration::from_millis(self.ends.hook_wait_ms.max(1))
    }
}

impl Carry for Wire {
    /// A hook, the status line and telemetry that fail or do not answer in time give no answer,
    /// and the harness goes on, as a harness does. A stream or a transcript that cannot be written
    /// is an error: the harness has nowhere to say what it does.
    fn carry(&mut self, emitted: &Emitted) -> io::Result<Option<Vec<u8>>> {
        let wait = self.wait();
        let given = match emitted.surface {
            Surface::HookHttp | Surface::Telemetry => {
                let address = match emitted.surface {
                    Surface::HookHttp => self.ends.hook_http,
                    _ => self.ends.telemetry,
                };
                let (Some(address), Some(path)) = (address, path_of(emitted.surface)) else {
                    return Ok(None);
                };
                ask(&address.to_string(), path, &emitted.bytes, wait)
            }
            Surface::HookCommand | Surface::StatusLine => {
                let argv = match emitted.surface {
                    Surface::HookCommand => &self.ends.hook_command,
                    _ => &self.ends.status_line,
                };
                let Some(argv) = argv else {
                    return Ok(None);
                };
                let ran = self.commands.run(argv, &emitted.bytes, wait);
                ran.map(|ran| ran.answer)
            }
            Surface::Stream => {
                let mut out = io::stdout().lock();
                out.write_all(&emitted.bytes)?;
                out.flush()?;
                return Ok(None);
            }
            Surface::Transcript => {
                if let Some(path) = &self.ends.transcript {
                    append(path, &emitted.bytes)?;
                }
                return Ok(None);
            }
        };
        Ok(given.unwrap_or_else(|error| {
            // A message, let go where it cannot be written: the reader of standard error may be
            // gone (the module doc of the program).
            let _ = io::stderr().write_all(
                format!(
                    "hive-fake-harness: the harness goes on without an answer to {:?}: {error}\n",
                    emitted.surface
                )
                .as_bytes(),
            );
            None
        }))
    }
}

/// The path that a surface which goes over HTTP is sent to: the HTTP hook and telemetry by the
/// harness, the command hook and the status line by the shims of the program.
pub fn path_of(surface: Surface) -> Option<&'static str> {
    match surface {
        Surface::HookHttp => Some("/hook/http"),
        Surface::HookCommand => Some("/hook/command"),
        Surface::StatusLine => Some("/status-line"),
        Surface::Telemetry => Some("/telemetry"),
        Surface::Stream | Surface::Transcript => None,
    }
}

/// The surface whose things are sent to a path ([`path_of`]).
pub fn surface_of(path: &str) -> Option<Surface> {
    Surface::ALL
        .iter()
        .copied()
        .find(|surface| path_of(*surface) == Some(path))
}

/// Sends `body` to `path` of the server at `address` as one request of HTTP/1.1, `POST`, through
/// the client of the mock (`mock_api::client::ask_within`), and gives the body of its answer,
/// whatever its status, or `None` where the answer did not come whole within `wait`: its head, its
/// body by its framing, and the close of the server after it.
///
/// The connect, each write and each read wait at most `wait`, and the watch of the client holds
/// the whole answer to it as well, counted in its ticks, which a busy machine lets run late. A
/// connection that the server did not close ends with a reset: the module text says why. A
/// connection that the server refuses or ends before its answer, and an answer that does not
/// read, are errors.
pub fn ask(address: &str, path: &str, body: &[u8], wait: Duration) -> io::Result<Option<Vec<u8>>> {
    let headers = [
        ("Host", address.to_owned()),
        ("Content-Type", http::JSON.to_owned()),
    ];
    let wait = wait.max(Duration::from_millis(1));
    match client::ask_within(address, "POST", path, &headers, body, wait) {
        Ok(answer) => Ok(Some(answer.body)),
        Err(error) if ran_out(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Runs a command without a shell, feeds it `input` on its standard input and closes that, and
/// gives what it wrote on its standard output up to the end of it, once the command ended, or
/// `None` where it did not end its output within `wait`: it is then killed. Its standard error is
/// not read.
pub fn command(argv: &[String], input: &[u8], wait: Duration) -> io::Result<Option<Vec<u8>>> {
    let ran = Commands::default().run(argv, input, wait)?;
    Ok(ran.answer)
}

/// How a command ended.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Ran {
    /// What it wrote on its standard output, or `None` where it did not end within its wait, or its
    /// session ended first.
    pub answer: Option<Vec<u8>>,
    /// Its exit code, where it ended by itself and has one.
    pub exit: Option<i32>,
}

/// How often a carrier looks whether a command that gave its answer ended. The wait for that end
/// looks between pauses through the one bounded wait of the kit (`runner::process::until`), and
/// the command stays where the end of its session finds it between two looks.
const ASKED_AGAIN: Duration = Duration::from_millis(5);

/// The commands that one carrier runs, one at a time, as the end of its session ends them: the
/// command that runs then is ended and waited for, and none starts after it (the module doc,
/// Through a command). A clone ends the same commands, from any thread.
#[derive(Clone, Default)]
pub struct Commands {
    state: Arc<Mutex<Commanded>>,
}

/// The command that runs, under the lock of its [`Commands`].
#[derive(Default)]
struct Commanded {
    /// Whether the session ended, so that no command starts.
    ended: bool,
    /// The command that runs, from its start to its end, as its carrier waits for its output and
    /// then for its end.
    running: Option<Child>,
}

impl Commands {
    fn state(&self) -> MutexGuard<'_, Commanded> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ends the command that runs, where one does, and gives back once it ended: no command
    /// starts after this. The answer that it was to give is no answer.
    pub fn end(&self) {
        let mut state = self.state();
        state.ended = true;
        if let Some(mut child) = state.running.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Runs a command as [`command`] says, as one of these commands, and gives its exit code too: it
    /// starts none once they ended, and gives no answer where they were ended while it ran.
    fn run<Word: AsRef<OsStr>>(
        &self,
        argv: &[Word],
        input: &[u8],
        wait: Duration,
    ) -> io::Result<Ran> {
        let Some((program, args)) = argv.split_first() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a command names at least its program",
            ));
        };
        // The wait of the hook holds the whole command, from its start to its end (the module
        // doc, Through a command).
        let deadline = Deadline::after(wait.max(Duration::from_millis(1)));
        let (stdin, stdout) = {
            // Started under the lock, so that an end either comes before the start and starts
            // nothing, or after it and ends this command.
            let mut state = self.state();
            if state.ended {
                return Ok(Ran::default());
            }
            let mut child = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let pipes = (child.stdin.take(), child.stdout.take());
            state.running = Some(child);
            pipes
        };
        let input = input.to_vec();
        thread::spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&input);
            }
        });
        let (sender, received) = mpsc::channel();
        thread::spawn(move || {
            let mut out = Vec::new();
            if let Some(stdout) = stdout {
                let _ = stdout.take(OUTPUT_MOST).read_to_end(&mut out);
            }
            let _ = sender.send(out);
        });
        let Ok(out) = received.recv_timeout(deadline.left()) else {
            // No answer within the wait: the command is killed, and the harness goes on.
            self.kill();
            return Ok(Ran::default());
        };
        // The answer came, and the harness waits for the end of the command within what is left
        // of the wait. The command stays where the end of the session finds it meanwhile.
        let mut out = Some(out);
        let ended = until(deadline.left(), ASKED_AGAIN, || {
            let mut state = self.state();
            let Some(child) = state.running.as_mut() else {
                // The session ended, and ended the command with it.
                return Some(Ok(Ran::default()));
            };
            match child.try_wait() {
                Ok(Some(status)) => {
                    state.running = None;
                    let answer = out.take();
                    let exit = status.code();
                    Some(Ok(Ran { answer, exit }))
                }
                Ok(None) => None,
                Err(error) => Some(Err(error)),
            }
        });
        match ended {
            Some(Ok(given)) => Ok(given),
            Some(Err(error)) => {
                self.kill();
                Err(error)
            }
            None => {
                // It closed its output and ran on past the wait: it is killed as a command that
                // gave no answer in time is, and the harness goes on.
                self.kill();
                Ok(Ran::default())
            }
        }
    }

    /// Kills the command that runs, where one does, and waits for its end.
    fn kill(&self) {
        if let Some(mut child) = self.state().running.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Appends bytes to a file in one write, making the file where it is missing.
fn append(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(bytes)?;
    file.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::catch::Catcher;

    /// An answer that comes late, but within the wait that [`ask`] is given, is taken: the client
    /// waits the whole of that wait for it, and not only the moment that an answer at once takes.
    /// The other side, a wait that runs out, is held by
    /// `a_hook_that_does_not_answer_in_time_lets_the_harness_go_on` in `args.rs`.
    #[test]
    fn a_late_answer_within_the_wait_is_taken() {
        let late = Duration::from_secs(1);
        let catcher = Catcher::start(move |_| {
            client::pause(late);
            Some(b"late".to_vec())
        })
        .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        let address = catcher.address().to_string();
        let answer = ask(&address, "/hook/http", b"{}", client::CLIENT_WAIT);
        assert!(
            matches!(&answer, Ok(Some(said)) if said.as_slice() == b"late"),
            "an answer that came {late:?} after its hook was taken as {answer:?}, where ask waits the whole of its wait of {:?} for it: ask in crates/hive-testkit/src/fake/carry.rs",
            client::CLIENT_WAIT
        );
    }

    /// A command that closed its output and runs on is waited for within the wait of its hook
    /// alone, and is then killed: its answer is no answer, and the harness goes on. A shell that
    /// closes its standard output and then sleeps for a minute stands in for it, on the systems
    /// that have one at `/bin/sh`.
    #[cfg(unix)]
    #[test]
    fn a_command_that_runs_on_after_its_output_ended_is_killed_within_the_wait() {
        let wait = Duration::from_secs(1);
        let argv = ["/bin/sh", "-c", "exec >&-; exec sleep 60"].map(str::to_owned);
        let given = Commands::default().run(&argv, b"", wait);
        assert!(
            given.as_ref().is_ok_and(|ran| *ran == Ran::default()),
            "the command that closed its output and slept for a minute gave {given:?}, where it was to be killed after the wait of {wait:?} and give no answer and no exit code: look at Commands::run in crates/hive-testkit/src/fake/carry.rs"
        );
    }

    /// The program that stands in for such a command on Windows, where no shell closes its standard
    /// output and runs on. It closes every handle that it holds of its standard output, the one
    /// that the system gave it and any that its runtime made of it, writes the file that its
    /// argument names to say so, and sleeps for a minute. It ends with 3 where it holds no such
    /// handle, and with 4 where one does not close.
    #[cfg(windows)]
    const CLOSES_ITS_OUTPUT: &str = r#"using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

public static class ClosesItsOutput
{
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int which);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernelbase.dll")] static extern bool CompareObjectHandles(IntPtr one, IntPtr other);

    public static int Main(string[] args)
    {
        IntPtr output = GetStdHandle(-11);
        List<IntPtr> held = new List<IntPtr>();
        for (long value = 4; value < 65536; value += 4)
        {
            if (CompareObjectHandles(output, new IntPtr(value))) held.Add(new IntPtr(value));
        }
        if (held.Count == 0) return 3;
        foreach (IntPtr handle in held)
        {
            if (!CloseHandle(handle)) return 4;
        }
        File.WriteAllText(args[0], "closed");
        Thread.Sleep(60000);
        return 0;
    }
}
"#;

    /// How long Windows PowerShell may take to compile [`CLOSES_ITS_OUTPUT`]. The compile is not the
    /// command under test: a machine whose PowerShell and compiler start slowly takes from this
    /// wait, and not from the wait of the command.
    #[cfg(windows)]
    const COMPILE_WAIT: Duration = Duration::from_secs(120);

    /// Compiles [`CLOSES_ITS_OUTPUT`] into a program in `folder` with the compiler that Windows
    /// PowerShell brings, and gives the program's path. A compile that fails says what PowerShell
    /// said.
    #[cfg(windows)]
    fn closes_its_output(folder: &Path) -> PathBuf {
        let source = folder.join("closes-its-output.cs");
        let program = folder.join("closes-its-output.exe");
        std::fs::write(&source, CLOSES_ITS_OUTPUT).unwrap_or_else(|error| {
            panic!(
                "the source of the program was not written to {}: {error}",
                source.display()
            )
        });
        let quoted = |path: &Path| path.display().to_string().replace('\'', "''");
        // PowerShell writes an error to its standard error, which the answer of a command leaves
        // out, so the script says it on its standard output.
        let script = format!(
            "try {{ Add-Type -Path '{}' -OutputAssembly '{}' -OutputType ConsoleApplication -ErrorAction Stop }} catch {{ Write-Output $_.Exception.Message; exit 1 }}",
            quoted(&source),
            quoted(&program)
        );
        let argv = [
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script.as_str(),
        ]
        .map(str::to_owned);
        let compiled = command(&argv, b"", COMPILE_WAIT);
        assert!(
            program.is_file(),
            "Windows PowerShell did not compile the program of this test within {COMPILE_WAIT:?}, and said {}: look whether PowerShell may compile a type on this machine (Add-Type)",
            match &compiled {
                Ok(Some(said)) => String::from_utf8_lossy(said).trim().to_owned(),
                other => format!("{other:?}"),
            }
        );
        program
    }

    /// The same on Windows, where no shell closes its standard output and runs on: a program that
    /// the test compiles first does it ([`CLOSES_ITS_OUTPUT`]). The compile comes before the
    /// command, so that the wait of the command holds that program alone. On one image of the
    /// runners of CI, the start of PowerShell and the compile of a type took more than the whole
    /// wait. The file that the program writes once its output ended tells that the command was
    /// killed by the bound of its end, and not by the wait for its answer.
    #[cfg(windows)]
    #[test]
    fn a_command_that_runs_on_after_its_output_ended_is_killed_within_the_wait() {
        let wait = Duration::from_secs(10);
        let scratch = crate::fake::args::live::Scratch::new();
        let program = closes_its_output(scratch.path());
        let closed = scratch.path().join("closed");
        let argv = [program.display().to_string(), closed.display().to_string()];
        let given = Commands::default().run(&argv, b"", wait);
        assert!(
            closed.is_file(),
            "the program did not close its standard output within the wait of {wait:?}, and the command gave {given:?}: look at CLOSES_ITS_OUTPUT in crates/hive-testkit/src/fake/carry.rs"
        );
        assert!(
            given.as_ref().is_ok_and(|ran| *ran == Ran::default()),
            "the command that closed its output and slept for a minute gave {given:?}, where it was to be killed after the wait of {wait:?} and give no answer and no exit code: look at Commands::run in crates/hive-testkit/src/fake/carry.rs"
        );
    }
}
