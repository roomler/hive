//! The look at the vault for the person, who asks whether the sanitizer is closed (`GET /v1/installation`).
//!
//! A look reads the files of the vault, and where these changed it waits for the store that keeps the key. Either may give no
//! answer for a long time, as a store that asks its person or a disk behind a share. So the look goes on a thread of its own,
//! one at a time for all who ask, and who asks waits [`asked`] at the most, before the lock of the hub is taken. The hub reads
//! what was found ([`Look::found`]) and never looks itself.
//!
//! Where the time is over, the answer is that of the look so far: that the sanitizer is closed, since no value can be asked
//! for. Nobody waits again before that look ended: who asks meanwhile is told at once what is known, and where that look ends in
//! the same moment, that is its answer, which began before the question. A look that ends without an answer leaves the
//! sanitizer closed as well.

use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use hive_api::contract::views::SanitizerClosed;
use hive_core::time::Timestamp;

use super::Says;
use crate::sanitizer::{HomeSanitizer, Known};

/// How long the person waits for a look. The commands that ask by this question whether a daemon runs give it 5 seconds
/// (`command.rs`, `hive doctor`), so the answer comes well before. In a daemon of a test it is as long as the look takes, so
/// that no test goes by how busy the machine is.
pub(crate) const fn asked(in_a_test: bool) -> Duration {
    if in_a_test {
        Duration::from_mins(1)
    } else {
        Duration::from_secs(1)
    }
}

/// Why the sanitizer is closed where the files of the vault themselves give no answer.
pub(super) const SILENT: &str =
    "the files of the vault give no answer, as on a drive or a share that hangs";

/// Why it is closed where a look gave no answer: it ran into a fault, or the system gave it no thread.
pub(super) const UNSEEN: &str =
    "the daemon could not look at the vault, and looks again with the next question";

/// The looks for the person, which all doors share.
#[derive(Clone)]
pub(super) struct Look(Arc<(Mutex<Seen>, Condvar)>);

impl Default for Look {
    fn default() -> Self {
        let seen = Seen {
            most: asked(cfg!(test)),
            ..Seen::default()
        };
        Self(Arc::new((Mutex::new(seen), Condvar::new())))
    }
}

/// What the looks found. Its lock is held over no look.
#[derive(Default)]
struct Seen {
    /// How long one who asks waits.
    most: Duration,
    /// How many asked, and how many of them have the answer of a look that began after they asked.
    asked: u64,
    answered: u64,
    /// Whether a look goes on.
    runs: bool,
    /// Whether one who asked stopped to wait for the look that goes on.
    late: bool,
    /// When the look that goes on began, until it finds something.
    began: Option<Timestamp>,
    /// What the last look found.
    known: Option<Known>,
    closed: Option<SanitizerClosed>,
}

impl Seen {
    /// That the sanitizer is closed for the reason `why`: since when it was found closed, or else since the look that goes on
    /// began.
    fn shut(&self, why: &str) -> Option<SanitizerClosed> {
        let since = self.closed.as_ref().map(|closed| closed.since);
        since.or(self.began).map(|since| SanitizerClosed {
            since,
            why: why.to_owned(),
        })
    }

    /// Takes what a look `found`, which is the answer to the first `asked` questions. A look that failed found nothing.
    fn takes(&mut self, asked: u64, found: Option<(Known, Option<SanitizerClosed>)>) {
        (self.known, self.closed) = match found {
            Some((known, closed)) => (Some(known), closed),
            None => (None, self.shut(UNSEEN)),
        };
        (self.answered, self.late, self.began) = (asked, false, None);
    }
}

/// Has `look` go on a thread of its own.
fn apart(look: Box<dyn FnOnce() + Send>) -> io::Result<()> {
    let apart = thread::Builder::new().name("look".to_owned());
    apart.spawn(look).map(drop)
}

impl Look {
    fn seen(&self) -> MutexGuard<'_, Seen> {
        (self.0.0.lock()).unwrap_or_else(PoisonError::into_inner)
    }

    /// Has who asks from now on wait for `most`.
    #[cfg(test)]
    pub(super) fn waits_for(&self, most: Duration) {
        self.seen().most = most;
    }

    /// How many asked so far.
    #[cfg(test)]
    pub(super) fn asked(&self) -> u64 {
        self.seen().asked
    }

    /// Whether no look goes on.
    #[cfg(test)]
    pub(super) fn rests(&self) -> bool {
        !self.seen().runs
    }

    /// Has a look taken that begins now, and waits for it. No lock is held.
    pub(super) fn asks(&self, says: &Says, sanitizer: &HomeSanitizer) {
        self.asks_on(apart, says, sanitizer);
    }

    /// The same, where `apart` gives the look its thread.
    pub(super) fn asks_on(
        &self,
        apart: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()>,
        says: &Says,
        sanitizer: &HomeSanitizer,
    ) {
        let mut seen = self.seen();
        seen.asked += 1;
        let mine = seen.asked;
        if !seen.runs {
            seen.runs = true;
            seen.began = Some(says.clock.now());
            let (look, says, sanitizer) = (self.clone(), says.clone(), sanitizer.clone());
            // The thread waits for the lock that is held here.
            if apart(Box::new(move || look.goes(&says, &sanitizer))).is_err() {
                seen.takes(mine, None);
                seen.runs = false;
                return;
            }
        }
        if seen.late {
            return;
        }
        let most = seen.most;
        let waits = |seen: &mut Seen| seen.runs && seen.answered < mine;
        let (mut seen, waited) = (self.0.1.wait_timeout_while(seen, most, waits))
            .unwrap_or_else(PoisonError::into_inner);
        seen.late |= waited.timed_out();
    }

    /// Looks for as long as somebody asked who has no answer yet.
    fn goes(&self, says: &Says, sanitizer: &HomeSanitizer) {
        let mut asked = self.seen().asked;
        loop {
            let found = panic::catch_unwind(AssertUnwindSafe(|| self.looks(says, sanitizer)));
            let mut seen = self.seen();
            seen.takes(asked, found.ok());
            seen.runs = seen.asked > asked;
            // The next look begins as this one ends, under one lock: between the two nobody would say open or closed.
            seen.began = seen.runs.then(|| says.clock.now());
            asked = seen.asked;
            self.0.1.notify_all();
            if !seen.runs {
                return;
            }
        }
    }

    /// One look. Where it finds the sanitizer closed it says so at once, has the vault read, and looks again.
    fn looks(&self, says: &Says, sanitizer: &HomeSanitizer) -> (Known, Option<SanitizerClosed>) {
        let (known, closed) = says.sees(sanitizer);
        if matches!(known, Known::Now(_)) {
            return (known, closed);
        }
        let mut seen = self.seen();
        (seen.closed, seen.began) = (closed, None);
        drop(seen);
        sanitizer.ready();
        says.sees(sanitizer)
    }

    /// What the last look found: the values, where nobody waits in vain for newer ones, and since when the sanitizer is closed
    /// and why. It waits for nothing, so it goes under the lock of the hub.
    pub(super) fn found(&self) -> (Option<Known>, Option<SanitizerClosed>) {
        let seen = self.seen();
        if !seen.late {
            return (seen.known.clone(), seen.closed.clone());
        }
        let silent = || seen.shut(SILENT);
        (None, seen.closed.clone().or_else(silent))
    }
}
