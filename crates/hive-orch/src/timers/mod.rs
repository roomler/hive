//! Durable timers: the one place that keeps every timer of Hive, on the event log, so that a
//! restart or a night of sleep loses none and fires none twice (`docs/concepts/scheduler.md`).
//!
//! A timer is three events: `timer.set` names a job, the instant it is due and, in its envelope,
//! where it stands, `timer.fired` says that the job ran for it, and `timer.cancelled` says that it
//! will not run ([`record`]). A timer is in the log before it is in memory: the [`book::Book`] is
//! a projection of those events, it changes only by events that the store has committed, and it is
//! rebuilt from the log at every start of the daemon, as every projection of phase 1 is.
//!
//! A firing is one batch: the `timer.fired` of the timer, the events that its job writes, and the
//! `timer.set` of the next time of a job that comes again. The ids of a firing's events are drawn
//! from a source seeded by the timer's id and its due time ([`seed`]), so a firing written twice
//! holds one id twice, and the store keeps it once.
//!
//! The module is pure: no I/O, no clock and no thread.

pub mod book;
pub mod drive;
pub mod plan;
pub mod record;
pub mod seed;
pub mod when;
pub mod write;

#[cfg(test)]
mod points;

#[cfg(test)]
mod port;

#[cfg(test)]
mod kill;

#[cfg(test)]
mod tests;
