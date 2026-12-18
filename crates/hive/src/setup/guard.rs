//! An older binary never takes the place of a newer one over a database that the newer one wrote.
//!
//! Before setup puts its binary in place, it reads the version of the schema of `<home>/hive.db`
//! and compares it with the versions that this build knows (`hive_store::sqlite::schema::known`).
//! Where the journal of write-ahead beside the file (`hive.db-wal`) is missing or empty, the file
//! holds every change, and the guard reads the version from its header, where SQLite keeps the
//! user version that the store sets, without opening it as a database: a connection to a database
//! of the journal of write-ahead leaves the files `-wal` and `-shm` beside it, even one that
//! only reads, and setup that refuses changes nothing. Where the journal holds changes, as while
//! the daemon runs, the guard reads the version through the journal with the store's own check,
//! which opens the file only to read (`hive_store::sqlite::backup::check` with `Depth::Quick`);
//! where that check cannot read it, the guard reads the header after all, so a failing check never
//! lets an older binary through by itself. A file of a newer schema stops setup before it changes
//! anything, with the store's own message
//! (`hive_store::sqlite::schema::NotTaken::Newer`), and setup ends with 1. A home without a
//! database, and a database that this build knows, pass. A file that neither the check nor the
//! header reads is no reason to stop: the daemon's own opening judges it.
//!
//! The daemon refuses such a file as well, at its opening (block B08). This guard is what keeps
//! the newer binary in place, so that the person still has the Hive that reads their database.

use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use hive_store::sqlite::FILE;
use hive_store::sqlite::backup::{Depth, check};
use hive_store::sqlite::schema::{self, NotTaken};

/// The first bytes of every file of SQLite.
const MARK: &[u8; 16] = b"SQLite format 3\0";

/// Where the header of a file of SQLite keeps the user version, a signed number of four bytes,
/// the most significant first.
const USER_VERSION: usize = 60;

/// The ending of the journal of write-ahead beside a database.
const JOURNAL: &str = "-wal";

/// What the guard found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Guarded {
    /// No database, or one that this build knows: setup goes on.
    Pass,
    /// A database of a newer schema: setup changes nothing.
    Newer(NotTaken),
}

/// Judges the home's database for this build.
pub fn judge(home: &Path) -> Guarded {
    let file = home.join(FILE);
    if !file.is_file() {
        return Guarded::Pass;
    }
    let known = schema::known();
    let found = if journal_is_empty(&file) {
        from_header(&file)
    } else {
        check(&file, Depth::Quick)
            .ok()
            .map(|found| found.schema)
            .or_else(|| from_header(&file))
    };
    match found {
        Some(found) if found > known => Guarded::Newer(NotTaken::Newer { found, known }),
        _ => Guarded::Pass,
    }
}

/// Whether the journal of write-ahead beside `file` holds no change: it is missing or empty.
fn journal_is_empty(file: &Path) -> bool {
    let mut journal = PathBuf::from(file).into_os_string();
    journal.push(JOURNAL);
    fs::metadata(journal).map_or(true, |journal| journal.len() == 0)
}

/// The version of the schema in the header of a file of SQLite, or `None` where the file is no
/// such file or states a version that no Hive writes.
fn from_header(file: &Path) -> Option<u32> {
    let mut header = [0_u8; USER_VERSION + 4];
    File::open(file).ok()?.read_exact(&mut header).ok()?;
    if !header.starts_with(MARK) {
        return None;
    }
    let mut version = [0_u8; 4];
    version.copy_from_slice(&header[USER_VERSION..]);
    u32::try_from(i32::from_be_bytes(version)).ok()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_store::sqlite::SqliteStore;
    use hive_store::sqlite::local::Roots;
    use hive_store::sqlite::moving::Pause;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// Makes the store of a home, as this build makes it, and closes it.
    fn store_in(home: &Path) {
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(3))
            .expect("a seeded source never fails");
        SqliteStore::open(home, made, &Roots::default(), Pause::none())
            .unwrap_or_else(|error| panic!("the store of {} opens: {error}", home.display()))
            .store
            .close()
            .expect("the store closes");
    }

    #[test]
    fn a_store_that_is_held_open_passes() {
        let home = Home::new("setup-guard-open").expect("a folder of the test");
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(4))
            .expect("a seeded source never fails");
        let opened = SqliteStore::open(home.folder(), made, &Roots::default(), Pause::none())
            .unwrap_or_else(|error| panic!("the store opens: {error}"));
        assert_eq!(judge(home.folder()), Guarded::Pass);
        opened.store.close().expect("the store closes");
    }

    /// Writes the version of the schema into the header of a closed database: the four bytes of
    /// the user version at byte 60 of the file, as SQLite keeps them.
    fn set_schema(file: &Path, version: u32) {
        let mut bytes = fs::read(file).expect("the database reads");
        bytes[60..64].copy_from_slice(&version.to_be_bytes());
        fs::write(file, bytes).expect("the database is written");
    }

    #[test]
    fn a_home_without_a_database_passes() {
        let home = Home::new("setup-guard-none").expect("a folder of the test");
        assert_eq!(judge(home.folder()), Guarded::Pass);
        assert_eq!(judge(&home.folder().join("missing")), Guarded::Pass);
    }

    #[test]
    fn a_database_of_this_build_passes() {
        let home = Home::new("setup-guard-this").expect("a folder of the test");
        store_in(home.folder());
        assert_eq!(judge(home.folder()), Guarded::Pass);
        fs::write(home.folder().join(FILE), b"no database").expect("a file is written");
        assert_eq!(
            judge(home.folder()),
            Guarded::Pass,
            "a file that does not read is the daemon's to judge"
        );
    }

    #[test]
    fn a_newer_schema_refuses_with_the_stores_message() {
        let home = Home::new("setup-guard-newer").expect("a folder of the test");
        store_in(home.folder());
        let newer = schema::known() + 1;
        set_schema(&home.folder().join(FILE), newer);
        let before = fs::read(home.folder().join(FILE)).expect("it reads");
        let listed = names(home.folder());
        let judged = judge(home.folder());
        let expected = NotTaken::Newer {
            found: newer,
            known: schema::known(),
        };
        assert_eq!(judged, Guarded::Newer(expected));
        assert!(
            expected.to_string().contains("newer Hive"),
            "the store's message says why: {expected}"
        );
        assert_eq!(
            fs::read(home.folder().join(FILE)).expect("it reads"),
            before,
            "the guard only reads"
        );
        assert_eq!(
            names(home.folder()),
            listed,
            "and leaves no journal beside the database"
        );
        // A journal that holds changes, as beside the store of a daemon that runs, sends the guard
        // through the store's check, which reads the version through the journal.
        let mut journal = home.folder().join(FILE).into_os_string();
        journal.push(JOURNAL);
        fs::write(&journal, [0_u8; 64]).expect("a journal of 64 bytes is written");
        assert_eq!(
            judge(home.folder()),
            Guarded::Newer(expected),
            "a journal beside the database is read through"
        );
        // A file that the store's check refuses, here for an application id that is not Hive's,
        // is read from its header after all, and the newer version still stops setup.
        let mut bytes = fs::read(home.folder().join(FILE)).expect("it reads");
        bytes[68..72].copy_from_slice(&[0; 4]);
        fs::write(home.folder().join(FILE), bytes).expect("the database is written");
        assert!(
            check(&home.folder().join(FILE), Depth::Quick).is_err(),
            "the store's check refuses the file"
        );
        assert_eq!(
            judge(home.folder()),
            Guarded::Newer(expected),
            "a file that the check refuses is read from its header"
        );
    }

    /// The names in a folder.
    fn names(folder: &Path) -> Vec<std::ffi::OsString> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .expect("the folder lists")
            .map(|entry| entry.expect("an entry lists").file_name())
            .collect();
        names.sort();
        names
    }
}
