//! The daemon over its socket, as its clients reach it: the examples of the contract, the door on
//! every route, the live stream, the hooks, gap recovery under the fault proxy, the definition files
//! of the home, a restart, the start at logon, the manifest of the program on Windows and what it
//! does, the keeper of a launched session, the export of telemetry, the import of transcripts, the
//! receiver of telemetry, the words of a sender that no line repeats, what the log says of a hook that
//! nobody judged, and load.
//!
//! Each test but that of the manifest starts a daemon of its own in a home of its own, on a port
//! that the system picks, with the simulated clock of the test kit where the test reads what the
//! daemon writes, and moves the clock by hand. The tests that start the binary as a process find it
//! through the runner of the kit (`runner::server::Daemon`). No test reads the real clock or waits
//! for real time but through the deadline of the kit (`hive_testkit::runner::process::Deadline`): the
//! bounds of its waits, and the budget of each answer and the time of the run of the test of load,
//! which waits for neither (`load.rs`).

mod collector;
mod commands;
#[cfg(windows)]
mod console;
mod door;
mod examples;
mod export;
mod gaps;
// The golden views of the kit as the server reads its views, which the test of the server shares
// with the test of the examples (its module doc); the examples use its views alone.
#[path = "../server/golden.rs"]
#[expect(
    dead_code,
    reason = "the examples use the views of a checkpoint, not the store of a log"
)]
mod golden;
mod hooks;
mod import;
mod keep;
mod live;
mod load;
mod logon;
#[cfg(windows)]
mod manifest;
mod registry;
mod restart;
mod telemetry;
mod unheard;
mod unjudged;
mod unsaid;
