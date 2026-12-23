//! The project of a session that the person started by hand.
//!
//! A session belongs to the project whose `.hive/project.toml` is nearest at or above its folder,
//! on its node (`docs/concepts/run.md`, adopted runs). The walk is this module's: from the folder
//! up to the root of its drive, its share or its system, nearest first, by the spelling of the
//! folder ([`Spelling::ancestors`]). Which folder declares which project is the registry's, block
//! B11, which reads the project files and knows their ids: it implements [`Declarations`]. Until
//! the registry, the daemon gives [`NoDeclarations`], and every session started by hand is filed
//! under `unfiled`.
//!
//! The folder of a session is the one that an input of the batch said for it, as the file system
//! of its node resolves it, or as it was said where it does not resolve, spelled by the rules of
//! the system of that node. A batch resolves each folder once (`Remembered`), so the record of a
//! workspace reads the resolution that filed the run of its session. Where no input of the batch
//! said the folder, the run is filed under `unfiled`.
//!
//! A run is filed by the node of the event that opens it. The home holds the file system and the
//! declarations of its own node alone, so it files only a run of its own node, in a folder of its
//! own node: the folder that the input said, where the workspace that the adapter derived from it
//! is the one derived from the folder and the home's node, which is the same test by which the
//! ingest records a workspace (`Seen::folder_on`). A run of another node is filed under
//! `unfiled`: nothing of its folder is resolved, spelled or declared by the home.
//!
//! The project is decided once, when the ingest opens the run, and the start of the run carries
//! it: a project file written later, or a folder said later, moves no run. A session is never kept
//! out for its project.
//!
//! The declarations that file a run give the definitions that stood for a run of its project as
//! well ([`Declarations::defined`]), from the same files, so that the record of what defined the
//! run (`run.defined`) names the definitions of the files that filed it. Declarations that know no
//! definitions give none, and the ingest then writes no such record.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use hive_core::event::run;
use hive_core::id::{NodeId, ProjectId};
use hive_core::place::links::Stands;
use hive_core::place::{Folder, Spelling, System};

use super::places::{Resolution, Resolve};
use super::{Around, Home, Seen};

/// The folders that declare a project, on each node.
pub trait Declarations: Send + Sync {
    /// The project that this folder of this node declares, by a `.hive/project.toml` in it, or
    /// `None` where it declares none.
    fn declared(&self, node: NodeId, folder: &Spelling) -> Option<ProjectId>;

    /// The definitions that stood for a run of the project `project`, taken from the files that
    /// give these declarations, as the record of the run's start names them (`run.defined`), or
    /// `None` where these declarations know nothing of the definitions: the ingest then writes no
    /// record. `None` unless an implementation gives them, as for [`NoDeclarations`].
    fn defined(&self, _project: ProjectId) -> Option<run::Defined> {
        None
    }
}

/// No folder declares a project: what the daemon gives until the registry of block B11.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NoDeclarations;

impl Declarations for NoDeclarations {
    fn declared(&self, _node: NodeId, _folder: &Spelling) -> Option<ProjectId> {
        None
    }
}

/// The project of a session in this folder of this node: the project of the nearest folder at or
/// above it that declares one, and `unfiled` where none does.
pub fn project_of(
    declarations: &dyn Declarations,
    node: NodeId,
    folder: &Spelling,
    unfiled: ProjectId,
) -> ProjectId {
    folder
        .ancestors()
        .iter()
        .find_map(|above| declarations.declared(node, above))
        .unwrap_or(unfiled)
}

/// The project that the ingest files a run under as it opens the run around a session, on the node
/// of the event that opens it, in the four moves of the filing: it takes the folder that the input
/// of the batch said for the session (`seen`), resolves it on the node of the home, spells the
/// resolved folder, or the folder as it was said where it did not resolve, by the rules of the
/// node's system, and gives the project of the nearest folder at or above that spelling that
/// declares one ([`project_of`]). Where the run is of another node than the home's, or its folder
/// is not one of the home's node (`Seen::folder_on`), or the input said no folder, or the batch saw
/// no input of the session, it is `unfiled`.
pub(super) fn filed(
    seen: Option<&Seen>,
    node: NodeId,
    around: &Around<'_>,
    home: Home,
) -> ProjectId {
    if node != home.node {
        return home.unfiled;
    }
    let Some((folder, _)) = seen.and_then(|seen| seen.folder_on(home.node)) else {
        return home.unfiled;
    };
    let resolved = around.places.resolve(folder).resolved;
    let spelling = Spelling::of(around.places.system(), resolved.as_ref().unwrap_or(folder));
    project_of(around.declarations, home.node, &spelling, home.unfiled)
}

/// The file system of the node as one batch asks it: it resolves each folder once, and gives that
/// resolution again when it is asked again. So the filing of a run and the record of the workspace
/// of its session read one resolution, and a batch reads the file system once for each workspace
/// that it meets.
pub(super) struct Remembered<'a> {
    /// The file system of the node.
    places: &'a dyn Resolve,
    /// What it said of each folder that the batch asked about.
    known: Mutex<BTreeMap<Folder, Resolution>>,
}

impl<'a> Remembered<'a> {
    /// The file system of the node, before the batch asks it anything.
    pub(super) fn new(places: &'a dyn Resolve) -> Self {
        Self {
            places,
            known: Mutex::new(BTreeMap::new()),
        }
    }
}

impl Resolve for Remembered<'_> {
    fn system(&self) -> System {
        self.places.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        // A resolution that panics inserts nothing, so the map is whole behind a poisoned lock.
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known
            .entry(folder.clone())
            .or_insert_with(|| self.places.resolve(folder))
            .clone()
    }

    fn stands(&self, path: &str) -> Stands {
        self.places.stands(path)
    }
}
