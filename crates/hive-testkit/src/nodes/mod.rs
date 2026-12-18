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
//! - [`carrier`]: the one interface to a carrier, [`carrier::Carrier`]: list the nodes, run one
//!   command on one node. Roomler's command line is the one carrier until Hive's own routes and
//!   node agents (blocks B53, B54, B58) are a second. The fake carrier of the kit answers like
//!   Roomler's command line, its failures included, and runs the command on this computer.
//! - [`shell`]: the shells of the nodes.
//!
//! **Time.** Every command has a limit under the carrier's own for one command, and the runner's
//! wait for the carrier's program is that limit and a margin, read from the real clock through
//! [`crate::runner::process::Deadline`], the one reading of that clock in the kit.
//!
//! **Names stay at home.** The names of the nodes are read from the home of the person and from
//! the carrier, and stay there. What leaves the home names each node by its tags.

pub mod carrier;
pub mod cells;
pub mod landscape;
pub mod shell;

#[cfg(test)]
mod tests;

/// The tag that every node of a test landscape carries in the landscape, and that the runner will
/// also ask of each node at the carrier.
pub const TEST_TAG: &str = "hive-test";
