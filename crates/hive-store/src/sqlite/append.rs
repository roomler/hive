//! An append, as `Writer::append` states it, in SQL.
//!
//! A batch is one savepoint, so it is appended whole or not at all. Each text of it, in order:
//!
//! 1. is read as JSON with the white space around it left out, and then as an event by
//!    `ReadEvent::from_text_stated`; a text that is neither is refused and counted, and the batch
//!    goes on;
//! 2. where this build reads it as the start of a run, claims the run's name ([`CLAIM`],
//!    [`NAME_HOLDER`]), and counts it as contested where another run holds the name;
//! 3. looks up the event that its id holds ([`HELD`]). A text equal to the held one is kept out
//!    and counted at once. Otherwise it compares the two by `differs` and records a difference
//!    ([`DIFFERENCE`]), and where the held event comes first by `held_first`, the text is kept out
//!    and counted. A text of an id that the store does not hold, whose event a roll-up removed
//!    ([`REMOVED`]), is kept out and counted too, as one that does not differ: the summary stands
//!    for it, and no text of the removed event is left to compare;
//! 4. otherwise takes the next change: its check ([`check_of`]), the row of the change
//!    ([`CHANGE`]), and, where it replaces an event, what the old change stated of its run and
//!    session ([`MOVED`]) and the removal of the old row ([`REMOVE`]); then the row of the event
//!    ([`EVENT`]).
//!
//! The counts of the batch are written once, at its end ([`COUNTS`]). The order of the changes
//! and their checks are those of the store in memory, so the two give the same positions for the
//! same appends, and a property test holds the SQLite store to that. The statements are prepared
//! once for each append: their preparing took 10 µs for an append on the machine of the
//! measurement, against 1.2 ms for a commit, so the feature `cache` of the crate, and the three
//! crates that it brings, are left out.

use core::num::NonZeroU64;
use std::collections::BTreeSet;

use hive_core::event::{Data, KindName, ReadEvent, Source, Stated, Version};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId, TurnId};
use hive_core::name::RunName;
use hive_core::time::Timestamp;
use rusqlite::{Connection, OptionalExtension as _, Statement, params};
use serde_json::value::RawValue;
use sha2::{Digest as _, Sha256};

use super::{id_of, read, signed};
use crate::contract::{
    Appended, Candidate, Claim, Part, Position, Refusal, StoreError, StoreId, differs, held_first,
};

/// Appends a batch inside the savepoint of its caller, as `Writer::append` says, and gives what
/// became of each text. Where it fails, its caller rolls the savepoint back, and nothing of the
/// batch is kept.
pub fn batch(
    connection: &Connection,
    store: StoreId,
    texts: &[String],
) -> Result<Vec<Appended>, StoreError> {
    let mut batch = Batch::new(connection, store)?;
    let made = texts
        .iter()
        .map(|text| batch.one(text))
        .collect::<Result<Vec<_>, _>>()?;
    batch.end()?;
    Ok(made)
}

/// An append under way: its statements, prepared once, the last change and its check, and what
/// it adds to the counts that the row of the store keeps.
struct Batch<'c> {
    connection: &'c Connection,
    store: StoreId,
    held: Statement<'c>,
    removed: Statement<'c>,
    difference: Statement<'c>,
    change: Statement<'c>,
    moved: Statement<'c>,
    remove: Statement<'c>,
    event: Statement<'c>,
    last: u64,
    check: Option<u32>,
    added: Added,
}

/// What a batch adds to the counts that the row of the store keeps.
#[derive(Default)]
struct Added {
    held: i64,
    unread: i64,
    replaced: i64,
    kept_out: i64,
    refused: i64,
    contested: i64,
}

/// What the row of a replaced event held, which its replacement needs.
struct Old {
    change: i64,
    run: Option<Vec<u8>>,
    session: Option<Vec<u8>>,
    unread: bool,
}

impl<'c> Batch<'c> {
    fn new(connection: &'c Connection, store: StoreId) -> Result<Self, StoreError> {
        let prepare = |sql| connection.prepare(sql).map_err(StoreError::new);
        let (last, check) = read::last(connection)?;
        Ok(Self {
            connection,
            store,
            held: prepare(HELD)?,
            removed: prepare(REMOVED)?,
            difference: prepare(DIFFERENCE)?,
            change: prepare(CHANGE)?,
            moved: prepare(MOVED)?,
            remove: prepare(REMOVE)?,
            event: prepare(EVENT)?,
            last,
            check,
            added: Added::default(),
        })
    }

    /// Appends one text of the batch.
    fn one(&mut self, text: &str) -> Result<Appended, StoreError> {
        let Ok(raw) = serde_json::from_str::<Box<RawValue>>(text) else {
            self.added.refused += 1;
            return Ok(Appended::Refused(Refusal::NotJson));
        };
        let (event, stated) = match ReadEvent::from_text_stated(raw.clone()) {
            Ok(read) => read,
            Err(error) => {
                self.added.refused += 1;
                return Ok(Appended::Refused(Refusal::NotAnEvent(error)));
            }
        };
        point!(TextRead);
        if let Some((project, name, run)) = start_of(&event) {
            if claim(self.connection, project, name, run).map_err(StoreError::new)? != Claim::Held {
                self.added.contested += 1;
            }
            point!(NameClaimed);
        }
        let id = event.id();
        let held = self
            .held
            .query_row([id.as_bytes()], |row| {
                Ok((
                    Old {
                        change: row.get(0)?,
                        run: row.get(2)?,
                        session: row.get(3)?,
                        unread: row.get(4)?,
                    },
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(5)?,
                ))
            })
            .optional()
            .map_err(StoreError::new)?;
        let new = Candidate {
            event: &event,
            stated: &stated,
            text: &raw,
        };
        let (first, differed, old) = match held {
            None if self
                .removed
                .exists([id.as_bytes()])
                .map_err(StoreError::new)? =>
            {
                self.added.kept_out += 1;
                return Ok(Appended::Kept { differs: false });
            }
            None => (None, false, None),
            Some((_, _, text)) if text == raw.get() => {
                self.added.kept_out += 1;
                return Ok(Appended::Kept { differs: false });
            }
            Some((old, first, text)) => {
                let text = RawValue::from_string(text).map_err(StoreError::new)?;
                let (event, stated) = ReadEvent::from_text_stated(text.clone()).map_err(|error| {
                    StoreError::new(format!(
                        "the text that {id} holds is no event, though it was one when it was stored: {error}"
                    ))
                })?;
                let held = Candidate {
                    event: &event,
                    stated: &stated,
                    text: &text,
                };
                let parts = differs(new, held);
                if let Some(parts) = &parts {
                    self.difference
                        .execute(params![id.as_bytes(), bits(parts), raw.get()])
                        .map_err(StoreError::new)?;
                    point!(DifferenceRecorded);
                }
                if held_first(new, held).is_ge() {
                    self.added.kept_out += 1;
                    return Ok(Appended::Kept {
                        differs: parts.is_some(),
                    });
                }
                (Some(first), parts.is_some(), Some(old))
            }
        };
        let Some(next) = NonZeroU64::MIN.checked_add(self.last) else {
            return Err(StoreError::new(
                "the store holds the last change that a number of 64 bits holds",
            ));
        };
        let change = signed(next.get())?;
        let check = match self.check {
            Some(before) => check_of(&before.to_be_bytes(), raw.get()),
            None => check_of(self.store.as_uuid().as_bytes(), raw.get()),
        };
        self.change
            .execute(params![change, check])
            .map_err(StoreError::new)?;
        point!(ChangeWritten);
        if let Some(old) = &old {
            self.moved
                .execute(params![id.as_bytes(), old.change, old.run, old.session])
                .map_err(StoreError::new)?;
            self.remove.execute([old.change]).map_err(StoreError::new)?;
            point!(OldMoved);
        }
        let unread = matches!(event, ReadEvent::Unread(_));
        let first = first.unwrap_or(change);
        write_event(&mut self.event, change, first, &stated, unread, raw.get())
            .map_err(StoreError::new)?;
        point!(EventWritten);
        self.last = next.get();
        self.check = Some(check);
        self.added.unread += i64::from(unread);
        let position = Position::new(self.store, next, check);
        Ok(match old {
            None => {
                self.added.held += 1;
                Appended::New(position)
            }
            Some(old) => {
                self.added.replaced += 1;
                self.added.unread -= i64::from(old.unread);
                Appended::Replaced {
                    position,
                    differs: differed,
                }
            }
        })
    }

    /// Writes what the batch adds to the counts, and the number of its last change.
    fn end(self) -> Result<(), StoreError> {
        let Added {
            held,
            unread,
            replaced,
            kept_out,
            refused,
            contested,
        } = self.added;
        self.connection
            .execute(
                COUNTS,
                params![
                    signed(self.last)?,
                    held,
                    unread,
                    replaced,
                    kept_out,
                    refused,
                    contested
                ],
            )
            .map_err(StoreError::new)?;
        point!(CountsWritten);
        Ok(())
    }
}

/// The project, the name and the run of the start of a run that this build reads. A start that
/// this build cannot read names nothing that the store can read, so it claims nothing.
pub fn start_of(event: &ReadEvent) -> Option<(ProjectId, &RunName, RunId)> {
    match event {
        ReadEvent::Read(event) => match (&event.data, event.run) {
            (Data::RunStarted(started), Some(run)) => Some((started.project, &started.name, run)),
            _ => None,
        },
        ReadEvent::Unread(_) => None,
    }
}

/// Claims a name of a project for a run, as `Writer::claim` says: the name goes to the run where
/// no run of the project holds it, and stays with the run that holds it otherwise. It runs inside
/// the transaction of its caller.
pub fn claim(
    connection: &Connection,
    project: ProjectId,
    name: &RunName,
    run: RunId,
) -> rusqlite::Result<Claim> {
    let project = project.as_bytes();
    let made = connection.execute(CLAIM, params![project, name.as_str(), run.as_bytes()])?;
    if made == 1 {
        return Ok(Claim::Held);
    }
    let holder: [u8; 16] =
        connection.query_row(NAME_HOLDER, params![project, name.as_str()], |row| {
            row.get(0)
        })?;
    if holder == *run.as_bytes() {
        return Ok(Claim::Held);
    }
    let held_by = id_of(holder).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Blob,
            "the table names holds no id of a run".into(),
        )
    })?;
    Ok(Claim::Taken { held_by })
}

/// Writes the row of an event at its change, by the statement [`EVENT`]: its id, its first
/// change, what its text states of its envelope as [`Stated::of`] reads it, whether this build
/// left it unread, and the text as it came.
pub fn write_event(
    statement: &mut Statement<'_>,
    change: i64,
    first: i64,
    stated: &Stated,
    unread: bool,
    text: &str,
) -> rusqlite::Result<()> {
    statement.execute(params![
        change,
        stated.id.as_bytes(),
        first,
        stated.at.map(Timestamp::unix_millis),
        stated.kind.as_ref().map(KindName::as_str),
        stated.version.map(Version::get),
        stated.source.as_ref().map(Source::as_str),
        stated.node.as_ref().map(NodeId::as_bytes),
        stated.run.as_ref().map(RunId::as_bytes),
        stated.agent.as_ref().map(AgentId::as_bytes),
        stated.session.as_ref().map(SessionId::as_bytes),
        stated.turn.as_ref().map(TurnId::as_bytes),
        unread,
        text,
    ])?;
    Ok(())
}

/// The check of a change: the first four bytes of the SHA-256 of what came before it, the check of
/// the change before it or the id of the store for the first, and the text of its event. It is
/// the formula of the store in memory (`contract/memory.rs`), so the two give the same positions.
pub fn check_of(before: &[u8], text: &str) -> u32 {
    let digest = Sha256::new()
        .chain_update(before)
        .chain_update(text.as_bytes())
        .finalize();
    u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
}

/// The parts of a difference in the order of their bits in the column `parts`, from 1.
const PARTS: [Part; 6] = [
    Part::Kind,
    Part::Data,
    Part::Tree,
    Part::Node,
    Part::Actor,
    Part::Text,
];

/// The bit of a part of a difference in the column `parts`: kind 1, data 2, tree 4, node 8,
/// actor 16, text 32, as the migration says.
fn bit(part: Part) -> i64 {
    match part {
        Part::Kind => 1,
        Part::Data => 2,
        Part::Tree => 4,
        Part::Node => 8,
        Part::Actor => 16,
        Part::Text => 32,
    }
}

/// The column `parts` of a set of parts.
pub fn bits(parts: &BTreeSet<Part>) -> i64 {
    parts.iter().map(|part| bit(*part)).sum()
}

/// The set of parts of the column `parts`.
pub fn parts_of(bits: i64) -> BTreeSet<Part> {
    PARTS
        .into_iter()
        .filter(|part| bits & bit(*part) != 0)
        .collect()
}

/// The event that an id holds: its change, its first change, its run and session, whether this
/// build left it unread, and its text.
pub const HELD: &str = "SELECT change, first, run, session, unread, text FROM events WHERE id = ?1";

/// Whether a roll-up removed the event of an id.
pub const REMOVED: &str = "SELECT 1 FROM removed WHERE id = ?1";

/// A claim of a name: the name goes to the run where no run of the project holds it.
pub const CLAIM: &str = "INSERT INTO names (project, name, run) VALUES (?1, ?2, ?3) ON CONFLICT (project, name) DO NOTHING";

/// The run that holds a name of a project.
pub const NAME_HOLDER: &str = "SELECT run FROM names WHERE project = ?1 AND name = ?2";

/// The record of a difference: made at the first, with the text that first differed, and counted
/// and widened after.
pub const DIFFERENCE: &str = "INSERT INTO differences (id, count, parts, first) VALUES (?1, 1, ?2, ?3) ON CONFLICT (id) DO UPDATE SET count = count + 1, parts = parts | excluded.parts";

/// The row of a change.
pub const CHANGE: &str = r#"INSERT INTO changes (change, "check") VALUES (?1, ?2)"#;

/// What a change that is no longer its id's last stated of its run and session.
pub const MOVED: &str = "INSERT INTO moved (id, change, run, session) VALUES (?1, ?2, ?3, ?4)";

/// The removal of the row of an event that another replaces.
pub const REMOVE: &str = "DELETE FROM events WHERE change = ?1";

/// The row of an event.
pub const EVENT: &str = "INSERT INTO events (change, id, first, at, kind, version, source, node, run, agent, session, turn, unread, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)";

/// The counts after a batch, added to those of the store row.
pub const COUNTS: &str = "UPDATE store SET last = ?1, held = held + ?2, unread = unread + ?3, replaced = replaced + ?4, kept_out = kept_out + ?5, refused = refused + ?6, contested = contested + ?7 WHERE one = 1";

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::contract::{MemoryStore, Reader, Scope, Writer};
    use crate::sqlite::SqliteStore;
    use crate::sqlite::local::Roots;

    /// The checks of the first changes of `ep-7`, chained by [`check_of`], are those of the
    /// positions that the store in memory gives for the same texts.
    #[test]
    fn the_checks_are_those_of_the_store_in_memory() {
        let texts: Vec<String> = Sample::Ep7
            .read()
            .unwrap()
            .texts
            .into_iter()
            .take(64)
            .collect();
        let clock = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(8);
        let id = StoreId::new(draw(&clock, &entropy).unwrap());
        let mut memory = MemoryStore::new(id);
        let made = memory.append(texts.clone()).unwrap();
        let mut before = id.as_uuid().as_bytes().to_vec();
        for (text, made) in texts.iter().zip(&made) {
            let Appended::New(position) = made else {
                panic!("{made:?}: every event of ep-7 has an id of its own");
            };
            let check = check_of(&before, text);
            assert_eq!(position.check(), check);
            before = check.to_be_bytes().to_vec();
        }
    }

    #[test]
    fn every_part_has_a_bit_of_its_own() {
        let all: BTreeSet<Part> = PARTS.into_iter().collect();
        assert_eq!(bits(&all), 63);
        for part in PARTS {
            let one = BTreeSet::from([part]);
            assert_eq!(parts_of(bits(&one)), one);
        }
    }

    /// Every event that a store holds, by its position and its text, in the order of positions.
    fn log(store: &SqliteStore) -> Vec<(Position, String)> {
        let page = store
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("the store reads");
        page.entries
            .iter()
            .filter_map(|entry| entry.event())
            .map(|stored| (stored.position, stored.text.get().to_owned()))
            .collect()
    }

    #[test]
    fn a_batch_that_fills_the_disk_in_its_middle_leaves_nothing() {
        let home = Home::new("store-full-batch").expect("a home of the kit");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(3)).expect("a seeded source never fails");
        let mut store = SqliteStore::open(
            home.folder(),
            made,
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .unwrap_or_else(|error| panic!("the store opens: {error}"))
        .store;
        let texts: Vec<String> = Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .take(72)
            .collect();
        store
            .append(texts[..8].to_vec())
            .expect("the first batch is held");
        let (log_before, counts_before) = (log(&store), store.counts().expect("the counts read"));

        // The file may grow by two pages, which the first text of the batch fits in and the
        // whole batch does not.
        let pages: i64 = store
            .connection
            .query_row("PRAGMA page_count", [], |row| row.get(0))
            .expect("the pages are counted");
        let most: i64 = store
            .connection
            .query_row(
                &format!("PRAGMA max_page_count = {}", pages + 2),
                [],
                |row| row.get(0),
            )
            .expect("the most pages are set");
        assert_eq!(most, pages + 2);
        let full = store
            .append(texts[8..].to_vec())
            .expect_err("the batch fills the file");
        assert!(full.to_string().contains("full"), "{full}");
        assert_eq!(log(&store), log_before, "nothing of the batch is held");
        assert_eq!(store.counts().expect("the counts read"), counts_before);

        // The first text of the batch fits: the batch filled the file in its middle, and the
        // store goes on.
        let made = store
            .append(texts[8..9].to_vec())
            .expect("the first text of the batch fits");
        assert!(matches!(made.as_slice(), [Appended::New(_)]), "{made:?}");
        assert_eq!(log(&store).len(), log_before.len() + 1);
    }
}
