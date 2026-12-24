//! What the driver asks of the jobs, and what a job gives back: the work of a firing, done inside
//! the process or asked of the daemon outside it.
//!
//! A job that a timer fires either is done at once, with the outcome and the texts of the events
//! that go into the batch of its firing, or asks the daemon for work outside the process ([`Ask`]),
//! which the daemon does through the seam of the block that owns that work and answers
//! ([`Answer`]). Work outside the process may be done again after a crash, since the firing is
//! written after the work: so each ask is one that is safe to do again.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::clock::{Clock, Entropy};
use hive_core::id::{NodeId, SessionId, TurnId};
use hive_core::time::Timestamp;
use hive_store::contract::{Appended, Refusal, StoreError};
use hive_store::log::follow::Followers;

use super::book::Book;
use super::plan::{self, Firing, Look, Step, Want, Wish};
use super::record::{JobName, Place, TimerId, TimerKey, TimerOutcome};
use super::when::Rule as _;
use super::write::{self, Batch, NotMade, Writing};

/// The jobs, as the driver sees them.
pub trait Runner {
    /// What each job wants of its timers at a look at `now`.
    fn wants(&self, book: &Book, seen: &Followers, now: Timestamp) -> Vec<(JobName, Want)>;

    /// Runs the job of a firing that begins at `now`.
    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run;

    /// Takes the answer of the daemon to what the job of a firing asked.
    fn finish(&mut self, firing: &Firing, answer: Answer, seen: &Followers, now: Timestamp)
    -> Done;
}

/// What the run of a job gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Run {
    /// The job is done.
    Done(Done),
    /// The job asks the daemon for work outside the process, and is done at its answer.
    Outside(Ask),
}

/// A job that is done: its outcome, and the stored texts of the events it writes into the batch
/// of its firing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Done {
    /// The outcome of the firing.
    pub outcome: TimerOutcome,
    /// The events of the job.
    pub texts: Vec<String>,
}

impl Done {
    /// A job that did nothing and writes nothing.
    pub fn idle() -> Self {
        Self {
            outcome: TimerOutcome::Idle,
            texts: Vec::new(),
        }
    }
}

/// Work outside the process that a job asks of the daemon. Each is safe to do again.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ask {
    /// Read the limits of the accounts.
    Limits,
    /// Keep the cache of a session warm.
    KeepWarm(SessionId),
    /// Hand off a session that is idle.
    Handoff(SessionId),
    /// Run the pass of the analysis over the run of the place of the firing.
    Analyse,
    /// Roll up these turns.
    RollUp(Vec<TurnId>),
    /// Run the pass of the optimizer that records proposals.
    Propose,
}

/// The answer of the daemon to an ask.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Answer {
    /// Done, with how many things it did; none is a job that found nothing to do.
    Done(u64),
    /// It failed, and why.
    Failed(String),
    /// The seam of the work has not joined in this build.
    NotBuilt,
}

impl Answer {
    /// The outcome of a firing that an answer ends: idle where nothing was done or the seam has
    /// not joined, ran where something was done, and failed where it failed.
    pub fn outcome(&self) -> TimerOutcome {
        match self {
            Self::Done(0) | Self::NotBuilt => TimerOutcome::Idle,
            Self::Done(_) => TimerOutcome::Ran,
            Self::Failed(_) => TimerOutcome::Failed,
        }
    }
}

/// Why the driver stopped. It takes nothing more until the daemon makes it again over a book read
/// again from the store.
#[derive(Debug)]
pub enum Stopped {
    /// The store failed: the batch may be held or not (B08's D22.1).
    Store(StoreError),
    /// The store refused a text of the batch, which is a fault of this build.
    Refused(Refusal),
    /// The text of an event was not made.
    NotMade(NotMade),
    /// The driver had stopped before.
    Before,
}

impl From<NotMade> for Stopped {
    fn from(not: NotMade) -> Self {
        Self::NotMade(not)
    }
}

/// A batch on its way to the store.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pending {
    /// The batch.
    pub batch: Batch,
}

/// A firing whose job asked for work outside the process, which the daemon answers through
/// [`Driver::finish`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Outside {
    /// The firing.
    pub firing: Firing,
    /// What its job asks.
    pub ask: Ask,
    /// When its job began.
    pub began: Timestamp,
    /// The next time of its job, where it comes again.
    pub next: Option<Timestamp>,
}

/// What a look gave.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Looked {
    /// The batches to append, in their order: the sets and the cancels first, then one for each
    /// firing whose job was done at once.
    pub batches: Vec<Pending>,
    /// The firings whose jobs ask for work outside the process.
    pub outside: Vec<Outside>,
}

/// The driver of the timers of one daemon. It turns a look into batches, and keeps the timers of
/// a batch that the book has not yet read in flight, where no later look touches them.
///
/// A timer is in the log before it is in memory: the driver changes no timer itself, and the book
/// changes only by the events that the store has committed. A timer leaves the flight when the
/// book holds what its batch did: a set timer once the book holds it, an ended one once the book
/// holds its end or no longer holds the timer, as a bounded book that let it go. An answer of the
/// store that is no commit stops the driver, since the outcome of a failed commit is unknown: the
/// daemon makes a driver again, over the book that it reads again from the log, before its next
/// look.
#[derive(Debug)]
pub struct Driver {
    opened: Timestamp,
    node: NodeId,
    ends: BTreeSet<TimerId>,
    sets: BTreeMap<TimerId, (JobName, Place, Option<TimerKey>)>,
    stopped: bool,
}

impl Driver {
    /// The driver of a daemon that opened at `opened`, on the node `node`.
    pub fn new(opened: Timestamp, node: NodeId) -> Self {
        Self {
            opened,
            node,
            ends: BTreeSet::new(),
            sets: BTreeMap::new(),
            stopped: false,
        }
    }

    /// The batches of a look at `now`: the sets and the cancels in one batch, drawn from the
    /// daemon's `clock` and `entropy`, then one batch for each firing whose job is done at once.
    /// A firing whose job asks for work outside is given back apart. A step that touches a timer
    /// in flight is left out.
    pub fn look(
        &mut self,
        book: &Book,
        seen: &Followers,
        runner: &mut dyn Runner,
        now: Timestamp,
        (clock, entropy): (&dyn Clock, &dyn Entropy),
    ) -> Result<Looked, Stopped> {
        if self.stopped {
            return Err(Stopped::Before);
        }
        self.ends
            .retain(|timer| book.entry(*timer).is_some() && !book.ended(*timer));
        self.sets
            .retain(|timer, _| book.entry(*timer).is_none() && !book.ended(*timer));
        let mut wants = runner.wants(book, seen, now);
        for (job, want) in &mut wants {
            let is_in_flight = |timer: &TimerId| {
                let entry = book.entry(*timer);
                entry.is_some_and(|entry| &entry.job == job && plan::is_the_one(entry))
            };
            // A job that runs has begun, also where the clock was set back behind its timer since.
            if let Want::Now(when) = want
                && self.ends.iter().any(is_in_flight)
            {
                *want = Want::Again(when.clone());
            }
        }
        let steps = plan::look(
            book,
            &wants,
            Look {
                now,
                opened: self.opened,
            },
        );
        let writing = Writing {
            node: self.node,
            at: now,
        };
        let mut first = Batch::default();
        let mut looked = Looked::default();
        for step in steps {
            match step {
                Step::Set { job, wish } => {
                    if self.wished(&job, &wish) {
                        continue;
                    }
                    let (timer, text) = write::set(writing, &job, &wish, clock, entropy)
                        .map_err(|not| self.stop(not.into()))?;
                    first.texts.push(text);
                    first.sets.push((timer, job, wish));
                }
                Step::Cancel { timer, job, why } => {
                    if self.in_flight(timer) {
                        continue;
                    }
                    let place = book
                        .entry(timer)
                        .map(|entry| entry.place)
                        .unwrap_or_default();
                    let text = write::cancelled(writing, (timer, &job, place), why, clock, entropy)
                        .map_err(|not| self.stop(not.into()))?;
                    first.texts.push(text);
                    first.ends.push(timer);
                }
                Step::Fire(firing) => {
                    if self.in_flight(firing.timer) {
                        continue;
                    }
                    let next = next(&wants, &firing.job, now);
                    match runner.run(&firing, seen, now) {
                        Run::Done(done) => {
                            let batch = write::firing(
                                writing,
                                &firing,
                                now,
                                (done.outcome, done.texts),
                                next,
                            )
                            .map_err(|not| self.stop(not.into()))?;
                            looked.batches.push(self.fly(batch));
                        }
                        Run::Outside(ask) => {
                            self.ends.insert(firing.timer);
                            looked.outside.push(Outside {
                                firing,
                                ask,
                                began: now,
                                next,
                            });
                        }
                    }
                }
            }
        }
        if !first.texts.is_empty() {
            looked.batches.insert(0, self.fly(first));
        }
        Ok(looked)
    }

    /// The batch of a firing whose job asked for work outside, once the daemon has its answer at
    /// `now`.
    pub fn finish(
        &mut self,
        outside: Outside,
        answer: Answer,
        seen: &Followers,
        runner: &mut dyn Runner,
        now: Timestamp,
    ) -> Result<Pending, Stopped> {
        if self.stopped {
            return Err(Stopped::Before);
        }
        let done = runner.finish(&outside.firing, answer, seen, now);
        // A clock moved back while the job asked outside gives a time before the job began; the
        // event of the firing is written at its beginning then, since no event ends before it
        // began.
        let writing = Writing {
            node: self.node,
            at: now.max(outside.began),
        };
        let batch = write::firing(
            writing,
            &outside.firing,
            outside.began,
            (done.outcome, done.texts),
            outside.next,
        )
        .map_err(|not| self.stop(not.into()))?;
        Ok(self.fly(batch))
    }

    /// Takes the answer of the store to a batch. A commit of every text leaves its timers in
    /// flight until the book has read them; anything else stops the driver.
    pub fn written(&mut self, answer: Result<Vec<Appended>, StoreError>) -> Result<(), Stopped> {
        if self.stopped {
            return Err(Stopped::Before);
        }
        let appended = answer.map_err(|error| self.stop(Stopped::Store(error)))?;
        if let Some(Appended::Refused(why)) = appended
            .into_iter()
            .find(|one| matches!(one, Appended::Refused(_)))
        {
            return Err(self.stop(Stopped::Refused(why)));
        }
        Ok(())
    }

    /// Whether the driver stopped.
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// The timers in flight, ended or set, in the order of their ids.
    pub fn in_flight_now(&self) -> Vec<TimerId> {
        let mut all: Vec<TimerId> = self.ends.iter().chain(self.sets.keys()).copied().collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Whether a timer is in flight.
    fn in_flight(&self, timer: TimerId) -> bool {
        self.ends.contains(&timer) || self.sets.contains_key(&timer)
    }

    /// Whether a timer of the job, at the place and key of the wish, is set in flight.
    fn wished(&self, job: &JobName, wish: &Wish) -> bool {
        self.sets
            .values()
            .any(|(of, place, key)| of == job && *place == wish.place && *key == wish.key)
    }

    /// Puts the timers of a batch in flight.
    fn fly(&mut self, batch: Batch) -> Pending {
        self.ends.extend(batch.ends.iter().copied());
        for (timer, job, wish) in &batch.sets {
            self.sets
                .insert(*timer, (job.clone(), wish.place, wish.key.clone()));
        }
        Pending { batch }
    }

    /// Stops the driver for a reason.
    fn stop(&mut self, why: Stopped) -> Stopped {
        self.stopped = true;
        why
    }
}

/// The next time of a job that comes again, after its firing began at `began`.
fn next(wants: &[(JobName, Want)], job: &JobName, began: Timestamp) -> Option<Timestamp> {
    wants
        .iter()
        .find(|(name, _)| name == job)
        .and_then(|(_, want)| match want {
            Want::Again(when) | Want::Now(when) => when.next_after(began),
            Want::Off | Want::These(_) => None,
        })
}

#[cfg(test)]
mod tests;
