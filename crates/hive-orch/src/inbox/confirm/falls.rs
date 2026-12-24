//! The folders that the next confirmation takes from a confirmed project.
//!
//! Where the file of a project is gone, or gives one of its folders no longer, the declared list does
//! not name the folder with it any more. Nothing answers there by what was confirmed. But once the person
//! confirms the list as it is declared now, the folder is one of the project around it, or of the one at
//! its place in another checkout of its repository, and the rules of that one answer there. A session can
//! take such a file away, so the person is told of each folder before the question, with the project to
//! which it falls.
//!
//! It can take the folder away as well and make it again after the yes. So a folder that is gone falls to the
//! project whose rules would answer if it stood there again, and not to none.
//!
//! The rules of the project that it leaves may answer in it after that as well: by the folder of that project
//! around it, or by another checkout. The person confirmed it as a place of its own, which it is no more, so
//! they are told of it too.

use std::collections::BTreeSet;
use std::path::Path;

use hive_core::id::ProjectId;

use super::super::rules::ProjectAt;
use super::in_force::{Asker, InForce};
use super::list::{Found, List};
use super::place::{Where, folders};

/// A folder that the next confirmation takes from the project for which it was confirmed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Falls {
    /// Its path, as the confirmed list names it.
    pub folder: String,
    /// The project for which it was confirmed, at its place in the confirmed list.
    pub from: ProjectAt,
    /// The project whose rules answer in the folder once the declared list is confirmed, or would if the
    /// folder stood there again, at its place in that one. It may be the one of `from` itself, by
    /// the folder of that project around it or by another checkout. `None` where no rule answers there then.
    pub to: Option<ProjectAt>,
}

/// Each folder of this node that the list `confirmed` gives a project and that `declared` no longer gives
/// it, in the order of `confirmed`. `once` gives the rules in force right after the person confirmed
/// `declared`, and is asked only where a folder falls. `at` says where a session asks now that works in a
/// confirmed folder, and for one that is gone where it would if somebody made the folder again, with nothing in
/// it. `None` is where nobody can tell. `found` says what stands at a folder.
pub fn falls(
    confirmed: &List,
    declared: &List,
    once: &dyn Fn() -> InForce,
    at: &dyn Fn(&Path) -> Option<Where>,
    found: &dyn Fn(&Path) -> Option<Found>,
) -> Vec<Falls> {
    let given: BTreeSet<(ProjectId, &str)> = (folders(declared))
        .map(|(one, folder)| (one.at.project, folder.folder.as_str()))
        .collect();
    let mut lost = folders(confirmed)
        .map(|(one, folder)| (&one.at, folder.folder.as_str()))
        .filter(|(from, folder)| !given.contains(&(from.project, *folder)))
        .peekable();
    if lost.peek().is_none() {
        return Vec::new();
    }
    let rules = once();
    let fallen = |(from, folder): (&ProjectAt, &str)| {
        let to = at(Path::new(folder)).and_then(|at| {
            // A session that starts there is filed to the project to which the files put the folder now.
            let (_, run) = at.declares.clone()?;
            let at = || Some(at.clone());
            let asker = Asker {
                run,
                at: &at,
                found,
            };
            rules.answers_in(&asker)
        });
        Falls {
            folder: folder.to_owned(),
            from: from.clone(),
            to: to.and_then(|to| Some(declared.project(to)?.at.clone())),
        }
    };
    lost.map(fallen).collect()
}
