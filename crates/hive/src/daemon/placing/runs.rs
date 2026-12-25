//! The runs as the daemon knows them ([`Runs`]): what stands above one, and as which run one counts.
//!
//! The tree knows a run until it folds, a day after its end, and the starts of the log know it after that
//! ([`Told::run`]). A session that continues another one takes the run that Hive opened around it into the
//! run of that one, by the joins of the tree. So each run is taken as the one that it counts as, for what
//! it spent and for what stands above it: a row of cost that was written before the join names the run of
//! then. The budget that the person set for a run that was taken into another one holds that one as well: a
//! join, which a session says of itself, takes no cap off.
//!
//! No event says a join, so nobody knows one after the fold. Where the run that started one was taken into
//! another run, and both folded while the one that it started goes on, that other run stands above it no
//! longer, nor does its budget.

use std::collections::BTreeSet;

use hive_core::account::Account;
use hive_core::event::EventId;
use hive_core::id::RunId;
use hive_core::time::Timestamp;
use hive_router::budget::{Above, Budget, Place};
use hive_store::projections::cost::day::{Day, Zone};
use hive_store::projections::tree::Tree;

use super::budgets::{Run, Told};

/// The runs of the tree and of the log (the module doc).
#[derive(Clone, Copy, Debug)]
pub struct Runs<'a> {
    /// The runs that stand, with their joins.
    pub tree: &'a Tree,
    /// The start of each run.
    pub told: &'a Told,
}

impl Runs<'_> {
    /// What the start of a run says, or `None` where the log holds none.
    pub fn started(&self, run: RunId) -> Option<Run> {
        let of_tree = self.tree.run(run).map(|run| Run {
            project: run.project,
            at: run.started_at,
            parent: run.parent,
        });
        of_tree.or_else(|| self.told.run(run))
    }

    /// The run that a run counts as.
    pub fn counts_as(&self, run: RunId) -> RunId {
        self.tree.run(run).map_or(run, |shown| shown.id)
    }

    /// The runs that count as a run, without that one.
    pub fn absorbed(&self, run: RunId) -> BTreeSet<RunId> {
        self.tree.runs_absorbed_into(run)
    }

    /// The budgets that commands set, of the places that `holds` takes. The one of a run that was taken
    /// into another one is given at that one, where its work counts.
    pub fn budgets(&self, accounts: &[Account], holds: impl Fn(&Place) -> bool) -> Vec<Budget> {
        let counts = |place: Place| match place {
            Place::Run(run) => Place::Run(self.counts_as(run)),
            Place::Project(_) | Place::Account(_) => place,
        };
        let mut budgets = (self.told).budgets(accounts, |place| holds(&counts(*place)));
        for budget in &mut budgets {
            budget.place = counts(budget.place);
        }
        budgets
    }

    /// The event that says that `budget` was reached, as [`Told::reached`] has it.
    pub fn reached(
        &self,
        budget: &Budget,
        day: Option<Day>,
        around: (&Zone, &[Account]),
    ) -> Option<EventId> {
        let counts = |run| self.counts_as(run);
        self.told.reached(budget, day, around, counts)
    }

    /// The time of the event that is written `now` of the budget of `place`, as [`Told::after`] has it.
    pub fn after(&self, now: Timestamp, place: Place, accounts: &[Account]) -> Timestamp {
        let counts = |run| self.counts_as(run);
        self.told.after(now, place, accounts, counts)
    }

    /// What stands right above a run.
    pub fn above(&self, run: RunId) -> Above {
        let Some(run) = self.started(run) else {
            return Above::Unknown;
        };
        let over = run.parent.map(|over| self.counts_as(over));
        over.map_or(Above::First, Above::Run)
    }

    /// The run that a run counts as, and each above it, the nearest first.
    pub fn line(&self, run: RunId) -> Vec<RunId> {
        hive_router::budget::line(self.counts_as(run), &|run| self.above(run)).0
    }
}
