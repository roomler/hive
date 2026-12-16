//! The files that setup reads and writes, behind one trait, so that a test sees each path that it
//! opens, and the one way setup writes a file whole.

use std::io;
use std::path::{Path, PathBuf};

/// The most links that setup follows from a settings file to the file that it names.
const LINKS_MOST: usize = 40;

/// The ending of the file that setup writes beside a file, before it renames it over the file.
pub const BESIDE: &str = ".hive-new";

/// The files that setup reads and writes. Every path that setup opens goes through it.
pub trait Files {
    /// The bytes of a file, or `None` where there is no file.
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>>;
    /// Where the path is a symbolic link, the path that it names, as the link holds it; `None`
    /// where the path is no link or is not there.
    fn link(&self, path: &Path) -> io::Result<Option<PathBuf>>;
    /// Makes a new file with these bytes, and fails where one is there. The file gets the
    /// permissions of `like` where that file is there, and otherwise those of a file that its owner
    /// alone reads.
    fn create(&self, path: &Path, bytes: &[u8], like: Option<&Path>) -> io::Result<()>;
    /// Renames a file over another, which the system does in one step.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Removes a file that is there.
    fn remove(&self, path: &Path) -> io::Result<()>;
    /// Makes a folder of Hive's home and those above it that are missing.
    fn folder(&self, path: &Path) -> io::Result<()>;
    /// Removes a folder of Hive's home that is empty.
    fn remove_folder(&self, path: &Path) -> io::Result<()>;
    /// The folder as the file system of the node resolves it, through every link, junction and
    /// short name, or `None` where it is no folder. It opens the folder itself, and lists nothing.
    fn resolve(&self, folder: &Path) -> Option<PathBuf>;
    /// Whether a file is there: setup asks it of the places where Git for Windows may lie, and of
    /// no path of a profile.
    fn is_file(&self, path: &Path) -> bool;
}

/// The files of the system.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsFiles;

impl Files for OsFiles {
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn link(&self, path: &Path) -> io::Result<Option<PathBuf>> {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => std::fs::read_link(path).map(Some),
            Ok(_) => Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn create(&self, path: &Path, bytes: &[u8], like: Option<&Path>) -> io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
            let mode = like
                .and_then(|like| std::fs::metadata(like).ok())
                .map_or(0o600, |metadata| metadata.permissions().mode() & 0o777);
            options.mode(mode);
        }
        #[cfg(not(unix))]
        let _ = like;
        let mut file = options.open(path)?;
        io::Write::write_all(&mut file, bytes)?;
        file.sync_all()
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn folder(&self, path: &Path) -> io::Result<()> {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(path)
    }

    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir(path)
    }

    fn resolve(&self, folder: &Path) -> Option<PathBuf> {
        hive_store::ingest::places::disk::canonical(folder)
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }
}

/// Why a file was not written.
#[derive(Debug)]
pub enum NotWritten {
    /// The system refused.
    Io(io::Error),
    /// The file changed between the reading of setup and its writing: someone else wrote it.
    Changed,
    /// The links from the file lead round, or further than setup follows.
    Links,
}

impl std::fmt::Display for NotWritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Changed => f.write_str(
                "the file changed while setup ran, and is left as it is now: run the command again",
            ),
            Self::Links => write!(f, "the links from the file lead further than {LINKS_MOST}"),
        }
    }
}

impl From<io::Error> for NotWritten {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The file that a path names through its links: the path itself where it is no link.
pub fn through_links(files: &dyn Files, path: &Path) -> Result<PathBuf, NotWritten> {
    let mut at = path.to_path_buf();
    for _ in 0..LINKS_MOST {
        match files.link(&at)? {
            None => return Ok(at),
            Some(named) => {
                at = if named.is_absolute() {
                    named
                } else {
                    at.parent()
                        .map_or(named.clone(), |folder| folder.join(&named))
                };
            }
        }
    }
    Err(NotWritten::Links)
}

/// The file beside a file, that setup writes before it renames it over the file.
pub fn beside(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(BESIDE);
    path.with_file_name(name)
}

/// Writes a file whole: a file beside it first, which takes the permissions of the file, then
/// renamed over it, so that the harness never reads half a file. Where the path is a link, the file
/// that it names is written and the link stays. With `expect`, the file is read again before the
/// rename, and left where it is no longer what setup read: `None` where there was no file.
pub fn write_whole(
    files: &dyn Files,
    path: &Path,
    bytes: &[u8],
    expect: Option<Option<&[u8]>>,
) -> Result<(), NotWritten> {
    let target = through_links(files, path)?;
    let new = beside(&target);
    match files.create(&new, bytes, Some(&target)) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            // A file that an earlier run left beside, which is setup's own.
            files.remove(&new)?;
            files.create(&new, bytes, Some(&target))?;
        }
        made => made?,
    }
    if let Some(expected) = expect {
        let now = match files.read(&target) {
            Ok(now) => now,
            Err(error) => {
                let _ = files.remove(&new);
                return Err(error.into());
            }
        };
        if now.as_deref() != expected {
            let _ = files.remove(&new);
            return Err(NotWritten::Changed);
        }
    }
    files.rename(&new, &target).map_err(|error| {
        let _ = files.remove(&new);
        NotWritten::Io(error)
    })
}
