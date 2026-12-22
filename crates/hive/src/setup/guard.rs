//! An older binary never takes the place of a newer one over a database that the newer one wrote.
//!
//! Before setup puts its binary in place, it reads the version of the schema of `<home>/hive.db`
//! and compares it with the versions that this build knows (`hive_store::sqlite::schema::known`).
//! Where the journal of write-ahead beside the file (`hive.db-wal`) is missing or empty, the file
//! holds every change, and the guard reads the version from its header, where SQLite keeps the
//! user version that the store sets, without opening it as a database: a connection to a database
//! of the journal of write-ahead leaves the files `-wal` and `-shm` beside it, even one that
//! only reads, and setup that refuses changes nothing. Where the journal holds changes, as while
//! the daemon runs, or may hold them, as where it cannot be looked at or the file is a symbolic
//! link, the guard reads the version through the journal with the store's own check, which opens
//! the file only to read (`hive_store::sqlite::backup::check` with `Depth::Quick`). Where that
//! check cannot read it, as on a lock that another program holds, the header holds only the
//! version of the last checkpoint, and a newer migration may sit in the journal above it: a header
//! above this build's version still stops setup as a newer schema, and any other stops it as one
//! that cannot be read. A file of a newer schema stops setup before it changes anything, with the
//! store's own message (`hive_store::sqlite::schema::NotTaken::Newer`), and setup ends with 1. A
//! home without a database, and a database that this build knows, pass, and so does a file of no
//! bytes beside an empty journal, which SQLite takes for a database that holds nothing yet. Only a
//! name that is not there is no database: a file whose version neither the check nor the header
//! gives, and a name that cannot be looked at, stop setup as well, with words that name the file
//! and say why: nothing then shows that no newer Hive wrote it, and an older binary put in its
//! place could not be taken back.
//!
//! The daemon refuses such a file as well, at its opening (block B08). This guard is what keeps
//! the newer binary in place, so that the person still has the Hive that reads their database.

use std::fs::{self, File};
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};

use hive_store::sqlite::FILE;
use hive_store::sqlite::backup::{Depth, check};
use hive_store::sqlite::schema::{self, NotTaken};

/// The first bytes of every file of SQLite.
const MARK: &[u8; 16] = b"SQLite format 3\0";

/// Where the header of a file of SQLite keeps the user version, a signed number of four bytes,
/// the most significant first.
const USER_VERSION: usize = 60;

/// Where that header keeps the application id, in the same form.
const APPLICATION: usize = 68;

/// The ending of the journal of write-ahead beside a database.
const JOURNAL: &str = "-wal";

/// What the guard found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Guarded {
    /// No database, or one that this build knows: setup goes on.
    Pass,
    /// A database of a newer schema: setup changes nothing.
    Newer(NotTaken),
    /// A database whose version of the schema cannot be read: setup changes nothing. The words
    /// name the file and say why.
    Unread(String),
}

/// Judges the home's database for this build.
pub fn judge(home: &Path) -> Guarded {
    let file = home.join(FILE);
    let known = schema::known();
    let found = match fs::symlink_metadata(&file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Guarded::Pass,
        Err(error) => Err(format!("it cannot be looked at: {error}")),
        // A link is read through the store's check, as the check reads it: SQLite on Linux and
        // macOS keeps the journal beside the file that the link leads to, where the guard does
        // not look.
        Ok(found) if !found.file_type().is_symlink() && journal_is_empty(&file) => {
            if found.is_file() && found.len() == 0 {
                return Guarded::Pass;
            }
            from_header(&file)
        }
        Ok(_) => check(&file, Depth::Quick)
            .map(|found| found.schema)
            .or_else(|checked| match from_header(&file) {
                // The header holds the version of the last checkpoint, and the journal only
                // what came after it, so a header above this build's version stops setup.
                Ok(found) if found > known => Ok(found),
                Ok(found) => Err(format!(
                    "the store's check cannot read it through its journal ({checked}), and the header's version {found} may be older than the journal's"
                )),
                Err(header) => Err(format!(
                    "the store's check cannot read it through its journal ({checked}), and {header}"
                )),
            }),
    };
    match found {
        Ok(found) if found > known => Guarded::Newer(NotTaken::Newer { found, known }),
        Ok(_) => Guarded::Pass,
        Err(why) => Guarded::Unread(format!(
            "the version of the schema of {} cannot be read: {why}",
            file.display()
        )),
    }
}

/// Whether `file` is a database of Hive, by the application id that the store gives it. The id is
/// read from the header, and where that holds none yet, from the journal: a store that was never
/// closed has it there alone. The files are read as they lie and not through SQLite, which would
/// make files beside the database of another program. What does not read is none of Hive.
pub fn is_of_hive(file: &Path) -> bool {
    let mut header = [0_u8; APPLICATION + 4];
    if !File::open(file)
        .and_then(|mut file| file.read_exact(&mut header))
        .is_ok_and(|()| header.starts_with(MARK))
    {
        return false;
    }
    match application(&header) {
        Some(0) => {
            // Beside the file, or, on Linux and macOS, beside what it leads to as a link.
            let target = fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
            is_journal_of_hive(&journal_of(file)) || is_journal_of_hive(&journal_of(&target))
        }
        id => id == Some(schema::APPLICATION_ID),
    }
}

/// Whether `file` is a database of Hive by its journal alone, which then must not go before it.
pub fn by_journal(file: &Path) -> bool {
    let mut header = [0_u8; APPLICATION + 4];
    File::open(file)
        .and_then(|mut file| file.read_exact(&mut header))
        .is_ok_and(|()| application(&header) == Some(0))
        && is_of_hive(file)
}

/// The journal of write-ahead beside `file`.
fn journal_of(file: &Path) -> PathBuf {
    let mut journal = file.as_os_str().to_owned();
    journal.push(JOURNAL);
    PathBuf::from(journal)
}

/// Whether `journal` is one of write-ahead that holds the first page of a database of Hive.
pub fn is_journal_of_hive(journal: &Path) -> bool {
    in_journal(journal).is_ok_and(|found| found)
}

/// The application id in the first page of a database.
fn application(page: &[u8]) -> Option<i32> {
    let id = page.get(APPLICATION..APPLICATION + 4)?;
    Some(i32::from_be_bytes(id.try_into().ok()?))
}

/// Whether a journal holds a first page with the application id of Hive. The journal
/// begins with a header of 32 bytes, with the size of a page at byte 8, and holds one frame after
/// the other: 24 bytes, with the number of the page first, and the page.
fn in_journal(journal: &Path) -> std::io::Result<bool> {
    let mut journal = File::open(journal)?;
    let mut header = [0_u8; 32];
    journal.read_exact(&mut header)?;
    let size = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
    if !(512..=65536).contains(&size) || !size.is_power_of_two() {
        return Ok(false);
    }
    let mut frame = vec![0_u8; 24 + size as usize];
    loop {
        // The end of the journal is an error, which says that no such page came.
        journal.read_exact(&mut frame)?;
        if frame.starts_with(&[0, 0, 0, 1])
            && application(&frame[24..]) == Some(schema::APPLICATION_ID)
        {
            return Ok(true);
        }
    }
}

/// Whether the journal of write-ahead beside `file` holds no change: it is missing, or a file
/// of no bytes. A journal that cannot be looked at may hold changes.
fn journal_is_empty(file: &Path) -> bool {
    match fs::metadata(journal_of(file)) {
        Ok(journal) => journal.is_file() && journal.len() == 0,
        Err(error) => error.kind() == ErrorKind::NotFound,
    }
}

/// The version of the schema in the header of a file of SQLite, or why it cannot be read: the file
/// does not open, is shorter than the header, is no file of SQLite or states a version that no
/// Hive writes.
fn from_header(file: &Path) -> Result<u32, String> {
    let mut header = [0_u8; USER_VERSION + 4];
    let mut opened = File::open(file).map_err(|error| format!("it does not open: {error}"))?;
    opened.read_exact(&mut header).map_err(|error| {
        if error.kind() == ErrorKind::UnexpectedEof {
            format!("it ends before the version in the header of SQLite, at byte {USER_VERSION}")
        } else {
            format!("its header does not read: {error}")
        }
    })?;
    if !header.starts_with(MARK) {
        return Err("it is no database of SQLite".to_owned());
    }
    let mut version = [0_u8; 4];
    version.copy_from_slice(&header[USER_VERSION..]);
    let version = i32::from_be_bytes(version);
    u32::try_from(version)
        .map_err(|_| format!("its header states the version {version}, which no Hive writes"))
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
    }

    #[test]
    fn a_database_whose_version_cannot_be_read_refuses_and_a_file_of_no_bytes_passes() {
        let home = Home::new("setup-guard-unread").expect("a folder of the test");
        let file = home.folder().join(FILE);
        // The store's check, which reads through a journal that holds changes, may leave the index
        // of shared memory beside the file, as beside the store of a daemon that runs; the header
        // alone is read with nothing written beside it.
        let unread = |why: &str, journal: bool| {
            let before = fs::read(&file).expect("it reads");
            let listed = names(home.folder());
            let Guarded::Unread(words) = judge(home.folder()) else {
                panic!("{why} refuses: {:?}", judge(home.folder()));
            };
            assert!(
                words.contains(&file.display().to_string()) && words.contains(why),
                "the words name the file and say {why:?}: {words}"
            );
            assert_eq!(
                fs::read(&file).expect("it reads"),
                before,
                "the guard only reads"
            );
            if !journal {
                assert_eq!(names(home.folder()), listed, "and writes nothing beside it");
            }
        };
        fs::write(&file, b"no database").expect("a file is written");
        unread("ends before the version", false);
        fs::write(&file, [b'x'; 100]).expect("a file is written");
        unread("no database of SQLite", false);
        fs::remove_file(&file).expect("the file is removed");
        store_in(home.folder());
        set_schema(&file, u32::MAX);
        unread("which no Hive writes", false);
        // A journal that holds changes sends the guard through the store's check first, and a file
        // that neither the check nor the header reads still refuses.
        fs::write(&file, b"no database").expect("a file is written");
        let mut journal = file.clone().into_os_string();
        journal.push(JOURNAL);
        fs::write(&journal, [0_u8; 64]).expect("a journal of 64 bytes is written");
        unread("the store's check cannot read it", true);
        // A file of no bytes beside a journal that holds changes has no header to read.
        fs::write(&file, b"").expect("a file is written");
        unread("ends before the version", true);
        // Beside an empty journal, SQLite takes a file of no bytes for a database that holds
        // nothing yet, and the store opens it as its own.
        fs::write(&journal, b"").expect("the journal is emptied");
        assert_eq!(judge(home.folder()), Guarded::Pass);
        store_in(home.folder());
        assert_eq!(judge(home.folder()), Guarded::Pass);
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

    /// Makes in `folder` a store whose journal holds a newer version than its header: the file
    /// and the journal of a store that is held open, copied as the daemon leaves them, with
    /// `newer` written into the last image of the first page in the journal and the frames sealed
    /// again with the checksums of the journal, as a newer Hive's migration that no checkpoint has
    /// copied into the file leaves it. Returns the name of the index of shared memory beside it.
    fn newer_in_journal(folder: &Path, newer: u32) -> PathBuf {
        let live = folder.join("live");
        fs::create_dir(&live).expect("a folder is made");
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(5))
            .expect("a seeded source never fails");
        let opened = SqliteStore::open(&live, made, &Roots::default(), Pause::none())
            .unwrap_or_else(|error| panic!("the store opens: {error}"));
        let beside = |file: &Path, ending: &str| {
            let mut name = file.as_os_str().to_owned();
            name.push(ending);
            PathBuf::from(name)
        };
        let file = folder.join(FILE);
        fs::copy(live.join(FILE), &file).expect("the file is copied");
        fs::copy(beside(&live.join(FILE), JOURNAL), beside(&file, JOURNAL))
            .expect("the journal is copied");
        opened.store.close().expect("the store closes");
        let mut bytes = fs::read(beside(&file, JOURNAL)).expect("the journal reads");
        // The header of the journal: its magic, whose last bit says the order of the bytes of
        // the words that the checksums add, the size of a page, two salts and its checksum.
        let big = bytes[3] & 1 == 1;
        let word = |at: &[u8]| {
            let at = [at[0], at[1], at[2], at[3]];
            if big {
                u32::from_be_bytes(at)
            } else {
                u32::from_le_bytes(at)
            }
        };
        let stored = |at: &[u8]| u32::from_be_bytes([at[0], at[1], at[2], at[3]]);
        let frame = 24 + usize::try_from(stored(&bytes[8..])).expect("a page fits");
        let frames = (32..bytes.len().saturating_sub(frame - 1))
            .step_by(frame)
            .take_while(|&start| bytes[start + 8..start + 16] == bytes[16..24])
            .collect::<Vec<_>>();
        let first = *frames
            .iter()
            .rev()
            .find(|&&start| stored(&bytes[start..]) == 1)
            .expect("the journal holds the first page");
        bytes[first + 24 + 60..first + 24 + 64].copy_from_slice(&newer.to_be_bytes());
        let (mut low, mut high) = (stored(&bytes[24..]), stored(&bytes[28..]));
        for start in frames {
            let sealed = bytes[start..start + 8].chunks(8);
            for pair in sealed.chain(bytes[start + 24..start + frame].chunks(8)) {
                low = low.wrapping_add(word(pair)).wrapping_add(high);
                high = high.wrapping_add(word(&pair[4..])).wrapping_add(low);
            }
            bytes[start + 16..start + 20].copy_from_slice(&low.to_be_bytes());
            bytes[start + 20..start + 24].copy_from_slice(&high.to_be_bytes());
        }
        fs::write(beside(&file, JOURNAL), bytes).expect("the journal is written");
        beside(&file, "-shm")
    }

    /// Puts in the place of the index of shared memory beside a database a name that SQLite
    /// cannot open, or takes it away again. That stops the store's check, as a lock that another
    /// program holds stops it. Windows does not open a folder as a file; on Linux and macOS SQLite
    /// opens a folder to read, and a link that leads to itself stops it there. An index that an
    /// earlier check left is taken away first.
    fn unopened(shared: &Path, put: bool) {
        if put && fs::symlink_metadata(shared).is_ok() {
            fs::remove_file(shared).expect("the index is removed");
        }
        match (cfg!(windows), put) {
            (true, true) => fs::create_dir(shared).expect("a folder is made"),
            (true, false) => fs::remove_dir(shared).expect("the folder is removed"),
            #[cfg(unix)]
            (false, true) => std::os::unix::fs::symlink(shared, shared).expect("a link is made"),
            (false, _) => fs::remove_file(shared).expect("the link is removed"),
        }
    }

    #[test]
    fn a_newer_version_in_a_journal_that_the_check_cannot_read_refuses() {
        let home = Home::new("setup-guard-journal").expect("a folder of the test");
        let file = home.folder().join(FILE);
        let newer = schema::known() + 1;
        let shared = newer_in_journal(home.folder(), newer);
        assert!(
            from_header(&file).expect("the header reads") < schema::known(),
            "the header holds an older version"
        );
        unopened(&shared, true);
        let Guarded::Unread(words) = judge(home.folder()) else {
            panic!(
                "a header below the journal refuses: {:?}",
                judge(home.folder())
            );
        };
        assert!(
            words.contains("the store's check cannot read it")
                && words.contains("may be older than the journal's"),
            "the words name both reasons: {words}"
        );
        unopened(&shared, false);
        assert_eq!(
            judge(home.folder()),
            Guarded::Newer(NotTaken::Newer {
                found: newer,
                known: schema::known(),
            }),
            "the check reads the newer version through the journal"
        );
    }

    #[test]
    fn a_name_that_is_no_file_refuses() {
        let home = Home::new("setup-guard-folder").expect("a folder of the test");
        let file = home.folder().join(FILE);
        // A path that is not there does not open.
        let missing = from_header(&home.folder().join("missing")).expect_err("it does not open");
        assert!(missing.starts_with("it does not open"), "{missing}");
        // A folder in the place of the database is no missing database. Windows does not open
        // it as a file, and Linux and macOS open it and do not read it.
        fs::create_dir(&file).expect("a folder is made");
        let Guarded::Unread(words) = judge(home.folder()) else {
            panic!("a folder refuses: {:?}", judge(home.folder()));
        };
        let why = if cfg!(windows) {
            "it does not open"
        } else {
            "its header does not read"
        };
        assert!(
            words.contains(&file.display().to_string()) && words.contains(why),
            "the words name the folder and say {why:?}: {words}"
        );
        // A journal that is no file may hold changes: the check does not read it, and the header
        // of this build's version may be older.
        fs::remove_dir(&file).expect("the folder is removed");
        store_in(home.folder());
        let mut journal = file.clone().into_os_string();
        journal.push(JOURNAL);
        fs::create_dir(&journal).expect("a folder is made");
        let Guarded::Unread(words) = judge(home.folder()) else {
            panic!(
                "a journal that is a folder refuses: {:?}",
                judge(home.folder())
            );
        };
        assert!(
            words.contains("may be older than the journal's"),
            "the words say why: {words}"
        );
    }

    #[test]
    fn a_name_that_cannot_be_looked_at_is_no_missing_database() {
        let home = Home::new("setup-guard-look").expect("a folder of the test");
        // A home that is a file: Linux and macOS cannot look at a name under it, and Windows
        // finds no such path, which it takes for a name that is not there.
        let file = home.folder().join("a file");
        fs::write(&file, b"no folder").expect("a file is written");
        let judged = judge(&file);
        if cfg!(windows) {
            assert_eq!(judged, Guarded::Pass, "Windows finds no such path");
        } else {
            let Guarded::Unread(words) = judged else {
                panic!("a name that cannot be looked at refuses: {judged:?}");
            };
            assert!(words.contains("it cannot be looked at"), "{words}");
        }
        // A journal that cannot be looked at, a link that leads to itself, may hold changes.
        #[cfg(unix)]
        {
            store_in(home.folder());
            let mut journal = home.folder().join(FILE).into_os_string();
            journal.push(JOURNAL);
            std::os::unix::fs::symlink(&journal, &journal).expect("a link is made");
            assert!(
                fs::metadata(&journal).is_err_and(|error| error.kind() != ErrorKind::NotFound),
                "the journal cannot be looked at"
            );
            let Guarded::Unread(words) = judge(home.folder()) else {
                panic!(
                    "a journal that cannot be looked at refuses: {:?}",
                    judge(home.folder())
                );
            };
            assert!(words.contains("may be older than the journal's"), "{words}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_database_is_read_through_the_journal_beside_its_target() {
        let home = Home::new("setup-guard-link").expect("a folder of the test");
        let target = home.folder().join("elsewhere");
        fs::create_dir(&target).expect("a folder is made");
        let newer = schema::known() + 1;
        let shared = newer_in_journal(&target, newer);
        let place = home.folder().join("home");
        fs::create_dir(&place).expect("a folder is made");
        std::os::unix::fs::symlink(target.join(FILE), place.join(FILE)).expect("a link is made");
        // SQLite keeps the journal beside the target, where a look beside the link finds none.
        assert_eq!(
            judge(&place),
            Guarded::Newer(NotTaken::Newer {
                found: newer,
                known: schema::known(),
            }),
            "the journal beside the target is read through the link"
        );
        unopened(&shared, true);
        let Guarded::Unread(words) = judge(&place) else {
            panic!(
                "a link whose target the check cannot read refuses: {:?}",
                judge(&place)
            );
        };
        assert!(words.contains("may be older than the journal's"), "{words}");
        // A link that leads nowhere is no missing database.
        unopened(&shared, false);
        fs::remove_file(target.join(FILE)).expect("the target is removed");
        let Guarded::Unread(words) = judge(&place) else {
            panic!("a link that leads nowhere refuses: {:?}", judge(&place));
        };
        assert!(words.contains("it does not open"), "{words}");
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
