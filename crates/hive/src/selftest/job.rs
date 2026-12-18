//! Every process that the selftest starts ends with the selftest, also where it is killed.
//!
//! - **Windows:** before it starts its first child, the selftest puts its own process in a new job
//!   object that ends every process in it once its last handle closes
//!   (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`). A process is in the job of its parent from its start,
//!   so every child of the selftest is in the job, and every process that a child starts. The
//!   selftest holds the one handle of the job, which no child inherits: when the selftest ends, by
//!   itself or killed, Windows closes that handle and ends every process in the job. The job lets
//!   no process break away, so the daemon of the prefix, which asks to break away from the job of
//!   its parent, starts in the job (`daemon::background`) and ends with the selftest too.
//! - **macOS and Linux:** each child leads a process group of its own, which the selftest ends past
//!   the bound of the child ([`super::process`]). A selftest that was killed leaves its prefix
//!   with its marker, and the next selftest under the same root sweeps it and stops the daemon of
//!   that run ([`super::prefix::sweep`]).

/// What holds the processes of the selftest to its own end, for as long as it is kept: on Windows
/// the job object that holds this process, and nothing on macOS and Linux.
pub struct Held {
    /// The job, where Windows made one and took this process into it.
    #[cfg(windows)]
    job: Option<windows::Job>,
}

impl Held {
    /// Whether the processes that this process starts from now on end with it: on Windows where
    /// the job holds this process, and on macOS and Linux never by this means (the module doc).
    pub fn holds(&self) -> bool {
        #[cfg(windows)]
        {
            self.job.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

/// Puts this process in a job object that ends every process in it when this process ends, on
/// Windows, before the selftest starts a child. Where Windows makes no job or does not take this
/// process into it, the selftest runs on as before, and [`Held::holds`] says no.
pub fn hold_this_process() -> Held {
    #[cfg(windows)]
    {
        Held {
            job: windows::Job::holding_this_process(),
        }
    }
    #[cfg(not(windows))]
    {
        Held {}
    }
}

/// Keeps `held` until this process ends, and says whether it holds ([`Held::holds`]).
///
/// The handle of the job is never closed by the selftest: Windows closes it as the process ends,
/// once its exit code is set. Closing it before, as a drop at the end of `run` would, ends every
/// process in the job at once, the selftest itself included, with the code 0, so that a selftest
/// that failed would exit as one that passed.
pub fn keep(held: Held) -> bool {
    let holds = held.holds();
    // On macOS and Linux it holds nothing to keep.
    #[cfg(windows)]
    std::mem::forget(held);
    holds
}

/// The job object of the selftest.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make a job object and put a process in it, which the standard library does not give"
)]
mod windows {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// A job object that ends its processes when its last handle closes. Its handle is not one
    /// that a child inherits, so the selftest holds the only one.
    pub(super) struct Job(
        // Never read: it is held, and its drop closes the job.
        #[allow(
            dead_code,
            reason = "the handle is held for its drop, which closes the job"
        )]
        OwnedHandle,
    );

    impl Job {
        /// A new job that ends its processes when its last handle closes, with this process in
        /// it, or `None` where Windows made no such job or did not take this process.
        pub(super) fn holding_this_process() -> Option<Self> {
            // SAFETY: the call takes no attributes and no name, and gives a handle or null. A
            // handle made without attributes is not inherited by a child.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return None;
            }
            // SAFETY: the handle is open and nothing else owns it, so it is closed once.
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
                ) != 0
            };
            // SAFETY: both handles are open; the handle of this process needs no close.
            let took = limited
                && unsafe {
                    AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) != 0
                };
            took.then_some(Self(job))
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    use super::super::process::system_program;
    use super::super::process::tests::gone_within;
    use super::*;

    /// The variable that makes [`helper`] play the selftest.
    const ROLE: &str = "HIVE_SELFTEST_JOB_HELPER";

    /// The name of [`helper`] among the tests of the executable.
    const HELPER: &str = "selftest::job::tests::helper";

    /// What [`helper`] writes before the id of the process that it started.
    const SAYS: &str = "the wait runs as ";

    /// A program of the test below, which plays the selftest: it holds this process as the
    /// selftest does, starts a wait of five minutes on the loopback alone, says its id and waits
    /// for it. Without its variable it passes at once.
    #[test]
    #[ignore = "a helper program that the test of this module starts; it does nothing without its variable"]
    fn helper() {
        if std::env::var_os(ROLE).is_none() {
            return;
        }
        let held = hold_this_process();
        assert!(held.holds(), "the job holds the helper");
        let mut wait = Command::new(system_program("PING.EXE"))
            .args(["-n", "300", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the helper starts its wait");
        let mut output = std::io::stdout();
        writeln!(output, "{SAYS}{}", wait.id()).expect("the helper says the id of its wait");
        output.flush().expect("the helper says the id of its wait");
        let _ = wait.wait();
    }

    /// The variable that makes [`exit_helper`] run the command, with the root that it names.
    const EXIT_ROLE: &str = "HIVE_SELFTEST_EXIT_HELPER";

    /// A program of the test below, which runs `hive selftest` with a root that cannot be made, and
    /// exits with the code that `run` gives, as `main` does: 1 where it is 1, and 9 otherwise. A
    /// process that the job ended exits with neither. Without its variable it passes at once.
    #[test]
    #[ignore = "a helper program that the test of this module starts; it does nothing without its variable"]
    fn exit_helper() {
        let Some(root) = std::env::var_os(EXIT_ROLE) else {
            return;
        };
        let root = root.into_string().expect("the root of the test is UTF-8");
        let mut said = Vec::new();
        let mut errors = Vec::new();
        let code = super::super::run(&["--json", "--root", &root], &mut said, &mut errors);
        std::process::exit(if code == std::process::ExitCode::from(1) {
            1
        } else {
            9
        });
    }

    /// A selftest that is refused exits with 1: the job that holds it
    /// does not end it with the code 0 as `run` returns.
    #[test]
    fn a_refused_selftest_exits_with_1() {
        let home = hive_testkit::runner::home::Home::new("selftest-exit").expect("a folder");
        let file = home.folder().join("a-file");
        std::fs::write(&file, b"no folder").expect("the file");
        let status =
            Command::new(std::env::current_exe().expect("the path of the test executable"))
                .args(["selftest::job::tests::exit_helper", "--exact", "--ignored"])
                .env(EXIT_ROLE, file.join("root"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("the helper runs");
        assert_eq!(status.code(), Some(1), "{status:?}");
    }

    #[test]
    fn what_a_killed_selftest_started_ends_with_it() {
        let mut selftest =
            Command::new(std::env::current_exe().expect("the path of the test executable"))
                .args([HELPER, "--exact", "--ignored", "--nocapture"])
                .env(ROLE, "selftest")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("the helper starts");
        let output = selftest.stdout.take().expect("the output of the helper");
        let (says, said) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                if let Some(at) = line.find(SAYS) {
                    let _ = says.send(line[at + SAYS.len()..].trim().parse::<u32>());
                    break;
                }
            }
        });
        let wait = said.recv_timeout(Duration::from_secs(60));
        // The helper alone is killed, as a person or a runner kills the selftest: not its tree.
        selftest.kill().expect("the helper is killed");
        let _ = selftest.wait();
        let wait = wait
            .expect("the helper says the id of its wait")
            .expect("the id is a number");
        let ended = gone_within(wait, "PING.EXE", Duration::from_secs(60));
        if !ended {
            let _ = super::super::process::end(wait);
        }
        assert!(
            ended,
            "the wait ({wait}) that the killed selftest started runs on"
        );
    }
}
