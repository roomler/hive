//! What a person asks of the work of an agent: that it rotates, or that it goes on after its session ended.
//!
//! What the daemon shows of the session is copied into a [`Shown`] under the lock of the hub. The rest is
//! read once that lock is free ([`Carrying::wished`]): the documents that the log keeps of the session,
//! which the decision takes, and what the way needs.
//!
//! Where policy ended the last session of an agent while it rested, the next one starts with the next word to
//! the agent, from the handoff that the session wrote: with the return to that session, and with a prompt for
//! it, whoever gives one ([`Shown::waits_for_a_word`]).
//!
//! **What a command would be refused with is judged in one place** ([`Carrying::judged`]), which the page asks beforehand as
//! well ([`super::view`]). What no field of the body takes away is said first, then what the way `pack` takes away, and
//! last that the log holds events that are not known. So whoever takes one away learns of the next, and nobody is asked
//! for a yes to something that is refused all the same.
//!
//! A wish can come from an actor that is no person, as a rule or another agent. It is held to what holds for
//! policy then: a session that the person started by hand is not theirs to rotate, and nothing that works ends
//! for them. The return to a session is the person's alone. A prompt of another is none, also where the next session
//! of the agent takes it.

use hive_api::contract::rotation::Held as Refusal;
use hive_api::server::Answer;
use hive_core::actor::Actor;
use hive_core::spine::EndCause;
use hive_orch::rotation::await_handoff::For;
use hive_orch::rotation::decide::{
    Asked, Decision, Standing, Way, Word, by_hand, come_back, go_on, in_the_next,
};
use hive_orch::rotation::policy::Launcher;

use super::carry::{Carrying, Looked, because, refuses};
use super::plan::Asks;
use super::policy::Now;
use super::shown::Shown;
use super::stays::{LastEnd, Stays};
use crate::daemon::served::Job;
use crate::enforce::launch::lost;

/// What the person asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wish {
    /// That the agent rotates.
    Rotate {
        /// The way that the person names, where they name one.
        word: Option<Word>,
        /// What the next generation changes.
        asked: Asked,
    },
    /// That the work of a session that ended goes on.
    Continue,
    /// The same by a prompt, which goes to the next session of an agent whose session ended to rotate.
    Prompt,
}

/// How the work goes on by a wish that is carried out.
pub enum Goes {
    /// In the session itself, which is a command of its own.
    InItsPlace,
    /// By this job, in the next session or once the agent wrote its handoff.
    By(Job),
}

impl Shown {
    /// Whether the session was ended to rotate and no next one was started: that waits for the next word to
    /// the agent.
    pub fn waits_for_a_word(&self) -> bool {
        self.latest && self.plan.end == Some(EndCause::Rotated {})
    }

    /// Whether a person asks.
    pub(super) fn by_the_person(&self) -> bool {
        matches!(self.plan.actor, Actor::Person { .. })
    }
}

/// What a person can do all the same while something holds a session, as a sentence of its own.
pub const WITH_A_PACK: &str =
    "A rotation with a pack goes at any time, and ends what still runs in the session.";

/// Why the work does not leave a session that lives and that Hive did not start, in words that go on from its name.
pub const OUTSIDE: &str = "was not started by Hive, and nothing says that it has ended, so Hive does not end it. End it where it runs, and go on with its work then";

/// Nobody else may: an agent or a rule would take a session of the person over.
const ONLY_A_PERSON: &str = "Only the person goes on with a session that ended.";

/// The field of the body by which a person names the way, where the way `pack` takes the refusal away.
const WAY: &str = "way";

/// The field of the body that names an account.
const ACCOUNT: &str = "account";

/// The field of the body that holds the yes of the person to the events that are not known.
const UNKNOWN_EVENTS: &str = "unknown_events";

/// What the log says of a session, and what goes on in it now, where it lives ([`Carrying::read`]).
pub(super) type Seen<'a> = (&'a Looked, Option<&'a Now>);

/// Whether `wish` ends what works in the session that is `shown`: only where the person says so, by the one way that
/// asks nothing of the agent.
fn cuts(wish: Wish, shown: &Shown) -> bool {
    let word = Some(Word::Pack);
    shown.by_the_person() && matches!(wish, Wish::Rotate { word: way, .. } if way == word)
}

impl Carrying {
    /// Why the session that is `shown` does not rotate for somebody who names no pack, in words that go on from
    /// its name, or `None` where nothing stands in the way. Where nobody can say whether anything goes on in it,
    /// the word of the person is enough.
    fn held_by(&self, shown: &Shown, (looked, now): Seen<'_>) -> Option<String> {
        let now = now.filter(|_| shown.plan.end.is_none())?;
        let by_the_person = shown.by_the_person();
        if !by_the_person && looked.documents.stopped() {
            return Some("was stopped".to_owned());
        }
        if !by_the_person && looked.last_end == LastEnd::GivenUp {
            return Some(Stays::GivenUp.to_string());
        }
        let held = now.held(&looked.life);
        if let Some(held) = held.filter(|_| !by_the_person || !now.is_unsaid(&looked.life)) {
            return Some(held.to_string());
        }
        match self.left_behind(shown.plan.session) {
            Some(Stays::NotSaid(_)) if by_the_person => None,
            left => left.map(|left| left.to_string()),
        }
    }

    /// How the work of the session that is `shown` goes on where the person returns to it, or would once nothing holds them.
    /// One that nothing runs though the log holds no end of it, as where its terminal was killed, goes on as one that was
    /// closed.
    pub(super) fn back(shown: &Shown, looked: &Looked, standing: &Standing) -> Decision {
        let closed = Standing {
            end: standing.end.or(Some(EndCause::Closed {})),
            ..*standing
        };
        if shown.waits_for_a_word() {
            return go_on(&closed);
        }
        let decision = come_back(&closed, shown.large);
        // In its place it would go on past its budget, by which a launch is placed and a return is not yet.
        if looked.launched && decision.way == Way::Resume {
            in_the_next(&closed)
        } else {
            decision
        }
    }

    /// Whether a process may run the session that is `shown` of which Hive does not hold the end: the last one on it is
    /// not one of Hive.
    fn is_outside(&self, shown: &Shown, looked: &Looked) -> bool {
        !looked.is_hives() && !self.held().contains(&shown.plan.session)
    }

    /// How the work of the session that is `shown` goes on by `wish`, over what the log said of it, or what the command
    /// is refused with.
    ///
    /// # Errors
    ///
    /// The words of the refusal, which say what the person can do, and the field of the body that takes it away.
    pub(super) fn judged(
        &self,
        wish: Wish,
        shown: &Shown,
        seen: Seen<'_>,
    ) -> Result<Decision, Refusal> {
        let (session, end) = (shown.plan.session, shown.plan.end);
        let (by_the_person, (looked, _)) = (shown.by_the_person(), seen);
        if !by_the_person && matches!(wish, Wish::Continue) {
            return Err(because(ONLY_A_PERSON, None));
        }
        if self.waits(session) {
            return Err(because(
                format!("The session {session} is writing its handoff already."),
                None,
            ));
        }
        // A session that ended is held by nobody, and is Hive's where Hive launched it and nobody took it up since.
        let of_hive = match end {
            Some(_) => looked.launched && looked.is_hives(),
            None => self.launcher(session, looked) == Launcher::Hive,
        };
        if !by_the_person && !of_hive {
            return Err(because(
                format!(
                    "The person started the session {session} by hand, so only they carry its work on."
                ),
                None,
            ));
        }
        let standing = shown.standing(looked);
        let decision = match wish {
            Wish::Rotate { word, asked } => self.rotates((word, asked), shown, seen, &standing)?,
            Wish::Continue | Wish::Prompt => self.returns(shown, looked, &standing)?,
        };
        match self.unknown() {
            Some(unknown) if shown.plan.asks.unknown_events != Some(unknown) => {
                let lost = lost(unknown.into());
                let (then, parameter) = match wish {
                    _ if !by_the_person => ("without a yes of the person", None),
                    // A prompt has no field for the yes.
                    Wish::Prompt => (
                        "without your yes. Go on with the session in place of the prompt, which asks you for it",
                        None,
                    ),
                    _ => ("without your yes, for each anew", Some(UNKNOWN_EVENTS)),
                };
                Err(because(
                    format!("{lost} Until then Hive starts no session {then}."),
                    parameter,
                ))
            }
            _ => Ok(decision),
        }
    }

    /// The same for a rotation, by the way that `word` names.
    fn rotates(
        &self,
        (word, asked): (Option<Word>, Asked),
        shown: &Shown,
        seen: Seen<'_>,
        standing: &Standing,
    ) -> Result<Decision, Refusal> {
        let (session, lives) = (shown.plan.session, shown.plan.end.is_none());
        let (looked, _) = seen;
        let by_the_person = shown.by_the_person();
        // No way goes where a process of somebody else may run, a pack neither: it would work on beside the next session.
        if self.is_outside(shown, looked) {
            let open = if lives {
                Some(format!("The session {session} {OUTSIDE}."))
            } else {
                // The command of a rotation has no field for a word on that.
                let open = self.open(session, &Asks::default());
                open.map(|open| open.message)
            };
            if let Some(open) = open {
                return Err(because(open, None));
            }
        }
        if let Some(why) = looked.beside(&shown.plan) {
            return Err(because(why, None));
        }
        if asked.account {
            return Err(because(
                "This build does not carry the work of an agent to an account that you name. Leave it out, and the router chooses one.",
                Some(ACCOUNT),
            ));
        }
        let way = by_the_person.then_some(WAY);
        if !cuts(Wish::Rotate { word, asked }, shown)
            && let Some(held) = self.held_by(shown, seen)
        {
            let mut words = format!("The session {session} {held}. Rotate it once that is over.");
            if by_the_person {
                words = format!("{words} {WITH_A_PACK}");
            }
            return Err(because(words, way));
        }
        let decision = by_hand(word, asked, standing, shown.large)
            .map_err(|why| because(format!("The agent does not rotate that way: {why}."), way))?;
        if decision.way == Way::Resume {
            return Err(because(
                format!(
                    "The context of the session {session} is small, so that it goes on costs less than a rotation. Send it a prompt, or name the way of the rotation."
                ),
                way,
            ));
        }
        Ok(decision)
    }

    /// The same for the return to a session that ended, by a command or by a prompt.
    fn returns(
        &self,
        shown: &Shown,
        looked: &Looked,
        standing: &Standing,
    ) -> Result<Decision, Refusal> {
        let session = shown.plan.session;
        if let Some(other) = shown.goes_on_in {
            return Err(because(
                format!("The agent goes on in the session {other} already."),
                None,
            ));
        }
        // Hive knows of each process that it starts whether it ended. Of any other that has to be proven.
        if self.is_outside(shown, looked) {
            if let Some(open) = self.open(session, &shown.plan.asks) {
                return Err(open);
            }
        } else if shown.plan.end.is_none() {
            return Err(because(
                format!("The session {session} has not ended. Send it a prompt."),
                None,
            ));
        }
        Ok(Self::back(shown, looked, standing))
    }

    /// What is done by the person's wish, once the way is decided.
    ///
    /// # Errors
    ///
    /// The answer to a wish that is not carried out, which says what the person can do.
    pub fn wished(&self, wish: Wish, shown: Shown) -> Result<Goes, Answer> {
        // The end that stands says that it was ended to rotate. Until the daemon lets it go it may run all the same, as where
        // nobody knows whether the end was carried out, and then it takes its prompt itself or says why not.
        if matches!(wish, Wish::Prompt) && self.held().contains(&shown.plan.session) {
            return Ok(Goes::InItsPlace);
        }
        let (mut looked, now) = self.read(&shown)?;
        if cuts(wish, &shown) {
            looked.saw.cuts();
        }
        let decision = self.judged(wish, &shown, (&looked, now.as_ref()));
        let decision = decision.map_err(refuses)?;
        if decision.way == Way::Resume {
            return Ok(Goes::InItsPlace);
        }
        // Whoever goes on with the work of a session that ended speaks to the agent.
        let wanted = if shown.by_the_person() || !matches!(wish, Wish::Rotate { .. }) {
            For::Person
        } else {
            For::Policy
        };
        let mut plan = shown.plan;
        plan.cause = decision.cause.unwrap_or(plan.cause);
        self.begin(plan, decision.way, wanted, looked).map(Goes::By)
    }
}

#[cfg(test)]
mod tests;
