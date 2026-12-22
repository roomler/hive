//! The book of timers: the projection of the events of timers, and the only memory of them.
//!
//! It changes only by events that the store has committed, and it is rebuilt from the log at every
//! start of the daemon. What [`Book::new`] holds, and what any book holds of the timers at a
//! place, does not depend on the order in which the events come: an end that comes before its set
//! ends the timer when the set comes, and of two ends of one timer the earliest by its time, then
//! by its id, is the one that counts. A bounded book lets the ended timers of no place go in the
//! order of the log, as [The fold](#the-fold) says. The other is counted apart in
//! [`Book::twice`], which a firing made twice with two ids would raise, and the seeded ids of a
//! firing ([`super::seed`]) keep at 0.
//!
//! # The fold
//!
//! The daemon's memory grows with what stands and with the world, never with the log
//! (`docs/concepts/storage.md`, under Retention), so the book that the daemon follows
//! ([`Book::bounded`]) keeps what stands of the timers:
//!
//! - **A timer at a run or a session** folds with the group of its place: the book is a
//!   [`Parted`] projection, which forgets every timer whose set or end stands at a run or a
//!   session of a group that folds, and holds a key while a timer stands at it. A
//!   group that comes back brings the events of its timers back with it, in any order, and the
//!   book is then as if it had never folded. A live timer of a group that folds goes with it: the
//!   group ended past the hold, and the job that wished the timer no longer sees its place.
//! - **A timer at an agent alone**, with no run and no session, which no job sets, never folds: a
//!   group comes back with the events of its runs and of its sessions alone, so the events of such
//!   a timer would never come back. The book keeps it as [`Book::new`] does.
//! - **A timer of no place**, a timer of the installation such as that of `limits`, belongs to no
//!   group. Of those, a bounded book keeps the live timers of each job, the timer whose end came
//!   last and the timer of its latest firing, the one that began last, and lets every other ended
//!   one go as a later one ends. That is what the scheduler reads of them: whether a timer is
//!   live, whether one in flight has ended, and the latest firing of a job, after which a job that
//!   comes again is due.
//!   The events of the daemon's book come in the order of the log and each once: an event that
//!   comes again is not taken in place, and the book is read again from the beginning (the
//!   contract's `Projection::replace`). The set of a timer comes before its end, since the drive
//!   fires only a timer that its book holds live, and a timer is set once: so no event of a timer
//!   that the book let go comes after, and none comes back.
//!   A timer that ends twice, which [`Book::twice`] counts apart, is the one case where a bounded
//!   book may lose a firing: an earlier cancelling of it that comes later takes the place of its
//!   firing, and the firing that the book let go for it does not come back.
//!
//! [`Book::new`] keeps every timer, as `hive jobs` and the tests read the whole history.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::log::fold::{Group, Key, Parted};
use serde::Deserialize;
use uuid::Uuid;

use super::record::{self, Fired, JobName, Place, Record, TimerId, TimerKey};

/// A timer as it was set.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// The job that runs when it fires.
    pub job: JobName,
    /// What the job keys it by, past its place.
    pub key: Option<TimerKey>,
    /// Where it stands.
    pub place: Place,
    /// The instant it is due.
    pub due: Timestamp,
    /// The time of its set.
    pub set: Timestamp,
}

/// How a timer ended: the time of the event that ended it, its id, where it stands, and what it
/// said.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct End {
    /// The time of the event.
    pub at: Timestamp,
    /// The id of the event, by which two ends at one time are ordered.
    pub event: [u8; 16],
    /// The place of the event.
    pub place: Place,
    /// The job of the timer.
    pub job: JobName,
    /// The firing, or none where the timer was cancelled.
    pub fired: Option<Fired>,
}

impl End {
    /// The order of two ends of one timer: by time, then by id.
    fn order(&self) -> (Timestamp, [u8; 16]) {
        (self.at, self.event)
    }
}

/// The timers of the log, each live from its set to its end.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Book {
    sets: BTreeMap<TimerId, (Entry, [u8; 16])>,
    ends: BTreeMap<TimerId, End>,
    /// The live timers by due time, then id: those of `sets` that `ends` does not hold, kept
    /// apart so that a look reads the live timers and not every timer of the log.
    live: BTreeSet<(Timestamp, TimerId)>,
    /// The ends past the first of each timer that has more than one.
    twice: BTreeMap<TimerId, u64>,
    /// The timers that stand at each run and session, by the place of their set and of their end:
    /// what folds with a group.
    placed: BTreeMap<Key, BTreeSet<TimerId>>,
    /// Of each job, the timers of no place that a bounded book keeps once they ended: that whose
    /// end came last and that of its latest firing.
    kept: BTreeMap<JobName, Kept>,
    /// Whether it lets the ended timers of no place go ([`Book::bounded`]).
    bounded: bool,
}

/// The ended timers of no place of one job that a bounded book keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Kept {
    /// The timer whose end came last.
    end: TimerId,
    /// The timer of its latest firing, where one fired.
    fired: Option<TimerId>,
}

impl Book {
    /// An empty book, as before the first event, that keeps every timer.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty book that keeps what stands: the book of the daemon (the module doc, The fold).
    pub fn bounded() -> Self {
        Self {
            bounded: true,
            ..Self::default()
        }
    }

    /// The live timers, set and not ended, in the order of their due time, then of their id.
    pub fn live(&self) -> Vec<(TimerId, &Entry)> {
        self.live
            .iter()
            .filter_map(|(_, id)| self.sets.get(id).map(|(entry, _)| (*id, entry)))
            .collect()
    }

    /// The instant the first live timer is due, or none where no timer is live.
    pub fn next(&self) -> Option<Timestamp> {
        self.live.first().map(|(due, _)| *due)
    }

    /// The live timer of a job at a place with a key, the first by due time where there are
    /// several.
    pub fn of(&self, job: &JobName, place: &Place, key: Option<&TimerKey>) -> Option<TimerId> {
        self.live()
            .into_iter()
            .find(|(_, entry)| {
                &entry.job == job && &entry.place == place && entry.key.as_ref() == key
            })
            .map(|(id, _)| id)
    }

    /// The timer as it was set, live or ended.
    pub fn entry(&self, timer: TimerId) -> Option<&Entry> {
        self.sets.get(&timer).map(|(entry, _)| entry)
    }

    /// Whether the timer has ended, by a firing or a cancelling, whether its set came or not.
    pub fn ended(&self, timer: TimerId) -> bool {
        self.ends.contains_key(&timer)
    }

    /// The end of a timer that counts, where it has ended.
    pub fn end(&self, timer: TimerId) -> Option<&End> {
        self.ends.get(&timer)
    }

    /// Every timer that the book knows, set or ended, in the order of their ids.
    pub fn timers(&self) -> Vec<TimerId> {
        let mut all: Vec<TimerId> = self.sets.keys().chain(self.ends.keys()).copied().collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The firings of a job, each with the time of its event, the latest first.
    pub fn fired(&self, job: &JobName) -> Vec<(Timestamp, &Fired)> {
        let mut fired: Vec<_> = self
            .ends
            .values()
            .filter_map(|end| match &end.fired {
                Some(fired) if &fired.job == job => Some((end.at, fired)),
                _ => None,
            })
            .collect();
        fired.sort_by_key(|(at, fired)| core::cmp::Reverse((*at, fired.timer)));
        fired
    }

    /// Takes in one event of a timer: the time and the place of its envelope, its id, and its
    /// record. An end that comes before its set is kept, and ends the timer when the set comes.
    pub fn take(&mut self, at: Timestamp, place: Place, event: [u8; 16], record: Record) {
        let (timer, job, fired) = match record {
            Record::Set(set) => {
                let entry = Entry {
                    job: set.job,
                    key: set.key,
                    place,
                    due: set.due,
                    set: at,
                };
                let earlier = self
                    .sets
                    .get(&set.timer)
                    .is_some_and(|(kept, id)| (kept.set, *id) <= (at, event));
                if !earlier {
                    let due = entry.due;
                    self.index(&entry.place, set.timer);
                    if let Some((old, _)) = self.sets.insert(set.timer, (entry, event)) {
                        self.live.remove(&(old.due, set.timer));
                        self.unindex(&old.place, set.timer);
                    }
                    if !self.ends.contains_key(&set.timer) {
                        self.live.insert((due, set.timer));
                    }
                }
                return;
            }
            Record::Fired(fired) => (fired.timer, fired.job.clone(), Some(fired)),
            Record::Cancelled(cancelled) => (cancelled.timer, cancelled.job, None),
        };
        let end = End {
            at,
            event,
            place,
            job,
            fired,
        };
        match self.ends.get(&timer) {
            None => {
                self.index(&end.place, timer);
                self.ends.insert(timer, end);
                if let Some((entry, _)) = self.sets.get(&timer) {
                    self.live.remove(&(entry.due, timer));
                }
            }
            Some(kept) => {
                *self.twice.entry(timer).or_insert(0) += 1;
                if end.order() < kept.order() {
                    let old = kept.place;
                    self.index(&end.place, timer);
                    self.ends.insert(timer, end);
                    self.unindex(&old, timer);
                }
            }
        }
        if self.bounded && place == Place::default() {
            self.keep_latest(timer);
        }
    }

    /// Of the job of an ended timer of no place, keeps the timer whose end came last and that of
    /// its latest firing, and lets the one that either was go where it is neither now.
    fn keep_latest(&mut self, timer: TimerId) {
        let Some(job) = self.ends.get(&timer).map(|end| end.job.clone()) else {
            return;
        };
        let was = self.kept.get(&job).copied();
        let mut ended: Vec<TimerId> = vec![timer];
        if let Some(was) = was {
            ended.push(was.end);
            ended.extend(was.fired);
        }
        ended.sort_unstable();
        ended.dedup();
        // The latest end is the one that came last, so that the drive, which waits for the end of
        // a firing that it wrote, always finds it.
        let end = timer;
        // The latest firing is the one that began last, after which a job that comes again is
        // due (`plan::again`), and of two that began at once the later end.
        let fired = ended
            .iter()
            .copied()
            .filter_map(|id| {
                let end = self.ends.get(&id)?;
                Some(((end.fired.as_ref()?.began, end.order()), id))
            })
            .max()
            .map(|(_, id)| id);
        self.kept.insert(job, Kept { end, fired });
        for gone in ended {
            if gone != end && Some(gone) != fired {
                self.let_go(gone);
            }
        }
    }

    /// Notes that a timer stands at the run and the session of a place.
    fn index(&mut self, place: &Place, timer: TimerId) {
        for key in keys(place) {
            self.placed.entry(key).or_default().insert(timer);
        }
    }

    /// Notes that a timer no longer stands at the run and the session of a place, unless its set
    /// or its end still stands there.
    fn unindex(&mut self, place: &Place, timer: TimerId) {
        let set = self.sets.get(&timer).map(|(entry, _)| entry.place);
        let end = self.ends.get(&timer).map(|end| end.place);
        let still: Vec<Key> = set.iter().chain(end.iter()).flat_map(keys).collect();
        for key in keys(place) {
            if still.contains(&key) {
                continue;
            }
            if let Some(timers) = self.placed.get_mut(&key) {
                timers.remove(&timer);
                if timers.is_empty() {
                    self.placed.remove(&key);
                }
            }
        }
    }

    /// Lets a timer go: its set, its end, and what the book counts of it.
    fn let_go(&mut self, timer: TimerId) {
        if let Some((entry, _)) = self.sets.remove(&timer) {
            self.live.remove(&(entry.due, timer));
            self.unindex(&entry.place, timer);
        }
        if let Some(end) = self.ends.remove(&timer) {
            self.unindex(&end.place, timer);
        }
        self.twice.remove(&timer);
    }

    /// Takes in the stored text of an event, and leaves a text that is no event of a timer.
    pub fn take_text(&mut self, text: &str) {
        let Ok(stored) = serde_json::from_str::<StoredText>(text) else {
            return;
        };
        let Some(record) = Record::of(&stored.kind, &stored.data) else {
            return;
        };
        let place = Place {
            run: stored.run,
            agent: stored.agent,
            session: stored.session,
        };
        self.take(stored.at, place, stored.id.into_bytes(), record);
    }

    /// The ends past the first of the timers that it holds, which a firing or a cancelling made
    /// twice adds.
    pub fn twice(&self) -> u64 {
        self.twice.values().sum()
    }
}

/// The keys of the run and the session of a place, by which a group comes back. Its agent is none
/// of them: a group comes back by its runs and its sessions alone.
fn keys(place: &Place) -> Vec<Key> {
    let run = place.run.map(Key::Run);
    let session = place.session.map(Key::Session);
    run.into_iter().chain(session).collect()
}

/// The book parts its timers at a place by the group of the place. It names no group.
impl Parted for Book {
    /// Lets go every timer whose set or end stands at a run or a session of the group.
    fn forget(&mut self, group: &Group) {
        let mut gone = BTreeSet::new();
        for key in group.keys() {
            if let Some(timers) = self.placed.get(&key) {
                gone.extend(timers.iter().copied());
            }
        }
        for timer in gone {
            self.let_go(timer);
        }
    }

    /// Whether a timer stands at the run or the session. It holds no agent.
    fn holds(&self, key: &Key) -> bool {
        self.placed.contains_key(key)
    }
}

/// What the book reads of the stored text of an event: the parts of its envelope and its data.
#[derive(Deserialize)]
struct StoredText {
    id: Uuid,
    at: Timestamp,
    run: Option<RunId>,
    agent: Option<AgentId>,
    session: Option<SessionId>,
    kind: String,
    data: serde_json::Value,
}

impl Projection for Book {
    fn name(&self) -> &'static str {
        "timers"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(record::KINDS)
    }

    /// Reads the event from its stored text, which holds it whole whether this build reads its
    /// kind or keeps it unread.
    fn apply(&mut self, event: &Stored) {
        self.take_text(event.text.get());
    }

    fn reset(&mut self) {
        *self = Self {
            bounded: self.bounded,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests;
