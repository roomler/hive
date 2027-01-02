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
//! So the daemon keeps of the input of each hook whose events end a turn (`turn.ended`) what the
//! end is read from ([What it keeps](#what-it-keeps-of-an-input)), with the turn, the agent and the
//! time of the end and the stamp of the hook ([`KeptEnd`]), and a later input whose stamp is at or
//! before the time of that end, and which opens a call or a request in that turn, is taken as if it
//! had come first (`hub.rs`, The ends taken again): the end is not told to the adapter at that
//! input (`hive_adapter::Known::turn_ends`), and once the input is taken, the job takes the input
//! of the end again, under the stamp of the end, telling the adapter that what the late input
//! opened stands. The adapter then closes it as the end closed what stood at its first take: under
//! the ids and at the time of the end, where the take of the end again writes the rest of what its
//! first take wrote, which the store keeps once. The record of the takes takes each input once
//! (`taken.rs`); this second take of an end is made inside the job of the late input and never
//! through the take of a hook, so the end, where it comes again itself, writes nothing.
//!
//! An end is taken again only where the projection of what stands open holds it (`open.rs`), so an
//! end whose group did not commit is passed over. Where the daemon holds no input of the end, the
//! adapter is told the end, and closes the late input as its own rule says.
//!
//! # What it keeps of an input
//!
//! An input says more than its end: the last words of the model, the details of an error. Such a
//! text can hold a value of the vault, and this record is to hold none. So the daemon keeps the
//! keys that the adapter reads of an end and no other ([`needed`]): the point, the ids of the
//! session, the prompt and the worker, the folder and the name of an error, each of which the
//! first take of the end gave to the log; that the person interrupted, and that the reason is the
//! one of a refused question; and, where the turn finished, how much goes on in the session and how
//! much waits there. Of each piece of work in the background it keeps the kind, where that is a plain
//! word, of each prompt that waits for its time that there is one, and of neither anything else. A
//! folder or an error that the adapter does not give to the log, as the
//! error of a turn that did not fail, is not kept. What the adapter makes of the rest is what it
//! made of the whole.
//!
//! What stands in another key is walked past, as the adapter does, so an end is kept whatever a key
//! that nobody reads holds. An input of a harness whose keys the daemon does not know is not kept,
//! and its end is then told to the adapter as an end whose input the daemon does not hold.
//!
//! A daemon of an earlier build wrote whole inputs. Such a file is read as any other, cut to the
//! same keys in memory, and goes when it is due.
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

use hive_claude::adapter::HARNESS;
use hive_claude::hooks::payload::PERMISSION_DENIED;
use hive_claude::hooks::point::HookPoint;
use hive_core::event::workspace::Folder;
use hive_core::id::{AgentId, ExternalId, SessionId, TurnId};
use hive_core::time::Timestamp;
use serde_json::value::RawValue;
use serde_json::{Value, json};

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
    /// The input as the harness gave it, which the record cuts to what it keeps of it
    /// ([`needed`]).
    pub input: Vec<u8>,
}

/// What the record keeps of `input`, an input of a hook of `harness` that ended a turn: the keys
/// that the adapter reads of an end, where it gives what stands in them to the log, and of
/// `source` and `reason` the one word that it tells from the others (the module doc, What it keeps
/// of an input). Of the two lists of a turn that finished it keeps how many entries there are, and the kinds of
/// work ([`entries`]). `None` for a harness whose keys the daemon does not know, and for an input that is
/// no object. What stands in every other key is walked past and not read, as the adapter does, so
/// that no text of the harness in a key that nobody reads takes the end from the record.
pub(super) fn needed(harness: &str, input: &[u8]) -> Option<Vec<u8>> {
    if harness != HARNESS {
        return None;
    }
    let keys: BTreeMap<String, &RawValue> = serde_json::from_slice(input).ok()?;
    let text = |value: &RawValue| serde_json::from_str::<String>(value.get()).ok();
    let point = keys.get("hook_event_name").and_then(|point| text(point));
    let is = |one: HookPoint| point.as_deref() == Some(one.name());
    let (finished, failed) = (is(HookPoint::Stop), is(HookPoint::StopFailure));
    let kept: BTreeMap<&str, Value> = keys
        .iter()
        .filter_map(|(key, value)| {
            if finished && LISTS.contains(&key.as_str()) {
                return Some((key.as_str(), entries(key, value)?));
            }
            let said = text(value)?;
            let keeps = match key.as_str() {
                "hook_event_name" | "session_id" | "prompt_id" | "agent_id" => true,
                "cwd" => Folder::new(&said).is_ok(),
                "error" => failed && ExternalId::from_reported(&said).is_ok(),
                "source" => said == "user",
                "reason" => said == PERMISSION_DENIED,
                _ => false,
            };
            keeps.then(|| (key.as_str(), said.into()))
        })
        .collect();
    serde_json::to_vec(&kept).ok()
}

/// The list of an input of `Stop` that says what goes on in the session.
const WORK: &str = "background_tasks";

/// The lists of an input of `Stop` that say what goes on in the session and what waits there.
const LISTS: [&str; 2] = [WORK, "session_crons"];

/// How long a word may be that names a kind of work.
const WORD_MOST: usize = 32;

/// The entries of the list `name`. Of a piece of work its `type` is kept, where that is a plain word: letters, and
/// spaces between them. Of a prompt that waits for its time nothing is kept but that there is one. `None` for what is
/// no list.
fn entries(name: &str, list: &RawValue) -> Option<Value> {
    let entries: Vec<&RawValue> = serde_json::from_str(list.get()).ok()?;
    let cut = |entry: &&RawValue| {
        if name != WORK {
            return None;
        }
        let keys: BTreeMap<String, &RawValue> = serde_json::from_str(entry.get()).ok()?;
        let word: String = serde_json::from_str(keys.get("type")?.get()).ok()?;
        let plain = word.len() <= WORD_MOST
            && (word.chars()).all(|one| one.is_ascii_alphabetic() || one == ' ');
        plain.then(|| json!({ "type": word }))
    };
    let cut = entries
        .iter()
        .map(|entry| cut(entry).unwrap_or_else(|| json!({})));
    Some(cut.collect())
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

    /// Keeps of the input of an end of a turn of `session` what the end is read from
    /// ([`needed`]), and writes that to the record of the home. An end that it holds already, by its
    /// stamp, its turn and its agent, is kept once.
    pub fn keep(&mut self, session: SessionId, end: KeptEnd) {
        let Some(input) = needed(&end.harness, &end.input) else {
            return;
        };
        let end = KeptEnd { input, ..end };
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
        input: needed(
            value.get("harness")?.as_str()?,
            value.get("input")?.as_str()?.as_bytes(),
        )?,
        harness: value.get("harness")?.as_str()?.to_owned(),
    };
    Some((session, end))
}

#[cfg(test)]
mod tests {
    use hive_adapter::{Adapter as _, Cx, Input, Known, Tree};
    use hive_claude::adapter::ClaudeCode;
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::event::{Data, Source};
    use hive_core::id::{ExternalId, NodeId, PersonId, RANDOM_BYTES};
    use hive_core::spine::EndCause;
    use hive_testkit::canary::Canary;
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
            input: format!(r#"{{"hook_event_name":"Interrupt","prompt_id":"p{n}"}}"#).into_bytes(),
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

    /// The inputs that end a turn, each with `text` in every key of it that holds a text of the
    /// model, of the harness or of a tool.
    fn inputs(text: &str) -> Vec<String> {
        let common = r#""session_id":"s1","prompt_id":"p1","cwd":"/work/shop","agent_id":"a1""#;
        let said = format!(
            r#""last_assistant_message":"{text}","transcript_path":"/work/{text}","background_tasks":[{{"id":"{text}","type":"shell","status":"running","description":"{text}","command":"{text}"}},{{"type":"{text}"}},"{text}"],"session_crons":[{{"id":"{text}","schedule":"{text}","recurring":true,"prompt":"{text}"}}],"later":{{"{text}":"{text}"}}"#
        );
        [
            r#""hook_event_name":"Stop""#.to_owned(),
            format!(
                r#""hook_event_name":"StopFailure","error":"rate_limit","error_details":"{text}""#
            ),
            r#""hook_event_name":"Interrupt","source":"user","reason":"permission_denied""#
                .to_owned(),
            format!(r#""hook_event_name":"Interrupt","source":"{text}","reason":"{text}""#),
        ]
        .map(|own| format!("{{{common},{own},{said}}}"))
        .to_vec()
    }

    /// No file of the record holds a text of an input that its end is not read from, and nor does
    /// the record in memory, also where an earlier build wrote the input whole, whose file is read
    /// once and goes when it is due.
    #[test]
    fn no_value_in_the_input_of_an_end_stands_in_the_record() {
        let home = Home::new("ends-canary").expect("a home of the test");
        let folder = home.folder().join(TAKEN).join(FOLDER);
        let canary = Canary::new(14, 1);
        let value = String::from_utf8(canary.values()[0].clone()).expect("a canary value is text");
        let kept: Vec<KeptEnd> = (1..)
            .zip(inputs(&value))
            .map(|(n, input)| KeptEnd {
                input: input.into_bytes(),
                ..end(n, i64::from(n) * 10)
            })
            .collect();
        let (mut ends, _) = Ends::open(home.folder());
        for end in &kept {
            ends.keep(session(1), end.clone());
        }
        let found = canary
            .search_tree(home.folder(), &[])
            .expect("the home reads");
        assert!(found.is_empty(), "the record holds the value: {found:?}");
        let held = |ends: &Ends| -> Vec<KeptEnd> {
            kept.iter()
                .map(|end| {
                    ends.of(session(1), end.turn, end.agent, end.at)
                        .expect("the record holds the end")
                        .clone()
                })
                .collect()
        };
        let cut = held(&ends);
        for end in &cut {
            assert!(canary.search("the record", &end.input).is_empty());
        }
        drop(ends);
        for end in &kept {
            fs::remove_file(folder.join(name(end))).expect("the file of the end goes");
            write(&folder, session(1), end).expect("an earlier build writes the whole input");
        }
        let (mut ends, said) = Ends::open(home.folder());
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(held(&ends), cut, "a whole input is cut as it is read");
        let gone = ends.forget(|_| Some(at(1_000)), at(1_000));
        assert_eq!(gone.len(), kept.len());
        assert!(gone.remove().is_none());
        let found = canary
            .search_tree(home.folder(), &[])
            .expect("the home reads");
        assert!(found.is_empty(), "a file outlasts its end: {found:?}");
    }

    /// What stands in a key that nobody reads takes no end from the record, however odd it is: the
    /// adapter walks past it, and so does the record, also in a file of an earlier build, which goes
    /// when it is due.
    #[test]
    fn a_key_that_nobody_reads_takes_no_end_from_the_record() {
        let odd = [
            r#""half of a character: \ud83c""#.to_owned(),
            format!("{}{}", "[".repeat(300), "]".repeat(300)),
            "1e999".to_owned(),
        ];
        let canary = Canary::new(14, 2);
        let value = String::from_utf8(canary.values()[0].clone()).expect("a canary value is text");
        for (n, odd) in (1..).zip(odd) {
            let home = Home::new("ends-odd").expect("a home of the test");
            let input = format!(
                r#"{{"session_id":"s1","prompt_id":"p1","hook_event_name":"Stop","said":"{value}","later":{odd}}}"#
            );
            let whole = KeptEnd {
                input: input.into_bytes(),
                ..end(n, 10)
            };
            let (mut ends, _) = Ends::open(home.folder());
            ends.keep(session(1), whole.clone());
            assert!(
                ends.holds(session(1), whole.turn, whole.agent, whole.at),
                "{odd}"
            );
            drop(ends);
            let folder = home.folder().join(TAKEN).join(FOLDER);
            fs::remove_file(folder.join(name(&whole))).expect("the file of the end goes");
            write(&folder, session(1), &whole).expect("an earlier build writes the whole input");
            let (mut ends, said) = Ends::open(home.folder());
            assert!(said.is_empty(), "{said:?}");
            assert!(
                ends.forget(|_| Some(at(1_000)), at(1_000))
                    .remove()
                    .is_none()
            );
            let found = canary
                .search_tree(home.folder(), &[])
                .expect("the home reads");
            assert!(found.is_empty(), "a file outlasts its end: {found:?}");
        }
    }

    /// The record keeps no folder and no error that the adapter gives not to the log: the error of a
    /// turn that did not fail, one that is too long for a name, and a folder that no system has.
    #[test]
    fn what_the_adapter_does_not_give_to_the_log_is_not_kept() {
        let kept = |own: &str| {
            let input = format!(r#"{{"session_id":"s1","prompt_id":"p1",{own}}}"#);
            let cut = needed(HARNESS, input.as_bytes()).expect("the input reads");
            String::from_utf8(cut).expect("the cut input is text")
        };
        let long = "e".repeat(ExternalId::MAX_LEN + 1);
        for own in [
            r#""hook_event_name":"Stop","error":"what was said""#,
            &format!(r#""hook_event_name":"StopFailure","error":"{long}""#),
            r#""hook_event_name":"StopFailure","error":"""#,
            r#""hook_event_name":"StopFailure","error":{"type":"rate_limit"}"#,
        ] {
            assert!(!kept(own).contains("error"), "{own}");
        }
        let failed = kept(r#""hook_event_name":"StopFailure","error":"rate_limit","cwd":"/work""#);
        assert!(failed.contains(r#""error":"rate_limit""#), "{failed}");
        assert!(failed.contains(r#""cwd":"/work""#), "{failed}");
        for folder in [r#""""#, r#""/work/\u0000/said""#, "7"] {
            let cut = kept(&format!(r#""hook_event_name":"Stop","cwd":{folder}"#));
            assert!(!cut.contains("cwd"), "{cut}");
        }
    }

    /// Of what goes on in a session after its turn the record keeps the kinds and how many there are, and of
    /// an input that ends no finished turn, or that holds no list, nothing. An empty list is kept as one: it
    /// says that nothing goes on.
    #[test]
    fn what_goes_on_in_a_session_is_kept_by_its_kind_alone() {
        let kept = |point: &str, own: &str| {
            let input = format!(r#"{{"hook_event_name":"{point}","session_id":"s1",{own}}}"#);
            let cut = needed(HARNESS, input.as_bytes()).expect("the input reads");
            let cut: Value = serde_json::from_slice(&cut).expect("the cut input is JSON");
            LISTS.map(|list| cut.get(list).cloned())
        };
        let own = r#""background_tasks":[{"type":"shell","command":"make"},{"type":"cloud session","id":"7"},{"type":"/srv/shop"},{"type":"2027-01-02"},{"type":"работа"},{"type":7},{"id":"8"},"what was said"],"session_crons":[{"id":"1","prompt":"look again"},{"type":"daily"}]"#;
        let work =
            json!([{ "type": "shell" }, { "type": "cloud session" }, {}, {}, {}, {}, {}, {}]);
        assert_eq!(kept("Stop", own), [Some(work), Some(json!([{}, {}]))]);
        let long = format!(
            r#""background_tasks":[{{"type":"{}"}}]"#,
            "a".repeat(WORD_MOST + 1)
        );
        assert_eq!(kept("Stop", &long), [Some(json!([{}])), None]);
        assert_eq!(
            kept("Stop", r#""background_tasks":[],"session_crons":[]"#),
            [Some(json!([])), Some(json!([]))]
        );
        assert_eq!(
            kept("Stop", r#""background_tasks":null,"session_crons":{"n":1}"#),
            [None, None]
        );
        for point in ["StopFailure", "Interrupt"] {
            assert_eq!(kept(point, own), [None, None], "{point}");
        }
    }

    /// What the daemon knows of the sessions where Hive launched none.
    struct Nothing;

    impl Known for Nothing {
        fn session(&self, _harness_id: &ExternalId) -> Option<Tree> {
            None
        }

        fn ended(&self, _session: SessionId) -> Option<EndCause> {
            None
        }

        fn started(&self, _session: SessionId) -> bool {
            true
        }
    }

    /// The adapter makes of what the record keeps what it made of the whole input, and an input of
    /// a harness that the daemon does not know is not kept.
    #[test]
    fn what_the_record_keeps_gives_the_end_of_the_whole_input() {
        let read = |input: &[u8]| {
            let (clock, entropy) = (SimulatedClock::new(at(0)), SeededEntropy::new(14));
            let node = NodeId::new(at(0), [3; RANDOM_BYTES]);
            let person = PersonId::new(at(0), [4; RANDOM_BYTES]);
            let cx = Cx::new(node, &clock, &entropy, &Nothing).with_person(Some(person));
            let observed = ClaudeCode::observing()
                .observe(Input::new(&Source::Hook, input), &cx)
                .expect("the adapter reads the input");
            assert!(
                observed
                    .events
                    .iter()
                    .any(|event| matches!(event.data, Data::TurnEnded(_))),
                "the input ends a turn"
            );
            format!(
                "{:?} {:?} {:?}",
                observed.events, observed.seen, observed.skipped
            )
        };
        for input in inputs("what was said") {
            let cut = needed(HARNESS, input.as_bytes()).expect("the input reads");
            assert!(cut.len() < input.len());
            assert_eq!(read(&cut), read(input.as_bytes()), "{input}");
        }
        assert_eq!(needed("another-harness", inputs("")[0].as_bytes()), None);
        assert_eq!(needed(HARNESS, b"no input of a hook"), None);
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
