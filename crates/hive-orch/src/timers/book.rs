//! The book of timers: the projection of the events of timers, and the only memory of them.
//!
//! It changes only by events that the store has committed, and it is rebuilt from the log at every
//! start of the daemon. What it holds does not depend on the order in which the events come: an
//! end that comes before its set ends the timer when the set comes, and of two ends of one timer
//! the earliest by its time, then by its id, is the one that counts. The other is counted apart in
//! [`Book::twice`], which a firing made twice with two ids would raise, and the seeded ids of a
//! firing ([`super::seed`]) keep at 0.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};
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

/// How a timer ended: the time of the event that ended it, its id, and what it said.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct End {
    /// The time of the event.
    pub at: Timestamp,
    /// The id of the event, by which two ends at one time are ordered.
    pub event: [u8; 16],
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
    twice: u64,
}

impl Book {
    /// An empty book, as before the first event.
    pub fn new() -> Self {
        Self::default()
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
        let (timer, fired) = match record {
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
                    if let Some((old, _)) = self.sets.insert(set.timer, (entry, event)) {
                        self.live.remove(&(old.due, set.timer));
                    }
                    if !self.ends.contains_key(&set.timer) {
                        self.live.insert((due, set.timer));
                    }
                }
                return;
            }
            Record::Fired(fired) => (fired.timer, Some(fired)),
            Record::Cancelled(cancelled) => (cancelled.timer, None),
        };
        let end = End { at, event, fired };
        match self.ends.get(&timer) {
            None => {
                self.ends.insert(timer, end);
                if let Some((entry, _)) = self.sets.get(&timer) {
                    self.live.remove(&(entry.due, timer));
                }
            }
            Some(kept) => {
                self.twice += 1;
                if end.order() < kept.order() {
                    self.ends.insert(timer, end);
                }
            }
        }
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

    /// The ends of timers past the first, which a firing or a cancelling made twice adds.
    pub fn twice(&self) -> u64 {
        self.twice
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
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests;
