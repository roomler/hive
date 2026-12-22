//! `hive-pty`: a pseudo-terminal that a script drives, the same on the three systems.
//!
//! ```text
//! hive-pty [--columns N] [--rows N] [--cwd DIR] -- <program> [args]
//! ```
//!
//! It starts the program in a pseudo-terminal of `--columns` by `--rows` cells, 80 by 24 where
//! they are not given, in the folder `--cwd`, or in its own, with the environment of its own
//! process and nothing beside it, as [The environment](#the-environment) says. It passes
//! every byte of its standard input to the terminal, as the keys that a person types, and writes
//! every byte that the terminal shows to its standard output as it comes: the sequences of the
//! terminal stay in it, and a reader takes them out. It writes nothing else there, and says what
//! went wrong on its standard error. The canary of B24 drives one session of a harness through it,
//! and its guard ends the session at a cap of cost by closing the standard input of `hive-pty`.
//!
//! # The screen
//!
//! The pseudo console of Windows asks the terminal where its cursor stands as it starts, with the
//! request `ESC [ 6 n` ([`WHERE_IS_THE_CURSOR`]), and shows nothing of the program until it
//! hears. `hive-pty` answers that first request itself with the first cell, `ESC [ 1 ; 1 R`
//! ([`AT_THE_FIRST_CELL`]), as a terminal whose screen is empty does, and passes the request on to
//! its standard output as it came. It answers nothing more, and nothing on macOS and Linux, where
//! a request on the screen is the program's own, for the reader of the screen to answer.
//!
//! # The environment
//!
//! The program gets each variable of the process of `hive-pty`, with the value that it has there,
//! and no other: a variable that the caller left out stays out, `SystemRoot` and `PATH` of Windows
//! too, and the program is looked for in the `PATH` of the process. [`command`] makes such a
//! command, and a test that starts a program in a pseudo-terminal of its own takes it as well. By
//! itself the crate `portable-pty` gives another environment on Windows: it lays the variables that
//! the registry keeps for the machine and for the user over those of the process, so that a
//! variable which the user keeps, such as `HIVE_HOME`, wins over the one that the caller gave.
//!
//! One variable comes beside them, on macOS and Linux alone: where the process has no `SHELL`, the
//! crate gives the program the shell of the user as it starts it, and has no way to leave it out.
//!
//! # The end
//!
//! - **The end of its standard input** ends the program and every process that the program
//!   started, at once and with no word to them, and `hive-pty` ends with 1.
//! - **Where the program ends by itself**, what it started and left running is ended as well, and
//!   `hive-pty` ends with the program's code.
//! - **Where `hive-pty` is itself ended**, as by a signal or by the end of its process, the
//!   program and every process that it started end as well, as the table below says for each
//!   system. Where the parent that writes the input of `hive-pty` dies, that input closes, which is
//!   the end of its input.
//! - Then it closes the terminal, and writes what the terminal still shows. The waits of the end,
//!   for the processes to be gone, for the end of the program and for the last of the screen, run
//!   on one [`Deadline`] of [`END_WAIT`], below the ten seconds that the guard of the canary waits
//!   for `hive-pty`. Where one of them does not come in time, `hive-pty` says which on its
//!   standard error and ends with 3.
//!
//! How each system holds the tree:
//!
//! | System | Terminal | Tree |
//! |---|---|---|
//! | Windows | ConPTY | a job object. Before it starts the program, `hive-pty` puts itself into a job that ends every process in it when its last handle closes, so that the program and every process that the program starts are in the job from their first instruction. The end ends every process of the job but `hive-pty`, again at each look, and waits until the job holds `hive-pty` alone. Where `hive-pty` is itself ended, its handle closes and the system ends the rest. The console host of the terminal starts before the job, and ends as the terminal closes |
//! | macOS, Linux | a pseudo-terminal of the system (`openpty`) | a process group. The program leads a session and a process group of its own, and the end kills the group with the program `kill` and waits until it has no member, as the process layer of the kit ends a group (`crate::runner::process`). A process that leaves the group, as a shell that runs a job in a group of its own does, is not held. Before it starts the program, `hive-pty` starts a copy of itself as the guard of the group, in a process group of its own that a signal to the group of `hive-pty` does not reach, and names it the group once the program has started. Where `hive-pty` is itself ended, the system hangs up the terminal, which sends the program the signal of a hang-up, and closes the input of the guard, which then kills the group and waits until it has no member. As soon as the end of `hive-pty` has ended the group, or as `hive-pty` ends where it did not, it tells the guard so and waits for it to end, so that the guard holds no id that the system may give to another process |
//!
//! # Exit codes
//!
//! - The program's own, where it ended by itself, and 1 where a signal ended it.
//! - 1 where `hive-pty` ended it, at the end of its standard input.
//! - 2 for a command line that it does not take.
//! - 3 where the end did not come within [`END_WAIT`].
//! - 101 where `hive-pty` panicked ([`PANICKED`]): it ends at once, and the program and every
//!   process that it started end as where `hive-pty` is itself ended.
//! - 127 where the terminal did not open, the tree could not be held, or the program did not
//!   start.

use std::ffi::{OsStr, OsString};
use std::fmt::Display;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use portable_pty::{CommandBuilder, PtyPair, PtySize, native_pty_system};

use crate::runner::process::Deadline;

#[cfg(unix)]
mod guard;
#[cfg(windows)]
mod job;

/// How the program is called.
pub const USAGE: &str = "usage: hive-pty [--columns N] [--rows N] [--cwd DIR] -- <program> [args]";

/// The bound of the end: of the waits for the processes to be gone, for the end of the program
/// and for the last of the screen, together.
pub const END_WAIT: Duration = Duration::from_secs(8);

/// The exit code where `hive-pty` ended the program at the end of its standard input.
pub const ENDED: i32 = 1;

/// The exit code for a command line that `hive-pty` does not take.
pub const NOT_TAKEN: i32 = 2;

/// The exit code where the end did not come within [`END_WAIT`].
pub const LATE: i32 = 3;

/// The exit code where the terminal did not open, the tree could not be held, or the program did
/// not start.
pub const NOT_STARTED: i32 = 127;

/// The exit code where `hive-pty` panicked, as the standard library ends a program that panics.
pub const PANICKED: i32 = 101;

/// The most cells of a side of the terminal.
pub const MOST_CELLS: u16 = 1000;

/// The command line of `hive-pty`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Args {
    /// The width of the terminal in cells.
    pub columns: u16,
    /// The height of the terminal in cells.
    pub rows: u16,
    /// The folder that the program starts in, or that of `hive-pty`.
    pub cwd: Option<PathBuf>,
    /// The program.
    pub program: OsString,
    /// Its arguments.
    pub args: Vec<OsString>,
}

impl Args {
    /// Reads the arguments after the name of the program: the options, each once, then `--`, the
    /// program and its arguments, which are passed on as they are.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut args = args.into_iter();
        let (mut columns, mut rows, mut cwd) = (None, None, None);
        loop {
            let Some(arg) = args.next() else {
                return Err("no `--` before the program".to_owned());
            };
            match arg.to_str() {
                Some("--") => break,
                Some(name @ ("--columns" | "--rows")) => {
                    let count = args
                        .next()
                        .and_then(|value| value.to_str().and_then(|value| value.parse().ok()))
                        .filter(|count| (1..=MOST_CELLS).contains(count))
                        .ok_or_else(|| {
                            format!("{name} takes a count of cells from 1 to {MOST_CELLS}")
                        })?;
                    let slot = if name == "--columns" {
                        &mut columns
                    } else {
                        &mut rows
                    };
                    if slot.replace(count).is_some() {
                        return Err(format!("{name} is given twice"));
                    }
                }
                Some("--cwd") => {
                    let folder = args.next().ok_or("--cwd takes a folder")?;
                    if cwd.replace(PathBuf::from(folder)).is_some() {
                        return Err("--cwd is given twice".to_owned());
                    }
                }
                _ => return Err(format!("{} is no option", arg.to_string_lossy())),
            }
        }
        let program = args.next().ok_or("no program after `--`")?;
        Ok(Self {
            columns: columns.unwrap_or(80),
            rows: rows.unwrap_or(24),
            cwd,
            program,
            args: args.collect(),
        })
    }
}

/// The command of `program` for a pseudo-terminal, with the environment of this process and
/// nothing beside it (the module doc, The environment). A caller adds its arguments, its folder and
/// the variables of its own, and removes what the program is not to have.
///
/// Every test that starts a program in a pseudo-terminal makes its command here and not with
/// `CommandBuilder::new`, which on Windows lays the variables of the registry over those of the
/// process.
pub fn command(program: impl AsRef<OsStr>) -> CommandBuilder {
    command_with(program.as_ref(), std::env::vars_os())
}

/// [`command`], with the variables given in the place of those of this process. Of two that the
/// system takes for one name, as two that differ in case alone are on Windows, the first counts,
/// as it does for a process that reads the name.
fn command_with(
    program: &OsStr,
    variables: impl IntoIterator<Item = (OsString, OsString)>,
) -> CommandBuilder {
    let mut command = CommandBuilder::new(program);
    command.env_clear();
    for (name, value) in variables {
        if command.get_env(&name).is_none() {
            command.env(name, value);
        }
    }
    command
}

/// Makes a panic of any thread of the process end it at once with [`PANICKED`], once the hook
/// that was set before has said it. [`binary`] calls it first. A panic that unwound instead would
/// drop the job of `hive-pty` on Windows, whose close ends every process in it, `hive-pty` too,
/// with the code 0 before the runtime could give 101; and the code is given before anything is
/// dropped on every system, so that the tree ends as where `hive-pty` is itself ended.
fn end_on_a_panic() {
    let said = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        said(panic);
        std::process::exit(PANICKED);
    }));
}

/// The program `hive-pty`: its exit code for the arguments after its name. It is the binary's
/// own, and is called only in the process of `hive-pty`, never in another: it puts its process
/// into a job that ends with it on Windows, and starts the program of its process as the guard of
/// the group on macOS and Linux.
pub fn main(args: impl IntoIterator<Item = OsString>) -> i32 {
    main_with(args, None, || {})
}

/// The seam by which a test holds what a panic of `hive-pty` gives, in a process of the test that
/// stands for `hive-pty` through [`binary`].
pub struct Seam<'a> {
    /// The program `hive-pty`, which the process of the test starts as the guard of the group on
    /// macOS and Linux in the place of its own program, which is not `hive-pty`. Windows starts
    /// no guard.
    pub guard: &'a Path,
    /// Called on the thread that drives the program once the program has started and the
    /// terminal is read and written, before `hive-pty` waits for an end.
    pub after_start: Box<dyn FnOnce() + 'a>,
}

/// The binary `hive-pty` whole: it makes a panic end the process at once with [`PANICKED`], and
/// then runs [`main`] on the arguments after its name, or with the [`Seam`] of a test where one
/// is given. The binary passes none, so no input of it reaches the seam. A test that stands for
/// `hive-pty` calls it in a process of its own, never in the process of the test.
pub fn binary(args: impl IntoIterator<Item = OsString>, seam: Option<Seam<'_>>) -> i32 {
    end_on_a_panic();
    match seam {
        None => main_with(args, None, || {}),
        Some(Seam { guard, after_start }) => main_with(args, Some(guard), after_start),
    }
}

/// [`main`], with the guard and `after_start` of a [`Seam`], or none.
fn main_with(
    args: impl IntoIterator<Item = OsString>,
    guard: Option<&Path>,
    after_start: impl FnOnce(),
) -> i32 {
    #[cfg(unix)]
    let mut args = args.into_iter().peekable();
    #[cfg(unix)]
    if args.peek().is_some_and(|first| first == guard::GUARD) {
        return guard::main();
    }
    match Args::parse(args) {
        Ok(args) => run_after_start(&args, guard, after_start),
        Err(why) => {
            eprintln!("hive-pty: {why}. {USAGE}");
            NOT_TAKEN
        }
    }
}

/// What ended, as a thread of `hive-pty` tells the main thread.
enum Ended {
    /// The standard input of `hive-pty`, or a read of it that failed.
    Input,
    /// The program, by itself, with its code.
    Program(i32),
    /// The screen: the terminal said its last, and all of it was written.
    Screen,
}

/// The processes of the program: the job of `hive-pty` on Windows, the group of the program
/// elsewhere.
#[cfg(windows)]
struct Tree(job::Job);

#[cfg(windows)]
impl Tree {
    /// Puts `hive-pty` into a job of its own before the program starts. No guard is started.
    fn hold(_guard: Option<&Path>) -> io::Result<Self> {
        job::Job::hold().map(Self)
    }

    /// Nothing to name once the program has started: the job holds it from its start.
    fn watch(&self, _program: Option<u32>) -> io::Result<()> {
        Ok(())
    }

    /// Ends every process of the job but `hive-pty`, and waits until `by` for them to be gone.
    fn end(&self, _program: Option<u32>, by: Deadline) -> io::Result<()> {
        self.0.end_the_rest(by)
    }

    /// Nothing to let go of once the tree has ended: the job names no process by its id.
    fn forget(&self) {}

    /// Lets go of the job as `hive-pty` ends with `code`, so that the code stays.
    fn release(self, code: i32) -> i32 {
        self.0.release(code)
    }
}

#[cfg(unix)]
struct Tree(Mutex<Option<guard::Guard>>);

#[cfg(unix)]
impl Tree {
    /// Starts the guard of the group, which ends it where `hive-pty` is itself ended: `guard`, or
    /// the program of this process where none is named.
    fn hold(guard: Option<&Path>) -> io::Result<Self> {
        let program = match guard {
            Some(program) => program.to_owned(),
            None => std::env::current_exe()?,
        };
        guard::Guard::start(&program).map(|guard| Self(Mutex::new(Some(guard))))
    }

    /// Names the group that the program leads to the guard.
    fn watch(&self, program: Option<u32>) -> io::Result<()> {
        let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match (program, guard.as_ref()) {
            (Some(id), Some(guard)) => guard.watch(id),
            _ => Ok(()),
        }
    }

    /// Lets the guard go once the group has ended, and waits for it to end: it holds the id of
    /// the group no longer.
    fn forget(&self) {
        let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(guard) = guard {
            guard.release();
        }
    }

    /// Kills the group that the program leads where it has a member, and waits until `by` for it
    /// to have none.
    fn end(&self, program: Option<u32>, by: Deadline) -> io::Result<()> {
        program.map_or(Ok(()), |id| {
            crate::runner::process::system::end_group(id, by)
        })
    }

    /// Lets the guard go where it still holds the group, and waits for it to end: the code stays.
    fn release(self, code: i32) -> i32 {
        self.forget();
        code
    }
}

/// Runs the program in a terminal until its end (the module doc), and gives the exit code of
/// `hive-pty`. Like [`main`], it is called only in the process of `hive-pty`, never in another.
pub fn run(args: &Args) -> i32 {
    run_after_start(args, None, || {})
}

/// [`run`], with the guard and `after_start` of a [`Seam`], or none.
fn run_after_start(args: &Args, guard: Option<&Path>, after_start: impl FnOnce()) -> i32 {
    let failed = |what: &str, error: &dyn Display| {
        eprintln!("hive-pty: {what}: {error}");
        NOT_STARTED
    };
    // The pseudo-terminal of the crate starts a program whose folder is none in the home of the
    // user, so the folder is named whole, and one that is no folder is refused.
    let folder = match args
        .cwd
        .as_ref()
        .map_or_else(std::env::current_dir, std::path::absolute)
    {
        Ok(folder) if folder.is_dir() => folder,
        Ok(folder) => return failed("the folder of the program is no folder", &folder.display()),
        Err(error) => return failed("the folder of the program is not known", &error),
    };
    let size = PtySize {
        rows: args.rows,
        cols: args.columns,
        pixel_width: 0,
        pixel_height: 0,
    };
    let pair = match native_pty_system().openpty(size) {
        Ok(pair) => pair,
        Err(error) => return failed("the terminal did not open", &error),
    };
    let tree = match Tree::hold(guard) {
        Ok(tree) => tree,
        Err(error) => return failed("the tree of the program could not be held", &error),
    };
    let code = drive(args, &folder, pair, &tree, after_start);
    tree.release(code)
}

/// Starts the program in the terminal and drives it to its end, with the tree held: the exit code
/// of `hive-pty`.
fn drive(
    args: &Args,
    folder: &Path,
    pair: PtyPair,
    tree: &Tree,
    after_start: impl FnOnce(),
) -> i32 {
    let failed = |what: &str, error: &dyn Display| {
        eprintln!("hive-pty: {what}: {error}");
        NOT_STARTED
    };
    let mut command = command(&args.program);
    command.args(&args.args);
    command.cwd(folder);
    let mut child = match pair.slave.spawn_command(command) {
        Ok(child) => child,
        Err(error) => return failed("the program did not start", &error),
    };
    // The terminal's side of the program is the program's alone, so that the screen ends once
    // the program and what it started let go of it.
    drop(pair.slave);
    let program = child.process_id();
    if let Err(error) = tree.watch(program) {
        let _ = tree.end(program, Deadline::after(END_WAIT));
        return failed("the tree of the program could not be held", &error);
    }
    let (reader, writer) = match (pair.master.try_clone_reader(), pair.master.take_writer()) {
        (Ok(reader), Ok(writer)) => (reader, writer),
        (Err(error), _) | (_, Err(error)) => {
            let _ = tree.end(program, Deadline::after(END_WAIT));
            return failed("the terminal gave no screen or no keys", &error);
        }
    };
    let (tell, heard) = mpsc::channel();
    let writer = Arc::new(Mutex::new(writer));
    let answers = ANSWERS_THE_FIRST_REQUEST.then(|| Arc::clone(&writer));
    let screen = tell.clone();
    thread::spawn(move || {
        show(reader, answers);
        let _ = screen.send(Ended::Screen);
    });
    let keys = tell.clone();
    thread::spawn(move || {
        pass(&writer);
        let _ = keys.send(Ended::Input);
    });
    thread::spawn(move || {
        // A program whose end the system did not say is taken as ended by a signal.
        let code = child
            .wait()
            .map_or(1, |status| status.exit_code().cast_signed());
        let _ = tell.send(Ended::Program(code));
    });
    after_start();
    let mut screen_ended = false;
    let first = loop {
        match heard.recv() {
            Ok(Ended::Screen) => screen_ended = true,
            Ok(Ended::Input) => break None,
            Ok(Ended::Program(code)) => break Some(code),
            // Every thread has ended without a word, which none does.
            Err(_) => break Some(1),
        }
    };
    let by = Deadline::after(END_WAIT);
    let mut late = Vec::new();
    match tree.end(program, by) {
        // The group is gone, so the guard lets go of its id at once: the system may give it to
        // another process while the screen is awaited.
        Ok(()) => tree.forget(),
        Err(error) => late.push(format!(
            "what the program started was not gone within {END_WAIT:?}: {error}"
        )),
    }
    let code = match first {
        Some(code) => code,
        None => {
            if !wait_for(&heard, by, &mut screen_ended, Awaited::Program) {
                late.push(format!("the program did not end within {END_WAIT:?}"));
            }
            ENDED
        }
    };
    // The terminal closes in a thread of its own, since ConPTY may wait for its console host.
    let master = pair.master;
    thread::spawn(move || drop(master));
    if !screen_ended && !wait_for(&heard, by, &mut screen_ended, Awaited::Screen) {
        late.push(format!("the screen did not end within {END_WAIT:?}"));
    }
    let _ = io::stdout().flush();
    if late.is_empty() {
        code
    } else {
        for why in late {
            eprintln!("hive-pty: {why}");
        }
        LATE
    }
}

/// What the end of `hive-pty` waits for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Awaited {
    /// The end of the program.
    Program,
    /// The last of the screen.
    Screen,
}

/// Waits until `by` for what is awaited, and notes an end of the screen that comes first. Whether
/// it came.
fn wait_for(
    heard: &Receiver<Ended>,
    by: Deadline,
    screen_ended: &mut bool,
    awaited: Awaited,
) -> bool {
    loop {
        match heard.recv_timeout(by.left()) {
            Ok(Ended::Program(_)) if awaited == Awaited::Program => return true,
            Ok(Ended::Screen) => {
                *screen_ended = true;
                if awaited == Awaited::Screen {
                    return true;
                }
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return false,
        }
    }
}

/// Whether `hive-pty` answers the first request for the place of the cursor on the screen: on
/// Windows, where the pseudo console makes it (the module doc, The screen).
const ANSWERS_THE_FIRST_REQUEST: bool = cfg!(windows);

/// The request of a terminal for the place of its cursor.
pub const WHERE_IS_THE_CURSOR: &[u8] = b"\x1b[6n";

/// The answer of a terminal whose cursor stands in the first cell: row 1, column 1.
pub const AT_THE_FIRST_CELL: &[u8] = b"\x1b[1;1R";

/// Finds the request for the place of the cursor in what a terminal shows, chunk by chunk, where
/// a chunk may end inside it.
#[derive(Default)]
struct Requests {
    /// The last bytes of the chunks before, fewer than a request holds.
    tail: Vec<u8>,
}

impl Requests {
    /// Whether the chunk ends a request, with the bytes before it.
    fn asked(&mut self, chunk: &[u8]) -> bool {
        let mut joined = std::mem::take(&mut self.tail);
        joined.extend_from_slice(chunk);
        let asked = joined
            .windows(WHERE_IS_THE_CURSOR.len())
            .any(|bytes| bytes == WHERE_IS_THE_CURSOR);
        let kept = joined.len().min(WHERE_IS_THE_CURSOR.len() - 1);
        self.tail = joined.split_off(joined.len() - kept);
        asked
    }
}

/// The keys of the terminal, which the input of `hive-pty` and the answer to the request of the
/// pseudo console share.
type Keys = Arc<Mutex<Box<dyn Write + Send>>>;

/// Writes keys to the terminal, and says whether it took them.
fn press(keys: &Keys, bytes: &[u8]) -> bool {
    let mut keys = keys.lock().unwrap_or_else(PoisonError::into_inner);
    keys.write_all(bytes).and_then(|()| keys.flush()).is_ok()
}

/// Writes what the terminal shows to the standard output of `hive-pty`, as it comes, until the
/// terminal says its last, and answers the first request for the place of the cursor through
/// `answers` where it is given. Where the output is gone, it reads on and writes nothing, so that
/// the program is never held by a screen that nobody reads.
fn show(mut screen: Box<dyn Read + Send>, mut answers: Option<Keys>) {
    let mut out = io::stdout();
    let mut writes = true;
    let mut requests = Requests::default();
    let mut bytes = [0_u8; 8192];
    loop {
        match screen.read(&mut bytes) {
            Ok(0) => return,
            Ok(count) => {
                if answers.is_some()
                    && requests.asked(&bytes[..count])
                    && let Some(keys) = answers.take()
                {
                    press(&keys, AT_THE_FIRST_CELL);
                }
                if writes {
                    writes = out
                        .write_all(&bytes[..count])
                        .and_then(|()| out.flush())
                        .is_ok();
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            // A terminal whose other side closed says so with an error on some systems.
            Err(_) => return,
        }
    }
}

/// Passes the standard input of `hive-pty` to the terminal as keys, until it ends. Where the
/// terminal takes no more, it reads on to the end and passes nothing.
fn pass(keys: &Keys) {
    let mut input = io::stdin();
    let mut passes = true;
    let mut bytes = [0_u8; 4096];
    loop {
        match input.read(&mut bytes) {
            Ok(0) => return,
            Ok(count) => {
                if passes {
                    passes = press(keys, &bytes[..count]);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Args, String> {
        Args::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn a_request_for_the_cursor_is_found_where_a_chunk_ends_inside_it() {
        let mut requests = Requests::default();
        assert!(!requests.asked(b"plain text, and \x1b[6"));
        assert!(requests.asked(b"n after it"), "a request across two chunks");
        let mut requests = Requests::default();
        assert!(requests.asked(WHERE_IS_THE_CURSOR), "a request alone");
        let mut requests = Requests::default();
        for chunk in WHERE_IS_THE_CURSOR.chunks(1).take(3) {
            assert!(!requests.asked(chunk), "a part of a request is none");
        }
        assert!(requests.asked(b"n"), "a request byte by byte");
        let mut requests = Requests::default();
        for chunk in [&b"\x1b[6m"[..], b"\x1b[?6n", b"[6n", b"\x1b[16n"] {
            assert!(!requests.asked(chunk), "{chunk:?} is no request");
        }
    }

    #[test]
    fn the_options_come_before_the_program_and_its_arguments_pass_as_they_are() {
        assert_eq!(
            parsed(&[
                "--rows",
                "40",
                "--cwd",
                "work",
                "--columns",
                "120",
                "--",
                "claude",
                "--model",
                "--",
                "x"
            ]),
            Ok(Args {
                columns: 120,
                rows: 40,
                cwd: Some(PathBuf::from("work")),
                program: OsString::from("claude"),
                args: ["--model", "--", "x"].map(OsString::from).to_vec(),
            })
        );
        assert_eq!(
            parsed(&["--", "node"]),
            Ok(Args {
                columns: 80,
                rows: 24,
                cwd: None,
                program: OsString::from("node"),
                args: Vec::new(),
            })
        );
    }

    /// The variables of a command, by their names.
    fn variables(command: &CommandBuilder) -> Vec<(&str, &str)> {
        let mut variables: Vec<_> = command.iter_full_env_as_str().collect();
        variables.sort_unstable();
        variables
    }

    /// The command that [`command_with`] makes of the variables.
    fn given(variables: &[(&str, &str)]) -> CommandBuilder {
        command_with(
            OsStr::new("node"),
            variables
                .iter()
                .map(|(name, value)| (OsString::from(name), OsString::from(value))),
        )
    }

    #[test]
    fn a_command_has_the_variables_given_and_nothing_beside_them() {
        assert!(variables(&given(&[])).is_empty(), "none given, none there");
        // `=C:` is how Windows keeps the folder of a drive in an environment.
        let all = [("=C:", "C:\\work"), ("EMPTY", ""), ("GIVEN", "a=b;c")];
        // No value is said: beside those given stand only those of the machine that runs the test.
        assert!(
            variables(&given(&all)) == all,
            "the command has other variables than those given"
        );
    }

    #[test]
    fn of_two_variables_of_one_name_the_first_counts() {
        let twice = given(&[("Given", "first"), ("Given", "second")]);
        assert_eq!(twice.get_env("Given"), Some(OsStr::new("first")));
        let cases = given(&[("Given", "first"), ("GIVEN", "second")]);
        assert_eq!(cases.get_env("Given"), Some(OsStr::new("first")));
        assert_eq!(
            cases.get_env("GIVEN"),
            Some(OsStr::new(if cfg!(windows) { "first" } else { "second" })),
            "names in another case are one name on Windows alone"
        );
    }

    #[test]
    fn a_command_line_it_does_not_take_is_said() {
        for (args, said) in [
            (&[][..], "no `--` before the program"),
            (&["node"][..], "node is no option"),
            (&["--"][..], "no program after `--`"),
            (
                &["--columns", "--", "node"][..],
                "--columns takes a count of cells",
            ),
            (
                &["--rows", "0", "--", "node"][..],
                "--rows takes a count of cells",
            ),
            (
                &["--rows", "1001", "--", "node"][..],
                "--rows takes a count of cells",
            ),
            (
                &["--columns", "-1", "--", "node"][..],
                "--columns takes a count of cells",
            ),
            (
                &["--rows", "2", "--rows", "3", "--", "node"][..],
                "--rows is given twice",
            ),
            (
                &["--cwd", "a", "--cwd", "b", "--", "node"][..],
                "--cwd is given twice",
            ),
            (&["--cwd"][..], "--cwd takes a folder"),
            (&["--size", "3", "--", "node"][..], "--size is no option"),
        ] {
            let refused = parsed(args);
            assert!(
                refused.as_ref().is_err_and(|why| why.starts_with(said)),
                "{args:?} gives {refused:?}, where it was to be refused with {said:?}"
            );
        }
        assert_eq!(main(["--"].map(OsString::from)), NOT_TAKEN);
    }
}
