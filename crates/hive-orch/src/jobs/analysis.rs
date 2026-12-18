//! The job `analysis`: the analyser's pass (B20) as a job. In phase 1 the pass runs on the tick of
//! the daemon; this job takes it over where the person switches it on. It wants one timer for
//! each run that has ended and that the analyser has not run on, due when the run ended, standing
//! at the run and keyed by nothing, and when one fires it asks the daemon to run the pass over the
//! run of its place. A run whose end moves has its timer replaced, and one that the analyser has
//! run on has its live timer cancelled as unwanted. A timer that fired at the end of its run is
//! not set again, so a pass that was asked and has not marked its run yet is not asked twice.
//!
//! It reads two projections that the daemon follows: the tree (`hive_store`), for the runs and
//! their ends, and the runs analysed (`hive_analyse`), the markers of the passes. Where the daemon
//! follows either one not, the job wants no timer: it never takes a run for one without a pass
//! because it cannot see the pass.

use hive_analyse::findings::analysed::Analysed;
use hive_core::time::Timestamp;
use hive_store::log::follow::Followers;
use hive_store::projections::tree::Tree;

use super::{Job, ask};
use crate::timers::book::Book;
use crate::timers::drive::{Ask, Run};
use crate::timers::plan::{Firing, Want, Wish};
use crate::timers::record::{JobName, Place};

/// The name of the job.
pub const NAME: &str = "analysis";

/// The job `analysis`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Analysis;

impl Analysis {
    /// A timer for each run that has ended and that the analyser has not run on, due at its end,
    /// in the order of the ids of the runs.
    pub fn wishes(seen: &Followers) -> Vec<Wish> {
        let (Some(tree), Some(analysed)) = (seen.get::<Tree>(), seen.get::<Analysed>()) else {
            return Vec::new();
        };
        let mut wishes: Vec<Wish> = tree
            .runs()
            .into_iter()
            .filter(|run| !analysed.has(run.id))
            .filter_map(|run| {
                Some(Wish {
                    place: Place {
                        run: Some(run.id),
                        agent: None,
                        session: None,
                    },
                    key: None,
                    due: run.end.as_ref()?.at,
                })
            })
            .collect();
        wishes.sort_unstable_by_key(|wish| wish.place);
        wishes
    }
}

impl Job for Analysis {
    fn name(&self) -> JobName {
        NAME.parse()
            .unwrap_or_else(|_| unreachable!("the name of the job keeps the rule of a name"))
    }

    fn want(&self, book: &Book, seen: &Followers, now: Timestamp) -> Want {
        let _ = (book, now);
        Want::These(Self::wishes(seen))
    }

    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        let _ = (firing, seen, now);
        ask(Ask::Analyse)
    }
}
