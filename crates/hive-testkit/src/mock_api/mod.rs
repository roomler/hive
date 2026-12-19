//! The mock server of the API contract (`hive_api::contract`), which answers from a golden log.
//!
//! A test starts it with [`MockApi::start`] and the [`Options`] of a golden log and a home, and
//! gets its address and its token. With [`Options::hold`] nothing of the log is released until
//! [`MockApi::release`], so that a test drives what the views and the stream show. Dropping the
//! server stops it. The program `hive-mock-api` runs it from the command line.
//!
//! A golden log is a folder of two files, the log and the views that its builder intends at named
//! positions of it. Its format is written down in [`golden`], and the rest of the test kit (B06)
//! names it from there. Until B06 provides its golden logs, [`seed`] builds the one log that stands
//! in for them, `logs/seed/`, from events made through the constructors of `hive-core`.
//!
//! The client of the mock's checks (`client.rs`) and its framing of HTTP (`http.rs`) are open to
//! the rest of the test kit, so that the kit holds one client and one framing of HTTP.
//!
//! # Making the derived files again
//!
//! What follows from `hive-core` is written by code, checked in, and held to the code by tests,
//! byte for byte: the two files of the seed log, then the examples of the routes that hold an
//! event or a view, then the document of the API. After a change to `hive-core`, such as the data
//! of a kind, they are made again in this order, from the root of the repository:
//!
//! 1. `HIVE_SEED=write cargo test -p hive-testkit --lib mock_api::seed`, which writes the two
//!    files of `logs/seed/` anew.
//! 2. `rm crates/hive-testkit/src/mock_api/examples/*.json`, then
//!    `HIVE_GOLDEN=add cargo test -p hive-testkit --lib mock_api::check`, which adds an example
//!    for each route from the new seed log, and never writes one that is there.
//! 3. `HIVE_OPENAPI=write cargo test -p hive-api`, which writes `crates/hive-api/openapi.json`
//!    anew from the types of the contract.
//!
//! Each step runs under `cargo test` and refuses to run under nextest, which runs every test in a
//! process of its own. On a tree where nothing changed, the three steps change no file. The diff
//! that they leave is what a review reads.

// A check says what it found: no `unwrap`, in the code and in its tests alike. The test of
// `words.rs` holds the messages of `assert!` and `expect`.
#![deny(clippy::unwrap_used)]

pub mod check;
pub(crate) mod client;
pub mod golden;
pub(crate) mod http;
mod screen;
pub mod seed;
mod serve;
mod words;

pub use http::HEAD_MOST;
pub use serve::{
    CONNECTIONS_MOST, LATER, MockApi, Options, REQUEST_MOST_MS, StartError, Wire, draw, inbox,
    tasks,
};

use std::path::PathBuf;

/// The folder of the golden logs that the mock server is held to, in the source of this crate.
pub fn logs() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("mock_api")
        .join("logs")
}
