//! Generators of the family of a timer: its set, its firing and its cancelling.

use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, duration, kind};
use super::{id, name, timestamp};
use crate::event::timer::{CancelWhy, Cancelled, Fired, Late, LateCause, Set, TimerOutcome};
use crate::id::TimerId;
use crate::time::Timestamp;

/// Any cause of a late firing.
pub fn late_cause() -> impl Strategy<Value = LateCause> {
    prop_oneof![Just(LateCause::Down), Just(LateCause::Away)]
}

/// Any outcome of a firing.
pub fn timer_outcome() -> impl Strategy<Value = TimerOutcome> {
    prop_oneof![
        Just(TimerOutcome::Ran),
        Just(TimerOutcome::Idle),
        Just(TimerOutcome::Failed),
    ]
}

/// Any reason to cancel a timer.
pub fn cancel_why() -> impl Strategy<Value = CancelWhy> {
    prop_oneof![
        Just(CancelWhy::Replaced),
        Just(CancelWhy::Unwanted),
        Just(CancelWhy::Off),
    ]
}

/// The data of any `timer.set`.
pub fn timer_set() -> impl Strategy<Value = Set> {
    (id(TimerId::new), name(), of(name()), timestamp()).prop_map(|(timer, job, key, due)| Set {
        timer,
        job,
        key,
        due,
    })
}

/// The data of any `timer.fired`: its job began at its time or after it, and a firing that was
/// late was late by the time from when it was due to when it began. A firing that began after the
/// time of its event breaks the rule of the kind, which [`event_of`](super::event_of) keeps.
pub fn timer_fired() -> impl Strategy<Value = Fired> {
    (
        id(TimerId::new),
        name(),
        timestamp(),
        duration(),
        of(late_cause()),
        timer_outcome(),
    )
        .prop_map(|(timer, job, due, after, cause, outcome)| {
            let began = due.checked_add(after).unwrap_or(Timestamp::MAX);
            let by = began.since(due).expect("a firing begins once it is due");
            Fired {
                timer,
                job,
                due,
                began,
                late: cause.map(|cause| Late { by, cause }),
                outcome,
            }
        })
}

/// The data of any `timer.cancelled`.
pub fn timer_cancelled() -> impl Strategy<Value = Cancelled> {
    (id(TimerId::new), name(), cancel_why()).prop_map(|(timer, job, why)| Cancelled {
        timer,
        job,
        why,
    })
}

pub(super) fn timer_kinds() -> Vec<Generator> {
    vec![
        kind(timer_set()),
        kind(timer_fired()),
        kind(timer_cancelled()),
    ]
}
