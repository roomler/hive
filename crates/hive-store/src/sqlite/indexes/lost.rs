//! What the log lost, where neither the number of its events nor a row of it says so.
//!
//! The commit of an event writes a page of the table, one of `changes`, one of each index, and the row of the store, which
//! says how many events there are. Where a disk lost the page of the table and the one of that row, both are
//! again as they were before the event, and the store holds as many as it says. What is left of the event is its
//! change in `changes` and its entry in an index, and an index that is made anew has no entry of it. So the read of the whole
//! log looks for what is left before that ([`told`]).
//!
//! - **An event that is named.** The table holds no row of a change, and nothing says that the event left it: `moved` holds
//!   each change at which an event stood that came again since, and a roll-up says from which change to which it removed some.
//!   Where that note alone is lost, the row of the event says which change it left first ([`Look::left`]).
//!   `changes` names such a change. Such an event counts as a row that the table lost
//!   (`NotRead::Lost`), and what the indexes still name of it stands in the text for it.
//! - **An event that the store counts and that indexes alone name.** An index alone says of no event that it is lost. Where the
//!   log gives fewer events than the store says it holds, the index is not alone: as many events as are missing are lost, and the
//!   changes that indexes name, with no row and nothing that explains them, are taken for them, no more than are missing. Those that
//!   the most indexes name come first, and then the newest. None of them lies behind the last change of the store, as its
//!   number counts none of those. An event may have left such a change as it came again, and no row holds it any more, nor
//!   did a roll-up take it: its newer row is the lost one then, and the change that it left is all that says so. They count in the place of the missing ones, so that a person is shown each and can let it go. Of an event of which the number alone is left there is nothing to show.
//! - **An index that has more entries than the log,** where no such event explains it, as where one leaf of it is again as
//!   it was before SQLite made two of it, **or an entry that no row says**, as one behind the last change of the store or one
//!   at the change of another event. Whether an event is lost, nobody can say ([`Disagrees::More`]).
//! - **An index that differs from the log in anything** after a stop that was not clean, as the check of the opening or this
//!   read finds it. The last writes may be lost with the entries, and nobody can say it either ([`Disagrees::Stopped`]).
//!   The store stays marked as not closed cleanly until the index is made anew, so that the next opening knows it as well.
//!
//! - **An index of which SQLite refuses a page.** Nobody can say what stood on it ([`Disagrees::Unread`]).
//!
//! While one of these is there, or a row counts as damaged, no start makes an index anew. A person is shown them, and says that it may be done
//! ([`Accepted`]). A lost event that something named leaves the log then: `moved` takes its change ([`leave`]), since `changes`
//! would name it for ever otherwise.
//!
//! So a start makes an index anew without that word only after a clean stop, and only where each of its entries is what a row of
//! the table says, or of an event that a person let go. It lacks entries then and holds nothing that the table does not say, so
//! nothing goes with it. An entry of which a disk changed one bit looks like one of a lost event, and waits for the word.

use core::fmt;
use core::num::NonZeroU64;
use std::collections::{BTreeMap, BTreeSet};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension as _, Statement, params};
use uuid::Uuid;

use super::{Held, Index, Sum, Sums};
use crate::sqlite::seek::{self, Found};

/// Whether `changes` holds other changes than those of the events, of those that came again since, and of those that a
/// roll-up removed.
const HOLDS_MORE: &str = "SELECT (SELECT count(*) FROM changes) <> (SELECT held FROM store) + (SELECT count(*) FROM moved) + (SELECT count(*) FROM removed)";

/// The changes of `changes` at which a search finds no row.
const WITHOUT_A_ROW: &str = "SELECT c.change FROM changes c WHERE NOT EXISTS (SELECT 1 FROM events e NOT INDEXED WHERE e.change = c.change)";

/// The change of a row by its change.
const ROW_AT: &str = "SELECT e.change FROM events e WHERE e.change = ?1";

/// Whether a roll-up removed what stood at a change, as far as the spans of the roll-ups say it.
pub(in crate::sqlite) const REMOVED: &str = "SELECT coalesce((SELECT at FROM latest WHERE least <= ?1 ORDER BY least DESC LIMIT 1) > ?1, 0)";

/// Whether `changes` names a change.
const IS_A_CHANGE: &str = "SELECT EXISTS (SELECT 1 FROM changes WHERE change = ?1)";

/// An index that does not agree with the log, where nothing says which event is lost, or whether one is.
///
/// How many entries it has more than the log, or fewer where the number is below 0, and the difference of the two sums
/// both stay as they are when an event comes, and are others where the index is hurt further. So by the two an index
/// is known again that a person looked at.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub enum Disagrees {
    /// It has more entries than the log, or one that no row of the table says, and no lost event that is named explains
    /// it, so one may be lost.
    More {
        /// The index.
        index: Index,
        /// How many entries it has more than the log.
        entries: i64,
        /// What the sum of its entries has more than that of the log.
        sum: u64,
    },
    /// It differs from the log after a stop that was not clean. No event is known to be missing, and nobody can rule it
    /// out.
    Stopped {
        /// The index.
        index: Index,
        /// How many entries it has more than the log.
        entries: i64,
        /// What the sum of its entries has more than that of the log.
        sum: u64,
    },
    /// SQLite refuses a page of it, so it does not read to its end, and nobody can say what stood there. How many entries
    /// stand before that page is another number after each append, so this says none. SQLite frees some of such
    /// pages when it makes the index anew, and refuses it for others, as for one of zeros.
    Unread {
        /// The index.
        index: Index,
    },
}

impl Disagrees {
    /// The index.
    pub fn index(self) -> Index {
        match self {
            Self::More { index, .. } | Self::Stopped { index, .. } | Self::Unread { index } => {
                index
            }
        }
    }
}

impl fmt::Display for Disagrees {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let index = self.index();
        match self {
            // It lacks as many others at the least.
            Self::More { entries, .. } if *entries <= 0 => write!(
                f,
                "{index} holds an entry that no event of the log has. No event is known to be missing, and Hive cannot rule it out"
            ),
            Self::More { .. } => write!(
                f,
                "{index} has more entries than the log has events. No event is known to be missing, and Hive cannot rule it out"
            ),
            Self::Stopped { .. } => write!(
                f,
                "{index} does not agree with the log after a stop that was not clean. No event is known to be missing, and Hive cannot rule it out"
            ),
            Self::Unread { .. } => write!(
                f,
                "SQLite refuses a page of {index}, so nobody can say what stood there. No event is known to be missing, and Hive cannot rule it out"
            ),
        }
    }
}

/// What a person who was shown the signs of lost events said may go.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Accepted {
    /// The changes of the rows that count as damaged, and of the lost events that something names
    /// (`DamagedRows::rows`).
    pub events: BTreeSet<NonZeroU64>,
    /// The indexes that do not agree with the log.
    pub indexes: BTreeSet<Disagrees>,
}

/// What is left of what the log lost.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub(in crate::sqlite) struct Told {
    /// The changes of the events that are lost.
    pub named: BTreeSet<NonZeroU64>,
    /// The indexes that do not agree with the log, where nothing says what is lost.
    pub disagree: BTreeSet<Disagrees>,
}

/// Looks for what is left of what the log lost, whose events come to `log` and the entries of
/// the indexes to `sums`. The indexes `stopped` were found to differ after a stop that was not clean. The log gives so many events
/// fewer than the store holds as are `missing`.
pub(in crate::sqlite) fn told(
    connection: &Connection,
    log: &Held,
    sums: &Sums,
    stopped: &BTreeSet<Index>,
    missing: u64,
) -> rusqlite::Result<Told> {
    let mut told = Told::default();
    let mut look = Look::new(connection, log.unread())?;
    // Where an event is missing, `changes` may be all that names it, though as many stand there as the store says.
    if missing > 0 || connection.query_row(HOLDS_MORE, [], |row| row.get(0))? {
        look.at_the_changes()?;
    }
    let differ = log.differ(sums).map(|index| Ok((index, look.at(index)?)));
    let differ: Vec<(Index, Named)> = differ.collect::<rusqlite::Result<_>>()?;
    let names = differ.iter().map(|(_, named)| &named.alone | &named.left);
    let counted = look.counted(names.collect(), missing)?;
    for (index, named) in differ {
        let Some((entries, sum)) = more(index, log, sums) else {
            told.disagree.insert(Disagrees::Unread { index });
            continue;
        };
        let of_the_counted = named.alone.intersection(&counted).count();
        let others = named.others || of_the_counted < named.alone.len();
        let of_the_counted = i64::try_from(of_the_counted).unwrap_or(i64::MAX);
        if entries > named.changes.saturating_add(of_the_counted) || others {
            let index = Disagrees::More {
                index,
                entries,
                sum,
            };
            told.disagree.insert(index);
        }
    }
    let lost = look.lost(&look.found)?.into_iter().chain(counted);
    told.named = lost
        .filter_map(|change| NonZeroU64::new(u64::try_from(change).ok()?))
        .collect();
    for index in stopped.iter().copied() {
        let is_told = told.disagree.iter().any(|of| of.index() == index);
        if let Some((entries, sum)) = more(index, log, sums).filter(|_| !is_told) {
            let index = Disagrees::Stopped {
                index,
                entries,
                sum,
            };
            told.disagree.insert(index);
        }
    }
    Ok(told)
}

/// How many entries an index has more than the log, and what their sum has, where it reads to its end.
fn more(index: Index, log: &Held, sums: &Sums) -> Option<(i64, u64)> {
    let (log, of): (Sum, Sum) = (log.sums()[index.at()], sums[index.at()]?);
    let number = |of: u64| i64::try_from(of).unwrap_or(i64::MAX);
    let entries = number(of.entries) - number(log.entries);
    Some((entries, of.sum.wrapping_sub(log.sum)))
}

/// What the indexes name of a lost event.
#[derive(Clone, Copy, Debug)]
pub(in crate::sqlite) struct Leaves {
    pub change: NonZeroU64,
    /// Its id, or that of its place where nothing names one.
    pub id: Uuid,
    pub run: Option<Uuid>,
    pub session: Option<Uuid>,
}

/// Notes in the transaction of the caller that the lost events left the log, as an event does that comes again: `moved` holds
/// at which change each stood, so that `changes` names none of them any more, and the store no longer says that it holds
/// those that it `counted`. Of one that `changes` does not name `moved` holds nothing, as each of its changes has one there
/// ([`HOLDS_MORE`]): the indexes alone named it, and they are made anew. One that it holds already stays as it is.
pub(super) fn leave(
    connection: &Connection,
    lost: &[Leaves],
    counted: u64,
) -> rusqlite::Result<()> {
    let mut moved = connection.prepare(LEAVES)?;
    for of in lost {
        let run = of.run.as_ref().map(Uuid::as_bytes);
        let session = of.session.as_ref().map(Uuid::as_bytes);
        let change = i64::try_from(of.change.get()).unwrap_or(i64::MAX);
        moved.execute(params![of.id.as_bytes(), change, run, session])?;
    }
    if counted > 0 {
        let counted = i64::try_from(counted).unwrap_or(i64::MAX);
        connection.execute(HOLDS_FEWER, [counted])?;
    }
    Ok(())
}

/// The place that an id left, where `changes` names it and `moved` does not.
const LEAVES: &str = "INSERT OR IGNORE INTO moved (id, change, run, session) SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM changes WHERE change = ?2) AND NOT EXISTS (SELECT 1 FROM moved WHERE change = ?2)";

/// The changes that events left, each with the id. A row of which a disk took the head holds none, and says nothing.
const LEFT: &str = "SELECT change, id FROM moved WHERE typeof(change) = 'integer'";

/// The rows of the events, each with the change that it says its event left first, and with its id. They are asked of the table,
/// as a page of an index from before the last write may name an id that the table lost, and none that came again.
const ROWS: &str = "SELECT change, first, id FROM events NOT INDEXED";

/// Whether no roll-up removed an id.
const NOT_REMOVED: &str = "SELECT coalesce(?1 NOT IN (SELECT id FROM removed), 0)";

/// The last change of the store.
const LAST: &str = "SELECT last FROM store WHERE one = 1";

/// The store holds fewer events than it said.
const HOLDS_FEWER: &str = "UPDATE store SET held = held - ?1 WHERE one = 1";

/// What the entries of an index name that are not what the rows of their changes say.
struct Named {
    /// How many changes of lost events they name, with those of the events that left the log by a person's word.
    changes: i64,
    /// The changes up to the last one of the store of which nothing else says anything: no row holds them, no event left them
    /// and `changes` does not name them.
    alone: BTreeSet<i64>,
    /// Those of `changes` that events left of which no row and no roll-up says anything since: a person let them go, or they
    /// came again and the newer row is lost.
    left: BTreeSet<i64>,
    /// Whether one is of none of these.
    others: bool,
}

/// The changes that events left.
struct Left {
    /// Those that say nothing of a loss, as the event came again.
    earlier: BTreeSet<i64>,
    /// Those of the lost events that left the log by a person's word ([`leave`]), or that came again and of which the newer row
    /// is lost. Any other event of `moved` stands in the table since, or a roll-up removed it.
    let_go: BTreeSet<i64>,
}

/// A look for the lost events.
struct Look<'a> {
    connection: &'a Connection,
    /// The changes of the rows that do not read, which count already.
    unread: &'a BTreeSet<u64>,
    /// The changes that events left, once they are asked for.
    left: Option<Left>,
    /// The changes found so far at which a search finds no row.
    found: BTreeSet<i64>,
    removed: Statement<'a>,
}

impl<'a> Look<'a> {
    fn new(connection: &'a Connection, unread: &'a BTreeSet<u64>) -> rusqlite::Result<Self> {
        Ok(Self {
            connection,
            unread,
            left: None,
            found: BTreeSet::new(),
            removed: connection.prepare(REMOVED)?,
        })
    }

    /// Whether something says that the event of a change left it.
    fn is_explained(&mut self, change: i64) -> rusqlite::Result<bool> {
        if self.left()?.earlier.contains(&change) {
            return Ok(true);
        }
        self.removed.query_row([change], |row| row.get(0))
    }

    /// The changes that events left as they came again: those that `moved` holds, and where it holds no note of an event, the one
    /// that its row says. No check holds that number of a row. So it says nothing beside a note of its event, and an event that is
    /// missing counts by the number of the store whatever a row says. A row that does not read says none.
    ///
    /// One walk over the rows answers for all changes. The notes are kept for it, which a store has of the events that came again
    /// or were lost, and nothing is kept or written for each event. Where SQLite refuses a page of the table, the rows
    /// before it say what they say, and nobody knows of which notes no row holds the event.
    fn left(&mut self) -> rusqlite::Result<&Left> {
        let left = match self.left.take() {
            Some(left) => left,
            None => self.asks_who_left()?,
        };
        Ok(self.left.insert(left))
    }

    fn asks_who_left(&self) -> rusqlite::Result<Left> {
        let (mut earlier, mut let_go) = (BTreeSet::new(), BTreeSet::new());
        // The changes that each id left, and whether a row holds it.
        let mut notes = BTreeMap::<Vec<u8>, (Vec<i64>, bool)>::new();
        let mut moved = self.connection.prepare(LEFT)?;
        let mut moved = moved.query([])?;
        while let Some(note) = moved.next()? {
            let change = note.get(0)?;
            earlier.insert(change);
            if let ValueRef::Blob(id) = note.get_ref(1)? {
                notes.entry(id.to_vec()).or_default().0.push(change);
            }
        }
        let mut rows = self.connection.prepare(ROWS)?;
        let mut rows = rows.query([])?;
        loop {
            let row = match rows.next() {
                Err(error) if seek::refused(&error) => return Ok(Left { earlier, let_go }),
                row => row?,
            };
            let Some(row) = row else {
                break;
            };
            #[cfg(test)]
            seek::steps::walked();
            let ValueRef::Blob(id) = row.get_ref(2)? else {
                continue;
            };
            let change = row.get(0)?;
            let has_a_note = notes.get_mut(id).is_some_and(|(changes, has_a_row)| {
                *has_a_row = true;
                changes.iter().any(|left| *left < change)
            });
            if let ValueRef::Integer(first) = row.get_ref(1)?
                && first < change
                && !has_a_note
                && !self.is_unread(change)
            {
                earlier.insert(first);
            }
        }
        let mut not_removed = self.connection.prepare(NOT_REMOVED)?;
        for (id, (changes, _)) in notes.iter().filter(|(_, (_, has_a_row))| !has_a_row) {
            let is_let_go = match not_removed.query_row([id], |row| row.get(0)) {
                Err(error) if seek::refused(&error) => false,
                is_let_go => is_let_go?,
            };
            if is_let_go {
                let_go.extend(changes);
            }
        }
        Ok(Left { earlier, let_go })
    }

    /// Whether a person said that the lost event of a change may go, or its newer row is lost. Where SQLite refuses a page that
    /// says it, nobody knows.
    fn is_let_go(&mut self, change: i64) -> rusqlite::Result<bool> {
        Ok(self.left()?.let_go.contains(&change))
    }

    fn is_unread(&self, change: i64) -> bool {
        u64::try_from(change).is_ok_and(|change| self.unread.contains(&change))
    }

    /// Takes in the changes that `changes` names.
    fn at_the_changes(&mut self) -> rusqlite::Result<()> {
        let mut without = Vec::new();
        let mut changes = self.connection.prepare(WITHOUT_A_ROW)?;
        for change in changes.query_map([], |row| row.get(0))? {
            #[cfg(test)]
            seek::steps::passed();
            without.push(change?);
        }
        for change in without {
            if !self.is_unread(change) && !self.is_explained(change)? {
                self.found.insert(change);
            }
        }
        Ok(())
    }

    /// Takes in the changes that an index names. Where SQLite refuses a page of it, it goes by the entries before that
    /// one. An entry that is not what the row of its change says is of an event that the table does not hold there. Where
    /// `changes` names the change as well, no row holds it and no event left it, the event is lost. An index alone never says
    /// that: a page of it from before a roll-up, or from before an event came again, names events that are not lost. So of any
    /// other entry nobody can say what it is of, unless the store counts an event that is missing ([`Look::counted`]).
    fn at(&mut self, index: Index) -> rusqlite::Result<Named> {
        let connection = self.connection;
        let mut own = connection.prepare(index.own())?;
        let mut entries = Vec::new();
        each(connection, index.entries(), |name, change| {
            if self.is_unread(change) {
                return Ok(());
            }
            let is_own = own.query_row([change], |row| Ok(row.get_ref(0)? == name));
            let is_own = is_own.optional()?;
            if is_own != Some(true) {
                entries.push((change, is_own.is_some()));
            }
            Ok(())
        })?;
        let mut is_a_change = connection.prepare(IS_A_CHANGE)?;
        let last: i64 = connection.query_row(LAST, [], |row| row.get(0))?;
        let mut named = BTreeSet::new();
        let mut alone = BTreeSet::new();
        let (mut left, mut others) = (BTreeSet::new(), false);
        for (change, has_a_row) in entries {
            if has_a_row {
                others = true;
            } else if self.is_let_go(change)? {
                left.insert(change);
            } else if self.is_explained(change)? {
                others = true;
            } else if is_a_change.query_row([change], |row| row.get(0))? {
                named.insert(change);
            } else if (1..=last).contains(&change) {
                alone.insert(change);
            } else {
                others = true;
            }
        }
        let changes = i64::try_from(named.len() + left.len()).unwrap_or(i64::MAX);
        self.found.extend(named);
        Ok(Named {
            changes,
            alone,
            left,
            others,
        })
    }

    /// The changes of the events that the store counts, of those that each index `names`: as many as are `missing` beside those
    /// found, first those that the most indexes name, and then the newest.
    fn counted(&self, names: Vec<BTreeSet<i64>>, missing: u64) -> rusqlite::Result<BTreeSet<i64>> {
        let missing = usize::try_from(missing).unwrap_or(usize::MAX);
        let missing = missing.saturating_sub(self.lost(&self.found)?.len());
        if missing == 0 {
            return Ok(BTreeSet::new());
        }
        let mut times = BTreeMap::<i64, usize>::new();
        for change in names.into_iter().flatten() {
            *times.entry(change).or_default() += 1;
        }
        let lost = self.lost(&times.keys().copied().collect())?;
        let mut lost: Vec<(usize, i64)> = (lost.into_iter())
            .map(|change| (times[&change], change))
            .collect();
        lost.sort_unstable_by(|a, b| b.cmp(a));
        lost.truncate(missing);
        Ok(lost.into_iter().map(|(_, change)| change).collect())
    }

    /// Those of some changes at which the table holds no row, also where a search by its change misses it.
    fn lost(&self, changes: &BTreeSet<i64>) -> rusqlite::Result<Vec<i64>> {
        let changes: Vec<i64> = changes.iter().copied().collect();
        let mut at = seek::At::new(self.connection, ROW_AT)?;
        let rows = at.rows(&changes, |_| Ok(()))?;
        let lost = changes.into_iter().zip(rows);
        let lost = lost.filter(|(_, row)| matches!(row, Ok(Found::Lost)));
        Ok(lost.map(|(change, _)| change).collect())
    }
}

/// Gives each name with its change that a statement selects, up to one that SQLite refuses.
fn each(
    connection: &Connection,
    sql: &str,
    mut each: impl FnMut(ValueRef<'_>, i64) -> rusqlite::Result<()>,
) -> rusqlite::Result<()> {
    let mut entries = connection.prepare(sql)?;
    let mut entries = entries.query([])?;
    loop {
        match entries.next() {
            Ok(Some(entry)) => each(entry.get_ref(0)?, entry.get(1)?)?,
            Ok(None) => return Ok(()),
            Err(error) if seek::refused(&error) => return Ok(()),
            Err(error) => return Err(error),
        }
    }
}
