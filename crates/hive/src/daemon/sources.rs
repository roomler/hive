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
//!   two clocks are read one after the other, and where the system sets the thread aside between the
//!   two readings, the start comes out later by as long. So the clock since the start is read before
//!   and after the other one, some times over, and the readings that lie nearest to each other
//!   count: what is left of that fault is less than a microsecond.
//!
//! So on each system a process made after another bears no earlier time, but where the clock of
//! the node was set back between the two, on Linux between the two questions, and on Linux, by one
//! millisecond, where the start of the system lies within that fault of a whole millisecond.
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
//!
//! # The start of the system
//!
//! The system says how long ago it started, the time that it slept with it ([`up_for`]). So nothing
//! that was last heard of before then still runs. Windows counts on where a shutdown kept its
//! kernel for a faster start, and then says a longer time than the person would: what ended with
//! that shutdown is not told by it. A virtual machine that was paused does not count the pause, and says a
//! shorter time than has passed, so the start that this gives lies after the true one. The watch
//! keeps the earliest that it was told (`watch.rs`, `Watched::system_started`).
//!
//! # Its program and its environment
//!
//! Of a process of this user the daemon also asks which program it runs ([`program`]) and what one
//! variable of its environment says ([`variable`]), to tell whose a connection is (`harness.rs`,
//! `holder.rs`). A harness may replace its own file while it runs, so the name of a program is the one
//! that it was started by. Windows keeps the path of the file as the process started, and holds the
//! environment in the memory of the process, where its block of parameters points to it. Linux gives
//! the name of the process and the link to its file, and the environment with which it started
//! (`/proc/<id>/environ`). macOS gives the file (`proc_pidpath`), and the path by which the process
//! was started, its arguments and its environment in one block (`KERN_PROCARGS2`), of a program that
//! it protects without the environment.
//!
//! An environment may hold a secret. The daemon reads the whole of it, looks it through for the one
//! variable, and wipes what it read: nothing else of it is kept, logged or said. One that is longer
//! than 4 MiB does not read, so that no process makes the daemon read more. Neither does an empty
//! one: every process is started with an environment, and one that is empty is that of a process
//! whose program the system still puts in place, or one that the system does not give. Linux gives none but
//! the first of the two, or one that was started with nothing in it, so there it is said to be empty
//! ([`Variable::Empty`]). A process that
//! ended since it was named, whose id the system gave to another, is not asked for it: each answer
//! counts only where the process still runs after it, made at its time. Where it does not, the answer
//! is that it ended ([`Variable::Ended`]) and not that its environment does not read, as that of a
//! process with more rights.
//!
//! On Windows a program may go by more than the environment that Windows holds of it. The runtime of Git
//! Bash, of Cygwin and of MSYS2 hands the variables of a program to the next by itself where both are
//! its own, and leaves to Windows a few names alone, as `PATH` and `WINDIR`. So what lacks a variable that
//! every program is given by the way in which Windows starts it (`USERPROFILE`) says nothing of any
//! other ([`Variable::Bare`]): the program may hold the one that is asked for.
//!
//! A process with more rights than the daemon runs as the person all the same, as a terminal that
//! the person opened as an administrator, and the daemon has the least rights always. The system
//! says when it was made and which program it runs, and refuses its environment. [`shown`] says
//! that of a process: whether the system refuses it, and not whether a read failed.

use std::path::PathBuf;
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
pub struct Deadline(Timer);

/// What a deadline waits for.
enum Timer {
    /// The timer of the runtime.
    Real(Pin<Box<tokio::time::Sleep>>),
    /// The hand of a test.
    #[cfg(test)]
    Hand(Hand),
    /// What a test asks at each look at the deadline.
    #[cfg(test)]
    Once(Box<dyn FnMut() -> bool + Send>),
}

/// The hand of a test on its deadlines: no time ends them, and all of them end once the test says so.
#[cfg(test)]
#[derive(Clone, Default, Debug)]
pub struct Hand(std::sync::Arc<std::sync::Mutex<(bool, Vec<std::task::Waker>)>>);

#[cfg(test)]
impl Hand {
    /// A deadline that ends with the hand.
    pub fn deadline(&self) -> Deadline {
        Deadline(Timer::Hand(self.clone()))
    }

    /// Ends every deadline of the hand, those that wait and those that come.
    pub fn pass(&self) {
        let wakers = {
            let mut state = self.0.lock().expect("no test panics under it");
            state.0 = true;
            core::mem::take(&mut state.1)
        };
        for waker in wakers {
            waker.wake();
        }
    }

    /// Whether the hand passed. Until it has, the waker of `cx` is woken when it does.
    fn passed(&self, cx: &mut Context<'_>) -> bool {
        let mut state = self.0.lock().expect("no test panics under it");
        if !state.0 {
            state.1.push(cx.waker().clone());
        }
        state.0
    }
}

impl Deadline {
    /// A deadline `wait` from now.
    #[allow(
        clippy::disallowed_methods,
        reason = "the one timer of real time, with which the socket of the daemon bounds what a client may hold"
    )]
    pub fn after(wait: Duration) -> Self {
        Self(Timer::Real(Box::pin(tokio::time::sleep(wait))))
    }

    /// A deadline of a test that has passed at the first look at which `passed` says so. It wakes
    /// nobody, so it is for a wait that looks again by itself.
    #[cfg(test)]
    pub fn once(passed: impl FnMut() -> bool + Send + 'static) -> Self {
        Self(Timer::Once(Box::new(passed)))
    }

    /// Whether the deadline has passed. Until it has, the waker of `cx` is woken when it does.
    pub fn passed(&mut self, cx: &mut Context<'_>) -> bool {
        Pin::new(self).poll(cx).is_ready()
    }
}

impl Future for Deadline {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        match &mut self.0 {
            Timer::Real(sleep) => sleep.as_mut().poll(cx),
            #[cfg(test)]
            Timer::Hand(hand) => match hand.passed(cx) {
                true => Poll::Ready(()),
                false => Poll::Pending,
            },
            #[cfg(test)]
            Timer::Once(passed) => match passed() {
                true => Poll::Ready(()),
                false => Poll::Pending,
            },
        }
    }
}

/// Waits `wait` of real time on the thread that calls it: the one such wait outside the runtime, but
/// for the pause of the starter on Windows, which an event ends (`again.rs`). A start pauses between
/// two reads of its `api.json` that the system did not let it read, and between two folds of the log
/// into the projections that failed (the module doc of `listen.rs`, The start), and a command line
/// between two looks at the daemon that it waits for (`command.rs`), each a bounded count of pauses, so
/// no code reads a clock to know how long it waited.
#[allow(
    clippy::disallowed_methods,
    reason = "the one sleep outside the runtime, which the start and the command line count"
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

/// How long ago the system started, or `None` where it does not say (the module doc, The start of
/// the system).
pub fn up_for() -> Option<Duration> {
    system::up_for()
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
/// it (the module doc, A process). A start that finds its home held asks it of the process that
/// `daemon.json` names (`listen.rs`, The start).
pub fn created(id: u32) -> Option<Timestamp> {
    let made = process(id)?.made;
    Timestamp::from_unix_millis(system::unix_millis(made)?).ok()
}

/// The program that a process runs, as the system names it (the module doc, Its program and its
/// environment).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Program {
    /// The name that it was started by: on Linux the one that the process goes by, which is that name
    /// until the process sets another, and elsewhere the name of the file that was started, whatever
    /// it is called now.
    pub name: String,
    /// Its file, where the system says it: on Windows as it was called as the process started, and
    /// elsewhere as it is called now, with every link followed.
    pub file: Option<PathBuf>,
}

/// The program that `process` runs, or `None` where the process runs no more or the system does not
/// say it.
pub fn program(process: Process) -> Option<Program> {
    let program = system::program(process.id)?;
    runs(process).then_some(program)
}

/// What the environment of a process says of one variable.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Variable {
    /// It is set, to this value.
    Set(String),
    /// It is not set.
    Unset,
    /// It is not set in what Windows holds, which is not all that the program goes by, as of a program of
    /// Git Bash's own (the module doc, Its program and its environment).
    Bare,
    /// The process runs no more.
    Ended,
    /// The environment is empty, as that of a process whose program the system still puts in place (Linux).
    Empty,
    /// The environment does not read, and the system does not say that the process ended: it refuses
    /// it, or the question failed.
    Unread,
}

/// What the environment of `process` says of the variable `name`.
pub fn variable(process: Process, name: &str) -> Variable {
    let read = system::environment(process.id, |block| {
        (system::value_in(block, name), system::is_whole(block))
    });
    match (read, seen(process.id)) {
        (Ok((Some(value), _)), Seen::Runs(now)) if now == process => Variable::Set(value),
        (Ok((None, true)), Seen::Runs(now)) if now == process => Variable::Unset,
        (Ok((None, false)), Seen::Runs(now)) if now == process => Variable::Bare,
        (Err(NotRead::Empty), Seen::Runs(now)) if now == process => Variable::Empty,
        (Err(_), Seen::Runs(now)) if now == process => Variable::Unread,
        (_, Seen::Runs(_) | Seen::Gone) => Variable::Ended,
        (_, Seen::Refused | Seen::Unanswered) => Variable::Unread,
    }
}

/// Whether the system shows this user the environment of a process (the module doc, Its program and
/// its environment).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    /// It does.
    Open,
    /// It refuses it, as that of a process with more rights.
    Closed,
    /// It said neither: the read failed for another reason, or the process runs no more.
    Unsaid,
}

/// Whether the system shows this user the environment of `process`.
pub fn shown(process: Process) -> Shown {
    match system::environment(process.id, |_| ()) {
        Ok(()) if runs(process) => Shown::Open,
        Err(NotRead::Refused) if runs(process) => Shown::Closed,
        _ => Shown::Unsaid,
    }
}

/// Why an environment does not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NotRead {
    /// The system refuses it to this user.
    Refused,
    /// It is empty.
    #[cfg_attr(
        not(any(target_os = "linux", test)),
        expect(
            dead_code,
            reason = "Linux alone tells an empty one from one that it does not give"
        )
    )]
    Empty,
    /// No process of the id runs, the environment is too long, or the question failed.
    Failed,
}

/// The most bytes of an environment that is read. One that is longer does not read. macOS bounds what
/// it gives by itself.
#[cfg(any(windows, target_os = "linux"))]
const ENVIRONMENT_MOST: usize = 4 * 1024 * 1024;

/// What `from` gives up to its end, where that is one byte at the least and `most` at the most. The
/// place is made once at its full length, so no copy of what it held is left behind, and one that is
/// not given is wiped.
#[cfg(any(target_os = "linux", test))]
fn to_the_end(from: &mut impl std::io::Read, most: usize) -> Result<Vec<u8>, NotRead> {
    let mut block = vec![0_u8; most + 1];
    let mut length = 0;
    let read = loop {
        match block.get_mut(length..) {
            Some(room) if !room.is_empty() => match from.read(room) {
                Ok(0) if length > 0 => break Ok(()),
                Ok(0) => break Err(NotRead::Empty),
                Ok(more) => length += more,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => break Err(refused_or_failed(&error)),
            },
            _ => break Err(NotRead::Failed),
        }
    };
    if let Err(why) = read {
        wipe(&mut block);
        return Err(why);
    }
    block.truncate(length);
    Ok(block)
}

/// Why the error `error` of a read of an environment kept it from this user.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn refused_or_failed(error: &std::io::Error) -> NotRead {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        NotRead::Refused
    } else {
        NotRead::Failed
    }
}

/// Whether `process` runs now.
fn runs(process: Process) -> bool {
    seen(process.id) == Seen::Runs(process)
}

/// The value of the variable `name` in a block of an environment as Linux and macOS lay it: each
/// variable as its name, `=` and its value, ended by a zero.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn in_bytes(block: &[u8], name: &str) -> Option<String> {
    block.split(|byte| *byte == 0).find_map(|entry| {
        let value = entry.strip_prefix(name.as_bytes())?.strip_prefix(b"=")?;
        Some(String::from_utf8_lossy(value).into_owned())
    })
}

/// The path by which a process was started and its environment, in the block that macOS gives of it:
/// the count of the arguments, four bytes, then that path, the zeros that fill it up, the arguments
/// and the environment, each of these ended by a zero. `None` where the block ends before the
/// environment.
#[cfg(any(target_os = "macos", test))]
fn started_with(block: &[u8]) -> Option<(&[u8], &[u8])> {
    let (count, rest) = block.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let end = rest.iter().position(|byte| *byte == 0)?;
    let (path, filled) = rest.split_at(end);
    let first = filled.iter().position(|byte| *byte != 0);
    let mut rest = filled.get(first.unwrap_or(filled.len())..)?;
    for _ in 0..count {
        let end = rest.iter().position(|byte| *byte == 0)?;
        rest = rest.get(end + 1..)?;
    }
    Some((path, rest))
}

/// The value of the variable `name` in the environment of a process of Windows: each variable as
/// its name, `=` and its value in words of two bytes, ended by a zero word, and the block by an
/// empty one. Windows takes names that differ in the case of their letters for one.
#[cfg(any(windows, test))]
fn in_words(block: &[u16], name: &str) -> Option<String> {
    block
        .split(|word| *word == 0)
        .take_while(|entry| !entry.is_empty())
        .find_map(|entry| {
            // The first word may be a `=` that is part of a name, as those of the drives have it.
            let at = 1 + entry
                .iter()
                .skip(1)
                .position(|word| *word == u16::from(b'='))?;
            let (named, value) = entry.split_at(at);
            let named = String::from_utf16(named).ok()?;
            (named.eq_ignore_ascii_case(name)).then(|| String::from_utf16_lossy(&value[1..]))
        })
}

/// Whether a block of an environment of Windows is all that its program goes by: it holds the folder of
/// the user, as that of every program does that Windows starts in the ordinary way (the module doc, Its
/// program and its environment).
#[cfg(any(windows, test))]
fn whole_in_words(block: &[u16]) -> bool {
    in_words(block, "USERPROFILE").is_some()
}

/// Whether a block of an environment of Linux or macOS is all that its program goes by: each is, since
/// every program starts with what the one that started it gave to the system.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn whole_in_bytes(_block: &[u8]) -> bool {
    true
}

/// Overwrites `block`, which held an environment.
#[cfg(any(windows, target_os = "linux", target_os = "macos", test))]
fn wipe<T: Default + Copy>(block: &mut [T]) {
    block.fill(T::default());
    std::hint::black_box(&*block);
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
    reason = "the calls of Windows that open a process by its id and read its times, its end, its program and its environment, and the one that says how long the system runs, which the standard library does not give"
)]
mod system {
    use core::ffi::c_void;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::PathBuf;
    use std::time::Duration;

    use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, GetLastError, STATUS_SUCCESS,
        STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_NAME_NATIVE,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ, QueryFullProcessImageNameW,
    };

    use super::{ENVIRONMENT_MOST, Made, NotRead, Program, wipe};
    pub(super) use super::{in_words as value_in, whole_in_words as is_whole};

    /// The milliseconds that Windows counts since it started, those of its sleep with them.
    #[allow(
        clippy::unnecessary_wraps,
        reason = "another system may not say it, and each gives the same"
    )]
    pub(super) fn up_for() -> Option<Duration> {
        // SAFETY: the call takes nothing and gives a number.
        Some(Duration::from_millis(unsafe { GetTickCount64() }))
    }

    /// The most words of a path that Windows gives.
    const PATH_MOST: usize = 32_768;

    // Where a process of 64 bits lays what the read goes by: the block of its parameters in the
    // block of the process, and in it the place of its environment and the length of that in bytes.
    // Windows documents none of the three, and has kept them since they were laid; the tests read
    // the environment of a process by them.
    const PARAMETERS: usize = 0x20;
    const ENVIRONMENT: usize = 0x80;
    const ENVIRONMENT_SIZE: usize = 0x3f0;

    /// Why the call of Windows that failed last on this thread did.
    fn not_read() -> NotRead {
        // SAFETY: the call reads the last error of this thread.
        if unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
            NotRead::Refused
        } else {
            NotRead::Failed
        }
    }

    /// The process `id`, opened with the rights `rights`.
    fn opened(id: u32, rights: u32) -> Result<OwnedHandle, NotRead> {
        // SAFETY: the call takes plain values and gives a handle or null.
        let handle = unsafe { OpenProcess(rights, 0, id) };
        if handle.is_null() {
            return Err(not_read());
        }
        // SAFETY: the handle is open and nothing else owns it, so it is closed once.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    /// The program that the process `id` runs.
    pub(super) fn program(id: u32) -> Option<Program> {
        let process = opened(id, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
        let mut path = vec![0_u16; PATH_MOST];
        let mut length = u32::try_from(path.len()).ok()?;
        // SAFETY: the handle is open; the path is `length` words long and lives through the call,
        // which writes no more than that to it, and to `length` the count of the words.
        let read = unsafe {
            QueryFullProcessImageNameW(
                process.as_raw_handle(),
                // The path as the process started. The other form is the path that the file has now.
                PROCESS_NAME_NATIVE,
                path.as_mut_ptr(),
                &raw mut length,
            )
        };
        if read == 0 {
            return None;
        }
        let file = PathBuf::from(OsString::from_wide(
            path.get(..usize::try_from(length).ok()?)?,
        ));
        Some(Program {
            name: file.file_name()?.to_string_lossy().into_owned(),
            file: Some(file),
        })
    }

    /// Reads `into.len()` values of the memory of `process` at `at`. Every value of every byte is a
    /// value of the two types that it is called with, the word of two bytes and that of an address.
    fn read<T: Copy>(process: &OwnedHandle, at: usize, into: &mut [T]) -> Result<(), NotRead> {
        let size = size_of_val(into);
        let mut wrote = 0_usize;
        // SAFETY: the handle is open; the place is `size` bytes long and lives through the call,
        // which writes no more than that to it, and the count to a place of its own. The address is
        // of the other process, and the call fails where nothing that reads lies there.
        let read = unsafe {
            ReadProcessMemory(
                process.as_raw_handle(),
                at as *const c_void,
                into.as_mut_ptr().cast(),
                size,
                &raw mut wrote,
            )
        };
        if read == 0 {
            Err(not_read())
        } else if wrote == size {
            Ok(())
        } else {
            Err(NotRead::Failed)
        }
    }

    /// The address, or the length, that lies in the memory of `process` `further` from `at`, where
    /// it is not zero.
    fn word(process: &OwnedHandle, at: usize, further: usize) -> Result<usize, NotRead> {
        let mut word = [0_usize];
        read(
            process,
            at.checked_add(further).ok_or(NotRead::Failed)?,
            &mut word,
        )?;
        if word[0] == 0 {
            Err(NotRead::Failed)
        } else {
            Ok(word[0])
        }
    }

    /// What `within` finds in the environment of the process `id`.
    pub(super) fn environment<T>(id: u32, within: impl FnOnce(&[u16]) -> T) -> Result<T, NotRead> {
        if size_of::<usize>() != 8 {
            return Err(NotRead::Failed);
        }
        let process = opened(id, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ)?;
        // The record of what Windows says of a process first: six words, the second of which is the
        // place of the block of the process.
        let mut basic = [0_usize; 6];
        let mut wrote = 0_u32;
        // SAFETY: the handle is open; the record is a place of its own of the size given, which the
        // call writes no more than, and the count is a place of its own.
        let status = unsafe {
            NtQueryInformationProcess(
                process.as_raw_handle(),
                ProcessBasicInformation,
                basic.as_mut_ptr().cast(),
                u32::try_from(size_of_val(&basic)).unwrap_or(0),
                &raw mut wrote,
            )
        };
        if status != STATUS_SUCCESS || basic[1] == 0 {
            return Err(NotRead::Failed);
        }
        let parameters = word(&process, basic[1], PARAMETERS)?;
        let environment = word(&process, parameters, ENVIRONMENT)?;
        let size = word(&process, parameters, ENVIRONMENT_SIZE)?;
        if size > ENVIRONMENT_MOST {
            return Err(NotRead::Failed);
        }
        let mut block = vec![0_u16; size / size_of::<u16>()];
        let found = read(&process, environment, &mut block).map(|()| within(&block));
        wipe(&mut block);
        found
    }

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
        // A program may end with the code of one that runs. Of one that runs Windows gives no time of an end.
        if ended.dwHighDateTime != 0 || ended.dwLowDateTime != 0 {
            return Made::Gone;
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
    use std::time::Duration;

    use super::{ENVIRONMENT_MOST, Made, NotRead, Program, refused_or_failed, to_the_end, wipe};
    pub(super) use super::{in_bytes as value_in, whole_in_bytes as is_whole};

    /// The program that the process `id` runs: the second field of its line in `/proc`, which stands
    /// in brackets, and the link to its file, which another user does not read.
    pub(super) fn program(id: u32) -> Option<Program> {
        let line = std::fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        let name = line.get(line.find('(')? + 1..line.rfind(')')?)?;
        Some(Program {
            name: name.to_owned(),
            file: std::fs::read_link(format!("/proc/{id}/exe")).ok(),
        })
    }

    /// What `within` finds in the environment of the process `id`.
    pub(super) fn environment<T>(id: u32, within: impl FnOnce(&[u8]) -> T) -> Result<T, NotRead> {
        let mut file = std::fs::File::open(format!("/proc/{id}/environ"))
            .map_err(|error| refused_or_failed(&error))?;
        let mut block = to_the_end(&mut file, ENVIRONMENT_MOST)?;
        let found = within(&block);
        wipe(&mut block);
        Ok(found)
    }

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
        let made = i128::from(made) * 1_000_000_000 / ticks;
        i64::try_from((began(nanos)? + made).div_euclid(1_000_000)).ok()
    }

    /// How often the two clocks are read for one time. The system sets a thread aside for longer than a
    /// reading takes, so of a few readings most lie close together under any load.
    const READINGS: usize = 8;

    /// The time at which the system started, in nanoseconds of Unix time, as `read` reads its clocks: from
    /// the reading of the real-time clock that took the least, by the clock since the start before it and after
    /// it (the module doc, A process).
    pub(super) fn began(mut read: impl FnMut(libc::clockid_t) -> Option<i128>) -> Option<i128> {
        let mut nearest = None;
        for _ in 0..READINGS {
            let before = read(libc::CLOCK_BOOTTIME)?;
            let now = read(libc::CLOCK_REALTIME)?;
            let took = read(libc::CLOCK_BOOTTIME)? - before;
            if nearest.is_none_or(|(least, _)| took < least) {
                nearest = Some((took, now - before));
            }
        }
        nearest.map(|(_, began)| began)
    }

    /// The clock of the system since it started, which counts on while it sleeps.
    pub(super) fn up_for() -> Option<Duration> {
        let nanos = nanos(libc::CLOCK_BOOTTIME)?;
        Some(Duration::from_nanos(u64::try_from(nanos).ok()?))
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
    reason = "the calls of the system that read what it knows of a process, its program and its environment, and its clock since it started, which the standard library does not give"
)]
mod system {
    use core::ffi::c_int;
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt as _;
    use std::path::PathBuf;
    use std::time::Duration;

    use super::{Made, NotRead, Program, refused_or_failed, started_with, wipe};
    pub(super) use super::{in_bytes as value_in, whole_in_bytes as is_whole};

    /// The program that the process `id` runs: by the path that started it, and its file, which the
    /// system does not name once the file is gone.
    pub(super) fn program(id: u32) -> Option<Program> {
        let file = file(id);
        let started = with_the_block(id, |path, _| {
            PathBuf::from(OsString::from_vec(path.to_vec()))
        });
        let named = started.ok().or_else(|| file.clone())?;
        Some(Program {
            name: named.file_name()?.to_string_lossy().into_owned(),
            file,
        })
    }

    /// The file of the program that the process `id` runs.
    fn file(id: u32) -> Option<PathBuf> {
        let pid = c_int::try_from(id).ok()?;
        let mut path = vec![0_u8; usize::try_from(libc::PROC_PIDPATHINFO_MAXSIZE).ok()?];
        let room = u32::try_from(path.len()).ok()?;
        // SAFETY: the path is `room` bytes long and lives through the call, which writes no more
        // than that to it and gives the count of the bytes.
        let wrote = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), room) };
        let wrote = usize::try_from(wrote).ok().filter(|wrote| *wrote > 0)?;
        path.truncate(wrote);
        Some(PathBuf::from(OsString::from_vec(path)))
    }

    /// What `read` gives of the path by which the process `id` was started and of its environment,
    /// where the system gives them. The block that holds them is wiped after.
    fn with_the_block<T>(id: u32, read: impl FnOnce(&[u8], &[u8]) -> T) -> Result<T, NotRead> {
        let mut most = [0_u8; size_of::<c_int>()];
        asked(&mut [libc::CTL_KERN, libc::KERN_ARGMAX], &mut most)?;
        let most = usize::try_from(c_int::from_ne_bytes(most)).map_err(|_| NotRead::Failed)?;
        let mut block = vec![0_u8; most];
        let pid = c_int::try_from(id).map_err(|_| NotRead::Failed)?;
        let size = asked(&mut [libc::CTL_KERN, libc::KERN_PROCARGS2, pid], &mut block);
        let given = size.and_then(|size| {
            block
                .get(..size)
                .and_then(started_with)
                .map(|(path, environment)| read(path, environment))
                .ok_or(NotRead::Failed)
        });
        wipe(&mut block);
        given
    }

    /// The clock of the system since it started, which counts on while it sleeps.
    pub(super) fn up_for() -> Option<Duration> {
        // SAFETY: zero is a time.
        let mut time: libc::timespec = unsafe { std::mem::zeroed() };
        // SAFETY: the time is a place of its own.
        if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut time) } != 0 {
            return None;
        }
        let (whole, nanos) = (u64::try_from(time.tv_sec), u32::try_from(time.tv_nsec));
        Some(Duration::new(whole.ok()?, nanos.ok()?))
    }

    /// What the system gives for the question `question`, written to `into`: the count of the bytes.
    fn asked(question: &mut [c_int], into: &mut [u8]) -> Result<usize, NotRead> {
        let count = libc::c_uint::try_from(question.len()).map_err(|_| NotRead::Failed)?;
        let mut size = into.len();
        // SAFETY: the question is as long as its count says; the place is `size` bytes long and
        // lives through the call, which writes no more than that to it, and the count to `size`; it
        // sets nothing.
        let code = unsafe {
            libc::sysctl(
                question.as_mut_ptr(),
                count,
                into.as_mut_ptr().cast(),
                &raw mut size,
                core::ptr::null_mut(),
                0,
            )
        };
        if code != 0 {
            Err(refused_or_failed(&std::io::Error::last_os_error()))
        } else if size <= into.len() {
            Ok(size)
        } else {
            Err(NotRead::Failed)
        }
    }

    /// What `within` finds in the environment of the process `id`. Of a program that the system
    /// protects it gives the arguments and no environment, which so is one that does not read.
    pub(super) fn environment<T>(id: u32, within: impl FnOnce(&[u8]) -> T) -> Result<T, NotRead> {
        with_the_block(id, |_, environment| {
            (!environment.is_empty()).then(|| within(environment))
        })?
        .ok_or(NotRead::Failed)
    }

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
    use std::time::Duration;

    use super::{Made, NotRead, Program};

    /// Nothing.
    pub(super) fn up_for() -> Option<Duration> {
        None
    }

    /// Nothing.
    pub(super) fn made(_id: u32) -> Made {
        Made::Unanswered
    }

    /// Nothing.
    pub(super) fn program(_id: u32) -> Option<Program> {
        None
    }

    /// Nothing.
    pub(super) fn environment<T>(_id: u32, _within: impl FnOnce(&[u8]) -> T) -> Result<T, NotRead> {
        Err(NotRead::Failed)
    }

    /// Nothing.
    pub(super) fn value_in(_block: &[u8], _name: &str) -> Option<String> {
        None
    }

    /// Nothing.
    pub(super) fn is_whole(_block: &[u8]) -> bool {
        false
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

    /// How long ago the system started, from another place than [`up_for`] reads.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the call of Windows that says how long the system runs, which the standard library does not give"
    )]
    fn up_for_by_another() -> Duration {
        let mut counted = 0;
        // SAFETY: the number is a place of its own.
        unsafe {
            windows_sys::Win32::System::WindowsProgramming::QueryInterruptTime(&raw mut counted);
        }
        // It counts in steps of 100 ns.
        Duration::from_micros(counted / 10)
    }

    /// How long ago the system started, from another place than [`up_for`] reads.
    #[cfg(target_os = "linux")]
    fn up_for_by_another() -> Duration {
        let said = std::fs::read_to_string("/proc/uptime").expect("the system says it");
        let seconds = said.split(' ').next().and_then(|said| said.parse().ok());
        Duration::from_secs_f64(seconds.expect("a number of seconds"))
    }

    /// How long ago the system started, from another place than [`up_for`] reads.
    #[cfg(target_os = "macos")]
    #[allow(
        unsafe_code,
        reason = "the call of macOS that says when the system started, which the standard library does not give"
    )]
    fn up_for_by_another() -> Duration {
        // SAFETY: zero is a time.
        let mut started: libc::timeval = unsafe { std::mem::zeroed() };
        let mut size = size_of::<libc::timeval>();
        // SAFETY: the time is a place of its own, as long as its size says, and nothing is set.
        let asked = unsafe {
            libc::sysctlbyname(
                c"kern.boottime".as_ptr(),
                (&raw mut started).cast(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(asked, 0, "the system says it");
        let started = started.tv_sec * 1000 + i64::from(started.tv_usec) / 1000;
        let up_for = SystemClock.now().unix_millis() - started;
        Duration::from_millis(u64::try_from(up_for).expect("it started before now"))
    }

    /// The watch asks the system itself how long ago it started, and what it says is what the system
    /// says in another place, within a second for the two reads.
    #[test]
    fn the_system_says_how_long_ago_it_started() {
        use crate::daemon::watch::{OfTheSystem, Processes as _};

        let up_for = OfTheSystem.up_for().expect("the system says it");
        let other = up_for_by_another();
        let apart = other.abs_diff(up_for);
        assert!(apart < Duration::from_secs(1), "{up_for:?} and {other:?}");
    }

    /// The variable of a block of Linux or macOS is the one of its whole name, with its value to its
    /// end, and no part of another value is one.
    #[test]
    fn a_variable_of_a_block_of_bytes_is_the_one_of_its_whole_name() {
        let block = b"A=1\0XPID=7\0NOTE=PID=8\0PID=42=x\0PID=43\0EMPTY=\0";
        assert_eq!(in_bytes(block, "PID").as_deref(), Some("42=x"));
        assert_eq!(in_bytes(block, "EMPTY").as_deref(), Some(""));
        assert_eq!(in_bytes(block, "pid"), None, "another name");
        assert_eq!(in_bytes(block, "PI"), None);
        assert_eq!(in_bytes(b"", "PID"), None);
    }

    /// The environment of the block of macOS begins after the arguments that it counts, so no
    /// argument that reads as a variable is one.
    #[test]
    fn the_environment_of_a_block_of_macos_begins_after_its_arguments() {
        let block = |count: i32, rest: &[u8]| [&count.to_ne_bytes()[..], rest].concat();
        let whole = block(2, b"/bin/sleep\0\0\0\0sleep\0PID=1\0PID=42\0A=1\0");
        let (path, environment) = started_with(&whole).expect("a block");
        assert_eq!(path, b"/bin/sleep");
        assert_eq!(in_bytes(environment, "PID").as_deref(), Some("42"));
        let bare = block(1, b"/bin/sleep\0\0sleep\0");
        assert_eq!(started_with(&bare), Some((&b"/bin/sleep"[..], &b""[..])));
        for cut in [
            block(3, b"/bin/sleep\0\0sleep\0PID=1\0"),
            block(-1, b"/bin/sleep\0"),
            b"\x01\0".to_vec(),
        ] {
            assert_eq!(started_with(&cut), None, "{cut:?}");
        }
    }

    /// The variable of a block of Windows is the one of its whole name in letters of either case,
    /// up to the empty entry that ends the block, past the entries of the drives.
    #[test]
    fn a_variable_of_a_block_of_words_is_the_one_of_its_whole_name_in_either_case() {
        let words = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        let block = words("=C:=C:\\work\0XPID=7\0Pid=42=x\0EMPTY=\0\0PAST=1\0");
        assert_eq!(in_words(&block, "PID").as_deref(), Some("42=x"));
        assert_eq!(in_words(&block, "EMPTY").as_deref(), Some(""));
        assert_eq!(in_words(&block, "=C:").as_deref(), Some("C:\\work"));
        assert_eq!(in_words(&block, "PAST"), None, "the block ended");
        assert_eq!(in_words(&block, "PI"), None);
    }

    /// What every program is given that Windows starts in the ordinary way tells a whole environment from the
    /// part that the runtime of Git Bash leaves to Windows.
    #[test]
    fn an_environment_of_windows_without_the_folder_of_the_user_is_no_whole_one() {
        let whole = |names: &[&str]| {
            let mut block: Vec<u16> = Vec::new();
            for name in names {
                block.extend(format!("{name}=x\0").encode_utf16());
            }
            block.push(0);
            whole_in_words(&block)
        };
        assert!(whole(&["PATH", "UserProfile", "WINDIR"]));
        let left = ["MSYSTEM", "PATH", "SYSTEMDRIVE", "SYSTEMROOT", "WINDIR"];
        assert!(!whole(&left));
        assert!(!whole(&["USERPROFILES", "MYUSERPROFILE"]));
        assert!(!whole(&[]));
    }

    /// A harness that replaces its program while it runs still goes by the name that started it: on
    /// Windows the file of the old program gets another name, and elsewhere it may go.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_program_whose_file_was_renamed_goes_by_the_name_that_started_it() {
        let home = hive_testkit::runner::home::Home::new("renamed").expect("a folder of the test");
        let named = |name: &str| home.folder().join(name);
        let (before, after) = (named("claude.exe"), named("claude.exe.old.17"));
        let own = std::env::current_exe().expect("this program");
        // macOS may name any process of a file with two names by either of them, so there it is a copy.
        let linked = !cfg!(target_os = "macos") && std::fs::hard_link(&own, &before).is_ok();
        if !linked {
            std::fs::copy(&own, &before).expect("this program under another name");
        }
        let mut child = child_of(&before, []);
        let process = process(child.id()).expect("the child runs");
        let name = || program(process).expect("the system says its program").name;
        assert_eq!(name(), "claude.exe");
        std::fs::rename(&before, &after).expect("the file gets another name");
        assert_eq!(name(), "claude.exe", "its file has another name now");
        drop(child.stdin.take());
        child.wait().expect("the child ends");
    }

    /// The system's own answers of a child: its program, and one variable of the environment that
    /// it was started with. A process that is another one now, or none, says neither.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn the_system_says_the_program_and_a_variable_of_a_process_of_this_user() {
        // The program of this test, which macOS does not protect as it does its own.
        let mut child = child_with([("HIVE_TEST_PROCESS", "4711".to_owned())]);
        let process = process(child.id()).expect("the child runs");
        let own = std::env::current_exe().expect("this program");
        let of = program(process).expect("the system says its program");
        assert_eq!(
            of.file.as_deref().and_then(std::path::Path::file_name),
            own.file_name()
        );
        assert!(!of.name.is_empty());
        let said = |name| variable(process, name);
        assert_eq!(said("HIVE_TEST_PROCESS"), Variable::Set("4711".to_owned()));
        assert_eq!(said("HIVE_TEST_NO_SUCH_VARIABLE"), Variable::Unset);
        assert_eq!(shown(process), Shown::Open);
        let later = Process {
            made: process.made + 1,
            ..process
        };
        assert_eq!(program(later), None, "another process of the id");
        assert_eq!(variable(later, "HIVE_TEST_PROCESS"), Variable::Ended);
        assert_eq!(shown(later), Shown::Unsaid);
        drop(child.stdin.take());
        child.wait().expect("the child ends");
        assert_eq!(program(process), None, "it ended");
        assert_eq!(variable(process, "HIVE_TEST_PROCESS"), Variable::Ended);
        assert_eq!(shown(process), Shown::Unsaid, "gone, and not refused");
    }

    /// A program that Windows was given a few variables for, as the runtime of Git Bash leaves them to it, says
    /// nothing of any other, and one that is set there counts all the same.
    #[cfg(windows)]
    #[test]
    fn a_process_that_shows_a_part_of_its_environment_says_nothing_of_the_rest() {
        let left = ["PATH", "SYSTEMDRIVE", "SYSTEMROOT", "WINDIR"];
        let left = left.map(|name| (name, std::env::var_os(name).unwrap_or_default()));
        let own = std::env::current_exe().expect("this program");
        let mut command = std::process::Command::new(own);
        command.env_clear().envs(left).env("MSYSTEM", "MINGW64");
        let mut child = waiting(&mut command);
        let process = process(child.id()).expect("the child runs");
        assert_eq!(variable(process, "HIVE_TEST_PROCESS"), Variable::Bare);
        let set = Variable::Set("MINGW64".to_owned());
        assert_eq!(variable(process, "MSYSTEM"), set);
        assert_eq!(shown(process), Shown::Open);
        drop(child.stdin.take());
        child.wait().expect("the child ends");
        assert_eq!(variable(process, "HIVE_TEST_PROCESS"), Variable::Ended);
    }

    /// A program that was started with nothing in its environment gives an empty one on Linux, which says
    /// neither that it is not there nor that it does not read, until the program ends.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_process_with_nothing_in_its_environment_says_that_it_is_empty() {
        let own = std::env::current_exe().expect("this program");
        let mut child = waiting(std::process::Command::new(own).env_clear());
        let process = process(child.id()).expect("the child runs");
        assert_eq!(variable(process, "HIVE_TEST_PROCESS"), Variable::Empty);
        drop(child.stdin.take());
        child.wait().expect("the child ends");
        assert_eq!(variable(process, "HIVE_TEST_PROCESS"), Variable::Ended);
    }

    /// The program of this test as a child that waits for the end of its input, with `given` in its
    /// environment ([`child_of`]).
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    fn child_with(given: impl IntoIterator<Item = (&'static str, String)>) -> std::process::Child {
        child_of(&std::env::current_exe().expect("this program"), given)
    }

    /// The program of this test under the name of the file `program`, as [`child_with`] starts it. It
    /// has said its first word, so the system has put its program and its environment in place: Linux
    /// gives the name of the thread that started it and an empty environment for a moment after the
    /// start.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    fn child_of(
        program: &std::path::Path,
        given: impl IntoIterator<Item = (&'static str, String)>,
    ) -> std::process::Child {
        waiting(std::process::Command::new(program).envs(given))
    }

    /// The program of this test as `command` starts it, as [`child_of`] says.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    fn waiting(command: &mut std::process::Command) -> std::process::Child {
        let mut child = command
            .args(["daemon::sources::tests::waits", "--exact", "--ignored"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("this program starts");
        let said = child.stdout.as_mut().expect("its output");
        std::io::Read::read_exact(said, &mut [0]).expect("the first word of the child");
        child
    }

    /// The most of an environment is read whole, and one byte more is not read, however long it
    /// goes on. An empty one does not read either, and neither does one whose read fails, which is
    /// refused only where the system says so. Nothing is read past the bound.
    #[test]
    fn an_environment_reads_up_to_its_bound_and_an_empty_one_does_not() {
        /// Gives a byte for each that is asked, up to `left`, a few at a time, and then `ends`.
        struct Gives {
            left: usize,
            gave: usize,
            ends: Option<std::io::ErrorKind>,
        }

        impl std::io::Read for Gives {
            fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
                let more = into.len().min(self.left).min(7);
                if let Some(kind) = self.ends.take_if(|_| more == 0) {
                    return Err(kind.into());
                }
                into[..more].fill(b'x');
                self.left -= more;
                self.gave += more;
                Ok(more)
            }
        }

        const MOST: usize = 64;
        let ends = std::io::ErrorKind::PermissionDenied;
        let fails = std::io::ErrorKind::OutOfMemory;
        let goes_on = std::io::ErrorKind::Interrupted;
        for (left, end, read) in [
            (0, None, Err(NotRead::Empty)),
            (1, None, Ok(1)),
            (MOST, None, Ok(MOST)),
            (MOST, Some(goes_on), Ok(MOST)),
            (MOST + 1, None, Err(NotRead::Failed)),
            (usize::MAX, None, Err(NotRead::Failed)),
            (0, Some(ends), Err(NotRead::Refused)),
            (5, Some(fails), Err(NotRead::Failed)),
        ] {
            let mut gives = Gives {
                left,
                gave: 0,
                ends: end,
            };
            let block = to_the_end(&mut gives, MOST);
            assert_eq!(block.map(|block| block.len()), read, "{left}, {end:?}");
            assert!(gives.gave <= MOST + 1, "{left}: {} were read", gives.gave);
        }
    }

    /// Windows gives an environment of any length, so one past the bound is not read, and one
    /// that is long and within it is.
    #[cfg(windows)]
    #[test]
    fn a_long_environment_of_a_process_reads_up_to_the_bound() {
        const EACH: usize = 32_000;
        let long = |bytes: usize| {
            (0..bytes / (2 * EACH)).map(|n| {
                let name: &'static str = Box::leak(format!("HIVE_TEST_LONG_{n}").into_boxed_str());
                (name, "x".repeat(EACH))
            })
        };
        for (bytes, reads) in [
            (ENVIRONMENT_MOST / 2, true),
            (ENVIRONMENT_MOST + 4 * EACH, false),
        ] {
            let mut child = child_with(long(bytes));
            let process = process(child.id()).expect("the child runs");
            let first = variable(process, "HIVE_TEST_LONG_0");
            assert_eq!(matches!(first, Variable::Set(_)), reads, "{bytes} bytes");
            let told = if reads { Shown::Open } else { Shown::Unsaid };
            assert_eq!(
                shown(process),
                told,
                "{bytes} bytes: too long, and not refused"
            );
            drop(child.stdin.take());
            child.wait().expect("the child ends");
        }
    }

    /// The system refuses the environment of a process with more rights, and says when it was made
    /// and which program it runs. Here it is a child that takes the right to read its memory from
    /// everyone, as Windows does of a process of an administrator for one that has fewer rights.
    #[cfg(windows)]
    #[test]
    fn the_environment_of_a_process_with_more_rights_is_refused() {
        use std::os::windows::io::AsRawHandle as _;

        crate::daemon::harness::testing::without_the_right_to_debug();
        let mut child = child_with([("HIVE_TEST_PROCESS", "4711".to_owned())]);
        let process = process(child.id()).expect("the child runs");
        assert_eq!(shown(process), Shown::Open);
        crate::daemon::harness::testing::shows_no_memory(child.as_raw_handle());
        assert_eq!(seen(child.id()), Seen::Runs(process));
        assert!(program(process).is_some(), "the system says its program");
        assert_eq!(variable(process, "HIVE_TEST_PROCESS"), Variable::Unread);
        assert_eq!(shown(process), Shown::Closed);
        drop(child.stdin.take());
        child.wait().expect("the child ends");
        assert_eq!(shown(process), Shown::Unsaid, "it runs no more");
    }

    /// The system refuses the environment of a process with more rights, and says when it was made:
    /// the first process, which is the administrator's.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_environment_of_a_process_with_more_rights_is_refused() {
        use std::os::unix::fs::MetadataExt as _;

        let own = std::fs::metadata("/proc/self").expect("this process");
        let first = process(1).expect("the first process runs");
        // An administrator is shown every environment.
        let told = if own.uid() == 0 {
            Shown::Open
        } else {
            Shown::Closed
        };
        assert_eq!(shown(first), told);
    }

    /// A process of the tests above: it waits for the end of its input.
    #[test]
    #[ignore = "a process that another test starts, which waits for the end of its input"]
    fn waits() {
        let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut Vec::new());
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

    /// A program may end with the code that Windows gives for one that still runs. It is gone all the same
    /// while a handle keeps it, as that of this test does, and what it was given is not unread.
    #[cfg(windows)]
    #[test]
    fn a_program_that_ends_with_the_code_of_one_that_runs_is_gone() {
        let mut child = std::process::Command::new("cmd")
            .args(["/d", "/c", "sort > nul & exit 259"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the command line of Windows starts");
        let id = child.id();
        let running = process(id).expect("the child runs");
        drop(child.stdin.take());
        let ended = child.wait().expect("the child ends");
        let runs = windows_sys::Win32::Foundation::STILL_ACTIVE;
        assert_eq!(ended.code(), Some(runs));
        assert_eq!(seen(id), Seen::Gone);
        assert_eq!(process(id), None);
        assert_eq!(variable(running, "PATH"), Variable::Ended);
    }

    /// A pause of the thread between two readings of the clocks, however long and wherever it falls, moves the
    /// start of the system by none of it: one reading without a pause is enough.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_pause_between_two_readings_of_the_clocks_moves_no_time() {
        const BEGAN: i128 = 1_893_456_000_123_999_950;
        const STEP: i128 = 40;
        for clear in 0..8 {
            for pauses_at in 0..3 {
                let (mut up, mut reading) = (5_000_000_000_i128, 0);
                let read = |clock| {
                    let (round, place) = (reading / 3, reading % 3);
                    reading += 1;
                    up += STEP;
                    if round != clear && place == pauses_at {
                        up += 700_000 + round * 1_000_000;
                    }
                    Some(if clock == libc::CLOCK_REALTIME {
                        BEGAN + up
                    } else {
                        up
                    })
                };
                let began = system::began(read).expect("the clocks are read");
                // The first reading of a round is paused before it, which moves nothing.
                assert_eq!(
                    began,
                    BEGAN + STEP,
                    "clear in round {clear}, paused at {pauses_at}"
                );
            }
        }
        assert_eq!(system::began(|_| None), None, "a clock that does not read");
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
