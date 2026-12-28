//! The tree of a launched session's processes, held so that a stop leaves none of it behind.
//!
//! The keeper of a session holds its own process first ([`hold_this_process`]), then starts the
//! harness in the tree ([`Holder::start`]), and ends the tree ([`Tree::end`]) when the session is
//! stopped or the harness has ended. Every child of the keeper is of the tree: the keeper starts
//! no other process.
//!
//! The end is polite first and hard after a grace (T172). It closes the harness's input, which
//! ends the session of a harness on every system, and on Linux and macOS asks the tree to end with
//! `SIGTERM`. What still runs once the grace has passed is ended hard. Each wait is bounded by the
//! clock that the end is given, and what has not ended once the hard bound has passed is an error
//! that names it, never a wait without end. No process outside the tree is signalled, but for one
//! kind on macOS that is named there: an id is checked to be the tree's while it is held, as each
//! system says below.
//!
//! - **Windows:** the keeper puts its own process in a new job object, which lets no process break
//!   away and ends every process in it once its last handle closes. A process is in the job of its
//!   parent from its start, so the harness and every process below it are in the job, an orphan
//!   whose parent ended included. The hard end ends each process of the job but the keeper, each
//!   opened by its id and asked whether it is in the job before it is ended, so that an id that
//!   Windows gave to another process meanwhile is let be. The keeper never closes the handle of the
//!   job: Windows closes it as the keeper ends, killed or not, and that ends whatever is left. The
//!   harness starts with no window (`CREATE_NO_WINDOW`): the keeper runs without a console, and a
//!   console program started from a process without one opens a window of its own.
//! - **Linux:** the keeper leads a session of its own (`setsid`), so that the end of the terminal
//!   or of the daemon that started it sends it nothing, and is the reaper of the orphans below it
//!   (`PR_SET_CHILD_SUBREAPER`): a process whose parent ended becomes the keeper's child, also one
//!   that made a session of its own. The harness leads a process group of its own. Each signal goes
//!   to the group while the harness is not yet reaped, whose id then holds the group's, and to every
//!   process below the keeper by the parents that `/proc` gives, each through a pidfd that is taken
//!   only where the process's start in `/proc` is the one that the walk read. The end waits on those
//!   pidfds, and reaps the keeper's children, until no process below the keeper runs.
//! - **macOS:** the keeper leads a session of its own, and the harness a process group of its own.
//!   macOS has no reaper of orphans, but it keeps for each process a number that it gives to no
//!   other until the system starts anew, and beside it the number of the process that started it. A
//!   process is of the tree where the one that started it is, where it is in the harness's group, or
//!   where it is in the keeper's session or in one that a process of the tree made, since a process
//!   comes into a session by its start alone (`Kin`). The one that started it has the lesser
//!   number: a debugger becomes the parent of a program that it attaches to, and the system names
//!   it as the starter of that program once it runs another, so a program that is older than the
//!   debugger is not taken for the tree's. So one that made a session of its own is found, also
//!   where its parent has ended. A process that ended is listed no more, so the keeper looks while
//!   the session runs: the system tells it each time that a process of the tree starts another
//!   (`kqueue`), and it takes the children of that one into the tree, or looks at every process at
//!   once where that one has ended already (`macos::Watch`). Each signal goes to the harness's
//!   group while the harness is not yet reaped, whose id then holds the group's, and to every other
//!   process of the tree by its id, once the system has given the same number for that id again. A
//!   program that runs as another user, as `top` does, is read as any other, and the system says
//!   whether the signal may be. The end waits until a look finds no process of the tree, and is
//!   sure of it.
//!
//!   A look is sure where nothing that the system listed had ended since the look before. The list is
//!   one moment, and the system is asked for each process after it, so a process that ended between
//!   the two may have started another that no look saw. A session is the tree's from one look to the
//!   next, also where every process that was seen in it has ended, until a sure look finds nobody in
//!   it: its id is that of the process that made it, which macOS gives to no other before a round of
//!   its ids. What starts in it later than that, once nobody known is left there, is neither signalled
//!   nor taken for another's. So an end that cannot tell gives an error, as it may where a tree starts
//!   processes without pause, and also where another program does so for as long as the end waits.
//!   It reads its clock between two looks. A look takes some milliseconds, and seconds beside hundreds
//!   of processes that all want to run, so there the end goes beyond its bounds by about a look.
//!
//!   What still escapes on macOS is a process that left the harness's group and the keeper's session
//!   and that was started through a process between that no look saw, neither it nor the one that
//!   made its session: the system tells of a start and does not wait for the look. So it can be with
//!   a process between that does nothing but start the next, as a daemon that forks twice does, and
//!   with a tool call that puts a server in the background and ends in the first moments of the
//!   session, while other programs keep the machine busy with starts. No later look can tell that
//!   such a process is of the tree, so the end says that the tree has ended while it runs on.
//!   So can one that made a session of its own and that ran a program after process 1 had adopted it
//!   and before a look saw it: the system says from then on that process 1 started it. Since macOS 26
//!   it says beside it which process did, by the version that this one had then (`Process::first`),
//!   so there it is missed only where no look saw that version. A process that runs as another user
//!   and that the system does not let the keeper signal runs on, and the end gives an error that
//!   names the tree.
//!
//!   One kind of process is taken for the tree's and is not: a program that started after a debugger
//!   of the tree, that the debugger attached to, as one that waits for a program by its name does,
//!   and that ran another program meanwhile. The system names the debugger as its starter from
//!   then on, also once the debugger has let it go, and the end ends it. Since macOS 26 the version
//!   of its first starter is none of the tree's, but so is that of a process of the tree whose starter
//!   had the version between two looks, so this does not decide.
//!
//!   A signal by an id leaves a gap: an id that is given to another process between the look at its
//!   number and the signal, some microseconds later, is not told apart. Since macOS 14.4
//!   `proc_signal_with_audittoken` takes the id with the version of the process and would close it. It
//!   is not used: the version changes with each program that the process runs, so a process that runs
//!   one between the two would not be signalled, and the older systems need the signal by the id all
//!   the same. A mark in the environment would find some of what escapes, and is not used: a program
//!   outside the tree may take over the environment of one inside, as an editor does that is asked to
//!   open a window, so the mark is no proof.
//!
//! What a process of the tree asks another program to start, the service manager of the system for
//! one, is a child of that program and not of the tree, on Linux and macOS.
//!
//! A keeper that is killed takes its tree with it on Windows alone. On Linux and macOS the tree
//! runs on, under the system's reaper; the keeper's part of the daemon ends such a tree at its next
//! start, from the ids and the starts of the tree that the keeper recorded (block B32, step 6).
//!
//! The calls of the system that the standard library does not give are the module's one use of
//! unsafe code, each allowed by name with its reason.

use std::io;
use std::process::ExitStatus;

use hive_core::clock::Clock;
use hive_core::time::{Duration, Timestamp};

use super::start::{self, Harness, Input, Known, Start};
use crate::daemon::holder::{CLIMB_MOST, Named, OfTheSystem, Tree as Processes};
#[cfg(all(unix, not(target_os = "linux")))]
use kin::Process;

/// How long an end waits: for the tree to end by itself once it was asked, and then for what was
/// ended hard. Both count from the start of the end, whatever its looks take: the grace is over
/// `grace` after it, and the end gives an error `grace` and `hard` after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// How long the tree has to end once it was asked to, before it is ended hard.
    pub grace: Duration,
    /// How long after the grace what was ended hard has to end, before the end gives an error.
    pub hard: Duration,
}

/// What holds the processes that this process starts from now on, so that their tree ends with
/// [`Tree::end`]: on Windows the job object that holds this process.
pub struct Holder {
    /// The job that holds this process.
    #[cfg(windows)]
    job: windows::Job,
}

impl core::fmt::Debug for Holder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Holder").finish_non_exhaustive()
    }
}

/// Holds this process, the keeper of one session, before it starts the harness: on Windows in a
/// job object of its own that ends every process in it with this process, on Linux and macOS in a
/// session of its own, and on Linux as the reaper of the orphans below it. An error where the
/// system did not take it, and then the keeper starts no session.
pub fn hold_this_process() -> io::Result<Holder> {
    #[cfg(unix)]
    unix::lead_a_session();
    #[cfg(target_os = "linux")]
    linux::reap_orphans()?;
    Ok(Holder {
        #[cfg(windows)]
        job: windows::Job::holding_this_process()?,
    })
}

impl Holder {
    /// Starts the harness as the first process of the tree, once `known` wrote down which process it is, with an
    /// environment of its own that is overwritten after it ([`super::start`]): on Windows with no
    /// window, and on Linux and macOS as the leader of a process group of its own. On Linux it holds a pidfd of the harness from its
    /// start, by which the end waits until the harness is reaped, and on macOS it watches the tree
    /// from then on; a system that gives none of it fails the start, and the harness is ended.
    pub fn start(self, start: Start<'_>, known: Known<'_>) -> io::Result<Tree> {
        #[cfg(windows)]
        let child = start::start(start, known, windows::FLAGS)?;
        #[cfg(unix)]
        let mut child = start::start(start, known)?;
        #[cfg(target_os = "linux")]
        let held = linux::pidfd_of(child.id());
        #[cfg(all(unix, not(target_os = "linux")))]
        let held = macos::Watch::over(child.id());
        #[cfg(unix)]
        let held = match held {
            Ok(held) => held,
            Err(error) => {
                // The harness is this process's child and not yet reaped, so its id is its own.
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        Ok(Tree {
            child,
            holder: self,
            reaped: None,
            #[cfg(target_os = "linux")]
            pidfd: held,
            #[cfg(all(unix, not(target_os = "linux")))]
            watch: held,
        })
    }
}

/// The processes of one session: the harness, and every process below it.
#[derive(Debug)]
pub struct Tree {
    /// The harness.
    child: Harness,
    /// What holds the tree.
    #[cfg_attr(
        not(windows),
        allow(dead_code, reason = "it holds a job only on Windows")
    )]
    holder: Holder,
    /// How the harness ended, once the keeper reaped it on Linux.
    #[cfg_attr(
        not(target_os = "linux"),
        allow(dead_code, reason = "elsewhere the harness is reaped by its own wait")
    )]
    reaped: Option<ExitStatus>,
    /// A pidfd of the harness, taken while it was an unreaped child, on Linux.
    #[cfg(target_os = "linux")]
    pidfd: std::os::fd::OwnedFd,
    /// What looks which processes are of the tree while it runs, on macOS.
    #[cfg(all(unix, not(target_os = "linux")))]
    watch: macos::Watch,
}

/// The longest wait of one round of an end, in milliseconds: a hard end ends again, in each round,
/// what was started since the last.
const ROUND: u32 = 50;

/// The point of the clock past which a wait gives up.
struct Until<'a> {
    clock: &'a dyn Clock,
    at: Timestamp,
}

impl<'a> Until<'a> {
    /// The point `bound` after now.
    fn after(clock: &'a dyn Clock, bound: Duration) -> Self {
        let at = clock.now().checked_add(bound).unwrap_or(Timestamp::MAX);
        Self { clock, at }
    }

    /// The milliseconds left, 0 once the point has passed.
    fn left(&self) -> u32 {
        self.at.since(self.clock.now()).map_or(0, |left| {
            u32::try_from(left.as_millis()).unwrap_or(u32::MAX)
        })
    }

    /// The milliseconds of the next round: [`ROUND`], or what is left where it is less.
    fn round(&self) -> u32 {
        self.left().min(ROUND)
    }
}

/// What the end sends the tree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Signal {
    /// It asks the tree to end: `SIGTERM` on Linux and macOS, and nothing on Windows, where the
    /// closed input is the polite end.
    Ask,
    /// It ends the tree hard.
    End,
}

impl Tree {
    /// The id of the harness's process.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// The harness's process, whose standard input and output the keeper takes.
    pub fn harness(&mut self) -> &mut Harness {
        &mut self.child
    }

    /// How many programs of the tree run that the harness does not hold: none of the parents of such a
    /// one is the harness, since what started it has ended, as a shell that put it in the background. A
    /// server of the harness and whatever runs below it are held by it. All of it ends with the tree.
    ///
    /// # Errors
    ///
    /// Where the system does not say it of one of them, so that nobody can tell.
    pub fn left_behind(&mut self) -> io::Result<usize> {
        let harness = self.child.id();
        for _ in 0..LOOKS_MOST {
            let (running, sure) = self.running()?;
            let left = left_behind(harness, &running, &mut OfTheSystem::default())?;
            if left > 0 || sure {
                return Ok(left);
            }
            pause_between_looks();
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "which programs run in the tree of the harness {harness} is not known: at each look one had just ended"
            ),
        ))
    }

    /// Ends the harness and every process below it, politely and then hard as the module doc
    /// says, and gives back once none of them runs. `input` is the harness's standard input where
    /// the keeper still holds it, which the end closes first. The hard end ends again, in each
    /// round of its wait, what it finds, so that a process started meanwhile is ended too. Gives
    /// how the harness ended, where it is known, and an error that names the harness where the
    /// tree did not end within the bounds. An error of the polite wait goes on to the hard end.
    pub fn end(
        mut self,
        input: Option<Input>,
        clock: &dyn Clock,
        bounds: Bounds,
    ) -> io::Result<Option<ExitStatus>> {
        drop(input);
        let grace = Until::after(clock, bounds.grace);
        let all = Until {
            clock,
            at: grace.at.checked_add(bounds.hard).unwrap_or(Timestamp::MAX),
        };
        self.signal(Signal::Ask);
        let polite = self.wait(&grace, false);
        if !matches!(polite, Ok(true)) {
            self.signal(Signal::End);
            if !self.wait(&all, true)? {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "the tree of the harness {} still runs {} ms after its hard end",
                        self.child.id(),
                        bounds.hard.as_millis()
                    ),
                ));
            }
        }
        self.status()
    }
}

/// How often the tree is looked at for what was left behind in it, where a look is not sure.
const LOOKS_MOST: usize = 100;

/// Waits a moment before the next look.
fn pause_between_looks() {
    let (_open, pause) = std::sync::mpsc::channel::<()>();
    let _ = pause.recv_timeout(std::time::Duration::from_millis(10));
}

/// How many of the processes `running` have no parent, near or far, that is the process `harness`, by what
/// `system` says of them. One that ended meanwhile is none.
fn left_behind(harness: u32, running: &[u32], system: &mut dyn Processes) -> io::Result<usize> {
    let mut left = 0;
    for &id in running.iter().filter(|id| **id != harness) {
        left += usize::from(is_held(harness, id, system)? == Some(false));
    }
    Ok(left)
}

/// Whether the parents of the process `id` lead to the process `harness`, or `None` where it has ended.
fn is_held(harness: u32, id: u32, system: &mut dyn Processes) -> io::Result<Option<bool>> {
    let not_known = |of: u32| {
        io::Error::other(format!(
            "the system does not say what started the program {of}"
        ))
    };
    let (mut at, mut below) = (id, None);
    for _ in 0..CLIMB_MOST {
        let (made, parent) = match system.named(at) {
            Named::Runs { made, parent } => (made, parent),
            Named::Gone => return Ok((at != id).then_some(false)),
            Named::Refused | Named::Unanswered => return Err(not_known(at)),
        };
        // Windows keeps the id of a parent that ended, and gives it to another process: one that was made
        // after its child did not start it.
        if made.zip(below).is_some_and(|(made, below)| made > below) {
            return Ok(Some(false));
        }
        if at == harness {
            return Ok(Some(true));
        }
        // Linux gives the keeper what lost its parent.
        if at == std::process::id() {
            return Ok(Some(false));
        }
        below = made.or(below);
        let Some(parent) = parent else {
            return Ok(Some(false));
        };
        at = parent;
    }
    Err(not_known(id))
}

/// Waits `millis` milliseconds, as a pause between two rounds of a wait.
#[cfg(not(target_os = "linux"))]
fn pause(millis: u32) {
    let (_open, pause) = std::sync::mpsc::channel::<()>();
    let _ = pause.recv_timeout(std::time::Duration::from_millis(u64::from(millis)));
}

#[cfg(windows)]
impl Tree {
    /// The ids of the processes of the tree that run, and whether no other can.
    fn running(&self) -> io::Result<(Vec<u32>, bool)> {
        Ok((self.holder.job.others()?, true))
    }

    /// Ends hard each process of the job but the keeper; asks nothing politely.
    fn signal(&self, signal: Signal) {
        if signal == Signal::End
            && let Ok(others) = self.holder.job.others()
        {
            for id in others {
                let _ = self.holder.job.terminate(id);
            }
        }
    }

    /// Whether the job holds the keeper alone by `until`. Where `hard`, each round ends again each
    /// process of the job.
    fn wait(&mut self, until: &Until<'_>, hard: bool) -> io::Result<bool> {
        loop {
            let others = self.holder.job.others()?;
            if others.is_empty() {
                return Ok(true);
            }
            if until.left() == 0 {
                return Ok(false);
            }
            if hard {
                self.signal(Signal::End);
            }
            let mut held = false;
            for id in others {
                if let Some(process) = self.holder.job.open(id, false)? {
                    held = true;
                    if !windows::ended_within(&process, until.round())? {
                        break;
                    }
                }
            }
            if !held {
                // The ids listed are ending, or not to be opened: the next round lists them again.
                pause(until.round().min(10));
            }
        }
    }

    /// How the harness ended.
    fn status(mut self) -> io::Result<Option<ExitStatus>> {
        self.child.wait().map(Some)
    }
}

#[cfg(target_os = "linux")]
impl Tree {
    /// The ids of the processes of the tree that run, and whether no other can.
    #[allow(clippy::unused_self, reason = "the same shape as on the other systems")]
    fn running(&self) -> io::Result<(Vec<u32>, bool)> {
        let mut running = Vec::new();
        for found in linux::descendants(std::process::id())? {
            if let Some(pidfd) = linux::held(&found)?
                && !linux::ended(&pidfd)?
            {
                running.push(found.id);
            }
        }
        Ok((running, true))
    }

    /// Sends the signal to the harness's group while the harness is not yet reaped, and to each
    /// process below the keeper that is still the walked one. What cannot be held is left to the
    /// wait, which gives it as an error.
    fn signal(&self, signal: Signal) {
        let number = match signal {
            Signal::Ask => libc::SIGTERM,
            Signal::End => libc::SIGKILL,
        };
        if self.reaped.is_none() {
            unix::signal_group(self.child.id(), number);
        }
        for found in linux::descendants(std::process::id()).unwrap_or_default() {
            if let Ok(Some(pidfd)) = linux::held(&found) {
                linux::send(&pidfd, number);
            }
        }
    }

    /// Whether the harness is reaped and no process below the keeper runs by `until`. Where
    /// `hard`, each round sends `SIGKILL` again to the harness's group and to each process that it
    /// finds. A process runs until its pidfd polls readable, which is when all its threads have
    /// ended, whatever its state in `/proc` says.
    fn wait(&mut self, until: &Until<'_>, hard: bool) -> io::Result<bool> {
        loop {
            self.reap_ended()?;
            let mut running = Vec::new();
            for found in linux::descendants(std::process::id())? {
                if let Some(pidfd) = linux::held(&found)?
                    && !linux::ended(&pidfd)?
                {
                    running.push(pidfd);
                }
            }
            if running.is_empty() && self.reaped.is_some() {
                return Ok(true);
            }
            if until.left() == 0 {
                return Ok(false);
            }
            if hard {
                if self.reaped.is_none() {
                    unix::signal_group(self.child.id(), libc::SIGKILL);
                }
                for pidfd in &running {
                    linux::send(pidfd, libc::SIGKILL);
                }
            }
            let harness = self.reaped.is_none().then_some(&self.pidfd);
            linux::poll(running.iter().chain(harness), until.round())?;
        }
    }

    /// Reaps each child of the keeper that has ended, and keeps how the harness ended.
    fn reap_ended(&mut self) -> io::Result<()> {
        use std::os::unix::process::ExitStatusExt as _;
        while let Some((id, raw)) = linux::reap_one()? {
            if id == self.child.id() {
                self.reaped = Some(ExitStatus::from_raw(raw));
            }
        }
        Ok(())
    }

    /// How the harness ended, which the keeper reaped.
    #[allow(
        clippy::unnecessary_wraps,
        reason = "the same shape as on the other systems"
    )]
    fn status(self) -> io::Result<Option<ExitStatus>> {
        Ok(self.reaped)
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
impl Tree {
    /// The ids of the processes of the tree that run, and whether the look is sure that no other does.
    fn running(&mut self) -> io::Result<(Vec<u32>, bool)> {
        let look = self.watch.look()?;
        let running = look.running().iter().map(|found| found.id).collect();
        Ok((running, look.sure))
    }

    /// Sends the signal to the harness's group and to each process of the tree outside it. What the
    /// look cannot give is left to the wait, which gives it as an error.
    fn signal(&mut self, signal: Signal) {
        let number = match signal {
            Signal::Ask => libc::SIGTERM,
            Signal::End => libc::SIGKILL,
        };
        let running = self.watch.look().map(|look| look.running());
        self.send(&running.unwrap_or_default(), number);
    }

    /// Sends `signal` to the harness's group, which the harness, not yet reaped, still names, and
    /// to each of `running` outside it.
    fn send(&self, running: &[Process], signal: libc::c_int) {
        let group = self.child.id();
        unix::signal_group(group, signal);
        for found in running.iter().filter(|found| found.group != group) {
            macos::send(found, signal);
        }
    }

    /// Whether no process of the tree runs by `until`, which a look says that found none and is
    /// sure of it; an error where no look by then was sure. Where `hard`, each round sends
    /// `SIGKILL` again to the harness's group and to each process that it finds. The harness is not
    /// reaped, so that its id still names the group.
    fn wait(&mut self, until: &Until<'_>, hard: bool) -> io::Result<bool> {
        loop {
            let look = self.watch.look()?;
            let over = look.over();
            if over == Some(true) || until.left() == 0 {
                return over.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!(
                            "whether a process of the tree of the harness {} still runs is not known: at each look some process of the system had just ended, which may have been one of the tree that started another",
                            self.child.id()
                        ),
                    )
                });
            }
            if hard {
                self.send(&look.running(), libc::SIGKILL);
            }
            // A look that is not sure is made again soon.
            let most = if over.is_none() { 1 } else { 10 };
            self.watch.wait(until.round().min(most));
        }
    }

    /// How the harness ended, which reaps it.
    fn status(mut self) -> io::Result<Option<ExitStatus>> {
        self.child.wait().map(Some)
    }
}

/// The calls of Linux and macOS alike.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "setsid and kill, the calls of the system that make a session and send a signal, which the standard library does not give"
)]
mod unix {
    /// Makes this process the leader of a session of its own. Where it leads a process group
    /// already, the system refuses, and it stays where it is.
    pub(super) fn lead_a_session() {
        // SAFETY: the call takes nothing and changes only the session of this process.
        let _ = unsafe { libc::setsid() };
    }

    /// Sends `signal` to every process of the group that `leader` leads, and lets it be where none
    /// is left. The caller holds the leader unreaped, so that its id is the group's.
    pub(super) fn signal_group(leader: u32, signal: libc::c_int) {
        if let Ok(group) = libc::pid_t::try_from(leader) {
            // SAFETY: the call takes numbers and sends a signal; it touches no memory.
            let _ = unsafe { libc::kill(-group, signal) };
        }
    }
}

/// The calls of Linux: the reaper of orphans, the processes below this one, and their pidfds.
#[cfg(target_os = "linux")]
#[allow(
    unsafe_code,
    reason = "prctl, waitpid, poll and the pidfd calls of Linux, which make this process the reaper of its orphans, reap a child and hold, signal and wait for a process by a pidfd, and which the standard library does not give"
)]
mod linux {
    use std::collections::BTreeMap;
    use std::io;
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};

    /// Makes this process the reaper of the orphans below it.
    pub(super) fn reap_orphans() -> io::Result<()> {
        let one: libc::c_ulong = 1;
        let zero: libc::c_ulong = 0;
        // SAFETY: the call takes numbers and changes only how the orphans below this process are
        // reaped; it touches no memory.
        let done = unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, one, zero, zero, zero) };
        if done == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// A process that a walk of `/proc` found.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Found {
        /// Its id.
        pub(super) id: u32,
        /// When it started, in ticks of the clock since the start of the system.
        pub(super) start: u64,
    }

    /// What `/proc/<id>/stat` says of a process: its parent and its start.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Stat {
        pub(super) parent: u32,
        pub(super) start: u64,
    }

    /// The stat of a process from the text of `/proc/<id>/stat`. Its name stands in brackets and
    /// may hold any character, so the fields are read after its last `)`: the parent, the second,
    /// and the start, the twentieth.
    pub(super) fn stat_in(text: &str) -> Option<Stat> {
        let (_, after) = text.rsplit_once(')')?;
        let fields: Vec<&str> = after.split_whitespace().collect();
        Some(Stat {
            parent: fields.get(1)?.parse().ok()?,
            start: fields.get(19)?.parse().ok()?,
        })
    }

    /// The stat of the process `id` now, or `None` where it ended and was reaped.
    fn stat_of(id: u32) -> Option<Stat> {
        stat_in(&std::fs::read_to_string(format!("/proc/{id}/stat")).ok()?)
    }

    /// Every process below `of`, by the parent of each that `/proc` gives, one that ended and
    /// waits to be reaped included: whether it ended is its pidfd's to say ([`ended`]), since its
    /// state shows it ended once its first thread has, while others may still run.
    pub(super) fn descendants(of: u32) -> io::Result<Vec<Found>> {
        let mut children: BTreeMap<u32, Vec<(u32, Stat)>> = BTreeMap::new();
        for entry in std::fs::read_dir("/proc")? {
            let Ok(entry) = entry else { continue };
            let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                continue;
            };
            if let Some(stat) = stat_of(id) {
                children.entry(stat.parent).or_default().push((id, stat));
            }
        }
        let mut found = Vec::new();
        let mut next = vec![of];
        while let Some(parent) = next.pop() {
            for &(child, stat) in children.get(&parent).map_or(&[][..], Vec::as_slice) {
                found.push(Found {
                    id: child,
                    start: stat.start,
                });
                next.push(child);
            }
        }
        Ok(found)
    }

    /// A pidfd of the process `id`, or the error of the system; `None` where no such process is
    /// left (`ESRCH`).
    fn pidfd_open(id: u32) -> io::Result<Option<OwnedFd>> {
        let id = libc::pid_t::try_from(id).map_err(io::Error::other)?;
        let zero: libc::c_uint = 0;
        // SAFETY: the call takes numbers and gives a new file descriptor or -1.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, id, zero) };
        if fd < 0 {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(libc::ESRCH) {
                Ok(None)
            } else {
                Err(error)
            };
        }
        let fd = i32::try_from(fd).map_err(io::Error::other)?;
        // SAFETY: the descriptor is new and nothing else owns it, so it is closed once.
        Ok(Some(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    /// A pidfd of the child `id`, which is not yet reaped, so that the id is its own.
    pub(super) fn pidfd_of(id: u32) -> io::Result<OwnedFd> {
        pidfd_open(id)?.ok_or_else(|| io::Error::other("the harness ended before it was held"))
    }

    /// A pidfd of the process that the walk found, where it is still that process: its start in
    /// `/proc`, read once the pidfd holds it, is the start that the walk read. `None` where it is
    /// gone or another process has its id; the error of the system where no pidfd could be taken,
    /// so that such a system fails the end, never takes a process for ended.
    pub(super) fn held(found: &Found) -> io::Result<Option<OwnedFd>> {
        let Some(pidfd) = pidfd_open(found.id)? else {
            return Ok(None);
        };
        Ok(stat_of(found.id)
            .filter(|now| now.start == found.start)
            .map(|_| pidfd))
    }

    /// Whether every thread of the process that `pidfd` holds has ended.
    pub(super) fn ended(pidfd: &OwnedFd) -> io::Result<bool> {
        let mut polled = [libc::pollfd {
            fd: pidfd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        }];
        // SAFETY: the call reads and writes the one entry of `polled`, which lives through it.
        let ready = unsafe { libc::poll(polled.as_mut_ptr(), 1, 0) };
        if ready < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(polled[0].revents != 0)
    }

    /// Sends `signal` to the process that `pidfd` holds.
    pub(super) fn send(pidfd: &OwnedFd, signal: libc::c_int) {
        let zero: libc::c_uint = 0;
        // SAFETY: the descriptor is open; the call takes no information of the signal and touches
        // no memory of this process.
        let _ = unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                pidfd.as_raw_fd(),
                signal,
                std::ptr::null::<libc::siginfo_t>(),
                zero,
            )
        };
    }

    /// Waits until one of the processes that the pidfds hold ends, or `millis` pass.
    pub(super) fn poll<'a>(
        pidfds: impl Iterator<Item = &'a OwnedFd>,
        millis: u32,
    ) -> io::Result<()> {
        let mut polled: Vec<libc::pollfd> = pidfds
            .map(|pidfd| libc::pollfd {
                fd: pidfd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        let count = libc::nfds_t::try_from(polled.len()).map_err(io::Error::other)?;
        let millis = libc::c_int::try_from(millis).unwrap_or(libc::c_int::MAX);
        // SAFETY: the call reads and writes the entries of `polled`, which live through it.
        let ready = unsafe { libc::poll(polled.as_mut_ptr(), count, millis) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
        Ok(())
    }

    /// Reaps one child of this process that has ended, and gives its id and its status, or `None`
    /// where none has ended or this process has no child.
    pub(super) fn reap_one() -> io::Result<Option<(u32, i32)>> {
        loop {
            let mut status: libc::c_int = 0;
            // SAFETY: the call writes the status into `status`, which lives through the call.
            let id = unsafe { libc::waitpid(-1, &raw mut status, libc::WNOHANG) };
            if id == 0 {
                return Ok(None);
            }
            if let Ok(id) = u32::try_from(id) {
                return Ok(Some((id, status)));
            }
            let error = io::Error::last_os_error();
            match error.raw_os_error() {
                Some(libc::ECHILD) => return Ok(None),
                Some(libc::EINTR) => {}
                _ => return Err(error),
            }
        }
    }
}

/// Which processes are of the tree, by what macOS says of each. It asks the system through
/// [`System`](kin::System) alone, which a test plays, so every system tests it.
#[cfg(any(test, all(unix, not(target_os = "linux"))))]
mod kin {
    use std::collections::{BTreeMap, BTreeSet};
    use std::io;

    /// How many new processes one look, or one waking of the watch, takes in at the most; the rest
    /// is the next look's. An end reads its clock and signals between two looks, so beside a tree
    /// that starts processes faster than they are looked at it does better with few in each.
    pub(super) const MOST: usize = 16;

    /// Fewer processes than start before macOS gives an id a second time. It gives the ids up to
    /// 99,998 in turn, then begins again at 100, and passes over each that a process, a group or a
    /// session still has, which leaves room for 16,000 processes at once.
    pub(super) const ROUND_OF_IDS: u64 = 50_000;

    /// A process as macOS says it.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Process {
        /// Its id, which another process may have once it is reaped.
        pub(super) id: u32,
        /// The number that the system gives to it alone, a greater one than to any before it.
        pub(super) unique: u64,
        /// The number of the process that started it, until it runs a program: from then on that of
        /// its parent at that time, which is process 1 where it was adopted, and a debugger while one
        /// is attached to it.
        pub(super) starter: u64,
        /// The count that the system gives it anew with each program that it runs, and to no other
        /// process.
        pub(super) version: i32,
        /// The version that the process that started it had then, which stays whatever comes after;
        /// 0 where the system does not say it, as before macOS 26.
        pub(super) first: i32,
        /// The group that it is in.
        pub(super) group: u32,
        /// The session that it is in; `None` where it ended or is ending, so that it starts no
        /// process any more.
        pub(super) session: Option<u32>,
        /// Whether it ended and waits to be reaped.
        pub(super) ended: bool,
    }

    /// What the watch asks of the system.
    pub(super) trait System {
        /// The ids of all processes at one moment.
        fn every(&mut self) -> io::Result<Vec<u32>>;
        /// The ids of the children of the process `id`, none where it has ended.
        fn children(&mut self, id: u32) -> Vec<u32>;
        /// The process `id` now but for its session, one that ended and waits to be reaped
        /// included; `None` where the system says nothing of it.
        fn process(&mut self, id: u32) -> Option<Process>;
        /// The number of the process `id` now.
        fn number(&mut self, id: u32) -> Option<u64>;
        /// The session of the process `id` now; `None` where it ended or is ending.
        fn session(&mut self, id: u32) -> Option<u32>;
        /// Asks to be told of the starts, the programs and the end of the process `id`; `false`
        /// where it has ended.
        fn tell(&mut self, id: u32) -> bool;
    }

    /// What the system told of the process `id`.
    #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
    pub(super) struct Line {
        pub(super) id: u32,
        /// It started another process.
        pub(super) started: bool,
        /// It runs another program.
        pub(super) changed: bool,
        /// It ended.
        pub(super) ended: bool,
    }

    /// What a look at every process found.
    #[derive(PartialEq, Eq, Debug)]
    pub(super) struct Look {
        /// The processes of the tree.
        pub(super) found: Vec<Process>,
        /// Whether nothing of the tree can have been passed over, and the system was asked to tell
        /// of all of it. The ids are listed at one moment and each process is read after it, so one
        /// that ended between the two may have started another that the list does not hold.
        pub(super) sure: bool,
    }

    impl Look {
        /// Every process of the tree that has not ended.
        pub(super) fn running(&self) -> Vec<Process> {
            let found = self.found.iter().filter(|found| !found.ended);
            found.copied().collect()
        }

        /// Whether the whole tree has ended; `None` where nothing of it was found running and the
        /// look is not sure that nothing is.
        pub(super) fn over(&self) -> Option<bool> {
            let runs = !self.running().is_empty();
            (runs || self.sure).then_some(!runs)
        }
    }

    /// A process of the tree, and whether the system was asked to tell of it.
    #[derive(Debug)]
    struct Known {
        process: Process,
        asked: bool,
    }

    /// The tree below the keeper, as the looks so far found it.
    #[derive(Debug)]
    pub(super) struct Kin {
        /// The keeper's number.
        keeper: u64,
        /// The keeper's session, and whether the keeper leads it: it is the tree's only then.
        session: (u32, bool),
        /// The id of the harness, which is the id of its group while the harness is not reaped.
        harness: u32,
        /// What was found, by its number: all that the last sure look found, and what was found
        /// since. A process that had ended before that look started none after it, and what it
        /// started before was in the list with it, so no older ones are kept.
        found: BTreeMap<u64, Known>,
        /// The versions that those had, each with the number of its process.
        versions: BTreeMap<i32, u64>,
        /// The number of each process that may have made a session, by its id, which is then the
        /// id of the session: each of those found, and one that ended while a process that the
        /// last sure look found is in its session.
        leaders: BTreeMap<u32, u64>,
        /// What had ended or was ending at the last look, of the tree or not: the id, and the
        /// number where the system said it.
        over: BTreeSet<(u32, Option<u64>)>,
        /// How many there were after the last look at every process.
        kept: usize,
    }

    impl Kin {
        /// The tree of the harness `harness` below the keeper of the number `keeper`, which is in
        /// `session` and leads it where `leads`.
        pub(super) fn new(keeper: u64, session: u32, leads: bool, harness: u32) -> Self {
            Self {
                keeper,
                session: (session, leads),
                harness,
                found: BTreeMap::new(),
                versions: BTreeMap::new(),
                leaders: BTreeMap::new(),
                over: BTreeSet::new(),
                kept: 0,
            }
        }

        /// The process of the tree that had the id `id` and that nothing said to have ended.
        pub(super) fn ran(&self, id: u32) -> Option<Process> {
            self.found
                .values()
                .map(|known| known.process)
                .find(|found| found.id == id && !found.ended)
        }

        /// Takes that the process of the tree that has the id `id` ended.
        fn ended(&mut self, id: u32) {
            for known in self.found.values_mut() {
                known.process.ended |= known.process.id == id;
            }
        }

        /// Whether more were found since the last look at every process than are worth keeping.
        pub(super) fn is_long(&self) -> bool {
            self.found.len() > 2 * self.kept + 256
        }

        /// Takes `process` for one of the tree.
        fn hold(&mut self, process: Process) {
            self.versions.insert(process.version, process.unique);
            self.leaders.insert(process.id, process.unique);
            self.found
                .entry(process.unique)
                .and_modify(|known| known.process = process)
                .or_insert(Known {
                    process,
                    asked: false,
                });
        }

        /// Whether a process of the tree started `process`. Neither a number nor a version is given
        /// a second time. A process has a greater number than the one that started it: where it has a
        /// lesser one, the one that is named is a debugger that attached to it, and did not start it.
        fn started(&self, process: &Process) -> bool {
            let starter = process.starter < process.unique;
            (starter && self.found.contains_key(&process.starter))
                || (process.first != 0 && self.versions.contains_key(&process.first))
        }

        /// Whether `process` is in a session that a process of the tree made. The id of a session is
        /// that of the process that made it, and the system gives the id to no other while the
        /// session has a process. So the session is still that one where `process` started before
        /// a round of the ids was given after the one that made it.
        fn made(&self, process: &Process) -> bool {
            process
                .session
                .and_then(|session| self.leaders.get(&session))
                .and_then(|leader| process.unique.checked_sub(*leader))
                .is_some_and(|after| after < ROUND_OF_IDS)
        }

        /// Takes some processes, and gives those that a process of the tree started and that were
        /// not found before.
        pub(super) fn join(&mut self, some: &[Process]) -> Vec<Process> {
            let mut new = Vec::new();
            for process in some {
                if self.started(process) && !self.found.contains_key(&process.unique) {
                    self.hold(*process);
                    new.push(*process);
                }
            }
            new
        }

        /// Takes what the system says of each process that it listed, and the ids that it listed
        /// and says nothing of, and gives the processes of the tree. A session is the tree's while a
        /// process of the tree is in it, and where a process of the tree made it
        /// ([`Self::made`]): once neither is known, its id may have been given to another.
        pub(super) fn look(&mut self, listed: &[Process], silent: &[u32]) -> Look {
            let (own, leads) = self.session;
            let mut over: BTreeSet<(u32, Option<u64>)> =
                silent.iter().map(|id| (*id, None)).collect();
            // The system says nothing of a process while it is ending: one of the tree runs until
            // its end was told.
            let mut rest: Vec<Process> = listed.to_vec();
            rest.extend(silent.iter().filter_map(|id| self.ran(*id)));
            rest.retain(|process| process.unique > self.keeper);
            for process in &rest {
                if process.session.is_none() {
                    over.insert((process.id, Some(process.unique)));
                }
                // The id of a process of the tree is another's now, so no session has it any more.
                if self
                    .leaders
                    .get(&process.id)
                    .is_some_and(|leader| process.unique > *leader)
                {
                    self.leaders.remove(&process.id);
                }
            }
            let mut sessions: BTreeSet<u32> = leads.then_some(own).into_iter().collect();
            let mut found = Vec::new();
            loop {
                let before = found.len();
                let mut others = Vec::new();
                for process in rest {
                    if self.found.contains_key(&process.unique)
                        || process.starter == self.keeper
                        || self.started(&process)
                        || process.group == self.harness
                        || process
                            .session
                            .is_some_and(|session| sessions.contains(&session))
                        || self.made(&process)
                    {
                        sessions.extend(process.session.filter(|session| *session != own));
                        self.hold(process);
                        found.push(process);
                    } else {
                        others.push(process);
                    }
                }
                rest = others;
                if found.len() == before {
                    break;
                }
            }
            // The id of a session of the tree may have been given anew since a process of the tree
            // was seen in it: what is in it is not taken for the tree's, and not for another's.
            let between = rest.iter().any(|process| {
                process
                    .session
                    .is_some_and(|session| self.leaders.contains_key(&session))
            });
            let sure = !between && over.is_subset(&self.over);
            self.over = over;
            self.keep(&found, sure);
            Look { found, sure }
        }

        /// Keeps what a look found, and where it was not sure what was known before it too.
        fn keep(&mut self, found: &[Process], sure: bool) {
            let there: BTreeSet<u64> = found.iter().map(|process| process.unique).collect();
            if sure {
                let sessions: BTreeSet<u32> =
                    found.iter().filter_map(|process| process.session).collect();
                self.found.retain(|unique, _| there.contains(unique));
                self.versions.retain(|_, unique| there.contains(unique));
                self.leaders
                    .retain(|id, unique| there.contains(unique) || sessions.contains(id));
            } else {
                for (unique, known) in &mut self.found {
                    known.process.ended |= !there.contains(unique);
                }
            }
            self.kept = self.found.len();
        }

        /// Looks at every process, and asks the system to tell of those of the tree that are new.
        pub(super) fn look_at_every(&mut self, system: &mut impl System) -> io::Result<Look> {
            let (mut listed, mut silent) = (Vec::new(), Vec::new());
            for id in system.every()? {
                match whole(system, id) {
                    Some(process) => listed.push(process),
                    None => silent.push(id),
                }
            }
            let mut look = self.look(&listed, &silent);
            let mut most = MOST;
            let new: Vec<Process> = self
                .found
                .values()
                .filter(|known| !known.asked && !known.process.ended)
                .map(|known| known.process)
                .take(MOST)
                .collect();
            for process in new {
                if self.ask(system, &process) {
                    self.follow(system, process.id, &mut most);
                }
            }
            look.sure &= !self
                .found
                .values()
                .any(|known| !known.asked && !known.process.ended);
            Ok(look)
        }

        /// Takes what the system told. Where a process of the tree started another and no child of
        /// it is new, that one ended already, or the one that started it did and process 1 adopted
        /// it. What was started may be known now by what is lost once it runs a program or starts
        /// the next, so every process is looked at at once.
        pub(super) fn take(&mut self, system: &mut impl System, lines: &[Line]) {
            let mut most = MOST;
            let mut looked = false;
            for line in lines {
                if (line.started || line.changed)
                    && let Some(now) = system.process(line.id)
                    && self.found.contains_key(&now.unique)
                {
                    self.versions.insert(now.version, now.unique);
                }
                // What was told before a look is in it.
                if line.started && !looked && !self.follow(system, line.id, &mut most) {
                    looked = self.look_at_every(system).is_ok();
                }
                if line.ended {
                    self.ended(line.id);
                }
            }
            if !looked && (most == 0 || self.is_long()) {
                // A look that fails is made again by the end, which gives the error.
                let _ = self.look_at_every(system);
            }
        }

        /// Finds the children of the process `id` of the tree and every process below them that is
        /// new, `most` at the most, and asks the system to tell of each. Gives whether one was new.
        /// A new process is first asked for and then looked at, so that no child of it is missed
        /// between the two.
        fn follow(&mut self, system: &mut impl System, id: u32, most: &mut usize) -> bool {
            let mut new = false;
            let mut next = vec![id];
            while let Some(id) = next.pop() {
                let children = system.children(id);
                let some: Vec<Process> = children
                    .into_iter()
                    .filter_map(|id| whole(system, id))
                    .collect();
                for found in self.join(&some) {
                    new = true;
                    if *most == 0 {
                        // It is known and not asked for, so the next look asks for it.
                        continue;
                    }
                    *most -= 1;
                    if self.ask(system, &found) {
                        next.push(found.id);
                    }
                }
            }
            new
        }

        /// Asks the system to tell of `found`; `false` where it ended.
        fn ask(&mut self, system: &mut impl System, found: &Process) -> bool {
            let asked = !found.ended && system.tell(found.id);
            if let Some(known) = self.found.get_mut(&found.unique) {
                known.asked = true;
                known.process.ended |= !asked;
            }
            asked
        }
    }

    /// The process `id` with its session. The system says the two in two calls, between which the
    /// id may be given to another process, whose session is no session of the first one: so the
    /// number is read again, and where it is another nothing is taken.
    fn whole(system: &mut impl System, id: u32) -> Option<Process> {
        let process = system.process(id)?;
        let session = system.session(id);
        (system.number(id) == Some(process.unique)).then_some(Process { session, ..process })
    }
}

/// The calls of macOS: the list of the processes, what the system says of each, and the queue on
/// which it tells of their starts and ends.
#[cfg(all(unix, not(target_os = "linux")))]
#[allow(
    unsafe_code,
    reason = "proc_listallpids, proc_listchildpids, proc_pidinfo, getsid, kqueue, kevent and kill, the calls of macOS that list the processes, say which one started each, tell of its starts and its end and send it a signal, which the standard library does not give"
)]
mod macos {
    use std::io;
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::thread::JoinHandle;

    use super::kin::{Kin, Line, Look, Process, System};

    /// The two askings of `proc_pidinfo` that the crate `libc` does not name, each of which the
    /// system answers for a process of any user: the numbers of a process
    /// (`PROC_PIDUNIQIDENTIFIERINFO`), and the short form of its plain information
    /// (`PROC_PIDT_SHORTBSDINFO`).
    const NUMBERS: libc::c_int = 17;
    const SHORT: libc::c_int = 13;

    /// What the system gives for [`NUMBERS`].
    #[repr(C)]
    struct Numbers {
        program: [u8; 16],
        unique: u64,
        starter: u64,
        version: i32,
        first: i32,
        reserved: [u64; 2],
    }

    /// What the system gives for [`SHORT`].
    #[repr(C)]
    struct Short {
        id: u32,
        parent: u32,
        group: u32,
        status: u32,
        name: [u8; 16],
        rest: [u32; 8],
    }

    /// How long the tree is to be still, in milliseconds, before the watch looks at every process
    /// once more, so that what has ended is let go long before its ids are given anew.
    const STILL: u32 = 1_000;

    /// Asks `proc_pidinfo` for `asked` of the process `id`, one that ended and waits to be reaped
    /// included. `T` is plain data of the system, of which all zeros is a value.
    unsafe fn information<T>(id: u32, asked: libc::c_int) -> Option<T> {
        let pid = libc::c_int::try_from(id).ok()?;
        let size = libc::c_int::try_from(size_of::<T>()).ok()?;
        // SAFETY: the caller gives a type of which all zeros is a value.
        let mut into: T = unsafe { std::mem::zeroed() };
        // SAFETY: the call writes at most `size` bytes into `into`, which lives through it. The
        // argument 1 asks for a process that ended too.
        let written = unsafe { libc::proc_pidinfo(pid, asked, 1, (&raw mut into).cast(), size) };
        (written == size).then_some(into)
    }

    /// The numbers of the process `id` now.
    fn numbers(id: u32) -> Option<Numbers> {
        // SAFETY: the type is plain data, of which all zeros is a value.
        unsafe { information(id, NUMBERS) }
    }

    /// What the system says of the process `id` now, but for its session.
    pub(super) fn process(id: u32) -> Option<Process> {
        let numbers = numbers(id)?;
        // SAFETY: the type is plain data, of which all zeros is a value.
        let short: Short = unsafe { information(id, SHORT) }?;
        Some(Process {
            id,
            unique: numbers.unique,
            starter: numbers.starter,
            version: numbers.version,
            first: numbers.first,
            group: short.group,
            session: None,
            ended: short.status == libc::SZOMB,
        })
    }

    /// The session of the process `id`, where the system says it.
    fn session(id: u32) -> Option<u32> {
        let id = libc::pid_t::try_from(id).ok()?;
        // SAFETY: the call takes a number and gives one, and touches no memory.
        u32::try_from(unsafe { libc::getsid(id) }).ok()
    }

    /// The ids that `list` gives, which writes at most the bytes that it is given and gives how
    /// many ids it wrote.
    fn ids(
        mut list: impl FnMut(*mut libc::c_void, libc::c_int) -> libc::c_int,
    ) -> io::Result<Vec<u32>> {
        let mut room = 1024_usize;
        loop {
            let mut ids = vec![0_u32; room];
            let bytes = libc::c_int::try_from(room * size_of::<u32>()).map_err(io::Error::other)?;
            let count = usize::try_from(list(ids.as_mut_ptr().cast(), bytes))
                .map_err(|_| io::Error::last_os_error())?;
            // A full list may lack some: it is asked for again with more room.
            if count < room {
                ids.truncate(count);
                return Ok(ids);
            }
            room *= 2;
        }
    }

    /// Sends `signal` to the process that a look found, where its id still names it: the system
    /// gives the same number for the id. Whether this user may end the process is the system's to
    /// say, which lets it end a program that it started and that runs as another user, as `top`.
    pub(super) fn send(found: &Process, signal: libc::c_int) {
        let Ok(id) = libc::pid_t::try_from(found.id) else {
            return;
        };
        if numbers(found.id).is_some_and(|now| now.unique == found.unique) {
            // SAFETY: the call takes numbers and sends a signal; it touches no memory.
            let _ = unsafe { libc::kill(id, signal) };
        }
    }

    /// The queue on which the system tells of the processes of a tree.
    #[derive(Debug)]
    struct Queue(OwnedFd);

    impl System for &Queue {
        fn every(&mut self) -> io::Result<Vec<u32>> {
            // SAFETY: the call writes at most `bytes` bytes to `into`, which has room for them.
            let ids = ids(|into, bytes| unsafe { libc::proc_listallpids(into, bytes) })?;
            if ids.is_empty() {
                // This process runs, so an empty list is a call that failed.
                return Err(io::Error::last_os_error());
            }
            Ok(ids)
        }

        fn children(&mut self, id: u32) -> Vec<u32> {
            let Ok(id) = libc::pid_t::try_from(id) else {
                return Vec::new();
            };
            // SAFETY: the call writes at most `bytes` bytes to `into`, which has room for them.
            ids(|into, bytes| unsafe { libc::proc_listchildpids(id, into, bytes) })
                .unwrap_or_default()
        }

        fn process(&mut self, id: u32) -> Option<Process> {
            process(id)
        }

        fn number(&mut self, id: u32) -> Option<u64> {
            numbers(id).map(|numbers| numbers.unique)
        }

        fn session(&mut self, id: u32) -> Option<u32> {
            session(id)
        }

        fn tell(&mut self, id: u32) -> bool {
            self.put(
                libc::EVFILT_PROC,
                id,
                libc::EV_ADD | libc::EV_CLEAR,
                libc::NOTE_FORK | libc::NOTE_EXEC | libc::NOTE_EXIT,
            )
            .is_ok()
        }
    }

    /// The watch of a tree: a thread that looks for the children of a process of the tree each time
    /// that one starts another, until the end begins, which looks itself from then on.
    #[derive(Debug)]
    pub(super) struct Watch {
        shared: Arc<Shared>,
        thread: Option<JoinHandle<()>>,
    }

    /// What the thread of a watch and the end look with.
    #[derive(Debug)]
    struct Shared {
        queue: Queue,
        kin: Mutex<Kin>,
        /// Whether the thread is to look no more.
        over: AtomicBool,
    }

    impl Shared {
        fn kin(&self) -> MutexGuard<'_, Kin> {
            self.kin.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    impl Watch {
        /// Watches the tree of `harness`, a child of this process that is not yet reaped.
        pub(super) fn over(harness: u32) -> io::Result<Self> {
            let me = std::process::id();
            let (Some(keeper), Some(led)) = (process(me), session(me)) else {
                return Err(io::Error::other(
                    "the system does not say which process started another",
                ));
            };
            let shared = Arc::new(Shared {
                queue: Queue::new()?,
                kin: Mutex::new(Kin::new(keeper.unique, led, led == me, harness)),
                over: AtomicBool::new(false),
            });
            shared.kin().look_at_every(&mut &shared.queue)?;
            let watched = Arc::clone(&shared);
            let thread = std::thread::Builder::new().spawn(move || run(&watched))?;
            Ok(Self {
                shared,
                thread: Some(thread),
            })
        }

        /// Looks at every process, for the end of the tree. The first look ends the thread, so that
        /// nothing but the end's own looks, each of which is bounded, comes between the end and its
        /// clock.
        pub(super) fn look(&mut self) -> io::Result<Look> {
            if let Some(thread) = self.thread.take() {
                self.let_go();
                let _ = thread.join();
            }
            self.shared.kin().look_at_every(&mut &self.shared.queue)
        }

        /// Takes what the system tells of the tree within `millis` milliseconds, and gives back as
        /// soon as it told something.
        pub(super) fn wait(&self, millis: u32) {
            match self.shared.queue.wake(Some(millis)) {
                Some(lines) => self.shared.kin().take(&mut &self.shared.queue, &lines),
                None => super::pause(millis),
            }
        }

        /// Asks the thread to end.
        fn let_go(&self) {
            self.shared.over.store(true, Ordering::Release);
            let _ = self
                .shared
                .queue
                .put(libc::EVFILT_USER, 0, 0, libc::NOTE_TRIGGER);
        }
    }

    impl Drop for Watch {
        /// Ends the thread.
        fn drop(&mut self) {
            self.let_go();
        }
    }

    /// Takes the lines of the queue until the watch is over. Once the tree was still for a while it
    /// looks at every process, until one such look is sure.
    fn run(shared: &Shared) {
        let mut still = None;
        while let Some(lines) = shared.queue.wake(still) {
            if shared.over.load(Ordering::Acquire) {
                return;
            }
            let mut kin = shared.kin();
            let sure = if lines.is_empty() {
                kin.look_at_every(&mut &shared.queue)
                    .is_ok_and(|look| look.sure)
            } else {
                kin.take(&mut &shared.queue, &lines);
                false
            };
            still = (!sure).then_some(STILL);
        }
    }

    impl Queue {
        /// A new queue, on which the end of the watch can be told.
        fn new() -> io::Result<Self> {
            // SAFETY: the call takes nothing and gives a new file descriptor or -1.
            let queue = unsafe { libc::kqueue() };
            if queue < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the descriptor is new and nothing else owns it, so it is closed once.
            let queue = Self(unsafe { OwnedFd::from_raw_fd(queue) });
            queue.put(libc::EVFILT_USER, 0, libc::EV_ADD | libc::EV_CLEAR, 0)?;
            Ok(queue)
        }

        /// Gives the queue one line: what it is to tell of, or that the watch is over.
        fn put(&self, filter: i16, id: u32, flags: u16, notes: u32) -> io::Result<()> {
            let line = libc::kevent {
                ident: usize::try_from(id).map_err(io::Error::other)?,
                filter,
                flags,
                fflags: notes,
                data: 0,
                udata: std::ptr::null_mut(),
            };
            // SAFETY: the call reads the one line, which lives through it, and writes none.
            let told = unsafe {
                libc::kevent(
                    self.0.as_raw_fd(),
                    &raw const line,
                    1,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null(),
                )
            };
            if told < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        }

        /// Waits until the system tells of the tree, or `millis` milliseconds passed, and gives
        /// what it told, 32 lines at the most; `None` where the queue gives nothing any more.
        fn wake(&self, millis: Option<u32>) -> Option<Vec<Line>> {
            // SAFETY: the lines are plain data, of which all zeros is a value.
            let mut lines: [libc::kevent; 32] = unsafe { std::mem::zeroed() };
            let millis = millis.map(|millis| libc::timespec {
                tv_sec: libc::time_t::from(millis / 1_000),
                tv_nsec: libc::c_long::from(millis % 1_000) * 1_000_000,
            });
            loop {
                // SAFETY: the call writes at most 32 lines into `lines` and reads the time where
                // there is one, and both live through it.
                let count = unsafe {
                    libc::kevent(
                        self.0.as_raw_fd(),
                        std::ptr::null(),
                        0,
                        lines.as_mut_ptr(),
                        32,
                        millis.as_ref().map_or(std::ptr::null(), std::ptr::from_ref),
                    )
                };
                if let Ok(count) = usize::try_from(count) {
                    let told = lines.iter().take(count);
                    return Some(
                        told.filter(|line| line.filter == libc::EVFILT_PROC)
                            .filter_map(|line| {
                                Some(Line {
                                    id: u32::try_from(line.ident).ok()?,
                                    started: line.fflags & libc::NOTE_FORK != 0,
                                    changed: line.fflags & libc::NOTE_EXEC != 0,
                                    ended: line.fflags & libc::NOTE_EXIT != 0,
                                })
                            })
                            .collect(),
                    );
                }
                if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                    return None;
                }
            }
        }
    }
}

/// The job object of the keeper.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make a job object, put a process in it, list its processes, ask whether a process is in it and end one, which the standard library does not give"
)]
mod windows {
    use std::io;
    use std::mem::ManuallyDrop;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_PROCESS_ID_LIST,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicProcessIdList,
        JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    /// The flags with which the harness starts: no window.
    pub(super) const FLAGS: u32 = CREATE_NO_WINDOW;

    /// A job object that ends its processes when its last handle closes, and lets none break
    /// away. Its handle is not one that a child inherits, and it is never closed while this
    /// process runs: closing it would end this process too.
    pub(super) struct Job(ManuallyDrop<OwnedHandle>);

    impl Job {
        /// A new job, which holds no process yet.
        pub(super) fn new() -> io::Result<Self> {
            // SAFETY: the call takes no attributes and no name, and gives a handle or null. A
            // handle made without attributes is not inherited by a child.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the handle is open and nothing else owns it.
            let job = unsafe { OwnedHandle::from_raw_handle(handle) };
            // SAFETY: the information is plain data, of which all zeros is a value.
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
                .unwrap_or(u32::MAX);
            // SAFETY: the handle is open, and the information is a place of its own of that size.
            let limited = unsafe {
                SetInformationJobObject(
                    job.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size,
                )
            } != 0;
            if !limited {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(ManuallyDrop::new(job)))
        }

        /// A new job with this process in it.
        pub(super) fn holding_this_process() -> io::Result<Self> {
            let job = Self::new()?;
            // SAFETY: both handles are open; the handle of this process needs no close.
            let took =
                unsafe { AssignProcessToJobObject(job.0.as_raw_handle(), GetCurrentProcess()) }
                    != 0;
            if took {
                Ok(job)
            } else {
                Err(io::Error::last_os_error())
            }
        }

        /// The ids of the processes of the job, this one left out.
        pub(super) fn others(&self) -> io::Result<Vec<u32>> {
            let first = core::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList)
                / size_of::<usize>();
            let mut room = 64_usize;
            loop {
                let mut words = vec![0_usize; first + room];
                let size = u32::try_from(words.len() * size_of::<usize>()).unwrap_or(u32::MAX);
                // SAFETY: the handle is open, and the call writes at most `size` bytes into
                // `words`, which is aligned for the list and lives through the call.
                let read = unsafe {
                    QueryInformationJobObject(
                        self.0.as_raw_handle(),
                        JobObjectBasicProcessIdList,
                        words.as_mut_ptr().cast(),
                        size,
                        std::ptr::null_mut(),
                    )
                } != 0;
                if !read {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() != i32::try_from(ERROR_MORE_DATA).ok() {
                        return Err(error);
                    }
                }
                let head = words.as_ptr().cast::<u32>();
                // SAFETY: the list begins with its two counts, which the call wrote, within
                // `words`.
                let (assigned, listed) = unsafe { (head.read(), head.add(1).read()) };
                let (assigned, listed) = (assigned as usize, listed as usize);
                if !read || listed < assigned {
                    room = assigned.max(room) + 16;
                    continue;
                }
                let me = std::process::id();
                return Ok(words
                    .get(first..first + listed)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|&id| u32::try_from(id).ok())
                    .filter(|&id| id != me)
                    .collect());
            }
        }

        /// The process `id`, opened with the right to wait for it and, where `end`, to end it,
        /// where it runs in this job. `None` where no such process could be opened, as where it
        /// ended, and where the process of that id is not in the job: Windows gave the id of a
        /// process of the job that ended to another. The handle holds the id while it is open.
        pub(super) fn open(&self, id: u32, end: bool) -> io::Result<Option<OwnedHandle>> {
            let access = PROCESS_SYNCHRONIZE
                | PROCESS_QUERY_LIMITED_INFORMATION
                | if end { PROCESS_TERMINATE } else { 0 };
            // SAFETY: the call takes numbers and gives a handle or null.
            let handle = unsafe { OpenProcess(access, 0, id) };
            if handle.is_null() {
                return Ok(None);
            }
            // SAFETY: the handle is open and nothing else owns it, so it is closed once.
            let process = unsafe { OwnedHandle::from_raw_handle(handle) };
            let mut inside = 0;
            // SAFETY: both handles are open, and the call writes into `inside`, which lives
            // through it.
            let asked = unsafe {
                IsProcessInJob(
                    process.as_raw_handle(),
                    self.0.as_raw_handle(),
                    &raw mut inside,
                )
            };
            if asked == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok((inside != 0).then_some(process))
        }

        /// Ends the process `id` where it runs in this job, without waiting for it. `false` where
        /// it does not ([`Self::open`]).
        pub(super) fn terminate(&self, id: u32) -> io::Result<bool> {
            let Some(process) = self.open(id, true)? else {
                return Ok(false);
            };
            // A process that ends already refuses the call, and is ended all the same.
            // SAFETY: the handle is open, with the right to end the process.
            let _ = unsafe { TerminateProcess(process.as_raw_handle(), 1) };
            Ok(true)
        }
    }

    /// Whether `process` has ended within `millis`.
    pub(super) fn ended_within(process: &OwnedHandle, millis: u32) -> io::Result<bool> {
        // SAFETY: the handle is open, with the right to wait for the process.
        let waited = unsafe { WaitForSingleObject(process.as_raw_handle(), millis) };
        if waited == WAIT_OBJECT_0 {
            Ok(true)
        } else if waited == WAIT_TIMEOUT {
            Ok(false)
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::linux::{Found, Stat, held, stat_in};

    #[test]
    fn the_stat_is_read_after_the_last_bracket_of_the_name() {
        let fields = |state: &str, parent: u32| {
            format!("{state} {parent} 41 41 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 98765 0 0")
        };
        let wanted = |parent| {
            Some(Stat {
                parent,
                start: 98765,
            })
        };
        assert_eq!(
            stat_in(&format!("41 (claude) {}", fields("S", 7))),
            wanted(7)
        );
        assert_eq!(
            stat_in(&format!("41 (a) b (c) {}", fields("Z", 9))),
            wanted(9)
        );
        assert_eq!(
            stat_in(&format!("41 (a b) {}", fields("R", 12))),
            wanted(12)
        );
        assert_eq!(stat_in("41 claude S 7"), None);
        assert_eq!(stat_in("41 (claude) S 7 41"), None);
    }

    /// An id is signalled only while it is the process that the walk found: one whose start differs
    /// is another process, which Linux gave the id of one that ended.
    #[test]
    fn an_id_is_held_only_while_it_is_the_walked_process() {
        let me = std::process::id();
        let text = std::fs::read_to_string(format!("/proc/{me}/stat")).expect("the stat");
        let start = stat_in(&text).expect("the stat is read").start;
        assert!(held(&Found { id: me, start }).expect("a pidfd").is_some());
        assert!(
            held(&Found {
                id: me,
                start: start + 1
            })
            .expect("a pidfd")
            .is_none()
        );
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use windows_sys::Win32::System::Threading::{
        CREATE_NEW_CONSOLE, CREATE_NO_WINDOW, DETACHED_PROCESS,
    };

    use super::windows::Job;

    /// The harness gets a console of its own without a window: not a new console, which opens a
    /// window, and not none at all, under which each console program that it starts would open
    /// one.
    #[test]
    fn the_harness_starts_with_a_console_and_no_window() {
        assert_eq!(super::windows::FLAGS & CREATE_NO_WINDOW, CREATE_NO_WINDOW);
        assert_eq!(
            super::windows::FLAGS & (CREATE_NEW_CONSOLE | DETACHED_PROCESS),
            0
        );
    }

    /// An id whose process is not in the job is let be: this process, which the job does not hold,
    /// runs on after the job was asked to end it.
    #[test]
    fn a_process_outside_the_job_is_never_ended() {
        let job = Job::new().expect("a job");
        assert!(
            !job.terminate(std::process::id()).expect("the ask"),
            "the job took this process for its own"
        );
        assert!(
            job.open(std::process::id(), false)
                .expect("the ask")
                .is_none()
        );
    }
}

#[cfg(test)]
mod bound_tests {
    use hive_core::clock::SimulatedClock;
    use hive_core::time::{Duration, Timestamp};

    use super::Until;

    /// A wait of the end gives up once its bound has passed on the clock that the end is given.
    #[test]
    fn a_wait_is_bounded_by_the_clock_of_the_end() {
        let clock =
            SimulatedClock::new(Timestamp::from_unix_millis(1_894_003_200_000).expect("a time"));
        let millis = |millis| Duration::from_millis(millis).expect("a duration");
        let until = Until::after(&clock, millis(5_000));
        assert_eq!(until.left(), 5_000);
        clock.advance(millis(3_000));
        assert_eq!(until.left(), 2_000);
        clock.advance(millis(3_000));
        assert_eq!(until.left(), 0);
    }
}

#[cfg(test)]
mod kin_tests {
    use std::io;

    use super::kin::{Kin, Line, Look, MOST, Process, ROUND_OF_IDS, System};

    /// The keeper's id, which is its session's, and its number.
    const KEEPER: (u32, u64) = (100, 1_000);

    /// The harness's id, which is its group's, and its number.
    const HARNESS: (u32, u64) = (101, 1_001);

    /// A process that `starter` started, in this group and this session, on a system that does not
    /// say the version of the one that started it.
    fn process(id: u32, unique: u64, starter: u64, group: u32, session: u32) -> Process {
        Process {
            id,
            unique,
            starter,
            version: version(unique),
            first: 0,
            group,
            session: Some(session),
            ended: false,
        }
    }

    /// The version of the process with this number: a greater one, since each program that runs
    /// takes one.
    fn version(unique: u64) -> i32 {
        i32::try_from(unique * 3).expect("a small number")
    }

    fn harness() -> Process {
        process(HARNESS.0, HARNESS.1, KEEPER.1, HARNESS.0, KEEPER.0)
    }

    /// A shell that the harness started and that made a session of its own.
    fn shell() -> Process {
        process(102, 1_002, HARNESS.1, 102, 102)
    }

    fn kin() -> Kin {
        Kin::new(KEEPER.1, KEEPER.0, true, HARNESS.0)
    }

    /// The numbers of these processes, in their order.
    fn numbers(some: &[Process]) -> Vec<u64> {
        let mut numbers: Vec<u64> = some.iter().map(|found| found.unique).collect();
        numbers.sort_unstable();
        numbers
    }

    /// The numbers of what a look finds, in their order.
    fn found(kin: &mut Kin, all: &[Process]) -> Vec<u64> {
        numbers(&kin.look(all, &[]).found)
    }

    /// A system that a test plays.
    #[derive(Default)]
    struct World {
        /// The processes that it lists and speaks of, each with the id of its parent now.
        there: Vec<(Process, u32)>,
        /// The ids that it lists and says nothing of.
        silent: Vec<u32>,
        /// The process that has its id from the moment that a session is asked for by that id.
        given: Option<Process>,
        /// The ids that it was asked to tell of.
        asked: Vec<u32>,
    }

    impl World {
        fn of(there: &[(Process, u32)]) -> Self {
            Self {
                there: there.to_vec(),
                ..Self::default()
            }
        }

        fn at(&self, id: u32) -> Option<Process> {
            let mut there = self.there.iter().map(|(process, _)| *process);
            there.find(|process| process.id == id)
        }
    }

    impl System for World {
        fn every(&mut self) -> io::Result<Vec<u32>> {
            let there = self.there.iter().map(|(process, _)| process.id);
            Ok(there.chain(self.silent.iter().copied()).collect())
        }

        fn children(&mut self, id: u32) -> Vec<u32> {
            let below = self.there.iter().filter(|(_, parent)| *parent == id);
            below.map(|(process, _)| process.id).collect()
        }

        fn process(&mut self, id: u32) -> Option<Process> {
            let process = self.at(id)?;
            Some(Process {
                session: None,
                ..process
            })
        }

        fn number(&mut self, id: u32) -> Option<u64> {
            self.at(id).map(|process| process.unique)
        }

        fn session(&mut self, id: u32) -> Option<u32> {
            if let Some(given) = self.given.take_if(|given| given.id == id) {
                self.there.retain(|(process, _)| process.id != id);
                self.there.push((given, 1));
            }
            self.at(id)?.session
        }

        fn tell(&mut self, id: u32) -> bool {
            self.asked.push(id);
            self.at(id).is_some_and(|process| !process.ended)
        }
    }

    /// What a look at every process of `world` finds, in the order of the numbers, and whether it
    /// is sure.
    fn look(kin: &mut Kin, world: &mut World) -> (Vec<u64>, bool) {
        let look = kin.look_at_every(world).expect("the list");
        (numbers(&look.found), look.sure)
    }

    fn started(id: u32) -> Line {
        Line {
            id,
            started: true,
            ..Line::default()
        }
    }

    #[test]
    fn a_process_in_a_session_of_its_own_is_found_by_the_one_that_started_it() {
        // Listed before the one that started it, so the look goes over the list again.
        let below = process(90, 1_003, 1_002, 90, 90);
        assert_eq!(
            found(&mut kin(), &[below, shell(), harness()]),
            [1_001, 1_002, 1_003]
        );
    }

    #[test]
    fn an_orphan_is_found_where_a_look_saw_the_one_that_started_it() {
        let orphan = process(103, 1_003, 1_002, 103, 103);
        let mut kin = kin();
        assert_eq!(found(&mut kin, &[harness(), shell()]), [1_001, 1_002]);
        // It is found by its own number in the look after, which knows nothing of the shell.
        for _ in 0..3 {
            assert_eq!(found(&mut kin, &[harness(), orphan]), [1_001, 1_003]);
        }
    }

    #[test]
    fn an_orphan_is_found_by_its_session_or_its_group_where_no_look_saw_the_one_that_started_it() {
        let in_its_session = process(103, 1_004, 1_003, 103, 102);
        let in_the_keepers = process(104, 1_006, 1_005, 104, KEEPER.0);
        let all = [harness(), shell(), in_its_session, in_the_keepers];
        assert_eq!(found(&mut kin(), &all), [1_001, 1_002, 1_004, 1_006]);
        // Where the keeper does not lead its session, others are in it that are not of the tree.
        let mut led_by_another = Kin::new(KEEPER.1, 7, false, HARNESS.0);
        let harness = process(HARNESS.0, HARNESS.1, KEEPER.1, HARNESS.0, 7);
        let grouped = process(105, 1_008, 1_007, HARNESS.0, 7);
        let other = process(106, 1_009, 3, 106, 7);
        assert_eq!(
            found(&mut led_by_another, &[harness, grouped, other]),
            [1_001, 1_008]
        );
    }

    /// Once an adopted process runs a program, the system says that process 1 started it, and
    /// since macOS 26 it still says the version of the one that did.
    #[test]
    fn an_adopted_process_that_ran_a_program_is_found_by_the_version_of_the_one_that_started_it() {
        let orphan = |first| Process {
            first,
            ..process(103, 1_005, 1, 103, 103)
        };
        let mut kin = kin();
        assert_eq!(found(&mut kin, &[harness(), shell()]), [1_001, 1_002]);
        // The shell runs another program, by which it has another version, and starts one then.
        let changed = Process {
            version: version(1_004),
            ..shell()
        };
        let mut world = World::of(&[(harness(), KEEPER.0), (changed, HARNESS.0)]);
        let line = Line {
            id: 102,
            changed: true,
            ..Line::default()
        };
        kin.take(&mut world, &[line]);
        let other = Process {
            id: 104,
            unique: 1_006,
            group: 104,
            session: Some(104),
            ..orphan(version(900))
        };
        let older = Process {
            id: 105,
            unique: 1_007,
            group: 105,
            session: Some(105),
            ..orphan(version(1_002))
        };
        let all = [harness(), orphan(version(1_004)), older, other];
        assert_eq!(found(&mut kin, &all), [1_001, 1_005, 1_007]);
        // An older system says 0 for every process.
        let mut kin = self::kin();
        found(&mut kin, &[harness(), shell()]);
        assert_eq!(found(&mut kin, &[harness(), orphan(0)]), [1_001]);
    }

    #[test]
    fn a_process_that_is_not_of_the_tree_is_never_found() {
        let older = process(50, 900, 1, 50, KEEPER.0);
        let keeper = process(KEEPER.0, KEEPER.1, 900, KEEPER.0, KEEPER.0);
        let other = process(200, 1_010, 900, 200, 200);
        let mut kin = kin();
        let all = [older, keeper, other, harness(), shell()];
        assert_eq!(found(&mut kin, &all), [1_001, 1_002]);
        // The id of the shell, which ended, is another process's now.
        let again = process(102, 1_011, 900, 102, 200);
        assert_eq!(found(&mut kin, &[harness(), again, other]), [1_001]);
    }

    /// A debugger of the tree becomes the parent of a program that it attaches to, so the system says
    /// that the debugger started it once it ran another program.
    #[test]
    fn a_program_that_is_older_than_the_debugger_that_took_it_is_not_of_the_tree() {
        let debugger = process(110, 1_050, HARNESS.1, 110, 110);
        let taken = process(200, 1_020, 1_050, 200, 200);
        let mut kin = kin();
        assert_eq!(
            found(&mut kin, &[harness(), debugger, taken]),
            [1_001, 1_050]
        );
        assert_eq!(kin.join(&[taken]), []);
    }

    /// The way of the watch: the children of a process that started one are looked at alone.
    #[test]
    fn a_child_of_a_process_of_the_tree_joins_it_and_no_other() {
        let orphan = process(103, 1_003, 1_002, 103, 103);
        let other = process(200, 1_010, 900, 200, 102);
        let mut kin = kin();
        assert!(
            kin.join(&[shell()]).is_empty(),
            "the harness was not found yet"
        );
        found(&mut kin, &[harness()]);
        assert_eq!(kin.join(&[shell(), other]), [shell()]);
        assert!(kin.join(&[shell()]).is_empty());
        // The shell ended, and what it started is found by its number in the next look.
        let line = Line {
            id: 102,
            ended: true,
            ..Line::default()
        };
        kin.take(&mut World::default(), &[line]);
        assert_eq!(kin.ran(102), None);
        assert_eq!(found(&mut kin, &[harness(), orphan]), [1_001, 1_003]);
    }

    /// A tool call that puts a program in the background: the shell has ended when the watch comes
    /// to look for its children, and the program, which process 1 has adopted, still says who
    /// started it until it runs a program itself.
    #[test]
    fn every_process_is_looked_at_at_once_where_the_one_that_started_another_has_ended() {
        let mut kin = kin();
        let mut world = World::of(&[(harness(), KEEPER.0), (shell(), HARNESS.0)]);
        assert_eq!(look(&mut kin, &mut world).0, [1_001, 1_002]);
        let forked = process(103, 1_003, 1_002, 103, 103);
        world.there = vec![(harness(), KEEPER.0), (forked, 1)];
        kin.take(&mut world, &[started(102)]);
        let runs = Process {
            starter: 1,
            ..forked
        };
        world.there = vec![(harness(), KEEPER.0), (runs, 1)];
        assert_eq!(
            look(&mut kin, &mut world).0,
            [1_001, 1_003],
            "the look came too late: look at kin::Kin::take in crates/hive/src/daemon/launched/tree.rs"
        );
    }

    /// A session starts thousands of processes: what has ended is let go by a look at every one.
    #[test]
    fn what_has_ended_is_let_go_by_a_look_at_every_process() {
        let mut kin = kin();
        found(&mut kin, &[harness()]);
        assert!(!kin.is_long());
        for at in 0..300 {
            kin.join(&[process(
                1_000 + at,
                2_000 + u64::from(at),
                HARNESS.1,
                101,
                100,
            )]);
        }
        assert!(kin.is_long());
        assert_eq!(found(&mut kin, &[harness()]), [1_001]);
        assert!(!kin.is_long());
    }

    /// The processes of a line end sooner than a look comes, each once it started the next, in the
    /// session that the first of them made: the end takes them for the tree's all the same.
    #[test]
    fn a_session_that_a_process_of_the_tree_made_is_the_trees_once_all_that_were_seen_in_it_ended()
    {
        let mut kin = kin();
        let mut world = World::of(&[(harness(), KEEPER.0), (shell(), HARNESS.0)]);
        assert_eq!(look(&mut kin, &mut world), (vec![1_001, 1_002], true));
        for (id, unique) in [(110, 1_010), (120, 1_020), (130, 1_002 + ROUND_OF_IDS - 1)] {
            world.there = vec![
                (harness(), KEEPER.0),
                (process(id, unique, unique - 1, 102, 102), 1),
            ];
            assert_eq!(look(&mut kin, &mut world), (vec![1_001, unique], true));
        }
        // Once a sure look finds nobody in it, the session is over, and its id is any other's.
        world.there = vec![(harness(), KEEPER.0)];
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], true));
        world.there.push((process(140, 1_040, 900, 102, 102), 1));
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], true));
    }

    /// Nothing is taken for the tree's by the id of a session that another process may have by now.
    /// Where that cannot be told, the look finds nothing and is not sure.
    #[test]
    fn the_id_of_a_session_names_it_no_longer_than_a_round_of_the_ids() {
        // The id is another process's.
        let mut kin = self::kin();
        assert_eq!(found(&mut kin, &[harness(), shell()]), [1_001, 1_002]);
        let other = process(102, 9_000, 900, 102, 102);
        let below = process(300, 9_001, 9_000, 300, 102);
        let look = kin.look(&[harness(), other, below], &[]);
        assert_eq!((numbers(&look.found), look.sure), (vec![1_001], true));
        // Another process may have had it.
        let mut kin = self::kin();
        assert_eq!(found(&mut kin, &[harness(), shell()]), [1_001, 1_002]);
        let far = 1_002 + ROUND_OF_IDS;
        let below = process(300, far, far - 1, 300, 102);
        for _ in 0..3 {
            let look = kin.look(&[harness(), below], &[]);
            assert_eq!((numbers(&look.found), look.sure), (vec![1_001], false));
        }
        // While a process of the tree is in the session, it is the tree's however old it is.
        let mut kin = self::kin();
        assert_eq!(
            found(&mut kin, &[harness(), shell(), below]),
            [1_001, 1_002, far]
        );
    }

    /// Between the two calls that say a process and its session, the process ends and a stranger
    /// gets its id: the stranger's session is not the tree's.
    #[test]
    fn a_session_is_taken_only_with_the_process_that_is_in_it() {
        let stranger = process(200, 8_000, 900, 200, 200);
        let mut kin = kin();
        let mut world = World::of(&[(harness(), KEEPER.0), (shell(), HARNESS.0), (stranger, 1)]);
        world.given = Some(process(102, 9_000, 8_000, 200, 200));
        assert_eq!(
            look(&mut kin, &mut world).0,
            [1_001],
            "a stranger was taken for one of the tree: look at kin::whole in crates/hive/src/daemon/launched/tree.rs"
        );
    }

    /// A process that ended and is not reaped still says what it started.
    #[test]
    fn what_an_ended_process_started_is_found() {
        let ended = Process {
            ended: true,
            session: None,
            ..shell()
        };
        let orphan = process(103, 1_003, 1_002, 103, 103);
        let mut kin = kin();
        let look = kin.look(&[harness(), ended, orphan], &[]);
        assert_eq!(numbers(&look.found), [1_001, 1_002, 1_003]);
        assert_eq!(numbers(&look.running()), [1_001, 1_003]);
        assert_eq!(kin.ran(102), None);
        assert_eq!(kin.ran(103), Some(orphan));
    }

    /// A line of processes that each end at once: whichever is listed has ended by the time that
    /// the system is asked for it, and may have started the next. No look at such a system is sure,
    /// and the first one after it is.
    #[test]
    fn no_look_is_sure_where_a_process_ended_since_it_was_listed() {
        let mut kin = kin();
        let mut world = World::of(&[(harness(), KEEPER.0)]);
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], true));
        for id in 300..340 {
            world.silent = vec![id];
            assert_eq!(look(&mut kin, &mut world), (vec![1_001], false));
        }
        world.silent = Vec::new();
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], true));
        // One that waits to be reaped started nothing since the look before.
        let ended = |process| Process {
            ended: true,
            session: None,
            ..process
        };
        world.there = vec![(ended(harness()), KEEPER.0)];
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], false));
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], true));
        // So does one of which nothing is known, and one that is ending for long.
        world
            .there
            .push((ended(process(400, 1_100, 1_099, 400, 400)), 1));
        world.silent = vec![401];
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], false));
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], true));
    }

    /// The end says that all have ended only on the word of a look that is sure of it.
    #[test]
    fn a_tree_is_over_only_where_a_sure_look_finds_nothing_that_runs() {
        let ended = Process {
            ended: true,
            ..harness()
        };
        let over = |found: &[Process], sure| {
            let found = found.to_vec();
            Look { found, sure }.over()
        };
        assert_eq!(over(&[ended], true), Some(true));
        assert_eq!(over(&[ended], false), None);
        assert_eq!(over(&[ended, shell()], true), Some(false));
        assert_eq!(over(&[ended, shell()], false), Some(false));
    }

    /// What was known before a look that is not sure stays known, so that what the look could not
    /// ask of is found by the next.
    #[test]
    fn a_look_that_is_not_sure_lets_nothing_go() {
        let mut kin = kin();
        let mut world = World::of(&[(harness(), KEEPER.0), (shell(), HARNESS.0)]);
        assert_eq!(look(&mut kin, &mut world), (vec![1_001, 1_002], true));
        world.there = vec![(harness(), KEEPER.0)];
        world.silent = vec![103];
        assert_eq!(look(&mut kin, &mut world), (vec![1_001], false));
        assert_eq!(kin.ran(102), None, "it was listed no more");
        world.silent = Vec::new();
        world.there.push((process(103, 1_003, 1_002, 103, 103), 1));
        assert_eq!(look(&mut kin, &mut world), (vec![1_001, 1_003], true));
    }

    /// A harness with more new children than one look takes in: the system is asked to tell of each
    /// of them all the same, and until it was no look is sure.
    #[test]
    fn what_one_look_leaves_is_taken_in_by_the_next() {
        let mut kin = kin();
        let mut world = World::of(&[(harness(), KEEPER.0)]);
        look(&mut kin, &mut world);
        let count = u32::try_from(2 * MOST + 10).expect("a small number");
        for at in 0..count {
            let child = process(2_000 + at, 2_000 + u64::from(at), HARNESS.1, 101, 100);
            world.there.push((child, HARNESS.0));
        }
        world.asked = Vec::new();
        kin.take(&mut world, &[started(HARNESS.0)]);
        while !look(&mut kin, &mut world).1 {
            assert!(world.asked.len() < 5 * MOST, "it is asked for without end");
        }
        world.asked.sort_unstable();
        let all: Vec<u32> = (2_000..2_000 + count).collect();
        assert_eq!(world.asked, all);
    }

    /// A system in which each process that is asked for has started another already.
    #[derive(Default)]
    struct Endless {
        asked: usize,
    }

    impl Endless {
        fn at(id: u32) -> Process {
            let unique = u64::from(id) + 900;
            process(id, unique, unique - 1, 101, 100)
        }
    }

    impl System for Endless {
        fn every(&mut self) -> io::Result<Vec<u32>> {
            Ok(vec![HARNESS.0])
        }

        fn children(&mut self, id: u32) -> Vec<u32> {
            self.asked += 1;
            assert!(
                self.asked < 10 * MOST,
                "one look never ends: look at kin::Kin::follow in crates/hive/src/daemon/launched/tree.rs"
            );
            vec![id + 1]
        }

        fn process(&mut self, id: u32) -> Option<Process> {
            Some(Self::at(id))
        }

        fn number(&mut self, id: u32) -> Option<u64> {
            Some(Self::at(id).unique)
        }

        fn session(&mut self, id: u32) -> Option<u32> {
            Self::at(id).session
        }

        fn tell(&mut self, _: u32) -> bool {
            true
        }
    }

    /// The end looks at its clock between two looks, so each of them ends, however fast the tree
    /// starts processes.
    #[test]
    fn a_look_ends_though_each_process_that_it_finds_has_started_another() {
        let mut kin = kin();
        let mut world = Endless::default();
        let look = kin.look_at_every(&mut world).expect("the list");
        assert!(!look.sure);
        kin.take(&mut world, &[started(HARNESS.0)]);
    }
}

#[cfg(all(test, unix, not(target_os = "linux")))]
mod macos_tests {
    use std::process::{Command, Stdio};

    use super::macos;

    /// An id is signalled only while it is the process that a look found: one with another number
    /// is another process, which macOS gave the id of one that ended.
    #[test]
    fn an_id_is_signalled_only_while_it_is_the_process_that_was_found() {
        let mut child = Command::new("/bin/sleep")
            .arg("60")
            .stdin(Stdio::null())
            .spawn()
            .expect("the process starts");
        let found = macos::process(child.id()).expect("the system says it");
        let other = super::Process {
            unique: found.unique + 1,
            ..found
        };
        macos::send(&other, libc::SIGKILL);
        // The signal that comes first is the one that ends it.
        macos::send(&found, libc::SIGTERM);
        let status = child.wait().expect("the process ends");
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&status),
            Some(libc::SIGTERM),
            "a process that no look found was signalled: look at macos::send in crates/hive/src/daemon/launched/tree.rs"
        );
    }

    /// Whether this macOS says the version of the first starter: since macOS 26, whose kernel is of
    /// the release 25.
    fn says_the_first_starter() -> bool {
        let said = Command::new("/usr/bin/uname")
            .arg("-r")
            .output()
            .expect("the system says its release");
        let release = String::from_utf8_lossy(&said.stdout);
        let major = release.split('.').next().and_then(|it| it.parse().ok());
        major.is_some_and(|major: u32| major >= 25)
    }

    /// The numbers by which a child is known: that of this process, and since macOS 26 its version,
    /// for which an older system gives 0.
    #[test]
    fn the_system_says_which_process_started_a_child() {
        let mut child = Command::new("/bin/sleep")
            .arg("60")
            .stdin(Stdio::null())
            .spawn()
            .expect("the process starts");
        let me = macos::process(std::process::id()).expect("the system says it");
        let found = macos::process(child.id()).expect("the system says it");
        let _ = child.kill();
        let _ = child.wait();
        let first = if says_the_first_starter() {
            me.version
        } else {
            0
        };
        assert_eq!((found.starter, found.first), (me.unique, first));
        assert!(found.unique > me.unique && me.version > 0);
    }

    /// Process 1 runs as another user, as a program that a tool call starts may (`top`).
    #[test]
    fn the_system_says_the_numbers_of_a_process_of_another_user() {
        let first = macos::process(1).expect("the system says it");
        assert_eq!((first.unique, first.group, first.ended), (1, 1, false));
    }
}

#[cfg(test)]
mod left_tests {
    use std::collections::HashMap;

    use super::{Named, Processes, left_behind};
    use crate::daemon::harness::{Around, Role};
    use crate::daemon::sources::Process;

    /// The processes of a system by their ids.
    struct Listed(HashMap<u32, Named>);

    impl Processes for Listed {
        fn named(&mut self, id: u32) -> Named {
            self.0.get(&id).copied().unwrap_or(Named::Gone)
        }

        fn around(&mut self, _: Process) -> Around {
            unreachable!("the climb asks no environment")
        }

        fn role(&mut self, _: Process) -> Role {
            unreachable!("the climb asks no program")
        }
    }

    const fn runs(made: u64, parent: u32) -> Named {
        Named::Runs {
            made: Some(made),
            parent: Some(parent),
        }
    }

    /// The harness is 10. It holds a server through a shell, 11 and 12. What lost its parent is left: 21, below a
    /// shell that has ended, with 22 below it, 23, which the keeper took, and 24, whose parent's id was given to a
    /// process that is younger than it, though that one is held.
    #[test]
    fn what_no_living_parent_holds_was_left_behind() {
        let keeper = std::process::id();
        let mut system = Listed(HashMap::from([
            (keeper, runs(1, 1)),
            (10, runs(5, keeper)),
            (11, runs(6, 10)),
            (12, runs(7, 11)),
            (21, runs(8, 20)),
            (22, runs(9, 21)),
            (23, runs(8, keeper)),
            (30, runs(20, 10)),
            (24, runs(8, 30)),
            (40, Named::Refused),
            (41, runs(8, 40)),
            (42, Named::Unanswered),
            (50, runs(8, 51)),
            (51, runs(8, 50)),
        ]));
        let mut left = |running: &[u32]| left_behind(10, running, &mut system).ok();
        assert_eq!(left(&[]), Some(0));
        assert_eq!(left(&[10, 11, 12]), Some(0));
        for one in [21, 22, 23, 24] {
            assert_eq!(left(&[10, 11, one, 12]), Some(1), "{one}");
        }
        assert_eq!(left(&[10, 11, 21, 22, 23]), Some(3));
        // One that has ended since the look runs no more.
        assert_eq!(left(&[10, 60]), Some(0));
        // Where the system does not say it, nobody can tell, and a circle is no tree.
        for unknown in [40, 41, 42, 50] {
            assert_eq!(left(&[10, unknown]), None, "{unknown}");
        }
    }
}
