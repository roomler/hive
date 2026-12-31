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
//!    and counted. So it is too, whichever comes first, where a search misses the row that the index
//!    of the ids names and a walk through the table finds it ([`HELD_AT`]), as SQLite removes no row
//!    that it does not find. Where the held row does not read (`damaged`), the row stays as it is:
//!    the text is kept out as one that differs, and the record of the difference keeps it where the
//!    check of the change says that it is the text that the row lost, and otherwise the first that
//!    came. A text of an id that the store does not hold, whose event a roll-up removed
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
use rusqlite::{Connection, OptionalExtension as _, Row, Statement, params};
use serde_json::value::RawValue;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::damaged::{self, NotRead};
use super::read::Of;
use super::seek::Found;
use super::{id_of, read, seek, signed};
use crate::contract::{
    Appended, Candidate, Claim, Part, Position, Refusal, StoreError, StoreId, differs, held_first,
};

/// Appends a batch inside the savepoint of its caller, as `Writer::append` says, and gives what
/// became of each text. Where it fails, its caller rolls the savepoint back, and nothing of the
/// batch is kept.
pub fn batch(
    connection: &Connection,
    of: Of<'_>,
    texts: &[String],
) -> Result<Vec<Appended>, StoreError> {
    let mut batch = Batch::new(connection, of)?;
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
    of: Of<'c>,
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

/// What the row of an id holds, and its text where that reads.
type HeldRow = (Old, Result<String, NotRead>);

/// What the row of a replaced event held, which its replacement needs.
struct Old {
    change: i64,
    first: i64,
    run: Option<Vec<u8>>,
    session: Option<Vec<u8>>,
    unread: bool,
    /// Whether the index of the ids does not give it, or a search by its change misses it. SQLite
    /// removes no such row, so nothing takes its place.
    hidden: bool,
}

impl Old {
    /// What [`HELD`] and [`HELD_AT`] select, with the text and the id that the row holds. Of one
    /// whose text does not read nothing but its change is asked.
    fn of(
        row: &Row<'_>,
        hidden: bool,
    ) -> rusqlite::Result<(Self, Result<String, NotRead>, Option<Uuid>)> {
        let text = damaged::text_of(row, 5)?;
        if text.is_err() {
            return Ok((Self::at(row.get(0)?), text, None));
        }
        let change = row.get(0)?;
        let columns = || -> rusqlite::Result<Self> {
            Ok(Self {
                change,
                first: row.get(1)?,
                run: row.get(2)?,
                session: row.get(3)?,
                unread: row.get(4)?,
                hidden,
            })
        };
        let id = damaged::id_of(row, 6)?;
        let old = match columns() {
            // SQLite finds no entry of its index for a row that holds no id, and takes no such row out.
            Ok(old) => Self {
                hidden: hidden || id.is_none(),
                ..old
            },
            // A column is of another type than an append writes. The text is held all the same, and nothing takes the
            // place of a row that is damaged.
            Err(rusqlite::Error::InvalidColumnType(..)) => Self {
                unread: !damaged::read_before(row, 4)?,
                hidden: true,
                ..Self::at(change)
            },
            Err(error) => return Err(error),
        };
        Ok((old, text, id))
    }

    /// That of a row of which nothing but its change is asked.
    fn at(change: i64) -> Self {
        Self {
            change,
            first: change,
            run: None,
            session: None,
            unread: false,
            hidden: false,
        }
    }
}

impl<'c> Batch<'c> {
    fn new(connection: &'c Connection, of: Of<'c>) -> Result<Self, StoreError> {
        let prepare = |sql| connection.prepare(sql).map_err(StoreError::new);
        let (last, check) = read::last(connection)?;
        Ok(Self {
            connection,
            of,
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
        let held = self.held_by(id)?;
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
            Some((_, Ok(text))) if text == raw.get() => {
                self.added.kept_out += 1;
                return Ok(Appended::Kept { differs: false });
            }
            Some((old, text)) => {
                let (event, stated, text) = match damaged::event_of(Some(id), text, !old.unread) {
                    Ok(held) => held,
                    Err(why) => return self.kept_out_of(old.change, why, new),
                };
                let held = Candidate {
                    event: &event,
                    stated: &stated,
                    text: &text,
                };
                let parts = differs(new, held);
                if let Some(parts) = &parts {
                    self.difference
                        .execute(params![id.as_bytes(), bits(parts), raw.get(), false])
                        .map_err(StoreError::new)?;
                    point!(DifferenceRecorded);
                }
                if held_first(new, held).is_ge() || old.hidden {
                    self.added.kept_out += 1;
                    return Ok(Appended::Kept {
                        differs: parts.is_some(),
                    });
                }
                (Some(old.first), parts.is_some(), Some(old))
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
            None => check_of(self.of.store.as_uuid().as_bytes(), raw.get()),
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
        let position = Position::new(self.of.store, next, check);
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

    /// What the row of an id holds, and its text. A row that the index of the ids does not give, or
    /// that a search by its change misses, is looked for in the table (`seek`), and no text can
    /// take its place. Where nothing is found, it counts as one that does not read.
    fn held_by(&mut self, id: Uuid) -> Result<Option<HeldRow>, StoreError> {
        if let Some((change, why)) = self.of.damaged.refused(self.connection, id)? {
            return Ok(Some((Old::at(change), Err(why))));
        }
        // The row of another id, which lost its change, may state the one of this id.
        let is_of_it = |holds: &Option<Uuid>| holds.is_none_or(|holds| holds == id);
        let change = match self.of.damaged.hidden(id) {
            Some(change) => signed(change.get())?,
            None => {
                let held = self
                    .held
                    .query_row([id.as_bytes()], |row| Old::of(row, false));
                match held.optional().map_err(StoreError::new)? {
                    None => return Ok(None),
                    Some((old, Err(NotRead::Lost), _)) => old.change,
                    Some((old, text, holds)) if is_of_it(&holds) => return Ok(Some((old, text))),
                    Some((old, ..)) => old.change,
                }
            }
        };
        let row = |row: &Row<'_>| Old::of(row, true);
        let found = seek::At::new(self.connection, HELD_AT).and_then(|mut at| {
            let mut found = at.rows(&[change], row)?;
            at.own(&[change], &mut found, row, |(_, _, holds)| {
                Ok(is_of_it(holds))
            })?;
            found.pop().unwrap_or(Ok(Found::Lost))
        });
        Ok(Some(match found.map_err(StoreError::new)? {
            Found::Whole((old, text, _)) => (old, text),
            Found::Torn(_) | Found::Lost => (Old::at(change), Err(NotRead::Lost)),
        }))
    }

    /// Keeps a text out of a held row that does not read, which stays as it is, and records the
    /// difference: the parts in which the text differs from what the row still says, and the text
    /// ([`Part::Text`]) in any case, so that the record holds a text for the row. It is the one that the
    /// row lost, where one that came is that by the check of the change, and otherwise the first.
    fn kept_out_of(
        &mut self,
        change: i64,
        why: NotRead,
        new: Candidate<'_>,
    ) -> Result<Appended, StoreError> {
        let change = u64::try_from(change).ok().and_then(NonZeroU64::new);
        let change = change.ok_or_else(|| {
            StoreError::new("the table events holds a change that no store makes")
        })?;
        let text = new.text.get();
        let mut came = Came::new(self.connection, self.of.store);
        let lost = came.is_it(signed(change.get()).unwrap_or(i64::MAX), text);
        let lost = lost.map_err(StoreError::new)? == Some(true);
        let stands = damaged::made(self.connection, self.of.damaged, change, why)?;
        let (event, stated, text) = stands.text;
        let held = Candidate {
            event: &event,
            stated: &stated,
            text: &text,
        };
        let mut parts = differs(new, held).unwrap_or_default();
        parts.insert(Part::Text);
        self.difference
            .execute(params![
                new.stated.id.as_bytes(),
                bits(&parts),
                new.text.get(),
                lost
            ])
            .map_err(StoreError::new)?;
        point!(DifferenceRecorded);
        self.added.kept_out += 1;
        Ok(Appended::Kept { differs: true })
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

/// Whether the index of the ids names a change for the id of a row. A page of it that SQLite refuses names none.
pub(super) fn is_named(
    connection: &Connection,
    change: i64,
    id: Option<Uuid>,
) -> rusqlite::Result<bool> {
    let Some(id) = id else {
        return Ok(false);
    };
    let named = connection.query_row(damaged::CHANGE_OF, [id.as_bytes()], |row| {
        row.get::<_, i64>(0)
    });
    match named.optional() {
        Err(error) if seek::refused(&error) => Ok(false),
        named => Ok(named? == Some(change)),
    }
}

/// The checks of the changes of a store, which say whether a text is the one that came for a change.
pub(super) struct Came<'c> {
    connection: &'c Connection,
    store: StoreId,
    /// The question for a check, from the first row on that needs it: most reads meet none.
    checks: Option<Statement<'c>>,
}

impl<'c> Came<'c> {
    pub fn new(connection: &'c Connection, store: StoreId) -> Self {
        Self {
            connection,
            store,
            checks: None,
        }
    }

    /// Whether the row of an id stands at its own change. It holds that change twice, as its key and as the first one
    /// of its id, but where another event of its id came before. There the check says whether the text is the one of
    /// the change, and where the text does not read or the check is damaged itself, the index of the ids.
    pub fn is_placed(
        &mut self,
        change: i64,
        id: Option<Uuid>,
        first: Option<i64>,
        text: Option<&str>,
    ) -> rusqlite::Result<bool> {
        if first == Some(change) {
            return Ok(true);
        }
        let is_doubtful = match text {
            Some(text) => self.is_it(change, text)? == Some(false),
            None => first.is_some(),
        };
        Ok(!is_doubtful || is_named(self.connection, change, id)?)
    }

    /// Whether a text is the one that came for a change, by the check of the change and that of the one before it.
    /// Where the log lacks one of the two, nothing says so and there is no answer.
    pub fn is_it(&mut self, change: i64, text: &str) -> rusqlite::Result<Option<bool>> {
        // The key of a damaged row can be any number.
        let (made, own) = (self.makes(change, None, text)?, self.check(change)?);
        Ok((made.zip(own)).map(|(made, own)| made == own))
    }

    /// The check that a text makes of a change, over the check `before` it, or over the one that the log holds where none
    /// is given.
    pub fn makes(
        &mut self,
        change: i64,
        before: Option<u32>,
        text: &str,
    ) -> rusqlite::Result<Option<u32>> {
        let of = |check: u32| check_of(&check.to_be_bytes(), text);
        Ok(match (before, change.saturating_sub(1)) {
            (Some(before), _) => Some(of(before)),
            (None, 0) => Some(check_of(self.store.as_uuid().as_bytes(), text)),
            (None, before) => self.check(before)?.map(of),
        })
    }

    /// The check of a change, where the log holds one.
    pub fn check(&mut self, change: i64) -> rusqlite::Result<Option<u32>> {
        let checks = match &mut self.checks {
            Some(checks) => checks,
            none => none.insert(self.connection.prepare(read::CHECK)?),
        };
        let check = checks.query_row([change], |row| damaged::check_of(row, 0));
        Ok(check.optional()?.flatten())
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
pub const HELD: &str = "SELECT i.change, e.first, e.run, e.session, e.unread, e.text, e.id FROM events i LEFT JOIN events e ON e.change = i.change WHERE i.id = ?1";

/// The same of the row of a change, for an id that the index of the ids does not give.
pub const HELD_AT: &str = "SELECT e.change, e.first, e.run, e.session, e.unread, e.text, e.id FROM events e WHERE e.change = ?1";

/// Whether a roll-up removed the event of an id.
pub const REMOVED: &str = "SELECT 1 FROM removed WHERE id = ?1";

/// A claim of a name: the name goes to the run where no run of the project holds it.
pub const CLAIM: &str = "INSERT INTO names (project, name, run) VALUES (?1, ?2, ?3) ON CONFLICT (project, name) DO NOTHING";

/// The run that holds a name of a project.
pub const NAME_HOLDER: &str = "SELECT run FROM names WHERE project = ?1 AND name = ?2";

/// The record of a difference: made at the first, with the text that first differed, and counted
/// and widened after. A text that a damaged row lost takes the place of the text of the record.
pub const DIFFERENCE: &str = "INSERT INTO differences (id, count, parts, first) VALUES (?1, 1, ?2, ?3) ON CONFLICT (id) DO UPDATE SET count = count + 1, parts = parts | excluded.parts, first = CASE WHEN ?4 THEN excluded.first ELSE first END";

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
    use crate::contract::{MemoryStore, Reader, Scope, StoreId, Writer};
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
