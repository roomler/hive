//! The folder that a launch names, for a daemon that does not know it yet ([`Named`]).
//!
//! A launch names its folder by an id that is made of the text of the folder, and no text comes back out of that. The
//! daemon knows the text where a file that it read declares the folder, and where a session was there, by the log. Of any
//! other folder nobody told it. So `hive steer launch` leaves the text in the home ([`keep`]), right before it sends the
//! launch and once the person said yes, and the daemon takes it from there as it reads for that launch.
//!
//! **What it is worth.** It says how a folder is written and nothing else. What the files say there, and whether a launch
//! may go there, is asked as for any other folder.
//!
//! - It counts only where its id is the one that the launch names. The daemon makes that id itself, before anybody
//!   asks the disk for the folder.
//! - It is read as every file of the home that is the user's own (`home.rs`, The readers): no link is followed, and what
//!   another user owns or may write is not read. Neither is what lies behind a link in the place of the folder
//!   [`FOLDER`].
//!
//! **Each launch has its own file,** so that two at once do not take each other's. Its name is an id that is made at that
//! time. The daemon removes the file that it took, each one that is older than [`STAYS_MS`], and all but the newest
//! [`MOST`]. The command removes its own once it has its answer. What was taken is kept in memory for the same time, since two
//! launches at once may name one folder, and the look before one launch may ask twice.
//!
//! **A launch from the terminal UI or the web UI leaves none.** It names a folder that the daemon listed, so the daemon
//! knows it. Where one names another, the refusal says what makes it known (`placing/launch.rs`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::EventId;
use hive_core::id::{NodeId, WorkspaceId};
use hive_core::place::Folder;
use hive_core::time::Timestamp;

use crate::daemon::home::{make_own_folder, read_own, write_own};

/// The folder of the home in which the files lie.
pub const FOLDER: &str = "launch-folders";

/// How long a file counts: longer than a launch waits, from the moment in which it is about to be sent until its files are
/// read ([`LAUNCH_WAITS`](crate::daemon::placing::laid::LAUNCH_WAITS)).
pub const STAYS_MS: u64 = 60_000;

/// The most files that count.
pub const MOST: usize = 64;

/// The most files of launches that one reading looks at. Of those it removes all but the newest [`MOST`], so the next one goes on.
/// What has another name than such a file is none, and is left where it is.
const LISTED: usize = 1_024;

/// The most bytes of a folder: each of its characters has four at most.
const BYTES: usize = Folder::MOST * 4;

/// The file of a launch, which goes with this.
#[derive(Debug)]
#[must_use = "the file goes with this, and the daemon finds it only until then"]
pub struct Kept(PathBuf);

impl Drop for Kept {
    fn drop(&mut self) {
        // The daemon took it, or removes it at the next launch.
        let _ = fs::remove_file(&self.0);
    }
}

/// Leaves `folder` in the home `home` for the launch that is sent next, until what this gives is dropped.
///
/// # Errors
///
/// Why it cannot be written, or that a link lies in the place of the folder [`FOLDER`].
pub fn keep(
    home: &Path,
    folder: &Folder,
    (clock, entropy): (&dyn Clock, &dyn Entropy),
) -> io::Result<Kept> {
    let at = home.join(FOLDER);
    make_own_folder(&at)?;
    if !is_folder(&at) {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!("{} is no folder of its own", at.display()),
        ));
    }
    let name: EventId = draw(clock, entropy)
        .map_err(io::Error::other)?
        .id(EventId::new);
    let file = at.join(name.to_string());
    write_own(&file, folder.as_str().as_bytes())?;
    Ok(Kept(file))
}

/// Whether a folder stands at `path` itself, and no link.
fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|at| at.is_dir() && !at.file_type().is_symlink())
}

/// The folders that launches named (the module doc).
pub struct Named {
    at: PathBuf,
    clock: Arc<dyn Clock>,
    /// Those that were taken, each with the time at which its launch left it.
    taken: Mutex<Vec<(Timestamp, Folder)>>,
}

impl Named {
    /// Those that are left in the home `home`, by the time of `clock`.
    pub fn over(home: &Path, clock: Arc<dyn Clock>) -> Self {
        Self {
            at: home.join(FOLDER),
            clock,
            taken: Mutex::default(),
        }
    }

    /// The folder whose id on the node `here` is `named`, where a launch left it lately. It reads the home.
    pub fn folder(&self, named: WorkspaceId, here: NodeId) -> Option<Folder> {
        let now = self.clock.now();
        let is_it = |folder: &Folder| folder.workspace(here) == named;
        // Held over the reading, so that of two launches into one folder the second finds what the first one took.
        let mut taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        taken.retain(|(left, _)| counts(*left, now));
        for (left, file) in self.left(now) {
            let Some(folder) = read(&file) else { continue };
            if is_it(&folder) {
                let _ = fs::remove_file(&file);
                taken.push((left, folder));
            }
        }
        taken.sort_by_key(|(left, _)| *left);
        let over = taken.len().saturating_sub(MOST);
        taken.drain(..over);
        let mut taken = taken.iter().map(|(_, folder)| folder);
        taken.find(|folder| is_it(folder)).cloned()
    }

    /// The files that count at `now`, each with the time at which it was left. The others are removed.
    fn left(&self, now: Timestamp) -> Vec<(Timestamp, PathBuf)> {
        if !is_folder(&self.at) {
            return Vec::new();
        }
        let Ok(entries) = fs::read_dir(&self.at) else {
            return Vec::new();
        };
        let mut left: Vec<_> = entries
            .filter_map(|entry| {
                let name = entry.ok()?.file_name();
                // One whose writer ended in the middle has the name of its file and an end.
                let made = name.to_str()?.split('.').next()?.parse::<EventId>();
                Some((made.ok()?.made_at()?, self.at.join(name)))
            })
            .take(LISTED)
            .collect();
        left.sort();
        let over = left.len().saturating_sub(MOST);
        let is_over: Vec<_> = left.drain(..over).collect();
        let (mut left, old): (Vec<_>, Vec<_>) =
            (left.into_iter()).partition(|(left, _)| counts(*left, now));
        for (_, file) in is_over.iter().chain(&old) {
            let _ = fs::remove_file(file);
        }
        // One with an end is still being written, and is moved onto its place in a moment.
        left.retain(|(_, file)| file.extension().is_none());
        left
    }
}

/// Whether what was left at `left` counts at `now`. The two clocks are of one machine, and one that was set back in between
/// leaves a file of a time to come.
fn counts(left: Timestamp, now: Timestamp) -> bool {
    now.unix_millis().abs_diff(left.unix_millis()) <= STAYS_MS
}

/// The folder that a file holds, where it is the user's own.
fn read(file: &Path) -> Option<Folder> {
    let text = String::from_utf8(read_own(file, BYTES).ok()?).ok()?;
    Folder::new(text).ok()
}

#[cfg(test)]
mod tests;
