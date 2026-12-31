//! What an index lacks, apart from what is damaged in the rows of the log.
//!
//! An index differs from the log where it lost an entry. It differs as well where the row of an event changed after the
//! append: one digit of the session in its text is another one, and the text reads as an event all the same. In the
//! first case nothing of the event is lost, and a new index gives it again. In the second the event is another one than
//! the one that came, and no index can be made that is that of its text and of its columns.
//!
//! So where an index differs, the read of the whole log looks at each row that reads once more ([`compared`]), and holds
//! it against what the append kept beside its text:
//!
//! - **the columns** of the row, each of which the append wrote from the text. Every build since the first store reads
//!   a text for them the same way. One that reads it otherwise has to write the columns of each row anew;
//! - **the check** of its change, which says whether the text is the one that came (`append::Came::is_it`).
//!
//! **A check is proven by the ones behind it.** The check of a change is made of the one before it and of the text, so one
//! that is lost or is another number says of two texts that they are not the ones that came, though both are. So the look
//! makes the checks from the texts on from there. Where a later one that the log holds fits what the texts make, each text
//! up to it is the one that came, and the checks between are all that is damaged ([`NotRead::NoCheck`]).
//!
//! A row that fails one of the two is a damaged row (`DamagedRows::differs`): it is found by its change, counts as one whose
//! event is lost, and its change is left out on both sides, as that of a row that does not read. What an index
//! still lacks after that is the entry of a row that is whole.
//!
//! **Where the log lost a check and no later one says it**, as at the last change, nothing says whether the text is the one
//! that came. Where each index has the entry of such a row, nothing was missed and it counts as before. Where one
//! lacks it, nobody can say that nothing is lost, so the row is a damaged one until an index is made that has it.
//!
//! The look reads every text of the log and its check, which is about what the read before it took. A log whose indexes
//! are its own has none.

use core::num::NonZeroU64;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use hive_core::event::{KindName, Source, Stated};
use hive_core::time::Timestamp;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Row};
use serde_json::value::RawValue;

use super::{Held, Index, Sum, mixed, sums, told};
use crate::contract::StoreError;
use crate::sqlite::append::Came;
use crate::sqlite::damaged::{self, NotRead};
use crate::sqlite::read::Of;
use crate::sqlite::seek::{self, Found};

/// Each row of the log with what the append keeps beside its text, from a change on (`seek::after`).
const ROWS: &str = "SELECT e.change, e.id, e.at, e.kind, e.version, e.source, e.node, e.run, e.agent, e.session, e.turn, e.first, e.text FROM events e NOT INDEXED WHERE e.change >= ?1 ORDER BY e.change LIMIT ?2";

/// The row of a change, as [`ROWS`] selects it.
const ROW_AT: &str = "SELECT e.change, e.id, e.at, e.kind, e.version, e.source, e.node, e.run, e.agent, e.session, e.turn, e.first, e.text FROM events e WHERE e.change = ?1";

/// How many rows are asked for by their changes at once.
const PART: usize = 1_000;

/// A row that reads, with what is held against its text.
struct Reads {
    text: Box<RawValue>,
    /// What its text states.
    stated: Stated,
    /// What its columns say beside it.
    columns: Columns,
}

/// What the columns of a row say beside its text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::sqlite) enum Columns {
    /// The same.
    Same,
    /// Another thing in one by which no read finds the row, and the same run and session.
    Other,
    /// Another run or another session.
    OtherPlace,
}

impl Columns {
    /// What is damaged of a row whose text is the one that came, or `None` where nothing is.
    pub(in crate::sqlite) fn why(self) -> Option<NotRead> {
        match self {
            Self::Same => None,
            Self::Other => Some(NotRead::ColumnChanged),
            Self::OtherPlace => Some(NotRead::PlaceChanged),
        }
    }
}

/// A row as the walk found it.
struct Walked {
    change: i64,
    /// Whether it stands at its own change.
    placed: bool,
    /// What it says, where its text reads.
    reads: Option<Reads>,
}

/// A row that reads and is damaged.
struct Fails {
    change: NonZeroU64,
    why: NotRead,
    /// What its text states, and whether that is the text that came.
    text: (Stated, bool),
}

/// The entry that a row has in each index, in the order of [`Index::ALL`], mixed with its change.
type Entries = [Option<u64>; 4];

/// A row of which its check does not say that its text is the one that came, until a later one says it.
struct Waits {
    change: NonZeroU64,
    /// Whether the log holds the checks that say of the text that it is another one.
    fails: bool,
    entries: Entries,
    /// What its columns say beside its text.
    columns: Columns,
    /// What its text states, where the row is to be noted whatever the later ones say.
    stated: Option<Stated>,
}

/// What the look found.
struct Look {
    /// The rows that are whole, and those that no check says it of. The changes of the others are left out.
    log: Held,
    fails: Vec<Fails>,
    /// Those of which no check says whether the text is the one that came.
    unproven: BTreeMap<u64, Entries>,
    /// Those whose text is the one that came, with another number in the place of its check.
    unchecked: Vec<(NonZeroU64, Stated)>,
    /// Those that wait for a later check, one after the other in the log.
    waits: Vec<Waits>,
    /// The check that the texts of these make of the last one.
    made: Option<u32>,
}

/// Holds the `log` up to the change `last` against the indexes, where one of them differs from it, and notes in the
/// damaged rows of the store what each lacks, and which rows are damaged themselves. The caller holds a read over it in
/// which the store took no change since the `log` was read.
pub(in crate::sqlite) fn compared(
    connection: &Connection,
    of: Of<'_>,
    last: u64,
    log: &Held,
) -> Result<(), StoreError> {
    let look = look(connection, of, log).map_err(StoreError::new)?;
    let Look {
        log,
        fails,
        unproven,
        unchecked,
        ..
    } = look;
    for (change, stated) in unchecked {
        of.damaged.unchecked_at(change, stated);
    }
    for Fails { change, why, text } in fails {
        (of.damaged.differs(connection, change, why, Some(text))).map_err(StoreError::new)?;
    }
    let entries = sums(connection, log.unread(), &AtomicBool::new(false))?.unwrap_or_default();
    // The entries of the rows that were found to be damaged are out on both sides, so none of them is a sign of a lost event.
    let stopped = of.damaged.stopped(log.differ(&entries));
    let told = told(connection, &log, &entries, &stopped, of.damaged.missing());
    let told = told.map_err(StoreError::new)?;
    (of.damaged).compared(connection, last, &log, &entries, told)?;
    if unproven.is_empty() {
        return Ok(());
    }
    let mut lacking = BTreeMap::new();
    for (at, index) in Index::ALL.into_iter().enumerate() {
        if entries[at] == Some(log.sums[at]) {
            continue;
        }
        let wants = unproven.iter();
        let wants = wants.filter_map(|(change, entries)| Some((*change, entries[at]?)));
        let (lacks, entries) = match lacks(connection, index, &log, wants.collect()) {
            Err(error) if !seek::refused(&error) => return Err(StoreError::new(error)),
            // SQLite refuses a page of it, so it says of none of them that it has it.
            Err(_) => {
                let wants = unproven.iter();
                let wants = wants.filter_map(|(change, entries)| Some((*change, entries[at]?)));
                (wants.collect(), None)
            }
            Ok((lacks, entries)) => (lacks, Some(entries)),
        };
        let mut whole = log.sums[at];
        for entry in lacks.values() {
            whole.entries = whole.entries.saturating_sub(1);
            whole.sum = whole.sum.wrapping_sub(*entry);
        }
        of.damaged.lacks(index, whole, entries);
        lacking.extend(lacks);
    }
    for change in lacking.into_keys().filter_map(NonZeroU64::new) {
        (of.damaged
            .differs(connection, change, NotRead::Unproven, None))
        .map_err(StoreError::new)?;
    }
    Ok(())
}

/// Which of the entries that an index is to have (`wants`, by their changes) it lacks, and what its others come to,
/// without those of the changes for which it lacks one.
fn lacks(
    connection: &Connection,
    index: Index,
    log: &Held,
    wants: BTreeMap<u64, u64>,
) -> rusqlite::Result<(BTreeMap<u64, u64>, Sum)> {
    let mut lacks = wants.clone();
    let (mut sum, mut others) = (Sum::default(), Vec::new());
    let mut entries = connection.prepare(index.entries())?;
    let mut entries = entries.query([])?;
    while let Some(entry) = entries.next()? {
        let change = u64::try_from(entry.get::<_, i64>(1)?).unwrap_or(0);
        if log.unread.contains(&change) {
            continue;
        }
        let entry = mixed(entry.get_ref(0)?, change);
        match wants.get(&change) {
            Some(wanted) if *wanted != entry => others.push((change, entry)),
            wanted => {
                if wanted.is_some() {
                    lacks.remove(&change);
                }
                sum.adds(entry);
            }
        }
    }
    for (change, entry) in others {
        // The entry of another name at the change of such a row says nothing more than that its own is lost.
        if !lacks.contains_key(&change) {
            sum.adds(entry);
        }
    }
    Ok((lacks, sum))
}

impl Look {
    /// None yet of the rows of a log.
    fn over(log: &Held) -> Self {
        Self {
            log: Held {
                unread: log.unread.clone(),
                ..Held::default()
            },
            fails: Vec::new(),
            unproven: BTreeMap::new(),
            unchecked: Vec::new(),
            waits: Vec::new(),
            made: None,
        }
    }

    /// Takes in what the row of a change says, where its text `reads`. The rows come in the order of their changes.
    fn takes(
        &mut self,
        change: i64,
        reads: Option<Reads>,
        came: &mut Came<'_>,
    ) -> rusqlite::Result<()> {
        let place = u64::try_from(change).ok().and_then(NonZeroU64::new);
        let place = place.filter(|place| !self.log.unread.contains(&place.get()));
        let Some((place, reads)) = place.zip(reads) else {
            self.ends(false);
            return Ok(());
        };
        // Behind a row that no check of the log leads to, no text makes one.
        let follows = |last: &Waits| last.change.checked_add(1) == Some(place);
        if self.made.is_none() || !self.waits.last().is_some_and(follows) {
            self.ends(false);
        }
        let Reads {
            text,
            stated,
            columns,
        } = reads;
        let entries = Index::ALL.map(|index| Some(mixed(index.entry(&stated)?, place.get())));
        let own = came.check(change)?;
        let by_the_log = came.makes(change, None, text.get())?;
        let is_it = (by_the_log.zip(own)).map(|(made, own)| made == own);
        // While others wait, over the check that their texts make as well.
        let made = match self.made {
            Some(before) => came.makes(change, Some(before), text.get())?,
            None => by_the_log,
        };
        let by_the_texts = self.made.is_some() && made == own;
        if is_it == Some(true) || by_the_texts {
            self.ends(by_the_texts);
            match columns.why() {
                None => self.log.takes_entries(entries),
                Some(why) => self.fail(place, why, (stated, true)),
            }
            return Ok(());
        }
        self.waits.push(Waits {
            change: place,
            fails: is_it == Some(false),
            entries,
            columns,
            // A reader noted the one of which the log holds no check.
            stated: (own.is_some() || columns != Columns::Same).then_some(stated),
        });
        self.made = made;
        Ok(())
    }

    /// Ends the wait of the rows for a later check, which `proves` that the text of each is the one that came, or
    /// does not come.
    fn ends(&mut self, proves: bool) {
        self.made = None;
        for row in core::mem::take(&mut self.waits) {
            let Waits {
                change,
                fails,
                entries,
                columns,
                stated,
            } = row;
            match (columns.why(), stated) {
                (Some(why), Some(stated)) => {
                    let why = if proves { why } else { NotRead::OtherColumns };
                    self.fail(change, why, (stated, proves));
                }
                (_, Some(stated)) if fails && !proves => {
                    self.fail(change, NotRead::OtherText, (stated, false));
                }
                (_, stated) => {
                    self.log.takes_entries(entries);
                    if !proves {
                        self.unproven.insert(change.get(), entries);
                    } else if let Some(stated) = stated {
                        self.unchecked.push((change, stated));
                    }
                }
            }
        }
    }

    /// Takes a row for a damaged one, whose entries say nothing any more.
    fn fail(&mut self, change: NonZeroU64, why: NotRead, text: (Stated, bool)) {
        self.log.unread.insert(change.get());
        self.fails.push(Fails { change, why, text });
    }
}

impl Walked {
    /// The row that [`ROWS`] selects.
    fn of(row: &Row<'_>, came: &mut Came<'_>) -> rusqlite::Result<Self> {
        let change = row.get(0)?;
        let (id, first) = (damaged::id_of(row, 1)?, damaged::number_of(row, 11)?);
        let text = damaged::text_of(row, 12)?;
        let placed = came.is_placed(change, id, first, text.as_deref().ok())?;
        let reads = match damaged::stated_of(id, text) {
            Err(_) => None,
            Ok((text, stated)) => Some(Reads {
                columns: columns_of(row, 1, &stated)?,
                text,
                stated,
            }),
        };
        Ok(Self {
            change,
            placed,
            reads,
        })
    }
}

fn name(name: Option<&str>) -> Option<ValueRef<'_>> {
    name.map(|name| ValueRef::Text(name.as_bytes()))
}

/// What the columns of a row say beside what its text states, as `append::write_event` writes them: the id, the time, the
/// kind, the version, the source, the node, the run, the agent, the session and the turn, from the column `from` on.
pub(in crate::sqlite) fn columns_of(
    row: &Row<'_>,
    from: usize,
    text: &Stated,
) -> rusqlite::Result<Columns> {
    const RUN: usize = 6;
    const SESSION: usize = 8;
    let of_the_text = [
        Some(ValueRef::Blob(text.id.as_bytes())),
        (text.at.map(Timestamp::unix_millis)).map(ValueRef::Integer),
        name(text.kind.as_ref().map(KindName::as_str)),
        (text.version).map(|version| ValueRef::Integer(version.get().into())),
        name(text.source.as_ref().map(Source::as_str)),
        (text.node.as_ref()).map(|id| ValueRef::Blob(id.as_bytes())),
        (text.run.as_ref()).map(|id| ValueRef::Blob(id.as_bytes())),
        (text.agent.as_ref()).map(|id| ValueRef::Blob(id.as_bytes())),
        (text.session.as_ref()).map(|id| ValueRef::Blob(id.as_bytes())),
        (text.turn.as_ref()).map(|id| ValueRef::Blob(id.as_bytes())),
    ];
    let mut says = Columns::Same;
    for (at, column) in of_the_text.into_iter().enumerate() {
        if row.get_ref(from + at)? != column.unwrap_or(ValueRef::Null) {
            if matches!(at, RUN | SESSION) {
                return Ok(Columns::OtherPlace);
            }
            says = Columns::Other;
        }
    }
    Ok(says)
}

/// Looks at each row of the `log` that reads: in their order where the table has each at its own change, and else by the
/// changes that the index of the ids names, as every read of the log goes.
fn look(connection: &Connection, of: Of<'_>, log: &Held) -> rusqlite::Result<Look> {
    let mut came = Came::new(connection, of.store);
    let mut look = Look::over(log);
    let in_order = seek::after(connection, ROWS, 0, -1, |row| {
        let walked = Walked::of(row, &mut came)?;
        look.takes(walked.change, walked.reads, &mut came)?;
        Ok(walked.placed)
    });
    match in_order {
        Ok(true) => {
            look.ends(false);
            return Ok(look);
        }
        Err(error) if !seek::refused(&error) => return Err(error),
        Ok(_) | Err(_) => {}
    }
    let mut look = Look::over(log);
    let changes = seek::changes_after(connection, 0, -1)?;
    let mut at = seek::At::new(connection, ROW_AT)?;
    let came = RefCell::new(came);
    for changes in changes.chunks(PART) {
        let walked = |row: &Row<'_>| Walked::of(row, &mut came.borrow_mut());
        let mut found = at.rows(changes, walked)?;
        at.own(changes, &mut found, walked, |row| Ok(row.placed))?;
        for (change, found) in changes.iter().zip(found) {
            match found {
                Ok(Found::Whole(row)) => look.takes(*change, row.reads, &mut came.borrow_mut())?,
                Err(error) if !seek::refused(&error) => return Err(error),
                // It does not read, and so the log holds it as unread.
                Ok(Found::Torn(_) | Found::Lost) | Err(_) => look.ends(false),
            }
        }
    }
    look.ends(false);
    Ok(look)
}
