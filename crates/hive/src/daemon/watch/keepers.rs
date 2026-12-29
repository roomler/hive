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
//! # Whatever the log says
//!
//! The log holds a session from its first hook on, and it can hold one as ended that runs on, as one whose stop was
//! recorded and not carried out. A program of either can ask for what only the person does. So the records are not
//! asked of the live sessions alone, but also of each that Hive launched and of which something may run
//! (`Launches::held`): from before its harness starts until its keeper found that nothing of it runs
//! ([`Watched::needs_the_keepers`]). Where nobody says which those are, as before the part of the launches runs, they
//! are read at every question. Whether a session is known ([`Watched::knows`]) is asked of the live ones alone all the
//! same, so nobody is refused for one that the log does not hold.
//!
//! # The keeper itself
//!
//! What the harness starts stands below the keeper too. So the keeper counts as a process of its session beside the
//! harness, from its record on until it ends: whatever comes from below it and not from below a harness that is known
//! is laid to the session all the same. So it is with a harness whose program the daemon does not know, as one that
//! `node` runs, and on Linux with a program that left the tree and carries no variable of its harness, since the keeper
//! is the reaper of all that is left below it. Its id stands in where it is reached ([`REACH`]), and its start in the
//! record of the tree, and both have to be those of a process that runs the program of Hive and started the harness of
//! the record ([`Processes::can_keep`](super::Processes::can_keep)), so that no file names a terminal or a `hive` of the
//! person. It counts until it ends or the part holds the session no more. It makes no session known: where the harness
//! is not, something that left the tree may not be told from the person's.
//!
//! # A launch under way
//!
//! A session counts as one that runs from its first hook on, and its keeper writes the record of the harness before
//! that runs its program, so the record is there when the first hook comes. Where the machine is slow it comes seconds
//! after the launch, and until then it names no process of the session. So the part of the launches says of each that
//! is under way how far it is (`Launched::beginning`), and the watch takes that at each question of whose a connection
//! is ([`Watched::are_beginning`]):
//!
//! - no keeper was handed what it starts, or the one that was is gone with all that it started: no program of the
//!   session runs, so the session sends nothing;
//! - a keeper was: it starts the harness itself, so whatever the harness starts stands below the keeper, and the
//!   keeper counts as the process of the session until the launch is done. A keeper that the system does not
//!   say to run counts for nothing, and the session is not known then.
//!
//! A daemon that starts again in the middle of a launch has nothing of it, and does not know the session until the
//! record is written. It counts from then on (Whatever the log says).
//!
//! On macOS and Linux the process of the harness runs the program of Hive between its record and its own program. So of
//! a session whose launch the watch knows to be under way nobody says that the process of its record is no harness. Where
//! it is none once the launch is done, the next question that reads the records says it.
//!
//! # What it is worth
//!
//! The record is a file of the home, which any process of the person's user can write. One that
//! names another process than the harness makes the session known while its own process is not, so
//! a session that rewrote it could prompt itself. That is one of the ways past a check that is a
//! guard and no wall, and the page of the design names it (`docs/concepts/needs-you.md`, Whose an
//! answer is). What a hook or the file of the watch named counts beside it still.
//!
//! Where the part holds a session whose launch is not under way and nothing names a process of it, as where the record
//! does not read, the diagnostics say so once ([`Watched::says_the_unplaced`]). The person is not refused for it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use serde::Deserialize;

use super::kept::in_this_boot;
use super::{Held, Process, Role, Seen, Watched};
use crate::daemon::launched::keeper::{self, REACH, Record, TREE};
use crate::daemon::launched::part::{Begins, KEPT, Kept, SESSIONS};

/// What the keeper of a session that Hive launched recorded of its processes in this boot of the system.
struct Recorded {
    session: SessionId,
    /// The harness, where the record states its start.
    harness: Option<Process>,
    /// The keeper itself, where it states its own.
    keeper: Option<Process>,
}

/// The id of the keeper of the session in `folder`, from where it is reached. The bytes read hold its token, so they are
/// overwritten.
fn keeper_in(folder: &Path) -> Option<u32> {
    #[derive(Deserialize)]
    struct KeeperOf {
        keeper: u32,
    }
    let mut bytes = fs::read(folder.join(REACH)).ok()?;
    let of = serde_json::from_slice::<KeeperOf>(&bytes).ok();
    bytes.fill(0);
    std::hint::black_box(&bytes);
    of.map(|of| of.keeper)
}

/// The processes of each session that Hive launched from `home`, as its keeper recorded them in this
/// boot of the system, in no order.
fn recorded(home: &Path) -> Vec<Recorded> {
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
            let process = |id, made: Option<u64>| made.map(|made| Process { id, made });
            in_this_boot(record.boot, boot).then(|| Recorded {
                session: kept.session,
                harness: process(record.harness, record.start),
                keeper: keeper_in(&folder).and_then(|id| process(id, record.keeper_start)),
            })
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

    /// Whether the records of the keepers have to be read for a question of whose a connection is: where no hook and
    /// no record of the harness named the process of one of `live`, the live sessions, where the keeper of one of
    /// `launched` is not known, those that Hive launched and of which something may run (the module doc, Whatever the
    /// log says), and where nobody says which they are. The look that finds a keeper reads its harness as well, so one
    /// whose keeper is known needs no other look. It lets go of each keeper that ended or whose session is not among
    /// `launched`.
    pub fn needs_the_keepers(
        &mut self,
        live: &[SessionId],
        launched: Option<&BTreeSet<SessionId>>,
    ) -> bool {
        let processes = &self.processes;
        self.keepers
            .retain(|&(session, id, made)| match processes.process(id) {
                _ if launched.is_some_and(|launched| !launched.contains(&session)) => false,
                Seen::Runs(process) => process.made == made,
                Seen::Unanswered => true,
                Seen::Gone | Seen::Refused => false,
            });
        let is_kept = |session: SessionId| {
            let every = (session, u32::MIN, u64::MIN)..=(session, u32::MAX, u64::MAX);
            self.keepers.range(every).next().is_some()
        };
        live.iter().any(|session| !self.told_of(*session))
            || launched.is_none_or(|launched| launched.iter().any(|session| !is_kept(*session)))
    }

    /// Says once of each of `launched`, the sessions that Hive launched and of which something may run, that no process
    /// of it is known, where none of `known` is of it and its launch is not under way.
    pub fn says_the_unplaced(
        &mut self,
        launched: &BTreeSet<SessionId>,
        known: &[(SessionId, Held)],
    ) {
        let known: BTreeSet<_> = known.iter().map(|(session, _)| session).collect();
        for session in launched {
            if !known.contains(session)
                && !self.beginning.contains_key(session)
                && self.unplaced.insert(*session)
                && let Some(said) = &self.said
            {
                said.say(format!(
                    "hive daemon: Hive launched the session {session} and knows no process of it: what its keeper wrote down is away, does not read or names none that runs, so what comes from it is not told from the person's before its next hook"
                ));
            }
        }
    }

    /// Takes from the records of the keepers of `home` which processes run the sessions that Hive
    /// launched (the module doc). After it [`Watched::knows`] says whether one is known by them, where no hook and no
    /// record of the harness named its process.
    pub fn ask_the_keepers(&mut self, home: &Path) {
        self.by_a_keeper.clear();
        for Recorded {
            session,
            harness,
            keeper,
        } in recorded(home)
        {
            let runs =
                |process: &Process| self.processes.process(process.id) == Seen::Runs(*process);
            let Some(process) = harness.filter(runs) else {
                continue;
            };
            if let Some(keeper) = keeper.filter(runs)
                && !self.keepers.contains(&(session, keeper.id, keeper.made))
                && self.processes.can_keep(keeper, process)
            {
                self.keepers.insert((session, keeper.id, keeper.made));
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
                // Its record comes before its program (the module doc, A launch under way).
                Role::Other if self.beginning.contains_key(&session) => {}
                Role::Other => self.is_misnamed(session, process),
                Role::Untold => {}
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
