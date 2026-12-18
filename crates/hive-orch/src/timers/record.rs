//! The data of the three kinds of a timer, as `hive_core::event::timer` holds them, with the id
//! `TimerId` and the names `JobName` and `TimerKey` of the core, and what the scheduler adds to
//! them: the names of the kinds, the [`Place`] of a timer and the [`Record`] of one stored event.
//!
//! Each kind sits from the installation down to the session, since a timer stands where what it is
//! about stands: a job of the installation at the installation, the idle handoff of a session at
//! the session. Each has no actor, since Hive sets, fires and cancels its timers itself, and each
//! has a made id.

use hive_core::event::Kind;
use hive_core::id::{AgentId, RunId, SessionId};

pub use hive_core::event::timer::{
    CancelWhy, Cancelled, Fired, Late, LateCause, Set, TimerOutcome,
};
pub use hive_core::id::TimerId;
pub use hive_core::name::{JobName, NameError, TimerKey};

/// The stored name of the kind that sets a timer.
pub const SET: &str = Set::NAME;
/// The stored name of the kind that says a timer fired.
pub const FIRED: &str = Fired::NAME;
/// The stored name of the kind that says a timer will not fire.
pub const CANCELLED: &str = Cancelled::NAME;
/// The kinds that the book reads.
pub const KINDS: &[&str] = &[SET, FIRED, CANCELLED];

/// Where a timer stands: the run, the agent and the session of the envelope of its events, each
/// absent for a timer of the installation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Place {
    /// The run.
    pub run: Option<RunId>,
    /// The agent.
    pub agent: Option<AgentId>,
    /// The session.
    pub session: Option<SessionId>,
}

/// The data of one stored event of a timer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Record {
    /// A `timer.set`.
    Set(Set),
    /// A `timer.fired`.
    Fired(Fired),
    /// A `timer.cancelled`.
    Cancelled(Cancelled),
}

impl Record {
    /// The record of the data `data` of an event of the kind `kind`, or `None` where the kind is
    /// not one of a timer or the data is not of its form.
    pub fn of(kind: &str, data: &serde_json::Value) -> Option<Self> {
        let data = data.clone();
        match kind {
            SET => serde_json::from_value(data).ok().map(Self::Set),
            FIRED => serde_json::from_value(data).ok().map(Self::Fired),
            CANCELLED => serde_json::from_value(data).ok().map(Self::Cancelled),
            _ => None,
        }
    }

    /// The timer that the record is of.
    pub fn timer(&self) -> TimerId {
        match self {
            Self::Set(set) => set.timer,
            Self::Fired(fired) => fired.timer,
            Self::Cancelled(cancelled) => cancelled.timer,
        }
    }
}
