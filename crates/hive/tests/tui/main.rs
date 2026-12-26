//! The tests of `hive tui` that need the binary, a server, or both: block B16.
//!
//! - `snapshot`: every checkpoint of every golden log, at 80, 120 and 200 columns. The mock server
//!   of the kit serves the log, held, and releases it to each checkpoint in turn. The cockpit loads
//!   through the client of the command line, as the binary does, draws on a screen of text, and
//!   the text is held to `crates/hive/fixtures/tui/<log>.<width>.txt` (`hold::snapshot`, written
//!   anew with `HIVE_SNAPSHOT=write`).
//! - `ends`: a scenario runs while the cockpit is open, and the final frame equals the snapshot of
//!   its last checkpoint, against the mock server, which holds its log and releases it.
//! - `pty`: the binary in a pseudo-terminal on the three systems, against `hive daemon` over the
//!   seed log: it starts, draws, takes a key, quits, and leaves the terminal as it found it; a
//!   cockpit that panics leaves it so too.
//! - `budget`: the first frame within 200 ms of the start, a frame of forty cards within its
//!   budget, and a frame of a thousand cards with long shared names within the 250 ms between two
//!   live frames, each held by the timeout of a channel, on the answers of `hive daemon` over the
//!   golden log `export-214`.
//! - `connections`: several loads over `hive daemon` go over one connection, a daemon that stopped and
//!   started again between two loads is found, and an answer without the proof ends a load.
//! - `console`: on Windows, the binary started without a console, as a shortcut starts it, opens one
//!   of its own and draws there.
//! - `served`: `hive daemon` of this build over a home whose store holds a golden log.
//!
//! The tests come with the steps that build what they hold.

mod budget;
mod connections;
#[cfg(windows)]
mod console;
mod ends;
mod pty;
mod served;
mod snapshot;
