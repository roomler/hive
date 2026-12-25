//! One item as the inbox holds it: the item as raised, every answer given to it, and where it
//! stands now.
//!
//! Where an item stands is a function of the set of its events. The first closing by time and
//! then by event id decides: an answer that closes it, its expiry, or its withdrawal. An answer of
//! the person closes any item. A standing rule's answer closes a permission, which it let through,
//! and leaves any other kind open with the rule's answer in force, until the person overturns it
//! or closes it with an answer of their own. What comes after the closing changes nothing of
//! where the item stands. The answer in force is the person's latest, and a rule's latest only
//! where the person gave none: no answer of a rule, however late, takes the place of the person's.

use core::fmt;

use hive_core::event::EventId;
use hive_core::event::permission::PermissionVerdict;
use hive_core::id::{AgentId, RunId, SessionId, TurnId};
use hive_core::needs::{Answer, NeedsYouKind, RaisedItem};
use hive_core::time::Timestamp;

/// The number of an item, as the person types it: its place among every item raised, by the time
/// it was raised and then by its id, from 1. The inbox keeps that place for every item, also once
/// the fold has forgotten the rest of it. It does not depend on the order in which events came,
/// and it does not move while the clock runs or as a group folds. Only an item raised earlier that
/// arrives late moves the numbers after it, and a client therefore answers by id, never by number.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Number(pub u32);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// An answer as one event gave it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Given {
    /// The event `needs_you.answered`.
    pub event: EventId,
    /// The answer, with its decider and its time from the envelope.
    pub answer: Answer,
}

impl Given {
    /// Whether it closes an item of `kind`: an answer of the person always, a rule's answer only
    /// for a permission.
    pub fn closes(&self, kind: &NeedsYouKind) -> bool {
        !self.answer.by.is_rule() || matches!(kind, NeedsYouKind::Permission { .. })
    }
}

/// Where an item stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum State {
    /// Nobody answered it.
    Open,
    /// A standing rule answered it, and it stays in the inbox with that answer in force until the
    /// person overturns it or closes it.
    Taken(Given),
    /// An answer closed it: the person's, or a standing rule's for a permission. It holds the
    /// answer in force.
    Answered(Given),
    /// Its deadline passed before an answer closed it.
    Expired {
        /// The event `needs_you.expired`.
        event: EventId,
        /// Its time.
        at: Timestamp,
    },
    /// What it asked about went away before an answer closed it.
    Withdrawn {
        /// The event `needs_you.withdrawn`.
        event: EventId,
        /// The event that took its cause away.
        cause: EventId,
        /// The time of the withdrawal.
        at: Timestamp,
    },
}

impl State {
    /// Whether it waits for the person: open, or taken by a rule and not yet closed.
    pub fn waits(&self) -> bool {
        matches!(self, Self::Open | Self::Taken(_))
    }
}

/// What became of a request for a permission.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The harness decided it, as `permission.decided` says.
    Decided(PermissionVerdict),
    /// The harness did not decide it, and what waited on it ended ([`super::record`]). Never shown as
    /// allowed.
    Undecided,
    /// Nothing that ends it came yet, and the harness decided nothing.
    Pending,
}

/// When the person put an item aside, and until when.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Deferral {
    /// The event `needs_you.deferred`.
    pub event: EventId,
    /// When it was put aside.
    pub at: Timestamp,
    /// Until when.
    pub until: Timestamp,
}

/// What closes an item.
#[derive(Clone, Copy)]
enum Closing {
    /// An answer that closes it.
    Answer,
    /// The expiry.
    Expiry,
    /// The withdrawal, with the event of its cause.
    Withdrawal(EventId),
}

/// One item of the inbox.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// The item as raised.
    pub raised: RaisedItem,
    /// The event `needs_you.raised`, the earliest by time and then by id where two raised the
    /// item.
    pub raised_by: EventId,
    /// When it was raised.
    pub raised_at: Timestamp,
    /// Its run, or `None` for an item at the installation.
    pub run: Option<RunId>,
    /// The agent that asked, or `None` where Hive raised it.
    pub agent: Option<AgentId>,
    /// The session it sits at, where the envelope names one.
    pub session: Option<SessionId>,
    /// The turn it sits at, where the envelope names one.
    pub turn: Option<TurnId>,
    /// Every answer given to it, by time and then by event id.
    pub answers: Vec<Given>,
    /// The expiry, the earliest by time and then by id.
    pub expired: Option<(EventId, Timestamp)>,
    /// The withdrawal and its cause, the earliest by time and then by id.
    pub withdrawn: Option<(EventId, EventId, Timestamp)>,
    /// The deferral in force: the latest by time and then by id.
    pub deferred: Option<Deferral>,
    /// How often the secret that it is about was found in its session, which grows while the item stands
    /// ([`super::exposed`]). 0 for an item of another kind.
    pub found: usize,
}

impl Entry {
    /// Where it stands: the first closing by time and then by event id, as the module says.
    pub fn state(&self) -> State {
        let kind = &self.raised.kind;
        let answered = self
            .answers
            .iter()
            .find(|given| given.closes(kind))
            .map(|given| ((given.answer.at, given.event), Closing::Answer));
        let expired = self
            .expired
            .map(|(event, at)| ((at, event), Closing::Expiry));
        let withdrawn = self
            .withdrawn
            .map(|(event, cause, at)| ((at, event), Closing::Withdrawal(cause)));
        let first = [answered, expired, withdrawn]
            .into_iter()
            .flatten()
            .min_by_key(|(key, _)| *key);
        let in_force = self.answer().cloned();
        match (first, in_force) {
            (None, None) => State::Open,
            (None, Some(given)) => State::Taken(given),
            (Some((_, Closing::Answer)), Some(given)) => State::Answered(given),
            (Some(((at, event), Closing::Expiry)), _) => State::Expired { event, at },
            (Some(((at, event), Closing::Withdrawal(cause))), _) => {
                State::Withdrawn { event, cause, at }
            }
            // A closing answer is an answer, so the answer in force is there.
            (Some((_, Closing::Answer)), None) => State::Open,
        }
    }

    /// The answer in force: the person's latest by time and then by event id, or a rule's latest
    /// where the person gave none.
    pub fn answer(&self) -> Option<&Given> {
        let persons = |given: &&Given| !given.answer.by.is_rule();
        (self.answers.iter().rev().find(persons)).or_else(|| self.answers.last())
    }

    /// Whether it stands aside at `at`.
    pub fn deferred_at(&self, at: Timestamp) -> bool {
        self.deferred.is_some_and(|deferral| deferral.until > at)
    }
}
