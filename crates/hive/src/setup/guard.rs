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
//! A database that holds nothing passes as well ([`holds_nothing`]). A first start makes the file,
//! and writes the id of Hive with the tables in one transaction after it, so a kill between the two
//! leaves a database without an id, a version or a table, and the store makes its tables in it.
//!
//! The daemon refuses such a file as well, at its opening (block B08). This guard is what keeps
//! the newer binary in place, so that the person still has the Hive that reads their database.

use std::fs::{self, File};
use std::io::{BufReader, ErrorKind, Read as _};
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

/// The ending of the journal of a rollback, which SQLite keeps until a database is one of write-ahead.
const ROLLBACK: &str = "-journal";

/// The first bytes of the journal of a rollback. The size of the database before the change, in
/// pages, stands at byte 16.
const ROLLBACK_MARK: &[u8] = &[0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];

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
        Ok(_) if holds_nothing(&file) => return Guarded::Pass,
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

/// Whether `file` is a database in which nothing was ever committed: a file of no bytes, or of one
/// page that has the mark of SQLite, no application id, no user version and no entry in the list of
/// the tables, while no journal beside it holds a change that SQLite would bring back. A link, and
/// what does not read, may hold something.
pub fn holds_nothing(file: &Path) -> bool {
    let page = match fs::symlink_metadata(file) {
        Ok(found) if found.is_file() && found.len() == 0 => true,
        Ok(found) if found.is_file() && found.len() <= 65536 => {
            fs::read(file).is_ok_and(|page| is_empty_page(&page))
        }
        _ => false,
    };
    page && in_frames(&journal_of(file), |frame| frame[4..8] != [0; 4])
        .map_or_else(|error| error.kind() == ErrorKind::NotFound, |found| !found)
        && rolls_nothing_back(&beside(file, ROLLBACK))
}

/// Whether `page` is the whole of a database without a table.
fn is_empty_page(page: &[u8]) -> bool {
    // The header of 100 bytes, and the kind of the page, a leaf of a table, with its count of cells.
    if page.len() < 512 || !page.starts_with(MARK) {
        return false;
    }
    let size = match u16::from_be_bytes([page[16], page[17]]) {
        1 => 65536,
        size => usize::from(size),
    };
    page.len() == size
        && page[USER_VERSION..USER_VERSION + 4] == [0; 4]
        && application(page) == Some(0)
        && page[100] == 13
        && page[103..105] == [0; 2]
}

/// Whether the journal of a rollback holds no page of the database before the change: it is missing,
/// has no whole header or not the mark that a synced one has, or the database had no page then.
fn rolls_nothing_back(journal: &Path) -> bool {
    let mut header = [0_u8; 20];
    match File::open(journal).and_then(|mut journal| journal.read_exact(&mut header)) {
        Ok(()) => !header.starts_with(ROLLBACK_MARK) || header[16..20] == [0; 4],
        Err(error) => matches!(error.kind(), ErrorKind::NotFound | ErrorKind::UnexpectedEof),
    }
}

/// The journal of write-ahead beside `file`.
fn journal_of(file: &Path) -> PathBuf {
    beside(file, JOURNAL)
}

fn beside(file: &Path, ending: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(ending);
    PathBuf::from(name)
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

/// Whether a journal holds a first page with the application id of Hive.
fn in_journal(journal: &Path) -> std::io::Result<bool> {
    in_frames(journal, |frame| {
        frame.starts_with(&[0, 0, 0, 1])
            && application(&frame[24..]) == Some(schema::APPLICATION_ID)
    })
}

/// Whether `one` holds for a whole frame of a journal of write-ahead. The journal begins with a
/// header of 32 bytes, with the size of a page at byte 8, and holds one frame after the other: 24
/// bytes, with the number of the page first, then the size of the database in pages where the frame
/// ends a commit and else 0, and the page. A journal whose header states no size of a page is an
/// error, as one that does not read.
fn in_frames(journal: &Path, one: impl Fn(&[u8]) -> bool) -> std::io::Result<bool> {
    let mut journal = BufReader::new(File::open(journal)?);
    let mut header = [0_u8; 32];
    if !whole(&mut journal, &mut header)? {
        return Ok(false);
    }
    let size = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
    if !(512..=65536).contains(&size) || !size.is_power_of_two() {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut frame = vec![0_u8; 24 + size as usize];
    while whole(&mut journal, &mut frame)? {
        if one(&frame) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Fills `bytes` from `file`, or says that it ends before.
fn whole(file: &mut impl std::io::Read, bytes: &mut [u8]) -> std::io::Result<bool> {
    match file.read_exact(bytes) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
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

/// What a first start of a daemon has of its store in the home at each moment between the making of
/// the file and the commit that writes the id, and right after that commit, for the tests.
#[cfg(test)]
pub mod moments {
    use std::fs;
    use std::path::Path;
    use std::sync::OnceLock;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_store::sqlite::local::Roots;
    use hive_store::sqlite::moving::Pause;
    use hive_store::sqlite::{FILE, LOCK, SqliteStore};
    use hive_testkit::runner::home::Home;

    use super::{JOURNAL, ROLLBACK, ROLLBACK_MARK, beside, journal_of};

    /// The database of a store that never came to a checkpoint, and its journal of write-ahead.
    pub fn never_closed() -> &'static (Vec<u8>, Vec<u8>) {
        static MADE: OnceLock<(Vec<u8>, Vec<u8>)> = OnceLock::new();
        MADE.get_or_init(|| {
            let home = Home::new("setup-guard-moments").expect("a folder of the test");
            let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(6))
                .expect("a seeded source never fails");
            let store = SqliteStore::open(home.folder(), made, &Roots::default(), Pause::none())
                .unwrap_or_else(|error| panic!("the store opens: {error}"))
                .store;
            let file = home.folder().join(FILE);
            let read = |file: &Path| fs::read(file).expect("it reads");
            let both = (read(&file), read(&journal_of(&file)));
            store.close().expect("the store closes");
            both
        })
    }

    /// Where the frame that ends the first commit ends in the journal of [`never_closed`].
    pub fn first_commit() -> usize {
        let (page, journal) = never_closed();
        let frame = 24 + page.len();
        let ends = |at: &usize| journal[at + 4..at + 8] != [0; 4];
        let at = (32..journal.len() - frame + 1).step_by(frame).find(ends);
        at.expect("a commit") + frame
    }

    /// The journal of a rollback of a database that had `pages` before the change.
    pub fn rollback(pages: u32) -> Vec<u8> {
        let mut journal = ROLLBACK_MARK.to_vec();
        journal.extend([0; 8]);
        journal.extend(pages.to_be_bytes());
        journal.extend([0, 0, 2, 0, 0, 0, 16, 0]);
        journal.resize(512, 0);
        journal
    }

    /// The files at each moment, by name. At the last alone the id is committed.
    pub fn all() -> Vec<Vec<(String, Vec<u8>)>> {
        let (page, journal) = never_closed();
        let commit = first_commit();
        let frame = 24 + page.len();
        let of = |database: &[u8], beside: &[(&str, &[u8])]| {
            let mut files = vec![
                (LOCK.to_owned(), Vec::new()),
                (FILE.to_owned(), database.to_vec()),
            ];
            files.extend(
                beside
                    .iter()
                    .map(|(end, bytes)| (format!("{FILE}{end}"), bytes.to_vec())),
            );
            files
        };
        let mut all = vec![
            of(b"", &[]),
            of(b"", &[(ROLLBACK, b"")]),
            of(b"", &[(ROLLBACK, &rollback(0))]),
            of(page, &[(ROLLBACK, &rollback(0))]),
            of(page, &[]),
        ];
        let index = [0; 32768];
        for end in [0, 32, 32 + 30, 32 + frame, commit / 2, commit - 1, commit] {
            all.push(of(page, &[(JOURNAL, &journal[..end]), ("-shm", &index)]));
        }
        all
    }

    /// Puts the files of a moment into `home`, and takes away those of another.
    pub fn put(home: &Path, moment: &[(String, Vec<u8>)]) {
        for ending in [JOURNAL, ROLLBACK, "-shm"] {
            let _ = fs::remove_file(beside(&home.join(FILE), ending));
        }
        for (name, bytes) in moment {
            fs::write(home.join(name), bytes).expect("a file of the store");
        }
    }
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

    /// Between the making of the file and the commit of the id, a database holds nothing: setup goes on,
    /// and the store makes its tables in it.
    #[test]
    fn a_database_that_a_killed_first_start_left_is_gone_on_with_from_every_moment() {
        let all = moments::all();
        for (at, moment) in all.iter().enumerate() {
            let home = Home::new("setup-guard-killed").expect("a folder of the test");
            let file = home.folder().join(FILE);
            moments::put(home.folder(), moment);
            assert_eq!(holds_nothing(&file), at + 1 < all.len(), "moment {at}");
            assert_eq!(judge(home.folder()), Guarded::Pass, "moment {at}");
            store_in(home.folder());
            assert!(is_of_hive(&file) && !holds_nothing(&file), "moment {at}");
        }
        // Wherever the journal is cut before the commit is whole.
        let home = Home::new("setup-guard-cut").expect("a folder of the test");
        let file = home.folder().join(FILE);
        let (page, journal) = moments::never_closed();
        fs::write(&file, page).expect("the first page");
        for end in (0..moments::first_commit()).step_by(1021) {
            fs::write(journal_of(&file), &journal[..end]).expect("a journal that is cut");
            assert!(holds_nothing(&file), "cut at {end}");
        }
    }

    /// What may hold something of a person: another id, a version, a table, a second page, a commit in
    /// the journal, a page that a rollback brings back, and what does not read as a database.
    #[test]
    fn a_database_that_may_hold_something_is_not_taken_for_one_that_holds_nothing() {
        let home = Home::new("setup-guard-something").expect("a folder of the test");
        let file = home.folder().join(FILE);
        let (page, journal) = moments::never_closed();
        let with = |at: usize, byte: u8| {
            let mut page = page.clone();
            page[at] = byte;
            page
        };
        let twice = [&page[..], &page[..]].concat();
        for (why, bytes) in [
            ("another id", with(APPLICATION + 3, 1)),
            ("a version", with(USER_VERSION + 3, 1)),
            ("a table", with(104, 1)),
            ("many tables", with(100, 5)),
            ("no mark", with(0, b'x')),
            ("a second page", twice),
            ("half a page", page[..page.len() / 2].to_vec()),
            ("a text", b"a text".to_vec()),
        ] {
            fs::write(&file, bytes).expect("a database");
            assert!(!holds_nothing(&file), "{why}");
        }
        fs::write(&file, page).expect("a database");
        assert!(holds_nothing(&file));
        // The journal of another program, whose first page has no id.
        let mut theirs = journal[..moments::first_commit()].to_vec();
        theirs[32 + 24 + APPLICATION..][..4].copy_from_slice(&[0; 4]);
        for (why, ending, bytes) in [
            ("a commit", JOURNAL, theirs),
            (
                "a journal that states no size of a page",
                JOURNAL,
                vec![0; 64],
            ),
            ("a page to bring back", ROLLBACK, moments::rollback(1)),
        ] {
            for database in [&page[..], b""] {
                fs::write(&file, database).expect("a database");
                fs::write(beside(&file, ending), &bytes).expect("a journal");
                assert!(!holds_nothing(&file), "{why}");
            }
            fs::remove_file(beside(&file, ending)).expect("the journal goes");
        }
        fs::remove_file(&file).expect("the file goes");
        assert!(!holds_nothing(&file), "no file");
        fs::create_dir(&file).expect("a folder");
        assert!(!holds_nothing(&file), "a folder");
        #[cfg(unix)]
        {
            let there = home.folder().join("theirs");
            fs::write(&there, page).expect("a database");
            fs::remove_dir(&file).expect("the folder goes");
            std::os::unix::fs::symlink(&there, &file).expect("a link");
            assert!(!holds_nothing(&file), "a link");
        }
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
