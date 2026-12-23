//! The person's status line command, run as a child of Hive's, and ended with it.
//!
//! The harness ends a status line command that still runs when a new update comes. It ends Hive's
//! command, and the person's would run on without it, so the child is held by the process of the
//! command from its start, as the binary's own command holds it ([`Hold::FromTheStart`], and
//! [`end_with_this_process`]):
//!
//! - On Windows the child runs in a job object that ends every process in it once its last handle
//!   closes, which the end of the command's process does whatever ended it. The command puts its
//!   own process in the job before it starts the child, so the child is in the job from its start,
//!   and so is every process that the child starts. Where Windows does not take the command's
//!   process into the job, and under [`Hold::OnceMade`], the child is put in it once it is made: a
//!   process that the child started before that moment is not in the job, and an end of the
//!   command before it leaves the child running. Where the child does not start, as where its
//!   shell is not there, or is not in the job, the command lets the job go before it closes, since
//!   the close of a job that holds the command would end it, and the command posts its reading
//!   all the same.
//! - On macOS and Linux the child leads a process group of its own from its start, and the signals
//!   by which a process is asked to end (`SIGTERM`, `SIGHUP` and `SIGINT`) end that group before
//!   they end the command. Such a signal that comes while the child starts, before the command
//!   knows its group, waits until the child is made, and then ends its group and the command.
//!
//! A child that ended by itself leaves what it started in the background as it would without Hive:
//! the job lets its processes go, and the group is no longer ended with the command.

use std::io::{self, Read as _, Write as _};
use std::process::{Child, Stdio};
use std::thread::{self, JoinHandle};

use super::{Hold, Shell, WITHIN, command};

/// The person's command, running.
pub(super) struct Running {
    child: Child,
    /// The thread that hands the input to the child.
    writer: Option<JoinHandle<()>>,
    #[cfg(windows)]
    job: Option<windows::Job>,
}

impl Running {
    /// Starts `text` in `shell`, with `input` on its standard input and its standard error
    /// let through, held by this process (the module doc).
    pub(super) fn start(shell: &Shell, text: &str, input: &[u8], hold: Hold) -> io::Result<Self> {
        Self::start_with(shell, text, input, hold, |_| {})
    }

    /// Starts the child as [`Running::start`] does, and calls `between` once the child is made
    /// and before the command knows it: on macOS and Linux before it knows the group of the child,
    /// and on Windows before it puts a child that is not in the job from its start in it. A test
    /// ends the command there.
    pub(super) fn start_with(
        shell: &Shell,
        text: &str,
        input: &[u8],
        hold: Hold,
        between: impl FnOnce(&Child),
    ) -> io::Result<Self> {
        let mut command = command(shell, text);
        command
            .env(WITHIN, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            command.process_group(0);
        }
        #[cfg(windows)]
        let job = windows::Job::before_the_start(hold);
        #[cfg(not(windows))]
        let _ = hold;
        #[cfg(unix)]
        unix::starting();
        let spawned = command.spawn();
        if let Ok(child) = &spawned {
            between(child);
        }
        #[cfg(unix)]
        unix::started(spawned.as_ref().map_or(0, Child::id));
        #[cfg(windows)]
        let job = match (&spawned, job) {
            (Ok(child), Some(job)) => job.holding(child),
            (Err(_), Some(job)) => {
                job.let_go();
                None
            }
            (_, None) => None,
        };
        let mut child = spawned?;
        let stdin = child.stdin.take();
        let input = input.to_vec();
        let writer = thread::Builder::new()
            .name("status line input".to_owned())
            .spawn(move || {
                if let Some(mut stdin) = stdin {
                    let _ = stdin.write_all(&input);
                }
            })
            .ok();
        Ok(Self {
            child,
            writer,
            #[cfg(windows)]
            job,
        })
    }

    /// What the child printed on its standard output, once it ended.
    pub(super) fn output(mut self) -> Vec<u8> {
        let mut printed = Vec::new();
        if let Some(mut stdout) = self.child.stdout.take() {
            let _ = stdout.read_to_end(&mut printed);
        }
        let _ = self.child.wait();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        #[cfg(unix)]
        unix::ended_by_itself();
        #[cfg(windows)]
        if let Some(job) = self.job.take() {
            job.let_go();
        }
        printed
    }
}

/// Ends the person's command with this process where a signal asks this process to end: on macOS
/// and Linux (the module doc). The binary's own command calls it once, before it starts the child.
/// Where no child runs, the signal ends the process as it would without the handler.
pub(super) fn end_with_this_process() {
    #[cfg(unix)]
    unix::on_end();
}

/// The process group of the child, and the signals that end it.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the handler of a signal, and the calls of the system that send one, which the standard library does not give"
)]
mod unix {
    use std::sync::atomic::{AtomicI32, Ordering};

    /// The process group of the running child, 0 where none runs, or [`STARTING`].
    static GROUP: AtomicI32 = AtomicI32::new(0);

    /// The signal that came while the child started, which [`started`] carries out, or 0.
    static PENDING: AtomicI32 = AtomicI32::new(0);

    /// The mark of a child that starts and whose group the command does not know yet.
    const STARTING: i32 = -1;

    /// Marks a child that starts: a signal that asks this process to end waits for [`started`].
    pub(super) fn starting() {
        GROUP.store(STARTING, Ordering::SeqCst);
    }

    /// Follows the child `id`, the leader of its own process group, or none where `id` is 0, as
    /// a child that did not start; and carries out a signal that came while it started.
    pub(super) fn started(id: u32) {
        let group = i32::try_from(id).unwrap_or(0);
        GROUP.store(group, Ordering::SeqCst);
        let signal = PENDING.swap(0, Ordering::SeqCst);
        if signal != 0 {
            end(group, signal);
        }
    }

    /// Follows no child, once the child ended by itself.
    pub(super) fn ended_by_itself() {
        GROUP.store(0, Ordering::SeqCst);
    }

    /// The handler of the signals that ask a process to end: it ends the group of the child and
    /// then this process, or leaves both to [`started`] where the child starts. A handler that
    /// finds the child no longer starting once it left the signal carries it out itself, so the
    /// signal is carried out once at least whatever thread the handler runs on.
    extern "C" fn ended(signal: libc::c_int) {
        let mut group = GROUP.load(Ordering::SeqCst);
        if group == STARTING {
            PENDING.store(signal, Ordering::SeqCst);
            group = GROUP.load(Ordering::SeqCst);
            if group == STARTING {
                return;
            }
        }
        end(group, signal);
    }

    /// Ends the group `group` where it is one, and then this process by `signal`.
    fn end(group: i32, signal: libc::c_int) {
        if group > 0 {
            // SAFETY: `kill` is safe to call in the handler of a signal, and the group is the
            // child's own.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }
        // SAFETY: `signal` and `raise` are safe to call in the handler of a signal: the default
        // action of the signal ends the process.
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }

    /// Sets [`ended`] as the handler of the signals that ask a process to end.
    pub(super) fn on_end() {
        for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
            // SAFETY: the action is a place of its own, set whole before the call, and the handler
            // calls only what is safe in the handler of a signal.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = ended as extern "C" fn(libc::c_int) as libc::sighandler_t;
                libc::sigemptyset(&raw mut action.sa_mask);
                libc::sigaction(signal, &raw const action, std::ptr::null_mut());
            }
        }
    }
}

/// The job object of the child.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make a job object and put a process in it, which the standard library does not give"
)]
mod windows {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::process::Child;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    use windows_sys::core::BOOL;

    use super::Hold;

    /// A job object that ends its processes when its last handle closes.
    pub(super) struct Job(OwnedHandle);

    impl Job {
        /// The job of the child that this process starts next, or `None` where Windows made none.
        /// Held from the start, the job takes this process first, so that the child is in it from
        /// its start (the module doc).
        pub(super) fn before_the_start(hold: Hold) -> Option<Self> {
            let job = Self::new()?;
            if hold == Hold::FromTheStart {
                let _ = job.takes(
                    // SAFETY: the call gives the handle of this process, which needs no close.
                    unsafe { GetCurrentProcess() },
                );
            }
            Some(job)
        }

        /// A new job that ends its processes when its last handle closes, or `None` where Windows
        /// made none.
        fn new() -> Option<Self> {
            // SAFETY: the call takes no attributes and no name, and gives a handle or null.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return None;
            }
            // SAFETY: the handle is open and nothing else owns it, so it is closed once.
            let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
            job.limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE).then_some(job)
        }

        /// Sets the limits of the job to `flags` alone.
        fn limit(&self, flags: JOB_OBJECT_LIMIT) -> bool {
            // SAFETY: the information is plain data, of which all zeros is a value.
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = flags;
            let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
                .unwrap_or(u32::MAX);
            // SAFETY: the handle is open, and the information is a place of its own of that size.
            unsafe {
                SetInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size,
                ) != 0
            }
        }

        /// The job, where `child` is in it, which then ends the child when its last handle closes:
        /// from its start, or put in it now (the module doc). Where the child is not, the job is
        /// let go and none is given, as for a child that did not start.
        pub(super) fn holding(self, child: &Child) -> Option<Self> {
            if self.holds(child) {
                Some(self)
            } else {
                self.let_go();
                None
            }
        }

        /// Whether `child` is in the job: from its start, or put in it now.
        fn holds(&self, child: &Child) -> bool {
            let mut inside: BOOL = 0;
            // SAFETY: both handles are open, and the answer is a place of its own.
            let asked = unsafe {
                IsProcessInJob(
                    child.as_raw_handle(),
                    self.0.as_raw_handle(),
                    &raw mut inside,
                )
            };
            (asked != 0 && inside != 0) || self.takes(child.as_raw_handle())
        }

        /// Whether the job took the process of `process`, an open handle.
        fn takes(&self, process: HANDLE) -> bool {
            // SAFETY: both handles are open.
            unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) != 0 }
        }

        /// Closes the job, and lets what is in it go on: what the child left running, and this
        /// process, where the job took it before the start of a child that did not start.
        pub(super) fn let_go(self) {
            let _ = self.limit(0);
        }
    }
}
