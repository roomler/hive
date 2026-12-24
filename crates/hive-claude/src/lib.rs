//! Claude Code: launch stream, hooks, status line, transcript importer.
//!
//! Not built yet. Each module named below is a folder that belongs to one block of the build plan.
//! `plan/owners.toml` says which.

pub mod adapter;
pub mod background;
pub mod carry;
pub mod conversation;
pub mod hooks;
pub mod launch;
pub mod offers;
pub mod render;
pub mod reply;
pub mod sessions;
pub mod setup;
pub mod statusline;
pub mod steer;
pub mod telemetry;
pub mod transcript;
pub mod versions;
