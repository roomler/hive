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
//! beside the others and which folds with its group (`hive_store::log::fold`). When a group folds,
//! [`Turns::rows`] gives one row of the family [`FAMILY`] for each ended turn of it, at the place
//! of its end, and the projection forgets the group's turns. The job then reads the turns that
//! memory holds and pages the rows of the folded turns oldest first, with the place of the last
//! row read as the cursor of the next page ([`FoldedTurns`]), until it holds a slice, a row
//! ends within the kept days, or the rows run out. Where memory holds a turn again, as when its
//! group came back and its rows stay until the daemon removes them, memory decides and the row
//! is passed over. So the turns that the job takes are the same whether their groups folded or not.
//!
//! The kind of the summary comes with this policy, as a contract change in the name of B03, and
//! the projections that count steps read it in their own blocks' names before the job may run;
//! this projection then reads it too, and forgets each turn that a summary stands for. Until this
//! build reads that kind ([`SUMMARY`]), the job is off whatever the settings say. The change that
//! turns it on gives the job the rows of the store ([`Retention::reading`]).

use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::{Data, Kind as _, ReadEvent, turn};
use hive_core::id::{RunId, SessionId, TurnId};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Projection, Reads, StoreError, Stored};
use hive_store::log::fold::{FoldedRead, Group, Key, Mark, Narrow, Order, Parted, Place, Row};
use hive_store::log::follow::Followers;
use uuid::Uuid;

use super::settings::{Settings, Unread};
use super::{Job, ask};
use crate::timers::book::Book;
use crate::timers::drive::{Ask, Done, Run};
use crate::timers::plan::{Firing, Want};
use crate::timers::record::{JobName, TimerOutcome};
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

/// The most rows of folded turns that one read of the store gives.
pub const PAGE: NonZeroUsize = NonZeroUsize::new(64).expect("a page holds a row");

/// The kinds that [`Turns`] reads.
pub const KINDS: &[&str] = &[turn::Started::NAME, turn::Ended::NAME];

/// The family of the rows of the ended turns of a folded group.
pub const FAMILY: &str = "retention.turn";

/// Where the job reads the rows of the folded turns ([`FAMILY`]): the oldest end first, and of
/// two that ended at once the lesser id first, after a place where one is given, at most `limit`.
pub trait FoldedTurns: Send {
    /// A page of the rows of the folded turns.
    fn turns(&self, after: Option<Place>, limit: NonZeroUsize) -> Result<Vec<Row>, StoreError>;
}

/// The rows of a store under the mark of the daemon.
#[derive(Clone, Debug)]
pub struct Rows<R> {
    read: R,
    mark: Mark,
}

impl<R> Rows<R> {
    /// The rows that `read` holds under `mark`.
    pub fn new(read: R, mark: Mark) -> Self {
        Self { read, mark }
    }
}

impl<R: FoldedRead + Send> FoldedTurns for Rows<R> {
    fn turns(&self, after: Option<Place>, limit: NonZeroUsize) -> Result<Vec<Row>, StoreError> {
        self.read.page(
            &self.mark,
            FAMILY,
            Order::OldestFirst,
            after,
            &Narrow::default(),
            limit,
        )
    }
}

/// The job `retention`.
pub struct Retention {
    at: Daily,
    keep: Duration,
    folded: Option<Box<dyn FoldedTurns>>,
}

impl core::fmt::Debug for Retention {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Retention")
            .field("at", &self.at)
            .field("keep", &self.keep)
            .field("reads_folded", &self.folded.is_some())
            .finish()
    }
}

impl Retention {
    /// The job at the time of day and with the kept days of the settings, reading the turns of
    /// memory alone until it is given the rows of the store.
    pub fn of(settings: &Settings) -> Result<Self, Unread> {
        let at = settings.daily(settings.retention.at.as_deref(), AT)?;
        let days = settings.retention.keep_days.unwrap_or(KEEP_DAYS);
        let keep = u64::from(days)
            .checked_mul(86_400_000)
            .filter(|millis| *millis > 0)
            .and_then(|millis| Duration::from_millis(millis).ok())
            .ok_or(Unread::Days(days))?;
        Ok(Self {
            at,
            keep,
            folded: None,
        })
    }

    /// The job that reads the rows of the folded turns too.
    #[must_use]
    pub fn reading(mut self, folded: Box<dyn FoldedTurns>) -> Self {
        self.folded = Some(folded);
        self
    }

    /// The turns to roll up at `now`: those that ended more than the kept days before it, in
    /// memory or in the rows of folded groups, the oldest end first and of two that ended at once
    /// the lesser id first, at most [`SLICE`]. A read of the rows that fails, or a row that names
    /// no turn or no end, is an error.
    pub fn due_turns(&self, seen: &Followers, now: Timestamp) -> Result<Vec<TurnId>, StoreError> {
        let Some(turns) = seen.get::<Turns>() else {
            return Ok(Vec::new());
        };
        let mut due = turns.ended_past_at(now, self.keep, SLICE);
        if let Some(folded) = &self.folded {
            due.extend(folded_past(folded.as_ref(), turns, now, self.keep)?);
        }
        due.sort_unstable();
        due.truncate(SLICE);
        Ok(due.into_iter().map(|(_, turn)| turn).collect())
    }
}

/// The turns of the rows of folded groups that ended more than `kept` before `now` and that
/// memory does not hold, the oldest first, at most [`SLICE`]: page by page, each after the place
/// of the last row of the one before, until a row ends within the kept days or a page is short.
fn folded_past(
    folded: &dyn FoldedTurns,
    turns: &Turns,
    now: Timestamp,
    kept: Duration,
) -> Result<Vec<(Timestamp, TurnId)>, StoreError> {
    let mut due = Vec::new();
    let mut after = None;
    loop {
        let page = folded.turns(after, PAGE)?;
        let short = page.len() < PAGE.get();
        for row in page {
            let (end, turn) = turn_of_row(&row)?;
            if !now.since(end).is_some_and(|ago| ago > kept) {
                return Ok(due);
            }
            after = Some(row.place);
            if turns.turns.contains_key(&turn) {
                continue;
            }
            due.push((end, turn));
            if due.len() == SLICE {
                return Ok(due);
            }
        }
        if short {
            return Ok(due);
        }
    }
}

/// The end and the turn of a row of [`FAMILY`].
fn turn_of_row(row: &Row) -> Result<(Timestamp, TurnId), StoreError> {
    let turn = row.key.parse::<TurnId>().map_err(|_| {
        StoreError::new(format!(
            "the folded row `{}` of the family {FAMILY} names no turn",
            row.key
        ))
    })?;
    let end = row.place.at.ok_or_else(|| {
        StoreError::new(format!(
            "the folded row `{}` of the family {FAMILY} holds no end",
            row.key
        ))
    })?;
    Ok((end, turn))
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

    fn by_hand(&self) -> bool {
        true
    }

    /// Asks the daemon to roll up the turns that are due, idle where none is, and failed where the
    /// rows of the store do not read: the next firing reads them again.
    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        let _ = firing;
        match self.due_turns(seen, now) {
            Ok(turns) if turns.is_empty() => Run::Done(Done::idle()),
            Ok(turns) => ask(Ask::RollUp(turns)),
            Err(_) => Run::Done(Done {
                outcome: TimerOutcome::Failed,
                texts: Vec::new(),
            }),
        }
    }
}

/// Whether the job may be on: once this build reads the kind of the summary.
pub fn may_run() -> bool {
    SUMMARY.is_some()
}

/// A turn as the log states it: when it ended where it ended, and the session and the run of its
/// envelope. The envelope of every event of a turn states its session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Turn {
    end: Option<Timestamp>,
    session: SessionId,
    run: Option<RunId>,
}

/// The turns of the log, each with when it ended where it ended. It is a function of the set of
/// events that the log holds, and not of their order: a turn ends at the earliest of its ends, and
/// stands at the least session and the least run that its events state.
///
/// It parts its turns by group ([`Parted`]): a turn belongs to the group of its session.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Turns {
    turns: BTreeMap<TurnId, Turn>,
    /// The turns of each session.
    by_session: BTreeMap<SessionId, BTreeSet<TurnId>>,
    /// The turns of each run.
    by_run: BTreeMap<RunId, BTreeSet<TurnId>>,
}

impl Turns {
    /// The turns that ended more than `kept` before `now`, the oldest end first and of two that
    /// ended at once the lesser id first, `most` of them at most.
    pub fn ended_past(&self, now: Timestamp, kept: Duration, most: usize) -> Vec<TurnId> {
        self.ended_past_at(now, kept, most)
            .into_iter()
            .map(|(_, turn)| turn)
            .collect()
    }

    /// [`Turns::ended_past`], each turn with its end.
    fn ended_past_at(
        &self,
        now: Timestamp,
        kept: Duration,
        most: usize,
    ) -> Vec<(Timestamp, TurnId)> {
        let mut ended: Vec<(Timestamp, TurnId)> = self
            .turns
            .iter()
            .filter_map(|(turn, held)| Some((held.end?, *turn)))
            .filter(|(end, _)| now.since(*end).is_some_and(|ago| ago > kept))
            .collect();
        ended.sort_unstable();
        ended.truncate(most);
        ended
    }

    /// How many turns it holds.
    pub fn len(&self) -> usize {
        self.turns.len()
    }

    /// Whether it holds no turn.
    pub fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }

    /// The rows of the ended turns of a group as it folds, one for each, at the place of its end:
    /// a turn that is still open has none, and the event that ends it later brings the group back.
    pub fn rows(&self, group: &Group) -> Vec<Row> {
        self.of_group(group)
            .into_iter()
            .filter_map(|id| {
                let turn = self.turns.get(&id)?;
                let end = turn.end?;
                let place = Place {
                    at: Some(end),
                    id: Uuid::from_bytes(*id.as_bytes()),
                };
                let mut row = Row::new(FAMILY, id.to_string(), place);
                row.run = turn.run;
                row.session = Some(turn.session);
                row.ended = Some(end);
                Some(row)
            })
            .collect()
    }

    /// The turns of a group: those of its sessions.
    fn of_group(&self, group: &Group) -> BTreeSet<TurnId> {
        group
            .sessions
            .iter()
            .filter_map(|session| self.by_session.get(session))
            .flatten()
            .copied()
            .collect()
    }

    /// Takes in what an event states of its turn: its session and its run, the least of each that
    /// the turn's events state, and its end, the earliest.
    fn take(&mut self, id: TurnId, stated: Turn) {
        let held = self.turns.get(&id).copied();
        let next = held.map_or(stated, |held| Turn {
            end: least(held.end, stated.end),
            session: held.session.min(stated.session),
            run: least(held.run, stated.run),
        });
        let (session, run) = (
            held.map(|held| held.session),
            held.and_then(|held| held.run),
        );
        if session != Some(next.session) {
            unindex(&mut self.by_session, session, id);
            index(&mut self.by_session, Some(next.session), id);
        }
        if run != next.run {
            unindex(&mut self.by_run, run, id);
            index(&mut self.by_run, next.run, id);
        }
        self.turns.insert(id, next);
    }
}

/// The least of two values where both are given, or the one given.
fn least<T: Ord>(held: Option<T>, stated: Option<T>) -> Option<T> {
    match (held, stated) {
        (Some(held), Some(stated)) => Some(held.min(stated)),
        (held, stated) => held.or(stated),
    }
}

/// Adds a turn to the index of a key, where a key is given.
fn index<K: Ord>(map: &mut BTreeMap<K, BTreeSet<TurnId>>, key: Option<K>, turn: TurnId) {
    if let Some(key) = key {
        map.entry(key).or_default().insert(turn);
    }
}

/// Takes a turn out of the index of a key, and the key with its last turn.
fn unindex<K: Ord>(map: &mut BTreeMap<K, BTreeSet<TurnId>>, key: Option<K>, turn: TurnId) {
    if let Some(key) = key
        && let Some(turns) = map.get_mut(&key)
    {
        turns.remove(&turn);
        if turns.is_empty() {
            map.remove(&key);
        }
    }
}

impl Projection for Turns {
    fn name(&self) -> &'static str {
        "retention.turns"
    }

    fn version(&self) -> u32 {
        2
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    /// A read start of a turn names the turn of its envelope, with its session and its run; a
    /// read end names them and ends the turn at the time of its envelope, where no earlier end
    /// did. The envelope of an event of a turn states its session.
    fn apply(&mut self, event: &Stored) {
        let ReadEvent::Read(event) = &event.event else {
            return;
        };
        let (Some(turn), Some(session)) = (event.turn, event.session) else {
            return;
        };
        let end = match &event.data {
            Data::TurnStarted(_) => None,
            Data::TurnEnded(_) => Some(event.at),
            _ => return,
        };
        self.take(
            turn,
            Turn {
                end,
                session,
                run: event.run,
            },
        );
    }

    fn reset(&mut self) {
        self.turns.clear();
        self.by_session.clear();
        self.by_run.clear();
    }
}

impl Parted for Turns {
    /// Forgets the turns of a group: those of its sessions.
    fn forget(&mut self, group: &Group) {
        for id in self.of_group(group) {
            if let Some(turn) = self.turns.remove(&id) {
                unindex(&mut self.by_session, Some(turn.session), id);
                unindex(&mut self.by_run, turn.run, id);
            }
        }
    }

    /// Whether it holds a turn of a run or of a session. It holds no agent and no harness id.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Run(run) => self.by_run.contains_key(run),
            Key::Session(session) => self.by_session.contains_key(session),
            Key::Agent(_) | Key::Harness(_, _) | Key::Event(_) => false,
        }
    }
}

#[cfg(test)]
mod tests;
