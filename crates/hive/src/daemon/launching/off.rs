//! What stands for the part that holds the launched sessions where it did not start: the refusal of
//! its commands, and a word in the home that says why it is off.
//!
//! The daemon serves without the part, and nothing else of it needs the part to know a launched
//! session: the hub keeps the launches that the start read from the home (`launching.rs`), the watch
//! reads the records of the keepers (`watch/keepers.rs`), and the tree says of which sessions the log
//! holds a launch. So such a session stays one that Hive launched, and none ends since the part is off.
//!
//! The word is the file [`OFF_FILE`] of the home. It names the process of the daemon that wrote it, by
//! its id and the time at which the system made it, as the word of a start does (`starting.rs`), so
//! that of a daemon that is gone says nothing. A part that starts removes it. It is a help to the
//! person, and one that cannot be written is passed over: the log says the same.
//!
//! Where the folder of the sessions does not list, the daemon asks it again and starts the part once it lists
//! (`launching.rs`). Each of the three says so, and that the rules are asked of every session until then.

use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::path::Path;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::resource::Resource;
use hive_api::server::{Asking, problem};
use serde::{Deserialize, Serialize};

use crate::daemon::home::{create_own, read_own};
use crate::daemon::inbox::send::{HeldSessions, ToSession, Told};
use crate::daemon::launched::part::NotHeld;
use crate::daemon::parts::Serve;
use crate::daemon::served::{Reply, Serving};
use crate::daemon::sources::{Process, Seen, process, seen};

/// The name of the file in the home that says that the part is off, and why.
pub const OFF_FILE: &str = "launched-off.json";

/// The most bytes of [`OFF_FILE`] that a reader reads.
const OFF_MOST: usize = 16 * 1024;

/// The most characters of the reason that the word holds.
const WHY_MOST: usize = 1_000;

/// The word as the file holds it.
#[derive(Serialize, Deserialize)]
struct Word {
    /// The id of the process of the daemon.
    process: u32,
    /// The time at which the system made that process.
    made: u64,
    /// Why the part did not start.
    why: String,
    /// Whether the daemon asks again by itself, so that no restart is needed once the reason is mended.
    again: bool,
}

/// What a running daemon says of its part that is off ([`said`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Said {
    /// Why it did not start.
    pub why: String,
    /// Whether the daemon asks again by itself, so that no restart is needed once the reason is mended.
    pub again: bool,
}

/// What the daemon that runs over `home` says of its part that is off, or `None` where no running daemon says
/// that it is.
pub fn said(home: &Path) -> Option<Said> {
    let bytes = read_own(&home.join(OFF_FILE), OFF_MOST).ok()?;
    let word: Word = serde_json::from_slice(&bytes).ok()?;
    let daemon = Process {
        id: word.process,
        made: word.made,
    };
    (seen(daemon.id) == Seen::Runs(daemon)).then_some(Said {
        why: word.why,
        again: word.again,
    })
}

/// Takes the word of an earlier start back.
pub(super) fn over(home: &Path) -> io::Result<()> {
    removed(&home.join(OFF_FILE))
}

/// Removes the file at `path`, where one is there.
fn removed(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// A part that did not start: what the daemon says of it, and the answer to every command of a session until it
/// runs, which is a refusal with the reason that writes nothing.
pub(super) struct Off {
    /// Why it did not start.
    why: String,
    /// Whether the daemon asks the folder of the sessions again, and starts the part once it lists.
    again: bool,
}

impl Off {
    /// The part that did not start for `error`, which the daemon tries `again` where the folder of the
    /// sessions did not list, or not before its next start.
    pub(super) fn of(error: &io::Error, again: bool) -> Self {
        let more = if again {
            ". Which sessions Hive launched is not known, so the rules are asked of every session of Claude Code, those that a person started by hand among them, and their decisions are recorded, also for a call that the harness did not hold for them. That lasts until the folder lists, for which the daemon asks it twice a minute"
        } else {
            ""
        };
        Self {
            why: format!("{error}{more}"),
            again,
        }
    }

    /// Writes into `home` that the part of this daemon is off: beside its place and moved onto it, so that a
    /// reader finds a whole word or none.
    pub(super) fn say(&self, home: &Path) -> io::Result<()> {
        let Some(this) = process(std::process::id()) else {
            // A process that the system does not name writes no word that a reader would take.
            return Ok(());
        };
        let word = Word {
            process: this.id,
            made: this.made,
            why: self.why.chars().take(WHY_MOST).collect(),
            again: self.again,
        };
        let beside = home.join(format!("{OFF_FILE}.new"));
        removed(&beside)?;
        create_own(&beside)?.write_all(&serde_json::to_vec(&word).map_err(io::Error::other)?)?;
        fs::rename(&beside, home.join(OFF_FILE))
    }
}

/// What takes the answers to permissions where the part is off: nothing, so the daemon says of each that its
/// session is not held, and gives it once a part that runs takes its place.
pub(super) struct HoldsNone;

impl HeldSessions for HoldsNone {
    fn give(&self, _: ToSession, _: Told) -> Result<(), NotHeld> {
        Err(NotHeld)
    }
}

impl fmt::Display for Off {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let until = if self.again {
            "until that folder lists"
        } else {
            "until the next start of the daemon"
        };
        write!(
            f,
            "the part that holds the sessions that Hive launched did not start, so it launches, prompts, interrupts and stops no session {until}: {}",
            self.why
        )
    }
}

impl Serve for Off {
    /// None, as of the part's own commands: the hub hands it their routes by their ids.
    fn resources(&self) -> &'static [Resource] {
        &[]
    }

    fn answer(&self, _: Asking<'_>, _: &Serving<'_>) -> Reply {
        Reply::Whole(problem(
            &Problem::new(ErrorCode::CommandRefused, format!("In this daemon {self}")),
            &[],
        ))
    }
}
