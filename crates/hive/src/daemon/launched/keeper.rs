//! The keeper of one launched session: the program in its mode `keep`.
//!
//! The daemon starts a keeper for each session that it launches, detached from itself, and hands
//! it what the session starts with ([`KeepSpec`]) on its standard input, which the keeper reads to
//! its end before it starts anything: so a key of an API account is in no argument and no file.
//! The name of the start stands before that, and the keeper takes it first ([`claim`]): it ends where the daemon called that
//! start off.
//! The keeper answers the daemon on a port of the loopback address, which it writes with a token
//! and a proof key of its own in [`REACH`] in the session's folder, readable by its user alone, and
//! as one line on its standard output for the daemon that started it, and then holds its own
//! process ([`super::tree`]) and starts the harness in the tree, whose program runs only once the
//! keeper recorded the tree in [`TREE`]: so a keeper that is ended at any moment leaves no harness that
//! nothing names. It then:
//!
//! - appends each line that the harness writes on its standard output, whole and of any length,
//!   to the session's stream ([`STREAM`] in the session's folder, for its user alone), and what
//!   the harness writes on its standard error to [`ERRORS`], both masked (What is stored), and a line that
//!   tells of a hook without what the hook wrote ([`rest::without_output`]), and keeps
//!   when each line of the stream came in [`ARRIVED`], since the harness states no time on them and a
//!   daemon may read them hours later;
//! - answers each connection, which carries one [`Ask`], as [`ask`] sends it: [`Ask::Follow`]
//!   gives the lines of the stream from the start of a line on, each read from the file, those
//!   written before and each new one as it is written, and then the end of the session;
//!   [`Ask::Send`] writes one line on the harness's standard input, and refuses a prompt whose id it
//!   wrote before and a second answer to one request, so that a prompt that a daemon sends again
//!   after its restart reaches the harness once, and a call takes no second verdict from a daemon
//!   that does not know the first ([`once`]): it names the record of the first, so that the daemon
//!   tells the same answer sent again from another one. The id is what makes a prompt one: the same
//!   words under another id are another prompt, and reach the harness as well; [`Ask::LeftBehind`] says how
//!   many programs run in the tree that the harness does not hold, as one that a shell left running, so that
//!   nobody ends them unasked with a session that only rests; [`Ask::Prompted`] says whether it wrote any prompt, so that
//!   a daemon that starts again knows of a launch that was cut whether the session had its brief; [`Ask::End`] ends the tree,
//!   politely and then hard ([`Tree::end`]), and answers once none of it runs. It never waits for a
//!   line that the harness does not read: the hard end of the tree ends the write of that line;
//! - ends the tree once the harness's output ends, as where the harness ended by itself, tells each
//!   follower that the session ended, removes [`TREE`] and then [`REACH`], and ends itself with the
//!   harness's code once the connection of each answer under way is closed ([`Busy`]), which is one
//!   from its token on, so that an ask on its way as the session ends is answered: Windows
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
//! keeper compares before it reads the ask. Each line is bounded, and everything that the keeper
//! reads of a connection up to the end of its ask, the drain of a refusal too, is read within one
//! wait counted from the connection's accept by the keeper's clock ([`HELLO_WAIT`] in the mode
//! `keep`), each read of it bounded by what is left of that wait. A read whose bound passes ends
//! the hello: it is never read again, since on Windows a receive that its timeout ended may lose a
//! byte or break the connection. The keeper answers at most [`LIVE_MOST`] connections at once that
//! have not yet given the token; one more takes the place of the oldest of them, which it shuts.
//! The answer of a shut connection ends at once: on Linux and
//! macOS the shutdown ends a read that had begun, and on Windows, where it does not, the keeper
//! cancels that read as well. So no user of the node without the token can make the keeper hold
//! memory or threads, or keep the daemon out: that would take [`LIVE_MOST`] connections opened
//! within the daemon's own hello, which on the loopback address is well under a millisecond. Of the
//! follows and the sends it answers [`LIVE_MOST`] at once, and an end always.
//!
//! The lines for the harness go one after another ([`Turn`]). A harness that does not read holds the
//! one that is written, for as long as it runs. Those behind it wait for [`SEND_WAIT`] at the most,
//! [`SENDS_MOST`] are on their way at once, and what has no turn is told as not taken, with nothing
//! of it written ([`Tell::NotYet`]). An end waits for none of them, and once it began no line is
//! taken: those that wait and those that come are refused at once, so the keeper stays after the end
//! for no line but the one that is written, for [`SEND_WAIT`] at the most, counted from when it left
//! the output.
//!
//! A process that left the tree may hold the harness's output open after the tree ended. The
//! keeper reads on until no line came for [`OUTPUT_WAIT`], within which it has what the tree wrote
//! before its end. A line begins the wait again, since what came late may be the keeper's own doing:
//! a write to its disk that stood for all of the wait. It begins again [`OUTPUT_AGAIN`] times at the
//! most, and for no more than a pipe holds ([`PIPE_MOST`]), so a process that goes on writing does
//! not hold the keeper. Then the keeper takes no more of the output, tells each follower so
//! ([`Tell::Held`]) and ends as it does otherwise. Where the end of the tree failed, a process of the
//! tree may still run and write, so the keeper reads on until the output ends.
//!
//! # What is stored
//!
//! No value of the vault stands in a file of the session. The spec holds what the keeper searches by
//! ([`Sought`]), and a keeper that cannot search by it starts no harness. Each line of the output is
//! masked before it is written ([`Keeping::line`]), and every follower reads it from the file, so the
//! places of the lines are those of what is stored. Of a line that is no JSON the length alone is
//! stored, as of the last one where the harness ended inside it. The standard error comes through a
//! pipe, and as much of it as the longest value takes is held back until more comes or the session ends
//! ([`Flow`]). [`Ask::Seek`] gives a running keeper what it searches by from then on beside what it was
//! given before, as where the person puts a value into the vault. What was written before stays as it is.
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
use std::io::{self, BufRead, BufReader, BufWriter, PipeWriter, Read, Seek as _, SeekFrom, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use hive_api::contract::proof::{Nonce, ProofKey};
use hive_claude::launch::rest;
use hive_claude::launch::spawn::Untold;
use hive_core::clock::Clock;
use hive_core::event::EventId;
use hive_core::time::{Duration, Timestamp};
use serde::{Deserialize, Serialize};

use super::acts::act;
use super::claim;
use super::start::{Input, Known, Start};
use super::tree::{self, Bounds, Tree};
use crate::daemon::home::{append_own, make_own_folder, write_own_file};
use crate::sanitizer::keeping::{Flow, Keeping, NotWhole, Sought};

/// The session's stream, in its folder: each line that the harness wrote, in its order.
pub const STREAM: &str = "stream.jsonl";

/// When each line of the stream came, in the session's folder: for each a line with the byte of the
/// stream at which it begins and the time by the keeper's clock, in milliseconds ([`arrived`]).
pub const ARRIVED: &str = "arrived.txt";

/// Where the keeper of a session that runs is reached, in its folder ([`Reach`]).
pub const REACH: &str = "keeper.json";

/// The record of the tree of a session that runs, in its folder ([`Record`]).
pub const TREE: &str = "tree.json";

/// What the harness wrote on its standard error, masked, in the session's folder.
pub const ERRORS: &str = "harness.err";

/// The most of the standard error that is read at once.
const ERRORS_ROOM: usize = 64 * 1024;

/// The room through which an ask is read ([`Through`]).
const ASK_ROOM: usize = 8 * 1024;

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

/// The most connections of each of two kinds that a keeper answers at once. Of those that have not
/// yet given the token, one more takes the place of the oldest, which is shut. Of the follows and
/// the sends, one more is not taken now ([`Tell::NotYet`]). An end needs no place of either, so
/// nothing else keeps it out.
pub const LIVE_MOST: usize = 64;

/// The most lines on their way to the harness at once: the one that is written, and those that wait
/// for it. One more is refused at once, and may be sent again ([`Tell::NotYet`]).
pub const SENDS_MOST: usize = 8;

/// How long, in milliseconds, a line waits for those before it: half of what the daemon waits for
/// its answer (`ANSWER_WAIT` of [`super::spawn`]), so that the daemon hears that nothing of it was
/// written.
pub const SEND_WAIT: u64 = 30_000;

/// How long, in milliseconds, the keeper waits after the end of the tree for one more line of the
/// harness's output. What the tree wrote before its end waits in the pipe ([`PIPE_MOST`]).
pub const OUTPUT_WAIT: u64 = 10_000;

/// How often a line that came begins [`OUTPUT_WAIT`] again. A write of the keeper that stands is one
/// wait however long it stands, so this bounds the lines of a process outside of the tree alone.
pub const OUTPUT_AGAIN: u32 = 5;

/// The most bytes that a pipe holds, and so the most that the tree can have left in its output.
pub const PIPE_MOST: u64 = 1 << 20;

/// How long the keeper of the mode `keep` waits for everything before the ask of a connection,
/// from its accept, and the daemon for each read of the keeper's proof.
pub const HELLO_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// How long the keeper waits for a follower to take what it writes before it lets the follower go.
pub const WRITE_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The room in which a spec is written and read first. One that needs more moves, and the place that
/// it leaves is overwritten ([`Wiped`]).
const SPEC_ROOM: usize = 64 * 1024;

/// The most connections counted at once, whatever they do: those that have not yet given the token,
/// the follows and the sends, and as many again for the ends and for the shut ones whose answers end.
const COUNTED_MOST: usize = 4 * LIVE_MOST;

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
/// variables set and none of their values, and each value is overwritten as it is let go.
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
    /// of them, and is in nothing that the keeper writes. They go to the keeper as [`plain`] says.
    #[serde(rename = "set_hex", with = "plain")]
    pub set: Vec<(String, String)>,
    /// Its working folder, the workspace.
    pub dir: PathBuf,
    /// The session's own folder, which holds its stream and [`REACH`].
    pub folder: PathBuf,
    /// What the output of the session is searched by before it is stored.
    pub sought: Sought,
}

impl KeepSpec {
    /// Takes the variables that are set, and gives the places of their values, overwritten. What the
    /// output is searched by is overwritten as well.
    fn wiped(&mut self) -> Vec<Vec<u8>> {
        self.sought.wipe();
        std::mem::take(&mut self.set)
            .into_iter()
            .map(|(_, value)| {
                let mut place = value.into_bytes();
                overwrite(&mut place);
                place
            })
            .collect()
    }
}

impl Drop for KeepSpec {
    fn drop(&mut self) {
        self.wiped();
    }
}

/// The variables of a spec on their way to the keeper: each value as the digits of its bytes. A
/// text in JSON with a quote, a backslash or a control character is read through memory that the
/// reader lets go as it is, and digits are read in place. The field has a name of its own, so that
/// a keeper of another build refuses the spec and never takes digits for a value.
mod plain {
    use std::fmt;

    use serde::de::{self, Deserialize as _, Deserializer, Visitor};
    use serde::ser::{SerializeSeq as _, Serializer};

    /// A value as its digits, written without a text of them in between.
    struct Digits<'a>(&'a str);

    impl fmt::Display for Digits<'_> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            self.0.bytes().try_for_each(|byte| write!(f, "{byte:02x}"))
        }
    }

    impl serde::Serialize for Digits<'_> {
        fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
            to.collect_str(self)
        }
    }

    /// A value read from its digits.
    struct Value(String);

    impl<'de> serde::Deserialize<'de> for Value {
        fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
            struct Read;

            impl Visitor<'_> for Read {
                type Value = Value;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("the digits of a value")
                }

                fn visit_str<E: de::Error>(self, digits: &str) -> Result<Value, E> {
                    // The words name no part of the value.
                    value(digits)
                        .map(Value)
                        .ok_or_else(|| E::custom("a value is not the digits of a text"))
                }
            }

            from.deserialize_str(Read)
        }
    }

    /// The text whose digits these are, in one piece of memory.
    fn value(digits: &str) -> Option<String> {
        let mut bytes = Vec::with_capacity(digits.len() / 2);
        let digit = |byte: u8| char::from(byte).to_digit(16);
        for pair in digits.as_bytes().chunks(2) {
            let read = match pair {
                [high, low] => digit(*high).zip(digit(*low)),
                _ => None,
            };
            let Some((high, low)) = read else {
                super::wipe(bytes);
                return None;
            };
            bytes.push(u8::try_from(high * 16 + low).ok()?);
        }
        String::from_utf8(bytes)
            .map_err(|error| super::wipe(error.into_bytes()))
            .ok()
    }

    pub(super) fn serialize<S: Serializer>(
        set: &[(String, String)],
        to: S,
    ) -> Result<S::Ok, S::Error> {
        let mut all = to.serialize_seq(Some(set.len()))?;
        for (name, value) in set {
            all.serialize_element(&(name, Digits(value)))?;
        }
        all.end()
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        from: D,
    ) -> Result<Vec<(String, String)>, D::Error> {
        let set = Vec::<(String, Value)>::deserialize(from)?;
        Ok(set
            .into_iter()
            .map(|(name, value)| (name, value.0))
            .collect())
    }
}

/// Bytes that may hold a secret: they are overwritten where they move as they grow, and as they
/// are let go.
#[derive(Default)]
pub(super) struct Wiped(Vec<u8>);

impl Wiped {
    /// Makes room for `more` bytes. Where it moves for it, it gives the place that it left,
    /// overwritten.
    fn room(&mut self, more: usize) -> Option<Vec<u8>> {
        let needed = self.0.len() + more;
        (needed > self.0.capacity()).then(|| {
            let mut wider = Vec::with_capacity(needed.max(2 * self.0.capacity()).max(SPEC_ROOM));
            wider.extend_from_slice(&self.0);
            let mut left = std::mem::replace(&mut self.0, wider);
            overwrite(&mut left);
            left
        })
    }

    /// Everything that `from` gives until its end.
    fn read(mut from: impl Read) -> io::Result<Self> {
        let mut all = Self::default();
        loop {
            drop(all.room(1));
            let held = all.0.len();
            all.0.resize(all.0.capacity(), 0);
            let read = from.read(&mut all.0[held..]);
            all.0.truncate(held + read.as_ref().map_or(0, |read| *read));
            match read {
                Ok(0) => return Ok(all),
                Ok(_) => {}
                Err(error) if interrupted(&error) => {}
                Err(error) => return Err(error),
            }
        }
    }

    /// The bytes.
    pub(super) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Write for Wiped {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        drop(self.room(bytes.len()));
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Wiped {
    fn drop(&mut self) {
        wipe(std::mem::take(&mut self.0));
    }
}

/// A reader with a room that is overwritten as it is let go, where a [`BufReader`] leaves the last of what
/// went through it: what a keeper searches by comes on a connection.
struct Through<R> {
    from: R,
    room: Wiped,
    /// The part of the room that was read and not taken yet.
    left: std::ops::Range<usize>,
}

impl<R: Read> Through<R> {
    fn new(from: R) -> Self {
        Self {
            from,
            room: Wiped(vec![0; ASK_ROOM]),
            left: 0..0,
        }
    }
}

impl<R: Read> Read for Through<R> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let read = self.fill_buf()?.read(to)?;
        self.consume(read);
        Ok(read)
    }
}

impl<R: Read> BufRead for Through<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.left.is_empty() {
            self.left = 0..self.from.read(&mut self.room.0)?;
        }
        Ok(&self.room.0[self.left.clone()])
    }

    fn consume(&mut self, taken: usize) {
        self.left.start = (self.left.start + taken).min(self.left.end);
    }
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

/// The tree of a session, as its keeper records it in [`TREE`] before the harness runs its program: so that the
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
    /// How many programs run in the tree that the harness does not hold ([`Tree::left_behind`]). A keeper
    /// of a build before this ask refuses it, as one that does not read.
    LeftBehind,
    /// Whether the harness was given any prompt, its brief or a later one. A keeper of a build before this ask refuses it,
    /// as one that does not read.
    Prompted,
    /// What the output of the session is searched by from now on.
    Seek {
        /// It. The keeper goes on by what it was given before as well ([`Keeping::and`]).
        sought: Sought,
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
    /// The output is searched by what [`Ask::Seek`] gave, from the next line on.
    Seeks {
        /// Whether something that the keeper was given before had to give way ([`Keeping::and`]).
        gave_way: bool,
    },
    /// The line of [`Ask::Send`] is not written: the harness takes it once ([`once`]), and was given
    /// one before.
    Before {
        /// What was written, in words that name it.
        what: String,
        /// The record by which it was sent, where one was given.
        by: Option<String>,
    },
    /// The ask is not taken now, and nothing of it was done: the line of an [`Ask::Send`] waits
    /// for lines before it, or an [`Ask::Follow`] finds every place taken. It may be asked again.
    NotYet {
        /// What it waits for.
        why: String,
    },
    /// The output of the harness was still open this long after the end of its tree, or longer, so a
    /// process outside of the tree holds it, and the keeper takes no more of it. The end follows.
    Held {
        /// How long the keeper waited for one more line at the least, in milliseconds.
        waited: u64,
    },
    /// Whether the harness was given any prompt ([`Ask::Prompted`]).
    Prompted {
        /// Whether it was.
        prompted: bool,
    },
    /// So many programs run in the tree that the harness does not hold.
    LeftBehind {
        /// How many.
        programs: usize,
    },
    /// The session ended, and no process of its tree runs: the harness's exit code, where it gave
    /// one.
    Ended {
        /// The exit code, or on Linux and macOS, where a signal ended the harness, the negative
        /// number of that signal: no exit code is negative there.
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
        .map_err(|error| super::unread_error(&error))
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
    // A keeper that takes no connection may leave the connect without an answer for minutes.
    let port = SocketAddr::from((Ipv4Addr::LOCALHOST, reach.port));
    let stream = TcpStream::connect_timeout(&port, HELLO_WAIT)?;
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
    let mut words = Wiped::default();
    words.write_all(reach.token.as_bytes())?;
    words.write_all(b"\n")?;
    serde_json::to_writer(&mut words, ask).map_err(io::Error::other)?;
    words.write_all(b"\n")?;
    let mut goes = || go_out(reader.get_mut(), words.bytes());
    // A line is an act toward the session, and every other ask is none.
    match ask {
        Ask::Send { .. } => act(goes)?,
        _ => goes()?,
    }
    Ok(reader)
}

/// Writes the words of an ask. Where that fails, the keeper may have them whole ([`Untold`]).
fn go_out(to: &mut dyn Write, words: &[u8]) -> io::Result<()> {
    to.write_all(words)
        .and_then(|()| to.flush())
        .map_err(Untold::of)
}

/// The standard input of this program, past the buffer in which the standard library reads it: that
/// one is never overwritten, and would hold on to a piece of the spec. The mode `keep` reads its spec
/// from here.
///
/// # Errors
///
/// Where the program has no standard input.
pub fn standard_input() -> io::Result<File> {
    #[cfg(windows)]
    let own = std::os::windows::io::AsHandle::as_handle(&io::stdin()).try_clone_to_owned()?;
    #[cfg(not(windows))]
    let own = std::os::fd::AsFd::as_fd(&io::stdin()).try_clone_to_owned()?;
    Ok(File::from(own))
}

/// The mode `keep` of the program: reads its spec from `input` to its end, holds the session until
/// it ends, and gives the harness's exit code, or a failure where the session could not be held.
/// The input is that of [`standard_input`], since a reader with a buffer keeps what went through it.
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

/// Writes what the daemon hands a keeper on its standard input: the name of the start, where it has one, which the keeper
/// takes before it begins ([`claim`]), and `spec` behind it. So one that is cut anywhere is no start without a name.
pub(super) fn hands(
    to: &mut Wiped,
    start: Option<EventId>,
    spec: &KeepSpec,
) -> serde_json::Result<()> {
    if let Some(start) = start {
        serde_json::to_writer(&mut *to, &start)?;
    }
    serde_json::to_writer(to, spec)
}

/// Reads what [`hands`] wrote. A daemon of a build before the names hands the spec alone.
fn handed(text: &[u8]) -> serde_json::Result<(Option<EventId>, KeepSpec)> {
    let mut values = serde_json::Deserializer::from_slice(text);
    let start = if text.first() == Some(&b'"') {
        Some(EventId::deserialize(&mut values)?)
    } else {
        None
    };
    let spec = KeepSpec::deserialize(&mut values)?;
    values.end()?;
    Ok((start, spec))
}

/// What [`run`] does, with its error.
fn keep(
    mut input: impl Read,
    clock: Arc<dyn Clock>,
    bounds: Bounds,
    hello: std::time::Duration,
) -> io::Result<Option<i32>> {
    let text = Wiped::read(&mut input);
    drop(input);
    let (start_name, mut spec) =
        text.and_then(|text| handed(text.bytes()).map_err(|error| super::unread_error(&error)))?;
    // Before anything starts: a session whose output cannot be masked is not begun.
    let keeping = Keeping::of(&spec.sought).map_err(|why| io::Error::other(why.to_string()))?;
    make_own_folder(&spec.folder)?;
    // Before the first file of the session, so that a start that the daemon called off leaves nothing there.
    let way = (start_name.map(|start| claim::takes(&spec.folder, start))).transpose()?;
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
    if let Some(way) = way {
        way.over();
    }
    tell_reach(&reached);
    wipe(reached);
    let known = |harness| {
        let record = Record {
            harness,
            start: start_of(harness),
            keeper_start: start_of(std::process::id()),
            boot: boot(),
        };
        let recorded = serde_json::to_vec(&record).map_err(io::Error::other)?;
        write_own_file(&spec.folder, TREE, &recorded).map(drop)
    };
    let started = append_own(&spec.folder.join(ERRORS)).and_then(|errors| {
        let (output, input) = io::pipe()?;
        Ok((start(&spec, input, &known)?, errors, output))
    });
    // Now, and not only as the session ends.
    drop(spec.wiped());
    let (mut tree, errors, said) = match started {
        Ok(started) => started,
        Err(error) => {
            // No harness runs that was not started, and a record of one may stand already.
            forget(&spec.folder, &Ok(None));
            return Err(error);
        }
    };
    let output = tree.harness().stdout.take();
    let keep = Arc::new(Keep {
        token,
        proof,
        path,
        input: Mutex::new(tree.harness().stdin.take().map(Arc::new)),
        sends: Mutex::default(),
        turn: Condvar::new(),
        send_wait: SEND_WAIT,
        output_wait: OUTPUT_WAIT,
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
            read: false,
            gone: false,
            held: false,
        }),
        errors: Mutex::new(Errors {
            file: errors,
            flow: Some(keeping.flow()),
            read: false,
        }),
        errors_read: Condvar::new(),
        keeping: Mutex::new(keeping),
        changed: Condvar::new(),
    });
    let served = keep.read_errors(said).and_then(|()| {
        let keep = Arc::clone(&keep);
        std::thread::Builder::new()
            .spawn(move || serve(&listener, &keep))
            .map(drop)
    });
    let read = match output.filter(|_| served.is_ok()) {
        Some(output) => keep.read_out(output),
        None => Ok(()),
    };
    let ending = keep.finish(&spec.folder);
    // The keeper itself ends with an exit code alone.
    served.and(read).map(|()| {
        let code = ending.ok().flatten();
        code.filter(|code| cfg!(windows) || *code >= 0)
    })
}

/// How the end of a session's tree went: the harness's exit code, where it gave one, once no
/// process of the tree runs; or what still ran once the end's hard bound had passed.
type Ending = Result<Option<i32>, String>;

/// How the end of a tree went, from what [`Tree::end`] gave: the harness's exit code where it ended
/// within the bounds, or the signal that ended it ([`Tell::Ended`]), and otherwise the words of the
/// error, which name what still runs.
fn ending(ended: io::Result<Option<ExitStatus>>) -> Ending {
    ended
        .map(|status| status.and_then(|status| status.code().or_else(|| signalled(status))))
        .map_err(|error| error.to_string())
}

/// The negative number of the signal that ended a process, where one did.
#[cfg(unix)]
fn signalled(status: ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt as _;
    status.signal().map(|signal| -signal)
}

/// No signal ends a process on Windows.
#[cfg(not(unix))]
fn signalled(_: ExitStatus) -> Option<i32> {
    None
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
pub(super) fn forget(folder: &Path, ending: &Ending) {
    if ending.is_ok() {
        let _ = fs::remove_file(folder.join(TREE));
    }
    let _ = fs::remove_file(folder.join(REACH));
}

/// When the line that begins at byte `at` of the stream in the session's `folder` came, by the clock
/// of the keeper that wrote it; none where no time is kept for it. Of two times kept for one byte
/// the last one counts, since a keeper that was killed can leave a time whose line it did not write.
/// One without its line end was cut as it was written, and is no time.
pub fn arrived(folder: &Path, at: u64) -> io::Result<Option<Timestamp>> {
    let file = match File::open(folder.join(ARRIVED)) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut found = None;
    let mut file = BufReader::new(file);
    let mut line = Vec::new();
    while file.read_until(b'\n', &mut line)? > 0 {
        let bytes = std::mem::take(&mut line);
        // A line that is no text says no time, and takes none from the others.
        if let Some((begins, came)) = std::str::from_utf8(&bytes)
            .ok()
            .and_then(|text| text.strip_suffix('\n')?.split_once(' '))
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

/// Starts the harness of `spec` in the tree of this process once `known` wrote down which process it is, its standard
/// error to `errors`.
fn start(spec: &KeepSpec, errors: PipeWriter, known: Known<'_>) -> io::Result<Tree> {
    #[cfg(windows)]
    let errors = File::from(std::os::windows::io::OwnedHandle::from(errors));
    #[cfg(not(windows))]
    let errors = File::from(std::os::fd::OwnedFd::from(errors));
    let holder = tree::hold_this_process()?;
    let start = Start {
        program: &spec.program,
        args: &spec.args,
        dir: &spec.dir,
        remove: &spec.remove,
        set: &spec.set,
        errors,
    };
    holder.start(start, known)
}

/// Overwrites bytes that held a secret before they are let go.
fn wipe(mut bytes: Vec<u8>) {
    overwrite(&mut bytes);
}

/// Overwrites `bytes`, which held a secret.
fn overwrite(bytes: &mut [u8]) {
    bytes.fill(0);
    std::hint::black_box(bytes);
}

/// A token that no other process can guess: 32 random bytes, in hexadecimal.
pub(super) fn token() -> io::Result<String> {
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
    /// The harness's standard input, until an end takes it. It is locked only for as long as it is
    /// taken or shared, never for a write: a line under way holds a share of it, so the input
    /// closes once the end took it and that line is written or failed.
    input: Mutex<Option<Arc<Input>>>,
    /// The lines on their way to the harness ([`Turn`]). It is never locked for a write.
    sends: Mutex<Sends>,
    /// Signalled as a line gives its turn back, and as the end of the tree begins.
    turn: Condvar,
    /// How long, in milliseconds, a line waits for those before it, and the end of the keeper for one
    /// that is still written once the output was left.
    send_wait: u64,
    /// How long, in milliseconds, one more line of the output is waited for after the end of the tree.
    output_wait: u64,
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
    /// What the harness wrote on its standard error.
    errors: Mutex<Errors>,
    /// Signalled as the standard error was read to its end.
    errors_read: Condvar,
    /// What the output is searched by. It is locked only for as long as it is taken or given, never
    /// for a search.
    keeping: Mutex<Keeping>,
    /// Signalled as a line is appended, as the output, the tree and the session end, and as an
    /// answer ends.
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
    /// Whether the output was read to its end.
    read: bool,
    /// Whether no process of the tree runs any more. An end that failed leaves it unset.
    gone: bool,
    /// Whether the output was still open as the keeper stopped reading it ([`Tell::Held`]).
    held: bool,
}

/// The standard error of the harness on its way to its file.
struct Errors {
    /// [`ERRORS`].
    file: File,
    /// What masks it and holds back the end of it, until nothing more is taken.
    flow: Option<Flow>,
    /// Whether it was read to its end.
    read: bool,
}

impl Errors {
    /// Writes what may be stored of the flow, now that `more` came. What cannot be written is let go: no
    /// session ends for it.
    fn take(&mut self, more: &[u8]) {
        let stored = self.flow.as_mut().map(|flow| flow.take(more));
        let _ = self.file.write_all(&stored.unwrap_or_default());
    }

    /// Writes what is left, and takes nothing after it.
    fn end(&mut self) {
        let left = self.flow.take().map(Flow::end);
        let _ = self.file.write_all(&left.unwrap_or_default());
    }
}

/// The lines on their way to the harness.
#[derive(Default)]
struct Sends {
    /// Whether one is written now.
    under_way: bool,
    /// Whether the end of the tree began, after which no line is taken.
    over: bool,
    /// How many there are: the one that is written, and those that wait for their turn.
    lines: usize,
    /// What the harness was given and takes once ([`once`]), each with the record by which it was
    /// sent, where one was given.
    given: BTreeMap<String, Option<String>>,
}

/// Locks `mutex`, and takes it as it is where a thread panicked while it held it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Keep {
    /// Takes the lines of the harness's `output` on a thread of its own, and returns once it ended,
    /// or once the tree ended and no line came for [`Keep::output_wait`], where a process outside of
    /// the tree still holds it. A line begins the wait again within the bounds that the module doc
    /// gives.
    fn read_out(self: &Arc<Self>, output: impl Read + Send + 'static) -> io::Result<()> {
        let keep = Arc::clone(self);
        std::thread::Builder::new().spawn(move || {
            keep.take_lines(output);
            lock(&keep.state).read = true;
            keep.changed.notify_all();
        })?;
        let mut state = self
            .changed
            .wait_while(lock(&self.state), |state| !state.read && !state.gone)
            .unwrap_or_else(PoisonError::into_inner);
        let wait = std::time::Duration::from_millis(self.output_wait);
        let first = state.end;
        for _ in 0..=OUTPUT_AGAIN {
            let before = state.end;
            (state, _) = self
                .changed
                .wait_timeout_while(state, wait, |state| !state.read)
                .unwrap_or_else(PoisonError::into_inner);
            // An append holds the state, so one that stood for all of the wait shows here.
            if state.read || state.end == before || state.end - first >= PIPE_MOST {
                break;
            }
        }
        state.held = !state.read;
        Ok(())
    }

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

    /// Takes what the harness writes on its standard error, on a thread of its own, until it ends.
    fn read_errors(self: &Arc<Self>, mut output: impl Read + Send + 'static) -> io::Result<()> {
        let keep = Arc::clone(self);
        let read = std::thread::Builder::new().spawn(move || {
            let mut room = vec![0; ERRORS_ROOM];
            loop {
                match output.read(&mut room) {
                    Ok(0) => break,
                    Ok(length) => lock(&keep.errors).take(&room[..length]),
                    Err(error) if interrupted(&error) => {}
                    Err(_) => break,
                }
            }
            lock(&keep.errors).read = true;
            keep.errors_read.notify_all();
        });
        read.map(drop)
    }

    /// Stores what is left of the standard error, once it was read to its end. A process outside of the
    /// tree that holds it open is waited for as one that holds the output is, but not once more where it
    /// held that one already: what the tree wrote was read by then.
    fn end_errors(&self) {
        let wait = if lock(&self.state).held {
            0
        } else {
            self.output_wait
        };
        let (mut errors, _) = self
            .errors_read
            .wait_timeout_while(
                lock(&self.errors),
                std::time::Duration::from_millis(wait),
                |errors| !errors.read,
            )
            .unwrap_or_else(PoisonError::into_inner);
        errors.end();
    }

    /// Searches the output by `sought` as well from the next line on, and the standard error too. Gives whether
    /// something of before had to give way.
    fn seek(&self, sought: &Sought) -> Result<bool, NotWhole> {
        let newer = Keeping::of(sought)?;
        let mut keeping = lock(&self.keeping);
        let (both, gave_way) = keeping.and(&newer);
        *keeping = both;
        if let Some(flow) = &mut lock(&self.errors).flow {
            flow.seeks(keeping.clone());
        }
        Ok(gave_way)
    }

    /// Appends one line to the stream, masked, and wakes each follower, which reads it from the file.
    fn append(&self, line: &[u8]) -> io::Result<()> {
        let keeping = lock(&self.keeping).clone();
        let mut state = lock(&self.state);
        if state.ended.is_some() {
            return Err(io::Error::other("the session ended"));
        }
        // The state is held for the search too, so that one that takes long counts as a write under way
        // ([`Keep::read_out`]) and no line behind it is lost.
        let at = self.clock.now();
        // What a hook of the person's wrote is searched by nobody and gets into no file.
        let line = rest::without_output(line);
        let line = &*keeping.line(&line);
        // Before the line, so that a line that is read has its time. A time that cannot be kept
        // ends no session: what reads the line finds none.
        let came = format!("{} {}\n", state.end, at.unix_millis());
        let _ = state.arrivals.write_all(came.as_bytes());
        state.stream.write_all(line)?;
        state.stream.write_all(b"\n")?;
        state.end += u64::try_from(line.len()).map_err(io::Error::other)? + 1;
        drop(state);
        self.changed.notify_all();
        Ok(())
    }

    /// What the keeper tells of the programs that a command left behind in the tree.
    fn left_behind(&self) -> Tell {
        let left = match lock(&self.tree).as_mut() {
            Some(tree) => tree.left_behind().map_err(|error| error.to_string()),
            None => Err("the tree of the session has ended".to_owned()),
        };
        match left {
            Ok(programs) => Tell::LeftBehind { programs },
            Err(why) => Tell::Refused { why },
        }
    }

    /// Ends the tree where it still runs, and gives how its end went: the harness's exit code, or
    /// what still ran once the end's hard bound had passed.
    /// A tree taken with no ending kept, as where a panic within its end let the lock go, is told
    /// as an end that did not finish, never as an end.
    fn end_tree(&self) -> Ending {
        let mut held = lock(&self.tree);
        drop(lock(&self.input).take());
        lock(&self.sends).over = true;
        self.turn.notify_all();
        if let Some(tree) = held.take() {
            *lock(&self.code) = Some(ending(tree.end(None, &*self.clock, self.bounds)));
        }
        drop(held);
        let ending = lock(&self.code)
            .clone()
            .unwrap_or_else(|| Err("the end of the tree did not finish".to_owned()));
        if ending.is_ok() {
            lock(&self.state).gone = true;
            self.changed.notify_all();
        }
        ending
    }

    /// Ends the session once the harness's output ended: ends the tree, tells each follower how
    /// its end went ([`told_end`]), removes what the keeper wrote in the session's `folder`
    /// ([`forget`]), and waits for the answers under way, each until its connection is closed
    /// ([`Busy`]). The one that writes a line which nobody reads it waits for no longer than a line
    /// waits for its turn: the end of the tree ends such a write, unless a process that left the
    /// tree holds the other end of the input, as macOS and Linux let one. Gives how the end went.
    fn finish(&self, folder: &Path) -> Ending {
        let ending = self.end_tree();
        self.end_errors();
        lock(&self.state).ended = Some(ending.clone());
        self.changed.notify_all();
        forget(folder, &ending);
        let wait = std::time::Duration::from_millis(self.send_wait);
        // The wait is counted once, from the end: an answer that ends within it begins no new one.
        let (state, _) = self
            .changed
            .wait_timeout_while(lock(&self.state), wait, |state| state.busy > 0)
            .unwrap_or_else(PoisonError::into_inner);
        drop(
            self.changed
                .wait_while(state, |state| {
                    state.busy > usize::from(lock(&self.sends).under_way)
                })
                .unwrap_or_else(PoisonError::into_inner),
        );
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

/// An answer under way, counted in [`State::busy`] from its token on until it is dropped,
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

/// The connections that a keeper answers: how many, how many of them are follows and sends, and
/// those that have not yet given the token, the oldest first.
#[derive(Default)]
struct Places {
    /// The connections answered now, the shut ones among them until their answers end.
    live: usize,
    /// The follows and the sends among them.
    asks: usize,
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
    /// The connection `stream` counted, where fewer than [`LIVE_MOST`] have not yet given the token.
    /// Where so many have not, the oldest of them is shut, its flag set, and `stream` counted in its
    /// place. The shut one is counted until its answer ends, which is at once: the
    /// shutdown ends a read that had begun on Linux and macOS, and on Windows the read is cancelled
    /// as well ([`cancel_read`]); its answer reads no more once its flag is set
    /// ([`Before::bound`]). `None` where [`COUNTED_MOST`] are counted, which the shut ones reach
    /// only where their answers do not end.
    fn enter(keep: &Arc<Keep>, stream: Arc<TcpStream>) -> Option<Self> {
        let mut places = lock(&keep.places);
        if places.live >= COUNTED_MOST {
            return None;
        }
        if places.before.len() >= LIVE_MOST
            && let Some((_, oldest, shut)) = places.before.pop_front()
        {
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

/// The place of a follow or a send, which its drop gives back.
struct Asking<'a>(&'a Keep);

impl<'a> Asking<'a> {
    /// A place, where fewer than [`LIVE_MOST`] are taken.
    fn enter(keep: &'a Keep) -> Option<Self> {
        let mut places = lock(&keep.places);
        if places.asks >= LIVE_MOST {
            return None;
        }
        places.asks += 1;
        Some(Self(keep))
    }
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        lock(&self.0.places).asks -= 1;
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

/// Answers each connection on a thread of its own, as many at once as [`Live`] and [`Asking`] say. A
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
fn line_of(reader: &mut impl BufRead, most: u64, mut ready: impl FnMut() -> bool) -> Option<Wiped> {
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let mut line = Wiped::default();
    loop {
        if line.bytes().len() >= most || !ready() {
            return None;
        }
        let read = match reader.fill_buf() {
            Ok(read) => read,
            Err(error) if interrupted(&error) => continue,
            Err(_) => return None,
        };
        let seen = &read[..read.len().min(most - line.bytes().len())];
        if seen.is_empty() {
            return None;
        }
        if let Some(at) = seen.iter().position(|byte| *byte == b'\n') {
            line.write_all(&seen[..at]).ok()?;
            reader.consume(at + 1);
            if line.bytes().last() == Some(&b'\r') {
                line.0.pop();
            }
            return Some(line);
        }
        let taken = seen.len();
        line.write_all(seen).ok()?;
        reader.consume(taken);
    }
}

/// Answers the one ask of a connection: the proof of its nonce, then, where its token is the
/// keeper's, its ask. The answer is counted in `counted` from the token on ([`Busy`]), and everything
/// up to the end of the ask is read within `before`. A follow's watch has ended by the answer's end.
fn answer(live: &Live, before: &Before<'_>, counted: &mut Option<Busy>) {
    let (keep, stream) = (&*live.keep, &live.stream);
    let mut reader = Through::new(&**stream);
    let mut to = BufWriter::new(&**stream);
    let nonce = line_of(&mut reader, HELLO_MOST, || before.bound(stream))
        .and_then(|line| String::from_utf8(line.bytes().to_vec()).ok())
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
    if !given.is_some_and(|given| same(given.bytes(), keep.token.as_bytes())) {
        let why = "the token is not the keeper's";
        return refuse_hello(stream, &mut reader, &mut to, why, before);
    }
    live.trusted();
    // Counted before the ask is read, so that the keeper does not end between the two.
    *counted = Some(Busy::new(&live.keep));
    let ask = match line_of(&mut reader, ASK_MOST, || before.bound(stream))
        .map(|line| serde_json::from_slice::<Ask>(line.bytes()))
    {
        Some(Ok(ask)) => ask,
        Some(Err(error)) => {
            let why = format!(
                "no ask of a keeper: it does not read at {}",
                super::unread(&error)
            );
            return refuse(&mut to, &why);
        }
        None => return refuse(&mut to, "no ask of a keeper within its bound"),
    };
    if stream.set_read_timeout(None).is_err() {
        return;
    }
    let _place = match &ask {
        Ask::End => None,
        Ask::Follow { .. }
        | Ask::Send { .. }
        | Ask::Prompted
        | Ask::Seek { .. }
        | Ask::LeftBehind => {
            let Some(place) = Asking::enter(keep) else {
                let why = "the keeper answers as many follows and lines as it can";
                return not_yet(&mut to, why);
            };
            Some(place)
        }
    };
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
        Ask::Send { line, by } => send(&mut to, keep, stream, &line, by),
        Ask::Prompted => says_prompted(&mut to, keep),
        Ask::LeftBehind => {
            let _ = write_tell(&mut to, &keep.left_behind(), &[]);
        }
        Ask::Seek { sought } => match keep.seek(&sought) {
            Ok(gave_way) => {
                let _ = write_tell(&mut to, &Tell::Seeks { gave_way }, &[]);
            }
            Err(why) => refuse(&mut to, &why.to_string()),
        },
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

/// Tells that an ask is not taken now, and that nothing of it was done.
fn not_yet(to: &mut impl Write, why: &str) {
    let _ = write_tell(
        to,
        &Tell::NotYet {
            why: why.to_owned(),
        },
        &[],
    );
}

/// The turn of a line on the harness's standard input, which its drop gives to the next: so the
/// lines go one after another, and a line that the harness does not read holds no lock.
struct Turn<'a>(&'a Keep);

impl<'a> Turn<'a> {
    /// The turn of one more line, once none is written, or why it has none: [`SENDS_MOST`] are on
    /// their way, or those before it were still on theirs after [`Keep::send_wait`]. The wait ends
    /// once it has passed and is not begun again. `None` once the end of the tree began: the harness
    /// then takes no input, and no line waits.
    fn of(keep: &'a Keep) -> Result<Option<Self>, &'static str> {
        let mut sends = lock(&keep.sends);
        if sends.over {
            return Ok(None);
        }
        if sends.lines >= SENDS_MOST {
            return Err("as many lines as may wait for the harness are on their way to it");
        }
        sends.lines += 1;
        let wait = std::time::Duration::from_millis(keep.send_wait);
        let (mut sends, _) = keep
            .turn
            .wait_timeout_while(sends, wait, |sends| sends.under_way && !sends.over)
            .unwrap_or_else(PoisonError::into_inner);
        if sends.over {
            sends.lines -= 1;
            return Ok(None);
        }
        if sends.under_way {
            sends.lines -= 1;
            return Err("a line before it is still on its way to the harness");
        }
        sends.under_way = true;
        Ok(Some(Self(keep)))
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut sends = lock(&self.0.sends);
        sends.under_way = false;
        sends.lines -= 1;
        drop(sends);
        self.0.turn.notify_one();
    }
}

/// Whether the peer of `stream`, which sends nothing after its ask, let go of the connection.
fn left(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let looked = stream.peek(&mut [0_u8; 1]);
    stream.set_nonblocking(false).is_err()
        || !matches!(looked, Err(error) if error.kind() == io::ErrorKind::WouldBlock)
}

/// Writes the line of an [`Ask::Send`] on the harness's standard input, with its line feed in one
/// write, so that a line that was not written whole is none that the harness takes. A prompt whose id
/// it wrote before and a second answer to one request it does not write, and tells by which record
/// the first was sent ([`Tell::Before`]). It writes nothing of a line that has no turn ([`Turn`]), nor
/// of one whose sender went while it waited: nobody would hear what became of it, and an interrupt
/// that comes late cuts a later turn. The line that is under way as its sender goes stays under way,
/// and is written once the harness reads.
fn send(to: &mut impl Write, keep: &Keep, stream: &TcpStream, line: &str, by: Option<String>) {
    if line.contains('\n') {
        return refuse(to, "a line for the harness holds a line feed");
    }
    let turn = match Turn::of(keep) {
        Ok(turn) => turn,
        Err(why) => return not_yet(to, why),
    };
    let this = once(line);
    let first = this
        .as_ref()
        .and_then(|this| lock(&keep.sends).given.get(this).cloned());
    if let (Some(this), Some(by)) = (&this, first) {
        drop(turn);
        let what = this.clone();
        let _ = write_tell(to, &Tell::Before { what, by }, &[]);
        return;
    }
    if left(stream) {
        return;
    }
    let input = lock(&keep.input).clone();
    let written = input.map_or_else(
        || Err(io::Error::other("the harness takes no input")),
        |input| {
            let mut input = &*input;
            input.write_all(format!("{line}\n").as_bytes())?;
            input.flush()
        },
    );
    if written.is_ok()
        && let Some(this) = this
    {
        lock(&keep.sends).given.insert(this, by);
    }
    drop(turn);
    match written {
        Ok(()) => {
            let _ = write_tell(to, &Tell::Sent, &[]);
        }
        Err(error) => refuse(to, &format!("the line was not written: {error}")),
    }
}

/// Tells whether the harness was given any prompt ([`Ask::Prompted`]). A line that is still on its way may be one, so the
/// answer waits for its turn as a line does.
fn says_prompted(to: &mut impl Write, keep: &Keep) {
    let turn = match Turn::of(keep) {
        Ok(turn) => turn,
        Err(why) => return not_yet(to, why),
    };
    let prompted = (lock(&keep.sends).given.keys()).any(|given| given.starts_with(THE_PROMPT));
    drop(turn);
    let _ = write_tell(to, &Tell::Prompted { prompted }, &[]);
}

/// What of `line` the harness takes once, in words that name it: a prompt with an id, which is a
/// message of the user whose `uuid` is text (`hive_claude::steer::prompt`), and the answer to a
/// request of the harness, which is a `control_response` under its `request_id`. A call that asks
/// again asks under another request, and may be answered again. `None` for every other line.
pub fn once(line: &str) -> Option<String> {
    let sent: Sent = serde_json::from_str(line).ok()?;
    match sent.kind.as_str() {
        "user" => Some(the_prompt(&sent.uuid?)),
        "control_response" => Some(format!(
            "the answer to the request {}",
            sent.response?.request_id?
        )),
        _ => None,
    }
}

/// The keys of a line to the session by which [`once`] names it. Every other key is passed over and
/// not read: the answer to a request holds the input of the call as the session wrote it, with half
/// of a character or a nesting that a value of `serde_json` does not take.
#[derive(serde::Deserialize)]
struct Sent {
    #[serde(rename = "type")]
    kind: String,
    uuid: Option<String>,
    response: Option<SentResponse>,
}

/// The one key of an answer that [`once`] reads.
#[derive(serde::Deserialize)]
struct SentResponse {
    request_id: Option<String>,
}

/// How the words begin in which [`once`] names a prompt, and those of no other line.
const THE_PROMPT: &str = "the prompt ";

/// The words in which [`once`] names the prompt of the id `id`.
pub fn the_prompt(id: &str) -> String {
    format!("{THE_PROMPT}{id}")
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
        let (until, ended, held) = {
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
            (state.end, state.ended.clone(), state.held)
        };
        if replay(to, &mut file, at, until).is_err() {
            return;
        }
        at = until;
        if let Some(ending) = ended {
            let waited = keep.output_wait;
            if held && write_tell(to, &Tell::Held { waited }, &[]).is_err() {
                return;
            }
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
pub(super) mod tests {
    use super::*;
    use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

    /// A line before the ask, as its bytes.
    fn line_of(
        reader: &mut impl BufRead,
        most: u64,
        ready: impl FnMut() -> bool,
    ) -> Option<Vec<u8>> {
        super::line_of(reader, most, ready).map(|line| line.bytes().to_vec())
    }

    /// What a home without a vault hands a keeper.
    pub(in crate::daemon::launched) fn sought() -> Sought {
        let (sanitizer, told, _) = guarding();
        told.guards(&[]);
        sanitizer.sought().expect("no vault is one that is read")
    }

    fn spec() -> KeepSpec {
        KeepSpec {
            sought: sought(),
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

    /// A value goes to the keeper as digits, whatever it holds, and is the same there. A spec whose
    /// values are no digits is refused, in words that hold none of them.
    #[test]
    fn the_values_of_a_spec_are_digits_on_their_way() {
        let mut given = spec();
        let value = "quince \"\\\n\u{1}\u{fc}";
        given.set.push(("ORCHARD_KEY".into(), value.into()));
        given.set.push(("EMPTY".into(), String::new()));
        let mut text = Wiped::default();
        serde_json::to_writer(&mut text, &given).expect("a spec as JSON");
        let wire = std::str::from_utf8(text.bytes()).expect("a text");
        assert!(!wire.contains("quince") && !wire.contains('\\'), "{wire}");
        let read: KeepSpec = serde_json::from_slice(text.bytes()).expect("the spec");
        assert_eq!(read, given);

        for wrong in ["damson", "646", "ff"] {
            let mut value = serde_json::to_value(spec()).expect("a spec as JSON");
            value["set_hex"][0][1] = wrong.into();
            let error = serde_json::from_value::<KeepSpec>(value).expect_err("no spec");
            assert!(!error.to_string().contains(wrong), "{error}");
        }
    }

    /// The name of a start goes before its spec: whatever arrives of both where the daemon ends in between begins nothing. The
    /// spec alone is what a daemon of a build before the names hands.
    #[test]
    fn a_start_is_named_before_its_spec() {
        let given = spec();
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let start = EventId::new(at, [3; hive_core::id::RANDOM_BYTES]);
        let mut text = Wiped::default();
        hands(&mut text, Some(start), &given).expect("a name and a spec");
        let text = text.bytes();
        assert_eq!(handed(text).ok(), Some((Some(start), given.clone())));
        for end in 0..text.len() {
            assert!(handed(&text[..end]).is_err(), "cut at {end}");
        }
        assert!(handed(&[text, b"{}"].concat()).is_err(), "more behind it");
        let alone = serde_json::to_vec(&given).expect("a spec as JSON");
        assert_eq!(handed(&alone).ok(), Some((None, given)));
    }

    /// The value of each variable of a spec is overwritten in full as the spec is let go.
    #[test]
    fn the_values_of_a_spec_are_overwritten_as_it_is_let_go() {
        let mut given = spec();
        given.set.push(("ORCHARD_KEY".into(), "damson".into()));
        assert_eq!(given.wiped(), [vec![0; 17], vec![0; 6]]);
        assert!(given.set.is_empty());
    }

    /// The place that a secret leaves as its room grows is overwritten in full.
    #[test]
    fn a_place_that_is_left_is_overwritten() {
        let mut held = Wiped::default();
        held.write_all(b"damson").expect("room");
        let left = held.room(2 * SPEC_ROOM).expect("another place");
        assert_eq!(left, [0; 6]);
        assert_eq!(held.bytes(), b"damson");
        assert!(held.room(1).is_none(), "it left a place that has room");
    }

    /// A spec longer than its first room is written and read whole.
    #[test]
    fn a_long_spec_is_whole_on_its_way() {
        let mut given = spec();
        given.set.push(("LONG".into(), "pear".repeat(SPEC_ROOM)));
        let mut text = Wiped::default();
        serde_json::to_writer(&mut text, &given).expect("a spec as JSON");
        let read = Wiped::read(text.bytes()).expect("the bytes");
        assert_eq!(read.bytes(), text.bytes());
        let read: KeepSpec = serde_json::from_slice(read.bytes()).expect("the spec");
        assert_eq!(read, given);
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
        let (_keep, reach) = kept(folder.folder(), None);
        for line in [
            r#"{"type":"user","uuid":"0d6b4ff2-7c1e-4b3a-9f0e-5a2c8d7e1b64"}"#,
            r#"{"type":"control_response","response":{"request_id":"req-1"}}"#,
        ]
        .repeat(2)
        {
            let line = Ask::Send {
                line: line.to_owned(),
                by: Some("record-1".to_owned()),
            };
            let told = next_told(&mut ask(&reach, &line).expect("the keeper is reached"));
            assert!(
                matches!(&told, Tell::Refused { why } if why.contains("was not written")),
                "{told:?}"
            );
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
        // The input that a yes sends back may hold half of a character.
        let cut = yes.replace("{}", r#"{"command":"ls \ud83d"}"#);
        assert_ne!(cut, yes);
        assert_eq!(once(&cut), once(&yes));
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
        kept_within(folder, code, 20_000)
    }

    /// As [`kept`], with the wait of everything before an ask, in milliseconds.
    fn kept_within(folder: &Path, code: Option<Ending>, hello: u64) -> (Arc<Keep>, Reach) {
        let keep = Arc::new(keep_in(folder, code, hello));
        let since = keep.clock.now();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let reach = Reach {
            port: listener.local_addr().expect("the port's address").port(),
            token: keep.token.clone(),
            proof: keep.proof.clone(),
            keeper: std::process::id(),
            since,
        };
        let served = Arc::clone(&keep);
        std::thread::spawn(move || serve(&listener, &served));
        (keep, reach)
    }

    /// The keeper of [`kept_within`], which answers nobody.
    fn keep_in(folder: &Path, code: Option<Ending>, hello: u64) -> Keep {
        let path = folder.join(STREAM);
        let mut stream = append_own(&path).expect("the stream");
        stream.write_all(b"{\"n\":1}\n").expect("a line");
        let arrivals = append_own(&folder.join(ARRIVED)).expect("the times");
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        Keep {
            token: "ab".repeat(32),
            proof: ProofKey::from_bytes([0x17; 32]),
            path,
            input: Mutex::new(None),
            sends: Mutex::default(),
            turn: Condvar::new(),
            send_wait: 200,
            output_wait: 200,
            tree: Mutex::new(None),
            code: Mutex::new(code),
            clock: Arc::new(hive_core::clock::SimulatedClock::new(at)),
            bounds: bounds(),
            hello,
            places: Mutex::new(Places::default()),
            state: Mutex::new(State {
                stream,
                arrivals,
                end: 8,
                ended: None,
                busy: 0,
                read: false,
                gone: false,
                held: false,
            }),
            errors: Mutex::new(Errors {
                file: append_own(&folder.join(ERRORS)).expect("the errors"),
                flow: Some(keeping().flow()),
                read: true,
            }),
            errors_read: Condvar::new(),
            keeping: Mutex::new(keeping()),
            changed: Condvar::new(),
        }
    }

    /// What a keeper searches by that was handed the values of [`guarding`].
    fn keeping() -> Keeping {
        let sought = guarding().0.sought().expect("the vault is read");
        Keeping::of(&sought).expect("it is whole")
    }

    /// A line of JSON that says `text`.
    fn saying(text: &str) -> String {
        serde_json::json!({ "n": text }).to_string()
    }

    /// Each line is stored masked, at the place at which it stands in the file and with the time at which
    /// it came, and a follower is given what is stored. The word for it is the one that is looked for before
    /// a yes ([`hive_claude::launch::stream::MASKED`]).
    #[test]
    fn a_line_of_a_session_is_stored_without_its_value() {
        use crate::sanitizer::keeping::{MASKED, UNSEARCHED};
        use hive_claude::launch::stream;
        assert_eq!((MASKED, UNSEARCHED), (stream::MASKED, stream::UNSEARCHED));
        let home = hive_testkit::runner::home::Home::new("keeper-masked").expect("a folder");
        let (keep, reach) = kept(home.folder(), Some(Ok(Some(0))));
        keep.take_lines(format!("{}\n{{\"n\":3}}\n", saying(VALUE)).as_bytes());
        let stored = fs::read_to_string(home.folder().join(STREAM)).expect("the stream");
        let masked = format!("{{\"n\":\"{HANDLE}\",\"hive_masked\":true}}");
        assert_eq!(stored, format!("{{\"n\":1}}\n{masked}\n{{\"n\":3}}\n"));
        let third = u64::try_from(8 + masked.len() + 1).expect("a small number");
        for at in [8, third] {
            let came = arrived(home.folder(), at).expect("the times read");
            assert_eq!(came, Some(keep.clock.now()), "{at}");
        }
        let mut told = ask(&reach, &Ask::Follow { from: 8 }).expect("a follow");
        let (tell, line) = read_tell(&mut told).expect("it reads").expect("a line");
        assert!(matches!(tell, Tell::Line { at: 8, .. }), "{tell:?}");
        assert_eq!(String::from_utf8_lossy(&line), masked);
        let (tell, line) = read_tell(&mut told).expect("it reads").expect("a line");
        assert!(
            matches!(tell, Tell::Line { at, .. } if at == third),
            "{tell:?}"
        );
        assert_eq!(line, b"{\"n\":3}");
    }

    /// What a hook of the person's wrote stands in no file of the session and reaches no follower, and neither does its
    /// name, which can hold what a matcher says. That the hook began and ended stays.
    #[test]
    fn what_a_hook_wrote_is_stored_in_no_file() {
        const WORD: &str = "invented-word";
        let home = hive_testkit::runner::home::Home::new("keeper-hooks").expect("a folder");
        let (keep, reach) = kept(home.folder(), Some(Ok(Some(0))));
        let line = |subtype: &str| {
            let name = format!("PreToolUse:{WORD}");
            let line = serde_json::json!({
                "type": "system", "subtype": subtype, "hook_id": "h1", "hook_event": "PreToolUse",
                "hook_name": name, "output": WORD, "stdout": WORD, "stderr": WORD, "exit_code": 0,
                "outcome": "success", "uuid": "u", "session_id": "s", "written_at": "w",
            });
            format!("{line}\n")
        };
        let subtypes = ["hook_started", "hook_progress", "hook_response"];
        keep.take_lines(subtypes.map(line).concat().as_bytes());
        let mut told = ask(&reach, &Ask::Follow { from: 8 }).expect("a follow");
        for subtype in subtypes {
            let (_, line) = read_tell(&mut told).expect("it reads").expect("a line");
            assert_eq!(
                String::from_utf8_lossy(&line),
                format!(
                    "{{\"type\":\"system\",\"subtype\":\"{subtype}\",\"hook_id\":\"h1\",\"hook_event\":\"PreToolUse\",\"outcome\":\"success\",\"exit_code\":0}}"
                )
            );
        }
        for file in fs::read_dir(home.folder()).expect("the folder") {
            let path = file.expect("a file").path();
            let Ok(stored) = fs::read(&path) else {
                continue;
            };
            assert!(
                !String::from_utf8_lossy(&stored).contains(WORD),
                "{}",
                path.display()
            );
        }
    }

    /// A harness that ends inside a line leaves the beginning of it, and with it that of a value: nobody would
    /// know it. Its length is stored, and one that ended with the last sign of its line leaves a line.
    #[test]
    fn a_last_line_without_its_end_is_not_stored() {
        let home = hive_testkit::runner::home::Home::new("keeper-cut").expect("a folder");
        let (keep, _) = kept(home.folder(), Some(Ok(Some(0))));
        let line = saying(VALUE);
        let cut = &line[..line.len() - 4];
        keep.take_lines(cut.as_bytes());
        keep.take_lines(line.as_bytes());
        let stored = fs::read_to_string(home.folder().join(STREAM)).expect("the stream");
        let mut lines = stored.lines().skip(1);
        let length: serde_json::Value =
            serde_json::from_str(lines.next().expect("a line")).expect("JSON");
        assert_eq!(length["bytes"], cut.len());
        assert!(!stored.contains("planted"), "{stored}");
        assert_eq!(
            lines.next().expect("a line"),
            format!("{{\"n\":\"{HANDLE}\",\"hive_masked\":true}}")
        );
    }

    /// The standard error is stored masked where two writes cut a value, and to its end though another
    /// process holds the pipe open: that one is waited for no longer than its wait.
    #[test]
    fn the_standard_error_is_stored_without_its_value() {
        let home = hive_testkit::runner::home::Home::new("keeper-errors").expect("a folder");
        for held in [false, true] {
            let keep = Arc::new(keep_in(home.folder(), Some(Ok(Some(0))), 200));
            lock(&keep.errors).read = false;
            let (output, mut input) = io::pipe().expect("a pipe");
            keep.read_errors(output).expect("a thread");
            let (before, behind) = VALUE.split_at(VALUE.len() / 2);
            input
                .write_all(format!("a {before}").as_bytes())
                .expect("the first");
            input
                .write_all(format!("{behind} b\n").as_bytes())
                .expect("the second");
            let left = held.then_some(input);
            keep.end_errors();
            drop(left);
            let path = home.folder().join(ERRORS);
            let stored = fs::read_to_string(&path).expect("the errors");
            assert_eq!(stored, format!("a {HANDLE} b\n"), "held: {held}");
            fs::remove_file(path).expect("it goes");
        }
    }

    /// A running keeper searches by what it is given, over its own connection. What did not arrive whole
    /// is refused, and one that guards nothing takes no value from the keeper.
    #[test]
    fn a_keeper_that_runs_takes_what_it_searches_by() {
        const SECOND: &str = "planted-second-value";
        let home = hive_testkit::runner::home::Home::new("keeper-seeks").expect("a folder");
        let (keep, reach) = kept(home.folder(), Some(Ok(Some(0))));
        let seek = |sought: Sought| {
            let mut told = ask(&reach, &Ask::Seek { sought }).expect("an ask");
            read_tell(&mut told).expect("it reads").expect("a tell").0
        };
        let line = |line: &str| {
            let before = fs::metadata(home.folder().join(STREAM)).expect("it is there");
            keep.append(line.as_bytes()).expect("a line");
            let stored = fs::read_to_string(home.folder().join(STREAM)).expect("the stream");
            let from = usize::try_from(before.len()).expect("a small number");
            stored[from..].trim_end().to_owned()
        };
        let masked = |text: &str| format!("{{\"n\":\"{text}\",\"hive_masked\":true}}");
        let line = |of: &str| line(&saying(of));
        assert_eq!(line(SECOND), saying(SECOND));
        let (sanitizer, told, _) = guarding();
        told.guards(&[(HANDLE, VALUE), ("vault:shop/api", SECOND)]);
        let both = sanitizer.sought().expect("the vault is read");
        let took = Tell::Seeks { gave_way: false };
        assert_eq!(seek(both.clone()), took);
        assert_eq!(line(SECOND), masked("vault:shop/api"));
        let mut broken = both;
        broken.wipe();
        assert!(matches!(seek(broken), Tell::Refused { .. }));
        assert_eq!(seek(sought()), took);
        assert_eq!(
            line(&format!("{SECOND} {VALUE}")),
            masked(&format!("vault:shop/api {HANDLE}"))
        );
        // The standard error is searched by the same.
        lock(&keep.errors).take(SECOND.as_bytes());
        keep.end_errors();
        let errors = fs::read_to_string(home.folder().join(ERRORS)).expect("the errors");
        assert_eq!(errors, "vault:shop/api");
    }

    /// A keeper that cannot mask starts nothing: it makes no folder and tells no reach.
    #[test]
    fn a_session_whose_output_cannot_be_masked_is_not_begun() {
        let home = hive_testkit::runner::home::Home::new("keeper-unmasked").expect("a folder");
        let mut spec = spec();
        spec.folder = home.folder().join("one");
        spec.sought.wipe();
        let handed = serde_json::to_vec(&spec).expect("a spec");
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let clock = Arc::new(hive_core::clock::SimulatedClock::new(at));
        let error = keep(&*handed, clock, bounds(), HELLO_WAIT).expect_err("it is refused");
        assert!(
            error.to_string().contains("did not arrive whole"),
            "{error}"
        );
        assert!(!spec.folder.exists());
    }

    /// A time that cannot be kept ends no session: the line is kept, whole, and has no time.
    #[test]
    fn a_time_that_cannot_be_kept_loses_no_line() {
        let home = hive_testkit::runner::home::Home::new("keeper-untimed").expect("a folder");
        let folder = home.folder();
        let (keep, _) = kept(folder, None);
        let before = fs::read(folder.join(STREAM)).expect("the stream");
        // A file that is open for reading alone takes no write on any system.
        lock(&keep.state).arrivals = File::open(folder.join(ARRIVED)).expect("the times");
        keep.append(b"{\"n\":2}")
            .expect("the line is kept without its time");
        keep.append(b"{\"n\":3}").expect("and so is the next");
        let stream = fs::read(folder.join(STREAM)).expect("the stream");
        assert_eq!(stream[before.len()..], *b"{\"n\":2}\n{\"n\":3}\n");
        let begins = u64::try_from(before.len()).expect("a place");
        assert_eq!(arrived(folder, begins).expect("the times"), None);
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
            format!(
                "8 {}\n8 {later}\n16 \n17 soon\n18\n19 {later}",
                came.unix_millis()
            ),
        )
        .expect("the times");
        let at = |byte| arrived(folder, byte).expect("the times");
        assert_eq!(at(8).map(Timestamp::unix_millis), Some(later));
        assert_eq!([at(16), at(17), at(18), at(19)], [None; 4]);
        let odd = [
            b"\xff\n".as_slice(),
            format!("8 {later}\n9 \u{fffd}\n").as_bytes(),
        ]
        .concat();
        fs::write(folder.join(ARRIVED), odd).expect("the times");
        let came = arrived(folder, 8).expect("a line that is no text is none");
        assert_eq!(came.map(Timestamp::unix_millis), Some(later));
    }

    /// The most that a test waits for the keeper, which writes to a disk: below its own wait for an ask,
    /// [`HELLO_WAIT`].
    const WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

    /// What the keeper tells next on `connection`, within [`WITHIN`].
    fn next_told(connection: &mut BufReader<TcpStream>) -> Tell {
        connection
            .get_ref()
            .set_read_timeout(Some(WITHIN))
            .expect("a bound of the reads");
        read_tell(connection)
            .expect("a tell within the wait")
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
        assert_eq!(done.recv_timeout(WITHIN), Ok(Ok(Some(0))));
        assert_eq!(next_told(&mut follower), Tell::Ended { code: Some(0) });
        assert!(
            matches!(read_tell(&mut follower), Ok(None)),
            "the keeper ended and left the connection of a follow open"
        );
    }

    /// An ask whose token the keeper took is answered, though the session ends before the ask is
    /// whole.
    #[test]
    fn a_keeper_that_ends_answers_an_ask_whose_token_it_took() {
        let home = hive_testkit::runner::home::Home::new("keeper-counted").expect("a folder");
        let folder = home.folder().to_owned();
        let (keep, reach) = kept(&folder, Some(Ok(Some(0))));
        let mut asker = BufReader::new(
            TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper is reached"),
        );
        let hello = format!("{}\n", Nonce::from_bytes([5; 16]).text());
        asker
            .get_mut()
            .write_all(hello.as_bytes())
            .expect("a hello");
        assert!(matches!(next_told(&mut asker), Tell::Proof { .. }));
        let token = format!("{}\n", reach.token);
        asker
            .get_mut()
            .write_all(token.as_bytes())
            .expect("a token");
        // The answer is counted, and its ask is not there yet.
        let state = keep
            .changed
            .wait_timeout_while(lock(&keep.state), WITHIN, |state| state.busy == 0)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
        assert_eq!(
            state.busy, 1,
            "a connection that gave its token is not counted: look at answer in crates/hive/src/daemon/launched/keeper.rs"
        );
        drop(state);
        let (finished, done) = std::sync::mpsc::channel();
        let finishing = Arc::clone(&keep);
        std::thread::spawn(move || {
            let _ = finished.send(finishing.finish(&folder));
        });
        assert!(
            done.recv_timeout(std::time::Duration::from_millis(500))
                .is_err(),
            "the keeper ended before it read an ask whose token it took"
        );
        let mut words = serde_json::to_vec(&Ask::Follow { from: 0 }).expect("an ask");
        words.push(b'\n');
        asker.get_mut().write_all(&words).expect("the ask");
        assert_eq!(next_told(&mut asker), Tell::Line { at: 0, len: 7 });
        assert_eq!(next_told(&mut asker), Tell::Ended { code: Some(0) });
        assert_eq!(done.recv_timeout(WITHIN), Ok(Ok(Some(0))));
    }

    /// A connection that gave the token, and no ask yet.
    fn with_the_token(reach: &Reach) -> BufReader<TcpStream> {
        let mut connection = BufReader::new(
            TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper is reached"),
        );
        let hello = format!("{}\n", Nonce::from_bytes([5; 16]).text());
        connection
            .get_mut()
            .write_all(hello.as_bytes())
            .expect("a hello");
        assert!(matches!(next_told(&mut connection), Tell::Proof { .. }));
        let token = format!("{}\n", reach.token);
        connection
            .get_mut()
            .write_all(token.as_bytes())
            .expect("a token");
        connection
    }

    /// The refusal of an ask that does not read names no word of it.
    #[test]
    fn the_refusal_of_an_ask_quotes_nothing_of_it() {
        let home = hive_testkit::runner::home::Home::new("keeper-odd-ask").expect("a folder");
        let (_keep, reach) = kept(home.folder(), Some(Ok(Some(0))));
        for ask in ["{\"damson\":1}\n", "\"damson\"\n"] {
            let mut connection = with_the_token(&reach);
            connection
                .get_mut()
                .write_all(ask.as_bytes())
                .expect("an ask");
            let told = next_told(&mut connection);
            assert!(
                matches!(&told, Tell::Refused { why } if !why.contains("damson")),
                "{told:?}"
            );
        }
    }

    /// The write of a line that hangs on after the end of the tree, since a process outside of it
    /// holds the input, holds the keeper only for the wait. Any other answer holds it until its end.
    #[test]
    fn a_write_that_hangs_after_the_end_holds_the_keeper_only_for_the_wait() {
        let home = hive_testkit::runner::home::Home::new("keeper-hangs").expect("a folder");
        let folder = home.folder().to_owned();
        let (keep, _) = kept(&folder, Some(Ok(Some(0))));
        lock(&keep.sends).under_way = true;
        let (writes, follows) = (Busy::new(&keep), Busy::new(&keep));
        let (finished, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = finished.send(keep.finish(&folder));
        });
        let long = std::time::Duration::from_millis(1_000);
        assert!(done.recv_timeout(long).is_err(), "a follow is cut off");
        drop(follows);
        assert_eq!(done.recv_timeout(long * 5), Ok(Ok(Some(0))));
        drop(writes);
    }

    /// The wait for a write that hangs is counted once, from the end: the answers that end within
    /// it, one after another, do not begin it again.
    #[test]
    fn the_answers_that_end_do_not_lengthen_the_wait_for_a_write_that_hangs() {
        let home = hive_testkit::runner::home::Home::new("keeper-hangs-on").expect("a folder");
        let folder = home.folder().to_owned();
        let (keep, _) = kept(&folder, Some(Ok(Some(0))));
        lock(&keep.sends).under_way = true;
        let writes = Busy::new(&keep);
        let (finished, done) = std::sync::mpsc::channel();
        let ending = Arc::clone(&keep);
        std::thread::spawn(move || {
            let _ = finished.send(ending.finish(&folder));
        });
        // An answer ends each quarter of the wait, for up to 25 times the wait.
        let quarter = std::time::Duration::from_millis(keep.send_wait / 4);
        let ended = (0..100).find_map(|_| {
            drop(Busy::new(&keep));
            done.recv_timeout(quarter).ok()
        });
        assert_eq!(
            ended,
            Some(Ok(Some(0))),
            "each answer that ended began the wait again"
        );
        drop(writes);
    }

    /// A line that is on its way to the harness may be a prompt. So whether that was given any is said once the line is
    /// written, and not before.
    #[test]
    fn whether_the_harness_was_prompted_waits_for_the_line_on_its_way() {
        let home = hive_testkit::runner::home::Home::new("keeper-prompted").expect("a folder");
        let (keep, reach) = kept(home.folder(), Some(Ok(Some(0))));
        {
            let mut sends = lock(&keep.sends);
            sends.under_way = true;
            sends.lines = 1;
        }
        let mut waits = ask(&reach, &Ask::Prompted).expect("the keeper is reached");
        let quick = std::time::Duration::from_millis(keep.send_wait / 4);
        let bound = waits.get_ref().set_read_timeout(Some(quick));
        bound.expect("a bound of the reads");
        assert!(waits.fill_buf().is_err(), "the line is still on its way");
        {
            let mut sends = lock(&keep.sends);
            let by = sends.given.insert(the_prompt("orchard"), None);
            assert!(by.is_none(), "it is the first");
            sends.under_way = false;
            sends.lines -= 1;
        }
        keep.turn.notify_one();
        assert_eq!(next_told(&mut waits), Tell::Prompted { prompted: true });
    }

    /// Once the end began, a line that waits for one whose write hangs is let go, and one that comes
    /// is refused at once, so lines that come one after another do not hold the keeper.
    #[test]
    fn no_line_is_taken_once_the_end_began_and_none_holds_the_keeper() {
        let home = hive_testkit::runner::home::Home::new("keeper-over").expect("a folder");
        let folder = home.folder().to_owned();
        let (keep, reach) = kept(&folder, Some(Ok(Some(0))));
        let line = || Ask::Send {
            line: "{}".into(),
            by: None,
        };
        lock(&keep.sends).under_way = true;
        lock(&keep.sends).lines = 1;
        let hangs = Busy::new(&keep);
        let mut waits = ask(&reach, &line()).expect("the keeper is reached");
        while lock(&keep.sends).lines < 2 {
            std::thread::yield_now();
        }
        let (finished, done) = std::sync::mpsc::channel();
        let ending = Arc::clone(&keep);
        std::thread::spawn(move || {
            let _ = finished.send(ending.finish(&folder));
        });
        let told = next_told(&mut waits);
        assert!(
            matches!(&told, Tell::Refused { why } if why.contains("takes no input")),
            "a line that waited as the end began: {told:?}"
        );
        drop(waits);
        // A line comes each quarter of the wait, for up to 25 times the wait, each let go only
        // once the next one is there.
        let quarter = std::time::Duration::from_millis(keep.send_wait / 4);
        let mut last = None;
        let ended = (0..100).find_map(|_| {
            last = ask(&reach, &line()).ok().or(last.take());
            done.recv_timeout(quarter).ok()
        });
        assert_eq!(ended, Some(Ok(Some(0))), "a line that came held the keeper");
        assert_eq!(lock(&keep.sends).lines, 1, "no line but the hung one waits");
        drop(hangs);
    }

    /// An output that stays open after the end of the tree is read for the wait and no longer: what
    /// was written before is in the stream, followers hear that it is held and then the end, and
    /// what is written later is not kept.
    #[test]
    fn an_output_that_another_process_holds_is_left_after_the_wait_and_that_is_told() {
        let home = hive_testkit::runner::home::Home::new("keeper-held").expect("a folder");
        let folder = home.folder().to_owned();
        let (keep, reach) = kept(&folder, Some(Ok(Some(0))));
        let mut follower = ask(&reach, &Ask::Follow { from: 8 }).expect("the keeper is reached");
        let (output, mut holder) = std::io::pipe().expect("a pipe");
        let (finished, done) = std::sync::mpsc::channel();
        let keeper = Arc::clone(&keep);
        let own = folder.clone();
        std::thread::spawn(move || {
            let read = keeper.read_out(output).is_ok();
            let _ = finished.send((read, keeper.finish(&own)));
        });
        let wait = std::time::Duration::from_millis(keep.output_wait);
        assert!(
            done.recv_timeout(2 * wait).is_err(),
            "the output was left while the tree runs"
        );
        holder.write_all(b"{\"n\":2}\n").expect("a line");
        let mut end = ask(&reach, &Ask::End).expect("the keeper is reached");
        assert_eq!(next_told(&mut end), Tell::Ended { code: Some(0) });
        drop(end);
        assert_eq!(next_told(&mut follower), Tell::Line { at: 8, len: 7 });
        assert_eq!(
            next_told(&mut follower),
            Tell::Held { waited: 200 },
            "the follower did not hear that the output is held"
        );
        assert_eq!(next_told(&mut follower), Tell::Ended { code: Some(0) });
        drop(follower);
        assert_eq!(
            done.recv_timeout(WITHIN),
            Ok((true, Ok(Some(0)))),
            "a held output holds the keeper"
        );
        let _ = holder.write_all(b"{\"n\":3}\n");
        assert!(
            keep.append(b"{}").is_err(),
            "a line is kept after the end was told"
        );
        let stream = fs::read(folder.join(STREAM)).expect("the stream");
        assert_eq!(stream, b"{\"n\":1}\n{\"n\":2}\n");
    }

    /// A clock that stands for a write that stalls: the keeper reads it for each line, as it holds
    /// the stream. Its first reading says so and waits until it is let go.
    struct Stalls {
        reached: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        goes_on: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl Clock for Stalls {
        fn now(&self) -> Timestamp {
            if let Some(reached) = lock(&self.reached).take() {
                let _ = reached.send(());
                let _ = lock(&self.goes_on).recv();
            }
            Timestamp::from_unix_millis(1_790_000_000_000).expect("a time")
        }
    }

    /// Reads `output` with `keep` on a thread of its own, and says when that is over.
    fn reads_out(keep: &Arc<Keep>, output: std::io::PipeReader) -> std::sync::mpsc::Receiver<bool> {
        let (told, tells) = std::sync::mpsc::channel();
        let keep = Arc::clone(keep);
        std::thread::spawn(move || {
            let _ = told.send(keep.read_out(output).is_ok());
        });
        tells
    }

    const SOON: std::time::Duration = std::time::Duration::from_millis(300);
    const LONG: std::time::Duration = std::time::Duration::from_secs(20);

    /// A write of the keeper that stands for longer than the wait loses no line that the tree left in
    /// the pipe, and no process is said to hold an output that is closed.
    #[test]
    fn a_write_that_stands_for_longer_than_the_wait_loses_no_line() {
        let home = hive_testkit::runner::home::Home::new("keeper-stalls").expect("a folder");
        let (reached, reaches) = std::sync::mpsc::channel();
        let (go_on, goes_on) = std::sync::mpsc::channel();
        let clock = Stalls {
            reached: Mutex::new(Some(reached)),
            goes_on: Mutex::new(goes_on),
        };
        let mut keep = keep_in(home.folder(), Some(Ok(Some(0))), 20_000);
        keep.clock = Arc::new(clock);
        keep.output_wait = 1_500;
        let wait = std::time::Duration::from_millis(keep.output_wait);
        let keep = Arc::new(keep);
        assert_eq!(keep.end_tree(), Ok(Some(0)));
        let (output, mut holder) = std::io::pipe().expect("a pipe");
        let tells = reads_out(&keep, output);
        assert!(tells.recv_timeout(SOON).is_err(), "the output was left");
        for n in 0..60 {
            holder
                .write_all(format!("{{\"n\":{n}}}\n").as_bytes())
                .expect("a line");
        }
        drop(holder);
        reaches
            .recv_timeout(LONG)
            .expect("the first line is written");
        assert!(tells.recv_timeout(2 * wait).is_err(), "a write under way");
        go_on.send(()).expect("the write goes on");
        assert_eq!(tells.recv_timeout(LONG), Ok(true));
        assert!(!lock(&keep.state).held, "a closed output is told as held");
        let stream = fs::read_to_string(home.folder().join(STREAM)).expect("the stream");
        assert_eq!(stream.lines().count(), 61, "lines of the tree are lost");
    }

    /// A process outside of the tree that goes on writing begins the wait again only so often.
    #[test]
    fn an_output_that_goes_on_after_the_end_does_not_hold_the_keeper() {
        let home = hive_testkit::runner::home::Home::new("keeper-goes-on").expect("a folder");
        let mut keep = keep_in(home.folder(), Some(Ok(Some(0))), 20_000);
        keep.output_wait = 100;
        let keep = Arc::new(keep);
        assert_eq!(keep.end_tree(), Ok(Some(0)));
        let (output, mut holder) = std::io::pipe().expect("a pipe");
        let tells = reads_out(&keep, output);
        let left = (0..1_000).any(|_| {
            holder.write_all(b"{}\n").expect("a line");
            tells.recv_timeout(std::time::Duration::from_millis(20)) == Ok(true)
        });
        assert!(left, "a process that goes on writing holds the keeper");
        assert!(lock(&keep.state).held, "the output is told as ended");
    }

    /// What comes within the wait after the end of the tree is kept, and an output that ends within
    /// it is told as no held one.
    #[test]
    fn an_output_is_read_on_after_the_end_for_the_wait() {
        let home = hive_testkit::runner::home::Home::new("keeper-read-on").expect("a folder");
        let mut keep = keep_in(home.folder(), Some(Ok(Some(0))), 20_000);
        keep.output_wait = 60_000;
        let keep = Arc::new(keep);
        let (output, mut holder) = std::io::pipe().expect("a pipe");
        let tells = reads_out(&keep, output);
        assert_eq!(keep.end_tree(), Ok(Some(0)));
        assert!(
            tells.recv_timeout(SOON).is_err(),
            "the output was left at the end"
        );
        holder.write_all(b"{\"n\":2}\n").expect("a line");
        drop(holder);
        assert_eq!(tells.recv_timeout(LONG), Ok(true));
        assert!(
            !lock(&keep.state).held,
            "an output that ended is told as held"
        );
        let stream = fs::read(home.folder().join(STREAM)).expect("the stream");
        assert_eq!(stream, b"{\"n\":1}\n{\"n\":2}\n");
    }

    /// After an end that failed a process of the tree may still write, so the output is read to its
    /// end, and nobody outside of the tree is said to hold it.
    #[test]
    fn after_an_end_that_failed_the_output_is_read_to_its_end() {
        let home = hive_testkit::runner::home::Home::new("keeper-failed").expect("a folder");
        let failed = Err("the tree still runs".to_owned());
        let keep = Arc::new(keep_in(home.folder(), Some(failed.clone()), 20_000));
        let (output, holder) = std::io::pipe().expect("a pipe");
        let tells = reads_out(&keep, output);
        assert_eq!(keep.end_tree(), failed);
        let wait = std::time::Duration::from_millis(keep.output_wait);
        assert!(
            tells.recv_timeout(5 * wait).is_err(),
            "the output of a tree that runs was left"
        );
        drop(holder);
        assert_eq!(tells.recv_timeout(LONG), Ok(true));
        assert!(!lock(&keep.state).held, "a tree that runs is told as gone");
    }

    /// A line that waits for one whose write hangs is let go as the end of the tree begins, and not
    /// only once its own wait has passed.
    #[test]
    fn a_line_that_waits_is_let_go_at_once_as_the_end_begins() {
        let home = hive_testkit::runner::home::Home::new("keeper-at-once").expect("a folder");
        let mut keep = keep_in(home.folder(), Some(Ok(Some(0))), 20_000);
        keep.send_wait = 60_000;
        let keep = Arc::new(keep);
        lock(&keep.sends).under_way = true;
        lock(&keep.sends).lines = 1;
        let (told, tells) = std::sync::mpsc::channel();
        let waits = Arc::clone(&keep);
        std::thread::spawn(move || {
            let _ = told.send(matches!(Turn::of(&waits), Ok(None)));
        });
        assert!(tells.recv_timeout(SOON).is_err(), "the line did not wait");
        assert_eq!(keep.end_tree(), Ok(Some(0)));
        assert_eq!(
            tells.recv_timeout(LONG),
            Ok(true),
            "a line that waited was not let go as the end began"
        );
    }

    /// A connection that gives the token and no ask is refused once the wait has passed, and then
    /// holds the keeper's end no more.
    #[test]
    fn a_token_that_no_ask_follows_holds_the_keeper_only_for_the_wait() {
        let home = hive_testkit::runner::home::Home::new("keeper-no-ask").expect("a folder");
        let folder = home.folder().to_owned();
        let (keep, reach) = kept_within(&folder, Some(Ok(Some(0))), 1_000);
        let mut silent = with_the_token(&reach);
        let told = next_told(&mut silent);
        assert!(matches!(told, Tell::Refused { .. }), "{told:?}");
        let (finished, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = finished.send(keep.finish(&folder));
        });
        assert_eq!(done.recv_timeout(WITHIN), Ok(Ok(Some(0))));
    }

    /// A line whose turn does not come within the wait is not taken, and says so; one beyond those
    /// that may wait is told at once. Once the turn is free again, a line is taken.
    #[test]
    fn a_line_with_no_turn_is_told_that_nothing_of_it_was_written() {
        let home = hive_testkit::runner::home::Home::new("keeper-turn").expect("a folder");
        let (keep, reach) = kept(home.folder(), Some(Ok(Some(0))));
        let sent = || {
            let line = Ask::Send {
                line: "{}".into(),
                by: None,
            };
            next_told(&mut ask(&reach, &line).expect("the keeper is reached"))
        };
        let on_their_way = |under_way, lines| {
            let mut sends = lock(&keep.sends);
            (sends.under_way, sends.lines) = (under_way, lines);
        };
        on_their_way(true, 1);
        assert!(matches!(sent(), Tell::NotYet { why } if why.contains("still on its way")));
        assert_eq!(lock(&keep.sends).lines, 1, "it waits no more");
        on_their_way(true, SENDS_MOST);
        assert!(matches!(sent(), Tell::NotYet { why } if why.contains("as many lines")));
        on_their_way(false, 0);
        // It has its turn, and the session has no harness.
        assert!(matches!(sent(), Tell::Refused { .. }));
        let sends = lock(&keep.sends);
        assert_eq!((sends.under_way, sends.lines), (false, 0));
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
