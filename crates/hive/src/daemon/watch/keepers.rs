//! Which process runs a session that Hive launched, as the keeper of the session recorded it.
//!
//! The watch knows the process of a session from the first hook that names it. A daemon that starts
//! again knows it of no session until its next hook, and a session that waits for the person sends
//! none: a prompt of the person into it, and an answer to its item, would be refused until then
//! (`inbox/sender.rs`). A session that Hive launched has another source. Its keeper started the
//! harness, and wrote in the folder of the session which process that is: its id, its start and the
//! boot of the system ([`Record`]).
//!
//! The watch reads these records where it is asked of a session whose process no hook and no record
//! of the harness has named ([`Watched::ask_the_keepers`]), at each such question anew, as the
//! harness may have ended or been started again since the last. It takes a process of a record only
//! where the system says that it runs and was made at the start that the record states, and on Linux
//! in the boot that it states, which names one process and never a later one under its id. And the
//! process has to run the program of a harness, as every process that is named (`watch.rs`, Which
//! process can be named), so that a record names no terminal of the person. A record that states no
//! start, as one of an earlier build, that does not read, or that is not there, says nothing, and
//! the session stays one whose process is not known.
//!
//! What the record names also counts as the session's process for every question of whose a
//! connection is, until it ends, and with it is kept whether the system shows the daemon its
//! environment (`watch.rs`, Every process that was named, and A session with more rights than the
//! daemon).
//!
//! It names the harness that Hive started and none that runs the session beside it. So where a hook said that such
//! a one acts and names no process, the record makes the session known no more (`watch.rs`, An act that names no
//! harness).
//!
//! # A launch under way
//!
//! A session counts as one that runs from its first hook on, and its keeper writes the record of the harness only once
//! that runs. Where the machine is slow the hook comes seconds before the record, and in between a second launch of the
//! person would be refused, since the first session may have sent it. So the part of the launches says of each that
//! is under way how far it is (`Launched::beginning`), and the watch takes that at each question of whose a connection
//! is ([`Watched::are_beginning`]):
//!
//! - no keeper was handed what it starts: no program of the session ran, so the session sent nothing that came;
//! - a keeper was: it starts the harness itself, so whatever the harness starts stands below the keeper, and the
//!   keeper counts as the process of the session until the harness is recorded. A keeper that the system does not
//!   say to run counts for nothing, and the session is not known then.
//!
//! A daemon that starts again in the middle of a launch has nothing of it, and does not know the session until the
//! record is written. Where the record comes before the first hook, the session counts as none that runs in between,
//! so nobody asks for its process and what it sends then is taken for the person's.
//!
//! # What it is worth
//!
//! The record is a file of the home, which any process of the person's user can write. One that
//! names another process than the harness makes the session known while its own process is not, so
//! a session that rewrote it could prompt itself. That is one of the ways past a check that is a
//! guard and no wall, and the page of the design names it (`docs/concepts/needs-you.md`, Whose an
//! answer is). What a hook or the file of the watch named counts beside it still.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use hive_core::id::SessionId;
use hive_core::time::Timestamp;

use super::kept::in_this_boot;
use super::{Process, Role, Seen, Watched};
use crate::daemon::launched::keeper::{self, Record, TREE};
use crate::daemon::launched::part::{Begins, KEPT, Kept, SESSIONS};

/// The process of each session that Hive launched from `home`, as its keeper recorded it in this
/// boot of the system, in no order.
fn recorded(home: &Path) -> Vec<(SessionId, Process)> {
    let Ok(folders) = fs::read_dir(home.join(SESSIONS)) else {
        return Vec::new();
    };
    let boot = keeper::boot();
    folders
        .flatten()
        .filter_map(|folder| {
            let folder = folder.path();
            let kept: Kept = serde_json::from_slice(&fs::read(folder.join(KEPT)).ok()?).ok()?;
            let record: Record = serde_json::from_slice(&fs::read(folder.join(TREE)).ok()?).ok()?;
            let process = Process {
                id: record.harness,
                made: record.start?,
            };
            in_this_boot(record.boot, boot).then_some((kept.session, process))
        })
        .collect()
}

impl Watched {
    /// Takes how far each launch under way is, as the part of the launches says it now, in place of what it said
    /// before (the module doc, A launch under way).
    pub fn are_beginning(&mut self, launches: BTreeMap<SessionId, Begins>) {
        let processes = &self.processes;
        let known = launches.into_iter().filter_map(|(session, begins)| {
            let keeper = match begins {
                Begins::NotYet => None,
                Begins::Under { id, start } => {
                    let keeper = Process { id, made: start };
                    if processes.process(id) != Seen::Runs(keeper) {
                        return None;
                    }
                    Some(keeper)
                }
            };
            Some((session, keeper))
        });
        self.beginning = known.collect();
    }

    /// Takes from the records of the keepers of `home` which processes run the sessions that Hive
    /// launched (the module doc), where the process of `session` is one that no hook and no record
    /// of the harness named. After it [`Watched::knows`] says whether it is known by either.
    pub fn ask_the_keepers(&mut self, session: SessionId, home: &Path) {
        if self.told_of(session) {
            return;
        }
        self.by_a_keeper.clear();
        for (session, process) in recorded(home) {
            if self.processes.process(process.id) != Seen::Runs(process) {
                continue;
            }
            match self.processes.role(process) {
                Role::Harness => {
                    // Hive started it, before any harness could take the session up, and the record says no
                    // time by which the hooks are ordered.
                    if self.name(&[session], Seen::Runs(process), Timestamp::MIN, false) {
                        self.changed();
                    }
                    self.by_a_keeper.insert(session);
                }
                Role::Other => self.is_misnamed(session, process),
                Role::Untold => {}
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
