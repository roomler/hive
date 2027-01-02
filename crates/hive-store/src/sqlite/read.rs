//! A read, as `Reader::read` states it, in SQL.
//!
//! A read is one transaction of reading, so it sees the store as it stood when it began. It judges
//! the position first: another store's, one later than the last change, one whose check is no
//! check that the store gave for its change, or one given before a roll-up whose span holds its
//! change, is stale ([`judge`]). It then reads at most `limit + 1` events of the scope after the
//! position, and for a run or a session at most `limit + 1` notices that an id left the scope
//! ([`LEFT_RUN`], [`LEFT_SESSION`]), merges the two by change ([`merge`]), and gives the first
//! `limit`. An id leaves a scope after a position alone, so a read from the beginning looks for no
//! notice, and any other only up to the event that fills the page: a later notice is not of it. So the
//! pages of a scope walk the ids that came again once between them.
//!
//! `until` is the position of the last entry given where more follow, and the position of the last
//! change of the store where none do. Every query reads an index: the events of a run or of a
//! session by `(run, change)` and `(session, change)`, the candidates of a notice by the partial
//! index of the events whose id held an earlier change, and the earlier changes of an id by the
//! key of `moved`. The check of a change comes by the key of `changes`, in a subquery, so that the
//! events stay the outer loop of every plan.
//!
//! A read of some kinds ([`page_of_kinds`]) finds the changes of its events in the index of
//! the kinds: at most one more than the page holds for each kind, and those of a family by
//! each kind of it that the log holds. It merges them and reads the rows of the page alone, so it
//! touches no event of another kind, however many the log holds. The append wrote the column `kind`
//! from the text. A row without a kind is read by its text, since a later build may read a kind
//! there that the build which wrote the row did not, and the text decides for every row that is
//! given, but for one that does not read, which is of the kind that its column or the index says. A
//! read for a follower of the kinds, after a position, looks beside them for the ids that came again
//! and have a record of a difference, by the partial index of the events whose id held an earlier
//! change, and only up to where the page ends ([`CHANGES_AGAIN`]).
//!
//! A page goes on from the last change of the one before it, so whatever an index says, no page gives a change
//! at or before the one that it starts after, nor one before the entry before it ([`goes_on`]). Where a page of an index
//! stands in the tree twice, its entries go back, and a reader would take the same pages for ever. The index counts
//! as one that is not that of the log then, as it does where SQLite refuses a page of it, and the read takes
//! the changes from the table, as every read by it does from then on ([`of_the_table`]).
//!
//! A row that does not read, as one whose text was damaged, is given at its place as an unread event,
//! made of what the table and its indexes still say of it (`damaged`), so it fails no read. A page of
//! the table that lost keys is read by the changes that the index of the ids names (`seek`,
//! [`CHANGES_ALL`]). Every statement that goes by another index takes the change from it alone, and the
//! row beside it by a join that may find none, since a row that an index names and SQLite does not find
//! is an error of the file in the middle of the statement otherwise, and ends the transaction with it. A
//! change of which the store lost the check has [`NO_CHECK`] in its place.
//!
//! What came again and what left a scope is judged by the id of a row and by the first change of that id. So each row
//! of an event that came again is looked at once, by the first read that needs it or at the end of a read of the whole
//! log, and one that does not say the two rightly is judged by the id that the index of the ids or `moved` gives for it
//! (`damaged`, [`by_another_way`]).
//!
//! # The checks that a read gives
//!
//! A roll-up removes events from the span that runs from the least first change of their ids to
//! the change of its summary, which is the last change of the store when it is made. A reader that
//! took a position inside that span before the roll-up may hold an event that is gone, so a read
//! after that position is `Stale::Pruned`. A reader that took the same change after the roll-up
//! took none of them, and reads on. A position is a change and its check, so the read tells the
//! two apart by the check: for a change inside the span of a roll-up, it gives the check derived
//! from the change's own and the check of the summary of the latest roll-up whose span holds the
//! change ([`spanned`]), and for any other change the change's own. Every position that a read
//! gives is made so: of an event, of a notice, and `until`.
//!
//! A read after a position whose check is the one that a read gives now reads on. One whose check
//! is the change's own, or derived from an earlier roll-up whose span holds the change, was given
//! before the latest such roll-up, and is `Stale::Pruned`. Any other check is no check that the
//! store gave, and is `Stale::Diverged`. So after any number of roll-ups, a read from the
//! beginning in pages of any size reaches the end, and a reader is refused only for a roll-up made
//! after it took its position.
//!
//! The derived check is computed at the read, and a roll-up writes no row of the log again: the
//! latest roll-up whose span holds a change is one row of the table `latest` ([`OVER`]), by its
//! key. A change at or after the summary of the latest roll-up is inside no span ([`REACH`]), so a
//! store that made no roll-up looks nothing up.

use core::cell::{Cell, RefCell};
use core::num::{NonZeroU64, NonZeroUsize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hive_core::event::{KindName, Stated};
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{Connection, OptionalExtension as _, Params, Row, Statement, ToSql, params};
use serde_json::json;
use serde_json::value::RawValue;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::damaged::{self, Damage, DamagedRows, NotRead};
use super::indexes::{self, Index};
use super::seek::{self, At, Found};
use super::{append, id_of, signed};
use crate::contract::{
    Counts, Difference, Earlier, Entry, KindOrFamily, Page, Position, Scope, Stale, StoreError,
    StoreId, Stored,
};

/// The counts of the store: those that its row keeps, and the ids whose events differed, one row
/// of `differences` each.
pub const COUNTS: &str = "SELECT held, unread, replaced, kept_out, refused, contested, (SELECT count(*) FROM differences) FROM store WHERE one = 1";

/// The number of the last change of the store, 0 where it made none, and its check.
pub const LAST: &str = r#"SELECT s.last, (SELECT c."check" FROM changes c WHERE c.change = s.last) FROM store s WHERE s.one = 1"#;

/// The check that the store holds for a change, one row for each change that it made.
pub const CHECK: &str = r#"SELECT "check" FROM changes WHERE change = ?1"#;

/// The change of the summary of the latest roll-up, 0 where the store made none: no span holds a
/// change at or after it.
pub const REACH: &str = "SELECT coalesce(max(at), 0) FROM pruned";

/// The roll-up of the row of `latest` with the greatest start at or before a change: the change
/// of its summary and the summary's check. Its span holds the change where its summary comes after
/// the change, and no span holds the change otherwise.
pub const OVER: &str = r#"SELECT l.at, (SELECT c."check" FROM changes c WHERE c.change = l.at) FROM latest l WHERE l.least <= ?1 ORDER BY l.least DESC LIMIT 1"#;

/// The checks of the summaries of the roll-ups whose spans hold a change.
pub const HOLDING: &str = r#"SELECT (SELECT c."check" FROM changes c WHERE c.change = p.at) FROM pruned p WHERE p.at > ?1 AND p.least <= ?1"#;

/// The number of the events that the store says it holds, where its last change is the one given.
pub const HOLDS: &str = "SELECT held FROM store WHERE one = 1 AND last = ?1";

/// The events of every scope from a change on (`seek::after`).
pub const EVENTS_ALL: &str = r#"SELECT e.change, e.first, e.text, (SELECT c."check" FROM changes c WHERE c.change = e.change), e.id, e.unread FROM events e WHERE e.change >= ?1 ORDER BY e.change LIMIT ?2"#;

/// The changes of the events of every scope after a change, as the index of the ids names them. It
/// walks through the whole index, so a read asks for them only where the table lost keys. A page of the index
/// that stands in it twice names its changes once here: SQLite leaves a `DISTINCT` out over the key of a table, and not over
/// `+e.change`.
pub const CHANGES_ALL: &str = "SELECT DISTINCT +e.change FROM events e INDEXED BY sqlite_autoindex_events_1 WHERE +e.change > ?1 ORDER BY +e.change LIMIT ?2";

/// The events of a run after a change.
pub const EVENTS_RUN: &str = r#"SELECT i.change, e.first, e.text, (SELECT c."check" FROM changes c WHERE c.change = i.change), e.id, e.unread FROM events i LEFT JOIN events e ON e.change = i.change WHERE i.run = ?2 AND i.change > ?1 ORDER BY i.change LIMIT ?3"#;

/// The events of a session after a change.
pub const EVENTS_SESSION: &str = r#"SELECT i.change, e.first, e.text, (SELECT c."check" FROM changes c WHERE c.change = i.change), e.id, e.unread FROM events i LEFT JOIN events e ON e.change = i.change WHERE i.session = ?2 AND i.change > ?1 ORDER BY i.change LIMIT ?3"#;

/// The changes of the events of a run after a change.
pub const CHANGES_RUN: &str =
    "SELECT e.change FROM events e WHERE e.run = ?2 AND e.change > ?1 ORDER BY e.change LIMIT ?3";

/// The changes of the events of a session after a change.
pub const CHANGES_SESSION: &str = "SELECT e.change FROM events e WHERE e.session = ?2 AND e.change > ?1 ORDER BY e.change LIMIT ?3";

/// The changes of all events with their runs, as [`KINDS_ALL`] gives the kinds.
pub const RUNS_ALL: &str = "SELECT e.change, e.run FROM events e NOT INDEXED WHERE e.change >= ?1 ORDER BY e.change LIMIT ?2";

/// The changes of all events with their sessions, as [`KINDS_ALL`] gives the kinds.
pub const SESSIONS_ALL: &str = "SELECT e.change, e.session FROM events e NOT INDEXED WHERE e.change >= ?1 ORDER BY e.change LIMIT ?2";

/// The event of a change (`seek::At`).
pub const EVENT_AT: &str = r#"SELECT e.change, e.first, e.text, (SELECT c."check" FROM changes c WHERE c.change = e.change), e.id, e.unread FROM events e WHERE e.change = ?1"#;

/// The changes of the events of a kind after a change.
pub const CHANGES_KIND: &str =
    "SELECT e.change FROM events e WHERE e.kind = ?1 AND e.change > ?2 ORDER BY e.change LIMIT ?3";

/// The changes of the events whose row holds no kind after a change.
pub const CHANGES_NO_KIND: &str = "SELECT e.change FROM events e WHERE e.kind IS NULL AND e.change > ?1 ORDER BY e.change LIMIT ?2";

/// The changes of all events with their kinds, from a change on (`seek::after`), for a log whose index of the kinds is
/// not that of it.
pub const KINDS_ALL: &str = "SELECT e.change, e.kind FROM events e NOT INDEXED WHERE e.change >= ?1 ORDER BY e.change LIMIT ?2";

/// The first kind of the log after a text and before another, by which a read goes through the kinds
/// of a family.
pub const NEXT_KIND: &str = "SELECT min(e.kind) FROM events e WHERE e.kind > ?1 AND e.kind < ?2";

/// The changes after a change and up to another of the ids that held an event at or before the first
/// and have a record of a difference. The term `first < change` is the one of the partial index, as
/// in [`LEFT_RUN`].
pub const CHANGES_AGAIN: &str = "SELECT i.change FROM events i INDEXED BY events_again CROSS JOIN events e WHERE e.change = i.change AND i.first < i.change AND i.change > ?1 AND i.change <= ?2 AND e.first <= ?1 AND EXISTS (SELECT 1 FROM differences d WHERE d.id = e.id) ORDER BY i.change LIMIT ?3";

/// The ids that left a run: an id whose last change comes after the position and states another
/// run, and which held an event of the run at a change at or before the position. They are looked for
/// up to a change, past which the page holds nothing. The term `first < change` is the one of the
/// partial index, written out so that the planner takes it. The rows that do not say their ids
/// are left out ([`came_again`]).
pub const LEFT_RUN: &str = r#"SELECT e.id, i.change, (SELECT c."check" FROM changes c WHERE c.change = i.change) FROM events i INDEXED BY events_again CROSS JOIN events e WHERE e.change = i.change AND i.first < i.change AND i.change > ?1 AND i.change <= ?2 AND e.first <= ?1 AND e.run IS NOT ?4 AND CASE WHEN EXISTS (SELECT 1 FROM moved m WHERE m.id = e.id AND m.change <= ?1 AND m.run = ?4) THEN NOT EXISTS (SELECT 1 FROM events x INDEXED BY events_of_run WHERE x.run = ?4 AND x.change = e.change) END ORDER BY i.change LIMIT ?3"#;

/// The ids that left a session, as [`LEFT_RUN`] says for a run.
pub const LEFT_SESSION: &str = r#"SELECT e.id, i.change, (SELECT c."check" FROM changes c WHERE c.change = i.change) FROM events i INDEXED BY events_again CROSS JOIN events e WHERE e.change = i.change AND i.first < i.change AND i.change > ?1 AND i.change <= ?2 AND e.first <= ?1 AND e.session IS NOT ?4 AND CASE WHEN EXISTS (SELECT 1 FROM moved m WHERE m.id = e.id AND m.change <= ?1 AND m.session = ?4) THEN NOT EXISTS (SELECT 1 FROM events x INDEXED BY events_of_session WHERE x.session = ?4 AND x.change = e.change) END ORDER BY i.change LIMIT ?3"#;

/// The ids of the events of every scope up to a change, with the session that each states. Then comes the change, where the
/// id held no event before and the row holds a session: what follows is asked for the other rows alone, of which a
/// log holds few.
pub const IDS_ALL: &str = "SELECT e.change, e.id, e.session, CASE WHEN e.first = e.change AND e.session IS NOT NULL THEN e.change END, e.change, e.first, CASE WHEN e.first = e.change AND e.session IS NOT NULL THEN NULL ELSE e.text END FROM events e WHERE e.change >= ?1 ORDER BY e.change LIMIT ?2";

/// The ids of the events of a run up to a change, with the session that each states.
pub const IDS_RUN: &str = "SELECT e.id, e.session, CASE WHEN e.first = e.change AND e.session IS NOT NULL THEN e.change END, e.change, e.first, CASE WHEN e.first = e.change AND e.session IS NOT NULL THEN NULL ELSE e.text END FROM events i LEFT JOIN events e ON e.change = i.change WHERE i.run = ?1 AND i.change <= ?2 ORDER BY i.change";

/// The ids of the events of a session up to a change, with the session that each states.
pub const IDS_SESSION: &str = "SELECT e.id, e.session, CASE WHEN e.first = e.change AND e.session IS NOT NULL THEN e.change END, e.change, e.first, CASE WHEN e.first = e.change AND e.session IS NOT NULL THEN NULL ELSE e.text END FROM events i LEFT JOIN events e ON e.change = i.change WHERE i.session = ?1 AND i.change <= ?2 ORDER BY i.change";

/// Whether the index of the sessions names a change for a session.
pub const OF_SESSION: &str = "SELECT EXISTS (SELECT 1 FROM events e INDEXED BY events_of_session WHERE e.session = ?1 AND e.change = ?2)";

/// The earlier changes of an id below a change, with the run and the session that each stated, by
/// the key of `moved`.
pub const EARLIER: &str =
    "SELECT change, run, session FROM moved WHERE id = ?1 AND change < ?2 ORDER BY change";

/// The event that an id holds, as a read gives it.
pub const GET: &str = r#"SELECT i.change, e.first, e.text, (SELECT c."check" FROM changes c WHERE c.change = i.change), e.id, e.unread FROM events i LEFT JOIN events e ON e.change = i.change WHERE i.id = ?1"#;

/// The record of the differences of an id.
pub const DIFFERENCE: &str = "SELECT count, parts, first FROM differences WHERE id = ?1";

/// The held events from a change on, each with its text and whether it is marked unread, which an
/// opening reads again in pages by the key of the events, where the build that read them last
/// read other kinds than this one.
pub const REREAD: &str = "SELECT e.change, e.text, e.unread, e.id, e.first FROM events e WHERE e.change >= ?1 ORDER BY e.change LIMIT ?2";

/// The held event of a change, as [`REREAD`] selects it.
pub const REREAD_AT: &str =
    "SELECT e.change, e.text, e.unread, e.id, e.first FROM events e WHERE e.change = ?1";

/// The counts of the store, in one statement, so that they are of one state of it.
pub fn counts(connection: &Connection) -> Result<Counts, StoreError> {
    connection
        .query_row(COUNTS, [], |row| {
            Ok(Counts {
                held: unsigned(row, 0)?,
                unread: unsigned(row, 1)?,
                replaced: unsigned(row, 2)?,
                kept_out: unsigned(row, 3)?,
                refused: unsigned(row, 4)?,
                contested: unsigned(row, 5)?,
                differing: unsigned(row, 6)?,
            })
        })
        .map_err(StoreError::new)
}

/// A number of a row that is no less than 0: a count or a change.
pub fn unsigned(row: &Row<'_>, at: usize) -> rusqlite::Result<u64> {
    let number: i64 = row.get(at)?;
    u64::try_from(number).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            at,
            rusqlite::types::Type::Integer,
            Box::new(error),
        )
    })
}

/// The number of the last change of the store, 0 where it made none, and its check.
pub fn last(connection: &Connection) -> Result<(u64, Option<u32>), StoreError> {
    let (last, check) = connection
        .query_row(LAST, [], |row| {
            Ok((unsigned(row, 0)?, damaged::check_of(row, 1)?))
        })
        .map_err(StoreError::new)?;
    Ok((last, check.or((last > 0).then_some(NO_CHECK))))
}

/// The check that the store takes for that of a change of which it holds none (`damaged`), so that the
/// change keeps its place in the log and a reader goes on after it.
const NO_CHECK: u32 = 0;

/// The store that a read is of, and where it notes the rows that do not read.
#[derive(Clone, Copy)]
pub struct Of<'a> {
    /// The store.
    pub store: StoreId,
    /// The rows that its readers met.
    pub damaged: &'a DamagedRows,
}

/// One page of a scope after a position, or why the position is stale.
pub fn page(
    connection: &Connection,
    of: Of<'_>,
    scope: &Scope,
    after: Option<&Position>,
    limit: NonZeroUsize,
) -> Result<Result<Page, Stale>, StoreError> {
    let mut begun = match Begun::after(connection, of, after)? {
        Ok(begun) => begun,
        Err(stale) => return Ok(Err(stale)),
    };
    let (start, given) = (begun.start, &mut begun.given);
    let (from, take) = (signed(start)?, taken(limit));
    let part = match scope {
        Scope::All => {
            let rows = rows_after(connection, of, from, take)?;
            let events = events(connection, given, rows, of, start)?;
            return begun.page(events, Vec::new(), limit).map(Ok);
        }
        Scope::Run(run) => Part {
            index: Index::Runs,
            id: run.as_bytes(),
            events: EVENTS_RUN,
            changes: CHANGES_RUN,
            all: RUNS_ALL,
            left: LEFT_RUN,
        },
        Scope::Session(session) => Part {
            index: Index::Sessions,
            id: session.as_bytes(),
            events: EVENTS_SESSION,
            changes: CHANGES_SESSION,
            all: SESSIONS_ALL,
            left: LEFT_SESSION,
        },
    };
    let by_its_index = part.by_its_index(connection, of, from, take)?;
    let by_the_table = by_its_index.is_none();
    let rows = match by_its_index {
        Some(rows) => rows,
        None => {
            let may_be = |id: ValueRef<'_>| part.may_be(id);
            let mut changes = of_the_table(connection, part.all, from, take, may_be)?;
            // Its column may be lost with the text of a row that does not read, and what stands for the row says more.
            for change in of.damaged.after(start) {
                changes.push(signed(change)?);
            }
            first_of(&mut changes, limit.get().saturating_add(1));
            rows_at(connection, of, changes)?
        }
    };
    let mut events = events(connection, given, rows, of, start)?;
    let to = ends(&events, limit)?;
    let left = part.left(by_the_table);
    let mut notices = notices(
        connection,
        of,
        &mut begun,
        scope,
        (&left, part.id),
        (to, take),
    )?;
    if !by_the_table {
        return begun.page(events, notices, limit).map(Ok);
    }
    // Rows of others stand among them. Where more rows follow, the page goes up to the last of these at the most, whether
    // or not it is given: a notice of the same change stands beside a row that is not.
    let more = events.len() > limit.get();
    events.truncate(limit.get());
    let last = events.last().map(|(_, entry)| entry.position());
    events.retain(|(_, entry)| entry.event().is_some_and(|event| part.holds(&event.stated)));
    // Without the index, nothing but the event says of a row that lost its columns that it is still there.
    let held: BTreeSet<u64> = events.iter().map(|(change, _)| *change).collect();
    notices.retain(|(change, _)| !held.contains(change));
    let mut page = begun.page(events, notices, limit)?;
    if more && !page.more {
        (page.until, page.more) = (last, true);
    }
    Ok(Ok(page))
}

/// A run or a session, and how a read finds its events.
struct Part<'a> {
    /// The index that names them.
    index: Index,
    id: &'a [u8; 16],
    /// The events by that index.
    events: &'static str,
    /// Their changes by it alone.
    changes: &'static str,
    /// The changes of all events with what each holds in the column.
    all: &'static str,
    /// The ids that left it.
    left: &'static str,
}

/// The term of [`LEFT_RUN`] by which the index of the runs says that an id did not leave.
const STILL_OF_THE_RUN: &str = "NOT EXISTS (SELECT 1 FROM events x INDEXED BY events_of_run WHERE x.run = ?4 AND x.change = e.change)";

/// The same of [`LEFT_SESSION`].
const STILL_OF_THE_SESSION: &str = "NOT EXISTS (SELECT 1 FROM events x INDEXED BY events_of_session WHERE x.session = ?4 AND x.change = e.change)";

impl Part<'_> {
    /// The first `take` of its rows after a change by its index, or nothing where that index is not the one of the log,
    /// which is noted where this read finds it.
    fn by_its_index(
        &self,
        connection: &Connection,
        of: Of<'_>,
        from: i64,
        take: i64,
    ) -> Result<Option<Vec<EventRow>>, StoreError> {
        if !of.damaged.stands(self.index) {
            return Ok(None);
        }
        let bound = params![from, self.id, take];
        match rows_of(connection, of, self.events, bound) {
            Ok(rows) if goes_on(from, rows.iter().map(|row| row.change)) => return Ok(Some(rows)),
            Err(error) if !self.is_refused(connection, bound, &error) => return Err(error),
            Ok(_) | Err(_) => {}
        }
        of.damaged.refuses(self.index);
        Ok(None)
    }

    /// Whether what SQLite refused is a page of the index and none of the table.
    fn is_refused(&self, connection: &Connection, bound: impl Params, error: &StoreError) -> bool {
        let of_the_index = || {
            let mut statement = connection.prepare(self.changes).map_err(StoreError::new)?;
            numbers(&mut statement, bound)
        };
        super::refused(error) && of_the_index().is_err_and(|error| super::refused(&error))
    }

    /// Whether the row that holds this in its column may be one of its events. A value of another type is none that Hive
    /// wrote, and the text says of what the event is.
    fn may_be(&self, id: ValueRef<'_>) -> bool {
        match id {
            ValueRef::Null => false,
            ValueRef::Blob(id) => id == self.id,
            _ => true,
        }
    }

    /// Whether an event states it.
    fn holds(&self, of: &Stated) -> bool {
        let id = match self.index {
            Index::Runs => of.run.as_ref().map(RunId::as_bytes),
            _ => of.session.as_ref().map(SessionId::as_bytes),
        };
        id == Some(self.id)
    }

    /// The statement of the ids that left it, which asks its index nothing where the read goes by the table.
    fn left(&self, by_the_table: bool) -> String {
        match by_the_table {
            true => (self.left)
                .replace(STILL_OF_THE_RUN, "1")
                .replace(STILL_OF_THE_SESSION, "1"),
            false => self.left.to_owned(),
        }
    }
}

/// Whether changes that an index names come after a change and one after the other (the module doc).
fn goes_on(from: i64, changes: impl IntoIterator<Item = i64>) -> bool {
    let mut before = from;
    (changes.into_iter()).all(|change| core::mem::replace(&mut before, change) < change)
}

/// The change past which a page of at most `limit` entries holds no notice: that of the event that fills
/// it, where more events follow. Otherwise the page may hold any.
fn ends(events: &[(u64, Entry)], limit: NonZeroUsize) -> Result<i64, StoreError> {
    match events.get(limit.get() - 1) {
        Some((last, _)) if events.len() > limit.get() => signed(*last),
        _ => Ok(i64::MAX),
    }
}

/// One page of the events of a kind after a position (`Reader::of_kind`), or why the position is
/// stale: the page that [`page_of_kinds`] gives, without the events of another kind.
pub fn page_of_kind(
    connection: &Connection,
    of: Of<'_>,
    kind: &KindName,
    after: Option<&Position>,
    limit: NonZeroUsize,
) -> Result<Result<Page, Stale>, StoreError> {
    let kinds = [KindOrFamily::Kind(kind.clone())];
    page_of(connection, of, &kinds, false, after, limit)
}

/// One page of what a follower of some kinds takes after a position (`Reader::of_kinds`), or why the
/// position is stale.
pub fn page_of_kinds(
    connection: &Connection,
    of: Of<'_>,
    kinds: &[KindOrFamily],
    after: Option<&Position>,
    limit: NonZeroUsize,
) -> Result<Result<Page, Stale>, StoreError> {
    page_of(connection, of, kinds, true, after, limit)
}

/// One page of the events of some kinds, and where `follows` says so of the ids that came again under
/// another (the module doc). It reads `limit` rows that hold one of the kinds or none, or came again,
/// and one more, which says that more follow, and gives those that their texts make events of the
/// page.
fn page_of(
    connection: &Connection,
    of: Of<'_>,
    kinds: &[KindOrFamily],
    follows: bool,
    after: Option<&Position>,
    limit: NonZeroUsize,
) -> Result<Result<Page, Stale>, StoreError> {
    let mut begun = match Begun::after(connection, of, after)? {
        Ok(begun) => begun,
        Err(stale) => return Ok(Err(stale)),
    };
    let (start, take) = (begun.start, taken(limit));
    let from = signed(start)?;
    let mut by_index = None;
    if of.damaged.stands(Index::Kinds) {
        by_index = match of_the_index(connection, kinds, from, take) {
            // A page of the index is lost since a read of the whole log held it against the log.
            Err(error) if super::refused(&error) => None,
            changes => changes?,
        };
        if by_index.is_none() {
            of.damaged.refuses(Index::Kinds);
        }
    }
    let mut changes = match by_index {
        Some(changes) => changes,
        None => of_the_table(connection, KINDS_ALL, from, take, |kind| {
            let kind = match kind {
                ValueRef::Text(kind) => str::from_utf8(kind).ok(),
                _ => None,
            };
            let kind = kind.and_then(|kind| KindName::try_from(kind.to_owned()).ok());
            kind.is_none_or(|kind| kinds.iter().any(|named| named.admits(&kind)))
        })?,
    };
    // A damaged row of which nothing says the kind may be one of these.
    let kindless = of.damaged.kindless(start);
    for change in &kindless {
        changes.push(signed(*change)?);
    }
    let most = limit.get().saturating_add(1);
    first_of(&mut changes, most);
    // An id came again after a position alone, and beyond the page nobody needs to know of it yet.
    let mut again = Vec::new();
    if follows && start > 0 {
        let to = match changes.last() {
            Some(last) if changes.len() == most => *last,
            _ => i64::MAX,
        };
        let bounds = (from, to, take);
        let change = |row: &Row<'_>| row.get(0);
        again = came_again(connection, of, (CHANGES_AGAIN, None), bounds, change)?;
        for (change, id, _) in by_another_way(connection, of, (from, to))? {
            if difference(connection, id)?.is_some() {
                again.push(change);
            }
        }
        // Where the table lost keys, a walk over it meets rows of before the start.
        again.retain(|change| *change > from);
        again.sort_unstable();
        changes.extend(&again);
        first_of(&mut changes, most);
    }
    let mut events = Vec::with_capacity(changes.len());
    for row in rows_at(connection, of, changes)? {
        let stored = row
            .checked(&mut begun.given, start)?
            .stored(connection, of)?;
        events.push((
            stored.position.change().get(),
            Entry::Event(Box::new(stored)),
        ));
    }
    let mut page = begun.page(events, Vec::new(), limit)?;
    // A row that this read met first is among them now.
    let kindless = of.damaged.kindless(start);
    page.entries.retain(|entry| {
        entry.event().is_some_and(|event| {
            let stated = event.stated.kind.as_ref();
            stated.is_some_and(|kind| kinds.iter().any(|named| named.admits(kind)))
                || (kindless.binary_search(&event.position.change().get())).is_ok()
                || signed(event.position.change().get())
                    .is_ok_and(|change| again.binary_search(&change).is_ok())
        })
    });
    Ok(Ok(page))
}

/// The names of the kinds that a read of some kinds looks for, each once: a kind by its name, and a
/// family by each kind of it that the log holds. Each step is one search, and SQLite gives none that does not stand
/// behind the name that it searched for, so no order of the entries leads this back.
fn held_kinds(
    connection: &Connection,
    kinds: &[KindOrFamily],
) -> Result<BTreeSet<String>, StoreError> {
    let mut held = BTreeSet::new();
    let mut next = connection.prepare(NEXT_KIND).map_err(StoreError::new)?;
    for named in kinds {
        match named {
            KindOrFamily::Kind(kind) => {
                held.insert(kind.as_str().to_owned());
            }
            KindOrFamily::Family(family) => {
                // The slash is the character after the dot, so every kind of the family stands
                // between the two and no other does.
                let (mut from, to) = (format!("{family}.").into_bytes(), format!("{family}/"));
                while let Some(kind) = next
                    .query_row(params![Text(&from), to], |row| {
                        Ok(match row.get_ref(0)? {
                            ValueRef::Text(kind) => Some(kind.to_vec()),
                            _ => None,
                        })
                    })
                    .map_err(StoreError::new)?
                {
                    // A name that is no UTF-8 is a damaged entry, and that of no event.
                    held.extend(str::from_utf8(&kind).map(str::to_owned));
                    from = kind;
                }
            }
        }
    }
    #[cfg(test)]
    tests::note(&next);
    Ok(held)
}

/// A text as its bytes, which an entry of a damaged index holds.
struct Text<'b>(&'b [u8]);

impl ToSql for Text<'_> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Borrowed(ValueRef::Text(self.0)))
    }
}

/// The first `take` changes after `from` of each of the kinds and of the rows that hold none, by the index of the
/// kinds, or nothing where its entries go back.
fn of_the_index(
    connection: &Connection,
    kinds: &[KindOrFamily],
    from: i64,
    take: i64,
) -> Result<Option<Vec<i64>>, StoreError> {
    let mut changes = Vec::new();
    let mut of_kind = connection.prepare(CHANGES_KIND).map_err(StoreError::new)?;
    for kind in held_kinds(connection, kinds)? {
        let of_it = numbers(&mut of_kind, params![kind, from, take])?;
        if !goes_on(from, of_it.iter().copied()) {
            return Ok(None);
        }
        changes.extend(of_it);
    }
    let mut of_none = connection
        .prepare(CHANGES_NO_KIND)
        .map_err(StoreError::new)?;
    let of_it = numbers(&mut of_none, params![from, take])?;
    if !goes_on(from, of_it.iter().copied()) {
        return Ok(None);
    }
    changes.extend(of_it);
    Ok(Some(changes))
}

/// The first `take` changes after `from` of which `is_asked_for` takes the column that `sql` selects beside them, by a
/// walk over the table. Where the table lost keys as well, it gives the first ones of all.
fn of_the_table(
    connection: &Connection,
    sql: &str,
    from: i64,
    take: i64,
    is_asked_for: impl Fn(ValueRef<'_>) -> bool,
) -> Result<Vec<i64>, StoreError> {
    let most = usize::try_from(take).unwrap_or(usize::MAX);
    let mut changes = Vec::new();
    let in_order = seek::after(connection, sql, from, i64::MAX, |row| {
        if is_asked_for(row.get_ref(1)?) {
            changes.push(row.get(0)?);
        }
        Ok(changes.len() < most)
    });
    if stands(in_order)? {
        return Ok(changes);
    }
    seek::changes_after(connection, from, take).map_err(StoreError::new)
}

/// The numbers that a statement selects.
fn numbers(statement: &mut Statement<'_>, params: impl Params) -> Result<Vec<i64>, StoreError> {
    let numbers = statement
        .query_map(params, |row| row.get(0))
        .map_err(StoreError::new)?
        .collect::<rusqlite::Result<_>>()
        .map_err(StoreError::new)?;
    #[cfg(test)]
    tests::note(statement);
    Ok(numbers)
}

/// Puts changes in their order, each once, and keeps the first `most`.
fn first_of(changes: &mut Vec<i64>, most: usize) {
    changes.sort_unstable();
    changes.dedup();
    changes.truncate(most);
}

/// The pages of a stretch over a part of the table that lost keys. Where a search leads the rows of a large part
/// astray, each stretch walks to its rows from the start of that part (`seek`), so it takes many of them.
const BY_INDEX: NonZeroUsize = NonZeroUsize::new(16).expect("a stretch holds a page");

/// The rows of the next pages of a read of every event, from one read of the store.
pub struct Stretch {
    /// The rows in the order of their changes, `limit` of them to a page.
    pub rows: Vec<Raw>,
    /// The position of the last change of the store, where the log ends with the last page.
    pub end: Option<Position>,
    /// Whether the store holds more events after the rows.
    pub more: bool,
}

/// The rows of the pages of at most `limit` events that reads of every event would give one after the
/// other from a position on, or why the position is stale: `pages` of them at the most, and none after
/// the one with which their texts reach `bytes`. Each page is a read of its own for what it says: an
/// event of it came again where its id held a position at or before the end of the page before. Where
/// the table lost keys among them, the stretch is [`BY_INDEX`] pages at the most, of the changes that an index
/// names.
pub fn stretch(
    connection: &Connection,
    of: Of<'_>,
    after: Option<&Position>,
    limit: NonZeroUsize,
    pages: NonZeroUsize,
    bytes: usize,
) -> Result<Result<Stretch, Stale>, StoreError> {
    let mut begun = match Begun::after(connection, of, after)? {
        Ok(begun) => begun,
        Err(stale) => return Ok(Err(stale)),
    };
    let (from, most) = (signed(begun.start)?, limit.saturating_mul(pages));
    let (mut start, mut held, mut more) = (begun.start, 0, false);
    let mut checked: Vec<Raw> = Vec::new();
    let (mut failed, mut placed) = (None, true);
    let mut came = append::Came::new(connection, of.store);
    let in_order = seek::after(connection, EVENTS_ALL, from, taken(most), |row| {
        if let Some(last) = checked.last()
            && checked.len() % limit == 0
        {
            if checked.len() == most.get() || held >= bytes {
                more = true;
                return Ok(false);
            }
            start = last.change.get();
        }
        let row = EventRow::of(row)?;
        placed = row.is_placed(&mut came)?;
        if !placed {
            return Ok(false);
        }
        held += row.text.as_ref().map_or(0, String::len);
        match row.checked(&mut begun.given, start) {
            Ok(row) => checked.push(row),
            Err(error) => failed = Some(error),
        }
        Ok(failed.is_none())
    });
    if stands(in_order)? && placed {
        if let Some(error) = failed {
            return Err(error);
        }
    } else {
        let most = limit.saturating_mul(BY_INDEX);
        let mut rows = rows_by_index(connection, of, from, taken(most))?;
        more = rows.len() > most.get();
        rows.truncate(most.get());
        start = begun.start;
        checked = Vec::with_capacity(rows.len());
        for row in rows {
            if let Some(last) = checked.last()
                && checked.len() % limit == 0
            {
                start = last.change.get();
            }
            checked.push(row.checked(&mut begun.given, start)?);
        }
    }
    let end = begun.end()?;
    Ok(Ok(Stretch {
        rows: checked,
        end,
        more,
    }))
}

/// The number of the events that the store says it holds, where its last change is `last`.
pub fn holds(connection: &Connection, last: u64) -> Result<Option<u64>, StoreError> {
    connection
        .query_row(HOLDS, [signed(last)?], |row| unsigned(row, 0))
        .optional()
        .map_err(StoreError::new)
}

/// The rows that a page of at most `limit` entries reads: one more, which says that more follow.
fn taken(limit: NonZeroUsize) -> i64 {
    i64::try_from(limit.get())
        .unwrap_or(i64::MAX)
        .saturating_add(1)
}

/// A read that took its state of the store and judged its position.
struct Begun<'c> {
    store: StoreId,
    /// The last change of the store, and its own check.
    last: (u64, Option<u32>),
    given: Given<'c>,
    /// The change of the position, or 0 at the beginning.
    start: u64,
}

impl<'c> Begun<'c> {
    /// A read after a position, or why the position is stale.
    fn after(
        connection: &'c Connection,
        of: Of<'_>,
        after: Option<&Position>,
    ) -> Result<Result<Self, Stale>, StoreError> {
        let store = of.store;
        let last = last(connection)?;
        let mut given = Given::new(connection, of.damaged)?;
        let start = match after {
            None => 0,
            Some(after) => match judge(connection, &mut given, store, last.0, after)? {
                Some(stale) => return Ok(Err(stale)),
                None => after.change().get(),
            },
        };
        Ok(Ok(Self {
            store,
            last,
            given,
            start,
        }))
    }

    /// The position of the last change of the store.
    fn end(&mut self) -> Result<Option<Position>, StoreError> {
        let (last, own) = self.last;
        let check = own.map(|own| self.given.check(last, own)).transpose()?;
        Ok(position(self.store, last, check))
    }

    /// The page of the first `limit` of what was read, and where it ends.
    fn page(
        mut self,
        events: Vec<(u64, Entry)>,
        notices: Vec<(u64, Entry)>,
        limit: NonZeroUsize,
    ) -> Result<Page, StoreError> {
        let (entries, more) = merge(events, notices, limit.get());
        let until = match (more, entries.last()) {
            (true, Some(entry)) => Some(entry.position()),
            _ => self.end()?,
        };
        Ok(Page {
            entries,
            until,
            more,
        })
    }
}

/// Why a position is stale for a read of this store, in the order of the contract: another
/// store's, later than the last change, given before a roll-up whose span holds its change, or
/// with a check that the store never gave for its change. `None` where a read may start after it.
fn judge(
    connection: &Connection,
    given: &mut Given<'_>,
    store: StoreId,
    last: u64,
    after: &Position,
) -> Result<Option<Stale>, StoreError> {
    if after.store() != store {
        return Ok(Some(Stale::OtherStore));
    }
    if after.change().get() > last {
        return Ok(Some(Stale::Ahead));
    }
    let change = signed(after.change().get())?;
    let own = connection
        .query_row(CHECK, [change], |row| damaged::check_of(row, 0))
        .optional()
        .map_err(StoreError::new)?;
    // The store made every change up to its last one.
    let own = own.flatten().unwrap_or(NO_CHECK);
    let Some(summary) = given.over(after.change().get())? else {
        return Ok((after.check() != own).then_some(Stale::Diverged));
    };
    if after.check() == spanned(own, summary) {
        return Ok(None);
    }
    if after.check() == own {
        return Ok(Some(Stale::Pruned));
    }
    // A check derived from an earlier roll-up whose span holds the change was given before the
    // latest one. The read looks for it only here, where the position is stale either way.
    let mut holding = connection.prepare(HOLDING).map_err(StoreError::new)?;
    let earlier = holding
        .query_map([change], |row| {
            Ok(damaged::check_of(row, 0)?.unwrap_or(NO_CHECK))
        })
        .map_err(StoreError::new)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(StoreError::new)?;
    Ok(Some(
        match earlier
            .into_iter()
            .any(|summary| spanned(own, summary) == after.check())
        {
            true => Stale::Pruned,
            false => Stale::Diverged,
        },
    ))
}

/// The check that a read gives for a change inside the span of a roll-up: the first four bytes of
/// the SHA-256 of the change's own check and of the check of the summary of the latest roll-up
/// whose span holds the change, each as four bytes, the most significant first. A later roll-up
/// whose span holds the change gives it another, so a position given before that roll-up is told
/// from one given after it, but for a chance of about one in 2^32 that the two checks are one.
pub fn spanned(own: u32, summary: u32) -> u32 {
    let digest = Sha256::new()
        .chain_update(own.to_be_bytes())
        .chain_update(summary.to_be_bytes())
        .finalize();
    u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
}

/// The checks that one read gives: the check of a change, or, for a change inside the span of a
/// roll-up, the check derived from it ([`spanned`]).
struct Given<'c> {
    connection: &'c Connection,
    /// The change of the summary of the latest roll-up: no span holds a change at or after it.
    reach: u64,
    /// [`OVER`], prepared at the first change that a span may hold.
    over: Option<Statement<'c>>,
    /// The rows of which the newer text is lost (`damaged::older`).
    older: Arc<BTreeSet<NonZeroU64>>,
}

impl<'c> Given<'c> {
    /// The checks of a read on this connection, inside its transaction.
    fn new(connection: &'c Connection, damaged: &DamagedRows) -> Result<Self, StoreError> {
        let reach = connection
            .query_row(REACH, [], |row| unsigned(row, 0))
            .map_err(StoreError::new)?;
        Ok(Self {
            connection,
            reach,
            over: None,
            older: damaged.older(),
        })
    }

    /// The check of the summary of the latest roll-up whose span holds a change, where one does.
    fn over(&mut self, change: u64) -> Result<Option<u32>, StoreError> {
        if change >= self.reach {
            return Ok(None);
        }
        let over = match &mut self.over {
            Some(over) => over,
            None => self
                .over
                .insert(self.connection.prepare(OVER).map_err(StoreError::new)?),
        };
        let latest = over
            .query_row([signed(change)?], |row| {
                let summary = damaged::check_of(row, 1)?.unwrap_or(NO_CHECK);
                Ok((unsigned(row, 0)?, summary))
            })
            .optional()
            .map_err(StoreError::new)?;
        Ok(latest.and_then(|(at, summary)| (at > change).then_some(summary)))
    }

    /// Holds that the store made a change of which it holds no check. At a change past its last one no
    /// check is missing: a key of the table is damaged, which SQLite's own check of the file names, and
    /// no read of the log goes past it.
    fn made(&self, change: u64) -> Result<(), StoreError> {
        let (last, _) = last(self.connection)?;
        if change > last {
            return Err(StoreError::new(format!(
                "the table events holds the change {change}, past the last change of the store, {last}: `hive db check` says what is damaged"
            )));
        }
        Ok(())
    }

    /// The check that a read gives for a change whose own check is `own`.
    fn check(&mut self, change: u64, own: u32) -> Result<u32, StoreError> {
        Ok(match self.over(change)? {
            Some(summary) => spanned(own, summary),
            None => own,
        })
    }
}

/// The position of a change of the store, where it made one.
fn position(store: StoreId, change: u64, check: Option<u32>) -> Option<Position> {
    Some(Position::new(store, NonZeroU64::new(change)?, check?))
}

/// The row of an event as a read takes it.
struct EventRow {
    change: i64,
    /// The first change of its id, where the column holds one.
    first: Option<i64>,
    text: Result<String, NotRead>,
    check: Option<u32>,
    id: Option<Uuid>,
    /// Whether it says that Hive read its event.
    read: bool,
}

impl EventRow {
    /// The row of a statement that selects the change, the first change, the text, the check, the id and
    /// whether the event is unread.
    fn of(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            change: row.get(0)?,
            first: damaged::number_of(row, 1)?,
            text: damaged::text_of(row, 2)?,
            check: damaged::check_of(row, 3)?,
            id: damaged::id_of(row, 4)?,
            read: damaged::read_before(row, 5)?,
        })
    }

    /// Whether it stands at its own change.
    fn is_placed(&self, came: &mut append::Came<'_>) -> rusqlite::Result<bool> {
        let text = self.text.as_deref().ok();
        came.is_placed(self.change, self.id, self.first, text)
    }

    /// The row with what the store alone says of it, for a read that started after the change
    /// `start`: the check that the read gives for its change.
    fn checked(self, given: &mut Given<'_>, start: u64) -> Result<Raw, StoreError> {
        let change = u64::try_from(self.change).ok().and_then(NonZeroU64::new);
        let Some(change) = change else {
            return Err(StoreError::new(format!(
                "the table events holds the change {}, which no store makes",
                self.change
            )));
        };
        if self.check.is_none() {
            given.made(change.get())?;
        }
        let check = given.check(change.get(), self.check.unwrap_or(NO_CHECK))?;
        let first = (self.first)
            .and_then(|first| u64::try_from(first).ok())
            .filter(|first| (1..=change.get()).contains(first));
        let first = match first {
            Some(first) => first,
            None => {
                damaged::first_of(given.connection, self.id, change).map_err(StoreError::new)?
            }
        };
        Ok(Raw {
            change,
            check,
            checked: self.check.is_some(),
            id: self.id,
            read: self.read,
            text: match given.older.contains(&change) {
                true => Err(NotRead::Torn),
                false => self.text,
            },
            start,
            again: first <= start,
        })
    }
}

/// An event as its row holds it, before its text is decoded, which needs the store no more.
pub struct Raw {
    change: NonZeroU64,
    /// The check that the read gives.
    check: u32,
    /// Whether the log holds the check of the change.
    checked: bool,
    /// The id of the row.
    id: Option<Uuid>,
    /// Whether the row says that Hive read its event.
    read: bool,
    text: Result<String, NotRead>,
    /// The change after which the read started.
    start: u64,
    /// Whether its id held a position at or before the start of the read.
    again: bool,
}

impl Raw {
    /// The event as the store holds it: its text read by this build, which may read more of it than
    /// the build that stored it, at the position that the read gives. Where the row does not read, it
    /// says so, and [`Damage::stored`] gives what stands for it, which needs the store.
    pub fn decoded(self, store: StoreId) -> Result<Stored, Damage> {
        let (change, check, start, again) = (self.change, self.check, self.start, self.again);
        let (event, stated, text) =
            damaged::event_of(self.id, self.text, self.read).map_err(|why| Damage {
                change,
                check,
                start,
                why,
            })?;
        Ok(Stored {
            position: Position::new(store, change, check),
            event,
            stated,
            text,
            again,
        })
    }

    /// The change, where the log holds no check of it.
    pub fn unchecked(&self) -> Option<NonZeroU64> {
        (!self.checked).then_some(self.change)
    }

    /// The event as [`Raw::decoded`] gives it, or what stands for a row that does not read, from the
    /// connection of the read.
    fn stored(self, connection: &Connection, of: Of<'_>) -> Result<Stored, StoreError> {
        let unchecked = self.unchecked().is_some();
        match self.decoded(of.store) {
            Ok(stored) => {
                if unchecked {
                    of.damaged.unchecked(&stored);
                }
                Ok(stored)
            }
            Err(damage) => damage.stored(connection, of.store, of.damaged),
        }
    }
}

/// The first `take` rows after a change.
fn rows_after(
    connection: &Connection,
    of: Of<'_>,
    from: i64,
    take: i64,
) -> Result<Vec<EventRow>, StoreError> {
    let (mut rows, mut placed) = (Vec::new(), true);
    let mut came = append::Came::new(connection, of.store);
    let in_order = seek::after(connection, EVENTS_ALL, from, take, |row| {
        let row = EventRow::of(row)?;
        placed = row.is_placed(&mut came)?;
        rows.push(row);
        Ok(placed)
    });
    match stands(in_order)? && placed {
        true => Ok(rows),
        false => rows_by_index(connection, of, from, take),
    }
}

/// The texts of the first `take` rows after a change, as a page of the whole log gives them, and none for a row that does not read.
pub(super) fn texts_after(
    connection: &Connection,
    of: Of<'_>,
    from: i64,
    take: i64,
) -> Result<Vec<(i64, Option<String>)>, StoreError> {
    let rows = rows_after(connection, of, from, take)?;
    Ok((rows.into_iter().map(|row| (row.change, row.text.ok()))).collect())
}

/// Whether what a walk over the rows gave is a page of the log: they stood in order, and SQLite refused
/// none of them.
fn stands(in_order: rusqlite::Result<bool>) -> Result<bool, StoreError> {
    match in_order {
        Err(error) if seek::refused(&error) => Ok(false),
        in_order => in_order.map_err(StoreError::new),
    }
}

/// The first `take` rows after a change, by the changes that the index of the ids names, for a table that
/// lost keys there.
fn rows_by_index(
    connection: &Connection,
    of: Of<'_>,
    from: i64,
    take: i64,
) -> Result<Vec<EventRow>, StoreError> {
    let changes = seek::changes_after(connection, from, take).map_err(StoreError::new)?;
    rows_at(connection, of, changes)
}

/// The rows of changes that an index names. Where the table finds none, the row is lost, but for its
/// change and its check, and so is one in whose place a row of another change stands (`At::own`).
fn rows_at(
    connection: &Connection,
    of: Of<'_>,
    changes: Vec<i64>,
) -> Result<Vec<EventRow>, StoreError> {
    let mut at = At::new(connection, EVENT_AT).map_err(StoreError::new)?;
    let mut found = at.rows(&changes, EventRow::of).map_err(StoreError::new)?;
    let mut came = append::Came::new(connection, of.store);
    let is_placed = |row: &EventRow| row.is_placed(&mut came);
    at.own(&changes, &mut found, EventRow::of, is_placed)
        .map_err(StoreError::new)?;
    let mut rows = Vec::with_capacity(changes.len());
    for (change, found) in changes.into_iter().zip(found) {
        rows.push(match found.map_err(StoreError::new)? {
            Found::Whole(row) => row,
            Found::Torn(row) => EventRow {
                text: Err(NotRead::Torn),
                ..row
            },
            Found::Lost => {
                let check = connection.query_row(CHECK, [change], |row| damaged::check_of(row, 0));
                EventRow {
                    change,
                    first: None,
                    text: Err(NotRead::Lost),
                    check: check.optional().map_err(StoreError::new)?.flatten(),
                    id: None,
                    read: false,
                }
            }
        });
    }
    Ok(rows)
}

/// The rows of a run, a session or an id, by the statement that selects them, and each of which that
/// gave no text, or that of another change, by its change (`rows_at`).
fn rows_of(
    connection: &Connection,
    of: Of<'_>,
    sql: &str,
    params: impl Params + Copy,
) -> Result<Vec<EventRow>, StoreError> {
    let mut rows = collect(connection, sql, params, EventRow::of)?;
    let mut came = append::Came::new(connection, of.store);
    let mut changes = BTreeSet::new();
    for row in &rows {
        if matches!(row.text, Err(NotRead::Lost))
            || !row.is_placed(&mut came).map_err(StoreError::new)?
        {
            changes.insert(row.change);
        }
    }
    if changes.is_empty() {
        return Ok(rows);
    }
    // Together, so that the part of the table that a search misses is passed once (`At::rows`).
    let found = rows_at(connection, of, changes.into_iter().collect())?;
    let mut found: BTreeMap<i64, EventRow> =
        (found.into_iter()).map(|row| (row.change, row)).collect();
    for row in &mut rows {
        if let Some(found) = found.remove(&row.change) {
            *row = found;
        }
    }
    Ok(rows)
}

/// The events of rows, by their changes.
fn events(
    connection: &Connection,
    given: &mut Given<'_>,
    rows: Vec<EventRow>,
    of: Of<'_>,
    start: u64,
) -> Result<Vec<(u64, Entry)>, StoreError> {
    rows.into_iter()
        .map(|row| {
            let stored = row.checked(given, start)?.stored(connection, of)?;
            Ok((
                stored.position.change().get(),
                Entry::Event(Box::new(stored)),
            ))
        })
        .collect()
}

/// What a statement selects of the events that came again after a change and up to another, at the most a number of them,
/// each as `row` reads it. The statement goes by the id of a row and by the first change of that id, so the rows
/// that do not say the two rightly are left out (`damaged::looks_at_what_came_again`), and [`by_another_way`] gives what
/// they are of. Where SQLite refuses one all the same, it was lost since the look, and all of them are looked at once more.
/// Where the index of what came again does not say it, the statement goes by the table.
fn came_again<T>(
    connection: &Connection,
    of: Of<'_>,
    (sql, scope): (&str, Option<&[u8; 16]>),
    (from, to, take): (i64, i64, i64),
    row: impl Fn(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, StoreError> {
    let rows = || -> Result<Vec<T>, StoreError> {
        // An event that comes after this read is none that was looked at.
        let looks_to = to.min(signed(last(connection)?.0)?);
        damaged::looks_at_what_came_again(connection, of.damaged, (from, looks_to))?;
        let others = of.damaged.others(from, to);
        let others: Vec<i64> = others.into_iter().map(|(change, _)| change).collect();
        let list = json!(others).to_string();
        let mut bound: Vec<&dyn ToSql> = vec![&from, &to, &take];
        if let Some(scope) = &scope {
            bound.push(scope);
        }
        let by_the_table = of.damaged.again_by_the_table();
        let mut statement = match by_the_table {
            true => damaged::by_the_table(sql),
            false => sql.to_owned(),
        };
        if !others.is_empty() {
            bound.push(&list);
            let left_out = format!(
                "i.change NOT IN (SELECT value FROM json_each(?{})) AND e.first",
                bound.len()
            );
            statement = statement.replace("e.first", &left_out);
        }
        let mut statement = connection.prepare(&statement).map_err(StoreError::new)?;
        let rows = statement
            .query_map(bound.as_slice(), &row)
            .and_then(Iterator::collect)
            .map_err(StoreError::new);
        #[cfg(test)]
        tests::note(&statement);
        rows
    };
    match rows() {
        Err(error) if super::refused(&error) => {
            of.damaged.looks_anew();
            rows()
        }
        rows => rows,
    }
}

/// The changes after a change and up to another at which an event came again whose row does not say its id or
/// the first change of it, each with the id and with where that held an event at or before the first of the two.
fn by_another_way(
    connection: &Connection,
    of: Of<'_>,
    (from, to): (i64, i64),
) -> Result<Vec<(i64, Uuid, Vec<Earlier>)>, StoreError> {
    let others = of.damaged.others(from, to);
    if others.is_empty() {
        return Ok(Vec::new());
    }
    // One that is gone since, as another event of its id took its place, is none of them.
    let still = damaged::came_again(connection, of.damaged, (from, to));
    let still = still.map_err(StoreError::new)?;
    let before = u64::try_from(from).unwrap_or_default().saturating_add(1);
    let mut found = Vec::new();
    for (change, id) in others {
        if let Some(id) = id
            && still.binary_search(&change).is_ok()
        {
            let earlier = earlier(connection, id, before)?;
            if !earlier.is_empty() {
                found.push((change, id, earlier));
            }
        }
    }
    Ok(found)
}

/// The notices of the ids that left a scope, by their changes: those that a statement selects, and those of the rows that
/// it leaves out. A read from the beginning has none: no id held an event before it.
fn notices(
    connection: &Connection,
    of: Of<'_>,
    begun: &mut Begun<'_>,
    scope: &Scope,
    (sql, id): (&str, &[u8; 16]),
    (to, take): (i64, i64),
) -> Result<Vec<(u64, Entry)>, StoreError> {
    if begun.start == 0 {
        return Ok(Vec::new());
    }
    let from = signed(begun.start)?;
    let row = |row: &Row<'_>| {
        Ok((
            row.get::<_, [u8; 16]>(0)?,
            row.get::<_, i64>(1)?,
            damaged::check_of(row, 2)?.unwrap_or(NO_CHECK),
        ))
    };
    let bounds = (from, to, take);
    let rows = came_again(connection, of, (sql, Some(id)), bounds, row)?;
    let mut notices = Vec::with_capacity(rows.len());
    for (id, change, check) in rows {
        // Where the table lost keys, a walk over it meets rows of before the start.
        let change = match u64::try_from(change) {
            Ok(change) if change > begun.start => change,
            Ok(_) | Err(_) => continue,
        };
        let check = begun.given.check(change, check)?;
        let Some(position) = position(of.store, change, Some(check)) else {
            return Err(StoreError::new("the table events holds the change 0"));
        };
        let id = Uuid::from_bytes(id);
        notices.push((change, Entry::Left { id, position }));
    }
    for (change, id, earlier) in by_another_way(connection, of, (from, to))? {
        let held = |at: &Earlier| match scope {
            Scope::All => false,
            Scope::Run(run) => at.run == Some(*run),
            Scope::Session(session) => at.session == Some(*session),
        };
        if !earlier.iter().any(held) {
            continue;
        }
        for row in rows_at(connection, of, vec![change])? {
            let start = begun.start;
            let stored = row
                .checked(&mut begun.given, start)?
                .stored(connection, of)?;
            if !scope.holds(&stored.stated) {
                let position = stored.position;
                notices.push((position.change().get(), Entry::Left { id, position }));
            }
        }
    }
    notices.sort_by_key(|(change, _)| *change);
    Ok(notices)
}

/// The sessions that the rows of a read state, each held against the index of them, as a part of it may be lost with a
/// sector of the row. It is looked for once, at the first row that states it: what a disk makes of an id is not the one
/// of another session.
struct Sessions<'c> {
    connection: &'c Connection,
    named: BTreeSet<[u8; 16]>,
    /// The one of the row before, as most rows state it again.
    last: Option<[u8; 16]>,
}

impl<'c> Sessions<'c> {
    fn new(connection: &'c Connection) -> Self {
        Self {
            connection,
            named: BTreeSet::new(),
            last: None,
        }
    }

    /// Whether the index names the session, for the change of the first row that states it.
    fn holds(&mut self, session: [u8; 16], change: i64) -> rusqlite::Result<bool> {
        if self.last == Some(session) {
            return Ok(true);
        }
        if !self.named.contains(&session) {
            let mut statement = self.connection.prepare(OF_SESSION)?;
            let is_named: bool = statement.query_row(params![session, change], |row| row.get(0))?;
            #[cfg(test)]
            tests::note(&statement);
            if !is_named {
                return Ok(false);
            }
            self.named.insert(session);
        }
        self.last = Some(session);
        Ok(true)
    }
}

/// The ids of the events of a scope at changes up to `until`, each with the session that its
/// text states, in the order of their changes, read from the columns of the events and not from
/// their texts (`Reader::ids_of`), but for one that holds no session, which its text says or a lost part of
/// the row. A session that a row holds is one that the index of the sessions names ([`Sessions`]). Where one of them lost its columns, or the table does not find it, and where the
/// index is not that of the log or goes back, the scope is read as its events, and what stands for that one states
/// its id and its session.
pub fn ids_of(
    connection: &Connection,
    of: Of<'_>,
    scope: &Scope,
    until: u64,
) -> Result<Vec<(Uuid, Option<SessionId>)>, StoreError> {
    // A bound past what SQLite keeps in a number lies past every change, as the default reads it.
    let until = i64::try_from(until).unwrap_or(i64::MAX);
    let came = append::Came::new(connection, of.store);
    let came = RefCell::new(came);
    let sessions = RefCell::new(Sessions::new(connection));
    let before = Cell::new(0);
    // The id and the session of a row, from the column `at` on, or nothing where one of them does not read or the row is
    // one of another change.
    let of_row = |row: &Row<'_>,
                  at: usize|
     -> rusqlite::Result<Option<(Uuid, Option<SessionId>)>> {
        let id = damaged::id_of(row, at)?.filter(|id| !id.is_nil());
        let (change, first, text) = match damaged::number_of(row, at + 2)? {
            Some(change) => (change, Some(change), Err(NotRead::Lost)),
            None => match damaged::number_of(row, at + 3)? {
                Some(change) => (
                    change,
                    damaged::number_of(row, at + 4)?,
                    damaged::text_of(row, at + 5)?,
                ),
                // The table does not find the row.
                None => return Ok(None),
            },
        };
        // A change that is not behind the one before is that of an index that goes back.
        if before.replace(change) >= change {
            return Ok(None);
        }
        if !(came.borrow_mut()).is_placed(change, id, first, text.as_deref().ok())? {
            return Ok(None);
        }
        let session = match row.get_ref(at + 1)? {
            ValueRef::Null => {
                let text = damaged::stated_of(id, text);
                text.ok().map(|(_, stated)| stated.session)
            }
            ValueRef::Blob(bytes) => match <[u8; 16]>::try_from(bytes) {
                Ok(bytes) if sessions.borrow_mut().holds(bytes, change)? => id_of(bytes).map(Some),
                _ => None,
            },
            _ => None,
        };
        Ok(id.zip(session))
    };
    let row = |row: &Row<'_>| of_row(row, 0);
    let by_its_index = |index, sql, id: &[u8; 16]| {
        if !of.damaged.stands(index) {
            return Ok(vec![None]);
        }
        match collect(connection, sql, params![id, until], row) {
            Err(error) if super::refused(&error) => Ok(vec![None]),
            rows => rows,
        }
    };
    let rows = match scope {
        Scope::All => {
            let mut rows = Vec::new();
            let in_order = seek::after(connection, IDS_ALL, 0, -1, |row| {
                let is_of_it = row.get::<_, i64>(0)? <= until;
                if is_of_it {
                    rows.push(of_row(row, 1)?);
                }
                Ok(is_of_it)
            });
            match stands(in_order)? {
                true => Ok(rows),
                false => Ok(vec![None]),
            }
        }
        Scope::Run(run) => by_its_index(Index::Runs, IDS_RUN, run.as_bytes()),
        Scope::Session(session) => by_its_index(Index::Sessions, IDS_SESSION, session.as_bytes()),
    }?;
    if let Some(whole) = rows.into_iter().collect() {
        return Ok(whole);
    }
    let page = page(connection, of, scope, None, NonZeroUsize::MAX)?;
    let page = page.map_err(|_| StoreError::new("a read from the beginning is not stale"))?;
    let events = page.entries.iter().filter_map(Entry::event);
    let until = u64::try_from(until).unwrap_or_default();
    Ok(events
        .take_while(|event| event.position.change().get() <= until)
        .map(|event| (event.stated.id, event.stated.session))
        .collect())
}

/// The earlier places of an id below `before`, in the order of their changes: each change of the id
/// that is no longer its last, with the run and the session that its text stated, which the table
/// `moved` keeps for the notice that an id left a scope (`Reader::earlier`). A bound past the
/// changes that a number of 64 bits with a sign holds reads every earlier change.
pub fn earlier(connection: &Connection, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
    let before = i64::try_from(before).unwrap_or(i64::MAX);
    type Moved = (i64, Option<[u8; 16]>, Option<[u8; 16]>);
    let row =
        |row: &Row<'_>| -> rusqlite::Result<Moved> { Ok((row.get(0)?, row.get(1)?, row.get(2)?)) };
    let rows: Vec<Moved> = collect(connection, EARLIER, params![id.as_bytes(), before], row)?;
    rows.into_iter()
        .map(|(change, run, session)| {
            let change = u64::try_from(change)
                .ok()
                .and_then(NonZeroU64::new)
                .ok_or_else(|| {
                    StoreError::new("the table moved holds a change that is no change")
                })?;
            let run = run
                .map(|bytes| {
                    id_of(bytes).ok_or_else(|| {
                        StoreError::new("the table moved holds a run that is no id of a run")
                    })
                })
                .transpose()?;
            let session = session
                .map(|bytes| {
                    id_of(bytes).ok_or_else(|| {
                        StoreError::new(
                            "the table moved holds a session that is no id of a session",
                        )
                    })
                })
                .transpose()?;
            Ok(Earlier {
                change,
                run,
                session,
            })
        })
        .collect()
}

/// The rows of a statement, each as `of` reads it. Where SQLite refuses a row of an event, the statement is
/// made again without the columns of the rows, and each of those is nothing (`seek::without_row`).
fn collect<T>(
    connection: &Connection,
    sql: &str,
    params: impl Params + Copy,
    of: impl Fn(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, StoreError> {
    let rows = |sql: &str| -> rusqlite::Result<Vec<T>> {
        let mut statement = connection.prepare(sql)?;
        let rows = statement.query_map(params, &of)?.collect();
        #[cfg(test)]
        tests::note(&statement);
        rows
    };
    let rows = match rows(sql) {
        Err(error) if seek::refused(&error) => rows(&seek::without_row(sql)),
        rows => rows,
    };
    rows.map_err(StoreError::new)
}

/// The event that an id holds, at the position that a read gives.
pub fn get(connection: &Connection, of: Of<'_>, id: Uuid) -> Result<Option<Stored>, StoreError> {
    let at = |change: NonZeroU64| -> Result<Option<EventRow>, StoreError> {
        Ok(rows_at(connection, of, vec![signed(change.get())?])?.pop())
    };
    let mut row = match of.damaged.hidden(id) {
        // The index of the ids does not give it.
        Some(change) => at(change)?,
        None => match rows_of(connection, of, GET, [id.as_bytes()]) {
            Err(error) if indexes::refuses(connection, id, &error) => {
                of.damaged.refuses(Index::Ids);
                None
            }
            rows => rows?.pop(),
        },
    };
    if row.is_none()
        && let Some(change) = indexes::hidden_at(connection, of, id)?
    {
        row = at(change)?;
    }
    // The index may name the row of another id, or a change that no row holds or that no store makes.
    let elsewhere = row.as_ref().and_then(|row| {
        let other = row.id.filter(|of| *of != id);
        let is_elsewhere = matches!(row.text, Err(NotRead::Lost)) || row.change <= 0;
        (is_elsewhere || other.is_some()).then(|| {
            // A whole event of another id, and not the one asked for with another id beside it.
            let is_whole = |text| damaged::read_of(other, Ok(text)).is_ok();
            let is_of_another = other.is_some() && (row.text.clone()).is_ok_and(is_whole);
            (row.change, is_of_another)
        })
    });
    if let Some((named, is_of_another)) = elsewhere {
        match indexes::elsewhere(connection, of, id, named, is_of_another)? {
            Some(change) => row = at(change)?,
            None if is_of_another => return Ok(None),
            None => {}
        }
    }
    let mut given = Given::new(connection, of.damaged)?;
    row.map(|row| row.checked(&mut given, 0)?.stored(connection, of))
        .transpose()
}

/// The text of the row of a change, where the table holds one that reads. The table may have lost the change of a row.
pub(super) fn text_at(
    connection: &Connection,
    of: Of<'_>,
    change: i64,
) -> Result<Option<String>, StoreError> {
    let row = rows_at(connection, of, vec![change])?.pop();
    Ok(row.and_then(|row| row.text.ok()))
}

/// The record of the differences of an id, where its events differed.
pub fn difference(connection: &Connection, id: Uuid) -> Result<Option<Difference>, StoreError> {
    let row = connection
        .query_row(DIFFERENCE, [id.as_bytes()], |row| {
            Ok((
                unsigned(row, 0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .optional()
        .map_err(StoreError::new)?;
    row.map(|(count, parts, first)| {
        Ok(Difference {
            id,
            count,
            parts: append::parts_of(parts),
            first: RawValue::from_string(first).map_err(StoreError::new)?,
        })
    })
    .transpose()
}

/// The run that holds a name of a project.
pub fn run_named(
    connection: &Connection,
    project: ProjectId,
    name: &RunName,
) -> Result<Option<RunId>, StoreError> {
    let holder: Option<[u8; 16]> = connection
        .query_row(
            append::NAME_HOLDER,
            params![project.as_bytes(), name.as_str()],
            |row| row.get(0),
        )
        .optional()
        .map_err(StoreError::new)?;
    holder
        .map(|holder| {
            id_of(holder).ok_or_else(|| StoreError::new("the table names holds no id of a run"))
        })
        .transpose()
}

/// Merges the events and the notices of a page, each in the order of its changes, and gives the
/// first `limit` with whether more follow. No change is in both: a notice stands at the last
/// change of an id whose event is not of the scope.
pub fn merge<T>(events: Vec<(u64, T)>, notices: Vec<(u64, T)>, limit: usize) -> (Vec<T>, bool) {
    // A limit may be any number: the page holds no more than what was read.
    let mut page = Vec::with_capacity(limit.min(events.len().saturating_add(notices.len())));
    let mut events = events.into_iter().peekable();
    let mut notices = notices.into_iter().peekable();
    loop {
        let next = match (events.peek(), notices.peek()) {
            (Some((a, _)), Some((b, _))) if b < a => notices.next(),
            (Some(_), _) => events.next(),
            (None, Some(_)) => notices.next(),
            (None, None) => return (page, false),
        };
        let Some((_, entry)) = next else {
            return (page, false);
        };
        if page.len() == limit {
            return (page, true);
        }
        page.push(entry);
    }
}

#[cfg(test)]
mod tests {

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::contract::{ReadError, Reader as _, Store as _, Writer as _};
    use crate::sqlite::SqliteStore;
    use crate::sqlite::local::Roots;

    /// What `EXPLAIN QUERY PLAN` says of a statement, one line for each step of its plan. The
    /// plan does not depend on the values bound, since no `ANALYZE` wrote statistics, so each
    /// parameter is bound to NULL.
    fn plan(connection: &Connection, sql: &str) -> Vec<String> {
        let mut statement = connection
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
        let nulls = vec![rusqlite::types::Null; statement.parameter_count()];
        statement
            .query_map(rusqlite::params_from_iter(nulls), |row| {
                row.get::<_, String>(3)
            })
            .and_then(|rows| rows.collect())
            .unwrap_or_else(|error| panic!("{sql}: {error}"))
    }

    #[test]
    fn every_statement_of_a_read_reads_an_index() {
        let home = Home::new("store-plans").expect("a home of the kit");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(5)).expect("a seeded source never fails");
        let store = SqliteStore::open(
            home.folder(),
            made,
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .unwrap_or_else(|error| panic!("the store opens: {error}"))
        .store;
        let connection = &store.connection;
        // A read, a lookup of the append and the reread of an opening: no statement scans a table
        // or an index, or sorts what it found. `SCAN CONSTANT ROW` is the one row of a `SELECT`
        // without a table, and `lost` stands for what is looked for where a row lost its id alone.
        let scans = |step: &String| {
            step.starts_with("SCAN")
                && step != "SCAN CONSTANT ROW"
                && !step.starts_with("SCAN lost USING COVERING INDEX")
        };
        let statements = [
            LAST,
            CHECK,
            REACH,
            OVER,
            HOLDING,
            EVENTS_ALL,
            EVENTS_RUN,
            EVENTS_SESSION,
            EVENT_AT,
            CHANGES_KIND,
            CHANGES_NO_KIND,
            CHANGES_AGAIN,
            NEXT_KIND,
            IDS_ALL,
            IDS_RUN,
            IDS_SESSION,
            LEFT_RUN,
            LEFT_SESSION,
            GET,
            DIFFERENCE,
            REREAD,
            append::HELD,
            damaged::ROW,
            damaged::FIRST,
            damaged::CHANGE_OF,
            HOLDS,
            seek::UP_TO,
            seek::CHANGES,
            REREAD_AT,
            append::REMOVED,
            append::NAME_HOLDER,
        ];
        for sql in statements {
            let plan = plan(connection, sql);
            assert!(
                plan.iter()
                    .all(|step| !scans(step) && !step.contains("TEMP B-TREE")),
                "{sql} reads no index in a step: {plan:?}"
            );
        }
        // The reads of a run or a session take their indexes, and the notices take the partial
        // index of the events whose id held an earlier change, once `first < change` is written
        // out. A read of some kinds takes the changes of each from the index by the kind, from the
        // change that it was given on, and reads no row for them. The latest roll-up over a change is found by the key of `latest`, and the roll-ups
        // whose spans hold a change by the key of `pruned`, from the change on.
        for (sql, index) in [
            (EVENTS_RUN, "events_of_run"),
            (EVENTS_SESSION, "events_of_session"),
            (IDS_RUN, "events_of_run"),
            (IDS_SESSION, "events_of_session"),
            (LEFT_RUN, "events_again (change>? AND change<?)"),
            (LEFT_SESSION, "events_again (change>? AND change<?)"),
            (EVENT_AT, "INTEGER PRIMARY KEY (rowid=?)"),
            (
                CHANGES_KIND,
                "COVERING INDEX events_of_kind (kind=? AND rowid>?)",
            ),
            (
                CHANGES_NO_KIND,
                "COVERING INDEX events_of_kind (kind=? AND rowid>?)",
            ),
            (
                NEXT_KIND,
                "COVERING INDEX events_of_kind (kind>? AND kind<?)",
            ),
            (CHANGES_AGAIN, "events_again (change>? AND change<?)"),
            (REREAD, "INTEGER PRIMARY KEY (rowid>?)"),
            (OVER, "INTEGER PRIMARY KEY (rowid<?)"),
            (HOLDING, "INTEGER PRIMARY KEY (rowid>?)"),
        ] {
            let plan = plan(connection, sql);
            assert!(
                plan.iter().any(|step| step.contains(index)),
                "{sql} does not read {index}: {plan:?}"
            );
        }
        // A walk for the rows that a search missed goes through the table and sorts nothing.
        for sql in [EVENT_AT, REREAD_AT, damaged::ROW] {
            let plan = plan(connection, &seek::of_a_walk(sql));
            let walks = |step: &String| step.contains("INTEGER PRIMARY KEY (rowid>?)");
            assert!(
                plan.iter().any(walks) && !plan.iter().any(|step| step.contains("TEMP B-TREE")),
                "{sql}: {plan:?}"
            );
        }
        // The counts count the records of differences by an index that covers them.
        let plan = plan(connection, COUNTS);
        assert!(
            plan.iter()
                .all(|step| !scans(step) || step.contains("COVERING INDEX")),
            "{COUNTS}: {plan:?}"
        );
    }

    pub(super) use super::seek::steps::note;

    /// The events of a store after a position that a follower of the kinds takes, as [`paged`] says.
    fn followed(
        store: &SqliteStore,
        kinds: &[KindOrFamily],
        after: Option<Position>,
        limit: usize,
    ) -> (usize, usize, i64) {
        let reader = store.reader();
        paged(after, limit, |at, limit| reader.of_kinds(kinds, at, limit))
    }

    /// The entries after a position that `read` gives in pages of `limit`: how many came, how many
    /// pages, and the steps of SQLite for them all.
    fn paged(
        after: Option<Position>,
        limit: usize,
        read: impl Fn(Option<&Position>, NonZeroUsize) -> Result<Page, ReadError>,
    ) -> (usize, usize, i64) {
        let limit = NonZeroUsize::new(limit).expect("a page holds an event");
        let (mut at, mut events, mut pages) = (after, 0, 0);
        seek::steps::taken();
        loop {
            let page = read(at.as_ref(), limit).unwrap_or_else(|error| panic!("a page: {error}"));
            events += page.entries.len();
            pages += 1;
            if !page.more {
                return (events, pages, seek::steps::taken());
            }
            at = page.until;
        }
    }

    /// An event of a kind that no build knows, in a version of it, under an id made from `n`.
    fn an_event(n: usize, kind: &str, version: u8) -> String {
        format!(
            r#"{{"id":"00000000-0000-7000-8000-{n:012x}","kind":"{kind}","version":{version}}}"#
        )
    }

    /// A store of 40 events of a family of two kinds, each after `apart` events of three other
    /// kinds, of which each tenth came again in a later version of its kind.
    fn few_among_many(home: &Home, apart: usize) -> SqliteStore {
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
        let mut store = SqliteStore::open_for_a_test(home.folder(), made)
            .unwrap_or_else(|error| panic!("the store opens: {error}"))
            .store;
        let others = ["zz_a.step", "zz_few_more.step", "zz_z.step"];
        for few in 0..40 {
            let first = few * (apart + 1);
            let kind = |n: usize| others[n % others.len()];
            let mut batch: Vec<String> = (0..apart)
                .map(|n| an_event(first + n, kind(n), 1))
                .collect();
            batch.push(an_event(
                first + apart,
                ["zz_few.one", "zz_few.two"][few % 2],
                1,
            ));
            let again = (0..apart).step_by(10);
            batch.extend(again.map(|n| an_event(first + n, kind(n), 2)));
            store.append(batch).expect("the texts are appended");
        }
        store
    }

    /// The few events of a family are read with as many steps of SQLite beside 60 times as many
    /// others as beside a tenth of those: the index gives their changes, and the page reads their
    /// rows. So it is for a kind of it, in one page and in many, and for a kind that the log does not
    /// hold. Without the index, or through one that a condition does not use, the steps grow with
    /// the log.
    #[test]
    fn a_read_of_few_events_reads_no_other_however_many_the_log_holds() {
        let (home, other) = (Home::new("store-few"), Home::new("store-many"));
        let (home, other) = (home.expect("a home"), other.expect("a home of the kit"));
        let (small, large) = (few_among_many(&home, 6), few_among_many(&other, 60));
        let kind = |name: &str| KindName::try_from(name.to_owned()).expect("a name of a kind");
        for (kinds, events) in [
            (KindOrFamily::Family("zz_few".to_owned()), 40),
            (KindOrFamily::Kind(kind("zz_few.two")), 20),
            (KindOrFamily::Family("zz_none".to_owned()), 0),
            (KindOrFamily::Kind(kind("zz_no.kind")), 0),
        ] {
            let kinds = [kinds];
            let few = followed(&small, &kinds, None, 100);
            assert_eq!((few.0, few.1), (events, 1), "{kinds:?}");
            assert_eq!(few, followed(&large, &kinds, None, 100), "{kinds:?}");
            // An event takes some 20 steps in all, and a read of none a few statements that find
            // nothing.
            let most = 60 + 40 * i64::try_from(events).expect("a small number");
            assert!(few.2 < most, "{kinds:?} took {} steps", few.2);
        }
        for store in [small, large] {
            store.close().expect("the store closes");
        }
    }

    /// A follower that reads the events of a family in many pages meets each id that came again at
    /// most once on its way: the pages look for them only up to where they end, so the steps for
    /// the ids that came again are those of one walk over them, however many pages there are.
    #[test]
    fn the_pages_of_a_follower_look_at_what_came_again_once_between_them() {
        let home = Home::new("store-again").expect("a home of the kit");
        let store = few_among_many(&home, 60);
        let again = {
            let sql = "SELECT count(*) FROM events WHERE first < change";
            let count = store
                .connection
                .query_row(sql, [], |row| row.get::<_, i64>(0));
            count.expect("the events that came again are counted")
        };
        assert_eq!(again, 240, "each tenth of the others came again");
        let kinds = [KindOrFamily::Family("zz_few".to_owned())];
        let whole = followed(&store, &kinds, None, 100);
        let paged = followed(&store, &kinds, None, 2);
        assert_eq!((whole.0, whole.1, paged.0, paged.1), (40, 1, 40, 20));
        // A page beside the first costs its own statements, and one that came again a few statements that
        // hold its id against the indexes. Pages that looked at all of them cost ten times as much.
        let most = whole.2 + 100 * 20 + 80 * again;
        assert!(
            paged.2 < most,
            "20 pages took {} steps, and one page {}: at most {most}",
            paged.2,
            whole.2
        );
        store.close().expect("the store closes");
    }

    /// The pages of a run or of a session look for the ids that left it only up to where they end, and
    /// not at all from the beginning, so the steps for the ids of the log that came again are those of
    /// one walk over them, however many pages there are. Each page walked all that came after it before,
    /// and a run of many events was read in minutes on a log of many.
    #[test]
    fn the_pages_of_a_run_and_of_a_session_look_for_what_left_it_no_further_than_they_end() {
        let home = Home::new("store-left").expect("a home of the kit");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(9)).expect("a seeded source never fails");
        let mut store = SqliteStore::open_for_a_test(home.folder(), made)
            .unwrap_or_else(|error| panic!("the store opens: {error}"))
            .store;
        let id = |n: usize| format!("00000000-0000-7000-8000-{n:012x}");
        let run: RunId = id(1).parse().expect("an id of a run");
        let session: SessionId = id(2).parse().expect("an id of a session");
        let of_both = |n: usize| {
            let text = an_event(n, "zz_few.one", 1);
            let ends = format!(r#","run":"{}","session":"{}"}}"#, id(1), id(2));
            text.replace('}', &ends)
        };
        // Each event of the run after a batch of others that first came before them all.
        let others = |version: u8, from: usize, to: usize| -> Vec<String> {
            (from..to)
                .map(|n| an_event(1_000 + n, "zz_a.step", version))
                .collect()
        };
        store
            .append(vec![of_both(100)])
            .expect("the first event of the run");
        store.append(others(1, 0, 400)).expect("the others come");
        for n in 0..40 {
            let mut batch = others(2, n * 10, n * 10 + 10);
            batch.push(of_both(101 + n));
            store.append(batch).expect("a tenth of them comes again");
        }
        let again = {
            let sql = "SELECT count(*) FROM events WHERE first < change";
            let count = store
                .connection
                .query_row(sql, [], |row| row.get::<_, i64>(0));
            count.expect("the events that came again are counted")
        };
        assert_eq!(again, 400, "each of the others came again");
        let reader = store.reader();
        for scope in [Scope::Run(run), Scope::Session(session)] {
            let read = |limit| paged(None, limit, |at, limit| reader.read(&scope, at, limit));
            let (whole, pages) = (read(100), read(2));
            assert_eq!((whole.0, whole.1, pages.0, pages.1), (41, 1, 41, 21));
            // The one page from the beginning walks none of what came again: an event takes some 20
            // steps. The many walk each once, by some 15 steps, and take the steps of their own
            // statements.
            assert!(whole.2 < 40 * 41, "one page took {} steps", whole.2);
            let most = whole.2 + 100 * 21 + 100 * again;
            assert!(
                pages.2 < most,
                "21 pages took {} steps, and one page {}: at most {most}",
                pages.2,
                whole.2
            );
        }
        store.close().expect("the store closes");
    }

    /// Pages of every size give each notice of an id that left a run or a session at its place among the
    /// events, also right before the event that would fill the page: a page looks for them up to there,
    /// and no nearer.
    #[test]
    fn a_page_of_any_size_gives_the_notices_that_stand_before_its_last_event() {
        let home = Home::new("store-left-places").expect("a home of the kit");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(13)).expect("a seeded source never fails");
        let mut store = SqliteStore::open_for_a_test(home.folder(), made)
            .unwrap_or_else(|error| panic!("the store opens: {error}"))
            .store;
        let id = |n: usize| format!("00000000-0000-7000-8000-{n:012x}");
        let run: RunId = id(1).parse().expect("an id of a run");
        let session: SessionId = id(2).parse().expect("an id of a session");
        let of_both = |n: usize| {
            let ends = format!(r#","run":"{}","session":"{}"}}"#, id(1), id(2));
            an_event(n, "zz_few.one", 1).replace('}', &ends)
        };
        // Ten ids of the run, which then leave it one by one, each before another event of the run.
        store
            .append((10..20).map(of_both).collect())
            .expect("ten events of the run");
        let reader = store.reader();
        let ten = reader
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("a read")
            .until;
        store
            .append(
                (10..20)
                    .flat_map(|n| [an_event(n, "zz_few.one", 2), of_both(n + 10)])
                    .collect(),
            )
            .expect("they leave the run");
        for scope in [Scope::Run(run), Scope::Session(session)] {
            for limit in 1..=21 {
                let limit = NonZeroUsize::new(limit).expect("a page holds an entry");
                let (mut at, mut left) = (ten, Vec::new());
                loop {
                    let page = reader.read(&scope, at.as_ref(), limit).expect("a page");
                    left.extend(page.entries.iter().map(|entry| entry.event().is_none()));
                    if !page.more {
                        break;
                    }
                    at = page.until;
                }
                assert_eq!(left, [true, false].repeat(10), "in pages of {limit}");
            }
        }
        store.close().expect("the store closes");
    }

    /// A text without a kind, or with one that is no name of a kind, is given to no reader of a kind, in
    /// a page of any size. The read finds its row, which holds no kind, since a later build may read a
    /// kind there, and the text decides.
    #[test]
    fn a_text_without_a_kind_is_given_to_no_reader_of_a_kind() {
        let home = Home::new("store-kindless").expect("a home of the kit");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(11)).expect("a seeded source never fails");
        let mut store = SqliteStore::open_for_a_test(home.folder(), made)
            .unwrap_or_else(|error| panic!("the store opens: {error}"))
            .store;
        let without = an_event(1, "zz_few.one", 1).replace(r#","kind":"zz_few.one""#, "");
        let of_a_number = an_event(2, "zz_few.one", 1).replace(r#""zz_few.one""#, "7");
        let texts = vec![without, of_a_number, an_event(3, "zz_few.one", 1)];
        store.append(texts).expect("the texts are appended");
        let kindless = {
            let sql = "SELECT count(*) FROM events WHERE kind IS NULL";
            let count = store
                .connection
                .query_row(sql, [], |row| row.get::<_, i64>(0));
            count.expect("the rows without a kind are counted")
        };
        assert_eq!(kindless, 2);
        let kind = KindName::try_from("zz_few.one".to_owned()).expect("a name of a kind");
        let reader = store.reader();
        for limit in [1, 2, 10] {
            let of_kind = paged(None, limit, |at, limit| reader.of_kind(&kind, at, limit));
            assert_eq!(of_kind.0, 1, "one kind in pages of {limit}");
            for named in [
                KindOrFamily::Kind(kind.clone()),
                KindOrFamily::Family("zz_few".to_owned()),
            ] {
                let of_kinds = followed(&store, std::slice::from_ref(&named), None, limit);
                assert_eq!(of_kinds.0, 1, "{named:?} in pages of {limit}");
            }
        }
        store.close().expect("the store closes");
    }

    #[test]
    fn a_page_merges_events_and_notices_by_change() {
        let events = vec![(2, "e2"), (5, "e5"), (9, "e9")];
        let notices = vec![(3, "n3"), (7, "n7")];
        assert_eq!(
            merge(events.clone(), notices.clone(), 10),
            (vec!["e2", "n3", "e5", "n7", "e9"], false)
        );
        assert_eq!(
            merge(events.clone(), notices.clone(), 4),
            (vec!["e2", "n3", "e5", "n7"], true)
        );
        assert_eq!(
            merge(events.clone(), notices.clone(), 5),
            (vec!["e2", "n3", "e5", "n7", "e9"], false)
        );
        assert_eq!(
            merge(events, notices, usize::MAX),
            (vec!["e2", "n3", "e5", "n7", "e9"], false),
            "a page of any limit"
        );
    }
}
