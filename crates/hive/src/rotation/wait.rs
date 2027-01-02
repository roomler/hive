//! The sessions that were asked for their handoff, each kept in a file until its wait is over, so that a
//! daemon that starts again goes on with them.
//!
//! A file holds the plan of the rotation and the id of the question ([`Waiting`]). It is written before the
//! question is recorded. A daemon that stopped between the two finds a wait whose question the log does not
//! hold, and lets it go once its time is over. A session has one wait at most.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{fs, io};

use hive_core::id::{ExternalId, SessionId};
use hive_core::time::Timestamp;
use hive_orch::rotation::await_handoff::For;
use serde::{Deserialize, Serialize};

use super::plan::Plan;
use crate::daemon::home::{make_own_folder, write_own_file};

/// The folder of the waits, within the home.
pub const FOLDER: &str = "rotations";

/// The end of the name under which a file is written before it is moved onto its place ([`write_own_file`]).
const CUT: &str = ".json.new";

/// A session that was asked for its handoff.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waiting {
    /// The rotation as it was decided.
    pub plan: Plan,
    /// What the handoff is for.
    pub wanted: For,
    /// The harness's id of the question.
    pub question: ExternalId,
    /// When the agent was asked.
    pub asked: Timestamp,
}

/// A wait, and whether the daemon before this one asked.
#[derive(Debug)]
struct Held {
    wait: Waiting,
    is_of_before: bool,
}

/// The waits of one home.
#[derive(Debug)]
pub struct Waits {
    folder: PathBuf,
    held: Mutex<BTreeMap<SessionId, Held>>,
}

/// The name of the file of the wait of `session`.
fn name_of(session: SessionId) -> String {
    format!("{session}.json")
}

/// The wait that the file `path` holds, or why it does not read.
fn read(path: &Path) -> Result<Waiting, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    // The words of the error can quote the file, which holds what the person said.
    serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "it does not read as JSON of a wait at line {}",
            error.line()
        )
    })
}

impl Waits {
    /// The waits that `folder` keeps, which it makes as the home makes its own folders. What does not read is said and left
    /// where it is. What a daemon that was killed left of a write is removed, since it holds the words of the person and
    /// nobody was asked by it.
    ///
    /// # Errors
    ///
    /// The error of a folder that cannot be made or listed.
    pub fn kept_in(folder: PathBuf, says: &dyn Fn(String)) -> io::Result<Self> {
        make_own_folder(&folder)?;
        let mut held = BTreeMap::new();
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let path = entry.path();
            if (entry.file_name().to_str()).is_some_and(|name| name.ends_with(CUT)) {
                let _ = fs::remove_file(&path);
                continue;
            }
            if path.extension().is_none_or(|ending| ending != "json") {
                continue;
            }
            match read(&path) {
                Ok(wait) => {
                    let is_of_before = true;
                    held.insert(wait.plan.session, Held { wait, is_of_before });
                }
                Err(why) => says(format!(
                    "hive daemon: a rotation that waited for a handoff is not taken up again, since its file in {FOLDER} does not read: {why}"
                )),
            }
        }
        Ok(Self {
            folder,
            held: Mutex::new(held),
        })
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<SessionId, Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The wait of `session`.
    pub fn of(&self, session: SessionId) -> Option<Waiting> {
        self.lock().get(&session).map(|held| held.wait.clone())
    }

    /// Whether the daemon before this one asked the session for its handoff. Which prompts it gave only that one knew, so
    /// this one does not hear that the question was taken up.
    pub fn is_of_before(&self, session: SessionId) -> bool {
        (self.lock().get(&session)).is_some_and(|held| held.is_of_before)
    }

    /// Every wait.
    pub fn all(&self) -> Vec<Waiting> {
        let held = self.lock();
        held.values().map(|held| held.wait.clone()).collect()
    }

    /// Keeps `wait`, and says whether it is the first of its session: a second one is not kept.
    ///
    /// # Errors
    ///
    /// The error of the disk, and then it is not kept.
    pub fn keep(&self, wait: Waiting) -> io::Result<bool> {
        let session = wait.plan.session;
        let mut held = self.lock();
        if held.contains_key(&session) {
            return Ok(false);
        }
        let bytes = serde_json::to_vec(&wait).map_err(io::Error::other)?;
        write_own_file(&self.folder, &name_of(session), &bytes)?;
        let is_of_before = false;
        held.insert(session, Held { wait, is_of_before });
        Ok(true)
    }

    /// Lets the wait of `session` go.
    pub fn forget(&self, session: SessionId) {
        let mut held = self.lock();
        held.remove(&session);
        // One that stays on the disk is let go again at the next start, since its handoff is kept or its
        // time is over.
        let _ = fs::remove_file(self.folder.join(name_of(session)));
    }
}

#[cfg(test)]
mod tests;
