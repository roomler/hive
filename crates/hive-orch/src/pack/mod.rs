//! The pack: a digest of a session's transcript, built with no model call, for a session that is
//! gone, or whose context is large and whose cache is cold (`docs/concepts/rotation.md`).
//!
//! - [`gather`]: reads a transcript line by line, in the form that is one for every harness
//!   (`hive_adapter::Line`), and gives the nine sections of a handoff.
//! - [`tools`]: what the tools of a harness do, by the names that the harness gives them: which
//!   file a call read or changed, which command it ran and which task it moved.

pub mod gather;
pub mod tools;
