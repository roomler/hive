//! What the driver asks of the jobs, and what a job gives back: the work of a firing, done inside
//! the process or asked of the daemon outside it.
//!
//! A job that a timer fires either is done at once, with the outcome and the texts of the events
//! that go into the batch of its firing, or asks the daemon for work outside the process ([`Ask`]),
//! which the daemon does through the seam of the block that owns that work and answers
//! ([`Answer`]). Work outside the process may be done again after a crash, since the firing is
//! written after the work: so each ask is one that is safe to do again.

use hive_core::id::{SessionId, TurnId};
use hive_core::time::Timestamp;
use hive_store::log::follow::Followers;

use super::book::Book;
use super::plan::{Firing, Want};
use super::record::{JobName, TimerOutcome};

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
    /// Run a pass of the analysis.
    Analyse,
    /// Roll up these turns.
    RollUp(Vec<TurnId>),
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
