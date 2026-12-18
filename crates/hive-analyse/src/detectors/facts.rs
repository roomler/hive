//! What a detector reads of one run.
//!
//! The projections are the daemon's own, rebuilt from the same log, so a detector counts what the
//! cards count. Two facts come through a seam: what the shadow rules of the router would have cost
//! (`hive-router`, block B19), which [`super::shadow::ShadowMode`] reads from the ledger of shadow
//! mode and the projection of cost, and what a session was given, which
//! [`super::given::GivenReports`] reads from the reports `session.given`. A detector whose seam is
//! empty says nothing.

use hive_core::account::Account;
use hive_core::cost::Money;
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::spine::Run;
use hive_core::time::Timestamp;
use hive_store::projections::cost::Cost;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;

use super::cost::Spent;
use super::index::Index;
use crate::norms::Norms;

/// What a detector reads of one run.
pub struct Facts<'a> {
    /// The run.
    pub run: RunId,
    /// Its project.
    pub project: ProjectId,
    /// The time the facts are taken at: the end of the run, or for a run that has not ended, the
    /// time of its last event ([`at`]). Never the clock.
    pub at: Timestamp,
    /// The tree of runs, agents and sessions.
    pub tree: &'a Tree,
    /// The states of the sessions.
    pub activity: &'a Activity,
    /// The decisions of placements, the shadow ones among them.
    pub decisions: &'a Decisions,
    /// Cost, with the cache clocks.
    pub cost: &'a Cost,
    /// Time.
    pub time: &'a Time,
    /// The listed accounts, as the lines of cost name them.
    pub accounts: &'a [Account],
    /// The norms of the project, as of the end of the run ([`Facts::at`]): of the runs of the
    /// project that ended before it.
    pub norms: &'a Norms,
    /// The events of the run that a detector cites or reads beyond the projections.
    pub index: &'a Index,
    /// What the run spent, read once for the pass from the chains of its sessions.
    pub spent: Spent,
    /// What the shadow rules would have cost ([`super::shadow::ShadowMode`]), `None` where the
    /// pass is given no seam to the router.
    pub shadow: Option<&'a dyn Shadow>,
    /// What each session was given ([`super::given::GivenReports`]), `None` where the pass is
    /// given no seam to the reports of what a session was given.
    pub given: Option<&'a dyn Given>,
}

/// The time the facts of a run are taken at ([`Facts::at`]): the end of the run where its end
/// stands, and otherwise the time of its last event of any kind, or its start where the index holds
/// no later event. It reads no clock, so the facts of one log are taken at one time wherever and
/// whenever a pass reads them, and a pass over a run that has not ended sees what its log holds.
pub fn at(run: &Run, index: &Index) -> Timestamp {
    match &run.end {
        Some(end) => end.at,
        None => index
            .last()
            .map_or(run.started_at, |last| last.max(run.started_at)),
    }
}

/// The cost of a session as it ran, beside its cost at the tier that its shadow decision chose:
/// the sums of `predict::of` of `hive-router` over the requests priced on both sides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Predicted {
    /// The requests priced on both sides.
    pub compared: u64,
    /// Their measured cost.
    pub measured: Money,
    /// Their cost at the decided tier.
    pub predicted: Money,
    /// The requests left out, on either side.
    pub left_out: u64,
}

/// The seam to the shadow rules of the router.
pub trait Shadow {
    /// The prediction for a session that has a shadow decision, `None` for one that has none.
    fn predicted(&self, session: SessionId) -> Option<Predicted>;
}

/// One thing a session was given: a tool, a server of tools or a skill, by the name that the
/// harness reports when it is used.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Gift {
    /// A tool, by its name.
    Tool(String),
    /// A server of tools, by its name.
    Server(String),
    /// A skill, by its name.
    Skill(String),
}

/// The seam to what a session was given.
pub trait Given {
    /// What a session was given, `None` where no event says it.
    fn given(&self, session: SessionId) -> Option<Vec<Gift>>;
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _, rebuild};
    use hive_store::projections::tree::Tree;
    use hive_testkit::golden::samples::Sample;

    use super::*;

    /// The texts of a sample.
    fn texts(sample: Sample) -> Vec<String> {
        sample.read().expect("the sample reads").texts
    }

    /// The first run of a log, and its index.
    fn of(texts: Vec<String>) -> (Run, Index) {
        let at = Timestamp::from_unix_millis(0).expect("a time");
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [5; 10])));
        store.append(texts).expect("the store in memory appends");
        let mut tree = Tree::default();
        rebuild(&mut tree, &store.reader()).expect("the store in memory reads");
        let run = tree.runs()[0].clone();
        let index = Index::read(&tree, run.id, &store.reader()).expect("the store in memory reads");
        (run, index)
    }

    #[test]
    fn the_facts_are_taken_at_the_end_of_the_run_or_at_its_last_event() {
        let (ended, index) = of(texts(Sample::NightlyImport));
        let end = ended.end.as_ref().expect("the run of nightly-import ends");
        assert_eq!(at(&ended, &index), end.at, "a run that ended: its end");

        let (going, index) = of(texts(Sample::Cache));
        assert_eq!(going.end, None, "the run of cache has not ended");
        let last = index.last().expect("the run has events");
        assert!(last > going.started_at);
        assert_eq!(
            at(&going, &index),
            last,
            "a run that goes on: its last event"
        );
        assert_eq!(
            at(&going, &Index::default()),
            going.started_at,
            "a run with no event in the index: its start"
        );

        // The run of cache ended by the person between its two turns: the end stands, as the end
        // of a run that Hive made does, though its session goes on after it.
        let mut stopped = texts(Sample::Cache);
        let node = stopped
            .iter()
            .find_map(|text| Some(&text[text.find("\"node\":\"")? + 8..][..36]))
            .expect("a text names its node")
            .to_owned();
        stopped.push(format!(
            concat!(
                r#"{{"id":"01b90620-0000-7000-8000-0000000b2001","at":"2030-01-09T10:05:00.000Z","#,
                r#""node":"{node}","source":"hive","run":"{run}","agent":null,"session":null,"#,
                r#""turn":null,"actor":null,"kind":"run.ended","version":1,"#,
                r#""data":{{"outcome":"met"}}}}"#,
            ),
            node = node,
            run = going.id,
        ));
        let (stopped, index) = of(stopped);
        let end = stopped.end.as_ref().expect("the end of the run stands");
        assert!(index.last() > Some(end.at), "events after the end");
        assert_eq!(
            at(&stopped, &index),
            end.at,
            "a run that ended: its end, not its last event"
        );
    }
}
