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
//! # A part
//!
//! The group of a durable identity, an agent that works each day, a lead whose workers come over
//! days, or a conversation resumed each day, grows with its life, and one that works each day
//! never ends. So a group is cut at the links by which such an identity grows, and each piece of
//! it that ended past the hold folds as a part of its own while the rest of the group stands
//! (`Tree::parts`):
//!
//! - **A session under an agent** (`Tree::session_part`): a session that stands under an agent
//!   between the first and the latest of its sessions, with what it alone holds, such as the agent
//!   and the run that a session started by hand brought and that the agent it continues absorbed.
//!   It is named by the run of its id ([`RunId::derived`]). The first and the latest session of
//!   each agent stay in memory, and those between fold in the order of their generations: one that
//!   may not fold holds every later one, but a part that came back folds again. A session does not
//!   fold as a part where a worker that stands is hosted in it, where an end of its runs or its
//!   agents could stand again once it folded, or where another agent of its piece holds what parts
//!   of its own left it, which the record of a part does not hold.
//! - **A worker in a run of its own** (`Tree::worker_part`): an agent whose parent is an agent of
//!   the group in another run, with what is of its run, while its parent stands. It is named by the
//!   least of its runs that stand as themselves. The session of its parent that hosts it may fold
//!   as a part once the worker has folded, or in the fold in which the worker folds, after it, and
//!   comes back with the worker: which sessions fold as parts does not depend on whether a fold
//!   came between the end of a worker and the end of its host.
//!
//! A piece folds as a part only where it ended before the time of the fold, each of its agents,
//! runs and sessions is absorbed into or stands under one of its own or what it is cut from, and
//! no session outside it states an id of the harness that one of its sessions states, so the first
//! session of an id stays where it is read (`Tree::may_fold`). The parts fold before the groups,
//! and a group then folds as the rest that its parts leave, once that rest has ended.
//!
//! What the parts leave in memory does not grow with them (`Tree::leave`):
//!
//! - for each agent, how many of its sessions folded as parts, and the latest life and the latest
//!   end among them (`Left`), by which the generations of its later sessions, its life and the end
//!   of its run read as before;
//! - for each session that stands and continues a session that folded, or that came back as a
//!   part, the agent that it stands under, the session that it continues, and its generation where
//!   it came back (`Kept`);
//! - for each run that Hive opened, a floor: the last life of its agents as its sessions folded.
//!   An end of the run before the floor stands no more, since a session of the run showed life
//!   after it, so it is dropped, and the closes that the ingest writes each day for a conversation
//!   resumed each day do not grow with the days.
//!
//! The record of a part ([`Parted::record`]) holds the agent that its session stood under, its
//! generation and the session that it continues; the record of a group that parts folded from
//! holds what they left to it. Either names the session of another group that hosts each of its
//! agents, as a session of a lead hosts a worker in a run of its own. A part that comes back takes
//! back its record and keeps the generation that it folded with, so it is not counted twice. The
//! tree holds a run or an agent by its own facts alone ([`Parted::holds`]), not by what the events
//! of a part add. What an event names leans on the agent that each session it names stands under,
//! and on the agent of the session around which Hive opened each run that it names; and, for
//! its agent and each agent of each run that it names, on the parent of that agent and on the
//! session that hosts it where the record of a part that came back names one
//! ([`Parted::names`]). So a part that comes back brings back, in the next round of the net, the
//! group that it is of, also by an event that names its run alone, such as the close that the
//! ingest writes late, so the run of the part is absorbed again into the run of that group; and a
//! worker brings back the session that hosts it, by which [`Tree::host`] and [`Tree::end`] read,
//! whether the event names the worker or its run alone. A host that the record names goes once
//! its session is back ([`Parted::back_ended`]).
//!
//! Four cases are left. A session that starts late, before sessions of its agent that folded,
//! does not move their generations, so their rows show the generations that they folded with. A
//! session whose workers share its run does not fold as a part, so a conversation whose sessions
//! start such workers still grows. A session in which a worker that stands is hosted waits to fold
//! until the worker ends, and holds the later sessions of its agent with it. A session whose
//! events name the run of another agent, some of whose sessions folded as parts, does not fold as
//! a part while that agent stands, and holds the later sessions of its agent with it.
//!
//! # What a folded group leaves to what stands
//!
//! Every answer of the tree about a run, an agent or a session reads the facts of its own group
//! and nothing of another, but for these, each of which is kept or brought back:
//!
//! - **The place of a workspace** is shown by the earliest start of a session in it. The places
//!   keep the earliest start that the log names at each workspace
//!   ([`super::places::Places::start`]), which no fold takes back, so a place shows as before,
//!   and a session that comes back leaves what a rebuild holds. Kept: one start for each
//!   workspace, which is the world.
//! - **The session of an id of a harness** ([`Tree::session_of`]) is the first to start of the
//!   sessions that state it, and a lineage joins a session to such a session, or waits on one.
//!   Every session that states or waits on one id is of one group, so a group that stands holds
//!   them all, and an id is held in memory or found in the rows of folded groups, never both: the
//!   framework skips a key that memory holds, and no folded group of it stays behind. A part is
//!   the one exception: it folds only where no session outside it states an id that its sessions
//!   state, and a session that stands and waits on such an id keeps the session that it continues
//!   (`Kept`), so its lineage reads as before. A later event that states the id, or whose lineage
//!   names it, names a key of the folded group ([`Tree::named`]), and the hub, or the net of the
//!   catch-up on every path that folds (`Parted::names`), brings back every group that the key
//!   finds before the event is taken. So does a late start, for each id that the lineage of its
//!   session names, and a start of an agent for its parent. The net reads the keys of the event
//!   again once the groups that it brought back stand, so on a path without the hub, an event
//!   that brings back a group whose session's lineage waits on a folded id brings back the group
//!   of that id too.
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
//! state is judged at the time of each answer. A part has ended by the same rule, read over its
//! own runs, agents and sessions; a run of it that the tree holds nothing of, such as the run of
//! the id of its session where Hive opened none around it, has no end to wait for.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::session::ReportOn;
use hive_core::event::{Data, Event, ReadEvent};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::time::Timestamp;

use super::activity::{Activity, Part};
use super::decisions::Decisions;
use super::{Sort, Tree, drop_from};
use crate::contract::{StoreError, Stored};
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
            + self.folded.len()
            + self.kept.len()
            + self.floors.len()
            + self.hosts.len()
            + self.world()
    }

    /// How many entries the tree holds of the world, which stays whatever folds: the places, and
    /// the harnesses that a start named.
    pub fn world(&self) -> usize {
        self.places.held() + self.harnesses.len()
    }

    /// The keys that an event names, by which the hub and the net of the catch-up (`Parted::names`)
    /// find a folded group to bring back before the event is taken: the run, the agent and the
    /// session of its envelope, the parent that an `agent.started` names, the session that a
    /// `session.launched` continues, the id of the harness that a start or a meeting of a session
    /// states, and each id that the lineage of a report names. A start or a meeting also names each
    /// id of the lineage that memory holds of its session, under its harness, since its session
    /// waits on those ids from its start on. The ids of a lineage of a report are those of the
    /// harness of its session, where memory holds its start, and are named under each harness that
    /// a start named otherwise: on a path without the hub, the net takes the keys of a report on a
    /// folded session before the group that holds its start comes back. The id of an end is that of
    /// a prompt and names no session.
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
            // A meeting of a session names what a start of it names: the id of the harness, and
            // the lineage that memory holds of the session.
            Data::SessionMet(met) => {
                keys.push(Key::Harness(met.harness.clone(), met.harness_id.clone()));
                let lineage = event.session.and_then(|session| self.lineage(session));
                for derivation in lineage.into_iter().flatten() {
                    keys.push(Key::Harness(
                        met.harness.clone(),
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
        self.closure_from(run, vec![run], Vec::new())
    }

    /// The group that a session is of, from the same links.
    fn closure_of_session(&self, session: SessionId) -> Group {
        self.closure_from(RunId::derived(session), Vec::new(), vec![session])
    }

    /// The group that the links reach from some runs and sessions, named by `run` where it has no
    /// run of its own.
    fn closure_from(
        &self,
        run: RunId,
        mut runs: Vec<RunId>,
        mut sessions: Vec<SessionId>,
    ) -> Group {
        let mut group = Group::of(run);
        group.runs.clear();
        let mut agents = Vec::new();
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
                // A session that folded as a part, which a session that continues it still names,
                // is of no group in memory.
                if !self.holds(&Key::Session(session)) || !group.sessions.insert(session) {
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

    /// The parts of the group of `run` that ended before `before`, the workers and then the
    /// sessions, each in the order of their runs, and then the rest of the group where it ended
    /// before it: what [`Parted::ended`] gives of that group, read from the group alone. None
    /// where the tree holds nothing of the run ([`Tree::group`]), or where its group shows no run,
    /// which `ended` gives none of. A session that folds as a part is named by the run of its id
    /// ([`RunId::derived`]). Where the tree holds nothing of that run, as where no run was opened
    /// around the session, the part is read through a run of its group that the tree holds, such
    /// as the run of its rest, and its own run gives none. So a caller that holds the groups that
    /// ended at an earlier point reads again, through a run of each that the tree holds, whether
    /// each still did, and how, at the cost of the group and not of the tree.
    pub fn ended_of(&self, run: RunId, before: Timestamp) -> Vec<Group> {
        if !self.holds_run(run) {
            return Vec::new();
        }
        self.ended_through([Key::Run(run)], before)
    }

    /// The parts of a whole group that ended before `before`, the workers and then the sessions
    /// ([`Tree::parts`]), and its rest where it ended before it ([`Parted::ended`],
    /// [`Tree::ended_of`]).
    fn ended_of_whole(
        &self,
        whole: Group,
        before: Timestamp,
    ) -> (Vec<Group>, Vec<Group>, Option<Group>) {
        let (mut workers, of_workers) = self.parts(&whole, before);
        let rest = self.rest(whole, &workers);
        let rest = self.ended_before(&rest, before).then_some(rest);
        let sessions = workers.split_off(of_workers);
        (workers, sessions, rest)
    }

    /// The parts and the rests that ended before `before` of the groups of the runs and the sessions
    /// given, each group once, in the order of [`Parted::ended`]. A group that shows no run gives
    /// none.
    fn ended_through(&self, keys: impl IntoIterator<Item = Key>, before: Timestamp) -> Vec<Group> {
        let mut seen: BTreeSet<Key> = BTreeSet::new();
        let (mut workers, mut sessions, mut groups) = (Vec::new(), Vec::new(), Vec::new());
        for key in keys {
            if seen.contains(&key) {
                continue;
            }
            let whole = match key {
                Key::Run(run) => self.closure(run),
                Key::Session(session) => self.closure_of_session(session),
                _ => continue,
            };
            seen.extend(whole.runs.iter().copied().map(Key::Run));
            seen.extend(whole.sessions.iter().copied().map(Key::Session));
            if !whole.runs.iter().any(|run| self.shown.contains_key(run)) {
                continue;
            }
            let (found, parts, rest) = self.ended_of_whole(whole, before);
            workers.extend(found);
            sessions.extend(parts);
            groups.extend(rest);
        }
        for parts in [&mut workers, &mut sessions, &mut groups] {
            parts.sort_by_key(|part| part.run);
        }
        workers.extend(sessions);
        workers.extend(groups);
        workers
    }

    /// Whether a group ended before a time, as the module doc says.
    fn ended_before(&self, group: &Group, before: Timestamp) -> bool {
        let mut latest = Timestamp::MIN;
        for run in &group.runs {
            // A run that the tree holds nothing of, such as the run of the id of a part's
            // session where Hive opened none around it, has no end to wait for.
            if self.run_as(*run) != *run || !self.holds_run(*run) {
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

    /// The parts of a group that may fold before `before` while the rest of it stands, the
    /// workers and then the sessions: each worker in a run of its own whose parent is an agent of
    /// the group ([`Tree::worker_part`]); and each session that stands under an agent of the
    /// group between its first and its latest ([`Tree::session_part`]), those after the first in
    /// the order of their generations up to the first that may not, and those that came back as
    /// parts. The workers come first, so a session that hosts only workers that fold here folds
    /// beside them, as it does once they folded before: which sessions fold as parts does not
    /// depend on whether a fold came between the end of a worker and the end of its host. Gives
    /// the parts with how many of them, first, are workers.
    fn parts(&self, whole: &Group, before: Timestamp) -> (Vec<Group>, usize) {
        let mut parts: Vec<Group> = Vec::new();
        let mut taken: BTreeSet<SessionId> = BTreeSet::new();
        let mut take = |part: Group, parts: &mut Vec<Group>| {
            let free = part.sessions.is_disjoint(&taken)
                && parts.iter().all(|other| {
                    other.agents.is_disjoint(&part.agents) && other.runs.is_disjoint(&part.runs)
                });
            if free {
                taken.extend(part.sessions.iter().copied());
                parts.push(part);
            }
            free
        };
        for agent in &whole.agents {
            for child in self.children.get(agent).into_iter().flatten() {
                if let Some(part) = self.worker_part(*agent, *child, before) {
                    take(part, &mut parts);
                }
            }
        }
        let workers = parts.len();
        let folding: BTreeSet<AgentId> = (parts.iter())
            .flat_map(|part| part.agents.iter().copied())
            .collect();
        for agent in &whole.agents {
            let under: Vec<SessionId> = (self.of_agent.get(agent).into_iter().flatten())
                .map(|(_, session)| *session)
                .collect();
            let mut open = true;
            for session in under.iter().skip(1).take(under.len().saturating_sub(2)) {
                let back = self.came_back(*session);
                if !back && !open {
                    continue;
                }
                let folds = match self.session_part(*session, *agent, before, &folding) {
                    Some(part) => take(part, &mut parts),
                    None => false,
                };
                open &= folds || back;
            }
        }
        (parts, workers)
    }

    /// What is left of a group once its parts fold: its runs, agents and sessions but theirs,
    /// and the ids of the harness that its sessions state or wait on.
    fn rest(&self, whole: Group, parts: &[Group]) -> Group {
        let mut rest = whole;
        for part in parts {
            rest.runs.retain(|run| !part.runs.contains(run));
            rest.agents.retain(|agent| !part.agents.contains(agent));
            rest.sessions
                .retain(|session| !part.sessions.contains(session));
        }
        rest.harness = self.harness_of(&rest.sessions);
        if let Some(run) = (rest.runs.iter().copied())
            .filter(|run| self.run_as(*run) == *run)
            .min()
        {
            rest.run = run;
        }
        rest
    }

    /// The ids of the harness that sessions state, or that their lineages wait on.
    fn harness_of(&self, sessions: &BTreeSet<SessionId>) -> BTreeSet<(HarnessName, ExternalId)> {
        let mut harness = BTreeSet::new();
        for session in sessions {
            if let Some((_, start)) = self.session_starts.get(session) {
                harness.extend(self.wants_of(*session));
                harness.extend(
                    (start.harness_id.clone())
                        .map(|harness_id| (start.harness.clone(), harness_id)),
                );
            }
        }
        harness
    }

    /// The run that an agent is of: the run that its start names, as that run stands.
    fn agent_run(&self, agent: AgentId) -> Option<RunId> {
        let started = self.agent_starts.get(&agent).map(|(_, fields)| fields.run);
        let shown = self.agents.get(&agent).map(|node| node.agent.run);
        started.or(shown).map(|run| self.run_as(run))
    }

    /// The piece of a group that a session or an agent is of, as [`Tree::closure`] walks it, but
    /// for the links by which a durable agent grows, which it does not cross: from a session to
    /// the agent that it stands under, to the sessions that it continues or that continue it and
    /// to those that state or wait on its ids; from an agent or a run to the one that absorbed
    /// it; from an agent to a parent or a child in another run; and into the walls.
    fn piece(&self, seed: Seed, walls: &Walls) -> Group {
        let mut group = Group {
            run: walls.name,
            runs: BTreeSet::new(),
            agents: BTreeSet::new(),
            sessions: BTreeSet::new(),
            harness: BTreeSet::new(),
        };
        let (mut runs, mut agents, mut sessions) = (Vec::new(), Vec::new(), Vec::new());
        match seed {
            Seed::Session(session) => sessions.push(session),
            Seed::Agent(agent) => agents.push(agent),
        }
        loop {
            if let Some(run) = runs.pop() {
                if walls.runs.contains(&run) || !group.runs.insert(run) {
                    continue;
                }
                runs.extend(self.absorbed_from.get(&run).into_iter().flatten().copied());
                for named in [&self.named_in, &self.ends_in, &self.of_run] {
                    agents.extend(named.get(&run).into_iter().flatten().copied());
                }
                sessions.extend(self.opened.get(&run).copied());
                sessions.extend(self.sessions_in.get(&run).into_iter().flatten().copied());
            } else if let Some(agent) = agents.pop() {
                if walls.agents.contains(&agent) || !group.agents.insert(agent) {
                    continue;
                }
                let run = self.agent_run(agent);
                let same = |other: &AgentId| self.agent_run(*other) == run;
                if let Some((_, fields)) = self.agent_starts.get(&agent) {
                    runs.push(fields.run);
                    agents.extend(fields.parent.filter(same));
                }
                if let Some(node) = self.agents.get(&agent) {
                    runs.push(node.agent.run);
                    agents.extend(node.agent.parent.filter(same));
                }
                runs.extend(self.ended_in.get(&agent).into_iter().flatten().copied());
                agents.extend(
                    self.absorbed_into
                        .get(&agent)
                        .into_iter()
                        .flatten()
                        .copied(),
                );
                agents
                    .extend((self.children.get(&agent).into_iter().flatten()).filter(|c| same(c)));
                for of in [&self.own, &self.of_agent] {
                    sessions.extend(of.get(&agent).into_iter().flatten().map(|(_, s)| *s));
                }
            } else if let Some(session) = sessions.pop() {
                if walls.sessions.contains(&session) || !group.sessions.insert(session) {
                    continue;
                }
                if let Some((_, start)) = self.session_starts.get(&session) {
                    agents.push(start.agent);
                }
                runs.extend(self.in_runs.get(&session).into_iter().flatten().copied());
                let around = RunId::derived(session);
                if self.opened.get(&around) == Some(&session) && self.holds_run(around) {
                    runs.push(around);
                }
            } else {
                break;
            }
        }
        group.harness = self.harness_of(&group.sessions);
        group.runs.insert(group.run);
        group
    }

    /// A session that stands under an agent, between its first and its latest, as a part that
    /// folds while the agent stands: named by the run of its id ([`RunId::derived`]), with the
    /// agent and the run that it alone holds, such as those that a session started by hand
    /// brought and that the agent it continues absorbed. `None` where that piece may not fold
    /// ([`Tree::may_fold`]), where another agent of it holds what parts of its own left it, where
    /// an end of it could stand again once it has folded, or where a worker that stands is hosted
    /// in it and does not fold as a part beside it, among the agents `folding`.
    fn session_part(
        &self,
        session: SessionId,
        agent: AgentId,
        before: Timestamp,
        folding: &BTreeSet<AgentId>,
    ) -> Option<Group> {
        let home = self.agent_run(agent)?;
        let others = (self.of_agent.get(&agent).into_iter().flatten())
            .map(|(_, other)| *other)
            .filter(|other| *other != session);
        let walls = Walls {
            name: RunId::derived(session),
            agents: BTreeSet::from([agent]),
            runs: BTreeSet::from([home]),
            sessions: others.collect(),
        };
        let part = self.piece(Seed::Session(session), &walls);
        let outside = |a: &AgentId| part.agents.contains(a) || *a == agent;
        // The record of a part holds what its session keeps and no more ([`Parted::record`]), so
        // no other agent of the piece may hold what its own parts left it: neither their count,
        // life and end (`Left`) nor what a session of it keeps of them (`Kept`), since such a
        // session stands under that agent.
        if !self.may_fold(&part, before, outside, home)
            || (part.agents.iter()).any(|other| self.folded.contains_key(other))
        {
            return None;
        }
        // An end of the part stands again once it has folded only where it would stand now: the
        // ends of its runs that Hive opened and of its agents stand only after the last life of
        // the agent, which the sessions that stay and those that folded keep.
        let floor = (self.of_agent.get(&agent).into_iter().flatten())
            .filter(|(_, other)| !part.sessions.contains(other))
            .map(|(at, other)| self.went_on.get(other).map_or(*at, |on| (*at).max(*on)))
            .chain(self.folded.get(&agent).map(|left| left.live))
            .max()?;
        let counted = self
            .agents
            .get(&agent)
            .is_some_and(|node| node.agent.template.is_none() && node.agent.run == home);
        for run in &part.runs {
            for ((at, _), _) in self.run_ends.get(run).into_iter().flatten() {
                if !counted || !self.opened.contains_key(run) || *at >= floor {
                    return None;
                }
            }
        }
        for agent in &part.agents {
            if self
                .agent_ends
                .get(agent)
                .is_some_and(|((at, _), _)| *at >= floor)
            {
                return None;
            }
        }
        let hosted = (self.children.get(&agent).into_iter().flatten())
            .chain(
                (self.absorbed_into.get(&agent).into_iter().flatten())
                    .flat_map(|absorbed| self.children.get(absorbed).into_iter().flatten()),
            )
            .filter(|child| !folding.contains(child))
            .any(|child| {
                self.host(*child)
                    .is_some_and(|host| part.sessions.contains(&host.id))
            });
        (!hosted).then_some(part)
    }

    /// A worker in a run of its own whose parent is an agent of a group, as a part that folds
    /// while its parent stands: named by the least of its runs that stand as themselves. `None`
    /// where that piece may not fold ([`Tree::may_fold`]).
    fn worker_part(&self, parent: AgentId, child: AgentId, before: Timestamp) -> Option<Group> {
        let home = self.agent_run(parent)?;
        let own = self.agent_run(child)?;
        if own == home {
            return None;
        }
        let walls = Walls {
            name: own,
            agents: BTreeSet::from([parent]),
            runs: BTreeSet::from([home]),
            sessions: (self.of_agent.get(&parent).into_iter().flatten())
                .map(|(_, session)| *session)
                .collect(),
        };
        let mut part = self.piece(Seed::Agent(child), &walls);
        part.run = (part.runs.iter().copied())
            .filter(|run| self.run_as(*run) == *run && self.shown.contains_key(run))
            .min()?;
        let inside = |a: &AgentId| part.agents.contains(a);
        let kept = (part.sessions.iter()).any(|session| self.kept.contains_key(session));
        (!kept && self.may_fold(&part, before, inside, home)).then_some(part)
    }

    /// Whether a piece may fold as a part before `before`: it ended before it, the record of
    /// each of its agents shows it in a run of it, each of its agents and runs is absorbed into
    /// one of it or into what `stays_under` names and `home`, each of its sessions stands under
    /// one of those agents, and no session outside it states an id that one of its sessions
    /// states, so that the first session of an id stays where it is read.
    fn may_fold(
        &self,
        part: &Group,
        before: Timestamp,
        stays_under: impl Fn(&AgentId) -> bool,
        home: RunId,
    ) -> bool {
        let shown_in = |agent: &AgentId| {
            (self.agents.get(agent)).is_none_or(|node| part.runs.contains(&node.agent.run))
        };
        let agents = part
            .agents
            .iter()
            .all(|agent| shown_in(agent) && self.absorbed.get(agent).is_none_or(&stays_under));
        let runs = part.runs.iter().all(|run| {
            (self.absorbed_runs.get(run))
                .is_none_or(|into| *into == home || part.runs.contains(into))
        });
        let sessions = part.sessions.iter().all(|session| {
            self.stands
                .get(session)
                .is_none_or(|(_, agent)| stays_under(agent))
        });
        let stated = (part.sessions.iter())
            .filter_map(|session| self.session_starts.get(session))
            .filter_map(|(_, start)| Some((&start.harness, start.harness_id.as_ref()?)));
        let ids = stated.clone().all(|(harness, harness_id)| {
            let stating = self
                .by_harness
                .get(harness)
                .and_then(|ids| ids.get(harness_id));
            (stating.into_iter().flatten()).all(|(_, session)| part.sessions.contains(session))
        });
        agents && runs && sessions && ids && self.ended_before(part, before)
    }

    /// The lines of the record of a group that name the session hosting each of its agents that
    /// stands as itself, where that session is of another group ([`Tree::host`]), or where memory
    /// holds no such session, as the record of a part that came back named it.
    fn host_lines(&self, group: &Group) -> Vec<String> {
        let hosted = (group.agents.iter()).filter(|agent| self.agents.contains_key(*agent));
        hosted
            .filter_map(|agent| {
                let host = (self.host(*agent).map(|session| session.id))
                    .or_else(|| self.hosts.get(agent).copied())?;
                (!group.sessions.contains(&host)).then(|| format!("host {agent} {host}"))
            })
            .collect()
    }

    /// Leaves what a session that folds as a part keeps to the agent that it stands under: its
    /// count, unless it came back with its generation, its life and its end; and leaves it to
    /// each session that continues it as the session that it continues.
    fn leave(&mut self, session: SessionId, agent: AgentId, group: &Group) {
        let Some(((at, _), _)) = self.session_starts.get(&session) else {
            return;
        };
        let live = (self.went_on.get(&session)).map_or(*at, |on| (*at).max(*on));
        let end = self.session_end(session).map_or(live, |end| end.at);
        let counted = u32::from(!self.came_back(session));
        let left = self.folded.entry(agent).or_insert(Left {
            count: 0,
            live,
            end,
        });
        left.count += counted;
        left.live = left.live.max(live);
        left.end = left.end.max(end);
        self.raise_floor(agent);
        let later: Vec<SessionId> = (self.joined_by.get(&session).into_iter().flatten())
            .filter(|later| !group.sessions.contains(later))
            .copied()
            .collect();
        for later in later {
            let stands = self.stands.get(&later).map_or(agent, |(_, a)| *a);
            let kept = self.kept.entry(later).or_insert(Kept {
                agent: stands,
                join: None,
                generation: None,
            });
            kept.agent = stands;
            kept.join = Some(session);
        }
    }

    /// Raises the floor of the run that an agent is of, where Hive opened it, to the last life of
    /// its agents, and drops each end of it before that floor: such an end stands no more, since
    /// an end of a run that Hive opened stands only where no session of the run showed life after
    /// it ([`Tree::run_end`]), and that life is kept as the sessions fold. So the closes that the
    /// ingest wrote for a conversation resumed each day do not grow with the days.
    fn raise_floor(&mut self, agent: AgentId) {
        let Some(run) = self
            .agent_run(agent)
            .filter(|run| self.opened.contains_key(run))
        else {
            return;
        };
        let Some(live) = self.live_in(run) else {
            return;
        };
        let floor = self
            .floors
            .get(&run)
            .map_or(live, |floor| (*floor).max(live));
        self.floors.insert(run, floor);
        if let Some(ends) = self.run_ends.get_mut(&run) {
            ends.retain(|(at, _), _| *at >= floor);
            if ends.is_empty() {
                self.run_ends.remove(&run);
            }
        }
    }

    /// Where every session that folded as a part of an agent is back in memory, as when a group
    /// comes back with its parts, the agent keeps nothing of them: what they left to it (`Left`),
    /// what its sessions keep of them (`Kept`), and the floor of its run where no other agent of
    /// the run holds what parts left it. Memory then holds what it would hold had they never
    /// folded, so the tree is a function of the log and not of the folds between. A part counts
    /// in `Left` once, whether or not it came back since, and a part that came back keeps its
    /// generation (`Kept`) until then, so the parts back are those that keep one.
    ///
    /// The floor goes only where the parts fold on their own while the rest of their group stands,
    /// as after the lift of the daemon's predicate that holds a part back: under that predicate a
    /// part folds with the rest, and a floor that comes back with the rest waits in `restored`
    /// until the end of the bring-back, by when the parts are back too. It walks every `Kept`
    /// once, for each agent that a record taken back names: a cost of a bring-back alone, bounded
    /// by the sessions that stand and keep a part.
    fn all_back(&mut self, agent: AgentId) {
        let Some(left) = self.folded.get(&agent) else {
            return;
        };
        let back = (self.kept.values())
            .filter(|kept| kept.agent == agent && kept.generation.is_some())
            .count();
        if u32::try_from(back).is_ok_and(|back| back < left.count) {
            return;
        }
        self.folded.remove(&agent);
        self.kept.retain(|_, kept| kept.agent != agent);
        if let Some(run) = self.agent_run(agent) {
            let parted = (self.of_run.get(&run).into_iter().flatten())
                .any(|other| self.folded.contains_key(other));
            if !parted {
                self.floors.remove(&run);
            }
        }
    }

    /// Forgets a session of a group, and drops it from what names it.
    fn forget_session(&mut self, session: SessionId) {
        for key in self.wants_of(session) {
            drop_from(&mut self.wants, key, &session);
        }
        if let Some(((at, _), start)) = self.session_starts.remove(&session) {
            let workspace = start.placement.workspace();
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
        for placed in self
            .placed
            .remove(&session)
            .into_iter()
            .flat_map(|p| p.into_values())
        {
            drop_from(&mut self.named_at, placed.placement.workspace(), &session);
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
        // The sessions that continue it keep it as the session that they continue (`Kept`), so
        // they stay among those that continue it (`joined_by`), which a join that did not change
        // does not write again: so it leaves itself to them again when it comes back and folds.
        if let Some((at, agent)) = self.stands.remove(&session) {
            drop_from(&mut self.of_agent, agent, &(at, session));
        }
        self.sessions.remove(&session);
        self.kept.remove(&session);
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
        self.folded.remove(&agent);
        self.hosts.remove(&agent);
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
        self.floors.remove(&run);
    }
}

/// What the sessions of an agent that folded as parts of their own leave to it ([`Tree::parts`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Left {
    /// How many folded, which the generations of the sessions after them count.
    pub(super) count: u32,
    /// The latest of their starts and of the times that they went on.
    pub(super) live: Timestamp,
    /// The latest of their ends.
    pub(super) end: Timestamp,
}

/// What a session that stands keeps of a session that folded as a part ([`Tree::parts`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Kept {
    /// The agent that it stands under.
    pub(super) agent: AgentId,
    /// The session that it continues, where that folded.
    pub(super) join: Option<SessionId>,
    /// Its generation, where it is a part that came back.
    pub(super) generation: Option<u32>,
}

/// Where the walk of a piece starts ([`Tree::piece`]).
#[derive(Clone, Copy)]
enum Seed {
    /// A session.
    Session(SessionId),
    /// An agent.
    Agent(AgentId),
}

/// What the walk of a piece does not cross, and the run that names the piece.
struct Walls {
    name: RunId,
    agents: BTreeSet<AgentId>,
    runs: BTreeSet<RunId>,
    sessions: BTreeSet<SessionId>,
}

impl Parted for Tree {
    /// The parts that ended before `before`, the workers and then the sessions, and then the
    /// groups whose rest ended before it, each once and in the order of the runs that name them
    /// (`Tree::parts`). A worker folds before a session that hosts it, so its record names that
    /// session ([`Parted::record`]), as where the worker folded in an earlier fold.
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.ended_through(self.shown.keys().copied().map(Key::Run), before)
    }

    /// What [`Parted::ended`] gives of the groups of the runs and the sessions of `keys`, at the
    /// cost of those groups and not of the tree. A key that the tree holds nothing of leads to
    /// none, as in [`Tree::ended_of`].
    fn ended_among(&self, keys: &BTreeSet<Key>, before: Timestamp) -> Vec<Group> {
        let held = keys.iter().filter(|key| match key {
            Key::Run(run) => self.holds_run(*run),
            key => self.holds(key),
        });
        self.ended_through(held.cloned(), before)
    }

    /// Forgets every fact of the group and what the tree made of them, and keeps the earliest
    /// start of its sessions at each workspace. A session that folds as a part leaves its count,
    /// its life and its end to the agent that it stood under, and itself to each session that
    /// continues it. The records of every other group stay as they are, since none reads a fact
    /// of this one.
    fn forget(&mut self, group: &Group) {
        for session in &group.sessions {
            if let Some((_, agent)) = self.stands.get(session).copied()
                && !group.agents.contains(&agent)
            {
                self.leave(*session, agent, group);
            }
        }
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

    /// Whether the tree holds a run or an agent by a fact of its own, a fact of a session, or a
    /// session that states an id of a harness. A run that the events of a session alone name, or
    /// an agent that the start of a session alone names, is not held: so the net of the fold
    /// brings back the group that a part which came back is of.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Run(run) => {
                self.runs.contains_key(run)
                    || self.run_ends.contains_key(run)
                    || self.shown.contains_key(run)
                    || self.named_in.contains_key(run)
                    || self.ends_in.contains_key(run)
                    || self.absorbed_runs.contains_key(run)
                    || self.absorbed_from.contains_key(run)
                    || self.of_run.contains_key(run)
            }
            Key::Agent(agent) => {
                self.agent_starts.contains_key(agent)
                    || self.agent_ends.contains_key(agent)
                    || self.agents.contains_key(agent)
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

    /// What an event names, as [`Tree::named`] gives it, and what it leans on where memory holds
    /// it: the agent that each session it names stands under, and the agent of the session around
    /// which Hive opened each run that it names; and for its agent and each agent of each run that
    /// it names, the parent of that agent and the session that hosts it where the record
    /// of a part that came back names one. So a part that comes back brings back the group that it
    /// is of, also by an event that names its run alone, such as a late close of the ingest, and a
    /// worker the session that hosts it, in the next round of the net, on every path that folds,
    /// whether the event names the worker or its run alone. It costs a lookup more for each run
    /// that an event names.
    fn names(&self, event: &Stored) -> Vec<Key> {
        let ReadEvent::Read(event) = &event.event else {
            return Vec::new();
        };
        let mut keys = self.named(event);
        let mut sessions: Vec<SessionId> = event.session.into_iter().collect();
        for key in &keys {
            match key {
                Key::Harness(harness, harness_id) => {
                    let stating = self
                        .by_harness
                        .get(harness)
                        .and_then(|ids| ids.get(harness_id));
                    sessions.extend(stating.into_iter().flatten().map(|(_, session)| *session));
                }
                Key::Run(run) => sessions.extend(self.opened.get(run).copied()),
                _ => {}
            }
        }
        let mut leans: Vec<Key> = Vec::new();
        for session in sessions {
            leans.extend(
                self.stands
                    .get(&session)
                    .map(|(_, agent)| Key::Agent(*agent)),
            );
            leans.extend(self.kept.get(&session).map(|kept| Key::Agent(kept.agent)));
        }
        let mut agents: BTreeSet<AgentId> = event.agent.into_iter().collect();
        for key in &keys {
            if let Key::Run(run) = key {
                for of in [&self.named_in, &self.of_run] {
                    agents.extend(of.get(run).into_iter().flatten().copied());
                }
            }
        }
        for agent in agents {
            let parent = (self.agent_starts.get(&agent)).and_then(|(_, fields)| fields.parent);
            leans.extend(parent.map(Key::Agent));
            leans.extend(self.hosts.get(&agent).map(|host| Key::Session(*host)));
        }
        keys.extend(leans);
        keys.sort();
        keys.dedup();
        keys
    }

    /// The record of a part: the agent that its session stood under, its generation and the
    /// session that it continues. The record of a group that parts folded from: what they left
    /// to each of its agents, what each of its sessions keeps of them, and the floor of each of
    /// its runs that Hive opened. Either names the session of another group that hosts each of its
    /// agents, as for a worker that folds as a part while its lead stands ([`Tree::host`]). `None`
    /// for a group that no part folded from and whose agents no session of another group hosts.
    fn record(&self, group: &Group) -> Option<String> {
        let mut lines = Vec::new();
        let hosts = self.host_lines(group);
        for session in &group.sessions {
            if let Some((_, agent)) = self.stands.get(session)
                && !group.agents.contains(agent)
            {
                let generation = self.sessions.get(session).map(|s| s.generation.get());
                let join = self.joins.get(session).copied();
                lines.push(format!(
                    "part {session} {agent} {} {}",
                    or_none(generation),
                    or_none(join)
                ));
            }
        }
        if !lines.is_empty() {
            lines.extend(hosts);
            return Some(lines.join("\n"));
        }
        for agent in &group.agents {
            if let Some(left) = self.folded.get(agent) {
                let Left { count, live, end } = left;
                lines.push(format!("agent {agent} {count} {live} {end}"));
            }
        }
        for session in &group.sessions {
            if let Some(kept) = self.kept.get(session) {
                let Kept {
                    agent,
                    join,
                    generation,
                } = kept;
                lines.push(format!(
                    "kept {session} {agent} {} {}",
                    or_none(*generation),
                    or_none(*join)
                ));
            }
        }
        lines.extend(hosts);
        if lines.is_empty() {
            return None;
        }
        for run in &group.runs {
            if self.run_as(*run) == *run
                && self.opened.contains_key(run)
                && let Some(live) = self.live_in(*run)
            {
                lines.push(format!("floor {run} {live}"));
            }
        }
        Some(lines.join("\n"))
    }

    /// Applies each floor that a record taken back held, once every group of the bring-back is
    /// back, unless no agent of its run holds what parts left it any more, since its parts came
    /// back with it (`Tree::all_back`): so the events of a group that comes back keep every end
    /// of its run until it is known whether its parts stay folded. Where they stay folded, the ends
    /// before the floor go at the end of the same catch up, so the closes of a conversation resumed
    /// each day that comes back do not grow with the days. Where they came back, memory holds the
    /// ends that a tree that never folded them holds.
    ///
    /// It also drops each host that a record taken back named and that memory now holds, as a
    /// session that hosts a worker comes back after the worker: [`Tree::host`] reads it in memory,
    /// so the tree keeps a host only while its session is folded, whichever came back first. It
    /// walks the hosts kept, which are those of the workers of parts that came back while their
    /// host stays folded, at the end of each catch up through the net.
    fn back_ended(&mut self) {
        let held: Vec<AgentId> = (self.hosts.keys())
            .filter(|agent| {
                (self.hosts.get(*agent)).is_some_and(|host| self.holds(&Key::Session(*host)))
            })
            .copied()
            .collect();
        for agent in held {
            self.hosts.remove(&agent);
        }
        for (run, floor) in core::mem::take(&mut self.restored).0 {
            let parted = (self.of_run.get(&run).into_iter().flatten())
                .any(|agent| self.folded.contains_key(agent));
            if !parted {
                continue;
            }
            let floor = self
                .floors
                .get(&run)
                .map_or(floor, |held| (*held).max(floor));
            self.floors.insert(run, floor);
            if let Some(ends) = self.run_ends.get_mut(&run) {
                ends.retain(|(at, _), _| *at >= floor);
                if ends.is_empty() {
                    self.run_ends.remove(&run);
                }
            }
        }
    }

    /// Takes back what [`Tree::record`] wrote, before the events of the group come back. A floor
    /// waits for the end of the bring-back ([`Parted::back_ended`]). A host that memory holds is
    /// not kept, since [`Tree::host`] reads it there, and one that comes back later goes at the
    /// end of the bring-back. Where every session
    /// that folded as a part of an agent is back in memory, the agent keeps nothing of them
    /// (`Tree::all_back`).
    fn take_back(&mut self, _: &Group, record: &str) -> Result<(), StoreError> {
        let unread = || StoreError::new(format!("the record of the tree `{record}` does not read"));
        let mut agents = BTreeSet::new();
        for line in record.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["part" | "kept", session, agent, generation, join] => {
                    let kept = Kept {
                        agent: agent.parse().map_err(|_| unread())?,
                        join: read_or_none(join).map_err(|()| unread())?,
                        generation: read_or_none(generation).map_err(|()| unread())?,
                    };
                    agents.insert(kept.agent);
                    self.kept
                        .insert(session.parse().map_err(|_| unread())?, kept);
                }
                ["agent", agent, count, live, end] => {
                    let left = Left {
                        count: count.parse().map_err(|_| unread())?,
                        live: live.parse().map_err(|_| unread())?,
                        end: end.parse().map_err(|_| unread())?,
                    };
                    let agent = agent.parse().map_err(|_| unread())?;
                    agents.insert(agent);
                    self.folded.insert(agent, left);
                }
                ["floor", run, floor] => {
                    let floor = floor.parse().map_err(|_| unread())?;
                    let run = run.parse().map_err(|_| unread())?;
                    let restored = self.restored.entry(run).or_insert(floor);
                    *restored = (*restored).max(floor);
                }
                ["host", agent, session] => {
                    let session = session.parse().map_err(|_| unread())?;
                    let agent = agent.parse().map_err(|_| unread())?;
                    if !self.holds(&Key::Session(session)) {
                        self.hosts.insert(agent, session);
                    }
                }
                _ => return Err(unread()),
            }
        }
        for agent in agents {
            self.all_back(agent);
        }
        Ok(())
    }
}

/// The text of a value of a record, or `-` for none.
fn or_none<T: core::fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

/// The value of a text of a record, `-` for none.
fn read_or_none<T: core::str::FromStr>(text: &str) -> Result<Option<T>, ()> {
    match text {
        "-" => Ok(None),
        text => text.parse().map(Some).map_err(|_| ()),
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
