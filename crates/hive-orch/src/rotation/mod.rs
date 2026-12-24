//! Rotation: how the work of an agent goes on once its session cannot or should not
//! (`docs/concepts/rotation.md`).
//!
//! What stands here is pure: it reads no clock, no file and no store, and it is given what the
//! daemon knows.
//!
//! - [`decide`]: how the work goes on: the chart of the page as one function, a person who comes
//!   back to a session that ended, and a rotation by hand.
//! - [`price`]: the two numbers that Hive shows with each decision, what a resume would cost and
//!   what the rotation costs.
//! - [`record`]: the events of a rotation, which leave the run and the agent as they are.

pub mod decide;
pub mod price;
pub mod record;
