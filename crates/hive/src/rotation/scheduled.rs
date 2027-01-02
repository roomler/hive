//! The idle handoff, as the job `handoff` of the scheduler asks for it (`hive_orch::jobs::handoff`): the
//! person switches it on in `jobs.toml`, and its timer fires a while after a session came to rest.
//!
//! The job names the session, and whether a handoff of it is worth anything is decided here
//! ([`Carrying::idle`]). Where it is not, the firing did nothing. The agent is asked and not waited for: the
//! thread of the rotations keeps what it writes ([`super::part`]).
//!
//! The other asks of the jobs go to the seams that were there before.

use std::sync::{Arc, Weak};

use hive_core::id::{SessionId, TurnId};
use hive_orch::rotation::settings::Settings;
use hive_orch::timers::drive::Answer;

use super::carry::{Carrying, said};
use super::plan::by_the_job;
use super::shown;
use crate::daemon::served::{Decided, Write};
use crate::scheduler::Seams;

/// The seams of the jobs, with the handoff of an idle session among them.
pub struct Scheduled {
    others: Arc<dyn Seams>,
    carrying: Arc<Carrying>,
    settings: Settings,
    /// The daemon drops its writer at its stop, and no job keeps it from that.
    writer: Weak<dyn Write>,
}

impl Scheduled {
    /// The seams `others`, with the handoff over `carrying`, whose bounds `settings` give.
    pub fn new(
        others: Arc<dyn Seams>,
        carrying: Arc<Carrying>,
        settings: Settings,
        writer: &Arc<dyn Write>,
    ) -> Self {
        Self {
            others,
            carrying,
            settings,
            writer: Arc::downgrade(writer),
        }
    }
}

impl Seams for Scheduled {
    fn limits(&self) -> Answer {
        self.others.limits()
    }

    fn keep_warm(&self, session: SessionId) -> Answer {
        self.others.keep_warm(session)
    }

    fn handoff(&self, session: SessionId) -> Answer {
        let Some(writer) = self.writer.upgrade() else {
            return Answer::Failed("the daemon stops".to_owned());
        };
        let shown = shown::each(
            writer.as_ref(),
            &[session],
            &by_the_job(),
            self.settings.large,
        );
        let Some(shown) = shown.into_iter().next() else {
            return Answer::Done(0);
        };
        match self.carrying.idle(shown) {
            Ok(None) => Answer::Done(0),
            Ok(Some(job)) => match writer.decide(job) {
                Ok(Decided::Recorded { .. }) => Answer::Done(1),
                // The session went on or ended meanwhile, and wants no handoff now.
                Ok(Decided::Refused(_)) => Answer::Done(0),
                Err(not) => Answer::Failed(not.to_string()),
            },
            Err(answer) => Answer::Failed(said(answer)),
        }
    }

    fn analyse(&self) -> Answer {
        self.others.analyse()
    }

    fn roll_up(&self, turns: &[TurnId]) -> Answer {
        self.others.roll_up(turns)
    }

    fn propose(&self) -> Answer {
        self.others.propose()
    }
}

#[cfg(test)]
mod tests;
