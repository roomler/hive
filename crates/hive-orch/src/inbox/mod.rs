//! The inbox: every needs-you item that waits for the person, in one list ordered by what the
//! wait costs, the answers to those items, and the standing rules that answer some of them for the
//! person (`docs/concepts/needs-you.md`).
//!
//! This module decides and the daemon acts. It reads events and facts and gives decisions: it
//! reads no clock, does no input or output and calls no model. The daemon follows the log with
//! [`record::Inbox`], asks [`source`] what to raise and [`due::due`] what falls due at a time: an
//! expiry, or the withdrawal of an item whose cause went away, and [`due::takes`] what a standing
//! rule takes, where [`way::way`] says that its answer reaches whoever asked. [`rank::rank`]
//! gives the items that wait in the order of what their wait costs, from the facts of
//! [`facts::StoreFacts`], and [`note::line`] the line that says that cost. [`answer`] checks an
//! answer or a deferral of the person before the daemon writes it, and [`give::gives`] says which
//! answers go into the sessions that asked. [`confirm::compare`] holds the
//! standing rules that the files declare against those that the person confirmed, and says which of
//! both are in force ([`confirm::in_force`]), each in the places alone that the person confirmed.
//!
//! The state of the inbox depends only on the set of events it took and on the time of the
//! question, never on the order in which they came: the rule of a projection of `hive-store`.

pub mod answer;
pub mod confirm;
pub mod due;
pub mod exposed;
pub mod facts;
pub mod give;
pub mod item;
pub mod note;
pub mod rank;
pub mod record;
pub mod rules;
pub mod source;
pub mod way;

#[cfg(test)]
mod tests;
