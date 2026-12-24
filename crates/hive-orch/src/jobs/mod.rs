//! Hive's own jobs: the work that the daemon does at its times, on the durable timers of
//! [`crate::timers`] (`docs/concepts/scheduler.md`, What the scheduler also runs).
//!
//! A job says what it wants of its timers at each look ([`Job::want`]) and what it does when one
//! fires ([`Job::run`]). It reads what the daemon has seen, through the projections that the
//! daemon follows, and no clock: it is given the time of the look. What a job writes goes into the
//! batch of its firing. What it does outside the process it asks of the daemon ([`Ask`]), which
//! does it through the seam of the block that owns that work, and gives the answer back
//! ([`Job::finish`]); so what a job does outside may be done again after a crash, and each ask is
//! one that is safe to do again. No job calls a model.
//!
//! Every job is off until the person switches it on in the settings of the jobs ([`settings`]),
//! and a job whose seam has not joined answers its firings with nothing done. A job that is off
//! wants no timer, so each of its live timers is cancelled as `off` at the next look.
//!
//! A job that comes at the times of a rule ([`Want::Again`]) can be started by hand as well: it then
//! wants its timer now ([`Jobs::start`]), and fires as it does at its times. A job that watches runs or
//! sessions has a timer for each of them and starts by itself alone. No job that is off is started.

pub mod analysis;
pub mod cache;
pub mod handoff;
pub mod keepalive;
pub mod limits;
pub mod proposals;
pub mod retention;
pub mod settings;

use std::collections::BTreeSet;

use hive_core::time::Timestamp;
use hive_store::log::fold::Group;
use hive_store::log::follow::Followers;

use crate::timers::book::Book;
use crate::timers::drive::{Answer, Ask, Done, Run, Runner};
use crate::timers::plan::{Firing, Want};
use crate::timers::record::JobName;

use self::settings::{Settings, Unread};

/// One of Hive's own jobs.
pub trait Job: Send {
    /// Its name, which its timers carry.
    fn name(&self) -> JobName;

    /// What it wants of its timers at a look at `now`.
    fn want(&self, book: &Book, seen: &Followers, now: Timestamp) -> Want;

    /// Whether the person can start it by hand: it wants one timer, at the times of a rule. No by
    /// default.
    fn by_hand(&self) -> bool {
        false
    }

    /// What it does when a timer of it fires, at `now`.
    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run;

    /// What it makes of the answer to what it asked: by default, the outcome of the answer and
    /// no event.
    fn finish(
        &mut self,
        firing: &Firing,
        answer: Answer,
        seen: &Followers,
        now: Timestamp,
    ) -> Done {
        let _ = (firing, seen, now);
        Done {
            outcome: answer.outcome(),
            texts: Vec::new(),
        }
    }

    /// What it says of a group as the group folds (`hive_store::log::fold`), read before the
    /// projections forget it: a line for each thing of the group that it gives up, so that
    /// nothing is given up in silence. None by default.
    fn folding(&self, group: &Group, book: &Book, seen: &Followers) -> Vec<String> {
        let _ = (group, book, seen);
        Vec::new()
    }
}

/// The jobs of this build under the settings of a home: those that are on, and the names of
/// those that are off.
#[derive(Default)]
pub struct Jobs {
    on: Vec<Box<dyn Job>>,
    off: Vec<JobName>,
    /// Those that were started by hand and whose timer the book does not show yet.
    started: BTreeSet<JobName>,
}

/// Why a job cannot be started by hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotStarted {
    /// This build has no such job.
    Unknown,
    /// It is off, by `jobs.toml` or in this build.
    Off,
    /// It watches runs or sessions, and fires for each of them by itself.
    ByItself,
}

impl Jobs {
    /// The jobs of the settings. A setting that does not read keeps its job off, as a file that
    /// does not read keeps every job off ([`Settings::of_home`]).
    pub fn of(settings: &Settings) -> Self {
        let mut jobs = Self::default();
        jobs.add(limits::NAME, settings.limits.on, || {
            limits::Limits::of(settings)
        });
        // Retention is off until this build reads the kind of the summary, whatever the settings.
        let rolls_up = settings.retention.on && retention::may_run();
        jobs.add(retention::NAME, rolls_up, || {
            retention::Retention::of(settings)
        });
        jobs.add(analysis::NAME, settings.analysis.on, || {
            Ok(analysis::Analysis)
        });
        jobs.add(cache::NAME, settings.cache.on, || {
            Ok(cache::Cache::of(settings))
        });
        jobs.add(handoff::NAME, settings.handoff.on, || {
            handoff::Handoff::of(settings)
        });
        jobs.add(proposals::NAME, settings.proposals.on, || {
            proposals::Proposals::of(settings)
        });
        jobs
    }

    /// The names of all jobs of this build, those that are on first.
    pub fn all(&self) -> Vec<JobName> {
        self.names().into_iter().chain(self.off.clone()).collect()
    }

    /// Whether the person can start a job by hand.
    pub fn startable(&self, name: &JobName) -> Result<(), NotStarted> {
        if self.off.contains(name) {
            return Err(NotStarted::Off);
        }
        let mut on = self.on.iter();
        let job = on.find(|job| &job.name() == name);
        match job.ok_or(NotStarted::Unknown)?.by_hand() {
            true => Ok(()),
            false => Err(NotStarted::ByItself),
        }
    }

    /// The jobs that the person started by hand and that have not fired since, in place of those that
    /// were told before: each wants its timer now. One that cannot be started is left out.
    pub fn start(&mut self, names: BTreeSet<JobName>) {
        self.started = names;
        let kept: Vec<JobName> = (self.started.iter())
            .filter(|name| self.startable(name).is_ok())
            .cloned()
            .collect();
        self.started = kept.into_iter().collect();
    }

    /// Adds a job where it is on and its settings read, and its name to those that are off
    /// otherwise.
    fn add<J: Job + 'static>(
        &mut self,
        name: &str,
        on: bool,
        make: impl FnOnce() -> Result<J, Unread>,
    ) {
        match on.then(make) {
            Some(Ok(job)) => self.on.push(Box::new(job)),
            _ => self.off.extend(name.parse::<JobName>().ok()),
        }
    }

    /// The names of the jobs that are on.
    pub fn names(&self) -> Vec<JobName> {
        self.on.iter().map(|job| job.name()).collect()
    }

    /// What the jobs that are on say of a group as it folds, each line in the order of the jobs:
    /// the report of the fold, which the daemon says once the group folded.
    pub fn folding(&self, group: &Group, book: &Book, seen: &Followers) -> Vec<String> {
        self.on
            .iter()
            .flat_map(|job| job.folding(group, book, seen))
            .collect()
    }

    /// The job of a name, where it is on.
    fn job(&mut self, name: &JobName) -> Option<&mut Box<dyn Job>> {
        self.on.iter_mut().find(|job| &job.name() == name)
    }
}

impl core::fmt::Debug for Jobs {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Jobs")
            .field("on", &self.names())
            .field("off", &self.off)
            .finish()
    }
}

impl Runner for Jobs {
    /// What each job that is on wants, and `off` for each job that is off.
    fn wants(&self, book: &Book, seen: &Followers, now: Timestamp) -> Vec<(JobName, Want)> {
        let on = self
            .on
            .iter()
            .map(|job| (job.name(), job.want(book, seen, now)))
            .map(|(name, want)| match want {
                Want::Again(when) if self.started.contains(&name) => (name, Want::Now(when)),
                want => (name, want),
            });
        let off = self.off.iter().map(|name| (name.clone(), Want::Off));
        on.chain(off).collect()
    }

    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        match self.job(&firing.job) {
            Some(job) => job.run(firing, seen, now),
            // A timer of a job that is off or that this build does not have is cancelled at the
            // look and never fires; one that comes here does nothing.
            None => Run::Done(Done::idle()),
        }
    }

    fn finish(
        &mut self,
        firing: &Firing,
        answer: Answer,
        seen: &Followers,
        now: Timestamp,
    ) -> Done {
        match self.job(&firing.job) {
            Some(job) => job.finish(firing, answer, seen, now),
            None => Done::idle(),
        }
    }
}

/// The run of a job that asks the daemon for work outside the process.
pub fn ask(what: Ask) -> Run {
    Run::Outside(what)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod watch_tests;
