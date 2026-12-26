//! The names of a worktree: its folder below the home, and its branch.
//!
//! No event says the folder. It follows from the run and the agent, and the daemon takes a folder only
//! where the id that is derived from it is the recorded one. So both lists here are the same for as long as
//! the build is, and an entry is never taken out of them.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use hive_core::id::RunId;
use hive_core::name::{AgentName, RunName};
use sha2::{Digest as _, Sha256};

/// The folder below the home that holds the worktrees.
const FOLDER: &str = "worktrees";

/// The most characters of a run's name in the name of a folder.
const RUN_MOST: usize = 20;

/// The most characters of an agent's name in the name of a folder.
const AGENT_MOST: usize = 24;

/// How many digits tell two runs of one name apart, the shortest first.
const DIGITS: [usize; 3] = [4, 8, 12];

/// The two names of the folder of a worktree, below the home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Names {
    /// Its name, under which its agent works.
    pub plain: String,
    /// The other name, by which it goes while Hive takes it away. It is as long as the first, so that git and
    /// the system read each file under it that they read before. A dot stands in it where the first has a
    /// hyphen. No name of a run or of an agent holds a dot, so none is ever read as another's.
    pub going: String,
}

/// The folders that a worktree may have below the home, the wanted one first: `worktrees/<run>-<4 of its
/// id>/<agent>`, and `worktrees/<run>.<4 of its id>/<agent>` while it goes. The first holds 60 characters at
/// most, since Windows and the tools of a project count the whole path of a file. A longer name of an agent is
/// cut, and ends with digits of the whole.
pub fn folders(run: &RunName, id: RunId, agent: &AgentName) -> [Names; 3] {
    let run = cut(run.as_str(), RUN_MOST);
    let agent = agent.as_str();
    let id = last_digits(id);
    DIGITS.map(|digits| {
        let of_run = &id[id.len() - digits..];
        let of_agent = if agent.len() <= AGENT_MOST {
            agent.to_owned()
        } else {
            let whole = hex(&Sha256::digest(agent.as_bytes()));
            let stem = cut(agent, AGENT_MOST - 1 - digits);
            format!("{stem}-{}", &whole[..digits])
        };
        Names {
            plain: format!("{FOLDER}/{run}-{of_run}/{of_agent}"),
            going: format!("{FOLDER}/{run}.{of_run}/{of_agent}"),
        }
    })
}

/// Why no branch can be made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoBranch {
    /// The repository has a branch `hive`, in some case, beside which git allows none below `hive/`. Or it
    /// has one below that name in another case, such as `Hive/notes`, whose folder ours would share.
    Hive,
    /// Every name that Hive would give it is taken.
    Taken,
}

/// The branch of a worktree, `hive/<run>/<agent>`, in a repository that has the branches `there`. Where that
/// one cannot be made beside them, digits of the run's id stand behind its name.
///
/// Two names that differ in case alone are one here, since they are on the disks of Windows and macOS, and a
/// name that stands above or below another cannot be made beside it. The same holds for the folders of the
/// names: with `Hive/notes` there, git would write `hive/export-214` into the folder `Hive`, and not find it
/// again under the name that it was given.
///
/// # Errors
///
/// No name can be made beside the branches that are there.
pub fn branch<'a>(
    run: &RunName,
    id: RunId,
    agent: &AgentName,
    there: impl IntoIterator<Item = &'a str>,
) -> Result<String, NoBranch> {
    let there: BTreeSet<&str> = there.into_iter().collect();
    // One below `hive/` in the same letters is no clash of the folder.
    let hive = |other: &&str| !other.starts_with("hive/") && clash("hive", other);
    if there.iter().any(hive) {
        return Err(NoBranch::Hive);
    }
    let digits = last_digits(id);
    let plain = format!("hive/{run}/{agent}");
    let others = DIGITS.map(|most| {
        let of_run = &digits[digits.len() - most..];
        format!("hive/{run}-{of_run}/{agent}")
    });
    std::iter::once(plain)
        .chain(others)
        .find(|name| !there.iter().any(|other| clash(name, other)))
        .ok_or(NoBranch::Taken)
}

/// Whether git cannot hold two branches at once on every system: they are one, one stands below the other, or
/// they share a folder whose name they write in two cases.
fn clash(name: &str, other: &str) -> bool {
    let mut parts = name.split('/').zip(other.split('/'));
    // The first part in which the two are not the same, letter for letter.
    match parts.find(|(one, other)| one != other) {
        Some((one, other)) => one.to_lowercase() == other.to_lowercase(),
        None => true,
    }
}

/// The first characters of a name, which is ASCII.
fn cut(name: &str, most: usize) -> &str {
    &name[..name.len().min(most)]
}

/// The last twelve digits of the id of a run, which are drawn. The first ones are the time.
fn last_digits(id: RunId) -> String {
    let bytes = id.as_bytes();
    hex(&bytes[bytes.len() - 6..])
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}
