//! The folder of a vault on its node, and the files in it.
//!
//! A vault keeps what is its own in one folder of the home, `<home>/vault`. No file of it holds a
//! value in the clear: the values are in the store of the system, or in the encrypted files.
//!
//! | File | Holds |
//! |---|---|
//! | `vault.json` | the id of the vault, made once, which the name of every entry in a store of the system carries ([`crate::handles::VaultId`]) |
//! | `handles.json` | the record of every handle ([`crate::handles::Book`]) |
//! | `known.json` | the keyed fingerprints of each value in each of its forms (`matcher`) |
//! | `key.txt` | the identity of the encrypted files, in the format of age, made at their first need where no store of the system answers on the node, and kept where it was made before one did; elsewhere the store of the system keeps the identity in the entry `hive/<vault id>/file-key.<key id>`, which the person reads and backs up as [`crate::backends`] says |
//! | `key.json` | the id of the identity of the encrypted files, recorded once, under the lock, by the writer that recorded first, which every file of a value names ([`crate::backends::file`]); it holds nothing of the key |
//! | `files/<names>.<mark>.bound.age` | one value that the encrypted file keeps, one file for each handle, whose first line names the id of its key and whose text names its entry; `files/<names>.<mark>.age` for one made before the text named it |
//! | `files/matcher.<key id>.key.age` | the key of the fingerprints of the matcher, where the vault keeps it in the encrypted file ([`crate::backends::Backends::matcher_key`]); `known.json` records its id |
//! | `grants/<id>.json` | what a launched session may take from the helper (`deliver`) |
//! | `vault.lock` | the lock that one writer of the record holds at a time ([`Folder::lock`]) |
//!
//! The key of the matcher is kept as a value is, in the store of the system or in the encrypted
//! file, and never in a plain file.
//!
//! Every file is written whole beside its place, under a name that no other writer takes, and
//! moved onto it, readable by its owner alone, through [`Files`]. The binary gives the files of
//! its home, so that a file of the vault gets the rights that the home gives a file that holds a
//! secret on each system. A test gives `PlainFiles`, which only the tests build.
//!
//! The lock is taken with [`std::fs::File::try_lock`] and never waited for: a second writer is
//! refused with [`LockError::Busy`], and no lock is held across a call of a store that may ask the person.
//! Its drop lets it go by name before the file closes ([`VaultLock`]), as a child that another
//! thread starts holds a copy of the file until it runs its program.
//!
//! A file that another user owns, or may read or change, is refused, never read: [`Files::read`] says so
//! with the error [`io::ErrorKind::PermissionDenied`], and the vault does not take its place.

use std::fs::{self, File, TryLockError};
use std::io;
#[cfg(any(test, feature = "testing"))]
use std::io::Write as _;
use std::path::{Path, PathBuf};
#[cfg(any(test, feature = "testing"))]
use std::sync::atomic::{AtomicU64, Ordering};

use hive_core::clock::NoEntropy;

/// The files of the folder of a vault, written for their owner alone.
pub trait Files: Send + Sync {
    /// Makes the folder, and the folders above it, where they are missing, for its user alone.
    fn folder(&self, path: &Path) -> io::Result<()>;

    /// Writes the file whole beside its place, readable by its owner alone, and moves it onto its
    /// place, so that a reader sees the old file or the new one and never a part. An error may come
    /// after the move, as where the folder is not synced: the new file is then on its place.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Writes a file that is not there yet, as [`Files::write`] does, and never in place of one:
    /// where a file is at `path` already, it is kept and the answer is
    /// [`io::ErrorKind::AlreadyExists`].
    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Reads a file whose owner is the user and which no other user may read or change. A file
    /// that is missing is [`io::ErrorKind::NotFound`], and one that another user may read or
    /// change is [`io::ErrorKind::PermissionDenied`], whose bytes are never read.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// Removes a file. A file that is gone already is no error.
    fn remove(&self, path: &Path) -> io::Result<()>;

    /// The files of a folder, by their paths, in no order. A folder that is missing has none.
    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>>;
}

/// The plain files of the standard library: mode `0600` and `0700`, and the owner checked, where
/// the system has file modes, and the rights of the folder elsewhere. For the tests of this crate
/// and, with the feature `testing`, of others; the binary gives the files of its home, which hold,
/// on Windows, the rights of a file as well.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy, Debug, Default)]
pub struct PlainFiles;

/// The path beside `path` that one write takes: `<name>.<process>-<count>.new`, which no other
/// write of this process or of another takes while it lasts. No name of a handle holds a dot, so
/// it is the name of no other file of the vault.
#[cfg(any(test, feature = "testing"))]
fn beside(path: &Path) -> PathBuf {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let mut beside = path.as_os_str().to_owned();
    beside.push(format!(
        ".{}-{}.new",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    PathBuf::from(beside)
}

/// Writes `bytes` to a new file at `path`, readable by its owner alone, and syncs it.
#[cfg(any(test, feature = "testing"))]
fn written(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    let done = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if done.is_err() {
        let _ = fs::remove_file(path);
    }
    done
}

/// Syncs the folder of `path`, so that a file moved into it stays there after a crash. Where the
/// system has no such call for a folder, as Windows, whose file system writes the move in its
/// journal, nothing is done.
#[cfg(any(test, feature = "testing"))]
fn synced(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        File::open(folder)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Why a file of these mode and owner is refused, read by a user of the id `user`: one that
/// another user owns, or that another may read or change.
#[cfg(all(unix, any(test, feature = "testing")))]
fn refused(mode: u32, owner: u32, user: u32) -> Option<&'static str> {
    if owner != user {
        Some("another user owns a file of the vault")
    } else if mode & 0o077 != 0 {
        Some("another user may read or change a file of the vault")
    } else {
        None
    }
}

/// The metadata of a plain file, or `PermissionDenied` for a link or a folder.
#[cfg(any(test, feature = "testing"))]
fn plain(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_file() {
        Ok(metadata)
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "a file of the vault is a plain file and no link",
        ))
    }
}

/// Reads a file as the user of the id `user` reads it: refused where another user owns it, or may
/// read or change it. [`PlainFiles::read`] reads as the user of the process, and a test as
/// another.
#[cfg(all(unix, any(test, feature = "testing")))]
fn read_as(path: &Path, user: u32) -> io::Result<Vec<u8>> {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = plain(path)?;
    if let Some(why) = refused(metadata.mode(), metadata.uid(), user) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, why));
    }
    fs::read(path)
}

/// Why a folder of the vault of these mode and owner is refused, read by a user of the id
/// `user`: one that another user owns, or that the group or others may change, since such a user
/// could remove a file of the folder or put another in its place.
#[cfg(unix)]
pub(crate) fn refused_folder(mode: u32, owner: u32, user: u32) -> Option<&'static str> {
    if owner != user {
        Some("another user owns a folder of the vault")
    } else if mode & 0o022 != 0 {
        Some("another user may change a folder of the vault")
    } else {
        None
    }
}

/// The effective id of the user of this process.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the id of the user of the process, which the standard library does not give"
)]
pub(crate) fn user() -> u32 {
    // SAFETY: `geteuid` takes nothing, touches no memory and never fails.
    unsafe { libc::geteuid() }
}

#[cfg(any(test, feature = "testing"))]
impl Files for PlainFiles {
    fn folder(&self, path: &Path) -> io::Result<()> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let beside = beside(path);
        written(&beside, bytes)?;
        if let Err(error) = fs::rename(&beside, path) {
            let _ = fs::remove_file(&beside);
            return Err(error);
        }
        synced(path)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let beside = beside(path);
        written(&beside, bytes)?;
        // A link is made only where no file is, so a file that another writer put there first is
        // kept.
        let linked = fs::hard_link(&beside, path);
        let removed = fs::remove_file(&beside);
        linked?;
        removed?;
        synced(path)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        #[cfg(unix)]
        {
            read_as(path, user())
        }
        #[cfg(not(unix))]
        {
            plain(path)?;
            fs::read(path)
        }
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        let entries = match fs::read_dir(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                files.push(entry.path());
            }
        }
        Ok(files)
    }
}

/// Random bytes for keys and tokens: the id of a vault, the key of the matcher and the token of a
/// grant.
pub trait Keys: Send + Sync {
    /// Fills `bytes` with random bytes, or fails where the system gives none.
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoEntropy>;
}

/// Keys drawn from a seed, the same on every run and different at each fill: for tests alone,
/// which only the tests build. Its `Debug` shows nothing of its state.
#[cfg(any(test, feature = "testing"))]
pub struct SeededKeys {
    next: AtomicU64,
}

#[cfg(any(test, feature = "testing"))]
impl core::fmt::Debug for SeededKeys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("SeededKeys(..)")
    }
}

#[cfg(any(test, feature = "testing"))]
impl SeededKeys {
    /// The keys of `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            next: AtomicU64::new(seed),
        }
    }
}

#[cfg(any(test, feature = "testing"))]
impl Keys for SeededKeys {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoEntropy> {
        // SplitMix64: each step a new state, each state mixed into eight bytes.
        for chunk in bytes.chunks_mut(8) {
            let state = self
                .next
                .fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed)
                .wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut mixed = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            mixed ^= mixed >> 31;
            for (byte, from) in chunk.iter_mut().zip(mixed.to_le_bytes()) {
                *byte = from;
            }
        }
        Ok(())
    }
}

/// The paths of the folder of a vault.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Folder {
    root: PathBuf,
}

impl Folder {
    /// The folder at `root`, which is `<home>/vault` for the vault of a home.
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    /// The folder itself.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `vault.json`.
    pub fn id_file(&self) -> PathBuf {
        self.root.join("vault.json")
    }

    /// `handles.json`.
    pub fn book(&self) -> PathBuf {
        self.root.join("handles.json")
    }

    /// `known.json`.
    pub fn known(&self) -> PathBuf {
        self.root.join("known.json")
    }

    /// `key.txt`, the identity of the encrypted files.
    pub fn file_key(&self) -> PathBuf {
        self.root.join("key.txt")
    }

    /// `key.json`, the record of the id of the identity of the encrypted files.
    pub fn key_record(&self) -> PathBuf {
        self.root.join("key.json")
    }

    /// `files`, the folder of the encrypted files.
    pub fn files(&self) -> PathBuf {
        self.root.join("files")
    }

    /// `grants`.
    pub fn grants(&self) -> PathBuf {
        self.root.join("grants")
    }

    /// `vault.lock`.
    pub fn lock_file(&self) -> PathBuf {
        self.root.join("vault.lock")
    }

    /// Takes the lock of the writer of the record, or says that another holds it, at once and
    /// without waiting. The folder is there already. The lock is let go at the drop, even while a
    /// copy of its file lives, and when the process ends.
    pub fn lock(&self) -> Result<VaultLock, LockError> {
        let file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.lock_file())
            .map_err(LockError::Failed)?;
        match file.try_lock() {
            Ok(()) => Ok(VaultLock { file }),
            Err(TryLockError::WouldBlock) => Err(LockError::Busy),
            Err(TryLockError::Error(error)) => Err(LockError::Failed(error)),
        }
    }
}

/// The lock of the one writer of the record of a vault, held until it drops. The drop lets the
/// lock go by name before the file closes. Closing the file alone does not end the lock while a
/// copy of its handle lives: the lock belongs to the open file, which a child that another thread
/// of the process starts on Linux or macOS shares until it runs its program, and which a
/// duplicated handle shares on Windows. A writer of the same process that came next would then be
/// refused [`LockError::Busy`] with no other command in the vault. Letting go by name ends the lock
/// at once for every copy.
#[derive(Debug)]
pub struct VaultLock {
    /// The open file whose lock is held.
    file: File,
}

impl Drop for VaultLock {
    fn drop(&mut self) {
        // A failure leaves the lock to the close of the file, which follows.
        let _ = self.file.unlock();
    }
}

/// Why the lock of a vault was not taken.
#[derive(Debug)]
pub enum LockError {
    /// Another command changes the vault now. It is said, and never waited for.
    Busy,
    /// The file of the lock did not open, or the system refused the lock.
    Failed(io::Error),
}

impl core::fmt::Display for LockError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Busy => {
                f.write_str("another command changes the vault now: try again when it ends")
            }
            Self::Failed(error) => write!(f, "the lock of the vault was not taken: {error}"),
        }
    }
}

impl std::error::Error for LockError {}

#[cfg(test)]
pub(crate) mod scratch;

#[cfg(test)]
mod tests;
