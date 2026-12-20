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
//! that names it, never a wait without end. No process outside the tree is signalled: an id is
//! checked to be the tree's while it is held, as each system says below.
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
//!   The end signals the group, `SIGTERM`, and once the harness has ended or the grace has passed
//!   `SIGKILL`, both while the harness is not yet reaped, so the id of the group is still the
//!   harness's; it waits for the harness alone. macOS has no reaper of orphans and the end walks no
//!   parents: a process that leaves the harness's group escapes the end, whether its parent still
//!   runs or not, which the runs on real nodes of block B25 measure.
//!
//! A keeper that is killed takes its tree with it on Windows alone. On Linux and macOS the tree
//! runs on, under the system's reaper; the keeper's part of the daemon ends such a tree at its next
//! start, from the ids and the starts of the tree that the keeper recorded (block B32, step 6).
//!
//! The calls of the system that the standard library does not give are the module's one use of
//! unsafe code, each allowed by name with its reason.

use std::io;
use std::process::{Child, ChildStdin, Command, ExitStatus};

use hive_core::clock::Clock;
use hive_core::time::{Duration, Timestamp};

/// How long an end waits: for the tree to end by itself once it was asked, and then for what was
/// ended hard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// How long the tree has to end once it was asked to, before it is ended hard.
    pub grace: Duration,
    /// How long what was ended hard has to end, after which the end gives an error.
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
    /// Starts `command`, the harness, as the first process of the tree: on Windows with no window,
    /// and on Linux and macOS as the leader of a process group of its own. On Linux it holds a
    /// pidfd of the harness from its start, by which the end waits until the harness is reaped; a
    /// system that gives none fails the start, and the harness is ended.
    pub fn start(self, mut command: Command) -> io::Result<Tree> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            command.creation_flags(windows::FLAGS);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            command.process_group(0);
        }
        #[cfg_attr(
            not(target_os = "linux"),
            allow(unused_mut, reason = "the harness is ended here on Linux alone")
        )]
        let mut child = command.spawn()?;
        #[cfg(target_os = "linux")]
        let pidfd = match linux::pidfd_of(child.id()) {
            Ok(pidfd) => pidfd,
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
            pidfd,
            #[cfg(all(unix, not(target_os = "linux")))]
            exited: None,
        })
    }
}

/// The processes of one session: the harness, and every process below it.
#[derive(Debug)]
pub struct Tree {
    /// The harness.
    child: Child,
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
    /// Told once the harness has ended, unreaped, on macOS.
    #[cfg(all(unix, not(target_os = "linux")))]
    exited: Option<std::sync::mpsc::Receiver<()>>,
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
    pub fn harness(&mut self) -> &mut Child {
        &mut self.child
    }

    /// Ends the harness and every process below it, politely and then hard as the module doc
    /// says, and gives back once none of them runs. `input` is the harness's standard input where
    /// the keeper still holds it, which the end closes first. The hard end ends again, in each
    /// round of its wait, what it finds, so that a process started meanwhile is ended too. Gives
    /// how the harness ended, where it is known, and an error that names the harness where the
    /// tree did not end within the bounds. An error of the polite wait goes on to the hard end.
    pub fn end(
        mut self,
        input: Option<ChildStdin>,
        clock: &dyn Clock,
        bounds: Bounds,
    ) -> io::Result<Option<ExitStatus>> {
        drop(input);
        self.signal(Signal::Ask);
        let polite = self.wait(&Until::after(clock, bounds.grace), false);
        if !matches!(polite, Ok(true)) {
            self.signal(Signal::End);
            if !self.wait(&Until::after(clock, bounds.hard), true)? {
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
        // On macOS the end waited for the harness alone: the rest of its group is ended now, while
        // the harness, not yet reaped, still names the group.
        #[cfg(all(unix, not(target_os = "linux")))]
        self.signal(Signal::End);
        self.status()
    }
}

/// Waits `millis` milliseconds, as a pause between two rounds of a wait.
#[cfg(windows)]
fn pause(millis: u32) {
    let (_open, pause) = std::sync::mpsc::channel::<()>();
    let _ = pause.recv_timeout(std::time::Duration::from_millis(u64::from(millis)));
}

#[cfg(windows)]
impl Tree {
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
    /// Sends the signal to the harness's group, which the harness, not yet reaped, still names.
    fn signal(&self, signal: Signal) {
        let number = match signal {
            Signal::Ask => libc::SIGTERM,
            Signal::End => libc::SIGKILL,
        };
        unix::signal_group(self.child.id(), number);
    }

    /// Whether the harness has ended by `until`. It is not reaped, so that its id still names the
    /// group. The group's kill is one call, so a hard end sends it once.
    fn wait(&mut self, until: &Until<'_>, _hard: bool) -> io::Result<bool> {
        let id = self.child.id();
        let exited = self
            .exited
            .get_or_insert_with(|| macos::told_when_ended(id));
        loop {
            let round = std::time::Duration::from_millis(u64::from(until.round()));
            if exited.recv_timeout(round).is_ok() {
                return Ok(true);
            }
            if until.left() == 0 {
                return Ok(false);
            }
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

/// The calls of macOS: the end of the harness, seen and not reaped.
#[cfg(all(unix, not(target_os = "linux")))]
#[allow(
    unsafe_code,
    reason = "waitid, the call of the system that waits for a child to end and leaves it unreaped, which the standard library does not give"
)]
mod macos {
    use std::sync::mpsc;

    /// A channel that is told once the child `id` has ended, by a thread that waits for its end
    /// and leaves it unreaped.
    pub(super) fn told_when_ended(id: u32) -> mpsc::Receiver<()> {
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || {
            let id: libc::id_t = id;
            loop {
                // SAFETY: the information is plain data, of which all zeros is a value.
                let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
                // SAFETY: the call writes into `info`, which lives through it.
                let waited = unsafe {
                    libc::waitid(
                        libc::P_PID,
                        id,
                        &raw mut info,
                        libc::WEXITED | libc::WNOWAIT,
                    )
                };
                if waited == 0
                    || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
                {
                    let _ = tell.send(());
                    return;
                }
            }
        });
        told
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
