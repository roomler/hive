//! Whoever asks the list: a thread of its own that holds the list in force, catches a rule that
//! panics and bounds a rule that takes too long.
//!
//! The page of the interceptor gives these two to whoever asks the list, since the list reads no
//! clock. The daemon asks through one [`Asker`]: it hands the ask to the thread of the asker and
//! waits for its answer at most the bound it gives, [`ASK_MOST`] at a point of milliseconds. An
//! ask whose answer did not come, for a panic, for the bound or for an earlier ask that has not
//! come back yet, is answered for the whole ask as one whose daemon cannot be reached
//! ([`Unreachables::answer`] with `Answered::Node`), and says why ([`Unreached`]).
//!
//! An ask that passed its bound leaves the thread busy until the rule returns. The asks after it
//! wait for nothing: they are answered as unreached at once, until the thread is free again, so a
//! rule that hangs costs one bound and never stops the daemon's writer. The asker knows the rule
//! that its thread asked last ([`Asker::last_asked`]), which is the one that held such an ask up.
//!
//! A new list replaces the one in force between two asks ([`Asker::replace`]). A list that was
//! refused is never given, so the last good list stays in force.
//!
//! The bound is a timeout of a channel, the one wait of real time of this crate, as the shim's
//! wait for the daemon is one of a channel. A test gives its own bound.
//!
//! A build that aborts on a panic is refused here, whichever of the manifest, the configuration
//! of cargo or the environment asks for it: the asker catches a panic by unwinding.

#[cfg(panic = "abort")]
compile_error!(
    "the asker of the rules catches a panic by unwinding: no build of it may abort on a panic"
);

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

use hive_core::name::RuleName;

use crate::contract::{Answer, Answered, Ask, Can, Point};

use super::{Ordered, Unreachables};

/// The bound of one ask at a point of milliseconds: a fifth of the budget of a hook.
pub const ASK_MOST: Duration = Duration::from_millis(10);

/// The name of the thread of the asker.
pub const THREAD: &str = "hive-rules";

/// The answer of an ask, and whether the list gave it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Asked {
    /// The list answered.
    Answered(Answer),
    /// The list did not answer, and the answer is the one of a list that cannot be reached.
    Unreached {
        /// Why it did not answer.
        why: Unreached,
        /// The answer by what each rule on the point does when it cannot be asked.
        answer: Answer,
    },
}

impl Asked {
    /// The answer, whichever gave it.
    pub fn answer(&self) -> &Answer {
        match self {
            Self::Answered(answer) | Self::Unreached { answer, .. } => answer,
        }
    }
}

/// Why the list did not answer an ask.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Unreached {
    /// A rule panicked.
    Panicked,
    /// The answer did not come within the bound.
    TooLong,
    /// An earlier ask had not come back.
    Busy,
    /// The thread of the asker is gone.
    Gone,
}

/// Whoever asks the list of the daemon.
pub struct Asker {
    /// The list in force. The thread of the asker takes it at the start of each ask, so that a
    /// list put in force while an ask runs answers the asks after it.
    list: Arc<Mutex<Arc<Ordered>>>,
    /// The rule that the thread asked last, or `None` where the last ask reached none.
    last: Arc<Mutex<Option<RuleName>>>,
    /// The way to the thread, and the answer of an ask that passed its bound and has not come
    /// back. One ask runs at a time.
    way: Mutex<Way>,
}

/// The way to the thread of the asker.
struct Way {
    /// Where the asks go. The thread ends once this is dropped.
    jobs: mpsc::Sender<Job>,
    /// Where the answer of an ask that passed its bound comes, until it comes.
    late: Option<mpsc::Receiver<Ran>>,
}

/// One ask for the thread, and where its answer goes.
struct Job {
    ask: Ask,
    answer: mpsc::Sender<Ran>,
}

/// What the list gave: its answer, or `None` where a rule panicked.
type Ran = Option<Answer>;

impl Asker {
    /// An asker with `list` in force and its thread started.
    pub fn start(list: Ordered) -> std::io::Result<Self> {
        let list = Arc::new(Mutex::new(Arc::new(list)));
        let (jobs, asked) = mpsc::channel::<Job>();
        let held = Arc::clone(&list);
        let last = Arc::<Mutex<Option<RuleName>>>::default();
        let telling = Arc::clone(&last);
        std::thread::Builder::new()
            .name(THREAD.to_owned())
            .spawn(move || {
                for job in asked {
                    let list = Arc::clone(&lock(&held));
                    *lock(&telling) = None;
                    let asks = |rule: &RuleName| *lock(&telling) = Some(rule.clone());
                    let ran =
                        catch_unwind(AssertUnwindSafe(|| list.answer_telling(&job.ask, asks))).ok();
                    // The asker stopped waiting for this answer, and may be gone.
                    let _ = job.answer.send(ran);
                }
            })?;
        Ok(Self {
            list,
            last,
            way: Mutex::new(Way { jobs, late: None }),
        })
    }

    /// Asks the list in force, waiting `within` at most for its answer (the module doc).
    pub fn ask(&self, ask: Ask, within: Duration) -> Asked {
        let mut way = lock(&self.way);
        if let Some(late) = &way.late {
            match late.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    return self.unreached(ask.point, ask.can, Unreached::Busy);
                }
                Ok(_) | Err(mpsc::TryRecvError::Disconnected) => way.late = None,
            }
        }
        let (answer, answered) = mpsc::channel();
        let (point, can) = (ask.point, ask.can);
        // The ask itself goes to the thread. A copy of one that carries a long result would take most of the bound.
        if way.jobs.send(Job { ask, answer }).is_err() {
            return self.unreached(point, can, Unreached::Gone);
        }
        match answered.recv_timeout(within) {
            Ok(Some(answer)) => Asked::Answered(answer),
            Ok(None) => self.unreached(point, can, Unreached::Panicked),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                way.late = Some(answered);
                self.unreached(point, can, Unreached::TooLong)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.unreached(point, can, Unreached::Gone)
            }
        }
    }

    /// The rule that the thread asked last. After an ask that was not reached it is the rule that
    /// held it up, and `None` where the thread had asked none.
    pub fn last_asked(&self) -> Option<RuleName> {
        lock(&self.last).clone()
    }

    /// Puts `list` in force for every ask after this call.
    pub fn replace(&self, list: Ordered) {
        let old = std::mem::replace(&mut *lock(&self.list), Arc::new(list));
        // The old list is let go after the lock, so that no code of a rule runs while it is held.
        drop(old);
    }

    /// The list in force.
    pub fn in_force(&self) -> Arc<Ordered> {
        Arc::clone(&lock(&self.list))
    }

    /// What each point of the list in force does when the list cannot be asked.
    pub fn unreachables(&self) -> Unreachables {
        self.in_force().unreachables().clone()
    }

    /// The answer of an ask that the list did not answer: what each rule on its point does when
    /// the node cannot be reached, by the list in force.
    fn unreached(&self, point: Point, can: Can, why: Unreached) -> Asked {
        let can_refuse = can.and(point.most()).refuse;
        Asked::Unreached {
            why,
            answer: self
                .in_force()
                .unreachables()
                .answer(point, Answered::Node, can_refuse),
        }
    }

    /// Waits until an ask that passed its bound has come back, so that a test sees the thread
    /// free again without a wait of real time.
    #[cfg(test)]
    fn settle(&self) {
        let mut way = lock(&self.way);
        if let Some(late) = way.late.take() {
            let _ = late.recv();
        }
    }
}

/// The value behind a lock. No code panics while it holds one of these locks, and a list is
/// asked only after its lock is let go, so a lock that a panic poisoned holds a whole value.
fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
