//! The keeper of one launched session: the program in its mode `keep`.
//!
//! The daemon starts a keeper for each session that it launches, detached from itself, and hands
//! it what the session starts with ([`KeepSpec`]) on its standard input, which the keeper reads to
//! its end before it starts anything: so a key of an API account is in no argument and no file.
//! The keeper answers the daemon on a port of the loopback address, which it writes with a token
//! and a proof key of its own in [`REACH`] in the session's folder, readable by its user alone, and
//! as one line on its standard output for the daemon that started it, and then holds its own
//! process ([`super::tree`]), starts the harness in the tree and records the tree in [`TREE`]. It
//! then:
//!
//! - appends each line that the harness writes on its standard output, whole and of any length,
//!   to the session's stream ([`STREAM`] in the session's folder, for its user alone), and what
//!   the harness writes on its standard error to [`ERRORS`], and keeps when each line of the stream
//!   came in [`ARRIVED`], since the harness states no time on them and a daemon may read them hours
//!   later;
//! - answers each connection, which carries one [`Ask`], as [`ask`] sends it: [`Ask::Follow`]
//!   gives the lines of the stream from the start of a line on, each read from the file, those
//!   written before and each new one as it is written, and then the end of the session;
//!   [`Ask::Send`] writes one line on the harness's standard input, and refuses a prompt whose id it
//!   wrote before and a second answer to one request, so that a prompt that a daemon sends again
//!   after its restart reaches the harness once, and a call takes no second verdict from a daemon
//!   that does not know the first ([`once`]): it names the record of the first, so that the daemon
//!   tells the same answer sent again from another one; [`Ask::End`] ends the tree,
//!   politely and then hard ([`Tree::end`]), and answers once none of it runs;
//! - ends the tree once the harness's output ends, as where the harness ended by itself, tells each
//!   follower that the session ended, removes [`TREE`] and then [`REACH`], and ends itself with the
//!   harness's code once the connection of each answer under way is closed ([`Busy`]): Windows
//!   resets a connection that a process leaves open as it exits, which loses what the follower had
//!   not yet read.
//!
//! An end of the tree that leaves a process of it running once its hard bound has passed is told
//! as what it is, never as an end: the answer of [`Ask::End`] and the last tell of each follower
//! are then a [`Tell::Refused`] that names what still runs, and the keeper leaves [`TREE`] in the
//! session's folder as it removes [`REACH`] and ends. So a reach that is gone with a record of the
//! tree left says that a process of the tree may still run, which the keeper's part of the daemon
//! ends at its next start (T172), and a reach and a record both gone say that none runs.
//!
//! A connection begins with a nonce of the daemon's on a short line, to which the keeper answers
//! with its proof ([`Tell::Proof`]) as `api.json` does (`hive_api::contract::proof`): a program
//! that took the port of a keeper that is gone cannot give it, and [`ask`] sends the token and the
//! ask only once the proof is right. The token then comes on a short line of its own, which the
//! keeper compares before it reads the ask. Each line before the ask is bounded, and everything
//! that the keeper reads of a connection before its ask, the drain of a refusal too, is read within
//! one wait counted from the connection's accept by the keeper's clock ([`HELLO_WAIT`] in the mode
//! `keep`), each read of it bounded by what is left of that wait. A read whose bound passes ends
//! the hello: it is never read again, since on Windows a receive that its timeout ended may lose a
//! byte or break the connection. The keeper answers at most [`LIVE_MOST`] connections at once;
//! where all are taken, it shuts the oldest connection that has not yet given the token, and
//! answers the new one in its place. The answer of a shut connection ends at once: on Linux and
//! macOS the shutdown ends a read that had begun, and on Windows, where it does not, the keeper
//! cancels that read as well. So no user of the node without the token can make the keeper hold
//! memory or threads, or keep the daemon out: that would take [`LIVE_MOST`] connections opened
//! within the daemon's own hello, which on the loopback address is well under a millisecond.
//!
//! What the keeper tells is a line of JSON ([`Tell`]); the line of the stream that
//! [`Tell::Line`] announces follows it as the bytes that it counts and a line feed, so a line of
//! megabytes is never escaped.
//!
//! A daemon that stops while the session runs leaves its keeper running. The daemon that comes
//! back reads [`REACH`] and follows the stream from the byte after the last line that it took, so
//! it loses no line; where the keeper ended meanwhile, the stream is in its file. A follower that
//! stops reading holds nothing in the keeper: what it has not read is in the file, and a write to
//! it that waits longer than [`WRITE_WAIT`] lets it go, to ask again from its byte. A follower that
//! went, as the follow of a daemon that stops goes, gives its place back at once, also while the
//! session writes nothing for hours as it waits for the person: a watch reads the connection of
//! each follow while it waits for the next line, and the connection's end wakes it ([`watched`]).

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek as _, SeekFrom, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use hive_api::contract::proof::{Nonce, ProofKey};
use hive_claude::launch::spawn::Untold;
use hive_core::clock::Clock;
use hive_core::time::{Duration, Timestamp};
use serde::{Deserialize, Serialize};

use super::start::{Input, Start};
use super::tree::{self, Bounds, Tree};
use crate::daemon::home::{append_own, make_own_folder, write_own_file};

/// The session's stream, in its folder: each line that the harness wrote, in its order.
pub const STREAM: &str = "stream.jsonl";

/// When each line of the stream came, in the session's folder: for each a line with the byte of the
/// stream at which it begins and the time by the keeper's clock, in milliseconds ([`arrived`]).
pub const ARRIVED: &str = "arrived.txt";

/// Where the keeper of a session that runs is reached, in its folder ([`Reach`]).
pub const REACH: &str = "keeper.json";

/// The record of the tree of a session that runs, in its folder ([`Record`]).
pub const TREE: &str = "tree.json";

/// What the harness wrote on its standard error, in the session's folder.
pub const ERRORS: &str = "harness.err";

/// The longest line of an ask that the keeper reads: a line for the harness, which may be a long
/// prompt.
const ASK_MOST: u64 = 64 * 1024 * 1024;

/// The longest line before the ask: the nonce, the token.
const HELLO_MOST: u64 = 128;

/// The longest head of a tell that [`read_tell`] reads.
const TELL_MOST: u64 = 4096;

/// The most bytes that the keeper reads and lets go after it refused a connection before its ask,
/// so that what the connection sent ends in no reset that loses the refusal.
const DRAIN_MOST: u64 = 4 * 1024 * 1024;

/// The most connections that a keeper answers at once. One more takes the place of the oldest that
/// has not yet given the token, which is shut, and is closed unanswered where none has not.
pub const LIVE_MOST: usize = 64;

/// How long the keeper of the mode `keep` waits for everything before the ask of a connection,
/// from its accept, and the daemon for each read of the keeper's proof.
pub const HELLO_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// How long the keeper waits for a follower to take what it writes before it lets the follower go.
pub const WRITE_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The room in which the keeper reads its spec, so that a spec within it is read without a move
/// that would leave a copy unwiped.
pub const SPEC_ROOM: usize = 64 * 1024;

/// The stack of the thread that watches a follow ([`watched`]), which reads one byte and wakes the
/// follow: far less than a thread of the system takes by itself.
const WATCH_STACK: usize = 64 * 1024;

/// How long the end of a keeper's tree waits in the mode `keep`: ten seconds for the harness to end
/// its session once its input closed, as it is asked to, and then thirty for what was ended hard.
pub fn bounds() -> Bounds {
    let millis = |millis| Duration::from_millis(millis).unwrap_or(Duration::ZERO);
    Bounds {
        grace: millis(10_000),
        hard: millis(30_000),
    }
}

/// What the daemon hands a keeper on its standard input. Its `Debug` shows the names of the
/// variables set and none of their values.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepSpec {
    /// The harness's program, by an absolute path.
    pub program: PathBuf,
    /// Its flags.
    pub args: Vec<String>,
    /// The variables removed from its environment.
    pub remove: Vec<String>,
    /// The variables set in its environment, after the removal. A key of an API account is one
    /// of them, and is in nothing that the keeper writes.
    pub set: Vec<(String, String)>,
    /// Its working folder, the workspace.
    pub dir: PathBuf,
    /// The session's own folder, which holds its stream and [`REACH`].
    pub folder: PathBuf,
}

impl core::fmt::Debug for KeepSpec {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("KeepSpec")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("remove", &self.remove)
            .field(
                "set",
                &self.set.iter().map(|(name, _)| name).collect::<Vec<_>>(),
            )
            .field("dir", &self.dir)
            .field("folder", &self.folder)
            .finish()
    }
}

/// Where the keeper of a session is reached, as it writes it in [`REACH`]. Its `Debug` shows no
/// part of the token or of the proof key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// The port of the loopback address on which the keeper answers.
    pub port: u16,
    /// The token that each ask carries.
    pub token: String,
    /// The key of the keeper's proof, by which [`ask`] tells the keeper from a program that took
    /// its port.
    pub proof: ProofKey,
    /// The id of the keeper's process.
    pub keeper: u32,
    /// When the keeper started, by the clock that it was given.
    pub since: Timestamp,
}

impl core::fmt::Debug for Reach {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Reach")
            .field("port", &self.port)
            .field("keeper", &self.keeper)
            .field("since", &self.since)
            .finish_non_exhaustive()
    }
}

/// The tree of a session, as its keeper records it in [`TREE`] once the harness runs: so that the
/// daemon that finds the keeper gone can tell the keeper and the harness from processes that the
/// system gave their ids again, and end what the keeper left of the tree. The daemon compares each
/// start only for equality with the start of the process that holds the id now, never orders it
/// against another time, so that no change of the clock makes another process the keeper or the
/// harness. On Linux and macOS it ends the harness's group where its leader is the harness by its
/// start, or where a process of the group runs in the session of the keeper, whose id names the
/// keeper by its start or no process; on Windows it ends the harness where the process of its id
/// is the harness by its start. A record of an earlier build holds no start of the keeper, and on
/// Windows none of the harness: a process that holds such an id is never ended by the id alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// The id of the harness's process, which is the id of its process group on Linux and macOS.
    pub harness: u32,
    /// Its start, as [`start_of`] gives it.
    pub start: Option<u64>,
    /// The start of the keeper's own process, as [`start_of`] gives it, by which the daemon tells
    /// the keeper from a process that the system gave its id again.
    #[serde(default)]
    pub keeper_start: Option<u64>,
    /// The boot of the system in which the keeper started, as [`boot`] gives it: on Linux a start
    /// counts from the boot, so a process of a later boot may have the id and the start of one of
    /// this record, and nothing of the tree runs in another boot.
    #[serde(default)]
    pub boot: Option<uuid::Uuid>,
}

/// The id of the boot of the system, on Linux (`/proc/sys/kernel/random/boot_id`), which a start
/// of [`start_of`] counts from. `None` where it cannot be read, and on macOS and Windows, where a
/// start is a time of day and needs no boot beside it.
pub fn boot() -> Option<uuid::Uuid> {
    #[cfg(target_os = "linux")]
    {
        let text = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
        uuid::Uuid::parse_str(text.trim()).ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// When the process `id` started, as the system counts it: on Linux in ticks of the clock since
/// the system started, the twenty-second field of `/proc/<id>/stat`, on macOS in microseconds
/// since 1970, and on Windows the time of its creation in hundreds of nanoseconds since 1601,
/// which `GetProcessTimes` gives. The system sets it once as the process starts, and no change of
/// the clock after moves it, so two processes that had the same id have two starts. A zombie, a
/// process that ended and that its parent has not reaped, has the start it had. `None` where no
/// process of that id is there, or the system does not tell.
pub fn start_of(id: u32) -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let text = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        let (_, after) = text.rsplit_once(')')?;
        after.split_whitespace().nth(19)?.parse().ok()
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        macos::start_of(id)
    }
    #[cfg(windows)]
    {
        windows::start_of(id)
    }
}

/// The creation of a process on Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "OpenProcess and GetProcessTimes, by which Windows tells when the process of an id was created, which the standard library does not give"
)]
pub(super) mod windows {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// When the process `id` was created, as [`created`] gives it.
    pub(super) fn start_of(id: u32) -> Option<u64> {
        if id == 0 {
            return None;
        }
        // SAFETY: the call takes numbers and gives a handle or null.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
        if handle.is_null() {
            return None;
        }
        // SAFETY: the handle is open and nothing else owns it, so it is closed once.
        let process = unsafe { OwnedHandle::from_raw_handle(handle) };
        created(&process)
    }

    /// When the process of `process`, a handle open with the right to query it, was created, in
    /// hundreds of nanoseconds since 1601: `None` where Windows does not tell.
    pub(in crate::daemon::launched) fn created(process: &OwnedHandle) -> Option<u64> {
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut creation, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: the handle is open with the right to query, and the call writes the four times
        // that live through it.
        let read = unsafe {
            GetProcessTimes(
                process.as_raw_handle(),
                &raw mut creation,
                &raw mut exit,
                &raw mut kernel,
                &raw mut user,
            )
        };
        let ticks = (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime);
        (read != 0 && ticks != 0).then_some(ticks)
    }
}

/// The start of a process on macOS.
#[cfg(all(unix, not(target_os = "linux")))]
#[allow(
    unsafe_code,
    reason = "proc_pidinfo, the call of macOS that gives the start of a process, which the standard library does not give"
)]
mod macos {
    /// When the process `id` started, in microseconds since 1970. The argument 1 asks for a
    /// zombie too, which the call does not find without it.
    pub(super) fn start_of(id: u32) -> Option<u64> {
        let id = libc::c_int::try_from(id).ok()?;
        // SAFETY: the information is plain data, of which all zeros is a value.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = libc::c_int::try_from(size_of::<libc::proc_bsdinfo>()).ok()?;
        // SAFETY: the call writes at most `size` bytes into `info`, which lives through it.
        let written = unsafe {
            libc::proc_pidinfo(id, libc::PROC_PIDTBSDINFO, 1, (&raw mut info).cast(), size)
        };
        (written == size).then(|| {
            info.pbi_start_tvsec
                .saturating_mul(1_000_000)
                .saturating_add(info.pbi_start_tvusec)
        })
    }
}

/// What a connection to a keeper asks, after its token, as one JSON object on one line.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    /// The lines of the stream from this byte on, and the end of the session.
    Follow {
        /// The byte of the stream at which the first line given begins: 0, or the byte after a
        /// line that the keeper gave.
        from: u64,
    },
    /// One line for the harness's standard input.
    Send {
        /// The line, without its line feed.
        line: String,
        /// The record by which it is sent, which the keeper names to a later one of the same
        /// ([`Tell::Before`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// The end of the session: the harness and every process below it.
    End,
}

/// What a keeper tells on a connection, each as one line of JSON.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "tell", rename_all = "snake_case", deny_unknown_fields)]
pub enum Tell {
    /// The keeper's proof of the connection's nonce, the first tell of every connection that
    /// begins with a nonce: the HMAC-SHA256 of the nonce under the proof key of [`Reach`].
    Proof {
        /// The proof, as 64 hexadecimal digits.
        proof: String,
    },
    /// A line of the stream, which follows as `len` bytes and a line feed.
    Line {
        /// The byte of the stream at which it begins.
        at: u64,
        /// Its length in bytes, without its line feed.
        len: u64,
    },
    /// The line of [`Ask::Send`] is written.
    Sent,
    /// The line of [`Ask::Send`] is not written: the harness takes it once ([`once`]), and was given
    /// one before.
    Before {
        /// What was written, in words that name it.
        what: String,
        /// The record by which it was sent, where one was given.
        by: Option<String>,
    },
    /// The session ended, and no process of its tree runs: the harness's exit code, where it gave
    /// one.
    Ended {
        /// The exit code.
        code: Option<i32>,
    },
    /// The ask is refused, for this reason; and in place of [`Tell::Ended`], an end of the tree
    /// that left a process of it running, with what still runs.
    Refused {
        /// The reason.
        why: String,
    },
}

/// Writes `tell`, and after a [`Tell::Line`] its bytes and a line feed.
pub fn write_tell(to: &mut impl Write, tell: &Tell, line: &[u8]) -> io::Result<()> {
    let mut head = serde_json::to_vec(tell).map_err(io::Error::other)?;
    head.push(b'\n');
    to.write_all(&head)?;
    if matches!(tell, Tell::Line { .. }) {
        to.write_all(line)?;
        to.write_all(b"\n")?;
    }
    to.flush()
}

/// Reads the head of one [`Tell`], of at most [`TELL_MOST`] bytes. `None` at the end of the
/// connection.
fn read_head(from: &mut impl BufRead) -> io::Result<Option<Tell>> {
    let mut head = Vec::new();
    if from.take(TELL_MOST).read_until(b'\n', &mut head)? == 0 {
        return Ok(None);
    }
    if head.last() != Some(&b'\n') {
        return Err(io::Error::other("a tell longer than a keeper tells"));
    }
    serde_json::from_slice(&head)
        .map(Some)
        .map_err(io::Error::other)
}

/// Reads one [`Tell`], with the bytes of a line after a [`Tell::Line`]. `None` at the end of the
/// connection. The line is read as its bytes come, so that a length that no bytes follow makes no
/// room.
pub fn read_tell(from: &mut impl BufRead) -> io::Result<Option<(Tell, Vec<u8>)>> {
    let Some(tell) = read_head(from)? else {
        return Ok(None);
    };
    let mut line = Vec::new();
    if let Tell::Line { len, .. } = &tell {
        let read = Read::by_ref(from).take(*len).read_to_end(&mut line)?;
        if u64::try_from(read).ok() != Some(*len) {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "a line of the stream ended before its length",
            ));
        }
        let mut feed = [0_u8; 1];
        from.read_exact(&mut feed)?;
        if feed != *b"\n" {
            return Err(io::Error::other(
                "a line of the stream did not end with a line feed",
            ));
        }
    }
    Ok(Some((tell, line)))
}

/// Sends `ask` to the keeper at `reach` on a connection of its own, and gives the connection, to
/// read what the keeper tells after its proof. It sends a fresh nonce first, and the token and the
/// ask only once the answer proves the nonce under the key of `reach`: an answer that does not is
/// the error `PermissionDenied`, and the program that gave it learns no token and no word. A
/// refusal of the hello in place of the proof, as the keeper gives one where the nonce did not come
/// whole within its wait, is the error `ConnectionAborted` with the keeper's words, and so is a
/// connection that ends before it answers anything; one that fails before it is the error of its
/// read. A keeper whose places are all taken closes a connection so: none of these is a port
/// without the key. Nothing of the ask went out where any of these is given. Where the write of the
/// ask fails, the keeper may have it whole, which the error says ([`Untold`]).
pub fn ask(reach: &Reach, ask: &Ask) -> io::Result<BufReader<TcpStream>> {
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port))?;
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    let nonce = Nonce::from_bytes(bytes);
    stream.set_read_timeout(Some(HELLO_WAIT))?;
    let mut reader = BufReader::new(stream);
    let hello = format!("{}\n", nonce.text());
    reader.get_mut().write_all(hello.as_bytes())?;
    reader.get_mut().flush()?;
    let mut head = Vec::new();
    if Read::by_ref(&mut reader)
        .take(TELL_MOST)
        .read_until(b'\n', &mut head)?
        == 0
    {
        return Err(io::Error::new(
            io::ErrorKind::ConnectionAborted,
            "the port of the reach closed the connection before it answered",
        ));
    }
    let told = if head.last() == Some(&b'\n') {
        serde_json::from_slice(&head).ok()
    } else {
        None
    };
    let proven = match told {
        Some(Tell::Proof { proof }) => reach.proof.proves(&nonce, &proof),
        Some(Tell::Refused { why }) => {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                format!("the port of the reach refused the hello: {why}"),
            ));
        }
        _ => false,
    };
    if !proven {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the port of the reach did not prove that it is the session's keeper",
        ));
    }
    reader.get_ref().set_read_timeout(None)?;
    let mut words = Vec::with_capacity(reach.token.len() + 1);
    words.extend_from_slice(reach.token.as_bytes());
    words.push(b'\n');
    serde_json::to_writer(&mut words, ask).map_err(io::Error::other)?;
    words.push(b'\n');
    let written = go_out(reader.get_mut(), &words);
    wipe(words);
    written?;
    Ok(reader)
}

/// Writes the words of an ask. Where that fails, the keeper may have them whole ([`Untold`]).
fn go_out(to: &mut dyn Write, words: &[u8]) -> io::Result<()> {
    to.write_all(words)
        .and_then(|()| to.flush())
        .map_err(Untold::of)
}

/// The mode `keep` of the program: reads its spec from `input` to its end, holds the session until
/// it ends, and gives the harness's exit code, or a failure where the session could not be held.
/// The end of the tree waits by `clock` within `bounds` ([`Tree::end`]), and the keeper waits for
/// everything before the ask of a connection within `hello` by `clock`, [`HELLO_WAIT`] in the mode
/// `keep`.
pub fn run(
    input: impl Read,
    clock: Arc<dyn Clock>,
    bounds: Bounds,
    hello: std::time::Duration,
) -> ExitCode {
    match keep(input, clock, bounds, hello) {
        Ok(Some(0)) => ExitCode::SUCCESS,
        Ok(Some(code)) => ExitCode::from(u8::try_from(code).unwrap_or(1).max(1)),
        Ok(None) | Err(_) => ExitCode::FAILURE,
    }
}

/// What [`run`] does, with its error.
fn keep(
    mut input: impl Read,
    clock: Arc<dyn Clock>,
    bounds: Bounds,
    hello: std::time::Duration,
) -> io::Result<Option<i32>> {
    let mut text = Vec::with_capacity(SPEC_ROOM);
    let read = input.read_to_end(&mut text);
    drop(input);
    let spec =
        read.and_then(|_| serde_json::from_slice::<KeepSpec>(&text).map_err(io::Error::other));
    wipe(text);
    let mut spec = spec?;
    make_own_folder(&spec.folder)?;
    let path = spec.folder.join(STREAM);
    let mut stream = append_own(&path)?;
    let end = whole_lines(&mut stream)?;
    let mut arrivals = append_own(&spec.folder.join(ARRIVED))?;
    whole_lines(&mut arrivals)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let token = token()?;
    let proof = proof_key()?;
    let reach = Reach {
        port: listener.local_addr()?.port(),
        token: token.clone(),
        proof: proof.clone(),
        keeper: std::process::id(),
        since: clock.now(),
    };
    let reached = serde_json::to_vec(&reach).map_err(io::Error::other)?;
    write_own_file(&spec.folder, REACH, &reached)?;
    tell_reach(&reached);
    wipe(reached);
    let started = start(&spec);
    for (_, value) in &mut spec.set {
        wipe(std::mem::take(value).into_bytes());
    }
    let mut tree = match started {
        Ok(tree) => tree,
        Err(error) => {
            let _ = fs::remove_file(spec.folder.join(REACH));
            return Err(error);
        }
    };
    let record = Record {
        harness: tree.id(),
        start: start_of(tree.id()),
        keeper_start: start_of(std::process::id()),
        boot: boot(),
    };
    let recorded = serde_json::to_vec(&record)
        .map_err(io::Error::other)
        .and_then(|bytes| write_own_file(&spec.folder, TREE, &bytes));
    let output = tree.harness().stdout.take();
    let keep = Arc::new(Keep {
        token,
        proof,
        path,
        input: Mutex::new(tree.harness().stdin.take()),
        given: Mutex::default(),
        tree: Mutex::new(Some(tree)),
        code: Mutex::new(None),
        clock,
        bounds,
        hello: u64::try_from(hello.as_millis()).unwrap_or(u64::MAX),
        places: Mutex::new(Places::default()),
        state: Mutex::new(State {
            stream,
            arrivals,
            end,
            ended: None,
            busy: 0,
        }),
        changed: Condvar::new(),
    });
    let served = recorded.and_then(|_| {
        let keep = Arc::clone(&keep);
        std::thread::Builder::new()
            .spawn(move || serve(&listener, &keep))
            .map(drop)
    });
    if let Some(output) = output.filter(|_| served.is_ok()) {
        keep.take_lines(output);
    }
    let ending = keep.finish(&spec.folder);
    served.map(|()| ending.ok().flatten())
}

/// How the end of a session's tree went: the harness's exit code, where it gave one, once no
/// process of the tree runs; or what still ran once the end's hard bound had passed.
type Ending = Result<Option<i32>, String>;

/// How the end of a tree went, from what [`Tree::end`] gave: the harness's exit code where it ended
/// within the bounds, and otherwise the words of the error, which name what still runs.
fn ending(ended: io::Result<Option<ExitStatus>>) -> Ending {
    ended
        .map(|status| status.and_then(|status| status.code()))
        .map_err(|error| error.to_string())
}

/// What the keeper tells of `ending`: [`Tell::Ended`] only where no process of the tree runs, and
/// otherwise a [`Tell::Refused`] that names what still runs, so that the daemon never takes for an
/// end a session whose processes run.
fn told_end(ending: &Ending) -> Tell {
    match ending {
        Ok(code) => Tell::Ended { code: *code },
        Err(why) => Tell::Refused {
            why: format!("the tree of the session did not end: {why}"),
        },
    }
}

/// Removes what the keeper wrote in the session's `folder` as it ends: [`TREE`] where its tree
/// ended, and then [`REACH`]. A record removed after the reach would say for a moment that a tree
/// may run which ended; a record left after a failed end says that it may run (the module doc).
fn forget(folder: &Path, ending: &Ending) {
    if ending.is_ok() {
        let _ = fs::remove_file(folder.join(TREE));
    }
    let _ = fs::remove_file(folder.join(REACH));
}

/// When the line that begins at byte `at` of the stream in the session's `folder` came, by the clock
/// of the keeper that wrote it; none where no time is kept for it. Of two times kept for one byte
/// the last one counts, since a keeper that was killed can leave a time whose line it did not write.
pub fn arrived(folder: &Path, at: u64) -> io::Result<Option<Timestamp>> {
    let file = match File::open(folder.join(ARRIVED)) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut found = None;
    for line in BufReader::new(file).lines() {
        let line = line?;
        if let Some((begins, came)) = line.split_once(' ')
            && begins.parse() == Ok(at)
        {
            found = came
                .parse()
                .ok()
                .and_then(|came| Timestamp::from_unix_millis(came).ok());
        }
    }
    Ok(found)
}

/// The length of the stream, once a part of a line that a keeper that was killed left at its end
/// is ended with a line feed, so that the next line is a line of its own.
fn whole_lines(stream: &mut File) -> io::Result<u64> {
    let end = stream.seek(SeekFrom::End(0))?;
    if end == 0 {
        return Ok(0);
    }
    let mut last = [0_u8; 1];
    stream.seek(SeekFrom::Start(end - 1))?;
    stream.read_exact(&mut last)?;
    if last == *b"\n" {
        return Ok(end);
    }
    stream.write_all(b"\n")?;
    Ok(end + 1)
}

/// Writes the reach as one line on the standard output, which the daemon that started the keeper
/// reads, so that it needs no look at the file. Where nothing reads it, the line is let go.
fn tell_reach(reached: &[u8]) {
    let mut output = std::io::stdout().lock();
    let _ = output
        .write_all(reached)
        .and_then(|()| output.write_all(b"\n"))
        .and_then(|()| output.flush());
}

/// Starts the harness of `spec` in the tree of this process, its standard error to [`ERRORS`].
fn start(spec: &KeepSpec) -> io::Result<Tree> {
    let errors = append_own(&spec.folder.join(ERRORS))?;
    let holder = tree::hold_this_process()?;
    holder.start(Start {
        program: &spec.program,
        args: &spec.args,
        dir: &spec.dir,
        remove: &spec.remove,
        set: &spec.set,
        errors,
    })
}

/// Overwrites bytes that held a secret before they are let go.
fn wipe(mut bytes: Vec<u8>) {
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

/// A token that no other process can guess: 32 random bytes, in hexadecimal.
fn token() -> io::Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// A proof key that no other process can guess: 32 random bytes.
fn proof_key() -> io::Result<ProofKey> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(ProofKey::from_bytes(bytes))
}

/// Whether two tokens are the same, in a time that does not depend on where they differ.
fn same(given: &[u8], token: &[u8]) -> bool {
    given.len() == token.len()
        && given
            .iter()
            .zip(token)
            .fold(0_u8, |differ, (a, b)| differ | (a ^ b))
            == 0
}

/// The session that a keeper holds.
struct Keep {
    /// The token of [`Reach`].
    token: String,
    /// The proof key of [`Reach`].
    proof: ProofKey,
    /// The session's stream.
    path: PathBuf,
    /// The harness's standard input, until the harness ended.
    input: Mutex<Option<Input>>,
    /// What the harness's standard input was given and takes once ([`once`]); locked under `input`.
    given: Mutex<BTreeMap<String, Option<String>>>,
    /// The tree, until it ended.
    tree: Mutex<Option<Tree>>,
    /// How the end of the tree went, once it ended.
    code: Mutex<Option<Ending>>,
    /// The clock by which the end of the tree waits.
    clock: Arc<dyn Clock>,
    /// How long the end of the tree waits.
    bounds: Bounds,
    /// How long, in milliseconds, the keeper waits for everything before the ask of a connection.
    hello: u64,
    /// The connections answered now.
    places: Mutex<Places>,
    /// The stream and its end.
    state: Mutex<State>,
    /// Signalled as a line is appended, as the session ends and as an answer ends.
    changed: Condvar,
}

/// The stream of a session.
struct State {
    /// The file of the stream, which the keeper appends to.
    stream: File,
    /// The file of the times at which its lines came ([`ARRIVED`]).
    arrivals: File,
    /// The length of the stream.
    end: u64,
    /// How the end of the tree went, once the session ended.
    ended: Option<Ending>,
    /// The answers under way, which the keeper waits for before it ends, each until its connection
    /// is closed ([`Busy`]).
    busy: usize,
}

/// Locks `mutex`, and takes it as it is where a thread panicked while it held it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Keep {
    /// Takes the lines of the harness's output until it ends, or until a line cannot be kept.
    fn take_lines(&self, output: impl Read) {
        let mut reader = BufReader::new(output);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            if self.append(&line).is_err() {
                return;
            }
        }
    }

    /// Appends one line to the stream, and wakes each follower, which reads it from the file.
    fn append(&self, line: &[u8]) -> io::Result<()> {
        let mut state = lock(&self.state);
        // Before the line, so that a line that is read has its time. A time that cannot be kept
        // ends no session: what reads the line finds none.
        let came = format!("{} {}\n", state.end, self.clock.now().unix_millis());
        let _ = state.arrivals.write_all(came.as_bytes());
        state.stream.write_all(line)?;
        state.stream.write_all(b"\n")?;
        state.end += u64::try_from(line.len()).map_err(io::Error::other)? + 1;
        drop(state);
        self.changed.notify_all();
        Ok(())
    }

    /// Ends the tree where it still runs, and gives how its end went: the harness's exit code, or
    /// what still ran once the end's hard bound had passed.
    /// A tree taken with no ending kept, as where a panic within its end let the lock go, is told
    /// as an end that did not finish, never as an end.
    fn end_tree(&self) -> Ending {
        let mut held = lock(&self.tree);
        if let Some(tree) = held.take() {
            let input = lock(&self.input).take();
            *lock(&self.code) = Some(ending(tree.end(input, &*self.clock, self.bounds)));
        }
        drop(held);
        lock(&self.code)
            .clone()
            .unwrap_or_else(|| Err("the end of the tree did not finish".to_owned()))
    }

    /// Ends the session once the harness's output ended: ends the tree, tells each follower how
    /// its end went ([`told_end`]), removes what the keeper wrote in the session's `folder`
    /// ([`forget`]), and waits for the answers under way, each until its connection is closed
    /// ([`Busy`]). Gives how the end went.
    fn finish(&self, folder: &Path) -> Ending {
        let ending = self.end_tree();
        lock(&self.state).ended = Some(ending.clone());
        self.changed.notify_all();
        forget(folder, &ending);
        let mut state = lock(&self.state);
        while state.busy > 0 {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        drop(state);
        ending
    }

    /// Counts an answer under way, or one ended.
    fn busy(&self, more: bool) {
        let mut state = lock(&self.state);
        if more {
            state.busy += 1;
        } else {
            state.busy = state.busy.saturating_sub(1);
        }
        drop(state);
        self.changed.notify_all();
    }
}

/// An answer under way, counted in [`State::busy`] from the read of its ask until it is dropped,
/// which [`serve`] does only once the answer's connection is closed and its place given back. So
/// the keeper never ends with the connection of an answer open: a connection that a process leaves
/// open as it exits is reset on Windows, and the reset loses what its peer has not yet read, as the
/// last tells of a follower that reads them late.
struct Busy(Arc<Keep>);

impl Busy {
    /// Counts an answer of `keep` under way.
    fn new(keep: &Arc<Keep>) -> Self {
        keep.busy(true);
        Self(Arc::clone(keep))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.busy(false);
    }
}

/// The connections that a keeper answers: how many, and those that have not yet given the token,
/// the oldest first.
#[derive(Default)]
struct Places {
    /// The connections answered now, the shut ones among them until their answers end.
    live: usize,
    /// The number of the next connection.
    next: u64,
    /// The connections answered now that have not yet given the token, each by its number, with
    /// its stream and the flag that says that it was shut.
    before: VecDeque<(u64, Arc<TcpStream>, Arc<AtomicBool>)>,
}

/// A connection that the keeper answers, counted in [`Keep::places`] until it is dropped, which
/// lets go of the connection after its place: where its answer ended, the last hold of it, which
/// closes it.
struct Live {
    keep: Arc<Keep>,
    number: u64,
    /// Set once the keeper shut the connection for another, before its token.
    shut: Arc<AtomicBool>,
    /// The connection.
    stream: Arc<TcpStream>,
}

impl Live {
    /// The connection `stream` counted, where fewer than [`LIVE_MOST`] are. Where all are taken,
    /// the oldest connection that has not yet given the token is shut, its flag set, and `stream`
    /// counted in its place. The shut one is counted until its answer ends, which is at once: the
    /// shutdown ends a read that had begun on Linux and macOS, and on Windows the read is cancelled
    /// as well ([`cancel_read`]); its answer reads no more once its flag is set
    /// ([`Before::bound`]). No more than twice [`LIVE_MOST`] are ever counted. `None` where none
    /// can be shut.
    fn enter(keep: &Arc<Keep>, stream: Arc<TcpStream>) -> Option<Self> {
        let mut places = lock(&keep.places);
        if places.live >= LIVE_MOST {
            if places.live >= 2 * LIVE_MOST {
                return None;
            }
            let (_, oldest, shut) = places.before.pop_front()?;
            shut.store(true, Ordering::SeqCst);
            let _ = oldest.shutdown(Shutdown::Both);
            cancel_read(&oldest);
        }
        places.live += 1;
        let number = places.next;
        places.next += 1;
        let shut = Arc::new(AtomicBool::new(false));
        places
            .before
            .push_back((number, Arc::clone(&stream), Arc::clone(&shut)));
        Some(Self {
            keep: Arc::clone(keep),
            number,
            shut,
            stream,
        })
    }

    /// Takes the connection off those that have not yet given the token: it gave it, and is
    /// never shut for another.
    fn trusted(&self) {
        lock(&self.keep.places)
            .before
            .retain(|(number, _, _)| *number != self.number);
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let mut places = lock(&self.keep.places);
        places
            .before
            .retain(|(number, _, _)| *number != self.number);
        places.live -= 1;
    }
}

/// Ends at once a read of `stream` that another thread had begun: on Windows the shutdown of a
/// socket does not end it, so the read is cancelled (`CancelIoEx`), and the next read gives the
/// end of the connection. On Linux and macOS the shutdown ended it already.
#[cfg(windows)]
fn cancel_read(stream: &TcpStream) {
    use std::os::windows::io::AsRawSocket as _;
    // The handle of a socket is its raw socket, as Winsock gives it.
    #[allow(clippy::cast_possible_truncation)]
    let handle = stream.as_raw_socket() as windows_sys::Win32::Foundation::HANDLE;
    // SAFETY: the `Arc` of the caller holds the socket open through the call, so the handle names
    // this socket and no other. A null overlapped cancels every I/O of the handle that this
    // process began, a write as well as a read: neither caller has a write under way that is to
    // go on, since the one is shut and the other's follow ended.
    #[allow(unsafe_code)]
    unsafe {
        windows_sys::Win32::System::IO::CancelIoEx(handle, std::ptr::null());
    }
}

/// Ends at once a read of `stream` that another thread had begun: on Linux and macOS the
/// shutdown ended it already.
#[cfg(not(windows))]
fn cancel_read(_stream: &TcpStream) {}

/// Answers each connection on a thread of its own, at most [`LIVE_MOST`] at once ([`Live`]). A
/// connection that finds no place, or for which the system gives no thread, is closed unanswered.
/// An answer counted once its ask was read ([`Busy`]) is no longer counted only once its
/// connection is closed and its place given back.
fn serve(listener: &TcpListener, keep: &Arc<Keep>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let accepted = keep.clock.now();
        let Some(live) = Live::enter(keep, Arc::new(stream)) else {
            continue;
        };
        let _ = std::thread::Builder::new().spawn(move || {
            // The count of the answer is held before the place, and so dropped after it, also
            // where the answer panics: it falls only once the place, and with it the last hold of
            // the connection, is let go, which closes the connection, since the watch of a follow
            // ended within the answer.
            let mut counted = None;
            let place = live;
            {
                let before = Before {
                    clock: &*place.keep.clock,
                    accepted,
                    wait: place.keep.hello,
                    shut: &place.shut,
                };
                answer(&place, &before, &mut counted);
            }
            drop(place);
            drop(counted);
        });
    }
}

/// The wait of a connection before its ask: `wait` milliseconds from its accept, by the keeper's
/// clock, while the keeper has not shut it for another.
struct Before<'a> {
    clock: &'a dyn Clock,
    accepted: Timestamp,
    wait: u64,
    shut: &'a AtomicBool,
}

impl Before<'_> {
    /// Bounds the next read of `stream` by what is left of the wait. False once nothing is left, or
    /// once the keeper shut the connection.
    fn bound(&self, stream: &TcpStream) -> bool {
        if self.shut.load(Ordering::SeqCst) {
            return false;
        }
        let passed = self
            .clock
            .now()
            .since(self.accepted)
            .map_or(0, Duration::as_millis);
        let left = self.wait.saturating_sub(passed);
        left > 0
            && stream
                .set_read_timeout(Some(std::time::Duration::from_millis(left)))
                .is_ok()
    }
}

/// Whether a read was only interrupted by a signal. It is read again while the wait lasts and the
/// connection's flag is unset. The cancel of a read of a connection that the keeper shut
/// ([`cancel_read`]) is no such read: on Windows it gives os error 10004, of no kind that the
/// standard library names, which ends the line at once. A read whose bound passed is never read
/// again (the module doc).
fn interrupted(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Interrupted
}

/// One line of at most `most` bytes, without its line feed. `None` where the connection gave no
/// line feed within them, ended or failed before it, or where `ready`, asked before each read,
/// says that no read may wait. A read that was only interrupted is read again, as `ready` allows;
/// one whose bound passed ends the line.
fn line_of(
    reader: &mut impl BufRead,
    most: u64,
    mut ready: impl FnMut() -> bool,
) -> Option<Vec<u8>> {
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let mut line = Vec::new();
    loop {
        if line.len() >= most || !ready() {
            return None;
        }
        let read = match reader.fill_buf() {
            Ok(read) => read,
            Err(error) if interrupted(&error) => continue,
            Err(_) => return None,
        };
        let seen = &read[..read.len().min(most - line.len())];
        if seen.is_empty() {
            return None;
        }
        if let Some(at) = seen.iter().position(|byte| *byte == b'\n') {
            line.extend_from_slice(&seen[..at]);
            reader.consume(at + 1);
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Some(line);
        }
        let taken = seen.len();
        line.extend_from_slice(seen);
        reader.consume(taken);
    }
}

/// Answers the one ask of a connection: the proof of its nonce, then, where its token is the
/// keeper's, its ask, which it counts in `counted` once it is read ([`Busy`]). Everything before
/// the ask is read within `before`. A follow's watch has ended by the answer's end.
fn answer(live: &Live, before: &Before<'_>, counted: &mut Option<Busy>) {
    let (keep, stream) = (&*live.keep, &live.stream);
    let mut reader = BufReader::new(&**stream);
    let mut to = BufWriter::new(&**stream);
    let nonce = line_of(&mut reader, HELLO_MOST, || before.bound(stream))
        .and_then(|line| String::from_utf8(line).ok())
        .and_then(|line| Nonce::read(&line));
    let Some(nonce) = nonce else {
        let why = "no nonce on the first line";
        return refuse_hello(stream, &mut reader, &mut to, why, before);
    };
    let proof = keep.proof.prove(&nonce);
    if write_tell(&mut to, &Tell::Proof { proof }, &[]).is_err() {
        return;
    }
    let given = line_of(&mut reader, HELLO_MOST, || before.bound(stream));
    if !given.is_some_and(|given| same(&given, keep.token.as_bytes())) {
        let why = "the token is not the keeper's";
        return refuse_hello(stream, &mut reader, &mut to, why, before);
    }
    live.trusted();
    if stream.set_read_timeout(None).is_err() {
        return;
    }
    let ask = match line_of(&mut reader, ASK_MOST, || true)
        .map(|line| serde_json::from_slice::<Ask>(&line))
    {
        Some(Ok(ask)) => ask,
        Some(Err(error)) => return refuse(&mut to, &format!("no ask of a keeper: {error}")),
        None => return refuse(&mut to, "no ask of a keeper within its bound"),
    };
    *counted = Some(Busy::new(&live.keep));
    match ask {
        Ask::Follow { from } => {
            // A follow that the system gives no thread to watch is closed unanswered, as a
            // connection with no thread of its own is, and its follower asks again.
            if stream.set_write_timeout(Some(WRITE_WAIT)).is_ok()
                && let Ok((left, watch)) = watched(&live.keep, stream)
            {
                follow(&mut to, keep, from, &left);
                let_go(stream);
                // The watch holds the connection until its read ends, which `let_go` ends at
                // once: the connection then closes with the answer.
                let _ = watch.join();
            }
        }
        Ask::Send { line, by } => send(&mut to, keep, &line, by),
        Ask::End => {
            let _ = write_tell(&mut to, &told_end(&keep.end_tree()), &[]);
        }
    }
}

/// Watches the connection of a follow on a thread of its own, and gives the flag that the watch
/// sets, under the lock of the stream, once a read of the connection gives anything: its end, an
/// error, or a byte, none of which a follower sends after its ask; and the thread, which holds the
/// connection until it ends. It wakes the follow, which then ends and gives its place back
/// ([`follow`]): so a follow whose daemon went holds no place while the session writes nothing,
/// which the next line alone would show it by a failed write. The read waits without a bound,
/// which no timeout ends, since the token was given; [`let_go`] ends it once the follow ended.
fn watched(
    keep: &Arc<Keep>,
    stream: &Arc<TcpStream>,
) -> io::Result<(Arc<AtomicBool>, JoinHandle<()>)> {
    let left = Arc::new(AtomicBool::new(false));
    let (keep, stream, flag) = (Arc::clone(keep), Arc::clone(stream), Arc::clone(&left));
    std::thread::Builder::new()
        .stack_size(WATCH_STACK)
        .spawn(move || {
            let _ = (&*stream).read(&mut [0_u8; 1]);
            let state = lock(&keep.state);
            flag.store(true, Ordering::SeqCst);
            drop(state);
            keep.changed.notify_all();
        })
        .map(|watch| (left, watch))
}

/// Ends the watch of a follow whose answer ended ([`watched`]). The shutdown of the reading side
/// ends at once a read begun after it on the three systems, and one under way on Linux and macOS;
/// on Windows that one is cancelled ([`cancel_read`]). A follower sends nothing after its ask, so
/// the shutdown loses nothing of what the keeper told it.
fn let_go(stream: &TcpStream) {
    let _ = stream.shutdown(Shutdown::Read);
    cancel_read(stream);
}

/// Refuses a connection before its ask, and reads and lets go what it sends on, within
/// [`DRAIN_MOST`] bytes and what is left of `before`, so that the refusal is not lost to a reset.
fn refuse_hello(
    stream: &TcpStream,
    reader: &mut impl BufRead,
    to: &mut impl Write,
    why: &str,
    before: &Before<'_>,
) {
    refuse(to, why);
    if stream.shutdown(Shutdown::Write).is_err() {
        return;
    }
    let mut drained = 0;
    while drained < DRAIN_MOST && before.bound(stream) {
        let read = match reader.fill_buf() {
            Ok(read) => read,
            Err(error) if interrupted(&error) => continue,
            Err(_) => return,
        };
        let read = read.len();
        if read == 0 {
            return;
        }
        reader.consume(read);
        drained += u64::try_from(read).unwrap_or(u64::MAX);
    }
}

/// Tells that an ask is refused.
fn refuse(to: &mut impl Write, why: &str) {
    let _ = write_tell(
        to,
        &Tell::Refused {
            why: why.to_owned(),
        },
        &[],
    );
}

/// Writes the line of an [`Ask::Send`] on the harness's standard input, with its line feed in one
/// write, so that a line that was not written whole is none that the harness takes. A prompt whose id
/// it wrote before and a second answer to one request it does not write, and tells by which record
/// the first was sent ([`Tell::Before`]).
fn send(to: &mut impl Write, keep: &Keep, line: &str, by: Option<String>) {
    if line.contains('\n') {
        return refuse(to, "a line for the harness holds a line feed");
    }
    let mut input = lock(&keep.input);
    let this = once(line);
    let mut given = lock(&keep.given);
    if let Some(this) = &this
        && let Some(first) = given.get(this)
    {
        let before = Tell::Before {
            what: this.clone(),
            by: first.clone(),
        };
        drop(given);
        drop(input);
        let _ = write_tell(to, &before, &[]);
        return;
    }
    let written = input.as_mut().map_or_else(
        || Err(io::Error::other("the harness takes no input")),
        |input| {
            input.write_all(format!("{line}\n").as_bytes())?;
            input.flush()
        },
    );
    if written.is_ok()
        && let Some(this) = this
    {
        given.insert(this, by);
    }
    drop(given);
    drop(input);
    match written {
        Ok(()) => {
            let _ = write_tell(to, &Tell::Sent, &[]);
        }
        Err(error) => refuse(to, &format!("the line was not written: {error}")),
    }
}

/// What of `line` the harness takes once, in words that name it: a prompt with an id, which is a
/// message of the user whose `uuid` is text (`hive_claude::steer::prompt`), and the answer to a
/// request of the harness, which is a `control_response` under its `request_id`. A call that asks
/// again asks under another request, and may be answered again. `None` for every other line.
pub fn once(line: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    match value.get("type")?.as_str()? {
        "user" => Some(the_prompt(value.get("uuid")?.as_str()?)),
        "control_response" => Some(format!(
            "the answer to the request {}",
            value.get("response")?.get("request_id")?.as_str()?
        )),
        _ => None,
    }
}

/// The words in which [`once`] names the prompt of the id `id`.
pub fn the_prompt(id: &str) -> String {
    format!("the prompt {id}")
}

/// Gives a follower the lines of the stream from `from`, which is 0 or the byte after a line feed
/// of the stream: those in the file first and each new one as it is appended, each read from the
/// file, and then the end of the session, as [`told_end`] tells it. It ends without a word once
/// `left` is set: the follower went ([`watched`]).
fn follow(to: &mut impl Write, keep: &Keep, from: u64, left: &AtomicBool) {
    let end = lock(&keep.state).end;
    if from > end {
        return refuse(to, "the stream does not reach that byte");
    }
    let Ok(mut file) = File::open(&keep.path) else {
        return refuse(to, "the stream cannot be read");
    };
    if from > 0 {
        let mut before = [0_u8; 1];
        let read = file
            .seek(SeekFrom::Start(from - 1))
            .and_then(|_| file.read_exact(&mut before));
        if read.is_err() || before != *b"\n" {
            return refuse(to, "that byte does not begin a line of the stream");
        }
    }
    let mut at = from;
    loop {
        let (until, ended) = {
            let mut state = lock(&keep.state);
            while state.end == at && state.ended.is_none() && !left.load(Ordering::SeqCst) {
                state = keep
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if left.load(Ordering::SeqCst) {
                return;
            }
            (state.end, state.ended.clone())
        };
        if replay(to, &mut file, at, until).is_err() {
            return;
        }
        at = until;
        if let Some(ending) = ended {
            let _ = write_tell(to, &told_end(&ending), &[]);
            return;
        }
    }
}

/// Gives the lines of the stream's file from byte `from` to byte `until`.
fn replay(to: &mut impl Write, file: &mut File, from: u64, until: u64) -> io::Result<()> {
    file.seek(SeekFrom::Start(from))?;
    let mut lines = BufReader::new(Read::by_ref(file).take(until - from));
    let mut at = from;
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = lines.read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok(());
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        let len = line.len() as u64;
        write_tell(to, &Tell::Line { at, len }, &line)?;
        at += read as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> KeepSpec {
        KeepSpec {
            program: PathBuf::from("/opt/harness/bin/harness"),
            args: vec!["-p".into()],
            remove: vec!["CLAUDE_CODE_EFFORT_LEVEL".into()],
            set: vec![("ANTHROPIC_API_KEY".into(), "invented-key-0000".into())],
            dir: PathBuf::from("/srv/orchard"),
            folder: PathBuf::from("/srv/hive/sessions/one"),
        }
    }

    #[test]
    fn the_debug_of_a_spec_names_the_variables_set_and_none_of_their_values() {
        let shown = format!("{:?}", spec());
        assert!(shown.contains("ANTHROPIC_API_KEY"), "{shown}");
        assert!(!shown.contains("invented"), "{shown}");
    }

    #[test]
    fn the_debug_of_a_reach_shows_no_part_of_its_token_or_its_key() {
        let reach = Reach {
            port: 4100,
            token: "a5".repeat(32),
            proof: ProofKey::from_bytes([0xb7; 32]),
            keeper: 41,
            since: Timestamp::MIN,
        };
        let shown = format!("{reach:?}");
        assert!(!shown.contains("a5a5"), "{shown}");
        assert!(!shown.contains("b7b7"), "{shown}");
    }

    #[test]
    fn a_spec_with_a_field_that_no_keeper_knows_is_refused() {
        let mut value = serde_json::to_value(spec()).expect("a spec as JSON");
        value["shell"] = serde_json::Value::Bool(true);
        assert!(serde_json::from_value::<KeepSpec>(value).is_err());
    }

    #[test]
    fn a_line_told_is_read_back_whole() {
        let line = b"{\"type\":\"result\"}\r\x00\xff".to_vec();
        let mut wire = Vec::new();
        write_tell(
            &mut wire,
            &Tell::Line {
                at: 7,
                len: line.len() as u64,
            },
            &line,
        )
        .expect("told");
        write_tell(&mut wire, &Tell::Ended { code: Some(0) }, &[]).expect("told");
        let mut reader = BufReader::new(wire.as_slice());
        assert_eq!(
            read_tell(&mut reader).expect("read"),
            Some((
                Tell::Line {
                    at: 7,
                    len: line.len() as u64
                },
                line
            ))
        );
        assert_eq!(
            read_tell(&mut reader).expect("read"),
            Some((Tell::Ended { code: Some(0) }, Vec::new()))
        );
        assert_eq!(read_tell(&mut reader).expect("read"), None);
    }

    #[test]
    fn a_token_is_the_same_only_where_every_byte_is() {
        assert!(same(b"ab12", b"ab12"));
        assert!(!same(b"ab13", b"ab12"));
        assert!(!same(b"ab1", b"ab12"));
        assert!(!same(b"", b"ab12"));
    }

    #[test]
    fn a_line_before_the_ask_is_taken_only_within_its_bound() {
        let mut reader = BufReader::new(&b"0123456789abcdef0123456789abcdef\r\nrest"[..]);
        assert_eq!(
            line_of(&mut reader, HELLO_MOST, || true),
            Some(b"0123456789abcdef0123456789abcdef".to_vec())
        );
        let long = vec![b'a'; 1024 * 1024];
        assert_eq!(
            line_of(&mut BufReader::new(long.as_slice()), HELLO_MOST, || true),
            None
        );
        let mut whole = b"a".repeat(127);
        whole.push(b'\n');
        assert_eq!(
            line_of(&mut BufReader::new(whole.as_slice()), HELLO_MOST, || true),
            Some(b"a".repeat(127))
        );
        whole.insert(0, b'a');
        assert_eq!(
            line_of(&mut BufReader::new(whole.as_slice()), HELLO_MOST, || true),
            None
        );
        assert_eq!(
            line_of(
                &mut BufReader::new(&b"no line feed"[..]),
                HELLO_MOST,
                || true
            ),
            None
        );
    }

    #[test]
    fn a_line_before_the_ask_ends_where_its_wait_has_passed() {
        // A sender that gives one byte at each read: the line is read while the wait lasts, and
        // not once it has passed, whatever came before.
        let mut reader = BufReader::with_capacity(1, &b"0123456789\n"[..]);
        let mut reads = 0;
        assert_eq!(
            line_of(&mut reader, HELLO_MOST, || {
                reads += 1;
                reads <= 5
            }),
            None
        );
        let mut reader = BufReader::with_capacity(1, &b"0123456789\n"[..]);
        assert_eq!(
            line_of(&mut reader, HELLO_MOST, || true),
            Some(b"0123456789".to_vec())
        );
    }

    #[test]
    fn a_length_of_a_line_that_no_bytes_follow_makes_no_room_and_no_panic() {
        for len in [u64::MAX, u64::MAX - 1, 1 << 40, 5] {
            let mut wire = serde_json::to_vec(&Tell::Line { at: 0, len }).expect("a tell as JSON");
            wire.extend_from_slice(b"\nabc\n");
            let read = read_tell(&mut BufReader::new(wire.as_slice()));
            assert!(
                read.is_err(),
                "a line of {len} bytes after 4 was read: {read:?}"
            );
        }
    }

    #[test]
    fn a_tell_longer_than_a_keeper_tells_is_refused() {
        let mut long = b"{\"tell\":\"refused\",\"why\":\"".to_vec();
        long.extend(std::iter::repeat_n(b'a', 8192));
        long.extend_from_slice(b"\"}\n");
        assert!(read_tell(&mut BufReader::new(long.as_slice())).is_err());
    }

    #[test]
    fn an_end_is_asked_with_no_field() {
        assert_eq!(
            serde_json::to_string(&Ask::End).expect("an ask as JSON"),
            "{\"ask\":\"end\"}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_start_of_a_process_is_the_same_at_each_look() {
        let first = start_of(std::process::id());
        assert!(first.is_some());
        assert_eq!(start_of(std::process::id()), first);
    }

    #[test]
    fn a_connection_that_the_keeper_shut_is_read_no_more_while_its_wait_lasts() {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let port = listener.local_addr().expect("the port's address").port();
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("a connection");
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let clock = hive_core::clock::SimulatedClock::new(at);
        let shut = AtomicBool::new(false);
        let before = Before {
            clock: &clock,
            accepted: at,
            wait: 20_000,
            shut: &shut,
        };
        assert!(
            before.bound(&stream),
            "a connection within its wait may not be read"
        );
        shut.store(true, Ordering::SeqCst);
        assert!(
            !before.bound(&stream),
            "a connection that the keeper shut is read again within its wait"
        );
        shut.store(false, Ordering::SeqCst);
        clock.advance(Duration::from_millis(20_000).expect("a duration"));
        assert!(!before.bound(&stream), "a connection is read past its wait");
    }

    /// The id of a prompt is kept as written only once its line was: where the harness took no line,
    /// the prompt asked again is not taken for one that reached it.
    #[test]
    fn a_line_that_was_not_written_takes_no_id() {
        let folder = hive_testkit::runner::home::Home::new("keeper-unwritten").expect("a folder");
        let (keep, _) = kept(folder.folder(), None);
        for line in [
            r#"{"type":"user","uuid":"0d6b4ff2-7c1e-4b3a-9f0e-5a2c8d7e1b64"}"#,
            r#"{"type":"control_response","response":{"request_id":"req-1"}}"#,
        ]
        .repeat(2)
        {
            let mut told = Vec::new();
            send(&mut told, &keep, line, Some("record-1".to_owned()));
            let told = String::from_utf8_lossy(&told).into_owned();
            assert!(told.contains("was not written"), "{told}");
        }
    }

    /// A prompt is taken once under its id, and a request takes one answer, whatever a second one
    /// says; an answer to another request, a prompt without an id and an interrupt are taken as
    /// often as they come.
    #[test]
    fn a_prompt_and_the_answer_to_a_request_are_what_the_harness_takes_once() {
        let (yes, no) = (
            hive_claude::steer::allow("req-1", &serde_json::json!({})),
            hive_claude::steer::deny("req-1"),
        );
        assert_eq!(
            once(&yes).as_deref(),
            Some("the answer to the request req-1")
        );
        assert_eq!(once(&yes), once(&no));
        assert_ne!(once(&no), once(&hive_claude::steer::deny("req-2")));
        let id = hive_core::id::ExternalId::from_reported("prompt-1").expect("an id");
        assert_eq!(
            once(&hive_claude::steer::prompt("Go on.", Some(&id))).as_deref(),
            Some("the prompt prompt-1")
        );
        for line in [
            hive_claude::steer::prompt("Go on.", None),
            hive_claude::steer::interrupt("req-1"),
            "no JSON".to_owned(),
        ] {
            assert_eq!(once(&line), None, "{line}");
        }
    }

    #[test]
    fn an_end_that_left_a_process_of_the_tree_running_is_told_as_a_refusal_that_names_it() {
        assert_eq!(told_end(&Ok(Some(3))), Tell::Ended { code: Some(3) });
        assert_eq!(told_end(&Ok(None)), Tell::Ended { code: None });
        let left = "the tree of the harness 4242 still runs 20000 ms after its hard end";
        match told_end(&Err(left.to_owned())) {
            Tell::Refused { why } => assert!(why.contains(left), "{why}"),
            other => panic!(
                "an end that left a process running was told as {other:?}: look at told_end in crates/hive/src/daemon/launched/keeper.rs"
            ),
        }
    }

    #[test]
    fn a_keeper_that_ends_leaves_the_record_of_its_tree_only_where_the_tree_did_not_end() {
        let home = hive_testkit::runner::home::Home::new("keeper-forget").expect("a folder");
        let folder = home.folder();
        for (ending, left) in [(Ok(Some(0)), false), (Err("still runs".to_owned()), true)] {
            fs::write(folder.join(REACH), b"{}").expect("a reach");
            fs::write(folder.join(TREE), b"{}").expect("a record");
            forget(folder, &ending);
            assert!(
                !folder.join(REACH).exists(),
                "the reach outlives its keeper"
            );
            assert_eq!(
                folder.join(TREE).exists(),
                left,
                "after {ending:?} the record of the tree is not where it says whether the tree may run: look at forget in crates/hive/src/daemon/launched/keeper.rs"
            );
        }
    }

    /// A keeper of a session in `folder` whose stream holds one line and whose tree was ended
    /// before as `code` says, with no tree and no harness, answering on the loopback address until
    /// the test's process ends, its clock standing; and its reach.
    fn kept(folder: &Path, code: Option<Ending>) -> (Arc<Keep>, Reach) {
        let path = folder.join(STREAM);
        let mut stream = append_own(&path).expect("the stream");
        stream.write_all(b"{\"n\":1}\n").expect("a line");
        let arrivals = append_own(&folder.join(ARRIVED)).expect("the times");
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let keep = Arc::new(Keep {
            token: "ab".repeat(32),
            proof: ProofKey::from_bytes([0x17; 32]),
            path,
            input: Mutex::new(None),
            given: Mutex::default(),
            tree: Mutex::new(None),
            code: Mutex::new(code),
            clock: Arc::new(hive_core::clock::SimulatedClock::new(at)),
            bounds: bounds(),
            hello: 20_000,
            places: Mutex::new(Places::default()),
            state: Mutex::new(State {
                stream,
                arrivals,
                end: 8,
                ended: None,
                busy: 0,
            }),
            changed: Condvar::new(),
        });
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let reach = Reach {
            port: listener.local_addr().expect("the port's address").port(),
            token: keep.token.clone(),
            proof: keep.proof.clone(),
            keeper: std::process::id(),
            since: at,
        };
        let served = Arc::clone(&keep);
        std::thread::spawn(move || serve(&listener, &served));
        (keep, reach)
    }

    /// The time of a line is the one at which the keeper wrote it, whenever it is asked. A line with
    /// no time has none, and so has one whose time a killed keeper cut; a time without its line gives
    /// way to that of the line which begins there after all.
    #[test]
    fn a_line_has_the_time_at_which_it_came_and_none_where_none_is_kept() {
        let home = hive_testkit::runner::home::Home::new("keeper-arrived").expect("a folder");
        let folder = home.folder();
        assert_eq!(arrived(folder, 0).expect("no file is no error"), None);
        let (keep, _) = kept(folder, None);
        keep.append(b"{\"n\":2}").expect("a line");
        keep.append(b"").expect("an empty line");
        let came = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        assert_eq!(
            arrived(folder, 0).expect("the times"),
            None,
            "it was there before"
        );
        assert_eq!(arrived(folder, 8).expect("the times"), Some(came));
        assert_eq!(arrived(folder, 16).expect("the times"), Some(came));
        assert_eq!(arrived(folder, 17).expect("the times"), None);
        let later = came.unix_millis() + 5;
        fs::write(
            folder.join(ARRIVED),
            format!("8 {}\n8 {later}\n16 \n17 soon\n18", came.unix_millis()),
        )
        .expect("the times");
        let at = |byte| arrived(folder, byte).expect("the times");
        assert_eq!(at(8).map(Timestamp::unix_millis), Some(later));
        assert_eq!([at(16), at(17), at(18)], [None; 3]);
    }

    /// What the keeper tells next on `connection`, within five seconds.
    fn next_told(connection: &mut BufReader<TcpStream>) -> Tell {
        connection
            .get_ref()
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .expect("a bound of the reads");
        read_tell(connection)
            .expect("a tell within five seconds")
            .expect("a tell before the end of the connection")
            .0
    }

    /// The words of an end of a tree that left a process running, as `Tree::end` gives them.
    const STILL_RUNS: &str = "the tree of the harness 4242 still runs 30000 ms after its hard end";

    #[test]
    fn the_ending_of_a_tree_that_did_not_end_is_its_error_and_is_told_as_a_refusal() {
        let failed = ending(Err(io::Error::new(io::ErrorKind::TimedOut, STILL_RUNS)));
        assert_eq!(
            failed,
            Err(STILL_RUNS.to_owned()),
            "an end of a tree that failed is not its error: look at ending in crates/hive/src/daemon/launched/keeper.rs"
        );
        assert!(
            matches!(told_end(&failed), Tell::Refused { why } if why.contains(STILL_RUNS)),
            "{:?}",
            told_end(&failed)
        );
        assert_eq!(ending(Ok(None)), Ok(None));
    }

    #[test]
    fn a_failed_end_of_the_tree_is_told_to_the_end_and_to_each_follower_and_keeps_the_record() {
        let home = hive_testkit::runner::home::Home::new("keeper-failed-end").expect("a folder");
        let folder = home.folder();
        fs::write(folder.join(REACH), b"{}").expect("a reach");
        fs::write(folder.join(TREE), b"{}").expect("a record");
        let failed = ending(Err(io::Error::new(io::ErrorKind::TimedOut, STILL_RUNS)));
        let (keep, reach) = kept(folder, Some(failed));
        let refused =
            |tell: &Tell| matches!(tell, Tell::Refused { why } if why.contains(STILL_RUNS));
        let mut follower = ask(&reach, &Ask::Follow { from: 0 }).expect("a follow");
        assert_eq!(next_told(&mut follower), Tell::Line { at: 0, len: 7 });
        let mut end = ask(&reach, &Ask::End).expect("an end");
        let told = next_told(&mut end);
        assert!(
            refused(&told),
            "an end that left a process running was answered {told:?}: look at answer in crates/hive/src/daemon/launched/keeper.rs"
        );
        // The harness's output ended, and the keeper finishes the session.
        assert_eq!(keep.finish(folder), Err(STILL_RUNS.to_owned()));
        let told = next_told(&mut follower);
        assert!(
            refused(&told),
            "a follower of a session whose tree did not end was told {told:?}: look at follow in crates/hive/src/daemon/launched/keeper.rs"
        );
        assert!(
            folder.join(TREE).exists(),
            "the record of a tree that did not end was removed: look at finish in crates/hive/src/daemon/launched/keeper.rs"
        );
        assert!(
            !folder.join(REACH).exists(),
            "the reach outlives its keeper"
        );
    }

    #[test]
    fn a_tree_taken_with_no_ending_kept_is_no_end() {
        let home = hive_testkit::runner::home::Home::new("keeper-no-ending").expect("a folder");
        let (keep, _) = kept(home.folder(), None);
        assert!(
            keep.end_tree().is_err(),
            "a tree taken with no ending kept was taken for ended: look at end_tree in crates/hive/src/daemon/launched/keeper.rs"
        );
    }

    /// A reader of the test whose reads give these, in their order, and then the end.
    struct Reads(VecDeque<io::Result<Vec<u8>>>);

    impl Read for Reads {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            match self.0.pop_front() {
                None => Ok(0),
                Some(Err(error)) => Err(error),
                Some(Ok(bytes)) => {
                    let read = bytes.len().min(into.len());
                    into[..read].copy_from_slice(&bytes[..read]);
                    Ok(read)
                }
            }
        }
    }

    #[test]
    fn a_read_whose_bound_passed_ends_the_line_and_an_interrupted_one_is_read_again() {
        let after = |kind: io::ErrorKind| {
            let reads = VecDeque::from([Err(io::Error::from(kind)), Ok(b"nonce\n".to_vec())]);
            line_of(&mut BufReader::new(Reads(reads)), HELLO_MOST, || true)
        };
        for kind in [io::ErrorKind::TimedOut, io::ErrorKind::WouldBlock] {
            assert_eq!(
                after(kind),
                None,
                "a read that its bound ended ({kind:?}) was read again, which on Windows may lose a byte: look at line_of in crates/hive/src/daemon/launched/keeper.rs"
            );
        }
        assert_eq!(after(io::ErrorKind::Interrupted), Some(b"nonce".to_vec()));
    }

    #[test]
    fn a_read_before_the_ask_waits_all_that_is_left_of_the_wait() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let stream = TcpStream::connect(listener.local_addr().expect("the port's address"))
            .expect("a connection");
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let clock = hive_core::clock::SimulatedClock::new(at);
        let shut = AtomicBool::new(false);
        let before = Before {
            clock: &clock,
            accepted: at,
            wait: 20_000,
            shut: &shut,
        };
        for (passed, left) in [(0, 20), (5_000, 15)] {
            clock.set(Timestamp::from_unix_millis(1_790_000_000_000 + passed).expect("a time"));
            assert!(before.bound(&stream));
            assert_eq!(
                stream.read_timeout().expect("the bound of the reads"),
                Some(std::time::Duration::from_secs(left)),
                "a read before the ask waits less than what is left of the wait: look at Before::bound in crates/hive/src/daemon/launched/keeper.rs"
            );
        }
    }

    #[test]
    fn a_follow_that_ends_ends_the_read_of_its_watch_under_way() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let _daemon = TcpStream::connect(listener.local_addr().expect("the port's address"))
            .expect("a connection");
        let (follow, _) = listener.accept().expect("the connection");
        let follow = Arc::new(follow);
        let (ended, end) = std::sync::mpsc::channel();
        let watch = Arc::clone(&follow);
        std::thread::spawn(move || {
            let _ = (&*watch).read(&mut [0_u8; 1]);
            let _ = ended.send(());
        });
        // A pause in which the watch's read begins: on Windows the shutdown alone ends no read
        // that is under way.
        let (_open, pause) = std::sync::mpsc::channel::<()>();
        let _ = pause.recv_timeout(std::time::Duration::from_millis(300));
        let_go(&follow);
        assert!(
            end.recv_timeout(std::time::Duration::from_secs(3)).is_ok(),
            "the read of a watch under way outlived the end of its follow: look at let_go and cancel_read in crates/hive/src/daemon/launched/keeper.rs"
        );
    }

    #[test]
    fn a_keeper_ends_only_once_the_connection_of_each_answer_is_closed() {
        let home = hive_testkit::runner::home::Home::new("keeper-closed").expect("a folder");
        let folder = home.folder().to_owned();
        let (keep, reach) = kept(&folder, Some(Ok(Some(0))));
        let mut follower = ask(&reach, &Ask::Follow { from: 0 }).expect("a follow");
        assert_eq!(next_told(&mut follower), Tell::Line { at: 0, len: 7 });
        // The places held, so that the follow's answer, which ends once it told the end, cannot
        // give back its place, and with it its connection.
        let places = lock(&keep.places);
        let (finished, done) = std::sync::mpsc::channel();
        let finishing = Arc::clone(&keep);
        std::thread::spawn(move || {
            let _ = finished.send(finishing.finish(&folder));
        });
        assert!(
            done.recv_timeout(std::time::Duration::from_millis(500))
                .is_err(),
            "the keeper ended with the connection of an answer open, which Windows resets as the process exits: look at Busy and serve in crates/hive/src/daemon/launched/keeper.rs"
        );
        drop(places);
        assert_eq!(
            done.recv_timeout(std::time::Duration::from_secs(5)),
            Ok(Ok(Some(0)))
        );
        assert_eq!(next_told(&mut follower), Tell::Ended { code: Some(0) });
        assert!(
            matches!(read_tell(&mut follower), Ok(None)),
            "the keeper ended and left the connection of a follow open"
        );
    }

    /// A write of an ask that fails says that the keeper may have it, whatever kind its error has.
    #[test]
    fn a_failed_write_of_an_ask_says_that_it_may_have_gone_out() {
        struct Breaks;
        impl Write for Breaks {
            fn write(&mut self, words: &[u8]) -> io::Result<usize> {
                match words {
                    [_] => Err(io::ErrorKind::ConnectionReset.into()),
                    more => Ok(more.len() - 1),
                }
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let failed = go_out(&mut Breaks, b"the ask\n").expect_err("the last byte does not go out");
        assert!(Untold::is(&failed), "{failed:?}");
    }
}
