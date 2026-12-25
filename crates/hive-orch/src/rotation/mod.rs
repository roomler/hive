//! Rotation: how the work of an agent goes on once its session cannot or should not
//! (`docs/concepts/rotation.md`).
//!
//! What stands here is pure: it reads no clock, no file and no store, and it is given what the
//! daemon knows.
//!
//! - [`await_handoff`]: what is carried on once the agent was asked for its handoff, whether it
//!   answers or not.
//! - [`decide`]: how the work goes on: the chart of the page as one function, a person who comes
//!   back to a session that ended, and a rotation by hand.
//! - [`policy`]: when a session rotates by itself, and when an idle one is asked for its handoff.
//!   A session that the person started by hand is left alone.
//! - [`price`]: the two numbers that Hive shows with each decision, what a resume would cost and
//!   what the rotation costs.
//! - [`record`]: the events of a rotation, which leave the run and the agent as they are.
//! - [`settings`]: the file with which the person switches policy on and sets its bounds.

pub mod await_handoff;
pub mod decide;
pub mod policy;
pub mod price;
pub mod record;
pub mod settings;
