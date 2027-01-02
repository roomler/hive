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
//!
//! The person starts a job by hand with `hive jobs run`, which leaves a mark in the home
//! ([`started`]). Each look reads the marks: the job wants its timer now, and the mark goes once the
//! book shows that timer. So a stop in between loses no start and makes no second one. A mark of a job
//! that was off when `jobs.toml` was read last has the file read again, since the person may have
//! switched the job on since. Where it has the job on, all of the file counts from then on. Where it
//! has not, the jobs stay as they are, and the mark goes at the next look. While the file does not
//! read, such a mark waits.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_analyse::findings::analysed::Analysed;
use hive_core::clock::{Clock, Entropy};
use hive_core::id::{NodeId, SessionId, TurnId};
use hive_core::time::Timestamp;
use hive_orch::jobs::retention::{self, Turns};
use hive_orch::jobs::settings::{FILE, Settings, Unread};
use hive_orch::jobs::{Jobs, NotStarted, proposals};
use hive_orch::timers::book::Book;
use hive_orch::timers::drive::{Answer, Ask, Driver, Looked, Outside, Pending, Stopped};
use hive_orch::timers::record::{JobName, Place};
use hive_store::contract::{Appended, StoreError};
use hive_store::log::fold::Group;
use hive_store::log::follow::{Followers, Twice};

pub mod started;

/// What the jobs ask outside the process, each the seam of the block that does it. The daemon
/// fills each when its block joins, and [`NotJoined`] answers each until then. Each ask is one
/// that is safe to do again, since a firing whose batch a crash lost is run again.
///
/// None has an answer of its own here: a part that puts its seams over those of the others hands each ask
/// on, and one that it forgot would take the work of another part away with no word.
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
    /// Runs the pass of the optimizer and answers how many proposals it recorded.
    fn propose(&self) -> Answer;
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

    fn propose(&self) -> Answer {
        Answer::NotBuilt
    }
}

/// The jobs that a person can start by hand and whose seam the daemon fills. Whoever joins a seam of
/// one adds it here. Until then `hive jobs run` does not start it.
pub const JOINED: &[&str] = &[proposals::NAME];

/// Answers an ask through the seam of its work.
pub fn answer(ask: &Ask, seams: &dyn Seams) -> Answer {
    match ask {
        Ask::Limits => seams.limits(),
        Ask::KeepWarm(session) => seams.keep_warm(*session),
        Ask::Handoff(session) => seams.handoff(*session),
        Ask::Analyse => seams.analyse(),
        Ask::RollUp(turns) => seams.roll_up(turns),
        Ask::Propose => seams.propose(),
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
    home: PathBuf,
    driver: Driver,
    jobs: Jobs,
    /// The names of [`JOINED`], or others in a test.
    joined: &'static [&'static str],
    /// The marks whose jobs waited for their timer at the last look.
    waited: BTreeSet<JobName>,
    /// The marks whose jobs `jobs.toml` had off at the last look, for the first time.
    doubted: BTreeSet<JobName>,
    /// The marks that were taken and could not be removed: none of them starts its job again.
    stuck: BTreeSet<JobName>,
    unread: Option<Unread>,
    /// What the person is to be told, and was not yet.
    news: Vec<String>,
}

/// The jobs that `jobs.toml` in `home` switches on, in a build that joined the seams of `joined`.
fn read(home: &Path, joined: &[&str]) -> Result<Jobs, Unread> {
    let text = match std::fs::read_to_string(home.join(FILE)) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(Unread::Text(error.to_string())),
    };
    let (mut settings, unread) = Settings::of_home(text.as_deref());
    settings.proposals.on &= joined.contains(&proposals::NAME);
    unread.map_or_else(|| Ok(Jobs::of(&settings)), Err)
}

impl Scheduler {
    /// The scheduler of a daemon that opened at `opened` on the node `node`, with the jobs that
    /// `jobs.toml` in `home` switches on.
    pub fn open(home: &Path, opened: Timestamp, node: NodeId) -> Self {
        Self::with(home, opened, node, JOINED)
    }

    /// The same in a build that joined the seams of `joined`.
    fn with(home: &Path, opened: Timestamp, node: NodeId, joined: &'static [&'static str]) -> Self {
        let (jobs, unread) = match read(home, joined) {
            Ok(jobs) => (jobs, None),
            Err(unread) => (Jobs::of(&Settings::default()), Some(unread)),
        };
        Self {
            home: home.to_owned(),
            driver: Driver::new(opened, node),
            jobs,
            joined,
            waited: BTreeSet::new(),
            doubted: BTreeSet::new(),
            stuck: BTreeSet::new(),
            unread,
            news: Vec::new(),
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
        self.read_the_marks(book, now);
        self.driver
            .look(book, seen, &mut self.jobs, now, (clock, entropy))
    }

    /// Tells the jobs which of them were started by hand and have no timer for it yet, and removes the
    /// marks of the others: those whose timer is due or fires, and those that cannot be started.
    fn read_the_marks(&mut self, book: &Book, now: Timestamp) {
        let has_begun = |name: &JobName| {
            let timer = book.of(name, &Place::default(), None);
            let entry = timer.and_then(|timer| book.entry(timer));
            entry.is_some_and(|entry| entry.due <= now)
        };
        let (mut marked, mut waits) = (Vec::new(), BTreeSet::new());
        for name in self.jobs.all() {
            match started::stands(&self.home, &name) {
                Ok(true) => marked.push(name),
                Ok(false) => {
                    self.stuck.remove(&name);
                    self.doubted.remove(&name);
                }
                // Nobody can say whether it stands still. One that waited waits on, and once its job
                // begins, it starts nothing more.
                Err(_) if !self.waited.contains(&name) => {}
                Err(_) if has_begun(&name) => {
                    self.stuck.insert(name);
                }
                Err(_) => {
                    waits.insert(name);
                }
            }
        }
        let is_unread = self.reads_again(&marked);
        for name in marked {
            if self.jobs.startable(&name) == Err(NotStarted::Off) {
                // A file that is being saved may be empty or away for a moment, so it is asked twice.
                let is_stuck = self.stuck.contains(&name);
                if is_unread || (!is_stuck && self.doubted.insert(name.clone())) {
                    continue;
                }
            } else {
                self.doubted.remove(&name);
            }
            let is_free = !has_begun(&name) && !self.stuck.contains(&name);
            if is_free && self.jobs.startable(&name).is_ok() {
                waits.insert(name);
                continue;
            }
            match started::remove(&self.home, &name) {
                Ok(()) => {
                    self.stuck.remove(&name);
                    if self.doubted.remove(&name) {
                        self.news.push(format!(
                            "the job {name} was not started by hand: it is off, by {FILE} or in this build."
                        ));
                    }
                }
                Err(error) => {
                    if self.stuck.insert(name.clone()) {
                        self.news.push(format!(
                            "the mark {}/{name} in the home does not go: {error}. Each start of the daemon starts the job once more until it does.",
                            started::FOLDER
                        ));
                    }
                }
            }
        }
        self.waited.clone_from(&waits);
        self.jobs.start(waits);
    }

    /// Reads `jobs.toml` again where a job of these marks is off, and takes the new reading where it has
    /// such a job on. Otherwise the jobs stay as they are. It says whether the file did not read.
    fn reads_again(&mut self, marked: &[JobName]) -> bool {
        let is_off = |name: &&JobName| self.jobs.startable(name) == Err(NotStarted::Off);
        let mut off = marked.iter().filter(is_off).peekable();
        if off.peek().is_none() {
            return false;
        }
        match read(&self.home, self.joined) {
            Ok(jobs) => {
                if off.any(|name| jobs.startable(name).is_ok()) {
                    (self.jobs, self.unread) = (jobs, None);
                }
                false
            }
            Err(_) => true,
        }
    }

    /// What the person is to be told since the last time that this was asked, a line for each thing.
    pub fn news(&mut self) -> Vec<String> {
        std::mem::take(&mut self.news)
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
