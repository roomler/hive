//! The marks by which the person starts a job by hand: one empty file for each job, by its name, in
//! the folder [`FOLDER`] of the home. `hive jobs run` leaves it, and the scheduler takes it away
//! ([`Scheduler`](super::Scheduler)).
//!
//! A mark says which job, and nothing else, so two of them for one job are one. Whoever can write the
//! home can leave one, a session among them. It starts nothing but a job that the person switched on.
//!
//! Only a file in a folder of the home itself is one. Where the folder or the mark is a link, or
//! something else stands under one of the two names, nothing is started, made or taken away.
//!
//! The list of what Hive makes in a home names the folder too (`crate::setup::made`), so that undo
//! takes a mark that no daemon took.

use std::fs::{Metadata, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use hive_orch::timers::record::JobName;

/// The folder of the marks in the home. It stands while there is a mark.
pub const FOLDER: &str = "jobs-started";

/// The folder of the marks, `None` where none stands or something else does.
fn folder(home: &Path) -> io::Result<Option<PathBuf>> {
    let folder = home.join(FOLDER);
    let found = found(&folder)?;
    Ok(found.is_some_and(|found| found.is_dir()).then_some(folder))
}

/// What stands at a path, a link as itself, and `None` where nothing does.
fn found(at: &Path) -> io::Result<Option<Metadata>> {
    match std::fs::symlink_metadata(at) {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Leaves the mark of a job, or keeps the one that stands.
pub fn leave(home: &Path, job: &JobName) -> io::Result<()> {
    // The scheduler may take the mark or the folder away between two steps, once.
    for _ in 0..2 {
        match std::fs::create_dir(home.join(FOLDER)) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => {}
        }
        let Some(folder) = folder(home)? else {
            continue;
        };
        let mut options = OpenOptions::new();
        // It follows no link, as it makes a file or none.
        match options
            .write(true)
            .create_new(true)
            .open(folder.join(job.as_str()))
        {
            Ok(_) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if stands(home, job)? {
                    return Ok(());
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other(format!(
        "{FOLDER}/{job} is no file in a folder of the home"
    )))
}

/// Whether the mark of a job stands: a file, and nothing else under its name. An error where nobody
/// can say.
pub fn stands(home: &Path, job: &JobName) -> io::Result<bool> {
    let Some(folder) = folder(home)? else {
        return Ok(false);
    };
    let mark = found(&folder.join(job.as_str()))?;
    Ok(mark.is_some_and(|mark| mark.is_file()))
}

/// Takes the mark of a job away, which stands, and the folder with the last one.
pub(super) fn remove(home: &Path, job: &JobName) -> io::Result<()> {
    let folder = home.join(FOLDER);
    std::fs::remove_file(folder.join(job.as_str()))?;
    // It stays while it holds another mark.
    let _ = std::fs::remove_dir(folder);
    Ok(())
}
