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
//!    the shim's process ([`Around::wait_for`]). So it does in a session that Hive launched at a call
//!    that starts workers ([`starts_workers`]), below.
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
//! spool where the input is kept there. Beside it the header [`WAITS`] says how long the hook can come to wait for the
//! answer to this input. It reads
//! the version of the variable of the launch
//! `HIVE_HARNESS_VERSION` ([`stated`]). A hook of setup states none, also in a session that inherited
//! the variable. The header is a word of the hook and proves nothing: whether the daemon goes by it is
//! the daemon's to decide.
//!
//! **A call that starts workers.** Before one the daemon reads the files that say what holds the worker, and
//! asks the router and the budgets by them. That takes milliseconds, and longer on a busy machine. An answer
//! that came too late would let the worker start with no budget asked, and it may then spend for hours. So the
//! hook of the launch waits up to [`WAITED_ANSWER_WAIT`] there. A worker takes seconds to start, and no other
//! call of a tool waits longer.
//!
//! **A prompt and a result, where the rules of the sanitizer stand in the list.** They hold a prompt and mask a
//! result in which a value stands, and the search of a long text takes longer than [`ANSWER_WAIT`]. So where the
//! table of the list names such a rule at the point (`rules/fallback.rs`, [`searched`]) the hook of the launch waits
//! up to [`WAITED_ANSWER_WAIT`] in all for a daemon that took the connection. Most answers come long before. After it
//! nobody knows what stands in the text, so the shim holds the prompt, or puts words in the place of each string of the
//! result, and the frame of the spool names the rule ([`Searches`]). It does so as well where the daemon answered
//! without the rules, as the `503` of one that is busy, where it ended before it answered, and where there is none.
//!
//! One text goes on that nobody searched: a prompt where no daemon is there to take it ([`nobody_serves`]), once the
//! spool keeps it, so that whoever drains the spool says what passed. Where the spool does not keep it in time, it is
//! held. A result never goes on so, or a session could end the daemon to read what the daemon masks. The word of a
//! daemon that starts (`daemon/starting.rs`) opens nothing either: any process of the person can write it. It only
//! chooses what the shim says.
//!
//! After a `/clear` the harness goes on under another id with the hooks of the launch, and no launch of the home has a
//! session of that id. The daemon then answers `503` with the code `not_found`, and the shim does as after any other
//! `503` and says why.
//!
//! At the point before the harness takes changed settings over, the hook of a launch asks nobody and says no
//! ([`settings`]).
//!
//! # Where the daemon does not answer in time
//!
//! The harness waits for the hook of the launch, and reads its answer. Where such a hook states a
//! version ([`Around::stated`]) and the daemon has not answered within the wait of step 4, or has
//! answered that it had no time left (`503`), the table of the list in force says what the point
//! does (`rules/fallback.rs`):
//!
//! - At a point that no rule closes, and at one where the harness takes no refusal, the harness goes
//!   on, and the input is kept as in step 6, with the time that the shim waited.
//! - At a point that a rule closes the shim waits on, [`Around::closed`] in all, or for as long as
//!   the budget of the hook leaves, of which the start of the shim may have taken much. An answer of the daemon
//!   that comes by then goes to the harness. Otherwise the shim writes the refusal of that
//!   rule in the form of the harness, and keeps the input in the spool with the name of the rule and
//!   the time that it waited, from which the drain records the decision. Where nothing listens there
//!   is no answer to wait for, and it refuses at once. It refuses as well where the daemon refused
//!   the input, or the system gave no seed: no rule was asked then either.
//! - At a call that starts workers ([`starts_workers`]) whose point no rule closes, the table says what the
//!   router does of a call that nobody asked it about. At `enforce` it closes the call as a rule closes a point:
//!   the shim refuses it, with words that ask for it again, since a worker that starts past a reached budget may
//!   spend for hours. At `advise` the call goes on, and the shim writes for the agent that nothing holds what it
//!   starts ([`Unheld`]).
//! - The end of a turn or of a sub-agent is refused once. Where its input says that an end was
//!   refused before (`stop_hook_active`), the shim lets it go and names the rule in the frame
//!   ([`Note::let_go`]). With no daemon nothing else would ever let the agent end, and it would work
//!   on, and spend, for as long as the daemon is down.
//!
//! An input over [`HOOK_MOST`] is handed to nobody. The shim reads all of it, up to [`WHOLE_MOST`], and the hook of
//! a launch answers as where no daemon answered: it refuses the call that a rule closes, holds the prompt, and puts
//! words in the place of each string of the result. A longer one, or one that does not read, names no point, and the
//! harness goes on.
//! A hook that states no version has no answer to give: the harness does not wait for it, or its
//! version is not known.
//!
//! # It never fails the harness
//!
//! The shim ends with the code 0 whatever came of the input, and writes nothing to the harness
//! but an answer of the daemon, the refusal of a rule that closes the point and the words that nothing holds a
//! worker: the harness goes on as if no hook were set. A harness reads the code 2 as a block of what its hook was about
//! (`cli/mod.rs`), and the shim never ends with it.
//!
//! The harness cuts off a hook that goes on past its budget, and what it wrote is lost: a prompt that was held would go
//! on. So where the hook of a launch wrote its answer, the keep in the spool has what is left of the budget but
//! [`END_ROOM`], on a thread of its own, and the shim ends then whether the frame stands or not.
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive_adapter::{Adapter as _, HarnessVersion, Tested};
use hive_api::contract::door::ApiFile;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::proof::{NONCE, Nonce, PROOF};
use hive_claude::adapter::{ClaudeCode, HARNESS as CLAUDE_CODE};
use hive_claude::hooks::point::HookPoint;
use hive_claude::setup::launched::Launched;
use hive_claude::setup::{KEEPS_WORD, LAUNCHED_VERSION, LAUNCHED_WORD, TIMEOUT};
use hive_core::clock::Clock;
use hive_core::name::RuleName;
use hive_core::time::Timestamp;
use hive_rules::contract::{Answer, Go, Point};

use hive_rules::sanitizer::rules::Unsearched;

use super::client::{ANSWER_MOST, Answered, read_answer};
use super::statusline;
use crate::daemon::home::{make_own_folder, read_api_file, read_own, write_own};
use crate::daemon::hub::{HOOK_MOST, HOOKS};
use crate::daemon::kept::{Kept, read_kept};
use crate::daemon::placing::desk::{stopped, unheld};
use crate::daemon::sources::{SystemClock, created, nonce_bytes, seed_bytes};
use crate::daemon::spool::{self, BOUND, Bound, Note, SPOOL};
use crate::daemon::stamp::{STAMP, Stamp};
use crate::daemon::starting;
use crate::daemon::watch::HARNESS_PROCESS;
use crate::enforce::{NAME, SCRIPT, SPAWNS};
use crate::rules::fallback::{CLOSED_WAIT, Fallback, fallback, fallback_of_workers, searched};
use crate::rules::table;
use crate::sanitizer::guards::unsearched;

pub mod launched;
#[cfg(test)]
mod orders;
pub mod settings;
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
/// cut so that it stays within the budget of the hook ([`Around::wait_for`]). The hook of a launch
/// waits as long at a call that starts workers (the module doc, A session that Hive launched).
pub const WAITED_ANSWER_WAIT: Duration = Duration::from_secs(1);

/// The most that the shim waits at a point that a rule closes where the system does not say when it made the shim's
/// process ([`closed_wait`]).
const UNKNOWN_START_WAIT: Duration = Duration::from_millis(250);

/// The most bytes of an input over [`HOOK_MOST`] that the hook of a launch reads, to answer it by itself (the module
/// doc, A session that Hive launched).
pub const WHOLE_MOST: usize = 8 * HOOK_MOST;

/// What the shim leaves of the budget of a hook that the harness waits for, after its wait, for a
/// keep in the spool: under the busy disk of [`WAITED_ANSWER_WAIT`], a keep took 162 ms at the
/// 90th percentile.
pub const KEEP_ROOM: Duration = Duration::from_millis(500);

/// What the hook of a launch leaves of its budget for its own end, after the keep in the spool. Half of it is for the
/// count of an input that was dropped.
pub const END_ROOM: Duration = Duration::from_millis(200);

/// The budget of a hook at the point `point`, which the harness waits for, from the moment the
/// system made the shim's process: setup gives the hook of each point [`TIMEOUT`] seconds. At the end of a session
/// builds before 2026-12-30 gave it none, and the hooks of `SessionEnd` that name none share 1.5 seconds (the page
/// "Hooks reference" of Claude Code, "Timeouts"). The shim does not know which build set the profile up, so it keeps to
/// those.
///
/// The hook of a launch has longer at a call and at a prompt (`hive_claude::launch::rules`, `STOPS_AFTER`). It
/// reckons with [`TIMEOUT`] there too: a session that was started by an earlier build has that limit in its file,
/// and the harness goes on with a call whose hook it cancels there.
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

/// The header in which the hook of a launch says how many milliseconds it waits for the answer to its input at the
/// most ([`comes_to_wait`]). The daemon knows the wait of each point. It does not know how much of the budget the
/// start of the program took, and would write down as given an answer that comes after the shim gave up.
pub const WAITS: &str = "Hive-Hook-Waits";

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
    /// harness waits for, and in a session that Hive launched at a call that starts workers:
    /// [`WAITED_ANSWER_WAIT`].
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
    /// The most that it waits in all for the daemon's answer at a point that a rule closes, before
    /// it writes the refusal of that rule: [`CLOSED_WAIT`], and less where the system does not say when the
    /// shim's process was made ([`closed_wait`]).
    pub closed: Duration,
}

impl Around {
    /// What the shim of `harness`, run with the words `words`, takes from this process and its
    /// environment (the module doc).
    pub fn here(harness: &str, words: &[&str]) -> Self {
        let made = created(std::process::id());
        Self {
            stamp: stamp(),
            harness: harness_process(harness, &|name| std::env::var_os(name)),
            wait: ANSWER_WAIT,
            waited: WAITED_ANSWER_WAIT,
            made,
            bound: BOUND,
            launched: launched::said(harness, words, &|name| std::env::var_os(name)),
            stated: stated(harness, words, &|name| std::env::var_os(name)),
            closed: closed_wait(made),
        }
    }

    /// The most that the shim waits for the daemon's answer to `body`, the input of a hook of
    /// `harness`, with the time on `clock`: [`Around::wait`] at an `async` point, and at a point
    /// that the harness waits for [`Around::waited`], cut so that [`KEEP_ROOM`] of the budget of
    /// the hook is left after it, counted from [`Around::made`], and never shorter than
    /// [`Around::wait`]. A call that starts workers is such a point for the hook of a launch.
    pub fn wait_for(&self, harness: &str, body: &[u8], clock: &dyn Clock) -> Duration {
        self.waits_for(harness, body, clock).0
    }

    /// The wait of [`Around::wait_for`], and the most that the shim waits in all at a point that a
    /// rule closes: [`Around::closed`], cut at a point that the harness waits for as the first is. The
    /// harness waits for the hook of a launch at every point, so there it is always cut: a call whose hook
    /// the harness cancels goes on, and nobody has judged it.
    pub fn waits_for(&self, harness: &str, body: &[u8], clock: &dyn Clock) -> (Duration, Duration) {
        let of_workers = || {
            let is_one = self.stated.is_some() && called(harness, body).is_some();
            is_one.then_some(HookPoint::PreToolUse)
        };
        let point = waited(harness, body).or_else(of_workers);
        if point.is_none() && self.stated.is_none() {
            return (self.wait, self.closed);
        }
        let left = self.left(point.unwrap_or(HookPoint::PreToolUse), clock);
        let cut = |wait: Duration| wait.min(left).max(self.wait);
        let wait = point.map_or(self.wait, |_| cut(self.waited));
        (wait, cut(self.closed))
    }

    /// The most that the shim waits in all for the daemon's answer to a prompt or a result that a rule of the
    /// sanitizer searches: [`Around::waited`], cut as at a point that the harness waits for. Another harness has
    /// no such hook.
    pub fn searched_for(&self, harness: &str, clock: &dyn Clock) -> Duration {
        if harness != CLAUDE_CODE {
            return self.wait;
        }
        let left = self.left(HookPoint::UserPromptSubmit, clock);
        self.waited.min(left).max(self.wait)
    }

    /// What is left at the time on `clock` of the budget of a hook of `point` before
    /// [`KEEP_ROOM`], counted from [`Around::made`], and no bound where that is not known.
    fn left(&self, point: HookPoint, clock: &dyn Clock) -> Duration {
        self.left_before(KEEP_ROOM, point, clock)
            .unwrap_or(Duration::MAX)
    }

    /// What is left at the time on `clock` of the budget of a hook of `point` before the last `room` of it, or
    /// `None` where it is not known when the shim began.
    fn left_before(&self, room: Duration, point: HookPoint, clock: &dyn Clock) -> Option<Duration> {
        let spent = clock
            .now()
            .since(self.made?)
            .map_or(Duration::ZERO, |spent| {
                Duration::from_millis(spent.as_millis())
            });
        Some(budget(point).saturating_sub(room).saturating_sub(spent))
    }

    /// How long the hook of a launch may take to keep `body` in the spool ([`END_ROOM`]), or `None` for another,
    /// whose answer nobody waits for. Where it is not known when the shim began, `spent` is taken for all that is
    /// gone of its budget: what it waited for the answer.
    fn keeps_for(
        &self,
        (harness, body): (&str, &[u8]),
        spent: Duration,
        clock: &dyn Clock,
    ) -> Option<Duration> {
        self.stated.as_ref()?;
        let point = waited(harness, body).unwrap_or(HookPoint::UserPromptSubmit);
        let left = self.left_before(END_ROOM, point, clock);
        Some(left.unwrap_or_else(|| {
            let room = budget(point).saturating_sub(KEEP_ROOM);
            room.saturating_sub(spent)
        }))
    }

    /// How long the hook of a launch may take to count an input that was dropped ([`END_ROOM`]), or `None` for
    /// another.
    fn counts_for(&self) -> Option<Duration> {
        self.stated.as_ref().map(|_| END_ROOM / 2)
    }
}

/// The most that a shim waits at a closed point whose process the system made at `made`. Where the system does not
/// say it, nobody knows what the start left of the budget, so the wait is short: a refusal that comes after the
/// harness gave up lets the call go on.
fn closed_wait(made: Option<Timestamp>) -> Duration {
    made.map_or(CLOSED_WAIT.min(UNKNOWN_START_WAIT), |_| CLOSED_WAIT)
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
    let named: Named = serde_json::from_slice(body).ok()?;
    HookPoint::named(&named.hook_event_name).filter(|point| point.waits())
}

/// Whether a call of the tool `tool` of Claude Code starts workers: it spawns one, or it runs a script that
/// does.
pub fn starts_workers(tool: &str) -> bool {
    tool == SCRIPT || SPAWNS.contains(&tool)
}

/// The tool of `body`, where it is the input of the harness `harness` before a call that starts workers
/// ([`starts_workers`]). An input that does not read is none.
fn called(harness: &str, body: &[u8]) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Called {
        hook_event_name: String,
        tool_name: String,
    }
    let point = HookPoint::PreToolUse.name();
    // Most inputs are before no call of a tool, and are not read as one.
    let holds = (body.windows(point.len())).any(|part| part == point.as_bytes());
    if harness != CLAUDE_CODE || !holds {
        return None;
    }
    let called = serde_json::from_slice::<Called>(body).ok()?;
    let starts = called.hook_event_name == point && starts_workers(&called.tool_name);
    starts.then_some(called.tool_name)
}

/// The keys of an input that say which end it is and of which session. Every other key is passed
/// over and not read, so that half of a character in what was said, which no text of Rust holds,
/// does not hide the end.
#[derive(serde::Deserialize)]
struct Named {
    hook_event_name: String,
    #[serde(default)]
    session_id: Option<String>,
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

/// What the agent reads as the cause where no daemon answered about a call that starts workers.
const NO_ANSWER: &str = "the daemon gave no answer in time";

/// The same where the daemon refused the input itself.
const INPUT_REFUSED: &str =
    "the daemon refused what its hook handed in, as it would again for the same call";

/// The same where no launch of the home has the session.
const ANOTHER_SESSION: &str =
    "Hive does not know this session any more, since its id changed, as at a `/clear`";

/// Why the daemon said nothing of a call that starts workers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Silent {
    /// No answer came, or none of the rules.
    NoAnswer,
    /// It refused the input, which the same call would hand in again.
    InputRefused,
    /// No launch of its home has the session, so no call of it gets another answer.
    AnotherSession,
}

impl Silent {
    /// The cause, for the agent.
    const fn why(self) -> &'static str {
        match self {
            Self::NoAnswer => NO_ANSWER,
            Self::InputRefused => INPUT_REFUSED,
            Self::AnotherSession => ANOTHER_SESSION,
        }
    }

    /// The reason of a refusal in the name of the router. It asks for the same call again only where that may
    /// get another answer.
    fn refuses(self) -> String {
        match self {
            Self::NoAnswer => stopped(self.why()),
            Self::InputRefused => format!(
                "Hive could not ask which budgets and limits hold this work: {}. So it refused the call, and nothing was started. Do not make the same call again. Tell the person.",
                self.why()
            ),
            Self::AnotherSession => format!(
                "Hive could not ask which budgets and limits hold this work: {}. So it refused the call, and nothing was started. Do not make the same call again. Tell the person that another session is needed.",
                self.why()
            ),
        }
    }
}

/// A point that a rule closes while no daemon answers, or a call that the router closes then: the rule, and
/// what a refusal there needs.
struct Closed {
    adapter: ClaudeCode,
    point: Point,
    tested: Tested,
    rule: RuleName,
    /// Whether the harness was refused this end before, so that it is let go now.
    is_let_go: bool,
}

impl Closed {
    /// The point of `body`, an input of a harness of the version `version`, where that version is
    /// tested, the harness takes a refusal at the point, and a rule of the table of `home` closes it, or closes
    /// the call that starts workers.
    fn of(home: &Path, version: &HarnessVersion, body: &[u8]) -> Option<Self> {
        let adapter = ClaudeCode::observing();
        let (point, tested) = adapter.hooked(body, Some(version))?;
        let tested = tested?;
        let can = adapter.declaration().points.get(&point)?;
        if !can.and(point.most()).refuse {
            return None;
        }
        let closed = match called(CLAUDE_CODE, body) {
            Some(_) => fallback_of_workers(home, point),
            None => fallback(home, point),
        };
        match closed {
            Fallback::Open => None,
            Fallback::Closed(rule) => Some(Self {
                adapter,
                point,
                tested,
                rule,
                is_let_go: matches!(point, Point::AgentSaysDone | Point::WorkerStopped)
                    && refused_before(body),
            }),
        }
    }

    /// What the harness reads: the refusal of the rule, in its form, or nothing where the end is let
    /// go. That of the router says by `silent` why the daemon was not asked, and that of each other rule says so where
    /// no launch has the session: its own words speak of an answer that did not come in time, and an agent would try
    /// again.
    fn reply(&self, silent: Silent) -> Vec<u8> {
        if self.is_let_go {
            return Vec::new();
        }
        let can = self.adapter.declaration().points[&self.point];
        let mut answer = Fallback::Closed(self.rule.clone()).answer(self.point, can);
        if let Go::Refused { by, reason } = &mut answer.go {
            if by.as_str() == NAME {
                *reason = silent.refuses();
            } else if silent == Silent::AnotherSession {
                *reason = format!(
                    "Hive could not ask the rule {by}: {}. It fails closed, so what passes is refused. Tell the person that another session is needed.",
                    silent.why()
                );
            }
        }
        self.adapter.reply(self.point, &answer, Some(&self.tested))
    }
}

/// A call that starts workers, of which the router was not asked, and which it does not close.
struct Unheld {
    adapter: ClaudeCode,
    point: Point,
    tested: Tested,
    /// Whether the call runs a script of workers.
    script: bool,
}

impl Unheld {
    /// The call of `body`, an input of a harness of the version `version`, where that version is tested, the
    /// call starts workers, and the table of `home` holds the rule of the router.
    fn of(home: &Path, version: &HarnessVersion, body: &[u8]) -> Option<Self> {
        let tool = called(CLAUDE_CODE, body)?;
        let adapter = ClaudeCode::observing();
        let (point, tested) = adapter.hooked(body, Some(version))?;
        let asks = table::read(home)?.holds_the_router();
        Some(Self {
            adapter,
            point,
            tested: tested.filter(|_| asks)?,
            script: tool == SCRIPT,
        })
    }

    /// What the harness reads: that the call goes on, with the words for the agent, which say by `silent` why.
    fn reply(&self, silent: Silent) -> Vec<u8> {
        let answer = Answer {
            context: vec![unheld(self.script, silent.why())],
            ..Answer::go_on()
        };
        self.adapter.reply(self.point, &answer, Some(&self.tested))
    }
}

/// A prompt or a result that a rule of the sanitizer searches, of which the daemon gave no answer (the module doc, A
/// session that Hive launched).
struct Searches {
    adapter: ClaudeCode,
    point: Point,
    tested: Tested,
    /// The rule that searches it.
    rule: RuleName,
}

impl Searches {
    /// The text of `body`, an input of a harness of the version `version`, where that version is tested and the
    /// table of `home` holds a rule that searches what passes at its point.
    fn of(home: &Path, version: &HarnessVersion, body: &[u8]) -> Option<Self> {
        let adapter = ClaudeCode::observing();
        let (point, tested) = adapter.hooked(body, Some(version))?;
        let tested = tested?;
        Some(Self {
            rule: searched(home, point)?,
            adapter,
            point,
            tested,
        })
    }

    /// What the harness reads: the hold of the prompt `body`, or its result with words in the place of each string,
    /// which say `why` nobody searched it. `None` where there is no text in it.
    fn reply(&self, body: &[u8], why: Unsearched) -> Option<Vec<u8>> {
        let answer = unsearched(body, why)?;
        Some(self.adapter.reply(self.point, &answer, Some(&self.tested)))
    }
}

/// What the harness reads of `body`, an input of a harness of the version `version` that is handed to nobody: what the
/// rules of the table of `home` do where no daemon answers, or `None` where it goes on. One that is `too_long` would
/// be refused each time.
fn alone(home: &Path, version: &HarnessVersion, body: &[u8], too_long: bool) -> Option<Vec<u8>> {
    let (silent, why) = if too_long {
        (Silent::InputRefused, Unsearched::Long)
    } else {
        (Silent::NoAnswer, Unsearched::Nobody)
    };
    if let Some(closed) = Closed::of(home, version, body) {
        return Some(closed.reply(silent));
    }
    let searched = || Searches::of(home, version, body)?.reply(body, why);
    searched().or_else(|| Some(Unheld::of(home, version, body)?.reply(silent)))
}

/// Whether `body`, the input of an end, says that the harness goes on since a hook refused an end
/// before.
fn refused_before(body: &[u8]) -> bool {
    #[derive(serde::Deserialize)]
    struct End {
        #[serde(default)]
        stop_hook_active: bool,
    }
    serde_json::from_slice::<End>(body).is_ok_and(|end| end.stop_hook_active)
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

/// Runs the shim with the words `words`: the input of the hook in, the answer of the daemon out, or the shim's own
/// where the words say that it answers by itself ([`settings`]). It always succeeds.
pub fn run(
    harness: &str,
    words: &[&str],
    home: &Path,
    input: &mut dyn Read,
    output: &mut dyn Write,
) -> ExitCode {
    if words.contains(&KEEPS_WORD) {
        settings::keep(input, output);
        return ExitCode::SUCCESS;
    }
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
        let (home, harness, why) = (home.to_owned(), harness.to_owned(), *why);
        let _ = done_within(around.counts_for(), move || count(&home, &harness, why));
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
    let Ok(input) = serde_json::from_slice::<Named>(body) else {
        return;
    };
    if input.hook_event_name == "SessionEnd"
        && let Some(session) = input.session_id
    {
        statusline::forget(home, &session);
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
    let mut within = input.take(HOOK_MOST as u64 + 1);
    if within.read_to_end(body).is_err() {
        return Delivered::Dropped(Dropped::Unread);
    }
    let cut = body.len() > HOOK_MOST;
    if let Some(launched) = &around.launched
        && launched::hands_over(launched, home, around.harness, body, cut)
    {
        return Delivered::StoodDown;
    }
    let stated = around.stated.as_ref();
    let mut answers_alone = |body: &[u8], too_long| {
        if let Some(reply) = stated.and_then(|version| alone(home, version, body, too_long)) {
            let _ = output.write_all(&reply);
            let _ = output.flush();
        }
    };
    if cut {
        // Without its rest no point is known of it, and a result could not keep its shape.
        within.set_limit((WHOLE_MOST - HOOK_MOST) as u64);
        if stated.is_some() && within.read_to_end(body).is_ok() {
            answers_alone(body, true);
        }
        body.truncate(HOOK_MOST);
        return Delivered::Dropped(Dropped::TooLarge);
    }
    let Some(stamp) = around.stamp else {
        answers_alone(body, false);
        return Delivered::Dropped(Dropped::NoSeed);
    };
    let mut headers = vec![(STAMP, stamp.text())];
    if let Some(process) = around.harness {
        headers.push((HARNESS_PROCESS, process.to_string()));
    }
    let (wait, closed_wait) = around.waits_for(harness, body, &SystemClock);
    let searched_wait = around.searched_for(harness, &SystemClock);
    let most = stated.map_or(wait, |version| {
        comes_to_wait(version, body, (wait, searched_wait, closed_wait))
    });
    if let Some(version) = stated {
        headers.push((HARNESS_VERSION, version.as_str().to_owned()));
        headers.push((WAITS, most.as_millis().to_string()));
    }
    let body: Arc<[u8]> = body.as_slice().into();
    let began = SystemClock.now();
    let spent = || {
        SystemClock
            .now()
            .since(began)
            .unwrap_or(hive_core::time::Duration::ZERO)
    };
    let asked = posted(home, &format!("{HOOKS}{harness}"), &headers, &body, most);
    let mut came = answer_of(&asked, wait);
    let (mut closed, mut searches) = (None, None);
    if !matches!(&came, Ok(answered) if answered.status == 200)
        && let Some(version) = stated
    {
        closed = Closed::of(home, version, &body);
        searches = Searches::of(home, version, &body);
        let wait = waits_on(
            wait,
            searches.as_ref().map(|_| searched_wait),
            closed.as_ref().map(|_| closed_wait),
        );
        // The answer may still be on its way: the shim waits on for it (the module doc).
        if came
            .as_ref()
            .is_err_and(|error| error.kind() == io::ErrorKind::TimedOut)
        {
            let spent = Duration::from_millis(spent().as_millis());
            came = answer_of(&asked, wait.saturating_sub(spent));
        }
    }
    if let Ok(answered) = &came
        && answered.status == 200
    {
        let _ = output.write_all(&answered.body);
        let _ = output.flush();
        return Delivered::Answered;
    }
    let mut note = Note {
        stated: stated.map(|version| version.as_str().to_owned()),
        waited: stated.map(|_| spent()),
        ..Note::default()
    };
    let silent = match &came {
        Ok(answered) if matches!(answered.status, 400 | 404 | 405 | 413) => Silent::InputRefused,
        Ok(answered) if is_of_no_launch(answered) => Silent::AnotherSession,
        _ => Silent::NoAnswer,
    };
    let keeps = |note: Note| {
        let (home, harness, bound) = (home.to_owned(), harness.to_owned(), around.bound);
        let waited = Duration::from_millis(spent().as_millis());
        let within = around.keeps_for((&harness, &body), waited, &SystemClock);
        let body = Arc::clone(&body);
        let kept = done_within(within, move || {
            spool::keep_noted(&home, &harness, &stamp, &note, &body, &bound)
        });
        match kept {
            Some(Ok(spool::Kept::File(file))) => Delivered::Spooled(file),
            Some(Ok(spool::Kept::Full(_))) => Delivered::Dropped(Dropped::SpoolFull),
            Some(Err(_)) | None => Delivered::Dropped(Dropped::Unkept),
        }
    };
    if let Some(closed) = closed {
        let _ = output.write_all(&closed.reply(silent));
        let _ = output.flush();
        let rule = Some(closed.rule.as_str().to_owned());
        if closed.is_let_go {
            note.let_go = rule;
        } else {
            note.closed = rule;
        }
    } else if let Some((found, reply)) = searches.and_then(|found| {
        let why = match &came {
            Ok(answered) if is_of_no_launch(answered) => Unsearched::Unknown,
            Ok(_) => Unsearched::Nobody,
            Err(_) if starting::word(home).is_some() => Unsearched::Starts,
            Err(_) => Unsearched::Silent,
        };
        found.reply(&body, why).map(|reply| (found, reply))
    }) {
        if found.point == Point::PromptSubmitted && nobody_serves(home, &asked) {
            let kept = keeps(note);
            if !matches!(kept, Delivered::Spooled(_)) {
                let _ = output.write_all(&reply);
                let _ = output.flush();
            }
            return kept;
        }
        let _ = output.write_all(&reply);
        let _ = output.flush();
        note.closed = Some(found.rule.as_str().to_owned());
    } else if let Some(unheld) = stated.and_then(|version| Unheld::of(home, version, &body)) {
        let _ = output.write_all(&unheld.reply(silent));
        let _ = output.flush();
    }
    if silent == Silent::InputRefused {
        return Delivered::Dropped(Dropped::Refused);
    }
    keeps(note)
}

/// The most that the shim of a launch can come to wait for the answer to `body`, an input of a harness of the version
/// `version`: `wait`, or a longer one of `searched` and `closed` where the sanitizer could search what passes at its
/// point or a rule could close it ([`waits_on`]). Whether one does stands in the table of the home, which is read only
/// where no answer came. The daemon goes by this number, so one that belongs to another point would have it write down
/// as given an answer that nobody waits for.
fn comes_to_wait(
    version: &HarnessVersion,
    body: &[u8],
    (wait, searched, closed): (Duration, Duration, Duration),
) -> Duration {
    let adapter = ClaudeCode::observing();
    let Some((point, Some(_))) = adapter.hooked(body, Some(version)) else {
        return wait;
    };
    let can = adapter.declaration().points.get(&point);
    let closes = can.is_some_and(|can| can.and(point.most()).refuse);
    let searches = matches!(point, Point::PromptSubmitted | Point::ToolResultBack);
    let longer = [(searches, searched), (closes, closed)];
    let longer = longer.into_iter().filter(|(comes, _)| *comes);
    longer.map(|(_, wait)| wait).fold(wait, Duration::max)
}

/// How long in all the shim waits for an answer that did not come within `wait`: `searched` where a rule searches
/// the text, `closed` where a rule closes the point, and the longer of the two where both do. The daemon reckons
/// with the longer one (`daemon/ruled.rs`, `shim_waits`), and would write down as given an answer that comes
/// after the shorter.
fn waits_on(wait: Duration, searched: Option<Duration>, closed: Option<Duration>) -> Duration {
    searched.max(closed).unwrap_or(wait)
}

/// What `does` gives, where it ends within the wait `within`, or without a bound where that is `None`. It runs on a
/// thread of its own, which ends with the process.
fn done_within<T: Send + 'static>(
    within: Option<Duration>,
    does: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let Some(within) = within else {
        return Some(does());
    };
    if within.is_zero() {
        return None;
    }
    let (says, said) = mpsc::channel();
    let apart = thread::Builder::new().name("keeps".to_owned());
    apart.spawn(move || says.send(does())).ok()?;
    said.recv_timeout(within).ok()
}

/// Whether the daemon says by `answered` that no launch of its home has the session of the hook
/// (`daemon/ruled.rs`, A session that no launch has).
fn is_of_no_launch(answered: &Answered) -> bool {
    let problem = serde_json::from_slice::<Problem>(&answered.body);
    answered.status == 503 && problem.is_ok_and(|problem| problem.error == ErrorCode::NotFound)
}

/// Whether no daemon of `home` is there that could take the request `posted`. Nothing took its connection, and the
/// process that the last daemon named as its own is gone: one that runs and comes to no connection, as where too many
/// wait at its port, is there. The kind of the error does not tell the two apart, since Windows refuses no connection
/// to a port at which nobody listens before the wait for it is over.
fn nobody_serves(home: &Path, posted: &io::Result<Posted>) -> bool {
    let connected = |posted: &Posted| posted.connected.load(Ordering::Acquire);
    if posted.as_ref().is_ok_and(connected) {
        return false;
    }
    // Another process that has its number now was made after the daemon wrote it down.
    let runs = |kept: Kept| created(kept.process).is_some_and(|made| made <= kept.started_at);
    !read_kept(home).ok().flatten().is_some_and(runs)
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
    answer_of(&posted(home, target, more, body, wait), wait)
}

/// A request on its way.
struct Posted {
    /// Where its answer comes.
    came: mpsc::Receiver<io::Result<Answered>>,
    /// Whether something took its connection.
    connected: Arc<AtomicBool>,
}

/// The answer of the request `posted`, or an error where none came within `wait`: a request that
/// is still on its way can be asked again for its answer.
fn answer_of(posted: &io::Result<Posted>, wait: Duration) -> io::Result<Answered> {
    let came = match posted {
        Ok(posted) => &posted.came,
        Err(error) => return Err(io::Error::new(error.kind(), error.to_string())),
    };
    came.recv_timeout(wait).unwrap_or_else(|why| {
        Err(io::Error::new(
            match why {
                mpsc::RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
                mpsc::RecvTimeoutError::Disconnected => io::ErrorKind::BrokenPipe,
            },
            "the daemon did not answer within the wait",
        ))
    })
}

/// Posts `body` as [`post`] does, and gives where its answer comes, within `wait` at most.
fn posted(
    home: &Path,
    target: &str,
    more: &[(&str, String)],
    body: &Arc<[u8]>,
    wait: Duration,
) -> io::Result<Posted> {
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
    let connected = Arc::new(AtomicBool::new(false));
    let connects = Arc::clone(&connected);
    thread::Builder::new()
        .name("hook".to_owned())
        .spawn(move || {
            let _ = said.send(asked(&file, &nonce, (&head, &body), &connects, wait));
        })?;
    Ok(Posted { came, connected })
}

/// Asks one request of this head and body on a connection of its own, says in `connected` that it was taken, and
/// takes its answer where it carries the proof of the nonce.
fn asked(
    file: &ApiFile,
    nonce: &Nonce,
    (head, body): (&str, &[u8]),
    connected: &AtomicBool,
    wait: Duration,
) -> io::Result<Answered> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, file.port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_MOST)?;
    connected.store(true, Ordering::Release);
    stream.set_read_timeout(Some(wait))?;
    stream.set_write_timeout(Some(wait))?;
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    let mut answer = Vec::new();
    stream.take(ANSWER_MOST).read_to_end(&mut answer)?;
    if answer.is_empty() {
        // As a daemon does that ends before it answered.
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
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
