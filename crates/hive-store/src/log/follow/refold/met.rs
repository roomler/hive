//! The groups of rows of the mark, written before the pass, whose events the pass has begun to
//! give: which of them it looks at after a page, and no other.
//!
//! The rows of such a group hold every event up to their change. Once the pass has passed that
//! change, the group stands in memory as the log leaves it, and its rows go unless the group ended
//! before the hold by the hub's clock at the call: then it folds later in the pass, once the hold
//! has passed it by the time of the log, and the rows are spared for it. So a group is looked at on
//! the page that passes the change of its rows, and a group that is spared is looked at again only
//! where something changed it: an event that names a key of it, or a group that came back beside it.
//! A look at every spared group after every page made the time of a start grow with the square of
//! the events of a day: where the rows were written long before the hold passed their groups by the
//! time of the log, as of a history that was written in minutes, every group of a day is spared at
//! once.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::RunId;

use crate::log::fold::{Group, Key};

/// The groups met. It grows with what stands, as the projections do.
#[derive(Debug, Default)]
pub(super) struct Met {
    /// The change of the rows of each.
    changes: BTreeMap<RunId, u64>,
    /// Those to look at, once the pass has passed the change.
    looks: BTreeSet<(u64, RunId)>,
    /// The keys of each group that was spared and that nothing changed since.
    spared: BTreeMap<RunId, Vec<Key>>,
    /// The groups spared that each of those keys is of.
    of: BTreeMap<Key, BTreeSet<RunId>>,
    /// Whether every group is looked at after every page, which a test compares the looks with.
    #[cfg(test)]
    pub(super) every: bool,
}

impl Met {
    /// Notes that the pass gave an event of the group `run`, whose rows were written at `change`.
    pub(super) fn meets(&mut self, run: RunId, change: u64) {
        if let std::collections::btree_map::Entry::Vacant(free) = self.changes.entry(run) {
            free.insert(change);
            self.looks.insert((change, run));
        }
    }

    /// Forgets a group whose rows went, or were written or kept by the pass.
    pub(super) fn forgets(&mut self, run: &RunId) {
        if let Some(change) = self.changes.remove(run) {
            self.looks.remove(&(change, *run));
            self.stands_alone(run);
        }
    }

    /// Notes that something came that names a key: the groups spared of that key are looked at
    /// again.
    pub(super) fn touches(&mut self, key: &Key) {
        for run in self.of.get(key).cloned().unwrap_or_default() {
            self.stands_alone(&run);
            if let Some(change) = self.changes.get(&run) {
                self.looks.insert((*change, run));
            }
        }
    }

    /// The groups to look at now that the pass has reached the change `until`, each once.
    pub(super) fn passed(&mut self, until: u64) -> BTreeSet<RunId> {
        #[cfg(test)]
        if self.every {
            let all = self.changes.iter().filter(|(_, change)| **change <= until);
            return all.map(|(run, _)| *run).collect();
        }
        let mut passed = BTreeSet::new();
        while (self.looks.first()).is_some_and(|(change, _)| *change <= until) {
            passed.extend(self.looks.pop_first().map(|(_, run)| run));
        }
        passed
    }

    /// Notes that a group that the pass looked at keeps its rows: it is not looked at again until
    /// one of its keys is named.
    pub(super) fn spares(&mut self, group: &Group) {
        self.stands_alone(&group.run);
        let keys = group.keys();
        for key in &keys {
            self.of.entry(key.clone()).or_default().insert(group.run);
        }
        self.spared.insert(group.run, keys);
    }

    /// Lets go of the keys of a group that was spared.
    fn stands_alone(&mut self, run: &RunId) {
        for key in self.spared.remove(run).unwrap_or_default() {
            if let Some(runs) = self.of.get_mut(&key) {
                runs.remove(run);
                if runs.is_empty() {
                    self.of.remove(&key);
                }
            }
        }
    }

    /// How many groups and keys it holds.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.changes.len() + self.looks.len() + self.spared.len() + self.of.len()
    }
}
