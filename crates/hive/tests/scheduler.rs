//! The scheduler of a real daemon on real time (`docs/concepts/scheduler.md`): the program `hive`
//! started as a daemon in a home whose `jobs.toml` switches on the job `limits` at an interval of
//! seconds. Its short timers fire on the clock of the system, each once and in order. A daemon whose
//! process the system suspends past a due time fires that timer once when it is resumed, late by
//! the cause `away`, and goes on at its interval from there, with no firing for each time that it
//! missed.
//!
//! The test reads what the daemon wrote through its API, the events of the family `timer` as
//! `hive jobs` reads them, and folds them into the book of the timers. It reads no clock but the
//! deadline of the kit (`hive_testkit::runner::process::Deadline`): the bound of each wait, and the
//! time for which the process stands suspended, which is real time by its nature. Between two looks
//! it pauses on a channel that nothing sends on. The process is suspended as the system suspends
//! one: by the signal `SIGSTOP` on Linux and macOS, and on Windows by suspending each of its
//! threads. A guard resumes it on every way out of the test, a failure among them.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use hive::cli::client::Client;
use hive_api::contract::live::{EventItem, EventPage};
use hive_api::contract::query::Paging;
use hive_core::event::timer::{Fired, LateCause};
use hive_core::time::Timestamp;
use hive_orch::jobs::limits;
use hive_orch::jobs::settings::FILE;
use hive_orch::timers::book::Book;
use hive_orch::timers::record::JobName;
use hive_testkit::runner::play::HOME_VAR;
use hive_testkit::runner::process::{Deadline, Ended};
use hive_testkit::runner::server::{Daemon, Server as _};

/// The bound of each wait: the start and the stop of the daemon, an answer of its API, and the
/// firings that a test waits for.
const WAIT: Duration = Duration::from_secs(60);

/// The pause between two looks at the log.
const LOOK: Duration = Duration::from_millis(50);

/// The interval of the job in the test of the short timers, in seconds.
const SHORT: i64 = 1;

/// The interval of the job in the test of the suspended process, in seconds.
const EVERY: i64 = 2;

/// How long the process of the daemon stands suspended: past its next due time, which is at most
/// [`EVERY`] after the suspension began.
const HELD: Duration = Duration::from_secs(6);

/// A firing of the job, and the time of its event.
type Firing = (Timestamp, Fired);

/// A daemon of the binary whose `jobs.toml` switches on the job `limits` every `seconds`.
fn daemon(seconds: i64) -> Daemon {
    Daemon::start_with(WAIT, |home| {
        fs::write(
            home.join(FILE),
            format!("[limits]\non = true\nevery = \"{seconds}s\"\n"),
        )
        .unwrap_or_else(|why| panic!("{FILE} is written: {why}"));
        let mut command = Command::new(Path::new(env!("CARGO_BIN_EXE_hive")));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .unwrap_or_else(|why| panic!("the daemon does not start: {why}"))
}

/// Stops `daemon`, which ends by itself.
fn stop(mut daemon: Daemon) {
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert_eq!(
        stopped.ended,
        Ended::Exit(0),
        "the daemon ends by itself; its standard error:\n{}",
        stopped.errors
    );
}

/// A pause of `wait`: a wait on a channel that nothing sends on.
fn pause(wait: Duration) {
    let (_keep, never) = mpsc::channel::<()>();
    let _ = never.recv_timeout(wait);
}

/// The book of the timers that the log of the daemon in `home` holds, as `hive jobs` folds it: the
/// events of the family `timer`, which a test holds within one page.
fn book(home: &Path) -> Book {
    let client = Client::find(home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let target = format!("/v1/events?kind=timer&limit={}", Paging::MOST);
    let answered = client
        .ask("GET", &target, b"", WAIT)
        .unwrap_or_else(|why| panic!("the daemon answers {target}: {why}"));
    assert_eq!(
        answered.status,
        200,
        "{target}: {}",
        String::from_utf8_lossy(&answered.body)
    );
    let page: EventPage = serde_json::from_slice(&answered.body)
        .unwrap_or_else(|why| panic!("{target} gives a page of events: {why}"));
    assert_eq!(page.next, None, "the timers of a test fit within one page");
    let mut book = Book::new();
    for item in &page.items {
        if let EventItem::Read { event, .. } = item {
            book.take_text(event.as_str());
        }
    }
    book
}

/// The firings of the job `limits` that `book` holds, in the order of their due times, once each
/// timer has ended once at the most.
fn firings(book: &Book) -> Vec<Firing> {
    assert_eq!(book.twice(), 0, "no timer ends twice: {book:?}");
    let job: JobName = limits::NAME.parse().expect("the name of the job");
    let mut firings: Vec<Firing> = book
        .fired(&job)
        .into_iter()
        .map(|(at, fired)| (at, fired.clone()))
        .collect();
    firings.sort_by_key(|(_, fired)| fired.due);
    firings
}

/// Looks at the log of the daemon in `home` until its firings give what `ready` takes, and fails
/// where they do not within [`WAIT`].
fn until<T>(home: &Path, what: &str, mut ready: impl FnMut(&[Firing]) -> Option<T>) -> T {
    let deadline = Deadline::after(WAIT);
    loop {
        let last = deadline.passed();
        let firings = firings(&book(home));
        if let Some(value) = ready(&firings) {
            return value;
        }
        assert!(
            !last,
            "the daemon gave no {what} within {WAIT:?}; its firings: {firings:?}"
        );
        pause(LOOK.min(deadline.left()));
    }
}

/// The time from `earlier` to `later` in milliseconds.
fn millis(earlier: Timestamp, later: Timestamp) -> i64 {
    later.unix_millis() - earlier.unix_millis()
}

/// Each firing follows the one before it: it was due no sooner than `every` seconds after the one
/// before began, and its event came after that one's. So the job asked no time twice and caught up
/// no time that it missed.
fn each_after_the_last(firings: &[Firing], every: i64) {
    for pair in firings.windows(2) {
        let [(at, before), (then, next)] = pair else {
            unreachable!("a window of two")
        };
        assert!(
            millis(before.began, next.due) >= every * 1_000,
            "the next time follows the last firing by the interval: {pair:?}"
        );
        assert!(then > at, "the firings are written in order: {pair:?}");
    }
}

#[test]
fn the_short_timers_of_a_daemon_fire_on_the_clock_of_the_system_once_each_and_in_order() {
    let daemon = daemon(SHORT);
    let firings = until(daemon.home(), "three firings", |firings| {
        (firings.len() >= 3).then(|| firings.to_vec())
    });
    each_after_the_last(&firings, SHORT);
    for (at, fired) in &firings {
        assert!(fired.due <= fired.began && fired.began <= *at, "{fired:?}");
        // The daemon ran throughout: a firing that a busy machine made late was late while it
        // ran, never because it was down.
        assert_ne!(
            fired.late.map(|late| late.cause),
            Some(LateCause::Down),
            "{fired:?}"
        );
    }
    stop(daemon);
}

#[test]
fn a_timer_due_while_the_daemon_stood_suspended_fires_once_late_by_cause_away_when_it_resumes() {
    let daemon = daemon(EVERY);
    // A first firing sets the next timer, which comes due within the suspension.
    until(daemon.home(), "first firing", |firings| {
        (!firings.is_empty()).then_some(())
    });
    // A firing before the suspension may be late as well, where the machine held the daemon back,
    // so the one that the suspension held back is looked for after those.
    let before = firings(&book(daemon.home())).len();
    {
        let _suspended = Suspended::of(daemon.pid());
        let held = Deadline::after(HELD);
        while !held.passed() {
            pause(held.left());
        }
    }
    let (firings, late) = until(daemon.home(), "late firing and one after it", |firings| {
        let mut after = firings.iter().skip(before);
        let late = before + after.position(|(_, fired)| held_back(fired))?;
        (late + 1 < firings.len()).then(|| (firings.to_vec(), late))
    });
    let (_, fired) = &firings[late];
    assert_eq!(
        fired.late.map(|late| late.cause),
        Some(LateCause::Away),
        "{fired:?}"
    );
    // One firing for the suspension: the next was due the interval after it began.
    each_after_the_last(&firings, EVERY);
    stop(daemon);
}

/// Whether a firing was held back by the suspension: the timer due within it was late by what the
/// suspension held past the interval, less a second for a busy machine.
fn held_back(fired: &Fired) -> bool {
    let at_least = HELD.as_millis() - u128::from(EVERY.unsigned_abs() + 1) * 1_000;
    fired
        .late
        .is_some_and(|late| u128::from(late.by.as_millis()) >= at_least)
}

/// A process that the system holds suspended until the guard drops.
struct Suspended(system::Held);

impl Suspended {
    /// Suspends the process `pid`.
    fn of(pid: u32) -> Self {
        // The guard stands before the first thread is held, so a failure resumes what was held.
        let mut suspended = Self(system::Held::of(pid));
        suspended
            .0
            .stop()
            .unwrap_or_else(|why| panic!("the daemon is not suspended: {why}"));
        suspended
    }
}

impl Drop for Suspended {
    /// Resumes the process, and fails the test where the system did not, unless it fails already.
    fn drop(&mut self) {
        if let Err(why) = self.0.resume()
            && !std::thread::panicking()
        {
            panic!("the daemon is not resumed: {why}");
        }
    }
}

/// A process suspended and resumed by the signals `SIGSTOP` and `SIGCONT`.
#[cfg(unix)]
mod system {
    /// The process of this id.
    pub struct Held(u32);

    impl Held {
        /// The process `pid`, which runs.
        pub fn of(pid: u32) -> Self {
            Self(pid)
        }

        /// Suspends it.
        pub fn stop(&mut self) -> Result<(), String> {
            self.signal(libc::SIGSTOP)
        }

        /// Resumes it.
        pub fn resume(&mut self) -> Result<(), String> {
            self.signal(libc::SIGCONT)
        }

        fn signal(&self, signal: libc::c_int) -> Result<(), String> {
            let pid = libc::pid_t::try_from(self.0).map_err(|why| why.to_string())?;
            // SAFETY: `kill` takes two numbers and touches no memory of this process. The id names
            // the daemon that this test started, which its group has not reaped, so no other
            // process holds it.
            #[allow(unsafe_code)]
            let sent = unsafe { libc::kill(pid, signal) };
            if sent == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error().to_string())
            }
        }
    }
}

/// A process suspended and resumed by its threads. Windows has no call that suspends a process, so
/// the test takes its threads from a snapshot of the system's threads.
#[cfg(windows)]
mod system {
    use std::collections::BTreeMap;
    use std::io::Error;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::{
        OpenThread, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME,
    };

    use super::{Deadline, LOOK, WAIT, pause};

    /// The process of an id, and the threads of it that stand suspended, by their ids.
    pub struct Held {
        pid: u32,
        threads: BTreeMap<u32, OwnedHandle>,
    }

    impl Held {
        /// The process `pid`, which runs.
        pub fn of(pid: u32) -> Self {
            Self {
                pid,
                threads: BTreeMap::new(),
            }
        }

        /// Suspends each of its threads, snapshot after snapshot, until one names no thread that
        /// runs still: a thread may start another before it stands itself. A thread that could not
        /// be suspended is tried again while a snapshot names it, since one that has just ended
        /// may still be named.
        pub fn stop(&mut self) -> Result<(), String> {
            let deadline = Deadline::after(WAIT);
            loop {
                let last = deadline.passed();
                let mut more = false;
                let mut failed = None;
                for thread in threads_of(self.pid)? {
                    if self.threads.contains_key(&thread) {
                        continue;
                    }
                    match suspended(thread) {
                        Ok(handle) => {
                            more = true;
                            self.threads.insert(thread, handle);
                        }
                        Err(why) => failed = Some(format!("its thread {thread} runs on: {why}")),
                    }
                }
                match failed {
                    None if more => {}
                    None if self.threads.is_empty() => {
                        return Err(format!("the system names no thread of {}", self.pid));
                    }
                    None => return Ok(()),
                    Some(why) if last => return Err(why),
                    Some(_) => pause(LOOK),
                }
            }
        }

        /// Resumes each thread that it suspended, and says of one that the system did not resume.
        pub fn resume(&mut self) -> Result<(), String> {
            let mut resumed = Ok(());
            for (thread, handle) in std::mem::take(&mut self.threads) {
                // SAFETY: the handle is open, and it was opened with the right to resume.
                #[allow(unsafe_code)]
                let count = unsafe { ResumeThread(handle.as_raw_handle()) };
                if count == u32::MAX {
                    resumed = Err(format!(
                        "its thread {thread} stands still: {}",
                        Error::last_os_error()
                    ));
                }
            }
            resumed
        }
    }

    /// Suspends a thread, and gives the handle that resumes it.
    fn suspended(thread: u32) -> Result<OwnedHandle, Error> {
        // SAFETY: the call takes numbers alone, and the handle it gives is checked, then owned.
        #[allow(unsafe_code)]
        let handle = unsafe {
            let handle = OpenThread(THREAD_SUSPEND_RESUME, 0, thread);
            if handle.is_null() {
                return Err(Error::last_os_error());
            }
            OwnedHandle::from_raw_handle(handle)
        };
        // SAFETY: the handle is open, and it was opened with the right to suspend.
        #[allow(unsafe_code)]
        let count = unsafe { SuspendThread(handle.as_raw_handle()) };
        if count == u32::MAX {
            return Err(Error::last_os_error());
        }
        Ok(handle)
    }

    /// The ids of the threads of the process `pid` in a snapshot of the system's threads.
    fn threads_of(pid: u32) -> Result<Vec<u32>, String> {
        let mut threads = Vec::new();
        // SAFETY: the snapshot is checked, then owned until the last read of it. The entry is a
        // plain structure of numbers, whose size the snapshot reads from its first field.
        #[allow(unsafe_code)]
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return Err(format!(
                    "the system gives no snapshot of its threads: {}",
                    Error::last_os_error()
                ));
            }
            let snapshot = OwnedHandle::from_raw_handle(snapshot);
            let mut entry: THREADENTRY32 = core::mem::zeroed();
            entry.dwSize = u32::try_from(size_of::<THREADENTRY32>()).unwrap_or(u32::MAX);
            let mut more = Thread32First(snapshot.as_raw_handle(), &raw mut entry) != 0;
            while more {
                if entry.th32OwnerProcessID == pid {
                    threads.push(entry.th32ThreadID);
                }
                more = Thread32Next(snapshot.as_raw_handle(), &raw mut entry) != 0;
            }
        }
        Ok(threads)
    }
}
