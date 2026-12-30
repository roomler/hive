//! The first part of setup: the binary in its folder.
//!
//! The program that runs setup copies its own bytes, read from the file that the system names as
//! its own (`std::env::current_exe`), into `<bin>/<name>.new`, syncs it, gives it the mode `0755`
//! where the system has modes, and moves it onto `<bin>/<name>`. It writes a new file and copies no
//! attribute and no stream of the download: not `Zone.Identifier` on Windows and not
//! `com.apple.quarantine` on macOS, which `std::fs::copy` would carry. The bytes hold the
//! program's own signature, so on Apple silicon the ad hoc signature of the linker stays valid,
//! and a new file is a new inode, so macOS checks it afresh.
//!
//! Where a program is in place already:
//!
//! - it is the running program itself (setup run again from the installed binary): nothing is
//!   written, and what an earlier setup left beside it is removed where nothing holds it;
//! - on macOS and Linux the new file is moved onto it, which a program that runs it lets happen:
//!   that program keeps the old file, which goes when it ends;
//! - on Windows the new file is moved onto it as well, where nothing runs it: so there is no moment in which the hooks
//!   of the sessions find no program at the name that they call. Where Windows refuses that one move, as while a hook
//!   still runs it, it is moved aside to `<bin>/<name>.old` first, which Windows allows then. The new file takes its name, and the
//!   old one is removed. A removal that the system refuses, because a hook still runs it, is tried
//!   again [`REMOVE_TRIES`] times, with the pause that the caller gives between two tries
//!   ([`REMOVE_PAUSE`] on `crate::daemon::sources::pause`). An old file that is still held then is
//!   left and said, and the next setup or undo removes it. `hive doctor` names it.
//!
//! Windows refuses to move a file that another program holds open without leave to move it, as a
//! virus scanner may hold a program that was just written. So each move is tried again there as often,
//! with the same pause, where the system says that the file is held or that access is denied, which it
//! says of both. It is not tried again on any other error. Where the new file does not take the name
//! for good, the old program goes back to it, by a move that is tried again too, and past every try by a
//! copy of its bytes.
//!
//! The folders that it makes are returned outermost first, for the record.

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often the removal of a binary that was moved aside is tried, and each move of a binary that
/// another program holds.
pub const REMOVE_TRIES: u32 = 20;

/// The pause between two tries of a removal or of a move.
pub const REMOVE_PAUSE: Duration = Duration::from_millis(50);

/// The ending of the new file before it takes its name.
pub const NEW: &str = "new";

/// The ending of a binary that was moved aside.
pub const OLD: &str = "old";

/// The size of the pieces in which the bytes are copied.
const PIECE: usize = 64 * 1024;

/// What the first part did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Placed {
    /// The program was written where there was none.
    Written {
        /// The folders that were made for it, outermost first.
        made: Vec<PathBuf>,
    },
    /// A program was there, and the new one took its place.
    Replaced {
        /// The old program, where it is still held and left.
        left: Option<PathBuf>,
    },
    /// The running program is the installed one.
    Same,
}

/// `<file name>.<ending>` beside `target`.
pub fn beside(target: &Path, ending: &str) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(ending);
    target.with_file_name(name)
}

/// A move of a file from one path to another.
type Rename<'a> = &'a dyn Fn(&Path, &Path) -> io::Result<()>;

/// Puts the bytes of `source` in place as `target`, as the module doc says. `pause` is what is
/// done between two tries of a removal or of a move.
pub fn place(source: &Path, target: &Path, pause: &dyn Fn(Duration)) -> io::Result<Placed> {
    place_by(source, target, pause, &|from, to| fs::rename(from, to))
}

/// [`place`], with `rename` for each move.
fn place_by(
    source: &Path,
    target: &Path,
    pause: &dyn Fn(Duration),
    rename: Rename<'_>,
) -> io::Result<Placed> {
    if target.exists() && same_file(source, target) {
        // `hive doctor` sends the person here for them. One that is still held stays, and the
        // doctor names it again.
        for left in leftovers(target) {
            let _ = remove_if_there(&left);
        }
        return Ok(Placed::Same);
    }
    let folder = target.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} lies in no folder", target.display()),
        )
    })?;
    let made = make_folders(folder)?;
    let new = beside(target, NEW);
    remove_if_there(&new)?;
    copy_fresh(source, &new)?;
    if !target.exists() {
        moved(&new, target, pause, rename)
            .map_err(|error| not_moved(&error, &new, "no program is in place yet"))?;
        return Ok(Placed::Written { made });
    }
    if cfg!(windows) {
        let old = beside(target, OLD);
        match rename(&new, target) {
            Ok(()) => {
                let left = (!removed(&old, pause)).then_some(old);
                return Ok(Placed::Replaced { left });
            }
            Err(error) if !may_be_held(&error) => {
                return Err(not_moved(&error, &new, "the program in place is as it was"));
            }
            // A program runs the one in place, or holds either of them.
            Err(_) => {}
        }
        remove_if_there(&old).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!(
                    "{} that an earlier setup moved aside is still held, so {} cannot be moved aside: end what runs it, and run setup again: {error}",
                    old.display(),
                    target.display()
                ),
            )
        })?;
        moved(target, &old, pause, rename)
            .map_err(|error| not_moved(&error, target, "the program in place is as it was"))?;
        if let Err(error) = moved(&new, target, pause, rename) {
            // The old program goes back to its name, so that the hooks that name it still run.
            let stands = if goes_back(&old, target, pause, rename) {
                "the program that was in place is there again".to_owned()
            } else {
                format!(
                    "the program that was in place is now {}, and none is at {}",
                    old.display(),
                    target.display()
                )
            };
            return Err(not_moved(&error, &new, &stands));
        }
        let left = (!removed(&old, pause)).then_some(old);
        Ok(Placed::Replaced { left })
    } else {
        moved(&new, target, pause, rename)?;
        let _ = remove_if_there(&beside(target, OLD));
        Ok(Placed::Replaced { left: None })
    }
}

/// Makes `folder` and the folders above it that are missing, and gives those that it made,
/// outermost first.
fn make_folders(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut made: Vec<PathBuf> = folder
        .ancestors()
        .take_while(|above| !above.as_os_str().is_empty() && !above.exists())
        .map(Path::to_path_buf)
        .collect();
    made.reverse();
    fs::create_dir_all(folder)?;
    Ok(made)
}

/// Writes the bytes of `source` into a new file `new`, syncs it, and gives it the mode `0755`
/// where the system has modes. The new file carries nothing of `source` but its bytes.
fn copy_fresh(source: &Path, new: &Path) -> io::Result<()> {
    let mut from = fs::File::open(source)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o755);
    let mut to = options.open(new)?;
    let mut piece = vec![0; PIECE];
    loop {
        let read = match from.read(&mut piece) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        to.write_all(&piece[..read])?;
    }
    to.sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // The mask of the process may have taken bits from the mode of the creation.
        to.set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Moves `from` to `to` by `rename`, and tries again up to [`REMOVE_TRIES`] times with `pause` between
/// two tries while another program may hold the file ([`may_be_held`]).
fn moved(from: &Path, to: &Path, pause: &dyn Fn(Duration), rename: Rename<'_>) -> io::Result<()> {
    let mut tried = 1;
    loop {
        match rename(from, to) {
            Err(error) if tried < REMOVE_TRIES && may_be_held(&error) => {
                tried += 1;
                pause(REMOVE_PAUSE);
            }
            done => return done,
        }
    }
}

/// Puts the program that was moved aside to `old` back as `target`: by a move, or where that is refused
/// past every try, by a copy, which a program that lets others read the file allows. Whether it is
/// there.
fn goes_back(old: &Path, target: &Path, pause: &dyn Fn(Duration), rename: Rename<'_>) -> bool {
    if moved(old, target, pause, rename).is_ok() {
        return true;
    }
    // A file of that name is not of this setup, and the copy writes over none.
    if target.exists() {
        return false;
    }
    let copied = copy_fresh(old, target).is_ok();
    if !copied {
        let _ = remove_if_there(target);
    }
    copied
}

/// Whether the system refused a move because another program holds the file, as far as its error says:
/// Windows says "access denied" for some of these too. Linux and macOS move a file that is held.
#[cfg(windows)]
fn may_be_held(error: &io::Error) -> bool {
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
    };
    [
        ERROR_SHARING_VIOLATION,
        ERROR_LOCK_VIOLATION,
        ERROR_ACCESS_DENIED,
    ]
    .iter()
    .any(|code| error.raw_os_error() == Some(code.cast_signed()))
}

/// See the twin for Windows.
#[cfg(not(windows))]
fn may_be_held(_error: &io::Error) -> bool {
    false
}

/// The error of a move of `path` that failed for good, with why as far as it is known, what `stands`
/// now, and what to do.
fn not_moved(error: &io::Error, path: &Path, stands: &str) -> io::Error {
    let (why, first) = if may_be_held(error) {
        (
            ": another program holds it, as a virus scanner may, or you may not change it",
            ", and where that fails too, end the program that holds the file first",
        )
    } else {
        ("", "")
    };
    io::Error::new(
        error.kind(),
        format!(
            "{} cannot be moved{why}. Now {stands}. Run setup again{first}: {error}",
            path.display()
        ),
    )
}

/// Removes `path`, and tries again [`REMOVE_TRIES`] times with `pause` between two tries while the
/// system refuses. Whether it is gone.
fn removed(path: &Path, pause: &dyn Fn(Duration)) -> bool {
    for tried in 1..=REMOVE_TRIES {
        match fs::remove_file(path) {
            Ok(()) => return true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
            Err(_) if tried < REMOVE_TRIES => pause(REMOVE_PAUSE),
            Err(_) => {}
        }
    }
    false
}

/// Removes `path` where it is there.
fn remove_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Whether two paths name one file, as the system resolves them: on the systems that have file
/// modes by its device and its number, and on Windows by the final path that the system gives for
/// each. Two paths of which one is not there name no one file.
pub fn same_file(one: &Path, other: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        match (fs::metadata(one), fs::metadata(other)) {
            (Ok(one), Ok(other)) => one.dev() == other.dev() && one.ino() == other.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        match (fs::canonicalize(one), fs::canonicalize(other)) {
            (Ok(one), Ok(other)) => one == other,
            _ => false,
        }
    }
}

/// Removes the binary of a layout, and every file `<name>.old` and `<name>.new` beside it, each
/// tried again with `pause` between two tries while the system refuses. A file that is not there
/// is no error. The first file that stays held is the error.
pub fn remove(target: &Path, pause: &dyn Fn(Duration)) -> io::Result<()> {
    for path in [
        target.to_path_buf(),
        beside(target, OLD),
        beside(target, NEW),
    ] {
        if !removed(&path, pause) {
            return remove_if_there(&path).map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!(
                        "{} is still held, as by a hook that runs it: {error}",
                        path.display()
                    ),
                )
            });
        }
    }
    Ok(())
}

/// Removes the folders that setup made, the innermost first, where each is empty. A folder that
/// holds anything is left, and so is every folder above it.
pub fn remove_folders(made: &[PathBuf]) {
    let mut made: Vec<&PathBuf> = made.iter().collect();
    made.sort_by_key(|folder| std::cmp::Reverse(folder.components().count()));
    for folder in made {
        // A folder that holds anything is refused by the system, and so is each above it.
        let _ = fs::remove_dir(folder);
    }
}

/// The files beside `target` that an upgrade or a stopped setup left: `<name>.old` and
/// `<name>.new`.
pub fn leftovers(target: &Path) -> Vec<PathBuf> {
    [beside(target, OLD), beside(target, NEW)]
        .into_iter()
        .filter(|path| path.exists())
        .collect()
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    /// A pause that waits for nothing.
    fn no_pause(_: Duration) {}

    /// The bytes of an invented program.
    const PROGRAM: &[u8] = b"an invented program\n";

    /// The bytes of the program that it replaces.
    const OLDER: &[u8] = b"an older program\n";

    #[test]
    fn a_new_file_carries_no_mark_of_the_download() {
        let folder = Home::new("setup-binary-marks").expect("a folder of the test");
        let source = folder.folder().join("download").join("hive");
        fs::create_dir_all(source.parent().expect("a folder")).expect("the folder is made");
        fs::write(&source, PROGRAM).expect("the download is written");
        let marked = mark(&source);
        let target = folder.folder().join("bin").join("hive");
        let placed = place(&source, &target, &no_pause).expect("the binary is placed");
        assert_eq!(
            placed,
            Placed::Written {
                made: vec![folder.folder().join("bin")]
            }
        );
        assert_eq!(fs::read(&target).expect("the program reads"), PROGRAM);
        if marked {
            assert!(
                !has_mark(&target),
                "the new file carries no mark of the download"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&target)
                .expect("it is there")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755, "the program may be run by its user");
        }
        assert!(leftovers(&target).is_empty(), "nothing is left beside it");
    }

    /// Marks a file as a download, as the system marks one: `Zone.Identifier` on Windows, and
    /// `com.apple.quarantine` on macOS. Whether the system took the mark.
    fn mark(file: &Path) -> bool {
        if cfg!(windows) {
            let mut stream = file.as_os_str().to_owned();
            stream.push(":Zone.Identifier");
            fs::write(&stream, "[ZoneTransfer]\r\nZoneId=3\r\n").is_ok() && has_mark(file)
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("/usr/bin/xattr")
                .args(["-w", "com.apple.quarantine", "0081;00000000;Hive;"])
                .arg(file)
                .status()
                .is_ok_and(|status| status.success())
                && has_mark(file)
        } else {
            false
        }
    }

    /// Whether a file carries the mark of a download.
    fn has_mark(file: &Path) -> bool {
        if cfg!(windows) {
            let mut stream = file.as_os_str().to_owned();
            stream.push(":Zone.Identifier");
            Path::new(&stream).exists()
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("/usr/bin/xattr")
                .args(["-p", "com.apple.quarantine"])
                .arg(file)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        } else {
            false
        }
    }

    #[test]
    fn the_running_binary_is_left_in_place() {
        let this = std::env::current_exe().expect("the test names its program");
        let before = fs::read(&this).expect("the program reads");
        assert_eq!(
            place(&this, &this, &no_pause).expect("placing a program onto itself is done"),
            Placed::Same
        );
        assert_eq!(fs::read(&this).expect("the program reads"), before);
        assert!(leftovers(&this).is_empty(), "nothing is written beside it");
    }

    #[test]
    fn a_program_in_place_is_replaced_and_nothing_is_left() {
        let folder = Home::new("setup-binary-replace").expect("a folder of the test");
        let source = folder.folder().join("hive-new");
        fs::write(&source, PROGRAM).expect("the new program is written");
        let target = folder.folder().join("bin").join("hive");
        fs::create_dir_all(target.parent().expect("a folder")).expect("the folder is made");
        fs::write(&target, b"an older program\n").expect("the older program is written");
        assert_eq!(
            place(&source, &target, &no_pause).expect("the program is replaced"),
            Placed::Replaced { left: None }
        );
        assert_eq!(fs::read(&target).expect("the program reads"), PROGRAM);
        assert!(leftovers(&target).is_empty());
        remove(&target, &no_pause).expect("the program is removed");
        assert!(!target.exists());
        remove_folders(&[target.parent().expect("a folder").to_path_buf()]);
        assert!(
            !folder.folder().join("bin").exists(),
            "an empty folder goes"
        );
    }

    /// A folder with an older program in place, the program that replaces it, and the path of the first.
    fn older(name: &str) -> (Home, PathBuf, PathBuf) {
        let folder = Home::new(name).expect("a folder of the test");
        let source = folder.folder().join("hive-new");
        fs::write(&source, PROGRAM).expect("the new program is written");
        let target = folder.folder().join("hive");
        fs::write(&target, OLDER).expect("the older program is written");
        (folder, source, target)
    }

    #[test]
    fn a_move_that_fails_for_another_reason_is_not_tried_again() {
        let (_folder, source, target) = older("setup-binary-full");
        let new = beside(&target, NEW);
        let error = place_by(
            &source,
            &target,
            &|_| panic!("it is tried again"),
            &|from, to| {
                if from == new {
                    return Err(io::ErrorKind::StorageFull.into());
                }
                fs::rename(from, to)
            },
        )
        .expect_err("the new program does not take the name");
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read(&target).expect("the program reads"), OLDER);
        assert_eq!(leftovers(&target), [new]);
    }

    /// Only Windows refuses to move a file that another program holds open.
    #[cfg(windows)]
    mod held {
        use std::cell::{Cell, RefCell};
        use std::os::windows::fs::OpenOptionsExt as _;

        use super::*;

        /// The pauses of a move that is refused at every try.
        const EVERY: u32 = REMOVE_TRIES - 1;

        /// What is held of a case, by its ending, and until which pause.
        type Holds = &'static [(&'static str, u32)];

        /// Holds `path` as a scanner does: others read it, and none moves or removes it.
        fn hold(path: &Path) -> fs::File {
            // FILE_SHARE_READ, without FILE_SHARE_DELETE.
            let mut options = fs::OpenOptions::new();
            options.read(true).share_mode(1);
            options.open(path).expect("the file is held")
        }

        /// Places the new program while each file of `holds` is held from the first move of it on, and
        /// let go after so many pauses in all, and where a hook runs the program in place, onto which Windows moves none.
        /// The answer, and the pauses.
        fn placed(
            source: &Path,
            target: &Path,
            holds: &[(PathBuf, u32)],
        ) -> (io::Result<Placed>, u32) {
            let held: Vec<RefCell<Option<fs::File>>> =
                holds.iter().map(|_| RefCell::new(None)).collect();
            let met: Vec<Cell<bool>> = holds.iter().map(|_| Cell::new(false)).collect();
            let paused = Cell::new(0);
            let done = place_by(
                source,
                target,
                &|_| {
                    paused.set(paused.get() + 1);
                    for ((_, until), held) in holds.iter().zip(&held) {
                        if paused.get() >= *until {
                            held.replace(None);
                        }
                    }
                },
                &|from, to| {
                    if to == target && target.exists() {
                        let refused = windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
                        return Err(io::Error::from_raw_os_error(refused.cast_signed()));
                    }
                    for (((path, _), held), met) in holds.iter().zip(&held).zip(&met) {
                        if from == path && !met.replace(true) {
                            held.replace(Some(hold(path)));
                        }
                    }
                    fs::rename(from, to)
                },
            );
            (done, paused.get())
        }

        /// Where nothing holds the program in place, the new one takes its name in one move, and the name is never without
        /// a program: a hook that starts in between finds one.
        #[test]
        fn a_program_that_nothing_runs_is_replaced_in_one_move() {
            let (_folder, source, target) = older("setup-binary-one-move");
            let moves = RefCell::new(Vec::new());
            let done = place_by(&source, &target, &no_pause, &|from, to| {
                moves.borrow_mut().push((from.to_owned(), to.to_owned()));
                fs::rename(from, to)
            });
            assert_eq!(
                done.expect("the program is replaced"),
                Placed::Replaced { left: None }
            );
            assert_eq!(moves.take(), [(beside(&target, NEW), target.clone())]);
            assert_eq!(fs::read(&target).expect("the program reads"), PROGRAM);
        }

        /// A program that runs is replaced all the same, in two moves: Windows refuses the one onto it.
        #[test]
        fn a_program_that_runs_is_moved_aside() {
            let (_folder, source, target) = older("setup-binary-runs");
            let system = std::env::var_os("SystemRoot").expect("the folder of the system");
            let sort = Path::new(&system).join("System32").join("sort.exe");
            fs::write(&target, fs::read(sort).expect("a program of the system"))
                .expect("the program is in place");
            // It reads its input, which stays open, and so runs until the end of the test.
            let mut runs = std::process::Command::new(&target)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("the program in place runs");
            let done = place(&source, &target, &no_pause);
            let old = beside(&target, OLD);
            let read = fs::read(&target).expect("the program reads");
            drop(runs.stdin.take());
            runs.wait().expect("the program ends");
            assert_eq!(
                done.expect("the program is replaced"),
                Placed::Replaced { left: Some(old) }
            );
            assert_eq!(read, PROGRAM);
        }

        #[test]
        fn a_file_that_is_let_go_after_two_tries_is_moved() {
            for ending in [None, Some(NEW)] {
                let (_folder, source, target) = older("setup-binary-let-go");
                let path = ending.map_or_else(|| target.clone(), |ending| beside(&target, ending));
                let (done, paused) = placed(&source, &target, &[(path, 2)]);
                assert_eq!(
                    done.expect("the program is replaced"),
                    Placed::Replaced { left: None },
                    "{ending:?}"
                );
                assert_eq!(paused, 2, "{ending:?}");
                assert_eq!(fs::read(&target).expect("the program reads"), PROGRAM);
            }
        }

        #[test]
        fn a_first_program_that_is_held_for_two_tries_is_written() {
            let (_folder, source, target) = older("setup-binary-first");
            fs::remove_file(&target).expect("no program is in place");
            let (done, paused) = placed(&source, &target, &[(beside(&target, NEW), 2)]);
            assert_eq!(
                done.expect("the program is written"),
                Placed::Written { made: Vec::new() }
            );
            assert_eq!(paused, 2);
            assert_eq!(fs::read(&target).expect("the program reads"), PROGRAM);
        }

        #[test]
        fn past_every_try_the_old_program_stands_and_the_error_says_why() {
            // What is held, by its ending, until which pause, how many there are, and what is left
            // beside the program.
            const GOOD: u32 = u32::MAX;
            let cases: [(&str, Holds, u32, &[&str]); 4] = [
                ("the program in place", &[("", GOOD)], EVERY, &[NEW]),
                ("the new one", &[(NEW, GOOD)], EVERY, &[NEW]),
                (
                    "the new one, and the old one for two tries of its way back",
                    &[(NEW, GOOD), (OLD, EVERY + 2)],
                    EVERY + 2,
                    &[NEW],
                ),
                (
                    "both for good, so the old one is copied",
                    &[(NEW, GOOD), (OLD, GOOD)],
                    2 * EVERY,
                    &[OLD, NEW],
                ),
            ];
            for (what, holds, pauses, left) in cases {
                let (_folder, source, target) = older("setup-binary-stands");
                let holds: Vec<_> = holds
                    .iter()
                    .map(|(ending, until)| match *ending {
                        "" => (target.clone(), *until),
                        ending => (beside(&target, ending), *until),
                    })
                    .collect();
                let (done, paused) = placed(&source, &target, &holds);
                let error = done.expect_err(what).to_string();
                assert_eq!(paused, pauses, "{what}");
                assert_eq!(
                    fs::read(&target).expect("the program reads"),
                    OLDER,
                    "{what}"
                );
                let left: Vec<PathBuf> = left.iter().map(|left| beside(&target, left)).collect();
                assert_eq!(leftovers(&target), left, "{what}");
                assert!(error.contains("another program holds it"), "{error}");
                assert!(error.contains("Run setup again"), "{error}");
            }
        }
    }

    #[test]
    fn leftovers_are_found() {
        let folder = Home::new("setup-binary-left").expect("a folder of the test");
        let target = folder.folder().join("hive.exe");
        assert!(leftovers(&target).is_empty());
        fs::write(beside(&target, OLD), PROGRAM).expect("an old program is left");
        assert_eq!(leftovers(&target), [folder.folder().join("hive.exe.old")]);
        fs::write(beside(&target, NEW), PROGRAM).expect("a new program is left");
        assert_eq!(
            leftovers(&target),
            [
                folder.folder().join("hive.exe.old"),
                folder.folder().join("hive.exe.new")
            ]
        );
        remove(&target, &no_pause).expect("the leftovers are removed with the program");
        assert!(leftovers(&target).is_empty());
    }

    #[test]
    fn a_folder_that_holds_more_is_left() {
        let folder = Home::new("setup-binary-folders").expect("a folder of the test");
        let outer = folder.folder().join("outer");
        let inner = outer.join("bin");
        fs::create_dir_all(&inner).expect("the folders are made");
        fs::write(outer.join("the person's"), PROGRAM).expect("a file of the person's");
        remove_folders(&[outer.clone(), inner.clone()]);
        assert!(!inner.exists(), "the empty folder goes");
        assert!(
            outer.is_dir(),
            "the folder that holds a file of the person's stays"
        );
    }
}
