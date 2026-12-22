//! `hive hook <harness>`: the hook shim, the command that a harness runs at each of its hooks.
//!
//! The shim is the binary itself, which the harness starts with the words `hook <harness>` and no
//! shell: no shell and no script is on the path of a hook. It holds no state and decides nothing:
//! it hands the input of the hook to the daemon of the home, and the answer of the daemon to the
//! harness.
//!
//! # One input
//!
//! 1. It reads the input of the hook on its standard input, at most [`HOOK_MOST`] bytes.
//! 2. It stamps it ([`Stamp`]): with the time at which the system made the shim's own process,
//!    which follows the order in which the harness fired its points whatever the order in which
//!    the shims reach the daemon, and with the clock only where the system does not say that time
//!    (the module doc of `daemon/sources.rs`, A process); and with a seed that it draws from the
//!    system's randomness. The daemon draws the made ids of the hook from its stamp, and knows the
//!    input by it, so it takes the input once however often it comes (`daemon/stamp.rs`,
//!    `daemon/taken.rs`).
//! 3. It names the process of the harness, where the harness gives the hook its id: Claude Code
//!    gives it as `CLAUDE_PID`, which the shim reads, beside the two variables of a session that Hive
//!    launched (below), and nothing else of its environment but the home. The daemon watches that
//!    process, and a session whose harness is gone without an end ends `lost`
//!    (`daemon/watch.rs`).
//! 4. It posts the input to the daemon (`POST /hooks/<harness>`) with its stamp, the process of the
//!    harness and a fresh nonce ([`post`]). It connects within [`CONNECT_MOST`], and gives the
//!    daemon [`ANSWER_WAIT`] in all, the connect included, for its answer. At a point that the
//!    harness waits for, `Stop`, `StopFailure`, `Interrupt` and `SessionEnd` of Claude Code
//!    (`HookPoint::waits`), it gives it [`WAITED_ANSWER_WAIT`], cut so that [`KEEP_ROOM`] of the
//!    budget of the hook is left for a keep in the spool, counted from the moment the system made
//!    the shim's process ([`Around::wait_for`]).
//! 5. An answer `200` that carries the proof of its nonce under the proof key of `api.json` goes to
//!    the harness, its body on the shim's standard output: [`Delivered::Answered`].
//! 6. Every other outcome keeps the input in the spool of the home under its stamp
//!    ([`Delivered::Spooled`]), through the one writer of the spool and within its bound
//!    (`daemon/spool.rs`): no `api.json`, or one that is not the user's own; a port where nothing
//!    listens; an answer without the proof, from a program that took the port; no answer within
//!    the wait; and any answer but `200` and the refusals of the next step, as the `503` of a
//!    daemon that is busy. The daemon drains the spool, so a hook that a slow daemon took and the
//!    shim spooled as well comes to the daemon twice under one stamp, and the daemon takes it once.
//! 7. An answer `400`, `404`, `405` or `413` refuses what the input holds or the path that it
//!    names, which the same input would get again: the input is dropped.
//!
//! # A session that Hive launched
//!
//! The launch of a session gives it hooks of Hive's own, with the word `--launched`, and they run
//! beside those that setup wrote. The hook of setup stands down ([`Delivered::StoodDown`]) where it
//! knows that the hook of the launch hands the same input over, and hands it over itself wherever it
//! does not know: [`launched`] says when.
//!
//! The hook of the launch states the version of the harness to the daemon, in the header
//! [`HARNESS_VERSION`], since the input of a hook of Claude Code names none, and in the frame of the
//! spool where the input is kept there. It reads it of the variable of the launch
//! `HIVE_HARNESS_VERSION` ([`stated`]). A hook of setup states none, also in a session that inherited
//! the variable. The header is a word of the hook and proves nothing: whether the daemon goes by it is
//! the daemon's to decide.
//!
//! # It never fails the harness
//!
//! The shim ends with the code 0 whatever came of the input, and writes nothing to the harness
//! but an answer of the daemon: the harness goes on as if no hook were set. A harness reads the
//! code 2 as a block of what its hook was about (`cli/mod.rs`), and the shim never ends with it.
//!
//! # What it drops it counts
//!
//! An input that is dropped ([`Dropped`]) adds one to the count of its reason in the file
//! `<home>/spool/<harness>.dropped`, beside the folder of the spool of the harness, which the
//! drain of the spool does not read: one line `<reason> <count>` for each reason that came, in the
//! order of [`Dropped::ALL`]. The count is a guard and no account: several shims that drop at one
//! moment may count one input fewer, and a home that does not take the file counts nothing.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive_adapter::HarnessVersion;
use hive_api::contract::door::ApiFile;
use hive_api::contract::proof::{NONCE, Nonce, PROOF};
use hive_claude::adapter::HARNESS as CLAUDE_CODE;
use hive_claude::hooks::point::HookPoint;
use hive_claude::setup::launched::Launched;
use hive_claude::setup::{LAUNCHED_VERSION, LAUNCHED_WORD, TIMEOUT};
use hive_core::clock::Clock;
use hive_core::time::Timestamp;

use super::client::{ANSWER_MOST, Answered, read_answer};
use super::statusline;
use crate::daemon::home::{make_own_folder, read_api_file, read_own, write_own};
use crate::daemon::hub::{HOOK_MOST, HOOKS};
use crate::daemon::sources::{SystemClock, created, nonce_bytes, seed_bytes};
use crate::daemon::spool::{self, BOUND, Bound, Kept, Note, SPOOL};
use crate::daemon::stamp::{STAMP, Stamp};
use crate::daemon::watch::HARNESS_PROCESS;

pub mod launched;
#[cfg(test)]
mod orders;
#[cfg(test)]
pub(crate) mod tests;

/// The most that the shim waits for the daemon's answer, the connect included, before it keeps the
/// input in the spool, at an `async` point: so that Hive's share of a hook, above the start of its
/// process, stays within the budget of 50 ms at the 99th percentile (`tests/hook_budget.rs`).
pub const ANSWER_WAIT: Duration = Duration::from_millis(30);

/// The most that the shim waits for the daemon's answer, the connect included, before it keeps the
/// input in the spool, at a point that the harness waits for (`HookPoint::waits`). The harness
/// waits there in any case, and the spool costs more than the wait: under a disk that other
/// programs kept busy with synced writes, the daemon answered such a point within half a second,
/// its slowest commit among it, while a keep took 62 ms at the median and up to 1.7 s. The wait is
/// cut so that it stays within the budget of the hook ([`Around::wait_for`]).
pub const WAITED_ANSWER_WAIT: Duration = Duration::from_secs(1);

/// What the shim leaves of the budget of a hook that the harness waits for, after its wait, for a
/// keep in the spool: under the busy disk of [`WAITED_ANSWER_WAIT`], a keep took 162 ms at the
/// 90th percentile.
pub const KEEP_ROOM: Duration = Duration::from_millis(500);

/// The budget of a hook at the point `point`, which the harness waits for, from the moment the
/// system made the shim's process: the hooks of `SessionEnd` share 1.5 seconds (the page "Hooks
/// reference" of Claude Code, "Timeouts"), and setup gives the hook of each other point
/// [`TIMEOUT`] seconds.
fn budget(point: HookPoint) -> Duration {
    match point {
        HookPoint::SessionEnd => Duration::from_millis(1500),
        _ => Duration::from_secs(u64::from(TIMEOUT)),
    }
}

/// The most that the shim waits for its connect to the port of `api.json`. A daemon that listens
/// on the loopback address takes a connect at once, while Windows refuses a connect to a port where
/// nothing listens only after about two seconds of tries.
pub const CONNECT_MOST: Duration = Duration::from_millis(20);

/// The header in which the hook of a launch states the version of its harness (the module doc, A
/// session that Hive launched).
pub const HARNESS_VERSION: &str = "Hive-Harness-Version";

/// The ending of the file of the counts of the inputs that the shim dropped, beside the folder of
/// the spool of its harness.
pub const DROPPED: &str = "dropped";

/// The most bytes of the file of the counts that the shim reads.
const DROPPED_MOST: usize = 1024;

/// What the shim did with one input.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Delivered {
    /// The daemon took it, and its answer went to the harness.
    Answered,
    /// The daemon did not take it in time, and the spool keeps it under its stamp, in this file.
    Spooled(PathBuf),
    /// It was dropped, and why.
    Dropped(Dropped),
    /// The hook that the launch of its session gave the harness hands it over, so this one did
    /// nothing ([`launched`]).
    StoodDown,
}

/// Why the shim dropped an input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dropped {
    /// It was larger than the daemon takes.
    TooLarge,
    /// It could not be read.
    Unread,
    /// The daemon refused what it holds, as it would refuse it again.
    Refused,
    /// The spool of the harness holds its most files or bytes.
    SpoolFull,
    /// The spool did not take it: a fault of the file system.
    Unkept,
    /// The system gave no randomness for the seed of its stamp.
    NoSeed,
}

impl Dropped {
    /// Every reason, in the order of the lines of the file of the counts.
    pub const ALL: [Self; 6] = [
        Self::TooLarge,
        Self::Unread,
        Self::Refused,
        Self::SpoolFull,
        Self::Unkept,
        Self::NoSeed,
    ];

    /// The word of the reason in the file of the counts.
    pub fn word(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::Unread => "unread",
            Self::Refused => "refused",
            Self::SpoolFull => "spool_full",
            Self::Unkept => "unkept",
            Self::NoSeed => "no_seed",
        }
    }
}

/// What the shim takes from around it beside its input: its stamp, the process of its harness, the
/// waits for the daemon and the bound of the spool.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Around {
    /// The stamp of the input, or `None` where the system gave no seed.
    pub stamp: Option<Stamp>,
    /// The id of the process of the harness, where the harness gives it.
    pub harness: Option<u32>,
    /// The most that it waits for the daemon's answer, the connect included, at an `async` point:
    /// [`ANSWER_WAIT`].
    pub wait: Duration,
    /// The most that it waits for the daemon's answer, the connect included, at a point that the
    /// harness waits for: [`WAITED_ANSWER_WAIT`].
    pub waited: Duration,
    /// The time at which the system made the shim's process, from which the budget of a hook that
    /// the harness waits for counts, or `None` where the system does not say it: the wait at such a
    /// point is then [`Around::waited`] whole.
    pub made: Option<Timestamp>,
    /// The bound of the spool.
    pub bound: Bound,
    /// What the launch of the session says to this hook, where Hive launched it and this is a hook
    /// that setup wrote ([`launched::said`]).
    pub launched: Option<Launched>,
    /// The version of the harness that the launch started, where this is the hook that the launch gave
    /// the session ([`stated`]).
    pub stated: Option<HarnessVersion>,
}

impl Around {
    /// What the shim of `harness`, run with the words `words`, takes from this process and its
    /// environment (the module doc).
    pub fn here(harness: &str, words: &[&str]) -> Self {
        Self {
            stamp: stamp(),
            harness: harness_process(harness, &|name| std::env::var_os(name)),
            wait: ANSWER_WAIT,
            waited: WAITED_ANSWER_WAIT,
            made: created(std::process::id()),
            bound: BOUND,
            launched: launched::said(harness, words, &|name| std::env::var_os(name)),
            stated: stated(harness, words, &|name| std::env::var_os(name)),
        }
    }

    /// The most that the shim waits for the daemon's answer to `body`, the input of a hook of
    /// `harness`, with the time on `clock`: [`Around::wait`] at an `async` point, and at a point
    /// that the harness waits for [`Around::waited`], cut so that [`KEEP_ROOM`] of the budget of
    /// the hook is left after it, counted from [`Around::made`], and never shorter than
    /// [`Around::wait`].
    pub fn wait_for(&self, harness: &str, body: &[u8], clock: &dyn Clock) -> Duration {
        let Some(point) = waited(harness, body) else {
            return self.wait;
        };
        let Some(made) = self.made else {
            return self.waited;
        };
        let spent = clock.now().since(made).map_or(Duration::ZERO, |spent| {
            Duration::from_millis(spent.as_millis())
        });
        let left = budget(point)
            .saturating_sub(KEEP_ROOM)
            .saturating_sub(spent);
        self.waited.min(left).max(self.wait)
    }
}

/// The point that the harness `harness` waits for of which `body` is the input: `Stop`,
/// `StopFailure`, `Interrupt` or `SessionEnd` of Claude Code ([`HookPoint::waits`]). An input of
/// another point, and one that does not read, is `None`.
fn waited(harness: &str, body: &[u8]) -> Option<HookPoint> {
    if harness != CLAUDE_CODE {
        return None;
    }
    // Most inputs are no such point, and are not read as one.
    let holds = |word: &[u8]| body.windows(word.len()).any(|part| part == word);
    if !(holds(b"Stop") || holds(b"Interrupt") || holds(b"SessionEnd")) {
        return None;
    }
    let input: serde_json::Value = serde_json::from_slice(body).ok()?;
    HookPoint::named(input.get("hook_event_name")?.as_str()?).filter(|point| point.waits())
}

/// The stamp of the input of this process: the time at which the system made it, or the clock where
/// the system does not say it, and a seed of the system's randomness.
pub fn stamp() -> Option<Stamp> {
    let at = created(std::process::id()).unwrap_or_else(|| SystemClock.now());
    seed_bytes().ok().map(|seed| Stamp { at, seed })
}

/// The id of the process of the harness `harness`, from the variable of the environment in which
/// the harness names it to its hooks, as `env` reads it: `CLAUDE_PID` for Claude Code, and none
/// for a harness that names none. `None` where the variable is not there or is no id of a process.
pub fn harness_process(
    harness: &str,
    env: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<u32> {
    let variable = match harness {
        "claude-code" => "CLAUDE_PID",
        _ => return None,
    };
    let text = env(variable)?;
    let text = text.to_str()?;
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits || text.starts_with('0') {
        return None;
    }
    text.parse().ok()
}

/// The version that a hook of `harness` with the words `words` states to the daemon, from the variable
/// of the launch [`LAUNCHED_VERSION`] as `env` reads it. `None` for a hook whose words do not hold
/// [`LAUNCHED_WORD`], for another harness than Claude Code, and where the variable is not there or
/// does not read as a version.
///
/// The launch gives the hooks with that word to the one harness that it starts. A second harness in
/// the session inherits the variable and has none of those hooks, so it states nothing.
pub fn stated(
    harness: &str,
    words: &[&str],
    env: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<HarnessVersion> {
    if harness != CLAUDE_CODE || !words.contains(&LAUNCHED_WORD) {
        return None;
    }
    HarnessVersion::from_reported(env(LAUNCHED_VERSION)?.to_str()?).ok()
}

/// The home that the words of a hook or of the status line name after `--home`: setup names it so
/// where it ran under a home other than the default (`setup/claude`), and it stands before the
/// home of the environment (`cli/mod.rs`). An empty word after `--home` names no home.
pub fn named_home(words: &[&str]) -> Option<PathBuf> {
    words
        .windows(2)
        .find(|pair| pair[0] == "--home" && !pair[1].is_empty())
        .map(|pair| PathBuf::from(pair[1]))
}

/// Runs the shim with the words `words`: the input of the hook in, the answer of the daemon out. It
/// always succeeds.
pub fn run(
    harness: &str,
    words: &[&str],
    home: &Path,
    input: &mut dyn Read,
    output: &mut dyn Write,
) -> ExitCode {
    let _ = deliver(harness, home, input, output, &Around::here(harness, words));
    ExitCode::SUCCESS
}

/// Hands one input of a hook over, as the module doc says, and says what became of it.
pub fn deliver(
    harness: &str,
    home: &Path,
    input: &mut dyn Read,
    output: &mut dyn Write,
    around: &Around,
) -> Delivered {
    let mut body = Vec::new();
    let delivered = handed(harness, home, input, output, around, &mut body);
    if let Delivered::Dropped(why) = &delivered {
        count(home, harness, *why);
    }
    if harness == statusline::HARNESS {
        forget_the_reading(home, &body);
    }
    delivered
}

/// Removes the file of the last reading of the status line of a session, at the hook of its end
/// (the module doc of `cli/statusline`, A reading posted once).
fn forget_the_reading(home: &Path, body: &[u8]) {
    // Most inputs are no end, and are not read as one.
    if !body.windows(10).any(|ten| ten == b"SessionEnd") {
        return;
    }
    let Ok(input) = serde_json::from_slice::<serde_json::Value>(body) else {
        return;
    };
    if input["hook_event_name"] == "SessionEnd"
        && let Some(session) = input["session_id"].as_str()
    {
        statusline::forget(home, session);
    }
}

/// Hands one input over, without the count of what it drops.
fn handed(
    harness: &str,
    home: &Path,
    input: &mut dyn Read,
    output: &mut dyn Write,
    around: &Around,
    body: &mut Vec<u8>,
) -> Delivered {
    if input.take(HOOK_MOST as u64 + 1).read_to_end(body).is_err() {
        return Delivered::Dropped(Dropped::Unread);
    }
    let cut = body.len() > HOOK_MOST;
    if let Some(launched) = &around.launched
        && launched::hands_over(launched, home, around.harness, body, cut)
    {
        return Delivered::StoodDown;
    }
    if cut {
        return Delivered::Dropped(Dropped::TooLarge);
    }
    let Some(stamp) = around.stamp else {
        return Delivered::Dropped(Dropped::NoSeed);
    };
    let mut headers = vec![(STAMP, stamp.text())];
    if let Some(process) = around.harness {
        headers.push((HARNESS_PROCESS, process.to_string()));
    }
    let version = around.stated.as_ref().map(HarnessVersion::as_str);
    if let Some(version) = version {
        headers.push((HARNESS_VERSION, version.to_owned()));
    }
    let wait = around.wait_for(harness, body, &SystemClock);
    let body: Arc<[u8]> = body.as_slice().into();
    match post(home, &format!("{HOOKS}{harness}"), &headers, &body, wait) {
        Ok(answered) if answered.status == 200 => {
            let _ = output.write_all(&answered.body);
            let _ = output.flush();
            return Delivered::Answered;
        }
        Ok(answered) if matches!(answered.status, 400 | 404 | 405 | 413) => {
            return Delivered::Dropped(Dropped::Refused);
        }
        Ok(_) | Err(_) => {}
    }
    let note = Note {
        stated: version.map(str::to_owned),
        ..Note::default()
    };
    match spool::keep_noted(home, harness, &stamp, &note, &body, &around.bound) {
        Ok(Kept::File(file)) => Delivered::Spooled(file),
        Ok(Kept::Full(_)) => Delivered::Dropped(Dropped::SpoolFull),
        Err(_) => Delivered::Dropped(Dropped::Unkept),
    }
}

/// Posts `body` to the daemon of `home` at `target`, with the headers `more`, and waits `wait` at
/// most for its answer, the connect included: the request of the shim and of the status line. An
/// answer without the proof of its nonce, and a wait that passed, are errors. The request runs on
/// a thread of its own, which a process that ends after the wait leaves behind: the process of a
/// hook ends at once after it, and the thread with it.
pub fn post(
    home: &Path,
    target: &str,
    more: &[(&str, String)],
    body: &Arc<[u8]>,
    wait: Duration,
) -> io::Result<Answered> {
    let file = read_api_file(home)?;
    let nonce = Nonce::from_bytes(nonce_bytes().map_err(io::Error::other)?);
    let mut head = format!(
        "POST {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\n\
         {NONCE}: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        file.port,
        file.token.as_str(),
        nonce.text(),
        body.len()
    );
    for (name, value) in more {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("Connection: close\r\n\r\n");
    let (said, came) = mpsc::channel();
    let body = Arc::clone(body);
    thread::Builder::new()
        .name("hook".to_owned())
        .spawn(move || {
            let _ = said.send(asked(&file, &nonce, &head, &body, wait));
        })?;
    came.recv_timeout(wait).unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the daemon did not answer within the wait",
        ))
    })
}

/// Asks one request on a connection of its own, and takes its answer where it carries the proof of
/// the nonce.
fn asked(
    file: &ApiFile,
    nonce: &Nonce,
    head: &str,
    body: &[u8],
    wait: Duration,
) -> io::Result<Answered> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, file.port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_MOST)?;
    stream.set_read_timeout(Some(wait))?;
    stream.set_write_timeout(Some(wait))?;
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    let mut answer = Vec::new();
    stream.take(ANSWER_MOST).read_to_end(&mut answer)?;
    if !proven(file, nonce, &answer) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the answer does not carry the proof of the nonce: no daemon of this home answered",
        ));
    }
    read_answer(&answer).ok_or_else(|| io::Error::other("the answer of the daemon does not read"))
}

/// Whether the head of `answer` carries one proof, and the one of `nonce` under the proof key of
/// `api.json`.
fn proven(file: &ApiFile, nonce: &Nonce, answer: &[u8]) -> bool {
    let Some(end) = answer.windows(4).position(|four| four == b"\r\n\r\n") else {
        return false;
    };
    let Ok(head) = core::str::from_utf8(&answer[..end]) else {
        return false;
    };
    let proofs: Vec<&str> = head
        .split("\r\n")
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case(PROOF))
        .map(|(_, value)| value.trim_matches([' ', '\t']))
        .collect();
    matches!(proofs[..], [proof] if file.proof.proves(nonce, proof))
}

/// The file of the counts of the inputs of `harness` that the shim dropped.
pub fn dropped_file(home: &Path, harness: &str) -> PathBuf {
    home.join(SPOOL).join(format!("{harness}.{DROPPED}"))
}

/// The counts of the inputs of `harness` that the shim dropped, by reason, in the order of
/// [`Dropped::ALL`]: all zero where the file is not there or does not read.
pub fn dropped(home: &Path, harness: &str) -> [u64; 6] {
    let mut counts = [0; 6];
    let Ok(text) = read_own(&dropped_file(home, harness), DROPPED_MOST) else {
        return counts;
    };
    let Ok(text) = core::str::from_utf8(&text) else {
        return counts;
    };
    for line in text.lines() {
        let Some((word, count)) = line.split_once(' ') else {
            continue;
        };
        let at = Dropped::ALL.iter().position(|why| why.word() == word);
        if let (Some(at), Ok(count)) = (at, count.parse()) {
            counts[at] = count;
        }
    }
    counts
}

/// Adds one to the count of `why` in the file of the counts of `harness` (the module doc). A
/// harness whose name is no plain name of a file counts nothing, nor does a home that does not
/// take the file.
fn count(home: &Path, harness: &str, why: Dropped) {
    let plain = !harness.is_empty()
        && !harness.starts_with('.')
        && harness
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if !plain {
        return;
    }
    let mut counts = dropped(home, harness);
    if let Some(at) = Dropped::ALL.iter().position(|reason| *reason == why) {
        counts[at] = counts[at].saturating_add(1);
    }
    let text: String = Dropped::ALL
        .iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|(why, count)| format!("{} {count}\n", why.word()))
        .collect();
    if make_own_folder(home).is_ok() && make_own_folder(&home.join(SPOOL)).is_ok() {
        let _ = write_own(&dropped_file(home, harness), text.as_bytes());
    }
}
