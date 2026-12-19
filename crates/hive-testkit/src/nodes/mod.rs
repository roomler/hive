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
//! - [`shell`]: the quoting that each target shell needs, and the refusal of what it cannot quote.
//! - [`remote`]: every command that the runner sends to a node, each one line for the shell of
//!   that node: the probe, the fetch, the sum and the unpack of the release, the selftest, the
//!   clean, and the drop from the superuser to the node's user.
//! - [`release`]: the release that the nodes fetch, the name of its archive for each target, and
//!   its checksums, which the home reads over its own path.
//! - [`probe`]: what the first command of a node says of it: its system, who the carrier runs
//!   commands as, the tools it has.
//! - [`check`]: the check across the landscape, and first the nodes that it refuses before any
//!   command.
//! - [`report`]: the report of the selftest, as the runner reads it.
//! - [`table`]: the table of a check, which names each node by its tags.
//! - [`cli`]: the program `hive-nodes-check`, which `just nodes-check` runs.
//! - [`publish`]: the step that refuses a table or a report that holds a name of the landscape or
//!   of the carrier, an address, a path of a home, or a name of this computer.
//! - [`files`]: the list of every file and folder under a folder, and what differs between two
//!   lists, with which a test holds that a run left a folder as it found it.
//!
//! **Time.** Every command has a limit under the carrier's own for one command, and the runner's
//! wait for the carrier's program is that limit and a margin, read from the real clock through
//! [`crate::runner::process::Deadline`], the one reading of that clock in the kit.
//!
//! **Names stay at home.** The names of the nodes are read from the home of the person and from
//! the carrier, and stay there. What leaves the home names each node by its tags.

pub mod carrier;
pub mod cells;
pub mod check;
pub mod cli;
pub mod files;
pub mod landscape;
pub mod probe;
pub mod publish;
pub mod release;
pub mod remote;
pub mod report;
pub mod shell;
pub mod table;

#[cfg(test)]
mod tests;

/// The tag that every node of a test landscape carries in the landscape, and that the runner will
/// also ask of each node at the carrier.
pub const TEST_TAG: &str = "hive-test";
