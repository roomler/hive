//! The one process layer of the runner: starting a program, ending it with every process that it
//! started, and knowing that none is left.
//!
//! The layer is written in safe code on the standard library, the same interface on the three
//! systems.
//!
//! - **Starting.** A program starts in a group of its own: a process group where the system has
//!   them (`CommandExt::process_group`), a new process group on Windows (`creation_flags`). Its
//!   standard input is a pipe that the runner holds. Its standard output and error go nowhere
//!   unless its caller asks for a file or a pipe ([`Group::start_with`]): an output that a program
//!   inherited from the test is held open by it and by every process that it starts, and the
//!   reader of that output, the runner of the tests, waits for all of them.
//! - **Ending.** The runner closes the pipe and waits for the end within its wait. A program of
//!   the kit ends when its standard input ends or when its connection to the conductor ends. What
//!   still runs is ended by the system: `kill` with the group on the systems that have it, and
//!   `taskkill /T /F` on Windows, each started as a program, since the workspace denies unsafe
//!   code and the standard library ends one process and not a group, and each waited for within
//!   a part of [`KILLED_WAIT`], killed after it and reaped (`status_within`). A program that
//!   still runs at the end of [`KILLED_WAIT`], as where that call did not end, is ended by the
//!   kit itself, the one process that the standard library ends, and the end fails and says so:
//!   what it started may still run. So does an end on Windows where the program ended and the
//!   call was cut at its bound, which may have ended the program and not yet what it started.
//!   Each call of the system has what is left of the one bound of the end. One start of the
//!   program of the system ends every program that an end finds running ([`Group::end_all`]): a
//!   start takes seconds on a loaded machine, and a start for each program would spend the one
//!   bound of the end once for each. Where the system has process groups, the group is ended as
//!   well where the program ended by itself, since a process that it started may outlive it, and
//!   the end waits until the group has no member. A system that has no program `kill` fails the
//!   end, and is never read as a group with no member.
//! - **Knowing.** [`Group::left`] gives the processes of the group that still run: each program
//!   that has not ended, each group that still has a member where the system has groups, and the
//!   files under `running/` of an installed fake harness that the group watches
//!   ([`Group::watching`]). A test fails on any.
//!
//! A wait of the layer for what nothing signals, the end of a program or of the members of its
//! group, looks again between pauses until a deadline read from the real clock (`Deadline` and
//! `until`, the one reading of that clock in the kit). A pause lasts at least a tick of the
//! system's timer, so a count of pauses is no bound of time, and a deadline is: a wait of 60 s
//! ends after 60 s on every system, and a failure that names it is true.
//!
//! # The id of a group and the reap of its program
//!
//! The id of the group of a program is the id of the program. The system gives it to no other
//! process while the program, ended or not, is not reaped, nor while a member of its group runs.
//! The standard library sees the end of a child only by reaping it. So where the runner ends a
//! program, it signals the group before it reaps the program, and after the reap it only asks
//! whether the members that it killed are gone, with the signal 0, which sends nothing. Where the
//! program ended by itself, the runner learns it by the reap, and signals what is left of the group
//! after it: it asks first whether the group has a member, which then holds the id, and kills the
//! group only then. A process that took the id in the moment between the two would need the system
//! to hand out every other id first. The call that sees an end without the reap (`waitid` with
//! `WNOWAIT`) needs unsafe code or a crate from outside.
//!
//! What this layer does not hold: a program that is not the kit's, that started a process which
//! outlived its parent, on Windows. `taskkill /T` follows the parent of each process, and finds no
//! process whose parent is gone. A job object holds those, and needs a crate from outside or
//! unsafe code. The daemon brings its own (B32), and a test of the daemon's sessions is held by
//! the conductor's rule that a fake session ends with its runner.

use std::io;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// How a program ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended {
    /// By itself, with this exit code. A program that a signal ended, on a system that has them,
    /// has 128 and the number of the signal, as a shell says it.
    Exit(i32),
    /// The runner ended it.
    Killed,
}

/// The processes that one test started.
#[derive(Default)]
pub struct Group {
    started: Vec<Proc>,
    /// The folder `running/` of an installed fake harness, whose files stand for its processes.
    running: Option<PathBuf>,
}

/// One started program.
pub struct Proc {
    name: String,
    child: Child,
    /// How it ended, once the runner ended it or saw it end.
    ended: Option<Ended>,
}

impl Proc {
    /// The name that the test gave it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The id of its process.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// The pipe of its standard input, which the runner writes a line to, until the program is
    /// ended.
    pub fn input(&mut self) -> Option<&mut ChildStdin> {
        self.child.stdin.as_mut()
    }

    /// The exit code of the program where it has ended by itself, and `None` while it runs. Where
    /// it ended, the look reaps it, as the end of the group does before it asks for what the
    /// program started (the module doc, The id of a group), so the end still asks.
    pub fn exited(&mut self) -> io::Result<Option<i32>> {
        Ok(self.child.try_wait()?.map(code_of))
    }

    /// Its standard output, where it was started with a pipe for it ([`Group::start_with`]):
    /// taken once.
    pub fn take_output(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    /// Closes the input of the program and gives it until `ends_by` to end by itself: how it
    /// ended, where it did or had ended before, and `None` where it still runs then. Where it
    /// ended by itself, the system has until `killed_by` to end what it started.
    fn ends_by_itself(
        &mut self,
        ends_by: Deadline,
        killed_by: Deadline,
    ) -> io::Result<Option<Ended>> {
        if let Some(ended) = self.ended {
            return Ok(Some(ended));
        }
        // The end of its input: a program of the kit ends at it.
        drop(self.child.stdin.take());
        let Some(status) = self.exit_by(ends_by)? else {
            return Ok(None);
        };
        // It ended by itself, as the reap that took its status says, and a process that it
        // started may outlive it (the module doc, The id of a group).
        system::end_group(self.child.id(), killed_by).map_err(|why| self.what_it_started(why))?;
        let ended = Ended::Exit(code_of(status));
        self.ended = Some(ended);
        Ok(Some(ended))
    }

    /// Waits until `killed_by` for the end of the program, which still ran at the end of its wait
    /// and which the system was then asked to end with its tree, and its group before the reap:
    /// it was not reaped, so its id was still its own. `refused` is why the system said that it
    /// failed, where it did. A program that still runs then, as where the call of the system did
    /// not end within its bound, is ended by the kit itself and waited for within [`REAP_WAIT`],
    /// and the end fails and says so: the kit ends the program, and not what it started. A
    /// program that ended is held to what the system says of what it started
    /// (`system::tree_ended`): on Windows, where the call of the system was cut at its bound, it
    /// may have ended the program and not yet what the program started, and the end fails.
    fn killed(&mut self, killed_by: Deadline, refused: Option<&io::Error>) -> io::Result<Ended> {
        if self.exit_by(killed_by)?.is_none() {
            let asked =
                refused.map_or_else(|| "it took the request".to_owned(), ToString::to_string);
            let own = match self.child.kill() {
                Ok(()) => match until(REAP_WAIT, TICK, || self.child.try_wait().transpose()) {
                    Some(Ok(_)) => "the kit then ended the program itself".to_owned(),
                    Some(Err(why)) => format!(
                        "the kit then ended the program itself, and the system did not say whether it ended: {why}"
                    ),
                    None => format!(
                        "the kit then ended the program itself, and it did not end within {REAP_WAIT:?}"
                    ),
                },
                Err(why) => format!("the kit then failed to end the program itself: {why}"),
            };
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "the program {} did not end within the {KILLED_WAIT:?} after its wait that the end gives the system, which was asked to end it ({asked}): {own}, and what it started may still run",
                    self.name,
                ),
            ));
        }
        system::gone(self.child.id(), killed_by)
            .and_then(|()| system::tree_ended(refused))
            .map_err(|why| self.what_it_started(why))?;
        self.ended = Some(Ended::Killed);
        Ok(Ended::Killed)
    }

    /// An error of the end of what the program started, which names the program.
    fn what_it_started(&self, why: io::Error) -> io::Error {
        io::Error::new(
            why.kind(),
            format!("what the program {} started: {why}", self.name),
        )
    }

    /// The status of the program where it ends by `by`, or `None` where it still runs then.
    fn exit_by(&mut self, by: Deadline) -> io::Result<Option<ExitStatus>> {
        until(by.left(), TICK, || self.child.try_wait().transpose()).transpose()
    }

    /// Whether the program, or a process of its group where the system has groups, still runs,
    /// or why the system did not say.
    fn runs(&mut self) -> io::Result<bool> {
        match self.child.try_wait() {
            Ok(Some(_)) if self.ended.is_some() => Ok(false),
            Ok(Some(_)) => system::group_has_members(self.child.id(), SYSTEM_WAIT),
            Ok(None) | Err(_) => Ok(true),
        }
    }
}

/// The kit's tick: the step at which the runner asks the system whether a program ended, and the
/// pause after an error of `accept` that does not pass, before the next look
/// ([`accept_error_passes`]).
pub(crate) const TICK: Duration = Duration::from_millis(5);

/// How long the runner gives the system, after the wait of an end, to end what still runs then:
/// the one start of the system's program that ends them all, and their ends. It is far past what
/// a system takes, and bounded, so that a program that does not end fails the test and does not
/// hang it. It holds the call of the system (`SYSTEM_WAIT` at the most) and one kill of the kit
/// after it. The kit waits up to [`REAP_WAIT`] for each program that it kills itself, one after
/// another, and a look of the system at a program that it ended, where `kill` hangs, runs as long
/// past the deadline before it is cut, so that an end returns within its wait, this bound and one
/// [`REAP_WAIT`] for each program that it ends, whatever the system did: within its wait and this
/// bound where it ends one. A caller that counts the bound of an end of several programs counts
/// the [`REAP_WAIT`] of each.
pub const KILLED_WAIT: Duration = Duration::from_secs(10);

/// How long the kit waits for the end of a program that it killed itself: the program of the
/// system that did not end within its part of [`KILLED_WAIT`], or a program that still ran at the
/// end of [`KILLED_WAIT`]. The system ends such a program at once, and the wait reaps it, so that
/// it stays no zombie on Unix until the test ends.
pub const REAP_WAIT: Duration = Duration::from_secs(1);

/// The most that the program of the system that ends what still runs, `kill` or `taskkill`, has
/// to end: [`KILLED_WAIT`] but for a [`REAP_WAIT`] for its own kill and one for the kit's kill of
/// a program that still runs after it. An end gives it what is left of that until the deadline
/// of the end (`system_wait`), which is all of it where the call comes at the end of the wait.
const SYSTEM_WAIT: Duration = KILLED_WAIT.saturating_sub(REAP_WAIT.saturating_mul(2));

/// What an end whose deadline is `killed_by` gives the call of the system: what is left until
/// that deadline but for the [`REAP_WAIT`] of the call's own kill, so that the call returns by
/// it, and [`SYSTEM_WAIT`] at the most. An end of several programs, where one ended by itself and
/// the look at its group took the time, so asks the system within the one bound of the end, and
/// not within a fresh bound after it.
fn system_wait(killed_by: Deadline) -> Duration {
    killed_by.left().saturating_sub(REAP_WAIT).min(SYSTEM_WAIT)
}

/// The deadline of the end of a program that was given `wait` from now to end by itself: the
/// end of [`KILLED_WAIT`] after it, but for the [`REAP_WAIT`] of a kill of the kit.
fn killed_by(wait: Duration) -> Deadline {
    Deadline::after(wait.saturating_add(KILLED_WAIT).saturating_sub(REAP_WAIT))
}

impl Group {
    /// A group with no process.
    pub fn new() -> Self {
        Self::default()
    }

    /// A group with no process that watches the folder `running/` of an installed fake harness:
    /// each file in it stands for a process of the harness that runs, whoever started it, and
    /// [`Group::left`] names it. A process that the system ended leaves its file, so it is named as
    /// well: a session of the kit ends by itself, at the end of its input or of its conductor.
    pub fn watching(running: PathBuf) -> Self {
        Self {
            started: Vec::new(),
            running: Some(running),
        }
    }

    /// Starts a program in a group of its own, under this name, and gives its place in the group.
    /// Its standard output and error go nowhere, whatever the command says of them (the module
    /// doc, Starting): [`Group::start_with`] gives them a file or a pipe.
    pub fn start(&mut self, name: &str, command: Command) -> io::Result<usize> {
        self.start_with(name, command, Stdio::null(), Stdio::null())
    }

    /// Starts a program as [`Group::start`] does, with its standard output to `out` and its
    /// standard error to `err`: a file, a pipe ([`Proc::take_output`]), or nothing.
    pub fn start_with(
        &mut self,
        name: &str,
        mut command: Command,
        out: Stdio,
        err: Stdio,
    ) -> io::Result<usize> {
        command.stdin(Stdio::piped()).stdout(out).stderr(err);
        system::own_group(&mut command);
        let child = command.spawn()?;
        self.started.push(Proc {
            name: name.to_owned(),
            child,
            ended: None,
        });
        Ok(self.started.len() - 1)
    }

    /// The program at a place.
    pub fn at(&mut self, place: usize) -> Option<&mut Proc> {
        self.started.get_mut(place)
    }

    /// Ends the program at a place with everything that it started, and waits for the end: it
    /// closes the program's input, gives it `wait` to end, and then has the system end it with
    /// what it started, and waits [`KILLED_WAIT`] at the most for that. Where the system has
    /// process groups, it ends the group as well and waits until it has no member. A program that
    /// ended before gives how it ended again.
    pub fn end(&mut self, place: usize, wait: Duration) -> io::Result<Ended> {
        let proc = self.started.get_mut(place).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("the group has no program at the place {place}"),
            )
        })?;
        let ends_by = Deadline::after(wait);
        let killed_by = killed_by(wait);
        if let Some(ended) = proc.ends_by_itself(ends_by, killed_by)? {
            return Ok(ended);
        }
        let asked = system::end_trees(&[proc.id()], system_wait(killed_by));
        proc.killed(killed_by, asked.as_ref().err())
    }

    /// Ends every program of the group, the last started first, within one bound for them all: one
    /// deadline, `wait` from the call, for the programs to end by themselves, and [`KILLED_WAIT`]
    /// after it for the system to end what still runs, with a [`REAP_WAIT`] for each program that
    /// it ends. It closes the input of one program at a
    /// time, as [`Group::end`] does, and waits until that deadline for its end before it closes the
    /// input of the program started before it, so that a program that started later, which may
    /// lean on one that started before, ends while what it leans on still runs. A program started
    /// before one that runs out the wait has its input closed only at the deadline, and one look
    /// before the kill. The programs that still run then are ended by the system in one call for
    /// them all, the last started first, which ends every program that outlasted the wait at once,
    /// whatever leans on what: a call of the system is the start of a program, which takes seconds
    /// on a loaded machine (the module doc, Ending).
    ///
    /// Besides the drop of a group, its one caller is the end of a live play (`runner/play.rs`).
    /// There the conductor says first that the play is over, and a session ends at that whatever
    /// its input does, so the order of this end does not touch the sessions.
    pub fn end_all(&mut self, wait: Duration) -> Vec<(String, io::Result<Ended>)> {
        self.end_all_with(wait, system::end_trees)
    }

    /// Ends every program of the group as [`Group::end_all`] says, with `end_trees` as the call
    /// that has the system end what still runs, within the wait that it is given: the system's
    /// own, or one of a test that looks at the call and makes it.
    fn end_all_with(
        &mut self,
        wait: Duration,
        end_trees: impl FnOnce(&[u32], Duration) -> io::Result<()>,
    ) -> Vec<(String, io::Result<Ended>)> {
        let ends_by = Deadline::after(wait);
        let killed_by = killed_by(wait);
        let ends: Vec<(&mut Proc, Option<io::Result<Ended>>)> = self
            .started
            .iter_mut()
            .rev()
            .map(|proc| {
                let ended = proc.ends_by_itself(ends_by, killed_by).transpose();
                (proc, ended)
            })
            .collect();
        let running: Vec<u32> = ends
            .iter()
            .filter(|(_, ended)| ended.is_none())
            .map(|(proc, _)| proc.id())
            .collect();
        let asked = if running.is_empty() {
            Ok(())
        } else {
            end_trees(&running, system_wait(killed_by))
        };
        ends.into_iter()
            .map(|(proc, ended)| {
                let ended = ended.unwrap_or_else(|| proc.killed(killed_by, asked.as_ref().err()));
                (proc.name.clone(), ended)
            })
            .collect()
    }

    /// The processes of the group that still run, each by name: a program that has not ended, or
    /// that ended by itself while a process of its group still runs, by the name of the program,
    /// with why where the system did not say whether its group still runs; and each file under the
    /// watched `running/`, as `running/<file>`.
    pub fn left(&mut self) -> Vec<String> {
        let mut left: Vec<String> = self
            .started
            .iter_mut()
            .filter_map(|proc| match proc.runs() {
                Ok(false) => None,
                Ok(true) => Some(proc.name.clone()),
                Err(why) => Some(format!(
                    "{} (the system did not say whether a process of its group still runs: {why})",
                    proc.name
                )),
            })
            .collect();
        if let Some(running) = &self.running {
            let mut files: Vec<String> = std::fs::read_dir(running)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| format!("running/{}", entry.file_name().to_string_lossy()))
                .collect();
            files.sort();
            left.extend(files);
        }
        left
    }
}

impl Drop for Group {
    /// Ends what is left, the last started first, with no wait: a test that failed before its end
    /// leaves no process.
    fn drop(&mut self) {
        let _ = self.end_all(Duration::ZERO);
    }
}

/// The exit code of a status, and 128 with the number of its signal where a signal ended it.
fn code_of(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    status.code().unwrap_or(-1)
}

/// Lets `wait` pass on a condition that nothing signals, as the client of the mock server does
/// between its ticks: the runner does not sleep, and a pause reads no clock. A pause lasts at
/// least `wait`, and often longer, so a wait that pauses more than once is bounded by a
/// [`Deadline`].
pub(crate) fn pause(wait: Duration) {
    let lock = Mutex::new(());
    let held = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let _ = Condvar::new().wait_timeout_while(held, wait, |()| true);
}

/// Whether an error of `accept` passes: the error of one connection that its client ended before
/// it was taken, a reset or an abort, after which the next connection can be taken at once. Any
/// other, as where no handle is left, can come again at each look until it passes, so a loop of
/// accepts pauses a [`TICK`] after it before it looks again, and does not spin on it: the loops of
/// the proxy, the conductor and the catcher.
pub(crate) fn accept_error_passes(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
    )
}

/// A time by which a wait gives up, read from the real clock.
///
/// It is the one reading of the real clock in the kit. A wait for what nothing signals, a process
/// that ends or a file that appears, looks again between pauses, and a count of pauses is no bound
/// of time: a pause lasts at least a tick of the system's timer, about 15.6 ms on Windows, so that
/// a count meant for 60 s lasts three minutes there. A deadline makes a bound of 60 s one of 60 s
/// on every system, so that a failure that names it is true. Nothing that a test plays reads it: it
/// bounds a wait of the kit, or a time that a test holds, as the minute within which the bench
/// plays the twelve hours of `ep-7`, and nothing that the kit writes. A test of another crate that
/// holds a time on the real clock by its nature, as the load test of the daemon holds the budget
/// of its answers, reads it for the same, and no clock of its own.
#[derive(Clone, Copy, Debug)]
pub struct Deadline(Option<Instant>);

impl Deadline {
    /// The deadline `wait` from now. A wait too long for the clock to say never passes.
    #[must_use]
    pub fn after(wait: Duration) -> Self {
        Deadline(now().checked_add(wait))
    }

    /// Whether the deadline has passed.
    #[must_use]
    pub fn passed(self) -> bool {
        self.0.is_some_and(|end| now() >= end)
    }

    /// What is left of the wait: nothing once the deadline has passed.
    #[must_use]
    pub fn left(self) -> Duration {
        self.0
            .map_or(Duration::MAX, |end| end.saturating_duration_since(now()))
    }
}

/// The real clock, read for a [`Deadline`] alone.
#[allow(
    clippy::disallowed_methods,
    reason = "a deadline bounds a wait of the kit, or a time that a test holds, both real time, and nothing that the kit plays or writes reads it"
)]
fn now() -> Instant {
    Instant::now()
}

/// Runs a program of the system, `kill` or `taskkill`, with nothing on its input and its outputs,
/// and gives its status once it ended, within `wait`. One that has not ended by then is killed
/// and reaped within [`REAP_WAIT`], so that it stays no zombie, and the error names it: the call
/// returns within `wait` and that [`REAP_WAIT`]. Such a program ends in a moment, and in seconds
/// on a loaded machine, and a wait for its end with no bound would hang the end that started it,
/// and the test with it, where the system did not let it end.
pub(crate) fn status_within(command: &mut Command, wait: Duration) -> io::Result<ExitStatus> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(status) = until(wait, TICK, || child.try_wait().transpose()) {
        return status;
    }
    let _ = child.kill();
    let reaped = until(REAP_WAIT, TICK, || child.try_wait().transpose());
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        format!(
            "the program {} of the system did not end within {wait:?}, and was killed{}",
            command.get_program().to_string_lossy(),
            match reaped {
                Some(Ok(_)) => String::new(),
                Some(Err(why)) => format!(", and the system did not say whether it ended: {why}"),
                None => format!(", and did not end within {REAP_WAIT:?}"),
            }
        ),
    ))
}

/// Looks at `ready` until it gives a value, with a pause of `every` between two looks, and gives
/// up once `wait` has passed. The last look comes after the deadline, so that what came during the
/// last pause is taken.
pub(crate) fn until<T>(
    wait: Duration,
    every: Duration,
    mut ready: impl FnMut() -> Option<T>,
) -> Option<T> {
    let deadline = Deadline::after(wait);
    loop {
        let last = deadline.passed();
        if let Some(value) = ready() {
            return Some(value);
        }
        if last {
            return None;
        }
        pause(every.min(deadline.left()));
    }
}

/// What each system does, by the programs that it has. The end of a group serves the program
/// `hive-pty` as well (`crate::pty`).
#[cfg(unix)]
pub(crate) mod system {
    use std::io;
    use std::process::Command;

    use super::{Deadline, TICK, status_within, until};

    /// Starts the program as the leader of a process group of its own, whose id is its own.
    pub(super) fn own_group(command: &mut Command) {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    /// Ends the groups of the programs `ids`, each of which leads its own, with `SIGKILL`, in one
    /// call of `kill`: no program of them is reaped yet, so each id is still its own and its
    /// group's (the module doc, The id of a group).
    pub(super) fn end_trees(ids: &[u32], wait: std::time::Duration) -> io::Result<()> {
        signal(ids, "KILL", wait).map(drop)
    }

    /// Ends what is left of the group of the program `id`, which ended by itself and was reaped,
    /// and waits until `by` for the group to have no member. While a process of the group runs,
    /// the system gives its id to no other process, so the signal, which goes out only where the
    /// group has a member, reaches the group of the program. Each call of `kill` has what is left
    /// until `by`.
    pub(crate) fn end_group(id: u32, by: Deadline) -> io::Result<()> {
        if !group_has_members(id, by.left())? {
            return Ok(());
        }
        signal(&[id], "KILL", by.left())?;
        gone(id, by)
    }

    /// Waits until `by` for the group of the program `id` to have no member, and sends it nothing:
    /// a member that was killed counts until the system has reaped it. Each look asks within what
    /// is left until `by`, so that the wait ends at `by`, and not a bound of a call after it.
    pub(super) fn gone(id: u32, by: Deadline) -> io::Result<()> {
        let looked = until(by.left(), TICK, || match group_has_members(id, by.left()) {
            Ok(true) => None,
            Ok(false) => Some(Ok(())),
            Err(why) => Some(Err(io::Error::new(
                why.kind(),
                format!(
                    "the system did not say, within the bound of the end, whether the group {id} still has a member: {why}"
                ),
            ))),
        });
        looked.unwrap_or_else(|| {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "a process of the group {id} still runs after the group was killed, at the end of the bound of its end"
                ),
            ))
        })
    }

    /// Nothing more of how the call of `kill` went: `gone` looked at the group of a program that
    /// it was seen to end, whatever the call said, and the group had no member.
    pub(super) fn tree_ended(_: Option<&io::Error>) -> io::Result<()> {
        Ok(())
    }

    /// Whether the group of the program `id` has a member: whether the signal 0, which tests and
    /// sends nothing, reaches one, asked within `wait`. A system with no program `kill` fails
    /// here, and never says no.
    pub(super) fn group_has_members(id: u32, wait: std::time::Duration) -> io::Result<bool> {
        signal(&[id], "0", wait)
    }

    /// Sends a signal to the groups `ids` with one call of the program `kill`, and says whether it
    /// reached a process of each: `kill -s <signal> -- -<id> ...` names a group by its id with a
    /// minus, and signals each group that has a member where another has none. The call ends
    /// within `wait`, or is killed and reaped and fails ([`status_within`]).
    fn signal(ids: &[u32], signal: &str, wait: std::time::Duration) -> io::Result<bool> {
        let status = status_within(
            Command::new("kill")
                .args(["-s", signal, "--"])
                .args(ids.iter().map(|id| format!("-{id}"))),
            wait,
        )?;
        Ok(status.success())
    }
}

/// What each system does, by the programs that it has.
#[cfg(windows)]
mod system {
    use std::io;
    use std::process::Command;

    use super::{Deadline, status_within};

    /// `CREATE_NEW_PROCESS_GROUP`: the program leads a console group of its own, which a key of
    /// the console that stops the test does not reach.
    const NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    /// Starts the program in a new process group.
    pub(super) fn own_group(command: &mut Command) {
        use std::os::windows::process::CommandExt;
        command.creation_flags(NEW_PROCESS_GROUP);
    }

    /// Ends the programs `ids`, each with every process whose parent is one of them, in one call
    /// of `taskkill /T /F`: it ends each one that runs, also where another of them has ended, and
    /// then says that it failed. The call ends within `wait`, or is killed and fails
    /// ([`status_within`]). The runner holds the programs, so their ids are not given again until
    /// the runner lets them go.
    pub(super) fn end_trees(ids: &[u32], wait: std::time::Duration) -> io::Result<()> {
        let mut args = vec!["/T".to_owned(), "/F".to_owned()];
        for id in ids {
            args.push("/PID".to_owned());
            args.push(id.to_string());
        }
        let status = status_within(Command::new("taskkill").args(&args), wait)?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "taskkill {} ended with {status}",
                args.join(" ")
            )))
        }
    }

    /// Nothing more: Windows has no group that outlives its program, and `taskkill /T` ended its
    /// tree where the program had to be ended.
    pub(super) fn end_group(_: u32, _: Deadline) -> io::Result<()> {
        Ok(())
    }

    /// Nothing to wait for: `taskkill /T /F` ended the tree of the program before its reap, where
    /// it ended (`tree_ended`).
    pub(super) fn gone(_: u32, _: Deadline) -> io::Result<()> {
        Ok(())
    }

    /// Whether `taskkill /T /F` ended the tree of a program that it was seen to end, by how the
    /// call went: `refused` is why it failed, where it did. A call that was cut at its bound, a
    /// refusal of the kind `TimedOut` ([`status_within`]), may have ended the program and not yet
    /// what the program started, which Windows does not name once its parent is gone (the module
    /// doc), so the end fails. A call that ended and said that it failed, as where one of its
    /// programs had ended before, ended each one that ran with its tree.
    pub(super) fn tree_ended(refused: Option<&io::Error>) -> io::Result<()> {
        match refused {
            Some(why) if why.kind() == io::ErrorKind::TimedOut => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "the call of the system did not end ({why}), and what the program started may still run"
                ),
            )),
            _ => Ok(()),
        }
    }

    /// No group to ask: Windows says nothing of the processes of a program that ended.
    pub(super) fn group_has_members(_: u32, _: std::time::Duration) -> io::Result<bool> {
        Ok(false)
    }
}

/// The tests of the layer, and the helper programs and leashes that the tests of the crate share:
/// a program that ignores its input and runs until its test lets it go stands for any program
/// that does not end.
#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn a_wait_until_gives_what_came_and_gives_up_at_its_deadline() {
        use super::{Deadline, until};
        use std::time::Duration;

        let mut looks = 0;
        let came = until(Duration::from_secs(60), Duration::from_millis(1), || {
            looks += 1;
            (looks == 3).then_some(looks)
        });
        assert_eq!(
            came,
            Some(3),
            "until did not give what came at its third look"
        );

        let begun = Deadline::after(Duration::from_millis(50));
        let late = Deadline::after(Duration::from_secs(20));
        let mut looked = 0;
        let nothing = until(Duration::from_millis(50), Duration::from_millis(5), || {
            looked += 1;
            None::<()>
        });
        assert_eq!(nothing, None);
        assert!(
            begun.passed(),
            "until gave up before its wait of 50 ms had passed"
        );
        assert!(!late.passed(), "until waited 20 s past its wait of 50 ms");
        assert!(
            looked >= 2,
            "until looked {looked} times in 50 ms, with a pause of 5 ms between two looks"
        );
        assert_eq!(
            Deadline::after(Duration::MAX).left(),
            Duration::MAX,
            "a wait too long for the clock passed"
        );
    }

    use std::io::{BufRead, BufReader, Read};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;
    use crate::runner::home::Home;

    /// The variable that makes [`helper`] play a role, and the variable of the address of the
    /// leashes of its test.
    const ROLE: &str = "HIVE_RUNNER_HELPER_ROLE";
    const LEASH: &str = "HIVE_RUNNER_HELPER_LEASH";

    /// The name of [`helper`] among the tests of the executable.
    const HELPER: &str = "runner::process::tests::helper";

    /// How long a test gives a program that ignores its input before the system ends it. No test
    /// gives a program that ends by itself this wait to end within: on a loaded machine a program
    /// took up to 2.6 s to end after its input ended, so such a program is given [`LEASH_WAIT`].
    const WAIT: Duration = Duration::from_secs(1);

    /// How long a test waits for the leash of a helper, and gives a helper that ends at the end of
    /// its input to end: far past what a system takes to start a program or to end one, and
    /// bounded, so that a test fails and never hangs.
    pub(crate) const LEASH_WAIT: Duration = Duration::from_secs(30);

    /// A helper program: this test executable, which runs [`helper`] alone in the role `role`, and
    /// holds a leash to the listener of its test at `leash`.
    pub(crate) fn helper_program(role: &str, leash: SocketAddr) -> Command {
        let mut command =
            Command::new(std::env::current_exe().expect("the path of the test executable"));
        command
            .args([HELPER, "--exact", "--ignored", "--nocapture"])
            .env(ROLE, role)
            .env(LEASH, leash.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// A program of the tests of this module, on three systems alike: the test executable, run by
    /// those tests as their own program with the variable [`ROLE`], which passes at once without
    /// it. It connects to its test, says its role and its process, and then plays its role:
    ///
    /// - `stays`: ignores its input and runs until its test lets its leash go;
    /// - `starts-one-that-stays`: starts a helper that stays, and then stays itself;
    /// - `ends-with-its-input`: reads its input to its end and ends with the exit code 3.
    ///
    /// A helper that stays ends when its leash ends, so that no helper outlives a test that
    /// failed.
    #[test]
    #[ignore = "a helper program that the tests of this module start; it does nothing without its variable"]
    fn helper() {
        let Ok(role) = std::env::var(ROLE) else {
            return;
        };
        let at: SocketAddr = std::env::var(LEASH)
            .expect("the helper names the leash of its test")
            .parse()
            .expect("the address of the leash");
        let mut leash = TcpStream::connect(at).expect("the helper connects to its test");
        std::io::Write::write_all(
            &mut leash,
            format!("{role} {}\n", std::process::id()).as_bytes(),
        )
        .expect("the helper says its role");
        let mut started = None;
        match role.as_str() {
            "stays" => {}
            "starts-one-that-stays" => {
                let mut stays = helper_program("stays", at);
                stays.stdin(Stdio::null());
                started = Some(stays.spawn().expect("the helper starts a helper"));
            }
            "ends-with-its-input" => {
                let mut input = Vec::new();
                let _ = std::io::stdin().read_to_end(&mut input);
                std::process::exit(3);
            }
            other => panic!("{other} is no role of the helper"),
        }
        let _ = leash.read(&mut [0; 1]);
        drop(started);
        std::process::exit(0);
    }

    /// Whether a read of a leash ran out of its wait, as each system says it: Windows now and then
    /// says that the read is still under way, error 997, for a read whose timeout ran out.
    fn ran_out(error: &io::Error) -> bool {
        matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        ) || (cfg!(windows) && error.raw_os_error() == Some(997))
    }

    /// The leashes of the helpers of one test: each helper holds one, and a leash that ends tells
    /// that its helper is gone.
    pub(crate) struct Leashes {
        listener: TcpListener,
        held: Vec<(String, BufReader<TcpStream>)>,
    }

    impl Leashes {
        pub(crate) fn new() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
            listener
                .set_nonblocking(true)
                .expect("a listener that a test asks in turns");
            Self {
                listener,
                held: Vec::new(),
            }
        }

        pub(crate) fn at(&self) -> SocketAddr {
            self.listener
                .local_addr()
                .expect("the address of the leashes")
        }

        /// Takes the leashes of `count` more helpers, within [`LEASH_WAIT`] each, by the real
        /// clock ([`until`]).
        pub(crate) fn take(&mut self, count: usize) {
            for _ in 0..count {
                let taken = until(LEASH_WAIT, TICK, || match self.listener.accept() {
                    Ok((stream, _)) => Some(stream),
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => None,
                    Err(error) => panic!("the listener of the leashes failed: {error}"),
                });
                let stream = taken.unwrap_or_else(|| {
                    panic!(
                        "a helper did not connect within {LEASH_WAIT:?}: {} of the leashes came",
                        self.held.len()
                    )
                });
                stream
                    .set_nonblocking(false)
                    .expect("a leash that is read with a timeout");
                stream
                    .set_read_timeout(Some(LEASH_WAIT))
                    .expect("the timeout of a leash");
                let mut reader = BufReader::new(stream);
                let mut said = String::new();
                reader
                    .read_line(&mut said)
                    .expect("a helper says its role on its leash");
                self.held.push((said.trim_end().to_owned(), reader));
            }
        }

        /// The ids of the processes of the helpers, as each said it, in the order they came.
        #[cfg(unix)]
        fn ids(&self) -> Vec<u32> {
            self.held
                .iter()
                .filter_map(|(said, _)| said.split(' ').nth(1)?.parse().ok())
                .collect()
        }

        /// The roles that the helpers said, sorted.
        fn roles(&self) -> Vec<&str> {
            let mut roles: Vec<&str> = self
                .held
                .iter()
                .map(|(said, _)| said.split(' ').next().unwrap_or_default())
                .collect();
            roles.sort_unstable();
            roles
        }

        /// Holds every helper of the test to be gone: its leash ends within [`LEASH_WAIT`].
        pub(crate) fn all_gone(&mut self, what: &str) {
            for (said, reader) in &mut self.held {
                let read = reader.read(&mut [0; 1]);
                let gone = match &read {
                    Ok(0) => true,
                    Ok(_) => false,
                    Err(error) => !ran_out(error),
                };
                assert!(
                    gone,
                    "the helper `{said}` still runs {LEASH_WAIT:?} after {what}: its leash gave {read:?}. Group::end in runner/process.rs ends a program with what it started: the group of the program where the system has them, and taskkill /T /F on Windows"
                );
            }
        }
    }

    #[test]
    fn a_started_program_is_ended_with_what_it_started() {
        let mut leashes = Leashes::new();
        let mut group = Group::new();
        let place = group
            .start(
                "starts",
                helper_program("starts-one-that-stays", leashes.at()),
            )
            .expect("the helper starts");
        leashes.take(2);
        assert_eq!(
            leashes.roles(),
            ["starts-one-that-stays", "stays"],
            "the helper and the helper that it started each hold a leash"
        );
        let ended = group.end(place, WAIT).expect("the group ends its program");
        assert_eq!(
            ended,
            Ended::Killed,
            "a program that ignores its input is ended by the runner"
        );
        leashes.all_gone("the end of the program that started it");
        assert_eq!(group.left(), Vec::<String>::new(), "nothing is left");
    }

    #[test]
    fn a_program_that_ends_with_its_input_gives_its_exit_code() {
        let mut leashes = Leashes::new();
        let mut group = Group::new();
        let place = group
            .start("ends", helper_program("ends-with-its-input", leashes.at()))
            .expect("the helper starts");
        leashes.take(1);
        let ended = group
            .end(place, LEASH_WAIT)
            .expect("the group ends its program");
        assert_eq!(
            ended,
            Ended::Exit(3),
            "a program that ends when its input ends gives its own exit code, and is not killed: Group::end closes the input first and waits"
        );
        leashes.all_gone("the end of its input");
        assert_eq!(
            group.end(place, WAIT).expect("an ended program ends again"),
            Ended::Exit(3),
            "a program that ended gives how it ended again"
        );
    }

    /// A program of the system that does not end is killed at the end of its wait, and the call
    /// says so: the end of a group waits for `kill` or `taskkill` within a bound, and a call
    /// that waited for the program's status with none hangs on one that the system did not let
    /// end. A helper that stays stands for it. Where the system has zombies, the program is
    /// reaped as well: one that was not stays a process that the system names until the test
    /// ends.
    #[test]
    fn a_program_of_the_system_that_does_not_end_is_killed_within_its_wait() {
        let mut leashes = Leashes::new();
        let mut stays = helper_program("stays", leashes.at());
        let (tell, told) = mpsc::channel();
        let ending = std::thread::spawn(move || {
            let _ = tell.send(status_within(&mut stays, WAIT));
        });
        leashes.take(1);
        let ran = told.recv_timeout(WAIT + LEASH_WAIT).unwrap_or_else(|why| {
            panic!(
                "status_within did not return within {:?}, its wait of {WAIT:?} and a bound for its kill ({why})",
                WAIT + LEASH_WAIT
            )
        });
        ending.join().expect("the thread that ran the program");
        match ran {
            Err(error) => assert!(
                error.kind() == io::ErrorKind::TimedOut
                    && error
                        .to_string()
                        .contains(&format!("did not end within {WAIT:?}, and was killed")),
                "a program that does not end did not fail with its wait: {error}"
            ),
            Ok(status) => panic!("a program that does not end gave the status {status}"),
        }
        leashes.all_gone("its kill at the end of its wait");
        #[cfg(unix)]
        for id in leashes.ids() {
            let named = status_within(
                Command::new("kill").args(["-0", "--", &id.to_string()]),
                LEASH_WAIT,
            )
            .unwrap_or_else(|why| panic!("kill -0 {id} did not end: {why}"));
            assert!(
                !named.success(),
                "the program {id} that status_within killed at the end of its wait is still a process of the system, a zombie that it did not reap"
            );
        }
    }

    /// A program that still runs after the call of the system that was to end it failed, as
    /// where that call did not end within its bound, is ended by the kit itself within
    /// [`KILLED_WAIT`]: the end fails and says so, and the program is gone while its group is
    /// still held, where once only the drop of the group tried again. A call that gives the error
    /// of a `taskkill` killed at the end of its wait, and ends nothing, stands for one that does
    /// not end.
    #[test]
    fn a_program_is_ended_by_the_kit_where_the_call_of_the_system_does_not_end() {
        let mut leashes = Leashes::new();
        let mut group = Group::new();
        group
            .start("stays", helper_program("stays", leashes.at()))
            .expect("a helper starts");
        leashes.take(1);
        let (tell, told) = mpsc::channel();
        let ending = std::thread::spawn(move || {
            let ended = group.end_all_with(WAIT, |_, _| {
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "the program taskkill of the system did not end within {SYSTEM_WAIT:?}, and was killed"
                    ),
                ))
            });
            let _ = tell.send(ended);
            group
        });
        let bound = WAIT + KILLED_WAIT + LEASH_WAIT;
        let ended = told.recv_timeout(bound).unwrap_or_else(|why| {
            panic!(
                "Group::end_all did not return within {bound:?}, its wait of {WAIT:?}, the {KILLED_WAIT:?} of its end and a bound ({why})"
            )
        });
        let group = ending.join().expect("the thread that ended the group");
        match ended.as_slice() {
            [(name, Err(error))] => assert!(
                name == "stays"
                    && error.kind() == io::ErrorKind::TimedOut
                    && error.to_string().contains(&format!(
                        "did not end within {SYSTEM_WAIT:?}, and was killed): the kit then ended the program itself, and what it started may still run"
                    )),
                "the end of a program whose call of the system did not end did not say that the kit ended it: {name}: {error}"
            ),
            other => panic!(
                "the end of a program whose call of the system did not end gave {other:?}, where it fails and says that the kit ended the program"
            ),
        }
        leashes.all_gone("the end by the kit itself, with its group still held");
        drop(group);
    }

    /// Ends the one process `id`, and not what it started, as a call of the system that was cut
    /// at its bound may have done: `taskkill /F` without `/T`, or `kill` of the process alone
    /// where the system has groups.
    fn end_the_program_alone(id: u32) {
        let id = id.to_string();
        let mut command = if cfg!(windows) {
            let mut taskkill = Command::new("taskkill");
            taskkill.args(["/F", "/PID", &id]);
            taskkill
        } else {
            let mut kill = Command::new("kill");
            kill.args(["-s", "KILL", "--", &id]);
            kill
        };
        let status = status_within(&mut command, LEASH_WAIT)
            .unwrap_or_else(|why| panic!("the end of the program {id} alone did not end: {why}"));
        assert!(
            status.success(),
            "the end of the program {id} alone ended with {status}"
        );
    }

    /// A program that the call of the system ended fails its end where that call was cut at its
    /// bound, since what the program started may still run: on Windows, a `taskkill /T /F` killed
    /// at its bound may have ended the program and not yet its tree, which Windows does not name
    /// once its parent is gone, and the end passed while what the program started ran on. A call
    /// that ends the program alone and then gives the error of a call cut at its bound stands for
    /// it. Where the system has groups, the group of the program still has a member, and the end
    /// fails at the end of its bound as well.
    #[test]
    fn an_end_whose_call_of_the_system_was_cut_fails_where_the_program_ended() {
        let mut leashes = Leashes::new();
        let mut group = Group::new();
        group
            .start(
                "parent",
                helper_program("starts-one-that-stays", leashes.at()),
            )
            .expect("a helper starts");
        leashes.take(2);
        let (tell, told) = mpsc::channel();
        let ending = std::thread::spawn(move || {
            let ended = group.end_all_with(WAIT, |running, _| {
                for id in running {
                    end_the_program_alone(*id);
                }
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "the program taskkill of the system did not end within {SYSTEM_WAIT:?}, and was killed"
                    ),
                ))
            });
            let _ = tell.send(ended);
            group
        });
        let bound = WAIT + KILLED_WAIT + LEASH_WAIT;
        let ended = told.recv_timeout(bound).unwrap_or_else(|why| {
            panic!(
                "Group::end_all did not return within {bound:?}, its wait of {WAIT:?}, the {KILLED_WAIT:?} of its end and a bound ({why})"
            )
        });
        let group = ending.join().expect("the thread that ended the group");
        match ended.as_slice() {
            [(name, Err(error))] => assert!(
                name == "parent"
                    && error.kind() == io::ErrorKind::TimedOut
                    && error
                        .to_string()
                        .starts_with("what the program parent started: "),
                "the end of a program whose call of the system was cut did not fail on what the program started: {name}: {error}"
            ),
            other => panic!(
                "the end of a program whose call of the system was cut at its bound gave {other:?}, where it fails: what the program started may still run"
            ),
        }
        // The helper that the program started ends with its leash, where nothing ended it.
        drop(group);
        drop(leashes);
    }

    /// A call of the system that ended and said that it failed, as `taskkill` does where one of
    /// its programs had ended before, ended each program that ran with what it started, and the
    /// end of a program that it ended passes. The system's own call, and the error of such a
    /// status after it, stand for it.
    #[test]
    fn an_end_whose_call_of_the_system_said_it_failed_passes_where_the_program_ended() {
        let mut leashes = Leashes::new();
        let mut group = Group::new();
        group
            .start(
                "parent",
                helper_program("starts-one-that-stays", leashes.at()),
            )
            .expect("a helper starts");
        leashes.take(2);
        let ended: Vec<(String, Ended)> = group
            .end_all_with(WAIT, |running, wait| {
                system::end_trees(running, wait)?;
                Err(io::Error::other(
                    "the call of the system ended with a status that says that one of its programs had ended before",
                ))
            })
            .into_iter()
            .map(|(name, ended)| (name, ended.expect("the program ends")))
            .collect();
        assert_eq!(
            ended,
            [("parent".to_owned(), Ended::Killed)],
            "a call of the system that ended and said that it failed ended the program with what it started"
        );
        leashes.all_gone("the end of the program that started it");
        assert_eq!(group.left(), Vec::<String>::new(), "nothing is left");
    }

    #[test]
    fn a_program_that_ignores_its_input_is_killed_within_the_wait() {
        let mut leashes = Leashes::new();
        let mut group = Group::new();
        let place = group
            .start("stays", helper_program("stays", leashes.at()))
            .expect("the helper starts");
        leashes.take(1);
        let (tell, told) = mpsc::channel();
        let ending = std::thread::spawn(move || {
            let _ = tell.send(group.end(place, WAIT));
            group
        });
        let ended = told
            .recv_timeout(WAIT + KILLED_WAIT)
            .unwrap_or_else(|why| {
                panic!(
                    "Group::end did not return within its wait of {WAIT:?} and {KILLED_WAIT:?} for the system to end the program ({why})"
                )
            })
            .expect("the group ends its program");
        let mut group = ending.join().expect("the thread that ended the program");
        assert_eq!(ended, Ended::Killed, "the runner ended the program");
        leashes.all_gone("its kill");
        assert_eq!(group.left(), Vec::<String>::new(), "nothing is left");
    }

    /// Group::end_all ends every program of the group, the last started first, each as
    /// Group::end does, and leaves nothing: a program that ended gives how it ended, and the
    /// programs that still run at the end of the wait are killed with what they started, in one
    /// call of the system for them all. The program that ends at the end of its input is ended
    /// before, by Group::end within [`LEASH_WAIT`]: the programs that ignore their input spend the
    /// whole wait of end_all before their kill, so that wait is short, and a program that had to
    /// end within it would race the machine.
    #[test]
    fn nothing_is_left_after_end_all() {
        let mut leashes = Leashes::new();
        let mut group = Group::new();
        let mut ids = Vec::new();
        for (name, role) in [
            ("first", "stays"),
            ("second", "starts-one-that-stays"),
            ("third", "ends-with-its-input"),
        ] {
            let place = group
                .start(name, helper_program(role, leashes.at()))
                .expect("a helper starts");
            ids.extend(group.at(place).map(|proc| proc.id()));
        }
        leashes.take(4);
        assert_eq!(
            group.left(),
            ["first", "second", "third"],
            "before the end, Group::left names every program that runs"
        );
        assert_eq!(
            group
                .end(2, LEASH_WAIT)
                .expect("the program at the place 2, third, ends"),
            Ended::Exit(3),
            "a program that ends when its input ends gives its own exit code"
        );
        let mut asked = Vec::new();
        let ended: Vec<(String, Ended)> = group
            .end_all_with(WAIT, |running, wait| {
                asked.push(running.to_vec());
                system::end_trees(running, wait)
            })
            .into_iter()
            .map(|(name, ended)| (name, ended.expect("each program of the group ends")))
            .collect();
        assert_eq!(
            ended,
            [
                ("third".to_owned(), Ended::Exit(3)),
                ("second".to_owned(), Ended::Killed),
                ("first".to_owned(), Ended::Killed),
            ],
            "Group::end_all ends the last started first, each as Group::end does"
        );
        assert_eq!(
            asked,
            [vec![ids[1], ids[0]]],
            "Group::end_all asks the system once to end the programs that still run at the end of its wait, the last started first: a call for each program is a start of a program for each, which takes seconds on a loaded machine, within the one bound KILLED_WAIT"
        );
        assert_eq!(group.left(), Vec::<String>::new(), "nothing is left");
        leashes.all_gone("Group::end_all");
    }

    /// The wait that [`end_all_ends_every_program_within_one_wait`] gives three programs that
    /// ignore their input: long beside the looks of the end at three programs, so that one wait
    /// for them all ends well within two, and a wait for each does not.
    const ONE_WAIT: Duration = Duration::from_secs(3);

    /// Group::end_all gives the programs one wait for them all to end by themselves, and then asks
    /// the system once to end what still runs: three programs that ignore their input are all
    /// asked to end within two waits of the call, where a wait for each would ask after three.
    /// The test looks at the moment of the ask, through the call of the system that it makes for
    /// the end, so that how long the system then takes, seconds on a loaded machine, is no part of
    /// what it holds.
    #[test]
    fn end_all_ends_every_program_within_one_wait() {
        let mut leashes = Leashes::new();
        let mut group = Group::new();
        for name in ["first", "second", "third"] {
            group
                .start(name, helper_program("stays", leashes.at()))
                .expect("a helper starts");
        }
        leashes.take(3);
        let two_waits = Deadline::after(2 * ONE_WAIT);
        let (tell, told) = mpsc::channel();
        let ending = std::thread::spawn(move || {
            let mut asked = Vec::new();
            let ended = group.end_all_with(ONE_WAIT, |running, wait| {
                asked.push((running.len(), two_waits.passed()));
                system::end_trees(running, wait)
            });
            let _ = tell.send((ended, asked));
            group
        });
        let bound = 2 * (ONE_WAIT + KILLED_WAIT);
        let (ended, asked) = told.recv_timeout(bound).unwrap_or_else(|why| {
            panic!(
                "Group::end_all did not return within {bound:?}, twice its wait of {ONE_WAIT:?} and the {KILLED_WAIT:?} that it gives the system ({why})"
            )
        });
        assert_eq!(
            asked,
            [(3, false)],
            "Group::end_all asked the system to end {asked:?} (how many programs, and whether twice its wait of {ONE_WAIT:?} had passed), where it asks once for the three programs that ignore their input, after the one wait that it gives them all: it gives each a wait or a kill of its own"
        );
        let mut group = ending.join().expect("the thread that ended the group");
        let ended: Vec<(String, Ended)> = ended
            .into_iter()
            .map(|(name, ended)| (name, ended.expect("each program of the group ends")))
            .collect();
        assert_eq!(
            ended,
            [
                ("third".to_owned(), Ended::Killed),
                ("second".to_owned(), Ended::Killed),
                ("first".to_owned(), Ended::Killed),
            ],
            "Group::end_all kills each program that ignored its input, the last started first"
        );
        leashes.all_gone("Group::end_all");
        assert_eq!(group.left(), Vec::<String>::new(), "nothing is left");
    }

    #[test]
    fn a_group_that_is_dropped_leaves_no_process() {
        let mut leashes = Leashes::new();
        {
            let mut group = Group::new();
            group
                .start(
                    "starts",
                    helper_program("starts-one-that-stays", leashes.at()),
                )
                .expect("the helper starts");
            leashes.take(2);
        }
        leashes.all_gone("the drop of its group");
    }

    #[test]
    fn a_file_under_running_is_a_process_that_is_left() {
        let home = Home::new("running").expect("a home of the test");
        let running = home.folder().join("running");
        std::fs::create_dir(&running).expect("the folder running/");
        std::fs::write(running.join("s1"), b"").expect("a file of a process");
        let mut group = Group::watching(running.clone());
        assert_eq!(
            group.left(),
            ["running/s1"],
            "a file under running/ stands for a process of the installed harness"
        );
        std::fs::remove_file(running.join("s1")).expect("the file goes as its process ends");
        assert_eq!(group.left(), Vec::<String>::new(), "nothing is left");
    }

    #[test]
    fn a_place_that_holds_no_program_is_refused() {
        let mut group = Group::new();
        let refused = group
            .end(0, WAIT)
            .expect_err("a group with no program ends nothing");
        assert_eq!(refused.kind(), io::ErrorKind::NotFound);
    }
}
