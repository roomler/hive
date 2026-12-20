//! The run tree as the readings of cost, cache, limits and time read it.
//!
//! The projections of this block keep what the requests, the tool calls and the readings of
//! limits say, by session, and none of the tree. A reading joins them to the tree of the moment:
//! where a session counts, under which agent an event of it counts, and the placement that each
//! request ran with. So a request whose session, agent or run has not started yet waits, and is
//! counted from the reading after their starts came (the decision of the person of 2026-12-08 on
//! ticket #10), with nothing kept by the order in which the events came.
//!
//! The projections keep their sums by the ids that the events state: the session and the agent of
//! each envelope, the account as a reading names it. A reading folds them into the tree of the
//! moment, and this module is the one place where it does:
//!
//! - **Before block B09 is merged** a [`Spine`] is made from the tree of B07 in one pass over its
//!   runs, their agents and their sessions.
//! - **At the join with B09** it reads the tree's own lookups, which follow its joins: the run and
//!   the agent of a session through `Tree::run_and_agent`, and the agent that an envelope's agent
//!   was absorbed into through `Tree::joined`. An agent or a run that another absorbed stands in no
//!   list, and its sessions stand under the agent that it joined, so the sums of a session that
//!   the harness continued under a new id fold into the agent and the run that it continues. The
//!   workspace of a placement is the workspace of its place (`Tree::place`), so two spellings of
//!   one folder make one line.
//!
//! The ingest writes the start of a run and of its root agent before every other event of the run
//! (K9 of B09), so a request whose run has not started waits only where the store took its events
//! out of order, and a request whose session has not started waits until its start comes.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::placement::Placement;
use hive_core::spine::{Agent, AgentEnd, Run, Session};
use hive_core::time::Timestamp;

use super::Point;
use crate::projections::tree::Tree;

/// Where a session counts: started, under an agent whose run started.
#[derive(Clone, Copy, Debug)]
pub struct Counted<'t> {
    /// The run of its agent.
    pub run: &'t Run,
    /// Its agent.
    pub agent: &'t Agent,
    /// Its record.
    pub session: &'t Session,
}

/// The run tree of one reading.
#[derive(Debug)]
pub struct Spine<'t> {
    tree: &'t Tree,
    /// Each session that counts.
    sessions: BTreeMap<SessionId, Counted<'t>>,
    /// Each agent whose run started, with that run.
    agents: BTreeMap<AgentId, (&'t Agent, &'t Run)>,
    /// The sessions that count, by the agent that the record of each names: the sessions in which
    /// an event whose envelope names no agent whose run started counts under that agent
    /// ([`Spine::counts_under`]).
    of_agent: BTreeMap<AgentId, Vec<SessionId>>,
}

impl<'t> Spine<'t> {
    /// The spine of the tree as it stands.
    pub fn of(tree: &'t Tree) -> Self {
        Self::over(tree, tree.runs())
    }

    /// The spine of the runs `runs` alone, as [`Spine::of`] holds them: what a reading of a few
    /// runs needs, as a step of the fold reads the groups that it folds, at the cost of those runs
    /// and not of the whole tree. A run that has not started, or that another absorbed, is none of
    /// `Tree::runs`, and adds nothing. Where the runs given are whole groups of the tree
    /// (`Tree::group`), whose events name no run, agent or session of another group, it says of
    /// their sessions and their agents what the spine of the whole tree says of them.
    ///
    /// The narrowing holds for what the spine itself gathers: [`Spine::session`],
    /// [`Spine::counts_under`], [`Spine::agent`], [`Spine::sessions_named`],
    /// [`Spine::placements`] and [`Spine::counted`] know only the runs given. The lookups that
    /// go to the tree still answer from the whole of it: [`Spine::runs`], [`Spine::run`],
    /// [`Spine::sessions_of`], [`Spine::agents_of`], [`Spine::started_at`], [`Spine::end`] and
    /// [`Spine::quiet_since`].
    pub fn of_runs(tree: &'t Tree, runs: &BTreeSet<RunId>) -> Self {
        let mut given: Vec<&'t Run> = (runs.iter())
            .filter_map(|id| tree.run(*id).filter(|run| run.id == *id))
            .collect();
        // In the order of `Tree::runs`, newest first, as the spine of the whole tree takes them.
        given.sort_by_key(|run| core::cmp::Reverse((run.started_at, run.id)));
        Self::over(tree, given)
    }

    /// The spine over `runs` of `tree`, in their order.
    fn over(tree: &'t Tree, runs: Vec<&'t Run>) -> Self {
        let mut sessions = BTreeMap::new();
        let mut agents = BTreeMap::new();
        for run in runs {
            for node in tree.agents(run.id) {
                agents.insert(node.agent.id, (&node.agent, run));
                for session in tree.sessions(node.agent.id) {
                    sessions.insert(
                        session.id,
                        Counted {
                            run,
                            agent: &node.agent,
                            session,
                        },
                    );
                }
            }
        }
        let mut of_agent: BTreeMap<AgentId, Vec<SessionId>> = BTreeMap::new();
        for (id, counted) in &sessions {
            of_agent.entry(counted.session.agent).or_default().push(*id);
        }
        Self {
            tree,
            sessions,
            agents,
            of_agent,
        }
    }

    /// Where a session counts, or `None` while its start, the start of its agent or the start of
    /// its run has not come.
    pub fn session(&self, session: SessionId) -> Option<Counted<'t>> {
        self.sessions.get(&session).copied()
    }

    /// The agent that an event of a session counts under: the agent of its envelope where that
    /// agent's run started, as an agent hosted in the session of another does, and the agent of
    /// the session otherwise. `None` where the session does not count. At the join with B09 the
    /// agent of the envelope is first folded through `Tree::joined`.
    pub fn counts_under(&self, envelope: Option<AgentId>, session: SessionId) -> Option<AgentId> {
        let counted = self.session(session)?;
        Some(
            envelope
                .filter(|agent| self.agents.contains_key(agent))
                .unwrap_or(counted.session.agent),
        )
    }

    /// An agent whose run started, with that run.
    pub fn agent(&self, agent: AgentId) -> Option<(&'t Agent, &'t Run)> {
        self.agents.get(&agent).copied()
    }

    /// The sessions that count whose record names an agent, by id: those in which an event counts
    /// under it where its envelope names no agent whose run started.
    pub fn sessions_named(&self, agent: AgentId) -> &[SessionId] {
        self.of_agent.get(&agent).map_or(&[], Vec::as_slice)
    }

    /// The placements that a session ran with, in order, each from the point of the session's
    /// events at which it took effect, the first from the start.
    ///
    /// The record of a session holds one placement: the one observed at its start in the tree of
    /// B07, and in the tree of B09 the last enforced decision, or a later resume that names one,
    /// else the one observed. So every request of a session counts under the placement of its
    /// record, which equals the reading of the test kit on every golden log, since none changes
    /// the placement of a session after its first request. Where the person takes open point 2 of
    /// the design, B09 adds `Tree::placements`, the placement of the record at each point, and this
    /// reads it, so that a request counts under the placement it ran with.
    pub fn placements(&self, session: SessionId) -> Vec<(Option<Point>, Placement)> {
        self.session(session)
            .map(|counted| vec![(None, counted.session.placement.clone())])
            .unwrap_or_default()
    }

    /// The start of an agent as its card counts it, from the tree.
    pub fn started_at(&self, agent: AgentId) -> Option<Timestamp> {
        self.tree.started_at(agent)
    }

    /// The end of an agent as its card counts it, from the tree.
    pub fn end(&self, agent: AgentId) -> Option<AgentEnd> {
        self.tree.end(agent)
    }

    /// The sessions of an agent, by generation.
    pub fn sessions_of(&self, agent: AgentId) -> Vec<&'t Session> {
        self.tree.sessions(agent)
    }

    /// The agents of a run whose start came, in the order of the tree.
    pub fn agents_of(&self, run: RunId) -> Vec<&'t Agent> {
        self.tree
            .agents(run)
            .into_iter()
            .map(|node| &node.agent)
            .collect()
    }

    /// The runs, newest first.
    pub fn runs(&self) -> Vec<&'t Run> {
        let runs = self.tree.runs();
        read(runs.len());
        runs
    }

    /// One of [`Spine::runs`] by its id: `None` for a run whose start has not come, and for a run
    /// that another absorbed, which that list leaves out. It is a lookup in the tree, so a reading
    /// of one run reads no other.
    pub fn run(&self, run: RunId) -> Option<&'t Run> {
        read(1);
        self.tree.run(run).filter(|record| record.id == run)
    }

    /// Where a run that Hive opened around a session started by hand went quiet: the `since` of
    /// `Tree::quiet`, the one rule of the tree, which says for which runs and from when.
    pub fn quiet_since(&self, run: RunId) -> Option<Timestamp> {
        self.tree.quiet(run).map(|quiet| quiet.since)
    }

    /// Every session that counts, by id.
    pub fn counted(&self) -> impl Iterator<Item = (&SessionId, &Counted<'t>)> {
        self.sessions.iter()
    }
}

// The records of runs that the spine gives out, counted for the tests alone, which hold that a
// reading of one run, as the card of each run of a list reads it, reads no other run.
#[cfg(test)]
thread_local! {
    static READ: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// Counts records of runs given out, for the tests.
#[cfg(test)]
fn read(count: usize) {
    READ.with(|read| read.set(read.get() + u64::try_from(count).unwrap_or(u64::MAX)));
}

/// Counts nothing outside the tests.
#[cfg(not(test))]
fn read(_count: usize) {}

/// The records of runs that the spines of this thread gave out since the last call, for the tests.
#[cfg(test)]
pub(crate) fn runs_read() -> u64 {
    READ.with(|read| read.replace(0))
}
