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
//!   its position, as a `ReadEvent::Unread`, with what is stated of its envelope. A reader for which the
//!   two differ tells them apart by the text ([`stands_for_a_row`]). So every reader of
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
//! - **What is left of it has a mark** ([`DamagedRows::lost`]): a digest of the id of the store, of the change
//!   and of every byte that the row holds. By it a row is known again that a person looked at
//!   (`hive_core::event::log`), after a restart as well, and a row that lost more since is another one.
//!
//! A row whose text reads, and of whose change the log lost the check, is read as its event. It is
//! counted all the same ([`NotRead::NoCheck`]), since nothing holds its text against what came.
//!
//! **A row that reads as another event than the one that came** is damaged as well: one letter of its text
//! changed, as in the id of its session, or one of its columns. Every read gives it as the event that its text is,
//! since nothing tells the two apart but the check of its change and its columns, and a read holds no text against
//! these. The read of the whole log does so where an index of the events is not that of the log
//! (`super::indexes::apart`): it finds such a row by its change, and notes it as one whose event is lost
//! ([`NotRead::OtherColumns`], [`NotRead::PlaceChanged`], [`NotRead::OtherText`], [`NotRead::Unproven`]), since what it
//! says is not what was said, or since a read of its run or of its session may miss it. Where the text is the one that
//! came and another column changed ([`NotRead::ColumnChanged`]), the row counts as damaged and its event as known: the
//! text decides what the row is, and no read goes by such a column but that by a kind, which gives the row of a changed
//! one all the same. Where each index is that of the log, `hive db check` alone finds such a text, by the check of its
//! change, and such a column, by the text. An index that lost entries hides their events from the reads that go by it,
//! and from no other: `hive db check` finds that too.
//!
//! **The indexes** of the kinds, the ids, the runs and the sessions are held against the log all the same, by the
//! reader that takes the whole of it, and what they lack counts among the events of which not all is known, since
//! a read by one that came before may have missed an event (`super::indexes`).

use core::fmt;
use core::num::NonZeroU64;
use core::ops::Bound;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::event::log::LossMark;
use hive_core::event::{ReadEvent, Stated};
use hive_core::time::Timestamp;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension as _, Row, Rows, params};
use serde_json::json;
use serde_json::value::RawValue;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::indexes::{Accepted, Disagrees, Held, Index, Leaves, Sum, Sums, Told};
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

/// The changes that events left as they came again, each with the id.
const LEFT: &str = "SELECT change, id FROM moved";

/// Whether the row of a change is that of an id.
const IS_OF: &str = "SELECT 1 FROM events e WHERE e.change = ?1 AND e.id = ?2";

/// The rows after a change, each with its id.
const IDS_AFTER: &str = "SELECT change, id FROM events NOT INDEXED WHERE change > ?1";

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
    /// length. Or the row holds the older text of an event that came again, and the newer one is lost.
    Torn,
    /// Its text reads, and the log holds no check of its change, which the positions of the log are made
    /// of. The row is given as its event, and counts as no lost one.
    NoCheck,
    /// Its text reads, and says another thing of its envelope than the columns, which the append wrote from the text
    /// that came. The row is given as the event that its text is, and that is not the one that came, or a column of
    /// it is damaged.
    OtherColumns,
    /// Its text is the one that came, by the check of its change, and a column by which no read finds it says another
    /// thing of its envelope. Every read gives the event that came, and it counts as no lost one.
    ColumnChanged,
    /// Its text is the one that came, by the check of its change, and the column of its run or of its session says another
    /// one. A read of the run or of the session may miss it, so it counts among the lost ones.
    PlaceChanged,
    /// Its text reads, and is not the one of the check of its change. The row is given as the event that its text is.
    OtherText,
    /// Its text reads, an index lacks its entry, and no check says whether the text is the one that came. The row is
    /// given as the event that its text is.
    Unproven,
}

impl NotRead {
    /// Whether the row is read as an event all the same.
    pub fn reads(self) -> bool {
        matches!(
            self,
            Self::NoCheck
                | Self::OtherColumns
                | Self::ColumnChanged
                | Self::PlaceChanged
                | Self::OtherText
                | Self::Unproven
        )
    }

    /// Whether every read gives the row as the event that came, as far as anything says so. Nothing is lost of it then.
    pub fn is_known(self) -> bool {
        matches!(self, Self::NoCheck | Self::ColumnChanged)
    }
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
            Self::OtherColumns => {
                "its text and its columns say two things, so one of the two changed after it came"
            }
            Self::ColumnChanged => {
                "a column of its row changed after it came, and its text is as it came"
            }
            Self::PlaceChanged => {
                "the run or the session in its row changed after it came, so a read of it may miss the event, and its text is as it came"
            }
            Self::OtherText => {
                "its text does not fit the checks of the log, so it or one beside it changed after it came"
            }
            Self::Unproven => {
                "an index lacks it, and the log lost the check that would say whether its text is as it came"
            }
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
        match why.reads() {
            true => write!(f, "the row of the change {change}, {id}: {why}"),
            false => write!(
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
    /// The store whose rows they are, or none for a log in memory, which has no damaged row.
    store: Option<StoreId>,
    /// The change of each. None leaves again, as no damaged row leaves the log, but for what was none
    /// ([`DamagedRows::made_anew`]).
    changes: BTreeSet<NonZeroU64>,
    /// Those that SQLite refuses or does not find.
    refused: BTreeMap<NonZeroU64, NotRead>,
    /// Those of them that every read gives as their event ([`NotRead::is_known`]).
    known: BTreeSet<NonZeroU64>,
    /// Those that count as lost for as long as an index lacks them ([`NotRead::Unproven`]), each with whether it was one
    /// of [`Met::known`].
    unproven: BTreeMap<NonZeroU64, bool>,
    /// The rows that hold the older text of an event whose newer one is lost ([`older`]), as the opening found them.
    older: Arc<BTreeSet<NonZeroU64>>,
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
    /// Whether the index of what came again was led back, or SQLite refuses a page of it.
    again_by_the_table: bool,
    /// The changes of the events that the log lost and that something names all the same (`super::indexes::lost`), which are
    /// among `changes`.
    lost: BTreeSet<NonZeroU64>,
    /// The indexes that do not agree with the log, where nothing says what is lost.
    disagree: BTreeSet<Disagrees>,
    /// Whether the store was opened after a stop that was not clean.
    is_after_a_crash: bool,
    /// Whether a read of the whole log was held against the indexes since the opening.
    is_compared: bool,
    /// The indexes in which the check of the opening found a fault after such a stop, or a read of the whole log since.
    stopped: BTreeSet<Index>,
    /// The indexes that are not those of the log, each with how many events it lacks at the least, without the rows of
    /// [`Met::changes`].
    indexes: BTreeMap<Index, u64>,
    /// Those of them that no read of the whole log held against each row yet, so that what they lack may be damaged.
    unlooked: BTreeSet<Index>,
    /// What the read of the whole log gave of which that was found.
    log: Option<Log>,
    /// Whether these indexes stay as they are since that read, as their making failed.
    stays: bool,
    /// The changes of the rows that say no kind, or another one, where an index says it.
    kind_by_an_index: BTreeSet<NonZeroU64>,
    /// The ids that the table holds and the index of the ids does not give, or gives at the change of another row, in
    /// their order, each with its change.
    hidden: Vec<(Uuid, NonZeroU64)>,
    /// Whether the table was looked through for all of these.
    looked_through: bool,
    /// The ids that the table was asked for and does not hold.
    nowhere: BTreeSet<Uuid>,
    /// The first [`MOST`] of them.
    rows: BTreeMap<NonZeroU64, DamagedRow>,
    /// What is left of each of these whose event is lost ([`Left`]).
    left: BTreeMap<NonZeroU64, Left>,
    /// What stands for those of these whose columns are lost, which takes a walk through the indexes.
    sought: BTreeMap<NonZeroU64, StandsFor>,
}

/// How many events the log holds of which only a part is known, or nothing, apart by what says so.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Unknown {
    /// The rows that do not read, or that read and are not the ones that came, or not surely.
    pub rows: u64,
    /// The events that a read of the whole log did not find. Nothing says where they stood.
    pub missing: u64,
    /// The indexes that are not those of the log, each with how many events it lacks at the least besides those rows.
    pub lacks: BTreeMap<Index, Lacks>,
}

/// What an index lacks.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Lacks {
    pub events: u64,
    /// Whether the read of the whole log held the row of each of them against its columns and the check of its change, so
    /// that nothing of them is lost (`super::indexes::apart`).
    pub are_whole: bool,
    /// Whether the index stays as it is, since it was to be made anew and that failed. A read finds the events by the table.
    pub stays: bool,
}

impl Unknown {
    /// All of them. One event may be lacking in two of the indexes, so only the most that one of them lacks counts.
    pub fn all(&self) -> u64 {
        let lacks = self.lacks.values().map(|lacks| lacks.events);
        (self.rows.saturating_add(self.missing)).saturating_add(lacks.max().unwrap_or(0))
    }
}

/// What a read of the whole log gave, by which an index is made anew.
#[derive(Clone, Debug)]
pub(super) struct Log {
    /// The last change of the log.
    pub last: u64,
    /// What its events come to for each index, without those of the rows that do not read.
    pub held: [Sum; 4],
    /// The changes of the rows that do not read.
    pub unread: BTreeSet<u64>,
    /// The lost events that something names.
    pub lost: Vec<Leaves>,
    /// How many of them the store still counts among those that it holds.
    pub counted: u64,
}

impl DamagedRows {
    /// None yet, of the store `store`.
    pub(super) fn of(store: StoreId) -> Self {
        Self(Arc::new(Mutex::new(Met {
            store: Some(store),
            ..Met::default()
        })))
    }

    /// How many there are, with the events of the log that no row was found for and those that an index lacks. One
    /// event may be lacking in two of the indexes, so only the most that one of them lacks counts.
    pub fn count(&self) -> u64 {
        let met = self.met();
        number(met.changes.len()).saturating_add(met.beside_the_rows())
    }

    /// How many of [`DamagedRows::count`] an index lacks and nothing else is wrong with: the read of the whole log held
    /// the row of each against its columns and the check of its change (`super::indexes::apart`). So nothing of
    /// them is lost: a read by that index may miss them until the index is made anew. None of them is among
    /// [`DamagedRows::lost`]. What an index lacks that was found to be damaged since that read is not among them.
    pub fn missed(&self) -> u64 {
        let met = self.met();
        let looked = (met.indexes.iter()).filter(|(index, _)| !met.unlooked.contains(index));
        looked.map(|(_, lacks)| *lacks).max().unwrap_or(0)
    }

    /// How many events the log holds of which only a part is known, or nothing, or that a read by an index may have
    /// missed: [`DamagedRows::count`] without the rows that are read as their event.
    pub fn unknown(&self) -> u64 {
        self.unknown_apart().all()
    }

    /// [`DamagedRows::unknown`], apart by what says so.
    pub fn unknown_apart(&self) -> Unknown {
        let met = self.met();
        let lacks = met.indexes.iter().map(|(index, events)| {
            let lacks = Lacks {
                events: *events,
                are_whole: !met.unlooked.contains(index),
                stays: met.stays,
            };
            (*index, lacks)
        });
        Unknown {
            rows: number(met.unknown().count()),
            missing: met.missing,
            lacks: lacks.collect(),
        }
    }

    /// How many of [`DamagedRows::count`] stand there only because an index is not that of the log ([`DamagedRows::indexes`]).
    /// No read misses one of these, and where nobody can say whether an event is lost with it, [`DamagedRows::disagree`]
    /// says so.
    pub fn by_an_index(&self) -> u64 {
        self.met().indexes.values().max().copied().unwrap_or(0)
    }

    /// The store whose rows they are, or none for a log in memory.
    pub(super) fn store(&self) -> Option<StoreId> {
        self.met().store
    }

    /// The rows, in the order of the log: the first [`MOST`] that were met.
    pub fn rows(&self) -> Vec<DamagedRow> {
        self.met().rows.values().cloned().collect()
    }

    /// The rows of [`DamagedRows::rows`] whose event is lost, each with the mark of what is left of it: the
    /// same at every read and after every opening, until the row loses more. No other row of any store has it.
    /// While the store is open the first mark of a row stays, also where it loses more: the next opening finds
    /// that.
    pub fn lost(&self) -> Vec<(DamagedRow, LossMark)> {
        let met = self.met();
        let Some(store) = met.store else {
            return Vec::new();
        };
        let marked = |(change, left): (&NonZeroU64, &Left)| {
            let row = met.rows.get(change)?.clone();
            Some((row, left.mark(store, *change)))
        };
        met.left.iter().filter_map(marked).collect()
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
        let change = match self.hidden(id) {
            Some(change) => Some(change),
            None => {
                let change =
                    connection.query_row(CHANGE_OF, [id.as_bytes()], |row| row.get::<_, i64>(0));
                let change = change.optional().map_err(StoreError::new)?;
                change.and_then(|change| u64::try_from(change).ok().and_then(NonZeroU64::new))
            }
        };
        let met = self.met();
        let why = change.and_then(|change| Some((change, *met.refused.get(&change)?)));
        why.map(|(change, why)| Ok((signed(change.get())?, why)))
            .transpose()
    }

    /// Notes the rows of [`older`]. Each is one that does not read from then on, before a reader meets it: no read gives its
    /// text, and no append takes another one in its place.
    pub(super) fn holds_older(&self, rows: BTreeSet<NonZeroU64>) {
        let mut met = self.met();
        met.refused
            .extend(rows.iter().map(|change| (*change, NotRead::Torn)));
        met.older = Arc::new(rows);
    }

    /// The rows of [`older`].
    pub(super) fn older(&self) -> Arc<BTreeSet<NonZeroU64>> {
        Arc::clone(&self.met().older)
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

    /// Whether what came again is read by the table, as its index does not say it.
    pub(super) fn again_by_the_table(&self) -> bool {
        self.met().again_by_the_table
    }

    /// Has the next read look at each row of an event that came again once more.
    pub(super) fn looks_anew(&self) {
        self.met().looked = (0, 0);
    }

    /// The changes of all of them after a change.
    pub(super) fn after(&self, change: u64) -> Vec<u64> {
        let met = self.met();
        let changes = met.changes.iter().map(|change| change.get());
        changes.filter(|of| *of > change).collect()
    }

    /// Notes that a read of the whole log, from the beginning to its end, gave `given` events where the
    /// store says that it holds `held`.
    pub(super) fn ended(&self, given: u64, held: u64) {
        self.met().missing = held.saturating_sub(given);
    }

    /// How many events a read of the whole log gave fewer than the store says that it holds, without the lost ones that are
    /// named.
    pub(super) fn missing(&self) -> u64 {
        self.met().missing
    }

    /// The indexes of the events that are not those of the log, as a read of the whole log found.
    pub fn indexes(&self) -> Vec<Index> {
        self.met().indexes.keys().copied().collect()
    }

    /// The indexes that do not agree with the log, where nothing says which event is lost, or whether one is, each once
    /// (`super::indexes::lost`). Each keeps every index from being made anew until a person says that it may go
    /// (`SqliteStore::makes_accepted_anew`).
    pub fn disagree(&self) -> Vec<Disagrees> {
        self.met().disagree.iter().copied().collect()
    }

    /// Notes what the entries of each index come to, where the events of the `log` up to the change `last` come to
    /// the other, and what is `told` of lost events. Each index that has more entries than the log has the one of a row
    /// that the table lost, where a read of the whole log missed an event or one is told of, and that one is counted
    /// already.
    pub(super) fn compared(
        &self,
        connection: &Connection,
        last: u64,
        held: &Held,
        indexes: &Sums,
        told: Told,
    ) -> Result<(), StoreError> {
        let Told { named, disagree } = told;
        let mut lost = Vec::with_capacity(named.len());
        for change in &named {
            // Each is noted as a row that the table lost.
            let stated = made(connection, self, *change, NotRead::Lost)?.text.1;
            lost.push(Leaves {
                change: *change,
                id: stated.id,
                run: stated.run.map(|run| Uuid::from_bytes(*run.as_bytes())),
                session: (stated.session).map(|session| Uuid::from_bytes(*session.as_bytes())),
            });
        }
        let log = held.sums();
        let mut met = self.met();
        let counted = met.missing.min(number(named.len()));
        met.missing -= counted;
        met.lost = named;
        met.disagree = disagree;
        met.indexes = (Index::ALL.into_iter().zip(log).zip(indexes))
            .filter(|((_, log), index)| Some(*log) != **index)
            .map(|((name, log), index)| (name, met.hides(log, *index)))
            .collect();
        // What the check of the opening found stays until the index is made anew, whatever this read finds.
        for index in met.stopped.clone() {
            met.indexes.entry(index).or_insert(1);
        }
        met.unlooked.clear();
        met.stays = false;
        met.log = (!met.indexes.is_empty()).then(|| Log {
            last,
            held: log,
            unread: held.unread().clone(),
            lost,
            counted,
        });
        met.is_compared = true;
        Ok(())
    }

    /// Notes that the check of the opening found a fault in an index, after a stop that was not clean.
    pub(super) fn stops(&self, index: Index) {
        self.refuses(index);
        self.met().stopped.insert(index);
    }

    /// Notes that the last writer did not stop cleanly.
    pub(super) fn is_after_a_crash(&self) {
        self.met().is_after_a_crash = true;
    }

    /// Forgets the stop that was not clean, so that a test sees what else leaves the mark of one.
    #[cfg(test)]
    pub(super) fn is_as_after_a_clean_stop(&self) {
        self.met().is_after_a_crash = false;
    }

    /// The indexes of which a part may be lost with the last writes, after a stop that was not clean. The check of the opening
    /// holds the number of their entries against the rows alone, so each that a read of the whole log finds to `differ` is
    /// one as well.
    pub(super) fn stopped(&self, differ: impl IntoIterator<Item = Index>) -> BTreeSet<Index> {
        let mut met = self.met();
        if met.is_after_a_crash {
            met.stopped.extend(differ);
        }
        met.stopped.clone()
    }

    /// Whether a close may mark the store as one that stopped cleanly. After a stop that was not clean it may only once a read
    /// of the whole log was held against the indexes, and where none of those that differ is left. The next opening knows such
    /// an index by that mark alone, and without it a start would make it anew before a person said so.
    pub(super) fn may_be_marked_clean(&self) -> bool {
        let met = self.met();
        !met.is_after_a_crash || (met.is_compared && met.stopped.is_empty())
    }

    /// Notes how many events an index lacks besides those that count as damaged themselves, where the log without
    /// these comes to `log` and the entries of the index to `entries`.
    pub(super) fn lacks(&self, index: Index, log: Sum, entries: Option<Sum>) {
        let mut met = self.met();
        let hides = met.hides(log, entries);
        if let Some(lacks) = met.indexes.get_mut(&index) {
            *lacks = hides;
        }
    }

    /// Notes that an index is not that of the log before a read of the whole log says how much of it is lost: SQLite
    /// refused a page of it, a read by it was led back, or the check of the opening found another number of entries than
    /// of rows.
    pub(super) fn refuses(&self, index: Index) {
        let mut met = self.met();
        if met.indexes.contains_key(&index) {
            return;
        }
        met.indexes.insert(index, 1);
        met.unlooked.insert(index);
    }

    /// Whether an index is that of the log, as far as anybody knows.
    pub(super) fn stands(&self, index: Index) -> bool {
        !self.met().indexes.contains_key(&index)
    }

    /// What the read of the whole log gave, where an index is not that of it, and everything else that
    /// [`DamagedRows::unknown`] counts is `accepted`: a lost event, a damaged row, and an index of which nobody can say
    /// what it lost. Each of them may be known by an index alone, and a start that made that anew would leave the next one
    /// without a word of it. A row that lost its check alone does not count there and holds nothing. What counts with an
    /// index alone holds nothing either, as it goes with the making: the events that the index lacks, and an entry
    /// that a read met and that names a change at which there is no event, unless the read of the whole log says
    /// that it is a lost one.
    pub(super) fn may_be_made_anew(&self, accepted: &Accepted) -> Result<Log, String> {
        let met = self.met();
        let is_open = |change: &NonZeroU64| !accepted.events.contains(change);
        if met.missing > 0 || met.lost.iter().any(is_open) {
            return Err(
                "the log lost an event, and an index may be all that still names it".to_owned(),
            );
        }
        let is_row = |change: &&NonZeroU64| {
            (met.log.as_ref()).is_some_and(|log| log.unread.contains(&change.get()))
                || met.refused.get(change) != Some(&NotRead::Lost)
        };
        let row = met.unknown().filter(is_row).find(|row| is_open(row));
        if let Some(change) = row {
            return Err(format!(
                "the row of the change {change} is damaged, and an index may be all that still says what it was"
            ));
        }
        // This says that no event is known to be missing, so it comes after those that are.
        let is_new = |of: &&Disagrees| !accepted.indexes.contains(of);
        if let Some(of) = met.disagree.iter().find(is_new) {
            return Err(of.to_string());
        }
        let log = met.log.clone();
        log.ok_or_else(|| "no read of the whole log says yet what it is to hold".to_owned())
    }

    /// Notes that the indexes that differ stay as they are, since their making failed.
    pub(super) fn leaves_the_indexes(&self) {
        self.met().stays = true;
    }

    /// Whether the indexes that differ stay as they are ([`Lacks::stays`]).
    pub fn left_the_indexes(&self) -> bool {
        self.met().stays
    }

    /// What the read of the whole log up to the change `last` gave, where that is what it was read to and an index differs.
    pub(super) fn read_to(&self, last: u64) -> bool {
        (self.met().log.as_ref()).is_some_and(|log| log.last == last)
    }

    /// The changes of the rows of which an index alone says the kind, and that stay when it is made anew: from then on nothing
    /// says it. A lost event that something names leaves the log with the making.
    pub fn kinds_that_go(&self) -> BTreeSet<NonZeroU64> {
        let met = self.met();
        met.kind_by_an_index
            .difference(&met.lost)
            .copied()
            .collect()
    }

    /// Notes that these indexes are those of the `log`. What counted as a row that the table lost and is none of the log was
    /// an entry of an index, which is no more. A row that does not read counts as before.
    pub(super) fn made_anew(&self, indexes: &BTreeSet<Index>, log: &Log) {
        let mut met = self.met();
        let refused = core::mem::take(&mut met.refused);
        let (none, refused): (BTreeMap<_, _>, BTreeMap<_, _>) =
            (refused.into_iter()).partition(|(change, why)| {
                *why == NotRead::Lost && !log.unread.contains(&change.get())
            });
        met.refused = refused;
        for change in none.into_keys() {
            if met.changes.remove(&change) {
                // The table holds no row that could say it.
                met.unmarked = met.unmarked.saturating_sub(1);
            }
            met.kindless.remove(&change);
            met.kind_by_an_index.remove(&change);
            met.rows.remove(&change);
            met.left.remove(&change);
            met.sought.remove(&change);
        }
        met.indexes.retain(|index, _| !indexes.contains(index));
        met.unlooked.retain(|index| !indexes.contains(index));
        met.stopped.retain(|index| !indexes.contains(index));
        met.disagree.retain(|of| !indexes.contains(&of.index()));
        met.lost.clear();
        // Each index holds them now, and each reads.
        let unproven = match met.indexes.is_empty() {
            true => core::mem::take(&mut met.unproven),
            false => BTreeMap::new(),
        };
        for (change, was_unchecked) in unproven {
            met.left.remove(&change);
            match was_unchecked {
                true => {
                    met.known.insert(change);
                    if let Some(row) = met.rows.get_mut(&change) {
                        row.why = NotRead::NoCheck;
                    }
                }
                false => {
                    met.changes.remove(&change);
                    met.rows.remove(&change);
                }
            }
        }
        met.hidden.clear();
        met.looked_through = false;
        met.log = None;
        met.stays = false;
        // What came again is looked at once more by the new index.
        met.looked = (0, 0);
    }

    /// Notes the ids that the index of the ids does not give.
    pub(super) fn hides(&self, ids: Vec<(Uuid, NonZeroU64)>) {
        let mut met = self.met();
        met.hidden = ids;
        met.looked_through = true;
    }

    /// Whether the table was looked through for every id that the index of the ids does not give.
    pub(super) fn is_looked_through(&self) -> bool {
        self.met().looked_through
    }

    /// Whether the table was asked for the row of an id, and held none.
    pub(super) fn is_nowhere(&self, id: Uuid) -> bool {
        self.met().nowhere.contains(&id)
    }

    /// Notes at which change the table holds an id for which the index of the ids does not name that change, where it
    /// holds it.
    pub(super) fn looked_for(&self, id: Uuid, found: Option<NonZeroU64>) {
        let Some(change) = found else {
            self.met().nowhere.insert(id);
            return;
        };
        self.refuses(Index::Ids);
        let mut met = self.met();
        if let Err(at) = met.hidden.binary_search_by_key(&id, |(id, _)| *id) {
            met.hidden.insert(at, (id, change));
        }
    }

    /// The change of the row of an id that the index of the ids does not give.
    pub(super) fn hidden(&self, id: Uuid) -> Option<NonZeroU64> {
        let met = self.met();
        let at = met.hidden.binary_search_by_key(&id, |(id, _)| *id).ok()?;
        met.hidden.get(at).map(|(_, change)| *change)
    }

    /// Notes a row that is read as its event, though the log holds no check of its change.
    pub(super) fn unchecked(&self, event: &Stored) {
        self.unchecked_at(event.position.change(), event.stated.clone());
    }

    /// The same of the row of a change whose text states this. The log may hold a number in the place of the check that is
    /// not the one of the change (`super::indexes::apart`).
    pub(super) fn unchecked_at(&self, change: NonZeroU64, stated: Stated) {
        let row = DamagedRow {
            change,
            why: NotRead::NoCheck,
            stated,
        };
        let mut met = self.met();
        if met.note(row) {
            met.known.insert(change);
        }
    }

    /// Notes a row that every read gives as the event that its text is, and that is not the event that came, or not
    /// surely (`super::indexes::apart`). It counts as one whose event is lost. `text` is what the text states of its
    /// envelope, with whether that is the text that came: where it is not, or none is given, the columns say what the
    /// event was.
    pub(super) fn differs(
        &self,
        connection: &Connection,
        change: NonZeroU64,
        why: NotRead,
        text: Option<(Stated, bool)>,
    ) -> rusqlite::Result<()> {
        let stands = stands_for(connection, change, why)?;
        let kind_by_an_index = stands.kind_by_an_index;
        let columns = stands.text.1;
        // Each of the two may be its kind, so a read of some kinds gives it whichever these are.
        let is_of_two_kinds = (text.as_ref()).is_some_and(|(text, _)| text.kind != columns.kind);
        let row = DamagedRow {
            change,
            why,
            stated: match text {
                Some((text, true)) => text,
                _ => columns,
            },
        };
        let mut met = self.met();
        let was_unchecked = met.known.remove(&change);
        if was_unchecked {
            met.changes.remove(&change);
            met.rows.remove(&change);
        }
        if !met.note(row) {
            return Ok(());
        }
        if why == NotRead::Unproven {
            met.unproven.insert(change, was_unchecked);
        }
        if is_of_two_kinds {
            met.kindless.insert(change);
        }
        if kind_by_an_index {
            met.kind_by_an_index.insert(change);
        }
        // Its text says all that an index may name of it, and nobody is asked about it.
        if why.is_known() {
            met.known.insert(change);
            return Ok(());
        }
        if met.rows.contains_key(&change) {
            met.left.insert(change, stands.left);
        }
        Ok(())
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
            if stands.kind_by_an_index {
                met.kind_by_an_index.insert(change);
            }
        }
        if met.rows.contains_key(&change) {
            met.left.entry(change).or_insert(stands.left);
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
    /// The changes of the rows of which the event is not known, or a part of it alone.
    fn unknown(&self) -> impl Iterator<Item = &NonZeroU64> {
        self.changes.difference(&self.known)
    }

    /// How many events count beside those of the rows.
    fn beside_the_rows(&self) -> u64 {
        let lacking = self.indexes.values().max().copied().unwrap_or(0);
        self.missing.saturating_add(lacking)
    }

    /// How many events an index lacks at the least, whose entries come to `entries` where the log comes to `log`.
    fn hides(&self, log: Sum, entries: Option<Sum>) -> u64 {
        // Where no row is left that is to stand in it, it hides none.
        if entries == Some(log) || log == Sum::default() {
            return 0;
        }
        let is_counted = (self.missing > 0 || !self.lost.is_empty()) && log.fewer_than(entries);
        log.lacking(entries).max(u64::from(!is_counted))
    }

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

/// The rows that hold the older text of an event whose newer one is lost. An event that comes again leaves its change, and
/// `moved` says so in the same write. Where a disk lost that write in the table and kept it in `moved`, the row of before
/// stands at the change still, and the one of the newer text is not there: every number of the store agrees, and nothing else
/// says it. Where the table holds the newer row as well, nothing is lost.
///
/// No row of a whole store stands at a change that its event left. So it takes one search for each change of `moved`, in their
/// order, and only where one of them finds a row it passes the rows behind that once. Where SQLite refuses a page, the
/// read that needs it says so.
pub(super) fn older(connection: &Connection) -> rusqlite::Result<BTreeSet<NonZeroU64>> {
    let mut left = Vec::new();
    each_of_an_id(&mut connection.prepare(LEFT)?.query([])?, |change, id| {
        left.push((change, id));
    })?;
    left.sort_unstable();
    let mut is_of = connection.prepare(IS_OF)?;
    let mut still = BTreeMap::<[u8; 16], Vec<i64>>::new();
    for (change, id) in left {
        match is_of.exists(params![change, id]) {
            Ok(true) => still.entry(id).or_default().push(change),
            Err(error) if !seek::refused(&error) => return Err(error),
            Ok(false) | Err(_) => {}
        }
    }
    let first = still.values().filter_map(|changes| changes.first());
    if let Some(first) = first.min().copied() {
        let mut behind = connection.prepare(IDS_AFTER)?;
        each_of_an_id(&mut behind.query([first])?, |change, id| {
            let is_later = |changes: &Vec<i64>| changes.last().is_some_and(|last| *last < change);
            if still.get(&id).is_some_and(is_later) {
                still.remove(&id);
            }
        })?;
    }
    let changes = still.into_values().flatten();
    let changes = changes.filter_map(|change| NonZeroU64::new(u64::try_from(change).ok()?));
    Ok(changes.collect())
}

/// Takes each change that rows hold with its id, up to a page that SQLite refuses.
fn each_of_an_id(
    rows: &mut Rows<'_>,
    mut takes: impl FnMut(i64, [u8; 16]),
) -> rusqlite::Result<()> {
    loop {
        let row = match rows.next() {
            Err(error) if seek::refused(&error) => return Ok(()),
            row => row?,
        };
        let Some(row) = row else {
            return Ok(());
        };
        if let (ValueRef::Integer(change), ValueRef::Blob(id)) = (row.get_ref(0)?, row.get_ref(1)?)
            && let Ok(id) = id.try_into()
        {
            takes(change, id);
        }
    }
}

/// The changes after a change and up to another at which an event came again, in their order. Nothing holds the index of
/// them against the log (`super::indexes`): where SQLite refuses a page of it, or its entries go back, they are
/// those of the table, and so are all from then on.
pub(super) fn came_again(
    connection: &Connection,
    rows: &DamagedRows,
    (from, to): (i64, i64),
) -> rusqlite::Result<Vec<i64>> {
    let changes = |sql: &str| -> rusqlite::Result<Vec<i64>> {
        let mut came = connection.prepare(sql)?;
        came.query_map([from, to], |row| row.get(0))?.collect()
    };
    if !rows.met().again_by_the_table {
        match changes(CAME_AGAIN) {
            Ok(changes) if changes.is_sorted_by(|a, b| a < b) => return Ok(changes),
            Err(error) if !seek::refused(&error) => return Err(error),
            Ok(_) | Err(_) => {}
        }
        rows.met().again_by_the_table = true;
    }
    let mut changes = changes(&by_the_table(CAME_AGAIN))?;
    changes.sort_unstable();
    changes.dedup();
    Ok(changes)
}

/// The statement of what came again by the table and not by the index of it.
pub(super) fn by_the_table(sql: &str) -> String {
    sql.replace("i INDEXED BY events_again", "i NOT INDEXED")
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
        let others = others(connection, rows, (from, to)).map_err(StoreError::new)?;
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
    rows: &DamagedRows,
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
    for change in came_again(connection, rows, bounds)? {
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

/// Whether a text is one that stands for a damaged row, of this store or of the one that it came from: what the
/// event said is lost, while an event of a later build says something that this build does not read.
pub fn stands_for_a_row(text: &RawValue) -> bool {
    let named = text.get().strip_prefix("{\"");
    let after = named.and_then(|named| named.strip_prefix(FIELD));
    after.is_some_and(|after| after.starts_with("\":"))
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
    /// Whether one of these says its kind, and the row does not.
    kind_by_an_index: bool,
    /// What is left of it.
    left: Left,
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
    let (mut columns, is_there) = match columns {
        Found::Whole(columns) | Found::Torn(columns) => (columns, true),
        Found::Lost => (Columns::default(), false),
    };
    // Where the text is of another id, one of the two is damaged.
    let sought = !columns.whole() || why == NotRead::OtherId;
    let kind = columns.kind.clone();
    if sought {
        columns.sought(connection, at);
    }
    let kind_by_an_index = columns.kind != kind;
    let left = match is_there {
        true => columns.raw,
        false => columns.named(),
    };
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
        kind_by_an_index,
        left,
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

/// The digest of what is left of a damaged row, of which its mark is made.
///
/// The log keeps the mark for ever in the word of the person (`hive_core::event::log`), so the way in which it is made
/// stays as it is: with another one no accepted row would be known again. It is the SHA-256 of these bytes, one after
/// the other:
///
/// 1. [`Left::MADE`], the 16 bytes of the id of the store, and the change in 8 bytes, the greatest first;
/// 2. the SHA-256 of what is left, which begins with the byte 1 where the table holds a row at the change, and with 0
///    where it holds none.
///
/// Of a row, what is left are these eleven columns, in this order: `id`, `at`, `kind`, `version`, `source`, `node`,
/// `run`, `agent`, `session`, `turn` and `text`. They are those that [`ROW`] selects but for `unread`, which says
/// whether Hive reads the event: an opening by another build writes that anew ([`super::reread`]). Where that statement
/// changes, these stay. Each column is one byte for its
/// type (0 nothing, 1 a whole number, 2 another number, 3 a text, 4 bytes), its length in 8 bytes, the greatest first,
/// and its bytes, where a number is its 8 bytes, the greatest first. A text that SQLite refuses is nothing. So the mark
/// is made of the row alone, and an index that is damaged or made anew changes none.
///
/// Of a row that the table does not hold, what is left are the id, the run, the session and the kind as the indexes name
/// them, in this order and written as the columns are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Left([u8; 32]);

impl Left {
    /// The first bytes of what the mark of a row is made of. They change with the way in which it is made.
    const MADE: &'static [u8] = b"hive-lost-row/\x01";

    /// The mark of the row of `change` in `store`.
    fn mark(self, store: StoreId, change: NonZeroU64) -> LossMark {
        let store = store.as_uuid();
        let change = change.get().to_be_bytes();
        LossMark::of(&[Self::MADE, store.as_bytes(), &change, &self.0].concat())
    }

    /// The digest of a row that [`ROW`] selects.
    fn of(row: &Row<'_>) -> rusqlite::Result<Self> {
        let mut digest = Sha256::new_with_prefix([1]);
        for at in (0..12).filter(|at| *at != 10) {
            Self::takes(&mut digest, row.get_ref(at)?);
        }
        Ok(Self(digest.finalize().into()))
    }

    /// Takes a column into the digest, so that no two rows give the same bytes.
    fn takes(digest: &mut Sha256, column: ValueRef<'_>) {
        let number;
        let (kind, bytes): (u8, &[u8]) = match column {
            ValueRef::Null => (0, &[]),
            ValueRef::Integer(value) => {
                number = value.to_be_bytes();
                (1, &number)
            }
            ValueRef::Real(value) => {
                number = value.to_be_bytes();
                (2, &number)
            }
            ValueRef::Text(bytes) => (3, bytes),
            ValueRef::Blob(bytes) => (4, bytes),
        };
        digest.update([kind]);
        digest.update((bytes.len() as u64).to_be_bytes());
        digest.update(bytes);
    }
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
    /// What the row holds, byte for byte.
    raw: Left,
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
            raw: Left::of(row)?,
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
                raw: self.raw,
                ..Self::default()
            };
        }
    }

    /// What is left of a row that the table does not hold: what the indexes name.
    fn named(&self) -> Left {
        let mut digest = Sha256::new_with_prefix([0]);
        for id in [&self.id, &self.run, &self.session] {
            let id = id.as_ref().map(|id| ValueRef::Blob(id.as_bytes()));
            Left::takes(&mut digest, id.unwrap_or(ValueRef::Null));
        }
        let kind = (self.kind.as_ref()).map(|kind| ValueRef::Text(kind.as_bytes()));
        Left::takes(&mut digest, kind.unwrap_or(ValueRef::Null));
        Left(digest.finalize().into())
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
mod both;
#[cfg(test)]
pub(super) mod bytes;
#[cfg(test)]
mod changed;
#[cfg(test)]
mod marks;
#[cfg(test)]
mod number;
#[cfg(test)]
mod older;
#[cfg(test)]
mod signs;
#[cfg(test)]
pub(super) mod tests;
