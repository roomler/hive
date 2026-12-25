//! The job `limits`: it asks the daemon to read the limits of the accounts at its interval, five
//! minutes where the settings give none. The reading is the work of the block of the limits, and
//! until its seam joins the daemon answers that it is not built, and the firing is idle.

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
pub const NAME: &str = "limits";

/// The interval where the settings give none: five minutes.
pub const EVERY_MS: u64 = 5 * 60_000;

/// The job `limits`.
#[derive(Clone, Debug)]
pub struct Limits {
    every: Duration,
}

impl Limits {
    /// The job at the interval of the settings.
    pub fn of(settings: &Settings) -> Result<Self, Unread> {
        let otherwise = Duration::from_millis(EVERY_MS).unwrap_or(Duration::ZERO);
        Ok(Self {
            every: length_or(settings.limits.every.as_deref(), otherwise)?,
        })
    }
}

impl Job for Limits {
    fn name(&self) -> JobName {
        NAME.parse()
            .unwrap_or_else(|_| unreachable!("the name of the job keeps the rule of a name"))
    }

    fn want(&self, book: &Book, seen: &Followers, now: Timestamp) -> Want {
        let _ = (book, seen, now);
        Want::Again(When::Every(self.every))
    }

    fn by_hand(&self) -> bool {
        true
    }

    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        let _ = (firing, seen, now);
        ask(Ask::Limits)
    }
}
