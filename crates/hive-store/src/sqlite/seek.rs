//! The rows of the log by their changes, also where a page of its table lost the key of a row.
//!
//! The change of an event is the key of its row, and SQLite keeps both at the start of the row, with
//! the head that says where each column stands. A sector of a disk that is lost there takes the key
//! with the head: the row stands at its place with the change 0. SQLite holds the page for whole and
//! reads it, and finds a row in it by halving the keys, so that such a row sends a search to the wrong
//! side: it can pass whole rows that stand beside it. A reader would then go on after them and say
//! nothing. So no read of the log trusts a search that it did not hold against what it found.
//!
//! - **After a change** ([`after`]), the read begins with the last row up to that change, which it asks
//!   for first, and takes its page only where that row has its key and each change comes after the
//!   one before it, from that of the row before it to that of the row behind the page. From a row
//!   that was found, SQLite walks from one row to the next and searches no more, so no row is passed.
//!   Otherwise the caller takes the changes from an index, whose entries end with the change, and each
//!   row by its change ([`changes_after`]).
//!   A change past the last one of the store is a key that was changed, and no page of the log either.
//!   From the beginning of the log on it searches for no change: a page over the leaves may name the
//!   change 0 for one of them, as in a copy that SQLite made of a table with such a row, and a search
//!   for the first change would begin at that leaf.
//! - **At a change** ([`At`]), a row that the search does not find is looked for by a walk over the
//!   changes from one before it. A row that the walk does not find either is lost, though an index names
//!   it. A page over the leaves holds the last change under each page that it names, and where one of those
//!   changed, the search leads every row of a part of the table astray, a third of it at the worst. So the rows
//!   that the search did not find are looked for together, in one walk, and what it passes is passed once.
//!   A row that lost its change may state that of another one, or a change at which no event stands. It holds its
//!   change a second time, and tells by that that it is none of the change that it states ([`At::own`]).
//!
//! SQLite refuses a row that it cannot take apart, as one of which a length is lost, and with it the
//! statement that reads one of its columns. A text that is longer than a page goes on over pages of its
//! own, each of which holds the number of the next: where one lost that number, SQLite refuses the row too.
//! So such a row is read without its text, and then by its change alone, which says how much of it is lost.
//! A statement over many rows is made again without their columns ([`without_row`]), and each row is read by
//! its change then. A page of the table that SQLite refuses stays an error.

use std::collections::BTreeSet;

use rusqlite::{Connection, ErrorCode, OptionalExtension as _, Params, Row, Statement, params};

use super::read;

/// The last change of an event up to a change, and the one before it.
pub const UP_TO: &str =
    "SELECT e.change FROM events e WHERE e.change <= ?1 ORDER BY e.change DESC LIMIT 2";

/// Before every change that a table can hold, so that a walk from here on begins with its first row.
const FIRST: i64 = i64::MIN;

/// How far before a change a walk to it begins. Where a search from there leads past the change, the walk begins
/// twice as far before it, and so on, up to the first row of the table.
const BACK: i64 = 64;

/// How many rows of later changes a walk passes before a change that it did not meet is lost. A row that lost its
/// key may state a later one, and the rows behind it stand where they stood.
const PAST: u32 = 64;

/// How far behind the place of a walk a change is looked for by a new walk, where one begins behind that place.
const FAR: i64 = 512;

/// Gives the first `take` rows after the change `start` to `each`, in the order of their changes, until
/// it says `false`. `sql` selects the change first, from a change on in their order, and binds the
/// change and the number of rows. It gives whether the rows stood in order, with the one behind the last that
/// `each` got: where it gives `false`, what `each` got is no page of the log.
pub fn after(
    connection: &Connection,
    sql: &str,
    start: i64,
    take: i64,
    mut each: impl FnMut(&Row<'_>) -> rusqlite::Result<bool>,
) -> rusqlite::Result<bool> {
    let mut before = start;
    let from = match start {
        0 => None,
        start => {
            let mut up_to = connection.prepare(UP_TO)?;
            let mut rows = up_to.query([start])?;
            let from = rows.next()?.map(|row| row.get::<_, i64>(0)).transpose()?;
            // Behind a later change stands a row that lost its own, and the rows between the two may be missed.
            if let Some(row) = rows.next()?
                && Some(row.get::<_, i64>(0)?) >= from
            {
                return Ok(false);
            }
            from
        }
    };
    let mut statement = connection.prepare(sql)?;
    // The row `from` before them, and the one behind them.
    let rows = match take {
        ..0 => -1,
        take => take.saturating_add(1 + i64::from(from.is_some())),
    };
    let mut rows = (statement.query([from.unwrap_or(FIRST), rows]))?;
    if let Some(from) = from {
        let first = rows.next()?.map(|row| row.get::<_, i64>(0)).transpose()?;
        if !(1..=start).contains(&from) || first != Some(from) {
            return Ok(false);
        }
    }
    let (mut left, mut wants) = (take, true);
    while let Some(row) = rows.next()? {
        let change: i64 = row.get(0)?;
        if change <= before {
            return Ok(false);
        }
        if left == 0 || !wants {
            break;
        }
        left -= 1;
        before = change;
        wants = each(row)?;
    }
    if before == start {
        return Ok(true);
    }
    let last: i64 = connection.query_row(LAST, [], |row| row.get(0))?;
    Ok(before <= last)
}

/// The last change that the store made.
const LAST: &str = "SELECT last FROM store WHERE one = 1";

/// The changes from a change on, without a column of their rows.
pub const CHANGES: &str =
    "SELECT e.change FROM events e WHERE e.change >= ?1 ORDER BY e.change LIMIT ?2";

/// The first `take` changes after a change, as the index of the ids names them. Where SQLite
/// refuses a page of it, they are the keys of the table, as long as these stand in their order.
pub fn changes_after(connection: &Connection, from: i64, take: i64) -> rusqlite::Result<Vec<i64>> {
    let mut named = connection.prepare(read::CHANGES_ALL)?;
    let changes = named.query_map([from, take], |row| row.get(0));
    let changes = changes.and_then(Iterator::collect);
    #[cfg(test)]
    steps::note(&named);
    let Err(error) = changes else {
        return changes;
    };
    let mut keys = Vec::new();
    // No key before the first change is one of a row of the log.
    let in_order = after(connection, CHANGES, from.max(0), take, |row| {
        keys.push(row.get(0)?);
        Ok(true)
    })?;
    match in_order {
        true => Ok(keys),
        false => Err(error),
    }
}

/// What the table holds at a change that an index names.
#[derive(Debug)]
pub enum Found<T> {
    Whole(T),
    /// The row without its text, of which a part is lost.
    Torn(T),
    /// No row, or one of which nothing reads.
    Lost,
}

/// The rows of the table by their changes.
pub struct At<'c> {
    connection: &'c Connection,
    sql: &'static str,
    row: Statement<'c>,
}

/// A walk that met changes for which a search found no row.
struct Walk {
    /// The change from which it goes.
    from: i64,
    /// The changes in the order in which it meets them.
    there: Vec<i64>,
}

/// What a look for changes gave for which a search found no row.
struct Looked {
    walks: Vec<Walk>,
    /// The changes that a page keeps from being looked for, each with what SQLite says of it.
    kept: Vec<(i64, rusqlite::Error)>,
}

impl<'c> At<'c> {
    /// `sql` selects the row of the change `?1`. It names that change alone, so that a search which a page over the
    /// leaves leads astray ends at the leaf that it came to and passes no row.
    pub fn new(connection: &'c Connection, sql: &'static str) -> rusqlite::Result<Self> {
        Ok(Self {
            connection,
            sql,
            row: connection.prepare(sql)?,
        })
    }

    /// The row of a change, as `of` reads it.
    pub fn row<T>(
        &mut self,
        change: i64,
        of: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<Found<T>> {
        let row = self.rows(&[change], of)?.pop();
        row.unwrap_or(Ok(Found::Lost))
    }

    /// The rows of changes, which are given in their order, each as `of` reads it, or as SQLite refuses the page
    /// that holds it.
    pub fn rows<T>(
        &mut self,
        changes: &[i64],
        mut of: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<Vec<rusqlite::Result<Found<T>>>> {
        let mut found = Vec::with_capacity(changes.len());
        let mut missed = Vec::new();
        for change in changes {
            let row = self.row.query_row([change], &mut of).optional();
            found.push(match row {
                Ok(Some(row)) => Ok(Found::Whole(row)),
                Ok(None) => {
                    missed.push(*change);
                    Ok(Found::Lost)
                }
                Err(error) if refused(&error) => {
                    of_which_a_part_is_lost(self.connection, self.sql, [change], &mut of)
                }
                Err(error) => return Err(error),
            });
        }
        #[cfg(test)]
        steps::note(&self.row);
        missed.dedup();
        let mut gives = |change: i64, row: rusqlite::Result<Found<T>>| {
            if let Ok(at) = changes.binary_search(&change) {
                found[at] = row;
            }
        };
        let Looked { walks, kept } = self.looked(&missed)?;
        for (change, error) in kept {
            gives(change, Err(error));
        }
        for walk in walks {
            self.walked(&walk, &mut of, &mut gives)?;
        }
        Ok(found)
    }

    /// Holds the rows `found` for `changes` against `is_placed`, which says whether a row stands at its own change. A
    /// row that lost its change may state that of another one, and a search gives either of the two. Where it gave the
    /// wrong one, the other takes its place, and where there is none, the row of the change is lost.
    pub fn own<T>(
        &self,
        changes: &[i64],
        found: &mut [rusqlite::Result<Found<T>>],
        mut of: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
        mut is_placed: impl FnMut(&T) -> rusqlite::Result<bool>,
    ) -> rusqlite::Result<()> {
        let sql = of_a_walk(self.sql);
        let mut walk = self.connection.prepare(CHANGES)?;
        for (change, found) in changes.iter().zip(found) {
            match found {
                Ok(Found::Whole(row)) if !is_placed(row)? => *found = Ok(Found::Lost),
                _ => continue,
            }
            let (mut state, mut past) = (0_i64, 0);
            let from = match self.before(*change) {
                Err(error) if refused(&error) => continue,
                before => before?.0,
            };
            let mut rows = walk.query([from, -1])?;
            while past < PAST {
                let here: i64 = match rows.next() {
                    Err(error) if refused(&error) => break,
                    row => match row? {
                        Some(row) => row.get(0)?,
                        None => break,
                    },
                };
                state += i64::from(here == *change);
                past += u32::from(here > *change);
            }
            drop(rows);
            for beside in 0..state {
                let one = params![from, format!("[{change}]"), 1, beside];
                match self.connection.query_row(&sql, one, &mut of) {
                    Ok(row) if is_placed(&row)? => {
                        *found = Ok(Found::Whole(row));
                        break;
                    }
                    Err(error) if !refused(&error) => return Err(error),
                    Ok(_) | Err(_) => {}
                }
            }
        }
        #[cfg(test)]
        steps::note(&walk);
        Ok(())
    }

    /// Looks for the changes `missed`, which stand in their order, by walks over the changes of the table.
    fn looked(&self, missed: &[i64]) -> rusqlite::Result<Looked> {
        let (mut walks, mut kept) = (Vec::new(), Vec::new());
        let mut statement = self.connection.prepare(CHANGES)?;
        let mut rest = missed;
        // The last change before a page that SQLite refused, and what it said.
        let mut page: Option<(i64, rusqlite::Error)> = None;
        while let Some((next, others)) = rest.split_first() {
            let (from, first) = match self.before(*next) {
                Err(error) if refused(&error) => {
                    kept.push((*next, error));
                    rest = others;
                    continue;
                }
                before => before?,
            };
            if let Some((last, said)) = &page
                && first.is_none_or(|first| first <= *last)
            {
                kept.push((*next, again(said)));
                rest = others;
                continue;
            }
            let mut walk = Walk {
                from,
                there: Vec::new(),
            };
            let mut met = BTreeSet::new();
            let (mut here, mut past) = (0, 0);
            let mut rows = statement.query([from, -1])?;
            while let Some((next, others)) = rest.split_first() {
                if met.contains(next) || past >= PAST {
                    (rest, past) = (others, 0);
                    // A walk of its own passes less, where the search leads one behind this place.
                    if let Some(far) = others.first()
                        && !met.contains(far)
                        && *far > here + FAR
                        && matches!(self.before(*far), Ok((_, Some(first))) if first > here)
                    {
                        break;
                    }
                    continue;
                }
                here = match rows.next() {
                    Ok(Some(row)) => row.get(0)?,
                    Ok(None) => {
                        rest = &[];
                        break;
                    }
                    Err(error) if refused(&error) => {
                        // A row of a later change stood before the page: this one is lost, and not on that page.
                        if past == 0 {
                            kept.push((*next, again(&error)));
                        }
                        page = Some((here, error));
                        rest = others;
                        break;
                    }
                    Err(error) => return Err(error),
                };
                if missed.binary_search(&here).is_ok() {
                    walk.there.push(here);
                    met.insert(here);
                }
                past += u32::from(here > *next);
            }
            drop(rows);
            // What was met before the walk ended is no more looked for.
            while let Some((next, others)) = rest.split_first()
                && met.contains(next)
            {
                rest = others;
            }
            walks.push(walk);
        }
        #[cfg(test)]
        steps::note(&statement);
        Ok(Looked { walks, kept })
    }

    /// From which change a walk goes that begins before a change, and the first change that it meets.
    fn before(&self, change: i64) -> rusqlite::Result<(i64, Option<i64>)> {
        let mut first = self.connection.prepare(CHANGES)?;
        let mut back = BACK;
        loop {
            let from = change.saturating_sub(back);
            let from = if from > 0 { from } else { FIRST };
            let here: Option<i64> = first.query_row([from, 1], |row| row.get(0)).optional()?;
            #[cfg(test)]
            steps::note(&first);
            if from == FIRST || here.is_some_and(|here| (1..change).contains(&here)) {
                return Ok((from, here));
            }
            back = back.saturating_mul(2);
        }
    }

    /// Gives the rows of a walk to `gives`. A row that SQLite refuses ends the statement, and the next one goes on
    /// behind that row.
    fn walked<T>(
        &self,
        walk: &Walk,
        of: &mut impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
        gives: &mut impl FnMut(i64, rusqlite::Result<Found<T>>),
    ) -> rusqlite::Result<()> {
        let there = serde_json::to_string(&walk.there).unwrap_or_default();
        let sql = of_a_walk(self.sql);
        let mut statement = self.connection.prepare(&sql)?;
        let mut at = 0;
        while at < walk.there.len() {
            let behind = |at| i64::try_from(at).unwrap_or(i64::MAX);
            let mut rows = statement.query(params![walk.from, there, -1, behind(at)])?;
            while let Some(change) = walk.there.get(at) {
                let row = match rows.next() {
                    Ok(Some(row)) => Found::Whole(of(row)?),
                    Ok(None) => Found::Lost,
                    Err(error) if refused(&error) => {
                        let one = params![walk.from, there, 1, behind(at)];
                        let row = of_which_a_part_is_lost(self.connection, &sql, one, of);
                        gives(*change, row);
                        at += 1;
                        break;
                    }
                    Err(error) => return Err(error),
                };
                gives(*change, Ok(row));
                at += 1;
            }
        }
        #[cfg(test)]
        steps::note(&statement);
        Ok(())
    }
}

/// The row that a statement selects and that SQLite refuses to read whole.
fn of_which_a_part_is_lost<T>(
    connection: &Connection,
    sql: &str,
    params: impl Params + Copy,
    of: &mut impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<Found<T>> {
    let row = connection.query_row(&without_text(sql), params, of);
    match row.optional() {
        Err(error) if refused(&error) => {}
        row => return Ok(row?.map_or(Found::Lost, Found::Torn)),
    }
    let row = connection.query_row(&without_row(sql), params, |_| Ok(()));
    row.optional()?;
    Ok(Found::Lost)
}

/// The statement of [`At`] for the rows of a walk from `?1` on: those whose changes the list `?2` names, `?3` of
/// them behind the first `?4`, of which it reads no column.
pub fn of_a_walk(sql: &str) -> String {
    sql.replace(
        "e.change = ?1",
        "e.change >= ?1 AND +e.change IN (SELECT value FROM json_each(?2)) ORDER BY e.change LIMIT ?3 OFFSET ?4",
    )
}

/// What SQLite said of a page, once more.
fn again(error: &rusqlite::Error) -> rusqlite::Error {
    match error {
        rusqlite::Error::SqliteFailure(code, said) => {
            rusqlite::Error::SqliteFailure(*code, said.clone())
        }
        // `refused` holds for no other.
        _ => rusqlite::Error::InvalidQuery,
    }
}

/// A statement that selects nothing in the place of the text of an event, `e.text`.
pub fn without_text(sql: &str) -> String {
    sql.replace("e.text", "NULL")
}

/// A statement that reads no column of a row of an event, `e`, but its change, and has nothing in the
/// place of each.
pub fn without_row(sql: &str) -> String {
    let columns = [
        "id", "at", "kind", "version", "source", "node", "run", "agent", "session", "turn",
        "first", "unread", "text",
    ];
    let without = |sql: String, column: &&str| sql.replace(&format!("e.{column}"), "NULL");
    columns.iter().fold(sql.to_owned(), without)
}

/// Whether SQLite refuses what it found in the file: a page or a row that it cannot take apart, or a column
/// that states more bytes than SQLite takes.
pub fn refused(error: &rusqlite::Error) -> bool {
    let code = error.sqlite_error_code();
    matches!(code, Some(ErrorCode::DatabaseCorrupt | ErrorCode::TooBig))
}

/// What the statements of a test took.
#[cfg(test)]
pub mod steps {
    use core::cell::Cell;

    use rusqlite::{Statement, StatementStatus};

    std::thread_local! {
        /// The steps of the machine of SQLite that the reads of a page took on this thread.
        static STEPS: Cell<i64> = const { Cell::new(0) };
        /// The rows that the walks for the changes which events left passed on this thread.
        static WALKED: Cell<usize> = const { Cell::new(0) };
    }

    /// Adds the steps that a statement took since it was asked last, a measure of the rows and of
    /// the entries of an index that it read, which no clock gives.
    pub fn note(statement: &Statement<'_>) {
        let steps = statement.reset_status(StatementStatus::VmStep);
        STEPS.set(STEPS.get() + i64::from(steps));
    }

    /// Adds a row that a walk over the whole table passed.
    pub fn passed() {
        STEPS.set(STEPS.get() + 1);
    }

    /// Adds a row that a walk for the changes which events left passed.
    pub fn walked() {
        WALKED.set(WALKED.get() + 1);
    }

    /// The rows of those walks since this was asked last.
    pub fn rows_walked() -> usize {
        WALKED.replace(0)
    }

    /// The steps since this was asked last.
    pub fn taken() -> i64 {
        STEPS.replace(0)
    }
}
