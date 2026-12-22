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
//! - on Windows it is moved aside to `<bin>/<name>.old` first, which Windows allows while a hook
//!   still runs it, where it does not allow the move onto it. The new file takes its name, and the
//!   old one is removed. A removal that the system refuses, because a hook still runs it, is tried
//!   again [`REMOVE_TRIES`] times, with the pause that the caller gives between two tries
//!   ([`REMOVE_PAUSE`] on `crate::daemon::sources::pause`). An old file that is still held then is
//!   left and said, and the next setup or undo removes it. `hive doctor` names it.
//!
//! The folders that it makes are returned outermost first, for the record.

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often the removal of a binary that was moved aside is tried.
pub const REMOVE_TRIES: u32 = 20;

/// The pause between two tries of a removal.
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

/// Puts the bytes of `source` in place as `target`, as the module doc says. `pause` is what is
/// done between two tries of a removal.
pub fn place(source: &Path, target: &Path, pause: &dyn Fn(Duration)) -> io::Result<Placed> {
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
        fs::rename(&new, target)?;
        return Ok(Placed::Written { made });
    }
    if cfg!(windows) {
        let old = beside(target, OLD);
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
        fs::rename(target, &old)?;
        if let Err(error) = fs::rename(&new, target) {
            // The old program goes back to its name, so that the hooks that name it still run.
            let _ = fs::rename(&old, target);
            return Err(error);
        }
        let left = (!removed(&old, pause)).then_some(old);
        Ok(Placed::Replaced { left })
    } else {
        fs::rename(&new, target)?;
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
