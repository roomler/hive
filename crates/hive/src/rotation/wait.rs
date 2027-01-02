//! The sessions that were asked for their handoff, each kept in a file until its wait is over, so that a
//! daemon that starts again goes on with them.
//!
//! A file holds the plan of the rotation and the id of the question ([`Waiting`]). It is written before the
//! question is recorded. A daemon that stopped between the two finds a wait whose question the log does not
//! hold, and lets it go once its time is over. A session has one wait at most.
//!
//! A rotation of the person that is let go stays in a file of its own in the place of its wait ([`Waits::lets_go`]), with
//! the words that they gave for the next session, until they have them back in the inbox. Nothing is decided of it again.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{fs, io};

use hive_core::id::{ExternalId, SessionId};
use hive_core::needs::NeedsYouId;
use hive_core::time::Timestamp;
use hive_orch::rotation::await_handoff::For;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::plan::Plan;
use crate::daemon::home::{make_own_folder, write_own_file};
use crate::daemon::inbox::unrotated::{GivenBack, NotRotated};

/// The folder of the waits, within the home.
pub const FOLDER: &str = "rotations";

/// The end of the name under which a file is written before it is moved onto its place ([`write_own_file`]).
const CUT: &str = ".json.new";

/// The end of the name of the file of a rotation that was let go.
const OVER: &str = ".over.json";

/// The end of the name of that file once the person has the item, where no item may hold their words. It stays.
const HELD: &str = ".held.json";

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
    /// The rotations of the person that were let go and of which they have no item yet, by the names of their files.
    over: Mutex<BTreeMap<String, NotRotated>>,
}

/// The name of the file of the wait of `session`.
fn name_of(session: SessionId) -> String {
    format!("{session}.json")
}

/// The name of the file of the rotation that was let go as `told` says it. The id of the question is as the harness is
/// given it, and no name of a file is made of that.
fn name_of_over(told: &NotRotated) -> String {
    format!(
        "{}{OVER}",
        NeedsYouId::derived(told.session, &told.question)
    )
}

/// The file in which the words of a rotation of `session` stay where no item may hold them, as a path in the home.
/// `question` names the rotation.
pub fn kept_of(session: SessionId, question: &ExternalId) -> String {
    format!("{FOLDER}/{}{HELD}", NeedsYouId::derived(session, question))
}

/// What the file `path` holds, or why it does not read.
fn read<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    // The words of the error can quote the file, which holds what the person said.
    serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "it does not read as JSON of a rotation at line {}",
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
        let mut held: BTreeMap<SessionId, Held> = BTreeMap::new();
        let mut over: BTreeMap<String, NotRotated> = BTreeMap::new();
        let unread = |why: String| {
            says(format!(
                "hive daemon: a rotation that waited for a handoff is not taken up again, since its file in {FOLDER} does not read: {why}"
            ));
        };
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_str().unwrap_or_default();
            if name.ends_with(CUT) {
                let _ = fs::remove_file(&path);
                continue;
            }
            // It is the person's, who has the item that names it.
            if name.ends_with(HELD) {
                continue;
            }
            if name.ends_with(OVER) {
                match read(&path) {
                    Ok(told) => drop(over.insert(name.to_owned(), told)),
                    Err(why) => unread(why),
                }
                continue;
            }
            if path.extension().is_none_or(|ending| ending != "json") {
                continue;
            }
            match read::<Waiting>(&path) {
                Ok(wait) => {
                    let is_of_before = true;
                    held.insert(wait.plan.session, Held { wait, is_of_before });
                }
                Err(why) => unread(why),
            }
        }
        // A daemon that was killed as it let a rotation go may have left its wait beside it.
        for told in over.values() {
            let is_it = |held: &mut Held| held.wait.question == told.question;
            if let Entry::Occupied(mut held) = held.entry(told.session)
                && is_it(held.get_mut())
            {
                held.remove();
                let _ = fs::remove_file(folder.join(name_of(told.session)));
            }
        }
        Ok(Self {
            folder,
            held: Mutex::new(held),
            over: Mutex::new(over),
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

    /// Lets the wait of a rotation of the person go, as `told` says it, and keeps that until the person has it
    /// ([`Waits::is_told`]). It is kept before the wait goes, so that the words are in one file or the other at any time.
    ///
    /// # Errors
    ///
    /// The error of the disk, and then the wait stands.
    pub fn lets_go(&self, told: NotRotated) -> io::Result<()> {
        let (session, name) = (told.session, name_of_over(&told));
        let bytes = serde_json::to_vec(&told).map_err(io::Error::other)?;
        write_own_file(&self.folder, &name, &bytes)?;
        self.lock_over().insert(name, told);
        self.forget(session);
        Ok(())
    }

    fn lock_over(&self) -> MutexGuard<'_, BTreeMap<String, NotRotated>> {
        self.over.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The rotations of the person that were let go and of which they have no item yet.
    pub fn over(&self) -> Vec<NotRotated> {
        self.lock_over().values().cloned().collect()
    }

    /// The person has the item about the rotation that was let go as `told` says it, and `has` says whether it holds their
    /// words. Where it does not, the file stays under the name that the item gives. A file that the system keeps under the
    /// old one says it again, and there is one item of each.
    pub fn is_told(&self, told: &NotRotated, has: GivenBack) {
        let name = name_of_over(told);
        let file = self.folder.join(&name);
        if has == GivenBack::NoWords {
            let held = name.trim_end_matches(OVER).to_owned() + HELD;
            if fs::rename(&file, self.folder.join(held)).is_err() {
                return;
            }
        } else {
            let _ = fs::remove_file(file);
        }
        self.lock_over().remove(&name);
    }
}

#[cfg(test)]
mod tests;
