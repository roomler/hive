//! The list of every file and folder under a folder, and what differs between two lists: how a
//! test of the selftest, and the check of a release of block B22, hold that a run left a folder as
//! it found it.
//!
//! A file is listed with its length and the time that the system last wrote it, which it keeps
//! where nobody writes the file, so that a list of the user's whole folder reads no file. A link
//! is listed with what it names and never followed, so a list stays under its folder. An entry
//! that cannot be read is listed as such, with the kind of its error, and a folder that cannot be
//! listed is one entry of that kind: a list of the user's folder meets both, and the two lists of
//! one check hold them alike. The folders of `skip` are left out with all that is under them.
//!
//! The signatures are those that B22's check of a release took for its own copy of this module
//! (its decision D9), so that the copy gives way to this one with no change at its callers.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What a list holds of one path.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Entry {
    /// A folder.
    Folder,
    /// A file, with its length and the time that it was last written, where the system says it.
    File {
        /// Its length in bytes.
        len: u64,
        /// When the system last wrote it, where the system says it.
        written: Option<SystemTime>,
    },
    /// A link, with what it names.
    Link(PathBuf),
    /// An entry that cannot be read or listed, with the kind of its error.
    Unreadable(io::ErrorKind),
}

/// Every path under a folder, by its path below the folder.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Listing(pub BTreeMap<PathBuf, Entry>);

/// Lists every file and folder under `root`, but for the folders of `skip` and what is under them.
/// It fails where `root` itself cannot be listed.
///
/// # Errors
///
/// The error of reading `root` itself.
pub fn list(root: &Path, skip: &[PathBuf]) -> io::Result<Listing> {
    let mut listing = Listing::default();
    let mut open = vec![fs::read_dir(root)?];
    while let Some(entries) = open.pop() {
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    // An entry of a folder that does not read has no name: the folder holds it.
                    listing
                        .0
                        .insert(PathBuf::from("?"), Entry::Unreadable(error.kind()));
                    continue;
                }
            };
            let path = entry.path();
            if skip.contains(&path) {
                continue;
            }
            let below = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            let found = match fs::symlink_metadata(&path) {
                Err(error) => Entry::Unreadable(error.kind()),
                Ok(meta) if meta.file_type().is_symlink() => {
                    Entry::Link(fs::read_link(&path).unwrap_or_default())
                }
                Ok(meta) if meta.is_dir() => match fs::read_dir(&path) {
                    Ok(inner) => {
                        open.push(inner);
                        Entry::Folder
                    }
                    Err(error) => Entry::Unreadable(error.kind()),
                },
                Ok(meta) => Entry::File {
                    len: meta.len(),
                    written: meta.modified().ok(),
                },
            };
            listing.0.insert(below, found);
        }
    }
    Ok(listing)
}

/// What differs between `before` and `after`, a line for each path that one of them holds and
/// the other does not, or holds otherwise. Empty where the two are equal.
#[must_use]
pub fn differ(before: &Listing, after: &Listing) -> Vec<String> {
    let mut lines = Vec::new();
    for (path, was) in &before.0 {
        match after.0.get(path) {
            None => lines.push(format!("gone: {} ({was:?})", path.display())),
            Some(is) if is != was => {
                lines.push(format!("changed: {} ({was:?}, now {is:?})", path.display()));
            }
            Some(_) => {}
        }
    }
    for (path, is) in &after.0 {
        if !before.0.contains_key(path) {
            lines.push(format!("new: {} ({is:?})", path.display()));
        }
    }
    lines
}
