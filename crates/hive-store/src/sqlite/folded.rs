//! The folded rows on SQLite: the tables `folded_groups` and `folded_rows` of migration 0002, and
//! the indexes of the filters of the lists of migration 0003, which the writer writes and every
//! reader reads ([`FoldedWrite`], [`FoldedRead`], `crate::log::fold`).
//!
//! A group and a row name their mark by its number in `folded_marks` (migration 0005), which a
//! write gives a new mark, and a statement reads the number of the mark that it is given from that
//! table. A read gives the mark itself.
//!
//! A write is one unit of the writer, in the job of the group that is open or in a group of its
//! own, as a roll-up is: all of it is kept, or none. A read is one transaction of reading, on the
//! writer's own view, a reader's connection or a pinned one.

use core::num::{NonZeroU64, NonZeroUsize};
use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::RunId;
use hive_core::time::Timestamp;
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};
use uuid::Uuid;

use super::{Pinned, Reads, SqliteReader, SqliteStore, Temporary, savepoint};
use crate::contract::StoreError;
use crate::log::fold::{
    FoldedAt, FoldedRead, FoldedWrite, Group, KEYS, Key, Mark, Narrow, Order, Place, Row,
};

/// The columns of a row, in the order that [`row_of`] reads them.
const COLUMNS: &str = "family, key, at, id, project, run, agent, session, node, name, ended, data";

/// An id of 16 bytes from a column, or an error that names the column.
fn bytes16(bytes: Vec<u8>, column: &str) -> Result<[u8; 16], StoreError> {
    <[u8; 16]>::try_from(bytes).map_err(|bytes| {
        StoreError::new(format!(
            "the column {column} of a folded row holds {} bytes and not 16",
            bytes.len()
        ))
    })
}

/// The id of a column that holds an id of 16 bytes or nothing.
fn id_of<T: core::str::FromStr>(
    bytes: Option<Vec<u8>>,
    column: &str,
) -> Result<Option<T>, StoreError> {
    let Some(bytes) = bytes else {
        return Ok(None);
    };
    let uuid = Uuid::from_bytes(bytes16(bytes, column)?);
    uuid.hyphenated()
        .to_string()
        .parse()
        .map(Some)
        .map_err(|_| StoreError::new(format!("the column {column} of a folded row holds no id")))
}

/// A time of a column in milliseconds.
fn time_of(millis: Option<i64>) -> Result<Option<Timestamp>, StoreError> {
    millis
        .map(|millis| Timestamp::from_unix_millis(millis).map_err(StoreError::new))
        .transpose()
}

/// The row that a statement over [`COLUMNS`] gives.
fn row_of(row: &rusqlite::Row<'_>) -> Result<Row, StoreError> {
    let get =
        |at: usize| -> Result<Option<Vec<u8>>, StoreError> { row.get(at).map_err(StoreError::new) };
    let id = bytes16(row.get(3).map_err(StoreError::new)?, "id")?;
    Ok(Row {
        family: row.get(0).map_err(StoreError::new)?,
        key: row.get(1).map_err(StoreError::new)?,
        place: Place::of_key(row.get(2).map_err(StoreError::new)?, Uuid::from_bytes(id)),
        project: id_of(get(4)?, "project")?,
        run: id_of(get(5)?, "run")?,
        agent: id_of(get(6)?, "agent")?,
        session: id_of(get(7)?, "session")?,
        node: id_of(get(8)?, "node")?,
        name: row.get(9).map_err(StoreError::new)?,
        ended: time_of(row.get(10).map_err(StoreError::new)?)?,
        data: row.get(11).map_err(StoreError::new)?,
    })
}

/// Where a group is folded, from a statement over `group, mark, change, "check"`.
fn folded_at(row: &rusqlite::Row<'_>) -> Result<FoldedAt, StoreError> {
    let group: Option<RunId> = id_of(Some(row.get(0).map_err(StoreError::new)?), "group")?;
    let mark: Vec<u8> = row.get(1).map_err(StoreError::new)?;
    let mark = <[u8; 32]>::try_from(mark)
        .map_err(|_| StoreError::new("the mark of a folded group is not 32 bytes"))?;
    let change: i64 = row.get(2).map_err(StoreError::new)?;
    let change = u64::try_from(change)
        .ok()
        .and_then(NonZeroU64::new)
        .ok_or_else(|| StoreError::new("the change of a folded group is not a change"))?;
    let check: i64 = row.get(3).map_err(StoreError::new)?;
    Ok(FoldedAt {
        group: group.ok_or_else(|| StoreError::new("a folded group names no run"))?,
        mark: Mark::from_bytes(mark),
        change,
        check: u32::try_from(check)
            .map_err(|_| StoreError::new("the check of a folded group is not a check"))?,
    })
}

/// The rows that a statement gives, each read by `read`.
fn all<T>(
    connection: &Connection,
    sql: &str,
    values: impl rusqlite::Params,
    read: fn(&rusqlite::Row<'_>) -> Result<T, StoreError>,
) -> Result<Vec<T>, StoreError> {
    let mut statement = connection.prepare(sql).map_err(StoreError::new)?;
    let mut rows = statement.query(values).map_err(StoreError::new)?;
    let mut read_all = Vec::new();
    while let Some(row) = rows.next().map_err(StoreError::new)? {
        read_all.push(read(row)?);
    }
    Ok(read_all)
}

/// The number of a mark, as a term of a statement whose value is the mark.
const NUMBER: &str = "(SELECT number FROM folded_marks WHERE mark = ?)";

/// The number of a mark, where a group was ever written under it and the mark was not dropped
/// since.
fn number_of(connection: &Connection, mark: &Mark) -> Result<Option<i64>, StoreError> {
    let mut statement = connection
        .prepare("SELECT number FROM folded_marks WHERE mark = ?1")
        .map_err(StoreError::new)?;
    let mut rows = statement
        .query([mark.as_bytes().as_slice()])
        .map_err(StoreError::new)?;
    match rows.next().map_err(StoreError::new)? {
        Some(row) => row.get(0).map(Some).map_err(StoreError::new),
        None => Ok(None),
    }
}

/// The bytes of an id, as a value of SQLite.
fn blob(bytes: &[u8; 16]) -> Value {
    Value::Blob(bytes.to_vec())
}

/// [`FoldedRead::page`] on a connection. A set of several projects is read as a page of each
/// project, each through the index of the project in the order of the list (migration 0003), and
/// the pages are merged in that order: one statement over the set would read every row of the
/// family in order to find the rows of the set, or every row of the set to sort them. A row names
/// one project, so the merge holds no row twice.
fn page(
    connection: &Connection,
    mark: &Mark,
    family: &str,
    order: Order,
    after: Option<Place>,
    narrow: &Narrow,
    limit: NonZeroUsize,
) -> Result<Vec<Row>, StoreError> {
    let Some(projects) = narrow.projects.as_ref().filter(|set| set.len() > 1) else {
        let (sql, values) = statement(mark, family, order, after, narrow, limit);
        return all(connection, &sql, params_from_iter(values), row_of);
    };
    let mut rows = Vec::new();
    for project in projects {
        let one = Narrow {
            projects: Some(BTreeSet::from([*project])),
            ..narrow.clone()
        };
        let (sql, values) = statement(mark, family, order, after, &one, limit);
        rows.extend(all(connection, &sql, params_from_iter(values), row_of)?);
    }
    rows.sort_by_key(|row| row.place.key());
    if order == Order::NewestFirst {
        rows.reverse();
    }
    rows.truncate(limit.get());
    Ok(rows)
}

/// The statement of a page and its values: the rows of a family under a mark that `narrow` holds,
/// after a place in an order, at most `limit`. Each filter of a column is read through the index of
/// that column where SQLite takes it (migration 0003). Where the rows must have ended at a time or
/// after it, the place of the page is no term of an index (`+at`): the rows of that range of the
/// index of the end are read and sorted, the rows that the filter keeps and no other, on every page
/// alike, where a walk in the order of the list from the place would read every later row that
/// ended before the time. Where a session, an agent or a run is given, the first of them in that
/// order is the one column of the filter that an index may take, and every other is written as a
/// term that no index takes (`+node`): SQLite, with no statistics of the rows, would otherwise
/// hold the indexes of two columns alike and might walk every row of one node or one project.
fn statement(
    mark: &Mark,
    family: &str,
    order: Order,
    after: Option<Place>,
    narrow: &Narrow,
    limit: NonZeroUsize,
) -> (String, Vec<Value>) {
    let mut sql = format!("SELECT {COLUMNS} FROM folded_rows WHERE mark = {NUMBER} AND family = ?");
    let mut values = vec![
        Value::Blob(mark.as_bytes().to_vec()),
        Value::Text(family.to_owned()),
    ];
    let (before, way) = match order {
        Order::NewestFirst => ("<", "DESC"),
        Order::OldestFirst => (">", "ASC"),
    };
    if let Some(after) = after {
        let (at, id) = after.key();
        let place = if narrow.ended_since.is_some() {
            "(+at, +id)"
        } else {
            "(at, id)"
        };
        sql.push_str(&format!(" AND {place} {before} (?, ?)"));
        values.push(Value::Integer(at));
        values.push(blob(id.as_bytes()));
    }
    let lead = if narrow.session.is_some() {
        "session"
    } else if narrow.agent.is_some() {
        "agent"
    } else if narrow.run.is_some() {
        "run"
    } else {
        ""
    };
    let term = |column: &str| {
        if lead.is_empty() || column == lead {
            column.to_owned()
        } else {
            format!("+{column}")
        }
    };
    if let Some(projects) = &narrow.projects {
        let marks = vec!["?"; projects.len()].join(", ");
        sql.push_str(&format!(" AND {} IN ({marks})", term("project")));
        values.extend(projects.iter().map(|project| blob(project.as_bytes())));
    }
    let ids = [
        ("run", narrow.run.as_ref().map(RunId::as_bytes)),
        ("agent", narrow.agent.as_ref().map(|id| id.as_bytes())),
        ("session", narrow.session.as_ref().map(|id| id.as_bytes())),
        ("node", narrow.node.as_ref().map(|id| id.as_bytes())),
    ];
    for (column, id) in ids {
        if let Some(id) = id {
            sql.push_str(&format!(" AND {} = ?", term(column)));
            values.push(blob(id));
        }
    }
    if let Some(name) = &narrow.name {
        sql.push_str(&format!(" AND {} = ?", term("name")));
        values.push(Value::Text(name.clone()));
    }
    let ended = term("ended");
    match narrow.ended {
        Some(true) => sql.push_str(&format!(" AND {ended} IS NOT NULL")),
        Some(false) => sql.push_str(&format!(" AND {ended} IS NULL")),
        None => {}
    }
    if let Some(since) = narrow.ended_since {
        sql.push_str(&format!(" AND {ended} >= ?"));
        values.push(Value::Integer(since.unix_millis()));
    }
    let limit = i64::try_from(limit.get()).unwrap_or(i64::MAX);
    sql.push_str(&format!(" ORDER BY at {way}, id {way} LIMIT ?"));
    values.push(Value::Integer(limit));
    (sql, values)
}

/// [`FoldedRead::row`] on a connection.
fn row(
    connection: &Connection,
    mark: &Mark,
    family: &str,
    key: &str,
) -> Result<Option<Row>, StoreError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM folded_rows \
         WHERE mark = (SELECT number FROM folded_marks WHERE mark = ?1) AND family = ?2 AND key = ?3 \
         ORDER BY \"group\""
    );
    let mut found = all(
        connection,
        &sql,
        params![mark.as_bytes().as_slice(), family, key],
        row_of,
    )?;
    Ok(found.pop())
}

/// [`FoldedRead::found`] on a connection.
fn found(connection: &Connection, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
    all(
        connection,
        "SELECT g.\"group\", m.mark, g.change, g.\"check\" FROM folded_rows r \
         JOIN folded_groups g ON g.mark = r.mark AND g.\"group\" = r.\"group\" \
         JOIN folded_marks m ON m.number = g.mark \
         WHERE r.family = 'key' AND r.key = ?1 ORDER BY m.mark, g.\"group\"",
        params![key.text()],
        folded_at,
    )
}

/// [`FoldedRead::group`] on a connection, or [`FoldedRead::group_under`] where a mark is given.
fn group(
    connection: &Connection,
    run: RunId,
    mark: Option<&Mark>,
) -> Result<Option<Group>, StoreError> {
    let text = |row: &rusqlite::Row<'_>| row.get::<_, String>(0).map_err(StoreError::new);
    let held = run.as_bytes().as_slice();
    let keys = match mark {
        None => all(
            connection,
            "SELECT DISTINCT key FROM folded_rows WHERE family = ?1 AND \"group\" = ?2 \
             AND mark IN (SELECT mark FROM folded_groups WHERE \"group\" = ?2)",
            params![KEYS, held],
            text,
        )?,
        Some(mark) => all(
            connection,
            "WITH marked (number) AS (SELECT number FROM folded_marks WHERE mark = ?3) \
             SELECT DISTINCT key FROM folded_rows WHERE family = ?1 AND \"group\" = ?2 \
             AND mark = (SELECT number FROM marked) AND EXISTS \
             (SELECT 1 FROM folded_groups WHERE \"group\" = ?2 AND mark = (SELECT number FROM marked))",
            params![KEYS, held, mark.as_bytes().as_slice()],
            text,
        )?,
    };
    if keys.is_empty() {
        return Ok(None);
    }
    let mut group = Group::of(run);
    for key in keys {
        let key = Key::parse(&key)
            .ok_or_else(|| StoreError::new(format!("a folded key `{key}` names nothing")))?;
        group.add(key);
    }
    Ok(Some(group))
}

/// [`FoldedRead::folded`] on a connection.
fn folded(connection: &Connection) -> Result<Vec<FoldedAt>, StoreError> {
    all(
        connection,
        "SELECT g.\"group\", m.mark, g.change, g.\"check\" FROM folded_groups g \
         JOIN folded_marks m ON m.number = g.mark ORDER BY m.mark, g.\"group\"",
        [],
        folded_at,
    )
}

/// [`FoldedRead`] for each reader of the store, by [`Reads`].
macro_rules! folded_read {
    ($($reader:ty),*) => {$(
        impl FoldedRead for $reader {
            fn page(
                &self,
                mark: &Mark,
                family: &str,
                order: Order,
                after: Option<Place>,
                narrow: &Narrow,
                limit: NonZeroUsize,
            ) -> Result<Vec<Row>, StoreError> {
                self.reading(|connection| {
                    page(connection, mark, family, order, after, narrow, limit)
                })
            }

            fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
                self.reading(|connection| row(connection, mark, family, key))
            }

            fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
                self.reading(|connection| found(connection, key))
            }

            fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
                self.reading(|connection| group(connection, run, None))
            }

            fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
                self.reading(|connection| group(connection, run, Some(mark)))
            }

            fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
                self.reading(folded)
            }
        }
    )*};
}

folded_read!(SqliteStore, SqliteReader, Pinned);

/// The removal of the rows of a group under a mark, before the group is written again or once it
/// stands in memory again. SQLite plans a statement over a table `WITHOUT ROWID` that is not a
/// `SELECT` as though no index of it held what the statement reads, and with no statistics it
/// takes the primary key from `mark` alone to find about ten rows. The folded rows of a store
/// stand under one mark, but while a new one is written, so that plan walks the rows of every
/// group folded: a cost that grows with the store, on the writer that hooks wait behind. The
/// statement names the index of the rows of a group, and reads those rows and no other; should
/// that index ever go, it fails to prepare.
const ROWS_GONE: &str =
    "DELETE FROM folded_rows INDEXED BY folded_rows_of_group WHERE mark = ?1 AND \"group\" = ?2";

/// The removal of the rows of a group under each mark under which it is folded, through the index
/// of the rows of a group, as [`ROWS_GONE`].
const ROWS_GONE_UNDER_EVERY_MARK: &str = "DELETE FROM folded_rows INDEXED BY folded_rows_of_group \
     WHERE \"group\" = ?1 AND mark IN (SELECT mark FROM folded_groups WHERE \"group\" = ?1)";

/// The number of a mark, which a mark that no group was written under takes.
const MARK: &str = "INSERT INTO folded_marks (mark) VALUES (?1) ON CONFLICT (mark) DO NOTHING";

/// The row of a group under a mark, which takes the change and the check of the fold in place of
/// those that it held. It changes no column that the foreign key of the rows names, so SQLite
/// looks for no row of the group. A replace would remove the row and write it anew, and SQLite
/// would look for the rows that name it through the primary key from `mark` alone, twice.
const GROUP: &str = "INSERT INTO folded_groups (mark, \"group\", change, \"check\") \
     VALUES (?1, ?2, ?3, ?4) ON CONFLICT (mark, \"group\") \
     DO UPDATE SET change = excluded.change, \"check\" = excluded.\"check\"";

/// One row of a group.
const ROW: &str = "INSERT INTO folded_rows (mark, family, key, \"group\", at, id, project, run, \
     agent, session, node, name, ended, data) \
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)";

/// The statements that write groups, prepared once for every group of a fold.
struct Writing<'connection> {
    /// The connection, for the number of a mark.
    connection: &'connection Connection,
    /// The number of each mark that a group of the fold was written under.
    numbers: BTreeMap<Mark, i64>,
    /// [`MARK`].
    mark: rusqlite::Statement<'connection>,
    /// [`ROWS_GONE`].
    gone: rusqlite::Statement<'connection>,
    /// [`GROUP`].
    group: rusqlite::Statement<'connection>,
    /// [`ROW`].
    row: rusqlite::Statement<'connection>,
}

impl<'connection> Writing<'connection> {
    /// The statements, on a connection.
    fn new(connection: &'connection Connection) -> Result<Self, StoreError> {
        let prepare = |sql| connection.prepare(sql).map_err(StoreError::new);
        Ok(Self {
            connection,
            numbers: BTreeMap::new(),
            mark: prepare(MARK)?,
            gone: prepare(ROWS_GONE)?,
            group: prepare(GROUP)?,
            row: prepare(ROW)?,
        })
    }

    /// The number of a mark, which a mark that no group was written under takes first.
    fn number(&mut self, mark: &Mark) -> Result<i64, StoreError> {
        if let Some(number) = self.numbers.get(mark) {
            return Ok(*number);
        }
        self.mark
            .execute([mark.as_bytes().as_slice()])
            .map_err(StoreError::new)?;
        let number = number_of(self.connection, mark)?
            .ok_or_else(|| StoreError::new("a mark written has no number"))?;
        self.numbers.insert(*mark, number);
        Ok(number)
    }

    /// Writes one group under its mark, in place of what it held under that mark.
    fn write(&mut self, folded: &crate::log::fold::Folded) -> Result<(), StoreError> {
        let (mark, run) = (
            self.number(&folded.mark)?,
            folded.group.run.as_bytes().as_slice(),
        );
        self.gone
            .execute(params![mark, run])
            .map_err(StoreError::new)?;
        self.group
            .execute(params![
                mark,
                run,
                super::signed(folded.at.change().get())?,
                i64::from(folded.at.check())
            ])
            .map_err(StoreError::new)?;
        for held in folded.all_rows() {
            let id = |bytes: Option<&[u8; 16]>| bytes.map(|bytes| bytes.to_vec());
            let (at, place) = held.place.key();
            self.row
                .execute(params![
                    mark,
                    held.family,
                    held.key,
                    run,
                    at,
                    place.as_bytes().as_slice(),
                    id(held.project.as_ref().map(|id| id.as_bytes())),
                    id(held.run.as_ref().map(RunId::as_bytes)),
                    id(held.agent.as_ref().map(|id| id.as_bytes())),
                    id(held.session.as_ref().map(|id| id.as_bytes())),
                    id(held.node.as_ref().map(|id| id.as_bytes())),
                    held.name,
                    held.ended.map(Timestamp::unix_millis),
                    held.data,
                ])
                .map_err(|error| {
                    StoreError::new(format!(
                        "the folded row {} of the family {} was not written: {error}",
                        held.key, held.family
                    ))
                })?;
        }
        Ok(())
    }

    /// The steps of the machine of SQLite that its statements took, the checks of the foreign key
    /// within them included: a measure of the rows that they read, which no clock gives.
    #[cfg(test)]
    fn steps(&self) -> i64 {
        [&self.mark, &self.gone, &self.group, &self.row]
            .into_iter()
            .map(|statement| i64::from(statement.get_status(rusqlite::StatementStatus::VmStep)))
            .sum()
    }
}

/// The statements that remove a group under each mark under which it is folded, in order: its rows,
/// then its row of each mark. The delete of its row has SQLite check that no row still names it,
/// and both read the index of the rows of a group by the group and the mark (migration 0004), so
/// neither walks the rows of other groups.
const UNFOLD: [&str; 2] = [
    ROWS_GONE_UNDER_EVERY_MARK,
    "DELETE FROM folded_groups WHERE \"group\" = ?1",
];

/// The statements that remove a group under one mark, in order, as [`UNFOLD`].
const UNFOLD_UNDER: [&str; 2] = [
    ROWS_GONE,
    "DELETE FROM folded_groups WHERE mark = ?1 AND \"group\" = ?2",
];

impl FoldedWrite for SqliteStore {
    fn fold(&mut self, folded: &[crate::log::fold::Folded]) -> Result<(), StoreError> {
        self.unit(core::convert::identity, |connection, _| {
            savepoint(connection, "fold", |connection| {
                let mut writing = Writing::new(connection)?;
                folded.iter().try_for_each(|folded| writing.write(folded))
            })
        })
    }

    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError> {
        self.unit(core::convert::identity, |connection, _| {
            savepoint(connection, "unfold", |connection| {
                for run in groups {
                    let run = run.as_bytes().as_slice();
                    for sql in UNFOLD {
                        connection.execute(sql, [run]).map_err(StoreError::new)?;
                    }
                }
                Ok(())
            })
        })
    }

    fn unfold_under(&mut self, mark: &Mark, groups: &[RunId]) -> Result<(), StoreError> {
        self.unit(core::convert::identity, |connection, _| {
            savepoint(connection, "unfold", |connection| {
                let Some(mark) = number_of(connection, mark)? else {
                    return Ok(());
                };
                for run in groups {
                    let run = run.as_bytes().as_slice();
                    for sql in UNFOLD_UNDER {
                        connection
                            .execute(sql, params![mark, run])
                            .map_err(StoreError::new)?;
                    }
                }
                Ok(())
            })
        })
    }

    /// The drop deletes every row of the mark in one statement, whose journal grows with the log.
    /// Outside a job it runs in a group of its own with the temporary storage of SQLite at its
    /// default, a file, and sets it back in memory after, whether the drop is kept or not
    /// (`Temporary`). A setting that does not come back is the error of the call, though the
    /// drop may be kept, and a drop again finds nothing more to remove. Inside a job the drop
    /// keeps the setting of the group, which SQLite took at its start, so its journal stays in
    /// memory. Every job of the writer thread runs in a group (`crate::log::writer`), so on the
    /// daemon's writer the drop always runs inside a job, and its journal grows in memory with the
    /// mark. A caller there removes a mark of many rows in bounded units, `unfold_under` over a
    /// bounded list of its groups, each a job of its own, and drops the mark once few rows remain.
    /// The default outside a job serves a store that no writer thread holds.
    fn drop_mark(&mut self, mark: &Mark) -> Result<(), StoreError> {
        let alone = self.group.is_none();
        if alone {
            Temporary::Default
                .set(&self.connection)
                .map_err(StoreError::new)?;
        }
        let dropped = self.unit(core::convert::identity, |connection, _| {
            savepoint(connection, "unmark", |connection| {
                let Some(number) = number_of(connection, mark)? else {
                    return Ok(());
                };
                for sql in [
                    "DELETE FROM folded_rows WHERE mark = ?1",
                    "DELETE FROM folded_groups WHERE mark = ?1",
                    "DELETE FROM folded_marks WHERE number = ?1",
                ] {
                    connection.execute(sql, [number]).map_err(StoreError::new)?;
                }
                Ok(())
            })
        });
        if alone {
            let back = Temporary::Memory
                .set(&self.connection)
                .map_err(StoreError::new);
            return dropped.and(back);
        }
        dropped
    }
}

#[cfg(test)]
mod tests;
