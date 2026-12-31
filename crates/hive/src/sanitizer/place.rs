//! Whether a session of a project could be given a file where it lies.
//!
//! The project of a session comes from the folder in which it was started, by the files of the home and of the
//! checkout: of all folders that they declare, the nearest one at or above it. This asks the same files by the same code
//! ([`OfFiles`], [`project_of`]), so a folder that the home lists for a project is of that one, whatever a project file in
//! it says. Whether the file then lies in the checkout of the session is asked of the look of the door ([`lies_in`]).
//!
//! The folders that are asked are those above the file, and those that the files declare for the project, since a
//! session can be started in one that lies beside the file. A session that was started in any other folder is of the
//! project, and of the checkout, of one of these.
//!
//! Where a project file does not load, or the folder of the file gives no answer, nobody can say it for sure: the daemon
//! goes on by what the file last said. Then nothing is refused by it ([`Given::Unsaid`]).

use std::path::{Path, PathBuf};

use hive_core::id::ProjectId;
use hive_core::place::{Folder, Spelling, System};
use hive_registry::file::Disk;
use hive_registry::problem::Severity;
use hive_registry::registry::Snapshot;
use hive_rules::sanitizer::denied::AllowedPath;
use hive_store::ingest::Home;
use hive_store::ingest::attribute::project_of;
use hive_store::ingest::places::Resolve as _;
use hive_store::ingest::places::disk::Disk as Folders;

use super::stands::{Runs, lies_in};
use crate::daemon::defined::{Declared, OfFiles, folder_there, path_of};

/// What the files and the disk say of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Given {
    /// A session that is started in one of the folders is given the file.
    There,
    /// None is, since the file lies in a folder of this project, by its path in the tree or its id.
    OfAnother(String),
    /// None is, since the file lies in a folder of no project.
    OfNone,
    /// None is, though the folder is one of the project: the top of a checkout or of a project stands between.
    CutOff,
    /// None is, by the folders that answered, as `then` says why. The folder `folder`, which is declared for this project, is not
    /// there or gives no answer. A session that is started there is given nothing either while that is so.
    Away { folder: String, then: Box<Given> },
    /// Nobody can say it for sure.
    Unsaid,
}

/// The name of a project file.
const PROJECT_FILE: &str = "project.toml";

/// Whether a session of `project` could be given the file at `path`, by the files of the home `home` of `ids`, for the
/// person whose folder is `person`.
pub(crate) fn given(
    (home, ids): (&Path, Home),
    person: Option<PathBuf>,
    path: &AllowedPath,
    project: ProjectId,
) -> Given {
    let file = Path::new(path.as_str());
    let Some(folder) = file.parent().and_then(folder_there) else {
        return Given::Unsaid;
    };
    let files = OfFiles::read(home, ids, &Disk, person).with_the_checkout_of(&folder, &Disk);
    let snapshot = files.snapshot();
    let declared = Declared::of(&snapshot, ids.node, &Folders);
    let of = |folder: &Folder| {
        let spelling = Spelling::of(System::here(), folder);
        project_of(&declared, ids.node, &spelling, ids.unfiled)
    };
    let is_given = |started: &Folder| {
        let found = Folders.resolve(started);
        found.resolved.is_some_and(|folder| {
            let top = found.checkout.unwrap_or_else(|| folder.clone());
            of(&folder) == project && lies_in(file, &Runs { folder, top })
        })
    };
    let above = file.ancestors().skip(1);
    let mut above = above.filter_map(|folder| Folder::new(folder.to_str()?).ok());
    let mut own = (files.folders(&snapshot).into_iter()).filter(|one| one.project == project);
    if above.any(|folder| is_given(&folder)) || own.any(|one| is_given(&one.folder)) {
        return Given::There;
    }
    if is_open(&snapshot) {
        return Given::Unsaid;
    }
    let none = match of(&folder) {
        id if id == project => Given::CutOff,
        id if id == ids.unfiled => Given::OfNone,
        id => Given::OfAnother(path_of(&snapshot, id).unwrap_or_else(|| id.to_string())),
    };
    // Those that do not resolve are not among the ones above.
    let mut named = files.named(&snapshot).into_iter();
    let away = named
        .find(|(whose, folder)| *whose == project && Folders.resolve(folder).resolved.is_none());
    match away {
        Some((_, folder)) => Given::Away {
            folder: folder.as_str().to_owned(),
            then: Box::new(none),
        },
        None => none,
    }
}

/// Whether a project file does not load, so that the daemon can know more of it than `snapshot`.
fn is_open(snapshot: &Snapshot) -> bool {
    snapshot.problems().iter().any(|problem| {
        problem.severity == Severity::Error
            && !problem.is_of_a_file_that_loads()
            && Path::new(&problem.file).ends_with(PROJECT_FILE)
    })
}

#[cfg(test)]
mod tests;
