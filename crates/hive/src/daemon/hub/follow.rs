//! The catch up of the projections with what a job of the writer kept, with the hub free.
//!
//! Once a job is kept, the projections take what it wrote before the hub goes on with what the job
//! gave: a read that follows the answer sees it. What the job wrote is read ahead (`ahead.rs`), and a
//! hook of a session that folded has its job bring the session back (`fold::Back::door`). But some
//! catch ups read far more than the job wrote:
//!
//! - A hook is handed right before a step of the fold, or while one works, and the step folds its very
//!   session. Its job found the session whole in memory, so the catch up brings it back, and reads
//!   each of its events: 2.0 to 4.1 s for a session of 40,009 events on Linux under load.
//! - An event that comes again makes a projection take its group from the log once more, or the whole
//!   log where the group cannot be told (`hive_store::log::follow`).
//! - A catch up after one that failed takes the whole log.
//!
//! So a catch up after a kept job has three parts, as a step of the fold has ([`with_the_turn_kept`]):
//! the first takes what it reads of the hub ([`Following`]), the one between takes the log into the
//! projections with the hub free, and the last goes on under the lock of the hub with what the job
//! gave ([`with_the_log_followed`]). It has the turn at the projections for all of it, so nobody finds
//! the projections and the rows of the folded groups apart: whoever needs them waits for the turn, and
//! a hook that comes meanwhile is handed to the writer. The rows that wait for the writer of a group
//! that came back go in the same part as the group comes, so that no job writes them, whatever
//! becomes of the last part. The sums of what was spent (`placing/kept.rs`) are brought up in the hold in
//! which the projections take the log ([`Followed::of`]), so no fold comes between the two.
//!
//! A hub that writes its store itself, as at the start, has nobody beside it, and catches up under its
//! one lock (`Hub::follow_kept`).

use core::ops::ControlFlow;
use std::sync::{Arc, Mutex};

use hive_core::id::RunId;
use hive_store::contract::{Position, Reader, Store, StoreError};
use hive_store::log::fold::Mark;
use hive_store::log::follow::Followers;

#[cfg(test)]
use super::fold::{Between, Place};
use super::fold::{Joined, with_parts};
use super::spawned::Sums;
use super::turn::with_the_turn_kept;
use super::{Along, Hub, Inbox, Kept, lock, one_of, settled};
use crate::daemon::ahead::{Ahead, Pages};
use crate::daemon::placing::kept::Moved;

/// What a catch up reads of the hub, taken under its lock.
struct Following {
    projections: Arc<Mutex<Followers>>,
    /// The log, on a reader that no call of the hub reads on.
    log: Arc<dyn Reader + Send + Sync>,
    ahead: Arc<Ahead>,
    /// The end of the log as it was read ahead, where it was.
    through: Option<Position>,
    /// The rows of the folded groups, where the hub folds.
    folded: Option<(Arc<Joined>, Mark)>,
    /// What brings the sums of what was spent up to the projections, where the hub places workers.
    sums: Option<Sums>,
    #[cfg(test)]
    between: Option<Between>,
}

/// What a catch up did, for the part of it that is the hub's ([`Hub::followed`]).
pub(super) struct Followed {
    /// The groups that came back, or why the projections did not take the log, which leaves them
    /// reset.
    pub(super) back: Result<Vec<RunId>, StoreError>,
    /// Where the projections stand.
    pub(super) reached: Option<Position>,
}

/// Brings `followers` up to the log on `reader`, through the net of the fold where the hub folds, whose
/// groups brought back come with their parts, before the projections hear the end of the bring-back,
/// once. It gives the groups that came back.
pub(super) fn takes_the_log(
    followers: &mut Followers,
    reader: &dyn Reader,
    folded: Option<(&Joined, &Mark)>,
) -> Result<Vec<RunId>, StoreError> {
    match folded {
        Some((rows, mark)) => (followers.catch_up_folded_then(reader, rows, |all, brought| {
            with_parts(all, reader, rows, mark, brought)
        }))
        .map(|caught| caught.back),
        None => followers.catch_up(reader).map(|_| Vec::new()),
    }
}

impl Followed {
    /// What becomes of `followers` once they took the log, whichever way they did, in the same hold of
    /// them: what they took of the sessions with no end is settled against their tree, and the sums of what
    /// was spent are brought up to them, with the groups `back` that came back, by the log on `log`.
    pub(super) fn of(
        followers: &Followers,
        back: Result<Vec<RunId>, StoreError>,
        sums: Option<&Sums>,
        log: &dyn Reader,
    ) -> Self {
        settled(followers);
        if back.as_ref().is_ok_and(|back| !back.is_empty()) {
            one_of::<Moved>(followers).came_back();
        }
        if let Some(sums) = sums {
            sums.keep_up(followers, log);
        }
        Self {
            back,
            reached: followers.at().copied(),
        }
    }
}

impl Following {
    /// Takes the log into the projections, with the turn at them and with no lock of the hub.
    fn run(self) -> Followed {
        #[cfg(test)]
        if let Some(between) = &self.between {
            between(Place::Follows);
        }
        let pages = (self.through)
            .map(|through| Pages::new(self.log.as_ref(), self.ahead.as_ref(), through));
        let reader: &dyn Reader = match &pages {
            Some(pages) => pages,
            None => self.log.as_ref(),
        };
        let folded = (self.folded.as_ref()).map(|(rows, mark)| (rows.as_ref(), mark));
        let followed = {
            let mut followers = lock(&self.projections);
            let back = takes_the_log(&mut followers, reader, folded);
            Followed::of(&followers, back, self.sums.as_ref(), self.log.as_ref())
        };
        if let (Ok(back), Some((rows, _))) = (&followed.back, folded) {
            rows.let_go(back);
        }
        #[cfg(test)]
        if let Some(between) = &self.between {
            between(Place::Followed);
        }
        followed
    }
}

/// What holds what became of one job, or of several.
pub trait Keeps {
    /// Gives each to `each`.
    fn each(&mut self, each: &mut dyn FnMut(&mut Kept));
}

impl Keeps for Kept {
    fn each(&mut self, each: &mut dyn FnMut(&mut Kept)) {
        each(self);
    }
}

/// Runs `call` on the hub under its lock with what became of the jobs in `kept`, once the
/// projections caught up with what they wrote, with the hub free for that (the module doc).
pub fn with_the_log_followed<S, K, T>(
    hub: &Mutex<Hub<S>>,
    mut kept: K,
    call: impl FnOnce(&mut Hub<S>, K) -> T,
) -> T
where
    S: Store + 'static,
    S::Reader: Reader + Send + Sync,
    K: Keeps,
{
    // What was read ahead for the last of them holds what each wrote. Where the read for one of them
    // failed, what was read for the others may end before its events, and the store is read to its end.
    let (mut wrote, mut through, mut whole) = (false, None, false);
    kept.each(&mut |kept| {
        wrote |= kept.0.is_ok();
        let read = kept.1.as_ref().and_then(|along| along.through);
        whole |= kept.0.is_ok() && read.is_none();
        if read.map(|at| at.change()) > through.map(|at: Position| at.change()) {
            through = read;
        }
    });
    let through = through.filter(|_| !whole);
    with_the_turn_kept(
        hub,
        |hub| ControlFlow::Continue(wrote.then(|| hub.following(through)).flatten()),
        |following| following.map(Following::run),
        |hub, followed| {
            if let Some(followed) = followed {
                hub.followed(followed);
                kept.each(&mut |kept| {
                    if kept.0.is_ok() {
                        kept.1.get_or_insert_with(Along::default).followed = true;
                    }
                });
            }
            call(hub, kept)
        },
    )
}

impl<S: Store + 'static> Hub<S>
where
    S::Reader: Reader + Send + Sync,
{
    /// What a catch up reads of the hub with what was read ahead up to `through`, or `None` where the
    /// hub writes its store itself.
    fn following(&self, through: Option<Position>) -> Option<Following> {
        if !self.turn.has_jobs_apart() {
            return None;
        }
        self.has_the_turn();
        let fold = self.fold.as_ref();
        Some(Following {
            projections: Arc::clone(&self.followers),
            log: fold.map_or_else(|| Arc::clone(&self.apart), |fold| Arc::clone(&fold.log)),
            ahead: Arc::clone(&self.ahead),
            through,
            folded: fold.map(|fold| (Arc::clone(&fold.joined), fold.mark)),
            sums: self.sums(),
            #[cfg(test)]
            between: fold.and_then(|fold| fold.between.clone()),
        })
    }

    /// Takes what a catch up did into the hub: keeps what became of it, removes the rows of the groups
    /// that came back, has a confirmation of the standing rules hold, wakes the live streams to what the
    /// log holds now, and hands the answers that it says are to be given to their sessions.
    pub(super) fn followed(&mut self, followed: Followed) {
        let Followed { back, reached } = followed;
        self.ahead.stands(reached.as_ref());
        let mut brought = Vec::new();
        self.record_fold(back.map(|back| brought = back));
        self.unfold_back(&brought);
        // A confirmation of the standing rules, and a lapse of one, holds from here.
        let given = one_of::<Inbox>(&self.projections()).confirmed(self.installation.node);
        if self.confirming.take(given) {
            self.came_for_the_rules();
        }
        // The live streams wake to what the log holds now.
        if let Some(reached) = reached {
            // The day of a session that nothing sees runs from here (`unseen.rs`).
            self.unseen.took(self.clock.now(), reached.change());
            self.growth.grew(reached);
        }
        self.give_answers(false);
    }
}
