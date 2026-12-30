//! The inputs that two hooks of one firing hand over, so that the second of them is not kept.
//!
//! A session can have two hooks of Hive's at one point: the one that setup wrote into the settings
//! of the profile, and one that a launch of Hive gave the session. The harness runs both at one
//! firing, with the same input. The hook of setup stands down where it is a command and knows that
//! the hook of the launch runs beside it (`cli/hook/launched.rs`). It cannot where it is of the type
//! `http`, since the harness posts it itself (`hook_key.rs`), nor where it does not know. The two
//! inputs then come under two stamps, so the record of the stamps (`taken.rs`) does not know the
//! second for the first, and an event that the adapter makes, such as the `task.created` of a
//! `PostToolUse`, has another id in each.
//!
//! So the hub knows an input that it took of late by the ids of the harness as well ([`Twins`]). An
//! input whose twin it took is observed for its answer alone and writes nothing, as one whose stamp
//! it took is: the harness gets the answer that it waits for, whichever of the two came first. The
//! rules answer one of the two. Where the first was asked of them, the second gets its answer, but
//! only where both say the same of the call: its tool, its input and its result, byte for byte
//! ([`Twin::same`]). An answer to one input says nothing of another under the same id. Where they
//! differ, and where the first was not asked, the rules are asked of the second, and their decision
//! alone is written (`hub.rs`, The rules). The record keeps a hash of what an input says under a key of the process, and not the
//! input. No input is left
//! aside for any other reason, and none waits for its twin. That Hive launched the session is none:
//! a session that the person takes up again by hand has no hook of the launch any more, and each of
//! its inputs is the only one. And that another daemon took the input is none: a user may have two
//! homes side by side, and the daemon of each keeps what comes to it.
//!
//! # A twin
//!
//! Two inputs are twins where all of this holds:
//!
//! - they are of one harness, one point and one session, and name one id that the harness gives
//!   what the point is of ([`Name`]): the `tool_use_id` at `PreToolUse` and `PostToolUse`, and the
//!   `agent_id` at `SubagentStart`;
//! - they came through two doors ([`Door`]), the key of the hooks and the token of `api.json`. Two
//!   that came through one door are twins only by a `tool_use_id`, which a call has to itself, while
//!   an agent that is taken up again starts again under its id;
//! - the harness fired them within [`WITHIN_MS`] of each other, by the times of their stamps.
//!
//! An input is the twin of one other and of no more: the second takes the first out of the record.
//! So where an agent starts twice within the bound, each start is kept once.
//!
//! # Where the session waits
//!
//! Where the folder of its session gives no answer an input waits (`hub/waiting.rs`), and so does its twin. The hub looks for
//! the twin of such an input twice: as it comes, for the answer that both get, and as it goes to the log, for what is
//! written ([`Twins::found_in_the_log`]). One that waits is known here since it came. What is told of the secrets in both lies
//! beside the one that came first, and goes to the log with it, also behind the other. One that found no room to wait is not
//! known here: nothing of it comes to the log, so what the other says counts by itself.
//!
//! # What stays twice
//!
//! An input of another point has no id of its own: `PermissionRequest` names no call, and a prompt
//! and the end of a turn name none either. Two of these are kept twice where the hook of setup does
//! not stand down. So are two between which the daemon started, since the record is in memory, two
//! that lie further apart than the bound, and an input that comes again after the group in which it
//! found its twin did not commit. An input kept twice is better than one lost.
//!
//! A prompt that is kept twice has two events for each secret in it (`crate::sanitizer::noticed`). Once this home knows
//! its session no more, as after a `/clear`, the two can differ: the hook of the launch holds the prompt back, while that
//! of setup says that it went on. The item that they raise is one.

use std::collections::VecDeque;
use std::hash::{BuildHasher as _, RandomState};
use std::sync::LazyLock;

use hive_claude::adapter::HARNESS;
use hive_claude::hooks::point::HookPoint;
use hive_claude::launch::rules::STOPS_AFTER;
use serde::Deserialize;
use serde_json::value::RawValue;

use super::stamp::Stamp;

#[cfg(test)]
mod tests;

/// The most milliseconds between the times of two twins: the most seconds that the harness gives a hook that is a
/// command, within which both have begun. That is what the hook of a launch has at a call.
pub const WITHIN_MS: u64 = STOPS_AFTER as u64 * 1_000;

/// The most inputs that the record holds. The oldest goes first: far more than the harnesses of a
/// node fire within [`WITHIN_MS`], and than a spool brings between two twins.
pub const MOST: usize = 1024;

/// How an input of a hook came to the daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Door {
    /// With the key of the hooks: the harness posted it itself.
    Key,
    /// With the token of `api.json`: a shim posted it, or kept it in the spool.
    Token,
}

/// The key of the hashes of what the inputs say of their calls, drawn once for the process.
static KEY: LazyLock<RandomState> = LazyLock::new(RandomState::new);

/// What the hub reads of an input to know its twin.
#[derive(Deserialize)]
struct Read<'a> {
    hook_event_name: String,
    session_id: String,
    tool_use_id: Option<String>,
    agent_id: Option<String>,
    #[serde(borrow)]
    tool_name: Option<&'a RawValue>,
    #[serde(borrow)]
    tool_input: Option<&'a RawValue>,
    #[serde(borrow)]
    tool_response: Option<&'a RawValue>,
}

/// What an input names by an id of its harness, and the hash of what it says of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Name {
    point: HookPoint,
    session: String,
    id: String,
    says: u64,
}

impl Name {
    /// What `body`, an input of a hook of `harness`, names. `None` where its point has no id of its
    /// own, and where it does not read.
    pub fn of(harness: &str, body: &[u8]) -> Option<Self> {
        if harness != HARNESS {
            return None;
        }
        let read: Read = serde_json::from_slice(body).ok()?;
        let point = HookPoint::named(&read.hook_event_name)?;
        let id = match point {
            HookPoint::PreToolUse | HookPoint::PostToolUse => read.tool_use_id,
            HookPoint::SubagentStart => read.agent_id,
            _ => None,
        };
        let says = [read.tool_name, read.tool_input, read.tool_response];
        Some(Self {
            point,
            session: read.session_id,
            id: id.filter(|id| !id.is_empty())?,
            says: KEY.hash_one(says.map(|said| said.map(RawValue::get))),
        })
    }

    /// Whether both name the same.
    fn names(&self, other: &Self) -> bool {
        (self.point, &self.session, &self.id) == (other.point, &other.session, &other.id)
    }

    /// Whether the harness gives the id to one firing of the point alone.
    fn is_of_one_firing(&self) -> bool {
        self.point != HookPoint::SubagentStart
    }
}

/// An input that the hub took, whose twin has not come. One that waits for the folder of its session looks for its own twice: as it
/// comes, for its answer, and as it goes to the log behind all that came before it (`waits.rs`).
#[derive(Clone, PartialEq, Eq, Debug)]
struct Took {
    name: Name,
    door: Door,
    stamp: Stamp,
    /// Whether it waits, so that the log does not hold it yet.
    waits: bool,
    /// Whether its twin came, and waits.
    is_found: bool,
}

/// The twin of an input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Twin {
    /// Its stamp.
    pub stamp: Stamp,
    /// Whether both inputs say the same of their call, so that the answer to one is one to both.
    pub same: bool,
}

impl Took {
    /// It, as the twin of an input that names `name`.
    fn twin_of(&self, name: &Name) -> Twin {
        Twin {
            stamp: self.stamp,
            same: self.name.says == name.says,
        }
    }
}

/// The inputs that the hub took of late and whose twins have not come (the module doc).
#[derive(Default, Debug)]
pub struct Twins(VecDeque<Took>, Option<Took>);

impl Twins {
    /// The twin that the hub took of the input that names `name`, came through `door`
    /// and has the stamp `stamp`, or `None` where it took none. The twin is then found, and is the
    /// twin of no other.
    pub fn found(&mut self, name: &Name, door: Door, stamp: &Stamp) -> Option<Twin> {
        let at = self.position((name, door, stamp), |took| !took.is_found)?;
        let took = if self.0[at].waits {
            self.0[at].is_found = true;
            self.0[at].clone()
        } else {
            self.0.remove(at)?
        };
        let twin = took.twin_of(name);
        self.1 = Some(took);
        Some(twin)
    }

    /// The same, for an input that waited and goes to the log now. What waits still came behind it.
    pub fn found_in_the_log(&mut self, name: &Name, door: Door, stamp: &Stamp) -> Option<Twin> {
        let at = self.position((name, door, stamp), |took| !took.waits)?;
        self.0.remove(at).map(|took| took.twin_of(name))
    }

    fn position(
        &self,
        (name, door, stamp): (&Name, Door, &Stamp),
        is_one: impl Fn(&Took) -> bool,
    ) -> Option<usize> {
        self.0.iter().position(|took| {
            is_one(took)
                && took.name.names(name)
                && (took.door != door || name.is_of_one_firing())
                && took.stamp != *stamp
                && apart(&took.stamp, stamp) <= WITHIN_MS
        })
    }

    /// The input for which the twin of the stamp `stamp` was found last waits. A twin in the log stands here for it until it goes
    /// there too.
    pub fn back(&mut self, stamp: &Stamp) {
        if let Some(took) = self.1.take_if(|took| took.stamp == *stamp && !took.waits) {
            self.holds(Took {
                is_found: true,
                ..took
            });
        }
    }

    /// The log holds the input that names `name`, came through `door` and has the stamp `stamp`.
    pub fn take(&mut self, name: Name, door: Door, stamp: Stamp) {
        // One that waited is known here since it came.
        let is_it = |took: &Took| took.waits && took.stamp == stamp;
        let waited = self.0.iter().position(is_it);
        let waited = waited.and_then(|at| self.0.remove(at));
        self.holds(Took {
            name,
            door,
            stamp,
            waits: false,
            is_found: waited.is_some_and(|took| took.is_found),
        });
    }

    /// The hub keeps that input until the folder of its session answers.
    pub fn waits(&mut self, name: Name, door: Door, stamp: Stamp) {
        self.holds(Took {
            name,
            door,
            stamp,
            waits: true,
            is_found: false,
        });
    }

    fn holds(&mut self, took: Took) {
        if self.0.len() >= MOST {
            self.0.pop_front();
        }
        self.0.push_back(took);
    }

    /// The input of the stamp `stamp` was not kept, so it is no twin of any other.
    pub fn not_kept(&mut self, stamp: &Stamp) {
        self.0.retain(|took| took.stamp != *stamp);
    }
}

/// The milliseconds between the times of two stamps.
fn apart(one: &Stamp, other: &Stamp) -> u64 {
    let since = |later: &Stamp, earlier: &Stamp| later.at.since(earlier.at);
    since(one, other)
        .or_else(|| since(other, one))
        .map_or(u64::MAX, |apart| apart.as_millis())
}
