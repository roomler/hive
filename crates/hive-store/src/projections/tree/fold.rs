//! The fold of the tree and of the projections beside it: the groups of runs that ended past the
//! hold leave memory, and come back from the log ([`crate::log::fold`]).
//!
//! # A group
//!
//! The tree names the groups ([`Tree::group`]). A group is the least set of runs, agents and
//! sessions that the tree links:
//!
//! - a run with every run absorbed into it and the run that absorbed it (`absorbed_runs`), the
//!   agents whose start or whose end names it, the session that the ingest opened it around, and
//!   every session that the envelope of an event names with it (`sessions_in`), so that a session
//!   whose start, or whose agent's start, never comes folds with its run;
//! - an agent with its run, the runs that its end names (`ends_in` read the other way), its parent
//!   and its children, the agents that it absorbed and the agent that absorbed it, and the
//!   sessions whose start names it or that stand under it;
//! - a session with the agent that its start names and the agent that it stands under, the runs
//!   that the envelopes of its events name, the session that it continues and those that continue
//!   it (`joins`), and the run that Hive opened around it; and, for the id of its harness and for
//!   each id that its lineage waits on (`wants`), every session that states that id or waits on
//!   it.
//!
//! It is named by the least of its runs that no other absorbed. Its keys hold the ids of the
//! harness that its sessions state and those that their lineages wait on. Every session that
//! states or waits on one id is of one group, so a key of an id finds the group of them all.
//!
//! # What a folded group leaves to what stands
//!
//! Every answer of the tree about a run, an agent or a session reads the facts of its own group
//! and nothing of another, but for these, each of which is kept or brought back:
//!
//! - **The place of a workspace** is shown by the earliest start of a session in it. The places
//!   keep the earliest start of the sessions that folded at each workspace
//!   ([`super::places::Places::fold_start`]), so a place shows as before. Kept: one start for each
//!   workspace, which is the world.
//! - **The session of an id of a harness** ([`Tree::session_of`]) is the first to start of the
//!   sessions that state it, and a lineage joins a session to such a session, or waits on one.
//!   Every session that states or waits on one id is of one group, so a group that stands holds
//!   them all, and an id is held in memory or found in the rows of folded groups, never both: the
//!   framework skips a key that memory holds, and no folded group of it stays behind. A later
//!   event that states the id, or whose lineage names it, names a key of the folded group
//!   ([`Tree::named`]), and the hub, or the net of the catch-up on every path that folds
//!   (`Parted::names`), brings back every group that the key finds before the event is taken.
//!   So does a late start, for each id that the lineage of its session names, and a start of an
//!   agent for its parent. One case is left: the net names the keys of an event once, before the
//!   groups that it brings back stand. So on a path without the hub, the start of a session whose
//!   report folded with its run before that start came brings that group back, but not the group
//!   that its lineage waits on.
//! - **The last report of each node**, which says whether a session that has not ended is lost,
//!   is the world: [`Activity`] keeps it whatever folds.
//! - **The records of the workspaces** are the world, and the places keep them. The place that
//!   the record of a folded session shows is a read of the world, which a later record of its
//!   workspace changes, so its row is finished at the read.
//! - **The answers to a needs-you item** are kept by the item, since an answer moves the session
//!   of its question whatever session its own envelope names. [`Activity`] also keeps each by the
//!   session that its envelope names, or else by its run, and it folds and comes back with that
//!   group.
//!
//! Beyond these, an answer reads its own group: the address of an agent is given among the agents
//! of its run, the close of a run that Hive opened reads the sessions of its run, the name of a run
//! is the store's (`Reader::run_named`), and a decision and the moves of a session are kept by its
//! session. What the answers of the API read beyond the tree, the accounts named by the placements
//! of folded sessions and the nodes and harnesses of their records, the rows of the sessions hold,
//! and what of it reads the world is finished at the read.
//!
//! # What an answer names
//!
//! An answer or an expiry of a needs-you item names the run, the agent and the session of its item
//! in its envelope, as the `permission` golden log does, so that it folds and comes back with the
//! group of its item. One whose envelope names neither a session nor a run is kept by its item
//! alone. It goes when the session that asked its item as a question folds, and it does not come
//! back with that group. One whose item no question in memory asks, as an answer to an item of no
//! run such as a limit, moves nothing that stands and is of no group. The end of every fold
//! forgets it (`Activity::forget_loose`, by `Parted::folded`), whether or not a group folds, so
//! it goes also in an installation where nothing runs. The daemon writes an answer after the raise that it fits, so
//! its question does not come later: an answer that a log holds before its question, with a fold
//! between the two, no longer moves the session of that question.
//! The sessions that miss a start ([`Activity::unstarted`]) are those of the groups that stand.
//!
//! # When a group has ended
//!
//! A group has ended where every run of it that no other absorbed holds an end in its record, and
//! every session of it whose start the tree holds holds an end that stands. Its hold runs from the
//! latest of those ends, of the ends of its agents and of its sessions whose start never came, and
//! of the last time that each session went on. A run whose session has no end stands, since its
//! state is judged at the time of each answer.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::session::ReportOn;
use hive_core::event::{Data, Event, ReadEvent};
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::time::Timestamp;

use super::activity::{Activity, Part};
use super::decisions::Decisions;
use super::{Sort, Tree, drop_from};
use crate::contract::Stored;
use crate::log::fold::{Group, Key, Parted};

impl Tree {
    /// The group of a run, as the module doc says: `None` where the tree holds nothing of the run.
    pub fn group(&self, run: RunId) -> Option<Group> {
        self.holds_run(run).then(|| self.closure(run))
    }

    /// How many entries the tree holds: each entry of each of its maps, each member of each set
    /// that a map holds, and the entries of the places. A test holds what stays in memory by it.
    pub fn held(&self) -> usize {
        fn sets<K, T>(map: &BTreeMap<K, BTreeSet<T>>) -> usize {
            map.values().map(BTreeSet::len).sum::<usize>() + map.len()
        }
        let harness: usize = self.by_harness.0.values().map(sets).sum();
        let reports: usize = self.reports.0.values().map(BTreeMap::len).sum();
        let placed: usize = self.placed.0.values().map(BTreeMap::len).sum();
        let run_ends: usize = self.run_ends.0.values().map(BTreeMap::len).sum();
        self.runs.len()
            + run_ends
            + self.agent_starts.len()
            + self.agent_ends.len()
            + self.session_starts.len()
            + self.session_ends.len()
            + self.launched.len()
            + reports
            + placed
            + self.resumed.len()
            + self.went_on.len()
            + sets(&self.named_in)
            + sets(&self.children)
            + sets(&self.ends_in)
            + sets(&self.ended_in)
            + sets(&self.sessions_in)
            + sets(&self.in_runs)
            + sets(&self.own)
            + harness
            + self.opened.len()
            + sets(&self.wants)
            + sets(&self.named_at)
            + self.joins.len()
            + sets(&self.joined_by)
            + self.stands.len()
            + self.absorbed.len()
            + sets(&self.absorbed_into)
            + self.absorbed_runs.len()
            + sets(&self.absorbed_from)
            + self.shown.len()
            + self.agents.len()
            + self.sessions.len()
            + sets(&self.of_run)
            + sets(&self.of_agent)
            + self.numbers.len()
            + self.world()
    }

    /// How many entries the tree holds of the world, which stays whatever folds: the places, and
    /// the harnesses that a start named.
    pub fn world(&self) -> usize {
        self.places.held() + self.harnesses.len()
    }

    /// The keys that an event names, by which the hub and the net of the catch-up
    /// (`Parted::names`) find a folded group to bring back before the event is taken: the run, the
    /// agent and the session of its envelope, the parent that an `agent.started` names, the
    /// session that a `session.launched` continues, the id of the harness that a start states, and
    /// each id that the lineage of a report names. A start also names each id of the lineage that
    /// memory holds of its session, under its harness, since its session waits on those ids from
    /// its start on. The ids of a lineage of a report are those of the harness of its session,
    /// where memory holds its start, and are named under each harness that a start named
    /// otherwise: on a path without the hub, the net takes the keys of a report on a folded
    /// session before the group that holds its start comes back. The id of an end is that of a
    /// prompt and names no session.
    pub fn named(&self, event: &Event) -> Vec<Key> {
        let mut keys: Vec<Key> = [
            event.run.map(Key::Run),
            event.agent.map(Key::Agent),
            event.session.map(Key::Session),
        ]
        .into_iter()
        .flatten()
        .collect();
        match &event.data {
            Data::SessionStarted(started) => {
                keys.extend(
                    (started.harness_id.clone())
                        .map(|harness_id| Key::Harness(started.harness.clone(), harness_id)),
                );
                let lineage = event.session.and_then(|session| self.lineage(session));
                for derivation in lineage.into_iter().flatten() {
                    keys.push(Key::Harness(
                        started.harness.clone(),
                        derivation.session.clone(),
                    ));
                }
            }
            Data::AgentStarted(started) => keys.extend(started.parent.map(Key::Agent)),
            Data::SessionLaunched(launched) => keys.extend(launched.continues.map(Key::Session)),
            Data::SessionReported(reported) => {
                let ReportOn::Started { derived_from, .. } = &reported.on;
                let own = event
                    .session
                    .and_then(|session| self.session_starts.get(&session));
                let harnesses: Vec<&HarnessName> = match own {
                    Some((_, start)) => vec![&start.harness],
                    None => self.harnesses.iter().collect(),
                };
                for derivation in derived_from.iter().flatten() {
                    keys.extend(harnesses.iter().map(|harness| {
                        Key::Harness((*harness).clone(), derivation.session.clone())
                    }));
                }
            }
            _ => {}
        }
        keys.sort();
        keys.dedup();
        keys
    }

    /// Whether the tree holds a fact of a run, or names it.
    fn holds_run(&self, run: RunId) -> bool {
        self.runs.contains_key(&run)
            || self.run_ends.contains_key(&run)
            || self.named_in.contains_key(&run)
            || self.ends_in.contains_key(&run)
            || self.sessions_in.contains_key(&run)
            || self.absorbed_runs.contains_key(&run)
            || self.absorbed_from.contains_key(&run)
            || self.of_run.contains_key(&run)
    }

    /// The group that a run is of, from the links of the module doc.
    fn closure(&self, run: RunId) -> Group {
        let mut group = Group::of(run);
        group.runs.clear();
        let mut runs = vec![run];
        let mut agents = Vec::new();
        let mut sessions = Vec::new();
        loop {
            if let Some(run) = runs.pop() {
                if !group.runs.insert(run) {
                    continue;
                }
                runs.extend(self.absorbed_runs.get(&run).copied());
                runs.extend(self.absorbed_from.get(&run).into_iter().flatten().copied());
                for named in [&self.named_in, &self.ends_in, &self.of_run] {
                    agents.extend(named.get(&run).into_iter().flatten().copied());
                }
                sessions.extend(self.opened.get(&run).copied());
                sessions.extend(self.sessions_in.get(&run).into_iter().flatten().copied());
            } else if let Some(agent) = agents.pop() {
                if !group.agents.insert(agent) {
                    continue;
                }
                if let Some((_, fields)) = self.agent_starts.get(&agent) {
                    runs.push(fields.run);
                    agents.extend(fields.parent);
                }
                if let Some(node) = self.agents.get(&agent) {
                    runs.push(node.agent.run);
                    agents.extend(node.agent.parent);
                }
                runs.extend(self.ended_in.get(&agent).into_iter().flatten().copied());
                agents.extend(self.absorbed.get(&agent).copied());
                for linked in [&self.children, &self.absorbed_into] {
                    agents.extend(linked.get(&agent).into_iter().flatten().copied());
                }
                for of in [&self.own, &self.of_agent] {
                    sessions.extend(of.get(&agent).into_iter().flatten().map(|(_, s)| *s));
                }
            } else if let Some(session) = sessions.pop() {
                if !group.sessions.insert(session) {
                    continue;
                }
                self.link_session(session, &mut group, &mut runs, &mut agents, &mut sessions);
            } else {
                break;
            }
        }
        group.run = group
            .runs
            .iter()
            .copied()
            .filter(|run| self.run_as(*run) == *run)
            .min()
            .unwrap_or(run);
        group
    }

    /// What a session of a group links to it, as [`Tree::closure`] walks it.
    fn link_session(
        &self,
        session: SessionId,
        group: &mut Group,
        runs: &mut Vec<RunId>,
        agents: &mut Vec<AgentId>,
        sessions: &mut Vec<SessionId>,
    ) {
        if let Some((_, start)) = self.session_starts.get(&session) {
            agents.push(start.agent);
            let mut ids = self.wants_of(session);
            ids.extend(
                (start.harness_id.clone()).map(|harness_id| (start.harness.clone(), harness_id)),
            );
            for (harness, harness_id) in ids {
                let stating = self
                    .by_harness
                    .get(&harness)
                    .and_then(|ids| ids.get(&harness_id));
                sessions.extend(stating.into_iter().flatten().map(|(_, s)| *s));
                let key = (harness, harness_id);
                sessions.extend(self.wants.get(&key).into_iter().flatten().copied());
                group.harness.insert(key);
            }
        }
        agents.extend(self.stands.get(&session).map(|(_, agent)| *agent));
        runs.extend(self.in_runs.get(&session).into_iter().flatten().copied());
        sessions.extend(self.joins.get(&session).copied());
        sessions.extend(self.joined_by.get(&session).into_iter().flatten().copied());
        let around = RunId::derived(session);
        if self.opened.get(&around) == Some(&session) && self.holds_run(around) {
            runs.push(around);
        }
    }

    /// Whether a group ended before a time, as the module doc says.
    fn ended_before(&self, group: &Group, before: Timestamp) -> bool {
        let mut latest = Timestamp::MIN;
        for run in &group.runs {
            if self.run_as(*run) != *run {
                continue;
            }
            let Some(end) = self.shown.get(run).and_then(|record| record.end.as_ref()) else {
                return false;
            };
            latest = latest.max(end.at);
        }
        for agent in &group.agents {
            if let Some(end) = self.agents.get(agent).and_then(|n| n.agent.end.as_ref()) {
                latest = latest.max(end.at);
            }
        }
        for session in &group.sessions {
            if let Some(went_on) = self.went_on.get(session) {
                latest = latest.max(*went_on);
            }
            if self.session_starts.contains_key(session) {
                let Some((_, end)) = self.standing_end(*session) else {
                    return false;
                };
                latest = latest.max(end.at);
            } else {
                let ends = [Sort::Known, Sort::Lost]
                    .into_iter()
                    .filter_map(|sort| self.session_ends.get(&(*session, sort)));
                latest = ends.fold(latest, |latest, ((at, _), _)| latest.max(*at));
            }
        }
        latest < before
    }

    /// Forgets a session of a group, and drops it from what names it.
    fn forget_session(&mut self, session: SessionId) {
        for key in self.wants_of(session) {
            drop_from(&mut self.wants, key, &session);
        }
        if let Some(((at, _), start)) = self.session_starts.remove(&session) {
            let workspace = start.placement.workspace();
            self.places.fold_start(workspace, at, session);
            drop_from(&mut self.named_at, workspace, &session);
            drop_from(&mut self.own, start.agent, &(at, session));
            if let Some(harness_id) = start.harness_id
                && let Some(ids) = self.by_harness.get_mut(&start.harness)
            {
                drop_from(ids, harness_id, &(at, session));
                if ids.is_empty() {
                    self.by_harness.remove(&start.harness);
                }
            }
        }
        for placement in self
            .placed
            .remove(&session)
            .into_iter()
            .flat_map(|p| p.into_values())
        {
            drop_from(&mut self.named_at, placement.workspace(), &session);
        }
        for sort in [Sort::Known, Sort::Lost] {
            self.session_ends.remove(&(session, sort));
        }
        self.launched.remove(&session);
        self.reports.remove(&session);
        self.resumed.remove(&session);
        self.went_on.remove(&session);
        let around = RunId::derived(session);
        if self.opened.get(&around) == Some(&session) {
            self.opened.remove(&around);
        }
        self.numbers.keep(around, None);
        for run in self.in_runs.remove(&session).into_iter().flatten() {
            drop_from(&mut self.sessions_in, run, &session);
        }
        if let Some(join) = self.joins.remove(&session) {
            drop_from(&mut self.joined_by, join, &session);
        }
        self.joined_by.remove(&session);
        if let Some((at, agent)) = self.stands.remove(&session) {
            drop_from(&mut self.of_agent, agent, &(at, session));
        }
        self.sessions.remove(&session);
    }

    /// Forgets an agent of a group, and drops it from what names it.
    fn forget_agent(&mut self, agent: AgentId) {
        if let Some((_, fields)) = self.agent_starts.remove(&agent) {
            drop_from(&mut self.named_in, fields.run, &agent);
            if let Some(parent) = fields.parent {
                drop_from(&mut self.children, parent, &agent);
            }
        }
        self.agent_ends.remove(&agent);
        for run in self.ended_in.remove(&agent).into_iter().flatten() {
            drop_from(&mut self.ends_in, run, &agent);
        }
        self.children.remove(&agent);
        self.own.remove(&agent);
        if let Some(into) = self.absorbed.remove(&agent) {
            drop_from(&mut self.absorbed_into, into, &agent);
        }
        self.absorbed_into.remove(&agent);
        if let Some(node) = self.agents.remove(&agent) {
            drop_from(&mut self.of_run, node.agent.run, &agent);
        }
        self.of_agent.remove(&agent);
    }

    /// Forgets a run of a group, and drops it from what names it.
    fn forget_run(&mut self, run: RunId) {
        self.runs.remove(&run);
        self.run_ends.remove(&run);
        self.named_in.remove(&run);
        for agent in self.ends_in.remove(&run).into_iter().flatten() {
            drop_from(&mut self.ended_in, agent, &run);
        }
        for session in self.sessions_in.remove(&run).into_iter().flatten() {
            drop_from(&mut self.in_runs, session, &run);
        }
        if let Some(into) = self.absorbed_runs.remove(&run) {
            drop_from(&mut self.absorbed_from, into, &run);
        }
        self.absorbed_from.remove(&run);
        self.shown.remove(&run);
        self.of_run.remove(&run);
        self.numbers.keep(run, None);
    }
}

impl Parted for Tree {
    /// The groups that ended before `before`, each once, in the order of the runs that name them.
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        let mut seen: BTreeSet<RunId> = BTreeSet::new();
        let mut groups = Vec::new();
        for record in self.shown.values() {
            if record.end.is_none() || seen.contains(&record.id) {
                continue;
            }
            let group = self.closure(record.id);
            seen.extend(group.runs.iter().copied());
            if self.ended_before(&group, before) {
                groups.push(group);
            }
        }
        groups.sort_by_key(|group| group.run);
        groups
    }

    /// Forgets every fact of the group and what the tree made of them, and keeps the earliest
    /// start of its sessions at each workspace. The records of every other group stay as they
    /// are, since none reads a fact of this one.
    fn forget(&mut self, group: &Group) {
        for session in &group.sessions {
            self.forget_session(*session);
        }
        for agent in &group.agents {
            self.forget_agent(*agent);
        }
        for run in &group.runs {
            self.forget_run(*run);
        }
    }

    /// Whether the tree holds a fact of a run, an agent or a session, or a session that states an
    /// id of a harness.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Run(run) => self.holds_run(*run) || self.shown.contains_key(run),
            Key::Agent(agent) => {
                self.agent_starts.contains_key(agent)
                    || self.agent_ends.contains_key(agent)
                    || self.agents.contains_key(agent)
                    || self.own.contains_key(agent)
            }
            Key::Session(session) => {
                self.session_starts.contains_key(session)
                    || [Sort::Known, Sort::Lost]
                        .iter()
                        .any(|sort| self.session_ends.contains_key(&(*session, *sort)))
                    || self.launched.contains_key(session)
                    || self.reports.contains_key(session)
                    || self.placed.contains_key(session)
                    || self.resumed.contains_key(session)
                    || self.went_on.contains_key(session)
                    || self.stands.contains_key(session)
                    || self.in_runs.contains_key(session)
            }
            Key::Harness(harness, harness_id) => {
                self.by_harness
                    .get(harness)
                    .is_some_and(|ids| ids.contains_key(harness_id))
                    || self
                        .wants
                        .contains_key(&(harness.clone(), harness_id.clone()))
            }
            Key::Event(_) => false,
        }
    }

    /// What an event names, as [`Tree::named`] gives it, so that the net of the catch-up brings a
    /// folded group back on every path that folds, with or without the hub.
    fn names(&self, event: &Stored) -> Vec<Key> {
        match &event.event {
            ReadEvent::Read(event) => self.named(event),
            _ => Vec::new(),
        }
    }
}

impl Parted for Activity {
    /// Forgets the moves of each session of the group, the questions asked in it with their
    /// answers, that it was named and started, and each answer whose envelope names a session or
    /// a run of the group. The last report of each node stays.
    fn forget(&mut self, group: &Group) {
        for session in &group.sessions {
            self.forget_session(*session);
            self.forget_answers(Part::Session(*session));
        }
        for run in &group.runs {
            self.forget_answers(Part::Run(*run));
        }
    }

    /// Forgets at the end of every fold each answer of no group whose item no question in memory
    /// asks, whether or not a group folded.
    fn folded(&mut self) {
        self.forget_loose();
    }

    /// Whether it holds a move of a session, that an event named it, or an answer whose envelope
    /// names the session or the run.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Session(session) => self.holds_session(*session),
            Key::Run(run) => self.holds_run(*run),
            _ => false,
        }
    }
}

impl Parted for Decisions {
    /// Forgets every decision for a session of the group.
    fn forget(&mut self, group: &Group) {
        self.forget_sessions(&group.sessions);
    }

    /// Whether it holds the decision of an event. It says nothing of a session: the tree does.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Event(id) => self.get(*id).is_some(),
            _ => false,
        }
    }
}
