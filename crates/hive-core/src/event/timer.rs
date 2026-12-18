//! The family of a timer: a job of Hive is to run at an instant, it ran, or it will not run
//! (`docs/concepts/scheduler.md`).
//!
//! A timer is on the log before it is in memory, so that a restart, a crash or a night of sleep
//! fires every timer exactly once: the book of timers is a projection of these three kinds. Only
//! Hive writes them, with no actor, since Hive sets, fires and cancels its timers itself, and none
//! of them has a key. A timer stands where what it is about stands, which the envelope says: a job
//! of the installation at the installation, the idle handoff of a session at the session. So each
//! kind is of the depths from the installation down to the session.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Source, Version, Who};
use crate::id::TimerId;
use crate::name::{JobName, TimerKey};
use crate::time::{Duration, Timestamp};

/// `timer.set`: a job is to run at an instant.
///
/// At most one timer of a job is live for one place and one key: a timer set in place of another
/// follows the end of that other. Serialised as
/// `{"timer":"0193f4a2-...","job":"retention","key":null,"due":"2026-12-06T03:30:00.000Z"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Set {
    /// The timer, by the id made when it was set.
    pub timer: TimerId,
    /// The job that runs when it fires.
    pub job: JobName,
    /// What the job keys it by, past where it stands, such as the turn after which a session is
    /// idle; none where the job keys its timers by their place alone.
    pub key: Option<TimerKey>,
    /// The instant it is due. It is an instant and never a time of day: a job that runs at a time
    /// of day reads its zone where it sets the timer.
    pub due: Timestamp,
}

impl Kind for Set {
    const NAME: &'static str = "timer.set";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only Hive sets a timer ([`EventError::Timer`]).
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)
    }
}

/// `timer.fired`: the job of a timer ran for it, from `began` to the time of the event.
///
/// It is written once the work of the job is done, in one batch with the events of that work, so
/// that the time it took is the time from `began` to the envelope's time. A timer that fired is
/// ended: its job sets its next time with a timer of its own. Serialised as
/// `{"timer":"0193f4a2-...","job":"limits","due":"2026-12-06T03:30:00.000Z","began":"2026-12-06T07:02:11.250Z","late":{"by":12731250,"cause":"down"},"outcome":"ran"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fired {
    /// The timer.
    pub timer: TimerId,
    /// The job that ran.
    pub job: JobName,
    /// The instant the timer was due, as it was set.
    pub due: Timestamp,
    /// When the job began its work for it: never before it was due, and never after the time of
    /// the event.
    pub began: Timestamp,
    /// How late the job began, and why; none where it began at its time.
    pub late: Option<Late>,
    /// What the job made of it.
    pub outcome: TimerOutcome,
}

impl Kind for Fired {
    const NAME: &'static str = "timer.fired";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only Hive fires a timer. The job began no earlier than the timer was due and no later than
    /// the time of the event, and a firing that was late was late by the time from when it was due
    /// to when it began ([`EventError::Timer`]).
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)?;
        if self.due > self.began || self.began > event.at {
            return Err(EventError::Timer);
        }
        match self.late {
            Some(late) if self.began.since(self.due) != Some(late.by) => Err(EventError::Timer),
            _ => Ok(()),
        }
    }
}

/// How late a timer fired, and why.
///
/// Serialised as `{"by":12731250,"cause":"down"}`, the time in milliseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Late {
    /// The time from when the timer was due to when its job began.
    pub by: Duration,
    /// Why it was late.
    pub cause: LateCause,
}

/// Why a timer fired late.
///
/// Serialised as `"down"` or `"away"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LateCause {
    /// It came due while no daemon ran.
    Down,
    /// It came due while the daemon ran and did not look: the machine slept, the process stood
    /// still, or the clock of the system was moved on.
    Away,
}

/// What the job of a timer made of its firing.
///
/// Serialised as `"ran"`, `"idle"` or `"failed"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimerOutcome {
    /// The job did its work.
    Ran,
    /// The job found nothing to do.
    Idle,
    /// The job failed. It says why in its own events, and its next time is set as after a run.
    Failed,
}

/// `timer.cancelled`: a timer will not fire.
///
/// A timer that was cancelled is ended, as one that fired. Serialised as
/// `{"timer":"0193f4a2-...","job":"handoff","why":"unwanted"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cancelled {
    /// The timer.
    pub timer: TimerId,
    /// The job it was of.
    pub job: JobName,
    /// Why it will not fire.
    pub why: CancelWhy,
}

impl Kind for Cancelled {
    const NAME: &'static str = "timer.cancelled";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only Hive cancels a timer ([`EventError::Timer`]).
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)
    }
}

/// Why a timer was cancelled.
///
/// Serialised as `"replaced"`, `"unwanted"` or `"off"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CancelWhy {
    /// A timer of the same job, place and key, due at another time, took its place.
    Replaced,
    /// What the job wished for is gone, such as the idle time of a session that took a turn.
    Unwanted,
    /// The job is switched off, or is unknown to the build or to the settings that read it.
    Off,
}

/// Only Hive writes the events of a timer ([`EventError::Timer`]).
fn by_hive(event: &EventFields) -> Result<(), EventError> {
    if event.source == Source::Hive {
        Ok(())
    } else {
        Err(EventError::Timer)
    }
}

#[cfg(test)]
mod tests;
