//! The daemon's part of rotation (block B35, `docs/concepts/rotation.md`).
//!
//! Not built yet. What it holds so far is the word of the harness on a session ([`word`]), and the rows that hold the
//! reading of a session that lives ([`hive_orch::rotation::read`]) to what the hooks of a harness give.

pub mod word;

#[cfg(test)]
mod read;
