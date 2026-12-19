//! The scheduler of the daemon: the driver of the durable timers and Hive's own jobs
//! (`hive_orch::timers`, `hive_orch::jobs`), on a tick of the daemon of its own
//! (`docs/concepts/scheduler.md`).
//!
//! The book of the timers is one of the projections that the hub follows, rebuilt with the others
//! at every start, and so are the projections that the jobs read ([`follow`]). The tick waits for
//! what [`Scheduler::wait`] says, at most `LOOK_EVERY`, reads the clock once, and looks: the
//! batches of the look go to the keeper, as every write of the daemon does, and the asks of the
//! jobs go to [`Seams`], whose answer ends the firing ([`Scheduler::finish`]). The keeper's answer
//! to each batch goes back to [`Scheduler::written`]. An answer that is no commit stops the
//! scheduler, and the daemon opens it again before its next look, over the book that it reads
//! again from the log and with `jobs.toml` read again. Joining the tick to the daemon is the
//! contract change #336, in the name of the block of the daemon.
//!
//! Every job is off until `jobs.toml` in the home switches it on, so the scheduler of a home
//! without the file writes nothing. A file that does not read keeps every job off, and
//! [`Scheduler::unread`] says why, for the daemon to say once in its log.

use std::path::Path;

use hive_analyse::findings::analysed::Analysed;
use hive_core::clock::{Clock, Entropy};
use hive_core::id::{NodeId, SessionId, TurnId};
use hive_core::time::Timestamp;
use hive_orch::jobs::Jobs;
use hive_orch::jobs::retention::{self, Turns};
use hive_orch::jobs::settings::{FILE, Settings, Unread};
use hive_orch::timers::book::Book;
use hive_orch::timers::drive::{Answer, Ask, Driver, Looked, Outside, Pending, Stopped};
use hive_store::contract::{Appended, StoreError};
use hive_store::log::fold::Group;
use hive_store::log::follow::{Followers, Twice};

/// What the jobs ask outside the process, each the seam of the block that does it. The daemon
/// fills each when its block joins, and [`NotJoined`] answers each until then. Each ask is one
/// that is safe to do again, since a firing whose batch a crash lost is run again.
pub trait Seams: Send + Sync {
    /// Reads the limits of the accounts.
    fn limits(&self) -> Answer;
    /// Keeps the cache of a session warm with one cheap request.
    fn keep_warm(&self, session: SessionId) -> Answer;
    /// Writes the handoff of an idle session.
    fn handoff(&self, session: SessionId) -> Answer;
    /// Runs the analyser's pass over the runs that ended.
    fn analyse(&self) -> Answer;
    /// Rolls the steps of turns up into their summaries, through the keeper.
    fn roll_up(&self, turns: &[TurnId]) -> Answer;
}

/// The seams before any of their blocks has joined: each answers that it is not built, so each
/// firing that asks is idle.
#[derive(Clone, Copy, Debug, Default)]
pub struct NotJoined;

impl Seams for NotJoined {
    fn limits(&self) -> Answer {
        Answer::NotBuilt
    }

    fn keep_warm(&self, _session: SessionId) -> Answer {
        Answer::NotBuilt
    }

    fn handoff(&self, _session: SessionId) -> Answer {
        Answer::NotBuilt
    }

    fn analyse(&self) -> Answer {
        Answer::NotBuilt
    }

    fn roll_up(&self, _turns: &[TurnId]) -> Answer {
        Answer::NotBuilt
    }
}

/// Answers an ask through the seam of its work.
pub fn answer(ask: &Ask, seams: &dyn Seams) -> Answer {
    match ask {
        Ask::Limits => seams.limits(),
        Ask::KeepWarm(session) => seams.keep_warm(*session),
        Ask::Handoff(session) => seams.handoff(*session),
        Ask::Analyse => seams.analyse(),
        Ask::RollUp(turns) => seams.roll_up(turns),
    }
}

/// Adds to the projections that the hub follows those that the scheduler and its jobs read and
/// the hub does not follow already: the book of the timers, the runs analysed, and the turns of
/// retention once retention may run ([`retention::may_run`]). The tree, the activity and the cost,
/// which the jobs read too, the hub follows for its views. The book is the bounded one, parted by
/// the groups of the fold ([`Book::bounded`]): its timers at a place fold with their group, and so
/// do the turns of retention. The runs analysed fold with the group of their run.
pub fn follow(followers: &mut Followers) -> Result<(), Twice> {
    if followers.get::<Book>().is_none() {
        followers.add_parted(Book::bounded())?;
    }
    if followers.get::<Analysed>().is_none() {
        followers.add_parted(Analysed::default())?;
    }
    if retention::may_run() && followers.get::<Turns>().is_none() {
        followers.add_parted(Turns::default())?;
    }
    Ok(())
}

/// The scheduler of one daemon.
#[derive(Debug)]
pub struct Scheduler {
    driver: Driver,
    jobs: Jobs,
    unread: Option<Unread>,
}

impl Scheduler {
    /// The scheduler of a daemon that opened at `opened` on the node `node`, with the jobs that
    /// `jobs.toml` in `home` switches on.
    pub fn open(home: &Path, opened: Timestamp, node: NodeId) -> Self {
        let text = match std::fs::read_to_string(home.join(FILE)) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Unread::Text(error.to_string())),
        };
        let (settings, unread) = match text {
            Ok(text) => Settings::of_home(text.as_deref()),
            Err(unread) => (Settings::default(), Some(unread)),
        };
        Self {
            driver: Driver::new(opened, node),
            jobs: Jobs::of(&settings),
            unread,
        }
    }

    /// Why `jobs.toml` did not read, where it did not: every job is off.
    pub fn unread(&self) -> Option<&Unread> {
        self.unread.as_ref()
    }

    /// The jobs that are on.
    pub fn jobs(&self) -> &Jobs {
        &self.jobs
    }

    /// How long the tick waits before its next look at `now`.
    pub fn wait(&self, book: &Book, now: Timestamp) -> core::time::Duration {
        hive_orch::timers::plan::wait(book, now)
    }

    /// The look at `now`: the batches to hand to the keeper, and the firings that ask outside.
    pub fn look(
        &mut self,
        book: &Book,
        seen: &Followers,
        now: Timestamp,
        (clock, entropy): (&dyn Clock, &dyn Entropy),
    ) -> Result<Looked, Stopped> {
        self.driver
            .look(book, seen, &mut self.jobs, now, (clock, entropy))
    }

    /// The batch of a firing that asked outside, once its seam answered at `now`.
    pub fn finish(
        &mut self,
        outside: Outside,
        answer: Answer,
        seen: &Followers,
        now: Timestamp,
    ) -> Result<Pending, Stopped> {
        self.driver
            .finish(outside, answer, seen, &mut self.jobs, now)
    }

    /// Takes the keeper's answer to a batch.
    pub fn written(&mut self, answer: Result<Vec<Appended>, StoreError>) -> Result<(), Stopped> {
        self.driver.written(answer)
    }

    /// What the jobs that are on say of a group as it folds, read before the projections forget
    /// it: the daemon's fold asks it of each group and says each line once the group folded, so
    /// that what a job gives up with the group is never given up in silence.
    pub fn folding(&self, group: &Group, book: &Book, seen: &Followers) -> Vec<String> {
        self.jobs.folding(group, book, seen)
    }

    /// Whether the scheduler stopped: the daemon opens it again before its next look.
    pub fn stopped(&self) -> bool {
        self.driver.stopped()
    }
}

#[cfg(test)]
mod tests;
