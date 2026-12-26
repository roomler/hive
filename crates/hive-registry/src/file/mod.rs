//! Where definition files are, and how they are read.
//!
//! # Roots
//!
//! A root is a folder that definition files are read from, in one of two scopes:
//!
//! - the **installation**: the home, `~/.hive/` (`HIVE_HOME` where it is set), with what is the
//!   person's own and belongs to no single project;
//! - a **project**: the `.hive/` folder of a repository, or the folder of a project that the
//!   person keeps in the home, `~/.hive/projects/<path>/`, where `<path>` is the project's path in
//!   the tree, a folder for each name. Such a folder holds what a `.hive/` folder would, for a
//!   project that may not carry Hive's files in its repository, and for a grouping, which has no
//!   repository. A folder under `~/.hive/projects/` is a project's folder where it holds
//!   `project.toml`. The names of the folders of the kinds (`roles`, `swarms`, `workflows`,
//!   `templates`, `landscapes`) are no project's name there.
//!
//! Files shipped with Hive are no root: each kind gives its own ([`crate::kind::Kind::shipped`]).
//!
//! # Reading
//!
//! The registry reads through [`Files`], so that a test gives files of its own ([`Memory`]) and
//! the daemon and `hive check` give the file system ([`Disk`]). A file is read whole and closed at
//! once, and no handle is kept, so that an editor may replace it while the registry runs. On
//! Windows the standard library opens a file with every share mode, so a rename over it does not
//! fail. A file longer than [`MOST_BYTES`] is not read. A folder is walked to [`MOST_DEPTH`]
//! levels, following links and entering no folder twice by its canonical path, and at most
//! [`MOST_FILES`] files are taken from one root.
//!
//! Only a regular file is read. [`Disk`] opens a file by its canonical path, which Windows reads
//! as a name and never as a device, without waiting (on Unix with `O_NONBLOCK`, so that a pipe
//! does not hold the open), and asks the handle what it opened: anything else, as a pipe, a
//! socket or a device, is refused with [`NotAFile`], so that a name which changes between the
//! listing and the read cannot hold the load either.
//!
//! # Links
//!
//! The home and the folder of a kept project are the person's own, and their links are followed
//! wherever they lead. A repository is content of somebody else: in it a link may point within its
//! checkout and nowhere else, and the registry learns where a link leads from the text of the link,
//! never by following it. It lists a folder as it stands ([`Files::entries`]), reads the text of
//! each link ([`Files::standing`]) and walks what the text names one step at a time from the
//! folder of the link: a name goes down, `..` goes up, and a name that is itself a link is read the
//! same way. At the first step that would leave the canonical checkout the link is refused as
//! `leaves_checkout`, before anything is asked of that place, so nothing that a repository holds
//! makes Hive contact a node, make a mount or wait. A text written whole (from the root, with a
//! drive, as a share, or in the `\\?\` or the `\??\` form) is inside only where it begins with the
//! checkout, name for name, as the system compares names, and is walked from the canonical
//! checkout on. The checkout is known by its canonical path and by the spelling that named it
//! (`Checkout`), where that spelling is written whole and holds no `..`: the person may name it
//! through a link or, on Windows, by a short name, as `RUNNER~1`, and a link made there keeps that
//! spelling in its text. A text in a third spelling is taken to leave. `..` in a text is never
//! shortened by the text alone, since `a/../b` is not `b` where `a` is a link. A chain of more
//! than [`MOST_LINKS`] links, as a loop, is `unreadable`.
//! The search for the checkout that holds a folder ([`repository_of`]) works out the way to
//! `.hive/project.toml` the same way, so it follows no link of a repository either. It takes the
//! nearest folder whose `.hive` holds a project file or leads out of it, but never the person's
//! folder, whose `.hive` is the name of the default home and no repository's, and never the folder
//! whose `.hive` is the home, since the home is no project. Nothing is asked of the `.hive` of the
//! person's folder.
//!
//! The text of a file is its bytes as UTF-8, with a byte order mark at its start taken off and
//! every CR LF read as LF ([`text_of`]), so that a checkout of Windows, where git may write CR LF,
//! gives the text, the lines and the version of a checkout of Linux.

mod git;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

pub(crate) use self::git::{Lies, key_of};
use crate::place::Place;

/// The folder of a repository that holds its definitions.
pub const FOLDER: &str = ".hive";
/// The folder of the home that holds the projects that the person keeps there.
pub const PROJECTS: &str = "projects";
/// The longest file that is read, in bytes.
pub const MOST_BYTES: u64 = 262_144;
/// The most files that are taken from one root, those of a name of their own first ([`walk_first`]).
pub const MOST_FILES: usize = 4_096;
/// The deepest a root is walked, in folders.
pub const MOST_DEPTH: usize = 16;
/// The most links that one name of a repository is followed through, as the systems bound it.
pub const MOST_LINKS: usize = 40;

/// The scope of a root, which decides the patterns of the kinds that apply below it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Scope {
    /// The home: what is the installation's own.
    Installation,
    /// The folder of one project.
    Project,
}

/// A folder that definition files are read from.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Root {
    /// The home, `~/.hive/`, by its folder.
    Home(PathBuf),
    /// A repository, by the folder of its checkout. Its files are under `.hive/`.
    Repository(PathBuf),
    /// The folder of a project that the person keeps in the home, `~/.hive/projects/<path>/`: the
    /// home, and the path of the folder below its `projects` folder, as the walk of the home found
    /// it. Each name of that path is a name of the project's path in the tree, so nothing guesses
    /// the path from the folder's names.
    Kept {
        /// The home.
        home: PathBuf,
        /// The path of the folder below `<home>/projects/`, as `clients/acme`.
        path: FilePath,
    },
}

impl Root {
    /// The scope of the root.
    pub fn scope(&self) -> Scope {
        match self {
            Self::Home(_) => Scope::Installation,
            Self::Repository(_) | Self::Kept { .. } => Scope::Project,
        }
    }

    /// The folder whose files are read: the home, `<checkout>/.hive`, or the kept project's
    /// folder.
    pub fn folder(&self) -> PathBuf {
        match self {
            Self::Home(folder) => folder.clone(),
            Self::Repository(checkout) => checkout.join(FOLDER),
            Self::Kept { home, path } => path.under(&home.join(PROJECTS)),
        }
    }

    /// Whether the root lies inside a repository, where personal files are refused.
    pub fn in_repository(&self) -> bool {
        matches!(self, Self::Repository(_))
    }

    /// The folder that names the root, as it was given: the home, the checkout, or the kept
    /// project's folder.
    fn named(&self) -> PathBuf {
        match self {
            Self::Home(folder) | Self::Repository(folder) => folder.clone(),
            Self::Kept { .. } => self.folder(),
        }
    }

    /// Whether two roots are one: of one kind, with folders of one canonical path. A root is its
    /// folder, whatever spelling named it: another case on a system that folds it, a `..`, a link
    /// or a junction. A folder that has no canonical path, as one that is not there, is compared
    /// as it is spelt.
    pub fn is(&self, other: &Self, files: &dyn Files) -> bool {
        core::mem::discriminant(self) == core::mem::discriminant(other)
            && (self == other || self.place(files) == other.place(files))
    }

    /// The folder that names the root by its canonical path, or as it is spelt where it has none.
    pub(crate) fn place(&self, files: &dyn Files) -> PathBuf {
        let named = self.named();
        files.canonical(&named).unwrap_or(named)
    }
}

/// The path of a file below its root, with `/` between its names, as `roles/reviewer.md`. It has
/// no empty name, no `.` and no `..`, and starts with no `/`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct FilePath(String);

impl FilePath {
    /// The path of this text, or `None` where it is none.
    pub fn new(text: &str) -> Option<Self> {
        let fits = !text.is_empty()
            && !text.contains('\\')
            && text.split('/').all(|name| !matches!(name, "" | "." | ".."));
        fits.then(|| Self(text.to_owned()))
    }

    /// The text of the path.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The file at this path below a folder, its names joined one at a time, so that each system
    /// writes its own separator.
    pub fn under(&self, folder: &Path) -> PathBuf {
        self.0
            .split('/')
            .fold(folder.to_owned(), |file, name| file.join(name))
    }

    /// The last name of the path without its ending: `reviewer` of `roles/reviewer.md`.
    pub fn stem(&self) -> &str {
        let name = self.0.rsplit('/').next().unwrap_or(&self.0);
        name.split_once('.').map_or(name, |(stem, _)| stem)
    }
}

/// What a scan sees of a file without reading it. Two stamps that differ mean that the file
/// changed. An editor that saves by rename gives a new identity, and a write in place a new time
/// or length. Where none of them moves, the full reading of every file at every
/// [`crate::version::VERIFY_EVERY`]th scan finds the change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stamp {
    /// The length in bytes.
    pub len: u64,
    /// The time the file was last written, as the file system keeps it. It is compared with the
    /// time of an earlier stamp and never with a clock.
    pub modified: Option<SystemTime>,
    /// The device and the number of the file on Unix. `None` on Windows, where the standard
    /// library does not give the index of a file without opening it.
    pub identity: Option<(u64, u64)>,
}

/// One entry of a folder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    /// Its name in the folder, with U+FFFD for each part that is not UTF-8 where it is `lossy`.
    pub name: String,
    /// Whether the name is not UTF-8, so that `name` only shows it, and no path can be made of it.
    pub lossy: bool,
    /// Whether it is a link, a junction counted as one. [`Files::items`] follows a link and gives
    /// none; [`Files::entries`] gives a link as one, and nothing of where it leads.
    pub link: bool,
    /// Whether it is a folder, a link to a folder counted as one by [`Files::items`].
    pub folder: bool,
    /// Its stamp, for a file.
    pub stamp: Option<Stamp>,
}

/// What stands at a path, asked of the path itself: a link is read, and never followed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Standing {
    /// A link, a junction counted as one, with its text.
    Link(PathBuf),
    /// A folder.
    Folder,
    /// Anything else, with its stamp: a file, or what a read refuses.
    File(Stamp),
}

/// The files that the registry reads.
pub trait Files: Send + Sync {
    /// The entries of a folder, in the order of their names. A folder that is not there has none,
    /// and one of which nobody knows, as on a drive that is away, is an error.
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>>;
    /// The stamp of a file, or `None` where it is not there.
    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>>;
    /// The bytes of a file, at most [`MOST_BYTES`] and one more, so that a longer file is known.
    /// What is no regular file is refused with [`NotAFile`], and never waited for.
    fn read(&self, file: &Path) -> io::Result<Vec<u8>>;
    /// The canonical path of a folder or a file, where it has one: to enter no folder twice and to
    /// know one root under two spellings. It follows every link, and is asked of no place that a
    /// link of a repository names. `NotFound` says that nothing stands there, and any other error
    /// that nobody knows.
    fn canonical(&self, path: &Path) -> io::Result<PathBuf>;
    /// The entries of a folder as they stand: a link is an entry of its own, and nothing is asked
    /// of where it leads. Files that hold no link give their items.
    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.items(folder)
    }
    /// What stands at a path, asked of the path itself, or `NotFound` where nothing stands there.
    /// Files that hold no link give a file by its stamp, and a folder where something is below.
    fn standing(&self, path: &Path) -> io::Result<Standing> {
        if let Some(stamp) = self.stamp(path)? {
            return Ok(Standing::File(stamp));
        }
        if self.items(path)?.is_empty() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        Ok(Standing::Folder)
    }
    /// The bytes of a file, as [`Files::read`] gives them, where its last name is no link: a link
    /// there is refused, and not followed. Files that hold no link read the file.
    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.read(file)
    }
}

/// The error of a read of something that is no regular file, as a pipe, a socket or a device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAFile;

impl core::fmt::Display for NotAFile {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("no regular file")
    }
}

impl std::error::Error for NotAFile {}

impl NotAFile {
    /// The error of [`Files::read`] for something that is no regular file.
    pub fn error() -> io::Error {
        io::Error::other(Self)
    }

    /// Whether an error of a read is this one.
    pub fn is(error: &io::Error) -> bool {
        error
            .get_ref()
            .is_some_and(|inner| inner.downcast_ref::<Self>().is_some())
    }
}

/// The file system.
#[derive(Clone, Copy, Debug, Default)]
pub struct Disk;

impl Files for Disk {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let entries = match std::fs::read_dir(folder).map_err(|error| asked(folder, error)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        // Each entry is asked about by its name in the canonical folder, which Windows reads as a
        // name and never as a device.
        let base = by_name(folder);
        let mut items = Vec::new();
        for entry in entries {
            let entry = entry?;
            // A name that is not UTF-8 is no name of a definition: it is shown, and not read.
            let raw = entry.file_name();
            let name = raw.to_string_lossy().into_owned();
            let lossy = raw.to_str().is_none();
            // The metadata of what a link points to. A link that points nowhere is a file
            // without a stamp, which the registry then fails to read and says so.
            let (folder, stamp) = match std::fs::metadata(base.join(&raw)) {
                Ok(metadata) if metadata.is_dir() => (true, None),
                Ok(metadata) => (false, Some(stamp_of(&metadata))),
                Err(_) => (false, None),
            };
            items.push(Item {
                name,
                lossy,
                link: false,
                folder,
                stamp,
            });
        }
        items.sort_by(|one, other| one.name.cmp(&other.name));
        Ok(items)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let listed = match std::fs::read_dir(folder) {
            Ok(listed) => listed,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut items = Vec::new();
        for entry in listed {
            let entry = entry?;
            let raw = entry.file_name();
            // The entry itself: a link is not followed.
            let (link, folder, stamp) = match std::fs::symlink_metadata(folder.join(&raw)) {
                Ok(metadata) if metadata.file_type().is_symlink() => (true, false, None),
                Ok(metadata) if metadata.is_dir() => (false, true, None),
                Ok(metadata) => (false, false, Some(stamp_of(&metadata))),
                Err(_) => (false, false, None),
            };
            items.push(Item {
                name: raw.to_string_lossy().into_owned(),
                lossy: raw.to_str().is_none(),
                link,
                folder,
                stamp,
            });
        }
        items.sort_by(|one, other| one.name.cmp(&other.name));
        Ok(items)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        let metadata = std::fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() {
            return Ok(Standing::Link(std::fs::read_link(path)?));
        }
        if metadata.is_dir() {
            return Ok(Standing::Folder);
        }
        Ok(Standing::File(stamp_of(&metadata)))
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        match std::fs::metadata(file) {
            Ok(metadata) if metadata.is_file() => Ok(Some(stamp_of(&metadata))),
            Ok(_) => Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        let canonical = self.canonical(file)?;
        if !std::fs::metadata(&canonical)?.is_file() {
            return Err(NotAFile::error());
        }
        read_opened(open_without_waiting(&canonical, true)?)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        read_here_after(file, || {})
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(by_name(path)).map_err(|error| asked(path, error))
    }
}

/// The error of a question about a path whose links were followed. The system says that nothing is
/// there also where the way to it is away, as a drive that is taken out for a moment: no folder on
/// the way is there, or the nearest one that is there is a link whose end is not. That is no
/// answer, and nobody knows then what stands at the path, so it is told apart from `NotFound`.
fn asked(path: &Path, error: io::Error) -> io::Error {
    if error.kind() != io::ErrorKind::NotFound {
        return error;
    }
    let mut above = path.ancestors().filter(|at| !at.as_os_str().is_empty());
    let known = match above.find(|at| std::fs::symlink_metadata(at).is_ok()) {
        Some(nearest) => std::fs::metadata(nearest).is_ok(),
        None => !path.has_root(),
    };
    if known {
        return error;
    }
    io::Error::new(io::ErrorKind::NotConnected, "the way to it is not there")
}

/// A path as the system reads a name: on Windows the canonical path of its folder with its last
/// name, so that a name such as `CON.md` is a file and no device; on Unix the path itself.
fn by_name(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let (Some(folder), Some(name)) = (path.parent(), path.file_name())
        && !folder.as_os_str().is_empty()
        && let Ok(folder) = std::fs::canonicalize(folder)
    {
        return folder.join(name);
    }
    path.to_owned()
}

/// The bytes of a file where its last name is no link ([`Files::read_here`]), with `between` run
/// after the name was asked what it is and before the open, where a test puts a link in the place
/// of the file, as a writer in the checkout could. The name itself, and then the open, follow no
/// link at the last name: a name that has become a link since the walk worked out its place is
/// refused, also in that moment, and read again at the next scan.
fn read_here_after(file: &Path, between: impl FnOnce()) -> io::Result<Vec<u8>> {
    if !std::fs::symlink_metadata(file)?.is_file() {
        return Err(NotAFile::error());
    }
    between();
    read_opened(open_without_waiting(file, false)?)
}

/// Opens a file to read without waiting: on Unix with `O_NONBLOCK`, so that the open of a pipe
/// does not wait for a writer, and with `O_NOCTTY`, so that a terminal never becomes the
/// process's own. Where `follow` is false, a link at the last name is not followed: on Unix the
/// open fails (`O_NOFOLLOW`), and on Windows it opens the link itself, which is no regular file.
fn open_without_waiting(file: &Path, follow: bool) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        let not_followed = if follow { 0 } else { libc::O_NOFOLLOW };
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | not_followed);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        /// `FILE_FLAG_OPEN_REPARSE_POINT`: the link or the junction itself is opened.
        const OPEN_THE_LINK: u32 = 0x0020_0000;
        if !follow {
            options.custom_flags(OPEN_THE_LINK);
        }
    }
    #[cfg(not(any(unix, windows)))]
    let _ = follow;
    options.open(file)
}

/// The bytes of an opened file, at most [`MOST_BYTES`] and one more, where its handle says that it
/// is a regular file: the handle is asked, so that a name which changed since it was asked is held
/// too. The file is closed when this returns.
fn read_opened(opened: std::fs::File) -> io::Result<Vec<u8>> {
    use std::io::Read as _;
    if !opened.metadata()?.is_file() {
        return Err(NotAFile::error());
    }
    let mut bytes = Vec::new();
    opened.take(MOST_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The stamp of a file by its metadata.
fn stamp_of(metadata: &std::fs::Metadata) -> Stamp {
    Stamp {
        len: metadata.len(),
        modified: metadata.modified().ok(),
        identity: identity_of(metadata),
    }
}

/// The device and the number of a file.
#[cfg(unix)]
fn identity_of(metadata: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    Some((metadata.dev(), metadata.ino()))
}

/// No identity: the standard library gives the index of a file on Windows only through a handle
/// that is open.
#[cfg(not(unix))]
fn identity_of(_metadata: &std::fs::Metadata) -> Option<(u64, u64)> {
    None
}

/// Files held in memory, for tests. Each file has its bytes, the count of the write that wrote
/// it last, which is the time of its stamp in seconds after 1970, and an identity, which a
/// replace changes. A folder is there where a file is below it. Every write moves the count, so
/// two writes never give one time, but [`Memory::write_keeping_stamp`].
#[derive(Debug, Default)]
pub struct Memory {
    held: Mutex<Held>,
}

/// What a [`Memory`] holds.
#[derive(Debug, Default)]
struct Held {
    files: BTreeMap<PathBuf, Kept>,
    writes: u64,
}

/// One file of a [`Memory`].
#[derive(Debug)]
struct Kept {
    bytes: Vec<u8>,
    written: u64,
    identity: u64,
}

impl Held {
    /// The count of the next write.
    fn next(&mut self) -> u64 {
        self.writes += 1;
        self.writes
    }
}

impl Memory {
    /// No files.
    pub fn new() -> Self {
        Self::default()
    }

    /// What it holds. A test that panicked while it held the lock leaves no half write, so the
    /// lock is taken whatever happened then.
    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Writes a file in place, as an editor that does not save by rename: a new file gets a new
    /// identity, and a file that is there keeps its own.
    pub fn write(&self, file: &Path, bytes: &[u8]) {
        let mut held = self.held();
        let written = held.next();
        match held.files.get_mut(file) {
            Some(kept) => {
                kept.bytes = bytes.to_vec();
                kept.written = written;
            }
            None => {
                held.files.insert(
                    file.to_owned(),
                    Kept {
                        bytes: bytes.to_vec(),
                        written,
                        identity: written,
                    },
                );
            }
        }
    }

    /// Writes a file in place and keeps its time, as a file system that keeps the time of a write
    /// to the second or worse sees two writes within one second. Where the length stays too, only
    /// the full reading of every file finds the change. A file that is not there is written as
    /// [`Memory::write`] writes it.
    pub fn write_keeping_stamp(&self, file: &Path, bytes: &[u8]) {
        let mut held = self.held();
        if let Some(kept) = held.files.get_mut(file) {
            kept.bytes = bytes.to_vec();
            return;
        }
        drop(held);
        self.write(file, bytes);
    }

    /// Writes a file beside and renames it over the file, as an editor that saves by rename:
    /// the file gets a new identity.
    pub fn replace(&self, file: &Path, bytes: &[u8]) {
        let mut held = self.held();
        let written = held.next();
        held.files.insert(
            file.to_owned(),
            Kept {
                bytes: bytes.to_vec(),
                written,
                identity: written,
            },
        );
    }

    /// Removes a file.
    pub fn remove(&self, file: &Path) {
        self.held().files.remove(file);
    }
}

impl Files for Memory {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let held = self.held();
        let mut items: BTreeMap<String, Item> = BTreeMap::new();
        for (path, kept) in &held.files {
            let Ok(below) = path.strip_prefix(folder) else {
                continue;
            };
            let mut names = below.components();
            let Some(Component::Normal(first)) = names.next() else {
                continue;
            };
            let name = first.to_string_lossy();
            let is_folder = names.next().is_some();
            items
                .entry(name.clone().into_owned())
                .or_insert_with(|| Item {
                    name: name.into_owned(),
                    lossy: first.to_str().is_none(),
                    link: false,
                    folder: is_folder,
                    stamp: (!is_folder).then(|| stamp_of_kept(kept)),
                });
        }
        Ok(items.into_values().collect())
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        Ok(self.held().files.get(file).map(stamp_of_kept))
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        let held = self.held();
        let kept = held
            .files
            .get(file)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file in the memory"))?;
        let most = usize::try_from(MOST_BYTES + 1).unwrap_or(usize::MAX);
        Ok(kept.bytes.iter().take(most).copied().collect())
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        Ok(path.to_owned())
    }
}

/// The stamp of a file of a [`Memory`].
fn stamp_of_kept(kept: &Kept) -> Stamp {
    Stamp {
        len: u64::try_from(kept.bytes.len()).unwrap_or(u64::MAX),
        modified: SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(kept.written)),
        identity: Some((0, kept.identity)),
    }
}

/// A file that a walk found, by its path below the folder walked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Found {
    /// Its path below the folder walked.
    pub(crate) path: FilePath,
    /// Its stamp, or `None` where the system gave none, as for a link that points nowhere.
    pub(crate) stamp: Option<Stamp>,
    /// In a walk within a checkout, the place that the walk worked out for it, with no link on the
    /// way, which is read without following a link at its last name ([`Files::read_here`]).
    pub(crate) place: Option<PathBuf>,
}

/// Why a walk left something out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Stop {
    /// A folder that could not be listed: the folder walked itself where `None`.
    Unreadable(Option<FilePath>),
    /// A folder [`MOST_DEPTH`] levels below the folder walked, which was not entered.
    TooDeep(FilePath),
    /// [`MOST_FILES`] files were found, and the walk stopped.
    TooMany,
    /// A link whose text leads out of the checkout that bounds the walk, which was not followed:
    /// the folder walked itself where `None`.
    Leaves(Option<FilePath>),
    /// A link that leads through more than [`MOST_LINKS`] links, as round a loop, which was not
    /// followed to its end: the folder walked itself where `None`.
    TooManyLinks(Option<FilePath>),
}

impl Stop {
    /// The path at or below which the walk may have missed a file, or `None` where it may have
    /// missed one anywhere.
    fn hides(&self) -> Option<&FilePath> {
        match self {
            Self::Unreadable(path) | Self::Leaves(path) | Self::TooManyLinks(path) => path.as_ref(),
            Self::TooDeep(path) => Some(path),
            Self::TooMany => None,
        }
    }
}

/// What a walk found.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Walk {
    /// The files, in the order of their paths.
    pub(crate) files: Vec<Found>,
    /// What it left out, and why.
    pub(crate) stops: Vec<Stop>,
    /// The folders that it met, entered or not.
    pub(crate) folders: Vec<FilePath>,
    /// The files and the folders whose name no path can hold, a name that is not UTF-8 or that
    /// holds a `\`. None of them is read, and no such folder is entered.
    pub(crate) unheld: Vec<Unheld>,
}

impl Walk {
    /// Whether the walk may have missed a file at a path: it did not see the whole of a folder there.
    pub(crate) fn may_miss(&self, path: &FilePath) -> bool {
        self.stops.iter().any(|stop| {
            stop.hides().is_none_or(|at| {
                let rest = path.as_str().strip_prefix(at.as_str());
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
        })
    }
}

/// A file or a folder whose name no path can hold.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Unheld {
    /// The path of its folder below the folder walked, `None` at its top.
    pub(crate) folder: Option<FilePath>,
    /// Its name, as it can be shown.
    pub(crate) name: String,
    /// Whether it is a folder.
    pub(crate) is_folder: bool,
}

/// A checkout of a repository as the walk within it knows it: by its canonical path, and by the
/// spelling that named it, so that a link whose text is written whole in either names a place of
/// the checkout (the module doc, # Links). The spelling counts where it is written whole and holds
/// no `..`, since a name before a `..` may be a link, so that the text alone does not tell where
/// the spelling leads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Checkout {
    /// The canonical path, from which every step of the walk is taken.
    canonical: PathBuf,
    /// The spelling that named the checkout, where it counts and is not its canonical path.
    named: Option<PathBuf>,
    /// Whether nobody knows if the checkout is there, as on a drive that is away.
    away: bool,
}

impl Checkout {
    /// The checkout that a spelling names. Its canonical path is asked of `files`, which follows
    /// the links of the spelling up to the checkout and nothing below it, so nothing is asked of a
    /// place that a link of the repository names. Where it has none, as where nothing stands
    /// there, the checkout is known by the spelling alone.
    pub(crate) fn named(files: &dyn Files, named: &Path) -> Self {
        let canonical = files.canonical(named);
        let error = canonical.as_ref().err();
        let away = error.is_some_and(|error| error.kind() != io::ErrorKind::NotFound);
        let canonical = canonical.unwrap_or_else(|_| named.to_owned());
        // A spelling with a `..` is not kept. One that is not written whole is kept, and counts
        // for nothing: it is the start of no text written whole (`inside_by_text`).
        let plain = named.components().all(|step| step != Component::ParentDir);
        let named = (plain && !same_place(named, &canonical)).then(|| named.to_owned());
        Self {
            canonical,
            named,
            away,
        }
    }

    /// A checkout known by its canonical path alone.
    pub(crate) fn at(canonical: &Path) -> Self {
        Self {
            canonical: canonical.to_owned(),
            named: None,
            away: false,
        }
    }

    /// The canonical path.
    pub(crate) fn canonical(&self) -> &Path {
        &self.canonical
    }

    /// The steps of a text written whole after the checkout, where the text begins with its
    /// canonical path or with the spelling that named it, name for name ([`inside_by_text`]).
    fn steps_after(&self, text: &Path) -> Option<PathBuf> {
        inside_by_text(&self.canonical, text).or_else(|| {
            self.named
                .as_deref()
                .and_then(|named| inside_by_text(named, text))
        })
    }
}

/// Walks a folder for its files: those at its top, and those in the folders below that `enter`
/// takes, by their path below the folder. It enters no folder twice, enters no folder more than
/// [`MOST_DEPTH`] levels below the folder (its top is level 0), and stops at [`MOST_FILES`] files.
///
/// Without `within`, it follows links, and knows a folder by its canonical path. With `within`,
/// the checkout of a repository, `folder` is a folder of the checkout by its last name, and the
/// walk follows no link: it works out where each link leads from its text, within the checkout
/// alone, and says a link that leads out of it, or through too many links (the module doc,
/// # Links). A link that points nowhere is taken as a file without a stamp, and its read fails. So
/// is an entry of which nobody knows what it is, as a link of the home whose end is not there, but
/// where `enter` takes its name it is a folder that could not be listed.
pub(crate) fn walk(
    files: &dyn Files,
    folder: &Path,
    enter: &dyn Fn(&FilePath) -> bool,
    within: Option<&Checkout>,
) -> Walk {
    walk_first(files, folder, &|_| false, enter, within)
}

/// Walks a folder as [`walk`] does, and takes in each folder the entries of which `first` says so before
/// the others: at the top, no number of other files hides one of them past [`MOST_FILES`].
pub(crate) fn walk_first(
    files: &dyn Files,
    folder: &Path,
    first: &dyn Fn(&FilePath) -> bool,
    enter: &dyn Fn(&FilePath) -> bool,
    within: Option<&Checkout>,
) -> Walk {
    let mut walker = Walker {
        files,
        first,
        enter,
        within,
        entered: BTreeSet::new(),
        walk: Walk::default(),
    };
    match within {
        None => {
            let top = files
                .canonical(folder)
                .unwrap_or_else(|_| folder.to_owned());
            walker.entered.insert(top);
            walker.below(folder, None, 0);
        }
        Some(within) if within.away => walker.walk.stops.push(Stop::Unreadable(None)),
        Some(within) => {
            let name = folder.file_name().map_or_else(PathBuf::new, PathBuf::from);
            match Trail::new(files, within, 0).follow(within.canonical(), &name) {
                Led::To(top) => {
                    walker.entered.insert(top.clone());
                    walker.below(&top, None, 0);
                }
                // A folder that is not there holds no file.
                Led::Missing(_) => {}
                Led::Unknown(_) => walker.walk.stops.push(Stop::Unreadable(None)),
                Led::Leaves => walker.walk.stops.push(Stop::Leaves(None)),
                Led::TooManyLinks => walker.walk.stops.push(Stop::TooManyLinks(None)),
            }
        }
    }
    let mut walk = walker.walk;
    walk.files.sort_by(|one, other| one.path.cmp(&other.path));
    walk
}

/// A walk under way.
struct Walker<'a> {
    files: &'a dyn Files,
    first: &'a dyn Fn(&FilePath) -> bool,
    enter: &'a dyn Fn(&FilePath) -> bool,
    within: Option<&'a Checkout>,
    /// The folders entered: by their canonical path, or within a checkout by their place.
    entered: BTreeSet<PathBuf>,
    walk: Walk,
}

/// What an entry of a folder is, where the walk takes it.
enum Taken {
    /// A file, with its stamp and, within a checkout, its place.
    File(Option<Stamp>, Option<PathBuf>),
    /// A folder, by the path to list it at and the path that knows it once.
    Folder(PathBuf, PathBuf),
}

impl Walker<'_> {
    /// Walks one folder of the walk, at a level below the folder walked.
    fn below(&mut self, folder: &Path, below: Option<&FilePath>, level: usize) {
        let listed = match self.within {
            None => self.files.items(folder),
            Some(_) => self.files.entries(folder),
        };
        let Ok(items) = listed else {
            self.walk.stops.push(Stop::Unreadable(below.cloned()));
            return;
        };
        let path_of = |item: &Item| {
            let text = match below {
                Some(above) => format!("{}/{}", above.as_str(), item.name),
                None => item.name.clone(),
            };
            (!item.lossy).then(|| FilePath::new(&text)).flatten()
        };
        let mut items: Vec<(Option<FilePath>, Item)> = items
            .into_iter()
            .map(|item| (path_of(&item), item))
            .collect();
        // Which files a bound leaves out does not hang on the order in which the system lists a folder.
        items.sort_by_cached_key(|(path, item)| {
            let is_first = path.as_ref().is_some_and(|path| (self.first)(path));
            (!is_first, item.name.clone())
        });
        for (path, item) in items {
            let Some(path) = path else {
                self.walk.unheld.push(Unheld {
                    folder: below.cloned(),
                    name: item.name,
                    is_folder: item.folder,
                });
                continue;
            };
            let Some(taken) = self.taken(folder, &item, &path) else {
                continue;
            };
            match taken {
                Taken::File(stamp, place) => {
                    if self.walk.files.len() >= MOST_FILES {
                        if !self.walk.stops.contains(&Stop::TooMany) {
                            self.walk.stops.push(Stop::TooMany);
                        }
                        return;
                    }
                    self.walk.files.push(Found { path, stamp, place });
                }
                Taken::Folder(inner, known) => {
                    self.walk.folders.push(path.clone());
                    if !(self.enter)(&path) || self.entered.contains(&known) {
                        continue;
                    }
                    if level >= MOST_DEPTH {
                        self.walk.stops.push(Stop::TooDeep(path));
                        continue;
                    }
                    self.entered.insert(known);
                    self.below(&inner, Some(&path), level + 1);
                }
            }
        }
    }

    /// An entry of which nobody knows what it is: a folder that could not be listed where the walk
    /// would enter one of its name, and else a file without a stamp, whose read says what is wrong.
    fn unknown(&mut self, path: &FilePath, place: Option<PathBuf>) -> Option<Taken> {
        if (self.enter)(path) {
            self.walk.stops.push(Stop::Unreadable(Some(path.clone())));
            return None;
        }
        Some(Taken::File(None, place))
    }

    /// What an entry is: followed through its links without a bound, or within a checkout worked
    /// out from the text of its links. `None` where it is not taken, and what was said of it.
    fn taken(&mut self, folder: &Path, item: &Item, path: &FilePath) -> Option<Taken> {
        let inner = folder.join(&item.name);
        let Some(within) = self.within else {
            if !item.folder && item.stamp.is_none() {
                return self.unknown(path, None);
            }
            if !item.folder {
                return Some(Taken::File(item.stamp, None));
            }
            let known = self
                .files
                .canonical(&inner)
                .unwrap_or_else(|_| inner.clone());
            return Some(Taken::Folder(inner, known));
        };
        if !item.link {
            return match item.stamp {
                _ if item.folder => Some(Taken::Folder(inner.clone(), inner)),
                None => self.unknown(path, Some(inner)),
                stamp => Some(Taken::File(stamp, Some(inner))),
            };
        }
        let led = match self.files.standing(&inner) {
            Ok(Standing::Link(text)) => Trail::new(self.files, within, 1).follow(folder, &text),
            // The entry stopped being a link since the listing: it is taken as it stands now.
            Ok(Standing::Folder) => Led::To(inner.clone()),
            Ok(Standing::File(_)) => Led::Missing(inner.clone()),
            Err(error) => Led::none(&error, inner.clone()),
        };
        let place = match led {
            Led::To(place) => place,
            Led::Missing(place) => return Some(Taken::File(None, Some(place))),
            Led::Unknown(place) => return self.unknown(path, Some(place)),
            Led::Leaves => {
                self.walk.stops.push(Stop::Leaves(Some(path.clone())));
                return None;
            }
            Led::TooManyLinks => {
                self.walk.stops.push(Stop::TooManyLinks(Some(path.clone())));
                return None;
            }
        };
        Some(match self.files.standing(&place) {
            Ok(Standing::Folder) => Taken::Folder(place.clone(), place),
            Ok(Standing::File(stamp)) => Taken::File(Some(stamp), Some(place)),
            Ok(Standing::Link(_)) => Taken::File(None, Some(place)),
            Err(_) => return self.unknown(path, Some(place)),
        })
    }
}

/// Where the text of a link leads, worked out within a checkout.
#[derive(Debug, PartialEq, Eq)]
enum Led {
    /// To a place of the checkout, with no link on the way.
    To(PathBuf),
    /// To a name of the checkout that is not there: the place where it would stand.
    Missing(PathBuf),
    /// To a name of the checkout of which the system does not say whether it is there: its place.
    Unknown(PathBuf),
    /// Out of the checkout, at a step that was not taken.
    Leaves,
    /// Through more than [`MOST_LINKS`] links.
    TooManyLinks,
}

impl Led {
    /// What the error of a question about a place says: that nothing is there, or nothing at all.
    fn none(error: &io::Error, place: PathBuf) -> Self {
        if error.kind() == io::ErrorKind::NotFound {
            Self::Missing(place)
        } else {
            Self::Unknown(place)
        }
    }
}

/// The way of one name through the links that it meets, within a checkout.
struct Trail<'a> {
    files: &'a dyn Files,
    /// The checkout.
    within: &'a Checkout,
    /// The links followed so far.
    links: usize,
}

impl<'a> Trail<'a> {
    /// A way within a checkout that has followed `links` links already.
    fn new(files: &'a dyn Files, within: &'a Checkout, links: usize) -> Self {
        Self {
            files,
            within,
            links,
        }
    }

    /// Where a text leads from a folder of the checkout, `from`, which holds no link: one step at
    /// a time, asking nothing of a place before it is known to be in the checkout.
    fn follow(&mut self, from: &Path, text: &Path) -> Led {
        if self.links > MOST_LINKS {
            return Led::TooManyLinks;
        }
        let whole =
            text.has_root() || matches!(text.components().next(), Some(Component::Prefix(_)));
        let rest: PathBuf;
        let within = self.within.canonical();
        let (mut at, steps): (PathBuf, Vec<Component<'_>>) = if whole {
            match self.within.steps_after(text) {
                Some(found) => {
                    rest = found;
                    (within.to_owned(), rest.components().collect())
                }
                None => return Led::Leaves,
            }
        } else {
            (from.to_owned(), text.components().collect())
        };
        for step in steps {
            match step {
                Component::CurDir => {}
                Component::ParentDir => {
                    if at.as_path() == within || !at.pop() || !at.starts_with(within) {
                        return Led::Leaves;
                    }
                }
                Component::Normal(name) => {
                    let next = at.join(name);
                    match self.files.standing(&next) {
                        Ok(Standing::Link(text)) => {
                            self.links += 1;
                            match self.follow(&at, &text) {
                                Led::To(place) => at = place,
                                other => return other,
                            }
                        }
                        Ok(Standing::Folder | Standing::File(_)) => at = next,
                        Err(error) => return Led::none(&error, next),
                    }
                }
                Component::RootDir | Component::Prefix(_) => return Led::Leaves,
            }
        }
        Led::To(at)
    }
}

/// The steps of a text written whole after a spelling of the checkout, `within`, which is written
/// whole and holds no `..`, as a path of its own, where the text begins with that spelling name
/// for name, or `None`. Windows and macOS compare names without their case, as their file systems
/// do by default.
fn inside_by_text(within: &Path, text: &Path) -> Option<PathBuf> {
    let text = as_written(text);
    let checkout = names_of_whole(within)?;
    let base = names_of_whole(&text)?;
    let begins = base.len() >= checkout.len()
        && checkout
            .iter()
            .zip(&base)
            .all(|(one, other)| same_name(one, other));
    if !begins {
        return None;
    }
    let steps: Vec<Component<'_>> = text.components().collect();
    let rooted = steps
        .iter()
        .position(|step| matches!(step, Component::RootDir))?;
    let after = rooted + checkout.len();
    Some(steps.get(after..)?.iter().collect())
}

/// The text of a link as a path: on Windows the NT form of the text of a junction, `\??\C:\...`,
/// is the `\\?\` form.
fn as_written(text: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(rest) = text.to_str().and_then(|text| text.strip_prefix(r"\??\")) {
        return PathBuf::from(format!(r"\\?\{rest}"));
    }
    text.to_owned()
}

/// The base and the leading names of a path written whole, up to its first `.` or `..`: the base
/// is the drive or the share with its root, or the root alone. `None` for a path that is not
/// written whole, or that names a device.
fn names_of_whole(path: &Path) -> Option<Vec<String>> {
    let mut components = path.components().peekable();
    let mut names = Vec::new();
    match components.peek() {
        Some(Component::Prefix(prefix)) => {
            use std::path::Prefix;
            let base = match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                    format!("disk:{}", char::from(drive).to_ascii_lowercase())
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
                    "share:{}\\{}",
                    server.to_string_lossy(),
                    share.to_string_lossy()
                ),
                Prefix::Verbatim(_) | Prefix::DeviceNS(_) => return None,
            };
            components.next();
            if components.next() != Some(Component::RootDir) {
                return None;
            }
            names.push(base);
        }
        Some(Component::RootDir) => {
            components.next();
            names.push("/".to_owned());
        }
        _ => return None,
    }
    for component in components {
        match component {
            Component::Normal(name) => names.push(name.to_string_lossy().into_owned()),
            _ => break,
        }
    }
    Some(names)
}

/// Whether two names are one, as the system compares them.
fn same_name(one: &str, other: &str) -> bool {
    // Windows and macOS compare names without their case, as their file systems do by default. A
    // folder there that compares them with their case, as one made case-sensitive on Windows or a
    // volume of macOS formatted so, is left as it is: its names are compared without case too.
    if cfg!(any(windows, target_os = "macos")) {
        one == other || one.to_lowercase() == other.to_lowercase()
    } else {
        one == other
    }
}

/// Why the bytes of a file are no text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotText {
    /// The place of the first byte that is not UTF-8.
    pub at: Place,
}

/// The byte order mark of UTF-8.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// The text of a file as every reader takes it: UTF-8, a byte order mark at the start taken off,
/// and every CR LF read as LF. A CR alone stays.
pub fn text_of(bytes: &[u8]) -> Result<String, NotText> {
    let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
    match core::str::from_utf8(bytes) {
        Ok(text) => Ok(text.replace("\r\n", "\n")),
        Err(error) => {
            let valid = &bytes[..error.valid_up_to()];
            let before = core::str::from_utf8(valid).unwrap_or_default();
            Err(NotText {
                at: Place::of_offset(before, before.len()),
            })
        }
    }
}

/// The checkout that holds a folder: the nearest folder at or above it with `.hive/project.toml`.
/// It goes up from the folder as given, which a caller gives by its canonical path, and stops at
/// the root of the volume.
///
/// Each folder on the way up is taken as the checkout that it would be, known by its canonical
/// path, and no link in it is followed: the way to `.hive/project.toml` is worked out from the
/// text of each link on it, as the walk works it out (the module doc, # Links), and nothing is
/// asked of a place outside that folder. A way that ends at a file makes the folder a checkout. So
/// does a way that leaves the folder or leads through more than [`MOST_LINKS`] links, where
/// nothing is known of its end, so that the walk of the checkout then says why. Such a folder is a
/// checkout of its own also where a folder above it is one.
///
/// The person's folder, `person`, which the caller gives, is no checkout: its `.hive` is the name
/// of the default home, whatever home the caller names, and no repository keeps its definitions
/// there, so the search passes over it and asks nothing of its `.hive` for the search. Nor is the folder whose
/// `.hive` is the home of the caller, `home`, whether its `.hive` is a link or not, since the home
/// is no project. The search goes on above either (`HomeAt`).
pub fn repository_of(
    files: &dyn Files,
    folder: &Path,
    home: &Path,
    person: Option<&Path>,
) -> Option<PathBuf> {
    let marker = Path::new(FOLDER).join("project.toml");
    let home = HomeAt::of(files, home, person);
    let holds = |above: &Path| {
        !home.is_hive_of(files, above)
            && match Trail::new(files, &Checkout::at(above), 0).follow(above, &marker) {
                Led::To(place) => matches!(files.standing(&place), Ok(Standing::File(_))),
                Led::Missing(_) | Led::Unknown(_) => false,
                Led::Leaves | Led::TooManyLinks => true,
            }
    };
    folder
        .ancestors()
        .filter(|above| !above.as_os_str().is_empty())
        .find(|above| holds(above))
        .map(Path::to_path_buf)
}

/// The home, as the search for a checkout knows it, so that neither the person's folder nor the
/// folder whose `.hive` is the home is taken for a checkout. The home is held by its canonical
/// path, and by the path that names it. The home, the folders above it and the person's folder are
/// the person's own, so their links are followed to make them canonical.
struct HomeAt {
    /// The folders whose `.hive` is the home by its name, each by its canonical path: the folder
    /// above the home as it is named, and the folder above its canonical path, where the name of
    /// the home there is `.hive`.
    folders: Vec<PathBuf>,
    /// The paths that name the home: its canonical path, and the path that the caller gave.
    named: Vec<PathBuf>,
    /// The person's folder by its canonical path, where it is known. Its `.hive` is the name of the
    /// default home, whatever home the caller names.
    person: Option<PathBuf>,
}

impl HomeAt {
    /// The home that a caller names `home`, for the person whose folder is `person`.
    fn of(files: &dyn Files, home: &Path, person: Option<&Path>) -> Self {
        let canonical = files.canonical(home).ok();
        let folders = [Some(home.to_owned()), canonical.clone()]
            .into_iter()
            .flatten()
            .filter(|home| {
                home.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| same_name(name, FOLDER))
            })
            .filter_map(|home| {
                let above = home.parent()?;
                if above.as_os_str().is_empty() {
                    return None;
                }
                files.canonical(above).ok()
            })
            .collect();
        let person = person.and_then(|person| files.canonical(person).ok());
        let named = canonical.into_iter().chain([home.to_owned()]).collect();
        Self {
            folders,
            named,
            person,
        }
    }

    /// Whether the `.hive` of a folder, given by its canonical path, is a home: the folder is the
    /// person's, whose `.hive` is the name of the default home, or it is one of
    /// [`HomeAt::folders`], or its `.hive` is a link whose text names the home, as far as the text
    /// alone tells ([`named_by_text`]). Nothing is asked of the `.hive` of the person's folder here. Of
    /// any other folder nothing but its `.hive` is asked, which is read and never followed.
    fn is_hive_of(&self, files: &dyn Files, folder: &Path) -> bool {
        if self.person.as_deref() == Some(folder) || self.folders.iter().any(|home| home == folder)
        {
            return true;
        }
        let Ok(Standing::Link(text)) = files.standing(&folder.join(FOLDER)) else {
            return false;
        };
        named_by_text(folder, &text)
            .is_some_and(|place| self.named.iter().any(|home| same_place(&place, home)))
    }
}

/// The place that the text of a link names from the folder of the link, `from`, as far as the text
/// alone tells, or `None`: a text written whole with no `.` and no `..`, or a text that climbs from
/// `from` with `..` before it names anything, and holds no `..` after a name, since `a/..` is not
/// the folder that holds `a` where `a` is a link. `from` is a canonical path, so the folders that
/// `..` climbs to from it are the folders above it.
fn named_by_text(from: &Path, text: &Path) -> Option<PathBuf> {
    let text = as_written(text);
    let whole = text.has_root() || matches!(text.components().next(), Some(Component::Prefix(_)));
    if whole {
        let plain = text
            .components()
            .all(|step| !matches!(step, Component::CurDir | Component::ParentDir));
        return plain.then_some(text);
    }
    let mut at = from.to_owned();
    let mut named = false;
    for step in text.components() {
        match step {
            Component::CurDir => {}
            Component::ParentDir if !named => {
                if !at.pop() {
                    return None;
                }
            }
            Component::Normal(name) => {
                named = true;
                at.push(name);
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(at)
}

/// Whether two paths written whole name one place, name for name as the system compares names,
/// where neither holds a `.` or a `..`. A path in the `\\?\` form and one without it name one place
/// where their drive and their names agree.
fn same_place(one: &Path, other: &Path) -> bool {
    let names = |path: &Path| {
        let plain = path
            .components()
            .all(|step| !matches!(step, Component::CurDir | Component::ParentDir));
        if plain { names_of_whole(path) } else { None }
    };
    match (names(one), names(other)) {
        (Some(one), Some(other)) => {
            one.len() == other.len()
                && one
                    .iter()
                    .zip(&other)
                    .all(|(one, other)| same_name(one, other))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_of_takes_off_a_bom_and_reads_crlf_as_lf() {
        assert_eq!(
            text_of(b"\xEF\xBB\xBFa = 1\r\nb = 2\r\n"),
            Ok("a = 1\nb = 2\n".to_owned())
        );
        // A CR alone stays, and a byte order mark that is not at the start stays.
        assert_eq!(text_of(b"a\rb\r\n"), Ok("a\rb\n".to_owned()));
        assert_eq!(text_of(b"a\xEF\xBB\xBF"), Ok("a\u{feff}".to_owned()));
        assert_eq!(text_of(b""), Ok(String::new()));
        // The first byte that is not UTF-8 is at line 2, column 3, after a byte order mark and a
        // character of two bytes.
        assert_eq!(
            text_of(b"\xEF\xBB\xBFa\r\n\xC3\xA4b\xFFc"),
            Err(NotText {
                at: Place { line: 2, column: 3 }
            })
        );
    }

    #[test]
    fn a_file_path_refuses_backslash_dot_and_dotdot() {
        for refused in [
            "",
            "roles\\x.md",
            ".",
            "..",
            "roles/../x.md",
            "./x.md",
            "/x.md",
            "roles//x.md",
            "roles/",
        ] {
            assert_eq!(FilePath::new(refused), None, "{refused:?}");
        }
        let path = FilePath::new("roles/reviewer.md");
        assert_eq!(
            path.as_ref().map(FilePath::as_str),
            Some("roles/reviewer.md")
        );
        assert_eq!(path.as_ref().map(FilePath::stem), Some("reviewer"));
        assert_eq!(
            FilePath::new(".hidden").as_ref().map(FilePath::stem),
            Some("")
        );
    }

    #[test]
    fn memory_gives_a_new_identity_on_replace() {
        let memory = Memory::new();
        let file = Path::new("home").join("router.toml");
        memory.write(&file, b"a = 1\n");
        let first = memory.stamp(&file).ok().flatten();
        memory.write(&file, b"a = 2\n");
        let written = memory.stamp(&file).ok().flatten();
        memory.replace(&file, b"a = 3\n");
        let replaced = memory.stamp(&file).ok().flatten();
        memory.write_keeping_stamp(&file, b"a = 4\n");
        let kept = memory.stamp(&file).ok().flatten();

        let identity = |stamp: Option<Stamp>| stamp.and_then(|stamp| stamp.identity);
        let modified = |stamp: Option<Stamp>| stamp.and_then(|stamp| stamp.modified);
        assert!(identity(first).is_some());
        // A write in place keeps the identity and moves the time.
        assert_eq!(identity(first), identity(written));
        assert_ne!(modified(first), modified(written));
        // A save by rename gives a new identity.
        assert_ne!(identity(written), identity(replaced));
        // A write that keeps the stamp changes only the bytes.
        assert_eq!(replaced, kept);
        assert_eq!(memory.read(&file).ok(), Some(b"a = 4\n".to_vec()));

        memory.remove(&file);
        assert_eq!(memory.stamp(&file).ok(), Some(None));
        assert_eq!(
            memory.read(&file).map_err(|error| error.kind()),
            Err(io::ErrorKind::NotFound)
        );
    }

    #[test]
    fn memory_lists_files_and_the_folders_below() {
        let memory = Memory::new();
        let home = Path::new("home");
        memory.write(&home.join("router.toml"), b"");
        memory.write(&home.join("roles").join("b.md"), b"");
        memory.write(&home.join("roles").join("a.md"), b"");
        let items = memory.items(home).unwrap_or_default();
        let names: Vec<(&str, bool)> = items
            .iter()
            .map(|item| (item.name.as_str(), item.folder))
            .collect();
        assert_eq!(names, [("roles", true), ("router.toml", false)]);
        assert!(items.iter().all(|item| item.folder == item.stamp.is_none()));
        assert_eq!(memory.items(Path::new("elsewhere")).ok(), Some(Vec::new()));
    }

    #[test]
    fn a_file_longer_than_the_most_is_read_to_one_byte_more() {
        let memory = Memory::new();
        let file = Path::new("big.toml");
        let most = usize::try_from(MOST_BYTES).unwrap_or(usize::MAX);
        memory.write(file, &vec![b'#'; most + 10]);
        assert_eq!(
            memory.read(file).map(|bytes| bytes.len()).ok(),
            Some(most + 1)
        );
    }

    /// A chain of folders, `a/a/a/...`, each with one file, where every folder holds a link
    /// `back` to the top: a walk that followed it into a folder that it entered already would go
    /// round for ever.
    struct Chain;

    impl Files for Chain {
        fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
            let _ = folder;
            let stamp = Stamp {
                len: 0,
                modified: None,
                identity: None,
            };
            Ok(vec![
                Item {
                    name: "a".to_owned(),
                    lossy: false,
                    link: false,
                    folder: true,
                    stamp: None,
                },
                Item {
                    name: "back".to_owned(),
                    lossy: false,
                    link: false,
                    folder: true,
                    stamp: None,
                },
                Item {
                    name: "file.toml".to_owned(),
                    lossy: false,
                    link: false,
                    folder: false,
                    stamp: Some(stamp),
                },
            ])
        }

        fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
            let _ = file;
            Ok(None)
        }

        fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
            let _ = file;
            Ok(Vec::new())
        }

        fn canonical(&self, folder: &Path) -> io::Result<PathBuf> {
            // A link `back` leads to the top, whatever stands before it.
            if folder.ends_with("back") {
                Ok(PathBuf::from("top"))
            } else {
                Ok(folder.to_owned())
            }
        }
    }

    #[test]
    fn the_walk_stops_at_the_most_depth_and_enters_no_folder_twice() {
        let walk = walk(&Chain, Path::new("top"), &|_| true, None);
        // One file at the top and one in each of the 16 levels of `a` below it.
        assert_eq!(walk.files.len(), MOST_DEPTH + 1);
        let deepest = vec!["a"; MOST_DEPTH].join("/");
        assert!(
            walk.files
                .iter()
                .any(|found| found.path.as_str() == format!("{deepest}/file.toml"))
        );
        // The folder below the deepest is not entered, and is said.
        assert_eq!(
            walk.stops,
            [Stop::TooDeep(FilePath(format!("{deepest}/a")))]
        );
        // No link `back` was entered: every one leads to the top, entered first.
        assert!(
            walk.files
                .iter()
                .all(|found| !found.path.as_str().contains("back"))
        );

        // A walk enters only the folders that its caller takes.
        let top = walk_top(&Chain);
        assert_eq!(top.files.len(), 1);
        assert!(top.stops.is_empty());
    }

    #[test]
    fn a_walk_may_have_missed_what_stands_at_or_below_what_it_did_not_see() {
        let path = |text: &str| FilePath::new(text).unwrap_or_else(|| panic!("{text} is a path"));
        let misses = |stop: Stop| {
            let walk = Walk {
                stops: vec![stop],
                ..Walk::default()
            };
            ["a", "a/b.toml", "ab.toml", "c.toml"].map(|text| walk.may_miss(&path(text)))
        };
        let below = [true, true, false, false];
        let at = || path("a");
        assert_eq!(misses(Stop::Unreadable(Some(at()))), below);
        assert_eq!(misses(Stop::TooDeep(at())), below);
        assert_eq!(misses(Stop::Leaves(Some(at()))), below);
        assert_eq!(misses(Stop::TooManyLinks(Some(at()))), below);
        for stop in [
            Stop::Unreadable(None),
            Stop::Leaves(None),
            Stop::TooManyLinks(None),
            Stop::TooMany,
        ] {
            assert_eq!(misses(stop), [true; 4]);
        }
        assert!(!Walk::default().may_miss(&at()));
    }

    /// Whether a folder of the disk has no entries, or nobody knows what it holds, and whether it is
    /// not there, or nobody knows that.
    fn known(folder: &Path) -> [io::ErrorKind; 2] {
        let listed = Disk.items(folder).map(|items| assert_eq!(items, []));
        let canonical = Disk.canonical(folder);
        [
            listed.map_or_else(|error| error.kind(), |()| io::ErrorKind::NotFound),
            canonical.expect_err("nothing stands there").kind(),
        ]
    }

    #[test]
    fn a_folder_that_is_not_there_has_no_entries() {
        let there = std::env::temp_dir();
        for gone in ["no-folder-of-this-name", "no-folder-of-this-name/below"] {
            assert_eq!(known(&there.join(gone)), [io::ErrorKind::NotFound; 2]);
        }
        let relative = Path::new("no-folder-of-this-name/below");
        assert_eq!(known(relative), [io::ErrorKind::NotFound; 2]);
    }

    /// A drive that the system does not name gives no answer about what it holds.
    #[cfg(windows)]
    #[test]
    fn a_folder_on_a_drive_that_is_away_is_not_an_empty_one() {
        let mut drives = ('D'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\")));
        let away = drives.find(|drive| {
            let asked = std::fs::symlink_metadata(drive);
            asked.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
        });
        let away = away.expect("a letter of no drive");
        for folder in [away.join("app").join(".hive"), away.join("app")] {
            assert_eq!(known(&folder), [io::ErrorKind::NotConnected; 2]);
        }
        let checkout = Checkout::named(&Disk, &away.join("app"));
        let walk = walk(
            &Disk,
            &away.join("app").join(".hive"),
            &|_| true,
            Some(&checkout),
        );
        assert_eq!(walk.stops, [Stop::Unreadable(None)]);
    }

    /// A walk of the top alone.
    fn walk_top(files: &dyn Files) -> Walk {
        walk(files, Path::new("top"), &|_| false, None)
    }

    /// Files in memory with links: each link has its text, and every path asked is kept, so that a
    /// test sees that nothing outside a checkout was asked. A path is its own canonical path, but
    /// where `canonical` gives another.
    struct Linked {
        memory: Memory,
        links: BTreeMap<PathBuf, PathBuf>,
        canonical: BTreeMap<PathBuf, PathBuf>,
        asked: Mutex<Vec<PathBuf>>,
    }

    impl Linked {
        fn asked(&self, path: &Path) {
            self.asked
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(path.to_owned());
        }

        /// Every path asked, from the first.
        fn every_asked(&self) -> Vec<PathBuf> {
            self.asked
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }
    }

    impl Files for Linked {
        fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
            self.asked(folder);
            self.memory.items(folder)
        }

        fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
            self.asked(file);
            self.memory.stamp(file)
        }

        fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
            self.asked(file);
            self.memory.read(file)
        }

        fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
            self.asked(path);
            Ok(self
                .canonical
                .get(path)
                .cloned()
                .unwrap_or_else(|| path.to_owned()))
        }

        fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
            self.asked(folder);
            let mut items: Vec<Item> = self
                .memory
                .items(folder)?
                .into_iter()
                .filter(|item| !self.links.contains_key(&folder.join(&item.name)))
                .collect();
            for link in self.links.keys() {
                if link.parent() == Some(folder)
                    && let Some(name) = link.file_name()
                {
                    items.push(Item {
                        name: name.to_string_lossy().into_owned(),
                        lossy: false,
                        link: true,
                        folder: false,
                        stamp: None,
                    });
                }
            }
            items.sort_by(|one, other| one.name.cmp(&other.name));
            Ok(items)
        }

        fn standing(&self, path: &Path) -> io::Result<Standing> {
            self.asked(path);
            if let Some(text) = self.links.get(path) {
                return Ok(Standing::Link(text.clone()));
            }
            if let Some(stamp) = self.memory.stamp(path)? {
                return Ok(Standing::File(stamp));
            }
            let below = !self.memory.items(path)?.is_empty()
                || self.links.keys().any(|link| link.parent() == Some(path));
            if below {
                Ok(Standing::Folder)
            } else {
                Err(io::Error::from(io::ErrorKind::NotFound))
            }
        }

        fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
            self.asked(file);
            self.memory.read(file)
        }
    }

    /// The paths of the files of a walk, and their places.
    fn found(walk: &Walk) -> Vec<(&str, Option<&Path>)> {
        walk.files
            .iter()
            .map(|found| (found.path.as_str(), found.place.as_deref()))
            .collect()
    }

    #[test]
    fn a_walk_within_a_checkout_reads_its_links_and_asks_nothing_outside_it() {
        let checkout = Path::new("repo");
        let hive = checkout.join(FOLDER);
        let memory = Memory::new();
        for path in [
            "repo/.hive/router.toml",
            "repo/.hive/roles/own.md",
            "repo/docs/y.md",
            "repo/docs/b/z.md",
            "repo/docs/deep/d.md",
            "repo/b/top.md",
            "repo/sub/keep.md",
            "home/roles/away.md",
            "elsewhere/x.md",
        ] {
            memory.write(&FilePath(path.to_owned()).under(Path::new("")), b"");
        }
        let link = |at: &str, text: &str| {
            (
                FilePath(at.to_owned()).under(Path::new("")),
                PathBuf::from(text),
            )
        };
        let mut links = BTreeMap::from([
            // Out, by a text that climbs and by a text written whole.
            link("repo/.hive/roles/away.md", "../../../home/roles/away.md"),
            link("repo/.hive/away", "/elsewhere"),
            // Within: a folder of the checkout.
            link("repo/.hive/near", "../docs"),
            // Out through a link that is inside: `in` leads to `sub`, and `sub/x` climbs out.
            link("repo/in", "sub"),
            link("repo/sub/x", "../../elsewhere"),
            link("repo/.hive/through", "../in/x"),
            // `a/../b` with `a` a link is `docs/b`, never `b`.
            link("repo/a", "docs/deep"),
            link("repo/.hive/bent", "../a/../b"),
            // Within, to a name that is not there.
            link("repo/.hive/gone.md", "../nothing.md"),
            // Round a loop.
            link("repo/.hive/round", "round"),
        ]);
        // A chain of links within the checkout: `.hive/chain` and 39 links more reach `docs`, and
        // `.hive/over` goes through one link more.
        for index in 1..=40 {
            let next = if index == 40 {
                "../docs".to_owned()
            } else {
                format!("l{}", index + 1)
            };
            links.insert(
                FilePath(format!("repo/chain/l{index}")).under(Path::new("")),
                PathBuf::from(next),
            );
        }
        links.insert(hive.join("chain"), PathBuf::from("../chain/l2"));
        links.insert(hive.join("over"), PathBuf::from("../chain/l1"));
        let files = Linked {
            memory,
            links,
            canonical: BTreeMap::new(),
            asked: Mutex::new(Vec::new()),
        };
        let walk = walk(&files, &hive, &|_| true, Some(&Checkout::at(checkout)));
        let docs = |name: &str| checkout.join("docs").join(name);
        assert_eq!(
            found(&walk),
            [
                ("bent/z.md", Some(docs("b").join("z.md").as_path())),
                ("chain/deep/d.md", Some(docs("deep").join("d.md").as_path())),
                ("chain/y.md", Some(docs("y.md").as_path())),
                ("gone.md", Some(checkout.join("nothing.md").as_path())),
                (
                    "roles/own.md",
                    Some(hive.join("roles").join("own.md").as_path())
                ),
                ("router.toml", Some(hive.join("router.toml").as_path())),
            ]
        );
        assert_eq!(walk.files[3].stamp, None);
        // A folder that the walk entered already is not walked again: `bent` reached `docs/b`
        // before `chain` did, and `chain` reached `docs` before `near` did.
        assert_eq!(
            walk.stops,
            [
                Stop::Leaves(Some(FilePath("away".to_owned()))),
                Stop::TooManyLinks(Some(FilePath("over".to_owned()))),
                Stop::Leaves(Some(FilePath("roles/away.md".to_owned()))),
                Stop::TooManyLinks(Some(FilePath("round".to_owned()))),
                Stop::Leaves(Some(FilePath("through".to_owned()))),
            ]
        );
        for path in files.every_asked() {
            assert!(path.starts_with(checkout), "{}", path.display());
        }

        // A `.hive/` that leads out of its checkout is not listed at all.
        let mut files = files;
        files
            .links
            .insert(hive.clone(), PathBuf::from("../../elsewhere"));
        files.asked = Mutex::new(Vec::new());
        let walk = super::walk(&files, &hive, &|_| true, Some(&Checkout::at(checkout)));
        assert!(walk.files.is_empty());
        assert_eq!(walk.stops, [Stop::Leaves(None)]);
        for path in files.every_asked() {
            assert!(path.starts_with(checkout), "{}", path.display());
        }
    }

    /// The checkout `/data/repo`, named `/named/repo` through a link above it: a link whose text
    /// is written whole within it, in the spelling that named it or by its canonical path, is
    /// followed from the canonical checkout, and a text in a third spelling leaves. A spelling
    /// that holds a `..` is not known, since a name before the `..` may be a link.
    #[test]
    fn a_checkout_is_known_by_the_spelling_that_named_it_and_by_its_canonical_path() {
        let at = |path: &str| FilePath(path.to_owned()).under(Path::new("/"));
        let memory = Memory::new();
        for path in [
            "data/repo/.hive/router.toml",
            "data/repo/shared/swarms/x.yaml",
            "data/repo/docs/y.md",
            "data/repo/deep/docs/d.md",
            "named/repo-b/w.md",
            "data/other/o.md",
        ] {
            memory.write(&at(path), b"");
        }
        let links = [
            // Within: in the spelling that named the checkout, and by its canonical path.
            ("swarms", "/named/repo/shared/swarms"),
            ("docs", "/data/repo/docs"),
            // Out: in a third spelling, beside the checkout in a folder whose name begins alike,
            // and up out of it in the spelling that named it.
            ("third", "/third/repo/docs"),
            ("beside", "/named/repo-b"),
            ("up", "/named/repo/../other"),
            // Within, in the spelling that named the checkout, to `deep/docs`. Its text begins
            // with the names before the `..` of `/named/repo/deep/..`, which the second walk
            // names the checkout by.
            ("dots", "/named/repo/deep/docs"),
        ];
        let hive = at("data/repo/.hive");
        let files = Linked {
            memory,
            links: links
                .into_iter()
                .map(|(name, text)| (hive.join(name), PathBuf::from(text)))
                .collect(),
            canonical: BTreeMap::from([
                (at("named/repo"), at("data/repo")),
                (at("named/repo/deep").join(".."), at("data/repo")),
            ]),
            asked: Mutex::new(Vec::new()),
        };
        let checkout = Checkout::named(&files, &at("named/repo"));
        let walk = walk(&files, &at("named/repo/.hive"), &|_| true, Some(&checkout));
        let place = |path: &str| Some(at(path));
        let found_at = |walk: &Walk| {
            walk.files
                .iter()
                .map(|found| (found.path.as_str().to_owned(), found.place.clone()))
                .collect::<Vec<_>>()
        };
        let leaves = |names: &[&str]| {
            names
                .iter()
                .map(|name| Stop::Leaves(Some(FilePath((*name).to_owned()))))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            found_at(&walk),
            [
                ("docs/y.md".to_owned(), place("data/repo/docs/y.md")),
                ("dots/d.md".to_owned(), place("data/repo/deep/docs/d.md")),
                (
                    "router.toml".to_owned(),
                    place("data/repo/.hive/router.toml")
                ),
                (
                    "swarms/x.yaml".to_owned(),
                    place("data/repo/shared/swarms/x.yaml")
                ),
            ]
        );
        assert_eq!(walk.stops, leaves(&["beside", "third", "up"]));
        // The spelling is asked for its canonical path, and nothing outside the checkout is asked.
        for path in files.every_asked() {
            assert!(
                path.starts_with(at("data/repo")) || path == at("named/repo"),
                "{}",
                path.display()
            );
        }

        // Named with a `..`, the checkout is known by its canonical path alone: a text that begins
        // with the names before the `..` is in a third spelling, and leaves.
        let dotted = at("named/repo/deep").join("..");
        let checkout = Checkout::named(&files, &dotted);
        let walk = super::walk(&files, &dotted.join(FOLDER), &|_| true, Some(&checkout));
        assert_eq!(
            found_at(&walk),
            [
                ("docs/y.md".to_owned(), place("data/repo/docs/y.md")),
                (
                    "router.toml".to_owned(),
                    place("data/repo/.hive/router.toml")
                ),
            ]
        );
        assert_eq!(
            walk.stops,
            leaves(&["beside", "dots", "swarms", "third", "up"])
        );
        assert_eq!(checkout, Checkout::at(&at("data/repo")));
    }

    #[test]
    fn the_walk_stops_at_the_most_files() {
        let memory = Memory::new();
        let roles = Path::new("home").join("roles");
        for index in 0..=MOST_FILES {
            memory.write(&roles.join(format!("r{index:05}.md")), b"");
        }
        let walk = walk(&memory, Path::new("home"), &|_| true, None);
        assert_eq!(walk.files.len(), MOST_FILES);
        assert_eq!(walk.stops, [Stop::TooMany]);
    }

    #[test]
    fn a_link_to_a_folder_is_followed_once() {
        let Ok(home) = hive_testkit::runner::home::Home::new("registry-link") else {
            panic!("a temporary folder is made");
        };
        let root = home.folder().join("root");
        let roles = root.join("roles");
        let outside = home.folder().join("outside");
        for folder in [&roles, &outside] {
            std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        }
        std::fs::write(outside.join("shared.md"), "x").unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(roles.join("own.md"), "x").unwrap_or_else(|error| panic!("{error}"));

        // Two links to one folder outside the root, and a link from inside the root back to it.
        let made = [
            link_folder(&outside, &root.join("one")),
            link_folder(&outside, &root.join("two")),
            link_folder(&root, &roles.join("up")),
        ];
        if made.iter().any(Result::is_err) {
            // Windows makes a link only in developer mode or for an administrator. The walk is
            // held by the test of the chain there, which follows links of its own.
            eprintln!("this system makes no link to a folder here: the test holds nothing");
            return;
        }

        let walk = walk(&Disk, &root, &|_| true, None);
        let paths: Vec<&str> = walk.files.iter().map(|found| found.path.as_str()).collect();
        assert_eq!(paths, ["one/shared.md", "roles/own.md"]);
        assert!(walk.stops.is_empty());
    }

    /// Makes a link to a folder.
    fn link_folder(target: &Path, link: &Path) -> io::Result<()> {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link)
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_dir(target, link)
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (target, link);
            Err(io::Error::from(io::ErrorKind::Unsupported))
        }
    }

    #[test]
    fn disk_reads_here_no_link_at_the_last_name() {
        let Ok(home) = hive_testkit::runner::home::Home::new("registry-read-here") else {
            panic!("a temporary folder is made");
        };
        let file = home.folder().join("router.toml");
        std::fs::write(&file, "a = 1\n").unwrap_or_else(|error| panic!("{error}"));
        let link = home.folder().join("linked.toml");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&file, &link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&file, &link);
        #[cfg(not(any(unix, windows)))]
        let made: io::Result<()> = Err(io::Error::from(io::ErrorKind::Unsupported));
        assert_eq!(Disk.read_here(&file).ok(), Some(b"a = 1\n".to_vec()));
        if made.is_err() {
            // Windows makes a link to a file only in developer mode or for an administrator.
            eprintln!("this system makes no link to a file here: the test holds the file alone");
            return;
        }
        // Without a bound the link is followed; read here, it is refused.
        assert_eq!(Disk.read(&link).ok(), Some(b"a = 1\n".to_vec()));
        assert!(Disk.read_here(&link).is_err());
    }

    /// The open of a read here follows no link at its last name, on its own: a link that takes
    /// the place of the file after the name was asked what it is fails the open, and the file
    /// outside that it names is not read.
    #[cfg(unix)]
    #[test]
    fn the_open_of_a_read_here_fails_at_a_link_put_in_place_of_the_file() {
        let Ok(home) = hive_testkit::runner::home::Home::new("registry-open-link") else {
            panic!("a temporary folder is made");
        };
        let file = home.folder().join("router.toml");
        std::fs::write(&file, "a = 1\n").unwrap_or_else(|error| panic!("{error}"));
        let outside = home.folder().join("outside.toml");
        std::fs::write(&outside, "b = 2\n").unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            read_here_after(&file, || {}).ok(),
            Some(b"a = 1\n".to_vec())
        );
        let read = read_here_after(&file, || {
            let beside = home.folder().join("router.toml.new");
            std::os::unix::fs::symlink(&outside, &beside).unwrap_or_else(|error| panic!("{error}"));
            std::fs::rename(&beside, &file).unwrap_or_else(|error| panic!("{error}"));
        });
        assert!(read.is_err(), "{read:?}");
        // The link stands: an open that follows no link fails at it, and a read that follows links
        // reads the file outside.
        assert!(open_without_waiting(&file, false).is_err());
        assert_eq!(Disk.read(&file).ok(), Some(b"b = 2\n".to_vec()));
    }

    /// The open of a read here follows no link at its last name on Windows too: it opens the link
    /// itself (`FILE_FLAG_OPEN_REPARSE_POINT`), which is no regular file, so a link to a file
    /// outside that takes the place of the file after the name was asked what it is fails the read,
    /// and the file outside is not read. Windows makes a link to a file only in developer mode or
    /// for an administrator, as on the runner. A junction, which every node makes, cannot hold the
    /// open: it stands as a folder, and an open of a file fails at it whether it follows the
    /// junction or not. So where the node makes no link to a file, the test says so and holds
    /// nothing.
    #[cfg(windows)]
    #[test]
    fn on_windows_the_open_of_a_read_here_fails_at_a_link_put_in_place_of_the_file() {
        let Ok(home) = hive_testkit::runner::home::Home::new("registry-open-link-windows") else {
            panic!("a temporary folder is made");
        };
        let file = home.folder().join("router.toml");
        std::fs::write(&file, "a = 1\n").unwrap_or_else(|error| panic!("{error}"));
        let outside = home.folder().join("outside.toml");
        std::fs::write(&outside, "b = 2\n").unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            read_here_after(&file, || {}).ok(),
            Some(b"a = 1\n".to_vec())
        );
        let beside = home.folder().join("router.toml.new");
        if let Err(error) = std::os::windows::fs::symlink_file(&outside, &beside) {
            eprintln!("this system makes no link to a file here ({error}): the test holds nothing");
            return;
        }
        let read = read_here_after(&file, || {
            std::fs::rename(&beside, &file).unwrap_or_else(|error| panic!("{error}"));
        });
        assert!(read.is_err(), "{read:?}");
        // The link stands, and a read that follows links reads the file outside.
        assert_eq!(Disk.read(&file).ok(), Some(b"b = 2\n".to_vec()));
    }

    /// A file named `CON`, made through the `\\?\` form, is read and listed as the file it is: the
    /// read asks for a file by its name in the canonical folder. The test guards that on a build of
    /// Windows that reads such a name as the console where a path is written plainly, whatever
    /// folder stands before it. Other builds, and perhaps the runner's, read `<folder>\CON` as the
    /// file by a plain path too, and there the test passes either way.
    #[cfg(windows)]
    #[test]
    fn disk_reads_a_file_named_as_a_device_as_the_file() {
        let Ok(home) = hive_testkit::runner::home::Home::new("registry-device") else {
            panic!("a temporary folder is made");
        };
        let verbatim =
            std::fs::canonicalize(home.folder()).unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(verbatim.join("CON"), "a = 1\n").unwrap_or_else(|error| panic!("{error}"));
        let text = verbatim.to_string_lossy();
        let plain = PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text));
        assert_eq!(
            Disk.read(&plain.join("CON")).ok(),
            Some(b"a = 1\n".to_vec())
        );
        let items = Disk.items(&plain).unwrap_or_else(|error| panic!("{error}"));
        let stamps: Vec<(&str, Option<u64>)> = items
            .iter()
            .map(|item| (item.name.as_str(), item.stamp.map(|stamp| stamp.len)))
            .collect();
        assert_eq!(stamps, [("CON", Some(6))]);
        std::fs::remove_file(verbatim.join("CON")).unwrap_or_else(|error| panic!("{error}"));
    }

    #[test]
    fn disk_reads_a_file_whole_and_gives_its_stamp() {
        let Ok(home) = hive_testkit::runner::home::Home::new("registry-disk") else {
            panic!("a temporary folder is made");
        };
        let folder = home.folder();
        let file = folder.join("router.toml");
        std::fs::write(&file, "a = 1\n").unwrap_or_else(|error| panic!("{error}"));
        std::fs::create_dir_all(folder.join("roles")).unwrap_or_else(|error| panic!("{error}"));

        assert_eq!(Disk.read(&file).ok(), Some(b"a = 1\n".to_vec()));
        let stamp = Disk.stamp(&file).ok().flatten();
        assert_eq!(stamp.map(|stamp| stamp.len), Some(6));
        assert_eq!(
            stamp.map(|stamp| stamp.identity.is_some()),
            Some(cfg!(unix))
        );
        assert_eq!(Disk.stamp(&folder.join("roles")).ok(), Some(None));
        assert_eq!(Disk.stamp(&folder.join("gone.toml")).ok(), Some(None));
        assert_eq!(Disk.items(&folder.join("gone")).ok(), Some(Vec::new()));
        let items = Disk.items(folder).unwrap_or_default();
        let names: Vec<(&str, bool)> = items
            .iter()
            .map(|item| (item.name.as_str(), item.folder))
            .collect();
        assert_eq!(names, [("roles", true), ("router.toml", false)]);

        // An editor that saves by rename replaces the file while nothing holds it open.
        let beside = folder.join("router.toml.new");
        std::fs::write(&beside, "a = 22\n").unwrap_or_else(|error| panic!("{error}"));
        std::fs::rename(&beside, &file).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(Disk.read(&file).ok(), Some(b"a = 22\n".to_vec()));
    }

    #[test]
    fn the_repository_of_a_folder_is_the_nearest_with_a_project_file() {
        let memory = Memory::new();
        let outer = Path::new("work").join("outer");
        let inner = outer.join("inner");
        memory.write(&outer.join(FOLDER).join("project.toml"), b"");
        memory.write(&inner.join(FOLDER).join("project.toml"), b"");
        memory.write(&outer.join("plain").join(FOLDER).join("router.toml"), b"");

        let home = Path::new("me").join(FOLDER);
        let me = Some(Path::new("me"));
        let deep = inner.join("src").join("lib");
        assert_eq!(
            repository_of(&memory, &deep, &home, me),
            Some(inner.clone())
        );
        assert_eq!(repository_of(&memory, &inner, &home, me), Some(inner));
        // A `.hive/` folder without a project file is no repository's.
        assert_eq!(
            repository_of(&memory, &outer.join("plain"), &home, me),
            Some(outer)
        );
        assert_eq!(
            repository_of(&memory, Path::new("elsewhere"), &home, me),
            None
        );
    }

    #[test]
    fn the_repository_of_a_folder_is_found_through_the_links_of_its_checkout_alone() {
        let memory = Memory::new();
        for path in [
            "work/repo/.hive/project.toml",
            "work/inward/config/hive/project.toml",
            "work/listed/.hive/project.toml/notes.md",
            "work/repo/other/notes.md",
            "elsewhere/hive/project.toml",
            "elsewhere/project.toml",
        ] {
            memory.write(&FilePath(path.to_owned()).under(Path::new("")), b"");
        }
        let link = |at: &str, text: &str| {
            (
                FilePath(at.to_owned()).under(Path::new("")),
                PathBuf::from(text),
            )
        };
        let files = Linked {
            memory,
            links: BTreeMap::from([
                // Out: a `.hive/` by a text that climbs and by a text written whole, a project
                // file, and the `.hive/` of a folder below a checkout.
                link("work/climbs/.hive", "../../elsewhere/hive"),
                link("work/whole/.hive", "/elsewhere/hive"),
                link(
                    "work/file/.hive/project.toml",
                    "../../../elsewhere/project.toml",
                ),
                link("work/repo/sub/.hive", "../../../elsewhere/hive"),
                // Out of its folder alone: the `.hive/` of a folder below a checkout that leads to
                // another folder of that checkout.
                link("work/repo/near/.hive", "../other"),
                // Within: a `.hive/` that leads to a folder of its checkout with the project file.
                link("work/inward/.hive", "config/hive"),
                // Round a loop.
                link("work/round/.hive", "again"),
                link("work/round/again", ".hive"),
            ]),
            canonical: BTreeMap::new(),
            asked: Mutex::new(Vec::new()),
        };
        let work = |below: &str| FilePath(format!("work/{below}")).under(Path::new(""));
        let (home, me) = (work("me/.hive"), work("me"));
        // A link that leaves a folder or goes round past the bound makes it a checkout, so that
        // its walk says why, and the project file is asked of no place outside. Such a folder is
        // a checkout of its own also below a checkout, where its `.hive/` leads into that one.
        for (folder, checkout) in [
            ("climbs", "climbs"),
            ("whole", "whole"),
            ("file", "file"),
            ("repo/sub", "repo/sub"),
            ("repo/near", "repo/near"),
            ("repo/near/deep", "repo/near"),
            ("round", "round"),
            ("inward", "inward"),
            ("repo/src", "repo"),
        ] {
            assert_eq!(
                repository_of(&files, &work(folder), &home, Some(&me)),
                Some(work(checkout)),
                "{folder}"
            );
        }
        // A project file that is a folder makes no checkout.
        assert_eq!(
            repository_of(&files, &work("listed"), &home, Some(&me)),
            None
        );
        let asked = files.every_asked();
        assert!(!asked.is_empty());
        for path in asked {
            assert!(path.starts_with("work"), "{}", path.display());
        }
    }

    /// The folder whose `.hive` is the home is no checkout, whether its `.hive` is a link out of it
    /// or a folder with a project file: known by the home as it is named, by the canonical path of
    /// the home, and by the text of a link that names the home whole or climbs to it, as the home
    /// is named or by its canonical path. The search goes on above that folder, and a `.hive` that
    /// leads out to anything else makes a checkout, also where it reaches the home through a link
    /// that its text does not tell. None of these folders is the person's.
    #[test]
    fn the_folder_whose_hive_is_the_home_is_no_checkout() {
        let at = |path: &str| FilePath(path.to_owned()).under(Path::new("/"));
        let memory = Memory::new();
        for path in [
            "elsewhere/a/project.toml",
            "people/plain/.hive/project.toml",
            "people/spelt/.hive/project.toml",
            "people/bent/x/notes.md",
            "data/hive/roles/x.md",
            "data/other/project.toml",
            "above/.hive/project.toml",
        ] {
            memory.write(&at(path), b"");
        }
        let link = |link: &str, text: &str| (at(link), PathBuf::from(text));
        let files = Linked {
            memory,
            links: BTreeMap::from([
                // Through a link `/via` to `/elsewhere`, as the canonical paths say.
                link("people/a/.hive", "/via/a"),
                link("above/me/.hive", "/elsewhere/a"),
                link("people/whole/.hive", "/data/hive"),
                link("people/climbs/.hive", "../../data/hive"),
                link("people/bent/.hive", "x/../../../data/hive"),
                link("people/other/.hive", "/data/other"),
                // Through a link `/hop` to `/homes`, as the canonical paths say.
                link("people/six/.hive", "/hop/six"),
                link("people/seven/.hive", "/homes/seven"),
                link("people/five/.hive", "/hop/five"),
            ]),
            canonical: BTreeMap::from([
                (at("people/a/.hive"), at("elsewhere/a")),
                (at("alias"), at("people/spelt/.hive")),
                (at("people/six/.hive"), at("homes/six")),
                (at("hop/seven"), at("homes/seven")),
                (at("hop/five"), at("homes/five")),
            ]),
            asked: Mutex::new(Vec::new()),
        };
        let nobody = at("nobody");
        for (folder, home, checkout) in [
            // The home as it is named: a link out of its folder through another link, which its
            // text does not tell, and a folder with a project file.
            ("people/a", "people/a/.hive", None),
            ("people/plain", "people/plain/.hive", None),
            // The home by its canonical path, named through a link.
            ("people/spelt", "alias", None),
            // A link whose text names the home, written whole or climbing to it. Where the home is
            // named through a link, a text names it by its canonical folder or as it is named.
            ("people/whole", "data/hive", None),
            ("people/climbs", "data/hive", None),
            ("people/seven", "hop/seven", None),
            ("people/five", "hop/five", None),
            // The search goes on above the folder of the home.
            ("above/me", "above/me/.hive", Some("above")),
            // A text with a `..` after a name tells nothing, since that name may be a link.
            ("people/bent", "data/hive", Some("people/bent")),
            // A `.hive` that leads out to anything but the home makes a checkout, and so does one
            // that leads to the home through a link that its text does not tell.
            ("people/other", "data/hive", Some("people/other")),
            ("people/a", "data/hive", Some("people/a")),
            ("people/six", "homes/six", Some("people/six")),
        ] {
            assert_eq!(
                repository_of(&files, &at(folder).join("work"), &at(home), Some(&nobody)),
                checkout.map(at),
                "{folder}, with the home {home}"
            );
        }
        // Nothing is asked of where a link of a folder searched leads.
        for path in files.every_asked() {
            assert!(
                ["elsewhere", "via", "data/other", "hop/six"]
                    .iter()
                    .all(|outside| !path.starts_with(at(outside))),
                "{}",
                path.display()
            );
        }
    }

    /// The person's folder is never a checkout: its `.hive` is the name of the default home,
    /// whatever home the caller names, so the search passes over it and asks nothing of that
    /// `.hive`. So it is where its `.hive` is a link out to a folder that is not the home, a link
    /// out to a folder with a project file, a folder with a project file of its own, or a link that
    /// reaches the home through another link, and where the person's folder is given through a
    /// link. The search goes on above it, and a folder that is not the person's is a checkout as
    /// before.
    #[test]
    fn the_persons_folder_is_never_a_checkout() {
        let at = |path: &str| FilePath(path.to_owned()).under(Path::new("/"));
        let memory = Memory::new();
        for path in [
            "kept/.hive/project.toml",
            "elsewhere/hive/project.toml",
            "old/me/roles/x.md",
            "homes/one/roles/x.md",
            "above/.hive/project.toml",
        ] {
            memory.write(&at(path), b"");
        }
        let link = |link: &str, text: &str| (at(link), PathBuf::from(text));
        let files = Linked {
            memory,
            links: BTreeMap::from([
                link("me/.hive", "/old/me"),
                link("out/.hive", "/elsewhere/hive"),
                link("above/me/.hive", "/old/me"),
                // Through a link `/hop` to `/homes`, as the canonical paths say.
                link("six/.hive", "/hop/one"),
            ]),
            canonical: BTreeMap::from([
                (at("alias"), at("me")),
                (at("six/.hive"), at("homes/one")),
            ]),
            asked: Mutex::new(Vec::new()),
        };
        let home = at("homes/one");
        for (folder, person, checkout) in [
            // First the `.hive` that reaches the home, where only the question of that `.hive` can
            // tell a search that asks it from one that does not.
            ("six", Some("six"), None),
            ("me", Some("me"), None),
            ("me", Some("alias"), None),
            ("out", Some("out"), None),
            ("kept", Some("kept"), None),
            // The search goes on above the person's folder.
            ("above/me", Some("above/me"), Some("above")),
            // A folder that is not the person's.
            ("me", Some("kept"), Some("me")),
            ("kept", Some("me"), Some("kept")),
            ("kept", None, Some("kept")),
        ] {
            let before = files.every_asked().len();
            assert_eq!(
                repository_of(
                    &files,
                    &at(folder).join("work"),
                    &home,
                    person.map(at).as_deref()
                ),
                checkout.map(at),
                "{folder}, with the person's folder {person:?}"
            );
            // Nothing is asked of the `.hive` of the person's folder, nor of where a link leads.
            let hive = person.map(|person| {
                let person = at(person);
                files
                    .canonical
                    .get(&person)
                    .cloned()
                    .unwrap_or(person)
                    .join(FOLDER)
            });
            for path in files.every_asked().split_off(before) {
                assert!(
                    hive.as_ref().is_none_or(|hive| !path.starts_with(hive))
                        && ["old", "elsewhere", "hop"]
                            .iter()
                            .all(|outside| !path.starts_with(at(outside))),
                    "{folder}, with the person's folder {person:?}: {}",
                    path.display()
                );
            }
        }
    }
}
