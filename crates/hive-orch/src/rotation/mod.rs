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
//! - [`kept`]: the documents that the log keeps of a session, whether its last handoff is current, and who
//!   gave its prompts.
//! - [`listen`]: what the log says of a session after it was asked for its handoff.
//! - [`policy`]: when a session rotates by itself, and when an idle one is asked for its handoff.
//!   A session that the person started by hand is left alone.
//! - [`price`]: the two numbers that Hive shows with each decision, what a resume would cost and
//!   what the rotation costs.
//! - `question`: which turn answers a question of Hive, which no id says.
//! - [`read`]: what runs in a session that lives, which no rotation ends unasked.
//! - [`record`]: the events of a rotation, which leave the run and the agent as they are.
//! - [`settings`]: the file with which the person switches policy on and sets its bounds.

pub mod await_handoff;
pub mod decide;
pub mod kept;
pub mod listen;
pub mod policy;
pub mod price;
mod question;
pub mod read;
pub mod record;
pub mod settings;
