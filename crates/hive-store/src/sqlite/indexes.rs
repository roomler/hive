//! The indexes of the events, held against the log.
//!
//! A read by a kind, a run or a session finds its events by an index of the table, and an append finds by one
//! whether the store holds the id of a text. A lost part of an index hides events from them, and SQLite says
//! nothing of it: the table is whole, and one lost entry can send a search past whole ones as well. What turns
//! something off is read by its kind, and an import that does not find an id writes its event a second time.
//!
//! - **What is compared.** The reader that takes the whole log (`super::ahead`) counts what the texts of its
//!   events state for each index ([`Held`]), and the same is counted over the entries of the index
//!   ([`sums`]): how many there are, and a sum over what each names and at which change, so that an entry with
//!   another name or another change is a difference too. A name is taken as the value that it is, whatever its
//!   type and its bytes. A row that does not read says nothing certain of its entries, so its change is left out
//!   on both sides. An append writes the columns of a row from what its text states, and each build since the first
//!   store reads that the same way. One that read it otherwise would have to write the columns of each row anew.
//! - **When.** The walk over the indexes runs on a thread of its own beside the read of the log ([`Beside`]), so
//!   that a start waits for the longer of the two alone. The two are of one state of the store only where it took
//!   no change since the read began: otherwise nothing is said.
//! - **Whose the difference is.** It may be that of the row and not of the index, where the text of a row changed into
//!   another event. So where an index differs, each row that reads is held against its columns and the check of its change
//!   ([`apart`]), and one that fails counts as damaged itself and says nothing of its entries any more.
//! - **What follows.** An index that differs is noted (`DamagedRows::differ`), with how many events it lacks at
//!   the least, and SQLite's refusal of one of its pages is such a difference. A read by a kind, a run or a session
//!   goes through the table from then on. The writer then makes such an index anew ([`make`]): in one transaction,
//!   which holds what it made against the log once more, and then the whole file ([`problems`]), before it commits, so
//!   that nothing changes where one of them fails. A start does so only where the log lacks no event and no row of it
//!   counts as damaged: an index may be the one place that still names a lost row, or that says what a changed one was.
//!   Where the page of a row came back as it was before the row, and the row of the store with it, the log lacks no
//!   event by its number, so each other sign of a lost event is looked for first ([`lost`]). Whatever counts so holds
//!   the index back, at every start the same, until a person who was shown it says that the index may go
//!   (`SqliteStore::makes_accepted_anew`).
//! - **Why the whole file.** SQLite clears the old index first and frees each page that it names, without asking
//!   whose the page is. Where the number of a page changed in an index, that is a page of the table, of another
//!   index or of nothing, and the new index is written over it: the log would not read any more after that,
//!   though it read whole before. An index that lost such a number stays as it is therefore, and the reads that
//!   are not to miss anything go by the table.
//! - **Where it is not made anew,** the writer looks for each id of the table that the index of the ids does not
//!   give ([`hidden`]), and an append and a read of one id go by that list first. It takes each row as it stands
//!   ([`each_id`]), so one that lost its change hides none behind it. Where an entry names the row
//!   of another id, or a change that no row holds, a read of the id asks the table for its row ([`elsewhere`]). An
//!   append keeps the text out then, with the record of the difference, and changes no row. Where the entry names a row
//!   that reads and is the event of that id, the entry is right, and the other row is an older one that a disk gave
//!   back or that a build before let in: the log holds the event twice, and no index of the ids can be made of it.
//! - **Where SQLite refuses a page** of an index, nobody can say what stood there, so no start makes the index anew.
//!   With a person's word it is tried, and the page decides: SQLite walks over the old pages to free them, which it does
//!   where a part in the middle of a page is lost, and not where the head of it is.
//! - **At the opening** after a stop that was not clean, SQLite's check finds an index with another number of entries
//!   than the table has rows. The store opens where that is all it finds ([`Index::of_problem`]), as it does after a
//!   clean stop. The index counts as damaged from then on, over every start, until a person says that it may be made anew,
//!   since the last writes may be lost with what it lacks ([`lost`]).
//! - **Where one was tried and was not made,** each stays as it is ([`Lacks::stays`](super::damaged::Lacks::stays)). An index
//!   with which an event may be missing waits for the word of the person before and after that. Of any other the read of the
//!   whole log held the row of each event that it lacks against its columns and its check, so nothing waits for it. The
//!   next start tries it again.
//! - **An entry of a change that no row holds** reads as a row that the table lost. Where the read of the whole log
//!   found each row, there is none, so it keeps no index from being made anew, and it no longer counts after that.
//!
//! The index of the events that came again (`events_again`) is held against nothing: it says that an event was
//! given before, and hides none.

use core::fmt;
use core::num::NonZeroU64;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use hive_core::event::{KindName, Stated};
use hive_core::id::{RunId, SessionId};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, ErrorCode, OptionalExtension as _, Row};
use uuid::Uuid;

use super::append::Came;
use super::damaged::{self, FIELD, Log};
use super::read::Of;
use super::{Reads as _, SqliteReader, read, seek, signed};
use crate::contract::{StoreError, StoreId, Stored};

pub(super) mod apart;
mod lost;
mod unlike;

pub use lost::{Accepted, Disagrees};
pub(super) use lost::{Leaves, REMOVED, Told, told};

/// An index of the events by which something is found that nothing else would find.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub enum Index {
    /// That of the kinds.
    Kinds,
    /// That of the ids.
    Ids,
    /// That of the runs.
    Runs,
    /// That of the sessions.
    Sessions,
}

impl Index {
    /// Every one, in the order in which they are walked through.
    pub const ALL: [Self; 4] = [Self::Kinds, Self::Ids, Self::Runs, Self::Sessions];

    /// Its place in [`Index::ALL`].
    fn at(self) -> usize {
        match self {
            Self::Kinds => 0,
            Self::Ids => 1,
            Self::Runs => 2,
            Self::Sessions => 3,
        }
    }

    /// Its name in the schema.
    fn name(self) -> &'static str {
        match self {
            Self::Kinds => "events_of_kind",
            Self::Ids => "sqlite_autoindex_events_1",
            Self::Runs => "events_of_run",
            Self::Sessions => "events_of_session",
        }
    }

    /// The version of the schema that brought it (`super::schema::MIGRATIONS`). A file of an older one has none, so what runs
    /// over a file before its migrations asks by this, and never by what the file holds, which would pass over one that is lost.
    pub(super) fn since(self) -> u32 {
        match self {
            Self::Kinds => 8,
            Self::Ids | Self::Runs | Self::Sessions => 1,
        }
    }

    /// The one of which a problem that SQLite's check names says that it has another number of entries than the table has
    /// rows, or no entry of a row, where the problem is that and nothing else.
    pub(super) fn of_problem(problem: &str) -> Option<Self> {
        Self::of_name(name_in(problem)?)
    }

    /// The one of a name in the schema.
    fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|index| index.name() == name)
    }

    /// The statement that makes it anew.
    fn anew(self) -> &'static str {
        match self {
            Self::Kinds => "REINDEX events_of_kind",
            Self::Ids => "REINDEX sqlite_autoindex_events_1",
            Self::Runs => "REINDEX events_of_run",
            Self::Sessions => "REINDEX events_of_session",
        }
    }

    /// Its entries, each with the change of its event.
    pub(super) fn entries(self) -> &'static str {
        match self {
            Self::Kinds => "SELECT kind, change FROM events INDEXED BY events_of_kind",
            Self::Ids => "SELECT id, change FROM events INDEXED BY sqlite_autoindex_events_1",
            Self::Runs => {
                "SELECT run, change FROM events INDEXED BY events_of_run WHERE run IS NOT NULL"
            }
            Self::Sessions => {
                "SELECT session, change FROM events INDEXED BY events_of_session WHERE session IS NOT NULL"
            }
        }
    }

    /// What the row of a change says itself of that by which it stands in the index.
    fn own(self) -> &'static str {
        match self {
            Self::Kinds => "SELECT kind FROM events NOT INDEXED WHERE change = ?1",
            Self::Ids => "SELECT id FROM events NOT INDEXED WHERE change = ?1",
            Self::Runs => "SELECT run FROM events NOT INDEXED WHERE change = ?1",
            Self::Sessions => "SELECT session FROM events NOT INDEXED WHERE change = ?1",
        }
    }

    /// The entry of an event, where the index has one of it.
    fn entry(self, of: &Stated) -> Option<ValueRef<'_>> {
        match self {
            Self::Kinds => Some(
                (of.kind.as_ref()).map_or(ValueRef::Null, |kind: &KindName| {
                    ValueRef::Text(kind.as_str().as_bytes())
                }),
            ),
            Self::Ids => Some(ValueRef::Blob(of.id.as_bytes())),
            Self::Runs => (of.run.as_ref()).map(|run: &RunId| ValueRef::Blob(run.as_bytes())),
            Self::Sessions => {
                (of.session.as_ref()).map(|session: &SessionId| ValueRef::Blob(session.as_bytes()))
            }
        }
    }
}

impl fmt::Display for Index {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Kinds => "the index of the kinds",
            Self::Ids => "the index of the ids",
            Self::Runs => "the index of the runs",
            Self::Sessions => "the index of the sessions",
        })
    }
}

/// How many entries there are, and a sum by which two sets of them are told apart.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Sum {
    entries: u64,
    sum: u64,
}

impl Sum {
    /// Takes in the entry of a change.
    fn take(&mut self, name: ValueRef<'_>, change: u64) {
        self.adds(mixed(name, change));
    }

    /// Takes in an entry as [`mixed`] gives it.
    fn adds(&mut self, mixed: u64) {
        self.entries += 1;
        self.sum = self.sum.wrapping_add(mixed);
    }

    /// How many entries of these the `index` lacks at the least.
    pub(super) fn lacking(self, index: Option<Self>) -> u64 {
        let entries = index.map_or(self.entries, |index| index.entries);
        self.entries.saturating_sub(entries)
    }

    /// Whether the `index` has more entries than these.
    pub(super) fn fewer_than(self, index: Option<Self>) -> bool {
        index.is_some_and(|index| index.entries > self.entries)
    }
}

/// What the entries of each index come to, in the order of [`Index::ALL`]: `None` for one of which SQLite
/// refuses a page.
pub type Sums = [Option<Sum>; 4];

/// A number of a name and a change, which is another one for each other name and each other change but for
/// chance.
fn mixed(name: ValueRef<'_>, change: u64) -> u64 {
    let (kind, bytes) = match name {
        ValueRef::Null => (0, &[][..]),
        ValueRef::Text(bytes) => (1, bytes),
        ValueRef::Blob(bytes) => (2, bytes),
        // No append writes a number there.
        ValueRef::Integer(_) | ValueRef::Real(_) => (3, &[][..]),
    };
    let mut state = spread(change ^ (kind << 62));
    for part in bytes.chunks(8) {
        let mut word = [0; 8];
        word[..part.len()].copy_from_slice(part);
        state = spread(state ^ u64::from_le_bytes(word));
    }
    spread(state ^ u64::try_from(bytes.len()).unwrap_or(u64::MAX))
}

/// Spreads each bit of a number over all of them (the last step of SplitMix64).
fn spread(state: u64) -> u64 {
    let state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let state = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let state = (state ^ (state >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    state ^ (state >> 31)
}

/// What the events of a read of the whole log come to for each index.
#[derive(Debug, Default)]
pub(super) struct Held {
    sums: [Sum; 4],
    /// The changes of the rows that do not read, and of those that count as damaged all the same ([`apart`]).
    unread: BTreeSet<u64>,
}

impl Held {
    /// Takes in an event of the read.
    pub fn take(&mut self, event: &Stored) {
        let change = event.position.change().get();
        let text = event.text.get().strip_prefix("{\"");
        if text.is_some_and(|text| text.starts_with(FIELD)) {
            self.unread.insert(change);
            return;
        }
        self.adds(change, &event.stated);
    }

    /// Takes in the entries of the event of a change that states this.
    fn adds(&mut self, change: u64, stated: &Stated) {
        for (index, sum) in Index::ALL.into_iter().zip(&mut self.sums) {
            if let Some(name) = index.entry(stated) {
                sum.take(name, change);
            }
        }
    }

    /// Takes in the entries of an event as [`mixed`] gives them, in the order of [`Index::ALL`].
    fn takes_entries(&mut self, entries: [Option<u64>; 4]) {
        for (entry, sum) in entries.into_iter().zip(&mut self.sums) {
            if let Some(entry) = entry {
                sum.adds(entry);
            }
        }
    }

    /// The changes of the rows that do not read, or that are damaged all the same.
    pub fn unread(&self) -> &BTreeSet<u64> {
        &self.unread
    }

    /// What the events come to.
    pub fn sums(&self) -> [Sum; 4] {
        self.sums
    }

    /// Whether each index is that of the log.
    pub fn are(&self, indexes: &Sums) -> bool {
        self.differ(indexes).next().is_none()
    }

    /// The indexes that are not those of the log.
    pub fn differ(&self, indexes: &Sums) -> impl Iterator<Item = Index> {
        (Index::ALL.into_iter().zip(self.sums).zip(*indexes))
            .filter(|((_, log), index)| Some(*log) != *index)
            .map(|((index, _), _)| index)
    }
}

/// What a walk through the indexes found.
#[derive(Clone, Copy, Debug)]
pub(super) struct Walked {
    /// The last change of the store that it walked through.
    pub last: u64,
    pub sums: Sums,
}

/// [`sums`] with the last change of the store, where both are of one transaction of the caller.
pub(super) fn walked(
    connection: &Connection,
    without: &BTreeSet<u64>,
    stop: &AtomicBool,
) -> Result<Option<Walked>, StoreError> {
    let (last, _) = read::last(connection)?;
    let sums = sums(connection, without, stop)?;
    Ok(sums.map(|sums| Walked { last, sums }))
}

/// What the entries of each index come to, without those of some changes. It gives `None` once `stop` says so.
pub(super) fn sums(
    connection: &Connection,
    without: &BTreeSet<u64>,
    stop: &AtomicBool,
) -> Result<Option<Sums>, StoreError> {
    let mut sums = Sums::default();
    for (index, sum) in Index::ALL.into_iter().zip(&mut sums) {
        *sum = match sum_of(connection, index, without, stop) {
            Ok(Some(sum)) => Some(sum),
            Ok(None) => return Ok(None),
            Err(error) if seek::refused(&error) => None,
            Err(error) => return Err(StoreError::new(error)),
        };
    }
    Ok(Some(sums))
}

fn sum_of(
    connection: &Connection,
    index: Index,
    without: &BTreeSet<u64>,
    stop: &AtomicBool,
) -> rusqlite::Result<Option<Sum>> {
    let mut sum = Sum::default();
    let mut entries = connection.prepare(index.entries())?;
    let mut entries = entries.query([])?;
    while let Some(entry) = entries.next()? {
        if sum.entries % 1_024 == 0 && stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        // A change that no store makes is the entry of no event.
        let change = u64::try_from(entry.get::<_, i64>(1)?).unwrap_or(0);
        if !without.contains(&change) {
            sum.take(entry.get_ref(0)?, change);
        }
    }
    Ok(Some(sum))
}

/// A walk over the indexes on a thread of its own, which ends with it, and once nobody waits for it.
#[derive(Debug)]
pub(super) struct Beside {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<Walked>>>,
}

impl Beside {
    /// Begins one with a reader of its own, where the system gives a thread.
    pub fn begin(
        reader: SqliteReader,
        thread: impl FnOnce() -> io::Result<thread::Builder>,
    ) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let walk = move || {
            let none = BTreeSet::new();
            let walked = reader.reading(|connection| walked(connection, &none, &stopped));
            // What failed here is read again by who waits for it, and fails there.
            walked.ok().flatten()
        };
        let thread = thread().and_then(|thread| thread.spawn(walk)).ok()?;
        Some(Self {
            stop,
            thread: Some(thread),
        })
    }

    /// Whether one that is dropped tells its thread to end: a thread that waits for that says whether it was told.
    #[cfg(test)]
    pub fn tells_its_thread_to_end() -> bool {
        let (stop, told) = (Arc::new(AtomicBool::new(false)), Arc::default());
        let (stopped, is_told) = (Arc::clone(&stop), Arc::<AtomicBool>::clone(&told));
        let thread = thread::spawn(move || {
            // It ends in any case, so that a test fails and does not hang.
            for _ in 0..1_000_000 {
                if stopped.load(Ordering::Relaxed) {
                    is_told.store(true, Ordering::Relaxed);
                    break;
                }
                thread::yield_now();
            }
            None
        });
        drop(Self {
            stop,
            thread: Some(thread),
        });
        told.load(Ordering::Relaxed)
    }

    /// Whether it is done.
    #[cfg(test)]
    pub fn is_over(&self) -> bool {
        (self.thread.as_ref()).is_none_or(JoinHandle::is_finished)
    }

    /// What it found, once it is done.
    pub fn ended(mut self) -> Option<Walked> {
        self.thread
            .take()
            .and_then(|thread| thread.join().ok())
            .flatten()
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // It holds a connection to the file until it ends.
            let _ = thread.join();
        }
    }
}

/// The name of the index of which a problem that SQLite's check names says that it has another number of entries than its
/// table has rows, or no entry of a row, where the problem is that and nothing else.
fn name_in(problem: &str) -> Option<&str> {
    let of_a_row = || {
        let (row, name) = problem
            .strip_prefix("row ")?
            .split_once(" missing from index ")?;
        row.parse::<i64>().is_ok().then_some(name)
    };
    (problem.strip_prefix("wrong # of entries in index ")).or_else(of_a_row)
}

/// The error of a step of the making of `what`.
fn not_made(what: &str, error: rusqlite::Error) -> StoreError {
    if seek::refused(&error) {
        return StoreError::new(format!(
            "SQLite refuses a page that it needs to make {what} anew, so no start can: {error}. A backup from before is whole"
        ));
    }
    match error.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => StoreError::new(format!(
            "{what} cannot be made anew, since its table holds a key twice: {error}"
        )),
        _ => StoreError::new(error),
    }
}

/// Makes indexes anew inside the transaction of the caller, whose rows are those of the `log`, and
/// holds them against it, and then the whole file, before which it calls `holding`. The lost events that they name leave the
/// log for good with their entries ([`lost::leave`]). Where it fails, the caller takes all of it back.
///
/// An index may lack the entry of a row that does not read, of which the read of the log says nothing, and still be that of
/// the log. SQLite counts that entry, so its check names the index. It is made anew with the others then, and so is an index
/// of another table that the check names, as that of the texts that an event came with again: a last write of which a part is
/// lost hurts them together. The whole file is held to the same once more after that. What was made of the four comes back.
pub(super) fn make(
    connection: &Connection,
    indexes: &BTreeSet<Index>,
    log: &Log,
    holding: impl FnOnce(),
) -> Result<BTreeSet<Index>, StoreError> {
    let the_log = |error| not_made("the indexes", error);
    lost::leave(connection, &log.lost, log.counted).map_err(the_log)?;
    let never = AtomicBool::new(false);
    let makes = |index: Index| {
        let failed = |error| not_made(&index.to_string(), error);
        (connection.execute_batch(index.anew())).map_err(failed)?;
        let mut of = Index::ALL.into_iter().zip(log.held);
        let held = of.find_map(|(of, held)| (of == index).then_some(held));
        let made = sum_of(connection, index, &log.unread, &never);
        if made.map_err(failed)? != held {
            return Err(StoreError::new(format!(
                "{index} is not that of the log either once it is made anew: the text of a row and its columns say two things, or the table gives a row at another change than the log, and `hive db check` names the row"
            )));
        }
        Ok(())
    };
    indexes.iter().try_for_each(|index| makes(*index))?;
    holding();
    let mut made = indexes.clone();
    let mut others = BTreeSet::new();
    let whole = |problem: &str| {
        StoreError::new(format!(
            "the file of the store would not be whole with it, so nothing of it is written: {problem}"
        ))
    };
    loop {
        let problems = problems(connection)?;
        if problems.is_empty() {
            return Ok(made);
        }
        let mut names = BTreeMap::new();
        for problem in &problems {
            names.insert(name_in(problem).ok_or_else(|| whole(problem))?, problem);
        }
        // Each index is made once, so this ends.
        for (name, problem) in names {
            match Index::of_name(name) {
                Some(index) if made.insert(index) => makes(index)?,
                None if others.insert(name.to_owned()) => {
                    let failed = |error| not_made(&format!("the index {name}"), error);
                    let named = "SELECT 1 FROM sqlite_schema WHERE type = 'index' AND name = ?1";
                    let is_there = connection.query_row(named, [name], |_| Ok(())).optional();
                    is_there.map_err(failed)?.ok_or_else(|| whole(problem))?;
                    let anew = format!("REINDEX \"{}\"", name.replace('"', "\"\""));
                    connection.execute_batch(&anew).map_err(failed)?;
                }
                _ => return Err(whole(problem)),
            }
        }
    }
}

/// Holds the file as the transaction would leave it to what SQLite asks of it (the module doc, Why the whole
/// file): each page belongs to one tree or to the free ones, and none to two. It reads the whole file, and gives the first
/// things that it finds wrong, so that each index that it names is made anew before the file is read once more. Where it meets
/// a page that does not read, what it found until then is enough.
fn problems(connection: &Connection) -> Result<Vec<String>, StoreError> {
    let failed = |error| not_made("the indexes", error);
    let mut check = (connection.prepare("PRAGMA quick_check(100)")).map_err(failed)?;
    let said = check.query_map([], |row| row.get::<_, String>(0));
    let mut found = Vec::new();
    for said in said.map_err(failed)? {
        match said {
            Ok(said) if said == "ok" => {}
            Ok(said) => found.push(said),
            Err(_) if !found.is_empty() => break,
            Err(error) => return Err(failed(error)),
        }
    }
    Ok(found)
}

/// The change and the id of each row behind the first `?1` as they stand in the table, with the first change of its id and,
/// where that is another one, its text.
const EACH_ID: &str = "SELECT e.change, e.id, e.first, CASE WHEN e.first = e.change THEN NULL ELSE e.text END FROM events e NOT INDEXED ORDER BY e.change LIMIT -1 OFFSET ?1";

/// Gives the id of each row of the table to `each` with the place of its event, where the row says one, until it says
/// `false`. It asks nothing of the order of the rows: a row that lost its change hides none behind it, and neither does
/// one that SQLite refuses. The walk ends at a page that SQLite refuses, which no read of the whole log passes either.
fn each_id(
    connection: &Connection,
    store: StoreId,
    mut each: impl FnMut(Uuid, Option<Place>) -> rusqlite::Result<bool>,
) -> rusqlite::Result<()> {
    let mut came = Came::new(connection, store);
    let mut take = |row: &Row<'_>| match damaged::id_of(row, 1)? {
        Some(id) => {
            let (first, text) = (damaged::number_of(row, 2)?, damaged::text_of(row, 3)?);
            let place = its_place(&mut came, row.get(0)?, first, text.as_deref().ok())?;
            each(id, place)
        }
        None => Ok(true),
    };
    let mut walk = connection.prepare(EACH_ID)?;
    let mut without_text = connection.prepare(&seek::without_text(EACH_ID))?;
    let mut key = connection.prepare(&seek::without_row(EACH_ID))?;
    let mut passed = 0_i64;
    loop {
        let mut rows = walk.query([passed])?;
        loop {
            match rows.next() {
                Ok(None) => return Ok(()),
                Ok(Some(row)) => {
                    if !take(row)? {
                        return Ok(());
                    }
                }
                Err(error) if seek::refused(&error) => break,
                Err(error) => return Err(error),
            }
            passed += 1;
        }
        // SQLite refuses the text of the next row, or the row, or the page on which it stands.
        match without_text.query_row([passed], &mut take).optional() {
            Ok(Some(false) | None) => return Ok(()),
            Err(error) if !seek::refused(&error) => return Err(error),
            Ok(Some(true)) => {}
            Err(_) => match key.query_row([passed], |_| Ok(())).optional() {
                Ok(Some(())) => {}
                Err(error) if !seek::refused(&error) => return Err(error),
                Ok(None) | Err(_) => return Ok(()),
            },
        }
        passed += 1;
    }
}

/// Of which change the event of a row is.
#[derive(Clone, Copy)]
struct Place {
    change: NonZeroU64,
    /// Whether the row or the check of the change says so. It is the likely one otherwise.
    is_sure: bool,
}

/// The place of the event of a row that states `change`. The row holds its change a second time as the first one of its
/// id, but where another event of the id came before. Where the text is not the one that came for the change, the row lost
/// it, and is that of the first one if its text came for that. Otherwise the text changed as well, or its check is lost:
/// the key is the likely one then, and the first one where the key is that of no change. `text` is nothing where the two
/// are one or it does not read.
fn its_place(
    came: &mut Came<'_>,
    change: i64,
    first: Option<i64>,
    text: Option<&str>,
) -> rusqlite::Result<Option<Place>> {
    let place = |change: i64, is_sure| {
        let change = u64::try_from(change).ok().and_then(NonZeroU64::new);
        change.map(|change| Place { change, is_sure })
    };
    let mut is_of = |change: i64| match text {
        Some(text) => Ok(came.is_it(change, text)? == Some(true)),
        None => Ok::<_, rusqlite::Error>(first == Some(change)),
    };
    if is_of(change)? {
        return Ok(place(change, true));
    }
    let first = match first {
        Some(first) => place(first, text.is_some() && is_of(first)?),
        None => None,
    };
    Ok(first
        .filter(|first| first.is_sure)
        .or(place(change, false))
        .or(first))
}

/// The change of the event of an id, where the index of the ids names the row of another one, or a change that no row
/// holds, which is `named`. It walks through the table for it, and notes what it finds, so that each id is looked for
/// once. Where the row is of the change that the index names, but lost it, the index is right. So a change that is only
/// the likely one counts where the index names a whole event of another id (`is_of_another`), and nowhere else.
///
/// No transaction that writes asks it: SQLite commits none in which it refused a row, and the walk meets every row.
pub(super) fn elsewhere(
    connection: &Connection,
    of: Of<'_>,
    id: Uuid,
    named: i64,
    is_of_another: bool,
) -> Result<Option<NonZeroU64>, StoreError> {
    if of.damaged.is_nowhere(id) {
        return Ok(None);
    }
    let mut found = None;
    let walked = each_id(connection, of.store, |of, place| {
        #[cfg(test)]
        seek::steps::passed();
        if of == id {
            found = place
                .filter(|place| place.is_sure || is_of_another)
                .map(|place| place.change);
        }
        Ok(found.is_none())
    });
    walked.map_err(StoreError::new)?;
    let found = found.filter(|change| signed(change.get()).ok() != Some(named));
    of.damaged.looked_for(id, found);
    Ok(found)
}

/// Whether the row of a change reads and is the event of an id.
fn is_held_at(
    connection: &Connection,
    of: Of<'_>,
    id: Uuid,
    change: Option<u64>,
) -> Result<bool, StoreError> {
    let Some(change) = change.and_then(NonZeroU64::new) else {
        return Ok(false);
    };
    let text = read::text_at(connection, of, signed(change.get())?)?;
    Ok(text.is_some_and(|text| damaged::read_of(Some(id), Ok(text)).is_ok()))
}

/// Whether what SQLite refused in a read of an id is a page of the index of the ids.
pub(super) fn refuses(connection: &Connection, id: Uuid, error: &StoreError) -> bool {
    let named = || {
        let named = connection.query_row(damaged::CHANGE_OF, [id.as_bytes()], |row| {
            row.get::<_, i64>(0)
        });
        named.optional()
    };
    super::refused(error) && named().is_err_and(|error| seek::refused(&error))
}

/// The change of the event of an id that a search in the index of the ids does not find, where the index is not that
/// of the log: a lost part of it hides ids. The first that is asked for has the table looked through for all of them.
pub(super) fn hidden_at(
    connection: &Connection,
    of: Of<'_>,
    id: Uuid,
) -> Result<Option<NonZeroU64>, StoreError> {
    if of.damaged.stands(Index::Ids) {
        return Ok(None);
    }
    if !of.damaged.is_looked_through() {
        of.damaged.hides(hidden(connection, of)?.ids);
    }
    Ok(of.damaged.hidden(id))
}

/// What the table holds of the ids beside the index of them.
#[derive(Debug, Default)]
pub(super) struct Hidden {
    /// The ids that a search in the index does not give, or gives at the change of another row, in their order, each with
    /// its change.
    pub ids: Vec<(Uuid, NonZeroU64)>,
    /// The ids that the log holds at another change than the one that the index names rightly. SQLite makes no index of
    /// the ids where one stands in the table twice.
    pub twice: BTreeSet<Uuid>,
}

/// Looks for each id of the table in the index of the ids.
pub(super) fn hidden(connection: &Connection, of: Of<'_>) -> Result<Hidden, StoreError> {
    let (mut hidden, mut other) = (Vec::new(), Vec::new());
    let mut search = (connection.prepare(damaged::CHANGE_OF)).map_err(StoreError::new)?;
    let walked = each_id(connection, of.store, |id, place| {
        let Some(Place { change, is_sure }) = place else {
            return Ok(true);
        };
        let found = search.query_row([id.as_bytes()], |row| row.get::<_, i64>(0));
        let found = match found.optional() {
            Err(error) if seek::refused(&error) => None,
            found => found?,
        };
        match found.map(|at| u64::try_from(at).ok()) {
            Some(Some(at)) if at == change.get() => {}
            Some(at) => other.push((id, change, at, is_sure)),
            None => hidden.push((id, change)),
        }
        Ok(true)
    });
    walked.map_err(StoreError::new)?;
    let mut twice = BTreeSet::new();
    for (id, change, named, is_sure) in other {
        if is_held_at(connection, of, id, named)? {
            // The index is right, and an older row of the event came back, or a build before let it in twice.
            twice.insert(id);
        } else if is_sure {
            hidden.push((id, change));
        }
    }
    hidden.sort_unstable();
    Ok(Hidden { ids: hidden, twice })
}
