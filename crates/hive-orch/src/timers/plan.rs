//! A look: what the scheduler does at one time, from the book and from what each job wants.
//!
//! A look is given the time, read once by its caller, and the time the daemon opened. It sets the
//! timers that a job wants and the book lacks, cancels those that the book holds and no job wants,
//! and fires each live timer that is due, in the order of the times they were due and then of
//! their ids. The sets and the cancels come first, then the firings. A timer due before the daemon
//! opened fires late by cause `down`; one that begins more than [`ON_TIME_MS`] after its due time
//! while the daemon ran fires late by cause `away`.
//!
//! A timer of a job that is off, or that this build or these settings do not know, is cancelled
//! as `off` and never fires. A wish that is gone cancels its timer as `unwanted`, and a wish whose
//! due time changed cancels its timer as `replaced` and sets a new one. A wish whose timer has
//! fired at its due time is not set again, also where the wish had another due time since: the
//! timer of that one is `unwanted` then. While a timer whose wish changed is in flight, it stands
//! beside the new one at one place and key, and the wish keeps the one of its own due time.
//!
//! A job that comes again wants one timer, of the installation and of no key: at the next time of
//! its rule after its last firing, or after the look where it never fired. A timer not yet due
//! that no longer keeps the rule, as after the clock was moved back past its last firing or the
//! zone of the installation changed, is cancelled and set again; so a clock moved back holds no
//! job back by more than its rule. A job that missed several of its times while nothing looked
//! fires once, late, and its next time follows that firing: Hive's own jobs never catch up on what
//! they missed.
//!
//! Such a job may want its timer now, as one that the person starts by hand: a timer that is still to
//! come is replaced by one that is due at the look, and one that is due, or that fires, stays. The next
//! time of its rule then follows that firing. The driver holds such a wish back while the timer of the
//! job is in flight, so that a clock set back starts no second one beside it.
//!
//! A look changes nothing: its steps are written by its caller, and the book changes only by the
//! events that the store commits.

use std::collections::BTreeSet;

use hive_core::time::Timestamp;

use super::book::{Book, Entry};
use super::record::{CancelWhy, JobName, Late, LateCause, Place, TimerId, TimerKey};
use super::when::{Rule, When};

/// The longest that the scheduler waits between two looks, whatever its next timer: the timer of
/// the system may stand still while the machine sleeps, and a look reads the time again.
pub const LOOK_EVERY: core::time::Duration = core::time::Duration::from_secs(15);

/// How long after its due time a timer may begin and still be on time, in milliseconds.
pub const ON_TIME_MS: u64 = 1_000;

/// The time of a look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    /// The time now, read once.
    pub now: Timestamp,
    /// When the daemon opened.
    pub opened: Timestamp,
}

/// What a job wants of its timers at a look.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Want {
    /// None: the job is off, and its live timers are cancelled.
    Off,
    /// One timer of the installation, at the times of a rule.
    Again(When),
    /// One timer of the installation, as [`Want::Again`], that is due now: a job that the person
    /// started by hand, or one whose first firing waits for no interval.
    Now(When),
    /// These timers, one for each place and key, as a job that watches sessions wants.
    These(Vec<Wish>),
}

/// A timer that a job wants live.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Wish {
    /// Where it stands.
    pub place: Place,
    /// Its key.
    pub key: Option<TimerKey>,
    /// When it is due.
    pub due: Timestamp,
}

/// One step of a look.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    /// Set a timer of a job.
    Set {
        /// The job.
        job: JobName,
        /// The timer wanted.
        wish: Wish,
    },
    /// Cancel a timer.
    Cancel {
        /// The timer.
        timer: TimerId,
        /// Its job.
        job: JobName,
        /// Why.
        why: CancelWhy,
    },
    /// Fire a timer: run its job.
    Fire(Firing),
}

/// A timer to fire.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Firing {
    /// The timer.
    pub timer: TimerId,
    /// The job.
    pub job: JobName,
    /// Where it stands.
    pub place: Place,
    /// Its key.
    pub key: Option<TimerKey>,
    /// When it was due.
    pub due: Timestamp,
    /// How late it fires.
    pub late: Option<Late>,
}

/// How long the caller waits before the next look: until the next timer, but never longer than
/// [`LOOK_EVERY`], and nothing where a timer is due.
pub fn wait(book: &Book, now: Timestamp) -> core::time::Duration {
    match book.next() {
        Some(next) => next.since(now).map_or(core::time::Duration::ZERO, |left| {
            core::time::Duration::from_millis(left.as_millis()).min(LOOK_EVERY)
        }),
        None => LOOK_EVERY,
    }
}

/// Whether a timer due at `due` and begun at `began` is late, and why: by cause `down` where it
/// was due before the daemon opened at `opened`, and by cause `away` where it begins more than
/// [`ON_TIME_MS`] after its due time while the daemon ran.
pub fn late(due: Timestamp, began: Timestamp, opened: Timestamp) -> Option<Late> {
    let by = began.since(due)?;
    if due < opened {
        Some(Late {
            by,
            cause: LateCause::Down,
        })
    } else if by.as_millis() > ON_TIME_MS {
        Some(Late {
            by,
            cause: LateCause::Away,
        })
    } else {
        None
    }
}

/// The due time of the timer that a job that comes again wants where it has none live: the next
/// time of its rule after its last firing, or after `now` where it never fired or where that time
/// is still to come and no longer keeps the rule. A time after the last firing that has passed is
/// kept, so the job fires once, late, for all the times it missed.
pub fn again(book: &Book, job: &JobName, when: &When, now: Timestamp) -> Option<Timestamp> {
    let last = book.fired(job).iter().map(|(_, fired)| fired.began).max();
    match last.and_then(|last| when.next_after(last)) {
        Some(due) if due <= now || when.keeps(due, now) => Some(due),
        _ => when.next_after(now),
    }
}

/// The steps of a look: the sets and the cancels first, job by job in the order of `wants`, then
/// the cancels of the timers of jobs that `wants` does not name, then the firings in the order of
/// their due time and then of their id. A job named twice in `wants` is read at its first.
pub fn look(book: &Book, wants: &[(JobName, Want)], at: Look) -> Vec<Step> {
    let live = book.live();
    let mut steps = Vec::new();
    let mut known = BTreeSet::new();
    for (job, want) in wants {
        if !known.insert(job) {
            continue;
        }
        let mine: Vec<(TimerId, &Entry)> = live
            .iter()
            .filter(|(_, entry)| &entry.job == job)
            .copied()
            .collect();
        match want {
            Want::Off => {
                for (timer, _) in &mine {
                    steps.push(cancel(*timer, job, CancelWhy::Off));
                }
            }
            Want::Again(when) => look_again(book, job, when, &mine, at.now, &mut steps),
            Want::Now(when) => match mine.iter().find(|(_, entry)| is_the_one(entry)) {
                // It is due already, or it is firing.
                Some((_, entry)) if entry.due <= at.now => {
                    look_again(book, job, when, &mine, at.now, &mut steps);
                }
                _ => {
                    for (timer, entry) in &mine {
                        let why = if is_the_one(entry) {
                            CancelWhy::Replaced
                        } else {
                            CancelWhy::Unwanted
                        };
                        steps.push(cancel(*timer, job, why));
                    }
                    steps.push(set(job, Place::default(), None, at.now));
                }
            },
            Want::These(wishes) => look_these(book, job, wishes, &mine, &mut steps),
        }
    }
    for (timer, entry) in &live {
        if !known.contains(&entry.job) {
            steps.push(cancel(*timer, &entry.job, CancelWhy::Off));
        }
    }
    let cancelled: BTreeSet<TimerId> = steps
        .iter()
        .filter_map(|step| match step {
            Step::Cancel { timer, .. } => Some(*timer),
            _ => None,
        })
        .collect();
    for (timer, entry) in live {
        if entry.due <= at.now && !cancelled.contains(&timer) {
            steps.push(Step::Fire(Firing {
                timer,
                job: entry.job.clone(),
                place: entry.place,
                key: entry.key.clone(),
                due: entry.due,
                late: late(entry.due, at.now, at.opened),
            }));
        }
    }
    steps
}

/// Whether a timer is the one of a job that comes again: of the installation and of no key.
pub(super) fn is_the_one(entry: &Entry) -> bool {
    entry.place == Place::default() && entry.key.is_none()
}

/// The steps of a job that comes again: it keeps its one timer of the installation and of no key,
/// sets it again where it is still to come and no longer keeps the rule, and cancels every other
/// as unwanted.
fn look_again(
    book: &Book,
    job: &JobName,
    when: &When,
    mine: &[(TimerId, &Entry)],
    now: Timestamp,
    steps: &mut Vec<Step>,
) {
    let mut kept = false;
    for (timer, entry) in mine {
        let the_one = !kept && is_the_one(entry);
        if !the_one {
            steps.push(cancel(*timer, job, CancelWhy::Unwanted));
            continue;
        }
        kept = true;
        if entry.due > now && !when.keeps(entry.due, now) {
            steps.push(cancel(*timer, job, CancelWhy::Replaced));
            if let Some(due) = when.next_after(now) {
                steps.push(set(job, Place::default(), None, due));
            }
        }
    }
    if !kept && let Some(due) = again(book, job, when, now) {
        steps.push(set(job, Place::default(), None, due));
    }
}

/// The steps of a job that wants these timers: the timers that no wish wants are cancelled as
/// unwanted, a wish keeps the timer of its place, its key and its due time, and any other wish is
/// set, in place of a timer of its place and key where one is live, unless its timer has fired at
/// that due time. Of two wishes of one place and key, the first counts.
fn look_these(
    book: &Book,
    job: &JobName,
    wishes: &[Wish],
    mine: &[(TimerId, &Entry)],
    steps: &mut Vec<Step>,
) {
    let mut matched = BTreeSet::new();
    let mut wished = BTreeSet::new();
    let mut sets = Vec::new();
    for wish in wishes {
        if !wished.insert((wish.place, wish.key.clone())) {
            continue;
        }
        let live = || {
            mine.iter()
                .filter(|(_, entry)| entry.place == wish.place && entry.key == wish.key)
        };
        if let Some((timer, _)) = live().find(|(_, entry)| entry.due == wish.due) {
            matched.insert(*timer);
        } else if !fired_at(book, job, wish) {
            if let Some((timer, _)) = live().next() {
                matched.insert(*timer);
                sets.push(cancel(*timer, job, CancelWhy::Replaced));
            }
            sets.push(set(job, wish.place, wish.key.clone(), wish.due));
        }
    }
    for (timer, _) in mine {
        if !matched.contains(timer) {
            steps.push(cancel(*timer, job, CancelWhy::Unwanted));
        }
    }
    steps.extend(sets);
}

/// Whether a timer of the job, at the place and key of the wish, has fired at its due time.
fn fired_at(book: &Book, job: &JobName, wish: &Wish) -> bool {
    book.fired(job).iter().any(|(_, fired)| {
        fired.due == wish.due
            && book
                .entry(fired.timer)
                .is_some_and(|entry| entry.place == wish.place && entry.key == wish.key)
    })
}

/// The step that cancels a timer.
fn cancel(timer: TimerId, job: &JobName, why: CancelWhy) -> Step {
    Step::Cancel {
        timer,
        job: job.clone(),
        why,
    }
}

/// The step that sets a timer.
fn set(job: &JobName, place: Place, key: Option<TimerKey>, due: Timestamp) -> Step {
    Step::Set {
        job: job.clone(),
        wish: Wish { place, key, due },
    }
}

#[cfg(test)]
mod tests;
