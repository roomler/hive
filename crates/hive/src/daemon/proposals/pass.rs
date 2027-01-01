//! The pass that records what the optimizer proposes (`docs/concepts/optimizer.md`), in two steps.
//!
//! - [`Prepared::of`] makes the proposals of a look: it plans a change for each fault of the two kinds that
//!   Hive mends, leaves out what the person rejected and what waits for them already, and holds each change
//!   against its file and its repository. It asks git and reads files, so it runs on a thread that may
//!   block. It writes nothing.
//! - [`Prepared::events`] makes the events of those proposals and puts their words and their diffs into the
//!   store. It is the part of the pass for the writer of the store, and reads no file.
//!
//! A change that cannot be offered, as one of a file that somebody is editing, is told with why, and a later
//! pass proposes it.

use hive_analyse::optimizer::measure::{Load, saving};
use hive_analyse::optimizer::{Fault, Layer, Owner, find};
use hive_analyse::proposals::accept::{self, Offered};
use hive_analyse::proposals::kept::Proposals;
use hive_analyse::proposals::own;
use hive_analyse::proposals::plan::plan_without;
use hive_analyse::proposals::record::{Made, NotRecorded, Proposed, events};
use hive_core::body::BodyRef;
use hive_core::clock::Draw;
use hive_core::cost::Money;
use hive_core::event::Event;
use hive_core::id::{ExternalId, ProjectId};
use hive_registry::problem::printable;
use hive_store::contract::{BlobError, Passed, Sanitizer, StoreError};

use super::{Around, Looked};

/// One change that can be accepted as it stands.
struct Change {
    /// The layer that it changes, by its place among those that were read.
    layer: usize,
    offered: Offered,
    /// The faults that it mends, by their places among those that were found.
    faults: Vec<usize>,
    saving: Option<Money>,
    repository: Option<ExternalId>,
}

/// The proposals of a pass, before they are in the log.
pub struct Prepared {
    looked: Looked,
    faults: Vec<Fault>,
    changes: Vec<Change>,
    /// What was not looked through or not proposed, each with why.
    pub not: Vec<String>,
}

impl Prepared {
    /// The proposals for what was looked through. `kept` holds those of the log, `read` gives a body of
    /// the store as text, and `loads` are the requests of a day by which a saving is reckoned.
    pub fn of(
        mut looked: Looked,
        around: &Around<'_>,
        kept: &Proposals,
        read: &dyn Fn(&BodyRef) -> Option<String>,
        loads: &[Load],
    ) -> Self {
        let mut not = std::mem::take(&mut looked.not);
        let stands = |project: Option<ProjectId>, path: &str| looked.stands(around, project, path);
        let known = kept.known(read, &stands);
        let opening = looked.opening();
        let faults = find(&opening);
        let mut changes = Vec::new();
        for planned in plan_without(&opening, &faults, &known) {
            let layer = &opening.layers[planned.layer];
            if looked.has_both_ends(planned.layer) {
                not.push(format!(
                    "{}: some of its lines end in CR LF and others in LF, so no change of it is proposed.",
                    named(layer)
                ));
                continue;
            }
            let diff = planned.draft.diff();
            let at = looked.at(layer);
            let offered = match (layer.owner, at, around.harness) {
                (Owner::Project(_), Some(at), _) => {
                    accept::offer(&(around.git)(&at.folder), diff, around.sanitizer)
                }
                (Owner::Person, _, Some(folder)) => own::offer(folder, diff, around.sanitizer),
                _ => continue,
            };
            match offered {
                Ok(offered) => changes.push(Change {
                    // A saving that is too large to count is none that could be shown.
                    saving: saving(&opening, loads, layer.owner, diff.grows()).unwrap_or(None),
                    layer: planned.layer,
                    offered,
                    faults: planned.faults,
                    repository: at.and_then(|at| at.repository.clone()),
                }),
                Err(why) => not.push(format!("{}: {why}.", named(layer))),
            }
        }
        if looked.was_cut_short() {
            let says =
                "Git was asked too much or was too slow, so more may be stale than was found.";
            not.push(says.to_owned());
        }
        Self {
            looked,
            faults,
            changes,
            not,
        }
    }

    /// How many proposals there are.
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// The events of the proposals in their order, and what was not recorded, each with why. `put` gives a
    /// body to the store, and `draws` a draw for each id.
    ///
    /// # Errors
    ///
    /// Where the store did not take a body. Nothing of the pass is to be appended then.
    pub fn events(
        &self,
        made: Made,
        sanitizer: &dyn Sanitizer,
        put: &mut dyn FnMut(Passed) -> Result<BodyRef, BlobError>,
        draws: &mut dyn FnMut() -> Option<Draw>,
    ) -> Result<(Vec<Event>, Vec<String>), StoreError> {
        let opening = self.looked.opening();
        let (mut all, mut not) = (Vec::new(), Vec::new());
        for change in &self.changes {
            let layer = &opening.layers[change.layer];
            let proposed = Proposed {
                opening: &opening,
                faults: change.faults.iter().map(|at| &self.faults[*at]).collect(),
                owner: layer.owner,
                offered: &change.offered,
                saving: change.saving,
                reverts: None,
                repository: change.repository.clone(),
            };
            match events(&proposed, made, sanitizer, put, draws) {
                Ok(events) => all.extend(events),
                Err(NotRecorded::Store(error)) => return Err(StoreError::new(error)),
                Err(why) => not.push(format!("{}: {why}.", named(layer))),
            }
        }
        Ok((all, not))
    }
}

/// A file as the pass names it, by its path and its repository.
fn named(layer: &Layer) -> String {
    let path = printable(&layer.path);
    match (&layer.repository, layer.owner) {
        (Some(name), _) => format!("{path} in the repository {name}"),
        (None, Owner::Person) => format!("your own {path}"),
        (None, _) => path,
    }
}

#[cfg(test)]
mod tests;
