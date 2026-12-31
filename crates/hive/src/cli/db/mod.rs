//! `hive db`: the check and the backup of the database of the home, which run beside a daemon
//! that writes it, and the word of the person on what its log lost.
//!
//! - `hive db check` reads the whole file (`PRAGMA integrity_check` and the rules of the schema),
//!   and prints the version of its schema, its counts and what is wrong. It ends with 1 where
//!   something is.
//! - `hive db backup <file>` copies the database into `<file>`, a file that is not there yet. It
//!   holds the log and not the bodies under `blobs/`, and it says so. The copy is written beside
//!   it as `<file>.part` from one transaction of reading, and moved onto its name by the store's
//!   one move onto a name (`hive_store::sqlite::moving`). Windows refuses the move while another
//!   program holds the new file open, as a scanner of endpoint protection does, so the move is
//!   tried again, [`MOVE_PAUSE`] apart ([`pause`]), `MOVE_TRIES` times at the most, waiting on the
//!   timer of the daemon's sources. Where the move still fails, the copy stays whole in
//!   `<file>.part`, and the message says so. Where rows of the log do not read, it says how many of the
//!   copy do not, and that the older backup is to be kept. Where the copy does not give an event that the
//!   database gives, it says that the copy is not whole. No command removes a backup.
//! - `hive db accept` asks the person about the events that the log lost, and gives the daemon their word that
//!   they know of them ([`accept`]). It is the one of the three that needs the daemon.
//!
//! `--help` or `-h` anywhere among the words shows the usage and does nothing else, and a name of a file
//! that begins with `-` is refused: `./-name` is one.
//!
//! A restore is a copy put back while the daemon is stopped. A client's cursor of the store before
//! the restore is then stale, as the contract of the store says.

use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use hive_store::sqlite::FILE;
use hive_store::sqlite::backup::{self, Backup, Depth, Integrity};
use hive_store::sqlite::damaged::NotRead;
use hive_store::sqlite::moving::{self, Onto, Pause};

use super::words::Streams;
use super::words::engine::HELP;
use crate::daemon::sources::Deadline;

pub mod accept;

/// What `hive db` prints where it does not know its words.
pub const USAGE: &str = "usage: hive db check | hive db backup <file> | hive db accept\n";

/// The pause between two tries of a move onto a name that another program holds.
pub const MOVE_PAUSE: Duration = Duration::from_millis(100);

/// The pause of `hive db` between two tries of a move onto a name that another program holds:
/// [`MOVE_PAUSE`] on the timer of the daemon's sources, in a runtime of its own on the thread that
/// moves, so that the store itself never waits ([`waited`]).
pub fn pause() -> Pause {
    Pause::new(|_| waited(MOVE_PAUSE))
}

/// Waits `wait` on the timer of the daemon's sources, in a runtime of its own. The timer is made
/// inside the runtime, which it needs: the command line runs in none, and a timer made outside one
/// panics. A runtime that cannot be made waits for nothing, and the tries stay bounded.
fn waited(wait: Duration) {
    if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        runtime.block_on(async { Deadline::after(wait).await });
    }
}

/// Runs `hive db` with the words after `db`.
pub fn run(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    if words == ["accept"] {
        return accept::run(home, streams);
    }
    let (output, errors) = (&mut *streams.output, &mut *streams.errors);
    // A backup into a file of the name `--help` is what nobody asks for.
    if words.iter().any(|word| HELP.contains(word)) {
        let _ = output.write_all(USAGE.as_bytes());
        return ExitCode::SUCCESS;
    }
    let file = home.join(FILE);
    match words {
        ["check"] => match backup::check(&file, Depth::Full) {
            Ok(found) => {
                let _ = output.write_all(said(&found).as_bytes());
                if found.problems.is_empty() {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(error) => {
                let _ = writeln!(errors, "hive db check: {}", backup::cause(&error));
                ExitCode::FAILURE
            }
        },
        ["backup", into] if into.starts_with('-') => {
            let _ = writeln!(
                errors,
                "hive db backup: {into} begins as a word of a command does, and none of this one is called so. For a file of that name, write ./{into}"
            );
            ExitCode::from(2)
        }
        ["backup", into] => match backed_up(&file, Path::new(into), &pause()) {
            Ok(copy) => {
                let _ = writeln!(
                    output,
                    "{}: schema {}, {} bytes, the log without the bodies under blobs/",
                    into, copy.schema, copy.bytes
                );
                let _ = errors.write_all(lost(copy.unread, copy.lacks).as_bytes());
                ExitCode::SUCCESS
            }
            Err(error) => {
                let _ = writeln!(errors, "hive db backup: {error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            let _ = errors.write_all(USAGE.as_bytes());
            ExitCode::from(2)
        }
    }
}

/// What `hive db backup` says beside its output of a copy in which so many rows of the log do not read, and which
/// lacks so many events that the database gives: the older backup is the one to keep then. Nothing where each reads.
/// A search by a change may find a row where the read of the whole log passes it, so the start over a damaged copy may
/// count more of both.
fn lost(rows: usize, lacks: usize) -> String {
    if lacks > 0 {
        let events = if lacks == 1 { "event" } else { "events" };
        let unread = match rows {
            0 => String::new(),
            1 => ", and at least 1 of its rows does not read".to_owned(),
            rows => format!(", and at least {rows} of its rows do not read"),
        };
        return format!(
            "hive db backup: this copy is not whole. It lacks at least {lacks} {events} that the database gives{unread}. Keep the database, and the backup that you made before\n"
        );
    }
    let (rows, what) = match rows {
        0 => return String::new(),
        1 => ("1 row of the log does".to_owned(), "it"),
        rows => (format!("{rows} rows of the log do"), "them"),
    };
    format!(
        "hive db backup: at least {rows} not read, in the copy as in the database (`hive db check` names {what}). Keep the backup that you made before: it may hold {what} whole\n"
    )
}

/// What `hive db check` prints of what it found: the version of the schema and the counts on one
/// line, how many rows of the log do not read where any does not, and then each problem on a line of
/// its own.
fn said(found: &Integrity) -> String {
    let counts = found.counts;
    let mut text = format!(
        "schema {}: {} events held, {} unread, {} replaced, {} kept out, {} differing, {} refused, {} contested\n",
        found.schema,
        counts.held,
        counts.unread,
        counts.replaced,
        counts.kept_out,
        counts.differing,
        counts.refused,
        counts.contested
    );
    if found.problems.is_empty() {
        text.push_str("nothing is wrong\n");
    }
    let unchecked = found.damaged.iter();
    let unchecked = unchecked.filter(|row| row.why == NotRead::NoCheck).count();
    let changed = (found.damaged.iter())
        .filter(|row| row.why.reads() && row.why != NotRead::NoCheck)
        .count();
    match found.damaged.len() - unchecked - changed {
        0 => {}
        1 => text.push_str(
            "1 row of the log does not read: it stays as it is, and Hive gives it as an unread event\n",
        ),
        rows => text.push_str(&format!(
            "{rows} rows of the log do not read: they stay as they are, and Hive gives each as an unread event\n"
        )),
    }
    match unchecked {
        0 => {}
        1 => text.push_str(
            "1 row of the log lost its check: Hive gives it as the event that it holds\n",
        ),
        rows => text.push_str(&format!(
            "{rows} rows of the log lost their checks: Hive gives each as the event that it holds\n"
        )),
    }
    match changed {
        0 => {}
        1 => text.push_str(
            "1 row of the log changed after it came: Hive gives it as the event that its text is\n",
        ),
        rows => text.push_str(&format!(
            "{rows} rows of the log changed after they came: Hive gives each as the event that its text is\n"
        )),
    }
    for problem in &found.problems {
        text.push_str("wrong: ");
        text.push_str(problem);
        text.push('\n');
    }
    text
}

/// Copies the database of `file` into `<into>.part` and moves the copy onto `into`, a name that is
/// not there, with `pause` between the tries of the move ([`moving::moved`]). On Linux and macOS
/// the folder is synced after the move, so the name lasts through a lost power supply.
fn backed_up(file: &Path, into: &Path, pause: &Pause) -> Result<Backup, String> {
    if taken(into) {
        return Err(format!(
            "{} is there already, and a backup replaces no file",
            into.display()
        ));
    }
    let part = part_of(into);
    let copy = backup::backup(file, &part).map_err(|error| error.to_string())?;
    moved(&part, into, pause).map_err(|error| {
        format!(
            "the copy is whole in {}, and it was not moved onto {}: {error}",
            part.display(),
            into.display()
        )
    })?;
    Ok(copy)
}

/// The name beside a file under which its copy is written before it is moved onto the file's.
fn part_of(into: &Path) -> PathBuf {
    let mut part = into.as_os_str().to_owned();
    part.push(".part");
    PathBuf::from(part)
}

/// Whether a name is taken by any entry, a link that leads nowhere among them.
fn taken(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Moves the copy onto its name, a name that is not there, and syncs the folder of the name.
fn moved(part: &Path, into: &Path, pause: &Pause) -> io::Result<()> {
    moving::moved(part, into, Onto::Free, pause).and_then(|_| synced(into))
}

/// Puts the name of a file on the disk: on Linux and macOS a sync of its folder. Windows gives the
/// standard library no handle of a folder to sync, and its file system logs the rename.
fn synced(file: &Path) -> io::Result<()> {
    if cfg!(unix) {
        let folder = match file.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder,
            _ => Path::new("."),
        };
        std::fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod damaged;

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::process::ExitCode;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_store::contract::{Counts, Position, Reader, Scope, Store, StoreId, Writer};
    use hive_store::log::writer::Log;
    use hive_store::sqlite::local::Roots;
    use hive_store::sqlite::{FILE, LOCK, SqliteStore, schema};
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home;

    use hive_store::sqlite::moving::Pause;

    use super::{Streams, lost, moved, part_of, run, waited};

    /// How long a test waits for what the writer thread sends, by the timeout of a channel: far
    /// past what it takes.
    const WAIT: Duration = Duration::from_secs(60);

    /// What `hive db` gave: its exit code, its output and its errors.
    struct Said {
        code: ExitCode,
        output: String,
        errors: String,
    }

    /// Runs `hive db` in a home with the words after `db`.
    fn db(home: &Path, words: &[&str]) -> Said {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(
            home,
            words,
            &mut Streams {
                input: &mut std::io::empty(),
                output: &mut output,
                errors: &mut errors,
            },
        );
        Said {
            code,
            output: String::from_utf8(output).expect("the output is UTF-8"),
            errors: String::from_utf8(errors).expect("the errors are UTF-8"),
        }
    }

    /// Opens the store of a home, makes it where it is missing, and gives it.
    fn store_of(home: &Path) -> SqliteStore {
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9))
            .expect("a seeded source never fails");
        SqliteStore::open(
            home,
            made,
            &Roots::default(),
            hive_store::sqlite::moving::Pause::none(),
        )
        .unwrap_or_else(|error| panic!("the store of {} opens: {error}", home.display()))
        .store
    }

    /// The texts of the sample run `ep-7`, twelve hours of content production.
    fn ep7() -> Vec<String> {
        Sample::Ep7.read().expect("the kit holds ep-7").texts
    }

    /// The id of a store, every event that it holds by position with its text, and its counts.
    fn everything(store: &SqliteStore) -> (StoreId, Vec<(Position, String)>, Counts) {
        let reader = store.reader();
        let mut events = Vec::new();
        let mut after = None;
        loop {
            let page = reader
                .read(
                    &Scope::All,
                    after.as_ref(),
                    NonZeroUsize::new(512).expect("not 0"),
                )
                .expect("the store reads");
            events.extend(
                page.entries
                    .iter()
                    .filter_map(|entry| entry.event())
                    .map(|stored| (stored.position, stored.text.get().to_owned())),
            );
            after = page.until;
            if !page.more {
                break;
            }
        }
        let counts = reader.counts().expect("the store counts");
        (Writer::store(store), events, counts)
    }

    /// The bytes of a file.
    fn bytes(file: &Path) -> Vec<u8> {
        std::fs::read(file).unwrap_or_else(|error| panic!("{} reads: {error}", file.display()))
    }

    /// Every name under a folder, a folder's with a `/` at its end, each with the bytes of its file,
    /// or none for a folder and for a file that `unread` names.
    fn folder_of(home: &Path, unread: &[&str]) -> BTreeMap<String, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![home.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let entries = std::fs::read_dir(&folder)
                .unwrap_or_else(|error| panic!("{} reads: {error}", folder.display()));
            for entry in entries {
                let path = entry.expect("an entry of the folder reads").path();
                let name = path
                    .strip_prefix(home)
                    .expect("an entry is under the home")
                    .to_string_lossy()
                    .replace('\\', "/");
                if path.is_dir() {
                    found.insert(format!("{name}/"), Vec::new());
                    folders.push(path);
                } else if unread.contains(&name.as_str()) {
                    found.insert(name, Vec::new());
                } else {
                    found.insert(name, bytes(&path));
                }
            }
        }
        found
    }

    /// The names that are in one of two folders and not in the other, or whose bytes differ.
    fn differing<'a>(
        before: &'a BTreeMap<String, Vec<u8>>,
        after: &'a BTreeMap<String, Vec<u8>>,
    ) -> Vec<&'a str> {
        let mut names: Vec<&str> = before
            .keys()
            .chain(after.keys())
            .filter(|name| before.get(*name) != after.get(*name))
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Runs `hive db check` in a home, holds that it says nothing is wrong, and gives the folder
    /// of the home before the check and after it, without the bytes of the files that `unread`
    /// names.
    fn checked(
        home: &Path,
        unread: &[&str],
    ) -> (BTreeMap<String, Vec<u8>>, BTreeMap<String, Vec<u8>>) {
        let before = folder_of(home, unread);
        let said = db(home, &["check"]);
        assert_eq!(
            said.code,
            ExitCode::SUCCESS,
            "{}{}",
            said.output,
            said.errors
        );
        assert!(
            said.output.ends_with("nothing is wrong\n"),
            "{}",
            said.output
        );
        (before, folder_of(home, unread))
    }

    /// Copies the store of a home that a writer holds open into another folder: the index, the
    /// journal and the file, in that order, so that each copy is of a moment no earlier than the
    /// one before it. Once the writer closes, the copy is what a writer leaves that stops without
    /// a close: the file, and beside it a journal that holds what the file does not.
    fn left_by_a_writer(home: &Path, into: &Path) {
        for name in [
            format!("{FILE}-shm"),
            format!("{FILE}-wal"),
            FILE.to_owned(),
        ] {
            let file = into.join(&name);
            std::fs::write(&file, bytes(&home.join(&name)))
                .unwrap_or_else(|error| panic!("{} is written: {error}", file.display()));
        }
    }

    /// `hive db check` leaves the folder of the store as it found it, whether a writer holds the
    /// store open or not, and where one stopped without a close: the same names, and each file
    /// with the same bytes. Of a store that no writer holds open, it removes the journal and the
    /// index of it that SQLite made for the check. Of a store that a writer holds open, it leaves
    /// the writer's journal and index, and every file keeps its bytes. Of a store that a writer
    /// left with its journal, it leaves that journal, which a connection that may write would copy
    /// into the file and remove as it closed, and the file keeps its bytes. The bytes of two files
    /// are not read there: the index, which is memory that SQLite shares between the connections
    /// of the store and in which every reader marks its read, and the file of the writer's lock,
    /// which Windows does not let another handle read while the writer holds it.
    #[test]
    fn db_check_leaves_the_folder_of_the_store_as_it_found_it() {
        let home = Home::new("db-check-leaves").expect("a home of the kit");
        let left = Home::new("db-check-left").expect("a home of the kit");
        let texts = ep7();
        let mut store = store_of(home.folder());
        store
            .append(texts[..512].to_vec())
            .expect("a batch of ep-7 is appended");
        store.close().expect("the store closes");
        let (journal, index) = (format!("{FILE}-wal"), format!("{FILE}-shm"));

        let (before, after) = checked(home.folder(), &[]);
        assert!(
            !before.contains_key(&journal) && !before.contains_key(&index),
            "a store that is closed has no journal and no index: {:?}",
            before.keys()
        );
        assert_eq!(
            differing(&before, &after),
            Vec::<&str>::new(),
            "a check of a store that is closed changes these names"
        );

        let mut store = store_of(home.folder());
        store
            .append(texts[512..1024].to_vec())
            .expect("a batch of ep-7 is appended");
        let (before, after) = checked(home.folder(), &[&index, LOCK]);
        assert!(
            before.contains_key(&journal) && before.contains_key(&index),
            "a store that a writer holds open has its journal and its index: {:?}",
            before.keys()
        );
        assert_eq!(
            differing(&before, &after),
            Vec::<&str>::new(),
            "a check beside a writer changes these names"
        );
        left_by_a_writer(home.folder(), left.folder());
        store.close().expect("the store closes");

        let (before, after) = checked(left.folder(), &[&index]);
        assert!(
            before.get(&journal).is_some_and(|bytes| !bytes.is_empty()),
            "a writer that stopped without a close left its journal: {:?}",
            before.keys()
        );
        assert_eq!(
            differing(&before, &after),
            Vec::<&str>::new(),
            "a check of a store that a writer left with its journal changes these names"
        );
    }

    /// On Linux and macOS, where the file of the store is a symbolic link, SQLite keeps the
    /// journal beside the file that the link leads to, and `hive db check` leaves that journal and
    /// that file as it found them: a connection that may write would copy the journal into the
    /// file and remove it as it closed. The folder of the link keeps its one name.
    #[cfg(unix)]
    #[test]
    fn db_check_through_a_link_leaves_the_journal_beside_its_file() {
        let home = Home::new("db-check-link").expect("a home of the kit");
        let kept = Home::new("db-check-link-kept").expect("a home of the kit");
        let written = Home::new("db-check-link-written").expect("a home of the kit");
        let mut store = store_of(written.folder());
        store
            .append(ep7()[..512].to_vec())
            .expect("a batch of ep-7 is appended");
        left_by_a_writer(written.folder(), kept.folder());
        store.close().expect("the store closes");
        std::os::unix::fs::symlink(kept.folder().join(FILE), home.folder().join(FILE))
            .expect("the link is made");
        let (journal, index) = (format!("{FILE}-wal"), format!("{FILE}-shm"));

        let before = folder_of(kept.folder(), &[&index]);
        let (linked, after_linked) = checked(home.folder(), &[]);
        let after = folder_of(kept.folder(), &[&index]);
        assert!(
            before.get(&journal).is_some_and(|bytes| !bytes.is_empty()),
            "the file that the link leads to has a journal beside it: {:?}",
            before.keys()
        );
        assert_eq!(
            differing(&before, &after),
            Vec::<&str>::new(),
            "a check through a link changes these names beside the file it leads to"
        );
        assert_eq!(
            differing(&linked, &after_linked),
            Vec::<&str>::new(),
            "a check through a link changes these names beside the link"
        );
    }

    /// A backup refuses a name that a file holds, and leaves that file as it was, and it refuses
    /// the name beside it that a backup which died left, and leaves that as it was too. The move
    /// refuses a file that came after the copy, and keeps the copy.
    #[test]
    fn a_backup_replaces_no_file() {
        let home = Home::new("db-replaces").expect("a home of the kit");
        store_of(home.folder()).close().expect("the store closes");
        let into = home.folder().join("a backup");
        std::fs::write(&into, b"a file of the person").expect("a file is written");
        let said = db(home.folder(), &["backup", &into.to_string_lossy()]);
        assert_eq!(said.code, ExitCode::FAILURE, "{}", said.errors);
        assert!(
            said.errors.contains(&*into.to_string_lossy())
                && said.errors.contains("replaces no file"),
            "the refusal names the file and why: {}",
            said.errors
        );
        assert_eq!(bytes(&into), b"a file of the person");
        assert!(!part_of(&into).exists(), "a refused backup writes no copy");

        let other = home.folder().join("another backup");
        let left = part_of(&other);
        std::fs::write(&left, b"half of a copy").expect("a file is written");
        let said = db(home.folder(), &["backup", &other.to_string_lossy()]);
        assert_eq!(said.code, ExitCode::FAILURE, "{}", said.errors);
        assert!(
            said.errors.contains(&*left.to_string_lossy()),
            "the refusal names what a backup that died left: {}",
            said.errors
        );
        assert_eq!(bytes(&left), b"half of a copy");
        assert!(!other.exists(), "a refused backup makes no file");

        let came = home
            .folder()
            .join("a name that a file takes during the copy");
        let part = part_of(&came);
        std::fs::write(&part, b"a copy").expect("a file is written");
        std::fs::write(&came, b"a file that came meanwhile").expect("a file is written");
        let moved = moved(&part, &came, &Pause::none());
        assert!(
            moved
                .as_ref()
                .is_err_and(|error| error.kind() == std::io::ErrorKind::AlreadyExists),
            "the move onto a name that a file took gives {moved:?}"
        );
        assert_eq!(bytes(&came), b"a file that came meanwhile");
        assert_eq!(bytes(&part), b"a copy");
    }

    /// The pause of `hive db backup` between two tries of a move makes its timer in its own
    /// runtime: the command line runs in none, and a timer made outside one panics.
    #[test]
    fn the_pause_between_two_tries_waits_outside_any_runtime() {
        waited(Duration::ZERO);
    }

    /// A copy that another program holds open is moved at the second try, after a pause on the
    /// timer of `hive db` outside any runtime, in which the other program lets it go. On Windows the
    /// first try is refused and the pause runs once. Linux and macOS move an open file at the first
    /// try, and the pause does not run.
    #[test]
    fn a_copy_held_open_is_moved_at_the_second_try() {
        let home = Home::new("db-move-held").expect("a home of the kit");
        let into = home.folder().join("a backup");
        let part = part_of(&into);
        std::fs::write(&part, b"a copy").expect("a file is written");
        let holder = Mutex::new(Some(held(&part)));
        let pauses = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&pauses);
        let pause = Pause::new(move |_| {
            waited(Duration::ZERO);
            drop(holder.lock().unwrap_or_else(PoisonError::into_inner).take());
            counted.fetch_add(1, Ordering::SeqCst);
        });
        moved(&part, &into, &pause).expect("the copy is moved once it is let go");
        assert_eq!(bytes(&into), b"a copy");
        assert!(!part.exists(), "the copy left its name beside the backup");
        assert_eq!(
            pauses.load(Ordering::SeqCst),
            u32::from(cfg!(windows)),
            "a pause between the first try and the second on Windows, and none elsewhere"
        );
    }

    /// A file opened for reading, which on Windows another program may read and neither write,
    /// move nor remove, as a scanner holds a new file.
    fn held(file: &Path) -> std::fs::File {
        let mut open = std::fs::OpenOptions::new();
        open.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            /// `FILE_SHARE_READ`: others may read the file, and neither write, move nor remove it.
            const SHARE_READ: u32 = 1;
            open.share_mode(SHARE_READ);
        }
        open.open(file)
            .unwrap_or_else(|error| panic!("{} opens: {error}", file.display()))
    }

    /// `hive db check` of a new store says its schema and its counts, and that nothing is wrong. Of
    /// a home without a store, and of a file of another program, it says what it found instead,
    /// and ends with 1.
    #[test]
    fn db_check_of_a_store_says_its_schema_and_its_counts() {
        let home = Home::new("db-check-new").expect("a home of the kit");
        let said = db(home.folder(), &["check"]);
        assert_eq!(said.code, ExitCode::FAILURE);
        assert!(
            said.errors.contains("there is no database"),
            "{}",
            said.errors
        );
        store_of(home.folder()).close().expect("the store closes");
        let said = db(home.folder(), &["check"]);
        assert_eq!(
            said.code,
            ExitCode::SUCCESS,
            "{}{}",
            said.output,
            said.errors
        );
        assert_eq!(
            said.output,
            format!(
                "schema {}: 0 events held, 0 unread, 0 replaced, 0 kept out, 0 differing, 0 refused, 0 contested\nnothing is wrong\n",
                schema::known()
            )
        );

        let other = Home::new("db-check-other").expect("a home of the kit");
        std::fs::write(other.folder().join(FILE), b"a file of another program")
            .expect("a file is written");
        let said = db(other.folder(), &["check"]);
        assert_eq!(said.code, ExitCode::FAILURE);
        assert!(said.errors.contains("holds no database"), "{}", said.errors);
    }

    /// The words that `hive db` does not know give its usage, and the code 2.
    #[test]
    fn db_without_its_words_says_its_usage() {
        let home = Home::new("db-usage").expect("a home of the kit");
        for words in [
            &[][..],
            &["backup"],
            &["check", "more"],
            &["restore", "a file"],
        ] {
            let said = db(home.folder(), words);
            assert_eq!(said.code, ExitCode::from(2), "{words:?}");
            assert_eq!(said.errors, super::USAGE, "{words:?}");
        }
    }

    /// A word that asks for the help shows the usage, wherever it stands, and no command runs: no backup is
    /// made into a file of its name.
    #[test]
    fn a_backup_says_how_much_of_it_does_not_read_and_what_it_lacks() {
        assert_eq!(lost(0, 0), "");
        assert_eq!(
            lost(1, 0),
            "hive db backup: at least 1 row of the log does not read, in the copy as in the database (`hive db check` names it). Keep the backup that you made before: it may hold it whole\n"
        );
        assert!(lost(2, 0).contains("at least 2 rows of the log do not read"));
        assert_eq!(
            lost(3, 2),
            "hive db backup: this copy is not whole. It lacks at least 2 events that the database gives, and at least 3 of its rows do not read. Keep the database, and the backup that you made before\n"
        );
        assert_eq!(
            lost(0, 1),
            "hive db backup: this copy is not whole. It lacks at least 1 event that the database gives. Keep the database, and the backup that you made before\n"
        );
        assert!(lost(1, 1).contains(", and at least 1 of its rows does not read. "));
    }

    #[test]
    fn a_word_of_help_shows_the_usage_and_makes_no_backup() {
        let home = Home::new("db-help").expect("a home of the kit");
        for help in ["--help", "-h"] {
            for words in [
                &[help][..],
                &["check", help],
                &["backup", help],
                &["backup", "a file", help],
            ] {
                // No store is there: a command that ran would say so.
                let said = db(home.folder(), words);
                assert_eq!(said.code, ExitCode::SUCCESS, "{words:?}");
                assert_eq!(said.output, super::USAGE, "{words:?}");
                assert_eq!(said.errors, "", "{words:?}");
            }
        }
    }

    /// A name of a file that begins as a word of a command is no file, and the refusal says how to name
    /// one so.
    #[test]
    fn a_backup_into_a_name_that_begins_with_a_dash_is_refused() {
        let home = Home::new("db-dash").expect("a home of the kit");
        store_of(home.folder()).close().expect("the store closes");
        for name in ["-copy", "--into", "-"] {
            let said = db(home.folder(), &["backup", name]);
            assert_eq!(said.code, ExitCode::from(2), "{name}");
            assert_eq!(said.output, "", "{name}");
            assert!(
                said.errors.contains(&format!("write ./{name}\n")),
                "{}",
                said.errors
            );
            assert!(!Path::new(name).exists(), "{name}");
        }
    }

    /// A backup of a store that holds `ep-7` opens as that store: the same id, every event at its
    /// position with its text byte for byte, and the same counts. The output names the copy, the
    /// version of its schema and its size.
    #[test]
    fn a_backup_opens_with_the_events_and_the_counts_of_its_store() {
        let home = Home::new("db-backup").expect("a home of the kit");
        let mut store = store_of(home.folder());
        for batch in ep7().chunks(512) {
            store
                .append(batch.to_vec())
                .expect("a batch of ep-7 is appended");
        }
        let before = everything(&store);
        assert!(
            before.1.len() > 10_000,
            "ep-7 holds {} events",
            before.1.len()
        );
        let other = Home::new("db-backup-copy").expect("a home of the kit");
        let into = other.folder().join(FILE);
        let said = db(home.folder(), &["backup", &into.to_string_lossy()]);
        assert_eq!(said.code, ExitCode::SUCCESS, "{}", said.errors);
        let size = std::fs::metadata(&into).expect("the copy is there").len();
        assert_eq!(
            said.output,
            format!(
                "{}: schema {}, {size} bytes, the log without the bodies under blobs/\n",
                into.to_string_lossy(),
                schema::known()
            )
        );
        assert!(!part_of(&into).exists(), "the copy is moved, not copied");
        store.close().expect("the store closes");
        let copy = store_of(other.folder());
        assert!(everything(&copy) == before, "the copy is not the store");
        copy.close().expect("the copy closes");
    }

    /// A backup taken while the writer thread holds a group open, with a batch written in it,
    /// holds the store as it stood before that group, and the group commits after it all the
    /// same: the backup takes no lock of the writer, and waits on none.
    #[test]
    fn a_backup_beside_a_writer_is_one_state_of_the_store() {
        let home = Home::new("db-beside").expect("a home of the kit");
        let mut store = store_of(home.folder());
        let texts = ep7();
        let (first, rest) = texts.split_at(texts.len() / 2);
        store
            .append(first.to_vec())
            .expect("the first half of ep-7 is appended");
        let before = everything(&store);
        let (log, running) = Log::start(store, NonZeroUsize::new(4).expect("not 0"))
            .expect("the writer thread starts");
        let (written, inside) = channel();
        let (release, released) = channel::<()>();
        let (answer, answered) = channel();
        let rest = rest.to_vec();
        log.run(
            move |store: &mut SqliteStore| {
                let appended = store.append(rest)?;
                let _ = written.send(());
                // The group stays open until the backup is done, or the wait ends.
                let _ = released.recv_timeout(WAIT);
                Ok(appended.len())
            },
            move |appended| {
                let _ = answer.send(appended.map_err(|error| error.to_string()));
            },
        )
        .expect("the job is queued");
        inside
            .recv_timeout(WAIT)
            .expect("the job wrote its batch in its group within the wait");
        let copy = Home::new("db-beside-copy").expect("a home of the kit");
        let into = copy.folder().join(FILE);
        let said = db(home.folder(), &["backup", &into.to_string_lossy()]);
        let _ = release.send(());
        assert_eq!(said.code, ExitCode::SUCCESS, "{}", said.errors);
        let appended = answered
            .recv_timeout(WAIT)
            .expect("the job was answered within the wait")
            .expect("the second half of ep-7 is appended");
        assert_eq!(appended, rest_len(&texts));
        let store = running
            .stop()
            .expect("the writer thread gives the store back");
        let after = everything(&store);
        store.close().expect("the store closes");
        assert!(
            after.1.len() > before.1.len(),
            "the group after the backup committed"
        );
        let copied = store_of(copy.folder());
        assert!(
            everything(&copied) == before,
            "the copy is not the store before the group that was open"
        );
        copied.close().expect("the copy closes");
    }

    /// The number of texts in the second half of a list, which the test beside a writer appends.
    fn rest_len(texts: &[String]) -> usize {
        texts.len() - texts.len() / 2
    }

    /// `hive db check` names what is wrong and ends with 1: the check of a change whose event's
    /// text changed in the file, as a disk or another program would change it; and what SQLite
    /// finds in a page of the file that is gone, where the rules that read that page are said to
    /// be unread and the check still ends with what it found.
    #[test]
    fn db_check_names_what_is_wrong() {
        let home = Home::new("db-wrong").expect("a home of the kit");
        let mut store = store_of(home.folder());
        let texts: Vec<String> = ep7().into_iter().take(64).collect();
        store.append(texts.clone()).expect("the texts are appended");
        store.close().expect("the store closes");
        let file = home.folder().join(FILE);
        let said = db(home.folder(), &["check"]);
        assert_eq!(
            said.code,
            ExitCode::SUCCESS,
            "{}{}",
            said.output,
            said.errors
        );
        let first: serde_json::Value = serde_json::from_str(&texts[0]).expect("a text is JSON");
        let id = first["id"].as_str().expect("an event has an id");

        // A digit of the id of the first event, in every place of the file that holds the start of
        // its text, is changed into another: the text keeps its length and stays JSON.
        let mut changed = bytes(&file);
        let start = &texts[0].as_bytes()[..48];
        let digit = start
            .iter()
            .position(|byte| (b'0'..=b'8').contains(byte))
            .expect("the start of a text holds a digit");
        let places: Vec<usize> = changed
            .windows(start.len())
            .enumerate()
            .filter(|(_, window)| *window == start)
            .map(|(at, _)| at)
            .collect();
        assert!(
            !places.is_empty(),
            "the text of the first event is in the file"
        );
        for at in &places {
            changed[at + digit] += 1;
        }
        std::fs::write(&file, &changed).expect("the file is written");
        let said = db(home.folder(), &["check"]);
        assert_eq!(
            said.code,
            ExitCode::FAILURE,
            "{}{}",
            said.output,
            said.errors
        );
        assert!(
            said.output.ends_with(&format!(
                "1 row of the log does not read: it stays as it is, and Hive gives it as an unread event\nwrong: the row of the change 1, {id}, does not read: its text is an event of another id\n"
            )) && said.output.matches("wrong: ").count() == 1,
            "{}",
            said.output
        );

        // The page that holds that text is gone: every byte of it is 0.
        let size = match u16::from_be_bytes([changed[16], changed[17]]) {
            1 => 65_536,
            size => usize::from(size),
        };
        let page = places[0] / size * size;
        changed[page..page + size].fill(0);
        std::fs::write(&file, &changed).expect("the file is written");
        let said = db(home.folder(), &["check"]);
        assert_eq!(
            said.code,
            ExitCode::FAILURE,
            "{}{}",
            said.output,
            said.errors
        );
        assert!(said.errors.is_empty(), "{}", said.errors);
        let wrong: Vec<&str> = said
            .output
            .lines()
            .filter_map(|line| line.strip_prefix("wrong: "))
            .collect();
        assert!(
            wrong.len() >= 2
                && !wrong[0].starts_with("the rules")
                && wrong.iter().any(|line| line
                    .contains(" of the store cannot be held to the rules of the schema: ")),
            "{}",
            said.output
        );
    }
}
