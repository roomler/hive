//! The system's clock, the system's randomness, the timer of real time, and what the system says
//! of a process that runs. No other module of the binary reads the first two or sets the third:
//! everything else takes a [`Clock`] and an [`Entropy`], and the socket of the daemon bounds what
//! a client may hold with a [`Deadline`].
//!
//! # A process
//!
//! The system keeps the time at which it made each process ([`created`]). No code of this tree
//! reads it but its tests: the shim of the adapter of Claude Code (block B12) is to stamp the
//! input of a hook with the time at which the system made the shim's own process, since the
//! harness makes the process of a hook when it fires the point. [`created`] gives it in
//! milliseconds, cut once from what the system keeps:
//!
//! - macOS keeps the time of a process in microseconds of its clock.
//! - Windows keeps it in hundreds of nanoseconds of its clock as the clock stood at the last tick
//!   of its timer, so two processes made within one tick bear one time.
//! - Linux keeps it in ticks of its timer since the system started, a hundredth of a second on most
//!   systems, which [`created`] reads as the time at which the system started, the real-time clock
//!   less the clock since the start, both read in nanoseconds, plus the time of the tick: so two
//!   processes made within one tick bear one time, and one made at a later tick a later time. The
//!   two clocks are read one after the other: where the system sets the thread aside between the
//!   two readings, the time that the question gives is later by as long.
//!
//! So on each system a process made after another bears no earlier time, but where the clock of
//! the node was set back between the two, on Linux between the two questions, and on Linux where
//! the system set the thread aside within the question of the earlier process long enough to carry
//! its time past that of the later.
//!
//! A [`Process`] is the id of a process with its time of making, so that a later process that the
//! system gives the same id is not taken for it.
//!
//! What the system says of an id is one of four answers ([`Seen`]): a process of the id runs, made
//! at its time; none runs, as the system names no process of the id, or one that ended and is a
//! zombie or has an exit code; the system refused the question, as of a process of another user,
//! which this user may not ask about; or the question failed, and the system said neither, as a
//! read of `/proc` with too many files open. A failed question is no answer that the process is
//! gone. A refusal says that the process of the id is not one of this user's: where the system
//! answered of a process of the id before, the id names another process now (`watch.rs`).

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hive_core::clock::{Clock, Entropy, NoEntropy};
use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;

use super::stamp::SEED_BYTES;

/// The clock of the system, in whole milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    #[allow(
        clippy::disallowed_methods,
        reason = "the one reading of the system's clock, which every other module takes as a Clock"
    )]
    fn now(&self) -> Timestamp {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok())
            .unwrap_or(0);
        Timestamp::from_unix_millis(millis)
            .or_else(|_| Timestamp::from_unix_millis(0))
            .unwrap_or_else(|_| unreachable!("the first millisecond of Unix time is a time"))
    }
}

/// The randomness of the system.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemEntropy;

impl Entropy for SystemEntropy {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let mut bytes = [0; RANDOM_BYTES];
        getrandom::fill(&mut bytes).map_err(|_| NoEntropy)?;
        Ok(bytes)
    }
}

/// A deadline of real time, ready once its wait has passed: the one timer of the daemon. Its socket
/// sets one for the head and the body of a request, for a close in stages, for the grace of a stop,
/// for the tick that closes the runs whose sessions ended (the module doc of `listen.rs`), for the
/// tick that looks on the clock for the scheduler (`Hub::schedule_wait`), and for the next scan of
/// the files of the registry (`defined.rs`). It runs on the timer of the runtime of tokio.
pub struct Deadline(Pin<Box<tokio::time::Sleep>>);

impl Deadline {
    /// A deadline `wait` from now.
    #[allow(
        clippy::disallowed_methods,
        reason = "the one timer of real time, with which the socket of the daemon bounds what a client may hold"
    )]
    pub fn after(wait: Duration) -> Self {
        Self(Box::pin(tokio::time::sleep(wait)))
    }

    /// Whether the deadline has passed. Until it has, the waker of `cx` is woken when it does.
    pub fn passed(&mut self, cx: &mut Context<'_>) -> bool {
        self.0.as_mut().poll(cx).is_ready()
    }
}

impl Future for Deadline {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        self.0.as_mut().poll(cx)
    }
}

/// Waits `wait` of real time on the thread that calls it: the one wait of real time outside the
/// runtime. A start pauses between two reads of its `api.json` that the system did not let it read,
/// and between two folds of the log into the projections that failed (the module doc of
/// `listen.rs`, The start), and a command line between two looks at the daemon that it waits for
/// (`command.rs`), each a bounded count of pauses, so no code reads a clock to know how long it
/// waited.
#[allow(
    clippy::disallowed_methods,
    reason = "the one wait of real time outside the runtime, which the start and the command line count"
)]
pub fn pause(wait: Duration) {
    std::thread::sleep(wait);
}

/// The 32 random bytes of a token.
pub fn token_bytes() -> Result<[u8; 32], NoEntropy> {
    drawn()
}

/// The 32 random bytes of the proof key of `api.json`, which the daemon draws beside its token.
pub fn proof_bytes() -> Result<[u8; 32], NoEntropy> {
    drawn()
}

/// The 16 random bytes of the nonce of one request of the command line.
pub fn nonce_bytes() -> Result<[u8; 16], NoEntropy> {
    drawn()
}

/// The 16 random bytes of the seed of the stamp of one hook (`stamp.rs`). No code of this tree
/// calls it but its tests: the shim of the adapter of Claude Code (block B12) draws the seed of
/// each hook with it.
pub fn seed_bytes() -> Result<[u8; SEED_BYTES], NoEntropy> {
    drawn()
}

/// `N` bytes of the system's randomness.
fn drawn<const N: usize>() -> Result<[u8; N], NoEntropy> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| NoEntropy)?;
    Ok(bytes)
}

/// A process that runs, as the system names it: its id, and the time at which the system made it,
/// in the system's own unit, which tells it from a later process that the system gives the same id
/// (the module doc, A process).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Process {
    /// The id that the system gave it.
    pub id: u32,
    /// The time at which the system made it: in hundreds of nanoseconds on Windows, in
    /// microseconds on macOS, and in ticks of the system's timer since the system started on
    /// Linux.
    pub made: u64,
}

/// What the system says of the process of an id (the module doc, A process).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Seen {
    /// A process of the id runs.
    Runs(Process),
    /// No process of the id runs: the system names none, or one that ended, which is a zombie or
    /// has an exit code.
    Gone,
    /// The system refused the question: the process of the id is one that this user may not ask
    /// about, as one of another user. Windows refuses to open it, Linux to read its line in
    /// `/proc`, and macOS to say what it knows of it.
    Refused,
    /// The question failed, and the system said neither: on a system other than Windows, Linux and
    /// macOS, and where the system could not answer, as with too many files open.
    Unanswered,
}

/// What the system says of the process of the id `id` (the module doc, A process).
pub fn seen(id: u32) -> Seen {
    match system::made(id) {
        Made::At(made) => Seen::Runs(Process { id, made }),
        Made::Gone => Seen::Gone,
        Made::Refused => Seen::Refused,
        Made::Unanswered => Seen::Unanswered,
    }
}

/// The process of the id `id`, where one runs and the system says so: `None` where none runs, and
/// where the question failed (the module doc, A process).
pub fn process(id: u32) -> Option<Process> {
    match seen(id) {
        Seen::Runs(process) => Some(process),
        Seen::Gone | Seen::Refused | Seen::Unanswered => None,
    }
}

/// The time at which the system made the process of the id `id`, where it runs and the system says
/// it (the module doc, A process). No code of this tree calls it but its tests: the shim of the
/// adapter of Claude Code (block B12) stamps its input with it.
pub fn created(id: u32) -> Option<Timestamp> {
    let made = process(id)?.made;
    Timestamp::from_unix_millis(system::unix_millis(made)?).ok()
}

/// What a system's own question says of the process of an id: the time at which the system made
/// it, in the system's own unit, where it runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Made {
    At(u64),
    Gone,
    Refused,
    Unanswered,
}

/// What Windows says of a process.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that open a process by its id and read its times and its end, which the standard library does not give"
)]
mod system {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, GetLastError, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use super::Made;

    /// The hundreds of nanoseconds between the start of 1601, where Windows counts its times
    /// from, and the start of Unix time.
    const UNIX_START: u64 = 116_444_736_000_000_000;

    /// The time at which Windows made the process `id`, in hundreds of nanoseconds since 1601,
    /// where it runs.
    pub(super) fn made(id: u32) -> Made {
        // SAFETY: the call takes plain values and gives a handle or null.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
        if handle.is_null() {
            // SAFETY: the call reads the last error of this thread.
            return not_opened(unsafe { GetLastError() });
        }
        // SAFETY: the handle is open and nothing else owns it, so it is closed once.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut code = 0_u32;
        // SAFETY: the handle is open, and the code is a place of its own.
        if unsafe { GetExitCodeProcess(handle.as_raw_handle(), &raw mut code) } == 0 {
            return Made::Unanswered;
        }
        if code != STILL_ACTIVE.cast_unsigned() {
            return Made::Gone;
        }
        let none = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut made, mut ended, mut kernel, mut user) = (none, none, none, none);
        // SAFETY: the handle is open, and each time is a place of its own.
        let read = unsafe {
            GetProcessTimes(
                handle.as_raw_handle(),
                &raw mut made,
                &raw mut ended,
                &raw mut kernel,
                &raw mut user,
            )
        };
        if read == 0 {
            return Made::Unanswered;
        }
        Made::At((u64::from(made.dwHighDateTime) << 32) | u64::from(made.dwLowDateTime))
    }

    /// What the error `error` of a process that Windows did not open says of it: Windows names
    /// no process of the id, or refuses to open a process that the user may not open, as one of
    /// another user, and any other error is no answer.
    pub(super) fn not_opened(error: u32) -> Made {
        match error {
            ERROR_INVALID_PARAMETER => Made::Gone,
            ERROR_ACCESS_DENIED => Made::Refused,
            _ => Made::Unanswered,
        }
    }

    /// A time of Windows in milliseconds of Unix time.
    pub(super) fn unix_millis(made: u64) -> Option<i64> {
        i64::try_from(made.checked_sub(UNIX_START)? / 10_000).ok()
    }
}

/// What Linux says of a process: its line in `/proc`.
#[cfg(target_os = "linux")]
#[allow(
    unsafe_code,
    reason = "the calls of the system that read its real-time clock and its clock since it started in nanoseconds, and the length of its tick, which the standard library does not give"
)]
mod system {
    use super::Made;

    /// The tick at which Linux made the process `id`, counted since the system started (the 22nd
    /// field of `/proc/<id>/stat`), where it runs and has not ended.
    pub(super) fn made(id: u32) -> Made {
        let line = match std::fs::read_to_string(format!("/proc/{id}/stat")) {
            Ok(line) => line,
            Err(error) => return not_read(&error),
        };
        // The name of the program stands in brackets as the second field and may hold any
        // character, so the fields are counted after its last closing bracket, from the third.
        let Some(fields) = line.rfind(')').and_then(|at| line.get(at + 1..)) else {
            return Made::Unanswered;
        };
        let fields: Vec<&str> = fields.split_ascii_whitespace().collect();
        match fields.first() {
            None => Made::Unanswered,
            Some(&("Z" | "X" | "x")) => Made::Gone,
            Some(_) => fields
                .get(22 - 3)
                .and_then(|made| made.parse().ok())
                .map_or(Made::Unanswered, Made::At),
        }
    }

    /// What an error of the read of the line of a process says of it: Linux names no process of
    /// the id, or one that ended as the line was read; it refuses the read of the line of a
    /// process of another user, as where `/proc` hides the processes of others; and any other
    /// error, as too many files open, is no answer.
    pub(super) fn not_read(error: &std::io::Error) -> Made {
        if error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ESRCH)
        {
            Made::Gone
        } else if error.kind() == std::io::ErrorKind::PermissionDenied {
            Made::Refused
        } else {
            Made::Unanswered
        }
    }

    /// A tick of Linux since the system started in milliseconds of Unix time: the real-time clock
    /// less the clock since the start, plus the time of the tick, each in nanoseconds, the sum cut
    /// to milliseconds once (the module doc, A process).
    pub(super) fn unix_millis(made: u64) -> Option<i64> {
        // SAFETY: the call takes a plain value and reads a setting of the system.
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        let ticks = i128::from(ticks);
        if ticks <= 0 {
            return None;
        }
        let since = nanos(libc::CLOCK_BOOTTIME)?;
        let now = nanos(libc::CLOCK_REALTIME)?;
        let made = i128::from(made) * 1_000_000_000 / ticks;
        i64::try_from((now - since + made).div_euclid(1_000_000)).ok()
    }

    /// The clock `clock` of the system in nanoseconds: the time of Unix for the real-time clock,
    /// and the time since the system started for the clock of its start.
    fn nanos(clock: libc::clockid_t) -> Option<i128> {
        // SAFETY: zero is a time.
        let mut time: libc::timespec = unsafe { std::mem::zeroed() };
        // SAFETY: the time is a place of its own.
        if unsafe { libc::clock_gettime(clock, &raw mut time) } != 0 {
            return None;
        }
        Some(i128::from(time.tv_sec) * 1_000_000_000 + i128::from(time.tv_nsec))
    }
}

/// What macOS says of a process.
#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "the call of the system that reads what it knows of a process, which the standard library does not give"
)]
mod system {
    use core::ffi::c_int;

    use super::Made;

    /// The time at which macOS made the process `id`, in microseconds of Unix time, where it runs
    /// and has not ended.
    pub(super) fn made(id: u32) -> Made {
        let (Ok(size), Ok(pid)) = (
            c_int::try_from(size_of::<libc::proc_bsdinfo>()),
            c_int::try_from(id),
        ) else {
            return Made::Gone;
        };
        // SAFETY: zero is a value of every field of the record.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        // SAFETY: the record is a place of its own of the size given.
        let wrote = unsafe {
            libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size)
        };
        if wrote <= 0 {
            return not_read(std::io::Error::last_os_error().raw_os_error());
        }
        if wrote != size {
            return Made::Unanswered;
        }
        if info.pbi_status == libc::SZOMB {
            return Made::Gone;
        }
        info.pbi_start_tvsec
            .checked_mul(1_000_000)
            .and_then(|seconds| seconds.checked_add(info.pbi_start_tvusec))
            .map_or(Made::Unanswered, Made::At)
    }

    /// What the error `error` of a question that macOS did not answer says of the process: macOS
    /// names no process of the id, or refuses the question of a process of another user, and any
    /// other error is no answer.
    pub(super) fn not_read(error: Option<i32>) -> Made {
        match error {
            Some(libc::ESRCH) => Made::Gone,
            Some(libc::EPERM | libc::EACCES) => Made::Refused,
            _ => Made::Unanswered,
        }
    }

    /// A time of macOS in milliseconds of Unix time.
    pub(super) fn unix_millis(made: u64) -> Option<i64> {
        i64::try_from(made / 1000).ok()
    }
}

/// A system that says nothing of a process here.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod system {
    use super::Made;

    /// Nothing.
    pub(super) fn made(_id: u32) -> Made {
        Made::Unanswered
    }

    /// Nothing.
    pub(super) fn unix_millis(_made: u64) -> Option<i64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::draw;
    use hive_core::event::EventId;

    use super::*;

    /// Bytes as one number, the first byte the highest, so that two draws can be told to count
    /// on or not: the last sixteen bytes where there are more.
    fn number(bytes: &[u8]) -> u128 {
        let last = &bytes[bytes.len().saturating_sub(16)..];
        last.iter()
            .fold(0, |number, byte| (number << 8) | u128::from(*byte))
    }

    /// Whether the second number is the first counted on by one, either way.
    fn counted(first: u128, second: u128) -> bool {
        second == first.wrapping_add(1) || first == second.wrapping_add(1)
    }

    #[test]
    fn two_draws_of_the_system_differ_and_do_not_count() {
        let one = SystemEntropy.draw().expect("the system draws");
        let two = SystemEntropy.draw().expect("the system draws again");
        assert_ne!(one, two, "two draws of the system differ");
        assert!(
            !counted(number(&one), number(&two)),
            "a draw of the system is no counter: {one:?} then {two:?}"
        );
        let first = token_bytes().expect("the system draws a token");
        let second = token_bytes().expect("the system draws another token");
        assert_ne!(first, second, "two tokens differ");
        assert!(
            !counted(number(&first), number(&second)),
            "a token is no counter"
        );
        let key = proof_bytes().expect("the system draws a proof key");
        assert!(
            key != first && key != second,
            "a proof key is drawn apart from the token"
        );
        let one = nonce_bytes().expect("the system draws a nonce");
        let two = nonce_bytes().expect("the system draws another nonce");
        assert_ne!(one, two, "two nonces differ");
        assert!(
            !counted(number(&one), number(&two)),
            "a nonce is no counter"
        );
        let made = || {
            draw(&SystemClock, &SystemEntropy)
                .expect("the system draws")
                .id(EventId::new)
        };
        assert_ne!(made(), made(), "two ids that the system makes differ");
    }

    /// The most by which the time at which the system made a process comes before the clock read
    /// just before it was started: a tick of the system's timer, which Windows reads for the time
    /// of a process as Linux counts it, and the rounding of Linux's time to a millisecond.
    const TICK_MOST_MS: i64 = 20;

    /// A child that runs until its input ends: the system's `sort`, which reads its standard input
    /// to its end before it writes.
    fn waiting_child() -> std::process::Child {
        std::process::Command::new("sort")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the system's sort starts")
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_child_is_a_process_made_as_it_started_until_it_ends() {
        let before = SystemClock.now().unix_millis();
        let mut child = waiting_child();
        let id = child.id();
        let running = process(id).expect("the child runs");
        let made = created(id)
            .expect("the system says when it made the child")
            .unix_millis();
        let after = SystemClock.now().unix_millis();
        assert!(
            before - TICK_MOST_MS <= made && made <= after,
            "the child was made at {made}, between {before} and {after} by the clock"
        );
        assert_eq!(process(id), Some(running), "one process, read twice");
        drop(child.stdin.take());
        let ended = child.wait().expect("the child ends");
        assert!(ended.success(), "{ended:?}");
        assert_eq!(
            seen(id),
            Seen::Gone,
            "the system says that the child that ended is gone, and does not leave it unanswered"
        );
        assert_eq!(
            process(id),
            None,
            "the id of a child that ended names no process"
        );
        assert_eq!(created(id), None, "nor a time");
    }

    /// Processes made one after the other bear no decreasing times: on Linux the time of a process
    /// is read on two clocks and cut to milliseconds once, so two processes made within one tick of
    /// its timer, asked about at two times, bear one time, and not one millisecond apart in either
    /// order (the module doc, A process). Each batch starts three children one after the other and
    /// asks the time of each as it starts, so that the questions fall in other milliseconds.
    #[cfg(target_os = "linux")]
    #[test]
    fn processes_made_one_after_the_other_bear_no_decreasing_times() {
        const BATCHES: usize = 200;
        let mut decreasing = Vec::new();
        for _ in 0..BATCHES {
            let mut children = Vec::new();
            let mut times = Vec::new();
            for _ in 0..3 {
                let child = waiting_child();
                times.push(
                    created(child.id())
                        .expect("the system says when it made the child")
                        .unix_millis(),
                );
                children.push(child);
            }
            for mut child in children {
                drop(child.stdin.take());
                let ended = child.wait().expect("the child ends");
                assert!(ended.success(), "{ended:?}");
            }
            if times.windows(2).any(|pair| pair[0] > pair[1]) {
                decreasing.push(times);
            }
        }
        assert!(
            decreasing.is_empty(),
            "in {} of {BATCHES} batches a child started later bears an earlier time, as {:?}",
            decreasing.len(),
            decreasing.iter().take(5).collect::<Vec<_>>()
        );
    }

    /// An id that names no process is gone, as the system says it, and not a question that failed:
    /// the ids of processes on Windows are multiples of four, and Linux and macOS give none so
    /// large.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn an_id_that_names_no_process_is_gone() {
        assert_eq!(seen(u32::MAX - 2), Seen::Gone);
        assert_eq!(process(u32::MAX - 2), None);
    }

    /// Of the errors of a question of the system, only those that say that no process of the id
    /// runs say that it is gone, a refusal of access is a refusal, and every other is no answer
    /// (the module doc, A process).
    #[cfg(windows)]
    #[test]
    fn only_an_error_that_names_no_process_says_that_it_is_gone() {
        use windows_sys::Win32::Foundation::{
            ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY,
        };

        assert_eq!(system::not_opened(ERROR_INVALID_PARAMETER), Made::Gone);
        assert_eq!(system::not_opened(ERROR_ACCESS_DENIED), Made::Refused);
        assert_eq!(
            system::not_opened(ERROR_NOT_ENOUGH_MEMORY),
            Made::Unanswered
        );
    }

    /// Of the errors of a question of the system, only those that say that no process of the id
    /// runs say that it is gone, a refusal of access is a refusal, and every other is no answer
    /// (the module doc, A process).
    #[cfg(target_os = "linux")]
    #[test]
    fn only_an_error_that_names_no_process_says_that_it_is_gone() {
        let error = std::io::Error::from_raw_os_error;
        for gone in [libc::ENOENT, libc::ESRCH] {
            assert_eq!(system::not_read(&error(gone)), Made::Gone, "{gone}");
        }
        for refused in [libc::EACCES, libc::EPERM] {
            assert_eq!(
                system::not_read(&error(refused)),
                Made::Refused,
                "{refused}"
            );
        }
        for unanswered in [libc::EMFILE, libc::ENFILE, libc::ENOMEM] {
            assert_eq!(
                system::not_read(&error(unanswered)),
                Made::Unanswered,
                "{unanswered}"
            );
        }
    }

    /// Of the errors of a question of the system, only those that say that no process of the id
    /// runs say that it is gone, a refusal of access is a refusal, and every other is no answer
    /// (the module doc, A process).
    #[cfg(target_os = "macos")]
    #[test]
    fn only_an_error_that_names_no_process_says_that_it_is_gone() {
        assert_eq!(system::not_read(Some(libc::ESRCH)), Made::Gone);
        for refused in [Some(libc::EPERM), Some(libc::EACCES)] {
            assert_eq!(system::not_read(refused), Made::Refused);
        }
        for unanswered in [Some(libc::ENOMEM), None] {
            assert_eq!(system::not_read(unanswered), Made::Unanswered);
        }
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn this_process_was_made_before_now() {
        let now = SystemClock.now().unix_millis();
        let made = created(std::process::id())
            .expect("the system says when it made this process")
            .unix_millis();
        assert!(made <= now, "made at {made}, after the clock's {now}");
        assert!(process(std::process::id()).is_some(), "this process runs");
    }

    #[test]
    fn two_seeds_of_the_system_differ() {
        assert_ne!(
            seed_bytes().expect("the system draws a seed"),
            seed_bytes().expect("the system draws another seed")
        );
    }
}
