//! The job `retention` (`docs/concepts/storage.md`, Retention): once a day, at a time of day in
//! the zone of the installation, 03:30 where the settings give none, it asks the daemon to roll up
//! the oldest turns that ended more than the kept days ago, 30 where the settings give none, at
//! most [`SLICE`] of them at a firing, so that the keeper is never held for long. A firing that a
//! crash cut short leaves some turns rolled up and others not, and the next firing takes the rest.
//!
//! It never takes a turn that is still open. Nor does it take the start of a run, which the store
//! never rolls up: the envelope of a start reaches its run and goes no deeper, so the start
//! stands at no turn, and a turn that the job takes never holds it.
//!
//! The job reads the turns from a projection of its own, [`Turns`], which the daemon follows
//! beside the others. The kind of the summary comes with this policy, as a contract change in the
//! name of B03, and the projections that count steps read it in their own blocks' names before the
//! job may run; this projection then reads it too, and forgets each turn that a summary stands
//! for. Until this build reads that kind ([`SUMMARY`]), the job is off whatever the settings say.

use std::collections::BTreeMap;

use hive_core::event::{Data, Kind as _, ReadEvent, turn};
use hive_core::id::TurnId;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::log::follow::Followers;

use super::settings::{Settings, Unread};
use super::{Job, ask};
use crate::timers::book::Book;
use crate::timers::drive::{Ask, Done, Run};
use crate::timers::plan::{Firing, Want};
use crate::timers::record::JobName;
use crate::timers::when::{Daily, When};

/// The name of the job.
pub const NAME: &str = "retention";

/// The name of the kind of the summary of a turn, which this build reads: none yet, so the job is
/// off. The contract change of the summary sets it.
pub const SUMMARY: Option<&str> = None;

/// The time of day where the settings give none: 03:30.
pub const AT: (u8, u8) = (3, 30);

/// The days that the steps of an ended turn are kept where the settings give none.
pub const KEEP_DAYS: u32 = 30;

/// The most turns that one firing rolls up.
pub const SLICE: usize = 200;

/// The kinds that [`Turns`] reads.
pub const KINDS: &[&str] = &[turn::Started::NAME, turn::Ended::NAME];

/// The job `retention`.
#[derive(Clone, Debug)]
pub struct Retention {
    at: Daily,
    keep: Duration,
}

impl Retention {
    /// The job at the time of day and with the kept days of the settings.
    pub fn of(settings: &Settings) -> Result<Self, Unread> {
        let at = settings.daily(settings.retention.at.as_deref(), AT)?;
        let days = settings.retention.keep_days.unwrap_or(KEEP_DAYS);
        let keep = u64::from(days)
            .checked_mul(86_400_000)
            .filter(|millis| *millis > 0)
            .and_then(|millis| Duration::from_millis(millis).ok())
            .ok_or(Unread::Days(days))?;
        Ok(Self { at, keep })
    }

    /// The turns to roll up at `now`: those that ended more than the kept days before it, the
    /// oldest end first and of two that ended at once the lesser id first, at most [`SLICE`].
    pub fn due_turns(&self, seen: &Followers, now: Timestamp) -> Vec<TurnId> {
        seen.get::<Turns>()
            .map_or_else(Vec::new, |turns| turns.ended_past(now, self.keep, SLICE))
    }
}

impl Job for Retention {
    fn name(&self) -> JobName {
        NAME.parse()
            .unwrap_or_else(|_| unreachable!("the name of the job keeps the rule of a name"))
    }

    fn want(&self, book: &Book, seen: &Followers, now: Timestamp) -> Want {
        let _ = (book, seen, now);
        Want::Again(When::Daily(self.at.clone()))
    }

    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        let _ = firing;
        let turns = self.due_turns(seen, now);
        if turns.is_empty() {
            Run::Done(Done::idle())
        } else {
            ask(Ask::RollUp(turns))
        }
    }
}

/// Whether the job may be on: once this build reads the kind of the summary.
pub fn may_run() -> bool {
    SUMMARY.is_some()
}

/// The turns of the log, each with when it ended where it ended. It is a function of the set of
/// events that the log holds, and not of their order: a turn ends at the earliest of its ends.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Turns {
    turns: BTreeMap<TurnId, Option<Timestamp>>,
}

impl Turns {
    /// The turns that ended more than `kept` before `now`, the oldest end first and of two that
    /// ended at once the lesser id first, `most` of them at most.
    pub fn ended_past(&self, now: Timestamp, kept: Duration, most: usize) -> Vec<TurnId> {
        let mut ended: Vec<(Timestamp, TurnId)> = self
            .turns
            .iter()
            .filter_map(|(turn, end)| Some((end.as_ref().copied()?, *turn)))
            .filter(|(end, _)| now.since(*end).is_some_and(|ago| ago > kept))
            .collect();
        ended.sort_unstable();
        ended.into_iter().take(most).map(|(_, turn)| turn).collect()
    }
}

impl Projection for Turns {
    fn name(&self) -> &'static str {
        "retention.turns"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    /// A read start of a turn names the turn of its envelope; a read end names it and ends it at
    /// the time of its envelope, where no earlier end did.
    fn apply(&mut self, event: &Stored) {
        let ReadEvent::Read(event) = &event.event else {
            return;
        };
        let Some(turn) = event.turn else {
            return;
        };
        match &event.data {
            Data::TurnStarted(_) => {
                self.turns.entry(turn).or_insert(None);
            }
            Data::TurnEnded(_) => {
                let end = self.turns.entry(turn).or_insert(None);
                *end = Some(end.map_or(event.at, |kept| kept.min(event.at)));
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.turns.clear();
    }
}
