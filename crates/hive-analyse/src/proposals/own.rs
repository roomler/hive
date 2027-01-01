//! An accepted proposal for a file that lies in no repository, as the person's own instruction file
//! mostly does: the file is written whole, with exactly the diff that was shown.
//!
//! No commit is made, so the decision names none, and the way back is the diff in the log, turned
//! round ([`Diff::reversed`]). What git knows of a version is here the hash of the whole file: a
//! diff shows only the lines around its changes, and a change elsewhere in the file since it was
//! shown is a reason to refuse as well.
//!
//! The change passes the same rails as one of a repository, over the file as it stands, when it is
//! offered and again when it is accepted. Only a person's yes calls [`accept`]: nothing in Hive does so
//! by itself.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use hive_store::contract::Sanitizer;
use sha2::{Digest as _, Sha256};

use super::accept::{Offered, Refusal, replace};
use super::diff::{Diff, Hashes, is_plain};
use super::kept::{Now, Unsaid};
use super::rails::passed_through;

/// Completes the diff of a draft with the hashes of the file before and after it. `folder` is the
/// folder of the file's owner, below which the path of the diff lies. Writes nothing.
pub fn offer(folder: &Path, diff: &Diff, sanitizer: &dyn Sanitizer) -> Result<Offered, Refusal> {
    let (_, text) = held(folder, &diff.path)?;
    let after = passed_through(&text, diff, sanitizer).map_err(Refusal::Rail)?;
    Ok(Offered::of(Diff {
        hashes: Some(Hashes {
            was: hash(&text),
            is: hash(&after),
        }),
        objects: None,
        ..diff.clone()
    }))
}

/// Writes the file of a diff that was offered, which a person accepted. Where the file is already the one that
/// the diff makes, as where the process was killed behind the write, there is nothing left to write.
pub fn accept(folder: &Path, offered: &Offered, sanitizer: &dyn Sanitizer) -> Result<(), Refusal> {
    match changed(folder, offered, sanitizer)? {
        Some((file, was, is)) => replace(&file, was.as_bytes(), is.as_bytes()),
        None => Ok(()),
    }
}

/// Whether [`accept`] would write the file as it stands, by what would refuse it.
pub fn look(folder: &Path, offered: &Offered, sanitizer: &dyn Sanitizer) -> Result<(), Refusal> {
    changed(folder, offered, sanitizer).map(drop)
}

/// Whether the file is already the one that a diff makes, as where an acceptance was stopped behind its write, or
/// where somebody made the same change.
///
/// # Errors
///
/// Where the file did not read.
pub fn is_written(folder: &Path, offered: &Offered) -> Result<bool, Refusal> {
    let diff = offered.diff();
    let hashes = diff.hashes.as_ref().ok_or(Refusal::NoRepository)?;
    match held(folder, &diff.path) {
        Ok((_, text)) => Ok(hashes.is != hashes.was && hash(&text) == hashes.is),
        Err(Refusal::NotRead(kind)) if kind != ErrorKind::NotFound => Err(Refusal::NotRead(kind)),
        Err(_) => Ok(false),
    }
}

/// The file with its text before and after a diff that was offered, and `None` where the diff was written.
fn changed(
    folder: &Path,
    offered: &Offered,
    sanitizer: &dyn Sanitizer,
) -> Result<Option<(PathBuf, String, String)>, Refusal> {
    let diff = offered.diff();
    let hashes = diff.hashes.as_ref().ok_or(Refusal::NoRepository)?;
    let (file, text) = held(folder, &diff.path)?;
    if hash(&text) == hashes.is {
        return Ok(None);
    }
    if hash(&text) != hashes.was {
        return Err(Refusal::ChangedSince);
    }
    let after = passed_through(&text, diff, sanitizer).map_err(Refusal::Rail)?;
    if hash(&after) != hashes.is {
        return Err(Refusal::NotTheDiff);
    }
    Ok(Some((file, text, after)))
}

/// How a file stands in its folder, by which it is told whether a proposal that waits fits it still. `None`
/// where no plain file of text is there.
///
/// # Errors
///
/// Where the file did not read.
pub fn now(folder: &Path, path: &str) -> Result<Option<Now>, Unsaid> {
    match held(folder, path) {
        Ok((_, text)) => Ok(Some(Now {
            version: hash(&text),
            branch: None,
            mode: None,
        })),
        Err(Refusal::NotRead(kind)) if kind != ErrorKind::NotFound => Err(Unsaid),
        Err(_) => Ok(None),
    }
}

/// The file with its text. A link is not followed: what it points to may be anybody's, and to
/// write beside it would put a file in its place.
pub(super) fn held(folder: &Path, path: &str) -> Result<(PathBuf, String), Refusal> {
    if !is_plain(path) {
        return Err(Refusal::NoPlainFile);
    }
    let mut file = folder.to_owned();
    let mut names = path.split('/').peekable();
    while let Some(name) = names.next() {
        file.push(name);
        let is = file.symlink_metadata();
        let is = is.map_err(|error| Refusal::NotRead(error.kind()))?;
        if !(if names.peek().is_none() {
            is.is_file()
        } else {
            is.is_dir()
        }) {
            return Err(Refusal::NoPlainFile);
        }
    }
    let bytes = fs::read(&file).map_err(|error| Refusal::NotRead(error.kind()))?;
    let text = String::from_utf8(bytes).map_err(|_| Refusal::NoText)?;
    Ok((file, text))
}

/// The hash of a file, as 64 hexadecimal digits.
fn hash(text: &str) -> String {
    let hash = Sha256::digest(text);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}
