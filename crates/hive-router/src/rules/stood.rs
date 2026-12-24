//! Where the loaded files place a project, held against the place that it had.
//!
//! The pins of the projects above a project hold for its work, and which projects stand above it is what
//! project files say. A session can write the one of its own checkout. Where no other file declares the
//! project, every file then agrees, and the pins above it would be gone: the file names another parent or
//! none, declares another id, or is taken away. So whoever starts work keeps the place that a project had
//! and gives it to [`super::files::ways_from`], and a launch waits where no loaded file gives the project
//! that place, until the person says that the project moved or is gone.
//!
//! **A place is the projects above** ([`Stood::above`]), by their ids and nearest first. A project that is
//! renamed stands where it stood, and so does one below a project that is renamed. A project below one that
//! moved has moved as well, since other pins hold for it.
//!
//! **While the files disagree** a place that is not the kept one gives no way up. So a second file with a
//! wrong parent stops nothing where the right one still stands, and one that declares the project at the
//! top lifts no pin where the own file of a session lost its parent.
//!
//! **The first place** is one on which the files agree ([`Standing::agreed`]): each file that declares the
//! project, and each that declares one above it, gives the same projects above, up to the top. A project
//! without a kept place is placed by its files as they stand.

use std::collections::BTreeMap;

use hive_core::id::ProjectId;
use hive_registry::kinds::project::ProjectPath;
use hive_registry::registry::Snapshot;

use super::files::{End, Way, places, up};
use super::ways;

/// A place that a project had or has.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stood {
    /// The path by which the files name it there, from the top down to the project.
    pub path: ProjectPath,
    /// The projects above it, nearest first.
    pub above: Vec<ProjectId>,
}

impl Stood {
    /// The place at the end of a way that leads to the top, or `None` for any other way.
    pub(super) fn of(way: &Way<'_>) -> Option<Self> {
        let (own, above) = way.chain.split_first()?;
        matches!(way.end, End::Top).then(|| Self {
            path: own.path.clone(),
            above: above.iter().map(|place| place.id).collect(),
        })
    }
}

/// What the loaded files of a snapshot say of where a project stands, each place once.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Standing {
    /// The places that lead up to the top, in the order of the snapshot.
    pub places: Vec<Stood>,
    /// Whether a file says something else besides: a parent that no file declares, a project below itself,
    /// or more places than [`ways::MOST`].
    pub open: bool,
}

impl Standing {
    /// The one place on which the files agree, or `None` where they do not.
    pub fn agreed(&self) -> Option<&Stood> {
        match self.places.as_slice() {
            [one] if !self.open => Some(one),
            _ => None,
        }
    }

    /// Whether a file gives the project the place `kept`.
    pub fn gives(&self, kept: &Stood) -> bool {
        self.places.iter().any(|place| place.above == kept.above)
    }

    /// Where the project stands now, for one that has not the place that it had.
    pub fn now(&self) -> Now {
        match self.agreed() {
            Some(place) => Now::At(place.path.clone()),
            None => Now::Open,
        }
    }
}

/// Where a project stands that has not the place that it had.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Now {
    /// Every file that declares it gives it this other place.
    At(ProjectPath),
    /// No loaded file declares it.
    Gone,
    /// Files declare it, and they disagree, or name a parent that no file declares.
    Open,
}

/// What the files of a snapshot say of each project that one of them declares.
pub fn standings(snapshot: &Snapshot) -> BTreeMap<ProjectId, Standing> {
    let places = places(snapshot);
    let mut standings: BTreeMap<ProjectId, Standing> = BTreeMap::new();
    for place in &places {
        let mut ends = Vec::new();
        up(&places, vec![place], &mut ends);
        let standing = standings.entry(place.id).or_default();
        standing.open |= ends.len() > ways::MOST;
        for way in &ends {
            match Stood::of(way) {
                Some(stood) if standing.gives(&stood) => {}
                Some(stood) => standing.places.push(stood),
                None => standing.open = true,
            }
        }
    }
    standings
}
