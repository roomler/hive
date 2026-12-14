//! The file system of the node that the daemon runs on, read with the standard library alone.
//!
//! - Windows: `canonicalize` is the final path of a handle to the folder, which follows symbolic
//!   links, junctions, drives of `subst`, mapped drives and short names, and gives each name in
//!   its true case. The prefix `\\?\` is taken away, and `\\?\UNC\` read as `\\`. No file id is
//!   read, which would need code that is not safe.
//! - macOS: `canonicalize` is `realpath`, which follows links and gives `/private` before `/var`,
//!   `/tmp` and `/etc`. A key of macOS has no case, so the case of the names that it gives
//!   changes no key, and the tests hold keys and not texts.
//! - Linux: `canonicalize`, and the source of the folder by `/proc/self/mountinfo`.
//!
//! A relative folder is not resolved: it is relative to the folder of the program that reported
//! it, which the daemon does not know, and not to the daemon's own.

use std::path::{Path, PathBuf};

use hive_core::place::{Folder, Spelling, System};

use super::{Resolution, Resolve};

/// The file system of this node.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Disk;

impl Resolve for Disk {
    fn system(&self) -> System {
        System::here()
    }

    /// Spells the folder by the rules of this system first, so that `/c/src` of Git Bash is read as
    /// `C:\src`, then asks the file system for the spelled text ([`canonical`]) and spells what it
    /// gives. A folder of a drive seen through WSL is that folder of the drive where both show the
    /// same files (`same_files`, on Windows), as it is spelled and again as it resolves: the
    /// server of WSL may read a folder whose final path it does not give. A resolved folder that
    /// is not Unicode text is recorded as not resolved, and so is a folder that the spelling
    /// leaves relative.
    fn resolve(&self, folder: &Folder) -> Resolution {
        let system = System::here();
        let spelled = Spelling::of(system, folder);
        if !Path::new(spelled.text()).is_absolute() {
            return Resolution::default();
        }
        let Some(resolved) = resolved(system, &spelled) else {
            return Resolution::default();
        };
        let (checkout, repository) = checkout_of(Path::new(resolved.as_str()))
            .and_then(|(top, common)| {
                Some((
                    spelled_folder(system, &top)?,
                    spelled_folder(system, &common)?,
                ))
            })
            .unzip();
        Resolution {
            source: source(&resolved),
            resolved: Some(resolved),
            checkout,
            repository,
        }
    }
}

/// The folder as the file system resolves it, spelled by the rules of this system: `None` where it
/// does not resolve, as where it is gone or is no folder. On Windows it is given without the
/// prefix `\\?\`, and `\\?\UNC\server\share` as `\\server\share`.
pub fn canonical(folder: &Path) -> Option<PathBuf> {
    let resolved = std::fs::canonicalize(folder).ok()?;
    if !std::fs::metadata(&resolved).ok()?.is_dir() {
        return None;
    }
    Some(without_verbatim(resolved))
}

/// The top of the checkout that holds a resolved folder, and the common folder of its repository:
/// the nearest folder at or above it that holds `.git`. A `.git` folder is the common folder. A
/// `.git` file names the folder of its worktree (`gitdir: <folder>`, relative to the file's
/// folder where it is not absolute), and the common folder is what that folder's `commondir`
/// names, relative to it, or that folder itself where it holds no `commondir`, as for a module of
/// git. `None` where no folder above holds `.git`, or what it names does not read. The common
/// folder is given resolved ([`canonical`]), and the top as the folder above the one given.
pub fn checkout_of(resolved: &Path) -> Option<(PathBuf, PathBuf)> {
    let top = resolved
        .ancestors()
        .find(|folder| folder.join(".git").symlink_metadata().is_ok())?;
    let dot_git = top.join(".git");
    let common = if std::fs::metadata(&dot_git).ok()?.is_dir() {
        dot_git
    } else {
        // Git reads the first line of the file, and of `commondir`, without the white space at its
        // end.
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let named = text.lines().next()?.strip_prefix("gitdir: ")?.trim_end();
        let worktree = top.join(named);
        match std::fs::read_to_string(worktree.join("commondir")) {
            Ok(text) => worktree.join(text.lines().next()?.trim_end()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => worktree,
            Err(_) => return None,
        }
    };
    Some((top.to_path_buf(), canonical(&common)?))
}

/// Whether a folder of a drive and the same folder seen through WSL show the same files: each
/// reads, holds the same names, and each name was last written in the same second, read through
/// both.
pub fn same_files(drive: &Path, through_wsl: &Path) -> bool {
    match (written(drive), written(through_wsl)) {
        (Some(one), Some(other)) => one == other,
        _ => false,
    }
}

/// Each name that a folder holds, with the second at which it was last written: `None` where the
/// folder or any of them does not read.
fn written(folder: &Path) -> Option<std::collections::BTreeMap<std::ffi::OsString, i128>> {
    let mut names = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(folder).ok()? {
        let entry = entry.ok()?;
        let at = second(entry.metadata().ok()?.modified().ok()?);
        names.insert(entry.file_name(), at);
    }
    Some(names)
}

/// The whole seconds from the epoch of Unix to a time, down to the second before it.
fn second(time: std::time::SystemTime) -> i128 {
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => i128::from(after.as_secs()),
        Err(before) => {
            let before = before.duration();
            -i128::from(before.as_secs()) - i128::from(before.subsec_nanos() > 0)
        }
    }
}

/// The source of a resolved folder by the mount table of this node.
#[cfg(target_os = "linux")]
pub fn source_of(resolved: &str) -> Option<String> {
    let table = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    hive_core::place::mounts::Mounts::read(&table).source(resolved)
}

/// The source of a resolved folder where the node is Linux, and none elsewhere.
fn source(resolved: &Folder) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        source_of(resolved.as_str())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = resolved;
        None
    }
}

/// A folder of the file system spelled by the rules of the system: `None` where its text is not
/// Unicode or spells as no folder.
fn spelled_folder(system: System, folder: &Path) -> Option<Folder> {
    let folder = Folder::new(folder.to_str()?).ok()?;
    Spelling::of(system, &folder).folder().ok()
}

/// The folder that an absolute spelling resolves to, spelled: the folder of a drive that it shows
/// through WSL, as it is spelled or as it resolves, and otherwise what [`canonical`] gives.
fn resolved(system: System, spelled: &Spelling) -> Option<Folder> {
    if let Some(drive) = drive_through_wsl(spelled.text()) {
        return Some(drive);
    }
    let resolved = spelled_folder(system, &canonical(Path::new(spelled.text()))?)?;
    Some(drive_through_wsl(resolved.as_str()).unwrap_or(resolved))
}

/// A folder of a drive seen through WSL, spelled `\\wsl.localhost\<distro>\mnt\<letter>\...`, as
/// that folder of the drive, where the drive's folder resolves and [`same_files`] holds for the
/// two. `None` for any other folder, and where the two differ or one does not read.
#[cfg(windows)]
fn drive_through_wsl(spelled: &str) -> Option<Folder> {
    let below = spelled.strip_prefix(r"\\wsl.localhost\")?;
    let mut names = below.split('\\');
    let _distro = names.next().filter(|distro| !distro.is_empty())?;
    if names.next()? != "mnt" {
        return None;
    }
    let &[letter] = names.next()?.as_bytes() else {
        return None;
    };
    if !letter.is_ascii_alphabetic() {
        return None;
    }
    let mut drive = PathBuf::from(format!("{}:\\", char::from(letter.to_ascii_uppercase())));
    drive.extend(names.filter(|name| !name.is_empty()));
    let drive = canonical(&drive)?;
    if !same_files(&drive, Path::new(spelled)) {
        return None;
    }
    spelled_folder(System::Windows, &drive)
}

/// A folder seen through WSL is a folder of Windows alone.
#[cfg(not(windows))]
fn drive_through_wsl(spelled: &str) -> Option<Folder> {
    let _ = spelled;
    None
}

/// A path that `canonicalize` gave, without the prefix `\\?\` of Windows: `\\?\C:\...` as
/// `C:\...` and `\\?\UNC\server\share\...` as `\\server\share\...`. Any other path is given as
/// it is.
#[cfg(windows)]
fn without_verbatim(path: PathBuf) -> PathBuf {
    use std::ffi::OsString;
    use std::path::{Component, Prefix};

    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let mut plain = match prefix.kind() {
        Prefix::VerbatimDisk(letter) => PathBuf::from(format!("{}:\\", char::from(letter))),
        Prefix::VerbatimUNC(server, share) => {
            let mut start = OsString::from(r"\\");
            start.push(server);
            start.push(r"\");
            start.push(share);
            start.push(r"\");
            PathBuf::from(start)
        }
        _ => return path,
    };
    for component in components {
        if !matches!(component, Component::RootDir) {
            plain.push(component.as_os_str());
        }
    }
    plain
}

/// A path that `canonicalize` gave, as it is: only Windows has a prefix to take away.
#[cfg(not(windows))]
fn without_verbatim(path: PathBuf) -> PathBuf {
    path
}
