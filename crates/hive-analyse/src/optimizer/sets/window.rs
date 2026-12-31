//! Reading a log for the sessions that started since a time, without the uses of all those before them.
//!
//! What says who ran and what they were given is a few events for each session, and the count needs those of the
//! whole log: a session of today may belong to a run of long ago. The calls, the loads and the requests are many.
//! They are read from the place on where the first event stands of any run that has the uses of a counted session.
//! The store gives that place for each run, so the order in which the events came says nothing.
//!
//! An event that names no run is read where it stands behind that place. One of a counted session that stood before
//! it would have come before everything else of its run.

use core::num::NonZeroUsize;
use std::collections::BTreeSet;

use hive_core::id::{AgentId, RunId};
use hive_core::time::Timestamp;
use hive_store::contract::{
    Entry, KindOrFamily, Position, Projection as _, ReadError, Reader, Scope, Stored,
};

use super::Sets;

/// What says who ran and what they were given.
pub(super) const STARTS: [&str; 4] = [
    "run.started",
    "agent.started",
    "session.started",
    "session.given",
];

/// What they used and asked.
pub(super) const USES: [&str; 3] = ["tool.called", "skill.loaded", "model_request.completed"];

/// How many events are read at once.
const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("it is not zero");

impl Sets {
    /// The sets of the sessions that started at `since` or later, read from a log. `goes_on` is asked before each
    /// page, and where it says no the count ends with nothing: nobody waits for it any more.
    ///
    /// # Errors
    ///
    /// Where the store does not read, or was compacted meanwhile ([`ReadError::Stale`]): it is counted again then.
    pub fn counted(
        reader: &dyn Reader,
        since: Timestamp,
        goes_on: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Self>, ReadError> {
        let mut sets = Self::since(since);
        let mut places: Vec<Position> = Vec::new();
        let whole = each(reader, &STARTS, None, goes_on, &mut |event| {
            places.push(event.position);
            sets.apply(event);
        })?;
        if !whole {
            return Ok(None);
        }
        let mut first = None;
        for run in sets.runs_counted() {
            if !goes_on() {
                return Ok(None);
            }
            let page = reader.read(&Scope::Run(run), None, NonZeroUsize::MIN)?;
            let at = page.entries.iter().filter_map(Entry::event);
            let at = at.map(|event| event.position.change()).min();
            first = [first, at].into_iter().flatten().min();
        }
        let Some(first) = first else {
            return Ok(Some(sets));
        };
        let before = places.into_iter().filter(|place| place.change() < first);
        let before = before.max_by_key(Position::change);
        let whole = each(reader, &USES, before, goes_on, &mut |event| {
            sets.apply(event);
        })?;
        Ok(whole.then_some(sets))
    }

    /// The runs of the agents whose uses a counted session answers for.
    fn runs_counted(&self) -> BTreeSet<RunId> {
        let started = self.starts.values().filter(|start| start.2 >= self.since);
        let counted: BTreeSet<AgentId> = started.map(|start| start.1).collect();
        let answered = self.agents.iter().filter(|(agent, _)| {
            let under = self.under(**agent);
            counted.contains(agent) || under.is_some_and(|under| counted.contains(&under))
        });
        answered.map(|(_, worker)| worker.run).collect()
    }
}

/// Gives `take` the events of `kinds` after a place, and says whether that was all of them.
fn each(
    reader: &dyn Reader,
    kinds: &[&str],
    mut after: Option<Position>,
    goes_on: &mut dyn FnMut() -> bool,
    take: &mut dyn FnMut(&Stored),
) -> Result<bool, ReadError> {
    let kinds: Vec<KindOrFamily> = kinds
        .iter()
        .filter_map(|kind| Some(KindOrFamily::Kind((*kind).to_owned().try_into().ok()?)))
        .collect();
    while goes_on() {
        let page = reader.of_kinds(&kinds, after.as_ref(), PAGE)?;
        page.entries
            .iter()
            .filter_map(Entry::event)
            .for_each(&mut *take);
        after = page.until.or(after);
        if !page.more {
            return Ok(true);
        }
    }
    Ok(false)
}
