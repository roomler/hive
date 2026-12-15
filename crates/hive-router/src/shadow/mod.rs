//! Shadow mode: for every session that Hive sees, the placement the rules would have chosen and
//! what it would have cost, without changing anything (`docs/concepts/router.md`, three levels of
//! control).
//!
//! - [`ledger`]: the projection of what a shadow decision needs and what it decided: the project
//!   of each run, the role and the name of each agent, the start of each session, and the
//!   `placement.decided` of the level `shadow` of each session.
//! - [`decide`]: a session's facts at its start made a request `For::Observed`, routed, and the
//!   event that records it.
//! - [`writer`]: which sessions wait for a decision, and the events that the daemon writes for
//!   them.
//! - [`kind`]: the kind of a session that the person started by hand, where a fact decides it.
//! - [`predict`]: the measured and the predicted cost of a session, request by request, by the one
//!   function that prices.
//! - [`drift`]: whether the model that answered a request is the one it asked for.
//!
//! A shadow decision is a `placement.decided` at the level `shadow`, a kind of the core already:
//! the record of a session never takes it (its placement is the observed one, or the last decided
//! at `enforce`), so it changes nothing in any session.

pub mod decide;
pub mod drift;
pub mod kind;
pub mod ledger;
pub mod predict;
#[cfg(test)]
pub(crate) mod world;
pub mod writer;
