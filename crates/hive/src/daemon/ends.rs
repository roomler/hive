//! The inputs of the hooks that ended a turn, kept while their sessions stand, so that the daemon
//! takes an end again after an input that the harness fired before it and that reaches Hive after
//! it.
//!
//! The hooks of a harness run side by side, so the input of a point can reach Hive after the end
//! of its turn, though the harness fired the point before that end: the shim of a `PreToolUse`
//! whose process was slow to start posts after the shim of the `Interrupt` that the harness fired
//! after it. The stamps say the order in which the harness fired the points (`stamp.rs`). An end of
//! a turn closes what stands open in the turn at its time, from what Hive took before it
//! (`hive_adapter::Known::standing`), and how it closes it can lean on what its own input says and
//! the log does not: an interrupt of Claude Code closes as `refused` the call whose question the
//! person refused, and as `interrupted` a call that ran, by the reason of its input. An input that
//! comes after the end cannot be closed as that end would have closed it from what the log holds,
//! since the log holds no reason of an end.
//!
//! So the daemon keeps the input of each hook whose events end a turn (`turn.ended`), with the
//! turn, the agent and the time of the end and the stamp of the hook ([`KeptEnd`]), and a later
//! input whose stamp is at or before the time of that end, and which opens a call or a request in
//! that turn, is taken as if it had come first (`hub.rs`, The ends taken again): the end is not
//! told to the adapter at that input (`hive_adapter::Known::turn_ends`), and once the input is
//! taken, the job takes the input of the end again, under the stamp of the end, telling the adapter
//! that what the late input opened stands. The adapter then closes it as the end closed what stood
//! at its first take: under the ids and at the time of the end, where the take of the end again
//! writes the rest of what its first take wrote, which the store keeps once. The record of the
//! takes takes each input once (`taken.rs`); this second take of an end is made inside the job of
//! the late input and never through the take of a hook, so the end, where it comes again itself,
//! writes nothing.
//!
//! An end is taken again only where the projection of what stands open holds it (`open.rs`), so an
//! end whose group did not commit is passed over. Where the daemon holds no input of the end, the
//! adapter is told the end, and closes the late input as its own rule says.
//!
//! # The record
//!
//! The inputs outlast a restart in the folder `ends` of the record of the takes,
//! `<home>/taken/ends/`, one file for each end, named after the text of its stamp, its turn and its
//! agent, `<stamp>.<turn>.<agent>.end`, so that the ends of two turns or of two agents that one
//! input wrote are two files, as they are two ends of the record. A file is readable by its owner
//! alone, and not synced, as the lines of the record of the takes are not: a daemon that ends after
//! it wrote one keeps it, and a loss of power may lose it, where the adapter's own rule closes the
//! late input. A file whose name names no end, a file that does not read, and one whose name is
//! not that of what it holds are each passed over, and counted in the line that the start says of
//! them.
//!
//! # How long
//!
//! An input is kept while the session of its end stands: on the tick of the daemon (`listen.rs`),
//! the inputs of a session whose end the log holds at or after their time go with their files, and
//! so do those kept longer than a day, far past the time in which a late input reaches Hive. The
//! record forgets them in memory, under its lock, and gives their files ([`Gone`]), which the tick
//! removes with no lock held: a removal takes about a millisecond a file on some systems, and a
//! tick after a long load can find the files of thousands of sessions due.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use hive_core::id::{AgentId, SessionId, TurnId};
use hive_core::time::Timestamp;

use super::home::{create_own, make_own_folder, read_own};
use super::stamp::Stamp;
use super::taken::{HOLD_MS, TAKEN};

/// The folder of the record of the takes that holds the inputs of the ends.
pub const FOLDER: &str = "ends";

/// The ending of the name of the file of an end.
const ENDING: &str = ".end";

/// The most bytes of the file of one end that a start reads: past the bound of the input of a
/// hook (`hub::HOOK_MOST`) and what is written beside it.
const FILE_MOST: usize = 2 * 1024 * 1024;

/// The input of a hook that ended a turn, and the end that it wrote.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptEnd {
    /// The turn that it ended.
    pub turn: TurnId,
    /// The agent whose turn it ended.
    pub agent: AgentId,
    /// The time of the end.
    pub at: Timestamp,
    /// The stamp of the hook, under which its input is taken again.
    pub stamp: Stamp,
    /// The harness of the hook, by the name of its path.
    pub harness: String,
    /// The input as the harness gave it.
    pub input: Vec<u8>,
}

/// The inputs of the ends of the turns of each session that stands (the module doc).
#[derive(Debug, Default)]
pub struct Ends {
    /// The ends of each session, in the order in which they were kept.
    held: BTreeMap<SessionId, Vec<KeptEnd>>,
    /// The folder of the record in a home, where it is kept on the disk.
    folder: Option<PathBuf>,
    /// The first error of a write of the record since one was said.
    unwritten: Option<io::Error>,
}

impl Ends {
    /// A record in memory alone: that of a hub of a test, and of a hub that the daemon has not
    /// given the record of its home yet.
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// The record of `home`, every end that its folder holds read, with the lines that the start
    /// says of it. Where the folder cannot be made or read, the record is kept in memory alone, and
    /// a line says so.
    pub fn open(home: &Path) -> (Self, Vec<String>) {
        let folder = home.join(TAKEN).join(FOLDER);
        let mut said = Vec::new();
        let entries = make_own_folder(&home.join(TAKEN))
            .and_then(|()| make_own_folder(&folder))
            .and_then(|()| fs::read_dir(&folder));
        let entries = match entries {
            Ok(entries) => entries,
            Err(error) => {
                said.push(format!(
                    "hive daemon: the record of the ends of turns in {} does not open, so the daemon keeps it in memory alone: {error}",
                    folder.display()
                ));
                return (Self::in_memory(), said);
            }
        };
        let mut ends = Self {
            folder: Some(folder),
            ..Self::default()
        };
        let mut unread = 0_usize;
        for entry in entries {
            let Ok(entry) = entry else {
                unread += 1;
                continue;
            };
            let name = entry.file_name();
            let Some((stamp, turn, agent)) = name.to_str().and_then(named) else {
                // A name that names no end: no end is read from the file, and the start says so.
                unread += 1;
                continue;
            };
            match read_own(&entry.path(), FILE_MOST)
                .ok()
                .and_then(|bytes| from_file(stamp, &bytes))
                .filter(|(_, end)| end.turn == turn && end.agent == agent)
            {
                Some((session, end)) => ends.held.entry(session).or_default().push(end),
                None => unread += 1,
            }
        }
        if unread > 0 {
            let files = if unread == 1 { "file" } else { "files" };
            said.push(format!(
                "hive daemon: the record of the ends of turns in {} holds {unread} {files} that do not read, so a hook that reaches Hive after the end of its turn may be closed as the adapter alone closes it",
                home.join(TAKEN).join(FOLDER).display()
            ));
        }
        (ends, said)
    }

    /// Keeps the input of an end of a turn of `session`, and writes it to the record of the home.
    /// An end that it holds already, by its stamp, its turn and its agent, is kept once.
    pub fn keep(&mut self, session: SessionId, end: KeptEnd) {
        let ends = self.held.entry(session).or_default();
        if ends
            .iter()
            .any(|kept| kept.stamp == end.stamp && kept.turn == end.turn && kept.agent == end.agent)
        {
            return;
        }
        if let Some(folder) = &self.folder {
            match write(folder, session, &end) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                    self.unwritten.get_or_insert(error);
                }
                _ => {}
            }
        }
        ends.push(end);
    }

    /// Whether it holds the input of the end of the turn `turn` of `session` that `agent` ended at
    /// `at`.
    pub fn holds(&self, session: SessionId, turn: TurnId, agent: AgentId, at: Timestamp) -> bool {
        self.held.get(&session).is_some_and(|ends| {
            ends.iter()
                .any(|end| end.turn == turn && end.agent == agent && end.at == at)
        })
    }

    /// The input of the end of the turn `turn` of `session` that `agent` ended at `at`, where it
    /// holds one.
    pub fn of(
        &self,
        session: SessionId,
        turn: TurnId,
        agent: AgentId,
        at: Timestamp,
    ) -> Option<&KeptEnd> {
        self.held.get(&session).and_then(|ends| {
            ends.iter()
                .find(|end| end.turn == turn && end.agent == agent && end.at == at)
        })
    }

    /// Forgets the inputs of the ends of each session whose end `ended` gives at or after their
    /// time, and those kept longer than a day before `now`, and gives their files to remove, with
    /// the first write of the record that failed since the last forget ([`Gone::remove`]; the module
    /// doc, How long). It removes no file itself, so that its caller lets go of the record first.
    pub fn forget(
        &mut self,
        ended: impl Fn(SessionId) -> Option<Timestamp>,
        now: Timestamp,
    ) -> Gone {
        let oldest = now.unix_millis().saturating_sub(HOLD_MS);
        let mut gone = Vec::new();
        for (session, ends) in &mut self.held {
            let end = ended(*session);
            ends.retain(|kept| {
                let forgotten =
                    end.is_some_and(|end| kept.at <= end) || kept.at.unix_millis() < oldest;
                if forgotten {
                    gone.push(name(kept));
                }
                !forgotten
            });
        }
        self.held.retain(|_, ends| !ends.is_empty());
        Gone {
            files: (self.folder.iter())
                .flat_map(|folder| gone.iter().map(|name| folder.join(name)))
                .collect(),
            unwritten: self.unwritten.take(),
        }
    }

    /// The sessions of which it holds inputs of ends.
    pub fn sessions(&self) -> Vec<SessionId> {
        self.held.keys().copied().collect()
    }

    /// How many inputs of ends it holds.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.held.values().map(Vec::len).sum()
    }

    /// Whether it holds none.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

/// The files of the inputs of ends that the record forgot, to remove with no lock held, and the
/// first write of the record that failed before the forget ([`Ends::forget`]).
#[derive(Debug)]
#[must_use = "the files of the ends forgotten stay until they are removed"]
pub struct Gone {
    files: Vec<PathBuf>,
    unwritten: Option<io::Error>,
}

impl Gone {
    /// How many files it holds to remove.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether it holds no file to remove.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Removes the files, and gives the line that says a write of the record or a removal that
    /// failed. A file that is not there is gone already.
    pub fn remove(self) -> Option<String> {
        let mut failed = self.unwritten;
        for file in self.files {
            match fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    failed.get_or_insert(error);
                }
                _ => {}
            }
        }
        let error = failed?;
        Some(format!(
            "hive daemon: the record of the ends of turns was not written, so a hook that reaches Hive after the end of its turn may be closed as the adapter alone closes it: {error}"
        ))
    }
}

/// Writes the file of `end` of `session` into `folder`: created under its name, readable by its
/// owner alone, and not synced (the module doc, The record).
fn write(folder: &Path, session: SessionId, end: &KeptEnd) -> io::Result<()> {
    let input = core::str::from_utf8(&end.input).map_err(io::Error::other)?;
    let text = serde_json::json!({
        "harness": end.harness,
        "session": session,
        "turn": end.turn,
        "agent": end.agent,
        "at": end.at,
        "input": input,
    })
    .to_string();
    let mut file = create_own(&folder.join(name(end)))?;
    file.write_all(text.as_bytes())
}

/// The name of the file of `end` (the module doc, The record).
fn name(end: &KeptEnd) -> String {
    format!("{}.{}.{}{ENDING}", end.stamp.text(), end.turn, end.agent)
}

/// The stamp, the turn and the agent that the name of the file of an end names, where it is one.
fn named(name: &str) -> Option<(Stamp, TurnId, AgentId)> {
    let mut parts = name.strip_suffix(ENDING)?.split('.');
    let (millis, seed, turn, agent) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let stamp = Stamp::parse(&format!("{millis}.{seed}")).ok()?;
    Some((stamp, turn.parse().ok()?, agent.parse().ok()?))
}

/// The end and its session that the file of the stamp `stamp` holds, where it reads.
fn from_file(stamp: Stamp, bytes: &[u8]) -> Option<(SessionId, KeptEnd)> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let field = |name: &str| value.get(name).cloned();
    let session: SessionId = serde_json::from_value(field("session")?).ok()?;
    let end = KeptEnd {
        turn: serde_json::from_value(field("turn")?).ok()?,
        agent: serde_json::from_value(field("agent")?).ok()?,
        at: serde_json::from_value(field("at")?).ok()?,
        stamp,
        harness: value.get("harness")?.as_str()?.to_owned(),
        input: value.get("input")?.as_str()?.as_bytes().to_vec(),
    };
    Some((session, end))
}

#[cfg(test)]
mod tests {
    use hive_core::id::RANDOM_BYTES;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::stamp::SEED_BYTES;

    const T0: i64 = 1_893_484_800_000;

    fn at(ms: i64) -> Timestamp {
        Timestamp::from_unix_millis(T0 + ms).expect("a time")
    }

    fn session(n: u8) -> SessionId {
        SessionId::new(at(0), [n; RANDOM_BYTES])
    }

    fn end(n: u8, ms: i64) -> KeptEnd {
        KeptEnd {
            turn: TurnId::new(at(0), [n; RANDOM_BYTES]),
            agent: AgentId::new(at(0), [9; RANDOM_BYTES]),
            at: at(ms),
            stamp: Stamp {
                at: at(ms),
                seed: [n; SEED_BYTES],
            },
            harness: "claude-code".to_owned(),
            input: format!(r#"{{"hook_event_name":"Interrupt","n":{n}}}"#).into_bytes(),
        }
    }

    /// The ends kept in a home are read again at the next start, each with its session, and an end
    /// kept twice is one end.
    #[test]
    fn the_ends_kept_in_a_home_outlast_a_restart() {
        let home = Home::new("ends-restart").expect("a home of the test");
        let (mut ends, said) = Ends::open(home.folder());
        assert!(said.is_empty(), "{said:?}");
        ends.keep(session(1), end(1, 10));
        ends.keep(session(1), end(1, 10));
        ends.keep(session(2), end(2, 20));
        drop(ends);
        let (ends, said) = Ends::open(home.folder());
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(ends.len(), 2);
        let first = end(1, 10);
        assert_eq!(
            ends.of(session(1), first.turn, first.agent, first.at),
            Some(&first)
        );
        assert!(ends.holds(session(2), end(2, 20).turn, end(2, 20).agent, at(20)));
        assert!(!ends.holds(session(2), end(2, 20).turn, end(2, 20).agent, at(21)));
    }

    /// One input that ends two turns, or the turns of two agents, writes an end of each, and the
    /// record keeps each, in memory and across a restart: each is kept by its stamp, its turn and
    /// its agent.
    #[test]
    fn the_ends_that_one_input_wrote_are_each_kept_across_a_restart() {
        let home = Home::new("ends-one-input").expect("a home of the test");
        let (mut ends, _) = Ends::open(home.folder());
        let first = end(1, 10);
        let other_agent = KeptEnd {
            agent: AgentId::new(at(0), [8; RANDOM_BYTES]),
            ..first.clone()
        };
        let other_turn = KeptEnd {
            turn: TurnId::new(at(0), [7; RANDOM_BYTES]),
            ..first.clone()
        };
        let three = [first, other_agent, other_turn];
        for kept in &three {
            ends.keep(session(1), kept.clone());
        }
        assert_eq!(ends.len(), 3, "the record keeps each end of the input");
        drop(ends);
        let (ends, said) = Ends::open(home.folder());
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(ends.len(), 3, "and reads each again");
        for kept in &three {
            assert_eq!(
                ends.of(session(1), kept.turn, kept.agent, kept.at),
                Some(kept)
            );
        }
    }

    /// The ends of a session whose end came at or after them go with their files, and so do those
    /// kept longer than a day; a file that does not read, or whose name is not that of what it
    /// holds, is passed over and said.
    #[test]
    fn the_ends_go_with_the_end_of_their_session_or_after_a_day() {
        let home = Home::new("ends-forget").expect("a home of the test");
        let (mut ends, _) = Ends::open(home.folder());
        ends.keep(session(1), end(1, 10));
        ends.keep(session(2), end(2, 20));
        ends.keep(session(3), end(3, 30));
        let ended = |of: SessionId| (of == session(1)).then(|| at(15));
        let gone = ends.forget(ended, at(40));
        assert_eq!(ends.len(), 2, "the end of session 1 goes with its session");
        assert_eq!(gone.len(), 1, "its file is to remove");
        let folder = home.folder().join(TAKEN).join(FOLDER);
        assert!(
            folder.join(name(&end(1, 10))).is_file(),
            "the forget removes no file itself"
        );
        assert!(gone.remove().is_none());
        assert!(!folder.join(name(&end(1, 10))).exists(), "the removal does");
        assert!(
            ends.forget(|_| None, at(20 + HOLD_MS + 1))
                .remove()
                .is_none()
        );
        assert_eq!(ends.len(), 1, "the end kept longer than a day goes");
        let left: Vec<String> = fs::read_dir(&folder)
            .expect("the folder reads")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(left, [name(&end(3, 30))]);
        fs::write(folder.join(name(&end(4, 40))), b"{}").expect("a file that does not read");
        let elsewhere = KeptEnd {
            turn: end(6, 60).turn,
            ..end(5, 50)
        };
        write(&folder, session(5), &end(5, 50)).expect("an end is written");
        fs::rename(
            folder.join(name(&end(5, 50))),
            folder.join(name(&elsewhere)),
        )
        .expect("the file of an end takes the name of another turn");
        let (ends, said) = Ends::open(home.folder());
        assert_eq!(ends.len(), 1);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("2 files"), "{said:?}");
    }

    /// A file of the record whose name names no end, as one named after its stamp alone, is passed
    /// over as one that does not read: no end is read from it, the line that the start says counts
    /// it, and it stays.
    #[test]
    fn a_file_whose_name_names_no_end_is_passed_over_and_said() {
        let home = Home::new("ends-no-end-named").expect("a home of the test");
        drop(Ends::open(home.folder()));
        let folder = home.folder().join(TAKEN).join(FOLDER);
        let kept = end(1, 10);
        write(&folder, session(1), &kept).expect("an end is written");
        let unnamed = folder.join(format!("{}{ENDING}", kept.stamp.text()));
        fs::rename(folder.join(name(&kept)), &unnamed)
            .expect("the file takes a name of its stamp alone");
        let (ends, said) = Ends::open(home.folder());
        assert_eq!(ends.len(), 0, "no end is read from it");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("holds 1 file that"), "{said:?}");
        assert!(unnamed.exists(), "the file stays");
    }
}
