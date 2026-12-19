//! The folded rows on SQLite: the tables `folded_groups` and `folded_rows` of migration 0002, which
//! the writer writes and every reader reads ([`FoldedWrite`], [`FoldedRead`], `crate::log::fold`).
//!
//! A write is one unit of the writer, in the job of the group that is open or in a group of its
//! own, as a roll-up is: all of it is kept, or none. A read is one transaction of reading, on the
//! writer's own view, a reader's connection or a pinned one.

use core::num::{NonZeroU64, NonZeroUsize};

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

/// The bytes of an id, as a value of SQLite.
fn blob(bytes: &[u8; 16]) -> Value {
    Value::Blob(bytes.to_vec())
}

/// [`FoldedRead::page`] on a connection.
fn page(
    connection: &Connection,
    mark: &Mark,
    family: &str,
    order: Order,
    after: Option<Place>,
    narrow: &Narrow,
    limit: NonZeroUsize,
) -> Result<Vec<Row>, StoreError> {
    let mut sql = format!("SELECT {COLUMNS} FROM folded_rows WHERE mark = ? AND family = ?");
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
        sql.push_str(&format!(" AND (at, id) {before} (?, ?)"));
        values.push(Value::Integer(at));
        values.push(blob(id.as_bytes()));
    }
    if let Some(projects) = &narrow.projects {
        let marks = vec!["?"; projects.len()].join(", ");
        sql.push_str(&format!(" AND project IN ({marks})"));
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
            sql.push_str(&format!(" AND {column} = ?"));
            values.push(blob(id));
        }
    }
    if let Some(name) = &narrow.name {
        sql.push_str(" AND name = ?");
        values.push(Value::Text(name.clone()));
    }
    match narrow.ended {
        Some(true) => sql.push_str(" AND ended IS NOT NULL"),
        Some(false) => sql.push_str(" AND ended IS NULL"),
        None => {}
    }
    if let Some(since) = narrow.ended_since {
        sql.push_str(" AND ended >= ?");
        values.push(Value::Integer(since.unix_millis()));
    }
    let limit = i64::try_from(limit.get()).unwrap_or(i64::MAX);
    sql.push_str(&format!(" ORDER BY at {way}, id {way} LIMIT ?"));
    values.push(Value::Integer(limit));
    all(connection, &sql, params_from_iter(values), row_of)
}

/// [`FoldedRead::row`] on a connection.
fn row(
    connection: &Connection,
    mark: &Mark,
    family: &str,
    key: &str,
) -> Result<Option<Row>, StoreError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM folded_rows WHERE mark = ?1 AND family = ?2 AND key = ?3 \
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
        "SELECT g.\"group\", g.mark, g.change, g.\"check\" FROM folded_rows r \
         JOIN folded_groups g ON g.mark = r.mark AND g.\"group\" = r.\"group\" \
         WHERE r.family = 'key' AND r.key = ?1 ORDER BY g.mark, g.\"group\"",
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
            "SELECT DISTINCT key FROM folded_rows WHERE family = ?1 AND \"group\" = ?2 \
             AND mark = ?3 AND EXISTS \
             (SELECT 1 FROM folded_groups WHERE \"group\" = ?2 AND mark = ?3)",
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
        "SELECT \"group\", mark, change, \"check\" FROM folded_groups ORDER BY mark, \"group\"",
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

/// Writes one group under its mark, in place of what it held under that mark.
fn write(connection: &Connection, folded: &crate::log::fold::Folded) -> Result<(), StoreError> {
    let (mark, run) = (
        folded.mark.as_bytes().as_slice(),
        folded.group.run.as_bytes().as_slice(),
    );
    connection
        .execute(
            "DELETE FROM folded_rows WHERE mark = ?1 AND \"group\" = ?2",
            params![mark, run],
        )
        .map_err(StoreError::new)?;
    connection
        .execute(
            "INSERT OR REPLACE INTO folded_groups (mark, \"group\", change, \"check\") VALUES (?1, ?2, ?3, ?4)",
            params![
                mark,
                run,
                super::signed(folded.at.change().get())?,
                i64::from(folded.at.check())
            ],
        )
        .map_err(StoreError::new)?;
    let mut insert = connection
        .prepare(
            "INSERT INTO folded_rows (mark, family, key, \"group\", at, id, project, run, agent, session, node, name, ended, data) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )
        .map_err(StoreError::new)?;
    for held in folded.all_rows() {
        let id = |bytes: Option<&[u8; 16]>| bytes.map(|bytes| bytes.to_vec());
        let (at, place) = held.place.key();
        insert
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

impl FoldedWrite for SqliteStore {
    fn fold(&mut self, folded: &[crate::log::fold::Folded]) -> Result<(), StoreError> {
        self.unit(core::convert::identity, |connection, _| {
            savepoint(connection, "fold", |connection| {
                folded
                    .iter()
                    .try_for_each(|folded| write(connection, folded))
            })
        })
    }

    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError> {
        self.unit(core::convert::identity, |connection, _| {
            savepoint(connection, "unfold", |connection| {
                for run in groups {
                    let run = run.as_bytes().as_slice();
                    for sql in [
                        "DELETE FROM folded_rows WHERE \"group\" = ?1 \
                         AND mark IN (SELECT mark FROM folded_groups WHERE \"group\" = ?1)",
                        "DELETE FROM folded_groups WHERE \"group\" = ?1",
                    ] {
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
                let mark = mark.as_bytes().as_slice();
                for run in groups {
                    let run = run.as_bytes().as_slice();
                    for sql in [
                        "DELETE FROM folded_rows WHERE mark = ?1 AND \"group\" = ?2",
                        "DELETE FROM folded_groups WHERE mark = ?1 AND \"group\" = ?2",
                    ] {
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
                let mark = mark.as_bytes().as_slice();
                for sql in [
                    "DELETE FROM folded_rows WHERE mark = ?1",
                    "DELETE FROM folded_groups WHERE mark = ?1",
                ] {
                    connection.execute(sql, [mark]).map_err(StoreError::new)?;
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
