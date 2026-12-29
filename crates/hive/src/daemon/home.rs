//! The home directory of Hive, and the file in it that says where the API is.
//!
//! The home is the folder that `HIVE_HOME` names, or `.hive` in the home folder of the user. A
//! path is a value: it is joined and never written as text with a separator of one system.
//!
//! # The home
//!
//! A relative home is one below the folder in which the command runs, and it is made whole where it
//! is first known ([`here`], [`whole`]). The daemon that a command starts works in its home and not in
//! the folder of the command, and a hook that it gives a session runs in the folder of that session:
//! each of them would read a relative path as another home, and make it.
//!
//! Where Hive makes its home, it makes it for its user alone: on the systems that have file modes
//! with the mode `0700`, and on Windows with a protected DACL that gives the user and SYSTEM every
//! right, hands both down to what is made in the home, and names no other principal. The owner of
//! the home is set to the user, since the token of an elevated process would make the
//! Administrators its owner. The folders above the home that are missing are made as the system
//! makes a folder, and a home that exists keeps the rights it has.
//!
//! # The file
//!
//! The daemon writes `api.json` once it listens, and removes it when it stops. The file is written
//! beside its place and moved onto it, so a reader sees no half of it, and no other user reads it,
//! wherever the home lies. The file beside is created anew at each start: one that an earlier start
//! left is removed first, since a file that is opened keeps the rights it has. On the systems that
//! have file modes it is created with the mode `0600`. On Windows it is created with a protected
//! DACL that names its owner, the user of the daemon, and SYSTEM alone, so that it takes none of
//! the rights that its folder hands down: a home outside the user's profile, in a folder that every
//! user of the computer reads, gives them no token. The move keeps the rights of the file.
//!
//! Every other file of the home that holds a secret is written the same way ([`write_own_file`]),
//! and a file of its name that was there gives up its rights with its place: on Windows one that
//! is marked read-only loses the mark first, since the system refuses to replace it.
//!
//! A file that the daemon keeps, `ids.json` and the files of the spool among them, reaches the
//! disk whole before it takes its name: its bytes are synced before the move, and the folder after
//! it, so that a loss of power leaves the old file or the new one, and never an empty one under the
//! name. On Windows the folder is opened as a folder is opened for its entries
//! (`FILE_FLAG_BACKUP_SEMANTICS`) and flushed; a file system that flushes no folder, as one of a
//! network may be, keeps the move as it keeps every other. The files of the record of the hooks
//! taken are the ones that the daemon writes a line at a time: each is created under its name,
//! readable by its owner alone, and its lines are not synced (`taken.rs`).
//!
//! # The readers
//!
//! The proof of an answer shows that it comes from the program that `api.json` names, so whoever
//! may write the file decides where a hook goes. Another user who may write in a home, as in one
//! made in a folder that every user may change, could put an `api.json` of their own there while
//! the daemon is stopped, and be sent the input of every hook. So a reader takes the file only
//! where it is the user's own, as OpenSSH takes its own files. It opens the file without following
//! a link and without waiting on it (`O_NOFOLLOW` and `O_NONBLOCK` on the systems that have file
//! modes, `FILE_OPEN_REPARSE_POINT` on Windows), and judges what it opened.
//!
//! On Windows an open waits for the break of an oplock that another program holds on the file,
//! and the open of the Win32 calls has no flag that ends that wait: a user who may write into the
//! home could hold every hook at its open until the harness gives up. So the reader opens the file
//! through `NtCreateFile` with `FILE_COMPLETE_IF_OPLOCKED`, and a file under such an oplock, whose
//! open the system completes at once with `STATUS_OPLOCK_BREAK_IN_PROGRESS`, is closed unread and
//! refused as `WouldBlock`: the shim spools its hook, and a client says that the file is held.
//! Nothing waits for time.
//!
//! What the reader judges of what it opened:
//!
//! - it is a plain file and no link, so no FIFO, folder or device;
//! - its owner is the user that reads it, or root on the systems that have file modes, or SYSTEM
//!   or the Administrators on Windows;
//! - no one else may change what it holds or who may: on the systems that have file modes no
//!   write bit is set for its group or for others, and on Windows no ACE of its DACL that applies
//!   to the file lets a SID other than those that may own it write its data, its DACL or its owner.
//!
//! It then reads at most [`API_FILE_MOST`] bytes. A client takes a file that fails as no daemon of
//! the user's own ([`NotOwn`]), as it takes a home without the file, or a file whose port no one
//! listens on. The daemon reads its own file so once it has written it, and does not serve behind a
//! file that its clients refuse (the module doc of `listen.rs`, The start).
//!
//! # The appended file
//!
//! The appended file of the spool (`spool.rs`) is opened by every writer of a hook, the shim
//! among them, and holds the input of the hooks. A writer opens it as a reader opens `api.json`,
//! without following a link and without waiting on it, and creates it readable by its owner alone
//! where it is not there, in one call; on Windows through `NtCreateFile` with
//! `FILE_COMPLETE_IF_OPLOCKED`, so that a file under an oplock of another program is closed
//! unwritten and refused as `WouldBlock`, and the writer keeps its frame apart (`spool.rs`, The
//! appended file). It judges what it opened as a reader does, and refuses as well a file that
//! others may read: on the systems that have file modes one with a read bit for its group or for
//! others, and on Windows one with an ACE that lets a SID other than those that may own it read
//! its data. A file refused so is written into by no writer ([`NotOwn`]), so a file that another
//! put in the place of the appended file is given neither the input of a hook nor a frame of the
//! user's.
//!
//! # A home that others may write
//!
//! The readers judge the file and not the home, so a home that others may write still serves, but
//! another user could put a file of their own there while the daemon is stopped, or hold its open.
//! The daemon says so once at its start ([`others_may_write`], [`rights_line`]): on the systems
//! that have file modes where the home's group or others may write it, or its owner is another user
//! than the daemon's and root; on Windows where its owner is none of the user, SYSTEM and the
//! Administrators, or an ACE of its DACL that applies to it lets another principal write into it.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use hive_api::contract::door::{API_FILE, ApiFile};

/// The variable that names the home.
pub const HOME_VAR: &str = "HIVE_HOME";

/// The most bytes of `api.json` that a reader reads: far over what the daemon writes, which is
/// under 200 bytes, so that a later revision may add to it.
pub const API_FILE_MOST: usize = 64 * 1024;

/// Why an `api.json` is not the user's own, so that a client takes it as no daemon (the module doc,
/// The readers).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotOwn {
    /// It is a link, which the reader does not follow.
    Link,
    /// It is no plain file: a FIFO, a folder or a device.
    NotAFile,
    /// Its owner is another user.
    Owner,
    /// Others may change what it holds, or who may.
    Writable,
    /// Others may read what it holds, which a file of the home that holds the input of hooks
    /// refuses: the appended file of the spool.
    Readable,
    /// It holds more bytes than its reader reads, which this bound names: [`API_FILE_MOST`] for
    /// `api.json`, and the bound of its reader for another file of the home.
    TooLarge(usize),
}

impl fmt::Display for NotOwn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Link => f.write_str("it is a link"),
            Self::NotAFile => f.write_str("it is no plain file"),
            Self::Owner => f.write_str("its owner is another user"),
            Self::Writable => f.write_str("others may change it"),
            Self::Readable => f.write_str("others may read it"),
            Self::TooLarge(most) => write!(f, "it holds more than {most} bytes"),
        }
    }
}

impl std::error::Error for NotOwn {}

impl From<NotOwn> for io::Error {
    fn from(why: NotOwn) -> Self {
        Self::new(io::ErrorKind::InvalidData, why)
    }
}

impl NotOwn {
    /// The one that `error` carries, where it is one.
    pub fn of(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref::<Self>().copied()
    }
}

/// The home: what the variable names, or `.hive` under the home folder of the user.
pub fn home(named: Option<OsString>, user_home: Option<PathBuf>) -> Option<PathBuf> {
    match named {
        Some(named) if !named.is_empty() => Some(PathBuf::from(named)),
        _ => user_home.map(|folder| folder.join(".hive")),
    }
}

/// The home of this process, as a whole path ([`whole`]). There is none where it is relative and the
/// folder of this process is not known.
pub fn here() -> Option<PathBuf> {
    home(std::env::var_os(HOME_VAR), std::env::home_dir()).and_then(|home| whole(home).ok())
}

/// The home `home` as a whole path: a relative one is below the folder in which this process runs,
/// and a whole one stays as it is written.
///
/// # Errors
///
/// Where the home is relative and the folder of this process is not known.
pub fn whole(home: PathBuf) -> io::Result<PathBuf> {
    if home.is_absolute() {
        Ok(home)
    } else {
        std::path::absolute(home)
    }
}

/// Writes `api.json` into the home, which it makes where it is missing (the module doc, The home).
pub fn write_api_file(home: &Path, file: &ApiFile) -> io::Result<()> {
    let text = serde_json::to_vec(file).map_err(io::Error::other)?;
    write_own_file(home, API_FILE, &text).map(|_| ())
}

/// Writes the file `name` of the home, which it makes where it is missing, as `api.json` is
/// written: beside its place, readable by its owner alone, and moved onto its place, which a file
/// of that name gives up whatever rights it had (the module doc, The file). It gives the path of
/// the file. A `name` that is not one plain name of a file, as one with a separator, `.`, `..`, a
/// colon or nothing in it, is refused as `InvalidInput`, and nothing is written.
///
/// It is the way of the daemon for every file of the home that holds a secret, for callers outside
/// the daemon too: `hive open` writes the page with the code that opens the web UI once by it
/// (block B17).
pub fn write_own_file(home: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    named_plainly(name)?;
    make_home(home)?;
    written_in(home, name, bytes, &|| true)
}

/// Writes the file `name` of a home that a daemon holds, as [`write_own_file`] does, but only while `stands`
/// says that the home at the path is that daemon's still. It asks before it writes anything, and once more when
/// the file lies whole beside its place. So a home that was deleted under the daemon is not made again, and a
/// file of another home at the path is not replaced. Where it is not the daemon's any more, nothing stays beside
/// the place, and the error is of the kind `NotFound`.
pub(crate) fn write_in_its_home(
    home: &Path,
    name: &str,
    bytes: &[u8],
    stands: &dyn Fn() -> bool,
) -> io::Result<PathBuf> {
    named_plainly(name)?;
    if stands() {
        written_in(home, name, bytes, stands)
    } else {
        Err(went(home))
    }
}

/// Refuses a name that leaves the home or names no file.
fn named_plainly(name: &str) -> io::Result<()> {
    if is_plain_name(name) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{name:?} is no plain name of a file of the home"),
    ))
}

/// The error of a write into a home that is not the daemon's any more.
pub(crate) fn went(home: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!(
            "the home {} is not there any more, or another is at its path",
            home.display()
        ),
    )
}

/// Writes the file `name` into the folder `home`, beside its place and then onto it, where `stands` says right
/// before the move that the home is the one that is meant.
fn written_in(
    home: &Path,
    name: &str,
    bytes: &[u8],
    stands: &dyn Fn() -> bool,
) -> io::Result<PathBuf> {
    let beside = home.join(format!("{name}.new"));
    let place = home.join(name);
    // A file that an earlier write left beside keeps the rights it has, so it goes first, and the
    // file is created where none is: a file that comes back in between fails the write.
    match fs::remove_file(&beside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    written_whole(&beside, bytes)?;
    if !stands() {
        let _ = fs::remove_file(&beside);
        return Err(went(home));
    }
    moved(&beside, &place)?;
    noted(Step::Moved);
    synced_folder(&place)?;
    Ok(place)
}

/// Whether `name` is one plain name of a file: not empty, not `.` or `..`, and without a separator
/// of any system, a colon, which names a stream of a file on Windows, or a zero.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// Writes `bytes` into the file `path`, which is not there, readable by its owner alone, and
/// syncs them to the disk, so that the file is whole before it is moved onto its place (the module
/// doc, The file).
fn written_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = created(path)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    noted(Step::FileSynced);
    Ok(())
}

/// A step of a write of a file of the home that reaches the disk whole (the module doc, The file).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// The bytes of the file beside its place reached the disk.
    FileSynced,
    /// The file was moved onto its place.
    Moved,
    /// The folder of the place reached the disk.
    FolderSynced,
}

#[cfg(test)]
thread_local! {
    /// The steps of the writes of this thread, in their order, which a test reads.
    static STEPS: std::cell::RefCell<Vec<Step>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Notes `step` where a test runs, so that it sees the order of the steps; nothing otherwise.
fn noted(step: Step) {
    #[cfg(test)]
    STEPS.with(|steps| steps.borrow_mut().push(step));
    #[cfg(not(test))]
    let _ = step;
}

/// Syncs the folder of `path` to the disk, so that the move of a file onto `path` outlasts a loss
/// of power (the module doc, The file). A file system that flushes no folder is no error.
fn synced_folder(path: &Path) -> io::Result<()> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    match folder_of(folder).and_then(|folder| folder.sync_all()) {
        Err(error) if flushes_no_folder(&error) => Ok(()),
        Err(error) => Err(error),
        Ok(()) => {
            noted(Step::FolderSynced);
            Ok(())
        }
    }
}

/// The folder `folder`, opened so that it may be synced.
#[cfg(unix)]
fn folder_of(folder: &Path) -> io::Result<fs::File> {
    fs::File::open(folder)
}

/// The folder `folder`, opened for its entries, as a folder of Windows is opened to be flushed.
#[cfg(windows)]
fn folder_of(folder: &Path) -> io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    fs::OpenOptions::new()
        .write(true)
        .custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS)
        .open(folder)
}

/// A system with no way to sync a folder has none to give.
#[cfg(not(any(unix, windows)))]
fn folder_of(_folder: &Path) -> io::Result<fs::File> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Whether `error` is that of a file system that syncs no folder, which keeps the move as it keeps
/// every other: on Unix one that refuses the sync of a folder (`EINVAL`), and on Windows one that
/// has no flush of a folder (`ERROR_INVALID_FUNCTION`).
fn flushes_no_folder(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Unsupported
        || (cfg!(unix) && error.raw_os_error() == Some(22))
        || (cfg!(windows) && error.raw_os_error() == Some(1))
}

/// Moves the file `from` onto `to`, which a file there gives up. On Windows a file that is marked
/// read-only refuses to be replaced, so the mark goes and the move is made again.
fn moved(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(error) if cfg!(windows) && error.kind() == io::ErrorKind::PermissionDenied => {
            let mut permissions = fs::metadata(to)
                .map_err(|_| io::Error::from(error.kind()))?
                .permissions();
            #[allow(
                clippy::permissions_set_readonly_false,
                reason = "a file that is replaced, on Windows"
            )]
            permissions.set_readonly(false);
            fs::set_permissions(to, permissions)?;
            fs::rename(from, to)
        }
        other => other,
    }
}

/// Makes the home where it is missing, for its user alone, and the folders above it that are
/// missing as the system makes a folder (the module doc, The home). A home that exists keeps its
/// rights.
fn make_home(home: &Path) -> io::Result<()> {
    if let Some(above) = home.parent().filter(|above| !above.as_os_str().is_empty()) {
        fs::create_dir_all(above)?;
    }
    match made(home) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        other => other,
    }
}

/// Makes the folder at `path`, which is not there, for its user alone: with the mode `0700` on
/// the systems that have file modes (the module doc, The home).
#[cfg(not(windows))]
fn made(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// Creates the file at `path`, which is not there, for writing, readable by its owner alone (the
/// module doc).
#[cfg(not(windows))]
fn created(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

/// Opens the file at `path` to read and to append, with every share of the system, and creates it
/// readable by its owner alone where it is not there, in one call: an open of another meets no
/// instant in which the one that creates the file holds it alone (the module doc, The file). It
/// opens without following a link and without waiting on it (the module doc, The appended file):
/// a link that the system refuses to open so is the error [`NotOwn::Link`].
#[cfg(not(windows))]
fn appended(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true).append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let opened = options.open(path);
    // Linux and macOS refuse to open a link under O_NOFOLLOW with ELOOP, the BSDs with EMLINK.
    #[cfg(unix)]
    if let Err(error) = &opened
        && matches!(error.raw_os_error(), Some(libc::ELOOP | libc::EMLINK))
    {
        return Err(NotOwn::Link.into());
    }
    opened
}

#[cfg(windows)]
use rights::{appended, created, made, opened};

/// Reads `api.json` of the home where it is the user's own (the module doc, The readers). A file
/// that is not is the error [`NotOwn`], and a home without the file the error `NotFound` of the
/// system.
pub fn read_api_file(home: &Path) -> io::Result<ApiFile> {
    let file = opened(&home.join(API_FILE))?;
    let metadata = file.metadata()?;
    if metadata.file_type().is_symlink() {
        return Err(NotOwn::Link.into());
    }
    if !metadata.is_file() {
        return Err(NotOwn::NotAFile.into());
    }
    judged(&file, &metadata)?;
    let mut text = Vec::new();
    file.take(API_FILE_MOST as u64 + 1).read_to_end(&mut text)?;
    if text.len() > API_FILE_MOST {
        return Err(NotOwn::TooLarge(API_FILE_MOST).into());
    }
    serde_json::from_slice(&text).map_err(io::Error::other)
}

/// Opens the file at `path` to read it, without following a link and without waiting on it (the
/// module doc, The readers). A link that the system refuses to open so is the error
/// [`NotOwn::Link`].
#[cfg(not(windows))]
fn opened(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let opened = options.open(path);
    // Linux and macOS refuse to open a link under O_NOFOLLOW with ELOOP, the BSDs with EMLINK.
    #[cfg(unix)]
    if let Err(error) = &opened
        && matches!(error.raw_os_error(), Some(libc::ELOOP | libc::EMLINK))
    {
        return Err(NotOwn::Link.into());
    }
    opened
}

/// Judges the owner of the open file, and whether others may change it (the module doc, The
/// readers).
#[cfg(unix)]
fn judged(_file: &File, metadata: &fs::Metadata) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt as _;
    if !is_own(metadata.uid(), user::effective()) {
        return Err(NotOwn::Owner.into());
    }
    if metadata.mode() & 0o022 != 0 {
        return Err(NotOwn::Writable.into());
    }
    Ok(())
}

/// Judges the owner of the open file, and whether others may change it (the module doc, The
/// readers).
#[cfg(windows)]
fn judged(file: &File, _metadata: &fs::Metadata) -> io::Result<()> {
    rights::judged(file)
}

/// A system with neither file modes nor DACLs gives a reader no owner and no rights to judge.
#[cfg(not(any(unix, windows)))]
fn judged(_file: &File, _metadata: &fs::Metadata) -> io::Result<()> {
    Ok(())
}

/// Judges the open file as [`judged`] does, and refuses as well a file that others may read (the
/// module doc, The appended file).
#[cfg(unix)]
fn judged_private(file: &File, metadata: &fs::Metadata) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt as _;
    judged(file, metadata)?;
    if metadata.mode() & 0o044 != 0 {
        return Err(NotOwn::Readable.into());
    }
    Ok(())
}

/// Judges the open file as [`judged`] does, and refuses as well a file that others may read (the
/// module doc, The appended file).
#[cfg(windows)]
fn judged_private(file: &File, _metadata: &fs::Metadata) -> io::Result<()> {
    rights::judged_private(file)
}

/// A system with neither file modes nor DACLs gives a writer no owner and no rights to judge.
#[cfg(not(any(unix, windows)))]
fn judged_private(_file: &File, _metadata: &fs::Metadata) -> io::Result<()> {
    Ok(())
}

/// Whether a file whose owner is `owner` is the own of the user `user`: one of the user's, or of
/// root's.
#[cfg(unix)]
fn is_own(owner: u32, user: u32) -> bool {
    owner == user || owner == 0
}

/// The user of this process on the systems that have file modes.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the call of the system that names the effective user of this process, which the standard library does not give"
)]
mod user {
    /// The effective user of this process, the owner of what it makes.
    pub(super) fn effective() -> u32 {
        // SAFETY: the call takes nothing, reads the user of the process and cannot fail.
        unsafe { libc::geteuid() }
    }
}

/// Removes `api.json` of the home. A file that is gone already is no error.
pub fn remove_api_file(home: &Path) -> io::Result<()> {
    match fs::remove_file(home.join(API_FILE)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Opens a file of the home that is there to read it and to append to it, without following a
/// link and without waiting on it, as [`read_own`] opens one to read (the module doc, The
/// readers): a segment of the spool, which the drain locks, and reads a frame of at its place
/// (`spool.rs`). A file that another program holds under an oplock on Windows, or under a lease on
/// Linux, is the error `WouldBlock`, and a link the error [`NotOwn::Link`].
pub(crate) fn open_own(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        rights::opened_to_append(path)
    }
    #[cfg(not(windows))]
    {
        let mut options = fs::OpenOptions::new();
        options.read(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let opened = options.open(path);
        // Linux and macOS refuse to open a link under O_NOFOLLOW with ELOOP, the BSDs with EMLINK.
        #[cfg(unix)]
        if let Err(error) = &opened
            && matches!(error.raw_os_error(), Some(libc::ELOOP | libc::EMLINK))
        {
            return Err(NotOwn::Link.into());
        }
        opened
    }
}

/// Cuts a file of the home that is there to its first `end` bytes, in its place, which needs no room on the disk. It opens
/// the file as [`open_own`] does. On Windows that one may append alone, so this asks for the right to write.
pub(crate) fn cut_own(path: &Path, end: u64) -> io::Result<()> {
    #[cfg(windows)]
    let file = rights::opened_to_cut(path)?;
    #[cfg(not(windows))]
    let file = open_own(path)?;
    file.set_len(end)
}

/// Fails where another program has the file of the home at `path` open or holds it under an oplock,
/// and waits for neither. On Windows the removal of a file and a move onto it wait for the break of
/// an oplock that another program holds on it, and no flag of theirs ends that wait. So the file is
/// opened as a reader opens it (the module doc, The readers), but with no share: an open that shares
/// leaves in place an oplock of reading and of the handle, as a scanner or an indexer takes one, for
/// which the move waits all the same. Whatever else the open says is for the removal or the move to
/// meet, and so is an oplock that is taken after it. Elsewhere neither waits.
pub(crate) fn held_by_none(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        rights::held_by_none(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(())
    }
}

/// Makes a folder of the home where it is missing, for its user alone, as the home is made (the
/// module doc, The home): the folder of the logs and those of the spool.
pub(crate) fn make_own_folder(path: &Path) -> io::Result<()> {
    make_home(path)
}

/// Writes a file of the home other than `api.json` as `api.json` is written (the module doc, The
/// file): whole beside its place under the name `<name>.new`, readable by its owner alone, synced
/// to the disk, moved onto its place, and its folder synced after the move. The folder of the file
/// is there.
pub(crate) fn write_own(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "the path of a file names no file",
        )
    })?;
    let mut beside = name.to_os_string();
    beside.push(".new");
    let beside = path.with_file_name(beside);
    match fs::remove_file(&beside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    written_whole(&beside, bytes)?;
    fs::rename(&beside, path)?;
    noted(Step::Moved);
    synced_folder(path)
}

/// Creates the file at `path`, which is not there, for writing, readable by its owner alone, as the
/// file beside `api.json` is created (the module doc, The file): a file of the record of the hooks
/// taken (`taken.rs`). A file of the name that is there fails it.
pub(crate) fn create_own(path: &Path) -> io::Result<File> {
    created(path)
}

/// Creates the file at `path`, which is not there, for writing, readable by its owner alone, as
/// [`create_own`] does, for a writer that renames it through its handle before it closes it: the
/// segment that a writer of the spool keeps apart (`spool.rs`, The appended file). On Windows the
/// handle holds the right of deletion, which a rename by the handle needs, and the shares of
/// reading, writing and deleting: a pass of the drain opens the file under its new name before
/// the writer closes it, and another program that opens the file meanwhile without the share of
/// deletion is refused, rather than refuse the rename. A file of the name that is there fails it.
pub(crate) fn create_own_to_rename(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        rights::created_to_rename(path)
    }
    #[cfg(not(windows))]
    {
        created(path)
    }
}

/// Opens the file at `path` to read and to append, and creates it readable by its owner alone
/// where it is not there, in one call, so that no writer meets the file while another creates it:
/// the appended file of the spool (`spool.rs`), to which several processes write at once. It opens
/// without following a link and without waiting on it, and takes a file that is there only where
/// it is the user's own and others may neither change it nor read it (the module doc, The appended
/// file): one that is not is the error [`NotOwn`], and one that another program holds under an
/// oplock on Windows the error `WouldBlock`.
pub(crate) fn append_own(path: &Path) -> io::Result<File> {
    let file = appended(path)?;
    let metadata = file.metadata()?;
    if metadata.file_type().is_symlink() {
        return Err(NotOwn::Link.into());
    }
    if !metadata.is_file() {
        return Err(NotOwn::NotAFile.into());
    }
    judged_private(&file, &metadata)?;
    Ok(file)
}

/// Reads a file of the home other than `api.json`, at most `most` bytes, where it is the user's own
/// as a reader takes `api.json` (the module doc, The readers).
pub(crate) fn read_own(path: &Path, most: usize) -> io::Result<Vec<u8>> {
    let file = opened(path)?;
    let metadata = file.metadata()?;
    if metadata.file_type().is_symlink() {
        return Err(NotOwn::Link.into());
    }
    if !metadata.is_file() {
        return Err(NotOwn::NotAFile.into());
    }
    judged(&file, &metadata)?;
    let mut bytes = Vec::new();
    file.take(most as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > most {
        return Err(NotOwn::TooLarge(most).into());
    }
    Ok(bytes)
}

/// Whether others may write into the home (the module doc, A home that others may write).
#[cfg(unix)]
pub fn others_may_write(home: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = fs::metadata(home)?;
    Ok(!is_own(metadata.uid(), user::effective()) || metadata.mode() & 0o022 != 0)
}

/// Whether others may write into the home (the module doc, A home that others may write).
#[cfg(windows)]
pub fn others_may_write(home: &Path) -> io::Result<bool> {
    rights::others_may_write(home)
}

/// A system with neither file modes nor DACLs says nothing of who may write.
#[cfg(not(any(unix, windows)))]
pub fn others_may_write(_home: &Path) -> io::Result<bool> {
    Ok(false)
}

/// The line that the daemon says once at its start where others may write into its home, or `None`
/// where they may not, or where the rights of the home do not read (the module doc, A home that
/// others may write).
pub fn rights_line(home: &Path) -> Option<String> {
    others_may_write(home).ok()?.then(|| {
        format!(
            "hive daemon: others may write into the home {}: another user could put an api.json of their own there while the daemon is stopped, or hold its open. Make the home writable by its user alone.",
            home.display()
        )
    })
}

/// The user of this process as Windows itself names it: the text of the SID of the token, such as
/// `S-1-5-21-...`. No variable takes part, since any program above may have set those.
#[cfg(windows)]
pub(crate) fn user_sid() -> io::Result<String> {
    rights::written(&rights::user()?)
}

/// The rights of the home and of `api.json` on Windows (the module doc): a protected DACL that
/// names their owner and SYSTEM alone, and the judgement of a reader of the owner and the DACL of
/// `api.json`. The standard library makes a file or a folder with the rights that its folder hands
/// down and reads no rights, so this is done through the calls of Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make the home and api.json with a DACL of their own, open api.json without a wait on an oplock, and read the owner and the DACL of api.json and of the home, which the standard library does not give"
)]
mod rights {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
    use windows_sys::Wdk::Storage::FileSystem::{
        FILE_COMPLETE_IF_OPLOCKED, FILE_OPEN, FILE_OPEN_IF, FILE_OPEN_REPARSE_POINT,
        FILE_SYNCHRONOUS_IO_NONALERT, NtCreateFile,
    };
    use windows_sys::Win32::Foundation::{
        ERROR_SHARING_VIOLATION, ERROR_SUCCESS, GENERIC_ALL, GENERIC_READ, GENERIC_WRITE, HANDLE,
        INVALID_HANDLE_VALUE, LocalFree, OBJ_CASE_INSENSITIVE, RtlNtStatusToDosError,
        STATUS_OPLOCK_BREAK_IN_PROGRESS, UNICODE_STRING,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, GetSecurityInfo, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_REVISION, ACL_SIZE_INFORMATION,
        AclSizeInformation, AddAccessAllowedAceEx, CONTAINER_INHERIT_ACE, CreateWellKnownSid,
        DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation, GetLengthSid,
        GetTokenInformation, INHERIT_ONLY_ACE, InitializeAcl, InitializeSecurityDescriptor,
        OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        SE_DACL_PROTECTED, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SECURITY_MAX_SID_SIZE,
        SetSecurityDescriptorControl, SetSecurityDescriptorDacl, SetSecurityDescriptorOwner,
        TOKEN_QUERY, TOKEN_USER, TokenUser, WELL_KNOWN_SID_TYPE, WinBuiltinAdministratorsSid,
        WinLocalSystemSid,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CREATE_NEW, CreateDirectoryW, CreateFileW, DELETE, FILE_ALL_ACCESS, FILE_APPEND_DATA,
        FILE_ATTRIBUTE_NORMAL, FILE_READ_DATA, FILE_WRITE_DATA, WRITE_DAC, WRITE_OWNER,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_GENERIC_READ, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, READ_CONTROL,
    };
    use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;
    use windows_sys::Win32::System::SystemServices::{
        ACCESS_ALLOWED_ACE_TYPE, ACCESS_ALLOWED_CALLBACK_ACE_TYPE, ACCESS_DENIED_ACE_TYPE,
        ACCESS_DENIED_CALLBACK_ACE_TYPE, ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE,
        ACCESS_DENIED_OBJECT_ACE_TYPE, SECURITY_DESCRIPTOR_REVISION,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::NotOwn;

    /// A SID in a buffer of its own, aligned as the calls that read it need.
    pub(super) struct Sid(Vec<u32>);

    impl Sid {
        /// The SID as the calls of Windows take it.
        pub(super) fn as_psid(&self) -> PSID {
            self.0.as_ptr().cast_mut().cast()
        }

        /// Its length in bytes.
        fn length(&self) -> usize {
            // SAFETY: the buffer holds a whole SID, which `user` and `well_known` wrote.
            unsafe { GetLengthSid(self.as_psid()) as usize }
        }
    }

    /// The SID of the user of this process.
    pub(super) fn user() -> io::Result<Sid> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: the handle of the current process needs no closing, and the call writes the
        // handle of its token into `token`, which the `OwnedHandle` below closes.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `token` is a handle that the call above opened and that nothing else owns.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut length = 0_u32;
        // SAFETY: a call with no buffer writes only the length that the information needs.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                ptr::null_mut(),
                0,
                &raw mut length,
            )
        };
        // Words of eight bytes, so that the pointer in `TOKEN_USER` is aligned.
        let mut buffer = vec![0_u64; (length as usize).div_ceil(8)];
        // SAFETY: the buffer holds `length` bytes or more.
        let read = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buffer.as_mut_ptr().cast(),
                length,
                &raw mut length,
            )
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call wrote a `TOKEN_USER` at the start of the buffer, whose SID lies in the
        // buffer, and the copy is made before the buffer is dropped.
        unsafe {
            let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let size = GetLengthSid(sid) as usize;
            let mut copy = vec![0_u32; size.div_ceil(4)];
            ptr::copy_nonoverlapping(sid.cast::<u8>(), copy.as_mut_ptr().cast::<u8>(), size);
            Ok(Sid(copy))
        }
    }

    /// The text of a SID, such as `S-1-5-32-545`.
    pub(super) fn written(sid: &Sid) -> io::Result<String> {
        let mut text = ptr::null_mut();
        // SAFETY: the SID is whole, and the call writes a text that it allocated, which is read up
        // to its zero and freed here.
        unsafe {
            if ConvertSidToStringSidW(sid.as_psid(), &raw mut text) == 0 {
                return Err(io::Error::last_os_error());
            }
            let length = (0..).take_while(|at| *text.add(*at) != 0).count();
            let read = String::from_utf16(std::slice::from_raw_parts(text, length));
            LocalFree(text.cast());
            read.map_err(io::Error::other)
        }
    }

    /// The SID of SYSTEM, the account of the system's own services.
    pub(super) fn system() -> io::Result<Sid> {
        well_known(WinLocalSystemSid)
    }

    /// The SID of the Administrators of the computer, `BUILTIN\Administrators`.
    pub(super) fn administrators() -> io::Result<Sid> {
        well_known(WinBuiltinAdministratorsSid)
    }

    /// The SID of a principal that every computer knows.
    fn well_known(kind: WELL_KNOWN_SID_TYPE) -> io::Result<Sid> {
        let mut size = SECURITY_MAX_SID_SIZE;
        let mut sid = vec![0_u32; (size as usize).div_ceil(4)];
        // SAFETY: the buffer holds `size` bytes, the most that any SID takes.
        let made = unsafe {
            CreateWellKnownSid(
                kind,
                ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &raw mut size,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Sid(sid))
    }

    /// The principals that may own `api.json` and change it: the user of this process, SYSTEM and
    /// the Administrators (the module doc, The readers).
    pub(super) fn own() -> io::Result<[Sid; 3]> {
        Ok([user()?, system()?, administrators()?])
    }

    /// Gives `make` the attributes of a file or a folder made for the user of this process alone
    /// (the module doc): its owner is that user, set as such since the token of an elevated process
    /// would make the Administrators the owner, and its protected DACL gives that user and SYSTEM
    /// every right, each ACE with the inheritance `flags`, and names no other principal.
    fn private<T>(flags: u32, make: impl FnOnce(&SECURITY_ATTRIBUTES) -> T) -> io::Result<T> {
        let user = user()?;
        let system = system()?;
        // An ACE is its header and its mask, and then its SID in the place of its last field.
        let ace = |sid: &Sid| size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>() + sid.length();
        let mut words = vec![0_u32; (size_of::<ACL>() + ace(&user) + ace(&system)).div_ceil(4)];
        let size = u32::try_from(words.len() * 4).map_err(io::Error::other)?;
        let acl = words.as_mut_ptr().cast::<ACL>();
        let mut descriptor = SECURITY_DESCRIPTOR::default();
        let described: PSECURITY_DESCRIPTOR = (&raw mut descriptor).cast();
        // SAFETY: the ACL is the buffer `words` of `size` bytes, aligned to four, enough for its
        // two ACEs; the SIDs are whole; and the descriptor, which points to the ACL and to the SID
        // of the user, is used while all three live, in this function.
        let made = unsafe {
            InitializeAcl(acl, size, ACL_REVISION) != 0
                && AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, user.as_psid())
                    != 0
                && AddAccessAllowedAceEx(
                    acl,
                    ACL_REVISION,
                    flags,
                    FILE_ALL_ACCESS,
                    system.as_psid(),
                ) != 0
                && InitializeSecurityDescriptor(described, SECURITY_DESCRIPTOR_REVISION) != 0
                && SetSecurityDescriptorOwner(described, user.as_psid(), 0) != 0
                && SetSecurityDescriptorDacl(described, 1, acl, 0) != 0
                && SetSecurityDescriptorControl(described, SE_DACL_PROTECTED, SE_DACL_PROTECTED)
                    != 0
        };
        if !made {
            return Err(io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).map_err(io::Error::other)?,
            lpSecurityDescriptor: described,
            bInheritHandle: 0,
        };
        Ok(make(&attributes))
    }

    /// A path as Windows takes it, ending with a zero.
    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    /// Creates the file at `path`, which is not there, for writing, with a protected DACL that
    /// gives its owner, the user of this process, and SYSTEM every right and names no other
    /// principal.
    pub(super) fn created(path: &Path) -> io::Result<File> {
        created_with(path, GENERIC_WRITE, 0)
    }

    /// Creates the file at `path`, which is not there, as [`created`] does, with the right of
    /// deletion and the shares of reading, writing and deleting (`create_own_to_rename`).
    pub(super) fn created_to_rename(path: &Path) -> io::Result<File> {
        created_with(
            path,
            GENERIC_WRITE | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        )
    }

    /// Creates the file at `path`, which is not there, with the rights `access` and the shares
    /// `share`, and a protected DACL that gives its owner, the user of this process, and SYSTEM
    /// every right and names no other principal.
    fn created_with(path: &Path, access: u32, share: u32) -> io::Result<File> {
        let wide = wide(path);
        private(0, |attributes| {
            // SAFETY: the name ends with a zero, and the attributes and what they point to live
            // through the call.
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    access,
                    share,
                    attributes,
                    CREATE_NEW,
                    FILE_ATTRIBUTE_NORMAL,
                    ptr::null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the handle is a file that the call above opened and that nothing else owns.
            Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
        })?
    }

    /// Opens the file at `path` to read and to append, with the shares of reading, writing and
    /// deleting, and creates it where it is not there with a protected DACL that gives its owner,
    /// the user of this process, and SYSTEM every right and names no other principal. A file that
    /// is there keeps its own DACL, which its writer judges. A handle with the right to append and
    /// not to write writes at the end alone. It opens without following a link and without waiting
    /// on an oplock that another program holds on the file, as [`opened`] does (the module doc, The
    /// appended file).
    pub(super) fn appended(path: &Path) -> io::Result<File> {
        private(0, |attributes| {
            nt_opened(
                path,
                FILE_GENERIC_READ | FILE_APPEND_DATA,
                FILE_OPEN_IF,
                attributes.lpSecurityDescriptor,
                "the appended file of the spool",
            )
        })?
    }

    /// Makes the folder at `path`, which is not there, with a protected DACL that gives its owner,
    /// the user of this process, and SYSTEM every right, hands both down to what is made in it, and
    /// names no other principal.
    pub(super) fn made(path: &Path) -> io::Result<()> {
        let wide = wide(path);
        private(OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE, |attributes| {
            // SAFETY: the name ends with a zero, and the attributes and what they point to live
            // through the call.
            if unsafe { CreateDirectoryW(wide.as_ptr(), attributes) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        })?
    }

    /// The rights that change what a file holds or who may: a write of its data, of its DACL and
    /// of its owner, and the generic rights that hold a write.
    const WRITES: u32 =
        FILE_WRITE_DATA | FILE_APPEND_DATA | WRITE_DAC | WRITE_OWNER | GENERIC_WRITE | GENERIC_ALL;

    /// Memory that a call of Windows allocated for its caller, freed when it drops.
    struct Local(*mut c_void);

    impl Drop for Local {
        fn drop(&mut self) {
            // SAFETY: the call that allocated the memory hands it to its caller to free with
            // `LocalFree`, and nothing reads it after the drop.
            unsafe { LocalFree(self.0) };
        }
    }

    /// The rights that read what a file holds.
    const READS: u32 = FILE_READ_DATA | GENERIC_READ;

    /// Judges the owner and the DACL of the open file `file` (the module doc, The readers).
    pub(super) fn judged(file: &File) -> io::Result<()> {
        judge(file)?.map_err(io::Error::from)
    }

    /// Judges the owner and the DACL of the open file `file` as [`judged`] does, and refuses as
    /// well one whose DACL lets another read what it holds (the module doc, The appended file).
    pub(super) fn judged_private(file: &File) -> io::Result<()> {
        judge_of(file, true)?.map_err(io::Error::from)
    }

    /// Whether others may write into the folder `home`: its owner is none of those that may own
    /// `api.json`, or its DACL lets another write (the module doc, A home that others may write).
    pub(super) fn others_may_write(home: &Path) -> io::Result<bool> {
        use std::os::windows::fs::OpenOptionsExt as _;
        // A folder is opened with the flag of a backup, and only to read its rights.
        let folder = std::fs::OpenOptions::new()
            .access_mode(READ_CONTROL)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(home)?;
        Ok(judge(&folder)?.is_err())
    }

    /// Opens the file at `path` to read it, without following a link and without waiting on an
    /// oplock that another program holds on it (the module doc, The readers): a file under such an
    /// oplock is closed unread and refused as `WouldBlock`.
    pub(super) fn opened(path: &Path) -> io::Result<File> {
        nt_opened(path, FILE_GENERIC_READ, FILE_OPEN, ptr::null(), "api.json")
    }

    /// Opens the file at `path`, which is there, to read and to append, with the shares of
    /// reading, writing and deleting, without following a link and without waiting on an oplock
    /// that another program holds on it, as [`opened`] does: a segment of the spool (`spool.rs`).
    pub(super) fn opened_to_append(path: &Path) -> io::Result<File> {
        nt_opened(
            path,
            FILE_GENERIC_READ | FILE_APPEND_DATA,
            FILE_OPEN,
            ptr::null(),
            "a segment of the spool",
        )
    }

    /// Opens the file at `path`, which is there, to read and to write, as [`opened_to_append`] does
    /// ([`super::cut_own`]).
    pub(super) fn opened_to_cut(path: &Path) -> io::Result<File> {
        let access = FILE_GENERIC_READ | FILE_WRITE_DATA;
        nt_opened(path, access, FILE_OPEN, ptr::null(), "that is cut")
    }

    /// Fails where another program has the file at `path` open or holds it under an oplock
    /// ([`super::held_by_none`]).
    pub(super) fn held_by_none(path: &Path) -> io::Result<()> {
        let what = "that is to be replaced";
        match nt_opened_sharing(path, (FILE_GENERIC_READ, 0), FILE_OPEN, ptr::null(), what) {
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.raw_os_error() == Some(ERROR_SHARING_VIOLATION.cast_signed()) =>
            {
                Err(error)
            }
            _ => Ok(()),
        }
    }

    /// Opens the file at `path` as [`nt_opened_sharing`] does, with the shares of reading, writing
    /// and deleting.
    fn nt_opened(
        path: &Path,
        access: u32,
        disposition: u32,
        descriptor: *const c_void,
        what: &str,
    ) -> io::Result<File> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        nt_opened_sharing(path, (access, share), disposition, descriptor, what)
    }

    /// Opens the file at `path` with the rights `access`, the shares `share`, and the disposition
    /// `disposition` of `NtCreateFile`, which creates it with the
    /// descriptor `descriptor` where the disposition creates it, without following a link and
    /// without waiting on an oplock that another program holds on it (the module doc, The
    /// readers): a file under such an oplock is closed as it was opened and refused as
    /// `WouldBlock`. `what` names the file in an error.
    fn nt_opened_sharing(
        path: &Path,
        (access, share): (u32, u32),
        disposition: u32,
        descriptor: *const c_void,
        what: &str,
    ) -> io::Result<File> {
        let name = nt_name(path)?;
        let length = u16::try_from(name.len() * 2).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("the path of {what} is longer than the system takes"),
            )
        })?;
        let unicode = UNICODE_STRING {
            Length: length,
            MaximumLength: length,
            Buffer: name.as_ptr().cast_mut(),
        };
        let attributes = OBJECT_ATTRIBUTES {
            Length: u32::try_from(size_of::<OBJECT_ATTRIBUTES>()).map_err(io::Error::other)?,
            RootDirectory: ptr::null_mut(),
            ObjectName: &raw const unicode,
            Attributes: OBJ_CASE_INSENSITIVE,
            SecurityDescriptor: descriptor.cast::<SECURITY_DESCRIPTOR>(),
            SecurityQualityOfService: ptr::null(),
        };
        let mut handle: HANDLE = ptr::null_mut();
        let mut status_block = IO_STATUS_BLOCK::default();
        // SAFETY: the name, the attributes and the descriptor that they point to, where there is
        // one, live through the call, which writes the handle that it opened into `handle` and its
        // status into `status_block`. The handle is synchronous, as `File` takes one.
        let status = unsafe {
            NtCreateFile(
                &raw mut handle,
                access,
                &raw const attributes,
                &raw mut status_block,
                ptr::null(),
                FILE_ATTRIBUTE_NORMAL,
                share,
                disposition,
                FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_REPARSE_POINT | FILE_COMPLETE_IF_OPLOCKED,
                ptr::null(),
                0,
            )
        };
        if status < 0 {
            // SAFETY: the call maps a status to the error of the Win32 calls and reads nothing
            // else.
            let error = unsafe { RtlNtStatusToDosError(status) };
            return Err(io::Error::from_raw_os_error(error.cast_signed()));
        }
        // SAFETY: the status is a success, so the handle is a file that the call opened and that
        // nothing else owns.
        let file = File::from(unsafe { OwnedHandle::from_raw_handle(handle) });
        if status == STATUS_OPLOCK_BREAK_IN_PROGRESS {
            drop(file);
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                format!("another program holds the file {what} under an oplock"),
            ));
        }
        Ok(file)
    }

    /// The name of `path` in the space of names of the system, which `NtCreateFile` takes:
    /// `\??\C:\...` for a path of a drive, `\??\UNC\server\share\...` for a share, and a path that
    /// names the space of the system or of devices, `\\?\` or `\\.\`, under `\??\` as it is.
    fn nt_name(path: &Path) -> io::Result<Vec<u16>> {
        let absolute: Vec<u16> = std::path::absolute(path)?
            .as_os_str()
            .encode_wide()
            .collect();
        let text = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let (prefix, rest) =
            if absolute.starts_with(&text(r"\\?\")) || absolute.starts_with(&text(r"\\.\")) {
                (text(r"\??\"), &absolute[4..])
            } else if absolute.starts_with(&text(r"\\")) {
                (text(r"\??\UNC\"), &absolute[2..])
            } else {
                (text(r"\??\"), &absolute[..])
            };
        Ok(prefix.into_iter().chain(rest.iter().copied()).collect())
    }

    /// Judges the owner and the DACL of the open file or folder `file`: `Ok(Err(why))` where they
    /// let another change it (the module doc, The readers).
    fn judge(file: &File) -> io::Result<Result<(), NotOwn>> {
        judge_of(file, false)
    }

    /// Judges the owner and the DACL of the open file or folder `file` as [`judge`] does, and with
    /// `private` gives `Ok(Err(NotOwn::Readable))` as well where the DACL lets another read what it
    /// holds (the module doc, The appended file).
    fn judge_of(file: &File, private: bool) -> io::Result<Result<(), NotOwn>> {
        let own = own()?;
        let mut owner: PSID = ptr::null_mut();
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the handle is open, with the right to read its rights that a read brings; the
        // owner and the DACL point into the descriptor that the call allocates, which `Local`
        // frees once they are judged.
        let read = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &raw mut owner,
                ptr::null_mut(),
                &raw mut dacl,
                ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        if read != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(read.cast_signed()));
        }
        let _descriptor = Local(descriptor);
        if owner.is_null() || !is_own(owner, &own) {
            return Ok(Err(NotOwn::Owner));
        }
        // A DACL that is null lets everyone do all.
        if dacl.is_null() || granted(dacl, &own, WRITES)? {
            return Ok(Err(NotOwn::Writable));
        }
        if private && granted(dacl, &own, READS)? {
            return Ok(Err(NotOwn::Readable));
        }
        Ok(Ok(()))
    }

    /// Whether `sid`, a whole SID, is one of `own`.
    pub(super) fn is_own(sid: PSID, own: &[Sid]) -> bool {
        // SAFETY: both SIDs are whole.
        own.iter()
            .any(|one| unsafe { EqualSid(sid, one.as_psid()) } != 0)
    }

    /// Whether an ACE of `dacl` that applies to its file gives a SID other than those of `own` one
    /// of the rights `rights`: [`WRITES`], which change what the file holds or who may, or
    /// [`READS`]. An ACE that denies is passed over, and an ACE of a type that the judge does not
    /// read, which the DACL of a file does not hold, counts as one that gives them.
    fn granted(dacl: *const ACL, own: &[Sid], rights: u32) -> io::Result<bool> {
        let mut size = ACL_SIZE_INFORMATION::default();
        let length = u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).map_err(io::Error::other)?;
        // SAFETY: the DACL is whole, and the call writes its sizes into `size`, of `length` bytes.
        if unsafe { GetAclInformation(dacl, (&raw mut size).cast(), length, AclSizeInformation) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        for index in 0..size.AceCount {
            let mut ace: *mut c_void = ptr::null_mut();
            // SAFETY: the index is that of an ACE of the DACL, and the call points `ace` at it.
            if unsafe { GetAce(dacl, index, &raw mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: every ACE begins with its header.
            let header = unsafe { *ace.cast::<ACE_HEADER>() };
            if u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0 {
                // It applies to what is made in a folder, and not to the file.
                continue;
            }
            match u32::from(header.AceType) {
                ACCESS_ALLOWED_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_ACE_TYPE => {
                    let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
                    // SAFETY: an ACE of these types is its header, its mask and its SID, whole.
                    let (mask, sid) = unsafe {
                        (
                            (*allowed).Mask,
                            (&raw mut (*allowed).SidStart).cast::<c_void>(),
                        )
                    };
                    if mask & rights != 0 && !is_own(sid, own) {
                        return Ok(true);
                    }
                }
                ACCESS_DENIED_ACE_TYPE
                | ACCESS_DENIED_OBJECT_ACE_TYPE
                | ACCESS_DENIED_CALLBACK_ACE_TYPE
                | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => {}
                _ => return Ok(true),
            }
        }
        Ok(false)
    }
}

/// What the tests of the crate need of the rights of a file: a file that others may change, a FIFO
/// on the systems that have file modes, and on Windows the DACL of a file or a folder.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;

    /// Lets others change the file at `path`, as an `api.json` that another user put into a home
    /// that they may write: on the systems that have file modes its group and others may write it,
    /// and on Windows the users of the computer, `BUILTIN\Users`.
    pub(crate) fn let_others_write(path: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o666))
                .unwrap_or_else(|why| panic!("others may not write {}: {why}", path.display()));
        }
        #[cfg(windows)]
        acl::set_dacl(
            path,
            &format!("D:P(A;;FA;;;{})(A;;FA;;;SY)(A;;FW;;;BU)", acl::user_text()),
        );
    }

    /// The rights of a file of the home that only its owner may read, as the test of `api.json`
    /// holds them: the mode `0600`, or on Windows a protected DACL of its owner and SYSTEM alone.
    pub(crate) fn is_owners_alone(path: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(path)
                .unwrap_or_else(|why| panic!("{} is there: {why}", path.display()))
                .permissions()
                .mode();
            assert_eq!(
                mode & 0o777,
                0o600,
                "only its owner reads {}",
                path.display()
            );
        }
        #[cfg(windows)]
        {
            let dacl = acl::dacl_of(path);
            assert!(
                dacl.protected
                    && dacl.others.is_empty()
                    && dacl.owned_by_the_user
                    && dacl.names_the_owner
                    && dacl.names_system,
                "{} is owned by its user, and its protected DACL names that owner and SYSTEM alone: {dacl:?}",
                path.display()
            );
        }
    }

    /// An oplock that another program holds on a file, as a scanner or a user who may write into
    /// the home holds one, for the tests on Windows.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that open a file for overlapped work and ask for an oplock on it, which the standard library does not give"
    )]
    pub(crate) mod oplock {
        use std::fs::File;
        use std::os::windows::fs::OpenOptionsExt as _;
        use std::os::windows::io::AsRawHandle as _;
        use std::path::Path;
        use std::ptr;

        use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, GetLastError};
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;
        use windows_sys::Win32::System::IO::{
            CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED,
        };
        use windows_sys::Win32::System::Ioctl::{
            FSCTL_REQUEST_OPLOCK, OPLOCK_LEVEL_CACHE_HANDLE, OPLOCK_LEVEL_CACHE_READ,
            OPLOCK_LEVEL_CACHE_WRITE, REQUEST_OPLOCK_CURRENT_VERSION, REQUEST_OPLOCK_INPUT_BUFFER,
            REQUEST_OPLOCK_INPUT_FLAG_REQUEST, REQUEST_OPLOCK_OUTPUT_BUFFER,
        };

        /// An oplock on a file: one of reading, writing and the handle, which any open of the file by
        /// another breaks ([`hold`]), or one of reading and the handle ([`hold_reading`]). It is let
        /// go when it drops.
        pub(crate) struct Held {
            file: File,
            /// What the request of the oplock writes when it completes, which lives until then.
            overlapped: Box<OVERLAPPED>,
            output: Box<REQUEST_OPLOCK_OUTPUT_BUFFER>,
        }

        /// Takes an oplock on the file at `path`, which no other handle holds open.
        pub(crate) fn hold(path: &Path) -> Held {
            let all =
                OPLOCK_LEVEL_CACHE_READ | OPLOCK_LEVEL_CACHE_WRITE | OPLOCK_LEVEL_CACHE_HANDLE;
            held_at(path, all)
        }

        /// Takes an oplock of reading and of the handle on the file at `path`, as a scanner or an
        /// indexer does: an open of the file that shares what its holder asked for leaves it.
        pub(crate) fn hold_reading(path: &Path) -> Held {
            held_at(path, OPLOCK_LEVEL_CACHE_READ | OPLOCK_LEVEL_CACHE_HANDLE)
        }

        /// Takes an oplock of the level `level` on the file at `path`.
        fn held_at(path: &Path, level: u32) -> Held {
            let file = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(FILE_FLAG_OVERLAPPED)
                .open(path)
                .unwrap_or_else(|why| panic!("{} opens: {why}", path.display()));
            let input = REQUEST_OPLOCK_INPUT_BUFFER {
                StructureVersion: u16::try_from(REQUEST_OPLOCK_CURRENT_VERSION)
                    .expect("the version is a number of 16 bits"),
                StructureLength: u16::try_from(size_of::<REQUEST_OPLOCK_INPUT_BUFFER>())
                    .expect("the size is a number of 16 bits"),
                RequestedOplockLevel: level,
                Flags: REQUEST_OPLOCK_INPUT_FLAG_REQUEST,
            };
            let mut held = Held {
                file,
                overlapped: Box::default(),
                output: Box::default(),
            };
            let size = |bytes: usize| u32::try_from(bytes).expect("a size of 32 bits");
            // SAFETY: the handle is open for overlapped work; the input lives through the call,
            // and the output and the overlapped live in `held` until its drop has cancelled the
            // request and seen it complete.
            let asked = unsafe {
                DeviceIoControl(
                    held.file.as_raw_handle(),
                    FSCTL_REQUEST_OPLOCK,
                    (&raw const input).cast(),
                    size(size_of::<REQUEST_OPLOCK_INPUT_BUFFER>()),
                    (&raw mut *held.output).cast(),
                    size(size_of::<REQUEST_OPLOCK_OUTPUT_BUFFER>()),
                    ptr::null_mut(),
                    &raw mut *held.overlapped,
                )
            };
            // SAFETY: the call reads the last error of this thread and nothing else.
            let error = unsafe { GetLastError() };
            assert!(
                asked == 0 && error == ERROR_IO_PENDING,
                "the oplock on {} is granted, which a pending request says: {}",
                path.display(),
                std::io::Error::from_raw_os_error(error.cast_signed())
            );
            held
        }

        impl Drop for Held {
            fn drop(&mut self) {
                let mut moved = 0_u32;
                // SAFETY: the request was made on this handle with this overlapped, which lives
                // until the second call has seen it complete, whether broken or cancelled.
                unsafe {
                    CancelIoEx(self.file.as_raw_handle(), &raw const *self.overlapped);
                    GetOverlappedResult(
                        self.file.as_raw_handle(),
                        &raw const *self.overlapped,
                        &raw mut moved,
                        1,
                    );
                }
            }
        }
    }

    /// The FIFOs of the tests.
    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "the call of the system that makes a FIFO, which the standard library does not give"
    )]
    pub(crate) mod fifo {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt as _;
        use std::path::Path;

        /// Makes a FIFO at `path`, which its owner alone reads and writes.
        pub(crate) fn make(path: &Path) {
            let name = CString::new(path.as_os_str().as_bytes())
                .unwrap_or_else(|_| panic!("{} holds no zero byte", path.display()));
            // SAFETY: the name ends with a zero, and the call reads it alone.
            let made = unsafe { libc::mkfifo(name.as_ptr(), 0o600) };
            assert_eq!(
                made,
                0,
                "the FIFO {} is made: {}",
                path.display(),
                std::io::Error::last_os_error()
            );
        }
    }

    /// The rights of a file and of a folder on Windows, for the tests: the DACL that a file has, a
    /// DACL given to a file, and a folder whose rights let every user of the computer read.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that read the DACL of a file, give a file a DACL, read a SID from its text and make a folder with rights of its own"
    )]
    pub(crate) mod acl {
        use std::os::windows::ffi::OsStrExt as _;
        use std::path::Path;
        use std::ptr;

        use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
        use windows_sys::Win32::Security::Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            ConvertStringSidToSidW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
        };
        use windows_sys::Win32::Security::{
            ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
            DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation,
            GetSecurityDescriptorControl, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
            SE_DACL_PROTECTED, SECURITY_ATTRIBUTES, SetFileSecurityW,
        };
        use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
        use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;

        use super::super::rights;

        /// A path as Windows takes it, ending with a zero.
        fn wide(path: &Path) -> Vec<u16> {
            path.as_os_str().encode_wide().chain([0]).collect()
        }

        /// A text as Windows takes it, ending with a zero.
        fn wide_text(text: &str) -> Vec<u16> {
            text.encode_utf16().chain([0]).collect()
        }

        /// A SID as text, such as `S-1-5-32-545`.
        fn text(sid: PSID) -> String {
            let mut written = ptr::null_mut();
            // SAFETY: the SID is whole, and the call writes a text that it allocated, which is
            // read up to its zero and freed here.
            unsafe {
                if ConvertSidToStringSidW(sid, &raw mut written) == 0 {
                    return "a SID that does not read".to_owned();
                }
                let length = (0..).take_while(|at| *written.add(*at) != 0).count();
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(written, length));
                LocalFree(written.cast());
                text
            }
        }

        /// The SID of the user of the test, as text.
        pub(crate) fn user_text() -> String {
            text(
                rights::user()
                    .expect("the SID of the user of the test")
                    .as_psid(),
            )
        }

        /// A SID read from its text, freed when it drops.
        pub(crate) struct TextSid(PSID);

        impl TextSid {
            /// The SID that `text` writes, such as `S-1-5-32-545`.
            pub(crate) fn new(text: &str) -> Self {
                let mut sid: PSID = ptr::null_mut();
                // SAFETY: the text ends with a zero, and the call writes a SID that it allocated,
                // which the drop frees.
                let read =
                    unsafe { ConvertStringSidToSidW(wide_text(text).as_ptr(), &raw mut sid) };
                assert!(
                    read != 0,
                    "the SID {text} reads: {}",
                    std::io::Error::last_os_error()
                );
                Self(sid)
            }

            /// The SID as the calls of Windows take it.
            pub(crate) fn as_psid(&self) -> PSID {
                self.0
            }
        }

        impl Drop for TextSid {
            fn drop(&mut self) {
                // SAFETY: the SID was allocated by `ConvertStringSidToSidW`, which hands it to its
                // caller to free with `LocalFree`.
                unsafe { LocalFree(self.0) };
            }
        }

        /// Makes `folder`, whose rights let the users of the computer, `BUILTIN\Users`, read it and
        /// what is made in it, as a home under `C:\` does, and let the user of the test do all.
        pub(crate) fn read_by_every_user(folder: &Path) {
            let rights = wide_text(&format!(
                "D:(A;OICI;FA;;;{})(A;OICI;GRGX;;;BU)",
                user_text()
            ));
            let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
            // SAFETY: the text ends with a zero; the descriptor that the call allocates is freed
            // after the folder is made.
            let made = unsafe {
                if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    rights.as_ptr(),
                    SDDL_REVISION_1,
                    &raw mut descriptor,
                    ptr::null_mut(),
                ) == 0
                {
                    false
                } else {
                    let attributes = SECURITY_ATTRIBUTES {
                        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>())
                            .expect("the size of the attributes is a number of 32 bits"),
                        lpSecurityDescriptor: descriptor,
                        bInheritHandle: 0,
                    };
                    let made = CreateDirectoryW(wide(folder).as_ptr(), &raw const attributes) != 0;
                    LocalFree(descriptor);
                    made
                }
            };
            assert!(
                made,
                "the folder that every user reads is not made: {}",
                std::io::Error::last_os_error()
            );
        }

        /// Gives the file at `path` the DACL that `sddl` writes, a security descriptor in the
        /// language of Windows that holds a DACL alone, such as `D:P(A;;FA;;;SY)`.
        pub(crate) fn set_dacl(path: &Path, sddl: &str) {
            let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
            // SAFETY: the texts end with a zero; the descriptor that the call allocates is freed
            // after it is set.
            unsafe {
                let read = ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    wide_text(sddl).as_ptr(),
                    SDDL_REVISION_1,
                    &raw mut descriptor,
                    ptr::null_mut(),
                );
                assert!(
                    read != 0,
                    "the DACL {sddl} reads: {}",
                    std::io::Error::last_os_error()
                );
                let set =
                    SetFileSecurityW(wide(path).as_ptr(), DACL_SECURITY_INFORMATION, descriptor)
                        != 0;
                let why = std::io::Error::last_os_error();
                LocalFree(descriptor);
                assert!(set, "{} takes the DACL {sddl}: {why}", path.display());
            }
        }

        /// What the DACL of a file says.
        #[derive(Debug)]
        pub(crate) struct Dacl {
            /// Whether it is protected, so that it takes none of the rights that its folder hands
            /// down.
            pub(crate) protected: bool,
            /// Whether the owner of the file is the user of this process.
            pub(crate) owned_by_the_user: bool,
            /// Whether it grants the owner of the file a right.
            pub(crate) names_the_owner: bool,
            /// Whether it grants SYSTEM a right.
            pub(crate) names_system: bool,
            /// Every other principal that it names, as a SID in text, and every ACE of a type
            /// other than one that grants, by its type.
            pub(crate) others: Vec<String>,
            /// Every ACE that grants, in its order: its flags, its mask and its SID in text.
            pub(crate) aces: Vec<(u8, u32, String)>,
        }

        /// What the DACL of the file at `path` says.
        pub(crate) fn dacl_of(path: &Path) -> Dacl {
            let user = rights::user().expect("the SID of the user of the test");
            let system = rights::system().expect("the SID of SYSTEM");
            let mut owner: PSID = ptr::null_mut();
            let mut dacl: *mut ACL = ptr::null_mut();
            let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
            // SAFETY: the name ends with a zero; the owner and the DACL point into the descriptor,
            // which the call allocates and which is freed after they are read.
            unsafe {
                let read = GetNamedSecurityInfoW(
                    wide(path).as_ptr(),
                    SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    &raw mut owner,
                    ptr::null_mut(),
                    &raw mut dacl,
                    ptr::null_mut(),
                    &raw mut descriptor,
                );
                assert_eq!(read, ERROR_SUCCESS, "the rights of {} read", path.display());
                assert!(
                    !dacl.is_null(),
                    "the file has a DACL: one that is null lets everyone in"
                );
                let (mut control, mut revision) = (0_u16, 0_u32);
                let protected =
                    GetSecurityDescriptorControl(descriptor, &raw mut control, &raw mut revision)
                        != 0
                        && control & SE_DACL_PROTECTED != 0;
                let owned_by_the_user = EqualSid(owner, user.as_psid()) != 0;
                let mut size = ACL_SIZE_INFORMATION::default();
                let sized = GetAclInformation(
                    dacl,
                    (&raw mut size).cast(),
                    u32::try_from(size_of::<ACL_SIZE_INFORMATION>())
                        .expect("the size of the information is a number of 32 bits"),
                    AclSizeInformation,
                );
                assert!(sized != 0, "the size of the DACL reads");
                let (mut names_the_owner, mut names_system) = (false, false);
                let mut others = Vec::new();
                let mut aces = Vec::new();
                for index in 0..size.AceCount {
                    let mut ace = ptr::null_mut();
                    assert!(
                        GetAce(dacl, index, &raw mut ace) != 0,
                        "the ACE {index} reads"
                    );
                    let header = *ace.cast::<ACE_HEADER>();
                    if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE {
                        others.push(format!("an ACE of the type {}", header.AceType));
                        continue;
                    }
                    let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
                    let sid: PSID = (&raw mut (*allowed).SidStart).cast();
                    let is_owner = EqualSid(sid, owner) != 0;
                    let is_system = EqualSid(sid, system.as_psid()) != 0;
                    names_the_owner |= is_owner;
                    names_system |= is_system;
                    if !is_owner && !is_system {
                        others.push(text(sid));
                    }
                    aces.push((header.AceFlags, (*allowed).Mask, text(sid)));
                }
                LocalFree(descriptor);
                Dacl {
                    protected,
                    owned_by_the_user,
                    names_the_owner,
                    names_system,
                    others,
                    aces,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::Token;
    use hive_api::contract::proof::ProofKey;
    use hive_testkit::runner::home::Home;

    #[cfg(windows)]
    use super::testing::acl;
    use super::testing::is_owners_alone;
    use super::*;

    /// A file that the daemon keeps reaches the disk whole before it takes its name, and the folder
    /// that names it after: the bytes are synced, the file is moved, and its folder is synced, in
    /// that order, by `write_own` and `write_own_file` alike, so that a loss of power leaves the
    /// old file or the whole new one. The file systems of the test flush a folder, so the sync of
    /// the folder is seen on each.
    #[test]
    fn a_kept_file_is_synced_before_its_move_and_its_folder_after() {
        let test = Home::new("synced").expect("a folder of the test");
        let home = test.folder().join("hive");
        make_home(&home).expect("the home is made");
        STEPS.with(|steps| steps.borrow_mut().clear());
        write_own(&home.join("kept.json"), b"{\"one\":1}").expect("the file is written");
        write_own(&home.join("kept.json"), b"{\"two\":2}").expect("the file is written again");
        write_own_file(&home, "ids.json", b"{}").expect("the file is written");
        let steps = STEPS.with(|steps| steps.take());
        let once = [Step::FileSynced, Step::Moved, Step::FolderSynced];
        assert_eq!(
            steps,
            once.repeat(3),
            "each write syncs, moves and syncs its folder"
        );
        assert_eq!(
            fs::read(home.join("kept.json")).ok().as_deref(),
            Some(&b"{\"two\":2}"[..]),
            "the second write replaced the first"
        );
        assert!(
            !home.join("kept.json.new").exists(),
            "no file is left beside its place"
        );
    }

    /// The file of a test.
    fn api_file() -> ApiFile {
        ApiFile {
            api: MAJOR,
            port: 47_123,
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([8; 32]),
        }
    }

    /// What a reader makes of `api.json` of `home`: the file, or why it is not the user's own. Any
    /// other error fails the test.
    fn taken(home: &Path) -> Result<ApiFile, NotOwn> {
        read_api_file(home).map_err(|error| {
            NotOwn::of(&error).unwrap_or_else(|| {
                panic!(
                    "api.json of {} does not read, for no want of its owner or its rights: {error}",
                    home.display()
                )
            })
        })
    }

    /// The wait of a test for a reader or a writer, a channel timeout: far past what an open
    /// takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// The SID of SYSTEM, of the users of the computer, `BUILTIN\Users`, and of its Administrators,
    /// as text.
    #[cfg(windows)]
    const SYSTEM: &str = "S-1-5-18";
    #[cfg(windows)]
    const USERS: &str = "S-1-5-32-545";
    #[cfg(windows)]
    const ADMINISTRATORS: &str = "S-1-5-32-544";

    #[test]
    fn the_home_is_the_variable_or_dot_hive() {
        let user = Path::new("users").join("someone");
        let named = Path::new("elsewhere").join("hive");
        assert_eq!(
            home(Some(named.clone().into_os_string()), Some(user.clone())),
            Some(named),
            "the variable names the home"
        );
        assert_eq!(
            home(None, Some(user.clone())),
            Some(user.join(".hive")),
            "without the variable, the home is .hive in the home folder of the user"
        );
        assert_eq!(
            home(Some(OsString::new()), Some(user.clone())),
            Some(user.join(".hive")),
            "an empty variable names no home"
        );
        assert_eq!(home(None, None), None, "with neither there is no home");
    }

    /// A relative home is below the folder of the process, and a whole one keeps each letter, as the
    /// separators and the `..` of it.
    #[test]
    fn a_relative_home_is_made_whole_and_a_whole_one_stays_as_it_is() {
        let folder = std::env::current_dir().expect("the folder of the test");
        for (named, meant) in [
            ("hive", folder.join("hive")),
            ("./hive", folder.join("hive")),
            ("a/hive", folder.join("a").join("hive")),
        ] {
            assert_eq!(whole(named.into()).expect("a home"), meant, "{named}");
        }
        let above = whole("../hive".into()).expect("a home");
        assert!(above.is_absolute(), "{}", above.display());
        let root = if cfg!(windows) { "C:/" } else { "/" };
        for named in ["srv/hive", "srv//./hive/", "srv/a/../hive"] {
            let named = OsString::from(format!("{root}{named}"));
            let stays = whole(named.clone().into()).expect("a home");
            assert_eq!(stays.into_os_string(), named);
        }
    }

    #[test]
    fn api_json_is_moved_into_place_whole_and_removed_once() {
        let test = Home::new("home").expect("a folder of the test");
        let home = test.folder().join("hive");
        let file = api_file();
        write_api_file(&home, &file).expect("api.json is written, and its home made");
        assert_eq!(read_api_file(&home).expect("api.json reads"), file);
        assert!(
            !home.join(format!("{API_FILE}.new")).exists(),
            "the file written beside its place is moved onto it"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(home.join(API_FILE))
                .expect("api.json is there")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "only its owner reads api.json");
        }
        remove_api_file(&home).expect("api.json is removed");
        assert!(!home.join(API_FILE).exists());
        remove_api_file(&home).expect("a file that is gone already is no error");
    }

    #[test]
    fn a_file_left_beside_api_json_is_made_anew() {
        let test = Home::new("left").expect("a folder of the test");
        let home = test.folder().join("hive");
        fs::create_dir_all(&home).expect("the home is made");
        let beside = home.join(format!("{API_FILE}.new"));
        fs::write(&beside, "left by an earlier start").expect("a file is left beside");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&beside, fs::Permissions::from_mode(0o644))
                .expect("the file left beside lets every user read");
        }
        write_api_file(&home, &api_file())
            .expect("api.json is written over a file left beside it, which goes first");
        assert_eq!(
            read_api_file(&home).expect("api.json reads"),
            api_file(),
            "api.json holds what was written, and nothing that was left"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(home.join(API_FILE))
                .expect("api.json is there")
                .permissions()
                .mode();
            assert_eq!(
                mode & 0o777,
                0o600,
                "api.json takes no rights of a file left beside it: that file is removed, and the file beside is created anew"
            );
        }
        #[cfg(windows)]
        {
            let dacl = acl::dacl_of(&home.join(API_FILE));
            assert!(
                dacl.protected && dacl.others.is_empty(),
                "api.json takes no rights of a file left beside it, whose DACL its folder handed down: that file is removed, and the file beside is created anew with a protected DACL: {dacl:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_api_json_names_its_owner_and_system_alone_wherever_the_home_lies() {
        let test = Home::new("rights").expect("a folder of the test");
        // A home in a folder that every user of the computer reads, as a home under C:\ is.
        let home = test.folder().join("shared");
        acl::read_by_every_user(&home);
        write_api_file(&home, &api_file()).expect("api.json is written");
        let dacl = acl::dacl_of(&home.join(API_FILE));
        assert!(
            dacl.others.is_empty(),
            "the DACL of api.json names principals beside its owner and SYSTEM, who read the token and pass the door as the person: {:?}. The file beside it is created with a protected DACL of its own (rights::created in daemon/home.rs)",
            dacl.others
        );
        assert!(
            dacl.protected,
            "the DACL of api.json is not protected, so it takes the rights that its folder hands down: {dacl:?}"
        );
        assert!(
            dacl.owned_by_the_user && dacl.names_the_owner && dacl.names_system,
            "api.json is owned by the user of the daemon, and its DACL names that owner and SYSTEM: {dacl:?}"
        );
        assert_eq!(
            read_api_file(&home).expect("its owner reads api.json"),
            api_file(),
            "api.json holds what was written"
        );
    }

    #[test]
    fn the_home_that_hive_makes_is_for_its_user_alone() {
        let test = Home::new("private").expect("a folder of the test");
        // The folder above the home is missing too, and is made as the system makes a folder.
        let home = test.folder().join("above").join("hive");
        write_api_file(&home, &api_file()).expect("api.json is written, and its home made");
        assert_eq!(
            taken(&home),
            Ok(api_file()),
            "the api.json that the daemon writes is the user's own"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&home)
                .expect("the home is there")
                .permissions()
                .mode();
            assert_eq!(
                mode & 0o777,
                0o700,
                "the home that Hive makes is for its user alone (make_home in daemon/home.rs)"
            );
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Security::{CONTAINER_INHERIT_ACE, OBJECT_INHERIT_ACE};
            use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
            let user = acl::user_text();
            let dacl = acl::dacl_of(&home);
            assert!(
                dacl.protected && dacl.owned_by_the_user,
                "the home that Hive makes is owned by its user, and takes none of the rights that its folder hands down (make_home in daemon/home.rs): {dacl:?}"
            );
            let handed_down = u8::try_from(OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE)
                .expect("the flags of an ACE are a byte");
            assert_eq!(
                dacl.aces,
                [
                    (handed_down, FILE_ALL_ACCESS, user.clone()),
                    (handed_down, FILE_ALL_ACCESS, SYSTEM.to_owned()),
                ],
                "the DACL of the home gives its user and SYSTEM every right, hands both down to what is made in it, and names no other principal: {dacl:?}"
            );
            let made = home.join("made");
            fs::write(&made, "made in the home").expect("a file is made in the home");
            let made = acl::dacl_of(&made);
            let sids: Vec<&str> = made.aces.iter().map(|(_, _, sid)| sid.as_str()).collect();
            assert_eq!(
                sids,
                [user.as_str(), SYSTEM],
                "a file made in the home takes the rights of the home alone: {made:?}"
            );
        }
    }

    #[test]
    fn a_home_that_exists_keeps_its_rights() {
        let test = Home::new("kept").expect("a folder of the test");
        let home = test.folder().join("hive");
        #[cfg(windows)]
        acl::read_by_every_user(&home);
        #[cfg(not(windows))]
        fs::create_dir(&home).expect("the home is made");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&home, fs::Permissions::from_mode(0o755))
                .expect("every user reads the home");
        }
        write_api_file(&home, &api_file()).expect("api.json is written into a home that exists");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&home)
                .expect("the home is there")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755, "a home that exists keeps its rights");
        }
        #[cfg(windows)]
        {
            let dacl = acl::dacl_of(&home);
            assert!(
                dacl.aces.iter().any(|(_, _, sid)| sid == USERS),
                "a home that exists keeps its rights, which let every user read it: {dacl:?}"
            );
        }
        assert_eq!(
            taken(&home),
            Ok(api_file()),
            "the api.json that the daemon writes into a home that every user reads is the user's own"
        );
    }

    #[test]
    fn an_api_json_over_the_bound_is_refused() {
        let test = Home::new("large").expect("a folder of the test");
        for (over, judged) in [
            (0, Ok(api_file())),
            (1, Err(NotOwn::TooLarge(API_FILE_MOST))),
        ] {
            let home = test.folder().join(format!("over-{over}"));
            write_api_file(&home, &api_file()).expect("api.json is written");
            let path = home.join(API_FILE);
            let length = usize::try_from(fs::metadata(&path).expect("api.json is there").len())
                .expect("api.json is small");
            // Spaces after the JSON, which it reads the same.
            let padding = vec![b' '; API_FILE_MOST + over - length];
            fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .and_then(|mut file| io::Write::write_all(&mut file, &padding))
                .expect("its owner adds to api.json");
            assert_eq!(
                taken(&home),
                judged,
                "an api.json of {} bytes, the bound of a reader being API_FILE_MOST, {API_FILE_MOST}",
                API_FILE_MOST + over
            );
        }
    }

    /// A file of the home past the bound of its reader is refused with that bound, which the
    /// refusal names, and not with the bound of `api.json`.
    #[test]
    fn a_file_of_the_home_over_the_bound_of_its_reader_is_refused_with_that_bound() {
        let test = Home::new("large-own").expect("a folder of the test");
        let path = test.folder().join("own");
        write_own(&path, b"0123456789").expect("the file is written");
        assert_eq!(
            read_own(&path, 10).expect("ten bytes read within ten"),
            b"0123456789"
        );
        let error = read_own(&path, 9).expect_err("ten bytes are refused within nine");
        assert_eq!(NotOwn::of(&error), Some(NotOwn::TooLarge(9)), "{error}");
        assert_eq!(error.to_string(), "it holds more than 9 bytes");
    }

    #[test]
    fn the_judge_of_an_owner_refuses_another_user() {
        #[cfg(unix)]
        {
            let user = 1000;
            assert!(is_own(user, user), "a file of the user is the user's own");
            assert!(is_own(0, user), "a file of root is the user's own");
            assert!(
                !is_own(user + 1, user),
                "a file of another user is not the user's own"
            );
            assert!(
                !is_own(user, 0),
                "a file of another user is not root's own either"
            );
        }
        #[cfg(windows)]
        {
            let own = rights::own().expect("the principals that may own api.json");
            for (case, sid) in [
                (
                    "the user",
                    rights::user().expect("the SID of the user of the test"),
                ),
                ("SYSTEM", rights::system().expect("the SID of SYSTEM")),
                (
                    "the Administrators",
                    rights::administrators().expect("the SID of the Administrators"),
                ),
            ] {
                assert!(
                    rights::is_own(sid.as_psid(), &own),
                    "a file whose owner is {case} is the user's own"
                );
            }
            for (case, sid) in [
                (
                    "another user",
                    "S-1-5-21-1111111111-2222222222-3333333333-1001",
                ),
                ("the users of the computer", USERS),
            ] {
                let sid = acl::TextSid::new(sid);
                assert!(
                    !rights::is_own(sid.as_psid(), &own),
                    "a file whose owner is {case} is not the user's own"
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn on_unix_an_api_json_that_its_group_or_others_may_write_is_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let test = Home::new("modes").expect("a folder of the test");
        for (mode, judged) in [
            (0o620, Err(NotOwn::Writable)),
            (0o602, Err(NotOwn::Writable)),
            (0o666, Err(NotOwn::Writable)),
            (0o644, Ok(api_file())),
            (0o600, Ok(api_file())),
            (0o400, Ok(api_file())),
        ] {
            let home = test.folder().join(format!("{mode:o}"));
            write_api_file(&home, &api_file()).expect("api.json is written");
            fs::set_permissions(home.join(API_FILE), fs::Permissions::from_mode(mode))
                .expect("api.json takes the mode of the case");
            assert_eq!(
                taken(&home),
                judged,
                "an api.json of the mode {mode:o}: one that its group or others may write is not the user's own (the module doc, The readers)"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn on_unix_a_link_or_a_fifo_named_api_json_is_refused_without_a_wait() {
        use std::os::unix::fs::OpenOptionsExt as _;
        let test = Home::new("special").expect("a folder of the test");
        let real = test.folder().join("real");
        write_api_file(&real, &api_file()).expect("api.json is written");
        let linked = test.folder().join("linked");
        fs::create_dir(&linked).expect("a home is made");
        std::os::unix::fs::symlink(real.join(API_FILE), linked.join(API_FILE))
            .expect("a link to the daemon's own api.json is made");
        assert_eq!(
            taken(&linked),
            Err(NotOwn::Link),
            "a link named api.json is not followed, even to the daemon's own file (the module doc, The readers)"
        );
        let piped = test.folder().join("piped");
        fs::create_dir(&piped).expect("a home is made");
        let fifo = piped.join(API_FILE);
        super::testing::fifo::make(&fifo);
        let (judged, came) = mpsc::channel();
        std::thread::spawn(move || {
            let read = read_api_file(&piped);
            let _ = judged.send(read.map_err(|error| (NotOwn::of(&error), error.to_string())));
        });
        let judged = match came.recv_timeout(WAIT) {
            Ok(judged) => judged,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // A writer lets the reader that waits go.
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(&fifo);
                panic!(
                    "the reader still waits {WAIT:?} on a FIFO named api.json: it opens the file without waiting on it, and refuses what is no plain file (the module doc, The readers)"
                )
            }
            Err(why) => panic!("the reader of a FIFO named api.json ended without a word: {why}"),
        };
        assert!(
            matches!(judged, Err((Some(NotOwn::NotAFile), _))),
            "a FIFO named api.json is no plain file: {judged:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_an_api_json_whose_dacl_lets_others_change_it_is_refused() {
        let test = Home::new("dacls").expect("a folder of the test");
        let own = format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", acl::user_text());
        for (at, (case, dacl, judged)) in [
            (
                "the users of the computer may write it",
                format!("{own}(A;;FW;;;BU)"),
                Err(NotOwn::Writable),
            ),
            (
                "the users of the computer may add to it",
                format!("{own}(A;;0x4;;;BU)"),
                Err(NotOwn::Writable),
            ),
            (
                "the users of the computer may change its DACL",
                format!("{own}(A;;WD;;;BU)"),
                Err(NotOwn::Writable),
            ),
            (
                "the users of the computer may change its owner",
                format!("{own}(A;;WO;;;BU)"),
                Err(NotOwn::Writable),
            ),
            (
                "everyone may do all",
                format!("{own}(A;;GA;;;WD)"),
                Err(NotOwn::Writable),
            ),
            (
                "its DACL is null, which lets everyone do all",
                "D:NO_ACCESS_CONTROL".to_owned(),
                Err(NotOwn::Writable),
            ),
            (
                "the users of the computer may read it",
                format!("{own}(A;;FR;;;BU)"),
                Ok(api_file()),
            ),
            (
                "the Administrators may do all",
                format!("{own}(A;;FA;;;{ADMINISTRATORS})"),
                Ok(api_file()),
            ),
            (
                "the users of the computer are denied a write",
                format!("{own}(D;;FW;;;BU)"),
                Ok(api_file()),
            ),
            (
                "a write of the users of the computer applies to what a folder makes alone",
                format!("{own}(A;OIIO;FW;;;BU)"),
                Ok(api_file()),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let home = test.folder().join(format!("case-{at}"));
            write_api_file(&home, &api_file()).expect("api.json is written");
            acl::set_dacl(&home.join(API_FILE), &dacl);
            assert_eq!(
                taken(&home),
                judged,
                "{case} ({dacl}): an api.json whose DACL lets a principal other than its user, SYSTEM and the Administrators change it is not the user's own (the module doc, The readers)"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_link_named_api_json_is_refused_where_the_test_may_make_one() {
        let test = Home::new("linked").expect("a folder of the test");
        let real = test.folder().join("real");
        write_api_file(&real, &api_file()).expect("api.json is written");
        let linked = test.folder().join("linked");
        fs::create_dir(&linked).expect("a home is made");
        // Windows makes a link for a user who holds the right to, or in its mode for developers.
        if std::os::windows::fs::symlink_file(real.join(API_FILE), linked.join(API_FILE)).is_ok() {
            assert_eq!(
                taken(&linked),
                Err(NotOwn::Link),
                "a link named api.json is not followed, even to the daemon's own file (the module doc, The readers)"
            );
        }
    }
    #[cfg(windows)]
    #[test]
    fn on_windows_an_api_json_under_an_oplock_is_refused_at_once() {
        let test = Home::new("oplock").expect("a folder of the test");
        let home = test.folder().join("hive");
        write_api_file(&home, &api_file()).expect("api.json is written");
        let held = super::testing::oplock::hold(&home.join(API_FILE));
        let (judged, judge) = mpsc::channel();
        let reading = home.clone();
        std::thread::spawn(move || {
            let _ = judged.send(read_api_file(&reading).map_err(|error| error.kind()));
        });
        // A channel timeout, far past what an open takes: only an open that waits on the oplock
        // reaches it.
        let wait = Duration::from_secs(30);
        let read = judge.recv_timeout(wait);
        // The reader that waited, where the rule is broken, ends once the oplock goes.
        drop(held);
        assert_eq!(
            read,
            Ok(Err(io::ErrorKind::WouldBlock)),
            "an api.json under an oplock that another program holds is refused at once as held, and its open does not wait for the break (the module doc, The readers)"
        );
        assert_eq!(
            read_api_file(&home).expect("api.json reads once the oplock is gone"),
            api_file()
        );
    }

    #[test]
    fn a_home_that_others_may_write_is_said_once_its_rights_let_them() {
        let test = Home::new("rights").expect("a folder of the test");
        let own = test.folder().join("own");
        write_api_file(&own, &api_file()).expect("the home is made");
        assert!(
            !others_may_write(&own).expect("the rights of the home read"),
            "a home that Hive made is its user's alone"
        );
        assert_eq!(rights_line(&own), None, "nothing is said of such a home");
        let open = test.folder().join("open");
        fs::create_dir(&open).expect("a home is made");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&open, fs::Permissions::from_mode(0o777))
                .expect("others may write into the home");
        }
        #[cfg(windows)]
        acl::set_dacl(
            &open,
            &format!(
                "D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)(A;OICI;FW;;;BU)",
                acl::user_text()
            ),
        );
        assert!(
            others_may_write(&open).expect("the rights of the home read"),
            "a home into which the users of the computer may write"
        );
        let line = rights_line(&open).expect("a line is said of such a home");
        assert!(
            line.contains(&open.display().to_string()),
            "the line names the home: {line}"
        );
        // The readers judge the file, so such a home still serves.
        write_api_file(&open, &api_file()).expect("api.json is written");
        assert_eq!(read_api_file(&open).expect("api.json reads"), api_file());
    }
    #[test]
    fn a_file_of_the_home_is_written_whole_for_its_owner_alone() {
        let test = Home::new("own").expect("a folder of the test");
        let home = test.folder().join("hive");
        let written = write_own_file(&home, "open.html", b"<p>one</p>")
            .expect("the file is written, and its home made");
        assert_eq!(written, home.join("open.html"));
        assert_eq!(fs::read(&written).expect("the file reads"), b"<p>one</p>");
        assert!(
            !home.join("open.html.new").exists(),
            "the file written beside its place is moved onto it"
        );
        is_owners_alone(&written);
    }

    /// The key of the hooks of the type `http` is a credential: its file is its owner's alone on
    /// the three systems, when it is drawn and after each turn (`hook_key.rs`).
    #[test]
    fn the_key_of_the_hooks_is_kept_for_its_owner_alone() {
        use super::super::hook_key::{Ask, FILE, Keys};
        use hive_core::time::Timestamp;
        let test = Home::new("hook-key").expect("a folder of the test");
        let home = test.folder().join("hive");
        // The start of a daemon makes its home, and an ask for the key makes none.
        make_home(&home).expect("the home of the daemon");
        let (keys, _) = Keys::load(&home);
        let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        keys.give(Ask::Give, at, 4317, || Some([1; 32]))
            .expect("the key is drawn and kept");
        is_owners_alone(&home.join(FILE));
        keys.give(Ask::Turn, at, 4317, || Some([2; 32]))
            .expect("the key is turned and kept");
        is_owners_alone(&home.join(FILE));
        assert!(
            !home.join(format!("{FILE}.new")).exists(),
            "the file written beside its place is moved onto it"
        );
    }

    /// A file that several writers append to, as the appended file of the spool, is created for
    /// its owner alone by whichever opens it first, is opened again by another while the first
    /// holds it, and every handle writes at its end.
    #[test]
    fn a_file_to_append_to_is_created_for_its_owner_alone_and_each_handle_writes_at_its_end() {
        use std::io::Write as _;
        let test = Home::new("append").expect("a folder of the test");
        let home = test.folder().join("hive");
        make_own_folder(&home).expect("the home is made");
        let path = home.join("open.log");
        let mut one = append_own(&path).expect("the file is created");
        let mut two = append_own(&path).expect("another writer opens it while the first holds it");
        one.write_all(b"one ").expect("a write");
        two.write_all(b"two ").expect("a write");
        one.write_all(b"three").expect("a write");
        drop((one, two));
        assert_eq!(fs::read(&path).expect("the file reads"), b"one two three");
        is_owners_alone(&path);
    }

    /// A file to append to that is there is taken only where it is the user's own and others may
    /// neither change it nor read it, and its open follows no link and waits on nothing (the module
    /// doc, The appended file): a writer of the spool writes no input of a hook into a file that
    /// another put in its place.
    #[cfg(unix)]
    #[test]
    fn on_unix_a_file_to_append_to_that_others_may_read_or_change_a_link_or_a_fifo_is_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let test = Home::new("append-refused").expect("a folder of the test");
        let home = test.folder().join("hive");
        make_own_folder(&home).expect("the home is made");
        let path = home.join("open.log");
        for (mode, why) in [
            (0o666, NotOwn::Writable),
            (0o620, NotOwn::Writable),
            (0o644, NotOwn::Readable),
            (0o604, NotOwn::Readable),
        ] {
            drop(append_own(&path).expect("the file is created"));
            fs::set_permissions(&path, fs::Permissions::from_mode(mode))
                .expect("the mode of the file is set");
            assert_eq!(
                append_own(&path).err().as_ref().and_then(NotOwn::of),
                Some(why),
                "a file of the mode {mode:o} is refused"
            );
            fs::remove_file(&path).expect("the file is removed");
        }
        let real = home.join("real.log");
        drop(append_own(&real).expect("the daemon's own file is created"));
        std::os::unix::fs::symlink(&real, &path).expect("a link is made");
        assert_eq!(
            append_own(&path).err().as_ref().and_then(NotOwn::of),
            Some(NotOwn::Link),
            "a link is not followed, even to a file of the user's own"
        );
        fs::remove_file(&path).expect("the link is removed");
        super::testing::fifo::make(&path);
        let (judged, came) = mpsc::channel();
        let fifo = path.clone();
        std::thread::spawn(move || {
            let _ = judged.send(append_own(&fifo).err().as_ref().and_then(NotOwn::of));
        });
        assert_eq!(
            came.recv_timeout(WAIT),
            Ok(Some(NotOwn::NotAFile)),
            "a FIFO is no plain file, and its open waits on nothing"
        );
        fs::remove_file(&path).expect("the FIFO is removed");
        drop(append_own(&path).expect("the file is created"));
        is_owners_alone(&path);
        assert!(
            append_own(&path).is_ok(),
            "a file of the user's own that only its owner reads is taken"
        );
    }

    /// A file to append to whose DACL lets others read it or change it is refused (the module doc,
    /// The appended file), and one of the user's own alone is taken.
    #[cfg(windows)]
    #[test]
    fn on_windows_a_file_to_append_to_whose_dacl_lets_others_read_or_change_it_is_refused() {
        let test = Home::new("append-dacls").expect("a folder of the test");
        let home = test.folder().join("hive");
        make_own_folder(&home).expect("the home is made");
        let path = home.join("open.log");
        drop(append_own(&path).expect("the file is created"));
        let own = format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", acl::user_text());
        for (ace, why) in [
            ("(A;;FW;;;BU)", NotOwn::Writable),
            ("(A;;FR;;;WD)", NotOwn::Readable),
            ("(A;;GR;;;BU)", NotOwn::Readable),
        ] {
            acl::set_dacl(&path, &format!("{own}{ace}"));
            assert_eq!(
                append_own(&path).err().as_ref().and_then(NotOwn::of),
                Some(why),
                "a file whose DACL holds {ace} is refused"
            );
        }
        acl::set_dacl(&path, &own);
        assert!(
            append_own(&path).is_ok(),
            "a file of the user's own that only its owner and SYSTEM may read is taken"
        );
        let real = home.join("real.log");
        drop(append_own(&real).expect("the daemon's own file is created"));
        let linked = home.join("linked.log");
        // Windows makes a link for a user who holds the right to, or in its mode for developers.
        if std::os::windows::fs::symlink_file(&real, &linked).is_ok() {
            assert_eq!(
                append_own(&linked).err().as_ref().and_then(NotOwn::of),
                Some(NotOwn::Link),
                "a link is not followed, even to a file of the user's own"
            );
        }
    }

    /// A file to append to under an oplock that another program holds is refused at once as held,
    /// and its open does not wait for the break (the module doc, The appended file).
    #[cfg(windows)]
    #[test]
    fn on_windows_a_file_to_append_to_under_an_oplock_is_refused_at_once() {
        let test = Home::new("append-oplock").expect("a folder of the test");
        let home = test.folder().join("hive");
        make_own_folder(&home).expect("the home is made");
        let path = home.join("open.log");
        drop(append_own(&path).expect("the file is created"));
        let held = super::testing::oplock::hold(&path);
        let (judged, judge) = mpsc::channel();
        let opening = path.clone();
        std::thread::spawn(move || {
            let _ = judged.send(append_own(&opening).map(drop).map_err(|error| error.kind()));
        });
        // A channel timeout, far past what an open takes: only an open that waits on the oplock
        // reaches it.
        let opened = judge.recv_timeout(WAIT);
        // The writer that waited, where the rule is broken, ends once the oplock goes.
        drop(held);
        assert_eq!(
            opened,
            Ok(Err(io::ErrorKind::WouldBlock)),
            "a file to append to under an oplock that another program holds is refused at once as held"
        );
        assert!(
            append_own(&path).is_ok(),
            "the file opens once the oplock is gone"
        );
    }

    #[test]
    fn a_file_of_the_home_that_was_open_to_others_is_not_after_the_write() {
        let test = Home::new("reopen").expect("a folder of the test");
        let home = test.folder().join("hive");
        fs::create_dir_all(&home).expect("the home is made");
        let place = home.join("open.html");
        fs::write(&place, "an earlier page").expect("a file of the name is there");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&place, fs::Permissions::from_mode(0o666))
                .expect("every user may read and write the file");
        }
        #[cfg(windows)]
        {
            acl::set_dacl(
                &place,
                &format!("D:P(A;;FA;;;{})(A;;FA;;;SY)(A;;FA;;;BU)", acl::user_text()),
            );
            let mut permissions = fs::metadata(&place).expect("the file").permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&place, permissions).expect("the file is marked read-only");
        }
        write_own_file(&home, "open.html", b"<p>two</p>")
            .expect("a file of the name is replaced, whatever its rights");
        assert_eq!(fs::read(&place).expect("the file reads"), b"<p>two</p>");
        is_owners_alone(&place);
    }

    /// Where the home is not the daemon's any more once the file is written, it is taken away again, and the file
    /// in its place stays: the home at the path may be another's by then.
    #[test]
    fn a_file_that_was_not_moved_onto_its_place_is_taken_away_again() {
        let test = Home::new("went").expect("a folder of the test");
        let place = test.folder().join("lists.json");
        let beside = test.folder().join("lists.json.new");
        fs::write(&place, b"another's").expect("the file of another");
        let looks = std::cell::Cell::new(0);
        let stands = || {
            looks.set(looks.get() + 1);
            assert_eq!(
                beside.exists(),
                looks.get() == 2,
                "it asks around the write"
            );
            looks.get() == 1
        };
        let refused = write_in_its_home(test.folder(), "lists.json", b"mine", &stands)
            .expect_err("the home is another's");
        assert_eq!(refused.kind(), io::ErrorKind::NotFound);
        assert_eq!(looks.get(), 2, "once before the write and once after it");
        assert!(!beside.exists(), "nothing stays beside the place");
        assert_eq!(fs::read(&place).expect("the file reads"), b"another's");
    }

    #[test]
    fn a_name_that_leaves_the_home_or_names_no_file_is_refused() {
        let test = Home::new("names").expect("a folder of the test");
        let home = test.folder().join("hive");
        for name in [
            "",
            ".",
            "..",
            "../open.html",
            "..\\open.html",
            "inner/open.html",
            "inner\\open.html",
            "/open.html",
            "C:open.html",
            "open.html:stream",
            "open\0.html",
        ] {
            let refused = write_own_file(&home, name, b"secret")
                .expect_err("a name that is not one plain name is refused");
            assert_eq!(refused.kind(), io::ErrorKind::InvalidInput, "{name:?}");
        }
        assert!(
            !home.exists() && !test.folder().join("open.html").exists(),
            "nothing is written, and no home is made, for a name that is refused"
        );
    }

    /// The variable that runs [`on_unix_a_file_of_the_home_is_its_owners_alone_under_every_umask`]
    /// as the child that writes, with the umask that it names in octal, into the home of
    /// [`OWN_HOME`].
    #[cfg(unix)]
    const OWN_UMASK: &str = "HIVE_TEST_OWN_UMASK";
    #[cfg(unix)]
    const OWN_HOME: &str = "HIVE_TEST_OWN_HOME";

    /// A umask is the process's own, so each runs in a child of the test, a run of this test alone,
    /// and no other test of the process writes under it.
    #[cfg(unix)]
    #[test]
    fn on_unix_a_file_of_the_home_is_its_owners_alone_under_every_umask() {
        const NAME: &str =
            "daemon::home::tests::on_unix_a_file_of_the_home_is_its_owners_alone_under_every_umask";
        if let (Some(umask), Some(home)) = (std::env::var_os(OWN_UMASK), std::env::var_os(OWN_HOME))
        {
            let umask = libc::mode_t::from_str_radix(&umask.to_string_lossy(), 8)
                .expect("a umask in octal");
            // SAFETY: umask only sets the mask of this process, which runs this test alone.
            #[allow(
                unsafe_code,
                reason = "the umask of the child that runs this test alone"
            )]
            unsafe {
                libc::umask(umask);
            }
            write_own_file(Path::new(&home), "open.html", b"<p>one</p>")
                .expect("the file is written");
            return;
        }
        for umask in ["022", "000"] {
            let test = Home::new("umask").expect("a folder of the test");
            let home = test.folder().join("hive");
            let mut child = std::process::Command::new(std::env::current_exe().expect("the test"))
                .args([NAME, "--exact", "--test-threads=1"])
                .env(OWN_UMASK, umask)
                .env(OWN_HOME, &home)
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("the child of the test starts");
            let (ended, end) = mpsc::channel();
            let waited = std::thread::spawn(move || {
                let _ = ended.send(child.wait());
            });
            let status = end
                .recv_timeout(WAIT)
                .expect("the child of the test ends within the wait")
                .expect("the child of the test is waited for");
            let _ = waited.join();
            assert!(status.success(), "the child wrote under the umask {umask}");
            is_owners_alone(&home.join("open.html"));
        }
    }
}
