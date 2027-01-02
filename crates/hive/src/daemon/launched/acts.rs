//! The acts of the part toward a session that hang on the setting steer: a process that starts, and a line that goes to
//! its keeper. Each is done under what the daemon gives for it ([`Lets::acts`]), taken right before it and let go right
//! after it. So a turn of steer off finds each act done, or under way, or never to come, and waits for those under way
//! (`steered.rs`, What a turn off waits for).
//!
//! What is held over the act is held over nothing else: no wait for an answer, no file that is read, no lock. So the
//! part says around its call of the control that what goes out there hangs on steer ([`by_steer`]), and where a process
//! starts or a line is written asks for that one act ([`act`]). The control runs on the thread of the session, and so
//! does what it has started and written. What ends a session or interrupts it hangs on nothing, since it only takes
//! away.

use std::cell::RefCell;
use std::io;
use std::sync::Arc;

use hive_core::id::SessionId;

use super::part::Lets;

thread_local! {
    /// Who lets the acts of this thread go, and toward which session they are, while they hang on steer.
    static ASKS: RefCell<Option<(Arc<dyn Lets>, SessionId)>> = const { RefCell::new(None) };
}

/// What the daemon gives for one act ([`Lets::acts`]), which is over once this goes, also where its thread panics.
pub struct Acting(Box<dyn core::any::Any>);

impl Acting {
    /// One that holds `held` until the act is over.
    pub fn with(held: impl core::any::Any) -> Self {
        Self(Box::new(held))
    }
}

impl core::fmt::Debug for Acting {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("Acting").field(&self.0.type_id()).finish()
    }
}

/// That an act was not done, since steer went off right before it.
#[derive(Debug)]
pub struct NotLet;

impl NotLet {
    /// Whether that is the `error` of an act.
    pub fn is(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|why| why.is::<Self>())
    }
}

impl core::fmt::Display for NotLet {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the daemon lets nothing go into a session now")
    }
}

impl core::error::Error for NotLet {}

/// Has each act of this thread while `does` runs, toward the session `session`, ask `lets` first. Where nobody was
/// named who says it, each goes.
pub(super) fn by_steer<T>(
    lets: Option<&Arc<dyn Lets>>,
    session: SessionId,
    does: impl FnOnce() -> T,
) -> T {
    /// Puts back what stood before, also where `does` panics.
    struct Before(Option<(Arc<dyn Lets>, SessionId)>);
    impl Drop for Before {
        fn drop(&mut self) {
            ASKS.set(self.0.take());
        }
    }
    let _before = Before(ASKS.replace(lets.map(|lets| (Arc::clone(lets), session))));
    does()
}

/// Does the one act `does`, under what the daemon gives for it where it hangs on steer.
///
/// # Errors
///
/// That of the act, or [`NotLet`] where steer went off before it, and nothing was done then.
pub(super) fn act<T>(does: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let asks = ASKS.with_borrow(Clone::clone);
    let _acting = match &asks {
        None => None,
        Some((lets, session)) => match lets.acts(*session) {
            None => return Err(io::Error::new(io::ErrorKind::PermissionDenied, NotLet)),
            acting => acting,
        },
    };
    does()
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use hive_core::event::EventId;
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;

    use super::*;

    /// What the daemon gives in a test, which counts the acts that are under way.
    #[derive(Default)]
    struct Counts {
        off: AtomicBool,
        under_way: Arc<AtomicUsize>,
    }

    struct Counted(Arc<AtomicUsize>);

    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl Lets for Counts {
        fn answer(&self, _: EventId) -> Option<bool> {
            Some(true)
        }

        fn command(&self) -> bool {
            true
        }

        fn acts(&self, _: SessionId) -> Option<Acting> {
            if self.off.load(Ordering::SeqCst) {
                return None;
            }
            self.under_way.fetch_add(1, Ordering::SeqCst);
            Some(Acting::with(Counted(Arc::clone(&self.under_way))))
        }
    }

    /// What is held over an act is held over nothing else: not over what the part does between two acts, and not after one
    /// that failed or panicked. Once steer is off nothing is done. What hangs on nothing asks nobody.
    #[test]
    fn what_the_daemon_gives_is_held_over_the_act_alone() {
        let counts = Arc::new(Counts::default());
        let lets: Arc<dyn Lets> = Arc::clone(&counts) as _;
        let under_way = || counts.under_way.load(Ordering::SeqCst);
        let session = SessionId::new(Timestamp::MIN, [1; RANDOM_BYTES]);
        by_steer(Some(&lets), session, || {
            assert_eq!(under_way(), 0, "before the act");
            let over = act(|| Ok(under_way())).expect("it is done");
            assert_eq!(over, 1, "over it");
            assert_eq!(under_way(), 0, "after it");
            let failed = act(|| Err::<(), _>(io::Error::other("the disk is full")));
            assert!(failed.is_err_and(|error| !NotLet::is(&error)));
            assert_eq!(under_way(), 0, "after one that failed");
        });
        let panics = || {
            by_steer(Some(&lets), session, || {
                act(|| -> io::Result<()> { panic!("it dies") })
            })
        };
        assert!(catch_unwind(AssertUnwindSafe(panics)).is_err());
        assert_eq!(under_way(), 0, "after one that panicked");
        counts.off.store(true, Ordering::SeqCst);
        let goes = || act(|| Ok(()));
        let refused = by_steer(Some(&lets), session, goes).expect_err("steer is off");
        assert!(NotLet::is(&refused), "{refused:?}");
        assert!(
            goes().is_ok(),
            "nobody is asked any more, nor after the panic"
        );
        assert!(by_steer(None, session, goes).is_ok());
    }
}
