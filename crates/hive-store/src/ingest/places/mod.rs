//! What the file system of a node says of a folder that a session reported.
//!
//! The rules of a spelling read the text alone (`hive_core::place`). What only the file system
//! tells is read here, once for each workspace, when the ingest first meets it, and written into
//! the record of the workspace, so that the tree can say which workspaces are one place on every
//! rebuild without asking the file system again:
//!
//! - **the folder as the node resolves it**, every link followed: a symbolic link, a junction, a
//!   drive that `subst` made, a short name of eight and three letters, the true case of each
//!   name, the `/private` of macOS. It is what `std::fs::canonicalize` gives, spelled by the rules
//!   of its system, on Windows without the prefix `\\?\`;
//! - **its source on a Linux node**: the device and the folder of its file system, from the mount
//!   table, so that one folder reached through two bind mounts is one place;
//! - **the top of its checkout and the common folder of its repository**: the nearest folder at or
//!   above it that holds `.git`, and the folder that `.git` leads to. A worktree's `.git` is a file
//!   that names the folder of the worktree inside the repository, `gitdir: <folder>`, and that
//!   folder's `commondir` names the common folder, relative to it. So every worktree of one
//!   repository names one repository, and each worktree is a place of its own.
//!
//! On Windows a folder of a drive seen through WSL, `\\wsl.localhost\<distro>\mnt\<letter>\...`,
//! is the folder of that drive only when both show the same files: the resolver reads the folder
//! through both and compares the names that each holds and the time each was last written. Where
//! they differ, or one does not read, the folder stays the folder of WSL. The server of WSL may
//! refuse its mount of a drive to Windows, as it did on the node measured for this block, and on
//! such a node every folder of a drive seen through WSL stays a folder of WSL.
//!
//! A folder that does not resolve, as one that is gone, is recorded with none of these, and the
//! tree places it by its spelling alone.

pub mod disk;

use hive_core::place::{Folder, System};

pub use self::disk::Disk;
use super::Seen;
use crate::projections::tree::places::Recorded;

/// What the file system of a node said of a folder when the ingest asked.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Resolution {
    /// The folder as the node spells it, every link followed, where it resolved.
    pub resolved: Option<Folder>,
    /// On a Linux node, the source of the resolved folder by the mount table
    /// (`hive_core::place::mounts::Mounts::source`).
    pub source: Option<String>,
    /// The top of the checkout that holds the folder, resolved.
    pub checkout: Option<Folder>,
    /// The common folder of the repository of that checkout, resolved.
    pub repository: Option<Folder>,
}

/// The file system of a node, which resolves a folder.
pub trait Resolve: Send + Sync {
    /// The system of the node, whose rules spell its folders.
    fn system(&self) -> System;

    /// What the file system says of the folder now. It never fails: what does not resolve is left
    /// `None`, and the folder is placed by its spelling.
    fn resolve(&self, folder: &Folder) -> Resolution;
}

/// A file system that resolves nothing: every folder is placed by its spelling alone. The tests of
/// the ingest give it, and the daemon gives [`Disk`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unresolved;

impl Resolve for Unresolved {
    fn system(&self) -> System {
        System::here()
    }

    fn resolve(&self, _folder: &Folder) -> Resolution {
        Resolution::default()
    }
}

/// What the record of the workspace of a session that an input came from says: the folder as the
/// input reported it, with what the file system said of it. `None` where the input said no folder.
pub fn recorded(seen: &Seen, places: &dyn Resolve) -> Option<Recorded> {
    let (folder, workspace) = seen.folder.as_ref()?;
    let resolution = places.resolve(folder);
    Some(Recorded {
        system: places.system(),
        workspace: *workspace,
        folder: folder.clone(),
        resolved: resolution.resolved,
        source: resolution
            .source
            .and_then(|source| Folder::new(source).ok()),
        checkout: resolution.checkout,
        repository: resolution.repository,
    })
}
