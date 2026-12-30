//! A row of the log that is damaged: what the store gives in its place, and how many it met.
//!
//! The append keeps a text only where it is an event (`Writer::append`), so a row whose text is none
//! was changed after it: by the disk, or by another program. SQLite holds the pages of a file and not
//! what a text says, so it gives such a row as any other. A row does not read where its text is no
//! UTF-8, no JSON, or JSON that is no event, where its text states another id than the row, as the
//! text of another row in its place would, where it is an event that this build does not read and the row
//! says that Hive read it, as after a letter of its kind changed, and where a lost sector took the head of the row, which says
//! where its columns stand, and with it the change that is its key, or a page over which its text goes on
//! ([`NotRead`]). A page of the table that SQLite refuses is another matter: every read that meets it
//! fails.
//!
//! - **It is an unread event.** Every read gives such a row as it gives an event of a later build: at
//!   its position, as a `ReadEvent::Unread`, with what is stated of its envelope. So every reader of
//!   the log has its answer already: a request whose cost is not known, an event of its kind, of its
//!   run and of its session, and no place in the log that shifts.
//! - **What is stated** the append wrote into the columns of the row from the text as it came. Where the
//!   columns are lost as well, the indexes of the table still name the id, the run, the session and the
//!   kind by the change ([`Columns::sought`]), and the earlier changes of the id are in `moved`. A row
//!   whose kind is known from neither may be of any kind, so every read of some kinds gives it.
//! - **The text in its place** is one that the store makes of those parts ([`made`]), since an event
//!   carries a text that is JSON. It begins with [`FIELD`], which names the change and says why the
//!   row does not read, and it states no data, so that no build ever reads it. An event that a build
//!   wrote begins with its id and comes first of the two by the rule of the held event
//!   (`held_first`), so another store that took this text, as from an export, takes the event over it.
//! - **The row stays as it is.** Nothing writes it, moves it or removes it. A text that comes for its id
//!   is kept out, and the store records the difference with that text (`append`), which may be the text
//!   that was lost. A roll-up of its turn is refused (`rollup`).
//! - **It is counted.** Every reader of a store notes the rows that it met in one place
//!   ([`DamagedRows`]), and `Counts::unread` counts them. The start of the daemon reads the whole
//!   log, so from then on the count is that of the log. That reader also holds the number of events that
//!   it gave against the number that the store says it holds, and what is missing is counted too. The
//!   store never looks through the log for them on its own: `hive db check` does, in a file
//!   (`backup::check`).
//!
//! A row whose text reads, and of whose change the log lost the check, is read as its event. It is
//! counted all the same ([`NotRead::NoCheck`]), since nothing holds its text against what came.
//!
//! Some damage is none of these. A text that was changed into another event of the same id reads as that
//! event, or as one of a later build where it was one, and `hive db check` alone finds it, by the check of
//! its change. A column that no longer says
//! what the text states is found by nothing: the text decides what the row is, and a read by a run, a
//! session or a kind goes by the index. An index that lost entries hides their events from the reads that
//! go by it, and from no other: `hive db check` finds that too.

use core::fmt;
use core::num::NonZeroU64;
use core::ops::Bound;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::event::{ReadEvent, Stated};
use hive_core::time::Timestamp;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension as _, Row, params};
use serde_json::json;
use serde_json::value::RawValue;
use uuid::Uuid;

use super::seek::{self, Found};
use super::signed;
use crate::contract::{Position, StoreError, StoreId, Stored};

/// The field with which the text begins that stands for a row that does not read.
pub const FIELD: &str = "row_damaged";

/// The most rows of which [`DamagedRows`] keeps what they state. It counts every one.
pub const MOST: usize = 1_000;

/// What a row that does not read holds, in the order in which the row keeps it.
pub const ROW: &str = "SELECT e.id, e.at, e.kind, e.version, e.source, e.node, e.run, e.agent, e.session, e.turn, e.unread, e.text FROM events e WHERE e.change = ?1";

/// The change of the row of an id, by the index of the ids alone.
pub const CHANGE_OF: &str = "SELECT i.change FROM events i WHERE i.id = ?1";

/// The first change at which an id held an event, where it held an earlier one than its last.
pub const FIRST: &str = "SELECT min(change) FROM moved WHERE id = ?1";

/// The changes after a change and up to another at which an event came again, by the index of those. The term
/// `first < change` is the one of the partial index.
pub const CAME_AGAIN: &str = "SELECT i.change FROM events i INDEXED BY events_again WHERE i.first < i.change AND i.change > ?1 AND i.change <= ?2 ORDER BY i.change";

/// Those of [`CAME_AGAIN`] whose row says its id and the first change of it: `moved` holds that change of the id, and the
/// index of the ids names the change of the row for it.
pub const SAYS_ITS_ID: &str = "SELECT i.change FROM events i INDEXED BY events_again CROSS JOIN events e WHERE e.change = i.change AND i.first < i.change AND i.change > ?1 AND i.change <= ?2 AND e.first < i.change AND EXISTS (SELECT 1 FROM moved m WHERE m.id = e.id AND m.change = e.first) AND EXISTS (SELECT 1 FROM events x INDEXED BY sqlite_autoindex_events_1 WHERE x.id = e.id AND +x.change = i.change) ORDER BY i.change";

/// The id of the row of a change and the first change of that id, as the row holds the two.
pub const SAID: &str = "SELECT e.id, e.first FROM events e WHERE e.change = ?1";

/// Whether an id held an event at some change before another, and at one of its own.
pub const HELD_BEFORE: &str =
    "SELECT EXISTS (SELECT 1 FROM moved m WHERE m.id = ?1 AND m.change < ?2 AND m.change >= ?3)";

/// The ids of the rows of the changes that the list `?1` names, as the index of the ids names them. It walks through
/// the entries, as [`SOUGHT_ID`] does.
pub const SOUGHT_IDS: &str = "SELECT change, id FROM events INDEXED BY sqlite_autoindex_events_1 WHERE +change IN (SELECT value FROM json_each(?1))";

/// The id of the row of a change as the index of the ids names it. It walks through the entries, as no
/// index begins with the change, and so do the three that follow.
pub const SOUGHT_ID: &str =
    "SELECT id FROM events INDEXED BY sqlite_autoindex_events_1 WHERE +change = ?1";

/// The kind of the row of a change as the index of the kinds names it.
pub const SOUGHT_KIND: &str =
    "SELECT kind FROM events INDEXED BY events_of_kind WHERE +change = ?1";

/// The run of the row of a change as the index of the runs names it.
pub const SOUGHT_RUN: &str =
    "SELECT run FROM events INDEXED BY events_of_run WHERE run IS NOT NULL AND +change = ?1";

/// The session of the row of a change as the index of the sessions names it.
pub const SOUGHT_SESSION: &str = "SELECT session FROM events INDEXED BY events_of_session WHERE session IS NOT NULL AND +change = ?1";

/// What is damaged of a row of the log.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub enum NotRead {
    /// Its text is no text: no UTF-8.
    NoText,
    /// Its text is no JSON, as one that was cut or that holds zeros.
    NoJson,
    /// Its text is JSON and no event: no object, or no UUID as its id.
    NoEvent,
    /// Its text is an event of another id than the row's.
    OtherId,
    /// Its text is an event that this build does not read, and the row says that Hive read the one that it
    /// took: a letter changed, as one of its kind. Where the check of its change is lost, it may be one that a later
    /// build wrote, and nothing says so.
    ReadBefore,
    /// What SQLite keeps of the row is lost: the head that says where its columns stand, or its key with
    /// it, so that an index alone names it.
    Lost,
    /// Its text ends too early: a page over which it goes on is lost, or the number of that page, or its
    /// length.
    Torn,
    /// Its text reads, and the log holds no check of its change, which the positions of the log are made
    /// of. It is the one damage under which the row is given as its event.
    NoCheck,
}

impl fmt::Display for NotRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoText => "its text is no UTF-8",
            Self::NoJson => "its text is no JSON",
            Self::NoEvent => "its text is no event",
            Self::OtherId => "its text is an event of another id",
            Self::ReadBefore => {
                "its text is no event that Hive reads here, and nothing says that it came so"
            }
            Self::Lost => "a part of the file that held its head is lost",
            Self::Torn => "a part of the file that held its text is lost",
            Self::NoCheck => "the log holds no check of its change",
        })
    }
}

/// A damaged row of the log.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DamagedRow {
    /// Its change, which is its place in the log.
    pub change: NonZeroU64,
    /// What is damaged of it.
    pub why: NotRead,
    /// What it states of the envelope of its event, its id among it.
    pub stated: Stated,
}

impl fmt::Display for DamagedRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            change,
            why,
            stated,
        } = self;
        let id = stated.id;
        match why {
            NotRead::NoCheck => write!(f, "the row of the change {change}, {id}: {why}"),
            _ => write!(
                f,
                "the row of the change {change}, {id}, does not read: {why}"
            ),
        }
    }
}

/// The damaged rows of a store, each once, as its readers met them since its opening. Every reader of
/// the store notes what it meets here, and a clone is another handle of the same count.
#[derive(Clone, Debug, Default)]
pub struct DamagedRows(Arc<Mutex<Met>>);

#[derive(Debug, Default)]
struct Met {
    /// The change of each. None leaves again, as no damaged row leaves the log.
    changes: BTreeSet<NonZeroU64>,
    /// Those that SQLite refuses or does not find.
    refused: BTreeMap<NonZeroU64, NotRead>,
    /// Those of them that are read as their event ([`NotRead::NoCheck`]).
    unchecked: u64,
    /// Those that are unread and whose row does not say so, which the row of the store does not count.
    unmarked: u64,
    /// Those of which nothing says the kind.
    kindless: BTreeSet<NonZeroU64>,
    /// The events that a read of the whole log did not find.
    missing: u64,
    /// The change after which, and the one up to which, each row of an event that came again was looked at.
    looked: (i64, i64),
    /// The changes of those that do not say their id and the first change of it, each with the id that another part of
    /// the store gives for it.
    others: BTreeMap<i64, Option<Uuid>>,
    /// The first [`MOST`] of them.
    rows: BTreeMap<NonZeroU64, DamagedRow>,
    /// What stands for those of these whose columns are lost, which takes a walk through the indexes.
    sought: BTreeMap<NonZeroU64, StandsFor>,
}

impl DamagedRows {
    /// How many there are, and the events of the log that no row was found for.
    pub fn count(&self) -> u64 {
        let met = self.met();
        number(met.changes.len()).saturating_add(met.missing)
    }

    /// How many events the log holds of which only a part is known, or nothing: the rows of
    /// [`DamagedRows::count`] without those that are read as their event.
    pub fn unknown(&self) -> u64 {
        self.count().saturating_sub(self.met().unchecked)
    }

    /// The rows, in the order of the log: the first [`MOST`] that were met.
    pub fn rows(&self) -> Vec<DamagedRow> {
        self.met().rows.values().cloned().collect()
    }

    /// The change of the row of an id and what is damaged of it, where a read met it as one that SQLite
    /// refuses or does not find. A transaction that writes reads no column of such a row: SQLite commits
    /// none in which it refused one.
    pub(super) fn refused(
        &self,
        connection: &Connection,
        id: Uuid,
    ) -> Result<Option<(i64, NotRead)>, StoreError> {
        if self.met().refused.is_empty() {
            return Ok(None);
        }
        let change = connection.query_row(CHANGE_OF, [id.as_bytes()], |row| row.get::<_, i64>(0));
        let change = change.optional().map_err(StoreError::new)?;
        let change = change.and_then(|change| u64::try_from(change).ok().and_then(NonZeroU64::new));
        let met = self.met();
        let why = change.and_then(|change| Some((change, *met.refused.get(&change)?)));
        why.map(|(change, why)| Ok((signed(change.get())?, why)))
            .transpose()
    }

    /// How many of them the row of the store does not count as unread.
    pub(super) fn unmarked(&self) -> u64 {
        self.met().unmarked
    }

    /// The changes after a change of those that may be of any kind.
    pub(super) fn kindless(&self, after: u64) -> Vec<u64> {
        let met = self.met();
        let changes = met.kindless.iter().map(|change| change.get());
        changes.filter(|change| *change > after).collect()
    }

    /// The rows of the events that came again after a change and up to another that do not say their id and the first
    /// change of it, by their changes, each with the id that another part of the store gives for it.
    pub(super) fn others(&self, from: i64, to: i64) -> Vec<(i64, Option<Uuid>)> {
        let after = (Bound::Excluded(from), Bound::Included(to.max(from)));
        let met = self.met();
        if met.others.is_empty() || to <= from {
            return Vec::new();
        }
        let others = met.others.range(after);
        others.map(|(change, id)| (*change, *id)).collect()
    }

    /// Has the next read look at each row of an event that came again once more.
    pub(super) fn looks_anew(&self) {
        self.met().looked = (0, 0);
    }

    /// Notes that a read of the whole log, from the beginning to its end, gave `given` events where the
    /// store says that it holds `held`.
    pub(super) fn ended(&self, given: u64, held: u64) {
        self.met().missing = held.saturating_sub(given);
    }

    /// Notes a row that is read as its event, though the log holds no check of its change.
    pub(super) fn unchecked(&self, event: &Stored) {
        let row = DamagedRow {
            change: event.position.change(),
            why: NotRead::NoCheck,
            stated: event.stated.clone(),
        };
        let mut met = self.met();
        met.unchecked += u64::from(met.note(row));
    }

    /// Notes a row that does not read, and what stands for it.
    fn unread(&self, change: NonZeroU64, why: NotRead, stands: &StandsFor) {
        let stated = stands.text.1.clone();
        let kindless = stated.kind.is_none();
        let row = DamagedRow {
            change,
            why,
            stated,
        };
        let mut met = self.met();
        if met.note(row) {
            met.unmarked += u64::from(!stands.marked);
            if kindless {
                met.kindless.insert(change);
            }
        }
        if stands.sought && met.rows.contains_key(&change) {
            met.sought.insert(change, stands.clone());
        }
    }

    /// What stands for a row that was sought through the indexes before.
    fn sought(&self, change: NonZeroU64) -> Option<StandsFor> {
        self.met().sought.get(&change).cloned()
    }

    fn met(&self) -> MutexGuard<'_, Met> {
        // A panic under the lock left the counts one row apart at the most, and never a row lost.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Met {
    /// Whether the row is met for the first time.
    fn note(&mut self, row: DamagedRow) -> bool {
        let new = self.changes.insert(row.change);
        if matches!(row.why, NotRead::Torn | NotRead::Lost) {
            self.refused.insert(row.change, row.why);
        }
        if new && self.rows.len() < MOST {
            self.rows.insert(row.change, row);
        }
        new
    }
}

/// The changes after a change and up to another at which an event came again, in their order.
pub(super) fn came_again(
    connection: &Connection,
    (from, to): (i64, i64),
) -> rusqlite::Result<Vec<i64>> {
    let mut came = connection.prepare(CAME_AGAIN)?;
    came.query_map([from, to], |row| row.get(0))?.collect()
}

/// Looks at each row of an event that came again after a change and up to another which no look met before. A read finds what
/// came again and what left a run by the id of such a row and by the first change of that id, for which it has the row
/// alone. So each row is held once against `moved`, which holds the first change of the id, and against the index of the
/// ids. For one that is not as they say, the id is the one of which `moved` holds an earlier change: the one that the
/// index names for the change, or else that of the row. Where SQLite refuses a page of the index, it says nothing against
/// a row, and where it refuses one of `moved`, the read that needs it says so.
pub(super) fn looks_at_what_came_again(
    connection: &Connection,
    rows: &DamagedRows,
    (from, to): (i64, i64),
) -> Result<(), StoreError> {
    let looked = rows.met().looked;
    // What was looked at is one part of the log, which grows where a read goes on at either end of it.
    let (parts, looked) = match from <= looked.1 && looked.0 <= to {
        true => (
            [(from, looked.0), (looked.1, to)],
            (from.min(looked.0), to.max(looked.1)),
        ),
        false => ([(from, to), (to, to)], (from, to)),
    };
    for (from, to) in parts.into_iter().filter(|(from, to)| from < to) {
        let others = others(connection, (from, to)).map_err(StoreError::new)?;
        let mut met = rows.met();
        met.others
            .retain(|change, _| *change <= from || *change > to);
        met.others.extend(others);
        met.looked = looked;
    }
    Ok(())
}

/// The rows of [`looks_at_what_came_again`] that are not as the rest of the store says, each with its id.
fn others(
    connection: &Connection,
    bounds: (i64, i64),
) -> rusqlite::Result<BTreeMap<i64, Option<Uuid>>> {
    let mut whole = connection.prepare(SAYS_ITS_ID)?;
    let whole = whole.query_map([bounds.0, bounds.1], |row| row.get::<_, i64>(0));
    let whole = match whole.and_then(Iterator::collect::<rusqlite::Result<BTreeSet<i64>>>) {
        // Each is asked for on its own.
        Err(error) if seek::refused(&error) => BTreeSet::new(),
        whole => whole?,
    };
    let mut said = connection.prepare(SAID)?;
    let mut held = connection.prepare(HELD_BEFORE)?;
    let mut named = connection.prepare(CHANGE_OF)?;
    // Nothing where SQLite refuses a page for the answer.
    fn answer<T>(answer: rusqlite::Result<T>) -> rusqlite::Result<Option<T>> {
        match answer {
            Err(error) if seek::refused(&error) => Ok(None),
            answer => answer.map(Some),
        }
    }
    let mut others = BTreeMap::new();
    for change in came_again(connection, bounds)? {
        if whole.contains(&change) {
            continue;
        }
        let row = said.query_row([change], |row| Ok((id_of(row, 0)?, number_of(row, 1)?)));
        let (id, first) = answer(row.optional())?.flatten().unwrap_or_default();
        if let Some((id, first)) = id.zip(first).filter(|(_, first)| *first < change) {
            let is_held =
                held.query_row(params![id.as_bytes(), first + 1, first], |row| row.get(0));
            let of_the_id = named.query_row([id.as_bytes()], |row| row.get::<_, i64>(0));
            if answer(is_held)?.unwrap_or(true)
                && answer(of_the_id.optional())?.is_none_or(|named| named == Some(change))
            {
                continue;
            }
        }
        others.insert(change, id);
    }
    if others.is_empty() {
        return Ok(others);
    }
    let list = json!(others.keys().collect::<Vec<_>>()).to_string();
    let mut sought = connection.prepare(SOUGHT_IDS)?;
    let mut entries = sought.query([list])?;
    let mut by_the_index = BTreeMap::new();
    // What stands behind a page that SQLite refuses is not found.
    while let Some(Some(entry)) = answer(entries.next())? {
        by_the_index.insert(entry.get::<_, i64>(0)?, id_of(entry, 1)?);
    }
    for (change, id) in &mut others {
        let ids = [by_the_index.get(change).copied().flatten(), *id];
        *id = None;
        for of in ids.into_iter().flatten() {
            let is_held = held.query_row(params![of.as_bytes(), change, 0], |row| row.get(0));
            if id.is_none() && answer(is_held)?.unwrap_or(true) {
                *id = Some(of);
            }
        }
    }
    Ok(others)
}

fn number(of: usize) -> u64 {
    u64::try_from(of).unwrap_or(u64::MAX)
}

/// An event as its text gives it, with what the text states and the text.
pub(super) type Text = (ReadEvent, Stated, Box<RawValue>);

/// The event of the row of `id`, which holds `text`, and which says that Hive `read` its event when it
/// took it, or an opening after that. It is the one reading of a held text: whatever reads a row of the
/// log judges it here.
///
/// An opening by another build holds that mark of every row to what this build reads (`reread`), so a text
/// that is an event of a later build in a row that says "read" is none that came so.
pub(super) fn event_of(
    id: Option<Uuid>,
    text: Result<String, NotRead>,
    read: bool,
) -> Result<Text, NotRead> {
    let text = json_of(text)?;
    let (event, stated) =
        ReadEvent::from_text_stated(text.clone()).map_err(|_| NotRead::NoEvent)?;
    if Some(stated.id) != id {
        return Err(NotRead::OtherId);
    }
    if read && matches!(event, ReadEvent::Unread(_)) {
        return Err(NotRead::ReadBefore);
    }
    Ok((event, stated, text))
}

/// The text of the row of `id` where it reads, for who asks for no more: it refuses what [`event_of`]
/// refuses (`Stated::of`), without the reading of the data.
pub(super) fn read_of(
    id: Option<Uuid>,
    text: Result<String, NotRead>,
) -> Result<Box<RawValue>, NotRead> {
    Ok(stated_of(id, text)?.0)
}

/// [`read_of`], with what the text states of the envelope of its event.
pub(super) fn stated_of(
    id: Option<Uuid>,
    text: Result<String, NotRead>,
) -> Result<(Box<RawValue>, Stated), NotRead> {
    let text = json_of(text)?;
    let stated = Stated::of(&text).map_err(|_| NotRead::NoEvent)?;
    match Some(stated.id) == id {
        true => Ok((text, stated)),
        false => Err(NotRead::OtherId),
    }
}

fn json_of(text: Result<String, NotRead>) -> Result<Box<RawValue>, NotRead> {
    RawValue::from_string(text?).map_err(|_| NotRead::NoJson)
}

/// The text of a row, from the column `at`. No append writes a row without one: its head is lost.
pub(super) fn text_of(row: &Row<'_>, at: usize) -> rusqlite::Result<Result<String, NotRead>> {
    Ok(match row.get_ref(at)? {
        ValueRef::Text(bytes) => str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| NotRead::NoText),
        _ => Err(NotRead::Lost),
    })
}

/// Whether a row says that Hive read its event, from the column `at`.
pub(super) fn read_before(row: &Row<'_>, at: usize) -> rusqlite::Result<bool> {
    Ok(row.get_ref(at)? == ValueRef::Integer(0))
}

/// The check of a change, from the column `at`, where the log holds one.
pub(super) fn check_of(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<u32>> {
    Ok(match row.get_ref(at)? {
        ValueRef::Integer(check) => u32::try_from(check).ok(),
        _ => None,
    })
}

/// The number of a row, from the column `at`, where it holds one.
pub(super) fn number_of(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<i64>> {
    Ok(match row.get_ref(at)? {
        ValueRef::Integer(number) => Some(number),
        _ => None,
    })
}

/// The id of a row, from the column `at`, where it holds one.
pub(super) fn id_of(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<Uuid>> {
    Ok(match row.get_ref(at)? {
        ValueRef::Blob(bytes) => Uuid::from_slice(bytes).ok(),
        _ => None,
    })
}

/// The first change at which the id of a row held an event: an earlier one of `moved`, or its own.
pub(super) fn first_of(
    connection: &Connection,
    id: Option<Uuid>,
    change: NonZeroU64,
) -> rusqlite::Result<u64> {
    let Some(id) = id else {
        return Ok(change.get());
    };
    let first: Option<i64> = connection.query_row(FIRST, [id.as_bytes()], |row| row.get(0))?;
    let first = first.and_then(|first| u64::try_from(first).ok());
    Ok(first.map_or(change.get(), |first| first.min(change.get())))
}

/// A row that a read found not to read, with what the read says of its place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Damage {
    pub change: NonZeroU64,
    /// The check that the read gives for the change.
    pub check: u32,
    /// The change after which the read started.
    pub start: u64,
    pub why: NotRead,
}

impl Damage {
    /// What the read gives for the row, which it notes in `rows`.
    pub fn stored(
        self,
        connection: &Connection,
        store: StoreId,
        rows: &DamagedRows,
    ) -> Result<Stored, StoreError> {
        let StandsFor { text, first, .. } = made(connection, rows, self.change, self.why)?;
        let (event, stated, text) = text;
        Ok(Stored {
            position: Position::new(store, self.change, self.check),
            event,
            stated,
            text,
            again: first <= self.start,
        })
    }
}

/// What stands for a row that does not read.
#[derive(Clone, Debug)]
pub(super) struct StandsFor {
    /// The unread event.
    pub text: Text,
    /// The first change at which its id held an event.
    first: u64,
    /// Whether the row says itself that it is unread.
    marked: bool,
    /// Whether it was sought through the indexes.
    sought: bool,
}

/// What stands for the row of a change, which is noted in `rows`.
pub(super) fn made(
    connection: &Connection,
    rows: &DamagedRows,
    change: NonZeroU64,
    why: NotRead,
) -> Result<StandsFor, StoreError> {
    if let Some(sought) = rows.sought(change) {
        return Ok(sought);
    }
    let stands = stands_for(connection, change, why).map_err(StoreError::new)?;
    rows.unread(change, why, &stands);
    Ok(stands)
}

/// The row of a change as the check of a file names it (`backup::check`).
pub(super) fn found(
    connection: &Connection,
    change: NonZeroU64,
    why: NotRead,
) -> rusqlite::Result<DamagedRow> {
    let stated = stands_for(connection, change, why)?.text.1;
    Ok(DamagedRow {
        change,
        why,
        stated,
    })
}

/// The unread event that stands for the row of a change, made of what its columns hold, or of what the
/// indexes say of it where a part of its columns is lost.
fn stands_for(
    connection: &Connection,
    change: NonZeroU64,
    why: NotRead,
) -> rusqlite::Result<StandsFor> {
    let at = i64::try_from(change.get()).unwrap_or(i64::MAX);
    // A row that states the change of a lost one says nothing of it.
    let columns = match why {
        NotRead::Lost => Found::Lost,
        _ => seek::At::new(connection, ROW)?.row(at, Columns::of)?,
    };
    let mut columns = match columns {
        Found::Whole(columns) | Found::Torn(columns) => columns,
        Found::Lost => Columns::default(),
    };
    // Where the text is of another id, one of the two is damaged.
    let sought = !columns.whole() || why == NotRead::OtherId;
    if sought {
        columns.sought(connection, at);
    }
    let first = first_of(connection, columns.id, change)?;
    // A row of which nothing says the id gets one of its place, which is the same at every read of it.
    let id = columns
        .id
        .unwrap_or_else(|| Uuid::from_u64_pair(0, change.get()));
    let mut text = format!(
        "{{\"{FIELD}\":{},\"id\":\"{id}\"",
        json!({ "change": change, "why": why.to_string() })
    );
    for (name, value) in columns.parts() {
        text.push_str(&format!(",\"{name}\":{value}"));
    }
    text.push('}');
    let text = event_of(Some(id), Ok(text), false);
    let text = text.unwrap_or_else(|_| unreachable!("the text is an object with the id"));
    Ok(StandsFor {
        text,
        first,
        marked: columns.marked,
        sought,
    })
}

/// A kind or a source of a column, where it holds one.
fn name_of(value: ValueRef<'_>) -> Option<&str> {
    let ValueRef::Text(bytes) = value else {
        return None;
    };
    let name = str::from_utf8(bytes).ok()?;
    (!name.is_empty() && !name.contains(char::is_control)).then_some(name)
}

/// What a row holds of the envelope of its event.
#[derive(Clone, Debug, Default)]
struct Columns {
    id: Option<Uuid>,
    at: Option<Timestamp>,
    kind: Option<String>,
    version: Option<i64>,
    source: Option<String>,
    node: Option<Uuid>,
    run: Option<Uuid>,
    agent: Option<Uuid>,
    session: Option<Uuid>,
    turn: Option<Uuid>,
    /// Whether the row says that it is unread.
    marked: bool,
    state: State,
}

/// What the text of a row says of the columns, which the row keeps before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum State {
    /// It begins as every text that an append keeps, and so nothing before it is lost.
    Whole,
    /// It begins with zeros, which began in a column before it: each column before that one is whole.
    Zeros,
    /// It begins in the middle of something, or is not there: the head of the row is lost, or a part of
    /// it, and with it where each column stands. Or another program wrote it.
    #[default]
    Unknown,
}

impl Columns {
    /// Those of a row that [`ROW`] selects.
    fn of(row: &Row<'_>) -> rusqlite::Result<Self> {
        let begins = match row.get_ref(11)? {
            ValueRef::Text(text) => text.first().copied(),
            _ => None,
        };
        let state = match begins {
            Some(b'{') => State::Whole,
            Some(0) => State::Zeros,
            _ => State::Unknown,
        };
        // The columns from which on the row holds zeros, the last one first: the last byte of the one in
        // which they began is a zero too.
        let mut from = 10;
        if state != State::Whole {
            for at in (0..10).rev() {
                let (zeros, ends) = match row.get_ref(at)? {
                    ValueRef::Null => (true, false),
                    // The head of the row holds a 1 itself, and it has no byte among the columns.
                    ValueRef::Integer(1) => continue,
                    ValueRef::Integer(number) => (number == 0, number & 0xff == 0),
                    ValueRef::Blob(bytes) | ValueRef::Text(bytes) => (
                        bytes.iter().all(|byte| *byte == 0),
                        bytes.last() == Some(&0),
                    ),
                    ValueRef::Real(_) => (false, false),
                };
                if zeros || ends {
                    from = at;
                }
                if !zeros {
                    break;
                }
            }
        }
        let value = |at| -> rusqlite::Result<ValueRef<'_>> {
            match at < from {
                true => row.get_ref(at),
                false => Ok(ValueRef::Null),
            }
        };
        let id = |at| -> rusqlite::Result<Option<Uuid>> {
            Ok(match value(at)? {
                ValueRef::Blob(bytes) => Uuid::from_slice(bytes).ok(),
                _ => None,
            })
        };
        let name = |at| Ok::<_, rusqlite::Error>(name_of(value(at)?).map(str::to_owned));
        let number = |at| -> rusqlite::Result<Option<i64>> {
            Ok(match value(at)? {
                ValueRef::Integer(number) => Some(number),
                _ => None,
            })
        };
        Ok(Self {
            id: id(0)?,
            at: number(1)?.and_then(|at| Timestamp::from_unix_millis(at).ok()),
            kind: name(2)?,
            version: number(3)?,
            source: name(4)?,
            node: id(5)?,
            run: id(6)?,
            agent: id(7)?,
            session: id(8)?,
            turn: id(9)?,
            marked: row.get_ref(10)? == ValueRef::Integer(1),
            state,
        })
    }

    /// Whether what the row holds is all that it held.
    fn whole(&self) -> bool {
        self.state == State::Whole && self.id.is_some() && self.kind.is_some()
    }

    /// Takes the id, the kind, the run and the session from the indexes, where they name the change. An
    /// index that is damaged itself says nothing. Where the row says another thing of these, nothing says
    /// how much of it is lost, and no other column of it is taken either.
    fn sought(&mut self, connection: &Connection, change: i64) {
        let own = self.clone();
        let id = |sql| {
            let id = connection.query_row(sql, [change], |row| id_of(row, 0));
            id.ok().flatten()
        };
        self.id = id(SOUGHT_ID).or(self.id);
        self.run = id(SOUGHT_RUN).or(self.run);
        self.session = id(SOUGHT_SESSION).or(self.session);
        let kind = connection.query_row(SOUGHT_KIND, [change], |row| {
            Ok(name_of(row.get_ref(0)?).map(str::to_owned))
        });
        self.kind = kind.ok().flatten().or(self.kind.take());
        let same = (self.id, self.run, self.session) == (own.id, own.run, own.session)
            && self.kind == own.kind;
        if !same && self.state != State::Zeros {
            *self = Self {
                id: self.id,
                run: self.run,
                session: self.session,
                kind: self.kind.take(),
                marked: self.marked,
                ..Self::default()
            };
        }
    }

    /// The parts by their names in a text.
    fn parts(&self) -> impl Iterator<Item = (&'static str, serde_json::Value)> {
        let id = |id: Option<Uuid>| id.map(|id| json!(id));
        let name = |name: &Option<String>| name.as_ref().map(|name| json!(name));
        [
            ("at", self.at.map(|at| json!(at))),
            ("node", id(self.node)),
            ("source", name(&self.source)),
            ("run", id(self.run)),
            ("agent", id(self.agent)),
            ("session", id(self.session)),
            ("turn", id(self.turn)),
            ("kind", name(&self.kind)),
            ("version", self.version.map(|version| json!(version))),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
    }
}

#[cfg(test)]
mod bytes;
#[cfg(test)]
mod tests;
