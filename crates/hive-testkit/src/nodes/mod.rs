//! The node runner: the selftest of the release on the real nodes of the test landscape, through a
//! carrier that already reaches them, from the home.
//!
//! The parts:
//!
//! - [`landscape`]: the test landscape, a file under `~/.hive/landscapes/` that lists the test
//!   nodes by the names the person gave them, with their tags. The repository holds a version
//!   without names, `docs/testing/landscape.example.toml`.
//! - [`cells`]: the table of the kinds of node against the checks of each phase, and the cells
//!   that each block names.
//!
//! **Names stay at home.** The names of the nodes are read from the home of the person and from
//! the carrier, and stay there. What leaves the home names each node by its tags.

pub mod cells;
pub mod landscape;

#[cfg(test)]
mod tests;

/// The tag that every node of a test landscape carries in the landscape, and that the runner will
/// also ask of each node at the carrier.
pub const TEST_TAG: &str = "hive-test";
