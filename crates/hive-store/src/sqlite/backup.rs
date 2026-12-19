//! The copy and the check of a database file, which `hive db backup` and `hive db check` run
//! beside a daemon that writes.
//!
//! Both open the file on a connection that writes nothing, with no wait for a lock, so neither
//! takes the lock of the writer, and neither waits on it. The check leaves the folder of the file
//! as it found it: where no writer has the store open, its connection removes at its close the
//! journal and the index of it that it made ([`check`]). A copy is `VACUUM INTO` on a connection
//! that only reads: it reads in one transaction, so it gives the store as it stood at one change,
//! and it writes a new file, made empty first, which fails where a file of the name is there, so a
//! copy never replaces a file. On Linux and macOS that file is its owner's alone from its making
//! (mode 0600), as the home is, since it holds the whole log; on Windows it takes the rights of
//! the folder it is made in. The command line moves the copy onto its name ([`backup`]). The check is
//! `PRAGMA quick_check` or `PRAGMA integrity_check`, and the rules of Hive's schema besides
//! ([`check`]), all in one transaction of reading.

use core::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, OpenFlags};

use super::{append, read, schema};
use crate::contract::{Counts, StoreError};

/// What a copy wrote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Backup {
    /// The size of the copy, in bytes.
    pub bytes: u64,
    /// The version of its schema.
    pub schema: u32,
}

/// Why a copy was not made. No file of the name was written.
#[derive(Debug)]
#[non_exhaustive]
pub enum NotCopied {
    /// A file of the name is there already, and a copy never replaces one.
    Exists(PathBuf),
    /// The database cannot be read.
    Store(StoreError),
    /// The file of the copy cannot be written.
    Io(io::Error),
}

impl fmt::Display for NotCopied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exists(path) => write!(
                f,
                "{} is there already, and a backup replaces no file",
                path.display()
            ),
            Self::Store(error) => f.write_str(&cause(error)),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for NotCopied {}

/// Copies the database of `file` into `into`, a new file in a folder that exists, as the store
/// stood at one change. Where the copy fails, the file that it made is removed.
pub fn backup(file: &Path, into: &Path) -> Result<Backup, NotCopied> {
    let connection = reading(file).map_err(NotCopied::Store)?;
    let Some(named) = into.to_str() else {
        return Err(NotCopied::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is no name that SQLite writes: the name of a backup is UTF-8",
                into.display()
            ),
        )));
    };
    // `VACUUM INTO` writes into a file that is empty, and refuses one that holds anything. The
    // file is made here, and making it fails where a file of the name is there.
    match made_for_its_owner(into) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Err(NotCopied::Exists(into.to_owned()));
        }
        Err(error) => return Err(NotCopied::Io(error)),
    }
    let copied = copy(&connection, file, named, into);
    if copied.is_err() {
        let _ = std::fs::remove_file(into);
    }
    copied
}

/// Makes the new, empty file of a copy, and fails where a file of the name is there. On Linux and
/// macOS it is made with the mode 0600, readable and writable by its owner alone from its making,
/// whatever the umask; on Windows it takes the rights of the folder it is made in. This function
/// holds what differs between the systems.
fn made_for_its_owner(into: &Path) -> io::Result<std::fs::File> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open.mode(0o600);
    }
    open.open(into)
}

/// The copy into a file that [`backup`] made, and what it wrote.
fn copy(
    connection: &Connection,
    file: &Path,
    named: &str,
    into: &Path,
) -> Result<Backup, NotCopied> {
    // The copy is synced as the store's own commits are, before it is moved onto its name.
    connection
        .pragma_update(None, "synchronous", "FULL")
        .map_err(|error| NotCopied::Store(failed(file, error)))?;
    super::flushed(connection).map_err(|error| NotCopied::Store(failed(file, error)))?;
    connection
        .execute("VACUUM INTO ?1", [named])
        .map_err(|error| NotCopied::Store(failed(file, error)))?;
    let bytes = std::fs::metadata(into).map_err(NotCopied::Io)?.len();
    let copied = reading(into).map_err(NotCopied::Store)?;
    let schema = version(&copied, into).map_err(NotCopied::Store)?;
    Ok(Backup { bytes, schema })
}

/// How far a check reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    /// `PRAGMA quick_check`: the pages and the rows, without the indexes against the tables. The
    /// opening runs it where the last writer did not stop cleanly.
    Quick,
    /// `PRAGMA integrity_check`, and the rules of the schema besides: every event at a change that
    /// the store made, no change after the last, the counts of the store those of its rows, every
    /// check a check of its change.
    Full,
}

/// What a check found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Integrity {
    /// The version of the schema.
    pub schema: u32,
    /// The counts of the store.
    pub counts: Counts,
    /// What is wrong, as SQLite and the rules of the schema say it. Empty where nothing is.
    pub problems: Vec<String>,
}

/// Checks the database of a file, on a connection that writes nothing, in one transaction of
/// reading, and leaves the folder of the file as it found it (`checking`). What the check finds
/// wrong is in [`Integrity::problems`]; an error says that the file could not be checked at all.
pub fn check(file: &Path, depth: Depth) -> Result<Integrity, StoreError> {
    let connection = checking(file)?;
    connection
        .execute_batch("BEGIN")
        .map_err(|error| failed(file, error))?;
    let found = checked(&connection, file, depth);
    let _ = connection.execute_batch("COMMIT");
    found
}

/// [`check`] inside its transaction.
fn checked(connection: &Connection, file: &Path, depth: Depth) -> Result<Integrity, StoreError> {
    let schema = version(connection, file)?;
    let pragma = match depth {
        Depth::Quick => "quick_check",
        Depth::Full => "integrity_check",
    };
    // SQLite says each problem on a line, several lines to a row, under a line that names the
    // database, and `ok` alone where it finds none. A file that it finds damaged may stop the
    // check, or a read of the rules, with an error: that is one more problem of the file, and
    // what was found before it stays.
    let mut problems = Vec::new();
    let ran = connection.pragma_query(None, pragma, |row| {
        let found: String = row.get(0)?;
        problems.extend(
            found
                .lines()
                .filter(|line| !line.starts_with("*** in database "))
                .map(str::to_owned),
        );
        Ok(())
    });
    if problems == ["ok"] {
        problems.clear();
    }
    if let Err(error) = ran {
        problems.push(format!(
            "SQLite stopped its check: {}",
            cause(&failed(file, error))
        ));
    }
    if depth == Depth::Full
        && let Err(error) = rules(connection, &mut problems)
    {
        problems.push(format!(
            "the rules of the schema cannot be read: {}",
            cause(&failed(file, error))
        ));
    }
    let counts = read::counts(connection).unwrap_or_else(|error| {
        problems.push(format!(
            "the counts of the store cannot be read: {}",
            cause(&error)
        ));
        Counts::default()
    });
    Ok(Integrity {
        schema,
        counts,
        problems,
    })
}

/// The rules of Hive's schema that SQLite does not hold by itself, each broken one as a problem:
/// one row of the store, the changes numbered from 1 to the last without a gap, every row that
/// names a change at a change that the store made, the counts of the events that the store holds
/// and of those it keeps unread as its row states them, and the check of every change whose
/// event the store holds made from the change before it and the text of that event.
fn rules(connection: &Connection, problems: &mut Vec<String>) -> rusqlite::Result<()> {
    let rows: i64 = connection.query_row("SELECT count(*) FROM store", [], |row| row.get(0))?;
    if rows != 1 {
        problems.push(format!(
            "the table store holds {rows} rows, where it holds one"
        ));
        return Ok(());
    }
    let (id, last, held, unread): (Vec<u8>, i64, i64, i64) = connection.query_row(
        "SELECT id, last, held, unread FROM store WHERE one = 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    let (events, kept_unread): (i64, i64) = connection.query_row(
        "SELECT count(*), coalesce(sum(unread), 0) FROM events",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if held != events {
        problems.push(format!(
            "the store states that it holds {held} events, and the table events holds {events}"
        ));
    }
    if unread != kept_unread {
        problems.push(format!(
            "the store states that it keeps {unread} events unread, and the table events marks {kept_unread}"
        ));
    }
    let (count, least, most): (i64, i64, i64) = connection.query_row(
        "SELECT count(*), coalesce(min(change), 0), coalesce(max(change), 0) FROM changes",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    if most > last {
        problems.push(format!(
            "the change {most} comes after the last change of the store, {last}"
        ));
    } else if most < last {
        problems.push(format!(
            "the last change of the store is {last}, and the table changes ends at {most}"
        ));
    }
    if count != most || (count > 0 && least != 1) {
        problems.push(format!(
            "the changes have a gap: {count} changes from {least} to {most}"
        ));
    }
    let mut broken = connection.prepare("PRAGMA foreign_key_check")?;
    let mut rows = broken.query([])?;
    while let Some(row) = rows.next()? {
        let table: String = row.get(0)?;
        let at: Option<i64> = row.get(1)?;
        let parent: String = row.get(2)?;
        problems.push(format!(
            "the row {} of the table {table} names a row of {parent} that is not there",
            at.map_or_else(|| "without a rowid".to_owned(), |at| at.to_string())
        ));
    }
    let mut texts = connection.prepare(
        r#"SELECT e.change, e.text, c."check", b."check" FROM events e JOIN changes c ON c.change = e.change LEFT JOIN changes b ON b.change = e.change - 1 ORDER BY e.change"#,
    )?;
    let mut rows = texts.query([])?;
    while let Some(row) = rows.next()? {
        let change: i64 = row.get(0)?;
        let text: String = row.get(1)?;
        let check: i64 = row.get(2)?;
        let before = match (change, row.get::<_, Option<i64>>(3)?) {
            (1, _) => id.clone(),
            (_, Some(before)) => u32::try_from(before)
                .unwrap_or_default()
                .to_be_bytes()
                .to_vec(),
            // The change before is missing, which the rule of the gap names.
            (_, None) => continue,
        };
        if i64::from(append::check_of(&before, &text)) != check {
            problems.push(format!(
                "the check of the change {change} is not the check of its event: the text of the event or the check changed after the append"
            ));
        }
    }
    Ok(())
}

/// What an error of a store says, without the words that begin every error of a store.
pub fn cause(error: &StoreError) -> String {
    std::error::Error::source(error).map_or_else(|| error.to_string(), ToString::to_string)
}

/// A connection that only reads the database of a file, with no wait for a lock, once the file is
/// known to be a store of Hive.
fn reading(file: &Path) -> Result<Connection, StoreError> {
    opened(file, OpenFlags::SQLITE_OPEN_READ_ONLY)
}

/// The connection of a check, which writes nothing of its own and leaves the folder of the file as
/// it found it, once the file is known to be a store of Hive. A connection of SQLite to a database in the
/// journal of write-ahead makes the journal and its index beside the file, `<file>-wal` and
/// `<file>-shm`, where they are missing, and only the last connection of the database to close
/// removes them, which a connection that only reads cannot do. The last to close copies the
/// journal into the file first, so a connection that may write is opened only where no journal
/// is there to copy.
///
/// - Where the journal is beside the file, a writer holds the store open, or held it until a
///   moment ago, or one stopped without a close and left it for the next opening. The check reads
///   on a connection that only reads, and the journal and its index stay, as the writer's. Of a
///   daemon that closed after the look, the check makes them again and leaves them, and the next
///   opening of the store takes them over.
/// - Where the file is a symbolic link, the check reads on a connection that only reads too.
///   SQLite on Linux and macOS follows the link and keeps the journal beside the file it leads
///   to; on Windows it keeps it beside the link. A look beside the one could miss a journal
///   beside the other, and the connection that only reads is right for both, as it leaves at
///   most the files that the next opening takes over.
/// - Where neither is so, no connection had the store open when the check looked. The check reads
///   on a connection that may write and writes nothing of its own (`query_only`), so that SQLite
///   removes at its close the journal and the index that it made, as it does at the close of the
///   last connection of a store. A writer that opens the store meanwhile and still holds it at
///   that close holds them then, and they stay, as its own.
/// - The check copies a journal into the file only where it is the last connection to close: a
///   writer opened the store after the look, committed and stopped without a close before the
///   check closed. The close of the check then copies what that writer left into the file and
///   removes the journal, as the next opening of the store would. Its connection then flushes as
///   the store's own do: `synchronous` is FULL, and on macOS the drive flushes its cache too, from
///   the one place that names its flags (`super::flushed`), so that a loss of power after the
///   close loses no commit of that writer.
fn checking(file: &Path) -> Result<Connection, StoreError> {
    let linked = std::fs::symlink_metadata(file).is_ok_and(|found| found.file_type().is_symlink());
    let mut journal = file.as_os_str().to_owned();
    journal.push("-wal");
    match std::fs::symlink_metadata(PathBuf::from(journal)) {
        Err(error) if !linked && error.kind() == io::ErrorKind::NotFound => {
            opened(file, OpenFlags::SQLITE_OPEN_READ_WRITE)
        }
        _ => reading(file),
    }
}

/// A connection to the database of a file, opened with `flags`, with no wait for a lock, once the
/// file is known to be a store of Hive. A connection that may write is set to write nothing of
/// its own, and to sync as the store's own connections do, since its close may copy a journal
/// into the file ([`checking`]).
fn opened(file: &Path, flags: OpenFlags) -> Result<Connection, StoreError> {
    if !file.is_file() {
        return Err(StoreError::new(format!(
            "there is no database at {}",
            file.display()
        )));
    }
    let connection = Connection::open_with_flags(file, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|error| failed(file, error))?;
    // rusqlite waits five seconds for a lock by default, which would be a wait for real time.
    connection
        .busy_timeout(Duration::ZERO)
        .map_err(|error| failed(file, error))?;
    if flags.contains(OpenFlags::SQLITE_OPEN_READ_WRITE) {
        connection
            .execute_batch("PRAGMA query_only = ON; PRAGMA synchronous = FULL;")
            .map_err(|error| failed(file, error))?;
        super::flushed(&connection).map_err(|error| failed(file, error))?;
    }
    let application: i32 = connection
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .map_err(|error| failed(file, error))?;
    if application != schema::APPLICATION_ID {
        return Err(StoreError::new(format!(
            "{} is no store of Hive: its application id is {application:#x}",
            file.display()
        )));
    }
    Ok(connection)
}

/// The version of the schema of a file.
fn version(connection: &Connection, file: &Path) -> Result<u32, StoreError> {
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| failed(file, error))?;
    u32::try_from(version).map_err(|_| {
        StoreError::new(format!(
            "{} states the version {version} of its schema, which no Hive writes",
            file.display()
        ))
    })
}

/// An error of SQLite on a file, said with the file: one that holds no database, a damaged one,
/// and one that another program holds a lock of are named as such.
fn failed(file: &Path, error: rusqlite::Error) -> StoreError {
    let file = file.display();
    match error.sqlite_error_code() {
        Some(ErrorCode::NotADatabase) => StoreError::new(format!("{file} holds no database")),
        Some(ErrorCode::DatabaseCorrupt) => StoreError::new(format!("{file} is damaged: {error}")),
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => StoreError::new(format!(
            "{file} is held by another program for a moment, and a backup and a check wait for no lock: try again"
        )),
        _ => StoreError::new(format!("{file}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use rusqlite::{Connection, params};

    use super::{Depth, NotCopied, backup, check, checking, reading};
    use crate::sqlite::local::Roots;
    use crate::sqlite::{FILE, SqliteStore, append, schema};

    /// The texts of the events that a store of these tests holds, which no build reads.
    const TEXTS: [&str; 3] = [r#"{"n":1}"#, r#"{"n":2}"#, r#"{"n":3}"#];

    /// The draw that makes the id of a store.
    fn made() -> Draw {
        draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(7))
            .expect("a seeded source never fails")
    }

    /// A closed store in a home, which holds the three events of [`TEXTS`] at the changes 1 to 3,
    /// each kept unread, written as the append writes them: the file.
    fn store_in(home: &Home) -> PathBuf {
        let opened = SqliteStore::open(
            home.folder(),
            made(),
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .expect("a store opens in a home of the kit");
        opened.store.close().expect("a store closes");
        let file = home.folder().join(FILE);
        let connection = Connection::open(&file).expect("the file opens");
        let id: Vec<u8> = connection
            .query_row("SELECT id FROM store WHERE one = 1", [], |row| row.get(0))
            .expect("the store has its row");
        let mut before = id;
        for (at, text) in (1_i64..).zip(TEXTS) {
            let check = append::check_of(&before, text);
            connection
                .execute(
                    r#"INSERT INTO changes (change, "check") VALUES (?1, ?2)"#,
                    params![at, check],
                )
                .expect("a change is written");
            connection
                .execute(
                    "INSERT INTO events (change, id, first, unread, text) VALUES (?1, ?2, ?1, 1, ?3)",
                    params![at, [u8::try_from(at).expect("a small change"); 16], text],
                )
                .expect("an event is written");
            before = check.to_be_bytes().to_vec();
        }
        connection
            .execute("UPDATE store SET last = 3, held = 3, unread = 3", [])
            .expect("the row of the store is written");
        file
    }

    /// What a full check finds in the store of [`store_in`] after the SQL of a test ran on it.
    fn problems_after(sql: &str) -> Vec<String> {
        let home = Home::new("db-check").expect("a home of the kit");
        let file = store_in(&home);
        let connection = Connection::open(&file).expect("the file opens");
        connection
            .execute_batch(&format!("PRAGMA foreign_keys = OFF; {sql}"))
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
        drop(connection);
        check(&file, Depth::Full)
            .unwrap_or_else(|error| panic!("the file after {sql} is not checked: {error}"))
            .problems
    }

    #[test]
    fn a_full_check_of_a_store_that_keeps_every_rule_finds_nothing_wrong() {
        let home = Home::new("db-check").expect("a home of the kit");
        let file = store_in(&home);
        for depth in [Depth::Quick, Depth::Full] {
            let found = check(&file, depth).expect("the store is checked");
            assert_eq!(found.problems, Vec::<String>::new(), "{depth:?}");
            assert_eq!(found.schema, schema::known(), "{depth:?}");
            assert_eq!(
                (found.counts.held, found.counts.unread),
                (3, 3),
                "{depth:?}"
            );
        }
    }

    #[test]
    fn a_full_check_names_each_rule_of_the_schema_that_a_file_breaks() {
        let broken: [(&str, &[&str]); 8] = [
            (
                "UPDATE store SET last = 2",
                &["the change 3 comes after the last change of the store, 2"],
            ),
            (
                "UPDATE store SET last = 4",
                &["the last change of the store is 4, and the table changes ends at 3"],
            ),
            (
                "DELETE FROM events WHERE change = 2; DELETE FROM changes WHERE change = 2; UPDATE store SET held = 2, unread = 2",
                &["the changes have a gap: 2 changes from 1 to 3"],
            ),
            (
                "INSERT INTO pruned (at, least) VALUES (9, 1)",
                &["the row 9 of the table pruned names a row of changes that is not there"],
            ),
            (
                r#"UPDATE events SET text = '{"n":5}' WHERE change = 2"#,
                &[
                    "the check of the change 2 is not the check of its event: the text of the event or the check changed after the append",
                ],
            ),
            (
                "UPDATE store SET held = 5",
                &["the store states that it holds 5 events, and the table events holds 3"],
            ),
            (
                "UPDATE store SET unread = 0",
                &["the store states that it keeps 0 events unread, and the table events marks 3"],
            ),
            (
                "DELETE FROM store",
                &[
                    "the table store holds 0 rows, where it holds one",
                    "the counts of the store cannot be read: Query returned no rows",
                ],
            ),
        ];
        for (sql, expected) in broken {
            assert_eq!(problems_after(sql), expected.to_vec(), "{sql}");
        }
    }

    #[test]
    fn a_quick_check_reads_the_pages_and_not_the_rules_of_the_schema() {
        let home = Home::new("db-check").expect("a home of the kit");
        let file = store_in(&home);
        let connection = Connection::open(&file).expect("the file opens");
        connection
            .execute("UPDATE store SET last = 2", [])
            .expect("the row of the store is written");
        drop(connection);
        let quick = check(&file, Depth::Quick).expect("the store is checked");
        let full = check(&file, Depth::Full).expect("the store is checked");
        assert!(quick.problems.is_empty(), "{:?}", quick.problems);
        assert_eq!(full.problems.len(), 1, "{:?}", full.problems);
    }

    #[test]
    fn a_backup_is_the_store_with_its_id_its_events_and_its_counts() {
        let home = Home::new("db-backup").expect("a home of the kit");
        let file = store_in(&home);
        let into = home.folder().join("copy.db");
        let copied = backup(&file, &into).expect("the store is copied");
        assert_eq!(copied.schema, schema::known());
        assert_eq!(
            copied.bytes,
            std::fs::metadata(&into).expect("the copy is there").len()
        );
        let found = check(&into, Depth::Full).expect("the copy is checked");
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert_eq!((found.counts.held, found.counts.unread), (3, 3));
        let id_of = |file: &Path| -> Vec<u8> {
            Connection::open(file)
                .expect("the file opens")
                .query_row("SELECT id FROM store WHERE one = 1", [], |row| row.get(0))
                .expect("the store has its row")
        };
        assert_eq!(id_of(&into), id_of(&file));
        let texts: Vec<String> = Connection::open(&into)
            .expect("the copy opens")
            .prepare("SELECT text FROM events ORDER BY change")
            .and_then(|mut texts| texts.query_map([], |row| row.get(0))?.collect())
            .expect("the events of the copy are read");
        assert_eq!(texts, TEXTS);
    }

    #[test]
    fn a_backup_into_a_name_that_is_taken_writes_nothing() {
        let home = Home::new("db-backup").expect("a home of the kit");
        let file = store_in(&home);
        let into = home.folder().join("taken.db");
        std::fs::write(&into, b"a file of another program").expect("the file is written");
        let refused = backup(&file, &into);
        assert!(
            matches!(&refused, Err(NotCopied::Exists(path)) if *path == into),
            "{refused:?}"
        );
        assert_eq!(
            std::fs::read(&into).expect("the file is there"),
            b"a file of another program"
        );
    }

    /// How a connection syncs: `synchronous`, `fullfsync` and `checkpoint_fullfsync`, as it reads
    /// them back.
    fn syncs(connection: &Connection) -> (i64, i64, i64) {
        let number = |pragma: &str| -> i64 {
            connection
                .pragma_query_value(None, pragma, |row| row.get(0))
                .unwrap_or_else(|error| panic!("PRAGMA {pragma}: {error}"))
        };
        (
            number("synchronous"),
            number("fullfsync"),
            number("checkpoint_fullfsync"),
        )
    }

    /// The close of a check that may write copies into the file the journal of a writer that
    /// opened the store after the look and stopped without a close (`checking`), so its
    /// connection syncs as the store's writer does: `synchronous` FULL, and on macOS the flush of
    /// the drive at a commit and at a copy of the journal. This holds on every system the settings
    /// that it reads back, and on macOS the flags of the drive. The temporary storage is the
    /// writer's own: in memory on its connection (`temp_store` MEMORY), and the default of SQLite
    /// on the check's and on the one that a backup copies on (`reading`), which open no savepoint,
    /// so the setting would gain them nothing.
    #[test]
    fn the_connection_of_a_check_that_may_write_syncs_as_the_store_does() {
        let home = Home::new("db-check").expect("a home of the kit");
        let opened = SqliteStore::open(
            home.folder(),
            made(),
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .expect("a store opens in a home of the kit");
        let store = syncs(&opened.store.connection);
        let temporary = |connection: &Connection| -> i64 {
            connection
                .pragma_query_value(None, "temp_store", |row| row.get(0))
                .unwrap_or_else(|error| panic!("PRAGMA temp_store: {error}"))
        };
        let writer = temporary(&opened.store.connection);
        opened.store.close().expect("a store closes");
        let file = home.folder().join(FILE);
        let connection = checking(&file).expect("the check opens the store");
        // After the check's: a connection that only reads leaves the journal that it made, and
        // the check would then only read.
        let backup = temporary(&reading(&file).expect("the connection of a backup opens"));
        assert!(
            !connection
                .is_readonly("main")
                .expect("the connection says whether it only reads"),
            "with no journal beside a closed store, the check opens a connection that may write"
        );
        assert_eq!(
            syncs(&connection),
            store,
            "the check syncs as the store's writer does (synchronous, fullfsync, checkpoint_fullfsync)"
        );
        /// The number of `synchronous` for FULL.
        const FULL: i64 = 2;
        let macos = i64::from(cfg!(target_os = "macos"));
        assert_eq!(
            store,
            (FULL, macos, macos),
            "the writer syncs each commit, and on macOS the drive flushes its cache too"
        );
        /// The number of `temp_store` for the default of SQLite.
        const DEFAULT: i64 = 0;
        /// The number of `temp_store` for MEMORY.
        const MEMORY: i64 = 2;
        assert_eq!(
            (writer, temporary(&connection), backup),
            (MEMORY, DEFAULT, DEFAULT),
            "the writer keeps its temporary storage in memory, and the check and a backup keep \
             the default (0 is DEFAULT, 1 FILE, 2 MEMORY)"
        );
    }

    #[test]
    fn a_check_or_a_backup_of_a_file_that_is_no_store_says_what_the_file_is() {
        let home = Home::new("db-check").expect("a home of the kit");
        let missing = home.folder().join("missing.db");
        let text = home.folder().join("text.db");
        std::fs::write(&text, "a page of text, and no database ".repeat(64))
            .expect("the file is written");
        let said = |file: &Path| match check(file, Depth::Full) {
            Ok(found) => panic!("{} is checked as a store: {found:?}", file.display()),
            Err(error) => error.to_string(),
        };
        assert!(
            said(&missing).ends_with(&format!("there is no database at {}", missing.display())),
            "{}",
            said(&missing)
        );
        assert!(
            said(&text).ends_with(" holds no database"),
            "{}",
            said(&text)
        );
        let into = home.folder().join("copy.db");
        assert!(matches!(backup(&text, &into), Err(NotCopied::Store(_))));
        assert!(!into.exists(), "a backup that failed left its file");
    }

    /// D16, point 3: a backup holds the log and not the bodies. In a home restored from it alone,
    /// a body whose row the copy holds and whose file is not there reads as an error of the store
    /// that names the reference, never as a body, nor as an unknown or removed one.
    #[test]
    fn a_body_of_a_home_restored_from_a_backup_is_an_error_that_names_it() {
        use crate::blobs::clean;
        use crate::contract::{BlobError, Blobs};

        let home = Home::new("backup-bodies").expect("a home of the kit");
        let mut store = SqliteStore::open(
            home.folder(),
            made(),
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .expect("a store opens")
        .store;
        let body = store
            .put(clean::passed(b"a body that no backup holds"))
            .expect("a body is put");
        let restored = Home::new("backup-bodies-restored").expect("a home of the kit");
        backup(&home.folder().join(FILE), &restored.folder().join(FILE))
            .expect("the store is copied");
        store.close().expect("the store closes");
        let copy = SqliteStore::open(
            restored.folder(),
            made(),
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .expect("the copy opens")
        .store;
        match Blobs::get(&copy, &body) {
            Err(BlobError::Store(error)) => assert!(
                error.to_string().contains(body.as_str()) && error.to_string().contains("missing"),
                "the error does not name the reference and its missing file: {error}"
            ),
            other => panic!("a body that the backup does not hold reads as {other:?}"),
        }
        copy.close().expect("the copy closes");
    }

    /// The variable that names the home of [`a_copy_child`]: its store is copied into
    /// `a copy` beside it.
    const COPY_CHILD: &str = "HIVE_BACKUP_COPY_CHILD";

    /// The child of the test below, which copies the store of the home that [`COPY_CHILD`] names.
    /// Run without the variable, it does nothing.
    #[test]
    #[ignore = "the child of the test of the mode of a copy, which that test starts"]
    fn a_copy_child() {
        let Some(home) = std::env::var_os(COPY_CHILD) else {
            return;
        };
        let home = PathBuf::from(home);
        backup(&home.join(FILE), &home.join("a copy")).expect("the store is copied");
    }

    /// D13: on Linux and macOS the copy of a backup is readable and writable by its owner alone
    /// from its making, under the umask 022 and under 000. Each copy is made by a child of this
    /// test executable started by a shell that sets the umask, through the kit's process layer.
    #[cfg(unix)]
    #[test]
    fn the_copy_of_a_backup_is_its_owners_alone_whatever_the_umask() {
        use std::os::unix::fs::PermissionsExt as _;
        use std::process::{Command, Stdio};
        use std::time::Duration;

        use hive_testkit::runner::process::{Ended, Group};

        for umask in ["022", "000"] {
            let home = Home::new("backup-mode").expect("a home of the kit");
            store_in(&home);
            let executable = std::env::current_exe().expect("the path of the test executable");
            let mut command = Command::new("sh");
            command
                .args([
                    "-c",
                    r#"umask "$0" && exec "$1" sqlite::backup::tests::a_copy_child --exact --ignored"#,
                    umask,
                ])
                .arg(&executable)
                .env(COPY_CHILD, home.folder());
            let mut group = Group::new();
            let place = group
                .start_with("copy", command, Stdio::null(), Stdio::null())
                .expect("the child starts");
            let ended = group
                .end(place, Duration::from_secs(60))
                .expect("the child ends");
            assert_eq!(ended, Ended::Exit(0), "the child under the umask {umask}");
            assert!(group.left().is_empty(), "the child left processes that run");
            let mode = std::fs::metadata(home.folder().join("a copy"))
                .expect("the copy is there")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(
                mode, 0o600,
                "the mode of a copy under the umask {umask} is {mode:o}"
            );
        }
    }
}
