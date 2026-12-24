//! The job `proposals`: the pass of the optimizer (B37) that records proposals
//! (`docs/concepts/optimizer.md`). It comes at its interval, a week where the settings give none, since
//! small batches need time between them to show an effect, and at once where it never fired.
//!
//! The pass proposes nothing that waits already or that the person rejected, so an ask that is made
//! again does no harm. One that failed comes again at the next interval and not before, or when the
//! person starts it by hand. Until its seam joins, the daemon keeps the job off, since an idle firing
//! would count as the first.

use hive_core::time::{Duration, Timestamp};
use hive_store::log::follow::Followers;

use super::settings::{Settings, Unread, length_or};
use super::{Job, ask};
use crate::timers::book::Book;
use crate::timers::drive::{Ask, Run};
use crate::timers::plan::{Firing, Want};
use crate::timers::record::JobName;
use crate::timers::when::When;

/// The name of the job.
pub const NAME: &str = "proposals";

/// The interval where the settings give none: a week.
pub const EVERY_MS: u64 = 7 * 24 * 60 * 60_000;

/// The job `proposals`.
#[derive(Clone, Debug)]
pub struct Proposals {
    every: Duration,
}

impl Proposals {
    /// The job at the interval of the settings.
    pub fn of(settings: &Settings) -> Result<Self, Unread> {
        let otherwise = Duration::from_millis(EVERY_MS).unwrap_or(Duration::ZERO);
        Ok(Self {
            every: length_or(settings.proposals.every.as_deref(), otherwise)?,
        })
    }
}

impl Job for Proposals {
    fn name(&self) -> JobName {
        NAME.parse()
            .unwrap_or_else(|_| unreachable!("the name of the job keeps the rule of a name"))
    }

    fn want(&self, book: &Book, seen: &Followers, now: Timestamp) -> Want {
        let _ = (seen, now);
        let when = When::Every(self.every);
        if book.fired(&self.name()).is_empty() {
            Want::Now(when)
        } else {
            Want::Again(when)
        }
    }

    fn by_hand(&self) -> bool {
        true
    }

    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        let _ = (firing, seen, now);
        ask(Ask::Propose)
    }
}
