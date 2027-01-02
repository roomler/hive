//! What is done to a session with nobody asking for it: the rotation by policy, the handoff that an idle
//! session writes while its cache is warm, and the prompt that nobody typed, which goes to the next session
//! where this one would write a large context again for it.
//!
//! Each leaves a session alone that the person started by hand, and one in which anything works. A session is
//! Hive's where the log holds its launch and the daemon holds it now, and both are read here again for each
//! one, whatever led to the look. A session is taken where its harness says now that it rests and the log says nothing
//! against it ([`hive_orch::rotation::read`]). A program that a command left behind is in no word of the harness, so
//! the keeper of the session's processes is asked for it as well, and where it does not say that there is none, the
//! session stays ([`super::stays`]).
//!
//! What the daemon shows of a session is older than all of that, so it only says which sessions are worth a look. The
//! order of the look is that of [`Carrying::read`].
//!
//! Who acts is said here and nowhere else: the rule of this module, or the job of the scheduler, whatever the plan
//! that comes in names. A prompt that nobody typed keeps its giver, and one that a person typed is not taken.
//!
//! A session whose last turn somebody stopped is left alone as well: they are there, and what they say next is
//! theirs.
//!
//! One that could not be ended for its last rotation is not tried again before its agent works once more
//! ([`Stays::GivenUp`]): its keeper answers then.
//!
//! None refuses anything aloud: where a session is to go on as it is, there is no job.

use hive_api::server::Answer;
use hive_core::spine::RotationCause;
use hive_orch::rotation::await_handoff::For;
use hive_orch::rotation::decide::{Standing, Way, rotate};
use hive_orch::rotation::policy::{Account, Beside, Due, Launcher, Seen, due, idle_handoff};
use hive_orch::rotation::read::{Held, Inside, Life, Word};
use hive_orch::rotation::settings::Settings;

use super::carry::{Carrying, Looked, refused};
use super::plan::{by_policy, by_the_job};
use super::shown::Shown;
use super::stays::{LastEnd, Stays};
use super::wish::WITH_A_PACK;
use crate::daemon::served::Job;

/// How a session stands to what policy wants of it.
enum Wanted {
    /// It goes on as it is.
    No,
    /// It would be wanted, but for this.
    Held(Stays),
    /// It is wanted, and the log says this of it.
    Yes(Box<Looked>),
}

impl Shown {
    /// Whether the next request would write a large context again.
    pub fn is_dear(&self) -> bool {
        self.standing(&Looked::new(self.plan.agent))
            .is_dear(self.large)
    }

    /// The session as the decision takes it, with what the log keeps of its handoffs.
    pub(super) fn standing(&self, looked: &Looked) -> Standing {
        Standing {
            end: self.plan.end,
            turn_left: self.turn_left,
            warm: self.warm,
            context: self.context,
            handoff: looked.documents.kept().0,
            refused: looked.documents.refused(),
        }
    }
}

impl Carrying {
    /// The job by which policy rotates the session that is `shown`, or `None` where it goes on as it is.
    ///
    /// Which account a session is to move to is told by the accounts (block B31), and a restart by whoever
    /// plans one: neither is asked here yet, so a session rotates for its context alone.
    ///
    /// # Errors
    ///
    /// The answer that says why a rotation that is due cannot be carried out.
    pub fn due(&self, settings: &Settings, mut shown: Shown) -> Result<Option<Job>, Answer> {
        shown.plan.actor = by_policy();
        let now = self.clock().now();
        let context = |seen: &Seen, standing: &Standing| {
            matches!(due(settings, seen, standing, now), Some(Due::Context))
        };
        let looked = match self.wanted(&shown, true, &context)? {
            Wanted::No => return Ok(None),
            Wanted::Held(held) => {
                return Err(refused(&format!("The session {held}. {WITH_A_PACK}")));
            }
            Wanted::Yes(looked) => *looked,
        };
        let cause = Due::Context.cause();
        self.leaves(cause, shown, looked).map(Some)
    }

    /// The job by which the session that is `shown` writes its handoff while it stands idle, or `None` where
    /// that is worth nothing.
    ///
    /// # Errors
    ///
    /// The answer that says why a handoff that is due cannot be asked for.
    pub fn idle(&self, mut shown: Shown) -> Result<Option<Job>, Answer> {
        shown.plan.actor = by_the_job();
        let large = shown.large;
        let worth = |seen: &Seen, standing: &Standing| idle_handoff(seen, standing, large);
        // It goes on after it, and with it all that runs in it.
        let Wanted::Yes(looked) = self.wanted(&shown, false, &worth)? else {
            return Ok(None);
        };
        self.begin(shown.plan, Way::Ask, For::Later, *looked)
            .map(Some)
    }

    /// The job by which the words of `shown`, a prompt that nobody typed, go to the next session of the agent,
    /// or `None` where the session that is `shown` takes them: its cache is warm, its context small, something
    /// works in it, or policy is off.
    ///
    /// # Errors
    ///
    /// The answer that says why a rotation that is due cannot be carried out.
    pub fn replays(&self, settings: &Settings, shown: Shown) -> Result<Option<Job>, Answer> {
        if shown.by_the_person() {
            return Ok(None);
        }
        let large = shown.large;
        let dear = |seen: &Seen, standing: &Standing| {
            settings.on && seen.is_free() && standing.is_dear(large)
        };
        let Wanted::Yes(looked) = self.wanted(&shown, true, &dear)? else {
            return Ok(None);
        };
        self.leaves(RotationCause::Cache, shown, *looked).map(Some)
    }

    /// The job by which the work leaves the session that is `shown`, by the way of the chart.
    fn leaves(&self, cause: RotationCause, shown: Shown, looked: Looked) -> Result<Job, Answer> {
        let decision = rotate(cause, &shown.standing(&looked), shown.large);
        let mut plan = shown.plan;
        plan.cause = decision.cause.unwrap_or(cause);
        self.begin(plan, decision.way, For::Policy, looked)
    }

    /// Whether the session that is `shown` is one that `wants` takes, by all that policy sees of it. The log is
    /// read of a session alone that would be taken if it is Hive's and nothing goes on in it, and its keeper is
    /// asked only where the session `ends` by it and nothing else holds it.
    fn wanted(
        &self,
        shown: &Shown,
        ends: bool,
        wants: &dyn Fn(&Seen, &Standing) -> bool,
    ) -> Result<Wanted, Answer> {
        let session = shown.plan.session;
        if shown.plan.end.is_some() || self.waits(session) {
            return Ok(Wanted::No);
        }
        let mut seen = Seen {
            launcher: Launcher::Hive,
            doing: shown.inside.doing,
            beside: if shown.inside.may_be_free() {
                Beside::Nothing
            } else {
                Beside::Something
            },
            share: shown.share,
            cold_at: shown.cold_at,
            account: Account::Stays,
            restart: false,
        };
        if !wants(&seen, &shown.standing(&Looked::new(shown.plan.agent))) {
            return Ok(Wanted::No);
        }
        let (looked, now) = self.read(shown)?;
        seen.launcher = self.launcher(session, &looked);
        if looked.documents.stopped() || !wants(&seen, &shown.standing(&looked)) {
            return Ok(Wanted::No);
        }
        if ends && looked.last_end == LastEnd::GivenUp {
            return Ok(Wanted::Held(Stays::GivenUp));
        }
        if let Some(held) = now.and_then(|now| now.held(&looked.life)) {
            return Ok(Wanted::Held(Stays::Held(held)));
        }
        let left = if ends {
            self.left_behind(session)
        } else {
            None
        };
        Ok(left.map_or(Wanted::Yes(Box::new(looked)), Wanted::Held))
    }

    /// What the log says of the session that is `shown`, and what goes on in it now, where it lives.
    ///
    /// The harness is asked first, then the log is read, and the run tree and the inbox are asked last. So what the
    /// session did up to the word of its harness is in what was read, a question that it raised until then is in the
    /// inbox, and what comes later the job finds, which reads on from there ([`Saw::went_on`]). Read the other way
    /// round, what the session did between the two would be in neither.
    ///
    /// [`Saw::went_on`]: crate::daemon::launched::commands::rotate::Saw::went_on
    ///
    /// # Errors
    ///
    /// The answer where the log does not read.
    pub(super) fn read(&self, shown: &Shown) -> Result<(Looked, Option<Now>), Answer> {
        let session = shown.plan.session;
        let told = (shown.plan.end.is_none()).then(|| self.told(&shown.plan));
        let mut looked = self
            .looked(&shown.plan)
            .map_err(|why| refused(&format!("The session {session} cannot be read: {why}")))?;
        if (told.as_ref()).is_some_and(|told| told.word == Word::Rests) {
            looked.saw.rests();
        }
        let now = told.map(|told| Now {
            word: told.word,
            inside: (self.inside(session)).unwrap_or_else(|| shown.inside.clone()),
        });
        Ok((looked, now))
    }
}

/// What goes on in a session that lives, as its harness, the run tree and the inbox say it at one look.
pub struct Now {
    word: Word,
    inside: Inside,
}

impl Now {
    /// Why the session is not free, where `life` is what the log says of it.
    pub(super) fn held(&self, life: &Life) -> Option<Held> {
        self.inside.held(life, &self.word)
    }

    /// Whether nobody can say that anything goes on in it, and its turn is over.
    pub(super) fn is_unsaid(&self, life: &Life) -> bool {
        self.inside.may_be_free() && self.inside.beside(life, &self.word) == Beside::Unknown
    }
}

#[cfg(test)]
mod tests;
