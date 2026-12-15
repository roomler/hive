//! The ledger of shadow mode: a projection of the facts that a shadow decision needs and of the
//! decisions made.
//!
//! It reads four kinds: `run.started` (the project of a run), `agent.started` (the run, the name
//! and the role of an agent), `session.started` (the harness and the workspace of a session, with
//! the node and the time of its envelope) and `placement.decided` (the decisions of a session, at
//! every level). An event that this build cannot read gives nothing.
//!
//! **The order of arrival.** The ledger keeps everything by id in `BTreeMap`s, so its state
//! depends on the set of events and never on their order (the rule of
//! `hive_store::contract::Projection`). Where the log holds two events of one fact under two ids,
//! such as two starts of one session or two starts of one run, the earlier stands, by the time of
//! each event and then by its id, as the tree takes them. A start that a harness reports again for
//! a session that it takes up, as at a resume, is such a later start and changes nothing. The
//! ledger takes no event in place of an earlier one of its id, so `catch_up` rebuilds it where an
//! event comes again.
//!
//! **The decision of a session** is its first `placement.decided`, of any level, in the order of
//! the route `router.sessions` of the API: the earliest by its time, and of those at one time the
//! one whose id is the least, as the texts of two ids compare, which is the order of their bytes.
//! A session with a decision of any level waits for no shadow decision: one that Hive placed at
//! `enforce` was decided before it started. [`Ledger::twice`] counts the sessions with more than
//! one decision at the level `shadow`, which no writer writes: a fault, which neither the route
//! nor the report shows. The tests read the count, and the daemon's diagnostics are to name it
//! where it rises above nothing, once the daemon keeps the ledger (D19 of B19).
//!
//! **A worker hosted in a session**, which a harness started inside the session of another agent,
//! has an `agent.started` and no session of its own, so the ledger keeps its agent and nothing
//! waits for its decision: it has none yet (D17 of B19).

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::placement::{Decided, Level};
use hive_core::event::{Data, Event, EventId, ReadEvent};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::name::{AgentName, HarnessName};
use hive_core::placement::{Placement, PlacementFields};
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};

use super::decide::Facts;

/// The kinds the ledger reads.
pub const KINDS: &[&str] = &[
    "run.started",
    "agent.started",
    "session.started",
    "placement.decided",
];

/// Where an event stands among the events of one fact: its time, and then its id.
pub type Point = (Timestamp, EventId);

/// What the ledger keeps of an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentFacts {
    /// Its run.
    pub run: RunId,
    /// Its name within its run.
    pub name: AgentName,
    /// Its role, where something gave it one.
    pub role: Option<AgentRole>,
}

/// What the ledger keeps of a session's start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartFacts {
    /// Its agent.
    pub agent: AgentId,
    /// The time of its start.
    pub at: Timestamp,
    /// Its node.
    pub node: NodeId,
    /// Its harness.
    pub harness: HarnessName,
    /// Its workspace.
    pub workspace: WorkspaceId,
}

/// The projection of shadow mode.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    /// The project of each run, from the start that stands.
    runs: BTreeMap<RunId, (Point, ProjectId)>,
    /// What the start of each agent that stands says.
    agents: BTreeMap<AgentId, (Point, AgentFacts)>,
    /// What the start of each session that stands says.
    starts: BTreeMap<SessionId, (Point, StartFacts)>,
    /// Every decision of each session, by its point.
    decisions: BTreeMap<SessionId, BTreeMap<Point, Decided>>,
    /// The sessions whose start the ledger took and that have no decision, so that
    /// [`Ledger::pending`] reads no other. It follows from the two maps above, whatever the order
    /// of the events.
    undecided: BTreeSet<SessionId>,
}

/// Keeps a fact under its key where no fact of an earlier point stands there.
fn keep<K: Ord, V>(facts: &mut BTreeMap<K, (Point, V)>, key: K, point: Point, fact: V) {
    if facts.get(&key).is_none_or(|(held, _)| point < *held) {
        facts.insert(key, (point, fact));
    }
}

impl Ledger {
    /// A ledger that has taken no event.
    pub fn new() -> Self {
        Self::default()
    }

    /// The facts of a session, where its start, its agent and its run's start are all taken: the
    /// run is the agent's, and the session is found as it started, with no model, no effort and no
    /// account, since the decision reads none of them.
    pub fn facts(&self, session: SessionId) -> Option<Facts> {
        let (_, start) = self.starts.get(&session)?;
        let (_, agent) = self.agents.get(&start.agent)?;
        let (_, project) = self.runs.get(&agent.run)?;
        let found = Placement::new(PlacementFields::Observed {
            harness: start.harness.clone(),
            node: start.node,
            workspace: start.workspace,
            model: None,
            effort: None,
            account: None,
        })
        .unwrap_or_else(|broken| panic!("an observed placement keeps every rule: {broken}"));
        Some(Facts {
            session,
            agent: start.agent,
            run: agent.run,
            project: *project,
            started_at: start.at,
            role: agent.role.clone(),
            found,
        })
    }

    /// The facts of every session whose start, agent and run are known and that has no decision,
    /// in the order of their ids.
    pub fn pending(&self) -> Vec<Facts> {
        self.undecided
            .iter()
            .filter_map(|session| self.facts(*session))
            .collect()
    }

    /// The decision of a session that stands, with the id of its event: the first by its time and
    /// then by its id.
    pub fn decision(&self, session: SessionId) -> Option<(EventId, &Decided)> {
        self.decisions
            .get(&session)
            .and_then(|decided| decided.iter().next())
            .map(|((_, id), decided)| (*id, decided))
    }

    /// The sessions whose start the ledger took, in the order of their ids.
    pub fn sessions(&self) -> impl Iterator<Item = SessionId> + '_ {
        self.starts.keys().copied()
    }

    /// What the start of a session that stands says.
    pub fn start(&self, session: SessionId) -> Option<&StartFacts> {
        self.starts.get(&session).map(|(_, start)| start)
    }

    /// The agent of a session's start, with what the ledger keeps of it.
    pub fn agent(&self, agent: AgentId) -> Option<&AgentFacts> {
        self.agents.get(&agent).map(|(_, facts)| facts)
    }

    /// The sessions with more than one decision at the level `shadow`: a fault, which no route
    /// and no report carries. The tests read it, and the daemon's diagnostics are to name it where
    /// it rises above nothing (D19 of B19).
    pub fn twice(&self) -> u64 {
        let twice = self
            .decisions
            .values()
            .filter(|decided| {
                decided
                    .values()
                    .filter(|decided| decided.level == Level::Shadow)
                    .count()
                    > 1
            })
            .count();
        u64::try_from(twice).unwrap_or(u64::MAX)
    }

    /// Takes the facts of one event that this build reads. The depth of each kind gives its
    /// envelope the ids that the ledger keys it by, so an event of a kind that the ledger reads
    /// always names them.
    fn take(&mut self, event: &Event) {
        let point = (event.at, event.id);
        match (&event.data, event.run, event.agent, event.session) {
            (Data::RunStarted(started), Some(run), _, _) => {
                keep(&mut self.runs, run, point, started.project);
            }
            (Data::AgentStarted(started), Some(run), Some(agent), _) => {
                let facts = AgentFacts {
                    run,
                    name: started.name.clone(),
                    role: started.role.clone(),
                };
                keep(&mut self.agents, agent, point, facts);
            }
            (Data::SessionStarted(started), _, Some(agent), Some(session)) => {
                let facts = StartFacts {
                    agent,
                    at: event.at,
                    node: event.node,
                    harness: started.harness.clone(),
                    workspace: started.workspace,
                };
                keep(&mut self.starts, session, point, facts);
                if !self.decisions.contains_key(&session) {
                    self.undecided.insert(session);
                }
            }
            (Data::PlacementDecided(decided), _, _, Some(session)) => {
                self.decisions
                    .entry(session)
                    .or_default()
                    .insert(point, decided.clone());
                self.undecided.remove(&session);
            }
            _ => {}
        }
    }
}

impl Projection for Ledger {
    fn name(&self) -> &'static str {
        "shadow"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, event: &Stored) {
        if let ReadEvent::Read(event) = &event.event {
            self.take(event);
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::placement::Level;
    use hive_core::id::ReportedName;
    use hive_core::placement::Tier;
    use hive_core::spine::AgentRole;
    use hive_store::contract::suite::check_order_of_arrival;

    use super::Ledger;
    use crate::shadow::world::{
        agent_id, agent_started, decided, event_id, harness, ledger_of, node_id, project_id, role,
        run_id, run_started, session_id, session_started, store, time, workspace_id,
    };

    /// Where the rules of the ledger are stated.
    const LEDGER: &str = "the module doc of crates/hive-router/src/shadow/ledger.rs";

    fn reported(name: &str) -> AgentRole {
        AgentRole::Reported {
            name: ReportedName::from_reported(name).expect("a reported name of the tests"),
        }
    }

    /// A start of the session 5 in a later version of its kind, which this build keeps unread.
    fn unread_start() -> String {
        format!(
            r#"{{"id":"{}","at":"2030-01-01T08:00:01.000Z","node":"{}","source":"hook","run":"{}","agent":"{}","session":"{}","turn":null,"actor":null,"kind":"session.started","version":2,"data":{{"harness":"cli","workspace":"{}","harness_id":null,"later":1}}}}"#,
            event_id(40),
            node_id(1),
            run_id(1),
            agent_id(1),
            session_id(5),
            workspace_id(1),
        )
    }

    /// A log with every fact twice where it can be: two starts of the run 1 in two projects, two
    /// starts of the agent 2 at one time in two roles, two starts of the session 1, the second a
    /// resume's start again in another harness and workspace, two shadow decisions of the session
    /// 1 at one time, a decision at `enforce` of the session 2, a session whose agent never
    /// started, a session that waits, and a start that this build cannot read.
    fn log() -> Vec<String> {
        vec![
            run_started(1, 0, 1, 1),
            run_started(2, 5, 1, 2),
            run_started(3, 1, 2, 3),
            agent_started(4, 1, 1, 1, None),
            agent_started(6, 2, 2, 2, Some(reported("Explore"))),
            agent_started(
                5,
                2,
                2,
                2,
                Some(AgentRole::Role {
                    role: role("reviewer"),
                }),
            ),
            session_started(7, 3, (1, 1, 1), "cli", 1),
            session_started(8, 9, (1, 1, 1), "other", 2),
            session_started(9, 3, (2, 2, 2), "cli", 1),
            session_started(10, 3, (1, 3, 3), "cli", 1),
            session_started(11, 4, (1, 1, 4), "cli", 1),
            decided(13, 3, (1, 1, 1), Level::Shadow, Tier::Fast),
            decided(12, 3, (1, 1, 1), Level::Shadow, Tier::Deep),
            decided(14, 2, (2, 2, 2), Level::Enforce, Tier::Standard),
            unread_start(),
        ]
    }

    /// The ledger depends on the set of events and never on their order, and of two events of one
    /// fact the earlier stands, by the time and then the id.
    #[test]
    fn the_ledger_keeps_the_order_of_arrival_rule() {
        let log = log();
        check_order_of_arrival(store, Ledger::default, Ledger::clone, &log);
        let ledger = ledger_of(&log);

        let facts = ledger.facts(session_id(1)).expect("the session 1 is known");
        assert_eq!(
            facts.project,
            project_id(1),
            "the earlier start of the run: {LEDGER}"
        );
        assert_eq!(facts.run, run_id(1));
        assert_eq!(facts.agent, agent_id(1));
        assert_eq!(
            facts.started_at,
            time(3),
            "the earlier start of the session: {LEDGER}"
        );
        assert_eq!(facts.found.harness(), &harness("cli"));
        assert_eq!(facts.found.workspace(), workspace_id(1));
        assert_eq!(facts.found.node(), node_id(1));
        assert_eq!(facts.role, None);

        let second = ledger.facts(session_id(2)).expect("the session 2 is known");
        assert_eq!(second.project, project_id(3));
        assert_eq!(
            second.role,
            Some(AgentRole::Role {
                role: role("reviewer")
            }),
            "of two starts of one agent at one time, the least id stands: {LEDGER}"
        );

        assert_eq!(
            ledger.facts(session_id(3)),
            None,
            "an agent that never started"
        );
        assert_eq!(
            ledger.facts(session_id(5)),
            None,
            "a start that this build cannot read"
        );
        assert_eq!(
            ledger.sessions().collect::<Vec<_>>(),
            [session_id(1), session_id(2), session_id(3), session_id(4)]
        );
        let pending: Vec<_> = ledger.pending().iter().map(|facts| facts.session).collect();
        assert_eq!(
            pending,
            [session_id(4)],
            "a session decided at any level waits for nothing: {LEDGER}"
        );
        assert_eq!(
            ledger.decision(session_id(1)).map(|(id, _)| id),
            Some(event_id(12))
        );
        assert_eq!(
            ledger
                .decision(session_id(2))
                .map(|(_, decided)| decided.level),
            Some(Level::Enforce)
        );
        assert_eq!(
            ledger.twice(),
            1,
            "the session 1 is decided twice in shadow: {LEDGER}"
        );
    }

    /// The decision of a session is its first, by the time of the event and then by the text of its
    /// id, as the route of the router names it, and only two decisions in shadow are a fault.
    #[test]
    fn the_first_decision_of_a_session_is_the_earliest_then_the_least_id() {
        let log = [
            decided(30, 5, (1, 1, 1), Level::Shadow, Tier::Deep),
            decided(32, 4, (1, 1, 1), Level::Shadow, Tier::Fast),
            decided(31, 4, (1, 1, 1), Level::Shadow, Tier::Bulk),
            decided(33, 4, (1, 1, 2), Level::Enforce, Tier::Deep),
            decided(34, 6, (1, 1, 2), Level::Shadow, Tier::Fast),
        ];
        check_order_of_arrival(store, Ledger::default, Ledger::clone, &log);
        let ledger = ledger_of(&log);
        let (id, first) = ledger
            .decision(session_id(1))
            .expect("the session 1 is decided");
        assert_eq!(
            id,
            event_id(31),
            "the earliest, and of those the least id: {LEDGER}"
        );
        assert_eq!(first.placement.tier, Tier::Bulk);
        assert!(
            event_id(31).to_string() < event_id(32).to_string(),
            "the order of two ids is the order of their texts"
        );
        assert_eq!(
            ledger.decision(session_id(2)).map(|(id, _)| id),
            Some(event_id(33)),
            "a decision of any level stands: {LEDGER}"
        );
        assert_eq!(
            ledger.twice(),
            1,
            "a decision at enforce beside one in shadow is no fault: {LEDGER}"
        );
        assert_eq!(ledger.decision(session_id(3)), None);
    }

    /// A session waits for the start of its agent and of its run, and is pending once both came,
    /// in either order.
    #[test]
    fn a_session_waits_for_its_agent_and_its_run() {
        let start = session_started(1, 3, (1, 1, 1), "cli", 1);
        let agent = agent_started(2, 1, 1, 1, None);
        let run = run_started(3, 0, 1, 1);
        for log in [
            vec![start.clone()],
            vec![start.clone(), agent.clone()],
            vec![start.clone(), run.clone()],
        ] {
            let ledger = ledger_of(&log);
            assert_eq!(ledger.pending(), [], "{} events", log.len());
            assert_eq!(ledger.facts(session_id(1)), None);
        }
        let ledger = ledger_of(&[run, start, agent]);
        assert_eq!(
            ledger
                .pending()
                .iter()
                .map(|facts| facts.session)
                .collect::<Vec<_>>(),
            [session_id(1)]
        );
        assert_eq!(
            ledger.start(session_id(1)).map(|start| start.at),
            Some(time(3))
        );
        assert_eq!(
            ledger
                .agent(agent_id(1))
                .map(|agent| agent.name.to_string()),
            Some("agent-1".to_owned())
        );
    }
}
