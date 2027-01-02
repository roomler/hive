//! Holds the order of the locks that `turn.rs` states, in a debug build: what this thread has of them stands in a
//! list of its own, and a lock that is taken, or waited for, out of the order panics at that place. So every test of
//! the daemon that comes by such a place is red for it, also where no other thread is there to stand still with.
//!
//! It sees what the hub module takes by its one way to take a lock ([`super::lock`]), and the turn at the
//! projections. The name of what a lock holds says its place in the order, and a lock that is not named is one of the
//! small ones, which are held for a moment. So a lock that a job holds over its work has to be named here.
//!
//! It does not see these, which stand by reading alone:
//!
//! - A call on the hub that waits for what a job holds across its work. A hub that writes its store itself runs its jobs
//!   inside a call on it, and the check does not tell the two apart.
//! - A lock that is taken by its own `lock()`. So do most of the jobs with the writer's view, and the few places whose
//!   guard goes out of the hub module or stands in a struct by its type: the lines of `spawned.rs`, and the rows and the
//!   keys of `fold.rs`.
//! - The locks of the other modules.
//!
//! In a release build nothing of it is left, and a lock costs there what it does without it: a place out of the order
//! does what it did before, which is nothing as long as no other thread comes by the other way. A panic would end a request for a danger that is not there yet,
//! and a line in the log of the daemon would need a lock itself and be read by nobody in time. The tests come by the
//! same places, so they are where it is to be found.

use core::cell::RefCell;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use std::sync::MutexGuard;

thread_local! {
    /// What this thread has, in a debug build.
    static HAS: RefCell<Vec<Rank>> = const { RefCell::new(Vec::new()) };
}

/// The place of a lock in the order of `turn.rs`, by its numbers there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(in crate::daemon) enum Rank {
    /// That a thread acts toward a session by steer (`steered.rs`). The turn off waits for it, so it is no lock that
    /// others wait under: who waits for it, or takes it, has nothing, and who has it waits for nothing.
    Act = 0,
    /// What a job of the writer holds across its work.
    OfAJob,
    /// The turn at the projections, where the jobs of the writer run on a thread of their own.
    Turn,
    Hub,
    Projections,
    /// Each of the small ones.
    Small,
}

impl Rank {
    /// The place of a lock over a `T`.
    fn of<T>() -> Self {
        let name = core::any::type_name::<T>();
        let named = |ends: &str| {
            name.split('<')
                .next()
                .is_some_and(|name| name.ends_with(ends))
        };
        if named("::hub::Viewed") || named("::ends::Ends") {
            Self::OfAJob
        } else if named("::hub::Hub") {
            Self::Hub
        } else if named("::follow::Followers") {
            Self::Projections
        } else {
            Self::Small
        }
    }
}

/// Panics where this thread has anything that comes after `rank` in the order, or `rank` itself.
pub(in crate::daemon) fn comes_to(rank: Rank) {
    if !cfg!(debug_assertions) {
        return;
    }
    HAS.with_borrow(|has| {
        let out_of_order = has.iter().find(|had| match (rank, had) {
            (_, Rank::Act) => true,
            // One small lock under another is no wait for work.
            (Rank::Small, _) => false,
            // A hub that writes its store itself runs its jobs inside a call on it.
            (Rank::OfAJob, had) => **had == Rank::Turn,
            (rank, had) => **had >= rank,
        });
        assert!(
            out_of_order.is_none(),
            "a thread that has {has:?} waits for {rank:?}: the order of the locks is that of hub/turn.rs"
        );
    });
}

/// Does `what` as another thread that comes in between, for a test that plays one: it has nothing of what this one has.
#[cfg(test)]
pub(super) fn as_another<T>(what: impl FnOnce() -> T) -> T {
    let had = HAS.take();
    let done = what();
    HAS.set(had);
    done
}

/// That this thread has a lock, until this goes. It stays on its thread.
pub(in crate::daemon) struct Mark(Rank, PhantomData<*const ()>);

impl Mark {
    /// This thread has the lock at `rank` from now on.
    pub(in crate::daemon) fn at(rank: Rank) -> Self {
        if cfg!(debug_assertions) {
            HAS.with_borrow_mut(|has| has.push(rank));
        }
        Self(rank, PhantomData)
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        if cfg!(debug_assertions) {
            HAS.with_borrow_mut(|has| {
                let at = has.iter().rposition(|had| *had == self.0);
                at.map(|at| has.remove(at))
            });
        }
    }
}

/// What a lock holds, as [`super::lock`] gives it.
pub(super) struct Locked<'a, T> {
    held: MutexGuard<'a, T>,
    _mark: Mark,
}

impl<'a, T> Locked<'a, T> {
    /// What `locks` gives, which waits for a lock over a `T`.
    pub(super) fn by(locks: impl FnOnce() -> MutexGuard<'a, T>) -> Self {
        // The name of a type is read and compared, which a release build has no use for.
        let rank = if cfg!(debug_assertions) {
            Rank::of::<T>()
        } else {
            Rank::Small
        };
        comes_to(rank);
        Self {
            held: locks(),
            _mark: Mark::at(rank),
        }
    }
}

impl<T> Deref for Locked<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.held
    }
}

impl<T> DerefMut for Locked<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.held
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Mutex;

    use hive_store::contract::MemoryStore;
    use hive_store::log::follow::Followers;

    use super::{Mark, Rank, comes_to};
    use crate::daemon::hub::turn::Turn;
    use crate::daemon::hub::{Hub, Viewed, Waiting, lock};

    /// The check knows these locks by the names of what they hold. One that is named anew is a small one for it, and
    /// this is red then.
    #[test]
    fn each_lock_that_stands_in_the_order_has_its_place() {
        assert_eq!(Rank::of::<Viewed>(), Rank::OfAJob);
        assert_eq!(Rank::of::<crate::daemon::ends::Ends>(), Rank::OfAJob);
        assert_eq!(Rank::of::<Hub<MemoryStore>>(), Rank::Hub);
        assert_eq!(Rank::of::<Followers>(), Rank::Projections);
        assert_eq!(Rank::of::<Vec<Hub<MemoryStore>>>(), Rank::Small);
    }

    /// Whoever has `has` may not wait for what comes before it, nor for the same once more.
    #[test]
    fn a_wait_out_of_the_order_panics_where_it_begins() {
        let [act, job, turn, hub, projections, small] = [
            Rank::Act,
            Rank::OfAJob,
            Rank::Turn,
            Rank::Hub,
            Rank::Projections,
            Rank::Small,
        ];
        for (has, rank, goes) in [
            (job, turn, true),
            (turn, hub, true),
            (hub, projections, true),
            (projections, small, true),
            (turn, job, false),
            (hub, turn, false),
            (hub, hub, false),
            (projections, turn, false),
            (projections, hub, false),
            (small, turn, false),
            (small, hub, false),
            (small, projections, false),
            (act, act, false),
            (act, job, false),
            (act, hub, false),
            (act, small, false),
            (job, act, false),
            (hub, act, false),
            (small, act, false),
        ] {
            let waits = || catch_unwind(AssertUnwindSafe(|| comes_to(rank))).is_ok();
            let mark = Mark::at(has);
            assert_eq!(waits(), goes, "{rank:?} under {has:?}");
            drop(mark);
            assert!(waits(), "{rank:?} once {has:?} is free");
        }
    }

    /// A wait for a job that its writer let go.
    fn a_job_that_is_gone() -> Waiting {
        Waiting {
            answered: tokio::sync::oneshot::channel().1,
            by_key: None,
            turns_off: false,
            soon: None,
            ahead: None,
        }
    }

    /// A job by steer held a lock across its work that was none of the order, and waited for the turn. One thread is
    /// enough to find it, whether it waits for the turn, for a job that may, or for a lock that is held over work.
    #[test]
    fn who_has_a_small_lock_is_told_as_it_waits_for_work() {
        let turn = Turn::default();
        turn.jobs_run_apart();
        let projections = Mutex::new(Followers::new());
        let waits: [&dyn Fn(); 3] = [
            &|| drop(turn.of_a_job()),
            &|| drop(a_job_that_is_gone().kept_now()),
            &|| drop(lock(&projections)),
        ];
        for waits in waits {
            let goes = || catch_unwind(AssertUnwindSafe(waits)).is_ok();
            let small = Mutex::new(false);
            assert!(goes(), "with nothing");
            let held = lock(&small);
            assert!(!goes(), "with a small lock");
            drop(held);
            assert!(goes(), "once it let it go");
        }
    }
}
