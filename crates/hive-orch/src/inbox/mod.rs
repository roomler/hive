//! The inbox: every needs-you item that waits for the person, in one list ordered by what the
//! wait costs, the answers to those items, and the standing rules that answer some of them for the
//! person (`docs/concepts/needs-you.md`).
//!
//! This module decides and the daemon acts. It reads events and facts and gives decisions: it
//! reads no clock, does no input or output and calls no model. The daemon follows the log with
//! [`record::Inbox`], asks [`source`] what to raise and [`due::due`] what falls due at a time: an
//! expiry, or the withdrawal of an item whose cause went away.
//!
//! The state of the inbox depends only on the set of events it took and on the time of the
//! question, never on the order in which they came: the rule of a projection of `hive-store`.

pub mod due;
pub mod item;
pub mod record;
pub mod source;

#[cfg(test)]
mod tests;
