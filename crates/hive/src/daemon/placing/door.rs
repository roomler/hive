//! The one door to the routes that hold a piece of work ([`Door`]).
//!
//! Which routes and pins hold for work is what the files of its project say, held against what the home keeps:
//! the place that the project had, the project that its checkout declared, and the checkouts that are away
//! (`crate::daemon::defined`). Four ask for it, and all of them here: the writer of shadow mode for a session, the
//! job of a hook for a worker ([`super::worker`]), the job of a launch ([`super::launch`]), and `hive steer launch`
//! for the words that it says before it sends one. A question that goes to the files alone would give work the new
//! place of a project that moved, without a word.
//!
//! So `hive_router::rules::files` is asked for ways in `defined.rs` and nowhere else in the daemon, which a test
//! here holds. Whoever is to place work besides takes [`super::files::Stands::ways`].
//!
//! # The checkout of the work
//!
//! One rule says which checkout is the work's own ([`own`]), of those that the registry holds at its folder and above
//! it. A run is filed for good, and the files may say something else by now:
//!
//! - **The nearest one is the own one.** Where that lost its project file, the work waits, whatever a checkout above
//!   it declares: nobody knows which pins the nearer one was held by.
//! - **One that declares another project now** is passed over for one above it: its file came since the run was filed,
//!   or a session wrote it. Where there is none, and a file elsewhere declares the project of the run, the work has no
//!   own checkout, and the files of that project place it.
//! - **A run that is filed under no project** waits in a checkout, whatever that one declares by now, since the session
//!   may have written it. A checkout that is one since the session began, or since later, is none of its: the next one
//!   above it is, and where there is none, the installation's own rules place the work as before. Where the file there
//!   does not load it stays the checkout of the session, which may have broken it.
//! - **Of a folder that is gone** the checkouts above it count as of any other. A checkout that went with its whole
//!   folder, as a worktree that the person deleted, counts no more, neither while the daemon runs nor once it starts
//!   again. Where none is left, the files of the project place the work. Its limits are found by more than that
//!   ([`super::files`]). A run that is filed under no project has no such files, and its session could end its wait by
//!   moving its own folder. So it waits for a checkout that is gone as well, over a restart too, which `defined/kept.rs`
//!   says how long. Work that began after the folder went is none of that checkout, whatever project it is filed under,
//!   until a project file stands there again. Nor is that of a session which began before the folder was a checkout.
//! - **A link in the place of the folder** leads a worker to other checkouts than those that the log names. The files
//!   are read where it leads, and the worker waits where either of the two has it wait. The checkout that is gone holds
//!   what it held by its own name, wherever the link leads.
//!
//! # What the home lists
//!
//! A folder that a project file kept in the home lists for a project is of that project by the word of the person,
//! whatever the file in it says, and its runs are filed so (`hive_registry::kinds::project::declarations`). So work of
//! the project there is held by the checkouts below the listed folder, by the one that is the listed folder where that
//! declares the same project, and by no other: not by a checkout there that lost its file or names another project,
//! and not by one above it. Where none of these holds it, the files of the project place it. The project file of a
//! checkout lists nothing here, since a session can write it.
//!
//! # The places that are kept
//!
//! The door also gives those ([`Door::stood`]). By that the budgets of a project that another one left hold its work,
//! after a restart as well, until the person says that it moved ([`super::line`]).

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::Arc;

use hive_core::id::ProjectId;
use hive_core::place::Folder;
use hive_core::time::Timestamp;
use hive_registry::kinds::project::{ProjectKind, project_of};
use hive_registry::registry::{Origin, Snapshot};
use hive_router::rules::stood::Stood;
use hive_router::rules::ways::{Ways, Why};

use super::files::Near;

/// Where a piece of work runs.
#[derive(Clone, Copy, Debug)]
pub enum At<'a> {
    /// In this folder of the node, where the log knows one.
    Folder(Option<&'a Folder>),
    /// In a place whose files were read ([`super::files::stands`]).
    Read {
        /// The checkouts that the registry holds there and above, the nearest first.
        roots: &'a [Near],
    },
}

/// A piece of work, as far as its routes hang on it.
#[derive(Clone, Copy, Debug)]
pub struct Work<'a> {
    /// The project that it is filed under.
    pub project: ProjectId,
    /// When its session began, or the time of now for work that begins. `None` where nobody knows it.
    pub began: Option<Timestamp>,
    /// Where it runs.
    pub at: At<'a>,
}

/// The files of one snapshot, held against what the home keeps (the module doc).
pub trait Door: Send + Sync {
    /// The ways up from the project of the work, or why it waits.
    fn ways(&self, work: &Work<'_>) -> Arc<Ways>;

    /// The place that each project had, where the home keeps one.
    fn stood(&self) -> &BTreeMap<ProjectId, Stood>;

    /// The project to which the home holds a checkout, by the name that the registry has for it: the one that its file
    /// declared last. `None` where it declared none, and where the checkout holds no work of a project any more, since
    /// its folder is gone or the person let its project go.
    fn declared_by(&self, checkout: &Path) -> Option<ProjectId>;

    /// What the person can do about a wait of [`Self::ways`] which does not say it itself: for a checkout that is away,
    /// for one that is gone and holds unfiled work, and for the file of the checkouts that cannot be read.
    fn way_out(&self, why: &Why) -> Option<String>;
}

impl fmt::Debug for dyn Door {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Door")
            .field("stood", self.stood())
            .finish_non_exhaustive()
    }
}

/// The own checkout of `work` among `nears`, those at its folder and above it, the nearest first (the module doc, The
/// checkout of the work). The home keeps the project `unfiled` for the work of a folder that no project declares.
pub fn own<'a>(
    snapshot: &Snapshot,
    unfiled: ProjectId,
    work: &Work<'_>,
    nears: &'a [Near],
) -> Option<&'a Origin> {
    let of_another = |near: &&Near| {
        let declares = project_of(snapshot, &near.root);
        declares.is_some_and(|declares| declares != work.project)
    };
    let mut above = nears.iter();
    let own = if work.project == unfiled {
        let came_later =
            |near: &Near| (near.since.zip(work.began)).is_some_and(|(since, began)| since >= began);
        above.find(|near| !of_another(near) || !came_later(near))
    } else {
        let is_declared = || {
            let files = snapshot.all::<ProjectKind>();
            files.iter().any(|file| file.definition.id == work.project)
        };
        let of_it = above.find(|near| !of_another(near));
        of_it.or_else(|| nears.first().filter(|_| !is_declared()))
    };
    own.map(|near| &near.root)
}

#[cfg(test)]
pub mod testing {
    use std::path::PathBuf;

    use hive_router::rules::files::ways_from;

    use super::super::world::{UNFILED, project_id};
    use super::*;

    /// The files of a snapshot, and the places that a test says were kept.
    struct ByTheFiles {
        snapshot: Arc<Snapshot>,
        unfiled: ProjectId,
        stood: BTreeMap<ProjectId, Stood>,
        declared: BTreeMap<PathBuf, ProjectId>,
    }

    /// The door of a home that keeps no place.
    pub fn by_the_files(snapshot: &Arc<Snapshot>) -> Arc<dyn Door> {
        by_the_places(snapshot, project_id(UNFILED), BTreeMap::new())
    }

    /// The door of a home that keeps these places, and the project `unfiled` for unfiled work.
    pub fn by_the_places(
        snapshot: &Arc<Snapshot>,
        unfiled: ProjectId,
        stood: BTreeMap<ProjectId, Stood>,
    ) -> Arc<dyn Door> {
        by_what_is_kept(snapshot, unfiled, (stood, BTreeMap::new()))
    }

    /// The door of a home that keeps these places and what each checkout declared last, and the project `unfiled` for unfiled work.
    pub fn by_what_is_kept(
        snapshot: &Arc<Snapshot>,
        unfiled: ProjectId,
        (stood, declared): (BTreeMap<ProjectId, Stood>, BTreeMap<PathBuf, ProjectId>),
    ) -> Arc<dyn Door> {
        Arc::new(ByTheFiles {
            snapshot: Arc::clone(snapshot),
            unfiled,
            stood,
            declared,
        })
    }

    /// What [`waiting`] says of the way out.
    pub const WAY_OUT: &str = "This helps in a test.";

    /// A home that has all work wait.
    struct Waiting {
        why: Why,
        stood: BTreeMap<ProjectId, Stood>,
    }

    /// The door of a home that has all work wait for `why`.
    pub fn waiting(why: Why) -> Arc<dyn Door> {
        let stood = BTreeMap::new();
        Arc::new(Waiting { why, stood })
    }

    impl Door for Waiting {
        fn ways(&self, _: &Work<'_>) -> Arc<Ways> {
            Arc::new(Ways {
                levels: Vec::new(),
                waits: Some(self.why.clone()),
            })
        }

        fn stood(&self) -> &BTreeMap<ProjectId, Stood> {
            &self.stood
        }

        fn declared_by(&self, _: &Path) -> Option<ProjectId> {
            None
        }

        fn way_out(&self, why: &Why) -> Option<String> {
            (*why == self.why).then(|| WAY_OUT.to_owned())
        }
    }

    impl Door for ByTheFiles {
        fn ways(&self, work: &Work<'_>) -> Arc<Ways> {
            let At::Read { roots } = work.at else {
                panic!("a worker and a launch name the files of their place");
            };
            let own = own(&self.snapshot, self.unfiled, work, roots);
            let kept = self.stood.get(&work.project);
            Arc::new(ways_from(&self.snapshot, work.project, own, kept))
        }

        fn stood(&self) -> &BTreeMap<ProjectId, Stood> {
            &self.stood
        }

        fn declared_by(&self, checkout: &Path) -> Option<ProjectId> {
            self.declared.get(checkout).copied()
        }

        fn way_out(&self, _: &Why) -> Option<String> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    /// Every file of the program below `folder`.
    fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).expect("a folder of the sources") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                found.push(path);
            }
        }
    }

    /// The words by which code reaches the routes of a project past the door.
    const PAST_IT: [&str; 4] = ["ways_from", "files::ways", "files::levels", "files::policy"];

    #[test]
    fn the_routes_are_asked_for_through_the_door_alone() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for part in ["daemon", "cli", "enforce"] {
            sources(&source.join(part), &mut found);
        }
        assert!(found.len() > 50, "the sources of the program are read");
        let daemon = source.join("daemon");
        let may = [
            daemon.join("defined.rs"),
            daemon.join("placing").join("door.rs"),
        ];
        let asks = |path: &&PathBuf| {
            let text = std::fs::read_to_string(path).expect("a source");
            let code = text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"));
            let code: String = code.collect::<Vec<_>>().join("\n");
            let gathered = "rules::files::{";
            PAST_IT.iter().any(|past| code.contains(past)) || code.contains(gathered)
        };
        let past: Vec<_> = (found.iter().filter(|path| !may.contains(path)))
            .filter(asks)
            .collect();
        assert!(
            past.is_empty(),
            "ask Stands::ways, which knows where a project stood (the module doc of placing/door.rs): {past:?}"
        );
        assert!(
            may.iter().all(|path| asks(&path)),
            "the words are those of the code"
        );
    }
}
