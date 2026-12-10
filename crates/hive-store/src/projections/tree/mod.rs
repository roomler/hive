//! The projection of the tree: the runs, their agents and the sessions of those agents, as the
//! events of the log say them.
//!
//! The walking skeleton reads five kinds: the start of a run, the start and the end of an agent,
//! and the start and the end of a session. Block B09 adds the rest: the turns and the steps, the
//! states of a session, the rotations, the resumes, and the join of two sessions of one
//! conversation. What the skeleton holds stays: the records are those of `hive-core`, whole, and
//! the API embeds them as they stand here (`hive_api::contract::views`).
//!
//! # The order of arrival
//!
//! The tree is a function of the set of events that the log holds, and never of the order in which
//! they came. It keeps each fact under the id of what the fact is about, and makes the records
//! from the facts. So an agent may come before its run, a session before its agent, and the end of
//! an agent or of a session before its start: each is kept until what it names arrives.
//!
//! Where the log holds two events of one fact under two ids, such as two starts of one session,
//! the earlier start stands and the later end, by the time of each event and then by its id. The
//! generation of a session is its place among the sessions of its agent, by their starts and then
//! by their ids, so the contract's count of an agent's generations as its sessions holds.
//!
//! The tree takes no event in place of an earlier one of its id: a fact once taken is not taken
//! back, so [`catch_up`](crate::contract::catch_up) rebuilds the tree where an event comes again.
//!
//! # An agent whose start never comes
//!
//! The start of an agent is what states its name, its parent and how it is hosted, so the tree
//! shows an agent from its start on, and an agent whose start the log does not hold is not among
//! the agents of its run. The tree keeps its end, and where the start comes later, the agent shows
//! with that end. Claude Code gives such an agent: a skill that runs forked ends with a
//! `SubagentStop` whose type is empty, and never starts with a `SubagentStart`. It has no name
//! that a start could state, since a name of `hive-core` is never empty, no parent that its end
//! names, since the end of an agent names no session, and no start to stand by among its siblings.
//!
//! The tree tells agents apart by their ids and never by their names. The names of a run are kept
//! apart before they reach the log: the ingest gives a second worker of one type `<type>-2`
//! ([`crate::ingest`]).

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::{Data, Event, Kind, ReadEvent, agent, run, session};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::placement::{Placement, PlacementFields};
use hive_core::spine::{
    Agent, AgentEnd, AgentFields, AgentOutcome, EndCause, Generation, Hosting, Run, RunFields,
    Session, SessionEnd, SessionFields,
};
use hive_core::time::Timestamp;
use uuid::Uuid;

use crate::contract::{Projection, Reads, Stored};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    run::Started::NAME,
    agent::Started::NAME,
    agent::Finished::NAME,
    session::Started::NAME,
    session::Ended::NAME,
];

/// An agent of the tree, with when its start was said.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AgentNode {
    /// The agent, as its start and its end say it.
    pub agent: Agent,
    /// The time of its `agent.started`.
    pub said_at: Timestamp,
}

/// Where an event that states a fact stands among the events that state the same fact: its time,
/// and then its id.
type Said = (Timestamp, Uuid);

/// Which of two events of one fact stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stands {
    /// The earlier: the start of a run, of an agent or of a session.
    Earlier,
    /// The later: the end of an agent or of a session.
    Later,
}

/// What the start of a session states, before its place among the sessions of its agent is known.
#[derive(Clone, PartialEq, Eq, Debug)]
struct SessionStart {
    agent: AgentId,
    harness: HarnessName,
    harness_id: Option<ExternalId>,
    placement: Placement,
}

/// The tree of every run that the log holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tree {
    /// The facts, each with the event that it stands on.
    runs: BTreeMap<RunId, (Said, Run)>,
    agent_starts: BTreeMap<AgentId, (Said, AgentFields)>,
    agent_ends: BTreeMap<AgentId, (Said, AgentEnd)>,
    session_starts: BTreeMap<SessionId, (Said, SessionStart)>,
    session_ends: BTreeMap<SessionId, (Said, SessionEnd)>,
    /// The records made from the facts.
    agents: BTreeMap<AgentId, AgentNode>,
    sessions: BTreeMap<SessionId, Session>,
    /// The agents of each run, by the start that stands for each.
    of_run: BTreeMap<RunId, BTreeSet<AgentId>>,
    /// The sessions of each agent, by their starts and then by their ids: the order of their
    /// generations.
    of_agent: BTreeMap<AgentId, BTreeSet<(Timestamp, SessionId)>>,
    /// The sessions that state each id of a harness, in the same order.
    by_harness: BTreeMap<HarnessName, BTreeMap<ExternalId, BTreeSet<(Timestamp, SessionId)>>>,
}

impl Tree {
    /// The run, where its start came.
    pub fn run(&self, run: RunId) -> Option<&Run> {
        self.runs.get(&run).map(|(_, run)| run)
    }

    /// The runs, newest first: by the time of their start and then by id, both descending.
    pub fn runs(&self) -> Vec<&Run> {
        let mut runs: Vec<&Run> = self.runs.values().map(|(_, run)| run).collect();
        runs.sort_by_key(|run| core::cmp::Reverse((run.started_at, run.id)));
        runs
    }

    /// The agent, where its start came.
    pub fn agent(&self, agent: AgentId) -> Option<&AgentNode> {
        self.agents.get(&agent)
    }

    /// The start of an agent, by which it stands among its siblings: the start of its first
    /// session, or, for an agent hosted in its parent's session that has no session of its own,
    /// the time of its `agent.started`. `None` for an agent of its own session before its first
    /// session starts, and for an agent whose start the log does not hold.
    pub fn started_at(&self, agent: AgentId) -> Option<Timestamp> {
        let node = self.agents.get(&agent)?;
        match self.sessions(agent).first() {
            Some(first) => Some(first.started_at),
            None => (node.agent.hosting == Hosting::InSession).then_some(node.said_at),
        }
    }

    /// The session that hosts an agent hosted in its parent's session: the session of its parent
    /// that it started in, which is the last of the parent's sessions to start no later than the
    /// agent's `agent.started`, or the parent's first session where none did. Where the parent has
    /// no session of its own and is itself hosted in its own parent's session, the session is
    /// found the same way among the sessions of that parent, and so on up. `None` for an agent of
    /// its own session, and where the tree holds no such session.
    pub fn host(&self, agent: AgentId) -> Option<&Session> {
        let node = self.agents.get(&agent)?;
        let mut hosted = node;
        // A ring of agents that name each other as parents hosts nothing: the walk ends after as
        // many steps as the tree has agents.
        for _ in 0..self.agents.len() {
            if hosted.agent.hosting != Hosting::InSession {
                return None;
            }
            let parent = self.agents.get(&hosted.agent.parent?)?;
            let sessions = self.sessions(parent.agent.id);
            if let Some(first) = sessions.first() {
                let live = sessions
                    .iter()
                    .rev()
                    .find(|session| session.started_at <= node.said_at);
                return Some(live.copied().unwrap_or(first));
            }
            hosted = parent;
        }
        None
    }

    /// The end of an agent, as the contract counts it (`AgentView` of `hive-api`): its own end,
    /// or for an agent hosted in its parent's session the end of the session that hosts it
    /// ([`Tree::host`]), where that session ended earlier or the agent has no end of its own. An
    /// agent that the end of its session ended is `stopped` where the session was stopped, and
    /// `closed` otherwise. Of two ends at one time, the agent's own stands.
    pub fn end(&self, agent: AgentId) -> Option<AgentEnd> {
        let own = self.agents.get(&agent)?.agent.end.clone();
        let hosting = self.host(agent).and_then(|session| session.end.as_ref());
        match (own, hosting) {
            (Some(own), Some(hosting)) if own.at <= hosting.at => Some(own),
            (own, None) => own,
            (_, Some(hosting)) => Some(AgentEnd {
                at: hosting.at,
                outcome: match hosting.cause {
                    EndCause::Stopped {} => AgentOutcome::Stopped,
                    _ => AgentOutcome::Closed,
                },
            }),
        }
    }

    /// The agents of a run in the order of the tree: a parent before its children, and siblings by
    /// their start ([`Tree::started_at`]), an agent without one last, and then by id.
    ///
    /// An agent whose parent the run does not hold stands among the roots, and so does the
    /// earliest agent of a ring of agents that name each other as parents, so that the order
    /// leaves out no agent of the run.
    pub fn agents(&self, run: RunId) -> Vec<&AgentNode> {
        let Some(ids) = self.of_run.get(&run) else {
            return Vec::new();
        };
        let mut of_run: Vec<(Option<Timestamp>, &AgentNode)> = ids
            .iter()
            .filter_map(|id| self.agents.get(id))
            .map(|node| (self.started_at(node.agent.id), node))
            .collect();
        // Siblings stand by their start and then by id, whatever order their events came in. The
        // id decides only between two starts at one time. In the end-to-end test of the skeleton
        // the times come from the real clock and two starts never share one, since the daemon
        // answers each hook before the next comes; where two did, the ids, which the daemon
        // derives or makes, would decide.
        of_run.sort_by_key(|(start, node)| (start.is_none(), *start, node.agent.id));
        let mut children: BTreeMap<AgentId, Vec<&AgentNode>> = BTreeMap::new();
        let mut roots = Vec::new();
        for (_, node) in &of_run {
            match node.agent.parent.filter(|parent| ids.contains(parent)) {
                Some(parent) => children.entry(parent).or_default().push(*node),
                None => roots.push(*node),
            }
        }
        let mut ordered = Vec::with_capacity(of_run.len());
        let mut placed = BTreeSet::new();
        let mut stack: Vec<&AgentNode> = roots.into_iter().rev().collect();
        loop {
            while let Some(node) = stack.pop() {
                if !placed.insert(node.agent.id) {
                    continue;
                }
                ordered.push(node);
                if let Some(children) = children.get(&node.agent.id) {
                    stack.extend(children.iter().rev().copied());
                }
            }
            match of_run
                .iter()
                .find(|(_, node)| !placed.contains(&node.agent.id))
            {
                Some((_, ring)) => stack.push(ring),
                None => return ordered,
            }
        }
    }

    /// The sessions of an agent, by generation.
    pub fn sessions(&self, agent: AgentId) -> Vec<&Session> {
        self.of_agent
            .get(&agent)
            .into_iter()
            .flatten()
            .filter_map(|(_, session)| self.sessions.get(session))
            .collect()
    }

    /// Whether the log holds a start of the session, whether or not the start of its agent came.
    pub fn started(&self, session: SessionId) -> bool {
        self.session_starts.contains_key(&session)
    }

    /// The run, the agent and the session of the id that a harness gave a session, where the log
    /// holds the start of the session and of its agent. Where two sessions state the id, the one
    /// that started first is meant.
    pub fn session_of(
        &self,
        harness: &HarnessName,
        harness_id: &ExternalId,
    ) -> Option<(RunId, AgentId, SessionId)> {
        let (_, session) = self.by_harness.get(harness)?.get(harness_id)?.first()?;
        let session = self.sessions.get(session)?;
        let agent = self.agents.get(&session.agent)?;
        Some((agent.agent.run, session.agent, session.id))
    }

    fn run_started(&mut self, said: Said, event: &Event, data: &run::Started) {
        let (Some(id), Some(started_by)) = (event.run, event.actor.clone()) else {
            return;
        };
        let run = Run::new(RunFields {
            id,
            project: data.project,
            name: data.name.clone(),
            trigger: data.trigger,
            parent: data.parent,
            step: data.step.clone(),
            r#loop: data.r#loop,
            started_by,
            owner: data.owner,
            shape: data.shape.clone(),
            ticket: data.ticket.clone(),
            started_at: event.at,
            end: None,
        });
        if let Ok(run) = run {
            keep(&mut self.runs, id, said, run, Stands::Earlier);
        }
    }

    fn agent_started(&mut self, said: Said, event: &Event, data: &agent::Started) {
        let (Some(run), Some(id)) = (event.run, event.agent) else {
            return;
        };
        let fields = AgentFields {
            id,
            run,
            parent: data.parent,
            step: data.step.clone(),
            template: data.template.clone(),
            name: data.name.clone(),
            role: data.role.clone(),
            hosting: data.hosting,
            end: None,
        };
        if Agent::new(fields.clone()).is_err() {
            return;
        }
        let before = self.agent_starts.get(&id).map(|(_, fields)| fields.run);
        if !keep(&mut self.agent_starts, id, said, fields, Stands::Earlier) {
            return;
        }
        if let Some(before) = before {
            drop_from(&mut self.of_run, before, &id);
        }
        self.of_run.entry(run).or_default().insert(id);
        self.make_agent(id);
    }

    fn session_started(&mut self, said: Said, event: &Event, data: &session::Started) {
        let (Some(agent), Some(id)) = (event.agent, event.session) else {
            return;
        };
        let placement = Placement::new(PlacementFields::Observed {
            harness: data.harness.clone(),
            node: event.node,
            workspace: data.workspace,
            model: None,
            effort: None,
            account: None,
        });
        let Ok(placement) = placement else {
            return;
        };
        let start = SessionStart {
            agent,
            harness: data.harness.clone(),
            harness_id: data.harness_id.clone(),
            placement,
        };
        let before = self.session_starts.get(&id).cloned();
        if !keep(&mut self.session_starts, id, said, start, Stands::Earlier) {
            return;
        }
        if let Some(((at, _), before)) = &before {
            drop_from(&mut self.of_agent, before.agent, &(*at, id));
            if let Some(harness_id) = &before.harness_id
                && let Some(ids) = self.by_harness.get_mut(&before.harness)
            {
                drop_from(ids, harness_id.clone(), &(*at, id));
                if ids.is_empty() {
                    self.by_harness.remove(&before.harness);
                }
            }
        }
        self.of_agent
            .entry(agent)
            .or_default()
            .insert((event.at, id));
        if let Some(harness_id) = &data.harness_id {
            self.by_harness
                .entry(data.harness.clone())
                .or_default()
                .entry(harness_id.clone())
                .or_default()
                .insert((event.at, id));
        }
        self.sessions.remove(&id);
        if let Some((_, before)) = before
            && before.agent != agent
        {
            self.make_sessions(before.agent);
        }
        self.make_sessions(agent);
    }

    /// Makes the record of an agent again from its facts.
    fn make_agent(&mut self, id: AgentId) {
        let record = self.agent_starts.get(&id).and_then(|((at, _), fields)| {
            let agent = Agent::new(AgentFields {
                end: self.agent_ends.get(&id).map(|(_, end)| end.clone()),
                ..fields.clone()
            });
            agent.ok().map(|agent| AgentNode {
                agent,
                said_at: *at,
            })
        });
        match record {
            Some(node) => self.agents.insert(id, node),
            None => self.agents.remove(&id),
        };
    }

    /// Makes the records of the sessions of an agent again from their facts: a later start before
    /// them moves each one generation on.
    fn make_sessions(&mut self, agent: AgentId) {
        let Some(starts) = self.of_agent.get(&agent) else {
            return;
        };
        for (place, (_, id)) in starts.iter().enumerate() {
            let Some(((at, _), start)) = self.session_starts.get(id) else {
                continue;
            };
            let generation = u32::try_from(place + 1).ok().and_then(Generation::new);
            let record = generation.and_then(|generation| {
                Session::new(SessionFields {
                    id: *id,
                    agent,
                    generation,
                    rotation: None,
                    placement: start.placement.clone(),
                    harness_id: start.harness_id.clone(),
                    started_at: *at,
                    end: self.session_ends.get(id).map(|(_, end)| end.clone()),
                })
                .ok()
            });
            match record {
                Some(session) => self.sessions.insert(*id, session),
                None => self.sessions.remove(id),
            };
        }
    }
}

/// Keeps the event of a fact that stands, of the one held and the one given, and says whether the
/// given one stands now.
fn keep<K: Ord, T>(
    facts: &mut BTreeMap<K, (Said, T)>,
    key: K,
    said: Said,
    fact: T,
    stands: Stands,
) -> bool {
    let held = facts.get(&key).is_some_and(|(held, _)| match stands {
        Stands::Earlier => *held <= said,
        Stands::Later => *held >= said,
    });
    if !held {
        facts.insert(key, (said, fact));
    }
    !held
}

/// Takes an item out of the set under a key, and the key out of the map where its set is empty.
fn drop_from<K: Ord, T: Ord>(sets: &mut BTreeMap<K, BTreeSet<T>>, key: K, item: &T) {
    if let Some(set) = sets.get_mut(&key) {
        set.remove(item);
        if set.is_empty() {
            sets.remove(&key);
        }
    }
}

impl Projection for Tree {
    fn name(&self) -> &'static str {
        "tree"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let said = (event.at, stored.event.id());
        match &event.data {
            Data::RunStarted(data) => self.run_started(said, event, data),
            Data::AgentStarted(data) => self.agent_started(said, event, data),
            Data::AgentFinished(data) => {
                let Some(agent) = event.agent else {
                    return;
                };
                let end = AgentEnd {
                    at: event.at,
                    outcome: data.outcome,
                };
                if keep(&mut self.agent_ends, agent, said, end, Stands::Later) {
                    self.make_agent(agent);
                }
            }
            Data::SessionStarted(data) => self.session_started(said, event, data),
            Data::SessionEnded(data) => {
                let Some(session) = event.session else {
                    return;
                };
                let end = SessionEnd {
                    at: event.at,
                    cause: data.cause,
                };
                if keep(&mut self.session_ends, session, said, end, Stands::Later)
                    && let Some((_, start)) = self.session_starts.get(&session)
                {
                    self.make_sessions(start.agent);
                }
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use hive_core::actor::Actor;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::{EventFields, EventId, EventKey, KindName, Source};
    use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES, WorkspaceId};
    use hive_core::spine::{AgentOutcome, EndCause, Shape, Trigger};
    use hive_core::time::Duration;

    use super::*;
    use crate::contract::suite::check_order_of_arrival;
    use crate::contract::{MemoryStore, Position, Store, StoreId, Writer, catch_up};

    /// Where the order of the tree is made.
    const ORDER: &str = "Tree::agents in crates/hive-store/src/projections/tree/mod.rs";

    fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let since = Duration::from_millis(second * 1000).expect("a duration");
        start.checked_add(since).expect("a time")
    }

    /// Ten bytes for a made id: a byte for the type, and the number of the thing.
    fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1] = number;
        random
    }

    fn run_id(number: u8) -> RunId {
        RunId::new(time(0), random(1, number))
    }

    fn agent_id(number: u8) -> AgentId {
        AgentId::new(time(0), random(2, number))
    }

    fn session_id(number: u8) -> SessionId {
        SessionId::new(time(0), random(3, number))
    }

    /// A new store in memory with an id of its own.
    fn store() -> MemoryStore {
        static SEED: AtomicU64 = AtomicU64::new(0);
        let clock = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
        MemoryStore::new(StoreId::new(
            draw(&clock, &entropy).expect("a seeded source never fails"),
        ))
    }

    /// The texts of events of the five kinds of the tree, as `hive-core` writes them.
    struct Log {
        node: NodeId,
        person: PersonId,
        project: ProjectId,
        harness: HarnessName,
        made: u8,
        texts: Vec<String>,
    }

    impl Log {
        fn new() -> Self {
            Self {
                node: NodeId::new(time(0), random(4, 1)),
                person: PersonId::new(time(0), random(5, 1)),
                project: ProjectId::new(time(0), random(6, 1)),
                harness: "claude-code".parse().expect("a name"),
                made: 0,
                texts: Vec::new(),
            }
        }

        /// An event at a second after the start of the test, with a made id, or for the start of a
        /// session that states the id of its harness, the id derived from its key.
        fn push(
            &mut self,
            second: u64,
            tree: (RunId, Option<AgentId>, Option<SessionId>),
            actor: Option<Actor>,
            data: Data,
        ) {
            self.made += 1;
            let at = time(second);
            let mut fields = EventFields {
                id: EventId::new(at, random(7, self.made)),
                at,
                node: self.node,
                source: Source::Hive,
                run: Some(tree.0),
                agent: tree.1,
                session: tree.2,
                turn: None,
                actor,
                data,
            };
            if let Data::SessionStarted(start) = &fields.data
                && let (Some(harness_id), Some(session)) = (&start.harness_id, fields.session)
            {
                fields.source = Source::Hook;
                fields.id = EventId::derived(&EventKey {
                    session,
                    kind: KindName::of::<session::Started>(),
                    harness_id: harness_id.clone(),
                });
            }
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        }

        fn run(&mut self, second: u64, run: RunId, name: &str) {
            let data = run::Started {
                project: self.project,
                name: name.parse().expect("a name"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: self.person,
            };
            let person = Actor::Person {
                person: self.person,
            };
            self.push(second, (run, None, None), Some(person), data.into());
        }

        fn agent(
            &mut self,
            second: u64,
            (run, agent): (RunId, AgentId),
            parent: Option<AgentId>,
            name: &str,
            hosting: Hosting,
        ) {
            let data = agent::Started {
                parent,
                step: None,
                template: None,
                name: name.parse().expect("a name"),
                role: None,
                hosting,
                brief: None,
                worker: None,
            };
            self.push(second, (run, Some(agent), None), None, data.into());
        }

        fn finished(&mut self, second: u64, (run, agent): (RunId, AgentId)) {
            let data = agent::Finished {
                outcome: AgentOutcome::Done,
                worker: None,
            };
            self.push(second, (run, Some(agent), None), None, data.into());
        }

        /// The start of a session that Hive named, with no id of its harness.
        fn session(&mut self, second: u64, (run, agent): (RunId, AgentId), session: SessionId) {
            let data = session::Started {
                harness: self.harness.clone(),
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: None,
            };
            self.push(second, (run, Some(agent), Some(session)), None, data.into());
        }

        /// The start of a session that its harness named, under the id derived from that name,
        /// with the node where `on_node` says so.
        fn named(
            &mut self,
            second: u64,
            (run, agent): (RunId, AgentId),
            harness_id: &str,
            on_node: bool,
        ) -> SessionId {
            let harness_id = ExternalId::from_reported(harness_id).expect("an id");
            let node = on_node.then_some(self.node);
            let session = SessionId::derived(&self.harness, node, &harness_id);
            let data = session::Started {
                harness: self.harness.clone(),
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: Some(harness_id),
            };
            self.push(second, (run, Some(agent), Some(session)), None, data.into());
            session
        }

        fn ended(&mut self, second: u64, (run, agent): (RunId, AgentId), session: SessionId) {
            let data = session::Ended {
                cause: EndCause::Closed {},
                harness_id: None,
            };
            self.push(second, (run, Some(agent), Some(session)), None, data.into());
        }
    }

    /// The tree that follows a store, caught up after each batch.
    struct Follower {
        store: MemoryStore,
        tree: Tree,
        reached: Option<Position>,
    }

    impl Follower {
        fn new() -> Self {
            Self {
                store: store(),
                tree: Tree::default(),
                reached: None,
            }
        }

        fn take(&mut self, texts: &[String]) {
            self.store
                .append(texts.to_vec())
                .expect("the store in memory appends");
            self.reached = catch_up(&mut self.tree, &self.store.reader(), self.reached.as_ref())
                .expect("the store in memory reads");
        }
    }

    /// The ids of the agents of a run in the order of the tree.
    fn order(tree: &Tree, run: RunId) -> Vec<AgentId> {
        tree.agents(run).iter().map(|node| node.agent.id).collect()
    }

    #[test]
    fn the_tree_does_not_depend_on_the_order_of_arrival() {
        let mut log = Log::new();
        let (one, two) = (run_id(1), run_id(2));
        let [a, b, c, d, e, f, g, h] = [1, 2, 3, 4, 5, 6, 7, 8].map(agent_id);
        // Two starts of one run, and of one agent: the earlier stands.
        log.run(0, one, "one");
        log.run(6, one, "one-again");
        log.run(1, two, "two");
        log.agent(0, (one, a), None, "coordinator", Hosting::OwnSession);
        log.agent(7, (one, a), None, "renamed", Hosting::OwnSession);
        // Two siblings at one time, a sibling of its own session, an agent whose parent the run
        // does not hold, a ring of two, and an agent that a later start puts in another run.
        log.agent(2, (one, b), Some(a), "explore", Hosting::InSession);
        log.agent(2, (one, c), Some(a), "reviewer", Hosting::InSession);
        log.agent(3, (one, d), Some(a), "builder", Hosting::OwnSession);
        log.agent(
            3,
            (one, e),
            Some(agent_id(99)),
            "orphan",
            Hosting::OwnSession,
        );
        log.agent(4, (one, f), Some(g), "ring-one", Hosting::OwnSession);
        log.agent(4, (one, g), Some(f), "ring-two", Hosting::OwnSession);
        log.agent(1, (two, h), None, "coordinator", Hosting::OwnSession);
        log.agent(5, (two, b), Some(h), "explore", Hosting::InSession);
        // Two ends of one agent, the later stands, and the end of an agent that never started.
        log.finished(5, (one, b));
        log.finished(8, (one, b));
        log.finished(5, (one, agent_id(98)));
        // Two generations of one agent, two sessions that state one id of their harness, and two
        // starts of one session for two agents, of which the earlier stands.
        let first = log.named(0, (one, a), "first", false);
        log.named(4, (one, a), "second", false);
        log.named(3, (one, d), "first", true);
        log.session(1, (two, h), session_id(1));
        log.session(5, (one, d), session_id(2));
        log.session(2, (one, a), session_id(2));
        // Two ends of one session, the later stands, and the end of a session that never started.
        log.ended(5, (one, a), first);
        log.ended(3, (one, a), first);
        log.ended(6, (one, a), session_id(97));
        // A start of a session in a version that this build does not read, which the tree leaves.
        log.session(6, (two, h), session_id(3));
        let later = log.texts.pop().expect("a text");
        log.texts
            .push(later.replacen("\"version\":1", "\"version\":9", 1));
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
    }

    #[test]
    fn siblings_stand_by_their_start_and_then_by_id() {
        let mut log = Log::new();
        let run = run_id(1);
        let root = agent_id(9);
        // Of the two workers that started at one second, the one with the smaller id stands first.
        // They are of one type, and share its name.
        let (tied, tied_too) = if agent_id(1) < agent_id(2) {
            (agent_id(1), agent_id(2))
        } else {
            (agent_id(2), agent_id(1))
        };
        let (late, own, waiting) = (agent_id(3), agent_id(4), agent_id(5));
        log.run(0, run, "one");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        log.named(0, (run, root), "root", false);
        log.agent(
            1,
            (run, tied_too),
            Some(root),
            "explore",
            Hosting::InSession,
        );
        log.agent(1, (run, tied), Some(root), "explore", Hosting::InSession);
        log.agent(4, (run, late), Some(root), "late", Hosting::InSession);
        // An agent of its own session counts its start from its first session, not its own start.
        log.agent(3, (run, own), Some(root), "own", Hosting::OwnSession);
        log.named(2, (run, own), "own-first", false);
        log.named(6, (run, own), "own-second", false);
        // An agent of its own session without a session has no start, and stands last.
        log.agent(
            0,
            (run, waiting),
            Some(root),
            "waiting",
            Hosting::OwnSession,
        );
        let mut follower = Follower::new();
        for text in log.texts.iter().rev() {
            follower.take(core::slice::from_ref(text));
        }
        let tree = &follower.tree;
        assert_eq!(
            order(tree, run),
            [root, tied, tied_too, own, late, waiting],
            "siblings stand by their start, the start of the first session for an agent of its own session and the time of agent.started for one in its parent's session, one without a start last, and then by id: {ORDER}"
        );
        let starts: Vec<Option<Timestamp>> = [root, tied, own, late, waiting]
            .into_iter()
            .map(|agent| tree.started_at(agent))
            .collect();
        assert_eq!(
            starts,
            [
                Some(time(0)),
                Some(time(1)),
                Some(time(2)),
                Some(time(4)),
                None
            ],
            "the start of each agent, as Tree::started_at gives it"
        );
        let generations: Vec<u32> = tree
            .sessions(own)
            .iter()
            .map(|session| session.generation.get())
            .collect();
        assert_eq!(
            generations,
            [1, 2],
            "the sessions of an agent by generation"
        );
    }

    #[test]
    fn an_agent_whose_start_never_comes_is_not_shown() {
        let mut log = Log::new();
        let (run, root, worker) = (run_id(1), agent_id(1), agent_id(2));
        log.run(0, run, "one");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        let session = log.named(0, (run, root), "root", false);
        log.agent(1, (run, worker), Some(root), "explore", Hosting::InSession);
        // A skill that ran forked in the session of the root: its end alone, under the id of a
        // worker of that session.
        let skill = AgentId::worker(
            session,
            &ExternalId::from_reported("forked-skill").expect("an id"),
        );
        log.finished(2, (run, skill));
        log.finished(3, (run, worker));
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let tree = &follower.tree;
        assert_eq!(
            order(tree, run),
            [root, worker],
            "an agent whose start the log does not hold is not among the agents of its run, since only its start states its name, its parent and its hosting: {ORDER}"
        );
        assert_eq!(tree.agent(skill), None);
        assert_eq!(tree.started_at(skill), None);
        assert_eq!(
            tree.agent(worker)
                .and_then(|node| node.agent.end.as_ref())
                .map(|end| end.at),
            Some(time(3)),
            "the end of an agent that started is its own"
        );
    }

    #[test]
    fn an_end_that_comes_before_its_start_is_kept() {
        let mut log = Log::new();
        let (run, root, worker) = (run_id(1), agent_id(1), agent_id(2));
        log.run(0, run, "one");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        let session = log.named(0, (run, root), "root", false);
        log.agent(1, (run, worker), Some(root), "worker", Hosting::InSession);
        log.finished(2, (run, worker));
        log.ended(3, (run, root), session);
        // The ends come first, each alone, and the tree is caught up after each text.
        let mut follower = Follower::new();
        for at in [4, 5, 0, 1, 2, 3] {
            follower.take(core::slice::from_ref(&log.texts[at]));
        }
        let tree = &follower.tree;
        let ended = tree.agent(worker).and_then(|node| node.agent.end.clone());
        assert_eq!(
            ended,
            Some(AgentEnd {
                at: time(2),
                outcome: AgentOutcome::Done
            }),
            "the end of an agent that came before its start is kept until the start comes: Tree::apply in crates/hive-store/src/projections/tree/mod.rs"
        );
        let ended = tree
            .sessions(root)
            .first()
            .and_then(|session| session.end.clone());
        assert_eq!(
            ended,
            Some(SessionEnd {
                at: time(3),
                cause: EndCause::Closed {}
            }),
            "the end of a session that came before its start is kept until the start comes"
        );
        assert_eq!(
            tree.session_of(
                &log.harness,
                &ExternalId::from_reported("root").expect("an id")
            ),
            Some((run, root, session))
        );
    }
}
