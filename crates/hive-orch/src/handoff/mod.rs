//! The handoff: what the agent of a session writes for its next generation, in one more turn
//! (`docs/concepts/rotation.md`).
//!
//! - [`format`]: the one format of a handoff and a pack, its nine sections and the front matter
//!   that Hive writes from the events and never reads back.
//! - [`ask`]: what the agent is asked, and what is taken from its answer.
//! - [`carried`]: a handoff or a pack that passed the sanitizer, the only form in which one is
//!   stored or sent.

pub mod ask;
pub mod carried;
pub mod format;
