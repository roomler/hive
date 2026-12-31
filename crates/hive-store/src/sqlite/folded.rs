//! The folded rows on SQLite: the tables `folded_groups` and `folded_rows` of migration 0002, and
//! the indexes of the filters of the lists of migration 0003, which the writer writes and every
//! reader reads ([`FoldedWrite`], [`FoldedRead`], `crate::log::fold`).
//!
//! A group and a row name their mark by its number in `folded_marks` (migration 0005), which a
//! write gives a new mark, and a statement reads the number of the mark that it is given from that
//! table. A read gives the mark itself.
//!
//! The keys that find a group stand in `folded_keys`, by the key, and the row of the group lists
//! them, so that its keys are read, and removed, with it. They are no family of answers: a page or
//! a row of the family [`KEYS`] is an error, and [`FoldedRead::found`] and [`FoldedRead::group`]
//! read them. The data of the rows of a group stands in `folded_data` as one stream, deflated in
//! the wrapper of zlib as the write gives it ([`Form`]), and a row names where its own data lies
//! in it.
//!
//! A write is one unit of the writer, in the job of the group that is open or in a group of its
//! own, as a roll-up is: all of it is kept, or none. A read is one transaction of reading, on the
//! writer's own view, a reader's connection or a pinned one.

use core::num::{NonZeroU64, NonZeroUsize};
use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::RunId;
use hive_core::time::Timestamp;
use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use uuid::Uuid;

use super::{Durability, Pinned, Reads, SqliteReader, SqliteStore, Temporary, savepoint};
use crate::contract::StoreError;
use crate::log::fold::{
    FoldedAt, FoldedRead, FoldedWrite, Group, KEYS, Key, Mark, Narrow, Order, Place, Row,
    no_family_of_keys,
};

/// The columns of a row, in the order that [`row_of`] reads them, as a literal that the
/// statements below take in: the row, and the group, the start and the length of its data.
macro_rules! columns {
    () => {
        "family, key, at, id, project, run, agent, session, node, name, ended, mark, \"group\", \
         data_start, data_length"
    };
}

/// The columns of a row, in the order that [`row_of`] reads them.
const COLUMNS: &str = columns!();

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

/// A row that a statement over [`COLUMNS`] gives, with no data yet, and where its data lies.
struct Read {
    /// The row.
    row: Row,
    /// Where its data lies, where it holds data.
    data: Option<Lies>,
}

/// Where the data of a row lies: in the stream of its group under its mark, from a byte, of a
/// length.
struct Lies {
    /// The group under the number of its mark.
    group: (i64, Vec<u8>),
    /// The byte of the stream where its data starts.
    start: usize,
    /// The bytes of its data.
    length: usize,
}

/// A count of bytes from a column.
fn bytes_of(count: i64, column: &str) -> Result<usize, StoreError> {
    usize::try_from(count).map_err(|_| {
        StoreError::new(format!(
            "the column {column} of a folded row holds no count"
        ))
    })
}

/// A count of bytes as a value of SQLite.
fn count(bytes: usize) -> Result<i64, StoreError> {
    i64::try_from(bytes).map_err(|_| StoreError::new("the data of a folded group is too long"))
}

/// The row that a statement over [`COLUMNS`] gives, and where its data lies.
fn row_of(row: &rusqlite::Row<'_>) -> Result<Read, StoreError> {
    let get =
        |at: usize| -> Result<Option<Vec<u8>>, StoreError> { row.get(at).map_err(StoreError::new) };
    let id = bytes16(row.get(3).map_err(StoreError::new)?, "id")?;
    let start: Option<i64> = row.get(13).map_err(StoreError::new)?;
    let length: Option<i64> = row.get(14).map_err(StoreError::new)?;
    let data = match (start, length) {
        (Some(start), Some(length)) => Some(Lies {
            group: (
                row.get(11).map_err(StoreError::new)?,
                row.get(12).map_err(StoreError::new)?,
            ),
            start: bytes_of(start, "data_start")?,
            length: bytes_of(length, "data_length")?,
        }),
        _ => None,
    };
    Ok(Read {
        row: Row {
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
            data: None,
        },
        data,
    })
}

/// How the stream of the data of a group is written, as the column `form` of `folded_data` names
/// it (migration 0005).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Form {
    /// The data of the rows in turn, as they are: the SQL of migration 5 copies the rows of a store
    /// in it, and the migration then deflates each stream ([`deflate_plain`]). A stream of more
    /// bytes than [`BOUND`] stays in this form, from the migration and from a write alike.
    Plain = 0,
    /// The data of the rows in turn, deflated at [`LEVEL`] in the wrapper of zlib (RFC 1950): the
    /// form of a write. The wrapper ends the stream with the Adler-32 checksum of the data, which
    /// the read checks, so that a stream whose bytes changed on the disk is an error of the read
    /// rather than other data. In raw deflate (RFC 1951), which holds no checksum, nearly half of
    /// the single bits that a test changed in a stream gave another text of the same size.
    Deflated = 1,
}

impl Form {
    /// The form that the column `form` names.
    fn of(column: i64) -> Option<Self> {
        [Self::Plain, Self::Deflated]
            .into_iter()
            .find(|form| *form as i64 == column)
    }
}

/// The level of deflate of a write: the level that zlib takes by default. The data of the rows of
/// a folded group of the soak of the week, 5,307 bytes a group, deflated at it to 998 bytes, in 29
/// to 43 microseconds, and inflated in 7 to 10; level 1 gave 1,217 bytes, and level 3 gave 1,017.
/// The wrapper of zlib adds 6 bytes to a stream, 2 of its header and 4 of its checksum, around the
/// same deflated bytes.
const LEVEL: u8 = 6;

/// The most bytes of data that a stream of the deflated form holds, and so the most that a read
/// inflates: 8 MiB. A read refuses a stream whose row names a larger size before it inflates
/// anything, and inflates no more than the size that its row names, so that neither a size nor a
/// stream that a bit of the disk changed makes it inflate more. A write keeps the data of a larger
/// group plain, so that no write gives a stream that a read refuses. The data of a folded group of
/// the soak at scale 81 is about 5.2 KB, so the bound is about 1,600 times it. Measured in a build
/// for release on one machine: a stream of 8 MiB of the data of such groups inflated in 8.2 ms,
/// and the same stream under a size of 5,000 bytes was refused in 18 microseconds.
const BOUND: usize = 8 << 20;

/// The stream of a group as it is written in the deflated form, or `None` where its data holds
/// more bytes than [`BOUND`] and stays plain.
fn deflated(plain: &[u8]) -> Option<Vec<u8>> {
    (plain.len() <= BOUND).then(|| compress_to_vec_zlib(plain, LEVEL))
}

/// The stream of a group as its rows read it: its data as it is, of the size that its row names.
/// A stream of the deflated form inflates to no more than that size, which is never more than
/// [`BOUND`].
fn plain(form: i64, size: i64, data: Vec<u8>) -> Result<Vec<u8>, StoreError> {
    let size = bytes_of(size, "size")?;
    let plain = match Form::of(form) {
        Some(Form::Plain) => data,
        Some(Form::Deflated) if size > BOUND => {
            return Err(StoreError::new(format!(
                "the data of a folded group names {size} bytes, more than a deflated stream holds"
            )));
        }
        Some(Form::Deflated) => {
            decompress_to_vec_zlib_with_limit(&data, size).map_err(|error| {
                StoreError::new(format!(
                    "the data of a folded group does not inflate: {error}"
                ))
            })?
        }
        None => {
            return Err(StoreError::new(format!(
                "the data of a folded group is of no known form: {form}"
            )));
        }
    };
    if plain.len() == size {
        Ok(plain)
    } else {
        Err(StoreError::new(format!(
            "the data of a folded group holds {} bytes and not {size}",
            plain.len()
        )))
    }
}

/// The statement of the stream of the data of a group, by the key of the table.
const DATA: &str = "SELECT form, size, data FROM folded_data WHERE mark = ?1 AND \"group\" = ?2";

/// The rows read, each with its data from the stream of its group, each stream read once.
fn with_data(connection: &Connection, read: Vec<Read>) -> Result<Vec<Row>, StoreError> {
    let mut streams: BTreeMap<(i64, Vec<u8>), Vec<u8>> = BTreeMap::new();
    let mut statement = None;
    let mut rows = Vec::with_capacity(read.len());
    for Read { mut row, data } in read {
        if let Some(lies) = data {
            if !streams.contains_key(&lies.group) {
                let statement = match &mut statement {
                    Some(statement) => statement,
                    None => statement.insert(connection.prepare(DATA).map_err(StoreError::new)?),
                };
                let (mark, group) = (lies.group.0, lies.group.1.as_slice());
                let (form, size, data) = statement
                    .query_row(params![mark, group], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                    })
                    .map_err(|error| {
                        StoreError::new(format!(
                            "the data of the folded row {} of the family {} was not read: {error}",
                            row.key, row.family
                        ))
                    })?;
                streams.insert(lies.group.clone(), plain(form, size, data)?);
            }
            let stream = streams.get(&lies.group).map_or(&[][..], Vec::as_slice);
            let bytes = lies
                .start
                .checked_add(lies.length)
                .and_then(|end| stream.get(lies.start..end))
                .ok_or_else(|| {
                    StoreError::new(format!(
                        "the data of the folded row {} of the family {} lies outside the data of \
                         its group",
                        row.key, row.family
                    ))
                })?;
            row.data = Some(String::from_utf8(bytes.to_vec()).map_err(|_| {
                StoreError::new(format!(
                    "the data of the folded row {} of the family {} is no text",
                    row.key, row.family
                ))
            })?);
        }
        rows.push(row);
    }
    Ok(rows)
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

/// The statement of [`number_of`].
const NUMBER_OF: &str = "SELECT number FROM folded_marks WHERE mark = ?1";

/// The number of a mark, where a group was ever written under it and the mark was not dropped
/// since.
fn number_of(connection: &Connection, mark: &Mark) -> Result<Option<i64>, StoreError> {
    let mut statement = connection.prepare(NUMBER_OF).map_err(StoreError::new)?;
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
///
/// A list goes on from the last row of the page before it. Where a page of an index stands in it twice, its
/// entries go back, and whoever follows the list would take the same rows for ever. The rows are read without an index then,
/// and sorted.
fn page(
    connection: &Connection,
    mark: &Mark,
    family: &str,
    order: Order,
    after: Option<Place>,
    narrow: &Narrow,
    limit: NonZeroUsize,
) -> Result<Vec<Row>, StoreError> {
    no_family_of_keys(family)?;
    let read = |narrow: &Narrow| {
        let (sql, values) = statement(mark, family, order, after, narrow, limit);
        let rows = all(connection, &sql, params_from_iter(&values), row_of)?;
        let mut before = after;
        let goes_on = rows.iter().all(|read| {
            let place = read.row.place;
            (before.replace(place)).is_none_or(|before| order.after(place, before))
        });
        if goes_on {
            return Ok(rows);
        }
        let without = sql.replace("FROM folded_rows", "FROM folded_rows NOT INDEXED");
        all(connection, &without, params_from_iter(&values), row_of)
    };
    let Some(projects) = narrow.projects.as_ref().filter(|set| set.len() > 1) else {
        return with_data(connection, read(narrow)?);
    };
    let mut rows = Vec::new();
    for project in projects {
        let one = Narrow {
            projects: Some(BTreeSet::from([*project])),
            ..narrow.clone()
        };
        rows.extend(read(&one)?);
    }
    rows.sort_by_key(|read: &Read| read.row.place.key());
    if order == Order::NewestFirst {
        rows.reverse();
    }
    rows.truncate(limit.get());
    with_data(connection, rows)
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
    no_family_of_keys(family)?;
    let read = all(
        connection,
        ONE_ROW,
        params![mark.as_bytes().as_slice(), family, key],
        row_of,
    )?;
    Ok(with_data(connection, read)?.pop())
}

/// The statement of [`row`]: the row of a family under a mark by its key, which the key of the
/// table finds.
const ONE_ROW: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM folded_rows \
     WHERE mark = (SELECT number FROM folded_marks WHERE mark = ?1) AND family = ?2 AND key = ?3"
);

/// The statement of [`found`]: where each group that a key finds is folded, by the key of the
/// table of the keys.
const FOUND: &str = "SELECT g.\"group\", m.mark, g.change, g.\"check\" FROM folded_keys k \
     JOIN folded_groups g ON g.mark = k.mark AND g.\"group\" = k.\"group\" \
     JOIN folded_marks m ON m.number = g.mark \
     WHERE k.key = ?1 ORDER BY m.mark, g.\"group\"";

/// The statement of [`group`] with no mark: the list of the keys of a group under each mark that
/// it is folded under, by the index of the groups by the group.
const KEYS_OF_GROUP: &str = "SELECT keys FROM folded_groups WHERE \"group\" = ?1";

/// The statement of [`group`] under a mark: the list of the keys of a group under that mark, where
/// it is folded under it, by the key of the groups. The rebuild reads it for each group that it
/// keeps, and the daemon for each folded group as it starts.
const KEYS_OF_GROUP_UNDER: &str = "SELECT keys FROM folded_groups \
     WHERE mark = (SELECT number FROM folded_marks WHERE mark = ?2) AND \"group\" = ?1";

/// The texts of the keys of a list of the row of a group.
fn listed(list: &str) -> Result<Vec<String>, StoreError> {
    serde_json::from_str(list).map_err(|error| {
        StoreError::new(format!(
            "the keys of a folded group are no list of texts: {error}"
        ))
    })
}

/// The statement of [`folded`]: every folded group, by its mark and its id.
const FOLDED: &str = "SELECT g.\"group\", m.mark, g.change, g.\"check\" FROM folded_groups g \
     JOIN folded_marks m ON m.number = g.mark ORDER BY m.mark, g.\"group\"";

/// [`FoldedRead::found`] on a connection.
fn found(connection: &Connection, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
    all(connection, FOUND, params![key.text()], folded_at)
}

/// [`FoldedRead::group`] on a connection, or [`FoldedRead::group_under`] where a mark is given.
fn group(
    connection: &Connection,
    run: RunId,
    mark: Option<&Mark>,
) -> Result<Option<Group>, StoreError> {
    let text = |row: &rusqlite::Row<'_>| row.get::<_, String>(0).map_err(StoreError::new);
    let held = run.as_bytes().as_slice();
    let lists = match mark {
        None => all(connection, KEYS_OF_GROUP, params![held], text)?,
        Some(mark) => all(
            connection,
            KEYS_OF_GROUP_UNDER,
            params![held, mark.as_bytes().as_slice()],
            text,
        )?,
    };
    let mut keys = BTreeSet::new();
    for list in lists {
        keys.extend(listed(&list)?);
    }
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
    all(connection, FOLDED, [], folded_at)
}

/// [`FoldedRead::folded_under`] on a connection.
fn folded_under(connection: &Connection, mark: &Mark) -> Result<Vec<RunId>, StoreError> {
    let Some(number) = number_of(connection, mark)? else {
        return Ok(Vec::new());
    };
    all(connection, GROUPS_OF_MARK, [number], |row| {
        id_of(Some(row.get(0).map_err(StoreError::new)?), "group")?
            .ok_or_else(|| StoreError::new("a folded group names no run"))
    })
}

/// The statement of [`keys`]: each key of the table of the keys once, in one pass over the key of
/// the table, which holds them in their order, so that nothing is sorted.
const KEYS_IN_ORDER: &str = "SELECT DISTINCT key FROM folded_keys ORDER BY key";

/// [`FoldedRead::keys`] on a connection.
fn keys(connection: &Connection, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
    let mut statement = connection.prepare(KEYS_IN_ORDER).map_err(StoreError::new)?;
    let mut rows = statement.query([]).map_err(StoreError::new)?;
    while let Some(row) = rows.next().map_err(StoreError::new)? {
        let text = (row.get_ref(0))
            .and_then(|text| text.as_str().map_err(rusqlite::Error::from))
            .map_err(StoreError::new)?;
        each(
            Key::parse(text)
                .ok_or_else(|| StoreError::new(format!("a folded key `{text}` names nothing")))?,
        );
    }
    Ok(())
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

            fn folded_under(&self, mark: &Mark) -> Result<Vec<RunId>, StoreError> {
                self.reading(|connection| folded_under(connection, mark))
            }

            fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
                self.reading(|connection| keys(connection, each))
            }
        }
    )*};
}

folded_read!(SqliteStore, SqliteReader, Pinned);

/// The removal of the rows of a group under a mark, before the group is written again or once it
/// stands in memory again. SQLite planned such a statement over the table `WITHOUT ROWID` that
/// held the rows before migration 5 as though no index of it held what the statement reads, and
/// with no statistics it took the primary key from `mark` alone to find about ten rows. The
/// folded rows of a store stand under one mark, but while a new one is written, so that plan
/// walks the rows of every group folded: a cost that grows with the store, on the writer that
/// hooks wait behind. The statement names the index of the rows of a group, and reads those rows
/// and no other; should that index ever go, it fails to prepare.
const ROWS_GONE: &str =
    "DELETE FROM folded_rows INDEXED BY folded_rows_of_group WHERE mark = ?1 AND \"group\" = ?2";

/// The removal of the stream of the data of a group under a mark, by the key of the streams.
const DATA_GONE: &str = "DELETE FROM folded_data WHERE mark = ?1 AND \"group\" = ?2";

/// The list of the keys of a group under a mark, by the key of the groups: the keys that its
/// removal removes.
const KEYS_HELD: &str = "SELECT keys FROM folded_groups WHERE mark = ?1 AND \"group\" = ?2";

/// The removal of a key of a group under a mark, by the key of the keys.
const KEY_GONE: &str = "DELETE FROM folded_keys WHERE key = ?1 AND mark = ?2 AND \"group\" = ?3";

/// The removal of the row of a group under a mark, once its rows, its stream and its keys are
/// gone. SQLite checks that no row and no stream names it, through the index of the rows of a
/// group by the group and the mark (migration 0004) and the key of the streams, so neither walks
/// the rows of other groups.
const GROUP_GONE: &str = "DELETE FROM folded_groups WHERE mark = ?1 AND \"group\" = ?2";

/// The marks under which a group is folded, by the index of the groups by the group.
const MARKS_OF_GROUP: &str = "SELECT mark FROM folded_groups WHERE \"group\" = ?1";

/// The groups folded under a mark, by the key of the groups, which holds them in this order, so
/// that nothing is sorted.
const GROUPS_OF_MARK: &str =
    "SELECT \"group\" FROM folded_groups WHERE mark = ?1 ORDER BY \"group\"";

/// The number of a mark, which a mark that no group was written under takes.
const MARK: &str = "INSERT INTO folded_marks (mark) VALUES (?1) ON CONFLICT (mark) DO NOTHING";

/// The row of a group under a mark, which takes the change and the check of the fold and the list
/// of its keys in place of those that it held. It changes no column that a foreign key names, so
/// SQLite looks for no row of the group. A replace would remove the row and write it anew, and
/// SQLite would look for the rows that name it.
const GROUP: &str = "INSERT INTO folded_groups (mark, \"group\", change, \"check\", keys) \
     VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (mark, \"group\") \
     DO UPDATE SET change = excluded.change, \"check\" = excluded.\"check\", keys = excluded.keys";

/// One key of a group.
const KEY: &str = "INSERT INTO folded_keys (key, mark, \"group\") VALUES (?1, ?2, ?3)";

/// One row of a group.
const ROW: &str = "INSERT INTO folded_rows (mark, family, key, \"group\", at, id, project, run, \
     agent, session, node, name, ended, data_start, data_length) \
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)";

/// The stream of the data of the rows of a group.
const STREAM: &str = "INSERT INTO folded_data (mark, \"group\", form, size, data) \
     VALUES (?1, ?2, ?3, ?4, ?5)";

/// The statements that write and remove groups, prepared once for every group of a fold or an
/// unfold.
struct Writing<'connection> {
    /// The connection, for the number of a mark.
    connection: &'connection Connection,
    /// The number of each mark that a group of the fold was written under.
    numbers: BTreeMap<Mark, i64>,
    /// [`MARK`].
    mark: rusqlite::Statement<'connection>,
    /// [`ROWS_GONE`].
    rows_gone: rusqlite::Statement<'connection>,
    /// [`DATA_GONE`].
    data_gone: rusqlite::Statement<'connection>,
    /// [`KEYS_HELD`].
    keys_held: rusqlite::Statement<'connection>,
    /// [`KEY_GONE`].
    key_gone: rusqlite::Statement<'connection>,
    /// [`GROUP_GONE`].
    group_gone: rusqlite::Statement<'connection>,
    /// [`MARKS_OF_GROUP`].
    marks_of_group: rusqlite::Statement<'connection>,
    /// [`GROUP`].
    group: rusqlite::Statement<'connection>,
    /// [`KEY`].
    key: rusqlite::Statement<'connection>,
    /// [`ROW`].
    row: rusqlite::Statement<'connection>,
    /// [`STREAM`].
    stream: rusqlite::Statement<'connection>,
}

impl<'connection> Writing<'connection> {
    /// The statements, on a connection.
    fn new(connection: &'connection Connection) -> Result<Self, StoreError> {
        let prepare = |sql| connection.prepare(sql).map_err(StoreError::new);
        Ok(Self {
            connection,
            numbers: BTreeMap::new(),
            mark: prepare(MARK)?,
            rows_gone: prepare(ROWS_GONE)?,
            data_gone: prepare(DATA_GONE)?,
            keys_held: prepare(KEYS_HELD)?,
            key_gone: prepare(KEY_GONE)?,
            group_gone: prepare(GROUP_GONE)?,
            marks_of_group: prepare(MARKS_OF_GROUP)?,
            group: prepare(GROUP)?,
            key: prepare(KEY)?,
            row: prepare(ROW)?,
            stream: prepare(STREAM)?,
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

    /// Removes the keys of a group under the number of a mark, as the row of the group lists them.
    fn keys_gone(&mut self, mark: i64, run: &[u8]) -> Result<(), StoreError> {
        let list: Option<String> = self
            .keys_held
            .query_row(params![mark, run], |row| row.get(0))
            .optional()
            .map_err(StoreError::new)?;
        for key in listed(list.as_deref().unwrap_or("[]"))? {
            self.key_gone
                .execute(params![key, mark, run])
                .map_err(StoreError::new)?;
        }
        Ok(())
    }

    /// Removes the rows, the stream and the keys of a group under the number of a mark, and
    /// leaves its row.
    fn clear(&mut self, mark: i64, run: &[u8]) -> Result<(), StoreError> {
        for statement in [&mut self.rows_gone, &mut self.data_gone] {
            statement
                .execute(params![mark, run])
                .map_err(StoreError::new)?;
        }
        self.keys_gone(mark, run)
    }

    /// Removes a group under the number of a mark: its rows, its stream, its keys and its row.
    fn remove(&mut self, mark: i64, run: &[u8]) -> Result<(), StoreError> {
        self.clear(mark, run)?;
        self.group_gone
            .execute(params![mark, run])
            .map_err(StoreError::new)?;
        Ok(())
    }

    /// Removes a group under each mark under which it is folded.
    fn unfold(&mut self, run: &[u8]) -> Result<(), StoreError> {
        let marks = self
            .marks_of_group
            .query_map([run], |row| row.get::<_, i64>(0))
            .and_then(Iterator::collect::<Result<Vec<i64>, _>>)
            .map_err(StoreError::new)?;
        for mark in marks {
            self.remove(mark, run)?;
        }
        Ok(())
    }

    /// Writes one group under its mark, in place of what it held under that mark: its row with the
    /// list of its keys, each key, each row of an answer, and the stream of the data of those rows,
    /// deflated, where one holds data.
    fn write(&mut self, folded: &crate::log::fold::Folded) -> Result<(), StoreError> {
        let (mark, run) = (
            self.number(&folded.mark)?,
            folded.group.run.as_bytes().as_slice(),
        );
        self.clear(mark, run)?;
        let rows = folded.all_rows();
        let keys: BTreeSet<&str> = (rows.iter())
            .filter(|row| row.family == KEYS)
            .map(|row| row.key.as_str())
            .collect();
        self.group
            .execute(params![
                mark,
                run,
                super::signed(folded.at.change().get())?,
                i64::from(folded.at.check()),
                serde_json::to_string(&keys).map_err(StoreError::new)?,
            ])
            .map_err(StoreError::new)?;
        for key in keys {
            self.key
                .execute(params![key, mark, run])
                .map_err(StoreError::new)?;
        }
        let mut stream = Vec::new();
        let mut holds_data = false;
        for held in rows.iter().filter(|row| row.family != KEYS) {
            let id = |bytes: Option<&[u8; 16]>| bytes.map(|bytes| bytes.to_vec());
            let (at, place) = held.place.key();
            let lies = match &held.data {
                Some(data) => {
                    let start = count(stream.len())?;
                    stream.extend_from_slice(data.as_bytes());
                    Some((start, count(data.len())?))
                }
                None => None,
            };
            holds_data |= lies.is_some();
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
                    lies.map(|(start, _)| start),
                    lies.map(|(_, length)| length),
                ])
                .map_err(|error| {
                    StoreError::new(format!(
                        "the folded row {} of the family {} was not written: {error}",
                        held.key, held.family
                    ))
                })?;
        }
        if holds_data {
            let size = count(stream.len())?;
            let (form, data) = match deflated(&stream) {
                Some(data) => (Form::Deflated, data),
                None => (Form::Plain, stream),
            };
            self.stream
                .execute(params![mark, run, form as i64, size, data])
                .map_err(StoreError::new)?;
        }
        Ok(())
    }

    /// The steps of the machine of SQLite that its statements took, the checks of the foreign key
    /// within them included: a measure of the rows that they read, which no clock gives.
    #[cfg(test)]
    fn steps(&self) -> i64 {
        [
            &self.mark,
            &self.rows_gone,
            &self.data_gone,
            &self.keys_held,
            &self.key_gone,
            &self.group_gone,
            &self.marks_of_group,
            &self.group,
            &self.key,
            &self.row,
            &self.stream,
        ]
        .into_iter()
        .map(|statement| i64::from(statement.get_status(rusqlite::StatementStatus::VmStep)))
        .sum()
    }
}

/// Deflates the stream of each group that is plain, as the SQL of migration 5 copies them, in
/// turn by the row id of the streams, a bounded number at a time, and leaves plain a stream of more
/// bytes than [`BOUND`]. The migration runs it after its SQL, in the transaction of the
/// migration, before it sets the version of the file.
pub(super) fn deflate_plain(connection: &Connection) -> Result<(), StoreError> {
    let mut plain = connection
        .prepare(
            "SELECT rowid, data FROM folded_data WHERE rowid > ?1 AND form = 0 \
             ORDER BY rowid LIMIT 256",
        )
        .map_err(StoreError::new)?;
    let mut write = connection
        .prepare("UPDATE folded_data SET form = ?2, data = ?3 WHERE rowid = ?1")
        .map_err(StoreError::new)?;
    let mut after = 0_i64;
    loop {
        let streams = plain
            .query_map([after], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
            })
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(StoreError::new)?;
        let Some((last, _)) = streams.last() else {
            return Ok(());
        };
        after = *last;
        for (rowid, data) in streams {
            if let Some(data) = deflated(&data) {
                write
                    .execute(params![rowid, Form::Deflated as i64, data])
                    .map_err(StoreError::new)?;
            }
        }
    }
}

/// How durable the rows are outside a job, as at the start of the daemon: written and not synced. The
/// rows are made from the log, and their commit follows in the journal those of the events that they
/// hold. So a loss of power leaves rows that are behind the log and never ahead of it, and the next
/// start makes again what is gone.
const BEHIND: Durability = Durability::Written;

impl FoldedWrite for SqliteStore {
    fn fold(&mut self, folded: &[crate::log::fold::Folded]) -> Result<(), StoreError> {
        self.unit_as(BEHIND, core::convert::identity, |connection, _| {
            savepoint(connection, "fold", |connection| {
                let mut writing = Writing::new(connection)?;
                folded.iter().try_for_each(|folded| writing.write(folded))?;
                point!(RowsWritten);
                Ok(())
            })
        })
    }

    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError> {
        self.unit_as(BEHIND, core::convert::identity, |connection, _| {
            savepoint(connection, "unfold", |connection| {
                let mut writing = Writing::new(connection)?;
                groups
                    .iter()
                    .try_for_each(|run| writing.unfold(run.as_bytes().as_slice()))
            })
        })
    }

    fn unfold_under(&mut self, mark: &Mark, groups: &[RunId]) -> Result<(), StoreError> {
        self.unit_as(BEHIND, core::convert::identity, |connection, _| {
            savepoint(connection, "unfold", |connection| {
                let Some(mark) = number_of(connection, mark)? else {
                    return Ok(());
                };
                let mut writing = Writing::new(connection)?;
                groups
                    .iter()
                    .try_for_each(|run| writing.remove(mark, run.as_bytes().as_slice()))
            })
        })
    }

    /// The drop removes the keys of each group of the mark, as its row lists them, and then every
    /// row, stream and group of the mark in one statement each, whose journal grows with the log.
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
        let dropped = self.unit_as(BEHIND, core::convert::identity, |connection, _| {
            savepoint(connection, "unmark", |connection| {
                let Some(number) = number_of(connection, mark)? else {
                    return Ok(());
                };
                let groups = all(connection, GROUPS_OF_MARK, [number], |row| {
                    row.get::<_, Vec<u8>>(0).map_err(StoreError::new)
                })?;
                let mut writing = Writing::new(connection)?;
                for group in &groups {
                    writing.keys_gone(number, group)?;
                }
                for sql in [
                    "DELETE FROM folded_rows WHERE mark = ?1",
                    "DELETE FROM folded_data WHERE mark = ?1",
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
