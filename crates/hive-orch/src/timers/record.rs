//! The data of the three kinds of a timer, as the contract change #335 in the name of block B03
//! adds them to `hive_core::event::timer`, with the id `TimerId` and the names `JobName` and
//! `TimerKey`. Until that change lands they stand here under the same names and in the same
//! stored form, so that the rest of the module builds against their shape. At the join each type
//! below is replaced by its `use` of `hive_core`, and this file holds the names of the kinds and
//! [`Place`] and [`Record`] alone.
//!
//! Each kind sits from the installation down to the session, since a timer stands where what it is
//! about stands: a job of the installation at the installation, the idle handoff of a session at
//! the session. Each has no actor, since Hive sets, fires and cancels its timers itself, and each
//! has a made id.

use core::fmt;

use hive_core::id::{AgentId, IdError, RANDOM_BYTES, RunId, SessionId};
use hive_core::time::{Duration, Timestamp};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The stored name of the kind that sets a timer.
pub const SET: &str = "timer.set";
/// The stored name of the kind that says a timer fired.
pub const FIRED: &str = "timer.fired";
/// The stored name of the kind that says a timer will not fire.
pub const CANCELLED: &str = "timer.cancelled";
/// The kinds that the book reads.
pub const KINDS: &[&str] = &[SET, FIRED, CANCELLED];

/// The id of a timer, made when it is set: a UUID of version 7, of the time it was made and its
/// random bytes. Stands for `hive_core::id::TimerId`, and is stored as the text of the UUID.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TimerId(Uuid);

impl TimerId {
    /// The id made at `at` from the random bytes `random`, as every made id of the core is.
    pub fn new(at: Timestamp, random: [u8; RANDOM_BYTES]) -> Self {
        let millis = u64::try_from(at.unix_millis()).unwrap_or(0);
        let mut bytes = [0_u8; 16];
        bytes[..6].copy_from_slice(&millis.to_be_bytes()[2..]);
        bytes[6..].copy_from_slice(&random);
        bytes[6] = 0x70 | (bytes[6] & 0x0f);
        bytes[8] = 0x80 | (bytes[8] & 0x3f);
        Self(Uuid::from_bytes(bytes))
    }

    /// The sixteen bytes of the id.
    pub fn as_bytes(&self) -> &[u8; 16] {
        self.0.as_bytes()
    }
}

impl TryFrom<String> for TimerId {
    type Error = IdError;

    /// Reads the id as the core reads an id: the canonical text of a UUID of version 7 or 8,
    /// through the reading of a [`RunId`].
    fn try_from(text: String) -> Result<Self, IdError> {
        let id: RunId = text.parse()?;
        Ok(Self(Uuid::from_bytes(*id.as_bytes())))
    }
}

impl From<TimerId> for String {
    fn from(id: TimerId) -> String {
        id.0.hyphenated().to_string()
    }
}

impl fmt::Debug for TimerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TimerId({})", self.0)
    }
}

impl fmt::Display for TimerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// The name of a job of Hive's own, such as `retention`. Stands for `hive_core::name::JobName`,
/// and keeps the rule of a name of `hive_core::name` by reading the text as a
/// [`RunName`](hive_core::name::RunName): lowercase letters, digits, `-` and `_`, from a letter
/// or a digit, at most [`MAX_LEN`](hive_core::name::MAX_LEN) long, and none of the names that
/// Windows reserves for devices.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct JobName(String);

/// What a job keys a timer by, past where it stands: at most one timer of a job is live for one
/// place and one key. Stands for `hive_core::name::TimerKey`, a name.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TimerKey(String);

/// A text that breaks the rule of a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAName;

impl fmt::Display for NotAName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a name of the core")
    }
}

macro_rules! name {
    ($name:ident) => {
        impl $name {
            /// The name as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl core::str::FromStr for $name {
            type Err = NotAName;

            fn from_str(text: &str) -> Result<Self, NotAName> {
                if text.parse::<hive_core::name::RunName>().is_ok() {
                    Ok(Self(text.to_owned()))
                } else {
                    Err(NotAName)
                }
            }
        }

        impl TryFrom<String> for $name {
            type Error = NotAName;

            fn try_from(text: String) -> Result<Self, NotAName> {
                text.parse()
            }
        }

        impl From<$name> for String {
            fn from(name: $name) -> String {
                name.0
            }
        }
    };
}

name!(JobName);
name!(TimerKey);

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

/// The data of `timer.set`: a job is to run at an instant.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Set {
    /// The timer.
    pub timer: TimerId,
    /// The job that runs when it fires.
    pub job: JobName,
    /// What the job keys it by, past its place.
    pub key: Option<TimerKey>,
    /// The instant it is due.
    pub due: Timestamp,
}

/// The data of `timer.fired`: the job ran for a timer, from `began` to the time of the event.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fired {
    /// The timer.
    pub timer: TimerId,
    /// The job.
    pub job: JobName,
    /// The instant it was due.
    pub due: Timestamp,
    /// When the job began its work for it.
    pub began: Timestamp,
    /// How late it began, and why; none where it began at its time.
    pub late: Option<Late>,
    /// What the job made of it.
    pub outcome: TimerOutcome,
}

/// How late a timer fired, and why.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Late {
    /// The time from when it was due to when its job began.
    pub by: Duration,
    /// Why it was late.
    pub cause: LateCause,
}

/// Why a timer fired late.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LateCause {
    /// It came due while no daemon ran.
    Down,
    /// It came due while the daemon ran and did not look: the machine slept, the process stood
    /// still, or the clock of the system was moved on.
    Away,
}

/// What a job made of its firing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerOutcome {
    /// The job did its work.
    Ran,
    /// The job found nothing to do.
    Idle,
    /// The job failed. It says why in its own events, and its next time is set as after a run.
    Failed,
}

/// The data of `timer.cancelled`: a timer will not fire.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cancelled {
    /// The timer.
    pub timer: TimerId,
    /// The job it was of.
    pub job: JobName,
    /// Why.
    pub why: CancelWhy,
}

/// Why a timer was cancelled.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelWhy {
    /// A timer of the same job, place and key, due at another time, took its place.
    Replaced,
    /// What the job wished for is gone, such as the idle time of a session that took a turn.
    Unwanted,
    /// The job is switched off, or is unknown to the build or to the settings that read it.
    Off,
}

/// One event of a timer, as the book takes it in: from a stored event in the daemon, and from an
/// event of the API in `hive jobs`.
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
