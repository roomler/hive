//! Golden logs: a day of work as a recorded sequence of events, with what Hive shows of it.
//!
//! # The format
//!
//! A golden log is a folder with two files, as `FORMAT = 1` of the mock server defined it, and
//! the kit uses that format unchanged, naming it from the module of the mock through
//! [`format`](mod@format):
//!
//! - `events.jsonl` holds one stored text of an event on each line, in the order of the log. A
//!   line ends with one line feed, the file holds no carriage return, and the first line is the
//!   position 1. Each line is a text given to a store in the order of the file, and the rule of the
//!   store decides which text of an id stands: a line that comes first before the text that its id
//!   holds takes its place at its own position, and any other line under that id is kept out, as
//!   the format in `mock_api/golden.rs` says.
//! - `views.json` holds the number of the format, the facts of the installation and the
//!   checkpoints: after how many events, at which time, and what every view shows there.
//!
//! # What every golden log holds
//!
//! [`check::check`] holds a log to more than its format, and every log of the kit passes it:
//!
//! - one event of a kind that no build knows, and one event with a field in its envelope that no
//!   build knows, each kept as it is stored;
//! - a checkpoint at every place where a project moves in the project tree, and a checkpoint
//!   between an event of a run and the start of that run where the event comes first;
//! - around every session that the person started by hand, the start of the run that Hive writes
//!   around it;
//! - every text read by `ReadEvent::from_text`, and every event that reads passing the rules of
//!   `Event::new` under the id that it carries;
//! - no real name, path or value ([`crate::scrub::check`]).
//!
//! # How a log is made and kept
//!
//! A log is made by playing its scenario on the bench ([`crate::runner::bench`]), which writes
//! through [`build::LogBuilder`]. Its folder is added on purpose ([`hold::golden`]) and its files
//! are never written again: a test plays the scenario and holds each stored file to the file that
//! the play gives, byte for byte. That is the comparison while no stored text is of an older
//! version than the one that this build writes it in. A stored text stays as it was written, so
//! the first log that holds a text of an older version brings that text up to this build's
//! version, through `hive-core`, before the test compares it with the text that the play gives.
//!
//! # Later versions of the format
//!
//! `views.json` states its format, and [`format::GoldenLog::read`] reads every format that a
//! build ever read: a later format has a reader of its own beside the earlier one, which stays.
//! A stored event is read through `hive-core`, which writes it in the lowest version of its kind
//! that holds it and brings one stored in an older version up by the kind's upcast. The format
//! leaves that alone.

pub mod build;
pub mod check;
pub mod hold;
pub mod samples;
pub mod standing;

/// The format of a golden log. Its types and its reader live in the module of the mock server,
/// `mock_api/golden.rs`, and the kit names them from there through this module.
pub mod format {
    pub use crate::mock_api::golden::{
        AgentUses, Checkpoint, EVENTS, FORMAT, GoldenLog, GoldenViews, InstallationFacts, LogError,
        VIEWS, Views,
    };
}

use std::path::PathBuf;

/// The folder of the golden logs of the kit, in the source of this crate. The seed log of the
/// mock server stays where the mock keeps it.
pub fn logs() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("logs")
}
