//! What becomes of a session that Hive launched, that it holds no more and of which the log holds no end
//! (`unseen.rs`, A session that Hive launched).
//!
//! The tick of the ends finds those of them that nothing saw for as long as it waits for any session. What is left to ask
//! is whether the session is over at all, or was taken up again by hand and runs where Hive does not see it. That is asked
//! beside the lock of the hub, since the hooks wait for that lock: the home is looked at, and the events of the session are
//! read, which can be many. So the tick takes three steps:
//!
//! - under the lock it takes along which of them are due ([`Hub::asks_of_the_launched`]), each with its last sign of life;
//! - beside it the launches are asked which of these Hive let go, with one look into the folder of the sessions, and then
//!   the log what it says of the first of those ([`Asks::run`]). What the launches say is asked anew at each tick, and what
//!   the log says holds until the next event of the session;
//! - under the lock again that answer counts only where the session stands as it stood when the read began, with
//!   the same last sign of life and no event since ([`Hub::lose_let_go`]). Otherwise a later tick asks again.
//!
//! The events of one session at most are read in a tick, whatever came of the read. The next tick begins behind that
//! session, so one of which the log does not read, or that never stands still, does not stand before the others.

use core::num::NonZeroUsize;
use std::collections::BTreeSet;
use std::sync::Arc;

use hive_core::event::{Kind as _, ReadEvent, Source, session};
use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use hive_store::contract::{Entry, ReadError, Reader, Scope, Store, Stored};
use hive_store::sqlite::damaged::stands_for_a_row;

use super::{Hub, Waiting, judged, lock, one_of, tree_of};
use crate::daemon::ruled::Launches;
use crate::daemon::unseen::{Fate, Unended};

/// The events of a session that one read of the log gives.
const PAGE: NonZeroUsize = NonZeroUsize::new(1000).expect("1000 is not zero");

/// Those of `sessions` that Hive let go, as its home shows: the part says what it holds, and neither holds the session nor
/// launches it, and the folder of the session is there, in the folder of them all, and keeps nothing of it. There is none
/// while nobody says what Hive holds, as before the part runs.
pub(super) fn let_go(
    launches: &dyn Launches,
    sessions: impl IntoIterator<Item = SessionId>,
) -> BTreeSet<SessionId> {
    let Some(has) = has(launches) else {
        return BTreeSet::new();
    };
    let left = sessions.into_iter().filter(|one| !has.contains(one));
    let left: BTreeSet<SessionId> = left.collect();
    if left.is_empty() || !launches.are_kept() {
        return BTreeSet::new();
    }
    launches.nothing_kept_of(&left)
}

/// The launched sessions that Hive has now: those that the part holds in its memory, whatever the files of the home say, and
/// those whose launch is under way. `None` while nobody says it. Those under way are asked first, so that one of which the
/// launch is over by the second question is among those held.
fn has(launches: &dyn Launches) -> Option<BTreeSet<SessionId>> {
    let beginning = launches.beginning().into_keys();
    Some(launches.holds()?.into_iter().chain(beginning).collect())
}

/// What the events of a session of which no end stands say of whether it went on after one.
#[derive(Default)]
struct WentOn {
    /// It did, or it may have.
    says: bool,
    /// An end of it is lost, or an event that may have been one.
    ended: bool,
    /// So it is, and with it the time at which the session ended.
    ended_somewhen: bool,
}

impl WentOn {
    /// Whether `log` shows that `session`, whose last sign of life is at `last`, went on after an end of it.
    fn of(log: &dyn Reader, session: SessionId, last: Timestamp) -> Result<bool, ReadError> {
        let (mut went_on, mut after) = (Self::default(), None);
        loop {
            let page = log.read(&Scope::Session(session), after.as_ref(), PAGE)?;
            (page.entries.iter())
                .filter_map(Entry::event)
                .for_each(|stored| went_on.takes(stored, last));
            if went_on.says || !page.more || page.until.is_none() || page.until == after {
                return Ok(went_on.says);
            }
            after = page.until;
        }
    }

    /// Takes the next event of the session. An end that this build reads does not stand, or nobody would ask. Of one that a
    /// later build wrote nobody here knows what it says. A resume says it by its kind alone, whoever wrote it.
    ///
    /// A lost event of which the kind is lost too may have been an end, and one behind a lost end may have been the resume.
    /// So it counts as an end, and where its time is lost as well it counts as one that came after the lost end before it.
    fn takes(&mut self, stored: &Stored, last: Timestamp) {
        let stated = &stored.stated;
        let lost = match &stored.event {
            ReadEvent::Read(_) => false,
            ReadEvent::Unread(_) => stands_for_a_row(&stored.text),
        };
        let kind = stated.kind.as_ref().map(|kind| kind.as_str());
        let is_end = kind.map_or(lost, |kind| kind == session::Ended::NAME);
        // What Hive wrote is no sign that the harness went on, where its kind says that it was no resume.
        let by_hive = kind.is_some() && stated.source == Some(Source::Hive);
        let is_behind = self.ended_somewhen || (self.ended && lost && stated.at.is_none());
        self.says |= kind == Some(session::Resumed::NAME)
            || (is_end && !lost)
            || (is_end && stated.at.is_some_and(|ended| last > ended))
            || (is_behind && !by_hive);
        self.ended |= is_end;
        self.ended_somewhen |= is_end && stated.at.is_none();
    }
}

/// A launched session that nothing sees, as a tick found it, with its last sign of life.
type Found = (SessionId, Timestamp);

/// What the hub keeps of the launched sessions that nothing sees.
#[derive(Default, Debug)]
pub(super) struct DueLaunched {
    /// Those that the last tick found, in the order of their ids.
    pub found: Vec<Found>,
    /// The one of which the events were read last.
    read: Option<SessionId>,
}

/// What a tick asks beside the lock of the hub (the module doc).
pub struct Asks {
    launches: Arc<dyn Launches>,
    log: Arc<dyn Reader + Send + Sync>,
    /// The sessions that are due, the one that is read before the others first.
    due: Vec<Found>,
}

/// What the log said of a session that Hive let go.
pub struct Said {
    of: Found,
    /// Whether it went on after an end, or `None` where the log did not read.
    went_on: Option<bool>,
}

impl Asks {
    /// Asks which of the sessions Hive let go, and the log of the first of them. `None` where it let none go.
    pub fn run(&self) -> Option<Said> {
        let let_go = let_go(
            &*self.launches,
            self.due.iter().map(|(session, _)| *session),
        );
        let of = *(self.due.iter()).find(|(session, _)| let_go.contains(session))?;
        let went_on = WentOn::of(&*self.log, of.0, of.1).ok();
        Some(Said { of, went_on })
    }
}

impl<S: Store> Hub<S>
where
    S::Reader: Reader + Send + Sync,
{
    /// What the tick asks beside the lock of the hub of the launched sessions that [`Hub::lose_quiet`] found last, or `None`
    /// where it found none (the module doc).
    pub fn asks_of_the_launched(&mut self) -> Option<Asks> {
        let mut due = core::mem::take(&mut self.launched.found);
        let launches = self.launches.now().filter(|_| !due.is_empty())?;
        let read = self.launched.read;
        let next = due.partition_point(|(session, _)| Some(*session) <= read);
        due.rotate_left(next);
        Some(Asks {
            launches,
            log: self.reader_apart(),
            due,
        })
    }

    /// Takes what the log `said` of a launched session. It ends it at its last sign of life, or it leaves the sessions due
    /// where the log shows that it went on after an end. It stays due where the log did not read, where anything of it
    /// changed since the look for the due, and where Hive has it again. It gives the wait for the job, as [`Hub::lose_quiet`] does.
    pub fn lose_let_go(&mut self, said: Said) -> Option<Waiting> {
        let (session, last) = said.of;
        self.launched.read = Some(session);
        let went_on = said.went_on?;
        let as_it_stood = {
            let followers = self.projections();
            // An event since the look for the due makes another fate of it.
            let of = (one_of::<Unended>(&followers), self.unseen.read());
            let (tree, watch, now) = (tree_of(&followers), lock(&self.watch), self.clock.now());
            judged(tree, of, &self.quiet, &watch, session, now) == Fate::Launched(last)
        };
        if !as_it_stood || has(&*self.launches.now()?)?.contains(&session) {
            return None;
        }
        if went_on {
            self.unseen.let_go(session);
            return None;
        }
        self.lose(vec![(session, last)])
    }
}
