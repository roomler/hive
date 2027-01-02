//! Whether a launched session rests, as the lines of its stream say it.
//!
//! No hook says it. A turn is not over at its `Stop`, since a hook of the person's may still run there and send the
//! agent on, and the count that the harness gives a hook is the one of the moment at which the hook began. The
//! stream says three things outright, and a session rests where all three hold ([`Rest::busy`]):
//!
//! | Line of `system` | What holds |
//! |---|---|
//! | `session_state_changed` | the last one says `idle` |
//! | `background_tasks_changed`, which names the whole set at each change | the last one names none, or none came |
//! | `hook_started` and `hook_response`, under one `hook_id` | every hook that started has its response |
//!
//! Claude Code 2.1.354 was seen to need each of them. While a hook at `Stop` runs for which the turn waits, no `idle`
//! comes. A command in the background goes on behind the `idle`, and wakes the agent at its end. So does a
//! hook for which the turn does not wait (`asyncRewake`), where it ends with the code 2, and it is in no set. A command,
//! a monitor and a worker in the background are in the set. Beside a worker there the end of a turn has no `idle`, so the
//! session works by its last word.
//!
//! **The end of one of them is no rest yet.** The word `running` came 3 to 5 ms after the line that the command or the
//! hook was over, and a session that is ended between the two never answers what woke it. No line says that nobody is
//! woken: a hook that is not to wake the agent ends with the same line and the same code. So nobody can say that the
//! session rests for [`WAKES_WITHIN`] from then on, and after it the other three count alone. It is so of an end in the
//! turn as well, since the harness may say just before the `idle` what wakes the agent just behind it. An end long before
//! that of the turn needs no more: the turn that it brings was seen right behind the `result`, with no `idle` between.
//!
//! | What ended | The session |
//! |---|---|
//! | a task: the set names fewer than before | is held for that while |
//! | a task that the harness calls `ambient`, and so none of the work of the session | is as well: nobody has seen one, nor whether its end wakes the agent |
//! | a hook with the code 2 | is held for that while |
//! | a hook with any other code, as one that failed or whose time was up | is not: with the codes 1 and 143 nothing followed in 14 s. One of the type `http` says the status of its answer there, as 200 |
//! | a hook without a code, which was never seen | is held for that while, but where it says that it ended well |
//!
//! The while is counted by the clock of Hive, from the moment at which it read the line. Where the clock was set back it
//! is counted anew. Where it was set on, or the machine slept meanwhile, it is over at once: no more than the few
//! milliseconds of the harness have to lie in it. Where a control was given no clock nobody counts, and what ended holds
//! the session for good.
//!
//! **The last state counts, wherever it stands.** The page of the harness says that a state can come more than once, and
//! that the `idle` of a turn can come before its `result`. So no line is taken for a change, and none for the end of a
//! turn.
//!
//! **A version that was not seen to say all three is no word of rest** ([`SAYS`]), and neither is a session that a build
//! of Hive started before it asked the harness for them: the first needs [`STATES`](super::env::STATES) in the
//! environment, the last the flag [`Arg::IncludeHookEvents`](super::args::Arg::IncludeHookEvents).
//!
//! **The order is that of the lines in the stream of one process.** But for that while no time is read, so a clock that
//! is set back changes nothing. After a start of the daemon the stream is read again from its first line, and nothing is
//! said before the reading came to the end that the stream had then.
//!
//! **What ends each of them**, as it was seen. An interrupt ends a hook that runs with the word `cancelled` and the code
//! 1, at a call, before a prompt and at the end of a turn, and an `idle` follows. A prompt that waits in the harness then
//! begins 2 ms later, or is `cancelled` where the interrupt asks for that. One that a hook of the person refuses is
//! `started` and `completed` and holds nothing, so that it was `started` is no proof that the model was given it. A hook
//! that asks for a permission runs on behind the `idle` where the host answered before it, and holds the session until
//! it is over.
//!
//! **What the stream does not say.** It is the word of one process: another one that went on with the same session
//! is not in it. A prompt or an alarm that waits for its time is in no line: the count at the end of the turn has it
//! ([`hive_core::event::turn::GoesOn`]), which a hook tells and which may still lie in the spool. Whether the set has a
//! teammate, a workflow or a session on a machine of the provider nobody has seen. Of a hook at `Notification`,
//! `SessionEnd`, `PreCompact` and `PostCompact` the harness never says that it began. Of one of the types `prompt` and
//! `agent` it says nothing at all, but the turn waits for it, and no `idle` comes before its end. What a hook for which
//! the turn does not wait answers as JSON waits for the next turn: a session that rests may hold such an answer, which
//! goes with its process. A hook or a prompt of which the harness says that it began and never that it is over holds the
//! session for as long as its process lives.

use core::fmt;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use hive_adapter::HarnessVersion;
use hive_core::id::ExternalId;
use hive_core::time::Timestamp;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

/// The versions of the harness that were seen to say all three.
pub const SAYS: [&str; 1] = ["2.1.354"];

/// The type of the line that stands in the place of one that the keeper of the stream could not search.
const WITHHELD: &str = "hive_withheld";

/// The points at which the harness tells of its hooks also where nobody asked for that.
const ALWAYS_TOLD: [&str; 2] = ["SessionStart", "Setup"];

/// The code with which a hook for which the turn does not wait wakes the agent.
const WAKES: i64 = 2;

/// For how long after the end of what may wake the agent nobody can say that its session rests, in milliseconds: the
/// harness said 3 to 5 ms after it that the session works.
pub const WAKES_WITHIN: u64 = 10_000;

/// What a session does, by the last `session_state_changed` of its stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    /// It works. So does one in a state that this build does not know.
    Works,
    /// It waits for the person.
    Asks,
}

/// When something ended that may wake the agent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ended {
    /// By the clock of Hive, as it read the line.
    At(Timestamp),
    /// Nobody has a clock.
    Sometime,
}

/// What the lines of one process said last.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Rest {
    state: Option<State>,
    /// How many tasks the last set named.
    background: usize,
    /// The hooks that run, by their ids, each with the point at which it does.
    hooks: BTreeMap<String, String>,
    /// What ended last of which the harness may tell the agent.
    woken: Option<Ended>,
    /// The prompts that Hive gave the session and that it has not taken up, and the ones that it has, by their ids.
    given: BTreeSet<String>,
    taken: BTreeSet<String>,
    /// Whether the stream told of a hook that it tells of where it was asked to, and not else.
    tells_hooks: bool,
    /// Whether a line came that nobody can read and that may have been one of the three.
    unread: bool,
}

/// Why nobody can say that a session rests. As a text it goes on from the name of the session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Busy {
    /// Hive reads no stream of it: it did not launch the process, or that is gone, or its stream was given up.
    Unheld,
    /// It was asked to stop, and nobody knows yet that it ended.
    Stopped,
    /// Its stream is not read yet to the end that it had as Hive took the session up.
    Behind,
    /// It runs this version of the harness, or one that it does not name, which was not seen to say it.
    Version(Option<HarnessVersion>),
    /// Its stream holds a line that nobody can read.
    Unread,
    /// Its stream does not say what it does, as where the harness was not asked to.
    Silent,
    /// A prompt of Hive's is on its way to it.
    Prompted,
    /// It works.
    Works,
    /// It waits for the person.
    Asks,
    /// A hook at this point runs.
    Hook(String),
    /// This many tasks run in its background.
    Background(usize),
    /// Something of it ended a moment ago that may wake the agent ([`WAKES_WITHIN`]).
    Woken,
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unheld => f.write_str("runs in no process of which Hive reads the output"),
            Self::Stopped => f.write_str("was asked to stop"),
            Self::Behind => {
                f.write_str("was taken up again, and its output is not read to the end yet")
            }
            Self::Version(Some(version)) => write!(
                f,
                "runs Claude Code {}, which this version of Hive has not seen to say whether anything goes on in it",
                version.as_str()
            ),
            Self::Version(None) => {
                f.write_str("has not said yet which version of Claude Code it runs")
            }
            Self::Unread => f.write_str("wrote something that Hive could not read"),
            Self::Silent => f.write_str(
                "does not say whether it works, as one that an earlier version of Hive started",
            ),
            Self::Prompted => f.write_str("was given a prompt that it has not taken up yet"),
            Self::Works => f.write_str("is at work"),
            Self::Asks => f.write_str("waits for your answer"),
            Self::Hook(point) => write!(f, "has a hook at {point} that still runs"),
            Self::Background(1) => f.write_str("has one task in its background"),
            Self::Background(tasks) => write!(f, "has {tasks} tasks in its background"),
            Self::Woken => f.write_str("may go on with something that ended in its background"),
        }
    }
}

/// The keys of a line that say any of the three, each read on its own.
#[derive(Deserialize)]
struct Told<'a> {
    #[serde(rename = "type")]
    kind: String,
    #[serde(borrow)]
    subtype: Option<&'a RawValue>,
    #[serde(borrow)]
    state: Option<&'a RawValue>,
    #[serde(borrow)]
    tasks: Option<&'a RawValue>,
    #[serde(borrow)]
    hook_id: Option<&'a RawValue>,
    #[serde(borrow)]
    hook_event: Option<&'a RawValue>,
    #[serde(borrow)]
    outcome: Option<&'a RawValue>,
    #[serde(borrow)]
    exit_code: Option<&'a RawValue>,
    #[serde(borrow)]
    command_uuid: Option<&'a RawValue>,
}

/// What of a line that tells of a hook is kept: which hook it is, by its id, where it runs and how it ended. Its name
/// can hold the words of a matcher or of a tool of the person's.
#[derive(Serialize)]
struct OfHook<'a> {
    r#type: &'a str,
    subtype: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    hook_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hook_event: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exit_code: Option<i64>,
}

/// The line without what a hook of the person's wrote, which the harness puts beside the word that it ended. Whoever
/// keeps the stream asks this first, so that the output of a hook gets into no file. Every other line is as it was.
pub fn without_output(line: &[u8]) -> Cow<'_, [u8]> {
    let of_hook = || {
        let whole = super::stream::whole(line);
        let told: Told<'_> = serde_json::from_slice(&whole).ok()?;
        let subtype: String = read(told.subtype)?;
        if told.kind != "system" || !subtype.starts_with("hook_") {
            return None;
        }
        let kept = OfHook {
            r#type: "system",
            subtype: &subtype,
            hook_id: read(told.hook_id),
            hook_event: read(told.hook_event),
            outcome: read(told.outcome),
            exit_code: read(told.exit_code),
        };
        serde_json::to_vec(&kept).ok()
    };
    of_hook().map_or(Cow::Borrowed(line), Cow::Owned)
}

/// The value as a `T`, or `None` where it has another form or is not there.
fn read<'a, T: Deserialize<'a>>(value: Option<&'a RawValue>) -> Option<T> {
    serde_json::from_str(value?.get()).ok()
}

impl Rest {
    /// Notes that Hive gives the session a prompt now, under this id where it has one. One that the session took up
    /// before, as where it is given again after a start of the daemon, is not on its way.
    pub fn gives(&mut self, prompt: Option<&ExternalId>) {
        match prompt.map(ExternalId::reported) {
            Some(prompt) if self.taken.contains(&*prompt) => {}
            Some(prompt) => {
                self.given.insert(prompt.into_owned());
            }
            // No line names it, so the session works until its state says another thing.
            None => self.state = Some(State::Works),
        }
    }

    /// Notes that the prompt `prompt` did not reach the session, or that Hive gives it no more.
    pub fn gave_not(&mut self, prompt: &ExternalId) {
        self.given.remove(&*prompt.reported());
    }

    /// Takes the next line of the stream. `now` reads the clock, or says that there is none, and is asked only where
    /// the line says that something ended which may wake the agent.
    pub fn take(&mut self, line: &[u8], now: impl FnOnce() -> Option<Timestamp>) {
        if line.trim_ascii().is_empty() {
            return;
        }
        match self.told(line) {
            None => self.unread = true,
            Some(false) => {}
            Some(true) => self.woken = Some(now().map_or(Ended::Sometime, Ended::At)),
        }
    }

    /// What the line says, or `None` where it may say one of the three and nobody can read which. True where something
    /// ended by it that may wake the agent.
    fn told(&mut self, line: &[u8]) -> Option<bool> {
        let whole = super::stream::whole(line);
        let told: Told<'_> = serde_json::from_slice(&whole).ok()?;
        match told.kind.as_str() {
            "system" => {}
            WITHHELD => return None,
            "command_lifecycle" => {
                self.goes(&told);
                return Some(false);
            }
            _ => return Some(false),
        }
        match read::<String>(told.subtype)?.as_str() {
            "session_state_changed" => {
                self.state = Some(match read::<String>(told.state)?.as_str() {
                    "idle" => State::Idle,
                    "requires_action" => State::Asks,
                    _ => State::Works,
                });
            }
            "background_tasks_changed" => {
                let set: Vec<IgnoredAny> = read(told.tasks)?;
                let before = std::mem::replace(&mut self.background, set.len());
                // Where one ends as another begins, that one holds the session, and its end counts.
                return Some(self.background < before);
            }
            "hook_started" => {
                let point: String = read(told.hook_event)?;
                self.tells_hooks |= !ALWAYS_TOLD.contains(&&*point);
                self.hooks.insert(read(told.hook_id)?, point);
            }
            // A response without an id leaves the hook that it is of among those that run.
            "hook_response" => {
                self.hooks.remove(&read::<String>(told.hook_id)?);
                let is_well = || read::<String>(told.outcome).as_deref() == Some("success");
                let code: Option<i64> = read(told.exit_code);
                return Some(code.map_or_else(|| !is_well(), |code| code == WAKES));
            }
            _ => {}
        }
        Some(false)
    }

    /// Notes how far the harness is with a prompt. It works from the moment at which it takes one up, whatever its state
    /// said last. One that waits in it is on its way, also where a stream is read again and nobody notes what was given.
    /// One that it is done with is not, whether it was taken up or not.
    fn goes(&mut self, told: &Told<'_>) {
        let prompt: Option<String> = read(told.command_uuid);
        let Some(prompt) = prompt.and_then(|prompt| ExternalId::from_reported(&prompt).ok()) else {
            return;
        };
        let prompt = prompt.reported();
        match read::<String>(told.state).as_deref() {
            Some("started") => {
                self.state = Some(State::Works);
                self.given.remove(&*prompt);
                self.taken.insert(prompt.into_owned());
            }
            Some("queued") if !self.taken.contains(&*prompt) => {
                self.given.insert(prompt.into_owned());
            }
            Some("completed" | "cancelled" | "discarded") => {
                self.given.remove(&*prompt);
            }
            _ => {}
        }
    }

    /// Why nobody can say that the session rests, by its lines alone, or `None` where they say that it does.
    /// `version` is the one of the harness that runs it, and `now` the time of the clock by which the lines were taken.
    pub fn busy(
        &mut self,
        version: Option<&HarnessVersion>,
        now: Option<Timestamp>,
    ) -> Option<Busy> {
        if version.is_none_or(|version| !SAYS.contains(&version.as_str())) {
            return Some(Busy::Version(version.cloned()));
        }
        if self.unread {
            return Some(Busy::Unread);
        }
        match self.state {
            Some(State::Works) => return Some(Busy::Works),
            Some(State::Asks) => return Some(Busy::Asks),
            _ if !self.given.is_empty() => return Some(Busy::Prompted),
            None => return Some(Busy::Silent),
            Some(State::Idle) => {}
        }
        if !self.tells_hooks {
            return Some(Busy::Silent);
        }
        if let Some(point) = self.hooks.values().next() {
            return Some(Busy::Hook(point.clone()));
        }
        if self.background > 0 {
            return Some(Busy::Background(self.background));
        }
        self.may_wake(now).then_some(Busy::Woken)
    }

    /// Whether what ended last may wake the agent still.
    fn may_wake(&mut self, now: Option<Timestamp>) -> bool {
        let (Some(ended), Some(now)) = (self.woken, now) else {
            return self.woken.is_some();
        };
        let Ended::At(ended) = ended else {
            return true;
        };
        let passed = now.since(ended);
        if passed.is_none() {
            // The clock was set back, and nobody knows how long ago it ended: the while begins anew.
            self.woken = Some(Ended::At(now));
        }
        passed.is_none_or(|passed| passed.as_millis() < WAKES_WITHIN)
    }
}

#[cfg(test)]
mod tests;
