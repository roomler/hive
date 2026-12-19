//! The watch of the harnesses: a session whose harness is gone, and that never reported its end,
//! ends `lost`.
//!
//! A hook may name the process of the harness that ran it, by the header [`HARNESS_PROCESS`]: its
//! id on the node, in decimal digits. No shim of this tree sends it, and a hook that names no
//! process leaves the watch as it is. The job of a hook that names one, on the thread of the
//! writer of the store (`hub.rs`), watches that process for each session that the events of the
//! hook name ([`Watched::watch`]), as the system names it then: by its id and the time at which the
//! system made it (`sources::Process`), so that a later process that the system gives the same id
//! is not taken for the harness.
//!
//! # The order of the hooks
//!
//! The hooks of a harness reach the daemon in any order, and a hook of an earlier process of the
//! harness may come after the hook of a new process that took the session up again. A hook that
//! comes before the hook that named what the watch holds of a session changes nothing of it
//! (`Watched::follows`). What the system says of the two processes orders them first: a hook of a
//! process that the system says runs takes the session from a process that it does not say runs,
//! and a hook of a process that it does not say runs changes nothing of a session held under one
//! that runs, whatever their stamps say. So a session that a new process of the harness took up
//! again after the earlier one ended stays watched in the new process while it runs, whatever the
//! order in which the hooks of the two come and whatever their stamps say, as where the clock of
//! the node was set back between them, where the system answered of the new process at its hook.
//! Where the question of the new process failed there, the watch holds the session under it as
//! unanswered (below), and a late hook of the earlier process, fired before the hook of the new
//! one and taken after it, changes nothing as well. Where the system refused that question, the
//! hook of the new process takes the session out of the watch (below), and such a late hook then
//! holds it as gone, as it holds the first hook of a harness that ended, so the ticks end it
//! `lost`: the watch reads a refusal as gone, as the tick does (The tick).
//!
//! The stamps order two hooks only where the system does not: two hooks that name one id, which the
//! system cannot tell apart, but where the question of the hook that the watch follows failed
//! (below), and the hooks of two processes that both run, or neither of which runs. Beside the
//! process of a session, the watch keeps the time at which the hook that named it was fired: the
//! time of its stamp (`stamp.rs`), or the time at which the daemon took a hook with none. In those
//! cases a hook changes what the watch holds only where it was fired at or after that time. The
//! wall clock orders those cases alone, and it can be set back
//! (`hive_core::clock::Clock`): there a clock set back between two hooks by more than the time
//! between them, or a hook with no stamp, which is taken as fired when the daemon took it, can be
//! taken in another order than the one in which the harness fired them. A hook names its process by
//! its id alone, so where the system gave that id to another process before the job of the hook,
//! the watch may take that process for the harness.
//!
//! A hook that comes after the one before it changes the watch as the system names its process.
//! Where the system says that the process is gone, the session is held as gone, whether the watch
//! held it before, as at a hook that reached the daemon after its harness ended, or not, as at the
//! first hook of a harness that ended before its job. Where the system refuses the question, or the
//! question fails (`sources::Seen`), a session that the watch holds under the same process stays
//! under it, which the next tick asks of again. Where the system refuses the question, a session
//! that the watch holds under another process, which the system does not say runs, is watched no
//! more, since the process that it watched is no longer its harness, and one that it does not hold
//! is not watched. Where the question fails, the watch holds such a session, and one that it does
//! not hold, under the process of the hook as unanswered, with the time of the hook: no tick finds
//! it gone, and the system does not say that it runs, so a hook of another process that the system
//! says runs takes it, and one of another process that it does not say runs, fired before that
//! time, changes nothing of it. A hook of the same process that the system answers of, that it
//! runs or is gone, takes it whatever their stamps say, since the system said nothing of that
//! process at the hook that the watch follows. A session whose every hook after the last that the
//! system answered of failed its question is so watched no more: it ends `lost` at no tick, until a
//! hook that the system answers of moves it.
//!
//! # The tick
//!
//! On the tick of the ends (`listen.rs`) the hub looks at what it watches
//! ([`Hub::lose_gone`](super::hub::Hub::lose_gone), [`Watched::look`]) and hands what it found to a
//! job of the writer of the store, which runs after the jobs of the hooks that came before it, and
//! changes the watch under the lock that those jobs change it under. So the job sees what each
//! hook before it did, though the projections of the hub may not hold it yet:
//!
//! - A session whose end the tree holds, or whose start it does not hold, is watched no more: the
//!   projections of the hub name it, and the job lets go of it where the tree as the writer sees it
//!   says the same.
//! - A session whose harness the system says is gone (held as gone, no process of its id runs, or
//!   one that ended, or a later process under its id, or the system refuses its id) at this tick,
//!   and said so at the tick before in the same process, ends with the end `lost` that the ingest
//!   writes (`Ingest::lost`), at the time of the daemon's clock, in its run and under its agent,
//!   where the job still finds it held under that process or held as gone. A hook whose job ran
//!   between the look and the job of the tick, and moved the session to a process that runs, keeps
//!   it from the end ([`Watched::still`]).
//!
//! The first tick that finds the harness of a session gone ends nothing: it marks the session, and
//! a hook that moves the session to another process takes the mark away. So a hook of a new process
//! of the harness that was fired before that tick, and whose job runs after the job of that tick,
//! has a whole tick to move the session to its process. One whose job runs after the job of the
//! next tick finds the session ended `lost` at the time of that tick, after its own, and the end
//! stands until the next act of the new process takes it back. A session whose harness went, held
//! under its process or as gone, is shown as running at most two ticks after it went, and longer
//! only in three cases. A tick whose question of the system fails does not find the harness gone,
//! and the two ticks that end the session are the next two that find it gone. A tick whose job the
//! keeper does not take or keep ends nothing (below). And a hook that moves a session that a tick
//! found gone to another process that is gone as well, as the late first hook of another process
//! of the harness that ended too, fired after the hook that named the process that the watch
//! holds, takes the mark away as well, and the two ticks after that hook end the session: where it
//! comes after the first tick that found the session gone, the session ends at the third.
//!
//! The next tick lets go of a session that ended so, as of any session that ended, and a tick whose
//! job the keeper did not take or keep leaves the session marked, so the next tick that finds it
//! gone ends it. The system answered of the harness of each session that the watch holds under a
//! process, so a refusal of the question of its id says that the harness ended and the system gave
//! its id to a process of another user: the harness is gone. A question of the system that failed
//! at a tick, as a read of `/proc` with too many files open, is no answer: the session stays under
//! its process, and the next tick asks again. One that failed at a hook holds the session as The
//! order of the hooks says, and no tick asks of a session held as unanswered. An end that the
//! harness reported stands over the end `lost` whenever it comes, and a later act of the session
//! takes it back, as the tree reads every end that Hive presumed.
//!
//! The watch lives in the memory of the daemon. A restart forgets it, and the next hook of each
//! session that still runs names its process again. A hook taken from the spool names no process:
//! its harness ran while no daemon did, and a session whose harness ended before the daemon came
//! back stays as it was last seen.

use core::fmt;
use std::collections::BTreeMap;
use std::sync::Arc;

use hive_core::id::SessionId;
use hive_core::time::Timestamp;

use super::sources::{self, Process, Seen};

/// The header that names the process of the harness that ran a hook: its id on the node, in
/// decimal digits without a sign or a leading zero.
pub const HARNESS_PROCESS: &str = "Hive-Harness-Process";

/// A header [`HARNESS_PROCESS`] that does not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BadProcess(pub String);

impl fmt::Display for BadProcess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the header {HARNESS_PROCESS} does not read: {}", self.0)
    }
}

impl std::error::Error for BadProcess {}

/// The id of the process of the harness that the headers of a request name, `None` where they name
/// none. A header given twice, or one that is no id of a process as the module doc writes it,
/// does not read.
pub fn harness_process(headers: &[(&str, &str)]) -> Result<Option<u32>, BadProcess> {
    let mut given = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(HARNESS_PROCESS))
        .map(|(_, value)| *value);
    let text = match (given.next(), given.next()) {
        (None, _) => return Ok(None),
        (Some(_), Some(_)) => return Err(BadProcess("it is given twice".to_owned())),
        (Some(text), None) => text,
    };
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits || text.starts_with('0') {
        return Err(BadProcess(
            "it is no id of a process in decimal digits".to_owned(),
        ));
    }
    text.parse()
        .map(Some)
        .map_err(|_| BadProcess("it is no id that a process has".to_owned()))
}

/// What the system says of the processes that the hub watches.
pub trait Processes: Send + Sync {
    /// What the system says of the process of the id `id` (`sources::seen`).
    fn process(&self, id: u32) -> Seen;
}

/// The system's own processes.
#[derive(Clone, Copy, Debug, Default)]
pub struct OfTheSystem;

impl Processes for OfTheSystem {
    fn process(&self, id: u32) -> Seen {
        sources::seen(id)
    }
}

/// The harness of a session, as the watch holds it (the module doc).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// The process of the harness, as the system named it when a hook named it.
    Under(Process),
    /// The process of this id, which a hook named, and which the system said was gone.
    Gone(u32),
    /// The process of this id, which a hook named, and whose question failed: unanswered. No tick
    /// finds it gone, and the watch keeps it for the time of that hook, before which a hook of a
    /// process that the system does not say runs changes nothing (the module doc, The order of the
    /// hooks).
    Unanswered(u32),
}

impl Held {
    /// The id of the process that a hook named.
    fn id(self) -> u32 {
        match self {
            Self::Under(process) => process.id,
            Self::Gone(id) | Self::Unanswered(id) => id,
        }
    }

    /// Whether `next` holds the harness in the process that this holds it in: the same process,
    /// or the process of this held as gone. A process under an id held as gone is a later one, and
    /// a hold as unanswered is in the same process as none.
    fn same_process(self, next: Self) -> bool {
        match (self, next) {
            (Self::Under(was), Self::Under(now)) => was == now,
            (Self::Under(was), Self::Gone(id)) => was.id == id,
            (Self::Gone(was), Self::Gone(id)) => was == id,
            (Self::Gone(_), Self::Under(_))
            | (Self::Unanswered(_), _)
            | (_, Self::Unanswered(_)) => false,
        }
    }
}

/// What the watch holds of a session (the module doc).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Hold {
    /// Its harness.
    held: Held,
    /// When the hook that named the harness was fired: the time of its stamp, or the time at
    /// which the daemon took a hook with none.
    fired: Timestamp,
    /// Whether the last tick found the harness gone, in the process in which it holds it.
    found_gone: bool,
}

/// What the tick found in the watch ([`Watched::look`]).
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Looked {
    /// The sessions that the projections of the hub say the watch is done with.
    pub done: Vec<SessionId>,
    /// The sessions whose harness this tick and the tick before found gone, each as the watch held
    /// it.
    pub gone: Vec<(SessionId, Held)>,
}

impl Looked {
    /// Whether it found nothing.
    pub fn is_empty(&self) -> bool {
        self.done.is_empty() && self.gone.is_empty()
    }
}

/// The sessions that the hub watches, each with the harness that it holds for it.
pub struct Watched {
    processes: Arc<dyn Processes>,
    sessions: BTreeMap<SessionId, Hold>,
}

impl Default for Watched {
    fn default() -> Self {
        Self::new(Arc::new(OfTheSystem))
    }
}

impl Watched {
    /// A watch of nothing yet, which asks `processes` what runs.
    pub fn new(processes: Arc<dyn Processes>) -> Self {
        Self {
            processes,
            sessions: BTreeMap::new(),
        }
    }

    /// Watches the process `id` for each of `sessions`, as a hook fired at `fired` named it, and as
    /// the system names it now: under the process where it runs, and as gone where the system says
    /// that it is gone. Where the system refuses the question or it fails, a session that the watch
    /// holds under that id stays under it. Otherwise, where the system refuses, a session that the
    /// watch holds under another id is watched no more and one that it does not hold is not
    /// watched, and where the question fails, the session is held under `id` as unanswered. A hook
    /// that comes before the hook that named what the watch holds of a session changes nothing of
    /// it (`Watched::follows`).
    pub fn watch(&mut self, sessions: &[SessionId], id: u32, fired: Timestamp) {
        let seen = self.processes.process(id);
        for session in sessions {
            let was = self.sessions.get(session).copied();
            if was.is_some_and(|was| !self.follows(was, id, seen, fired)) {
                // An earlier act of the harness than the one that the watch follows.
                continue;
            }
            let held = match (seen, was) {
                (Seen::Runs(process), _) => Held::Under(process),
                (Seen::Gone, _) => Held::Gone(id),
                (Seen::Refused | Seen::Unanswered, Some(was)) if was.held.id() == id => was.held,
                (Seen::Unanswered, _) => Held::Unanswered(id),
                (Seen::Refused, Some(_)) => {
                    self.sessions.remove(session);
                    continue;
                }
                (Seen::Refused, None) => continue,
            };
            let found_gone = was.is_some_and(|was| was.found_gone && was.held.same_process(held));
            self.sessions.insert(
                *session,
                Hold {
                    held,
                    fired,
                    found_gone,
                },
            );
        }
    }

    /// Whether a hook fired at `fired`, which names the process `id` that the system says `seen`
    /// of, comes after the hook that named what the watch holds of a session, `was` (the module
    /// doc, The order of the hooks). What the system says of the two processes orders them first,
    /// and their stamps only where it does not. An answer of the id of a session held as
    /// unanswered follows whatever their stamps say.
    fn follows(&self, was: Hold, id: u32, seen: Seen, fired: Timestamp) -> bool {
        let later = fired >= was.fired;
        if was.held.id() == id {
            // Two hooks that name one id, which the system cannot tell apart; but where it said
            // nothing of the id at the hook that the watch follows, what it says now comes first.
            let answered = matches!(seen, Seen::Runs(_) | Seen::Gone);
            return later || (matches!(was.held, Held::Unanswered(_)) && answered);
        }
        match (matches!(seen, Seen::Runs(_)), self.runs(was.held)) {
            // A process that runs takes the session from one that does not.
            (true, false) => true,
            // A process that does not run displaces none that runs.
            (false, true) => false,
            // Both run at once, or neither runs.
            (true, true) | (false, false) => later,
        }
    }

    /// Whether the system says that the process in which `held` holds the harness runs: that
    /// process itself, and not a later one under its id.
    fn runs(&self, held: Held) -> bool {
        match held {
            Held::Under(process) => self.processes.process(process.id) == Seen::Runs(process),
            Held::Gone(_) | Held::Unanswered(_) => false,
        }
    }

    /// What the tick finds: the sessions that `done` says the watch is done with, as one that
    /// ended, and of the others those whose harness the system says is gone at this tick and said
    /// so at the tick before, in the same process: held as gone, or whose process does not run, or
    /// a later one under its id, or whose question the system refuses, which it answered when the
    /// watch took the harness. It marks the harness of each session as found gone or not, for the
    /// next tick: a session whose question failed is not found gone, and the next tick asks again,
    /// and one held as unanswered is never found gone. It lets go of nothing: the job of the tick
    /// does (the module doc).
    pub fn look(&mut self, done: impl Fn(SessionId) -> bool) -> Looked {
        let mut looked = Looked::default();
        for (session, hold) in &mut self.sessions {
            if done(*session) {
                looked.done.push(*session);
                continue;
            }
            let gone = match hold.held {
                Held::Gone(_) => true,
                Held::Unanswered(_) => false,
                Held::Under(process) => match self.processes.process(process.id) {
                    Seen::Runs(running) => running != process,
                    Seen::Gone | Seen::Refused => true,
                    Seen::Unanswered => false,
                },
            };
            if gone && hold.found_gone {
                looked.gone.push((*session, hold.held));
            }
            hold.found_gone = gone;
        }
        looked
    }

    /// Whether it still holds `session` as gone, or under the process of `held`, as the tick found
    /// it gone: a hook that moved the session to another process since keeps it from the end `lost`
    /// (the module doc).
    pub fn still(&self, session: SessionId, held: Held) -> bool {
        match self.sessions.get(&session).map(|hold| hold.held) {
            Some(Held::Gone(_)) => true,
            Some(now) => now == held,
            None => false,
        }
    }

    /// Lets go of `session`.
    pub fn let_go(&mut self, session: SessionId) {
        self.sessions.remove(&session);
    }

    /// The harness of each session that it watches, in the order of the sessions: what a climb of
    /// `holder.rs` looks for, to tell whether a connection is a session's.
    pub fn harnesses(&self) -> Vec<(SessionId, Held)> {
        self.sessions
            .iter()
            .map(|(session, hold)| (*session, hold.held))
            .collect()
    }

    /// How many sessions it watches.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// Whether it watches no session.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use hive_api::contract::error::ErrorCode;
    use hive_core::clock::{Entropy, NoEntropy};
    use hive_core::id::RANDOM_BYTES;

    use super::super::hub::testing::{Hubbed, PORT, code, hub_with};
    use super::super::hub::{Given, Hub, Request, Served, Waiting};
    use super::*;

    /// Processes of a test, which run as the test says. An id that the test names nowhere names
    /// no process.
    #[derive(Default)]
    struct Told(Mutex<BTreeMap<u32, Seen>>);

    impl Told {
        /// Says `seen` of the process `id`.
        fn says(&self, id: u32, seen: Seen) {
            self.0
                .lock()
                .expect("the processes of the test")
                .insert(id, seen);
        }

        /// The process `id` runs, made at `made`.
        fn runs(&self, id: u32, made: u64) {
            self.says(id, Seen::Runs(Process { id, made }));
        }

        /// The process `id` runs no more.
        fn ended(&self, id: u32) {
            self.says(id, Seen::Gone);
        }

        /// The question of the process `id` fails.
        fn fails(&self, id: u32) {
            self.says(id, Seen::Unanswered);
        }

        /// The system refuses the question of the process `id`.
        fn refuses(&self, id: u32) {
            self.says(id, Seen::Refused);
        }
    }

    impl Processes for Told {
        fn process(&self, id: u32) -> Seen {
            self.0
                .lock()
                .expect("the processes of the test")
                .get(&id)
                .copied()
                .unwrap_or(Seen::Gone)
        }
    }

    /// The randomness of the daemon of a test, which fails while `fails` is set, as the system's
    /// may.
    struct Failing {
        drawn: Arc<dyn Entropy>,
        fails: Arc<AtomicBool>,
    }

    impl Entropy for Failing {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            if self.fails.load(Ordering::SeqCst) {
                return Err(NoEntropy);
            }
            self.drawn.draw()
        }
    }

    /// A hub of a test that asks `told` what runs, with the adapter of the tests that reads a
    /// `PreToolUse` of a session (`hub/closer.rs`), and whose randomness fails while `fails` is set.
    fn hub_failing(told: &Arc<Told>, fails: &Arc<AtomicBool>) -> Hubbed {
        let told: Arc<dyn Processes> = Arc::clone(told) as _;
        let fails = Arc::clone(fails);
        hub_with(3, move |mut parts, token| {
            parts.adapters = vec![Arc::new(crate::daemon::hub::closer::Closer::new())];
            parts.entropy = Arc::new(Failing {
                drawn: parts.entropy,
                fails,
            });
            let mut hub = Hub::with(
                parts,
                Given {
                    token: Some(token),
                    ..Given::default()
                },
            );
            hub.watch_with(told);
            hub
        })
    }

    /// A hub of a test that asks `told` what runs, as [`hub_failing`] makes it, whose randomness
    /// never fails.
    fn hub(told: &Arc<Told>) -> Hubbed {
        hub_failing(told, &Arc::new(AtomicBool::new(false)))
    }

    /// The input of a hook of Claude Code at `point` of the session `session`.
    fn hook(point: &str, session: &str) -> String {
        let more = match point {
            "SessionStart" => r#","cwd":"/work/shop","source":"startup""#,
            "SessionEnd" => r#","cwd":"/work/shop","reason":"prompt_input_exit""#,
            "PreToolUse" => r#","prompt_id":"p1","tool_name":"Read","tool_use_id":"t1""#,
            _ => "",
        };
        format!(r#"{{"hook_event_name":"{point}","session_id":"{session}"{more}}}"#)
    }

    /// Posts a hook that names the process `id`, and gives its status.
    fn post(hubbed: &mut Hubbed, input: &str, id: Option<&str>) -> u16 {
        let token = hubbed.token.clone();
        let named: Vec<(&str, &str)> = id.map(|id| (HARNESS_PROCESS, id)).into_iter().collect();
        let answer = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &named,
            input.as_bytes(),
        );
        answer.status
    }

    /// The time on the clock of the daemon of a test (`hub::testing`).
    const NOW: i64 = 1_893_484_800_000;

    /// The stamp of a hook that the harness fired `before` milliseconds before the time on the
    /// clock of the daemon, with a seed of the byte `seed`.
    fn fired(before: i64, seed: u8) -> String {
        format!("{}.{}", NOW - before, format!("{seed:02x}").repeat(16))
    }

    /// Posts a hook that names the process `id` and that the harness fired `before` milliseconds
    /// before the time on the clock of the daemon, and gives its status.
    fn post_fired(hubbed: &mut Hubbed, input: &str, id: &str, before: i64) -> u16 {
        let seed = u8::try_from(before % 251).expect("a byte");
        post_stamped(hubbed, input, id, &fired(before, seed))
    }

    /// Posts a hook that names the process `id`, with the stamp `stamp`, and gives its status.
    fn post_stamped(hubbed: &mut Hubbed, input: &str, id: &str, stamp: &str) -> u16 {
        let token = hubbed.token.clone();
        let answer = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &[(HARNESS_PROCESS, id), (crate::daemon::stamp::STAMP, stamp)],
            input.as_bytes(),
        );
        answer.status
    }

    /// The ends of sessions in the log, by their causes.
    fn ends(hubbed: &Hubbed) -> Vec<String> {
        hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .filter(|event| event["kind"] == "session.ended")
            .map(|event| {
                event["data"]["cause"]["kind"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned()
            })
            .collect()
    }

    /// The tick of the ends: looks at what the hub watches, and waits for the job of what it found,
    /// where it found anything.
    fn tick(hubbed: &mut Hubbed) {
        if let Some(waiting) = hubbed.hub.lose_gone() {
            hubbed.hub.lost(waiting.kept_now());
        }
    }

    /// The ticks of the ends, `n` of them.
    fn ticks(hubbed: &mut Hubbed, n: usize) {
        for _ in 0..n {
            tick(hubbed);
        }
    }

    /// The sessions of `watched` whose harness the system says is gone at two looks in a row, as
    /// the second finds them.
    fn gone(watched: &mut Watched) -> Vec<SessionId> {
        watched.look(|_| false);
        watched
            .look(|_| false)
            .gone
            .into_iter()
            .map(|(session, _)| session)
            .collect()
    }

    /// The first tick that finds the harness of a session gone ends nothing, and the second ends
    /// the session `lost`, once.
    #[test]
    fn a_session_whose_harness_is_gone_ends_lost_once() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a harness that runs ends nothing"
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the first tick that finds the harness gone ends nothing"
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the second tick that finds the harness gone ends its session"
        );
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "a session ends lost once");
        assert!(hubbed.hub.watched().is_empty(), "and is watched no more");
    }

    /// A question of the system that fails is no answer that the harness is gone: the session
    /// stays, a tick whose question fails does not find the harness gone, and the second tick in a
    /// row that finds it gone ends it `lost`.
    #[test]
    fn a_question_of_the_system_that_failed_ends_no_session() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.fails(41);
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a failed question of the system ends nothing"
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "and the session stays watched"
        );
        told.ended(41);
        tick(&mut hubbed);
        told.fails(41);
        tick(&mut hubbed);
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a tick whose question failed between two that find the harness gone ends nothing"
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the second tick in a row that finds it gone ends it"
        );
    }

    /// A harness whose id the system answered of at a hook, and refuses later, is gone: its id
    /// names a process of another user now. A hook whose process the system refuses is not
    /// watched, and a later hook of a watched session whose process the system refuses leaves the
    /// session as the watch held it.
    #[test]
    fn a_harness_whose_id_the_system_then_refuses_is_gone() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.refuses(42);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "two"), Some("42")),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the session of a process that the system refuses to say anything of is not watched"
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a harness that runs ends nothing"
        );
        told.refuses(41);
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "a hook whose process the system refuses leaves the session watched"
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the ticks after the system refuses the question of the harness end its session"
        );
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "a session ends lost once");
        assert!(hubbed.hub.watched().is_empty());
    }

    /// At a hook, a question of the system that fails leaves the watch of the session on the
    /// process that the hook names, and holds a session that the hook moves to another process,
    /// where the system does not say that the process that it watched runs either (the question of
    /// it fails here as well), as unanswered: that process is no longer its harness, and no tick
    /// finds the new one gone.
    #[test]
    fn a_hook_whose_question_failed_keeps_the_watch_of_its_own_process_alone() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        for session in ["one", "two"] {
            assert_eq!(
                post(&mut hubbed, &hook("SessionStart", session), Some("41")),
                200
            );
        }
        told.fails(41);
        told.fails(42);
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "two"), Some("42")),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            2,
            "the session of the same process stays watched, and the moved one is held unanswered"
        );
        told.ended(41);
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "only the session of the same process"
        );
    }

    #[test]
    fn a_session_that_reported_its_end_is_watched_no_more() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("SessionEnd", "one"), Some("41")),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["closed"],
            "a session that ended is not lost"
        );
        assert!(hubbed.hub.watched().is_empty());
    }

    #[test]
    fn a_later_process_that_the_system_gave_the_same_id_is_not_the_harness() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.runs(41, 2);
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the harness is gone, whatever runs under its id now"
        );
    }

    #[test]
    fn a_hook_that_names_no_process_is_not_watched() {
        let told = Arc::new(Told::default());
        let mut hubbed = hub(&told);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "one"), None), 200);
        assert!(hubbed.hub.watched().is_empty());
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "nothing is lost that was never watched"
        );
    }

    /// The first hook of a harness that ended before the hook was taken holds its session as gone,
    /// and the second tick that finds it so ends it `lost`.
    #[test]
    fn a_first_hook_whose_harness_ended_before_it_was_taken_ends_its_session_lost() {
        let told = Arc::new(Told::default());
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(hubbed.hub.watched().len(), 1, "the session is held as gone");
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"]);
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "a session ends lost once");
        assert!(hubbed.hub.watched().is_empty());
    }

    /// A hook that the harness ran and that reaches the daemon after the harness ended takes its
    /// session out of no watch: the session is held as gone, in the process that the tick before
    /// found gone, and the next tick ends it `lost`.
    #[test]
    fn a_hook_that_comes_after_its_harness_ended_keeps_its_session_watched() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the late hook keeps the session watched"
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the tick after the one that first found the harness gone ends its session"
        );
    }

    #[test]
    fn a_session_taken_up_by_a_new_process_is_watched_in_it() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("42")),
            200
        );
        told.ended(41);
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the first process is no longer the harness of the session"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"]);
    }

    /// Holds the thread of `keeper` busy with a job until the sender that it gives is dropped: the
    /// jobs handed over meanwhile wait in its queue, in their order.
    fn hold(keeper: &crate::daemon::keep::InMemory) -> std::sync::mpsc::Sender<()> {
        use crate::daemon::keep::Keeper as _;

        let wait = std::time::Duration::from_secs(30);
        let (began, beginning) = std::sync::mpsc::channel::<()>();
        let (release, released) = std::sync::mpsc::channel::<()>();
        keeper
            .try_run(
                move |_| {
                    let _ = began.send(());
                    let _ = released.recv_timeout(wait);
                    Ok(())
                },
                |_: Result<(), hive_store::contract::StoreError>| {},
            )
            .expect("the keeper takes the job that holds it");
        beginning
            .recv_timeout(wait)
            .expect("the keeper runs the job that holds it");
        release
    }

    /// Hands the store of the hub of `hubbed` to a keeper on a thread of its own, as the daemon
    /// does, and gives the keeper and its thread.
    fn kept(
        hubbed: &mut Hubbed,
    ) -> (
        crate::daemon::keep::InMemory,
        crate::daemon::keep::InMemoryRunning,
    ) {
        hubbed
            .hub
            .hand_over(|store| {
                let (keeper, running) = crate::daemon::keep::InMemory::start(
                    store,
                    crate::daemon::keep::QUEUE_OF_JOBS,
                )?;
                Ok((keeper.clone(), (keeper, running)))
            })
            .expect("the keeper starts")
    }

    /// Serves a hook that names the process `id`, with the stamp `stamp` where it has one, and
    /// gives the wait for its job on the keeper.
    fn handed(hubbed: &mut Hubbed, input: &str, id: &str, stamp: Option<&str>) -> Waiting {
        let host = format!("127.0.0.1:{PORT}");
        let token = hubbed.token.clone();
        let mut headers = vec![
            ("Host", host.as_str()),
            ("Authorization", token.as_str()),
            (HARNESS_PROCESS, id),
        ];
        headers.extend(stamp.map(|stamp| (crate::daemon::stamp::STAMP, stamp)));
        match hubbed.hub.serve(&Request {
            method: "POST",
            path: "/hooks/claude-code",
            query: "",
            headers: &headers,
            body: input.as_bytes(),
        }) {
            Served::Waits(waiting) => waiting,
            other => panic!("the hook goes to the keeper: {other:?}"),
        }
    }

    /// A session whose harness ended, and that a new process of the harness takes up, ends no
    /// `lost` where the second tick that finds the harness gone looked before the job of the hook
    /// of the new process ran, and its job runs after it: the job of the hook moves the watch to
    /// the new process, and the job of the tick, which finds the session in it, writes nothing,
    /// though the hub answers the hook after both.
    #[test]
    fn a_tick_ends_no_session_that_a_hook_before_its_job_moved_to_a_process_that_runs() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        let (keeper, running) = kept(&mut hubbed);
        told.ended(41);
        tick(&mut hubbed);
        let release = hold(&keeper);
        let resumed = handed(&mut hubbed, &hook("PreToolUse", "one"), "42", None);
        let lost = hubbed
            .hub
            .lose_gone()
            .expect("the second tick finds the harness of the session gone");
        drop(release);
        hubbed.hub.lost(lost.kept_now());
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the job of the tick finds the session in the new process"
        );
        let answer = hubbed.hub.answer_kept(resumed.kept_now());
        assert_eq!(answer.status, 200);
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
        running.stop().expect("the keeper stops");
    }

    /// A hook of a new process of the harness that was fired before the first tick that finds the
    /// earlier process gone, and whose job runs after the job of that tick, moves the session to
    /// the new process before the next tick: the first tick ends nothing, and the next finds the
    /// session in the new process.
    #[test]
    fn a_resume_fired_before_a_tick_and_taken_after_its_job_keeps_its_session_from_the_end() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        let (keeper, running) = kept(&mut hubbed);
        told.ended(41);
        let release = hold(&keeper);
        let first = hubbed.hub.lose_gone();
        let stamp = fired(1_000, 0xbb);
        let resumed = handed(
            &mut hubbed,
            &hook("PreToolUse", "one"),
            "42",
            Some(stamp.as_str()),
        );
        drop(release);
        if let Some(first) = first {
            hubbed.hub.lost(first.kept_now());
        }
        let answer = hubbed.hub.answer_kept(resumed.kept_now());
        assert_eq!(answer.status, 200);
        tick(&mut hubbed);
        let held = hubbed.hub.watched().len();
        assert_eq!(
            (ends(&hubbed), held),
            (Vec::<String>::new(), 1),
            "the first tick ended nothing, and the next finds the session in the new process"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
        running.stop().expect("the keeper stops");
    }

    /// A tick lets go of a session that the projections of the hub hold no start of only where the
    /// tree of the writer holds none either: a session whose start the job of its hook took, and
    /// that the projections do not hold yet when the tick looks, stays watched.
    #[test]
    fn a_tick_lets_go_of_no_session_whose_start_the_writer_holds_though_the_projections_do_not() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        let (_keeper, running) = kept(&mut hubbed);
        let started = handed(&mut hubbed, &hook("SessionStart", "one"), "41", None).kept_now();
        let looked = hubbed
            .hub
            .lose_gone()
            .expect("the projections hold no start of the session that the watch holds");
        hubbed.hub.lost(looked.kept_now());
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the tree of the writer holds the start of the session"
        );
        let answer = hubbed.hub.answer_kept(started);
        assert_eq!(answer.status, 200);
        told.ended(41);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the session is watched to its end");
        running.stop().expect("the keeper stops");
    }

    /// A hook of an earlier process of the harness that was fired before the hook of the process
    /// that took the session up again, and that reaches the daemon after it, changes nothing,
    /// though the system says that its process is gone: the session stays watched in the new
    /// process, and ends `lost` once that is gone.
    #[test]
    fn a_late_hook_of_an_earlier_process_after_a_resume_changes_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "and ends lost once it is gone");
    }

    /// A hook of an earlier process of the harness that was fired before the hook of the process
    /// that took the session up again, that reaches the daemon after it, and whose question the
    /// system refuses, takes the session out of no watch: it ends `lost` once the new process is
    /// gone.
    #[test]
    fn a_late_hook_of_an_earlier_process_that_the_system_refuses_keeps_the_watch() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        told.refuses(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the session stays watched in the new process"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
        tick(&mut hubbed);
        assert!(hubbed.hub.watched().is_empty(), "and is watched no more");
    }

    /// A hook of a new process of the harness that runs takes the session from an earlier process
    /// that ended, whatever their stamps say: here the clock of the node was set back between the
    /// last hook of the earlier process and the first of the new one, so that the stamps of the new
    /// process read before that of the earlier one. The session ends nothing while the new process
    /// runs, and ends `lost` once it is gone.
    #[test]
    fn a_new_process_that_runs_takes_the_session_from_one_that_ended_though_the_clock_went_back() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 2);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 1_000),
            200
        );
        told.ended(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 9_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 8_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
    }

    /// A late hook without a stamp of an earlier process of the harness that ended, which counts as
    /// fired when the daemon took it, and so after the stamp of the hook of the process that took
    /// the session up again, changes nothing of a session held under a process that runs.
    #[test]
    fn a_late_hook_without_a_stamp_of_a_process_that_ended_moves_no_session_from_one_that_runs() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 2);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
    }

    /// A late hook of an earlier process of the harness that ended, whose stamp reads the
    /// millisecond of the stamp of the hook of the process that took the session up again, with
    /// another seed, as only a clock set back makes it, changes nothing of a session held under a
    /// process that runs.
    #[test]
    fn a_late_hook_of_a_process_that_ended_stamped_at_the_time_of_the_resume_changes_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 2);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        let (resumed, late) = (fired(1_000, 0x11), fired(1_000, 0x22));
        assert_eq!(
            post_stamped(&mut hubbed, &hook("PreToolUse", "one"), "42", &resumed),
            200
        );
        assert_eq!(
            post_stamped(&mut hubbed, &hook("PreToolUse", "one"), "41", &late),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
    }

    /// A hook that moves a session that a tick found gone to another process that runs takes the
    /// mark of that tick away. Where that process ends in turn, the next tick finds the session
    /// gone for the first time and ends nothing, so that a third process of the harness, whose
    /// hook was fired before that tick and is taken after its job, still has a whole tick to take
    /// the session up.
    #[test]
    fn a_hook_that_moves_a_session_found_gone_to_a_process_that_runs_takes_the_mark_away() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 2);
        told.runs(43, 3);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 4_000),
            200
        );
        told.ended(42);
        tick(&mut hubbed);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "43", 3_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the tick after the move found the second process gone for the first time"
        );
        told.ended(43);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the third process is the harness");
    }

    /// The late first hook of another process of the harness that ended as well, fired after the
    /// hook that named the process that the watch holds, and taken after a tick found the session
    /// gone, moves the session to that process, held as gone, and takes the mark away: the two
    /// ticks after it end the session, the third after its harness went (the module doc, The
    /// tick).
    #[test]
    fn a_late_hook_of_another_process_that_ended_too_ends_the_session_at_the_third_tick() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "43", 1_000),
            200
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the first tick after the hook finds the session gone in its process for the first time"
        );
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "the second ends it");
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "once");
    }

    /// A late hook of an earlier process of the harness that ended, fired before the resume of a
    /// new process whose question failed and taken after it, ends nothing: the resume holds the
    /// session under the new process as unanswered, with the time of the resume, before which the
    /// late hook was fired. Once the system answers of the new process at its next hook, the
    /// session is watched in it, and ends `lost` once it is gone.
    #[test]
    fn a_late_hook_after_a_resume_whose_question_failed_ends_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        told.fails(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        ticks(&mut hubbed, 3);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.runs(42, 2);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 0),
            200
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "and ends lost once it is gone");
    }

    /// As `a_late_hook_after_a_resume_whose_question_failed_ends_nothing`, where the resume whose
    /// question failed is the first hook of the session that the watch takes: the late hook of the
    /// earlier process, fired before it, is no first hook of the session, and ends nothing.
    #[test]
    fn a_late_hook_after_a_first_hook_whose_question_failed_ends_nothing() {
        let told = Arc::new(Told::default());
        let mut hubbed = hub(&told);
        told.fails(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "42", 1_000),
            200
        );
        told.ended(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        ticks(&mut hubbed, 3);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
    }

    /// An earlier hook of a process whose later hook's question failed, taken after it, whose
    /// question the system answers, takes the session whatever their stamps say: here the system
    /// says that the process is gone, and the session ends `lost`.
    #[test]
    fn an_answer_of_a_process_held_unanswered_takes_the_session_whatever_its_stamp() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        told.fails(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        told.ended(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 2_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is gone");
    }

    /// The question of a new process of the harness that the system answers of fails at its later
    /// hook alone, which is taken before its earlier one: a late hook of the process that ended,
    /// fired before both and taken between them, ends nothing, the earlier hook of the new process,
    /// whose question the system answers, takes the session up in the new process whatever their
    /// stamps say, and the session ends `lost` once that process is gone.
    #[test]
    fn a_question_that_fails_at_a_later_hook_of_a_new_process_alone_ends_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        told.fails(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        ticks(&mut hubbed, 3);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the late hook of the process that ended ends nothing"
        );
        told.runs(42, 2);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 2_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session is watched in the new process while it runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "and ends lost once it is gone");
    }

    /// A tick whose job is not kept ends nothing, and the session stays watched as the tick found
    /// it: the next tick ends it `lost`, once.
    #[test]
    fn a_tick_whose_job_was_not_kept_ends_the_session_at_the_next_tick_once() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let fails = Arc::new(AtomicBool::new(false));
        let mut hubbed = hub_failing(&told, &fails);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        fails.store(true, Ordering::SeqCst);
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a job that was not kept wrote nothing"
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "and the session stays watched"
        );
        fails.store(false, Ordering::SeqCst);
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "the next tick ends it");
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "once");
        assert!(hubbed.hub.watched().is_empty());
    }

    #[test]
    fn a_hook_whose_process_does_not_read_is_refused_and_writes_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        for bad in ["", "0", "041", "-41", "+41", "4 1", "x", "4294967296"] {
            let token = hubbed.token.clone();
            let answer = hubbed.ask(
                "POST",
                "/hooks/claude-code",
                &token,
                &[(HARNESS_PROCESS, bad)],
                hook("SessionStart", "one").as_bytes(),
            );
            assert_eq!(
                (answer.status, code(&answer)),
                (400, Some(ErrorCode::BadParameter)),
                "{bad:?}"
            );
        }
        let token = hubbed.token.clone();
        let twice = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &[(HARNESS_PROCESS, "41"), ("hive-harness-process", "41")],
            hook("SessionStart", "one").as_bytes(),
        );
        assert_eq!(twice.status, 400, "a process named twice");
        assert_eq!(hubbed.texts(), Vec::<String>::new());
        assert_eq!(
            harness_process(&[(HARNESS_PROCESS, "4294967295")]),
            Ok(Some(u32::MAX))
        );
    }

    /// The end `lost` is written at the time of the daemon's clock at the tick that ends the
    /// session, by no actor, from the source `hive`.
    #[test]
    fn the_end_lost_is_hives_at_the_time_of_the_tick() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.ended(41);
        ticks(&mut hubbed, 2);
        let lost = hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .find(|event| event["kind"] == "session.ended")
            .expect("the end of the session");
        assert_eq!(lost["source"], "hive", "{lost}");
        assert!(
            lost.get("actor").is_none_or(serde_json::Value::is_null),
            "{lost}"
        );
    }

    /// The watch on the system's own processes: a child of the test that runs is not gone, and
    /// one that ended is.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn the_system_says_that_a_child_that_ended_is_gone() {
        use hive_core::clock::{SeededEntropy, SimulatedClock, draw};

        let at = Timestamp::from_unix_millis(0).expect("a time");
        let clock = SimulatedClock::new(at);
        let session = draw(&clock, &SeededEntropy::new(5))
            .expect("seeded entropy draws")
            .id(SessionId::new);
        let mut child = std::process::Command::new("sort")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the system's sort starts");
        let mut watched = Watched::new(Arc::new(OfTheSystem));
        watched.watch(&[session], child.id(), at);
        assert_eq!(gone(&mut watched), Vec::new(), "a child that runs");
        assert_eq!(watched.len(), 1, "the child is watched");
        drop(child.stdin.take());
        child.wait().expect("the child ends");
        assert_eq!(gone(&mut watched), [session], "a child that ended");
        assert_eq!(
            watched.look(|_| true),
            Looked {
                done: vec![session],
                gone: Vec::new(),
            },
            "a session done with is not asked of"
        );
        watched.let_go(session);
        assert!(watched.is_empty());
    }

    /// Lets no one ask Windows about the process of `child`, as a process of another user does:
    /// its process gets a list of access that grants nothing. The handle of the child that the test
    /// holds keeps its access.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that set the access of a process, which the standard library does not give"
    )]
    fn let_no_one_ask(child: &std::process::Child) {
        use std::os::windows::io::AsRawHandle as _;

        use windows_sys::Win32::Security::Authorization::{SE_KERNEL_OBJECT, SetSecurityInfo};
        use windows_sys::Win32::Security::{
            ACL, ACL_REVISION, DACL_SECURITY_INFORMATION, InitializeAcl,
        };

        let mut empty = ACL::default();
        let size = u32::try_from(size_of::<ACL>()).expect("the size of a list of access");
        // SAFETY: the list is a place of its own of that size.
        let made = unsafe { InitializeAcl(&raw mut empty, size, ACL_REVISION) };
        assert_ne!(made, 0, "Windows makes an empty list of access");
        // SAFETY: the handle of the child is open, and the list is made.
        let set = unsafe {
            SetSecurityInfo(
                child.as_raw_handle(),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw const empty,
                std::ptr::null(),
            )
        };
        assert_eq!(set, 0, "Windows sets the access of the child");
    }

    /// The thread of a test asks Windows under a copy of the token of the test without the
    /// privilege to debug, until it is dropped, and then under the token of the test again: a test
    /// that holds that privilege, as one that runs elevated on a hosted runner may, would be let
    /// into any process, whatever its list of access says.
    #[cfg(windows)]
    struct WithoutDebugging;

    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that copy the token of the test, take a privilege from the copy and ask under it, which the standard library does not give"
    )]
    impl WithoutDebugging {
        fn ask() -> Self {
            use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

            use windows_sys::Win32::Foundation::{
                ERROR_NOT_ALL_ASSIGNED, ERROR_SUCCESS, GetLastError, LUID,
            };
            use windows_sys::Win32::Security::{
                AdjustTokenPrivileges, DuplicateTokenEx, LUID_AND_ATTRIBUTES,
                LookupPrivilegeValueW, SE_DEBUG_NAME, SE_PRIVILEGE_REMOVED, SecurityImpersonation,
                TOKEN_ADJUST_PRIVILEGES, TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_PRIVILEGES,
                TOKEN_QUERY, TokenImpersonation,
            };
            use windows_sys::Win32::System::Threading::{
                GetCurrentProcess, OpenProcessToken, SetThreadToken,
            };

            let mut own = std::ptr::null_mut();
            // SAFETY: the handle of this process needs no closing, and the token is a place of its
            // own.
            let opened = unsafe {
                OpenProcessToken(
                    GetCurrentProcess(),
                    TOKEN_DUPLICATE | TOKEN_QUERY,
                    &raw mut own,
                )
            };
            assert_ne!(opened, 0, "Windows opens the token of the test");
            // SAFETY: the handle is open and nothing else owns it, so it is closed once.
            let own = unsafe { OwnedHandle::from_raw_handle(own) };
            let mut copy = std::ptr::null_mut();
            // SAFETY: the token is open, no attributes are given, and the copy is a place of its
            // own.
            let copied = unsafe {
                DuplicateTokenEx(
                    own.as_raw_handle(),
                    TOKEN_ADJUST_PRIVILEGES | TOKEN_IMPERSONATE | TOKEN_QUERY,
                    std::ptr::null(),
                    SecurityImpersonation,
                    TokenImpersonation,
                    &raw mut copy,
                )
            };
            assert_ne!(copied, 0, "Windows copies the token of the test");
            // SAFETY: the handle is open and nothing else owns it, so it is closed once.
            let copy = unsafe { OwnedHandle::from_raw_handle(copy) };
            let mut debugging = LUID {
                LowPart: 0,
                HighPart: 0,
            };
            // SAFETY: the name is a string of Windows that ends in zero, and the id is a place of
            // its own.
            let named = unsafe {
                LookupPrivilegeValueW(std::ptr::null(), SE_DEBUG_NAME, &raw mut debugging)
            };
            assert_ne!(named, 0, "Windows names the privilege to debug");
            let taken = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: debugging,
                    Attributes: SE_PRIVILEGE_REMOVED,
                }],
            };
            // SAFETY: the copy is open for its privileges, the list is a place of its own, and no
            // list of what stood before is asked for.
            let adjusted = unsafe {
                AdjustTokenPrivileges(
                    copy.as_raw_handle(),
                    0,
                    &raw const taken,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            // SAFETY: the call reads the last error of this thread.
            let error = unsafe { GetLastError() };
            assert!(
                adjusted != 0 && (error == ERROR_SUCCESS || error == ERROR_NOT_ALL_ASSIGNED),
                "Windows takes the privilege to debug from the copy, or the copy has none: {error}"
            );
            // SAFETY: the copy is open for impersonation, and the thread is this one.
            let set = unsafe { SetThreadToken(std::ptr::null(), copy.as_raw_handle()) };
            assert_ne!(set, 0, "the thread of the test asks under the copy");
            Self
        }
    }

    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the call of Windows that ends the impersonation of a thread, which the standard library does not give"
    )]
    impl Drop for WithoutDebugging {
        fn drop(&mut self) {
            // SAFETY: the call takes nothing, and ends the impersonation of this thread alone.
            let reverted = unsafe { windows_sys::Win32::Security::RevertToSelf() };
            debug_assert_ne!(reverted, 0, "the thread of the test asks as itself again");
        }
    }

    /// The watch on the system's own processes, on Windows, where a test can make the system refuse
    /// the question of a process: a child of the test that lets no one ask about it is refused, as
    /// a process of another user is, and the watch, which took it while the system answered, counts
    /// it gone. The test asks under a copy of its token without the privilege to debug
    /// ([`WithoutDebugging`]), so the system refuses it the child wherever it runs.
    #[cfg(windows)]
    #[test]
    fn the_system_refuses_a_child_that_lets_no_one_ask_and_the_watch_counts_it_gone() {
        use hive_core::clock::{SeededEntropy, SimulatedClock, draw};

        let at = Timestamp::from_unix_millis(0).expect("a time");
        let clock = SimulatedClock::new(at);
        let session = draw(&clock, &SeededEntropy::new(5))
            .expect("seeded entropy draws")
            .id(SessionId::new);
        let mut child = std::process::Command::new("sort")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the system's sort starts");
        let mut watched = Watched::new(Arc::new(OfTheSystem));
        {
            let _asking = WithoutDebugging::ask();
            watched.watch(&[session], child.id(), at);
            assert_eq!(gone(&mut watched), Vec::new(), "a child that runs");
            let_no_one_ask(&child);
            assert_eq!(
                sources::seen(child.id()),
                Seen::Refused,
                "the system refuses the question of the child"
            );
            assert_eq!(
                gone(&mut watched),
                [session],
                "a harness whose question the system refuses"
            );
        }
        drop(child.stdin.take());
        child.wait().expect("the child ends");
    }
}
