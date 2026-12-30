//! What the files say with the checkout of a launch, which is none of the daemon's yet ([`Tried`]).
//!
//! The daemon goes by the files of a checkout once a session started there (the module doc of `defined.rs`, A checkout
//! that a session starts in). A launch names a folder before that. So the look before a launch asks what the files would
//! say if a session started in the folder now, and the launch is placed by that.
//!
//! **It is the look of a hook**, by the same functions: what a checkout is, which ones above it and which main checkouts
//! come with it, which links are followed, whose folders are asked for and what a file that does not read counts as are
//! said by [`Looks`](super::below::Looks) and [`Adds`](super::below::Adds) for both. A launch is so never placed by looser
//! limits than a session in the folder would have.
//!
//! **It changes nothing.** A launch may be refused, and a checkout that nobody works in has no say: its file may
//! give a project a place, name a folder or put a budget above others. So the second phase adds the checkouts to a copy
//! of the registry, with copies of all that is noted beside it: since when each checkout is one, where the
//! projects stood, which kept checkouts are not read yet and which worktrees git named. What the disk said
//! of a folder is no such thing, and is shared.
//!
//! **The daemon takes the checkout up once the launch is in the log** ([`Tried::is_taken_up`]), on the thread that writes
//! it, as the first hook of the session would: by what the picture of the disk knows since the look. Where that is not
//! known any more, the hook does so.

use std::sync::Arc;

use hive_core::id::ProjectId;
use hive_core::place::Folder;
use hive_core::time::Timestamp;
use hive_registry::registry::{Registry, Snapshot};

use super::super::hub::Checkouts;
use super::super::picture::{NotRead, Reported, Search, WITHIN};
use super::super::placing::files::Grounds;
use super::below::{Adds, Below, Looks, Phase, is_root, lock};
use super::{Holds, Mutex, OfPlaces, folders_named};

/// How often the look is made at most where the files of the daemon changed in the middle of it.
const TRIES: usize = 3;

/// The files with the checkout of a launch (the module doc).
pub struct Tried {
    pub(super) grounds: Arc<OfPlaces>,
    /// The folders that the files of the daemon named as this was made.
    named: Vec<(ProjectId, Folder)>,
    folder: Reported,
    /// When the look began.
    began: Timestamp,
}

impl std::fmt::Debug for Tried {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tried")
            .field("folder", &self.folder)
            .field("began", &self.began)
            .finish_non_exhaustive()
    }
}

impl Tried {
    /// The files for whoever places work by them. What they add for a place is added to the copy.
    pub fn grounds(&self) -> Arc<dyn Grounds> {
        Arc::clone(&self.grounds) as _
    }

    /// The folders that the files of the daemon named without the checkout, each with its project.
    pub fn named_before(&self) -> &[(ProjectId, Folder)] {
        &self.named
    }

    /// Has `checkouts` take the checkout up, for good. It asks no disk.
    ///
    /// # Errors
    ///
    /// The first thing of which nobody knows any more. Nothing was done then.
    pub fn is_taken_up(&self, checkouts: &dyn Checkouts) -> Result<(), NotRead> {
        checkouts
            .known_below(&self.folder, Some(self.began))
            .map(drop)
    }
}

/// The same value apart: what is changed in one of the two is not in the other.
fn apart<T: Clone>(of: &Mutex<T>) -> Arc<Mutex<T>> {
    Arc::new(Mutex::new(lock(of).clone()))
}

impl Adds {
    /// These over a copy of the registry, where that holds `snapshot` still.
    pub(super) fn apart(&self, snapshot: &Arc<Snapshot>) -> Option<Self> {
        let Looks {
            registry,
            holds,
            home,
            person,
        } = &self.looks;
        let registry: Registry = {
            let registry = lock(registry);
            Arc::ptr_eq(&registry.current(), snapshot).then(|| registry.clone())?
        };
        let registry = Arc::new(Mutex::new(registry));
        Some(Self {
            looks: Looks {
                holds: holds.apart(&registry),
                registry,
                home: home.clone(),
                person: person.clone(),
            },
            added: Arc::default(),
            node: self.node,
            clock: Arc::clone(&self.clock),
            declared: Mutex::default(),
        })
    }
}

impl Holds {
    /// The same for `registry`, a copy of the one of these.
    fn apart(&self, registry: &Arc<Mutex<Registry>>) -> Self {
        let (remembered, since) = (apart(&self.remembered), apart(&self.since));
        let beside = (Arc::clone(&remembered), Arc::clone(&since));
        Self {
            unfiled: self.unfiled,
            places: Arc::clone(&self.places),
            moves: self.moves.apart(registry, beside),
            remembered,
            since,
            policied: Arc::default(),
        }
    }
}

impl OfPlaces {
    /// The same over what `adds` adds to.
    fn over(&self, adds: Adds) -> Self {
        Self {
            registry: adds.looks.registry,
            holds: adds.looks.holds,
            added: adds.added,
            known: Arc::new(self.known.apart()),
            ..self.clone()
        }
    }
}

impl Below {
    /// What the files say once a session started in `folder` ([`Checkouts::tried`]).
    pub(super) fn tries(&self, folder: &Reported) -> Result<Option<Tried>, NotRead> {
        let began = self.picture.now();
        let of = Search::of_a_session(folder);
        for _ in 0..TRIES {
            let known = || self.is_known(folder, Some(began));
            (self.picture).finds_out(folder, (self.picture.now(), WITHIN), known);
            let ready = self.known(&of, Some(began)).map_err(|unread| unread.not)?;
            let Phase(Some(first)) = &*ready.first else {
                return Ok(None);
            };
            if first.all.iter().all(|one| is_root(&first.snapshot, one)) {
                return Ok(None);
            }
            let Some(adds) = self.of.apart(&first.snapshot) else {
                continue;
            };
            let added = ready.tape.made(|files, _| adds.adds(first, files));
            added.map_err(|unsure| unsure.met)?;
            return Ok(Some(Tried {
                named: folders_named(&first.snapshot),
                grounds: Arc::new(self.grounds.over(adds)),
                folder: folder.clone(),
                began,
            }));
        }
        Err(self.picture.again(&of).not)
    }
}
