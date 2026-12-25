//! The tree of a script's processes, held from before its program runs, so that its end leaves none
//! of it behind (the module doc of [`super`]).

use std::io;
use std::process::{Child, Command};

/// What ends the tree.
#[derive(Debug)]
pub(super) struct Tree {
    #[cfg(windows)]
    job: windows::Job,
    #[cfg(unix)]
    group: unix::Group,
}

impl Tree {
    /// Ends every process of the tree. On macOS and Linux the program is not reaped yet, and
    /// `known` says whether its id is still its own: where it may not be, nothing is ended by it.
    /// There a second call does nothing.
    pub(super) fn end(&self, known: bool) -> io::Result<()> {
        #[cfg(windows)]
        {
            // The job is held by its handle, which names nothing else.
            let _ = known;
            self.job.end()
        }
        #[cfg(unix)]
        {
            self.group.end(known)
        }
    }
}

/// Starts a program as the first of its tree.
#[cfg(unix)]
pub(super) fn start(command: &mut Command) -> io::Result<(Child, Tree)> {
    let child = unix::in_a_session(command).spawn()?;
    let group = unix::Group::of(&child);
    Ok((child, Tree { group }))
}

/// Starts a program as the first of its tree: it is made and does not run, is put in the job, and
/// then runs, so that what it starts is in the job from its start. It gets no window: a program of
/// the console that is started from a process without one opens a window of its own.
#[cfg(windows)]
pub(super) fn start(command: &mut Command) -> io::Result<(Child, Tree)> {
    use std::os::windows::process::CommandExt as _;
    let job = windows::Job::new()?;
    let mut child = command.creation_flags(windows::FLAGS).spawn()?;
    if let Err(error) = job.hold(&child).and_then(|()| windows::run(&child)) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok((child, Tree { job }))
}

/// Waits until the program ended. On macOS and Linux it is left unreaped, so that its id names its
/// group until the tree was ended.
#[cfg(unix)]
pub(super) fn wait_unreaped(child: &mut Child) -> io::Result<()> {
    unix::wait_unreaped(child)
}

/// Waits until the program ended.
#[cfg(windows)]
pub(super) fn wait_unreaped(child: &mut Child) -> io::Result<()> {
    child.wait().map(|_| ())
}

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "setsid, killpg and waitid, the calls of the system that make a session, that end a group of processes and that wait for a child and leave it unreaped, which the standard library does not give"
)]
mod unix {
    use std::io;
    use std::os::unix::process::CommandExt as _;
    use std::process::{Child, Command};
    use std::sync::atomic::{AtomicI32, Ordering};

    /// Has the program lead a session of its own, and with it a group of its own whose id is its id. A
    /// process that leads a session can go into no other group, so the program stays in the one that is
    /// ended. The session has no terminal, so nothing of the script asks at the one of the daemon.
    pub(super) fn in_a_session(command: &mut Command) -> &mut Command {
        let made = || {
            // SAFETY: the call takes nothing and gives a number. It is one that a process may make
            // between its start and its program.
            if unsafe { libc::setsid() } == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        };
        // SAFETY: the function makes one call of the system, takes no memory and holds no lock.
        unsafe { command.pre_exec(made) }
    }

    /// The group of processes that a program leads.
    #[derive(Debug)]
    pub(super) struct Group {
        /// The id of the program, which is that of its group, and 0 once it was used. After that
        /// the program may be reaped, and the number another's.
        id: AtomicI32,
    }

    impl Group {
        pub(super) fn of(child: &Child) -> Self {
            Self {
                id: AtomicI32::new(libc::pid_t::try_from(child.id()).unwrap_or(0)),
            }
        }

        /// The id, once. 0 and 1 name no group of a script.
        fn take(&self) -> Option<libc::pid_t> {
            Some(self.id.swap(0, Ordering::SeqCst)).filter(|id| *id > 1)
        }

        /// Ends every process of the group, once.
        pub(super) fn end(&self, known: bool) -> io::Result<()> {
            let Some(id) = self.take() else {
                return Ok(());
            };
            if !known {
                return Err(io::Error::other(
                    "the wait for the program failed, so its id may be another's",
                ));
            }
            // SAFETY: the call takes numbers alone. The program is not reaped before this group is
            // ended, so the id is still its own.
            if unsafe { libc::killpg(id, libc::SIGKILL) } == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if nobody_is_left(error.raw_os_error(), cfg!(target_os = "macos")) {
                Ok(())
            } else {
                Err(error)
            }
        }
    }

    /// Whether the answer to the signal says that only programs are left which ended. The program of the
    /// script is not reaped and cannot leave its group, so the group is there. Linux takes the signal for
    /// such a one, and macOS refuses it.
    fn nobody_is_left(error: Option<i32>, macos: bool) -> bool {
        macos && matches!(error, Some(libc::ESRCH | libc::EPERM))
    }

    pub(super) fn wait_unreaped(child: &Child) -> io::Result<()> {
        let id: libc::id_t = child.id();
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
            if waited == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The program may be reaped once its group was ended, and its number another's.
        #[test]
        fn a_group_is_ended_by_its_number_once() {
            let group = Group {
                id: AtomicI32::new(4_000_000),
            };
            assert_eq!(group.take(), Some(4_000_000));
            assert_eq!(group.take(), None);
            for none in [0, 1, -5] {
                let group = Group {
                    id: AtomicI32::new(none),
                };
                assert_eq!(group.take(), None, "{none}");
            }
            // Where the number may be another's already, nothing is sent and the end says so.
            let group = Group {
                id: AtomicI32::new(4_000_000),
            };
            assert!(group.end(false).is_err());
            assert!(group.end(true).is_ok(), "it is used up");
        }

        #[test]
        fn a_signal_that_the_system_refused_is_an_end_only_where_macos_says_so() {
            for (error, macos, ended) in [
                (libc::ESRCH, false, false),
                (libc::EPERM, false, false),
                (libc::ESRCH, true, true),
                (libc::EPERM, true, true),
                (libc::EINVAL, true, false),
            ] {
                assert_eq!(nobody_is_left(Some(error), macos), ended, "{error} {macos}");
            }
        }
    }
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make a job object, put a process in it, let its first thread run and end the job, which the standard library does not give"
)]
mod windows {
    use std::io;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::process::Child;

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };

    /// The flags with which a program is made: without a window, and not running yet.
    pub(super) const FLAGS: u32 = CREATE_NO_WINDOW | CREATE_SUSPENDED;

    /// A job object that lets no process break away and ends its processes when it closes.
    #[derive(Debug)]
    pub(super) struct Job(OwnedHandle);

    impl Job {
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
            };
            if limited == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(job))
        }

        /// Puts a process in the job.
        pub(super) fn hold(&self, child: &Child) -> io::Result<()> {
            // SAFETY: both handles are open.
            let held =
                unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) };
            if held == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// Ends every process of the job.
        pub(super) fn end(&self) -> io::Result<()> {
            // SAFETY: the handle is open.
            if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    /// Lets a process run that was made and does not run yet. It has its first thread, and may have
    /// one that a guard of the system put into it, which runs already: so each thread is let run
    /// until one is met that did not.
    pub(super) fn run(child: &Child) -> io::Result<()> {
        // SAFETY: the call takes numbers alone, and gives a handle or INVALID_HANDLE_VALUE.
        let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the handle is open and nothing else owns it.
        let threads = unsafe { OwnedHandle::from_raw_handle(handle) };
        // SAFETY: the entry is plain data, of which all zeros is a value.
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = u32::try_from(size_of::<THREADENTRY32>()).unwrap_or(0);
        // SAFETY: the handle is open, and the entry says its own size.
        let mut more = unsafe { Thread32First(threads.as_raw_handle(), &raw mut entry) };
        while more != 0 {
            if entry.th32OwnerProcessID == child.id()
                && matches!(resume(entry.th32ThreadID), Ok(true))
            {
                return Ok(());
            }
            // SAFETY: as above.
            more = unsafe { Thread32Next(threads.as_raw_handle(), &raw mut entry) };
        }
        Err(io::Error::other(
            "the program has no thread that waits to be let run",
        ))
    }

    /// Lets a thread run, and says whether it did not run before.
    fn resume(id: u32) -> io::Result<bool> {
        // SAFETY: the call takes numbers alone, and gives a handle or null.
        let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, id) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the handle is open and nothing else owns it.
        let thread = unsafe { OwnedHandle::from_raw_handle(handle) };
        // SAFETY: the handle is open, with the right to let the thread run.
        match unsafe { ResumeThread(thread.as_raw_handle()) } {
            u32::MAX => Err(io::Error::last_os_error()),
            before => Ok(before > 0),
        }
    }
}
